use mokkabarista_core::tasks::{TaskItem, TaskListsOverview, TaskPriority};

use crate::{
    MeInfo,
    i18n::Lang,
    ui::{
        html_escape,
        icons::{LIST_COLORS, icon},
    },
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

fn tr(lang: Lang, de: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::De => de,
        Lang::En => en,
    }
}

pub fn render_tasks_sidebar(
    overview: &TaskListsOverview,
    active_view: Option<&str>,
    active_list_id: Option<&str>,
    lang: Lang,
) -> String {
    let c = &overview.counts;
    let smart_item = |key: &str, ic: &str, label: &str, count: u64, alert: bool| {
        let act = if active_list_id.is_none() && active_view.unwrap_or("all") == key { " active" } else { "" };
        let badge = if count > 0 {
            let cls = if alert { "tasks-badge overdue" } else { "tasks-badge" };
            format!("<span class=\"{cls}\">{count}</span>")
        } else {
            String::new()
        };
        format!(
            "<a class=\"nav-item{act}\" href=\"/tasks?view={key}\">{}<span class=\"nav-text\">{label}</span>{badge}</a>",
            icon(ic)
        )
    };

    let list_link = |l: &mokkabarista_core::tasks::TaskList, title: &str| {
        let act = if active_list_id == Some(l.id.as_str()) { " active" } else { "" };
        let badge = if l.open_count > 0 {
            format!("<span class=\"tasks-badge\">{}</span>", l.open_count)
        } else {
            String::new()
        };
        format!(
            "<a class=\"nav-item{act}\" href=\"/tasks/list/{}\" title=\"{title}\"><span class=\"tasks-dot\" style=\"background:{}\"></span>\
             <span class=\"nav-text\">{}</span>{badge}</a>",
            urlencoding::encode(&l.id),
            safe_color(&l.color),
            html_escape(&l.name)
        )
    };
    let mut own_html = String::new();
    let mut shared_html = String::new();
    for l in &overview.lists {
        if l.access == "owner" {
            own_html.push_str(&list_link(l, &html_escape(&l.name)));
        } else {
            let hint = if l.access == "write" { tr(lang, "Bearbeiten", "Edit") } else { tr(lang, "Lesen", "Read") };
            shared_html.push_str(&list_link(l, hint));
        }
    }
    if own_html.is_empty() {
        own_html = format!("<div class=\"nav-empty\">{}</div>", tr(lang, "Noch keine Listen", "No lists yet"));
    }
    let shared_section = if shared_html.is_empty() {
        String::new()
    } else {
        format!(
            "<hr class=\"nav-sep\"/><div class=\"nav-label\">{}</div>{shared_html}",
            tr(lang, "Mit mir geteilt", "Shared with me")
        )
    };
    let new_list = tr(lang, "Neue Liste", "New list");

    format!(
        "{}{}{}{}{}{}\
         <hr class=\"nav-sep\"/>\
         <div class=\"nav-label nav-label-row\"><span>{}</span>\
           <button type=\"button\" class=\"icon-btn nav-add\" onclick=\"tasksOpenNewList()\" title=\"{new_list}\" aria-label=\"{new_list}\">{}</button>\
         </div>\
         {own_html}\
         {shared_section}",
        smart_item("today", "today", tr(lang, "Heute", "Today"), c.today, false),
        smart_item("upcoming", "upcoming", tr(lang, "Demnächst", "Upcoming"), c.upcoming, false),
        smart_item("overdue", "overdue", tr(lang, "Überfällig", "Overdue"), c.overdue, true),
        smart_item("assigned", "assigned", tr(lang, "Mir zugewiesen", "Assigned to me"), c.assigned, false),
        smart_item("all", "inbox", tr(lang, "Alle", "All"), c.all, false),
        smart_item("completed", "done", tr(lang, "Erledigt", "Completed"), 0, false),
        tr(lang, "Meine Listen", "My lists"),
        icon("plus"),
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
    let t = |de, en| tr(lang, de, en);
    let active_list = list_id.and_then(|lid| overview.lists.iter().find(|l| l.id == lid));
    let current_view = view.unwrap_or("all");
    let title = if let Some(l) = active_list {
        html_escape(&l.name)
    } else {
        match current_view {
            "today" => t("Heute", "Today"),
            "upcoming" => t("Demnächst", "Upcoming"),
            "overdue" => t("Überfällig", "Overdue"),
            "assigned" => t("Mir zugewiesen", "Assigned to me"),
            "completed" => t("Erledigt", "Completed"),
            _ => t("Alle Aufgaben", "All tasks"),
        }
        .to_string()
    };
    let subtitle = if let Some(l) = active_list {
        match l.access.as_str() {
            "owner" => String::new(),
            "write" => t("Geteilte Liste · Bearbeiten", "Shared list · can edit").to_string(),
            _ => t("Geteilte Liste · Nur lesen", "Shared list · read only").to_string(),
        }
    } else {
        match current_view {
            "upcoming" => t("Fällig in den nächsten 7 Tagen", "Due in the next 7 days").to_string(),
            "today" => t("Heute fällig", "Due today").to_string(),
            "overdue" => t("Fälligkeit verpasst", "Past their due date").to_string(),
            "assigned" => t("Aufgaben, für die du zuständig bist", "Tasks you are responsible for").to_string(),
            "completed" => t("Abgeschlossene Aufgaben", "Finished tasks").to_string(),
            _ => t("Aufgaben aus allen Listen", "Tasks from all lists").to_string(),
        }
    };
    let open_count = tasks.iter().filter(|x| !x.completed).count();
    let count_txt = match (lang, open_count) {
        (Lang::De, 1) => "1 offene Aufgabe".to_string(),
        (Lang::De, n) => format!("{n} offene Aufgaben"),
        (Lang::En, 1) => "1 open task".to_string(),
        (Lang::En, n) => format!("{n} open tasks"),
    };
    let sub_line = if subtitle.is_empty() { count_txt } else { format!("{subtitle} · {count_txt}") };

    let (l_p_none, l_p_low, l_p_med, l_p_high) = (t("Keine", "None"), t("Niedrig", "Low"), t("Mittel", "Medium"), t("Hoch", "High"));
    let l_delete = t("Löschen", "Delete");
    let l_save = t("Speichern", "Save");
    let l_cancel = t("Abbrechen", "Cancel");
    let l_share = t("Teilen", "Share");

    let head_actions = match active_list {
        Some(l) if l.access == "owner" => {
            let lid = html_escape(&l.id);
            let name_attr = html_escape(&l.name);
            let col = safe_color(&l.color);
            format!(
                "<div class=\"tasks-head-actions\">\
                   <button type=\"button\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenShare('{lid}')\">{}<span>{l_share}</span></button>\
                   <div class=\"menu-wrap\">\
                     <button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" title=\"{more}\" aria-label=\"{more}\" aria-haspopup=\"true\">{}</button>\
                     <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
                       <button type=\"button\" class=\"menu-item\" role=\"menuitem\" data-name=\"{name_attr}\" onclick=\"tasksOpenEditList('{lid}',this.dataset.name,'{col}')\">{}<span>{}</span></button>\
                       <div class=\"menu-sep\"></div>\
                       <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\" onclick=\"tasksDeleteList('{lid}')\">{}<span>{}</span></button>\
                     </div>\
                   </div>\
                 </div>",
                icon("share"),
                icon("more"),
                icon("edit-list"),
                t("Liste bearbeiten", "Edit list"),
                icon("trash"),
                t("Liste löschen", "Delete list"),
                more = t("Weitere Aktionen", "More actions"),
            )
        }
        _ => String::new(),
    };
    let head_dot = active_list
        .map(|l| format!("<span class=\"tasks-dot lg\" style=\"background:{}\"></span>", safe_color(&l.color)))
        .unwrap_or_default();

    // Filter bar: submits itself on change (tasks.js); the button is only a fallback without JS.
    let form_action = match list_id {
        Some(lid) => format!("/tasks/list/{}", urlencoding::encode(lid)),
        None => "/tasks".to_string(),
    };
    let view_hidden = if list_id.is_none() {
        format!("<input type=\"hidden\" name=\"view\" value=\"{}\"/>", html_escape(current_view))
    } else {
        String::new()
    };
    let mut tag_opts = format!("<option value=\"\">{}</option>", t("Alle Tags", "All tags"));
    for tg in all_tags {
        let sel = if tg.eq_ignore_ascii_case(filter_tag) { " selected" } else { "" };
        tag_opts.push_str(&format!("<option value=\"{0}\"{sel}>#{0}</option>", html_escape(tg)));
    }
    let opt = |cur: &str, val: &str, lbl: &str| {
        let sel = if cur == val { " selected" } else { "" };
        format!("<option value=\"{val}\"{sel}>{lbl}</option>")
    };
    let done_chk = if show_completed { " checked" } else { "" };
    let tag_select = if all_tags.is_empty() {
        String::new()
    } else {
        format!("<select name=\"tag\" aria-label=\"Tags\">{tag_opts}</select>")
    };
    let filter_bar = format!(
        "<form class=\"tasks-filters\" id=\"tasks-filters\" method=\"get\" action=\"{form_action}\">\
           {view_hidden}\
           <label class=\"tasks-search\">{}<input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"{}\" aria-label=\"{}\"/></label>\
           {tag_select}\
           <select name=\"priority\" aria-label=\"{l_prio}\"><option value=\"\">{}</option>{}{}{}{}</select>\
           <select name=\"sort\" aria-label=\"{l_sort}\">{}{}{}{}</select>\
           <label class=\"tasks-toggle\"><input type=\"checkbox\" class=\"switch\" name=\"completed\" value=\"all\"{done_chk}/><span>{}</span></label>\
           <noscript><button type=\"submit\" class=\"btn-outline btn-sm\">{}</button></noscript>\
         </form>",
        icon("search"),
        html_escape(filter_q),
        t("Aufgaben durchsuchen…", "Search tasks…"),
        t("Aufgaben durchsuchen", "Search tasks"),
        t("Alle Prioritäten", "All priorities"),
        opt(filter_prio, "high", l_p_high),
        opt(filter_prio, "medium", l_p_med),
        opt(filter_prio, "low", l_p_low),
        opt(filter_prio, "none", l_p_none),
        opt(filter_sort, "due", t("Nach Fälligkeit", "By due date")),
        opt(filter_sort, "priority", t("Nach Priorität", "By priority")),
        opt(filter_sort, "created", t("Neueste zuerst", "Newest first")),
        opt(filter_sort, "title", t("Nach Titel", "By title")),
        t("Erledigte zeigen", "Show completed"),
        t("Filtern", "Filter"),
        l_prio = t("Priorität", "Priority"),
        l_sort = t("Sortierung", "Sort"),
    );

    // Quick-add bar
    let writable_lists: Vec<_> = overview
        .lists
        .iter()
        .filter(|l| l.access == "owner" || l.access == "write")
        .collect();
    let add_ph = t("Neue Aufgabe – Enter zum Hinzufügen", "New task – press Enter to add");
    let add_btn = t("Hinzufügen", "Add");
    let quick_add = match active_list {
        Some(al) if al.access == "owner" || al.access == "write" => format!(
            "<form class=\"tasks-quickadd\" onsubmit=\"tasksQuickAdd(event)\">\
               <span class=\"tasks-quickadd-ic\">{}</span>\
               <input type=\"hidden\" name=\"list_id\" value=\"{}\"/>\
               <input type=\"text\" name=\"title\" placeholder=\"{add_ph}\" aria-label=\"{add_ph}\" required/>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{add_btn}</button>\
             </form>",
            icon("plus"),
            html_escape(&al.id)
        ),
        Some(_) => String::new(),
        None if !writable_lists.is_empty() => {
            let opts: String = writable_lists
                .iter()
                .map(|l| format!("<option value=\"{}\">{}</option>", html_escape(&l.id), html_escape(&l.name)))
                .collect();
            format!(
                "<form class=\"tasks-quickadd\" onsubmit=\"tasksQuickAdd(event)\">\
                   <span class=\"tasks-quickadd-ic\">{}</span>\
                   <input type=\"text\" name=\"title\" placeholder=\"{add_ph}\" aria-label=\"{add_ph}\" required/>\
                   <select name=\"list_id\" aria-label=\"{}\">{opts}</select>\
                   <button type=\"submit\" class=\"btn-primary btn-sm\">{add_btn}</button>\
                 </form>",
                icon("plus"),
                t("Liste", "List")
            )
        }
        None => String::new(),
    };

    // Task rows
    let mut rows_html = String::new();
    for task in tasks {
        let can_write = overview
            .lists
            .iter()
            .find(|l| l.id == task.list_id)
            .map(|l| l.access == "owner" || l.access == "write")
            .unwrap_or(false);
        let done_cls = if task.completed { " done" } else { "" };
        let checked = if task.completed { " checked" } else { "" };
        let dis = if can_write { "" } else { " disabled" };
        let prio_html = match task.priority {
            TaskPriority::High => format!("<span class=\"prio-pill prio-high\">{}{l_p_high}</span>", icon("flag")),
            TaskPriority::Medium => format!("<span class=\"prio-pill prio-medium\">{}{l_p_med}</span>", icon("flag")),
            TaskPriority::Low => format!("<span class=\"prio-pill prio-low\">{}{l_p_low}</span>", icon("flag")),
            TaskPriority::None => String::new(),
        };
        let due_html = task
            .due_date
            .as_deref()
            .map(|d| format!("<span class=\"due-pill\" data-due=\"{0}\">{1}<span>{0}</span></span>", html_escape(d), icon("calendar")))
            .unwrap_or_default();
        // In a smart view, show which list a task belongs to.
        let list_html = if active_list.is_none() {
            overview
                .lists
                .iter()
                .find(|l| l.id == task.list_id)
                .map(|l| {
                    format!(
                        "<span class=\"list-pill\"><span class=\"tasks-dot\" style=\"background:{}\"></span>{}</span>",
                        safe_color(&l.color),
                        html_escape(&l.name)
                    )
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let tags_html: String = task
            .tags
            .iter()
            .map(|tg| format!("<span class=\"tag-chip\">#{}</span>", html_escape(tg)))
            .collect();
        let asg_html = task
            .assignee_name
            .as_deref()
            .map(|nm| format!("<span class=\"tag-chip\">{}{}</span>", icon("assigned"), html_escape(nm)))
            .unwrap_or_default();
        let att_html: String = task
            .attachments
            .iter()
            .map(|a| match (&a.name, a.accessible) {
                (Some(nm), true) => format!("<span class=\"tag-chip\">{}{}</span>", icon("paperclip"), html_escape(nm)),
                _ => format!(
                    "<span class=\"tag-chip muted\">{}{}</span>",
                    icon("paperclip"),
                    t("Kein Zugriff auf Datei", "No access to file")
                ),
            })
            .collect();
        let tid = html_escape(&task.id);
        rows_html.push_str(&format!(
            "<div class=\"task-row{done_cls}\" data-id=\"{tid}\" tabindex=\"0\" onclick=\"tasksSelect('{tid}')\" \
               onkeydown=\"if(event.key==='Enter')tasksSelect('{tid}')\">\
               <input type=\"checkbox\" class=\"task-check\"{checked}{dis} aria-label=\"{}\" onclick=\"tasksToggleDone(event,'{tid}',this.checked)\"/>\
               <div class=\"task-body\">\
                 <div class=\"task-title\">{}</div>\
                 <div class=\"task-meta\">{prio_html}{due_html}{list_html}{tags_html}{asg_html}{att_html}</div>\
               </div>\
             </div>",
            t("Erledigt", "Done"),
            html_escape(&task.title)
        ));
    }
    let list_or_empty = if overview.lists.is_empty() {
        format!(
            "<div class=\"empty-state\"><span class=\"icon-tile\">{}</span><h3>{}</h3><p>{}</p>\
               <button type=\"button\" class=\"btn-primary\" onclick=\"tasksOpenNewList()\">{}<span>{}</span></button></div>",
            icon("tasks"),
            t("Noch keine Aufgabenliste", "No task list yet"),
            t(
                "Lege eine Liste an, zum Beispiel „Einkauf“ oder „Projekt“. Danach kannst du Aufgaben hinzufügen, Fälligkeiten setzen und Listen mit anderen teilen.",
                "Create a list such as “Groceries” or “Project”. Then add tasks, set due dates and share lists with others."
            ),
            icon("plus"),
            t("Erste Liste anlegen", "Create first list"),
        )
    } else if rows_html.is_empty() {
        let (ic, msg) = match current_view {
            "today" if active_list.is_none() => ("done", t("Für heute ist nichts fällig.", "Nothing due today.")),
            "overdue" if active_list.is_none() => ("done", t("Nichts überfällig – gut gemacht.", "Nothing overdue – nice work.")),
            _ => ("inbox", t("Keine Aufgaben in dieser Ansicht.", "No tasks in this view.")),
        };
        format!("<div class=\"tasks-empty\"><span class=\"icon-tile\">{}</span><p>{msg}</p></div>", icon(ic))
    } else {
        format!("<div class=\"task-list\">{rows_html}</div>")
    };

    // Detail panel
    let all_list_opts: String = overview
        .lists
        .iter()
        .map(|l| format!("<option value=\"{}\">{}</option>", html_escape(&l.id), html_escape(&l.name)))
        .collect();
    let tag_datalist: String = all_tags
        .iter()
        .map(|tg| format!("<option value=\"{}\"></option>", html_escape(tg)))
        .collect();
    let seg = |v: &str, lbl: &str| format!("<button type=\"button\" data-v=\"{v}\" class=\"seg-btn prio-{v}\">{lbl}</button>");
    let prop = |ic: &str, label: &str, for_id: &str, control: String| {
        format!(
            "<div class=\"td-prop\"><label class=\"td-prop-label\" for=\"{for_id}\">{}<span>{label}</span></label><div class=\"td-prop-val\">{control}</div></div>",
            icon(ic)
        )
    };
    let detail_panel = format!(
        "<aside class=\"task-detail\" id=\"task-detail\" aria-label=\"{l_details}\">\
           <div class=\"task-detail-head\">\
             <textarea id=\"td-title\" class=\"td-title\" rows=\"1\" aria-label=\"{l_title}\" placeholder=\"{l_title}\"></textarea>\
             <button type=\"button\" class=\"icon-btn\" onclick=\"tasksCloseDetail()\" aria-label=\"{l_close}\" title=\"{l_close}\">{}</button>\
           </div>\
           <div class=\"td-props\">{}{}{}{}{}</div>\
           <div class=\"td-section\">\
             <label class=\"td-section-label\" for=\"td-desc\">{}</label>\
             <textarea id=\"td-desc\" rows=\"4\" placeholder=\"{}\"></textarea>\
             <div class=\"task-desc-preview\" id=\"td-desc-preview\" hidden></div>\
           </div>\
           <div class=\"td-section\">\
             <div class=\"td-section-label\">{}</div>\
             <div class=\"task-att-list\" id=\"td-att-list\"></div>\
             <button type=\"button\" id=\"td-attach-btn\" class=\"btn-outline btn-sm\" onclick=\"tasksOpenDrivePicker()\">{}<span>{}</span></button>\
           </div>\
           <div class=\"td-foot\">\
             <button type=\"button\" id=\"td-del-btn\" class=\"btn-ghost-danger btn-sm\" onclick=\"tasksDeleteSelected()\">{}<span>{l_delete}</span></button>\
             <span id=\"td-status\" class=\"td-status\" aria-live=\"polite\"></span>\
           </div>\
         </aside>",
        icon("x"),
        prop("list-tree", t("Liste", "List"), "td-list", format!("<select id=\"td-list\">{all_list_opts}</select>")),
        prop(
            "flag",
            t("Priorität", "Priority"),
            "td-prio-seg",
            format!(
                "<div class=\"seg\" id=\"td-prio-seg\" role=\"group\">{}{}{}{}</div>",
                seg("none", l_p_none),
                seg("low", l_p_low),
                seg("medium", l_p_med),
                seg("high", l_p_high)
            )
        ),
        prop("calendar", t("Fällig", "Due"), "td-due", "<input type=\"date\" id=\"td-due\"/>".to_string()),
        prop("assigned", t("Zuständig", "Assignee"), "td-assignee", "<select id=\"td-assignee\"></select>".to_string()),
        prop(
            "hash",
            "Tags",
            "td-tag-input",
            format!(
                "<div class=\"td-tags\"><span id=\"td-tags-list\" class=\"td-tags-list\"></span>\
                   <input type=\"text\" id=\"td-tag-input\" list=\"tasks-tags-dl\" placeholder=\"{}\"/></div>\
                 <datalist id=\"tasks-tags-dl\">{tag_datalist}</datalist>",
                t("Tag + Enter", "Tag + Enter")
            )
        ),
        t("Beschreibung", "Description"),
        t("Notizen, Links …", "Notes, links …"),
        t("Verknüpfte Dateien", "Linked files"),
        icon("paperclip"),
        t("Datei verknüpfen", "Attach file"),
        icon("trash"),
        l_details = t("Aufgabendetails", "Task details"),
        l_title = t("Titel", "Title"),
        l_close = t("Schließen", "Close"),
    );

    // Modals
    let swatches: String = LIST_COLORS
        .iter()
        .map(|c| format!("<button type=\"button\" class=\"color-swatch\" data-color=\"{c}\" style=\"background:{c}\" aria-label=\"{c}\"></button>"))
        .collect();
    let (l_read, l_write) = (t("Lesen", "Read"), t("Bearbeiten", "Edit"));
    let modals = format!(
        "<div class=\"modal-backdrop\" id=\"m-task-list\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"tl-head\">\
             <h3 id=\"tl-head\">{}</h3>\
             <form onsubmit=\"tasksSaveList(event)\" style=\"display:flex;flex-direction:column;gap:.85rem\">\
               <input type=\"hidden\" id=\"tl-id\"/><input type=\"hidden\" id=\"tl-color\" value=\"#3EE6B0\"/>\
               <div class=\"field\"><label for=\"tl-name\">{}</label><input type=\"text\" id=\"tl-name\" maxlength=\"100\" required/></div>\
               <div class=\"field\"><label>{}</label><div class=\"color-swatches\" id=\"tl-swatches\">{swatches}</div></div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{l_cancel}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{l_save}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-task-share\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{}</h3>\
             <form onsubmit=\"tasksAddShare(event)\" class=\"share-add-row\">\
               <input type=\"hidden\" id=\"ts-list-id\"/>\
               <select id=\"ts-target\" aria-label=\"{}\"></select>\
               <select id=\"ts-perm\"><option value=\"read\">{l_read}</option><option value=\"write\">{l_write}</option></select>\
               <button type=\"submit\" class=\"btn-primary btn-sm\">{l_share}</button>\
             </form>\
             <div id=\"ts-shares-list\" class=\"task-picker-list\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{}</button></div>\
           </div>\
         </div>\
         <div class=\"modal-backdrop\" id=\"m-task-drive\" onclick=\"if(event.target===this)tasksCloseModals()\">\
           <div class=\"modal-card\" role=\"dialog\" aria-modal=\"true\">\
             <h3>{}</h3>\
             <div class=\"hint\" id=\"tdp-path\">/</div>\
             <div id=\"tdp-list\" class=\"task-picker-list\"></div>\
             <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"tasksCloseModals()\">{l_cancel}</button></div>\
           </div>\
         </div>",
        t("Aufgabenliste", "Task list"),
        t("Name", "Name"),
        t("Farbe", "Color"),
        t("Liste teilen", "Share list"),
        t("Person oder Gruppe", "Person or group"),
        t("Fertig", "Done"),
        t("Datei aus Dateien verknüpfen", "Attach a file from Files"),
    );

    let init_json = serde_json::json!({
        "tasks": tasks,
        "lists": overview.lists,
        "tags": all_tags,
        "lang": match lang { Lang::De => "de", Lang::En => "en" },
        "prio": { "none": l_p_none, "low": l_p_low, "medium": l_p_med, "high": l_p_high },
        "listId": active_list.map(|l| l.id.as_str()),
    })
    .to_string()
    .replace("</", "<\\/");

    format!(
        "<style>{TASKS_CSS}</style>\
         <div class=\"tasks-shell\" id=\"tasks-shell\">\
           <section class=\"tasks-main\">\
             <div class=\"tasks-head\">\
               <div class=\"tasks-title\"><h1>{head_dot}{title}</h1><p class=\"muted\">{sub_line}</p></div>\
               {head_actions}\
             </div>\
             {filter_bar}\
             {quick_add}\
             {list_or_empty}\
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
