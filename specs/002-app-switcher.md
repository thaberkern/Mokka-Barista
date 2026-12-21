# Spec 002: App-Umschaltung in der Headerleiste und App-Freigabe je Benutzergruppe

Status: Umgesetzt (v0.24.0) · Stand: 2026-12-21 · Betroffen: `core`, `boiler`, `crema`

## 1. Ziel

Die Headerleiste in `crema` erhält eine **App-Umschaltung** als 3×3-Quadrat-Icon (wie bei Google Workspace) mit Aufklappmenü. Darüber wechseln Benutzer zwischen den eingebauten Mokka-Barista-Apps (aktuell „Dateien“ / „Files“) und optionalen, von Administratoren gepflegten externen App-Links.

Administratoren können für jede **Benutzergruppe** individuell festlegen, welche Apps aktiviert oder deaktiviert sind. Die Freigabe wird sowohl in der Weboberfläche (`crema`) als auch im Backend (`boiler`) durchgesetzt.

## 2. Ist-Zustand

- `crema` rendert alle angemeldeten Seiten über `shell_page` in `crates/crema/src/ui.rs`. Die Headerleiste (`<header class="top-bar">`) enthält links die Suchleiste (`.search-pill`) und rechts `.top-actions` mit dem Details-Schalter (`toggleDetails()`) und dem Profil-/Avatar-Menü (`#profile-menu`).
- `boiler` verwaltet Benutzer, Gruppen und Gruppenmitgliedschaften in SQLite (`users`, `groups`, `group_members` in `crates/boiler/src/storage.rs`).
- Der Admin-Bereich in `crema` (`/admin`) liest seinen Gesamtstand aus `GET /api/admin/overview` (`AdminOverview`) und rendert Tabs über `?tab=users|groups|spaces`.
- Es existiert bislang kein Konzept für mehrere Apps oder App-Berechtigungen; die gesamte Anwendung entspricht implizit der Dateien-App.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Die Headerleiste (`.top-bar`) zeigt rechts in `.top-actions` (links neben dem Avatar-Menü) ein **3×3-Quadrat-Icon** als Button mit Aufklappmenü (App-Switcher). |
| F2 | Das 3×3-Icon ist für angemeldete Benutzer **immer sichtbar**, auch wenn aktuell nur eine App verfügbar ist. |
| F3 | Die aktuell umgesetzte Dateiverwaltung ist als eingebaute App (`id = "drive"`) im Menü enthalten und heißt sprachabhängig **„Dateien“** (DE) bzw. **„Files“** (EN). Die gerade aktive App ist im Menü visuell hervorgehoben. |
| F4 | Neben fest im Code registrierten Apps können Administratoren **externe App-Links** (Name, URL, Icon, Sortierreihenfolge) anlegen, bearbeiten und löschen. Externe Links öffnen in einem neuen Tab (`target="_blank" rel="noopener noreferrer"`). |
| F5 | Administratoren können Apps **pro Benutzergruppe** aktivieren oder deaktivieren. Die eingebaute Basis-App `drive` ist immer aktiv und lässt sich nicht deaktivieren. |
| F6 | Effektive App-Berechtigung eines Benutzers: **ODER-Verknüpfung** über alle seine Gruppen (eine App ist verfügbar, sobald mindestens eine Gruppe sie aktiviert hat). Standardwert ist **Opt-out** (für neu angelegte Gruppen sowie für Benutzer ohne Gruppenmitgliedschaft sind Apps standardmäßig aktiviert). |
| F7 | Benutzer mit Rolle `admin` haben **immer Zugriff auf alle Apps** (eingebaute und externe), unabhängig von ihren Gruppenmitgliedschaften. |
| F8 | Im Admin-Bereich (`/admin`) erfolgt die Gruppen-Freigabe über Schalter direkt im Tab **„Gruppen“**; ein zusätzlicher Tab **„Apps“** zeigt die eingebauten Apps und verwaltet die externen App-Links. |
| F9 | Jede eingebaute App lässt sich auf iOS („Zum Home-Bildschirm“) separat als eigenständige Web-App mit **eigenem Icon**, **eigenem Namen** (nur App-Name, z. B. „Dateien“ / „Aufgaben“) und **eigener Start-URL** installieren. Im Standalone-Modus wird der 3×3-App-Switcher im Header ausgeblendet. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **Durchsetzung im Backend und in der UI:** Deaktivierte Apps erscheinen weder im App-Switcher noch sind ihre UI-Routen in `crema` oder ihre API-/WebDAV-/TUS-Endpunkte in `boiler` nutzbar (`403 Forbidden`). |
| N2 | **Konsistentes Design:** Icon, Popover und Admin-Steuerelemente nutzen ausschließlich die bestehenden Harbor-Mint-Design-Tokens (`--surface`, `--border`, `--accent`, …) im Light- und Dark-Mode. |
| N3 | **Barrierefreiheit & Bedienung:** Der App-Switcher ist per Tastatur bedienbar (`aria-haspopup="true"`, `aria-expanded`, Schließen per `Esc` und Klick außerhalb; gegenseitiges Schließen mit `#profile-menu`). |
| N4 | **Sichere externe Links:** Nur `http://`- und `https://`-URLs sind zulässig; alle Texte werden HTML-escaped. |

## 4. Nicht-Ziele

- Einzelbenutzer-Überschreibungen außerhalb von Benutzergruppen.
- Single Sign-On (OIDC/SAML) oder Token-Weitergabe an externe verlinkte Apps.
- Deaktivierbarkeit der Basis-App `drive` (diese bleibt stets verfügbar, damit kein Benutzer ohne Startseite landet).
- Dynamische Plugins oder Laufzeit-Nachladen von Rust-Code für interne Apps; neue interne Apps werden im Code registriert.
- Eigenständige Homescreen-Icons für externe App-Links (diese liegen auf fremden Domains und bringen ihr eigenes Manifest/Touch-Icon mit).

## 5. Entwurf

### 5.1 App-Modell (`mokkabarista-core`)

Neue Typen in `crates/core/src/model.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    Builtin,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,            // z. B. "drive" oder UUID für externe Links
    pub kind: AppKind,
    pub name: String,          // bei Builtin Fallback/Key; crema lokalisiert "drive" (Dateien/Files)
    pub url: String,           // "/" für drive, https://… für External
    pub icon: String,          // vordefinierter Icon-Schlüssel (z. B. "folder", "globe", "calendar", "mail", "chat", "notes", "code")
    pub sort_order: i32,
    pub always_enabled: bool,  // true für "drive"
}
```

Erweiterungen bestehender Modelle:
- `GroupInfo` erhält `#[serde(default)] pub disabled_apps: Vec<String>` (speichert explizit deaktivierte App-IDs – passt direkt zur Opt-out-Semantik).
- `AdminOverview` erhält `#[serde(default)] pub apps: Vec<AppInfo>`, damit `/admin` weiterhin alle Daten aus einem Aufruf bezieht.

### 5.2 Berechtigungslogik

Die Auswertung `effective_apps(user, user_groups, all_apps)` lebt zentral in `boiler` (und optional als Hilfsfunktion in `core`):

1. Ist `user.role == UserRole::Admin` → **alle** Apps in `all_apps` sind aktiv.
2. Für jede App `app` in `all_apps`:
   - Ist `app.always_enabled` (`drive`) → **aktiv**.
   - Hat der Benutzer **keine** Gruppe → **aktiv** (Opt-out-Standard).
   - Hat der Benutzer Gruppen `G` → **aktiv**, genau dann wenn es mindestens eine Gruppe `g ∈ G` gibt, für die `app.id` **nicht** in `g.disabled_apps` steht (ODER-Verknüpfung).

Diese Regel stellt sicher:
- Eine neue Gruppe hat zunächst `disabled_apps = []` → alle Apps aktiv (Opt-out).
- Eine neue App (eingebaut oder extern) ist automatisch für alle Gruppen aktiv, bis ein Admin sie gezielt für einzelne Gruppen deaktiviert.
- Ist ein Benutzer in Gruppe A (App aus) und Gruppe B (App an), greift die ODER-Verknüpfung → App an.

### 5.3 Datenhaltung & API (`mokkabarista-boiler`)

#### SQLite-Schema (`crates/boiler/src/storage.rs`)

Zwei neue Tabellen (per `CREATE TABLE IF NOT EXISTS` in `Storage::open`):

```sql
CREATE TABLE IF NOT EXISTS external_apps (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  url         TEXT NOT NULL,
  icon        TEXT NOT NULL DEFAULT 'globe',
  sort_order  INTEGER NOT NULL DEFAULT 100,
  created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS group_app_overrides (
  group_id    TEXT NOT NULL,
  app_id      TEXT NOT NULL,
  enabled     INTEGER NOT NULL,   -- 0 = deaktiviert, 1 = aktiviert
  PRIMARY KEY (group_id, app_id)
);
```

- Eingebaute Apps (aktuell `drive`) werden im Code in einer Registry (`builtin_apps()`) definiert und mit `external_apps` zusammengeführt, sortiert nach `(sort_order, name)`.
- Beim Löschen einer Gruppe (`delete_group`) oder einer externen App (`delete_external_app`) werden zugehörige Zeilen in `group_app_overrides` innerhalb derselben Transaktion mitgelöscht.
- Versucht ein Admin `drive` (`always_enabled = true`) für eine Gruppe zu deaktivieren, antwortet `boiler` mit `400 Bad Request` (`app_always_enabled`).

#### Endpunkte

- **Benutzer-API (authentifiziert):**
  - `GET /api/apps` → liefert `Vec<AppInfo>` der für den angemeldeten Benutzer effektiven Apps.
  - Alternativ bzw. zusätzlich kann `GET /api/me` um `apps: Vec<AppInfo>` (mit `#[serde(default)]`) ergänzt werden, sodass `crema` pro Seitenaufruf keinen zusätzlichen HTTP-Roundtrip an `boiler` braucht.
- **Admin-API (nur Rolle `admin`):**
  - `GET /api/admin/apps` → alle registrierten Apps (eingebaut + extern).
  - `POST /api/admin/apps` → neuen externen App-Link anlegen (`name`, `url`, `icon`, `sort_order`).
  - `PATCH /api/admin/apps/{app_id}` → externen App-Link bearbeiten (`400` für eingebaute Apps).
  - `DELETE /api/admin/apps/{app_id}` → externen App-Link löschen (`400` für eingebaute Apps).
  - `PUT /api/admin/groups/{group_id}/apps/{app_id}` mit `{ "enabled": bool }` → App für eine Gruppe aktivieren/deaktivieren.

#### Durchsetzung im Backend

- `Storage::user_has_app(&self, user_id: &str, role: UserRole, app_id: &str) -> Result<bool, StorageError>` prüft die Berechtigung nach Abschnitt 5.2.
- Ein kleiner Guard/Helper `require_app(&state, &auth, "drive")` (bzw. für künftige App-IDs) liefert bei `false` `403 Forbidden`.
- Für `drive` ist die Prüfung aufgrund von `always_enabled = true` derzeit immer erfüllt; der Guard wird dennoch an den App-Routen verankert, damit künftige deaktivierbare Apps (z. B. Kalender, Kontakte, Notizen) dasselbe Schutzmuster nutzen.

### 5.4 Web-UI (`mokkabarista-crema`)

#### Headerleiste & 3×3-Icon (`crates/crema/src/ui.rs`)

- In `shell_page` wird in `<div class="top-actions">` vor dem Profil-Menü ein App-Switcher eingefügt:
  - Button mit 3×3-Quadrat-SVG (`APP_GRID_ICON_SVG`, 9 abgerundete `<rect>` im 3×3-Raster, `20×20`), `title` / `aria-label` („Apps“), `aria-haspopup="true"`, `aria-expanded="false"`.
  - Popover `#app-switcher-menu` (analog zu `#profile-menu` als `.dropdown-menu.app-menu`), dargestellt als kompaktes Kachelraster (3 Spalten, z. B. `width: 280px`, `display: grid; grid-template-columns: repeat(3, 1fr); gap: .35rem`).
  - Jede App-Kachel zeigt ihr Icon (32–36 px Kachel mit `--surface-2` / `--accent-soft` bei aktiver App) und darunter den Namen (einzeilig/zweizeilig mit Ellipsis).
  - Für `drive` wird der lokalisierte Name aus `i18n.rs` verwendet (`Dateien` / `Files`), verlinkt auf `/`.
  - Externe Apps erhalten `target="_blank" rel="noopener noreferrer"` und optional ein kleines Extern-Icon beim Hover.
  - Öffnet der Benutzer das App-Menü, schließt sich `#profile-menu` (und umgekehrt); `Esc` oder Klick außerhalb schließt beide.

#### Admin-Bereich (`/admin`)

1. **Tab „Gruppen“ (`?tab=groups`):**
   - In jeder Gruppenkarte erscheint ein Abschnitt „Apps“ mit Schaltern/Checkboxen für alle vorhandenen Apps.
   - `drive` wird als aktiviert und `disabled` (mit kurzem Hinweis „Basis-App, immer aktiv“) dargestellt.
   - Änderungen senden `POST /admin/groups/{group_id}/apps/{app_id}` → `crema` ruft `PUT /api/admin/groups/{group_id}/apps/{app_id}` bei `boiler` auf und leitet mit `?tab=groups&status=…` zurück.
2. **Neuer Tab „Apps“ (`?tab=apps`):**
   - **Abschnitt „Eingebaute Apps“:** schreibgeschützte Liste der im Code registrierten Apps (aktuell `drive` – Dateien/Files, Hinweis „Immer aktiv“).
   - **Abschnitt „Externe App-Links“:** Toolbar mit Button „Neuer App-Link“ (Modal mit Name, URL, Icon-Auswahl aus festem SVG-Set, Sortiernummer) sowie Liste der angelegten Links mit Bearbeiten- und Löschen-Aktion (`POST /admin/apps`, `/admin/apps/{id}/edit`, `/admin/apps/{id}/delete`).
   - Neue Status-Schlüssel (`app_created`, `app_updated`, `app_deleted`, `app_invalid_url`, `group_app_updated`, …) in `lib.rs`, `ui.rs` und `i18n.rs` (DE/EN).

#### Datenfluss in `crema`

- `MeInfo` erhält `#[serde(default)] pub apps: Vec<AppInfo>`, befüllt durch `boiler` in `GET /api/me`. Dadurch hat `shell_page` auf jeder Seite automatisch die erlaubten Apps ohne zusätzliche Anfrage.
- Führt `crema` später Routen für weitere interne Apps ein, prüft der jeweilige Handler `me.has_app("<app_id>")` und antwortet andernfalls mit einer `403`-Fehlerseite.

### 5.5 Homescreen-Installation (iOS / PWA) je eingebauter App

Jede eingebaute App (z. B. `drive`, künftig `tasks` aus Spec 003 usw.) stellt eigene PWA- und iOS-Metadaten bereit, sodass Benutzer sie auf einem iOS-Gerät über „Teilen → Zum Home-Bildschirm“ unabhängig voneinander ablegen können.

#### App-spezifisches `<head>` in `shell_page`

`shell_page` erhält die aktive eingebaute App (`active_app`, Standard `"drive"`) und setzt im `<head>` statt der bisherigen globalen Pfade die Endpunkte der jeweiligen App:

```html
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-status-bar-style" content="default">
<meta name="apple-mobile-web-app-title" content="{App-Name}">
<link rel="apple-touch-icon" sizes="180x180" href="/apps/{app_id}/apple-touch-icon.png">
<link rel="icon" type="image/svg+xml" href="/apps/{app_id}/favicon.svg">
<link rel="icon" href="/apps/{app_id}/favicon.ico" sizes="32x32">
<link rel="manifest" href="/apps/{app_id}/manifest.webmanifest">
```

- Der vorgeschlagene Homescreen-Name (`apple-mobile-web-app-title` und `short_name` im Manifest) ist **nur der App-Name** in der aktiven Sprache (z. B. `Dateien` / `Files`, `Aufgaben` / `Tasks`), ohne „Mokka“-Präfix.
- Die bisherigen Root-Pfade (`/manifest.webmanifest`, `/apple-touch-icon.png`, `/favicon.svg`, `/favicon.ico`) bleiben als Alias auf `drive` bestehen.

#### Manifest pro App (`/apps/{app_id}/manifest.webmanifest`)

Für jede eingebaute App liefert `crema` ein eigenes Web-App-Manifest (mit `Content-Type: application/manifest+json`, `Cache-Control: public, max-age=86400`), z. B. für `tasks`:

```json
{
  "id": "/apps/tasks",
  "name": "Aufgaben",
  "short_name": "Aufgaben",
  "start_url": "/tasks",
  "scope": "/",
  "display": "standalone",
  "background_color": "#F5F7FA",
  "theme_color": "#0B2545",
  "icons": [
    { "src": "/apps/tasks/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any maskable" },
    { "src": "/apps/tasks/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any maskable" },
    { "src": "/apps/tasks/favicon.svg", "sizes": "any", "type": "image/svg+xml" }
  ]
}
```

- **Warum `scope: "/"` statt `scope: "/tasks"`?** Läuft die Session ab, leitet `crema` auf `/login` um; zudem können Apps auf gemeinsame Endpunkte oder Drive-Dateien verlinken. Mit `scope: "/"` bleibt diese Navigation unter iOS innerhalb des Standalone-Fensters statt ein Safari-Overlay zu öffnen. Durch `id` und `start_url` startet jedes Homescreen-Icon dennoch direkt in seiner eigenen App.
- **Login-Rücksprung (`?next=`):** Leitet `crema` eine nicht angemeldete Anfrage (z. B. `/tasks`) auf `/login` um, hängt es `?next=<relativer_pfad>` an (nur sichere interne Pfade mit führendem `/` und ohne `//`), sodass man nach der Anmeldung wieder in der gestarteten App landet.

#### Icon-Familie mit Wiedererkennungswert

- Alle eingebauten Apps teilen sich den **Harbor-Mint-Kachelstil** (`#0B2545` marineblaue Fläche, `#3EE6B0` Mint-Akzent, Motiv in der 80-%-Schutzzone wie in `crates/crema/assets/brand/README.md`), sodass sie auf dem iOS-Homescreen optisch als zusammengehörige Mokka-Barista-Familie erkennbar sind.
- `drive` behält die bestehende Mokka-Tasse (`crates/crema/assets/brand/mokka-mark-fullbleed.svg`).
- Jede weitere eingebaute App erhält unter `crates/crema/assets/apps/{app_id}/` eigene SVG-Quellen und daraus (über `render.mjs`) erzeugte PNG-/ICO-Dateien (`apple-touch-icon.png` 180×180, `icon-192.png`, `icon-512.png`, `favicon.ico`, `favicon.svg`), die per `include_bytes!` in `crema` eingebettet werden.

#### Verhalten im Standalone-Modus

- Wird eine App im Standalone-Modus gestartet, blendet `crema` den **3×3-App-Switcher im Header aus**, sodass sich jede Homescreen-App wie eine eigenständige App verhält:
  - CSS: `@media (display-mode: standalone) { .app-switcher { display: none; } }`
  - Zusätzlich für ältere iOS-WebKit-Varianten im kleinen Head-Skript: `if (window.navigator.standalone) document.documentElement.classList.add('is-standalone');` mit `.is-standalone .app-switcher { display: none; }`.

## 6. Sicherheit

- **URL-Validierung:** `boiler` prüft beim Anlegen/Ändern externer App-Links, dass `url` mit `http://` oder `https://` beginnt, keine Steuerzeichen enthält und eine gültige Host-Angabe besitzt (`400 Bad Request` sonst). `crema` prüft das Schema beim Rendern zusätzlich defensiv (Abwehr von `javascript:`- oder `data:`-URLs).
- **Tabnabbing-Schutz:** Externe Links werden immer mit `target="_blank" rel="noopener noreferrer"` gerendert.
- **Autorisierung:** Alle `/api/admin/apps*`- und `/api/admin/groups/*/apps/*`-Endpunkte verlangen `UserRole::Admin` (`403` sonst).
- **Backend-Durchsetzung:** App-Guards in `boiler` verhindern, dass gesperrte interne Apps durch direkte API-/WebDAV-Aufrufe unter Umgehung von `crema` genutzt werden.

## 7. Tests

**`boiler` (Unit & Integration):**
- Berechtigungsmatrix:
  - Benutzer ohne Gruppe → alle Apps aktiv (Opt-out).
  - Benutzer in 1 Gruppe mit deaktivierter App → App nicht in `GET /api/apps` / `GET /api/me`.
  - Benutzer in 2 Gruppen (1× aus, 1× an) → App aktiv (ODER).
  - Admin in Gruppe mit deaktivierter App → App trotzdem aktiv (Admin-Bypass).
  - Versuch, `drive` für eine Gruppe zu deaktivieren → `400 Bad Request`.
- CRUD für externe Apps (Anlegen, Bearbeiten, Löschen, Ungültige URL wie `javascript:alert(1)` → `400`, Löschen einer Gruppe räumt `group_app_overrides` auf).
- Zugriffskontrolle: Nicht-Admin auf `/api/admin/apps` → `403`; App-Guard liefert `403` für deaktivierte App.

**`crema` (`crates/crema/tests/web_ui.rs`):**
- Headerleiste enthält den 3×3-App-Switcher-Button und `#app-switcher-menu` auch bei nur einer App (`drive`).
- Sprachabhängige Beschriftung: „Dateien“ bei `lang=de`, „Files“ bei `lang=en`.
- Externe App-Links werden mit `target="_blank" rel="noopener noreferrer"` gerendert; unerlaubte Schemata werden nicht als anklickbarer `href` ausgegeben.
- Admin-Seite `/admin?tab=apps` und `/admin?tab=groups` rendern App-Verwaltung und Gruppen-Schalter; Formular-POSTs leiten korrekt an `boiler` weiter.
- PWA-/iOS-Endpunkte: `GET /apps/drive/manifest.webmanifest` und `GET /apps/drive/apple-touch-icon.png` antworten mit `200`, korrektem Content-Type und gültigem Manifest (`id`, `start_url`, `scope: "/"`). Unbekannte `app_id` liefert `404`.
- `<head>` enthält die app-spezifischen `apple-touch-icon`-, `manifest`- und `apple-mobile-web-app-title`-Tags; Login mit `?next=/tasks` leitet nach erfolgreicher Anmeldung nach `/tasks` weiter (externe Redirect-Ziele wie `//evil.example` werden abgewiesen).

## 8. Umsetzung in Schritten

1. **Core & Boiler-Fundament:** Typen in `mokkabarista-core`, SQLite-Tabellen (`external_apps`, `group_app_overrides`), Berechtigungslogik + Guard, `GET /api/me` (`apps`) / `GET /api/apps`, Admin-Endpunkte und Tests.
2. **Crema Header-Umschalter & iOS/PWA-Grundlage:** 3×3-Icon, Aufklappmenü, Styles (Light/Dark), Tastaturbedienung, Standalone-Ausblendung, `/apps/{app_id}/*`-Manifest-/Icon-Routen, `?next=` beim Login, i18n (DE/EN) und UI-Tests.
3. **Crema Admin-UI:** App-Schalter im Tab „Gruppen“ und neuer Tab „Apps“ für Übersicht & externe Links inkl. Tests.

## 9. Getroffene Entscheidungen

1. **Mehrere Gruppen:** ODER-Verknüpfung (aktiv, sobald mindestens eine Gruppe die App freigibt).
2. **Standardwert & Benutzer ohne Gruppe:** Opt-out (Apps sind für neue Gruppen und Benutzer ohne Gruppe standardmäßig aktiv).
3. **Administratoren:** Rolle `admin` hat immer Zugriff auf alle Apps, unabhängig von Gruppenmitgliedschaften.
4. **Basis-App `drive`:** Immer aktiv und nicht deaktivierbar; Name im Menü sprachabhängig „Dateien“ (DE) / „Files“ (EN).
5. **Durchsetzung:** Sowohl in der UI (`crema`) als auch im Backend (`boiler`, `403 Forbidden`).
6. **App-Modell:** Feste Code-Apps plus von Admins konfigurierbare externe App-Links (öffnen im neuen Tab).
7. **Header-Darstellung:** 3×3-Quadrat-Icon rechts in `.top-bar` neben dem Avatar-Menü; immer sichtbar, auch bei nur einer App (ausgeblendet im Standalone-Modus).
8. **Admin-Oberfläche:** Gruppen-Freigaben direkt im Tab „Gruppen“, zusätzlich eigener Tab „Apps“ für Übersicht und externe Links.
9. **iOS-Homescreen-Apps:** Jede eingebaute App erhält eigene `/apps/{app_id}/*`-Icons und ein eigenes Manifest (`scope: "/"`, eigene `id` & `start_url`); Name unter dem Icon ist nur der App-Name, Icons teilen den Harbor-Mint-Kachelstil (`drive` behält die Mokka-Tasse); im Standalone-Modus wird der 3×3-App-Switcher ausgeblendet.
