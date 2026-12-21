# Spec 003: Aufgabenverwaltung (App „Aufgaben“ / „Tasks“)

Status: Umgesetzt (v0.25.0) · Stand: 2026-12-21 · Baut auf: Spec 002 (`specs/002-app-switcher.md`) · Betroffen: `core`, `boiler`, `crema`

## 1. Ziel

Mokka Barista erhält eine zweite eingebaute App: **Aufgaben** (**Tasks**), erreichbar über den App-Switcher aus Spec 002 unter `/tasks`. Benutzer können beliebig viele **Task-Listen** (z. B. „Einkäufe“, „Todo Zuhause“, „Projekt X“) anlegen, mit anderen Benutzern oder Benutzergruppen teilen und darin **Tasks** mit Name, Beschreibung, Priorität, Fälligkeitsdatum, Tags, Zuständigkeit (Assignee) und Verknüpfungen zu Dateien aus „Dateien“ (Drive) verwalten.

Über das App-Berechtigungsmodell aus Spec 002 können Administratoren die App `tasks` je Benutzergruppe aktivieren oder deaktivieren.

## 2. Ist-Zustand

- Spec 002 definiert die App-Registry (`AppInfo`), den 3×3-App-Switcher in `crema`, gruppenbasierte App-Freigaben (Opt-out, ODER-Verknüpfung, Admin-Bypass) sowie den Backend-Guard `require_app` in `boiler`.
- `boiler` ist die einzige zustandsbehaftete Datenquelle (SQLite unter `DATA_DIR`) und verfügt bereits über Benutzer (`users`), Gruppen (`groups`, `group_members`), Dateiknoten (`nodes`) sowie Freigabe- und Berechtigungslogik (`Storage::check_node_access`, `shares`).
- `crema` rendert alle Seiten serverseitig über `shell_page` in `crates/crema/src/ui.rs` mit dem Harbor-Mint-Farbschema (Light/Dark) und Übersetzungen in `i18n.rs` (DE/EN).

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Die App ist als eingebaute App (`id = "tasks"`, `always_enabled = false`, URL `/tasks`) in der App-Registry aus Spec 002 registriert und heißt im App-Switcher **„Aufgaben“** (DE) bzw. **„Tasks“** (EN). |
| F2 | Benutzer können eigene **Task-Listen** erstellen, umbenennen, farblich kennzeichnen, sortieren und löschen. |
| F3 | Eigentümer einer Task-Liste können diese mit einzelnen **Benutzern** und **Benutzergruppen** teilen — mit Recht **Lesen** (`read`) oder **Bearbeiten** (`write`). |
| F4 | Innerhalb einer Liste lassen sich **Tasks** anlegen, bearbeiten, abhaken (**Offen / Erledigt**), in eine andere beschreibbare Liste verschieben und löschen. |
| F5 | Jeder Task besitzt: **Name** (Pflicht), **Beschreibung** (mehrzeiliger Reintext mit automatisch erkannten anklickbaren `http://`/`https://`-Links), **Priorität** (`Keine`, `Niedrig`, `Mittel`, `Hoch`), **Fälligkeitsdatum** (optional, reines Datum `YYYY-MM-DD`), **Tags** (freie Text-Tags mit Autovervollständigung aus bereits verwendeten Tags), **Zuständigkeit / Assignee** (optional, aus Eigentümer und Berechtigten der Liste) sowie **Drive-Verknüpfungen** (optional, beliebig viele Referenzen auf Dateien/Ordner per `node_id`). |
| F6 | Die Seitenleiste der Tasks-App bietet feste **Smart-Ansichten**: **Heute**, **Demnächst** (nächste 7 Tage), **Überfällig**, **Mir zugewiesen**, **Alle** (offene Tasks) und **Erledigt** — darunter die Abschnitte **Meine Listen** und **Mit mir geteilt**. |
| F7 | In jeder Ansicht und Liste lassen sich Tasks direkt **durchsuchen** (Name und Beschreibung) und **filtern** (nach Tag, Priorität, Status, Assignee) sowie **sortieren** (Fälligkeit, Priorität, Erstelldatum, Titel). |
| F8 | Über das Detail-Panel rechts lassen sich alle Felder eines Tasks bearbeiten, Tags hinzufügen/entfernen, ein Assignee auswählen und Drive-Dateien über einen einfachen Datei-/Ordner-Picker verknüpfen oder lösen. |
| F9 | Ein Klick auf eine verknüpfte Drive-Datei öffnet diese direkt in „Dateien“ (Ordner bzw. Dateivorschau). |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **App-Freigabe (Spec 002):** Ist `tasks` für einen Benutzer deaktiviert, liefern alle `/api/tasks*`-Endpunkte in `boiler` sowie `/tasks*`-Routen in `crema` `403 Forbidden`, und die App erscheint nicht im App-Switcher. |
| N2 | **Listen-Autorisierung:** Nur der Eigentümer darf eine Liste umbenennen, löschen und teilen; Benutzer mit `read`-Freigabe dürfen Tasks nur ansehen; Benutzer mit `write`-Freigabe (und der Eigentümer) dürfen Tasks anlegen, bearbeiten, abhaken und löschen. |
| N3 | **Dateischutz bei Drive-Verknüpfungen:** Verknüpfte Drive-Knoten geben niemals Dateinamen oder Pfade an Benutzer preis, die in `boiler` kein Leserecht auf den jeweiligen Knoten haben (`Storage::check_node_access`). |
| N4 | **Design & Sprache:** Vollständige Nutzung der Harbor-Mint-Tokens (Light & Dark Mode) und vollständige Lokalisierung in `i18n.rs` (DE/EN). |
| N5 | **Schnelle Bedienung:** Anlegen eines Tasks (Schnelleingabe per Enter) und Abhaken per Checkbox aktualisieren die Liste flüssig ohne spürbare Verzögerung. |

## 4. Nicht-Ziele

- Unteraufgaben (Subtasks) und wiederkehrende Aufgaben (Recurring Tasks).
- Mehrstufige Workflow-Status (z. B. „In Arbeit“) und Kanban-Board-Ansicht.
- Uhrzeiten oder Push-/E-Mail-Erinnerungen für Fälligkeitsdaten.
- CalDAV-Synchronisation (`VTODO` für externe Clients wie Apple Erinnerungen, Thunderbird, DAVx5); das bleibt ein eigener, späterer Schritt.
- Indexierung von Tasks in `cupping` (globale Dateisuche); die Suche innerhalb von Tasks läuft direkt über SQLite in `boiler`.

## 5. Entwurf

### 5.1 Domain-Modelle (`mokkabarista-core`)

Neue Typen in `crates/core/src/model.rs` (oder eigenes Modul `crates/core/src/tasks.rs`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskPriority {
    None,    // 0
    Low,     // 1
    Medium,  // 2
    High,    // 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskSharePerm {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskList {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub color: String,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
    /// Effektives Recht des anfragenden Benutzers: "owner" | "write" | "read"
    pub access: String,
    pub open_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListShare {
    pub id: String,
    pub list_id: String,
    pub target_kind: ShareTargetKind, // User | Group (bestehender Typ)
    pub target_id: String,
    pub target_name: String,
    pub perm: TaskSharePerm,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAttachment {
    pub node_id: String,
    /// None, falls der Betrachter kein Leserecht mehr auf den Knoten hat oder der Knoten gelöscht wurde
    pub accessible: bool,
    pub name: Option<String>,
    pub path: Option<String>,
    pub kind: Option<NodeKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub list_id: String,
    pub title: String,
    pub description: String,
    pub priority: TaskPriority,
    /// ISO-Datum "YYYY-MM-DD"
    pub due_date: Option<String>,
    pub completed: bool,
    pub completed_at: Option<i64>,
    pub assignee_id: Option<String>,
    pub assignee_name: Option<String>,
    pub tags: Vec<String>,
    pub attachments: Vec<TaskAttachment>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}
```

### 5.2 Datenhaltung (`mokkabarista-boiler`)

Neue Tabellen in `crates/boiler/src/storage.rs` (über `CREATE TABLE IF NOT EXISTS` in `Storage::open`):

```sql
CREATE TABLE IF NOT EXISTS task_lists (
  id          TEXT PRIMARY KEY,
  owner_id    TEXT NOT NULL,
  name        TEXT NOT NULL,
  color       TEXT NOT NULL DEFAULT '#3EE6B0',
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS task_list_shares (
  id          TEXT PRIMARY KEY,
  list_id     TEXT NOT NULL,
  target_kind TEXT NOT NULL,      -- 'user' | 'group'
  target_id   TEXT NOT NULL,
  perm        TEXT NOT NULL,      -- 'read' | 'write'
  created_at  INTEGER NOT NULL,
  UNIQUE(list_id, target_kind, target_id)
);

CREATE TABLE IF NOT EXISTS tasks (
  id           TEXT PRIMARY KEY,
  list_id      TEXT NOT NULL,
  title        TEXT NOT NULL,
  description  TEXT NOT NULL DEFAULT '',
  priority     INTEGER NOT NULL DEFAULT 0,  -- 0=none, 1=low, 2=medium, 3=high
  due_date     TEXT,                         -- 'YYYY-MM-DD' oder NULL
  completed    INTEGER NOT NULL DEFAULT 0,
  completed_at INTEGER,
  assignee_id  TEXT,
  created_by   TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS task_tags (
  task_id TEXT NOT NULL,
  tag     TEXT NOT NULL,          -- normalisiert getrimmt; Vergleich case-insensitive
  PRIMARY KEY (task_id, tag)
);

CREATE TABLE IF NOT EXISTS task_attachments (
  task_id  TEXT NOT NULL,
  node_id  TEXT NOT NULL,
  added_by TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, node_id)
);

CREATE INDEX IF NOT EXISTS idx_tasks_list_done ON tasks(list_id, completed, due_date);
CREATE INDEX IF NOT EXISTS idx_tasks_assignee  ON tasks(assignee_id, completed);
CREATE INDEX IF NOT EXISTS idx_task_tags_tag   ON task_tags(tag);
```

**Konsistenzregeln:**
- Beim Löschen einer Liste werden `tasks`, `task_tags`, `task_attachments` und `task_list_shares` in derselben Transaktion entfernt.
- Beim Löschen eines Benutzers (`delete_user`) werden seine `task_list_shares` entfernt, `assignee_id` auf `NULL` gesetzt und verwaiste eigene Listen bereinigt (analog zum bestehenden Aufräumen von `group_members`).
- Beim Löschen einer Gruppe (`delete_group`) werden zugehörige `task_list_shares` (`target_kind = 'group'`) mitgelöscht.
- `due_date` wird beim Schreiben streng gegen `YYYY-MM-DD` (gültiges Kalenderdatum) validiert.
- Tags werden getrimmt, Leer-Tags verworfen, maximale Länge z. B. 40 Zeichen, maximal 20 Tags je Task.

### 5.3 REST-API (`mokkabarista-boiler`, neues Modul `crates/boiler/src/tasks.rs`)

Alle Endpunkte liegen hinter der normalen Auth-Middleware und prüfen als erstes `require_app(&state, &auth, "tasks")`.

**Listen & Freigaben:**
- `GET /api/tasks/lists` → alle eigenen und mit dem Benutzer (direkt oder über Gruppen) geteilten Listen inkl. `access` und `open_count`, sowie Zähler für die Smart-Ansichten (`today`, `upcoming`, `overdue`, `assigned`, `all`, `completed`).
- `POST /api/tasks/lists` → neue Liste anlegen (`name`, `color`).
- `PATCH /api/tasks/lists/{list_id}` → Liste umbenennen / Farbe / Sortierung ändern (nur Eigentümer).
- `DELETE /api/tasks/lists/{list_id}` → Liste inkl. Tasks löschen (nur Eigentümer).
- `GET /api/tasks/lists/{list_id}/shares` → Freigaben der Liste (nur Eigentümer) + mögliche Assignees (Eigentümer + alle Benutzer mit Zugriff über direkte oder Gruppen-Freigabe).
- `POST /api/tasks/lists/{list_id}/shares` → Liste mit Benutzer oder Gruppe teilen (`target_kind`, `target_id`, `perm`; nur Eigentümer).
- `DELETE /api/tasks/lists/{list_id}/shares/{share_id}` → Freigabe entfernen (nur Eigentümer).

**Tasks:**
- `GET /api/tasks` → Abfrage von Tasks mit Query-Parametern:
  - `view=today|upcoming|overdue|assigned|all|completed` oder `list_id=<id>`
  - `q=<suchtext>` (sucht case-insensitive in `title` und `description`)
  - `tag=<tag>`, `priority=none|low|medium|high`, `assignee=<user_id>`, `completed=true|false|all`
  - `sort=due|priority|created|title`
- `POST /api/tasks` → neuen Task anlegen (`list_id`, `title`, optionale Felder; erfordert `owner` oder `write` auf `list_id`).
- `PATCH /api/tasks/{task_id}` → Task aktualisieren (inkl. `completed` umschalten, `list_id` verschieben mit Schreibrecht auf Quell- und Zielliste, Tags und Attachments setzen).
- `DELETE /api/tasks/{task_id}` → Task löschen (erfordert `owner` oder `write`).
- `GET /api/tasks/tags` → Liste aller Tags aus Listen, auf die der Benutzer Zugriff hat (für Autovervollständigung und Filter-Dropdown).

**Prüfung bei `assignee_id` und `attachments`:**
- `assignee_id` (falls gesetzt) muss ein existierender Benutzer mit Zugriff auf die Zielliste sein (`400 Bad Request` sonst).
- Beim Hinzufügen einer `node_id` als Attachment prüft `boiler` über `Storage::check_node_access`, dass der anfragende Benutzer Leserecht auf den Knoten hat (`403`/`404` sonst) und der Knoten nicht im Papierkorb liegt.
- Beim Ausliefern eines Tasks wird für jedes Attachment `Storage::check_node_access` für den **aktuellen Betrachter** geprüft: Hat er Leserecht, werden `name`, `path`, `kind` mitgeliefert; andernfalls `accessible: false` mit `None` für alle Metadaten.

### 5.4 Web-UI (`mokkabarista-crema`)

#### Layout & Navigation (`/tasks`)

- `shell_page` wird um eine App-Kennung (`active_app: "drive" | "tasks"`) erweitert:
  - Die **Headerleiste** (`.top-bar`) bleibt konsistent über beide Apps hinweg, inklusive 3×3-App-Switcher (Spec 002) und Avatar-Menü. Die Suchleiste in `.top-bar` sucht innerhalb von `/tasks` direkt in den Tasks (`action="/tasks"`).
  - Die **Seitenleiste** (`<aside class="side">`) zeigt bei `active_app == "tasks"` die Aufgaben-Navigation statt der Drive-Ordner:
    - **Smart-Ansichten** mit Zähler-Badges: Heute, Demnächst (7 Tage), Überfällig (hervorgehoben mit `--neg`), Mir zugewiesen, Alle, Erledigt.
    - Trennlinie + Abschnitt **Meine Listen** mit Farb-Punkt, offenem Zähler, „+ Neue Liste“-Button und Teilen-/Bearbeiten-Menü je Liste.
    - Trennlinie + Abschnitt **Mit mir geteilt** (mit Hinweis auf Lese-/Schreibrecht).
    - Unten wie gewohnt: Admin-Link (für Admins), Einstellungen, Abmelden.

#### Hauptbereich & Detail-Panel

- **Kopfzeile der Ansicht:** Titel der Smart-Ansicht oder Liste, bei eigenen Listen Button „Teilen“ (Modal analog zum Drive-Freigabedialog mit Benutzern/Gruppen und Lesen/Bearbeiten).
- **Filter- und Sortierleiste:** Chips/Dropdowns für Tag, Priorität, Assignee (bei geteilten Listen), Sortierung und Toggle „Erledigte anzeigen“.
- **Schnelleingabe:** Einzeiliges Eingabefeld „Neue Aufgabe hinzufügen…“ oben in der Liste (bei Smart-Ansichten mit Listen-Auswahl, Standard erste eigene Liste); Enter legt den Task direkt an.
- **Task-Zeilen:**
  - Checkbox (Offen/Erledigt; bei `read`-Listen `disabled`), Titel (durchgestrichen wenn erledigt), Prioritäts-Indikator (`Hoch` rot/akzent, `Mittel` warm, `Niedrig` dezent), Fälligkeits-Badge (`Heute`, `Morgen`, Datum; überfällig mit `--neg-soft` / `--neg`), Tag-Chips, Assignee-Initialen/Avatar, Büroklammer-Symbol bei vorhandenen Drive-Verknüpfungen.
- **Detail-Panel rechts** (öffnet bei Klick auf einen Task, analog zum Details-Panel in Drive):
  - Bearbeitungsformular für Name, Beschreibung (mit Vorschau/Link-Rendering für `http://`/`https://`), Liste, Priorität, Fälligkeitsdatum (`<input type="date">`), Assignee-Dropdown, Tag-Eingabe mit `<datalist>`-Vorschlägen und Tag-Chips, Abschnitt **Verknüpfte Dateien** (Liste der verknüpften Dateien mit Link in Drive + „Datei verknüpfen“-Picker über `/api/children`, analog zum Ordnerbaum in `browser.js`) sowie „Löschen“-Button.
- **JSON-Proxy-Routen in `crema`:** `/tasks`, `/tasks/list/{id}`, `/api/tasks/*` (leitet mit Benutzer-Cookie an `boiler` weiter, sodass Checkbox-Toggle, Schnelleingabe, Filter und Detail-Änderungen flüssig ohne Seiten-Reload funktionieren).
- **App-Code-Struktur:** Neues Modul `crates/crema/src/ui/tasks.rs` (plus `tasks.css` / `tasks.js` per `include_str!`, analog zu `ui/browser.rs`).

## 6. Sicherheit und Datenschutz

- **App-Berechtigung (Spec 002):** `boiler` erzwingt `require_app("tasks")` auf allen `/api/tasks*`-Endpunkten; `crema` prüft `me.has_app("tasks")` auf allen `/tasks*`-Routen (`403 Forbidden`).
- **Gruppen- und Listenrechte:** Jede Lese- und Schreiboperation auf Listen und Tasks prüft die effektive Berechtigung (`owner` / `write` / `read`) unter Berücksichtigung direkter Freigaben und aktueller Gruppenmitgliedschaften. Bei `read` + `write` über verschiedene Gruppen gewinnt das höhere Recht (`write`).
- **Kein Metadaten-Leak bei Drive-Verknüpfungen:** Unberechtigte Betrachter einer geteilten Task-Liste sehen keine Namen oder Pfade von verknüpften privaten Drive-Dateien (`accessible: false`).
- **XSS-Schutz:** Titel, Beschreibungen, Listennamen und Tags werden immer vollständig HTML-escaped. Die automatische Link-Erkennung in Beschreibungen wandelt ausschließlich wohlgeformte `http://`- und `https://`-URLs in `<a target="_blank" rel="noopener noreferrer">` um.

## 7. Tests

**`boiler` (Unit & Integration):**
- Listen-CRUD inkl. Kaskadenlöschung (Tasks, Tags, Attachments, Shares).
- Listen-Freigaben an Benutzer und Gruppen: `read` darf lesen, aber weder Tasks anlegen/ändern/löschen (`403`) noch die Liste teilen/löschen (`403`); `write` darf Tasks bearbeiten, aber nicht die Liste löschen/teilen (`403`); Kombination aus `read`- und `write`-Gruppe ergibt `write`.
- Task-CRUD: Validierung von `due_date`, Prioritäten, Tag-Normalisierung, Verschieben zwischen Listen (Prüfung auf Schreibrecht in Quell- und Zielliste), Assignee-Prüfung.
- Smart-Ansichten (`today`, `upcoming`, `overdue`, `assigned`, `all`, `completed`) sowie Suche (`q`) und Filter (`tag`, `priority`, `assignee`).
- Drive-Verknüpfungen: Hinzufügen ohne Leserecht → `403`/`404`; Lesen durch berechtigten vs. unberechtigten Mitbenutzer einer geteilten Liste (`accessible: true` mit Name/Pfad vs. `accessible: false` ohne Metadaten).
- App-Guard (Spec 002): Deaktiviert ein Admin `tasks` für die Gruppe des Benutzers, liefern alle `/api/tasks*`-Endpunkte `403 Forbidden`.

**`crema` (`crates/crema/tests/web_ui.rs`):**
- `/tasks` rendert die Aufgaben-Seitenleiste, Smart-Ansichten, Listen und Tasks (DE und EN).
- Ist `tasks` für den Benutzer deaktiviert (`me.apps` enthält `tasks` nicht), antwortet `/tasks` mit `403 Forbidden`.
- Link-Rendering in der Beschreibung escaped HTML (`<script>` bleibt Text) und macht nur `http://`/`https://`-URLs anklickbar (`rel="noopener noreferrer"`).
- Nicht zugängliche Drive-Attachments zeigen einen neutralen Hinweis ohne Dateinamen.

## 8. Umsetzung in Schritten

1. **Core & Boiler-Datenmodell + API:** `tasks`-Modelle in `core`, SQLite-Tabellen, Registrierung von `tasks` in `builtin_apps()` (Spec 002), Listen-/Share-/Task-Endpunkte inkl. Attachment-Prüfung und Tests.
2. **Crema Grundansicht:** App-spezifische Seitenleiste in `shell_page`, `ui/tasks.rs` (+ CSS/JS) mit Smart-Ansichten, Listenverwaltung, Schnelleingabe, Abhaken, Filter/Suche und i18n (DE/EN).
3. **Crema Detail-Panel, Teilen & Drive-Picker:** Bearbeitungs-Panel rechts, Listen-Freigabedialog (Benutzer & Gruppen), Assignee-Auswahl, Tag-Autovervollständigung und Drive-Datei-Picker inkl. UI-Tests.

## 9. Getroffene Entscheidungen

1. **Teilen & Zusammenarbeit:** Task-Listen können mit Benutzern und Gruppen geteilt werden (`read` / `write`), inkl. optionalem Assignee pro Task.
2. **Status & Ansicht:** Klassische Listenansicht mit Checkbox (**Offen / Erledigt**), kein Kanban.
3. **Funktionsumfang v1:** Keine Subtasks und keine wiederkehrenden Aufgaben.
4. **Priorität & Fälligkeit:** 4 Stufen (*Keine / Niedrig / Mittel / Hoch*) und reines Fälligkeitsdatum (`YYYY-MM-DD`).
5. **Tags:** Freie Text-Tags mit Vorschlägen aus vorhandenen Tags.
6. **Beschreibung:** Mehrzeiliger Reintext mit automatisch erkannten anklickbaren Links.
7. **Smart-Ansichten:** *Heute*, *Demnächst* (7 Tage), *Überfällig*, *Mir zugewiesen*, *Alle*, *Erledigt*.
8. **Drive-Verknüpfungen:** Direkt enthalten (über `node_id` mit `check_node_access`-Prüfung).
9. **Suche:** Eigene Suche & Filter in `boiler` (SQLite), keine `cupping`-Indexierung.
10. **CalDAV:** Nicht-Ziel dieser Spec (späterer, eigener Schritt).
11. **Name & Route:** „Aufgaben“ (DE) / „Tasks“ (EN) unter `/tasks` (`app_id = "tasks"`).
