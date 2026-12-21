use mokkabarista_core::notes::{NoteDetail, NoteFoldersOverview, NoteSummary};

use crate::{
    i18n::Lang,
    ui::{format_mtime, html_escape},
};

pub const NOTES_CSS: &str = include_str!("notes.css");
pub const NOTES_JS: &str = include_str!("notes.js");

fn is_safe_note_url(url: &str) -> bool {
    let t = url.trim();
    (t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("mailto:")
        || t.starts_with("/api/notes/assets/"))
        && !t.chars().any(|c| c.is_control())
}

/// Strictly XSS-safe server-side Markdown renderer for initial preview & testing.
/// Escapes all raw HTML and permits only `http://`, `https://`, `mailto:`, and `/api/notes/assets/` links/images.
pub fn render_safe_markdown(md: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    let mut code_buf = String::new();
    for line in md.lines() {
        if line.trim().starts_with("```") {
            if !in_code {
                in_code = true;
                code_buf.clear();
            } else {
                in_code = false;
                out.push_str(&format!("<pre><code>{}</code></pre>", html_escape(&code_buf)));
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push_str("<br/>");
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            out.push_str(&format!("<h3>{}</h3>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            out.push_str(&format!("<h2>{}</h2>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            out.push_str(&format!("<h1>{}</h1>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            out.push_str(&format!(
                "<div class=\"check-item\"><input type=\"checkbox\" disabled/><span>{}</span></div>",
                render_inline(rest)
            ));
        } else if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
            out.push_str(&format!(
                "<div class=\"check-item\"><input type=\"checkbox\" checked disabled/><span>{}</span></div>",
                render_inline(rest)
            ));
        } else {
            out.push_str(&format!("<p>{}</p>", render_inline(trimmed)));
        }
    }
    if in_code {
        out.push_str(&format!("<pre><code>{}</code></pre>", html_escape(&code_buf)));
    }
    out
}

fn render_inline(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while !rest.is_empty() {
        if let Some(idx) = rest.find('[') {
            if idx > 0 {
                out.push_str(&html_escape(&rest[..idx]));
            }
            let after = &rest[idx..];
            if let Some(close_br) = after.find("](") {
                let label = &after[1..close_br];
                let url_part = &after[close_br + 2..];
                if let Some(close_par) = url_part.find(')') {
                    let url = &url_part[..close_par];
                    if is_safe_note_url(url) {
                        out.push_str(&format!(
                            "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                            html_escape(url),
                            html_escape(label)
                        ));
                    } else {
                        out.push_str(&html_escape(label));
                    }
                    rest = &url_part[close_par + 1..];
                    continue;
                }
            }
            out.push('[');
            rest = &after[1..];
        } else {
            out.push_str(&html_escape(rest));
            break;
        }
    }
    out
}

pub fn render_notes_sidebar(
    overview: &NoteFoldersOverview,
    active_view: Option<&str>,
    active_folder_id: Option<&str>,
    active_tag: &str,
    lang: Lang,
) -> String {
    let (l_all, l_pinned, l_shared, l_trash, l_folders, l_new_folder, l_tags) = match lang {
        Lang::De => (
            "Alle Notizen",
            "Angepinnt",
            "Mit mir geteilt",
            "Zuletzt gelöscht",
            "Ordner",
            "+ Neuer Ordner",
            "Tags",
        ),
        Lang::En => (
            "All Notes",
            "Pinned",
            "Shared with me",
            "Recently Deleted",
            "Folders",
            "+ New folder",
            "Tags",
        ),
    };
    let c = &overview.counts;
    let smart = |key: &str, label: &str, count: u64| {
        let act = if active_folder_id.is_none() && active_tag.is_empty() && active_view == Some(key) {
            " active"
        } else {
            ""
        };
        let badge = if count > 0 {
            format!("<span class=\"tasks-badge\" style=\"margin-left:auto\">{count}</span>")
        } else {
            String::new()
        };
        format!("<a class=\"nav-item{act}\" href=\"/notes?view={key}\"><span>{label}</span>{badge}</a>")
    };

    let mut folders_html = String::new();
    for f in &overview.folders {
        let act = if active_folder_id == Some(f.id.as_str()) { " active" } else { "" };
        let href = format!("/notes/folder/{}", urlencoding::encode(&f.id));
        let badge = if f.note_count > 0 {
            format!("<span class=\"tasks-badge\" style=\"margin-left:auto\">{}</span>", f.note_count)
        } else {
            String::new()
        };
        folders_html.push_str(&format!(
            "<a class=\"nav-item{act}\" href=\"{href}\"><span>📁 {}</span>{badge}</a>",
            html_escape(&f.name)
        ));
    }

    let mut tags_html = String::new();
    for t in &overview.tags {
        let act = if t.tag.eq_ignore_ascii_case(active_tag) { " active" } else { "" };
        let href = format!("/notes?tag={}", urlencoding::encode(&t.tag));
        tags_html.push_str(&format!(
            "<a class=\"nav-item{act}\" href=\"{href}\"><span>#{}</span><span class=\"tasks-badge\" style=\"margin-left:auto\">{}</span></a>",
            html_escape(&t.tag),
            t.count
        ));
    }
    let tags_block = if tags_html.is_empty() {
        String::new()
    } else {
        format!("<hr class=\"nav-sep\"/><div class=\"nav-label\">{l_tags}</div>{tags_html}")
    };

    format!(
        "{}{}{}{}\
         <hr class=\"nav-sep\"/>\
         <div class=\"nav-label\" style=\"display:flex;align-items:center;justify-content:space-between\">\
           <span>{l_folders}</span>\
           <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesOpenNewFolder()\">{l_new_folder}</button>\
         </div>\
         {folders_html}\
         {tags_block}",
        smart("all", l_all, c.all),
        smart("pinned", l_pinned, c.pinned),
        smart("shared", l_shared, c.shared),
        smart("trash", l_trash, c.trash),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_notes_main(
    overview: &NoteFoldersOverview,
    notes: &[NoteSummary],
    active_note: Option<&NoteDetail>,
    active_view: Option<&str>,
    active_folder_id: Option<&str>,
    lang: Lang,
) -> String {
    let (
        l_new_note,
        l_empty_list,
        l_select_note,
        l_back,
        l_no_folder,
        l_pin,
        l_share,
        l_preview,
        l_edit,
        l_split,
        l_download,
        l_export,
        l_delete,
        l_restore,
        l_purge,
        l_conflict,
        l_reload,
        l_copy,
        l_folder_modal,
        l_share_modal,
        l_save,
        l_cancel,
    ) = match lang {
        Lang::De => (
            "+ Neue Notiz",
            "Keine Notizen in dieser Ansicht.",
            "Wähle eine Notiz aus oder erstelle eine neue.",
            "← Liste",
            "Ohne Ordner",
            "Anpinnen",
            "Teilen",
            "Vorschau",
            "Bearbeiten",
            "Split",
            ".md laden",
            "Nach Dateien",
            "Löschen",
            "Wiederherstellen",
            "Endgültig löschen",
            "Konflikt: Diese Notiz wurde zwischenzeitlich anderweitig geändert.",
            "Neu laden",
            "Als Kopie speichern",
            "Neuer Ordner",
            "Teilen",
            "Speichern",
            "Abbrechen",
        ),
        Lang::En => (
            "+ New note",
            "No notes in this view.",
            "Select a note or create a new one.",
            "← List",
            "No folder",
            "Pin",
            "Share",
            "Preview",
            "Edit",
            "Split",
            "Download .md",
            "Export to Files",
            "Delete",
            "Restore",
            "Delete forever",
            "Conflict: This note was modified elsewhere.",
            "Reload",
            "Save as copy",
            "New folder",
            "Share",
            "Save",
            "Cancel",
        ),
    };

    let list_title = if let Some(fid) = active_folder_id {
        overview
            .folders
            .iter()
            .find(|f| f.id == fid)
            .map(|f| html_escape(&f.name))
            .unwrap_or_else(|| "Folder".to_string())
    } else {
        match (lang, active_view.unwrap_or("all")) {
            (Lang::De, "pinned") => "Angepinnt".to_string(),
            (Lang::De, "shared") => "Mit mir geteilt".to_string(),
            (Lang::De, "trash") => "Zuletzt gelöscht".to_string(),
            (Lang::De, _) => "Alle Notizen".to_string(),
            (Lang::En, "pinned") => "Pinned".to_string(),
            (Lang::En, "shared") => "Shared with me".to_string(),
            (Lang::En, "trash") => "Recently Deleted".to_string(),
            (Lang::En, _) => "All Notes".to_string(),
        }
    };

    let new_folder_arg = active_folder_id
        .map(|f| format!("'{}'", html_escape(f)))
        .unwrap_or_else(|| "null".to_string());

    let mut cards = String::new();
    for n in notes {
        let act = if active_note.map(|a| a.summary.id.as_str()) == Some(n.id.as_str()) {
            " active"
        } else {
            ""
        };
        let pin_ic = if n.pinned { "📌 " } else { "" };
        let href = format!("/notes/{}", urlencoding::encode(&n.id));
        let tags_s: String = n
            .tags
            .iter()
            .take(3)
            .map(|t| format!("<span>#{}</span>", html_escape(t)))
            .collect();
        cards.push_str(&format!(
            "<a class=\"note-card{act}\" href=\"{href}\">\
               <div class=\"note-card-title\">{pin_ic}{}</div>\
               <div class=\"note-card-excerpt\">{}</div>\
               <div class=\"note-card-meta\"><span>{}</span>{tags_s}</div>\
             </a>",
            html_escape(&n.title),
            html_escape(&n.excerpt),
            format_mtime(n.updated_at, lang)
        ));
    }
    if cards.is_empty() {
        cards = format!("<div class=\"tasks-empty\">{l_empty_list}</div>");
    }

    let editor_html = if let Some(detail) = active_note {
        let s = &detail.summary;
        let can_write = (s.access == "owner" || s.access == "write") && s.deleted_at.is_none();
        let readonly_attr = if can_write { "" } else { " readonly" };
        let mut folder_opts = format!("<option value=\"\">{l_no_folder}</option>");
        for f in &overview.folders {
            if f.access == "owner" || f.access == "write" {
                let sel = if s.folder_id.as_deref() == Some(f.id.as_str()) { " selected" } else { "" };
                folder_opts.push_str(&format!(
                    "<option value=\"{}\"{sel}>{}</option>",
                    html_escape(&f.id),
                    html_escape(&f.name)
                ));
            }
        }
        let nid_esc = html_escape(&s.id);
        let action_btns = if s.deleted_at.is_some() {
            format!(
                "<button type=\"button\" class=\"btn-primary btn-sm\" onclick=\"notesRestore('{nid_esc}')\">{l_restore}</button>\
                 <button type=\"button\" class=\"btn-danger btn-sm\" onclick=\"notesPurge('{nid_esc}')\">{l_purge}</button>"
            )
        } else {
            let share_btn = if s.access == "owner" {
                format!("<button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesOpenShare('note','{nid_esc}')\">{l_share}</button>")
            } else {
                String::new()
            };
            let write_btns = if can_write {
                format!(
                    "<select id=\"ne-folder\" onchange=\"notesScheduleSave()\">{folder_opts}</select>\
                     <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesTogglePin()\">{l_pin}</button>\
                     {share_btn}\
                     <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesTrash()\">{l_delete}</button>"
                )
            } else {
                String::new()
            };
            format!(
                "{write_btns}\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesSetMode('preview')\">{l_preview}</button>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesSetMode('edit')\">{l_edit}</button>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesSetMode('split')\">{l_split}</button>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesDownloadMd()\">{l_download}</button>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesExportDrive()\">{l_export}</button>\
                 <span id=\"ne-status\" class=\"hint\" style=\"margin-left:auto\"></span>"
            )
        };
        let toolbar = if can_write {
            "<div class=\"notes-toolbar\">\
               <button type=\"button\" onclick=\"notesInsert('# ','')\">H1</button>\
               <button type=\"button\" onclick=\"notesInsert('## ','')\">H2</button>\
               <button type=\"button\" onclick=\"notesInsert('**','**')\"><strong>B</strong></button>\
               <button type=\"button\" onclick=\"notesInsert('*','*')\"><em>I</em></button>\
               <button type=\"button\" onclick=\"notesInsert('- ','')\">• List</button>\
               <button type=\"button\" onclick=\"notesInsert('- [ ] ','')\">☑ Check</button>\
               <button type=\"button\" onclick=\"notesInsert('`','`')\">Code</button>\
               <button type=\"button\" onclick=\"notesInsert('[','](https://)')\">Link</button>\
               <button type=\"button\" onclick=\"notesPickImage()\">🖼 Img</button>\
               <input type=\"file\" id=\"ne-img-input\" accept=\"image/png,image/jpeg,image/webp,image/gif\" hidden onchange=\"notesOnImageSelected(this)\"/>\
             </div>"
        } else {
            ""
        };
        let initial_preview = render_safe_markdown(&detail.content);
        let initial_mode = if can_write { "mode-split" } else { "mode-preview" };
        format!(
            "<div class=\"notes-editor-bar\">\
               <a class=\"btn-outline btn-sm notes-back-btn\" href=\"/notes\">{l_back}</a>\
               {action_btns}\
             </div>\
             <div class=\"notes-conflict\" id=\"ne-conflict\">\
               <span>{l_conflict}</span>\
               <div style=\"display:flex;gap:.35rem\">\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"window.location.reload()\">{l_reload}</button>\
                 <button type=\"button\" class=\"btn-primary btn-sm\" onclick=\"notesSaveAsCopy()\">{l_copy}</button>\
               </div>\
             </div>\
             {toolbar}\
             <div class=\"notes-workspace {initial_mode}\" id=\"ne-workspace\">\
               <textarea id=\"ne-content\" class=\"notes-textarea\"{readonly_attr} oninput=\"notesScheduleSave()\">{}</textarea>\
               <div id=\"ne-preview\" class=\"notes-preview\">{initial_preview}</div>\
             </div>",
            html_escape(&detail.content)
        )
    } else {
        format!("<div class=\"tasks-empty\" style=\"margin:auto\">{l_select_note}</div>")
    };

    let has_active_cls = if active_note.is_some() { " has-active" } else { "" };
    let folder_actions = if let Some(fid) = active_folder_id {
        if overview.folders.iter().any(|f| f.id == fid && f.access == "owner") {
            let f_esc = html_escape(fid);
            format!(
                "<button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesOpenShare('folder','{f_esc}')\">{l_share}</button>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesDeleteFolder('{f_esc}')\">{l_delete}</button>"
            )
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let modals = format!(
        "<div class=\"modal-backdrop\" id=\"m-note-folder\" onclick=\"if(event.target===this)notesCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_folder_modal}</h3>\
             <form onsubmit=\"notesCreateFolder(event)\" style=\"display:flex;flex-direction:column;gap:.7rem\">\
               <div class=\"field\"><label for=\"nf-name\">Name</label><input type=\"text\" id=\"nf-name\" maxlength=\"100\" required/></div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"notesCloseModals()\">{l_cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{l_save}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-note-share\" onclick=\"if(event.target===this)notesCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_share_modal}</h3>\
             <form onsubmit=\"notesAddShare(event)\" style=\"display:flex;gap:.4rem;align-items:center;margin-bottom:.75rem\">\
               <input type=\"hidden\" id=\"ns-kind\"/><input type=\"hidden\" id=\"ns-id\"/>\
               <select id=\"ns-target\" style=\"flex:1\"></select>\
               <select id=\"ns-perm\"><option value=\"read\">Read</option><option value=\"write\">Write</option></select>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{l_share}</button>\
             </form>\
             <div id=\"ns-shares-list\" style=\"display:flex;flex-direction:column;gap:.3rem\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"notesCloseModals()\">{l_cancel}</button></div>\
           </div>\
         </div>"
    );

    let init_json = serde_json::json!({
        "activeNote": active_note,
        "lang": match lang { Lang::De => "de", Lang::En => "en" },
    })
    .to_string()
    .replace("</", "<\\/");

    format!(
        "<style>{NOTES_CSS}</style>\
         <div class=\"notes-layout{has_active_cls}\">\
           <section class=\"notes-list-pane\">\
             <div class=\"notes-list-head\">\
               <h2>{list_title}</h2>\
               <div style=\"display:flex;gap:.3rem\">\
                 {folder_actions}\
                 <button type=\"button\" class=\"btn-primary btn-sm\" onclick=\"notesNewNote({new_folder_arg})\">{l_new_note}</button>\
               </div>\
             </div>\
             <div class=\"notes-cards\">{cards}</div>\
           </section>\
           <section class=\"notes-editor-pane\">{editor_html}</section>\
         </div>\
         {modals}\
         <script>window.NOTES_INIT={init_json};</script>\
         <script>{NOTES_JS}</script>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_preview_escapes_script_and_blocks_javascript_links() {
        let md = "# Hello\n<script>alert(1)</script>\n[bad](javascript:alert(2))\n[good](https://example.org)";
        let html = render_safe_markdown(md);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains("href=\"https://example.org\""));
    }
}
