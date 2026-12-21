# Spec 009: Systemzustand, Health-Übersicht & Wartungsaktionen

Status: Umgesetzt · Stand: 2026-12-21 · Betroffen: `core`, `boiler`, `crema`, `cupping`, `ristretto`

## 1. Ziel

Betreiber sollen den **Gesamtzustand einer Mokka-Barista-Installation** auf einen Blick erfassen können — sowohl **über die Server-Konsole** (CLI-Subcommand in `mokkabarista-boiler`) als auch **über die Admin-Oberfläche von `crema`** (`/admin?tab=health`).

Beide Oberflächen greifen auf dieselbe aggregierte Datenbasis zu und zeigen:
- Erreichbarkeit, Antwortzeit, Version und Laufzeit aller Stack-Services (`boiler`, `crema`, `ristretto`, `imagor`, `cupping`, `collabora`),
- detaillierten Status der Volltext- und OCR-Indexierung (Warteschlange, Retry-Backoff, abgearbeitete Dokumente, fehlgeschlagene Jobs inkl. Fehlerliste),
- offene und verwaiste TUS-Uploads,
- Speicherplatz auf dem Daten-Volume, SQLite-Datenbankgrößen, Papierkorb- und Freigabe-Kennzahlen,
- persistente Betriebs- und Fehlerzähler (Thumbnail-Cache-Hits/Misses, `imagor`-Fehler, fehlgeschlagene interne Event-Zustellungen),
- Konfigurationshinweise auf unsichere Standard-Secrets.

Zusätzlich stehen direkt aus Web-UI und Konsole **Wartungsaktionen** bereit (fehlgeschlagene Index-Jobs erneut einreihen, verwaiste Uploads bereinigen, Volltext-Index neu aufbauen).

## 2. Ist-Zustand

- Alle Rust-Services (`boiler`, `crema`, `ristretto`, `cupping`) bieten lediglich einfache Liveness-Endpunkte (`GET /healthz` → `200 ok`).
- `cupping` stellt `GET /status` (`indexed`, `queued`, `failed`, `extractors`) bereit; `jobs.sqlite` speichert Jobs, `not_before`, `attempts` und Fehlerinformationen bereits persistent.
- `crema` zeigt auf `/admin` derzeit fünf kompakte Zähler-Karten (Benutzer, Gruppen, Spaces, Speicher, Suchindex), jedoch ohne Service-Ampeln, ohne Disk-Auslastung, ohne Fehlerdetails und ohne Wartungsaktionen.
- `ristretto` besitzt keinen `/status`-Endpunkt und erfasst keine Cache- oder `imagor`-Fehlerstatistiken.
- `boiler` speichert offene TUS-Uploads in `tus_uploads`, bietet aber keine Übersicht über verwaiste Uploads und kein persistentes Zählen fehlgeschlagener interner Events an `cupping`/`ristretto`.
- Für die Server-Konsole gibt es bisher nur `./scripts/smoke_compose.sh` als einfachen Smoke-Test, aber kein strukturiertes Health- und Wartungs-CLI.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | **Gesamt-Ampel:** Ein zentraler Health-Aggregator in `boiler` (`GET /api/admin/health`) berechnet einen Gesamtstatus (`ok`, `degraded`, `down`) sowie einen Einzelstatus je Service (`boiler`, `crema`, `ristretto`, `imagor`, `cupping`, `collabora`) inkl. Latenz (ms), Version und Uptime. |
| F2 | **Indexierungs-Status (`cupping`):** Anzeige von `indexed`, `queued` (aufgeschlüsselt in sofort fällig vs. im Retry-Backoff), `failed`, aktiven Extractors (`text`, `ocr` inkl. Sprachen, `pdf`, `office`), Worker-Anzahl sowie den letzten *N* (Standard: 20) fehlgeschlagenen Jobs mit Dateipfad, Fehlergrund, Versuchszahl und Zeitstempel. |
| F3 | **Upload-Status (`boiler`):** Anzeige aktiver TUS-Uploads und **verwaister TUS-Uploads** (Standard: älter als 24 Stunden) jeweils mit Anzahl und belegter Gesamtgröße. |
| F4 | **Speicher & Datenbestand (`boiler`):** Anzeige von Volume-Auslastung für `DATA_DIR` (belegt, frei, Prozent; Warnung ≥ 85 %, kritisch ≥ 95 %), SQLite-Datenbankgrößen (`boiler`, `cupping`), Gesamtanzahl Dateien/Ordner, Papierkorb (Anzahl + Größe) und aktiven Freigaben. |
| F5 | **Thumbnails & interne Events:** `ristretto` meldet über `GET /status` Cache-Dateianzahl, Cache-Größe auf Disk sowie **persistente** Zähler für Hits, Misses und `imagor`-Fehler. `boiler` erfasst **persistent** fehlgeschlagene interne Event-Zustellungen an `cupping` und `ristretto` inkl. letztem Fehlerzeitpunkt. |
| F6 | **Sicherheits-Hinweise:** Erkennung und Warnung bei aktiven Standard-Secrets/Credentials (`AUTH_PASS=admin`, `AUTH_TOKEN=dev-token`, `WOPI_SECRET=dev-wopi-secret`, `IMAGOR_SECRET=dev-secret`). |
| F7 | **Wartungsaktionen (UI & Konsole):** Drei gezielte Aktionen für Administratoren: (1) fehlgeschlagene Index-Jobs in `cupping` erneut einreihen, (2) verwaiste TUS-Uploads (> 24 h) in `boiler` bereinigen, (3) Volltext-Index in `cupping` komplett neu aufbauen (mit Bestätigung). |
| F8 | **Server-Konsole & Crema Admin-UI:** Ein neues CLI-Subcommand in `mokkabarista-boiler` (`health` und `repair ...`) mit menschenlesbarer Ausgabe, `--json`-Modus und eindeutigen Exit-Codes (`0` = ok, `1` = degraded, `2` = down) sowie ein neuer Admin-Tab `/admin?tab=health` in `crema`. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **Persistenz über Neustarts:** Alle Zähler und Fehlerzustände (`cupping`-Jobs, `ristretto`-Cache-/Fehlerstatistiken, `boiler`-Event-Fehlerzähler) werden in SQLite gespeichert und überleben Container-Neustarts und Updates. |
| N2 | **Kurze Antwortzeiten & Timeouts:** `boiler` fragt nachgelagerte Services parallel mit festem Timeout (Standard: 2 s) ab. Ein hängender oder ausgefallener Dienst blockiert niemals die gesamte Health-Antwort, sondern wird als `down` mit Fehlermeldung ausgewiesen. |
| N3 | **Keine Änderung an Upload-Hotpaths:** Die Upload-Auswertung nutzt die bestehende Tabelle `tus_uploads` (kein zusätzliches WebDAV-Upload-Fehlerprotokoll). |
| N4 | **Zugriffskontrolle:** Alle Health- und Wartungs-Endpunkte in `boiler` sind ausschließlich für Admins (oder das interne `AUTH_TOKEN`) zugänglich. Interne `/status`-Endpunkte von `cupping` und `ristretto` bleiben wie bisher nur im Compose-Netz erreichbar. |
| N5 | **Konsolen-Ergonomie:** Das CLI-Subcommand funktioniert direkt über `docker compose exec boiler mokkabarista-boiler health` (nutzt die Container-Umgebung) sowie lokal auf dem Host unter Auslesen von `AUTH_TOKEN` aus der lokalen `.env`. |
| N6 | **Design & Sprache:** Der neue Admin-Tab in `crema` folgt dem bestehenden Admin-Layout (Harbor-Mint-Tokens, Light/Dark Mode, responsive) und ist vollständig lokalisiert (DE/EN). |

## 4. Nicht-Ziele

- Prometheus-Exporter, Grafana-Dashboards oder historische Zeitreihen-Metriken (z. B. CPU-/RAM-Verlauf über Wochen).
- Protokollierung einzelner fehlgeschlagener WebDAV-`PUT`-Uploads (bewusst schlank gehalten über `tus_uploads`).
- Aktives Push-Alerting per E-Mail, Webhook oder Messenger (kann bei Bedarf extern über Cron + `mokkabarista-boiler health --json` / Exit-Code angebunden werden).
- Container-Neustarts oder Docker-Daemon-Zugriff aus der Web-UI heraus.

## 5. Entwurf

### 5.1 Überblick & Datenfluss

```text
  Crema Admin-UI (/admin?tab=health)           Server-Konsole
         │                                     (mokkabarista-boiler health)
         │ GET /api/admin/health                      │
         │ POST /api/admin/health/actions/...         │ HTTP mit AUTH_TOKEN (.env / Env)
         ▼                                            ▼
      ┌────────────────────────────────────────────────────┐
      │                boiler (Health-Aggregator)          │
      │  - Storage-Stats, Disk-Usage (DATA_DIR), SQLite    │
      │  - tus_uploads (aktiv vs. verwaist > 24h)          │
      │  - Persistente Event-Fehler (SQLite)               │
      │  - Secret-Hygiene-Prüfung                          │
      └──────┬───────────────┬───────────────┬─────────────┘
             │ parallel (2s) │               │
             ▼               ▼               ▼
       cupping /status   ristretto /status   collabora /hosting/discovery
       (Queue, Fehler,   (Cache, persist.    (Erreichbarkeit, Latenz)
        Extractors)       Hits/Misses/Err)
       + crema /healthz  + imagor /healthz (via ristretto)
```

### 5.2 Gemeinsame Domain-Modelle (`crates/core/src/health.rs`)

Neue geteilte Typen in `mokkabarista-core`, die von `boiler`, `crema`, `cupping` und `ristretto` verwendet werden:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthLevel {
    Ok,
    Degraded,
    Down,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceHealth {
    pub name: String,              // "boiler" | "crema" | "cupping" | "ristretto" | "imagor" | "collabora"
    pub status: HealthLevel,
    pub latency_ms: Option<u64>,
    pub version: Option<String>,
    pub uptime_secs: Option<u64>,
    pub detail: Option<String>,    // z. B. Fehlermeldung bei Down/Degraded
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedIndexJob {
    pub node_id: String,
    pub path: String,
    pub error: String,
    pub attempts: u32,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexingHealth {
    pub indexed: u64,
    pub queued: u64,
    pub queued_due: u64,           // not_before <= now
    pub queued_backoff: u64,       // not_before > now
    pub failed: u64,
    pub workers: u32,
    pub extractors: ExtractorFlags,
    pub ocr_languages: Option<String>,
    pub db_size_bytes: u64,
    pub recent_failures: Vec<FailedIndexJob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadHealth {
    pub active_tus: u64,
    pub active_tus_bytes: u64,
    pub stale_tus: u64,            // älter als 24h
    pub stale_tus_bytes: u64,
    pub stale_threshold_hours: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageHealth {
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub disk_used_percent: f32,
    pub db_size_bytes: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    pub trash_files: u64,
    pub trash_bytes: u64,
    pub active_shares: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailHealth {
    pub cache_files: u64,
    pub cache_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub imagor_errors: u64,
    pub last_error_at: Option<i64>,
    pub last_error: Option<String>,
    pub imagor_reachable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDeliveryHealth {
    pub cupping_failures: u64,
    pub cupping_last_error_at: Option<i64>,
    pub cupping_last_error: Option<String>,
    pub ristretto_failures: u64,
    pub ristretto_last_error_at: Option<i64>,
    pub ristretto_last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealthReport {
    pub status: HealthLevel,
    pub checked_at: i64,
    pub version: String,
    pub services: Vec<ServiceHealth>,
    pub indexing: Option<IndexingHealth>,
    pub uploads: UploadHealth,
    pub storage: StorageHealth,
    pub thumbnails: Option<ThumbnailHealth>,
    pub events: EventDeliveryHealth,
    pub warnings: Vec<String>,     // maschinenlesbare Warning-Codes (z. B. "default_auth_pass", "disk_high")
}
```

### 5.3 Erweiterungen in `cupping`

- **Erweiterung von `GET /status`:**
  - Rückgabe zusätzlicher Felder (abwärtskompatibel zu bestehenden Feldern `indexed`, `queued`, `failed`, `extractors`):
    - `queued_due` (`not_before <= now`) und `queued_backoff` (`not_before > now`),
    - `workers` (`EXTRACT_WORKERS`), `ocr_languages` (`OCR_LANGUAGES`), `uptime_secs`, `version`, `db_size_bytes` (`jobs.sqlite`),
    - `recent_failures` (bis zu 20 Einträge aus der Fehler-Spalte/Tabelle in `jobs.sqlite`, absteigend nach Zeitstempel).
- **Wartungs-Endpunkte (nur intern im Compose-Netz):**
  - `POST /admin/retry-failed`: Setzt alle fehlgeschlagenen Jobs zurück in die Queue (`attempts = 0`, `not_before = now`), liefert `{ "requeued": N }`.
  - `POST /admin/rebuild`: Leert Tantivy-Index & Job-Queue und stößt den Re-Index-Scan gegen `boiler` an, liefert `{ "started": true }`.

### 5.4 Erweiterungen in `ristretto`

- **Persistente Statistik-Datenbank (`CACHE_DIR/stats.sqlite`):**
  - Kleine SQLite-Tabelle `metrics (key TEXT PRIMARY KEY, value INTEGER NOT NULL)` + `last_error (id INTEGER PRIMARY KEY CHECK (id = 1), ts INTEGER, message TEXT)` im bestehenden `ristretto_cache`-Volume.
  - Bei jedem Cache-Hit, Cache-Miss und `imagor`-Fehler wird der jeweilige Zähler atomar inkrementiert.
- **Neuer Endpunkt `GET /status`:**
  - Ermittelt Anzahl und Gesamtgröße der Dateien in `CACHE_DIR` (ohne `stats.sqlite`), liest die persistenten Zähler aus `stats.sqlite`, prüft kurz `imagor` (internes HTTP-Ping mit kurzem Timeout) und liefert `ThumbnailHealth` plus `version` und `uptime_secs`.

### 5.5 Erweiterungen in `boiler`

- **Persistente Event-Fehler in `boiler`-SQLite (`storage.rs`):**
  - Neue Tabelle `service_event_stats (target TEXT PRIMARY KEY, failures INTEGER NOT NULL DEFAULT 0, last_error_at INTEGER, last_error TEXT)`.
  - In `events.rs` wird bei fehlgeschlagener Zustellung an `cupping` oder `ristretto` der entsprechende Eintrag aktualisiert.
- **TUS-Bestandsabfrage & Bereinigung (`storage.rs`):**
  - `tus_health(stale_before_ts)` liefert Anzahl & Byte-Summe für aktive (`created_at >= threshold`) und verwaiste (`created_at < threshold`) Einträge in `tus_uploads`.
  - `cleanup_stale_tus(stale_before_ts)` löscht verwaiste Einträge aus `tus_uploads` inkl. zugehöriger temporärer Upload-Dateien auf Disk und liefert `{ "removed": N, "freed_bytes": B }`.
- **Disk-Usage & Storage-Kennzahlen (`storage.rs`):**
  - Auslesen von `statvfs` (Unix) auf `DATA_DIR` für `disk_total_bytes`, `disk_used_bytes`, `disk_free_bytes`, `disk_used_percent`.
  - SQL-Abfragen für `total_files`, `total_dirs`, `trash_files`, `trash_bytes`, `active_shares` sowie Dateigröße der `boiler`-SQLite-Datei.
- **Health-Aggregator & Ampel-Regeln (`crates/boiler/src/health.rs`):**
  - `GET /api/admin/health` (Admin-Auth oder `AUTH_TOKEN`):
    - Fragt parallel (`tokio::join!`, Timeout je 2 s) `cupping /status`, `ristretto /status`, `crema /healthz` (optional über neue Env `CREMA_URL`, Standard `http://crema:3001`) und `collabora /hosting/discovery` ab.
    - **Ampel-Logik:**
      - `down`: `boiler` nicht erreichbar (im CLI), `cupping` oder `ristretto` nicht erreichbar, oder Disk-Auslastung ≥ 95 %.
      - `degraded`: `collabora`, `imagor` oder `crema` nicht erreichbar, Disk-Auslastung ≥ 85 %, `indexing.failed > 0`, `uploads.stale_tus > 0`, oder Sicherheits-Warnungen (`warnings` nicht leer).
      - `ok`: alle Prüfungen grün.
- **Wartungs-Endpunkte in `boiler` (nur Admin / `AUTH_TOKEN`):**
  - `POST /api/admin/health/retry-index` → proxyt an `cupping /admin/retry-failed`.
  - `POST /api/admin/health/cleanup-uploads` → führt `cleanup_stale_tus` (> 24 h) aus.
  - `POST /api/admin/health/rebuild-index` → proxyt an `cupping /admin/rebuild`.

### 5.6 Server-Konsole (CLI-Subcommand in `mokkabarista-boiler`)

Das bestehende Binary `mokkabarista-boiler` startet ohne Argumente wie bisher den HTTP-Server. Mit Subcommands agiert es als Konsolen-Werkzeug:

```bash
# Übersicht auf der Konsole (im Container oder lokal auf dem Host)
docker compose exec boiler mokkabarista-boiler health
docker compose exec boiler mokkabarista-boiler health --json

# Wartungsaktionen über die Konsole
docker compose exec boiler mokkabarista-boiler repair retry-index
docker compose exec boiler mokkabarista-boiler repair cleanup-uploads
docker compose exec boiler mokkabarista-boiler repair rebuild-index --yes
```

- **Konfiguration & Auth:**
  - Liest Ziel-URL (`BOILER_URL`, Standard `http://127.0.0.1:8080`) und `AUTH_TOKEN` aus den Umgebungsvariablen.
  - Falls `AUTH_TOKEN` nicht in der Umgebung gesetzt ist, liest das CLI automatisch `.env` im aktuellen Arbeitsverzeichnis (sofern vorhanden).
- **Ausgabe & Exit-Codes:**
  - Kompakte, farbige (deaktivierbar über `NO_COLOR` / fehlendes TTY) Übersicht nach Sektionen: Gesamtstatus, Services, Indexierung (inkl. Fehlerliste), Uploads, Speicher, Thumbnails, Warnungen.
  - `--json`: gibt das unveränderte `SystemHealthReport`-JSON auf `stdout` aus (für Monitoring/Skripte).
  - Exit-Codes: `0` = `ok`, `1` = `degraded`, `2` = `down` (inkl. „`boiler` nicht erreichbar“).

### 5.7 Admin-Oberfläche in `crema` (`/admin?tab=health`)

- **Neuer Tab „Systemzustand“ / „System Health“** in `/admin` (mit Ampel-Punkt im Tab-Reiter bei `degraded` oder `down`).
- **Aufbau der Seite:**
  1. **Status-Banner** oben mit Gesamt-Ampel (`OK` / `Eingeschränkt` / `Störung`), Zeitstempel der Prüfung, Version und Button **„Aktualisieren“**.
  2. **Service-Übersicht:** Kacheln/Tabelle aller Services mit Status-Badge, Antwortzeit (ms), Version und Uptime.
  3. **Sektion „Indexierung & OCR“:** Kennzahlen (`indexed`, `queued` fällig/Backoff, `failed`), Extractor-Badges (`Text`, `OCR`, `PDF`, `Office`), ausklappbare Fehlerliste der letzten fehlgeschlagenen Jobs sowie Buttons **„Fehlgeschlagene erneut prüfen“** und **„Index neu aufbauen“** (mit Bestätigungsdialog).
  4. **Sektion „Uploads & Speicher“:** Fortschrittsbalken für Disk-Auslastung (`DATA_DIR`), DB-Größen, Papierkorb, aktive vs. verwaiste TUS-Uploads inkl. Button **„Verwaiste Uploads bereinigen“**.
  5. **Sektion „Thumbnails & Events“:** Cache-Größe/-Dateien, Hit-Rate (Hits/Misses), `imagor`-Fehler und interne Event-Fehlerzähler.
  6. **Sektion „Hinweise“** (nur sichtbar bei Warnungen): klare Handlungsempfehlungen bei Standard-Secrets oder knappem Speicherplatz.
- **Proxy-Routen in `crema`:**
  - `GET /admin?tab=health` ruft `GET /api/admin/health` bei `boiler` ab.
  - `POST /admin/health/retry-index`, `POST /admin/health/cleanup-uploads`, `POST /admin/health/rebuild-index` (mit CSRF-/Admin-Prüfung und Redirect zurück auf `/admin?tab=health&status=...`).

## 6. Sicherheit & Datenschutz

- **Admin-Only:** Sowohl `GET /api/admin/health` als auch die `POST /api/admin/health/*`-Aktionen prüfen `require_admin` (bzw. das Service-`AUTH_TOKEN`). Normale Benutzer erhalten `403 Forbidden`.
- **Keine Secret-Leaks:** Bei der Secret-Hygiene-Prüfung werden niemals Werte von Passwörtern oder Tokens zurückgegeben, sondern ausschließlich abstrakte Warning-Codes (z. B. `default_auth_token`).
- **Pfad-Sichtbarkeit:** Fehlgeschlagene Index-Job-Pfade sind ausschließlich für Administratoren sichtbar (gleiche Berechtigungsebene wie `/admin?tab=mcp`).

## 7. Tests

**`cupping`:**
- `GET /status` liefert `queued_due`, `queued_backoff`, `recent_failures` und `db_size_bytes` korrekt.
- `POST /admin/retry-failed` setzt fehlgeschlagene Jobs zurück und liefert die korrekte Anzahl.

**`ristretto`:**
- Persistente Zähler in `stats.sqlite`: Cache-Miss, Cache-Hit und `imagor`-Fehler bleiben nach erneutem Öffnen der DB erhalten.
- `GET /status` meldet Dateianzahl, Byte-Größe und `imagor_reachable`.

**`boiler`:**
- `tus_health` unterscheidet korrekt zwischen aktiven und verwaisten (> 24 h) Uploads; `cleanup_stale_tus` entfernt nur verwaiste Einträge inkl. Temp-Dateien.
- Persistente Event-Fehlerzähler in `service_event_stats` überleben einen erneuten `Storage::open`.
- `GET /api/admin/health`: aggregiert Mock-Services, berechnet Ampel (`ok`, `degraded`, `down`) korrekt, blockiert nicht bei ausgefallenem Einzelservice und weist Nicht-Admins mit `403` ab.
- CLI-Subcommand `health`: Exit-Codes (`0`/`1`/`2`), `--json`-Ausgabe und `.env`-Fallback für `AUTH_TOKEN`.

**`crema` (`crates/crema/tests/web_ui.rs`):**
- `/admin?tab=health` rendert alle Sektionen, Warnungen und Wartungsbuttons korrekt für Admins und sperrt normale Benutzer aus.
- `POST /admin/health/*`-Aktionen leiten an `boiler` weiter und redirecten mit Statusmeldung zurück.

## 8. Umsetzung in Schritten

1. **Shared Modelle (`mokkabarista-core`):** `crates/core/src/health.rs` mit `SystemHealthReport` und allen Teilstrukturen anlegen.
2. **Service-Metriken (`cupping` & `ristretto`):** `/status` in `cupping` erweitern + `retry-failed`/`rebuild`-Endpunkte; `stats.sqlite` und `GET /status` in `ristretto` ergänzen.
3. **Aggregator, Persistenz & CLI (`boiler`):** `service_event_stats`, TUS-Health/Cleanup, Disk-Usage, `GET /api/admin/health`, Wartungs-Endpunkte und CLI-Subcommands (`health`, `repair`) in `mokkabarista-boiler`.
4. **Admin-UI & Doku (`crema`, `docs/`):** Tab `/admin?tab=health`, Proxy-Routen, i18n (DE/EN), Tests sowie Ergänzung im Operator Guide (`docs/operator/`).

## 9. Getroffene Entscheidungen

1. **Upload-Erfassung (Variante A):** Schlanke Auswertung über aktive vs. verwaiste TUS-Uploads (`tus_uploads`, Schwellenwert 24 h) — kein zusätzliches WebDAV-Fehler-Log.
2. **Persistenz (Variante B):** Neue Betriebs- und Fehlerzähler (`ristretto`-Cache-Stats, `boiler`-Event-Fehler) werden persistent in SQLite gespeichert und überleben Container-Neustarts.
3. **Wartungsaktionen (Variante B):** Neben reinem Monitoring sind direkte Reparatur-Aktionen (fehlgeschlagene Index-Jobs erneut einreihen, verwaiste TUS-Uploads bereinigen, Index neu aufbauen) in Web-UI und Konsole enthalten.
4. **Server-Konsole (Variante B):** Eingebautes CLI-Subcommand in `mokkabarista-boiler` (`health [--json]` und `repair ...`) statt separatem Shell-Skript.
5. **Authentifizierung auf der Konsole:** Automatisches Auslesen von `AUTH_TOKEN` aus der Umgebung bzw. der lokalen `.env` ist freigegeben.
