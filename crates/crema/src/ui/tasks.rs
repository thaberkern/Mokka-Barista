use mokkabarista_core::tasks::{TaskItem, TaskListsOverview, TaskPriority};

use crate::{
    MeInfo,
    i18n::Lang,
    ui::html_escape,
};

pub const TASKS_CSS: &str = include_str!("tasks.css");
pub const TASKS_JS: &str = include_str!("tasks.js");

/// Escapes all HTML and turns only well-formed `http://` / `https://` URLs into
/// safe `<a target="_blank" rel="noopener noreferrer">` links.
pub fn render_description_with_links(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while !rest.is_empty() {
        let next_http = rest.find("http://");
        let next_https = rest.find("https://");
        let pos = match (next_http, next_https) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(idx) = pos else {
            out.push_str(&html_escape(rest));
            break;
        };
        if idx > 0 {
            out.push_str(&html_escape(&rest[..idx]));
        }
        let after = &rest[idx..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(after.len());
        let mut url = &after[..end];
        // Trim trailing sentence punctuation
        while url.ends_with(['.', ',', ';', ':', ')', ']', '!']) {
            url = &url[..url.len() - 1];
        }
        let url_len = url.len();
        if url_len > "https://".len() || (url.starts_with("http://") && url_len > "http://".len()) {
            let esc = html_escape(url);
            out.push_str(&format!(
                "<a href=\"{esc}\" target=\"_blank\" rel=\"noopener noreferrer\">{esc}</a>"
            ));
        } else {
            out.push_str(&html_escape(url));
        }
        rest = &after[url_len..];
    }
    out
}

fn safe_color(raw: &str) -> &str {
    let hex = raw.strip_prefix('#').unwrap_or("");
    if (hex.len() == 6 || hex.len() == 3) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        raw
    } else {
        "#3EE6B0"
    }
}

pub fn render_tasks_sidebar(
    overview: &TaskListsOverview,
    active_view: Option<&str>,
    active_list_id: Option<&str>,
    lang: Lang,
) -> String {
    let (l_today, l_upcoming, l_overdue, l_assigned, l_all, l_completed, l_my_lists, l_new_list, l_shared, l_read, l_write) =
        match lang {
            Lang::De => (
                "Heute",
                "Demnächst",
                "Überfällig",
                "Mir zugewiesen",
                "Alle",
                "Erledigt",
                "Meine Listen",
                "+ Neue Liste",
                "Mit mir geteilt",
                "Lesen",
                "Bearbeiten",
            ),
            Lang::En => (
                "Today",
                "Upcoming",
                "Overdue",
                "Assigned to me",
                "All",
                "Completed",
                "My Lists",
                "+ New list",
                "Shared with me",
                "Read",
                "Edit",
            ),
        };
    let c = &overview.counts;
    let smart_item = |key: &str, label: &str, count: u64, is_overdue: bool| {
        let act = if active_list_id.is_none() && active_view == Some(key) {
            " active"
        } else {
            ""
        };
        let badge_cls = if is_overdue && count > 0 {
            "tasks-badge overdue"
        } else {
            "tasks-badge"
        };
        let badge = if count > 0 {
            format!("<span class=\"{badge_cls}\">{count}</span>")
        } else {
            String::new()
        };
        format!(
            "<a class=\"nav-item{act}\" href=\"/tasks?view={key}\"><span>{label}</span>{badge}</a>"
        )
    };

    let mut own_html = String::new();
    let mut shared_html = String::new();
    for l in &overview.lists {
        let act = if active_list_id == Some(l.id.as_str()) {
            " active"
        } else {
            ""
        };
        let href = format!("/tasks/list/{}", urlencoding::encode(&l.id));
        let col = safe_color(&l.color);
        let name = html_escape(&l.name);
        let badge = if l.open_count > 0 {
            format!("<span class=\"tasks-badge\">{}</span>", l.open_count)
        } else {
            String::new()
        };
        if l.access == "owner" {
            own_html.push_str(&format!(
                "<div class=\"side-list-row\">\
                   <a class=\"nav-item{act}\" href=\"{href}\"><span class=\"tasks-dot\" style=\"background:{col}\"></span>\
                   <span style=\"overflow:hidden;text-overflow:ellipsis;white-space:nowrap\">{name}</span>{badge}</a>\
                 </div>"
            ));
        } else {
            let hint = if l.access == "write" { l_write } else { l_read };
            shared_html.push_str(&format!(
                "<div class=\"side-list-row\">\
                   <a class=\"nav-item{act}\" href=\"{href}\" title=\"{hint}\"><span class=\"tasks-dot\" style=\"background:{col}\"></span>\
                   <span style=\"overflow:hidden;text-overflow:ellipsis;white-space:nowrap\">{name}</span>{badge}</a>\
                 </div>"
            ));
        }
    }

    let shared_section = if shared_html.is_empty() {
        String::new()
    } else {
        format!("<hr class=\"nav-sep\"/><div class=\"nav-label\">{l_shared}</div>{shared_html}")
    };

    format!(
        "{}{}{}{}{}{}\
         <hr class=\"nav-sep\"/>\
         <div class=\"nav-label\" style=\"display:flex;align-items:center;justify-content:space-between\">\
           <span>{l_my_lists}</span>\
           <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenNewList()\">{l_new_list}</button>\
         </div>\
         {own_html}\
         {shared_section}",
        smart_item("today", l_today, c.today, false),
        smart_item("upcoming", l_upcoming, c.upcoming, false),
        smart_item("overdue", l_overdue, c.overdue, true),
        smart_item("assigned", l_assigned, c.assigned, false),
        smart_item("all", l_all, c.all, false),
        smart_item("completed", l_completed, c.completed, false),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_tasks_main(
    _me: &MeInfo,
    overview: &TaskListsOverview,
    tasks: &[TaskItem],
    all_tags: &[String],
    view: Option<&str>,
    list_id: Option<&str>,
    filter_q: &str,
    filter_tag: &str,
    filter_prio: &str,
    filter_sort: &str,
    show_completed: bool,
    lang: Lang,
) -> String {
    let active_list = list_id.and_then(|lid| overview.lists.iter().find(|l| l.id == lid));
    let title = if let Some(l) = active_list {
        html_escape(&l.name)
    } else {
        match (lang, view.unwrap_or("all")) {
            (Lang::De, "today") => "Heute".to_string(),
            (Lang::De, "upcoming") => "Demnächst (7 Tage)".to_string(),
            (Lang::De, "overdue") => "Überfällig".to_string(),
            (Lang::De, "assigned") => "Mir zugewiesen".to_string(),
            (Lang::De, "completed") => "Erledigt".to_string(),
            (Lang::De, _) => "Alle Aufgaben".to_string(),
            (Lang::En, "today") => "Today".to_string(),
            (Lang::En, "upcoming") => "Upcoming (7 days)".to_string(),
            (Lang::En, "overdue") => "Overdue".to_string(),
            (Lang::En, "assigned") => "Assigned to me".to_string(),
            (Lang::En, "completed") => "Completed".to_string(),
            (Lang::En, _) => "All Tasks".to_string(),
        }
    };

    let (
        l_share,
        l_edit,
        l_delete,
        l_add_ph,
        l_add_btn,
        l_all_tags,
        l_all_prios,
        l_p_none,
        l_p_low,
        l_p_med,
        l_p_high,
        l_sort_due,
        l_sort_prio,
        l_sort_created,
        l_sort_title,
        l_show_done,
        l_filter_btn,
        l_empty,
        l_no_lists,
        l_detail_title,
        l_f_title,
        l_f_desc,
        l_f_list,
        l_f_prio,
        l_f_due,
        l_f_assignee,
        l_f_tags,
        l_f_att,
        l_attach_btn,
        l_save,
        l_cancel,
        l_list_modal,
        l_share_modal,
        l_drive_modal,
        l_no_access,
    ) = match lang {
        Lang::De => (
            "Teilen",
            "Bearbeiten",
            "Löschen",
            "Neue Aufgabe hinzufügen…",
            "Hinzufügen",
            "Alle Tags",
            "Alle Prioritäten",
            "Keine",
            "Niedrig",
            "Mittel",
            "Hoch",
            "Sortieren: Fälligkeit",
            "Sortieren: Priorität",
            "Sortieren: Erstelldatum",
            "Sortieren: Titel",
            "Erledigte anzeigen",
            "Filtern",
            "Keine Aufgaben in dieser Ansicht.",
            "Lege zuerst eine Liste an, um Aufgaben zu erstellen.",
            "Aufgabendetails",
            "Titel",
            "Beschreibung",
            "Liste",
            "Priorität",
            "Fälligkeitsdatum",
            "Zuständig",
            "Tags",
            "Verknüpfte Dateien",
            "Datei verknüpfen",
            "Speichern",
            "Abbrechen",
            "Task-Liste",
            "Liste teilen",
            "Drive-Datei verknüpfen",
            "Kein Zugriff auf Datei",
        ),
        Lang::En => (
            "Share",
            "Edit",
            "Delete",
            "Add a new task…",
            "Add",
            "All tags",
            "All priorities",
            "None",
            "Low",
            "Medium",
            "High",
            "Sort: Due date",
            "Sort: Priority",
            "Sort: Created",
            "Sort: Title",
            "Show completed",
            "Filter",
            "No tasks in this view.",
            "Create a list first to add tasks.",
            "Task details",
            "Title",
            "Description",
            "List",
            "Priority",
            "Due date",
            "Assignee",
            "Tags",
            "Linked files",
            "Attach file",
            "Save",
            "Cancel",
            "Task list",
            "Share list",
            "Attach Drive file",
            "No access to file",
        ),
    };

    let head_actions = if let Some(l) = active_list {
        if l.access == "owner" {
            let lid_js = html_escape(&l.id);
            let name_js = html_escape(&l.name).replace('\'', "\\'");
            let col_js = safe_color(&l.color);
            format!(
                "<div class=\"tasks-head-actions\">\
                   <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenShare('{lid_js}')\">{l_share}</button>\
                   <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenEditList('{lid_js}','{name_js}','{col_js}')\">{l_edit}</button>\
                   <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksDeleteList('{lid_js}')\">{l_delete}</button>\
                 </div>"
            )
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let head_dot = active_list
        .map(|l| format!("<span class=\"tasks-dot\" style=\"background:{}\"></span>", safe_color(&l.color)))
        .unwrap_or_default();

    // Filter bar
    let form_action = if let Some(lid) = list_id {
        format!("/tasks/list/{}", urlencoding::encode(lid))
    } else {
        "/tasks".to_string()
    };
    let view_hidden = if list_id.is_none() {
        format!(
            "<input type=\"hidden\" name=\"view\" value=\"{}\"/>",
            html_escape(view.unwrap_or("all"))
        )
    } else {
        String::new()
    };
    let mut tag_opts = format!("<option value=\"\">{l_all_tags}</option>");
    for tg in all_tags {
        let sel = if tg.eq_ignore_ascii_case(filter_tag) { " selected" } else { "" };
        tag_opts.push_str(&format!(
            "<option value=\"{}\"{sel}>{}</option>",
            html_escape(tg),
            html_escape(tg)
        ));
    }
    let prio_opt = |val: &str, lbl: &str| {
        let sel = if filter_prio == val { " selected" } else { "" };
        format!("<option value=\"{val}\"{sel}>{lbl}</option>")
    };
    let sort_opt = |val: &str, lbl: &str| {
        let sel = if filter_sort == val { " selected" } else { "" };
        format!("<option value=\"{val}\"{sel}>{lbl}</option>")
    };
    let done_chk = if show_completed { " checked" } else { "" };
    let filter_bar = format!(
        "<form class=\"tasks-filters\" method=\"get\" action=\"{form_action}\">\
           {view_hidden}\
           <input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"Suche…\"/>\
           <select name=\"tag\">{tag_opts}</select>\
           <select name=\"priority\"><option value=\"\">{l_all_prios}</option>{}{}{}{}</select>\
           <select name=\"sort\">{}{}{}{}</select>\
           <label style=\"display:inline-flex;align-items:center;gap:.3rem;font-size:.82rem\">\
             <input type=\"checkbox\" name=\"completed\" value=\"all\"{done_chk}/> {l_show_done}\
           </label>\
           <button type=\"submit\" class=\"btn-outline btn-sm\">{l_filter_btn}</button>\
         </form>",
        html_escape(filter_q),
        prio_opt("high", l_p_high),
        prio_opt("medium", l_p_med),
        prio_opt("low", l_p_low),
        prio_opt("none", l_p_none),
        sort_opt("due", l_sort_due),
        sort_opt("priority", l_sort_prio),
        sort_opt("created", l_sort_created),
        sort_opt("title", l_sort_title),
    );

    // Quick-add bar
    let writable_lists: Vec<_> = overview
        .lists
        .iter()
        .filter(|l| l.access == "owner" || l.access == "write")
        .collect();
    let quick_add = if let Some(al) = active_list {
        if al.access == "owner" || al.access == "write" {
            format!(
                "<form class=\"tasks-quickadd\" onsubmit=\"tasksQuickAdd(event)\">\
                   <input type=\"hidden\" name=\"list_id\" value=\"{}\"/>\
                   <input type=\"text\" name=\"title\" placeholder=\"{l_add_ph}\" required/>\
                   <button type=\"submit\" class=\"btn-primary btn-sm\">{l_add_btn}</button>\
                 </form>",
                html_escape(&al.id)
            )
        } else {
            String::new()
        }
    } else if !writable_lists.is_empty() {
        let mut opts = String::new();
        for l in &writable_lists {
            opts.push_str(&format!(
                "<option value=\"{}\">{}</option>",
                html_escape(&l.id),
                html_escape(&l.name)
            ));
        }
        format!(
            "<form class=\"tasks-quickadd\" onsubmit=\"tasksQuickAdd(event)\">\
               <input type=\"text\" name=\"title\" placeholder=\"{l_add_ph}\" required/>\
               <select name=\"list_id\">{opts}</select>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{l_add_btn}</button>\
             </form>"
        )
    } else {
        format!("<p class=\"hint\">{l_no_lists}</p>")
    };

    // Task rows
    let mut rows_html = String::new();
    for t in tasks {
        let can_write = overview
            .lists
            .iter()
            .find(|l| l.id == t.list_id)
            .map(|l| l.access == "owner" || l.access == "write")
            .unwrap_or(false);
        let done_cls = if t.completed { " done" } else { "" };
        let checked = if t.completed { " checked" } else { "" };
        let dis = if can_write { "" } else { " disabled" };
        let prio_html = match t.priority {
            TaskPriority::High => format!("<span class=\"prio-pill prio-high\">{l_p_high}</span>"),
            TaskPriority::Medium => format!("<span class=\"prio-pill prio-medium\">{l_p_med}</span>"),
            TaskPriority::Low => format!("<span class=\"prio-pill prio-low\">{l_p_low}</span>"),
            TaskPriority::None => String::new(),
        };
        let due_html = if let Some(ref d) = t.due_date {
            format!("<span class=\"due-pill\">{}</span>", html_escape(d))
        } else {
            String::new()
        };
        let mut tags_html = String::new();
        for tg in &t.tags {
            tags_html.push_str(&format!("<span class=\"tag-chip\">#{}</span>", html_escape(tg)));
        }
        let asg_html = if let Some(ref nm) = t.assignee_name {
            format!("<span class=\"tag-chip\">@{}</span>", html_escape(nm))
        } else {
            String::new()
        };
        let att_html = if !t.attachments.is_empty() {
            let mut att_labels = String::new();
            for a in &t.attachments {
                if a.accessible {
                    if let Some(ref nm) = a.name {
                        att_labels.push_str(&format!("<span class=\"tag-chip\">📎 {}</span>", html_escape(nm)));
                    }
                } else {
                    att_labels.push_str(&format!("<span class=\"tag-chip\">📎 {l_no_access}</span>"));
                }
            }
            att_labels
        } else {
            String::new()
        };
        let tid_esc = html_escape(&t.id);
        rows_html.push_str(&format!(
            "<div class=\"task-row{done_cls}\" data-id=\"{tid_esc}\" onclick=\"tasksSelect('{tid_esc}')\">\
               <input type=\"checkbox\" class=\"task-check\"{checked}{dis} onclick=\"tasksToggleDone(event,'{tid_esc}',this.checked)\"/>\
               <div class=\"task-body\">\
                 <div class=\"task-title\">{}</div>\
                 <div class=\"task-meta\">{prio_html}{due_html}{tags_html}{asg_html}{att_html}</div>\
               </div>\
             </div>",
            html_escape(&t.title)
        ));
    }
    if rows_html.is_empty() {
        rows_html = format!("<div class=\"tasks-empty\">{l_empty}</div>");
    }

    // Detail panel list options + tag datalist
    let mut all_list_opts = String::new();
    for l in &overview.lists {
        all_list_opts.push_str(&format!(
            "<option value=\"{}\">{}</option>",
            html_escape(&l.id),
            html_escape(&l.name)
        ));
    }
    let mut tag_datalist = String::new();
    for tg in all_tags {
        tag_datalist.push_str(&format!("<option value=\"{}\"></option>", html_escape(tg)));
    }

    let detail_panel = format!(
        "<aside class=\"task-detail\" id=\"task-detail\">\
           <div class=\"task-detail-head\">\
             <h2>{l_detail_title}</h2>\
             <button type=\"button\" class=\"icon-btn\" onclick=\"tasksCloseDetail()\" aria-label=\"Close\">&times;</button>\
           </div>\
           <form onsubmit=\"tasksSaveDetail(event)\" style=\"display:flex;flex-direction:column;gap:.65rem\">\
             <div class=\"task-field\"><label for=\"td-title\">{l_f_title}</label><input type=\"text\" id=\"td-title\" required/></div>\
             <div class=\"task-field\"><label for=\"td-desc\">{l_f_desc}</label><textarea id=\"td-desc\" rows=\"4\"></textarea>\
               <div class=\"task-desc-preview\" id=\"td-desc-preview\"></div></div>\
             <div class=\"task-field\"><label for=\"td-list\">{l_f_list}</label><select id=\"td-list\">{all_list_opts}</select></div>\
             <div class=\"task-field\"><label for=\"td-prio\">{l_f_prio}</label>\
               <select id=\"td-prio\">\
                 <option value=\"none\">{l_p_none}</option><option value=\"low\">{l_p_low}</option>\
                 <option value=\"medium\">{l_p_med}</option><option value=\"high\">{l_p_high}</option>\
               </select></div>\
             <div class=\"task-field\"><label for=\"td-due\">{l_f_due}</label><input type=\"date\" id=\"td-due\"/></div>\
             <div class=\"task-field\"><label for=\"td-assignee\">{l_f_assignee}</label><select id=\"td-assignee\"></select></div>\
             <div class=\"task-field\"><label for=\"td-tag-input\">{l_f_tags}</label>\
               <div style=\"display:flex;gap:.35rem\">\
                 <input type=\"text\" id=\"td-tag-input\" list=\"tasks-tags-dl\" placeholder=\"Tag…\"/>\
                 <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksAddTag()\">+</button>\
               </div>\
               <datalist id=\"tasks-tags-dl\">{tag_datalist}</datalist>\
               <div id=\"td-tags-list\" style=\"display:flex;flex-wrap:wrap;gap:.3rem;margin-top:.25rem\"></div>\
             </div>\
             <div class=\"task-field\"><label>{l_f_att}</label>\
               <div class=\"task-att-list\" id=\"td-att-list\"></div>\
               <button type=\"button\" id=\"td-attach-btn\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenDrivePicker()\">{l_attach_btn}</button>\
             </div>\
             <div style=\"display:flex;justify-content:space-between;gap:.5rem;margin-top:.3rem\">\
               <button type=\"button\" id=\"td-del-btn\" class=\"btn-danger btn-sm\" onclick=\"tasksDeleteSelected()\">{l_delete}</button>\
               <button type=\"submit\" id=\"td-save-btn\" class=\"btn-primary btn-sm\">{l_save}</button>\
             </div>\
           </form>\
         </aside>"
    );

    // Modals
    let modals = format!(
        "<div class=\"modal-backdrop\" id=\"m-task-list\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_list_modal}</h3>\
             <form onsubmit=\"tasksSaveList(event)\" style=\"display:flex;flex-direction:column;gap:.7rem\">\
               <input type=\"hidden\" id=\"tl-id\"/>\
               <div class=\"field\"><label for=\"tl-name\">Name</label><input type=\"text\" id=\"tl-name\" maxlength=\"100\" required/></div>\
               <div class=\"field\"><label for=\"tl-color\">Farbe / Color</label><input type=\"color\" id=\"tl-color\" value=\"#3EE6B0\"/></div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{l_cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{l_save}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-task-share\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_share_modal}</h3>\
             <form onsubmit=\"tasksAddShare(event)\" style=\"display:flex;gap:.4rem;align-items:center;margin-bottom:.75rem\">\
               <input type=\"hidden\" id=\"ts-list-id\"/>\
               <select id=\"ts-target\" style=\"flex:1\"></select>\
               <select id=\"ts-perm\"><option value=\"read\">Read</option><option value=\"write\">Write</option></select>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{l_share}</button>\
             </form>\
             <div id=\"ts-shares-list\" class=\"task-picker-list\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{l_cancel}</button></div>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-task-drive\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{l_drive_modal}</h3>\
             <div class=\"hint\" id=\"tdp-path\">/</div>\
             <div id=\"tdp-list\" class=\"task-picker-list\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{l_cancel}</button></div>\
           </div>\
         </div>"
    );

    let init_json = serde_json::json!({
        "tasks": tasks,
        "lists": overview.lists,
        "tags": all_tags,
        "lang": match lang { Lang::De => "de", Lang::En => "en" },
    })
    .to_string()
    .replace("</", "<\\/");

    format!(
        "<style>{TASKS_CSS}</style>\
         <div class=\"tasks-shell\" id=\"tasks-shell\">\
           <section class=\"tasks-main\">\
             <div class=\"tasks-head\"><h1>{head_dot}{title}</h1>{head_actions}</div>\
             {filter_bar}\
             {quick_add}\
             <div class=\"task-list\">{rows_html}</div>\
           </section>\
           {detail_panel}\
         </div>\
         {modals}\
         <script>window.TASKS_INIT={init_json};</script>\
         <script>{TASKS_JS}</script>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_escapes_html_and_links_only_http_urls() {
        let raw = "Check <script>alert(1)</script> https://example.org/a?b=1 and javascript:alert(2).";
        let html = render_description_with_links(raw);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains(
            "<a href=\"https://example.org/a?b=1\" target=\"_blank\" rel=\"noopener noreferrer\">https://example.org/a?b=1</a>"
        ));
        assert!(!html.contains("href=\"javascript:"));
    }
}
