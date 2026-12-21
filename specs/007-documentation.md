# Spec 007: Betreiber- und Benutzerdokumentation (GitHub Pages / VitePress)

Status: Umgesetzt (v0.29.0) · Stand: 2026-12-21 · Betroffen: `docs/`, `.github/workflows/`, `README.md`, `crema` (klein)

## 1. Ziel

Mokka Barista erhält eine strukturierte, durchsuchbare **Betreiber- und Benutzerdokumentation** auf Englisch, die **ohne eigenen Hostingaufwand** automatisch über **GitHub Pages** veröffentlicht wird. Die Inhalte liegen als reines Markdown im Repository unter `docs/`, werden per GitHub Action mit **VitePress** gebaut und folgen optisch dem Harbor-Mint-Design der Anwendung.

## 2. Ist-Zustand

- `README.md` ist englischsprachig und enthält eine Feature-Übersicht, Screenshots (`docs/screenshots/*.jpg`) sowie Installations- und Konfigurationshinweise.
- Technische Projektdateien (`ARCHITECTURE.md`, `PLAN.md`, `CHANGELOG.md`, `specs/`) richten sich an Entwickler und sind auf Deutsch.
- Es gibt bisher keine getrennte Benutzerdokumentation (Endanwender-Anleitung), kein ausführliches Self-Hosting-/Reverse-Proxy-Handbuch für Betreiber und keinen GitHub-Pages-Workflow.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Die Dokumentation wird aus Markdown-Quellen unter `docs/` mit **VitePress** gebaut und automatisch über eine GitHub Action (`.github/workflows/docs.yml`) auf **GitHub Pages** veröffentlicht. |
| F2 | Die gesamte Dokumentation ist auf **Englisch** verfasst und klar in **User Guide** (Benutzer) und **Operator Guide** (Betreiber/Admins) gegliedert. |
| F3 | **User Guide** deckt alle aktuell umgesetzten Endanwender-Funktionen ab: Anmeldung & Profil, Dateien & Spaces, Uploads/Downloads, Vorschau & Editoren (Markdown + Collabora Online), Teilen, Volltextsuche, Papierkorb, Tastenkürzel sowie Client-Anbindung (WebDAV & `drip`). |
| F4 | **Operator Guide** deckt den produktiven Self-Hosting-Betrieb vollständig ab: Architektur-Überblick, Anforderungen & Installation (`scripts/install.sh` + manuell), vollständige Referenz aller `.env`-Variablen, **Reverse Proxy & HTTPS** (praxisfertige Beispiele für **Caddy** und **Nginx** inkl. Collabora-WebSockets & großer TUS-Uploads), Admin-Bereich, Backup/Restore/Updates, Sicherheit/Härtung und Troubleshooting. |
| F5 | Die Dokumentation beschreibt **ausschließlich tatsächlich umgesetzte Features** (keine „Coming Soon“-Seiten). Zukünftige Features (z. B. aus Specs 002–006) ergänzen die Doku jeweils im Zuge ihrer Umsetzung. |
| F6 | Eingebaute lokale Volltextsuche (VitePress `search.provider: 'local'`), responsives Layout und Light-/Dark-Mode im **Harbor-Mint-Farbschema** mit Mokka-Barista-Logo. |
| F7 | `README.md` bleibt eine kompakte Projekt-Visitenkarte mit Schnellstart und verlinkt prominent auf User Guide und Operator Guide auf GitHub Pages. |
| F8 | `crema` bietet einen optionalen, per Umgebungsvariable `DOCS_URL` konfigurierbaren **Dokumentations-Link** (Standard: GitHub-Pages-URL; bei leerem Wert ausgeblendet) unter `/settings` und im Profil-Menü. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **Kein Eingriff in den Rust-Build:** Node-/VitePress-Dateien (`docs/package.json`, `docs/package-lock.json`, `docs/.vitepress/`) bleiben strikt auf `docs/` begrenzt und beeinflussen weder `Cargo.toml` noch das Docker-Build (`Dockerfile` / `.dockerignore`). |
| N2 | **Fehlerfreie Links:** Der VitePress-Build prüft interne Links standardmäßig (`ignoreDeadLinks: false`) und schlägt in CI fehl, wenn ein interner Link bricht. |
| N3 | **Wiederverwendung von Assets:** Bestehende Screenshots unter `docs/screenshots/` und Marken-SVGs werden direkt eingebunden, ohne Bilddateien doppelt im Repo abzulegen. |
| N4 | **Minimaler Wartungsaufwand:** GitHub-Pages-Deployment läuft vollautomatisch bei Änderungen unter `docs/` auf `master` (und manuell per `workflow_dispatch`), ohne externe Dienste oder Secrets. |

## 4. Nicht-Ziele

- Zweisprachige Dokumentation (nur Englisch; die Web-UI selbst bleibt DE/EN).
- Vorab-Dokumentation oder „Coming Soon“-Seiten für noch nicht umgesetzte Specs (002–006).
- Automatisch generierte OpenAPI-/Rustdoc-Referenz.
- Eigenes Hosting der Doku-Website im `compose.yaml`-Stack.

## 5. Entwurf

### 5.1 Verzeichnisstruktur (`docs/`)

```text
docs/
  package.json
  package-lock.json
  .vitepress/
    config.mts                  # Navigation, Sidebar, lokale Suche, base: '/mokka-barista/'
    theme/
      index.ts                  # DefaultTheme + eigenes CSS
      custom.css                # Harbor-Mint-Tokens (Light & Dark Mode)
  public/
    logo.svg                    # Kopie/Symlink von crates/crema/assets/brand/mokka-mark.svg
    favicon.svg                 # Kopie von crates/crema/assets/brand/mokka-mark-small.svg
  screenshots/                  # bestehende Screenshots (weiterhin auch von README.md genutzt)
  index.md                      # Startseite (Hero, Feature-Karten, Einstieg User/Operator)
  user/
    index.md                    # Überblick & Anmeldung (Profil, Sprache, Light/Dark Mode)
    files-and-spaces.md         # Dateibrowser, Liste/Raster, Spaces, Favoriten, Papierkorb, Shortcuts
    uploads-and-downloads.md    # Drag & Drop, Ordner-Uploads, TUS-Konflikte, Mehrfachauswahl & ZIP
    preview-and-editors.md      # Vorschau, EXIF & Karte, Markdown-Editor, Collabora Online (Office)
    sharing.md                  # Teilen mit Benutzern & Gruppen, Berechtigungen, „Geteilt“-Ansicht
    search.md                   # Volltextsuche (Namen, Inhalte, Filter-Chips, Textausschnitte)
    clients-and-sync.md         # WebDAV (macOS, Windows, Linux, iOS/Android) & drip Desktop-Sync
  operator/
    index.md                    # Architektur-Überblick (Services, Ports, Volumes, Datenfluss)
    installation.md             # Systemanforderungen, install.sh, manuelle Installation
    configuration.md            # Vollständige Referenz aller .env-Variablen nach Service
    reverse-proxy.md            # HTTPS & Reverse Proxy: Caddy & Nginx (inkl. Collabora & TUS)
    administration.md           # Admin-Bereich: Benutzer, Gruppen, Spaces, Suchindex-Status
    backup-and-updates.md       # backup.sh, restore.sh, update.sh, smoke_compose.sh
    security.md                 # AUTH_USER/AUTH_PASS-Fallback, Secrets, Permissions, Limits
    troubleshooting.md          # Collabora/WOPI, RAM beim Build, Healthchecks, OCR/PDF-Extraktion
```

- **Docker-Build sauber halten:** `.dockerignore` (falls vorhanden, sonst ergänzen) schließt `docs/node_modules` und `docs/.vitepress/dist` bzw. `docs/.vitepress/cache` aus, damit das Docker-Build-Context schlank bleibt.

### 5.2 VitePress-Konfiguration & Harbor-Mint-Theme

- `base: '/mokka-barista/'` (für `https://thaberkern.github.io/mokka-barista/`; per Env `DOCS_BASE` überschreibbar, falls das Repo geforkt oder eine Custom Domain genutzt wird).
- `search: { provider: 'local' }` für schnelle Volltextsuche komplett im Browser.
- `editLink`: zeigt auf `https://github.com/thaberkern/mokka-barista/edit/master/docs/:path`.
- `custom.css` mappt VitePress-Brand-Variablen auf die Harbor-Mint-Palette:
  - Light: `--vp-c-brand-1: #0A7A58`, `--vp-c-brand-2: #2CCB98`, `--vp-c-brand-3: #3EE6B0`, `--vp-c-bg: #F5F7FA`, `--vp-c-bg-soft: #FFFFFF`, `--vp-c-text-1: #0F1B2D`.
  - Dark: `--vp-c-brand-1: #5EF0C2`, `--vp-c-brand-2: #3EE6B0`, `--vp-c-bg: #0A1322`, `--vp-c-bg-soft: #0F1B2E`, `--vp-c-text-1: #E7EDF5`.

### 5.3 GitHub-Pages-Workflow (`.github/workflows/docs.yml`)

```yaml
name: Deploy Documentation

on:
  push:
    branches: [master]
    paths:
      - "docs/**"
      - ".github/workflows/docs.yml"
  pull_request:
    paths:
      - "docs/**"
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: pages
  cancel-in-progress: false
```

- **Build-Job:** `actions/checkout@v4` → `actions/setup-node@v4` (Node 22, Cache auf `docs/package-lock.json`) → `npm ci` + `npm run build` in `docs/` → `actions/upload-pages-artifact@v3` (`path: docs/.vitepress/dist`).
- **Deploy-Job** (nur bei `push` auf `master` oder `workflow_dispatch`, nicht bei PRs): `actions/deploy-pages@v4`.
- **Einmalige GitHub-Einstellung:** In den Repository-Einstellungen unter *Settings → Pages → Source* „GitHub Actions“ auswählen.

### 5.4 Reverse-Proxy-Kapitel (`docs/operator/reverse-proxy.md`)

Enthält direkt kopierbare, getestete Konfigurationsblöcke für **Caddy** und **Nginx** mit Fokus auf die realen Stolpersteine von Mokka Barista:
- Drei Hostnamen bzw. Routen: Web-UI (`crema:3001`), API/WebDAV (`boiler:8080`, inkl. großer Upload-Limits für TUS/WebDAV, `client_max_body_size 0` bzw. deaktiviertes Request-Buffering) und Collabora (`collabora:9980`, WebSocket-Upgrade auf `/cool/(.*)/ws` und `/cool/adminws`).
- Exakte Zuordnung der benötigten `.env`-Werte: `PUBLIC_BOILER_URL`, `COLLABORA_SERVER_NAME`, `COLLABORA_SSL_TERMINATION=true`, `COLLABORA_FRAME_ANCESTORS`.

### 5.5 Verlinkung aus `README.md` und `crema`

- **`README.md`:** Behält Header, Screenshot, kompakte Feature-Liste und Quick-Start; ergänzt oben prominente Links zu *Documentation* (GitHub Pages), *User Guide* und *Operator Guide* und verweist für tiefe Details (Reverse Proxy, alle Env-Variablen, Clients) auf die Doku.
- **`crema` (`crates/crema/src/config.rs`, `ui.rs`, `i18n.rs`):**
  - Neues Feld `docs_url: Option<String>` in `crema::config::Config` (aus Env `DOCS_URL`, Standard `Some("https://thaberkern.github.io/mokka-barista/")`; leerer Wert deaktiviert den Link).
  - *Hinweis aus `CLAUDE.md`:* Test-`Config`-Literale in `crates/crema/tests/web_ui.rs` mit `docs_url: None` (bzw. Testwert) aktualisieren.
  - Wenn `docs_url` gesetzt ist (und mit `http://` oder `https://` beginnt), zeigt `crema` einen externen Link (`target="_blank" rel="noopener noreferrer"`) „Documentation“ / „Dokumentation“ im Profil-Menü und auf `/settings`.

## 6. Qualität & Tests

- **CI-Prüfung (PR & Push):** `npm run build` in `docs/` validiert Markdown-Syntax, VitePress-Konfiguration und alle internen Links (`ignoreDeadLinks: false`).
- **Stichprobe gegen Codebase:** Alle in `docs/operator/configuration.md` dokumentierten Umgebungsvariablen und Standardwerte werden gegen `compose.yaml` und `crates/*/src/config.rs` abgeglichen.
- **`crema`-Test (`crates/crema/tests/web_ui.rs`):** Prüft, dass bei gesetzter `docs_url` der Dokumentations-Link im Profil-Menü und unter `/settings` mit `rel="noopener noreferrer"` gerendert wird und bei `docs_url: None` nicht erscheint.

## 7. Umsetzung in Schritten

1. **VitePress-Grundgerüst & Workflow:** `docs/package.json`, `.vitepress/config.mts`, Harbor-Mint-Theme (`custom.css`), `.github/workflows/docs.yml`, `.dockerignore`-Ergänzung und Startseite `docs/index.md`.
2. **Operator Guide:** Alle 8 Betreiber-Seiten unter `docs/operator/` (inkl. Caddy- & Nginx-Beispiele und vollständiger Env-Referenz).
3. **User Guide:** Alle 7 Benutzer-Seiten unter `docs/user/` (inkl. Screenshots aus `docs/screenshots/`).
4. **`README.md` & `crema`-Link:** `README.md` straffen und verlinken, `DOCS_URL` in `crema` inkl. i18n (DE/EN) und Test ergänzen.

## 8. Getroffene Entscheidungen

1. **Veröffentlichung:** GitHub Pages über GitHub Action (`.github/workflows/docs.yml`), ohne eigenen Hostingaufwand.
2. **Generator:** **VitePress** (schnell, lokale Volltextsuche, Harbor-Mint-Theme in Light & Dark Mode).
3. **Sprache:** **Nur Englisch** (passend zur `README.md` und GitHub-Zielgruppe).
4. **Inhaltsstand:** Dokumentiert ausschließlich tatsächlich umgesetzte Features; kommende Specs (002–006) ergänzen die Doku jeweils bei ihrer Umsetzung.
5. **Operator Guide:** Vollständiges Self-Hosting-Handbuch inkl. Caddy- und Nginx-Reverse-Proxy-Beispielen (Collabora-WebSockets & große TUS-Uploads).
6. **README & `crema`:** `README.md` bleibt kompakt mit Links in die Doku; `crema` erhält einen optionalen, über `DOCS_URL` konfigurierbaren Dokumentations-Link.
