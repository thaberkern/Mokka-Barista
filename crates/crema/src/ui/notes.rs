use mokkabarista_core::notes::{NoteDetail, NoteFoldersOverview, NoteSummary};

use crate::{
    i18n::Lang,
    ui::{format_mtime, html_escape, icons::icon},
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

fn tr(lang: Lang, de: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::De => de,
        Lang::En => en,
    }
}

/// Note titles come from the first line; drop Markdown heading marks for display.
pub fn display_title(raw: &str) -> String {
    let t = raw.trim_start_matches(|c: char| c == '#' || c.is_whitespace()).trim_end();
    if t.is_empty() { raw.trim().to_string() } else { t.to_string() }
}

enum ListKind {
    Ul,
    Ol,
    Check,
}

/// Strictly XSS-safe server-side Markdown renderer (initial preview; `notes.js` renders the same subset live).
/// Escapes all raw HTML and permits only `http://`, `https://`, `mailto:`, and `/api/notes/assets/` links/images.
pub fn render_safe_markdown(md: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    let mut code_buf = String::new();
    let mut list: Option<ListKind> = None;
    let close_list = |out: &mut String, list: &mut Option<ListKind>| {
        match list.take() {
            Some(ListKind::Ol) => out.push_str("</ol>"),
            Some(_) => out.push_str("</ul>"),
            None => {}
        }
    };
    for line in md.lines() {
        if line.trim().starts_with("```") {
            if !in_code {
                close_list(&mut out, &mut list);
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
        let (kind, item) = if let Some(rest) = trimmed.strip_prefix("- [ ] ").or_else(|| trimmed.strip_prefix("* [ ] ")) {
            (Some(ListKind::Check), Some(("", rest)))
        } else if let Some(rest) = ["- [x] ", "- [X] ", "* [x] ", "* [X] "].iter().find_map(|p| trimmed.strip_prefix(p)) {
            (Some(ListKind::Check), Some((" checked", rest)))
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            (Some(ListKind::Ul), Some(("", rest)))
        } else if let Some(rest) = ordered_item(trimmed) {
            (Some(ListKind::Ol), Some(("", rest)))
        } else {
            (None, None)
        };
        if let (Some(kind), Some((checked, rest))) = (kind, item) {
            let same = matches!(
                (&list, &kind),
                (Some(ListKind::Ul), ListKind::Ul) | (Some(ListKind::Ol), ListKind::Ol) | (Some(ListKind::Check), ListKind::Check)
            );
            if !same {
                close_list(&mut out, &mut list);
                out.push_str(match kind {
                    ListKind::Ul => "<ul>",
                    ListKind::Ol => "<ol>",
                    ListKind::Check => "<ul class=\"checklist\">",
                });
                list = Some(kind);
            }
            if matches!(list, Some(ListKind::Check)) {
                out.push_str(&format!(
                    "<li class=\"check-item\"><input type=\"checkbox\"{checked} disabled/><span>{}</span></li>",
                    render_inline(rest)
                ));
            } else {
                out.push_str(&format!("<li>{}</li>", render_inline(rest)));
            }
            continue;
        }
        close_list(&mut out, &mut list);
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#### ") {
            out.push_str(&format!("<h4>{}</h4>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("### ") {
            out.push_str(&format!("<h3>{}</h3>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            out.push_str(&format!("<h2>{}</h2>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            out.push_str(&format!("<h1>{}</h1>", render_inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("> ").or_else(|| (trimmed == ">").then_some("")) {
            out.push_str(&format!("<blockquote>{}</blockquote>", render_inline(rest)));
        } else if trimmed == "---" || trimmed == "***" {
            out.push_str("<hr/>");
        } else {
            out.push_str(&format!("<p>{}</p>", render_inline(trimmed)));
        }
    }
    if in_code {
        out.push_str(&format!("<pre><code>{}</code></pre>", html_escape(&code_buf)));
    }
    close_list(&mut out, &mut list);
    out
}

fn ordered_item(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    line[digits..].strip_prefix(". ")
}

/// Parses `[label](url)` at the start of `s`; returns (label, url, consumed bytes).
fn parse_link(s: &str) -> Option<(&str, &str, usize)> {
    let close_br = s.find("](")?;
    let label = &s[1..close_br];
    if label.contains('[') {
        return None;
    }
    let url_part = &s[close_br + 2..];
    let close_par = url_part.find(')')?;
    Some((label, &url_part[..close_par], close_br + 2 + close_par + 1))
}

fn render_inline(raw: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < raw.len() {
        let rest = &raw[i..];
        if rest.starts_with("![") {
            if let Some((alt, url, used)) = parse_link(&rest[1..]) {
                if is_safe_note_url(url) {
                    out.push_str(&format!("<img src=\"{}\" alt=\"{}\" loading=\"lazy\"/>", html_escape(url.trim()), html_escape(alt)));
                }
                i += 1 + used;
                continue;
            }
        } else if rest.starts_with('[') {
            if let Some((label, url, used)) = parse_link(rest) {
                if is_safe_note_url(url) {
                    out.push_str(&format!(
                        "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                        html_escape(url.trim()),
                        html_escape(label)
                    ));
                } else {
                    out.push_str(&html_escape(label));
                }
                i += used;
                continue;
            }
        } else if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`').filter(|e| *e > 0) {
                out.push_str(&format!("<code>{}</code>", html_escape(&after[..end])));
                i += end + 2;
                continue;
            }
        } else if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**").filter(|e| *e > 0) {
                out.push_str(&format!("<strong>{}</strong>", render_inline(&after[..end])));
                i += end + 4;
                continue;
            }
        } else if let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*').filter(|e| *e > 0 && !after.starts_with(' '))
        {
            out.push_str(&format!("<em>{}</em>", render_inline(&after[..end])));
            i += end + 2;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push_str(&html_escape(&ch.to_string()));
        i += ch.len_utf8();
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
    let c = &overview.counts;
    let smart = |key: &str, ic: &str, label: &str, count: u64| {
        let act = if active_folder_id.is_none() && active_tag.is_empty() && active_view.unwrap_or("all") == key {
            " active"
        } else {
            ""
        };
        let badge = if count > 0 { format!("<span class=\"tasks-badge\">{count}</span>") } else { String::new() };
        format!(
            "<a class=\"nav-item{act}\" href=\"/notes?view={key}\">{}<span class=\"nav-text\">{label}</span>{badge}</a>",
            icon(ic)
        )
    };

    let mut folders_html = String::new();
    for f in &overview.folders {
        let act = if active_folder_id == Some(f.id.as_str()) { " active" } else { "" };
        let badge = if f.note_count > 0 {
            format!("<span class=\"tasks-badge\">{}</span>", f.note_count)
        } else {
            String::new()
        };
        let ic = if f.access == "owner" { icon("folder") } else { icon("users") };
        folders_html.push_str(&format!(
            "<a class=\"nav-item{act}\" href=\"/notes/folder/{}\">{ic}<span class=\"nav-text\">{}</span>{badge}</a>",
            urlencoding::encode(&f.id),
            html_escape(&f.name)
        ));
    }
    if folders_html.is_empty() {
        folders_html = format!("<div class=\"nav-empty\">{}</div>", tr(lang, "Noch keine Ordner", "No folders yet"));
    }

    let tags_html: String = overview
        .tags
        .iter()
        .map(|t| {
            let act = if t.tag.eq_ignore_ascii_case(active_tag) { " active" } else { "" };
            format!(
                "<a class=\"nav-item{act}\" href=\"/notes?tag={}\">{}<span class=\"nav-text\">{}</span><span class=\"tasks-badge\">{}</span></a>",
                urlencoding::encode(&t.tag),
                icon("hash"),
                html_escape(&t.tag),
                t.count
            )
        })
        .collect();
    let tags_block = if tags_html.is_empty() {
        String::new()
    } else {
        format!("<hr class=\"nav-sep\"/><div class=\"nav-label\">Tags</div>{tags_html}")
    };
    let new_folder = tr(lang, "Neuer Ordner", "New folder");

    format!(
        "{}{}{}{}\
         <hr class=\"nav-sep\"/>\
         <div class=\"nav-label nav-label-row\"><span>{}</span>\
           <button type=\"button\" class=\"icon-btn nav-add\" onclick=\"notesOpenNewFolder()\" title=\"{new_folder}\" aria-label=\"{new_folder}\">{}</button>\
         </div>\
         {folders_html}\
         {tags_block}",
        smart("all", "notebook", tr(lang, "Alle Notizen", "All notes"), c.all),
        smart("pinned", "pin", tr(lang, "Angepinnt", "Pinned"), c.pinned),
        smart("shared", "users", tr(lang, "Mit mir geteilt", "Shared with me"), c.shared),
        smart("trash", "trash", tr(lang, "Zuletzt gelöscht", "Recently deleted"), c.trash),
        tr(lang, "Ordner", "Folders"),
        icon("plus"),
    )
}

pub fn render_notes_main(
    overview: &NoteFoldersOverview,
    notes: &[NoteSummary],
    active_note: Option<&NoteDetail>,
    active_view: Option<&str>,
    active_folder_id: Option<&str>,
    lang: Lang,
) -> String {
    let t = |de, en| tr(lang, de, en);
    let l_share = t("Teilen", "Share");
    let l_save = t("Speichern", "Save");
    let l_cancel = t("Abbrechen", "Cancel");

    let list_title = if let Some(fid) = active_folder_id {
        overview
            .folders
            .iter()
            .find(|f| f.id == fid)
            .map(|f| html_escape(&f.name))
            .unwrap_or_else(|| t("Ordner", "Folder").to_string())
    } else {
        match active_view.unwrap_or("all") {
            "pinned" => t("Angepinnt", "Pinned"),
            "shared" => t("Mit mir geteilt", "Shared with me"),
            "trash" => t("Zuletzt gelöscht", "Recently deleted"),
            _ => t("Alle Notizen", "All notes"),
        }
        .to_string()
    };
    let in_trash_view = active_folder_id.is_none() && active_view == Some("trash");
    let new_folder_arg = active_folder_id
        .map(|f| format!("'{}'", html_escape(f)))
        .unwrap_or_else(|| "null".to_string());

    let mut cards = String::new();
    for n in notes {
        let act = if active_note.map(|a| a.summary.id.as_str()) == Some(n.id.as_str()) { " active" } else { "" };
        let pin_ic = if n.pinned { format!("<span class=\"note-pin\">{}</span>", icon("pin")) } else { String::new() };
        let tags_s: String = n.tags.iter().take(3).map(|tg| format!("<span>#{}</span>", html_escape(tg))).collect();
        let title = display_title(&n.title);
        let title = if title.is_empty() { t("Neue Notiz", "New note").to_string() } else { title };
        cards.push_str(&format!(
            "<a class=\"note-card{act}\" href=\"/notes/{}\" data-search=\"{}\">\
               <div class=\"note-card-title\">{pin_ic}<span>{}</span></div>\
               <div class=\"note-card-excerpt\">{}</div>\
               <div class=\"note-card-meta\"><span>{}</span>{tags_s}</div>\
             </a>",
            urlencoding::encode(&n.id),
            html_escape(&format!("{} {} {}", title, n.excerpt, n.tags.join(" ")).to_lowercase()),
            html_escape(&title),
            html_escape(&n.excerpt),
            format_mtime(n.updated_at, lang)
        ));
    }
    let count_txt = match (lang, notes.len()) {
        (Lang::De, 1) => "1 Notiz".to_string(),
        (Lang::De, n) => format!("{n} Notizen"),
        (Lang::En, 1) => "1 note".to_string(),
        (Lang::En, n) => format!("{n} notes"),
    };
    let cards_html = if cards.is_empty() {
        let msg = if in_trash_view {
            t("Der Papierkorb für Notizen ist leer.", "No recently deleted notes.")
        } else {
            t("Noch keine Notizen hier.", "No notes here yet.")
        };
        format!("<div class=\"notes-empty\"><span class=\"icon-tile\">{}</span><p>{msg}</p></div>", icon("notes"))
    } else {
        format!(
            "{cards}<div class=\"notes-empty notes-nomatch\" hidden><p>{}</p></div>",
            t("Keine Notiz passt zur Suche.", "No note matches your search.")
        )
    };

    let editor_html = if let Some(detail) = active_note {
        render_editor(overview, detail, lang)
    } else {
        format!(
            "<div class=\"notes-placeholder\"><span class=\"icon-tile\">{}</span><h3>{}</h3><p>{}</p>{}</div>",
            icon("notes"),
            t("Keine Notiz geöffnet", "No note open"),
            t("Wähle links eine Notiz aus oder lege eine neue an.", "Pick a note on the left or start a new one."),
            if in_trash_view {
                String::new()
            } else {
                format!(
                    "<button type=\"button\" class=\"btn-primary\" onclick=\"notesNewNote({new_folder_arg})\">{}<span>{}</span></button>",
                    icon("plus"),
                    t("Neue Notiz", "New note")
                )
            }
        )
    };

    let has_active_cls = if active_note.is_some() { " has-active" } else { "" };
    let folder_menu = match active_folder_id {
        Some(fid) if overview.folders.iter().any(|f| f.id == fid && f.access == "owner") => {
            let f = html_escape(fid);
            format!(
                "<div class=\"menu-wrap\">\
                   <button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" title=\"{more}\" aria-label=\"{more}\" aria-haspopup=\"true\">{}</button>\
                   <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
                     <button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"notesOpenShare('folder','{f}')\">{}<span>{}</span></button>\
                     <div class=\"menu-sep\"></div>\
                     <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\" onclick=\"notesDeleteFolder('{f}')\">{}<span>{}</span></button>\
                   </div>\
                 </div>",
                icon("more"),
                icon("share"),
                t("Ordner teilen", "Share folder"),
                icon("trash"),
                t("Ordner löschen", "Delete folder"),
                more = t("Ordner-Aktionen", "Folder actions"),
            )
        }
        _ => String::new(),
    };
    let new_btn = if in_trash_view {
        String::new()
    } else {
        let l = t("Neue Notiz", "New note");
        format!(
            "<button type=\"button\" class=\"btn-primary btn-sm notes-new\" onclick=\"notesNewNote({new_folder_arg})\" title=\"{l}\">{}<span>{}</span></button>",
            icon("plus"),
            t("Neu", "New")
        )
    };
    let search = if notes.len() > 1 {
        format!(
            "<label class=\"notes-search\">{}<input type=\"search\" id=\"notes-search\" placeholder=\"{}\" aria-label=\"{}\"/></label>",
            icon("search"),
            t("Notizen durchsuchen…", "Search notes…"),
            t("Notizen durchsuchen", "Search notes")
        )
    } else {
        String::new()
    };

    let (l_read, l_write) = (t("Lesen", "Read"), t("Bearbeiten", "Edit"));
    let modals = format!(
        "<div class=\"modal-backdrop\" id=\"m-note-folder\" onclick=\"if(event.target===this)notesCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{}</h3>\
             <form onsubmit=\"notesCreateFolder(event)\" style=\"display:flex;flex-direction:column;gap:.7rem\">\
               <div class=\"field\"><label for=\"nf-name\">{}</label><input type=\"text\" id=\"nf-name\" maxlength=\"100\" required/></div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"notesCloseModals()\">{l_cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{l_save}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-note-share\" onclick=\"if(event.target===this)notesCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_share}</h3>\
             <form onsubmit=\"notesAddShare(event)\" class=\"share-add-row\">\
               <input type=\"hidden\" id=\"ns-kind\"/><input type=\"hidden\" id=\"ns-id\"/>\
               <select id=\"ns-target\" aria-label=\"{}\"></select>\
               <select id=\"ns-perm\"><option value=\"read\">{l_read}</option><option value=\"write\">{l_write}</option></select>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{l_share}</button>\
             </form>\
             <div id=\"ns-shares-list\" class=\"share-list\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"notesCloseModals()\">{}</button></div>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-note-export\" onclick=\"if(event.target===this)notesCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{}</h3>\
             <form onsubmit=\"notesSubmitExport(event)\" style=\"display:flex;flex-direction:column;gap:.7rem\">\
               <div class=\"field\"><label for=\"ne-export-path\">{}</label><input type=\"text\" id=\"ne-export-path\" required/>\
                 <p class=\"hint\">{}</p></div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"notesCloseModals()\">{l_cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{}</button>\
               </div>\
             </form>\
           </div>\
         </div>",
        t("Neuer Ordner", "New folder"),
        t("Name", "Name"),
        t("Person oder Gruppe", "Person or group"),
        t("Fertig", "Done"),
        t("Als Datei speichern", "Save as file"),
        t("Pfad in Dateien", "Path in Files"),
        t(
            "Die Notiz wird als Markdown-Datei gespeichert. Der Ordner muss existieren.",
            "The note is saved as a Markdown file. The folder must exist."
        ),
        t("Speichern", "Save"),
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
               <div class=\"notes-list-title\"><h2>{list_title}</h2><span class=\"muted\">{count_txt}</span></div>\
               <div class=\"notes-list-actions\">{folder_menu}{new_btn}</div>\
             </div>\
             {search}\
             <div class=\"notes-cards\" id=\"notes-cards\">{cards_html}</div>\
           </section>\
           <section class=\"notes-editor-pane\">{editor_html}</section>\
         </div>\
         {modals}\
         <script>window.NOTES_INIT={init_json};</script>\
         <script>{NOTES_JS}</script>"
    )
}

fn render_editor(overview: &NoteFoldersOverview, detail: &NoteDetail, lang: Lang) -> String {
    let t = |de, en| tr(lang, de, en);
    let s = &detail.summary;
    let nid = html_escape(&s.id);
    let back = format!(
        "<a class=\"icon-btn notes-back-btn\" href=\"/notes\" title=\"{0}\" aria-label=\"{0}\">{1}</a>",
        t("Zur Liste", "Back to list"),
        icon("arrow-left")
    );

    if s.deleted_at.is_some() {
        return format!(
            "<div class=\"notes-editor-bar\">{back}\
               <span class=\"notes-bar-note\">{}{}</span>\
               <span class=\"notes-bar-spacer\"></span>\
               <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"notesRestore('{nid}')\">{}<span>{}</span></button>\
               <button type=\"button\" class=\"btn-danger btn-sm\" onclick=\"notesPurge('{nid}')\">{}<span>{}</span></button>\
             </div>\
             <div class=\"notes-workspace mode-preview\" id=\"ne-workspace\">\
               <textarea id=\"ne-content\" class=\"notes-textarea\" readonly>{}</textarea>\
               <div id=\"ne-preview\" class=\"notes-preview\">{}</div>\
             </div>",
            icon("trash"),
            t("Diese Notiz liegt im Papierkorb.", "This note is in Recently deleted."),
            icon("restore"),
            t("Wiederherstellen", "Restore"),
            icon("trash"),
            t("Endgültig löschen", "Delete forever"),
            html_escape(&detail.content),
            render_safe_markdown(&detail.content)
        );
    }

    let can_write = s.access == "owner" || s.access == "write";
    let readonly_attr = if can_write { "" } else { " readonly" };
    let mode_btn = |mode: &str, ic: &str, label: &str| {
        format!(
            "<button type=\"button\" class=\"seg-btn\" data-mode=\"{mode}\" onclick=\"notesSetMode('{mode}')\" title=\"{label}\" aria-label=\"{label}\">{}</button>",
            icon(ic)
        )
    };
    let modes = if can_write {
        format!(
            "<div class=\"seg\" role=\"group\" aria-label=\"{}\">{}{}{}</div>",
            t("Ansicht", "View"),
            mode_btn("edit", "pencil", t("Bearbeiten", "Edit")),
            mode_btn("split", "split", t("Bearbeiten und Vorschau", "Edit and preview")),
            mode_btn("preview", "eye", t("Vorschau", "Preview"))
        )
    } else {
        format!("<span class=\"notes-bar-note\">{}{}</span>", icon("eye"), t("Nur lesen", "Read only"))
    };

    let folder_select = if can_write {
        let mut opts = format!("<option value=\"\">{}</option>", t("Ohne Ordner", "No folder"));
        for f in &overview.folders {
            if f.access == "owner" || f.access == "write" {
                let sel = if s.folder_id.as_deref() == Some(f.id.as_str()) { " selected" } else { "" };
                opts.push_str(&format!("<option value=\"{}\"{sel}>{}</option>", html_escape(&f.id), html_escape(&f.name)));
            }
        }
        format!(
            "<label class=\"notes-folder\" title=\"{0}\">{1}<select id=\"ne-folder\" onchange=\"notesScheduleSave()\" aria-label=\"{0}\">{opts}</select></label>",
            t("Ordner", "Folder"),
            icon("folder")
        )
    } else {
        String::new()
    };
    let pin_btn = if can_write {
        let (cls, label) = if s.pinned {
            (" active", t("Nicht mehr anpinnen", "Unpin"))
        } else {
            ("", t("Anpinnen", "Pin"))
        };
        format!(
            "<button type=\"button\" class=\"icon-btn{cls}\" onclick=\"notesTogglePin()\" title=\"{label}\" aria-label=\"{label}\" aria-pressed=\"{}\">{}</button>",
            s.pinned,
            icon("pin")
        )
    } else {
        String::new()
    };
    let share_btn = if s.access == "owner" {
        format!(
            "<button type=\"button\" class=\"icon-btn\" onclick=\"notesOpenShare('note','{nid}')\" title=\"{0}\" aria-label=\"{0}\">{1}</button>",
            t("Teilen", "Share"),
            icon("share")
        )
    } else {
        String::new()
    };
    let delete_item = if can_write {
        format!(
            "<div class=\"menu-sep\"></div>\
             <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\" onclick=\"notesTrash()\">{}<span>{}</span></button>",
            icon("trash"),
            t("Löschen", "Delete")
        )
    } else {
        String::new()
    };
    let more_menu = format!(
        "<div class=\"menu-wrap\">\
           <button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" title=\"{more}\" aria-label=\"{more}\" aria-haspopup=\"true\">{}</button>\
           <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
             <button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"notesDownloadMd()\">{}<span>{}</span></button>\
             <button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"notesExportDrive()\">{}<span>{}</span></button>\
             {delete_item}\
           </div>\
         </div>",
        icon("more"),
        icon("download"),
        t("Als .md herunterladen", "Download as .md"),
        icon("folder-up"),
        t("In Dateien speichern", "Save to Files"),
        more = t("Weitere Aktionen", "More actions"),
    );

    let fmt_btn = |ic: &str, label: &str, call: &str| {
        format!("<button type=\"button\" onclick=\"{call}\" title=\"{label}\" aria-label=\"{label}\">{}</button>", icon(ic))
    };
    let toolbar = if can_write {
        format!(
            "<div class=\"notes-toolbar\" role=\"toolbar\" aria-label=\"{}\">{}{}<span class=\"tb-sep\"></span>{}{}{}<span class=\"tb-sep\"></span>{}{}<span class=\"tb-sep\"></span>{}{}\
               <input type=\"file\" id=\"ne-img-input\" accept=\"image/png,image/jpeg,image/webp,image/gif\" hidden onchange=\"notesOnImageSelected(this)\"/>\
             </div>",
            t("Formatierung", "Formatting"),
            fmt_btn("h1", t("Überschrift 1", "Heading 1"), "notesInsert('# ','')"),
            fmt_btn("h2", t("Überschrift 2", "Heading 2"), "notesInsert('## ','')"),
            fmt_btn("bold", t("Fett", "Bold"), "notesInsert('**','**')"),
            fmt_btn("italic", t("Kursiv", "Italic"), "notesInsert('*','*')"),
            fmt_btn("code", "Code", "notesInsert('`','`')"),
            fmt_btn("list", t("Aufzählung", "Bulleted list"), "notesInsert('- ','')"),
            fmt_btn("checklist", t("Checkliste", "Checklist"), "notesInsert('- [ ] ','')"),
            fmt_btn("link", "Link", "notesInsert('[','](https://)')"),
            fmt_btn("image", t("Bild einfügen", "Insert image"), "notesPickImage()"),
        )
    } else {
        String::new()
    };
    let initial_mode = if can_write { "split" } else { "preview" };

    format!(
        "<div class=\"notes-editor-bar\">\
           {back}{folder_select}{modes}\
           <span class=\"notes-bar-spacer\"></span>\
           <span id=\"ne-status\" class=\"notes-status\" aria-live=\"polite\"></span>\
           {pin_btn}{share_btn}{more_menu}\
         </div>\
         <div class=\"notes-conflict\" id=\"ne-conflict\">\
           <span>{}</span>\
           <div style=\"display:flex;gap:.35rem\">\
             <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"window.location.reload()\">{}</button>\
             <button type=\"button\" class=\"btn-primary btn-sm\" onclick=\"notesSaveAsCopy()\">{}</button>\
           </div>\
         </div>\
         {toolbar}\
         <div class=\"notes-workspace mode-{initial_mode}\" id=\"ne-workspace\" data-default-mode=\"{initial_mode}\">\
           <textarea id=\"ne-content\" class=\"notes-textarea\"{readonly_attr} oninput=\"notesScheduleSave()\" aria-label=\"{}\" placeholder=\"{}\">{}</textarea>\
           <div id=\"ne-preview\" class=\"notes-preview\">{}</div>\
         </div>",
        t("Konflikt: Diese Notiz wurde zwischenzeitlich anderweitig geändert.", "Conflict: This note was modified elsewhere."),
        t("Neu laden", "Reload"),
        t("Als Kopie speichern", "Save as copy"),
        t("Notiztext", "Note text"),
        t("# Titel\n\nLos geht's …", "# Title\n\nStart writing …"),
        html_escape(&detail.content),
        render_safe_markdown(&detail.content)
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

    #[test]
    fn markdown_preview_renders_lists_and_inline_marks() {
        let html = render_safe_markdown("# T\n\n- 18 g\n- 36 g\n\n1. eins\n2. zwei\n- [x] fertig\n**fett** und *kursiv* und `<code>`");
        assert!(html.contains("<ul><li>18 g</li><li>36 g</li></ul>"));
        assert!(html.contains("<ol><li>eins</li><li>zwei</li></ol>"));
        assert!(html.contains("<ul class=\"checklist\"><li class=\"check-item\"><input type=\"checkbox\" checked disabled/><span>fertig</span></li></ul>"));
        assert!(html.contains("<strong>fett</strong> und <em>kursiv</em> und <code>&lt;code&gt;</code>"));
        assert!(!html.contains("<p>- "));
    }

    #[test]
    fn note_titles_drop_heading_marks() {
        assert_eq!(display_title("# Espresso"), "Espresso");
        assert_eq!(display_title("## # Rezept"), "Rezept");
        assert_eq!(display_title("Plain"), "Plain");
    }
}
