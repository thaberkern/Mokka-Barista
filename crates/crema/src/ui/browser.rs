//! File browser, trash page, uploads and preview overlay.

use std::collections::HashSet;

use mokkabarista_core::model::{SpaceInfo, TrashEntry};

use super::*;
use crate::i18n::{browser_text, browser_texts_json};

const UPLOAD_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>"##;
const FOLDER_UP_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/><path d="M12 17v-6"/><path d="m9 13 3-3 3 3"/></svg>"##;
const EYE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>"##;
const ZIP_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 8v13H3V8"/><path d="M1 3h22v5H1z"/><path d="M10 12h4"/></svg>"##;
const RESTORE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/></svg>"##;
const SORT_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 4v16"/><path d="m3 8 4-4 4 4"/><path d="M17 20V4"/><path d="m13 16 4 4 4-4"/></svg>"##;
const X_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##;
const CHEVRON_LEFT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="15 6 9 12 15 18"/></svg>"##;
const CHEVRON_RIGHT_BIG_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="9 6 15 12 9 18"/></svg>"##;
pub(super) const TRASH_NAV_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>"##;

fn ext_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Category of a file, used for icon color, filter and preview.
pub(super) fn file_kind(name: &str) -> &'static str {
    match ext_of(name).as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "avif" | "heic" | "heif" | "tif" | "tiff" | "ico" => "image",
        "pdf" => "pdf",
        "doc" | "docx" | "odt" | "ott" | "rtf" | "dotx" | "pages" | "odg" | "otg" => "doc",
        "xls" | "xlsx" | "ods" | "ots" | "csv" | "tsv" | "xltx" | "numbers" => "sheet",
        "ppt" | "pptx" | "odp" | "otp" | "potx" | "key" => "slides",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst" => "archive",
        "mp3" | "wav" | "ogg" | "oga" | "flac" | "m4a" | "aac" | "opus" => "audio",
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "ogv" => "video",
        "rs" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "py" | "go" | "java" | "kt" | "c" | "h" | "cpp" | "hpp" | "cs"
        | "rb" | "php" | "html" | "htm" | "css" | "scss" | "json" | "yaml" | "yml" | "toml" | "xml" | "sh" | "sql"
        | "swift" | "lua" | "dockerfile" => "code",
        "txt" | "md" | "markdown" | "log" | "ini" | "conf" | "cfg" | "env" => "text",
        _ => "other",
    }
}

/// Colored document icon; the big variant carries the extension.
pub(super) fn type_icon(name: &str, big: bool) -> String {
    let kind = file_kind(name);
    let ext = ext_of(name);
    let mark = if big && !ext.is_empty() {
        let label: String = ext.chars().take(4).collect::<String>().to_uppercase();
        format!("<text x=\"12\" y=\"18.2\" text-anchor=\"middle\" class=\"ft-label\">{}</text>", html_escape(&label))
    } else {
        "<rect class=\"ft-band\" x=\"7.5\" y=\"14.5\" width=\"9\" height=\"3.2\" rx=\"1\"/>".to_string()
    };
    format!(
        "<svg class=\"ft ft-{kind}\" viewBox=\"0 0 24 24\" width=\"22\" height=\"22\" aria-hidden=\"true\">\
           <path class=\"ft-body\" d=\"M6.6 2.6h7.3l4.9 4.9v13a1 1 0 0 1-1 1H6.6a1 1 0 0 1-1-1v-16.9a1 1 0 0 1 1-1z\"/>\
           <path class=\"ft-fold\" d=\"M13.6 2.8v3.9a1 1 0 0 0 1 1h4\"/>{mark}</svg>"
    )
}

fn thumb_img(e: &DavEntry, class: &str, fallback: &str) -> String {
    format!(
        "<img class=\"{class}\" src=\"/api/thumbnails/{}?path={}&amp;etag={}\" alt=\"\" loading=\"lazy\" draggable=\"false\" \
           onerror=\"this.hidden=true;this.nextElementSibling.hidden=false\"/><span class=\"ico-fallback\" hidden>{fallback}</span>",
        urlencoding::encode(&e.id),
        urlencoding::encode(&e.path),
        urlencoding::encode(&e.etag),
    )
}

fn space_root_of<'a>(path: &str, spaces: &'a [SpaceInfo]) -> Option<&'a SpaceInfo> {
    spaces
        .iter()
        .find(|sp| path == sp.root_path || path.starts_with(&format!("{}/", sp.root_path)))
}

/// Breadcrumbs as links; every crumb is also a drop target.
fn crumbs_html(current_path: &str, spaces: &[SpaceInfo], lang: Lang, favorites: bool) -> String {
    let txt = t(lang);
    if favorites {
        return format!("<span class=\"crumb-cur\">{}</span>", txt.favorites_label);
    }
    let (root_name, root_path) = match space_root_of(current_path, spaces) {
        Some(sp) => (html_escape(&sp.name), sp.root_path.clone()),
        None => (browser_text(lang, "personal_files").to_string(), "/".to_string()),
    };
    let mut parts = vec![(root_name, root_path.clone())];
    let tail = current_path.strip_prefix(root_path.trim_end_matches('/')).unwrap_or("");
    let mut acc = root_path.trim_end_matches('/').to_string();
    for seg in tail.split('/').filter(|s| !s.is_empty()) {
        acc.push('/');
        acc.push_str(seg);
        parts.push((html_escape(seg), acc.clone()));
    }
    let last = parts.len() - 1;
    parts
        .into_iter()
        .enumerate()
        .map(|(i, (name, path))| {
            if i == last {
                format!("<span class=\"crumb-cur\" aria-current=\"page\">{name}</span>")
            } else {
                format!(
                    "<a href=\"{}\" data-drop=\"{}\">{name}</a><span class=\"crumb-sep\">{CHEVRON_RIGHT_SVG}</span>",
                    browse_href(&path),
                    html_escape(&path)
                )
            }
        })
        .collect()
}

fn entry_row(e: &DavEntry, lang: Lang, is_fav: bool) -> String {
    let b = |k| browser_text(lang, k);
    let txt = t(lang);
    let a = admin_t(lang);
    let name = html_escape(&e.name);
    let id_enc = urlencoding::encode(&e.id);
    let path_enc = urlencoding::encode(&e.path);
    let office = !e.is_dir && is_supported_office_file(&e.name);
    let text = !e.is_dir && is_text_name(&e.name);
    let thumb = !e.is_dir && is_thumbnail_name(&e.name);
    let kind = if e.is_dir { "folder" } else { file_kind(&e.name) };

    let href = if e.is_dir {
        browse_href(&e.path)
    } else if office {
        format!("/edit/{id_enc}?path={path_enc}")
    } else {
        format!("/preview/{id_enc}?path={path_enc}")
    };
    let (small, big) = if e.is_dir {
        (FOLDER_ICON_SVG.to_string(), FOLDER_ICON_SVG.to_string())
    } else if thumb {
        (thumb_img(e, "thumb-sm", &type_icon(&e.name, false)), thumb_img(e, "thumb-lg", &type_icon(&e.name, true)))
    } else {
        (type_icon(&e.name, false), type_icon(&e.name, true))
    };
    let size = if e.is_dir { String::new() } else { format_size(e.size) };
    let (rel, exact) = if e.mtime > 0 {
        (relative_time(e.mtime, lang, a), format_mtime(e.mtime, lang))
    } else {
        ("–".to_string(), String::new())
    };
    let sub = if e.is_dir { rel.clone() } else { format!("{size} · {rel}") };
    let fav_badge = if is_fav { format!("<span class=\"fav-badge\" title=\"{}\">{STAR_FILLED_ICON_SVG}</span>", b("favorite")) } else { String::new() };
    let share_href = format!("/shares/{id_enc}?path={path_enc}");

    let mut menu = String::new();
    if !e.is_dir {
        menu.push_str(&format!("<button type=\"button\" class=\"menu-item\" data-act=\"preview\">{EYE_ICON_SVG}<span>{}</span></button>", b("preview")));
    }
    if office {
        menu.push_str(&format!("<a class=\"menu-item\" href=\"/edit/{id_enc}?path={path_enc}\">{EDIT_ICON_SVG}<span>{}</span></a>", b("edit_collabora")));
    } else if text {
        menu.push_str(&format!("<a class=\"menu-item\" href=\"/text-edit/{id_enc}?path={path_enc}\">{EDIT_ICON_SVG}<span>{}</span></a>", b("edit_text")));
    }
    if e.is_dir {
        menu.push_str(&format!("<button type=\"button\" class=\"menu-item\" data-act=\"zip\">{ZIP_ICON_SVG}<span>{}</span></button>", b("zip")));
    } else {
        menu.push_str(&format!("<a class=\"menu-item\" href=\"/api/download?path={path_enc}&amp;dl=1\" download>{DOWNLOAD_ICON_SVG}<span>{}</span></a>", b("download")));
    }
    let fav_label = if is_fav { txt.remove_favorite } else { txt.add_favorite };
    let fav_icon = if is_fav { STAR_FILLED_ICON_SVG } else { STAR_ICON_SVG };
    menu.push_str(&format!(
        "<a class=\"menu-item\" href=\"{share_href}\">{SHARE_ICON_SVG}<span>{}</span></a>\
         <button type=\"button\" class=\"menu-item\" data-act=\"info\">{INFO_ICON_SVG}<span>{}</span></button>\
         <div class=\"menu-sep\"></div>\
         <button type=\"button\" class=\"menu-item\" data-act=\"rename\">{EDIT_ICON_SVG}<span>{}</span><kbd>F2</kbd></button>\
         <button type=\"button\" class=\"menu-item\" data-act=\"move\">{MOVE_ICON_SVG}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" data-act=\"copy\">{COPY_ICON_SVG}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" data-act=\"fav\">{fav_icon}<span>{fav_label}</span></button>\
         <div class=\"menu-sep\"></div>\
         <button type=\"button\" class=\"menu-item danger\" data-act=\"trash\">{DELETE_ICON_SVG}<span>{}</span><kbd>Entf</kbd></button>",
        b("share"), b("details"), b("rename"), b("move_to"), b("copy_to"), b("to_trash"),
    ));
    let menu = if lang == Lang::En { menu.replace("<kbd>Entf</kbd>", "<kbd>Del</kbd>") } else { menu };

    format!(
        "<div class=\"f-row{dir}\" role=\"row\" tabindex=\"-1\" draggable=\"true\" aria-selected=\"false\" \
           data-id=\"{id}\" data-name=\"{name}\" data-path=\"{path}\" data-dir=\"{is_dir}\" data-bytes=\"{bytes}\" data-mtime=\"{mtime}\" \
           data-kind=\"{kind}\" data-ctype=\"{ctype}\" data-etag=\"{etag}\" data-fav=\"{fav}\" data-size=\"{size}\" data-modified=\"{exact}\" \
           data-office=\"{office}\" data-text=\"{text}\" data-thumb=\"{thumb}\" data-share=\"{share_href}\">\
           <div class=\"f-cell f-check\"><input type=\"checkbox\" class=\"row-chk\" tabindex=\"-1\" aria-label=\"{sel}: {name}\"/></div>\
           <div class=\"f-cell f-name\">\
             <span class=\"f-icon\">{small}</span>\
             <span class=\"f-thumb\">{big}</span>\
             <span class=\"f-text\"><span class=\"f-title\"><a class=\"f-link\" href=\"{href}\" draggable=\"false\" title=\"{name}\">{name}</a>{fav_badge}</span><span class=\"f-sub\">{sub}</span></span>\
           </div>\
           <div class=\"f-cell f-size\">{size}</div>\
           <div class=\"f-cell f-mod\" title=\"{exact}\">{rel}</div>\
           <div class=\"f-cell f-actions\">\
             <button type=\"button\" class=\"icon-btn hover-only\" data-act=\"info\" title=\"{details}\" aria-label=\"{details}\">{INFO_ICON_SVG}</button>\
             <a class=\"icon-btn hover-only\" href=\"{share_href}\" title=\"{share}\" aria-label=\"{share}\">{SHARE_ICON_SVG}</a>\
             <div class=\"menu-wrap\">\
               <button type=\"button\" class=\"icon-btn f-more\" data-act=\"menu\" aria-haspopup=\"menu\" title=\"{more}\" aria-label=\"{more}\">{MORE_ICON_SVG}</button>\
               <div class=\"dropdown-menu ctx-menu\" role=\"menu\">{menu}</div>\
             </div>\
           </div>\
         </div>",
        dir = if e.is_dir { " is-dir" } else { "" },
        id = html_escape(&e.id),
        path = html_escape(&e.path),
        is_dir = if e.is_dir { 1 } else { 0 },
        bytes = e.size,
        mtime = e.mtime,
        ctype = html_escape(&e.content_type),
        etag = html_escape(&e.etag),
        fav = if is_fav { 1 } else { 0 },
        office = office as u8,
        text = text as u8,
        thumb = thumb as u8,
        sel = b("select"),
        details = b("details"),
        share = b("share"),
        more = b("more"),
    )
}

/// The part of the page that is swapped on a soft refresh.
fn file_area_html(entries: &[&DavEntry], fav_ids: &HashSet<String>, lang: Lang, favorites: bool) -> String {
    let b = |k| browser_text(lang, k);
    if entries.is_empty() {
        let (title, text) = if favorites {
            (b("empty_fav_title"), b("empty_fav_text"))
        } else {
            (b("empty_title"), b("empty_text"))
        };
        let actions = if favorites {
            String::new()
        } else {
            format!(
                "<div class=\"fb-empty-actions\">\
                   <button type=\"button\" class=\"btn-primary\" data-upload=\"files\">{UPLOAD_ICON_SVG}<span>{}</span></button>\
                   <button type=\"button\" class=\"btn-outline\" data-upload=\"folder\">{FOLDER_UP_ICON_SVG}<span>{}</span></button>\
                   <button type=\"button\" class=\"btn-outline\" onclick=\"openCreateModal('mkdir')\">{PLUS_ICON_SVG}<span>{}</span></button>\
                 </div>",
                b("upload_files_long"), b("upload_folder_long"), t(lang).folder_label
            )
        };
        let icon = if favorites { STAR_ICON_SVG } else { FOLDER_ICON_SVG };
        return format!(
            "<div id=\"file-area\" class=\"file-area is-empty\">\
               <div class=\"fb-empty\"><div class=\"fb-empty-icon\">{icon}</div><h3>{title}</h3><p>{text}</p>{actions}</div>\
             </div>"
        );
    }
    let mut rows = String::new();
    let mut files = 0usize;
    let mut bytes = 0u64;
    for e in entries {
        if !e.is_dir {
            files += 1;
            bytes += e.size;
        }
        rows.push_str(&entry_row(e, lang, fav_ids.contains(&e.id)));
    }
    let summary = format!(
        "{} · {} {} · {} {} · {}",
        b("items").replace("{n}", &entries.len().to_string()),
        entries.len() - files,
        t(lang).folders_word,
        files,
        t(lang).files_word,
        format_size(bytes)
    );
    format!(
        "<div id=\"file-area\" class=\"file-area\">\
           <div class=\"f-wrap\" role=\"grid\" aria-multiselectable=\"true\">\
             <div class=\"f-head\" role=\"row\">\
               <div class=\"f-cell f-check\"><input type=\"checkbox\" id=\"sel-all\" aria-label=\"{sel_all}\"/></div>\
               <div class=\"f-cell f-name\"><button type=\"button\" class=\"th-sort\" data-sort=\"name\">{name}<span class=\"sort-ind\"></span></button></div>\
               <div class=\"f-cell f-size\"><button type=\"button\" class=\"th-sort\" data-sort=\"size\">{size}<span class=\"sort-ind\"></span></button></div>\
               <div class=\"f-cell f-mod\"><button type=\"button\" class=\"th-sort\" data-sort=\"mtime\">{modified}<span class=\"sort-ind\"></span></button></div>\
               <div class=\"f-cell f-actions\"></div>\
             </div>\
             <div class=\"f-body\">{rows}</div>\
           </div>\
           <div class=\"fb-nomatch\" hidden>{nomatch}</div>\
           <div class=\"table-footer\">{summary}</div>\
         </div>",
        sel_all = b("select_all"),
        name = b("sort_name"),
        size = b("sort_size"),
        modified = b("sort_modified"),
        nomatch = b("no_match"),
    )
}

pub(super) fn render_browser(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    current_path: &str,
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
    favorites: bool,
    visual_enabled: bool,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let b = |k| browser_text(lang, k);
    let escaped_path = html_escape(current_path);

    let mut sorted: Vec<&DavEntry> = entries
        .iter()
        .filter(|e| !(current_path == "/" && e.path == "/spaces"))
        .collect();
    sorted.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));

    let office_menu = office_submenu_html(txt);
    let new_items = format!(
        "<button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkdir')\">{FOLDER_ICON_SVG}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkfile')\">{}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mktxt')\">{}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkmd')\">{}<span>{}</span></button>\
         {office_menu}\
         <button type=\"button\" class=\"menu-item\" onclick=\"openSpaceModalFromMenu()\">{LAYERS_ICON_SVG}<span>{}</span></button>",
        txt.folder_label,
        type_icon("x.bin", false), txt.file_label,
        type_icon("x.txt", false), txt.text_file_label,
        type_icon("x.md", false), txt.md_file_label,
        txt.spaces_section,
    );
    let upload_items = format!(
        "<button type=\"button\" class=\"menu-item\" data-upload=\"files\">{UPLOAD_ICON_SVG}<span>{}</span></button>\
         <button type=\"button\" class=\"menu-item\" data-upload=\"folder\">{FOLDER_UP_ICON_SVG}<span>{}</span></button>",
        b("upload_files_long"), b("upload_folder_long")
    );

    let create_tools = if favorites {
        String::new()
    } else {
        format!(
            "<div class=\"menu-wrap\">\
               <button type=\"button\" class=\"btn-primary\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"menu\">{PLUS_ICON_SVG}<span>{new}</span></button>\
               <div id=\"new-menu\" class=\"dropdown-menu ctx-menu menu-left\" role=\"menu\">{new_items}</div>\
             </div>\
             <div class=\"menu-wrap\">\
               <button type=\"button\" class=\"btn-outline\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"menu\">{UPLOAD_ICON_SVG}<span>{upload}</span></button>\
               <div class=\"dropdown-menu ctx-menu menu-left\" role=\"menu\">{upload_items}</div>\
             </div>",
            new = b("new"),
            upload = b("upload"),
        )
    };

    let filter_opts: String = ["all", "folder", "image", "doc", "pdf", "media", "archive", "other"]
        .iter()
        .map(|k| format!("<option value=\"{k}\">{}</option>", browser_text(lang, &format!("f_{k}"))))
        .collect();
    let sort_opts: String = [("name", "sort_name"), ("size", "sort_size"), ("mtime", "sort_modified"), ("kind", "sort_type")]
        .iter()
        .map(|(v, k)| format!("<option value=\"{v}\">{}</option>", b(k)))
        .collect();

    let toolbar = format!(
        "<div class=\"fb-toolbar\">\
           <div class=\"fb-tools\">{create_tools}</div>\
           <div class=\"fb-tools fb-view-tools\">\
             <label class=\"sel-pill\"><span class=\"sr-only\">{filter}</span><select id=\"fb-filter\" aria-label=\"{filter}\">{filter_opts}</select></label>\
             <div class=\"sel-pill sort-pill\">\
               <label><span class=\"sr-only\">{sort}</span><select id=\"fb-sort\" aria-label=\"{sort}\">{sort_opts}</select></label>\
               <button type=\"button\" id=\"fb-dir\" class=\"icon-btn\" title=\"{asc}\" aria-label=\"{asc}\">{SORT_ICON_SVG}</button>\
             </div>\
             <div class=\"view-seg\" role=\"group\" aria-label=\"View\">\
               <button type=\"button\" data-view=\"list\" title=\"{list}\" aria-label=\"{list}\">{LIST_ICON_SVG}</button>\
               <button type=\"button\" data-view=\"grid\" title=\"{grid}\" aria-label=\"{grid}\">{GRID_ICON_SVG}</button>\
               <button type=\"button\" data-view=\"stream\" title=\"{stream_lbl}\" aria-label=\"{stream_lbl}\"><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"17\" height=\"17\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><rect x=\"3\" y=\"3\" width=\"18\" height=\"18\" rx=\"2\"/><circle cx=\"8.5\" cy=\"8.5\" r=\"1.5\"/><polyline points=\"21 15 16 10 5 21\"/></svg></button>\
             </div>\
           </div>\
         </div>\
         <div id=\"ps-controls\" class=\"ps-controls\" hidden>\
           <label class=\"ps-rec-lbl\"><input type=\"checkbox\" id=\"ps-recursive\"/> <span>{rec_lbl}</span></label>\
           <div class=\"view-seg\" role=\"group\" aria-label=\"Density\">\
             <button type=\"button\" data-ps-density=\"compact\">{d_compact}</button>\
             <button type=\"button\" data-ps-density=\"medium\">{d_medium}</button>\
             <button type=\"button\" data-ps-density=\"large\">{d_large}</button>\
           </div>\
         </div>\
         <div class=\"bulk-top\" role=\"toolbar\" aria-label=\"{sel_label}\">\
           <button type=\"button\" class=\"icon-btn\" data-bulk=\"clear\" title=\"{clear}\" aria-label=\"{clear}\">{X_ICON_SVG}</button>\
           <strong id=\"bulk-count\"></strong>\
           <div class=\"bulk-actions\">\
             <button type=\"button\" class=\"btn-outline btn-sm\" data-bulk=\"zip\">{ZIP_ICON_SVG}<span>{zip}</span></button>\
             <button type=\"button\" class=\"btn-outline btn-sm\" data-bulk=\"move\">{MOVE_ICON_SVG}<span>{move_}</span></button>\
             <button type=\"button\" class=\"btn-outline btn-sm\" data-bulk=\"copy\">{COPY_ICON_SVG}<span>{copy}</span></button>\
             <button type=\"button\" class=\"btn-outline btn-sm\" data-bulk=\"fav\">{STAR_ICON_SVG}<span>{fav}</span></button>\
             <button type=\"button\" class=\"btn-danger btn-sm\" data-bulk=\"trash\">{DELETE_ICON_SVG}<span>{del}</span></button>\
           </div>\
         </div>",
        filter = b("filter"),
        sort = b("sort"),
        asc = b("asc"),
        list = b("view_list"),
        grid = b("view_grid"),
        stream_lbl = if lang == Lang::De { "Foto-Stream" } else { "Photo Stream" },
        rec_lbl = if lang == Lang::De { "Unterordner einbeziehen" } else { "Include subfolders" },
        d_compact = if lang == Lang::De { "Kompakt" } else { "Compact" },
        d_medium = if lang == Lang::De { "Mittel" } else { "Medium" },
        d_large = if lang == Lang::De { "Groß" } else { "Large" },
        sel_label = b("select"),
        clear = b("clear_selection"),
        zip = b("zip"),
        move_ = b("move"),
        copy = b("copy"),
        fav = b("favorite"),
        del = b("delete"),
    );

    let modals = format!(
        "<div id=\"create-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"create-title\">\
             <h3 id=\"create-title\" style=\"margin-top:0\"></h3>\
             <form id=\"create-form\" method=\"post\" action=\"/actions/mkdir\">\
               <input type=\"hidden\" name=\"parent\" value=\"{escaped_path}\"/>\
               <input type=\"hidden\" id=\"create-ext-input\" name=\"ext\" value=\"\"/>\
               <input id=\"create-name-input\" type=\"text\" name=\"name\" style=\"width:100%\" required/>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{ok}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div id=\"rename-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"rename-title\">\
             <h3 id=\"rename-title\" style=\"margin-top:0\">{rename}</h3>\
             <form method=\"post\" action=\"/actions/rename\">\
               <input type=\"hidden\" id=\"ren-src\" name=\"src_path\"/>\
               <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
               <input id=\"ren-name\" type=\"text\" name=\"new_name\" style=\"width:100%\" required/>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{ok}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div id=\"conflict-modal\" class=\"modal-backdrop\">\
           <div class=\"modal-card\" role=\"alertdialog\" aria-modal=\"true\" aria-labelledby=\"conflict-title\" aria-describedby=\"conflict-text\">\
             <h3 id=\"conflict-title\" style=\"margin-top:0\">{c_title}</h3>\
             <p id=\"conflict-text\" class=\"modal-desc\"></p>\
             <label class=\"check-row\"><input type=\"checkbox\" id=\"conflict-all\"/><span>{c_all}</span></label>\
             <div class=\"modal-actions conflict-actions\">\
               <button type=\"button\" class=\"btn-outline\" data-conflict=\"skip\">{c_skip}</button>\
               <button type=\"button\" class=\"btn-outline\" data-conflict=\"keep\">{c_keep}</button>\
               <button type=\"button\" class=\"btn-primary\" data-conflict=\"replace\">{c_replace}</button>\
             </div>\
           </div>\
         </div>\
         <div id=\"move-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card wide\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"move-title\">\
             <h3 id=\"move-title\" style=\"margin-top:0\"></h3>\
             <p class=\"modal-desc\">{pick}</p>\
             <div id=\"move-tree\" class=\"tree\" role=\"tree\"></div>\
             <div class=\"modal-actions\">\
               <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{cancel}</button>\
               <button type=\"button\" class=\"btn-primary\" id=\"move-go\" disabled></button>\
             </div>\
           </div>\
         </div>",
        cancel = txt.cancel_btn,
        ok = txt.ok_btn,
        rename = b("rename"),
        c_title = b("conflict_title"),
        c_all = b("conflict_all"),
        c_skip = b("conflict_skip"),
        c_keep = b("conflict_keep"),
        c_replace = b("conflict_replace"),
        pick = b("pick_target"),
    );

    let overlays = format!(
        "<input type=\"file\" id=\"up-files\" multiple hidden/>\
         <input type=\"file\" id=\"up-folder\" webkitdirectory multiple hidden/>\
         <div id=\"drop-overlay\" class=\"drop-overlay\" hidden><div class=\"drop-card\">{UPLOAD_ICON_SVG}<span id=\"drop-text\"></span></div></div>\
         <section id=\"up-panel\" class=\"up-panel\" hidden aria-live=\"polite\" aria-label=\"{uploads}\">\
           <div class=\"up-head\">\
             <div class=\"up-head-text\"><strong id=\"up-title\"></strong><div class=\"progress\"><span id=\"up-bar\"></span></div></div>\
             <button type=\"button\" class=\"icon-btn\" data-up=\"collapse\" title=\"{collapse}\" aria-label=\"{collapse}\">{CHEVRON_RIGHT_SVG}</button>\
             <button type=\"button\" class=\"icon-btn\" data-up=\"close\" title=\"{close}\" aria-label=\"{close}\">{X_ICON_SVG}</button>\
           </div>\
           <div id=\"up-list\" class=\"up-list\"></div>\
           <div class=\"up-foot\"><button type=\"button\" class=\"btn-outline btn-sm\" data-up=\"cancel-all\">{cancel_all}</button></div>\
         </section>\
         <div id=\"toast\" class=\"toast\" role=\"status\" aria-live=\"polite\" hidden><span id=\"toast-text\"></span><button type=\"button\" id=\"toast-undo\" class=\"toast-btn\" hidden>{undo}</button><button type=\"button\" class=\"icon-btn\" data-toast=\"close\" aria-label=\"{close}\">{X_ICON_SVG}</button></div>\
         <div id=\"pv\" class=\"pv\" hidden role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"pv-name\">\
           <div class=\"pv-top\">\
             <span class=\"pv-ic\" id=\"pv-ic\"></span><span id=\"pv-name\" class=\"pv-title\"></span><span id=\"pv-count\" class=\"pv-count\"></span>\
             <button type=\"button\" class=\"icon-btn pv-info-btn\" data-pv=\"side\" title=\"{details}\" aria-label=\"{details}\">{INFO_ICON_SVG}</button>\
             <button type=\"button\" class=\"icon-btn\" data-pv=\"close\" title=\"{close}\" aria-label=\"{close}\">{X_ICON_SVG}</button>\
           </div>\
           <div class=\"pv-main\">\
             <button type=\"button\" class=\"pv-nav pv-prev\" data-pv=\"prev\" title=\"{prev}\" aria-label=\"{prev}\">{CHEVRON_LEFT_SVG}</button>\
             <div id=\"pv-stage\" class=\"pv-stage\"></div>\
             <button type=\"button\" class=\"pv-nav pv-next\" data-pv=\"next\" title=\"{next}\" aria-label=\"{next}\">{CHEVRON_RIGHT_BIG_SVG}</button>\
             <aside class=\"pv-side\">\
               <dl class=\"kv\">\
                 <dt>{size}</dt><dd id=\"pv-size\"></dd>\
                 <dt>{modified}</dt><dd id=\"pv-mod\"></dd>\
                 <dt>{type_}</dt><dd id=\"pv-type\"></dd>\
                 <dt>{location}</dt><dd id=\"pv-loc\"></dd>\
               </dl>\
               <div id=\"pv-exif\" class=\"img-meta\" hidden></div>\
               <div class=\"pv-actions\">\
                 <a id=\"pv-dl\" class=\"btn-primary\" download>{DOWNLOAD_ICON_SVG}<span>{download}</span></a>\
                 <a id=\"pv-edit\" class=\"btn-outline\" hidden>{EDIT_ICON_SVG}<span id=\"pv-edit-label\"></span></a>\
                 <a id=\"pv-similar\" class=\"btn-outline\" hidden>{SEARCH_ICON_SVG}<span>{similar_lbl}</span></a>\
                 <a id=\"pv-share\" class=\"btn-outline\">{SHARE_ICON_SVG}<span>{share}</span></a>\
               </div>\
             </aside>\
           </div>\
         </div>",
        uploads = b("uploads"),
        collapse = b("collapse"),
        close = b("close"),
        cancel_all = b("cancel_all"),
        undo = b("undo"),
        details = b("details"),
        prev = b("prev"),
        next = b("next"),
        size = b("size"),
        modified = b("modified"),
        type_ = b("type"),
        location = b("location"),
        download = b("download"),
        share = b("share"),
        similar_lbl = if lang == Lang::De { "Ähnliche Fotos" } else { "Similar photos" },
    );

    let fab = if favorites {
        String::new()
    } else {
        format!(
            "<div class=\"menu-wrap fab-wrap\">\
               <button type=\"button\" class=\"fab\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"menu\" aria-label=\"{new}\">{PLUS_ICON_SVG}</button>\
               <div class=\"dropdown-menu ctx-menu fab-menu\" role=\"menu\">{upload_items}<div class=\"menu-sep\"></div>{new_items}</div>\
             </div>",
            new = b("new"),
        )
    };

    let details_panel = format!(
        "<aside id=\"details-panel\" class=\"details-panel\">\
           <div class=\"details-head\"><span>{}</span><button type=\"button\" class=\"icon-btn\" onclick=\"toggleDetails(false)\" aria-label=\"{}\">&times;</button></div>\
           <div id=\"d-preview\" class=\"details-preview\"><span class=\"muted\" style=\"font-size:.82rem;padding:.75rem;text-align:center\">{}</span></div>\
           <div id=\"d-name\" style=\"font-weight:600;word-break:break-word\"></div>\
           <div class=\"meta-grid\">\
             <span class=\"meta-k\">{}</span><span id=\"d-modified\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">{}</span><span id=\"d-size\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">{}</span><span id=\"d-ctype\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">ETag</span><span id=\"d-etag\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">ID</span><span id=\"d-id\" class=\"meta-v\">-</span>\
           </div>\
           <div id=\"d-exif\" class=\"img-meta\" hidden></div>\
         </aside>",
        txt.details_title, b("close"), txt.select_file_hint, txt.last_modified_label, txt.col_size, txt.content_type_label,
    );

    let config = serde_json::json!({
        "path": current_path,
        "fav": favorites,
        "visual": visual_enabled,
        "lang": lang.code(),
        "spaces": spaces.iter().map(|s| serde_json::json!({ "name": s.name, "path": s.root_path })).collect::<Vec<_>>(),
        "createTitles": {
            "mktxt": txt.text_file_label,
            "mkmd": txt.md_file_label,
            "mkfile": txt.create_file_btn,
            "mkdir": txt.create_folder_btn,
            "phFile": txt.new_file_placeholder,
            "phDir": txt.new_folder_placeholder,
            "phOffice": txt.office_name_placeholder,
        },
    });
    // `</` must not end the script element early.
    let config_js = config.to_string().replace("</", "<\\/");
    let texts_js = browser_texts_json(lang).replace("</", "<\\/");

    let body = format!(
        "<div id=\"fb\" class=\"fb{fav_cls}\" data-path=\"{escaped_path}\">\
           <div class=\"fb-main\">\
             <nav class=\"breadcrumbs crumbs\" aria-label=\"Breadcrumb\">{crumbs}</nav>\
             <div class=\"fb-bar\">{toolbar}</div>\
             {area}\
             <div id=\"photo-stream\" class=\"ps-root\" hidden></div>\
           </div>\
           {details_panel}\
         </div>\
         {modals}{overlays}{fab}\
         <script>window.MB={config_js};window.MB.texts={texts_js};</script>\
         <script>{BROWSER_JS}</script>",
        fav_cls = if favorites { " is-fav" } else { "" },
        crumbs = crumbs_html(current_path, spaces, lang, favorites),
        area = file_area_html(&sorted, fav_ids, lang, favorites),
    );

    let active_nav = if favorites { "favorites" } else { "files" };
    shell_page(
        if favorites { txt.favorites_label } else { txt.files_title },
        Some(me),
        spaces,
        lang,
        active_nav,
        &body,
    )
}

pub fn render_trash_html(me: &MeInfo, spaces: &[SpaceInfo], entries: &[TrashEntry], status: Option<&str>) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let a = admin_t(lang);
    let b = |k| browser_text(lang, k);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let alert = match status {
        Some(s @ ("trash_restored" | "trash_purged" | "trash_emptied" | "trash_error")) => {
            let ok = s != "trash_error";
            let (class, icon, role) = if ok {
                ("alert-ok", CHECK_CIRCLE_ICON_SVG, "status")
            } else {
                ("alert-err", ALERT_ICON_SVG, "alert")
            };
            format!(
                "<div class=\"alert {class}\" role=\"{role}\">{icon}<span>{}</span>\
                   <button type=\"button\" class=\"icon-btn\" onclick=\"this.parentElement.remove()\" aria-label=\"{}\">&times;</button>\
                 </div>\
                 <script>(function(){{var u=new URL(location.href);u.searchParams.delete('status');history.replaceState(null,'',u.pathname+u.search+u.hash);}})();</script>",
                browser_text(lang, &format!("st_{s}")),
                b("close"),
            )
        }
        _ => String::new(),
    };

    let mut rows = String::new();
    for e in entries {
        let name = html_escape(&e.name);
        let icon = if e.kind == "directory" { FOLDER_ICON_SVG.to_string() } else { type_icon(&e.name, false) };
        let (parent, _) = match e.original_path.rfind('/') {
            Some(0) | None => ("/".to_string(), ()),
            Some(i) => (e.original_path[..i].to_string(), ()),
        };
        let location = format_display_path(&parent, spaces);
        let location = if parent == "/" { b("personal_files").to_string() } else { location };
        let days_left = ((e.deleted_at + 30 * 86_400 - now) as f64 / 86_400.0).ceil() as i64;
        let expires = if days_left <= 1 {
            b("expires_soon").to_string()
        } else {
            b("expires_in").replace("{n}", &days_left.to_string())
        };
        let size = if e.kind == "directory" && e.size == 0 { "–".to_string() } else { format_size(e.size) };
        let id = html_escape(&e.id);
        rows.push_str(&format!(
            "<div class=\"t-row\">\
               <div class=\"t-name\"><span class=\"f-icon\">{icon}</span>\
                 <span class=\"f-text\"><span class=\"f-title\">{name}</span><span class=\"t-sub\">{location}</span></span></div>\
               <div class=\"t-meta\" title=\"{exact}\">{deleted}<span class=\"t-sub\">{expires}</span></div>\
               <div class=\"t-size\">{size}</div>\
               <div class=\"t-actions\">\
                 <form method=\"post\" action=\"/actions/trash/restore\"><input type=\"hidden\" name=\"id\" value=\"{id}\"/>\
                   <button type=\"submit\" class=\"btn-outline btn-sm\">{RESTORE_ICON_SVG}<span>{restore}</span></button></form>\
                 <button type=\"button\" class=\"icon-btn danger\" data-purge=\"{id}\" data-name=\"{name}\" title=\"{forever}\" aria-label=\"{forever}: {name}\">{DELETE_ICON_SVG}</button>\
               </div>\
             </div>",
            exact = format_mtime(e.deleted_at, lang),
            deleted = relative_time(e.deleted_at, lang, a),
            restore = b("restore"),
            forever = b("delete_forever"),
        ));
    }

    let list = if entries.is_empty() {
        format!(
            "<div class=\"fb-empty\"><div class=\"fb-empty-icon\">{TRASH_NAV_ICON_SVG}</div><h3>{}</h3><p>{}</p></div>",
            b("trash_empty_title"),
            b("trash_empty_text")
        )
    } else {
        format!(
            "<div class=\"t-list\">\
               <div class=\"t-row t-head\"><div>{}</div><div>{}</div><div>{}</div><div></div></div>{rows}\
             </div>",
            b("sort_name"),
            b("deleted_at"),
            b("size"),
        )
    };
    let empty_btn = if entries.is_empty() {
        String::new()
    } else {
        format!(
            "<button type=\"button\" class=\"btn-danger\" id=\"empty-trash\">{DELETE_ICON_SVG}<span>{}</span></button>",
            b("empty_trash")
        )
    };

    let body = format!(
        "<div class=\"trash-page\">\
           <div class=\"page-head\">\
             <div><h1 class=\"breadcrumbs\">{title}</h1><p class=\"muted page-sub\">{intro}</p></div>\
             {empty_btn}\
           </div>\
           {alert}{list}\
         </div>\
         <div id=\"confirm-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)this.classList.remove('open')\">\
           <div class=\"modal-card\" role=\"alertdialog\" aria-modal=\"true\" aria-labelledby=\"confirm-title\" aria-describedby=\"confirm-text\">\
             <h3 id=\"confirm-title\" style=\"margin-top:0\"></h3>\
             <p id=\"confirm-text\" class=\"modal-desc\"></p>\
             <form id=\"confirm-form\" method=\"post\">\
               <input type=\"hidden\" name=\"id\" id=\"confirm-id\"/>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"document.getElementById('confirm-modal').classList.remove('open')\">{cancel}</button>\
                 <button type=\"submit\" class=\"btn-danger\" id=\"confirm-go\"></button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <script>(function(){{\
           var T={texts};\
           var m=document.getElementById('confirm-modal');\
           function ask(title,text,action,id,go){{\
             document.getElementById('confirm-title').textContent=title;\
             document.getElementById('confirm-text').textContent=text;\
             document.getElementById('confirm-form').action=action;\
             document.getElementById('confirm-id').value=id||'';\
             document.getElementById('confirm-go').textContent=go;\
             m.classList.add('open');\
             document.getElementById('confirm-go').focus();\
           }}\
           document.addEventListener('click',function(e){{\
             var p=e.target.closest('[data-purge]');\
             if(p){{ask(T.confirm_purge_title,T.confirm_purge_text.replace('{{name}}',p.dataset.name),'/actions/trash/purge',p.dataset.purge,T.delete_forever);}}\
             if(e.target.closest('#empty-trash')){{ask(T.confirm_empty_title,T.confirm_empty_text.replace('{{n}}','{count}'),'/actions/trash/empty','',T.empty_trash);}}\
           }});\
           document.addEventListener('keydown',function(e){{if(e.key==='Escape')m.classList.remove('open');}});\
         }})();</script>",
        title = b("trash"),
        intro = b("trash_intro"),
        cancel = txt.cancel_btn,
        texts = browser_texts_json(lang).replace("</", "<\\/"),
        count = entries.len(),
    );
    shell_page(b("trash"), Some(me), spaces, lang, "trash", &body)
}

pub(super) const BROWSER_CSS: &str = include_str!("browser.css");
const BROWSER_JS: &str = include_str!("browser.js");
