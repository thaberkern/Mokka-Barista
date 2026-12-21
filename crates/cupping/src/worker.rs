use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::AppState;
use crate::extract::{self, Extracted};
use crate::index::IndexDoc;
use crate::jobs::{ExtractedRow, Job, now_unix};

pub const TEXT_EXTRACTOR_ID: &str = "text";
pub const TEXT_EXTRACTOR_VERSION: u32 = 1;
pub const META_EXTRACTOR_ID: &str = "meta";
pub const BATCH_COMMIT_THRESHOLD: usize = 200;

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn rebuild_index_from_cache(state: &AppState) {
    let Ok(rows) = state.jobs.list_all_extracted() else {
        return;
    };
    if rows.is_empty() {
        return;
    }
    for row in &rows {
        if row.path.is_empty() {
            continue;
        }
        let _ = state.index.upsert_buffered(&IndexDoc {
            node_id: &row.node_id,
            path: &row.path,
            content_type: &row.content_type,
            size: row.size,
            etag: &row.etag,
            body: &row.body,
            ocr: &row.ocr_text,
            photo: &row.photo_text,
            taken_at: row.taken_at,
        });
    }
    let _ = state.index.flush();
}

pub fn spawn_background_tasks(state: AppState) {
    let worker_state = state.clone();
    tokio::spawn(async move {
        loop {
            let processed = process_one_job(&worker_state).await;
            if processed {
                if worker_state.index.pending_count() >= BATCH_COMMIT_THRESHOLD {
                    let _ = worker_state.index.flush();
                }
                continue;
            }
            tokio::select! {
                _ = worker_state.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            }
        }
    });

    let commit_state = state.clone();
    let interval_ms = state.config.commit_interval_ms.max(50);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
        loop {
            ticker.tick().await;
            let _ = commit_state.index.flush();
        }
    });
}

pub async fn drain_ready_jobs(state: &AppState) -> usize {
    let mut count = 0;
    while process_one_job(state).await {
        count += 1;
    }
    let _ = state.index.flush();
    count
}

pub async fn process_one_job(state: &AppState) -> bool {
    let now = now_unix();
    let job = match state.jobs.next_ready_job(now) {
        Ok(Some(j)) => j,
        _ => return false,
    };

    match job.kind.as_str() {
        "delete" => handle_delete(state, &job),
        "move" => handle_move(state, &job),
        _ => handle_upsert(state, &job).await,
    }
    true
}

fn handle_delete(state: &AppState, job: &Job) {
    let _ = state.index.delete_buffered(&job.node_id);
    let _ = state.jobs.delete_extracted(&job.node_id);
    let _ = state.jobs.delete_embedding(&job.node_id);
    state.vectors.remove(&job.node_id);
    let _ = state.jobs.complete_job(&job.node_id);
}

fn handle_move(state: &AppState, job: &Job) {
    let cached = state.jobs.get_extracted(&job.node_id).ok().flatten();
    if let Some(mut row) = cached {
        row.path = job.path.clone();
        let _ = state.jobs.update_extracted_path(&job.node_id, &job.path);
        let _ = state.index.upsert_buffered(&IndexDoc {
            node_id: &row.node_id,
            path: &row.path,
            content_type: &row.content_type,
            size: row.size,
            etag: &row.etag,
            body: &row.body,
            ocr: &row.ocr_text,
            photo: &row.photo_text,
            taken_at: row.taken_at,
        });
    } else {
        let _ = state.index.upsert_buffered(&IndexDoc {
            node_id: &job.node_id,
            path: &job.path,
            content_type: "application/octet-stream",
            size: 0,
            etag: "",
            body: "",
            ocr: "",
            photo: "",
            taken_at: None,
        });
    }
    let _ = state.jobs.complete_job(&job.node_id);
}

#[derive(Clone, Copy)]
enum ChosenExtractor {
    Office,
    Pdf,
    Image,
    Text,
    Meta,
}

impl ChosenExtractor {
    fn id(self) -> &'static str {
        match self {
            Self::Office => extract::office::EXTRACTOR_ID,
            Self::Pdf => extract::pdf::EXTRACTOR_ID,
            Self::Image => extract::image::EXTRACTOR_ID,
            Self::Text => TEXT_EXTRACTOR_ID,
            Self::Meta => META_EXTRACTOR_ID,
        }
    }

    fn version(self) -> u32 {
        match self {
            Self::Office => extract::office::EXTRACTOR_VERSION,
            Self::Pdf => extract::pdf::EXTRACTOR_VERSION,
            Self::Image => extract::image::EXTRACTOR_VERSION,
            Self::Text => TEXT_EXTRACTOR_VERSION,
            Self::Meta => 1,
        }
    }

    fn max_download_bytes(self, max_text_bytes: u64) -> u64 {
        match self {
            Self::Office => extract::office::MAX_FILE_BYTES,
            Self::Pdf => extract::pdf::MAX_FILE_BYTES,
            Self::Image => extract::image::MAX_FILE_BYTES,
            Self::Text => max_text_bytes,
            Self::Meta => 0,
        }
    }
}

fn choose_extractor(state: &AppState, job: &Job) -> ChosenExtractor {
    if state.config.extract_office
        && extract::office::accepts(&job.content_type, &job.path, job.size)
    {
        return ChosenExtractor::Office;
    }
    if state.config.extract_pdf
        && extract::pdf::is_available()
        && extract::pdf::accepts(&job.content_type, &job.path, job.size)
    {
        return ChosenExtractor::Pdf;
    }
    if (state.config.extract_photo_meta || state.config.extract_ocr)
        && extract::image::accepts(&job.content_type, &job.path, job.size)
    {
        return ChosenExtractor::Image;
    }
    if extract::is_text_extractable(&job.content_type, &job.path)
        && job.size <= state.config.max_index_bytes
    {
        return ChosenExtractor::Text;
    }
    ChosenExtractor::Meta
}

async fn handle_upsert(state: &AppState, job: &Job) {
    let chosen = choose_extractor(state, job);

    // Cache hit check (N2)
    if let Ok(Some(cached)) = state.jobs.get_extracted(&job.node_id) {
        if !job.etag.is_empty()
            && cached.etag == job.etag
            && cached.extractor == chosen.id()
            && cached.extractor_version == chosen.version()
            && cached.error.is_none()
        {
            if cached.path != job.path || cached.size != job.size {
                let mut updated = cached.clone();
                updated.path = job.path.clone();
                updated.content_type = job.content_type.clone();
                updated.size = job.size;
                let _ = state.jobs.upsert_extracted(&updated);
            }
            let _ = state.index.upsert_buffered(&IndexDoc {
                node_id: &job.node_id,
                path: &job.path,
                content_type: &job.content_type,
                size: job.size,
                etag: &job.etag,
                body: &cached.body,
                ocr: &cached.ocr_text,
                photo: &cached.photo_text,
                taken_at: cached.taken_at,
            });
            maybe_embed_image(state, job).await;
            let _ = state.jobs.complete_job(&job.node_id);
            return;
        }
    }

    let extracted = match chosen {
        ChosenExtractor::Meta => Ok(Extracted::default()),
        ChosenExtractor::Image => extract_image_job(state, job).await,
        _ => {
            let max_bytes = chosen.max_download_bytes(state.config.max_index_bytes);
            match download_to_temp(state, &job.path, max_bytes).await {
                Ok(tmp) => match chosen {
                    ChosenExtractor::Office => extract::office::extract(&tmp.0),
                    ChosenExtractor::Pdf => {
                        let tmp_dir = state.config.index_dir.join("tmp");
                        extract::pdf::extract(
                            &tmp.0,
                            &tmp_dir,
                            state.config.pdf_max_pages,
                            state.config.extract_timeout_secs,
                            extract::pdf::PdfOcrOptions {
                                enabled: state.config.extract_ocr,
                                max_pages: state.config.ocr_pdf_max_pages,
                                languages: &state.config.ocr_languages,
                                min_confidence: state.config.ocr_min_confidence,
                            },
                        )
                        .await
                    }
                    ChosenExtractor::Text => {
                        extract::extract_plain_text(&tmp.0, state.config.max_index_bytes as usize)
                    }
                    ChosenExtractor::Image | ChosenExtractor::Meta => Ok(Extracted::default()),
                },
                Err(e) => Err(e),
            }
        }
    };

    let extracted = match extracted {
        Ok(e) => e,
        Err(err_msg) => {
            let _ = state.index.upsert_buffered(&IndexDoc {
                node_id: &job.node_id,
                path: &job.path,
                content_type: &job.content_type,
                size: job.size,
                etag: &job.etag,
                body: "",
                ocr: "",
                photo: "",
                taken_at: None,
            });
            let _ = state.jobs.fail_job(job, &err_msg, now_unix());
            return;
        }
    };

    let row = ExtractedRow {
        node_id: job.node_id.clone(),
        path: job.path.clone(),
        content_type: job.content_type.clone(),
        size: job.size,
        etag: job.etag.clone(),
        extractor: chosen.id().to_string(),
        extractor_version: chosen.version(),
        body: extracted.body,
        ocr_text: extracted.ocr_text,
        photo_text: extracted.photo_text,
        taken_at: extracted.taken_at,
        error: None,
        extracted_at: now_unix(),
    };

    let _ = state.jobs.upsert_extracted(&row);
    let _ = state.index.upsert_buffered(&IndexDoc {
        node_id: &row.node_id,
        path: &row.path,
        content_type: &row.content_type,
        size: row.size,
        etag: &row.etag,
        body: &row.body,
        ocr: &row.ocr_text,
        photo: &row.photo_text,
        taken_at: row.taken_at,
    });
    maybe_embed_image(state, job).await;
    let _ = state.jobs.complete_job(&job.node_id);
}

#[derive(serde::Deserialize)]
struct GraderHealthz {
    model: String,
    ready: bool,
}

#[derive(serde::Deserialize)]
struct GraderEmbedResp {
    model: String,
    dim: u32,
    vector: Vec<f32>,
}

fn is_visual_image(job: &Job) -> bool {
    let ct = job.content_type.to_ascii_lowercase();
    if ct.starts_with("image/") && !ct.contains("svg") && !ct.contains("icon") {
        return true;
    }
    let lower = job.path.to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".tiff", ".tif", ".avif"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

async fn maybe_embed_image(state: &AppState, job: &Job) {
    if !state.config.extract_visual || !is_visual_image(job) {
        return;
    }
    let base = state.config.grader_url.trim_end_matches('/');
    let hz_url = format!("{base}/healthz");
    let active_model = match state
        .client
        .get(&hz_url)
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<GraderHealthz>().await {
            Ok(h) if h.ready && !h.model.is_empty() => h.model,
            _ => return,
        },
        _ => return,
    };

    // ETag + model_id cache check (F7)
    if let Ok(Some((cached_etag, cached_model))) = state.jobs.get_embedding_meta(&job.node_id) {
        if !job.etag.is_empty() && cached_etag == job.etag && cached_model == active_model {
            return;
        }
    }

    let img_bytes = match fetch_scaled_image(state, job).await {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => return,
        Err(e) => {
            let _ = state
                .jobs
                .record_embedding_failure(&job.node_id, &job.etag, &active_model, &e);
            return;
        }
    };

    let embed_url = format!("{base}/embed/image");
    let timeout = Duration::from_secs(state.config.grader_timeout_secs);
    match state
        .client
        .post(&embed_url)
        .timeout(timeout)
        .body(img_bytes)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.json::<GraderEmbedResp>().await {
            Ok(mut out) if !out.vector.is_empty() => {
                crate::vectors::normalize_l2(&mut out.vector);
                let f16_bytes = crate::vectors::encode_f16_vec(&out.vector);
                let dim = if out.dim > 0 { out.dim } else { out.vector.len() as u32 };
                let _ = state.jobs.upsert_embedding(
                    &job.node_id,
                    &job.etag,
                    &out.model,
                    dim,
                    &f16_bytes,
                );
                state.vectors.upsert(job.node_id.clone(), out.vector);
            }
            Ok(_) => {
                let _ = state.jobs.record_embedding_failure(
                    &job.node_id,
                    &job.etag,
                    &active_model,
                    "empty vector returned",
                );
            }
            Err(e) => {
                let _ = state.jobs.record_embedding_failure(
                    &job.node_id,
                    &job.etag,
                    &active_model,
                    &format!("invalid grader response: {e}"),
                );
            }
        },
        Ok(resp) => {
            let _ = state.jobs.record_embedding_failure(
                &job.node_id,
                &job.etag,
                &active_model,
                &format!("grader HTTP {}", resp.status().as_u16()),
            );
        }
        Err(e) => {
            let _ = state.jobs.record_embedding_failure(
                &job.node_id,
                &job.etag,
                &active_model,
                &format!("grader request failed: {e}"),
            );
        }
    }
}

async fn fetch_scaled_image(state: &AppState, job: &Job) -> Result<Vec<u8>, String> {
    const MAX_GRADER_BYTES: usize = 2 * 1024 * 1024;
    // 1. Try 384px JPEG from ristretto
    let ristretto_url = format!(
        "{}/thumbnails/{}?path={}&w=384&h=384&format=jpeg&etag={}",
        state.config.ristretto_url.trim_end_matches('/'),
        urlencoding::encode(&job.node_id),
        urlencoding::encode(&job.path),
        urlencoding::encode(&job.etag),
    );
    if let Ok(resp) = state
        .client
        .get(&ristretto_url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(b) = resp.bytes().await {
                if !b.is_empty() && b.len() <= MAX_GRADER_BYTES {
                    return Ok(b.to_vec());
                }
            }
        }
    }
    // 2. Fallback: fetch original from boiler if <= 2 MB
    if job.size > MAX_GRADER_BYTES as u64 {
        return Err("image exceeds 2 MB and ristretto thumbnail unavailable".to_string());
    }
    let rel = if job.path.starts_with('/') {
        job.path.clone()
    } else {
        format!("/{}", job.path)
    };
    let encoded = mokkabarista_core::dav_path::encode_path(&rel);
    let url = format!("{}/dav{encoded}", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .get(&url)
        .bearer_auth(&state.config.boiler_auth_token)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("boiler image fetch failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("boiler returned HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("boiler read failed: {e}"))?;
    if bytes.len() > MAX_GRADER_BYTES {
        return Err("image exceeds 2 MB limit".to_string());
    }
    Ok(bytes.to_vec())
}

async fn download_to_temp(
    state: &AppState,
    path: &str,
    max_bytes: u64,
) -> Result<TempFileGuard, String> {
    let tmp_dir = state.config.index_dir.join("tmp");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("create tmp dir failed: {e}"))?;
    let tmp_path = tmp_dir.join(uuid::Uuid::new_v4().to_string());

    let rel = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let encoded = mokkabarista_core::dav_path::encode_path(&rel);
    let url = format!("{}/dav{encoded}", state.config.boiler_url.trim_end_matches('/'));
    let timeout = Duration::from_secs(state.config.extract_timeout_secs.max(5));

    let mut resp = state
        .client
        .get(&url)
        .bearer_auth(&state.config.boiler_auth_token)
        .timeout(timeout)
        .send()
        .await
        .map_err(|e| format!("boiler request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("boiler returned {}", resp.status()));
    }

    let mut file = fs::File::create(&tmp_path).map_err(|e| format!("create temp failed: {e}"))?;
    let guard = TempFileGuard(tmp_path);
    let mut written: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("stream chunk failed: {e}"))?
    {
        written = written.saturating_add(chunk.len() as u64);
        if written > max_bytes {
            return Err(format!("file exceeds extractor limit ({max_bytes} bytes)"));
        }
        std::io::Write::write_all(&mut file, &chunk)
            .map_err(|e| format!("write temp failed: {e}"))?;
    }
    Ok(guard)
}

async fn extract_image_job(state: &AppState, job: &Job) -> Result<Extracted, String> {
    let mut result = Extracted::default();
    let mut img_dims: Option<(u32, u32)> = None;

    if state.config.extract_photo_meta {
        let url = format!(
            "{}/api/image-meta?path={}",
            state.config.boiler_url.trim_end_matches('/'),
            urlencoding::encode(&job.path)
        );
        if let Ok(resp) = state
            .client
            .get(&url)
            .bearer_auth(&state.config.boiler_auth_token)
            .timeout(Duration::from_secs(15))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(meta) = resp.json::<mokkabarista_core::model::ImageMeta>().await {
                    if let (Some(w), Some(h)) = (meta.width, meta.height) {
                        img_dims = Some((w, h));
                    }
                    let (photo_text, taken_at) = extract::image::build_photo_text(
                        &meta,
                        state.config.geocode_data_path.as_deref(),
                    );
                    result.photo_text = photo_text;
                    result.taken_at = taken_at;
                }
            }
        }
    }

    if !state.config.extract_ocr || !extract::image::tesseract_available() {
        return Ok(result);
    }

    let mut needs_ristretto_convert = extract::image::is_heic(&job.content_type, &job.path);
    if let Some((w, h)) = img_dims {
        let pixels = (w as u64).saturating_mul(h as u64);
        if pixels > extract::image::MAX_MEGAPIXELS {
            return Ok(result);
        }
        if w.min(h) < extract::image::MIN_OCR_SIDE {
            return Ok(result);
        }
        if w.max(h) > extract::image::MAX_OCR_LONG_SIDE {
            needs_ristretto_convert = true;
        }
    }

    let tmp = if needs_ristretto_convert {
        download_via_ristretto(state, job).await
    } else {
        download_to_temp(state, &job.path, extract::image::MAX_FILE_BYTES).await
    };

    if let Ok(tmp_file) = tmp {
        if let Ok(ocr) = extract::image::run_tesseract_ocr(
            &tmp_file.0,
            &state.config.ocr_languages,
            state.config.ocr_min_confidence,
            state.config.extract_timeout_secs,
        )
        .await
        {
            result.ocr_text = ocr;
        }
    }

    Ok(result)
}

async fn download_via_ristretto(state: &AppState, job: &Job) -> Result<TempFileGuard, String> {
    let tmp_dir = state.config.index_dir.join("tmp");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("create tmp dir failed: {e}"))?;
    let tmp_path = tmp_dir.join(format!("{}.jpg", uuid::Uuid::new_v4()));

    let url = format!(
        "{}/thumbnails/{}?path={}&w={}&h={}&format=jpeg&etag={}",
        state.config.ristretto_url.trim_end_matches('/'),
        urlencoding::encode(&job.node_id),
        urlencoding::encode(&job.path),
        extract::image::MAX_OCR_LONG_SIDE,
        extract::image::MAX_OCR_LONG_SIDE,
        urlencoding::encode(&job.etag),
    );
    let resp = state
        .client
        .get(&url)
        .timeout(Duration::from_secs(state.config.extract_timeout_secs.max(10)))
        .send()
        .await
        .map_err(|e| format!("ristretto request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("ristretto returned {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("ristretto read failed: {e}"))?;
    fs::write(&tmp_path, &bytes).map_err(|e| format!("write temp failed: {e}"))?;
    Ok(TempFileGuard(tmp_path))
}
