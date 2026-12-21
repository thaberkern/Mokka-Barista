# Spec 005: Notizen-App („Notizen“ / „Notes“)

Status: Umgesetzt (v0.27.0) · Stand: 2026-12-21 · Baut auf: Spec 002 (`specs/002-app-switcher.md`), Spec 004 (`specs/004-mcp.md`) · Betroffen: `core`, `boiler`, `crema`

## 1. Ziel

Mokka Barista erhält eine eigenständige **Notizen-App** im Stil von Apple Notizen — erreichbar über den App-Switcher aus Spec 002 unter `/notes` sowie separat auf iOS als eigene Homescreen-App installierbar. Notizen werden intern als **Markdown-Dateien** (`.md`) gespeichert, liegen jedoch **völlig getrennt von „Dateien“ (Drive)** und erscheinen dort nicht.

Benutzer organisieren ihre Notizen in Ordnern, mit Tags und angepinnten Einträgen, fügen Bilder direkt ein, teilen einzelne Notizen oder Ordner mit anderen Benutzern und Gruppen und können ihre Notizen über die MCP-Schnittstelle (Spec 004) auch für AI Agents nutzbar machen.

## 2. Ist-Zustand

- Spec 002 stellt den 3×3-App-Switcher, gruppenbasierte App-Freigaben (`require_app`) sowie die separate iOS-/PWA-Homescreen-Installation (`/apps/{app_id}/*`) bereit.
- Spec 004 definiert das erweiterbare `McpAppProvider`-Modell unter `/mcp` mit App-Scopes (`<app_id>:read` / `<app_id>:write`).
- `crema` besitzt bereits einen Markdown-Viewer/-Editor für `.md`-Dateien in „Dateien“; das Harbor-Mint-Theme (Light/Dark) und i18n (DE/EN) sind etabliert.
- `boiler` speichert alle zustandsbehafteten Daten in `DATA_DIR` (SQLite + Blob-Speicher, bereits vom Backup-Skript `scripts/backup.sh` abgedeckt).

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Die App ist als eingebaute App (`id = "notes"`, `always_enabled = false`, URL `/notes`) in der App-Registry aus Spec 002 registriert und heißt **„Notizen“** (DE) bzw. **„Notes“** (EN) — inkl. eigenem iOS-Homescreen-Icon im Harbor-Mint-Stil. |
| F2 | **Speicherung außerhalb von „Dateien“:** Der Markdown-Inhalt jeder Notiz wird als eigene `.md`-Datei unter `DATA_DIR/notes/` (und eingebettete Bilder unter `DATA_DIR/notes/assets/`) gespeichert. Notizen sind nicht Teil des `nodes`-Dateibaums und erscheinen weder in „Dateien“ noch über WebDAV oder `drip`. |
| F3 | **Organisation:** Flache **Ordner** (1 Ebene: erstellen, umbenennen, sortieren, löschen), **Anpinnen** von Notizen am oberen Listenrand, **Tags** (`#tag` automatisch aus dem Markdown extrahiert und zusätzlich als Tag-Chips verwaltbar) sowie Smart-Ansichten: **Alle**, **Angepinnt**, **Mit mir geteilt**, **Zuletzt gelöscht**. |
| F4 | **Teilen:** Eigentümer können einzelne **Notizen** oder ganze **Ordner** mit Benutzern und Benutzergruppen teilen (`read` = Lesen, `write` = Bearbeiten). |
| F5 | **Zuletzt gelöscht:** Gelöschte Notizen landen in „Zuletzt gelöscht“, bleiben **30 Tage** lang wiederherstellbar und werden danach automatisch endgültig entfernt (inkl. `.md`-Datei und nicht mehr referenzierter Bilder). Manuelles endgültiges Löschen und Leeren sind ebenfalls möglich. |
| F6 | **3-Spalten-Layout:** Klassisches Apple-Notizen-Layout — links Ordner & Tags, Mitte durchsuchbare Notizenliste (Titel aus erster Zeile, 2-Zeilen-Vorschau, letztes Änderungsdatum, Pin-Symbol), rechts der Editor. Auf schmalen Bildschirmen / iOS werden die Spalten gestapelt mit klarer Zurück-Navigation. |
| F7 | **Editor:** Formatierungs-Toolbar (Überschrift, Fett, Kursiv, Aufzählung, Checkliste, Code, Link, Bild), direkt per Klick abhakbare **Checklisten** (`- [ ]` ↔ `- [x]`), **Autosave** (debounced, mit Statusanzeige „Gespeichert“) sowie Umschalter zwischen **Lese-/Vorschau-**, **Bearbeitungs-** und **Split-Modus**. |
| F8 | **Bilder in Notizen:** Bilder (PNG, JPEG, WebP, GIF) lassen sich per Paste (`Strg/⌘+V`), Drag & Drop oder Toolbar-Button direkt in eine Notiz einfügen und werden als `![alt](/api/notes/assets/{asset_id})` eingebunden. |
| F9 | **Volltextsuche:** Schnelle Suche über Titel, Markdown-Inhalt und Tags direkt in der Notizen-App via **SQLite FTS5** in `boiler`, kombinierbar mit Ordner- und Tag-Filter. |
| F10 | **Export:** Jede Notiz lässt sich als `.md`-Datei herunterladen oder optional als Kopie in einen gewählten Ordner in „Dateien“ (Drive) exportieren. |
| F11 | **MCP-Integration (Spec 004):** Bereitstellung von `notes_*`-Tools über `McpAppProvider` mit den Scopes `notes:read` und `notes:write`. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **App-Freigabe (Spec 002):** Ist `notes` für einen Benutzer deaktiviert, liefern alle `/api/notes*`-Endpunkte in `boiler`, `/notes*` in `crema` sowie `notes_*` im MCP `403 Forbidden`. |
| N2 | **Konfliktschutz beim Autosave:** Schreibvorgänge prüfen die letzte `version` / `updated_at` (Optimistic Locking, `409 Conflict`), sodass gleichzeitiges Bearbeiten auf zwei Geräten oder durch zwei Benutzer keine stillen Datenverluste verursacht. |
| N3 | **XSS-sicheres Markdown-Rendering:** Gerendertes HTML aus Markdown wird strikt bereinigt (kein rohes `<script>`, keine `javascript:`-Links, keine Inline-Event-Handler). |
| N4 | **Asset-Schutz:** Eingebettete Notiz-Bilder (`/api/notes/assets/{asset_id}`) sind nur für Benutzer abrufbar, die Leserecht auf die zugehörige Notiz besitzen (`403`/`404` sonst). |
| N5 | **Design & Sprache:** Harbor-Mint-Design-Tokens (Light & Dark Mode) und vollständige Lokalisierung in `i18n.rs` (DE/EN). |
| N6 | **Backup-Konformität:** Da `.md`-Dateien, Bilder und SQLite-Tabellen unter `DATA_DIR` liegen, sind sie ohne Änderungen am bestehenden Backup-/Restore-Skript automatisch mitgesichert. |

## 4. Nicht-Ziele

- Verschachtelte Unterordner (mehr als 1 Ordnerebene).
- Echtzeit-Mehrbenutzer-Bearbeitung (CRDT / WebSocket-Cursor); Optimistic Locking beim Speichern genügt.
- Clientseitige Einzelnotiz-Verschlüsselung mit separatem Passwort.
- Freihand-Skizzen / Apple-Pencil-Canvas.
- Indexierung von Notizen in `cupping` (die globale Dateisuche bleibt auf „Dateien“ beschränkt; Notizen nutzen ihr eigenes FTS5 in `boiler`).

## 5. Entwurf

### 5.1 Domain-Modelle (`mokkabarista-core`)

Neue Typen in `crates/core/src/model.rs` (oder `crates/core/src/notes.rs`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteSharePerm {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFolder {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub sort_order: i32,
    pub access: String,          // "owner" | "write" | "read"
    pub note_count: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: String,
    pub owner_id: String,
    pub folder_id: Option<String>,
    pub title: String,           // aus erster nicht-leerer Zeile (ohne führendes '#')
    pub excerpt: String,         // 2-Zeilen-Klartext-Vorschau (max. ~160 Zeichen)
    pub pinned: bool,
    pub tags: Vec<String>,
    pub access: String,          // "owner" | "write" | "read"
    pub version: i64,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteDetail {
    pub summary: NoteSummary,
    pub content: String,         // vollständiger Markdown-Inhalt aus DATA_DIR/notes/{id}.md
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteShare {
    pub id: String,
    pub resource_kind: String,   // "note" | "folder"
    pub resource_id: String,
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub target_name: String,
    pub perm: NoteSharePerm,
    pub created_at: i64,
}
```

### 5.2 Datenhaltung (`mokkabarista-boiler`)

#### Dateisystem unter `DATA_DIR` (getrennt von Drive)

```text
DATA_DIR/
  mokka.sqlite            # bestehende DB + neue Notes-Tabellen
  blobs/                  # Drive-Dateien (unverändert)
  notes/
    {note_id}.md          # atomar geschriebene UTF-8-Markdown-Datei (tmp + rename)
    assets/
      {asset_id}.{ext}    # eingebettete Bilder (png, jpg, webp, gif)
```

- Der Zugriff erfolgt strikt über geprüfte UUID-IDs (keine benutzerdefinierten Dateipfade → kein Path-Traversal möglich).
- Das Schreiben von `{note_id}.md` erfolgt atomar über eine temporäre Datei im selben Verzeichnis + `rename`.

#### SQLite-Schema (`crates/boiler/src/storage.rs`)

```sql
CREATE TABLE IF NOT EXISTS note_folders (
  id         TEXT PRIMARY KEY,
  owner_id   TEXT NOT NULL,
  name       TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS notes (
  id          TEXT PRIMARY KEY,
  owner_id    TEXT NOT NULL,
  folder_id   TEXT,                 -- NULL = ohne Ordner („Alle Notizen“)
  title       TEXT NOT NULL,
  excerpt     TEXT NOT NULL DEFAULT '',
  pinned      INTEGER NOT NULL DEFAULT 0,
  version     INTEGER NOT NULL DEFAULT 1,
  deleted_at  INTEGER,              -- NULL = aktiv, Unix-Timestamp = „Zuletzt gelöscht“
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS note_tags (
  note_id TEXT NOT NULL,
  tag     TEXT NOT NULL,
  source  TEXT NOT NULL DEFAULT 'inline', -- 'inline' (aus #tag) | 'manual'
  PRIMARY KEY (note_id, tag)
);

CREATE TABLE IF NOT EXISTS note_shares (
  id            TEXT PRIMARY KEY,
  resource_kind TEXT NOT NULL,      -- 'note' | 'folder'
  resource_id   TEXT NOT NULL,
  target_kind   TEXT NOT NULL,      -- 'user' | 'group'
  target_id     TEXT NOT NULL,
  perm          TEXT NOT NULL,      -- 'read' | 'write'
  created_at    INTEGER NOT NULL,
  UNIQUE(resource_kind, resource_id, target_kind, target_id)
);

CREATE TABLE IF NOT EXISTS note_assets (
  id           TEXT PRIMARY KEY,
  note_id      TEXT NOT NULL,
  content_type TEXT NOT NULL,
  ext          TEXT NOT NULL,
  size         INTEGER NOT NULL,
  created_by   TEXT NOT NULL,
  created_at   INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
  note_id UNINDEXED,
  title,
  body,
  tags,
  tokenize = 'unicode61 remove_diacritics 2'
);

CREATE INDEX IF NOT EXISTS idx_notes_owner_del ON notes(owner_id, deleted_at, pinned DESC, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_notes_folder    ON notes(folder_id, deleted_at);
CREATE INDEX IF NOT EXISTS idx_note_tags_tag   ON note_tags(tag);
CREATE INDEX IF NOT EXISTS idx_note_assets_note ON note_assets(note_id);
```

- **Titel-, Excerpt- & Tag-Ableitung:** Beim Speichern leitet `boiler` aus dem Markdown automatisch `title` (erste nicht-leere Zeile ohne führende `#`-Zeichen; Fallback „Unbenannte Notiz“), `excerpt` (Klartext-Auszug der Folgezeilen) sowie Inline-Tags (`#tag`, nicht innerhalb von Code-Blöcken) ab und aktualisiert `notes_fts` in derselben Transaktion.
- **30-Tage-Bereinigung:** Der bestehende periodische Cleanup-Task in `boiler::main` (wie beim Drive-Papierkorb) löscht Notizen mit `deleted_at < now - 30 Tage` endgültig (Zeilen in `notes`, `note_tags`, `note_shares`, `note_assets`, `notes_fts` sowie `{note_id}.md` und zugehörige Dateien in `DATA_DIR/notes/assets/`).
- **Löschen eines Ordners:** Verschiebt enthaltene Notizen standardmäßig nach `folder_id = NULL` („Alle Notizen“), damit keine Inhalte versehentlich verloren gehen, und entfernt zugehörige Ordner-Freigaben.

### 5.3 REST-API (`mokkabarista-boiler`, neues Modul `crates/boiler/src/notes.rs`)

Alle Endpunkte prüfen als erstes `require_app(&state, &auth, "notes")`.

**Ordner:**
- `GET /api/notes/folders` → eigene + geteilte Ordner, Smart-Ansicht-Zähler (`all`, `pinned`, `shared`, `trash`) und verfügbare Tags mit Häufigkeit.
- `POST /api/notes/folders` → neuen Ordner erstellen (`name`).
- `PATCH /api/notes/folders/{folder_id}` → umbenennen / Sortierung ändern (nur Eigentümer).
- `DELETE /api/notes/folders/{folder_id}` → Ordner löschen (nur Eigentümer).

**Notizen:**
- `GET /api/notes` → Liste von `NoteSummary` mit Query-Parametern:
  - `view=all|pinned|shared|trash` oder `folder_id=<id>`
  - `tag=<tag>`, `q=<suchbegriff>` (nutzt `notes_fts` mit Präfix-Suche)
- `POST /api/notes` → neue Notiz anlegen (`folder_id`, `content`, `pinned`, `tags`) → `201 Created` (`NoteDetail`).
- `GET /api/notes/{note_id}` → `NoteDetail` (erfordert mindestens `read`).
- `PUT /api/notes/{note_id}` → Inhalt/Ordner/Pin/Tags aktualisieren inkl. `expected_version` (`409 Conflict` bei veralteter Version; erfordert `owner` oder `write`).
- `DELETE /api/notes/{note_id}` → verschiebt in „Zuletzt gelöscht“ (`deleted_at = now`).
- `POST /api/notes/{note_id}/restore` → stellt eine gelöschte Notiz wieder her (nur Eigentümer).
- `DELETE /api/notes/{note_id}/purge` → löscht eine Notiz endgültig (nur Eigentümer).
- `POST /api/notes/trash/empty` → leert „Zuletzt gelöscht“ des aktuellen Benutzers.
- `POST /api/notes/{note_id}/export-drive` → legt eine `.md`-Kopie unter dem gewünschten Drive-Pfad an (erfordert `drive`-Zugriff + Schreibrecht auf den Zielordner; emittiert `FileUpserted`).

**Bilder & Freigaben:**
- `POST /api/notes/{note_id}/assets` → lädt ein Bild (PNG/JPEG/WebP/GIF, Limit z. B. 10 MB, Magic-Bytes-Prüfung) hoch und gibt `{ "id", "url": "/api/notes/assets/{id}" }` zurück (erfordert `owner` oder `write`).
- `GET /api/notes/assets/{asset_id}` → liefert das Bild mit `Cache-Control: private, max-age=86400` nach Rechteprüfung auf die zugehörige Notiz.
- `GET/POST/DELETE /api/notes/shares` (bzw. `/api/notes/{id}/shares` und `/api/notes/folders/{id}/shares`) → Freigaben für Benutzer und Gruppen verwalten (nur Eigentümer).

### 5.4 Web-UI (`mokkabarista-crema`)

- Neues Modul `crates/crema/src/ui/notes.rs` (plus `notes.css`, `notes.js` via `include_str!`), gerendert innerhalb von `shell_page` mit `active_app = "notes"`.
- **iOS-Homescreen-Assets (Spec 002):** Eigene Icons unter `crates/crema/assets/apps/notes/` (Harbor-Mint-Kachel `#0B2545` mit Mint-Notizblock-Motiv), ausgeliefert unter `/apps/notes/*`.
- **3-Spalten-Aufbau:**
  1. **Seitenleiste (links):** Smart-Ansichten (*Alle*, *Angepinnt*, *Mit mir geteilt*, *Zuletzt gelöscht*), Abschnitt *Ordner* (mit „+ Neuer Ordner“ & Teilen/Umbenennen/Löschen) und Abschnitt *Tags* (anklickbare Tag-Chips).
  2. **Notizenliste (Mitte):** Suchfeld, „+ Neue Notiz“-Button, kompakte Karten je Notiz (Titel, 2-Zeilen-Vorschau, Datum, Pin-Icon, Ordner-/Tag-Badge; angepinnte Notizen oben gruppiert).
  3. **Editor (rechts):**
     - Kopfzeile mit Ordner-Auswahl, Pin-Toggle, Teilen-Button, Modus-Umschalter (**Vorschau** | **Bearbeiten** | **Split**), Export-Menü (`.md` herunterladen / Kopie nach „Dateien“), Löschen-Button und Autosave-Indikator.
     - Formatierungs-Toolbar (H1/H2, Fett, Kursiv, Liste, Checkliste, Code, Link, Bild einfügen).
     - Interaktive Checklisten: Klick auf eine Checkbox im Vorschau- oder Split-Modus schaltet direkt die entsprechende `- [ ]`/`- [x]`-Zeile im Markdown um und triggert Autosave.
     - Paste (`clipboardData.files`) und Drag & Drop von Bildern laden automatisch nach `POST /api/notes/{id}/assets` hoch und fügen `![](…)` an der Cursor-Position ein.
     - Konfliktbanner bei `409 Conflict` mit Option „Neu laden“ oder „Als Kopie speichern“.
- **Responsive / iOS:** Unterhalb von 900 px wird jeweils eine Spalte angezeigt (Ordner → Liste → Editor) mit Zurück-Button oben, ideal für die Nutzung als iOS-Homescreen-App.

### 5.5 MCP-Integration (Spec 004)

Neuer `McpAppProvider` in `crates/boiler/src/mcp/notes.rs` (`app_id = "notes"`):

| Tool | Scope | Beschreibung |
|---|---|---|
| `notes_list` | `notes:read` | Listet Ordner und Notizen (`NoteSummary`, filterbar nach `view`, `folder_id`, `tag`). |
| `notes_search` | `notes:read` | Volltextsuche über `notes_fts` (Titel, Inhalt, Tags) innerhalb der zugänglichen Notizen. |
| `notes_read` | `notes:read` | Liefert den vollständigen Markdown-Inhalt und die Metadaten einer Notiz (`note_id`). |
| `notes_create` | `notes:write` | Erstellt eine neue Markdown-Notiz (optional in einem Ordner, mit `pinned` und `tags`). |
| `notes_update` | `notes:write` | Aktualisiert Inhalt, Ordner, Pin oder Tags einer bestehenden Notiz (mit optionaler `expected_version`). |
| `notes_trash` | `notes:write` | Verschiebt eine Notiz sicher in „Zuletzt gelöscht“ (kein `purge` über MCP). |

## 6. Sicherheit und Datenschutz

- **Strikte Trennung von Drive:** `DATA_DIR/notes/` ist über keinen WebDAV-, TUS-, OCS- oder `/api/files`-Endpunkt erreichbar; Dateinamen sind ausschließlich servergenerierte UUIDs.
- **Autorisierung:** Effektivrecht auf eine Notiz ergibt sich aus `owner` > direkte Notiz-Freigabe > Ordner-Freigabe (bei mehreren Gruppen gewinnt das höhere Recht `write` > `read`). Gelöschte Notizen (`deleted_at IS NOT NULL`) sind nur noch für den Eigentümer sichtbar.
- **Bild-Upload-Sicherheit:** Prüfung der Magic-Bytes (PNG/JPEG/WebP/GIF, kein SVG-Upload zur XSS-Vermeidung), Größenlimit (10 MB), Auslieferung mit `X-Content-Type-Options: nosniff` und Berechtigungsprüfung.
- **Markdown-XSS-Schutz:** Strikte HTML-Bereinigung im Markdown-Renderer (nur sichere Tags, Links nur `http://`, `https://`, `mailto:` und relative `/api/notes/assets/…`).
- **MCP-Schutz:** Alle `notes_*`-Tools unterliegen der doppelten Prüfung (Spec-002-App-Freigabe + PAT-Scope `notes:read`/`notes:write`) und werden im MCP-Audit-Log (Spec 004) protokolliert.

## 7. Tests

**`boiler` (Unit & Integration):**
- Ordner- & Notiz-CRUD inkl. atomarem Schreiben/Lesen von `DATA_DIR/notes/{id}.md` und Nachweis, dass Notizen nicht in `nodes`/WebDAV auftauchen.
- Ableitung von `title`, `excerpt` und Inline-`#tags` (ignoriert `#` in Code-Blöcken).
- SQLite-FTS5-Volltextsuche (inkl. Umlaute/Diakritika und Tag-Filter) sowie strikte Filterung nach Berechtigung.
- Optimistic Locking: `PUT` mit veralteter `expected_version` liefert `409 Conflict`.
- Freigaben für einzelne Notizen und Ordner (Benutzer & Gruppen, `read` vs. `write`, höheres Recht gewinnt).
- „Zuletzt gelöscht“: Wiederherstellen, manuelles `purge` sowie automatisches Bereinigen nach > 30 Tagen (inkl. Löschen der `.md`- und Asset-Dateien auf Platte).
- Bild-Assets: Upload-Validierung (ungültiger Typ / SVG → `400`), Rechteprüfung beim Abruf (`403` für unberechtigte Benutzer).
- Export nach Drive (`POST /api/notes/{id}/export-drive`): erstellt Datei in Drive und emittiert `FileUpserted`.
- App-Guard (`403` bei deaktivierter `notes`-App) und MCP-Tools (`notes_list`, `notes_search`, `notes_read`, `notes_create`, `notes_update`, `notes_trash` inkl. Scope-Prüfung).

**`crema` (`crates/crema/tests/web_ui.rs`):**
- `/notes` rendert 3-Spalten-Layout, Ordner, Smart-Ansichten, Notizenliste und Editor (DE/EN); liefert `403`, wenn `notes` deaktiviert ist.
- `/apps/notes/manifest.webmanifest` und `/apps/notes/apple-touch-icon.png` liefern `200` mit passendem Manifest (`start_url: "/notes"`, `scope: "/"`).
- Markdown-Vorschau escaped schädliches HTML (`<script>`, `javascript:`).

## 8. Umsetzung in Schritten

1. **Core & Boiler-Speicher + API:** Modelle in `core`, SQLite-Tabellen + `notes_fts`, `DATA_DIR/notes/`-Dateispeicher, Registrierung von `notes` in `builtin_apps()` (Spec 002), Ordner-/Notiz-/Share-/Asset-/Export-Endpunkte, 30-Tage-Cleanup und Tests.
2. **Crema Notizen-UI & iOS-Icons:** Harbor-Mint-App-Icons unter `crates/crema/assets/apps/notes/`, 3-Spalten-UI (`ui/notes.rs`, CSS/JS) mit Toolbar, klickbaren Checklisten, Autosave, Bild-Paste/Upload, Teilen-Dialog, Export und i18n (DE/EN).
3. **MCP-Provider (`notes_*`):** Anbindung an `McpAppProvider` aus Spec 004 inkl. Scope- und Audit-Tests.

## 9. Getroffene Entscheidungen

1. **Organisation:** Flache Ordner (1 Ebene) + Anpinnen + Tags + Smart-Ansichten (*Alle*, *Angepinnt*, *Mit mir geteilt*, *Zuletzt gelöscht*).
2. **Teilen:** Einzelne Notizen und ganze Ordner teilbar mit Benutzern und Gruppen (`read` / `write`).
3. **Löschen:** „Zuletzt gelöscht“ mit 30 Tagen Aufbewahrung, danach automatisches endgültiges Löschen.
4. **Speicherung:** Metadaten & FTS5 in SQLite + echte `.md`-Dateien unter `DATA_DIR/notes/` (und Bilder unter `DATA_DIR/notes/assets/`), strikt getrennt von „Dateien“ (Drive).
5. **Editor:** Formatierungs-Toolbar, direkt abhakbare Checklisten (`- [ ]`), Autosave (mit Optimistic Locking), Umschalter Lese-/Bearbeitungs-/Split-Modus sowie Bild-Upload per Paste/Drag & Drop.
6. **Layout:** 3-Spalten-Layout wie Apple Notizen (mobil/iOS gestapelt mit Zurück-Navigation).
7. **Suche:** SQLite FTS5 direkt in `boiler`, keine `cupping`-Indexierung.
8. **Export:** `.md`-Download sowie optionales Speichern als Kopie nach „Dateien“ (Drive).
9. **MCP (Spec 004):** Direkt eingeplant (`notes_list`, `notes_search`, `notes_read`, `notes_create`, `notes_update`, `notes_trash` mit `notes:read` / `notes:write`).
10. **Name, Route & iOS-Icon:** „Notizen“ (DE) / „Notes“ (EN) unter `/notes` (`app_id = "notes"`) inkl. eigenem iOS-Homescreen-Icon im Harbor-Mint-Stil (Spec 002).
