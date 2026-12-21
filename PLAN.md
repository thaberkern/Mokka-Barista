# Umsetzungsplan – Mokka Barista

Gesamtplan für den Aufbau des OpenCloud-inspirierten Dateiservers **Mokka Barista** in Rust mit Docker-Compose-Auslieferung.

## Phasenübersicht

### Phase 1 – Fundament, Versionierung & `imagor`-Anbindung
- [x] Cargo-Workspace (`mokkabarista-*`) und Grundgerüst aller Crates anlegen
- [x] Eigenständige SemVer-Versionierung je Komponente in `crates/*/Cargo.toml` und `CHANGELOG.md` (seit 0.20.0 durch eine gemeinsame Version ersetzt, ADR-006)
- [x] `imagor` (`shumc/imagor`) als internen Service in `compose.yaml` hinter `mokkabarista-ristretto` einbinden
- [x] Persistente Docker-Volumes (`boiler`-Daten, `cupping`-Index, `ristretto`-Cache) und Healthchecks in `compose.yaml` ergänzen

### Phase 2 – Core & Hauptserver (`mokkabarista-core`, `mokkabarista-boiler`)
- [x] Gemeinsame Domain-Modelle in `mokkabarista-core`: Dateien, Verzeichnisse, Spaces/Shares, Job-Events (Thumbnail, Suche)
- [x] OpenCloud-kompatible Protokoll-Typen und Header-Definitionen in `mokkabarista-core`
- [x] Storage-Layer in `mokkabarista-boiler`: Blob-/Dateisystem-Speicher plus Metadaten-Datenbank (SQLite)
- [x] WebDAV-Endpunkte in `mokkabarista-boiler` (`PROPFIND`, `GET`, `PUT`, `MKCOL`, `DELETE`, `MOVE`, `COPY`)
- [x] Resumable Uploads (TUS) sowie Basis-Endpunkte für Capabilities und Authentifizierung

### Phase 2b – Protokoll-Feinschliff & Event-Dispatch (`mokkabarista-core`, `mokkabarista-boiler`)
- [x] Event-Dispatch (`JobEvent`) von `mokkabarista-boiler` an `RISTRETTO_URL` und `CUPPING_URL`
- [x] WebDAV Range-Requests (`206 Partial Content`), `If-Match`/`If-None-Match` (`412`) und `X-OC-Mtime`
- [x] OpenCloud Chunking v1 (`/remote.php/dav/uploads/{user}/{id}`) und `/ocs/v1.php/cloud/user`
- [x] LibreGraph-Basis-Endpunkt (`/graph/v1.0/me/drives`) für Spaces-Kompatibilität

### Phase 2b – Multi-User, Benutzergruppen & Admin-API (`mokkabarista-core`, `mokkabarista-boiler`)
- [x] Domain-Modelle in `mokkabarista-core` für `User` (Rolle `admin`/`user`, Aktiv-Status), `Group` und `GroupMembership` (m:n) sowie ACL-/Berechtigungsmodelle (Read/Write/Share für Benutzer und Gruppen)
- [x] SQLite-Schema in `mokkabarista-boiler` um `users`, `groups`, `group_memberships`, `permissions`/`shares` sowie `owner_id` an Spaces/Nodes erweitern
- [x] Passwort-Hashing (Argon2id), Token-/Session-Auth und Initial-Admin-Bootstrap per Env in `mokkabarista-boiler` (Ablösung der statischen Einzelbenutzer-Auth)
- [x] Durchgängige Autorisierungsprüfung (Benutzer & Gruppenmitgliedschaften) in WebDAV, TUS, OCS, Suche (`cupping`) und Thumbnailing (`ristretto`)
- [x] Admin-API-Endpunkte in `mokkabarista-boiler` (nur Rolle `admin`): Benutzer-CRUD, Gruppen-CRUD und Verwaltung von Gruppenmitgliedern

### Phase 3 – Thumbnailing (`mokkabarista-ristretto` + `imagor`)
- [x] Thumbnail-API in `mokkabarista-ristretto` für `boiler` und `crema`
- [x] HMAC-URL-Signatur und Proxy-Aufrufe gegen den internen `imagor`-Container (`IMAGOR_URL`, `IMAGOR_SECRET`)
- [x] Caching generierter Thumbnails und Fallback-Handling für nicht-unterstützte Dateitypen

### Phase 4 – Volltextsuche (`mokkabarista-cupping`)
- [x] Suchindex in `mokkabarista-cupping` (`tantivy`) für Dateinamen, Metadaten und Textinhalte
- [x] Inkrementelle Index-Updates und Löschungen über Events/Webhooks von `mokkabarista-boiler`
- [x] Such-API für `boiler` und `crema`

### Phase 5 – Web-UI (`mokkabarista-crema`)
- [x] Eigenständige Rust-Web-UI (SSR) getrennt von `mokkabarista-boiler`
- [x] Login-/Logout-Flow und Benutzerkontext in der Web-UI
- [x] Dateibrowser, Upload/Download über `boiler`, Vorschaubilder über `ristretto`, Suche über `cupping`
- [x] Freigabe-/Berechtigungsdialog im Dateibrowser für einzelne Benutzer und Benutzergruppen
- [x] Admin-Bereich in `crema` (nur für Admins): Benutzerverwaltung (Erstellen, Rollen-/Statuswechsel, Passwort-Reset) und Gruppenverwaltung (Benutzergruppen bilden, bearbeiten und Benutzer zuordnen)
- [x] Integration des Collabora-Editors (`<iframe>` via Form-POST mit `access_token`) für unterstützte Office-Dateien

### Phase 5b – Collabora Online Support (`collabora/code` + WOPI)
- [x] `collabora` (`collabora/code:latest`) als Service in `compose.yaml` einbinden (inkl. Healthcheck, WOPI-Host-Konfiguration und `COLLABORA_URL` für `boiler`)
- [x] WOPI-Protokolltypen in `mokkabarista-core` (`CheckFileInfo`, Lock-Status/Header, unterstützte Office-MIME-Types und Dateiendungen)
- [x] WOPI-Discovery-Client (`/hosting/discovery`) und kurzlebige, benutzer- und dateigebundene `access_token`-Generierung in `mokkabarista-boiler`
- [x] WOPI-Endpunkte in `mokkabarista-boiler`: `GET /wopi/files/{file_id}` (`CheckFileInfo`), `GET/POST /wopi/files/{file_id}/contents` (`GetFile`/`PutFile` inkl. Lock-Prüfung, ETag-Update und Re-Indexierung/`cupping`-Event) sowie `POST /wopi/files/{file_id}` (`Lock`, `Unlock`, `RefreshLock`, `GetLock`)

### Phase 6 – Desktop-Sync-Client (`mokkabarista-drip`)
- [x] Eigenständiges Rust-CLI-/Daemon-Binary außerhalb von `compose.yaml`
- [x] Synchronisation lokaler Ordner gegen `mokkabarista-boiler` über das OpenCloud-kompatible File-Transfer-Protokoll
- [x] Lokaler Sync-State, Delta-Erkennung und Konfliktbehandlung

### Phase 7 – Verifikation & Betrieb
- [x] Integrations- und Protokoll-Kompatibilitätstests gegen Standard-WebDAV-/OpenCloud-Clients
- [x] Multi-User-, Gruppen- und Berechtigungstests (inkl. Admin-API-Zugriffskontrolle)
- [x] WOPI-Roundtrip-Tests (`CheckFileInfo`, `Lock`, `GetFile`, `PutFile`, `Unlock`) gegen `boiler`
- [x] End-to-End-Smoke-Test-Skript über `docker compose` (`scripts/smoke_compose.sh`)
