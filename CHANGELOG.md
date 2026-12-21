# Changelog

Alle nennenswerten Änderungen an Mokka Barista werden hier dokumentiert.
Format angelehnt an [Keep a Changelog](https://keepachangelog.com/de/1.1.0/) mit Semantic Versioning.

Seit 0.20.0 tragen alle Komponenten (`core`, `boiler`, `crema`, `ristretto`, `cupping`, `drip`) dieselbe Versionsnummer; ein Eintrag gilt für das ganze Release, betroffene Komponenten stehen fett davor. Git-Tags heißen `v<version>`. Die Einträge darunter stammen aus der Zeit, in der jede Komponente einzeln versioniert wurde (Tags `mokkabarista-<crate>-v<version>`).

## [Unreleased]
### Added
- Linux-Server-Betriebsskripte in `scripts/`: `install.sh` (Erstinstallation inkl. `.env`-Generierung), `update.sh` (Git-Pull, Image-Pull, Rebuild & Restart), `backup.sh` (konsistentes Volume- & `.env`-Backup als `.tar.gz`) und `restore.sh` (Wiederherstellung aus Backup-Archiv).
### Added
- **Tests & Ops**: Erweiterte WebDAV-/OCS-Kompatibilitätstests in `crates/boiler/tests/webdav_tus.rs` sowie End-to-End-Smoke-Test-Skript `scripts/smoke_compose.sh` für den `docker compose`-Stack.
### Changed
- **Infra / Compose**: Persistente Volumes (`boiler_data`, `ristretto_cache`, `cupping_index`) sowie `healthcheck`-Konfiguration (`curl` im `Dockerfile`-Runtime-Stage) für `boiler`, `crema`, `ristretto` und `cupping` ergänzt.

## [0.33.0] - 2026-12-22
### Changed
- **crema (Aufgaben)**: Maske im Harbor-Stil überarbeitet:
  - Seitenleiste mit Symbolen und Zählern; neue Listen über ein „+“ neben „Meine Listen“.
  - Kopfbereich ohne Karte in der Karte; „Liste bearbeiten“ und „Liste löschen“ im ⋮-Menü.
  - Filter und Suche greifen sofort, „Erledigte zeigen“ ist ein Schalter.
  - Schnelleingabe behält den Fokus für die nächste Aufgabe.
  - Fälligkeiten erscheinen als „Heute“/„Morgen“/Datum; Überfälliges ist rot markiert.
  - In Sammelansichten wird die Liste jeder Aufgabe angezeigt.
- **crema (Aufgaben)**: Detailbereich speichert automatisch, ohne Neuladen und ohne Speichern-Button:
  - Eigenschaften (Liste, Priorität als Segment-Buttons, Fälligkeit, Zuständig, Tags) als kompakte Zeilen.
  - Listenfarbe aus acht Farbpunkten der Palette statt des nativen Farbfelds.
- **crema (Notizen)**: Maske überarbeitet:
  - Die Ansicht füllt die Fensterhöhe, statt über den Rand hinauszulaufen.
  - Werkzeugleiste in einer Zeile: Ansichtsschalter Bearbeiten/Geteilt/Vorschau (wird gemerkt); Anheften und Teilen als Symbole; Download, „In Dateien speichern“ und Löschen im ⋮-Menü.
  - Formatleiste mit Symbolen; Überschriften und Listen setzen am Zeilenanfang an.
  - Suchfeld in der Notizliste.
  - Dialog statt `prompt()` beim Speichern in Dateien, mit verständlichen Fehlermeldungen.
- **crema (Notizen)**: Die Vorschau stellt Aufzählungen, nummerierte Listen, Checklisten, Zitate, Trennlinien, Fett, Kursiv, Code und Bilder richtig dar. Server- und Browser-Renderer liefern dasselbe. Titel in der Liste erscheinen ohne „#“.
- **crema**: Suchergebnisse im Stil des Dateibrowsers:
  - Symbol bzw. Vorschaubild, Fundort als Link zum Ordner, Treffer-Markierungen.
  - Ein Klick öffnet die Vorschau statt eines Downloads.
- **crema**: Einstellungen in Tabs (Allgemein, Verbinden, API-Tokens, Info); nach dem Widerrufen eines Tokens bleibt der Tab offen.
- **crema**: App-Umschalter mit eigenen Symbolen für Aufgaben und Notizen; die aktive App ist deutlich lesbar. Der Button in der Kopfleiste zeigt ein schlankes Raster-Symbol statt eines grauen Standard-Buttons.
### Fixed
- **crema (Photo Stream)**: Nach dem Neuladen erschienen Dateiliste und Fotostrom gleichzeitig.
- **crema (Photo Stream)**: Die Jahresleiste liegt in der Inhaltskarte statt am Fensterrand; Ordner-Chips zeigen Symbole statt Emojis.
- **crema**: Feste deutsche Texte in der englischen Oberfläche („Suche…“, „Farbe / Color“, „[Group]“, „Read/Write“) sind übersetzt.
- **crema**: Prioritätsfarben und das bisher undefinierte Token `--ink` laufen jetzt über Theme-Tokens mit Werten für Hell und Dunkel.
- **crema (Aufgaben)**: Listennamen mit Apostroph legten „Liste bearbeiten“ per JavaScript-Fehler lahm.

## [0.32.0] - 2026-12-22
### Security
- **boiler (MCP)**: `drive_mkdir` prüft jetzt Schreibrechte am Elternordner. Bisher konnte jeder Zugriffstoken mit `drive:write` Ordner in fremden Ordnern und in Spaces ohne Mitgliedschaft anlegen.
- **boiler (Notizen)**: Der Export nach Drive überschreibt keine Dateien mehr, auf die der Benutzer keinen Schreibzugriff hat. Bisher fehlte die Prüfung für eine schon vorhandene Zieldatei, im Wurzelordner auch die des Elternordners; so ließen sich etwa Dateien des Admins ersetzen. Ziele im Papierkorb werden abgewiesen.
- **boiler (MCP, WebDAV)**: `drive_move` sowie WebDAV `MOVE` und `COPY` (und damit Verschieben/Kopieren in der Weboberfläche) prüfen jetzt auch das Ziel: Schreibrecht auf die ersetzte Datei bzw. auf den Zielordner. Bisher ließen sich eigene Dateien in fremde Ordner verschieben oder fremde Dateien per `COPY` überschreiben.
- **boiler / crema**: Die Login-Bremse zählt Fehlversuche wieder pro echter Client-Adresse. Bisher galt der erste Eintrag des vom Client frei setzbaren `X-Forwarded-For`; mit einem neuen Wert pro Versuch ließ sie sich umgehen, und ohne den Header teilten sich alle Web-Anmeldungen einen Schlüssel, so dass Fremde ein Konto sperren konnten. boiler nimmt jetzt die TCP-Gegenstelle; crema übergibt die Browser-Adresse in `x-mokka-client-ip`, die boiler nur zusammen mit dem Service-Token glaubt.
- **boiler (MCP)**: Die Papierkorb-Sperre der Drive-Tools vergleicht den normalisierten Pfad, `//.trash/…` kommt nicht mehr durch.
### Added
- **boiler / crema**: Umgebungsvariable `TRUST_PROXY_HEADERS` (Compose: `BOILER_TRUST_PROXY_HEADERS`, `CREMA_TRUST_PROXY_HEADERS`, Standard `false`). Hinter einem Reverse-Proxy zählt dann der rechte `X-Forwarded-For`-Eintrag, also der vom Proxy angehängte.
- **boiler**: `Storage::can_write_target` als gemeinsame Prüfung für Schreibziele.
### Changed
- **Docs**: Abschnitt „Client addresses and the login rate limit“ in `docs/operator/reverse-proxy.md`, neue Variablen in `configuration.md`, Hinweise in `security.md`.

## [0.31.1] - 2026-12-21
### Changed
- **grader / cupping / boiler / crema / Ops / Docs**: Optionalen KI-Bildsuche-Service von `vision` auf **`grader`** umbenannt (`services/grader/`, Compose-Service `grader`, Volume `grader_models`, Umgebungsvariablen `GRADER_URL`, `GRADER_MODEL`, `GRADER_THREADS`, `GRADER_MIN_SCORE`, `GRADER_SIMILAR_MIN_SCORE`, `GRADER_TIMEOUT_SECS`, `GRADER_HF_REPO`).

## [0.31.0] - 2026-12-21
### Added
- **grader / cupping / core / boiler / crema**: Optionale lokale Bildinhaltssuche auf CPU (`specs/008-visual-image-search.md`): neuer optionaler Service `services/grader/` (SigLIP2 ONNX Runtime mit Presets `small` und `base`, Docker-Compose-Profil `ai`), `f16`-Vektorspeicher & Hybrid-Suche (`scope=visual` & `scope=all`) sowie `GET /similar/{node_id}` in `cupping`, Filter-Chip „Bildinhalt“ und Lightbox-Button „Ähnliche Fotos“ in `crema`, Health-Integration (`GET /status`, `VisualSearchHealth`, `POST /api/admin/health/rebuild-visual`) in CLI und `/admin?tab=health`.
- **Ops (`scripts/`)**: Interaktives Health- & Wartungsmenü `scripts/health.sh` sowie interaktives KI-Konfigurationsskript `scripts/ai.sh` (Hardware-Erkennung, Modellwahl `small`/`base`, Aktivieren/Deaktivieren, auch eingebunden in `scripts/install.sh`).
### Security & Stability
- **boiler / crema**: Serverseitige Session-Tokens (`mb_ses_...`, SHA-256 in SQLite, Widerruf bei Logout & Passwortänderung, automatisches `Secure`-Cookie bei HTTPS), Login-Rate-Limiting (10 Fehlversuche / 5 Min., `429` + `Retry-After`), Entfernung des Env-Admin-Passwort-Fallbacks, Constant-Time-Token-Prüfung, Argon2id in `spawn_blocking`, globale Security-Header in `crema` sowie DB-gestützte `default_auth_pass`-Prüfung.
- **boiler / cupping / ristretto / Infra**: Streaming für WebDAV `GET`/`HEAD`/`Range` statt RAM-Pufferung, `PRAGMA busy_timeout = 5000;` für alle SQLite-Datenbanken, `restart: unless-stopped` in `compose.yaml` und Non-Root-Ausführung (`mokka` via `gosu`) im `Dockerfile`.
### Fixed
- **crema**: Multi-File-Drag&Drop unter macOS/Safari lädt jetzt zuverlässig alle gedroppten Dateien hoch (`crates/crema/src/ui/browser.js`).

## [0.30.0] - 2026-12-21
### Added
- **System Health (`core`, `boiler`, `ristretto`, `cupping`, `crema`)**: System-Status- und Health-Übersicht (`specs/009-system-health.md`) inkl. Service-Checks, Cache-/Index-Statistiken, CLI-Helfern und Admin-Statusansicht.
- **Docs**: Eigene User-Guide-Kapitel für Photo Stream, Tasks, Notes und MCP & AI Agents, Traefik-Reverse-Proxy-Anleitung, Admin-Health-Dokumentation sowie vergrößertes Hero-SVG-Logo und korrigierter GitHub-Pages-Basis-Pfad `/Mokka-Barista/`.

## [0.29.0] - 2026-12-21
### Added
- **Docs**: Englische Betreiber- und Benutzerdokumentation unter `docs/` (VitePress mit lokaler Volltextsuche, Harbor-Mint-Theme in Light/Dark Mode, 8 Operator-Guide-Seiten inkl. Caddy-/Nginx-Reverse-Proxy und 7 User-Guide-Seiten) sowie automatischer GitHub-Pages-Workflow `.github/workflows/docs.yml` (`specs/007-documentation.md`).
- **crema**: Konfigurierbarer Dokumentations-Link über `DOCS_URL` (Standard: GitHub-Pages-URL, leer blendet aus) im Profil-Menü und auf `/settings` sowie prominente Doku-Links in `README.md`.

## [0.28.0] - 2026-12-21
### Added
- **core**: Modelle `PhotoStreamItem`, `PhotoStreamPage` und `PhotoTimelineBucket` für die Foto-Stream-Ansicht (`specs/006-photo-stream.md`).
- **boiler**: Gecachte Bild-Metadaten auf `nodes` (`taken_at`, `media_width`, `media_height` inkl. Index `idx_nodes_media_time`, automatischer Befüllung beim Bild-Upload und Hintergrund-Backfill beim Start) sowie Endpunkte `GET /api/photos` (`path`, `recursive`, Keyset-`cursor`, `jump_month`, `other_files_count`, `subfolders`) und `GET /api/photos/timeline` mit strenger `check_node_access`- und Papierkorb-Filterung.
- **crema**: Dritter Ansichts-Modus **Foto-Stream** (`data-view="stream"`) im Dateibrowser mit Pro-Ordner-Ansichtsspeicherung (`mokka_view_by_dir`), Justified-Layout im Original-Seitenverhältnis, 3 Dichte-Stufen (Kompakt/Mittel/Groß), Rekursiv-Toggle („Unterordner einbeziehen“), Sticky-Tagesüberschriften (DE/EN), Zeitleisten-Scrubber am rechten Rand, Infinite Scroll (`IntersectionObserver`), Unterordner-Leiste, Nicht-Medien-Hinweis sowie Proxy-Routen `/api/photos` und `/api/photos/timeline`.

## [0.27.0] - 2026-12-21
### Added
- **core**: Domain-Modelle für die Notizen-App in `crates/core/src/notes.rs` (`NoteSharePerm`, `NoteFolder`, `NoteSummary`, `NoteDetail`, `NoteShare`, `NoteTagCount`, `NoteSmartCounts`, `NoteFoldersOverview`, `NoteAssetInfo`).
- **boiler**: Eingebaute App `notes` (`/notes`, je Benutzergruppe deaktivierbar), strikt von Drive getrennter Markdown- und Bild-Speicher unter `DATA_DIR/notes/` (atomares Schreiben über tmp+rename, UUID-Dateinamen), SQLite-Tabellen (`note_folders`, `notes`, `note_tags`, `note_shares`, `note_assets`) + `notes_fts` (FTS5 mit `unicode61 remove_diacritics 2`), REST-API `/api/notes*` mit Optimistic Locking (`409 Conflict`), 30-Tage-Papierkorb inkl. periodischer Bereinigung, Magic-Bytes-geprüftem Bild-Upload (PNG/JPEG/WebP/GIF, kein SVG), Export nach Drive (`POST /api/notes/{id}/export-drive`) sowie 6 MCP-Tools (`notes_list`, `notes_search`, `notes_read`, `notes_create`, `notes_update`, `notes_trash` in `crates/boiler/src/mcp/notes.rs`).
- **crema**: 3-Spalten-Notizen-App unter `/notes` (`crates/crema/src/ui/notes.rs`, `notes.css`, `notes.js`) mit Ordnern, Smart-Ansichten, Tags, Formatierungs-Toolbar, klickbaren Checklisten, debounced Autosave inkl. Konfliktbanner, Vorschau/Bearbeiten/Split-Modus, Paste-/Drag-&-Drop-Bildupload, Teilen-Modal, `.md`-Download/Drive-Export, XSS-sicherem Markdown-Renderer sowie eigenem PWA-/iOS-Manifest (`/apps/notes/manifest.webmanifest` und Harbor-Mint-Icon).

## [0.26.0] - 2026-12-21
### Added
- **core**: Typen `ApiTokenInfo`, `CreatedApiToken`, `TokensListResponse`, `McpAuditEntry` und `ExtractedContent` für die MCP-Schnittstelle (`specs/004-mcp.md`).
- **cupping**: Interner Endpunkt `GET /extracted/{node_id}` zur Auslieferung zwischengespeicherter extrahierter Texte (`body`, `ocr_text`, `photo_text`) für MCP-Dateilesezugriffe.
- **boiler**: MCP-Server über Streamable HTTP (`POST /mcp`, JSON-RPC 2.0, `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, Origin-Schutz, 4 MB Limit), Personal Access Tokens (`mb_pat_…`, SHA-256-gehasht in `api_tokens`), Gruppen-Freigabe `mcp` (Opt-out, ODER, Admin-Bypass), erweiterbare `McpAppProvider`-Registry mit dynamischer Tool-Discovery, 9 Drive-Tools (`drive_*` inkl. `cupping`-Extraktion & `ristretto`-Bildvorschau, sicheres Löschen nur in den Papierkorb), 5 Tasks-Tools (`tasks_*`), Audit-Log (`mcp_audit_log` inkl. periodischer Aufbewahrungs-Bereinigung) sowie REST-Endpunkte `/api/tokens*`, `/api/mcp/audit` und `/api/admin/mcp/audit`.
- **crema**: Neuer Abschnitt **„MCP & API-Tokens“** unter `/settings` (PAT-Verwaltung, Scope-Checkboxen, einmalige Token-Anzeige inkl. kopierbarem MCP-Client-JSON-Snippet und eigenem Audit-Log; bei deaktiviertem MCP ausgeblendet) sowie MCP-Schalter im Admin-Tab „Gruppen“ und neuer Admin-Tab **„MCP-Audit“** (`/admin?tab=mcp`).

## [0.25.0] - 2026-12-21
### Added
- **core**: Domain-Modelle für die Aufgabenverwaltung in `crates/core/src/tasks.rs` (`TaskPriority`, `TaskSharePerm`, `TaskList`, `TaskListShare`, `TaskAssigneeOption`, `TaskSmartCounts`, `TaskListsOverview`, `TaskAttachment`, `TaskItem`).
- **boiler**: Eingebaute App `tasks` (`/tasks`, deaktivierbar je Benutzergruppe), SQLite-Tabellen (`task_lists`, `task_list_shares`, `tasks`, `task_tags`, `task_attachments`) inkl. Kaskaden-/Benutzer-/Gruppen-Aufräumen, REST-API `/api/tasks*` mit `require_app("tasks")`, Listen-Freigaben für Benutzer und Gruppen (`read`/`write`, `write` gewinnt bei Kombination), Smart-Ansichten, Suche/Filter/Sortierung, Datums-/Tag-/Assignee-Validierung sowie `check_node_access`-geschützte Drive-Verknüpfungen (`accessible: false` ohne Metadaten-Leak).
- **crema**: Aufgaben-App unter `/tasks` und `/tasks/list/{id}` (`crates/crema/src/ui/tasks.rs`, `tasks.css`, `tasks.js`) mit eigener Seitenleiste (Smart-Ansichten, Meine Listen, Mit mir geteilt), Schnelleingabe, Filter-/Sortierleiste, rechtem Detail-Panel (inkl. sicherer Link-Erkennung in Beschreibungen, Tag-Vorschlägen, Assignee-Auswahl und Drive-Datei-Picker), Listen-Freigabedialog, `/api/tasks*`- & `/api/share-targets`-Proxy sowie eigenem PWA-/iOS-Manifest (`/apps/tasks/manifest.webmanifest`).

## [0.24.0] - 2026-12-21
### Added
- **core**: Gemeinsame Typen `AppKind` und `AppInfo`, `AdminOverview.apps` sowie `GroupInfo.disabled_apps` für App-Umschaltung und gruppenbasierte App-Freigabe (`specs/002-app-switcher.md`).
- **boiler**: SQLite-Tabellen `external_apps` und `group_app_overrides`, Opt-out-/ODER-Berechtigungslogik mit Admin-Bypass und nicht deaktivierbarer Basis-App `drive`, `require_app`-Guard am WebDAV-Handler, `apps` in `GET /api/me`, `GET /api/apps` sowie Admin-Endpunkte `/api/admin/apps*` und `PUT /api/admin/groups/{group_id}/apps/{app_id}` inkl. URL-Validierung.
- **crema**: 3×3-App-Switcher-Menü in der Headerleiste (im Standalone-/PWA-Modus ausgeblendet), sichere Darstellung externer Links (`target="_blank" rel="noopener noreferrer"`, Schema-Prüfung), App-Freigabe-Schalter im Admin-Tab „Gruppen“, neuer Admin-Tab „Apps“ (eingebaute Apps & CRUD für externe App-Links), app-spezifische PWA-/iOS-Endpunkte (`/apps/{app_id}/manifest.webmanifest`, Icons) sowie `?next=`-Login-Rücksprung.

## [0.23.0] - 2026-12-21
### Added
- **cupping**: Foto-Extraktor (`extract/image.rs`) mit EXIF-Suchtext über `boiler /api/image-meta`, Offline-Reverse-Geocoding (`extract/geocode.rs`, eingebaute Städtetabelle + optionales GeoNames `cities15000.txt` via `GEOCODE_DATA_PATH`), HEIC-/Großbild-Skalierung über `ristretto` und Tesseract-OCR (`deu+eng+spa`, `nice -n 10`, Konfidenz-Filter `OCR_MIN_CONFIDENCE=60`).
- **cupping**: PDF-Scan-OCR (`extract/pdf.rs`): Bei PDFs mit weniger als 20 Zeichen/Seite werden die ersten `OCR_PDF_MAX_PAGES` (10) Seiten per `pdftoppm -r 200` gerendert und per Tesseract erkannt.
- **crema**: Suchindex-Kasten im Admin-Bereich (`/admin`, liest `cupping /status`) sowie Vorschaubilder für Bildtreffer auf der Suchseite.
- **Infra**: `Dockerfile` unterstützt `ARG EXTRA_APT`; `compose.yaml` installiert `tesseract-ocr` (`deu`, `eng`, `spa`) und `poppler-utils` im `cupping`-Container mit CPU-/RAM-Limit (`1.0` CPU, `1g` RAM).

## [0.22.0] - 2026-12-21
### Added
- **cupping**: Office-Extraktor (`extract/office.rs`) für `docx`, `xlsx`, `pptx`, `odt`, `ods` und `odp` in reinem Rust (`zip` + `quick-xml`) inkl. Dokument-Metadaten (`docProps/core.xml`, `meta.xml`) und ZIP-Bomben-Schutz (≤ 100 MB Datei, ≤ 50 MB entpackt, ≤ 2000 Einträge).
- **cupping**: PDF-Text-Extraktor (`extract/pdf.rs`) über `pdftotext` (`poppler-utils`) mit konfigurierbarem Seitenlimit (`PDF_MAX_PAGES=200`) und optionaler Deaktivierung (`EXTRACT_PDF`, `EXTRACT_OFFICE`).
- **cupping**: Such-API `GET /search?q=&limit=&scope=all|name|content|ocr` liefert `matched_in` sowie Textausschnitte (`snippet`, max. 180 Zeichen) mit neutralen Markern (`\u{1}…\u{2}`).
- **crema**: Suchseite zeigt Textausschnitte (HTML-escaped, nur `\u{1}…\u{2}` → `<mark>`), Fundstellen-Etiketten (`Dokument`, `Bildtext`, `Fotodaten`) sowie Filter-Chips (*Alle · Dateiname · Inhalt · Bildtext*).

## [0.21.0] - 2026-12-21
### Added
- **cupping**: Persistente SQLite-Warteschlange und Extraktions-Cache unter `INDEX_DIR/jobs.sqlite` (`jobs`, `extracted`) mit asynchronem Worker und Fehler-Backoff (1 min, 10 min, 1 h, max. 3 Versuche).
- **cupping**: Neuer Endpunkt `GET /status` mit Zählern (`indexed`, `queued`, `failed`) und aktiven Extraktoren.
- **cupping**: Neues Tantivy-Schema v2 (`schema_version`) mit `STORED`-`body`, `ocr`, `photo`, `taken_at` (`FAST`), `etag`, ASCII-Folding-Tokenizer (`mokka_text`, z. B. „Straße“ → „strasse“) sowie automatischem Index-Neuaufbau aus `extracted` bei Schema-Wechsel.
- **cupping**: Neue Konfigurationsvariablen `EXTRACT_WORKERS`, `COMMIT_INTERVAL_MS` und `EXTRACT_TIMEOUT_SECS`.
### Changed
- **cupping**: `POST /events` reiht Ereignisse sofort in die Warteschlange ein statt synchron zu indizieren; Tantivy schreibt per Sammel-Commit (`COMMIT_INTERVAL_MS` oder nach 200 Dokumenten).
- **cupping**: Cache-Treffer bei gleicher `etag` überspringen Download und Extraktion beim Neustart von `boiler`.
### Fixed
- **cupping**: `NodeMoved` aktualisiert nur noch Pfad und Name im Index und Cache, ohne die Datei erneut herunterzuladen.

## [0.20.0] - 2026-12-21
### Added
- **crema**: Bilder zeigen im Detailbereich und in der Seitenleiste der Vorschau ihre Foto-Metadaten: Abmessungen, Aufnahmezeit, Kamera, Objektiv, Belichtung (Zeit, Blende, ISO), Brennweite, Blitz und Software.
- **crema**: Enthält ein Foto GPS-Koordinaten, erscheinen Position und Höhe sowie eine OpenStreetMap-Karte mit Markierung und ein Link zur großen Karte. Die Karte wird von openstreetmap.org geladen.
- **crema**: Neuer Endpunkt `GET /api/image-meta?path=` (Proxy zu boiler, nur mit Anmeldung).
- **boiler**: `GET /api/image-meta?path=` liest Bildgröße und EXIF-Daten (Kamera, Belichtung, Aufnahmezeit, GPS) einer Datei, die der Benutzer lesen darf. Gelesen wird nur der Dateikopf (`imagesize`, `kamadak-exif`); die EXIF-Ausrichtung wird bei den Abmessungen berücksichtigt, GPS (0, 0) gilt als „keine Position“.
- **core**: `ImageMeta` und `GpsPosition` für die Bild-Metadaten.
- **Doku**: Spezifikation `specs/inhaltsindexierung.md` für OCR-, EXIF-, PDF- und Office-Text in der Volltextsuche.
### Changed
- **Alle Komponenten**: Gemeinsame Versionsnummer statt einer Version je Crate (`version.workspace = true`, ADR-004 abgelöst). Die Komponenten springen dafür auf 0.20.0: `core` von 0.8.0, `boiler` von 0.10.0, `crema` von 0.19.0, `ristretto`, `cupping` und `drip` von 0.2.1.
- **crema**: Der Detailbereich bleibt am Desktop beim Scrollen sichtbar und scrollt bei langem Inhalt selbst.

## [mokkabarista-crema] - 0.19.0 (2026-12-20)
### Added
- **Uploads mit Fortschritt**: „Hochladen“ bietet **Dateien** und **Ordner**. Ein schwebendes Upload-Fenster zeigt jede Datei mit Fortschritt, Gesamtfortschritt, Abbrechen und Erneut-Versuchen. Die Liste aktualisiert sich ohne Neuladen der Seite.
- **Große Dateien**: Uploads laufen in 8-MB-Stücken per TUS über den neuen Proxy `/tus` an boiler (mit den Rechten des angemeldeten Benutzers). Abgebrochene Übertragungen setzen beim erneuten Versuch an der letzten Stelle fort.
- **Ordner hochladen** über den Dialog oder per Drag & Drop. Die Ordnerstruktur bleibt erhalten, auch leere Unterordner (`POST /api/fs/mkdirs`).
- **Konfliktdialog**, wenn ein Name schon existiert: *Ersetzen*, *Beide behalten* („name (1).txt“) oder *Überspringen*, auf Wunsch für alle weiteren Konflikte.
- **Ablegen-Hinweis** beim Ziehen von Dateien: „Hier ablegen, um nach *Ordner* hochzuladen“. Das Ziel kann auch ein Ordner in der Liste, ein Space in der Seitenleiste oder ein Pfadteil oben sein.
- **Papierkorb** (`/trash`) in der Seitenleiste: Wiederherstellen, endgültig löschen und Papierkorb leeren, jeweils mit Bestätigung. Löschen im Browser verschiebt in den Papierkorb und zeigt „N Elemente gelöscht · **Rückgängig**“.
- **Vorschau** als Overlay für Bilder, PDF, Video, Audio, Text und Markdown, mit ←/→ zwischen den Dateien des Ordners. Daneben stehen Details sowie Herunterladen, Teilen und Öffnen in Collabora bzw. im Editor.
- **Mehrfachauswahl** mit Leiste oben: Anzahl, ZIP-Download, Verschieben, Kopieren, Favorit, Löschen. Verschieben und Kopieren öffnen einen **Ordnerbaum** mit persönlichen Dateien und allen Spaces. Einträge lassen sich auch per Drag & Drop auf Ordner, Spaces und den Papierkorb ziehen (mit Alt/Strg: kopieren).
- **Tastatur**: Pfeiltasten, Pos1/Ende, Leertaste, Umschalt-Auswahl, Strg/⌘+A, Enter (öffnen), Entf (Papierkorb), F2 (umbenennen) und Esc.
- **Rechtsklick** öffnet das Kontextmenü an der Mausposition.
- **Sortierung** nach Name, Größe, Änderungsdatum oder Typ, in Liste und Kacheln, dauerhaft gemerkt. **Filter** nach Typ: Ordner, Bilder, Dokumente, PDFs, Audio & Video, Archive, Sonstige.
- **Speicherverbrauch** des eigenen Kontos unten in der Seitenleiste.
### Changed
- **Ruhigere Liste**: Info und Teilen erscheinen nur beim Überfahren der Zeile. Teilen steht zusätzlich im ⋮-Menü, ebenso Vorschau, Herunterladen bzw. „Als ZIP laden“ und Details.
- Änderungszeiten sind relativ („vor 3 Std.“), das genaue Datum steht im Tooltip.
- Leere Ordner haben einen eigenen Zustand mit Knöpfen zum Hochladen.
- **Kacheln**: Ordner als breite Kacheln vor den Dateien. Dateien erhalten farbige Typ-Symbole mit Endung. Lange Namen werden auf zwei Zeilen gekürzt.
- **Mobil**: Name einzeilig mit Auslassung und Größe/Datum darunter, nur das ⋮-Menü, ein schwebender „+“-Knopf für Hochladen und Neu. Tippen öffnet direkt.
- Der Browser ist in ein eigenes Modul `ui/browser.rs` (mit `browser.css` und `browser.js`) umgezogen.
### Fixed
- Umbenennen und Verschieben überschrieben stillschweigend ein gleichnamiges Element am Ziel. Jetzt schlägt die Aktion fehl und wird gemeldet.
- Downloads werden gestreamt statt vollständig im Speicher von crema gepuffert. `?dl=1` erzwingt einen echten Download mit Dateinamen.
### Security
- `/api/download` lieferte ohne Anmeldung jede Datei mit dem Service-Token von boiler aus. Jetzt ist eine Sitzung nötig (`401` sonst).
- Heruntergeladene Dateien (außer PDF) tragen `Content-Security-Policy: sandbox`: Eine hochgeladene HTML- oder SVG-Datei führt beim direkten Öffnen kein Skript auf crema's Ursprung aus.

## [mokkabarista-boiler] - 0.10.0 (2026-12-20)
### Added
- **Papierkorb**: `POST /api/trash` (`{paths}`) verschiebt nach `/.trash/{id}` statt zu löschen. Weitere Endpunkte:
  - `GET /api/trash` listet die eigenen Einträge.
  - `POST /api/trash/{id}/restore` stellt am alten Ort wieder her. Fehlt der Ordner, geht es in die persönliche Wurzel; bei Namensgleichheit wird „name (1)“ vergeben.
  - `DELETE /api/trash/{id}` löscht endgültig, `DELETE /api/trash` leert den Papierkorb.
  - Einträge werden nach 30 Tagen automatisch entfernt (Prüfung alle 6 Stunden).
  - Der Papierkorb ist in WebDAV, Suche, Thumbnails, Favoriten und Freigaben unsichtbar.
  - Die Wurzel, `/spaces` und Space-Wurzeln lassen sich nicht in den Papierkorb legen.
- **ZIP-Download** `POST /api/zip` (`{paths}`): mehrere Dateien und Ordner als ein Archiv. Leserecht wird je Element geprüft. Bereits komprimierte Formate werden nur gespeichert, nicht erneut komprimiert. Das Archiv wird gestreamt.
- `GET /api/me/usage`: belegter Speicher und Anzahl eigener Dateien.
### Changed
- TUS-Uploads landen als Datei des hochladenden Benutzers, statt „admin“ zu gehören. Fertige Uploads werden verschoben statt komplett in den Arbeitsspeicher gelesen.
- `TUS_MAX_SIZE` ist standardmäßig 10 GiB (bisher 100 MB).
- Ein TUS-`PATCH` darf bis zu 256 MB groß sein. Bisher galt das Standardlimit von axum (2 MB), so dass größere Upload-Stücke abgewiesen wurden.
### Fixed
- **Datenverlust durch `_` in Namen**: Löschen und Verschieben eines Ordners suchten die Unterelemente per `LIKE 'pfad/%'`. Dabei steht `_` für ein beliebiges Zeichen, so dass etwa das Löschen von `/a_b` auch Inhalte von `/axb` erfasste. Die Abfragen vergleichen jetzt exakt per Präfix.
### Security
- **TUS prüft Rechte**: Ein neuer Upload braucht Schreibrecht auf den Zielordner (wie ein WebDAV-`PUT`). Fortsetzen, Status und Abbruch einer Upload-Sitzung sind nur dem Benutzer erlaubt, der sie begonnen hat.

## [mokkabarista-core] - 0.8.0 (2026-12-20)
### Added
- Modell `TrashEntry` für Papierkorb-Einträge.

## [mokkabarista-crema] - 0.18.0 (2026-12-20)
### Changed
- **Verwaltung neu gestaltet** im Stil von Profil und Einstellungen: Seitenkopf, vier Kennzahlen (Benutzer, Gruppen, Spaces, belegter Speicher) und Reiter für **Benutzer**, **Gruppen** und **Spaces**. Alle Texte sind übersetzt (`AdminTexts` in `i18n.rs`).
- **Benutzerliste**: eine schlanke Zeile pro Benutzer mit Avatar, Anzeigename, `@benutzername` und E-Mail, Badges für Rolle, Status und Sprache, „Zuletzt aktiv“ und Speicherverbrauch. Aktionen stecken in einem ⋮-Menü (Bearbeiten, Passwort zurücksetzen, Deaktivieren/Aktivieren, Löschen) statt in Auswahllisten und Passwortfeldern in jeder Zeile. Suchfeld über der Liste; auf dem Handy werden die Zeilen zu Karten.
- **Dialoge**: Benutzer anlegen (mit Anzeigename, E-Mail, Passwort-Wiederholung, Passwort-Generator, Rolle und Sprache als Kacheln), Benutzer bearbeiten (inkl. Konto-aktiv-Schalter), Passwort zurücksetzen und Löschen mit Bestätigung, die erklärt, was mit Dateien, Freigaben und Gruppen passiert.
- **Gruppen** als Karten mit Mitgliedern als Namens-Chips (Entfernen per ×). Mitglieder werden über eine durchsuchbare Benutzerauswahl hinzugefügt statt über die Eingabe von Benutzer-IDs. Gruppen lassen sich umbenennen und löschen. Leere Zustände mit Hinweis und Aktion.
- **Spaces-Übersicht**: alle Spaces mit Farbe, Besitzer, Mitgliedern (Benutzer/Gruppe mit Lese-/Schreibrecht), Speicher und Link zum Öffnen.
- Jede Aktion meldet ihr Ergebnis über `?status=` (z. B. „Benutzername bereits vergeben“, „Mindestens ein aktiver Admin muss erhalten bleiben“). Die Meldung entfernt beim Ausblenden nur noch den `status`-Parameter aus der Adresse, andere Parameter wie `tab` bleiben.
- Eigenes Konto und letzter aktiver Admin: Deaktivieren, Löschen und Rollenwechsel sind ausgegraut und erklärt.
### Fixed
- Die Eingabefelder „Benutzername“ und „Gruppenname“ waren ungestylt; E-Mail-Felder erhalten jetzt ebenfalls das gemeinsame Feld-Design.
- Größenangaben über 1 GB werden in GB statt in sehr großen MB-Werten angezeigt.

## [mokkabarista-boiler] - 0.9.0 (2026-12-20)
### Added
- `GET /api/admin/overview`: Benutzer mit letzter Aktivität, Speicherverbrauch und Avatar-Kennung, Gruppen sowie Spaces mit Besitzername, Mitgliedern (Freigaben auf den Space-Ordner) und Speicherverbrauch in einer Antwort.
- `DELETE /api/admin/users/{id}`: löscht ein Konto. Dateien und Spaces gehen an den löschenden Admin über, Freigaben an das Konto, Gruppenmitgliedschaften, Favoriten und Avatar werden entfernt.
- `PATCH /api/admin/users/{id}` akzeptiert zusätzlich `display_name` und `email`.
- `PATCH /api/admin/groups/{id}` (umbenennen) und `DELETE /api/admin/groups/{id}` (löscht auch Mitgliedschaften und Freigaben an die Gruppe).
- Neue Spalte `users.last_seen_at`: wird bei erfolgreicher Passwort-Anmeldung gesetzt, höchstens einmal pro Minute.
### Security
- **Schutz vor dem Aussperren**: Admins können sich nicht selbst herabstufen, deaktivieren oder löschen (`409 cannot_lock_out_self`), und der letzte aktive Admin bleibt erhalten (`409 last_admin`).

## [mokkabarista-core] - 0.7.0 (2026-12-20)
### Added
- Modelle `AdminOverview`, `AdminUserSummary`, `AdminSpaceSummary` und `SpaceMember` für die Verwaltungsübersicht.

## [mokkabarista-crema] - 0.17.0 (2026-12-20)
### Changed
- **Office-Editor im Vollbild**: Collabora füllt beim Öffnen einer Office-Datei das ganze Browserfenster, ohne Seitenleiste, Suchleiste und Rahmen. Zurück in den Ordner geht es über den Schließen-Knopf (×) in der Collabora-Leiste (`UI_Close` per `postMessage`). Während Collabora lädt, zeigt die Seite Dateiname, Ladeanzeige und einen Zurück-Link.
- `crema` übergibt beim Anlegen der WOPI-Sitzung den eigenen Ursprung (`scheme://host`, berücksichtigt `X-Forwarded-Proto`/`X-Forwarded-Host`).

## [mokkabarista-boiler] - 0.8.0 (2026-12-20)
### Security
- **WOPI-Sitzungen prüfen den Zugriff**: `POST /api/wopi/session/{id}` gab bisher jedem angemeldeten Benutzer ein WOPI-Token für jede Datei-ID, also Lese- und Schreibzugriff auf fremde Dateien. Jetzt gelten dieselben Regeln wie bei WebDAV (`check_node_access`): Ohne Leserecht gibt es `403`.
- **Schreibrecht wird durchgesetzt**: Das Token enthält signiert, ob der Benutzer schreiben darf. `CheckFileInfo` meldet `UserCanWrite` entsprechend (bei Freigabe mit Leserecht öffnet Collabora schreibgeschützt), `PutFile` und Sperr-Operationen außer `GET_LOCK` liefern ohne Schreibrecht `403`.
### Fixed
- In Collabora arbeitete jeder Benutzer als „admin“. `UserId` ist jetzt die echte Benutzer-ID, `UserFriendlyName` der Anzeigename (sonst der Benutzername).
### Added
- `POST /api/wopi/session/{id}?origin=…`: Ursprung der einbettenden Seite. Er wird signiert im WOPI-Token gespeichert und in `CheckFileInfo` als `PostMessageOrigin` mit `ClosePostMessage: true` zurückgegeben; die Editor-URL erhält `closebutton=1`. Akzeptiert werden nur reine `http(s)://host[:port]`-Ursprünge.

## [mokkabarista-core] - 0.6.0 (2026-12-20)
### Added
- `CheckFileInfoResponse` um `PostMessageOrigin` und `ClosePostMessage` erweitert.

## [mokkabarista-core] - 0.5.0 (2026-12-20)
### Added
- `wopi::office_mime_type` kennt jetzt auch OpenDocument-Zeichnungen (`odg`).
- Modul `dav_path` mit `encode_path`, `encode_segment` und `decode_path` für die Percent-Kodierung von WebDAV-Pfaden (RFC 3986). Dekodiert wird pro Segment; kodierte Schrägstriche (`%2F`) und Null-Bytes werden abgelehnt.

## [mokkabarista-boiler] - 0.7.0 (2026-12-20)
### Added
- Neue Umgebungsvariable `WOPI_SRC_URL` (Standard `http://boiler:8080`): Adresse, unter der Collabora `boiler` erreicht.
### Fixed
- **Office-Bearbeitung mit Collabora funktioniert jetzt**: Die Editor-URL aus `POST /api/wopi/session/{id}` enthielt keinen `WOPISrc`-Parameter, Collabora wusste also nicht, welche Datei es laden soll. Platzhalter aus der Discovery (`<ui=UI_LLCC&>`) werden entfernt.
- **WebDAV-Pfade werden dekodiert**: Leerzeichen, Umlaute und Sonderzeichen in Anfragepfaden und im `Destination`-Header (`MOVE`/`COPY`, OpenCloud-Chunking) wurden bisher nicht dekodiert, sodass z. B. `Cold%20brew.txt` wörtlich als Dateiname gespeichert wurde. Ungültige Kodierungen, `%2F` und kodiertes `..` liefern `400`.
- `<D:href>` in `PROPFIND`-Antworten wird jetzt percent-kodiert, wie es WebDAV- und OpenCloud-Clients erwarten.

## [mokkabarista-crema] - 0.16.0 (2026-12-20)
### Added
- **Neu → Office-Dokument**: Untermenü mit allen Office-Formaten, die Collabora bearbeiten kann, gruppiert nach Dokument (`odt`, `docx`, `doc`, `rtf`), Tabelle (`ods`, `xlsx`, `xls`, `csv`), Präsentation (`odp`, `pptx`, `ppt`) und Zeichnung (`odg`), jeweils mit Dateiendung. Die neue Datei wird leer angelegt und sofort in Collabora geöffnet, das daraus ein leeres Dokument des passenden Typs macht. Auf schmalen Bildschirmen klappt das Untermenü unter dem Eintrag auf.
### Fixed
- Pfade werden beim Zugriff auf `boiler` per WebDAV kodiert und `href`s dekodiert; Dateinamen mit `#`, `?` oder `%` funktionieren damit.
### Changed
- Hinweis auf die Standard-Zugangsdaten `admin / admin` von der Anmeldeseite entfernt.

## [mokkabarista-drip] - 0.2.1 (2026-12-20)
### Fixed
- Pfade werden in WebDAV-Anfragen kodiert und `href`s aus `PROPFIND` dekodiert.

## [Infra] - 2026-12-20 (Collabora)
### Fixed
- Collabora meldete seine interne Adresse `https://collabora:9980` als Editor-URL, die der Browser weder auflösen noch per HTTPS erreichen kann. Neu in `compose.yaml`: `server_name` (`COLLABORA_SERVER_NAME`, Standard `localhost:9980`), `ssl.termination` (`COLLABORA_SSL_TERMINATION`, Standard `false`) und `net.frame_ancestors` (`COLLABORA_FRAME_ANCESTORS`, Standard `localhost:3001`), damit crema den Editor einbetten darf.
- Healthcheck von Collabora abgeschaltet: Das Image enthält weder Shell noch `curl`, der Container galt deshalb immer als „unhealthy“.

## [Infra] - 2026-12-20
### Added
- **README** für GitHub neu geschrieben: Screenshots (`docs/screenshots/`), Installationsanleitung (Skript und manuell), Konfigurationstabelle, Ports, Clients verbinden, Betrieb, Architekturdiagramm.
- **Lizenz**: Apache License 2.0 (`LICENSE`).
### Fixed
- `compose.yaml` gibt `AUTH_TOKEN`, `AUTH_USER` und `AUTH_PASS` jetzt auch an `boiler` weiter. Bisher lief `boiler` trotz von `install.sh` erzeugtem Token mit `dev-token`, während `crema`, `ristretto` und `cupping` das neue Token nutzten.
- `install.sh` und `update.sh` bauen die Rust-Services nacheinander (parallele Builds brauchen mehr als 4 GB RAM).
- `smoke_compose.sh`: Prüfung der Web-UI folgt der Weiterleitung zur Anmeldung und bricht nicht mehr zufällig mit `curl`-Fehler 23 ab (`grep -q` mit `pipefail`).

## [mokkabarista-crema] - 0.15.0 (2026-12-20)
### Changed
- **Profilseite neu gestaltet**: Kopfkarte mit großem Avatar (Klick oder Kamera-Knopf zum Ändern, Vorschau vor dem Hochladen), Anzeigename, `@benutzername` und Rollen-Badge; darunter Bereiche „Persönliche Daten“ und „Sicherheit“ im zweispaltigen Layout (Titel und Erklärung links, Felder mit Labels rechts).
- **Passwort ändern** mit drei Feldern (aktuell, neu, wiederholen), Anzeigen-Knopf je Feld und Mindestlänge von 8 Zeichen (Prüfung im Browser und in `crema`).
- **Einstellungsseite neu gestaltet**: Erscheinungsbild als Kacheln mit Mini-Vorschau (Hell, Dunkel, System), Sprache als Kacheln, die direkt speichern; kein Speichern-Button mehr.
- Zurück-Button „Dateibrowser“ auf Profil und Einstellungen entfernt; aktive Seite im Avatar-Menü markiert.
### Added
- **Rückmeldungen** nach Profil-Aktionen (`?status=…`): grüne bzw. rote Meldung oben, u. a. „Das aktuelle Passwort ist falsch.“, „Die neuen Passwörter stimmen nicht überein.“, „Profilbild entfernt.“
- **Profilbild entfernen** (`POST /profile/avatar/delete`).
- Einstellung **Dateiliste** (Liste oder Raster als Standardansicht, im Browser gespeichert).
- Bereich **Clients verbinden** mit Server- und WebDAV-Adresse zum Kopieren; neue Umgebungsvariable `PUBLIC_BOILER_URL` (Standard `http://localhost:8080`, in `compose.yaml` gesetzt).
- Bereich **Über** mit Version.
- Eintrag **Einstellungen** unten in der Seitenleiste über „Abmelden“; Icons im Avatar-Menü.
### Fixed
- Feld „Anzeigename“ war ohne `type="text"` und damit ungestylt (weißes Feld im Dunkelmodus).
- Elemente mit `hidden`-Attribut werden auch bei eigenem `display`-Stil ausgeblendet.

## [mokkabarista-boiler] - 0.6.0 (2026-12-20)
### Added
- `DELETE /api/me/avatar` entfernt das eigene Profilbild (Datei und `avatar_mime`); ohne gesetztes Bild ebenfalls `204`.

## [mokkabarista-crema] - 0.14.1 (2026-12-20)
### Changed
- Web-UI läuft jetzt auf **Port `3001`** statt `3000`: Standardwert von `BIND_ADDR`, Port-Mapping und Healthcheck in `compose.yaml`, `scripts/install.sh`, `scripts/smoke_compose.sh` und README angepasst.

## [mokkabarista-crema] - 0.14.0 (2026-12-19)
### Added
- **Neues Icon & Favicon**: Bildmarke „Kaffeetasse mit Mint-Crema und Dampf“ auf marineblauer Kachel in drei SVG-Varianten (`crates/crema/assets/brand/`): volle Marke für Seitenleiste/Anmeldung, vereinfachte Marke für 16–48 px, randlose Variante für App-Icons.
- Echtes `favicon.ico` (16/32/48 px) statt des bisher als `.ico` ausgelieferten SVGs, dazu `/apple-touch-icon.png` (180 px), `/icon-192.png`, `/icon-512.png` (maskable) und ein Web-App-Manifest unter `/manifest.webmanifest`.
- Render-Skript `crates/crema/assets/brand/render.mjs` (Node + `sharp`) zum Neuerzeugen der Rasterdateien.
### Changed
- `/favicon.svg` liefert jetzt die vereinfachte Marke, `/logo.svg` die volle Marke; `ui::LOGO_SVG` wird per `include_str!` aus der SVG-Quelle eingebunden.

## [mokkabarista-crema] - 0.13.0 (2026-12-19)
### Changed
- **Neues Design „Harbor Mint“** (übernommen aus StockHarbor): semantische Farb-Tokens für Hell/Dunkel (Mint-Akzent `#3EE6B0`, Marineblau `#0B2545`), Karten mit dezentem Schatten, Mint-Primärbuttons mit dunkler Schrift, überarbeitete Tabellen-, Menü-, Modal- und Formularstile. Die bisherigen `--oc-*`-Variablen bleiben als Aliase erhalten.
- **App-Layout mit marineblauer Seitenleiste** über die volle Höhe (Logo, Navigation mit Mint-Hervorhebung, Spaces, Admin, Abmelden und Version unten); Suche, Details-Umschalter und Avatar in einer schlanken Leiste über dem Inhalt. Die dunkle Kopfleiste und der abgerundete Workspace-Rahmen entfallen.
- **Mobil**: Die Seitenleiste wird unter 860 px zur Kopfzeile mit Menü-Button; in der Dateiliste werden auf schmalen Bildschirmen die Spalten „Geändert“ bzw. „Größe“ ausgeblendet, das Details-Panel öffnet als Bottom-Sheet.
- **Anmeldeseite** ohne Kopfleiste und Suche: Logo, zentrierte Karte und Sprachauswahl (EN/DE).
- Logo als marineblaue Kachel mit Mint-Dampf (funktioniert jetzt auch als Favicon auf hellem Hintergrund); Standardfarbe neuer Spaces ist Mint.
### Added
- Schriften **Geist** und **Geist Mono** (Latin-Subset, OFL-1.1) lokal eingebettet und unter `/assets/fonts/*.woff2` ausgeliefert (`crates/crema/assets/fonts/`), ohne externe Font-CDNs.

## [mokkabarista-ristretto] - 0.2.1 (2026-12-14)
### Added
- `.pdf` in `is_supported_image_path` für `imagor`-Thumbnailing freigeschaltet.

## [mokkabarista-crema] - 0.9.1 (2026-12-14)
### Added
- PDF-Thumbnails in der Dateiliste und Details-Seitenleiste inkl. `onerror`-Fallback auf das Datei-Icon.
- Direktes Anlegen von **Textdateien (.txt)** und **Markdown-Dateien (.md)** im `+ Neu`-Menü (inkl. automatischer Dateiendung).
### Fixed
- Breadcrumb bei Spaces zeigt jetzt den **Space-Namen** statt der internen Space-ID.
- `/spaces`-Verzeichnis wird in der Personal-Dateiliste (`/` und `PROPFIND /dav/`) ausgeblendet; Spaces erscheinen ausschließlich in der linken Seitenleiste.

## [mokkabarista-crema] - 0.9.0 (2026-12-14)
### Added
- Eingebauter Text-Editor (`GET /text-edit/{node_id}`, `POST /actions/save-text`) für `.txt`- und Code-/Konfigurationsdateien.
- Eingebauter Markdown-Editor für `.md`/`.markdown` mit Icon-Umschaltung zwischen **Text (Syntax-Highlighting)** (`CODE_ICON_SVG`) und **WYSIWYG-Editor** (`WYSIWYG_ICON_SVG`).
- Anlegen von Spaces in das `+ Neu`-Menü als Submenü **Spaces** verschoben.
### Fixed
- Dark-Mode-Kontrast für Datei-/Ordner-Links (`--oc-link`), Ordner- und Datei-Icons (`--oc-folder-*`, `--oc-file-*`) sowie Primär-Buttons (`--oc-accent`) korrigiert.
- Profil-Menü (`.dropdown-menu.profile-menu`) rechtsbündig zum Avatar (`right: 0; left: auto`) ausgerichtet, damit es immer im Browser-Sichtfeld öffnet.

## [mokkabarista-crema] - 0.12.0 (2026-12-15)
### Added
- **Mehrfachauswahl per Checkboxen** (`#select-all`, `.row-chk` in Listen- & Rasteransicht) mit **Bulk-Aktionsleiste** (`POST /actions/bulk`) für **Löschen**, **Verschieben**, **Kopieren** und **Zu Favoriten hinzufügen**.
- **Ordner- & Space-Auswahl-Dropdown** beim einzelnen und Bulk-Verschieben/Kopieren (`Personal /`, alle `Spaces` mit Namen sowie Unterordner des aktuellen Verzeichnisses).
- **Gelb gefülltes Stern-Icon (`#F59F00`)** direkt neben als Favorit markierten Dateien/Ordnern sowie im Kontext-Menü.
### Fixed
- Escaping von `.join('\\n')` in `fillBulkInputs()` korrigiert, sodass das gesamte Browser-Script (inkl. `setViewMode('grid')`) fehlerfrei ausgeführt wird.
- Freigabe-Ansichten (`/shared` und `/shares/{node_id}`) zeigen jetzt Klarnamen (Anzeigename/Benutzername bzw. Gruppenname) sowie Space-Namen im Pfad statt interner UUIDs.

## [mokkabarista-boiler] - 0.5.4 (2026-12-15)
### Added
- `favorites`-Tabelle in SQLite sowie `GET /api/favorites`, `POST /api/favorites/{node_id}` und `DELETE /api/favorites/{node_id}`.
- `GET /api/shares` zur Auflistung aller vom Benutzer (bzw. Admin) mit anderen geteilten Inhalte.

## [mokkabarista-crema] - 0.11.0 (2026-12-15)
### Added
- **Favoriten** (`/favorites`, Stern-Icon unter Persönlich in der Sidebar) inkl. Hinzufügen/Entfernen im Kontext-Menü (`POST /actions/favorite`).
- **Freigaben**-Übersicht (`/shared`, unterhalb von Favoriten in der Sidebar) für alle mit anderen geteilten Inhalte.
- **Umbenennen** (`POST /actions/rename` + `#rename-modal`) im Drei-Punkte-Kontextmenü.

## [mokkabarista-crema] - 0.10.1 (2026-12-15)
### Added
- Umschaltung zwischen **Listenansicht** und **Rasteransicht** (mit großen Datei-Thumbnails) im Dateibrowser (`setViewMode('list' | 'grid')`, gespeichert in `localStorage`).
- **Drei-Punkte-Kontextmenü (`⋮`)** in der `Actions`-Spalte (bündelt Verschieben, Kopieren, Editor/Collabora, Download und Löschen); **Infos** und **Teilen** bleiben direkt sichtbar.
### Changed
- AdminLTE v4 / Bootstrap 5.3 zurückgebaut auf das schlanke OpenCloud-inspirierte Custom-Layout (inkl. `crates/crema/assets/` entfernt).

## [mokkabarista-crema] - 0.10.0 (2026-12-15)
### Changed
- Komplette Web-UI auf **AdminLTE v4 + Bootstrap 5.3** (MIT, offline gebündelt unter `crates/crema/assets/`) mit Mokka-Teal-Akzent (`#143642`) und Light/Dark/Auto-Unterstützung (`data-bs-theme`) umgestellt.
- Alle Seiten (Login, Dateibrowser, Spaces, Admin-Dashboard mit Small-Boxes, Freigaben, Suche, Profil, Einstellungen, Text-/Markdown-Editor, Vorschau, Collabora) auf das einheitliche AdminLTE-Layout migriert.

## [mokkabarista-cupping] - 0.2.1 (2026-12-14)
### Added
- Teilstring-/Prefix-Suche auf Dateinamen und Pfaden (`RegexQuery` in `index.rs`), sodass auch Teilbegriffe (z. B. `espr` für `espresso.md`) gefunden werden.
- Automatische Re-Indexierung bestehender Dateien beim Start von `mokkabarista-boiler`.

## [mokkabarista-core] - 0.4.2 (2026-12-14)
### Changed
- `SpaceInfo` um `root_path`, `color`, `owner_id` und `created_at` erweitert.

## [mokkabarista-boiler] - 0.5.3 (2026-12-14)
### Added
- `spaces`-Tabelle in SQLite sowie `GET /api/spaces` und `POST /api/spaces` (inkl. Freigabe über `root_id` und Auflistung in `/graph/v1.0/me/drives`).

## [mokkabarista-crema] - 0.8.0 (2026-12-14)
### Added
- Spaces in der linken Seitenleiste unter **Personal** mit wählbarer Ordner-Farbe (`+ Space`-Modal, `POST /actions/spaces`) und direkter Freigabe-Verlinkung.
### Changed
- Details-Seitenleiste-Toggle als Icon in den Header (links vom Profil-Avatar) verschoben.

## [mokkabarista-boiler] - 0.5.2 (2026-12-14)
### Added
- Profil-Endpunkte für angemeldete Benutzer: `PATCH /api/me/profile` (Anzeigename), `POST /api/me/password` (Passwortwechsel mit Prüfung des aktuellen Passworts) und `POST /api/me/avatar` / `GET /api/me/avatar/{user_id}` (Avatar-Bildspeicher).

## [mokkabarista-crema] - 0.7.0 (2026-12-14)
### Added
- Profil-Menü am Benutzer-Avatar im Header mit **Profil** (`/profile`), **Einstellungen** (`/settings`) und **Abmelden** (`/logout`).
- Profil-Seite (`/profile`): Anzeigename ändern, Passwort ändern, Avatar-Bild hochladen.
- Einstellungs-Seite (`/settings`): Sprachauswahl (`en`/`de`) und Theme-Auswahl (**Light**, **Dark**, **Auto (System)**).

## [mokkabarista-crema] - 0.6.0 (2026-12-14)
### Changed
- Web-UI-Layout am OpenCloud-Dateilisten-Design ausgerichtet: dunkle Teal-Top-Bar (`#143642`) mit Logo, Pill-Suche und Benutzer-Avatar, linke Sidebar (`Persönlich` / `Admin`) inkl. Versionsanzeige im Footer, abgerundetes weißes Hauptpanel, `+ Neu` / `Upload`-Toolbar, `Modified`-Spalte (`oc:mtime`), Dateigrößen-Formatierung und Tabellen-Zusammenfassung.
- Zweifarbiges SVG-Ordner-Icon (`FOLDER_ICON_SVG`), SVG-Action-Icons (Details/Info, Verschieben, Kopieren, Freigaben, Collabora, Download, Löschen), lokalisierte Datumsformatierung in `Modified` (`DE`: `DD.MM.YYYY, HH:MM`, `EN`: `Mon D, YYYY, HH:MM`), auf- und zuklappbare rechte Details-Seitenleiste (inkl. Persistenz über `localStorage`), direkte Dateivorschau (`GET /preview/{node_id}`) bzw. Collabora-Start beim Klick auf den Dateinamen, `+ Neu`-Dropdown-Menü (Ordner/Datei) mit Namens-Modal (`OK`/`Abbrechen`), Upload-Modal mit Multi-File- & Drag-&-Drop-Unterstützung sowie Spaltensortierung (`Name`, `Size`, `Modified`) mit Ordnern immer oben.

## [mokkabarista-crema] - 0.5.1 (2026-12-14)
### Added
- Eigenes SVG-Logo (`ui::LOGO_SVG`) im Header und als Favicon unter `/favicon.svg` (`/favicon.ico`, `/logo.svg`).
- Zweifarbiges SVG-Ordner-Icon (`ui::FOLDER_ICON_SVG`) in der Dateiliste.
### Removed
- Theme-/Dark-Mode-Umschaltung entfernt (einheitliches Clean-Cloud-Theme).

## [mokkabarista-core] - 0.4.1 (2026-12-14)
### Added
- `lang`-Feld an `UserAccount` sowie `normalize_lang` (Deutsch `de` und Englisch `en` als Fallback).

## [mokkabarista-boiler] - 0.5.1 (2026-12-14)
### Added
- Persistente `lang`-Spalte an `users` (inkl. SQLite-Migration) und `lang` in `AuthContext` / `GET /api/me`.
- `PATCH /api/me/lang` für Benutzer-Sprachwechsel sowie `lang`-Unterstützung in der Admin-API (`/api/admin/users`).

## [mokkabarista-crema] - 0.5.0 (2026-12-14)
### Added
- Mehrsprachige UI (`i18n.rs`) für **Englisch** (Fallback) und **Deutsch** pro Benutzer.
- Sprach-Umschalter (`EN` / `DE`) in der Top-Bar (`POST /actions/lang`) sowie Sprachauswahl pro Benutzer im Admin-Bereich (`/admin`) und auf `/login`.

## [mokkabarista-crema] - 0.4.1 (2026-12-14)
### Changed
- **Clean Cloud** als festes Material-Design-3-Theme in `ui.rs` übernommen (inkl. Light-/Darkmode-Toggle, FAB und kompakter Tabellenansicht).

## [mokkabarista-crema] - 0.4.0 (2026-12-14)
### Added
- Material-Design-3-UI (`ui.rs`) mit **3 live umschaltbaren Design-Vorschlägen** (*1. Espresso*, *2. Clean Cloud*, *3. Gallery*) und **Light-/Darkmode-Toggle** (gespeichert in `localStorage` inkl. System-Erkennung).

## [mokkabarista-core] - 0.4.0 (2026-12-14)
### Added
- `owner_id`-Feld an `NodeMetadata` in `model.rs`.

## [mokkabarista-boiler] - 0.5.0 (2026-12-14)
### Changed
- Passwort-Hashing auf **Argon2id** (`argon2`) umgestellt.
- `owner_id`-Spalte an `nodes` ergänzt; `check_node_access` berücksichtigt Owner, Admin-Rolle, Benutzer- und Gruppenfreigaben.
- Durchgängige Autorisierungsprüfung über WebDAV (`PROPFIND` inkl. Child-Filter, `GET`/`HEAD`, `PUT`, `MKCOL`, `DELETE`, `MOVE`/`COPY`), `TUS`, `OCS` (`/ocs/v1.php/cloud/user`, `/graph/v1.0/me/drives`), Freigabe-Endpunkte und `/api/access/*` für Suche & Thumbnails.

## [mokkabarista-crema] - 0.3.1 (2026-12-14)
### Changed
- Filterung von `cupping`-Suchtreffern (`/api/access/filter`) und Zugriffsprüfung vor Thumbnail-Proxy (`/api/access/{node_id}`) über `mokkabarista-boiler`.

## [mokkabarista-core] - 0.3.1 (2026-12-14)
### Added
- Multi-User-, Gruppen- und Freigabe-Modelle (`UserRole`, `UserAccount`, `GroupInfo`, `ShareTargetKind`, `SharePermission`, `ShareEntry`) in `model.rs`.

## [mokkabarista-boiler] - 0.4.0 (2026-12-14)
### Added
- Persistente SQLite-Tabellen für `users`, `groups`, `group_members` und `shares` inkl. gesalzenem SHA-256-Passwort-Hash und Admin-Seeding beim Start.
- `AuthContext` in `auth.rs` für Benutzer- und Rollenprüfung.
- Admin-API (`/api/admin/users`, `/api/admin/groups`, Mitgliederverwaltung, Rollen-/Status-Updates, Passwort-Reset) mit strikter `403 Forbidden`-Prüfung für Nicht-Admins.
- Freigabe-API (`/api/me`, `/api/share-targets`, `/api/shares/{node_id}`) sowie Zugriffsprüfung in `webdav.rs` (`GET`/`HEAD`).
- Integrationstest `multi_user_groups_shares_and_admin_rbac_work`.

## [mokkabarista-crema] - 0.3.0 (2026-12-14)
### Added
- Login-/Logout-Flow (`/login`, `/logout` via HttpOnly-Cookie) und Benutzerkontext.
- Freigabe-Dialog (`/shares/{node_id}`) für Benutzer und Gruppen (`read`/`write`).
- Admin-Bereich (`/admin`) für Benutzer- und Gruppenverwaltung (nur für Admins).
- Collabora-Editor-Integration (`/edit/{node_id}`) mit `<iframe>` und Auto-Submit-Form-POST (`access_token`).

## [mokkabarista-drip] - 0.2.0 (2026-12-14)
### Added
- Eigenständiges CLI-/Daemon-Binary (`clap`) mit `drip sync` (`--watch`, `--interval`) und `drip status`.
- WebDAV-Client (`dav.rs`) für rekursives `PROPFIND`, `GET`, `PUT` (mit `If-Match`), `MKCOL` und `DELETE` gegen `mokkabarista-boiler`.
- Bidirektionale Synchronisation (`sync.rs`) mit lokalem Sync-State (`.mokkabarista-sync.json` + SHA-256), Delta-Erkennung und Konfliktsicherung (`.conflict-<ts>`).
- End-to-End-Integrationstest (`tests/sync_flow.rs`) gegen eine laufende `mokkabarista-boiler`-Instanz.

## [mokkabarista-core] - 0.3.0 (2026-12-14)
### Added
- WOPI-Protokolltypen und Office-MIME-Helper in `wopi.rs` (`CheckFileInfoResponse`, `WopiSessionResponse`, `WopiOverride`, `is_supported_office_file`, `office_mime_type`).

## [mokkabarista-boiler] - 0.3.0 (2026-12-14)
### Added
- WOPI-Discovery-Client (`/hosting/discovery`), HMAC-SHA256-signierte, benutzer- und dateigebundene `access_token`-Erstellung (`POST /api/wopi/session/{file_id}`) und Token-Validierung in `wopi.rs`.
- WOPI-Endpunkte: `GET /wopi/files/{file_id}` (`CheckFileInfo`), `GET/POST /wopi/files/{file_id}/contents` (`GetFile`/`PutFile` mit Lock-Prüfung und `JobEvent::FileUpserted` für `cupping`), `POST /wopi/files/{file_id}` (`LOCK`, `UNLOCK`, `REFRESH_LOCK`, `GET_LOCK`, `UNLOCK_AND_RELOCK`) mit persistenter `wopi_locks`-Tabelle in SQLite.
- Integrationstest für WOPI-Session, `CheckFileInfo`, Lock-Konflikt (`409`), `PutFile` und `GetFile`.

## [mokkabarista-crema] - 0.2.0 (2026-12-14)
### Added
- Eigenständige Rust-SSR-Web-UI (`axum`) mit Dateibrowser (`/`, `/browse/*`), Ordner-Anlage (`POST /actions/mkdir`), Multipart-Upload (`POST /actions/upload`) und Löschen (`POST /actions/delete`) über `mokkabarista-boiler`.
- Proxy-Endpunkte für Downloads (`/api/download`), Vorschaubilder (`/api/thumbnails/{node_id}` via `mokkabarista-ristretto`) und Volltextsuche (`/api/search` & Suchansicht `/?q=...` via `mokkabarista-cupping`).
- WebDAV-`PROPFIND`-XML-Parser (`dav_client.rs`) inkl. Unit-Test und Integrationstest (`tests/web_ui.rs`).

## [mokkabarista-cupping] - 0.2.0 (2026-12-14)
### Added
- Persistenter Volltext-Suchindex auf Basis von `tantivy` (`index.rs`) unter `INDEX_DIR` für Dateinamen, Pfade, Metadaten und extrahierte Textinhalte.
- Event-Endpunkt (`POST /events`) für inkrementelle Updates, Verschiebungen und Löschungen durch `mokkabarista-boiler` (`JobEvent`).
- Such-API (`GET /search?q=...&limit=...`) sowie manueller Index-Endpunkt (`POST /index`) und `/healthz`.
- Integrationstest (`tests/search.rs`) für Event-Indexierung, Volltextsuche und Löschung.

## [mokkabarista-ristretto] - 0.2.0 (2026-12-14)
### Added
- Thumbnail-API (`GET /thumbnails/{node_id}`) mit `imagor`-HMAC-SHA1-URL-Signierung (`signer.rs`).
- Disk-Cache (`cache.rs`) mit `X-Cache: HIT/MISS` und Cache-Invalidierung über `POST /events` (`JobEvent`).
- Interner Source-Proxy (`GET /internal/source`) zur authentifizierten Abholung von Originaldateien aus `mokkabarista-boiler`.
- Ablehnung nicht-unterstützter Dateitypen mit `415 Unsupported Media Type`.
- Unit- und Integrationstests (`signer.rs`, `tests/thumbnailer.rs`).

## [mokkabarista-core] - 0.2.1 (2026-12-14)
### Added
- `OcsUserPayload` und `DriveListResponse` (LibreGraph Spaces-Basis) in `protocol.rs`.
- Header-Konstanten `ACCEPT_RANGES` und `CONTENT_RANGE` in `protocol::headers`.

## [mokkabarista-boiler] - 0.2.1 (2026-12-14)
### Added
- Asynchroner `EventDispatcher` (`events.rs`), der `JobEvent`s an `RISTRETTO_URL` und `CUPPING_URL` sendet.
- WebDAV `Range`-Requests (`206 Partial Content` / `416`), `If-Match`/`If-None-Match` (`412`) und `X-OC-Mtime`-Unterstützung.
- OpenCloud Chunking v1 (`/remote.php/dav/uploads/{user}/{upload_id}`) inkl. `.file`-Assembly.
- `/ocs/v1.php/cloud/user`, `/ocs/v2.php/cloud/user` und `/graph/v1.0/me/drives`.

## [mokkabarista-core] - 0.2.0 (2026-12-14)
### Added
- Domain-Modelle (`NodeMetadata`, `NodeKind`, `SpaceInfo`, `TusUploadSession`) in `model.rs`.
- OpenCloud-/WebDAV-/TUS-Protokollkonstanten und OCS-Capabilities-/Status-Typen in `protocol.rs`.
- `JobEvent`-Enum (`FileUpserted`, `FileDeleted`, `NodeMoved`) in `events.rs`.

## [mokkabarista-boiler] - 0.2.0 (2026-12-14)
### Added
- Dateisystem-Blob-Store + SQLite-Metadatenbank (`storage.rs`) mit Path-Traversal-Schutz.
- Dev-Auth-Middleware (`auth.rs`) mit Basic Auth & Bearer-Token sowie öffentlichen `/healthz`- und `/status.php`-Endpunkten.
- OpenCloud-kompatible WebDAV-Endpunkte (`/dav/*` und `/remote.php/dav/files/{user}/*`) inkl. `PROPFIND`, `GET`, `HEAD`, `PUT`, `MKCOL`, `DELETE`, `MOVE`, `COPY` und `OC-FileId`/`OC-ETag`-Headern.
- Resumable-Upload-Endpunkte (`/tus`, `/tus/{id}`) nach TUS 1.0.0 (`OPTIONS`, `POST`, `HEAD`, `PATCH`, `DELETE`).
- OCS-Capabilities-Stub (`/ocs/v1.php/cloud/capabilities`, `/ocs/v2.php/cloud/capabilities`).
- Integrationstests für Auth, WebDAV-CRUD und TUS-Chunked-Upload.

## [mokkabarista-core] - 0.1.0 (2026-12-14)
### Added
- Initiales Library-Crate mit `ServiceInfo` und Basis-Unit-Test.

## [mokkabarista-boiler] - 0.1.0 (2026-12-14)
### Added
- Initiales Hauptserver-Binary-Gerüst (`BIND_ADDR`, `RISTRETTO_URL`, `CUPPING_URL`).

## [mokkabarista-crema] - 0.1.0 (2026-12-14)
### Added
- Initiales Web-UI-Service-Gerüst (`BIND_ADDR`, `BOILER_URL`).

## [mokkabarista-ristretto] - 0.1.0 (2026-12-14)
### Added
- Initiales Thumbnailer-Service-Gerüst mit `imagor`-Anbindung (`IMAGOR_URL`, `IMAGOR_SECRET`).

## [mokkabarista-cupping] - 0.1.0 (2026-12-14)
### Added
- Initiales Volltextsuche-Service-Gerüst (`BIND_ADDR`).

## [mokkabarista-drip] - 0.1.0 (2026-12-14)
### Added
- Initiales Desktop-Sync-Client-CLI-Gerüst.
