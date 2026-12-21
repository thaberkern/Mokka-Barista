use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, QueryParser, RegexQuery};
use tantivy::schema::{
    Field, IndexRecordOption, NumericOptions, STORED, STRING, Schema, TEXT, TextFieldIndexing,
    TextOptions, Value,
};
use tantivy::snippet::SnippetGenerator;
use tantivy::tokenizer::{AsciiFoldingFilter, LowerCaser, SimpleTokenizer, TextAnalyzer};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term, doc};

pub const SCHEMA_VERSION: u32 = 2;
const TOKENIZER_NAME: &str = "mokka_text";
pub const MARK_START: char = '\u{1}';
pub const MARK_END: char = '\u{2}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Name,
    Content,
    Ocr,
    Visual,
}

impl SearchScope {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or("all").trim().to_ascii_lowercase().as_str() {
            "name" => Self::Name,
            "content" => Self::Content,
            "ocr" => Self::Ocr,
            "visual" => Self::Visual,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub node_id: String,
    pub path: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub score: f32,
    pub matched_in: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

pub struct IndexDoc<'a> {
    pub node_id: &'a str,
    pub path: &'a str,
    pub content_type: &'a str,
    pub size: u64,
    pub etag: &'a str,
    pub body: &'a str,
    pub ocr: &'a str,
    pub photo: &'a str,
    pub taken_at: Option<i64>,
}

#[derive(Clone)]
pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    writer: Arc<Mutex<IndexWriter>>,
    pending_writes: Arc<AtomicUsize>,
    f_node_id: Field,
    f_path: Field,
    f_name: Field,
    f_content_type: Field,
    f_size: Field,
    f_body: Field,
    f_ocr: Field,
    f_photo: Field,
    f_taken_at: Field,
    f_etag: Field,
}

impl SearchIndex {
    /// Opens the Tantivy index under `dir`. Returns `(index, needs_rebuild)` where
    /// `needs_rebuild` is `true` if `schema_version` mismatched and the index was recreated.
    pub fn open(dir: &Path) -> tantivy::Result<(Self, bool)> {
        fs::create_dir_all(dir)?;

        let version_file = dir.join("schema_version");
        let existing_version = fs::read_to_string(&version_file)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        let needs_rebuild = existing_version != Some(SCHEMA_VERSION);

        if needs_rebuild && dir.join("meta.json").exists() {
            clear_tantivy_files(dir)?;
        }

        let text_indexing = TextFieldIndexing::default()
            .set_tokenizer(TOKENIZER_NAME)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions);
        let stored_text = TextOptions::default()
            .set_indexing_options(text_indexing.clone())
            .set_stored();
        let unstored_text = TextOptions::default().set_indexing_options(text_indexing);

        let mut schema_builder = Schema::builder();
        let f_node_id = schema_builder.add_text_field("node_id", STRING | STORED);
        let f_path = schema_builder.add_text_field("path", TEXT | STORED);
        let f_name = schema_builder.add_text_field("name", TEXT | STORED);
        let f_content_type = schema_builder.add_text_field("content_type", STRING | STORED);
        let f_size = schema_builder.add_u64_field("size", NumericOptions::default().set_stored());
        let f_body = schema_builder.add_text_field("body", stored_text.clone());
        let f_ocr = schema_builder.add_text_field("ocr", stored_text);
        let f_photo = schema_builder.add_text_field("photo", unstored_text);
        let f_taken_at = schema_builder.add_i64_field(
            "taken_at",
            NumericOptions::default().set_fast().set_stored(),
        );
        let f_etag = schema_builder.add_text_field("etag", STRING | STORED);
        let schema = schema_builder.build();

        let index = if dir.join("meta.json").exists() {
            Index::open_in_dir(dir)?
        } else {
            Index::create_in_dir(dir, schema)?
        };

        let analyzer = TextAnalyzer::builder(SimpleTokenizer::default())
            .filter(LowerCaser)
            .filter(AsciiFoldingFilter)
            .build();
        index.tokenizers().register(TOKENIZER_NAME, analyzer);

        let _ = fs::write(&version_file, SCHEMA_VERSION.to_string());

        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        let writer = index.writer(15_000_000)?;

        Ok((
            Self {
                index,
                reader,
                writer: Arc::new(Mutex::new(writer)),
                pending_writes: Arc::new(AtomicUsize::new(0)),
                f_node_id,
                f_path,
                f_name,
                f_content_type,
                f_size,
                f_body,
                f_ocr,
                f_photo,
                f_taken_at,
                f_etag,
            },
            needs_rebuild,
        ))
    }

    pub fn upsert_buffered(&self, input: &IndexDoc<'_>) -> tantivy::Result<usize> {
        let name = input.path.rsplit('/').next().unwrap_or(input.path);
        let writer = self.writer.lock().unwrap();
        writer.delete_term(Term::from_field_text(self.f_node_id, input.node_id));
        let mut d = doc!(
            self.f_node_id => input.node_id,
            self.f_path => input.path,
            self.f_name => name,
            self.f_content_type => input.content_type,
            self.f_size => input.size,
            self.f_etag => input.etag,
            self.f_body => input.body,
            self.f_ocr => input.ocr,
            self.f_photo => input.photo,
        );
        if let Some(ts) = input.taken_at {
            d.add_i64(self.f_taken_at, ts);
        }
        writer.add_document(d)?;
        Ok(self.pending_writes.fetch_add(1, Ordering::AcqRel) + 1)
    }

    pub fn delete_buffered(&self, node_id: &str) -> tantivy::Result<usize> {
        let writer = self.writer.lock().unwrap();
        writer.delete_term(Term::from_field_text(self.f_node_id, node_id));
        Ok(self.pending_writes.fetch_add(1, Ordering::AcqRel) + 1)
    }

    pub fn pending_count(&self) -> usize {
        self.pending_writes.load(Ordering::Acquire)
    }

    pub fn flush(&self) -> tantivy::Result<bool> {
        if self.pending_writes.load(Ordering::Acquire) == 0 {
            return Ok(false);
        }
        let mut writer = self.writer.lock().unwrap();
        if self.pending_writes.swap(0, Ordering::AcqRel) == 0 {
            return Ok(false);
        }
        writer.commit()?;
        self.reader.reload()?;
        Ok(true)
    }

    pub fn upsert(
        &self,
        node_id: &str,
        path: &str,
        content_type: &str,
        size: u64,
        body: &str,
    ) -> tantivy::Result<()> {
        self.upsert_buffered(&IndexDoc {
            node_id,
            path,
            content_type,
            size,
            etag: "",
            body,
            ocr: "",
            photo: "",
            taken_at: None,
        })?;
        self.flush()?;
        Ok(())
    }

    pub fn delete(&self, node_id: &str) -> tantivy::Result<()> {
        self.delete_buffered(node_id)?;
        self.flush()?;
        Ok(())
    }

    pub fn clear_all(&self) -> tantivy::Result<()> {
        let mut writer = self.writer.lock().unwrap();
        self.pending_writes.store(0, Ordering::Release);
        writer.delete_all_documents()?;
        writer.commit()?;
        self.reader.reload()?;
        Ok(())
    }

    pub fn search(&self, query_str: &str, limit: usize) -> tantivy::Result<SearchResponse> {
        self.search_scoped(query_str, limit, SearchScope::All)
    }

    pub fn search_scoped(
        &self,
        query_str: &str,
        limit: usize,
        scope: SearchScope,
    ) -> tantivy::Result<SearchResponse> {
        let trimmed = query_str.trim();
        if trimmed.is_empty() || scope == SearchScope::Visual {
            return Ok(SearchResponse {
                query: trimmed.to_string(),
                total: 0,
                hits: Vec::new(),
            });
        }

        let searcher = self.reader.searcher();
        let fields = match scope {
            SearchScope::All => vec![self.f_name, self.f_path, self.f_body, self.f_ocr, self.f_photo],
            SearchScope::Name => vec![self.f_name, self.f_path],
            SearchScope::Content => vec![self.f_body],
            SearchScope::Ocr => vec![self.f_ocr, self.f_photo],
            SearchScope::Visual => vec![],
        };
        let mut parser = QueryParser::for_index(&self.index, fields);
        parser.set_field_boost(self.f_name, 3.0);
        parser.set_field_boost(self.f_path, 1.5);
        parser.set_field_boost(self.f_body, 1.0);
        parser.set_field_boost(self.f_ocr, 0.8);
        parser.set_field_boost(self.f_photo, 0.8);
        let parsed = parser.parse_query(trimmed)?;

        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![(Occur::Should, parsed)];
        let lower = trimmed.to_ascii_lowercase();
        if matches!(scope, SearchScope::All | SearchScope::Name)
            && !lower.contains(' ')
            && !lower.contains(':')
            && !lower.contains('"')
        {
            let escaped = escape_regex(&lower);
            let pat = format!(".*{escaped}.*");
            if let Ok(rq_name) = RegexQuery::from_pattern(&pat, self.f_name) {
                clauses.push((Occur::Should, Box::new(rq_name)));
            }
            if let Ok(rq_path) = RegexQuery::from_pattern(&pat, self.f_path) {
                clauses.push((Occur::Should, Box::new(rq_path)));
            }
        }
        let query = BooleanQuery::new(clauses);
        let top_docs = searcher.search(&query, &TopDocs::with_limit(limit))?;

        let mut body_snip_gen = SnippetGenerator::create(&searcher, &query, self.f_body).ok();
        if let Some(ref mut g) = body_snip_gen {
            g.set_max_num_chars(180);
        }
        let mut ocr_snip_gen = SnippetGenerator::create(&searcher, &query, self.f_ocr).ok();
        if let Some(ref mut g) = ocr_snip_gen {
            g.set_max_num_chars(180);
        }

        let query_terms: Vec<String> = lower
            .split_whitespace()
            .filter(|t| !t.is_empty())
            .map(|t| t.to_string())
            .collect();

        let mut hits = Vec::with_capacity(top_docs.len());
        for (score, doc_addr) in top_docs {
            let doc: TantivyDocument = searcher.doc(doc_addr)?;
            let node_id = doc
                .get_first(self.f_node_id)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let path = doc
                .get_first(self.f_path)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let name = doc
                .get_first(self.f_name)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let content_type = doc
                .get_first(self.f_content_type)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let size = doc
                .get_first(self.f_size)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);

            let mut matched_in = Vec::new();
            let name_lower = name.to_ascii_lowercase();
            let path_lower = path.to_ascii_lowercase();
            if matches!(scope, SearchScope::All | SearchScope::Name)
                && query_terms
                    .iter()
                    .any(|t| name_lower.contains(t) || path_lower.contains(t))
            {
                matched_in.push("name".to_string());
            }

            let mut snippet = None;
            if matches!(scope, SearchScope::All | SearchScope::Content) {
                if let Some(ref sg) = body_snip_gen {
                    let s = sg.snippet_from_doc(&doc);
                    if !s.highlighted().is_empty() {
                        matched_in.push("content".to_string());
                        snippet = Some(format_marked_snippet(&s));
                    }
                }
            }
            if matches!(scope, SearchScope::All | SearchScope::Ocr) {
                if let Some(ref sg) = ocr_snip_gen {
                    let s = sg.snippet_from_doc(&doc);
                    if !s.highlighted().is_empty() {
                        matched_in.push("ocr".to_string());
                        if snippet.is_none() {
                            snippet = Some(format_marked_snippet(&s));
                        }
                    }
                }
            }
            if matched_in.is_empty() {
                match scope {
                    SearchScope::Name => matched_in.push("name".to_string()),
                    SearchScope::Content => matched_in.push("content".to_string()),
                    SearchScope::Ocr => matched_in.push("photo".to_string()),
                    SearchScope::All | SearchScope::Visual => matched_in.push("content".to_string()),
                }
            }

            hits.push(SearchHit {
                node_id,
                path,
                name,
                content_type,
                size,
                score,
                matched_in,
                snippet,
            });
        }

        Ok(SearchResponse {
            query: trimmed.to_string(),
            total: hits.len(),
            hits,
        })
    }
}

fn format_marked_snippet(snippet: &tantivy::snippet::Snippet) -> String {
    let frag = snippet.fragment();
    let mut out = String::with_capacity(frag.len() + 16);
    let mut cursor = 0usize;
    for range in snippet.highlighted() {
        let start = range.start.min(frag.len());
        let end = range.end.min(frag.len());
        if start > cursor && frag.is_char_boundary(cursor) && frag.is_char_boundary(start) {
            out.push_str(&frag[cursor..start]);
        }
        if end > start && frag.is_char_boundary(start) && frag.is_char_boundary(end) {
            out.push(MARK_START);
            out.push_str(&frag[start..end]);
            out.push(MARK_END);
            cursor = end;
        }
    }
    if cursor < frag.len() && frag.is_char_boundary(cursor) {
        out.push_str(&frag[cursor..]);
    }
    out
}

fn clear_tantivy_files(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with("jobs.sqlite") || s == "tmp" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn escape_regex(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_folding_tokenizer_matches_umlauts() {
        let dir = std::env::temp_dir().join(format!("mokka_cupping_idx_{}", uuid::Uuid::new_v4()));
        let (idx, _) = SearchIndex::open(&dir).unwrap();
        idx.upsert(
            "n1",
            "/docs/adresse.txt",
            "text/plain",
            24,
            "Hauptstraße München",
        )
        .unwrap();

        let res = idx.search("hauptstrasse", 10).unwrap();
        assert_eq!(res.total, 1);
        assert_eq!(res.hits[0].node_id, "n1");
        assert!(res.hits[0].matched_in.contains(&"content".to_string()));
        let snip = res.hits[0].snippet.as_deref().unwrap();
        assert!(snip.contains(MARK_START) && snip.contains(MARK_END));

        let res2 = idx.search("munchen", 10).unwrap();
        assert_eq!(res2.total, 1);

        let _ = fs::remove_dir_all(dir);
    }
}
