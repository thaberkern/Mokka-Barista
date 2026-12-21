# Architektur & Architekturentscheidungen – Mokka Barista

## Systemüberblick

Mokka Barista ist als entkoppelter Multi-Service-Dateiserver in einem gemeinsamen Cargo-Workspace aufgebaut:

| Komponente | Paketname | Rolle | Betrieb |
|---|---|---|---|
| Core | `mokkabarista-core` | Gemeinsame Domain-Modelle & Protokoll-Typen | Library-Crate |
| Hauptserver | `mokkabarista-boiler` | API, Storage, OpenCloud-kompatibler File-Transfer | Docker Compose (`boiler`) |
| Web-UI | `mokkabarista-crema` | Weboberfläche getrennt vom Backend | Docker Compose (`crema`) |
| Thumbnailer | `mokkabarista-ristretto` | Thumbnail-Fassade, Signierung & Caching | Docker Compose (`ristretto`) |
| Bildverarbeitung | `imagor` (`shumc/imagor`) | Open-Source-Thumbnail-/Bild-Engine | Docker Compose (`imagor`, intern) |
| Volltextsuche | `mokkabarista-cupping` | Indexierung & Such-API | Docker Compose (`cupping`) |
| Desktop-Client | `mokkabarista-drip` | Lokaler Sync-Client | Natives Client-Binary |

---

## Architecture Decision Records (ADRs)

### ADR-001: Entkoppelte Services im Cargo-Workspace (`mokkabarista-*`)
- **Kontext**: Backend, Web-UI, Thumbnailer, Volltextsuche und Desktop-Client sollen klar getrennt bleiben, aber gemeinsame Protokoll-Typen nutzen können.
- **Entscheidung**: Alle Rust-Komponenten liegen in einem Cargo-Workspace unter `crates/*` mit einheitlichem Präfix `mokkabarista-`. `mokkabarista-core` ist der einzige geteilte Contract zwischen den Services.
- **Konsequenz**: Services bleiben unabhängig deploybar und skalierbar, ohne doppelte Protokolldefinitionen.

### ADR-002: OpenCloud-kompatibles File-Transfer-Protokoll
- **Kontext**: Bestehende OpenCloud-/WebDAV-Clients sowie `mokkabarista-drip` sollen ohne proprietäre Sonderprotokolle arbeiten können.
- **Entscheidung**: `mokkabarista-boiler` implementiert WebDAV (inkl. Chunking) und TUS für resumable Uploads als primäres File-Transfer-Protokoll; `mokkabarista-core` kapselt die zugehörigen Typen.
- **Konsequenz**: Höhere Kompatibilität mit Standard-Clients; Protokolländerungen müssen gegen OpenCloud-Semantik geprüft werden.

### ADR-003: `imagor` hinter `mokkabarista-ristretto` für Thumbnailing
- **Kontext**: Effizientes, sicheres Thumbnailing erfordert eine ausgereifte Bildverarbeitungs-Engine.
- **Entscheidung**: Die Open-Source-Lösung `imagor` (`shumc/imagor`) läuft als eigener interner Container im Compose-Netz. `mokkabarista-ristretto` dient als Rust-Fassade für Auth-Prüfung, HMAC-URL-Signierung (`IMAGOR_SECRET`), Caching und Fallback-Handling.
- **Konsequenz**: `imagor` wird nicht direkt nach außen exponiert; `ristretto` entkoppelt den restlichen Stack von der konkreten Thumbnail-Engine.

### ADR-004: Unabhängige Versionierung pro Komponente (abgelöst durch ADR-006)
- **Kontext**: Server-Services, Shared Core und der Desktop-Client `mokkabarista-drip` entwickeln sich in unterschiedlichem Tempo.
- **Entscheidung**: `Cargo.toml` am Workspace-Root definiert keine globale Version mehr; jede `crates/*/Cargo.toml` führt ihre eigene SemVer-Version. Änderungen werden je Komponente in `CHANGELOG.md` dokumentiert.
- **Konsequenz**: Releases und Kompatibilitätsangaben bleiben pro Komponente nachvollziehbar.

### ADR-005: Docker Compose für den Server-Stack, natives Binary für `drip`
- **Kontext**: Die Server-Anwendung soll reproduzierbar mit `docker compose` ausgeliefert und betrieben werden.
- **Entscheidung**: `boiler`, `crema`, `ristretto`, `imagor` und `cupping` bilden den `compose.yaml`-Stack (Rust-Services über das parametrisierte `Dockerfile` mit `ARG CRATE`). `mokkabarista-drip` läuft nativ auf dem Desktop.
- **Konsequenz**: Einheitlicher Server-Betrieb ohne `drip` im Server-Stack zu vermischen.

### ADR-006: Gemeinsame Versionsnummer für alle Komponenten
- **Kontext**: Fast jede Änderung betrifft mehrere Crates gleichzeitig (z. B. `core`-Modell, `boiler`-Endpunkt, `crema`-Oberfläche). Getrennte Versionen führten zu vielen parallelen CHANGELOG-Einträgen und Tags pro Commit, ohne dass Komponenten einzeln ausgeliefert werden; der Stack wird immer gemeinsam gebaut.
- **Entscheidung**: Die Version steht einmal in `[workspace.package]` der Root-`Cargo.toml`; alle Crates übernehmen sie mit `version.workspace = true`. `CHANGELOG.md` führt einen Eintrag je Release (`## [<version>] - <datum>`), betroffene Komponenten stehen fett vor dem Punkt. Git-Tags heißen `v<version>`. Gestartet wurde mit 0.20.0, der bis dahin höchsten Komponentenversion.
- **Konsequenz**: Eine Version beschreibt einen kompletten Stand von Server und `drip`. Auch unveränderte Komponenten erhalten bei jedem Release die neue Nummer. Die alten Tags `mokkabarista-<crate>-v<version>` bleiben als Historie bestehen.
