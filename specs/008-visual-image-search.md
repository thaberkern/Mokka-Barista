# Spec 008: Optionale lokale Bildinhaltssuche (KI-Embeddings auf CPU)

Status: Abgestimmt · Stand: 2026-12-21 · Baut auf: Spec 001 (`specs/001-inhaltsindexierung.md`) · Betroffen: `cupping`, `crema`, `compose.yaml`, `scripts/install.sh`, neuer optionaler Service `vision`

## 1. Ziel

Benutzer sollen Fotos anhand ihres **visuellen Inhalts** finden können — zum Beispiel mit Suchbegriffen wie „Hund im Wald“, „Sonnenuntergang am Meer“ oder „Fahrrad“ — sowie zu einem geöffneten Foto **optisch ähnliche Fotos** anzeigen lassen können.

Das KI-Modell läuft **vollständig lokal auf der Server-CPU**, ist bewusst auf **leistungsschwache Hardware** ausgelegt (kompaktes, INT8-quantisiertes multilinguales CLIP-/SigLIP-Modell über ONNX Runtime) und ist **rein optional**: Der zugehörige Docker-Container wird über ein Docker-Compose-Profil (`profiles: ["ai"]`) nur dann geladen und gestartet, wenn der Betreiber ihn ausdrücklich per Konfiguration aktiviert.

## 2. Ist-Zustand

- `cupping` verfügt über eine persistente SQLite-Warteschlange (`INDEX_DIR/jobs.sqlite`, Spec 001) mit Hintergrund-Worker, ETag-Cache, Tantivy-Volltextindex (`name`, `path`, `body`, `ocr`, `photo`) sowie `GET /search` und `GET /status`.
- `ristretto` (mit `imagor`) kann jedes Bild effizient auf eine kleine Zielgröße herunterskalieren.
- `crema` filtert Suchtreffer vor der Anzeige über `POST /api/access/filter` bei `boiler`, sodass niemals unberechtigte Dateien sichtbar werden.
- In Spec 001 (Abschnitt 4) wurde die inhaltliche Bildsuche per KI-Modell bewusst als eigener, späterer Schritt ausgeklammert.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | **Rein optionaler Betrieb:** Der KI-Container (`vision`) nutzt in `compose.yaml` `profiles: ["ai"]`. Ohne Aktivierung (`COMPOSE_PROFILES=ai` + `EXTRACT_VISUAL=true`) wird der Container weder gepullt noch gestartet, und Mokka Barista verhält sich 100 % wie bisher. |
| F2 | **Multilinguale Inhaltssuche:** Ein lokal laufendes, CPU-taugliches CLIP-/SigLIP-Embedding-Modell (ONNX) erzeugt pro Bild einen kompakten Vektor; Suchanfragen auf **Deutsch und Englisch** (z. B. „Hund im Wald“, „dog in forest“) finden passende Fotos per Ähnlichkeitssuche. |
| F3 | **Konfigurierbare Modellgröße:** Standardmäßig läuft ein kompaktes, **INT8-quantisiertes** multilinguales Modell (~400–700 MB RAM) für schwache CPU-Hardware; per `VISION_MODEL` lässt sich optional auf eine größere/genauere Variante umschalten. |
| F4 | **Hybrid-Suche in `cupping` & `crema`:** Bei aktiver visueller Suche kombiniert `GET /search` Text-/OCR-/EXIF-Treffer mit visuellen Treffern (`matched_in` enthält `"visual"`). Treffer zeigen das Etikett **„Bildinhalt“** (DE) / **„Image content“** (EN). |
| F5 | **Filter-Chip „Bildinhalt“:** Die Suchseite in `crema` zeigt den Filter-Chip **„Bildinhalt“** (`scope=visual`) ausschließlich dann an, wenn `cupping` in `GET /status` `extractors.visual == true` meldet. |
| F6 | **„Ähnliche Fotos“:** In der Bildvorschau (Lightbox) von `crema` erscheint bei aktiver visueller Suche ein Button **„Ähnliche Fotos“**, der optisch ähnliche Fotos über `GET /similar/{node_id}` anzeigt (ebenfalls gefiltert über `POST /api/access/filter`). |
| F7 | **ETag- & Modell-Cache:** Ändert sich weder die `etag` eines Fotos noch die aktive `model_id`, wird bei einem Neustart von `boiler` oder `cupping` **kein** neues Embedding berechnet. |
| F8 | **Sichtbarkeit im Admin-Bereich:** Der bestehende „Suchindex“-Kasten im Admin-Bereich zeigt an, ob die visuelle Suche aktiv ist, welches Modell läuft und wie viele Fotos bereits eingebettet sind. |
| F9 | **Interaktive Auswahl im Installer (`scripts/install.sh`):** Bei interaktiver Installation fragt `scripts/install.sh` direkt, ob die lokale Bildinhaltssuche aktiviert werden soll, erkennt nach Möglichkeit CPU-Kerne und RAM des Servers und schlägt die verfügbaren Modelle samt konkreten Server-Minimalanforderungen vor. Im nicht-interaktiven Betrieb bleibt die Funktion standardmäßig deaktiviert. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **Leistungsschwache Hardware:** Kein GPU-Zwang; stabile Ausführung auf 1–2 CPU-Kernen mit festen Compose-Ressourcenlimits (`cpus: "1.0"`, `memory: 1.5g`), 1 Worker und vorheriger Skalierung auf max. **384 px** über `ristretto`. |
| N2 | **Keine eigene Vektor-Datenbank:** Embeddings liegen kompakt in der bestehenden SQLite-Datei (`INDEX_DIR/jobs.sqlite`) und werden für die Suche als normalisierte Vektoren im RAM von `cupping` gehalten (< 5 ms Suche bei 50 000 Fotos). |
| N3 | **Fehlertoleranz:** Ist `vision` nicht gestartet, kurzzeitig nicht erreichbar oder deaktiviert, bleibt die übrige Volltextsuche (Text, PDF, Office, OCR, EXIF) voll funktionsfähig; fehlgeschlagene Embedding-Jobs nutzen das bestehende Backoff-Verfahren. |
| N4 | **Zugriffskontrolle:** Weder die visuelle Suche noch „Ähnliche Fotos“ dürfen Dateien preisgeben, für die der Benutzer in `boiler` kein Leserecht besitzt (`POST /api/access/filter`). |
| N5 | **Datenschutz:** Nach dem einmaligen Download der Modellgewichte in das persistente Volume `vision_models` verlässt kein Bild und keine Suchanfrage den Server. |
| N6 | **Kein externer Port:** Der `vision`-Container ist nur im internen Docker-Compose-Netzwerk erreichbar (`expose: ["8083"]`, kein `ports:`). |

## 4. Nicht-Ziele

- Gesichtserkennung, Personen-Clustering oder biometrische Identifikation.
- Video-Frame-Extraktion und inhaltliche Videosuche.
- Generierte Volltext-Bildbeschreibungen (Captioning via VLM) — der Fokus liegt bewusst auf schnellen, speicherarmen Embeddings.
- Externe Cloud-KI-APIs (OpenAI, Google Vision etc.).
- Separates Nacht-Zeitfenster für die Indexierung (1 Worker + feste CPU-/RAM-Limits reichen aus).

## 5. Entwurf

### 5.1 Überblick & Datenfluss

```text
Indexierung (Hintergrund, nur wenn EXTRACT_VISUAL=true & VISION_URL gesetzt):
  cupping Worker
    1. Cache-Treffer in image_embeddings (node_id + etag + model_id)? → fertig
    2. Kleines Bild (max. 384×384 JPEG) von ristretto holen (oder Fallback boiler)
    3. POST http://vision:8083/embed/image  →  L2-normalisierter Vektor (Vec<f32>)
    4. In SQLite (image_embeddings) + In-Memory-Vektorindex speichern

Suche:
  crema ──GET /search?q=Hund+im+Wald&scope=all|visual──▶ cupping
                                                           ├─ Tantivy (Text/Name/OCR/EXIF)
                                                           └─ POST http://vision:8083/embed/text
                                                              → Dot-Product über In-Memory-Vektoren
                                                              → Treffer über VISION_MIN_SCORE
                                                           → Hybrid-Merge → crema → POST /api/access/filter
```

### 5.2 Optionaler `vision`-Container (`services/vision/` + `compose.yaml`)

Ein sehr kleines, eigenständiges Container-Image (Python slim + `onnxruntime` CPU + `pillow` + `tokenizers` + `fastapi`/`uvicorn`), das ohne GPU läuft und beim ersten Start die gewählten ONNX-Modellgewichte einmalig in `/var/lib/mokkabarista/vision` (persistentes Volume `vision_models`) herunterlädt:

**Interne HTTP-Schnittstelle (`:8083`):**
- `GET /healthz` → `{ "status": "ok", "model": "siglip-multilingual-int8", "dim": 768, "ready": true }`
- `POST /embed/image` (Raw-JPEG/PNG/WebP Body, max. 2 MB) → `{ "model": "…", "dim": 768, "vector": [f32, …] }` (L2-normalisiert)
- `POST /embed/text` (`{ "text": "Hund im Wald" }`) → `{ "model": "…", "dim": 768, "vector": [f32, …] }` (L2-normalisiert)

**Modell-Presets (`VISION_MODEL`):**
- `small` (Standard): kompaktes, INT8-quantisiertes multilinguales CLIP-/SigLIP-ONNX-Modell (Deutsch & Englisch, ~400–700 MB RAM, ca. 0,3–1 s/Bild auf einer typischen CPU).
- `base`: höherauflösende/größere multilinguale Variante (bessere Detailerkennung, ~1,2–1,8 GB RAM) für stärkere Server.

**Einbindung in `compose.yaml`:**

```yaml
  vision:
    profiles: ["ai"]
    build:
      context: ./services/vision
    environment:
      BIND_ADDR: 0.0.0.0:8083
      MODEL_DIR: /var/lib/mokkabarista/vision
      VISION_MODEL: ${VISION_MODEL:-small}
      OMP_NUM_THREADS: ${VISION_THREADS:-1}
    volumes:
      - vision_models:/var/lib/mokkabarista/vision
    expose:
      - "8083"
    deploy:
      resources:
        limits:
          cpus: "1.0"
          memory: 1536m
    healthcheck:
      test: ["CMD", "curl", "-fsS", "http://127.0.0.1:8083/healthz"]
      interval: 15s
      timeout: 5s
      retries: 5
      start_period: 60s
```

In `cupping` werden die optionalen Variablen ergänzt:
- `EXTRACT_VISUAL: ${EXTRACT_VISUAL:-false}`
- `VISION_URL: ${VISION_URL:-http://vision:8083}`
- `VISION_MIN_SCORE: ${VISION_MIN_SCORE:-0.22}`

**Aktivierung durch den Betreiber in `.env` (2 Zeilen):**

```env
COMPOSE_PROFILES=ai
EXTRACT_VISUAL=true
```

Danach genügt `docker compose up -d`. Wer die Funktion nicht möchte, lässt beide Zeilen weg — der Container wird weder gebaut noch gestartet.

### 5.3 Erweiterung in `cupping`

#### SQLite-Tabelle (`INDEX_DIR/jobs.sqlite`)

```sql
CREATE TABLE IF NOT EXISTS image_embeddings (
  node_id      TEXT PRIMARY KEY,
  etag         TEXT NOT NULL,
  model_id     TEXT NOT NULL,
  dim          INTEGER NOT NULL,
  vec_f16      BLOB NOT NULL,        -- L2-normalisierter Vektor, je Dimension als IEEE-754 f16 (2 Bytes)
  extracted_at INTEGER NOT NULL
);
```

- Durch Speicherung als `f16` benötigt ein 768-dimensionaler Vektor nur **1,5 KB** pro Foto (10 000 Fotos = ~15 MB auf Platte und im RAM).
- Beim Start lädt `cupping` alle Einträge passend zur aktiven `model_id` in einen schlanken In-Memory-Speicher (`RwLock<VectorStore>`).
- Bei `FileDeleted` wird die Zeile in `image_embeddings` und im `VectorStore` mitgelöscht. Bei `NodeMoved` bleibt das Embedding unverändert erhalten.
- Wechselt der Betreiber `VISION_MODEL` (neue `model_id`), erkennt der Worker beim nächsten `FileUpserted` (oder Admin-Reindex) die Abweichung und berechnet die Embeddings inkrementell neu.

#### Bild-Skalierung vor der Einbettung

- Statt das 12-MP-Originalfoto an `vision` zu senden, holt `cupping` über `ristretto` eine auf max. **384 px** verkleinerte JPEG-Kopie (Fallback auf Originaldatei von `boiler`, falls `ristretto` ein Format nicht liefert).
- Bilder kleiner als 64 px an der kürzeren Seite (z. B. Favicons/Icons) werden übersprungen.

#### Such-API & Hybrid-Ranking

- `GET /search?q=&limit=&scope=all|name|content|ocr|visual`:
  - `scope=visual`: fragt nur `POST /embed/text` bei `vision` ab und liefert die besten Treffer über `VISION_MIN_SCORE` sortiert nach Kosinus-Ähnlichkeit, angereichert mit Metadaten (`path`, `name`, `content_type`, `size`) aus Tantivy.
  - `scope=all` (wenn `visual` aktiv): führt Tantivy-Suche und visuelle Suche parallel aus und führt die Ergebnisse per normalisiertem Score / Reciprocal Rank Fusion (RRF) zusammen, sodass exakte Dateinamen-/Texttreffer weiterhin ganz oben bleiben und passende Fotos ergänzt werden.
  - Ist `vision` gerade nicht erreichbar, fällt `scope=all` still auf die reine Tantivy-Suche zurück.
- `GET /similar/{node_id}?limit=24`:
  - Nimmt den gespeicherten Vektor von `node_id` aus dem `VectorStore`, sucht die ähnlichsten anderen Fotos (ohne `node_id` selbst) über `VISION_SIMILAR_MIN_SCORE` (Standard `0.70`) und liefert das bestehende `SearchHit`-Format zurück.
- `GET /status`:
  - Erweitert `extractors` um `"visual": true|false`, sowie `"visual_indexed": <anzahl>` und `"visual_model": "<model_id>"`.

### 5.4 Web-UI (`mokkabarista-crema`)

- **Suchseite:**
  - Zeigt den Filter-Chip **„Bildinhalt“** (`scope=visual`) nur an, wenn `cupping` `visual: true` meldet (gecacht für z. B. 60 s in `crema`, damit kein unnötiger Zusatz-Call pro Seite entsteht).
  - Treffer mit `matched_in` enthält `"visual"` erhalten das kleine Etikett **„Bildinhalt“** (DE) / **„Image content“** (EN) sowie ihr Vorschaubild über den bestehenden Thumbnail-Proxy.
- **Lightbox / Bildvorschau:**
  - Bei aktiver visueller Suche erscheint in der Vorschau-Leiste ein Button **„Ähnliche Fotos“**. Klick öffnet eine kompakte Ergebnisansicht (bzw. leitet auf `/search?similar={node_id}`), die `crema` über `cupping` `GET /similar/{node_id}` abruft und zwingend über `boiler` `POST /api/access/filter` filtert.
- **Admin-Bereich:**
  - Der bestehende Suchindex-Kasten ergänzt eine Zeile „Bildinhalt-KI“ (Status Aktiv/Aus, Modellname, Anzahl eingebetteter Fotos).
- Alle neuen Texte in `i18n.rs` (DE/EN) mit Harbor-Mint-Design-Tokens.

### 5.5 Integration in den Installer (`scripts/install.sh`)

Bei einer interaktiven Erstinstallation (`[[ -t 0 ]]` und noch keine `EXTRACT_VISUAL`-Einstellung in `.env`) fragt `scripts/install.sh` direkt nach dem Anlegen der `.env`, ob die optionale lokale Bildinhaltssuche aktiviert werden soll:

1. **Automatische Hardware-Erkennung:** Der Installer liest verfügbare CPU-Kerne (`nproc` / `sysctl -n hw.ncpu`) und Gesamtspeicher (`/proc/meminfo` / `sysctl -n hw.memsize`) aus und zeigt die erkannten Server-Ressourcen an.
2. **Aktivierungsfrage:** `Lokale Bildinhaltssuche (KI-Fotosuche auf CPU) aktivieren? [j/N]:` (Standard: **Nein**, sodass Minimal-Server unberührt bleiben).
3. **Modell-Auswahl mit Minimalanforderungen** (nur wenn mit `j` bestätigt):

| Auswahl | `VISION_MODEL` | Modell / Eigenschaften | Min. Server-RAM (gesamt) | RAM-Bedarf `vision` | Min. CPU | Speicherplatz (Modell) | Geschwindigkeit (CPU) |
|---|---|---|---|---|---|---|---|
| **1) Kompakt** *(Empfohlen)* | `small` | Multilinguales CLIP/SigLIP, **INT8-quantisiert** (DE & EN) | **4 GB** (für gesamten Stack) | ~500–700 MB | 2 Kerne (x86_64 / ARM64) | ~500 MB | ca. 0,3–1,0 s / Foto |
| **2) Groß / Präzise** | `base` | Größeres multilinguales SigLIP/CLIP-Modell, höhere Detailerkennung (DE & EN) | **6–8 GB** (für gesamten Stack) | ~1,2–1,8 GB | 4 Kerne (x86_64 / ARM64) | ~1,5 GB | ca. 1,0–2,5 s / Foto |

- **Automatische Empfehlung & Warnung:**
  - Erkennt der Installer **< 4 GB RAM**, weist er explizit darauf hin, dass der Server unter den Minimalanforderungen für die Bildinhaltssuche liegt, und empfiehlt, die Funktion deaktiviert zu lassen.
  - Bei **4–6 GB RAM** hebt der Installer Option `1) small` als empfohlen hervor; wählt der Betreiber dennoch `2) base`, erscheint eine kurze Warnung vor möglichem RAM-Engpass.
  - Ab **8 GB RAM** und ≥ 4 Kernen weist der Installer darauf hin, dass beide Presets problemlos laufen.
- **Konfiguration in `.env`:** Bei Aktivierung schreibt `scripts/install.sh` die drei Zeilen automatisch in `.env`:
  ```env
  COMPOSE_PROFILES=ai
  EXTRACT_VISUAL=true
  VISION_MODEL=small   # bzw. base
  ```
  Anschließend baut `scripts/install.sh` im Build-Schritt auch den `vision`-Container mit (`docker compose build vision`) und startet ihn per `docker compose up -d`.
- **Nicht-interaktiver Betrieb:** Ist `stdin` kein Terminal (z. B. CI / automatisiertes Deployment), überspringt der Installer die Abfrage und lässt die Bildinhaltssuche deaktiviert (es sei denn, `COMPOSE_PROFILES=ai` / `EXTRACT_VISUAL=true` wurden bereits vorab in `.env` gesetzt).

## 6. Sicherheit und Datenschutz

- **100 % lokal im Betrieb:** Nach dem einmaligen Download der ONNX-Modellgewichte in `vision_models` erfolgen keinerlei ausgehende Netzwerkanfragen; kein Foto und keine Suchanfrage verlässt den Server.
- **Kein Daten-Leak über Ähnlichkeitssuche:** `crema` filtert sowohl `GET /search` als auch `GET /similar/{node_id}` immer über `POST /api/access/filter` gegen `boiler`. Ein Benutzer sieht niemals ähnliche Fotos aus Ordnern oder Spaces anderer Benutzer.
- **Netzwerk-Isolation:** `vision` exponiert keinen Port nach außen und ist nur über das interne Compose-Netz erreichbar.
- **Ressourcen-Schutz:** 2-MB-Payload-Limit auf `/embed/image`, feste CPU-/RAM-Limits in `compose.yaml` und Timeout (Standard 30 s) in `cupping`, damit ein hängender Inferenz-Aufruf den Worker nicht dauerhaft blockiert.

## 7. Tests

**`cupping` (Unit & Integration mit Mock-`vision`-Router):**
- `VectorStore`: L2-Normalisierung, `f16`-Roundtrip, Kosinus-Ähnlichkeit, Schwellenwert `VISION_MIN_SCORE`, `NodeMoved` erhält Embedding, `FileDeleted` entfernt Embedding.
- Cache-Treffer: Zweites `FileUpserted` mit gleicher `etag` & `model_id` ruft Mock-`vision` **nicht** erneut auf (Aufrufzähler = 1); geänderte `model_id` löst Neuberechnung aus.
- Hybrid-Suche (`scope=all`), reine visuelle Suche (`scope=visual`) und Fallback auf reine Tantivy-Suche, wenn `vision` `503`/nicht erreichbar ist.
- `GET /similar/{node_id}` schließt das Ausgangsfoto selbst aus und sortiert absteigend nach Ähnlichkeit.

**`crema` (`crates/crema/tests/web_ui.rs`):**
- Filter-Chip „Bildinhalt“ und Button „Ähnliche Fotos“ erscheinen nur bei `extractors.visual == true` und bleiben bei `false` verborgen.
- `/search?similar={node_id}` ruft `POST /api/access/filter` auf und entfernt unberechtigte Treffer vor dem Rendern.

**Compose & Smoke:**
- `docker compose config --quiet` validiert sowohl ohne Profil als auch mit `COMPOSE_PROFILES=ai`.
- Mit `COMPOSE_PROFILES=ai`: `vision` startet gesund, `GET /healthz` meldet `ready: true`, ein hochgeladenes Testfoto wird eingebettet und per Suchbegriff gefunden.

## 8. Umsetzung in Schritten

1. **Optionaler `vision`-Container & Compose-Profil:** `services/vision/` (Dockerfile, ONNX-Runtime-Server `/healthz`, `/embed/image`, `/embed/text`, Presets `small`/`base`) + `profiles: ["ai"]` in `compose.yaml`.
2. **`cupping`-Vektorspeicher & Hybrid-Suche:** `image_embeddings`-Tabelle (`f16`), `VectorStore`, 384-px-Abruf über `ristretto`, Worker-Integration, Hybrid-Suche (`scope=visual`/`all`), `GET /similar/{node_id}`, `/status`-Erweiterung und Tests.
3. **`crema`-UI, Installer & Dokumentation:** Filter-Chip „Bildinhalt“, Fundstellen-Etikett, „Ähnliche Fotos“ in der Vorschau, Admin-Statuszeile, i18n (DE/EN), interaktive Aktivierung & Modellauswahl mit Hardware-Check in `scripts/install.sh`, Tests sowie Operator-Doku (Spec 007) zur optionalen Aktivierung.

## 9. Getroffene Entscheidungen

1. **KI-Ansatz:** Leichtgewichtiges **CLIP-/SigLIP-Embedding-Modell** über **ONNX Runtime auf CPU** (schnell, speicherarm, kein VLM-Captioning).
2. **Suchsprachen:** **Deutsch & Englisch** (multilinguales Embedding-Modell).
3. **Modellgröße:** Standardmäßig kompaktes **INT8-quantisiertes** Modell (`small`), optional per `VISION_MODEL` auf eine größere Variante (`base`) umschaltbar.
4. **Optionaler Betrieb:** Docker Compose **`profiles: ["ai"]`** (aktivierbar über `COMPOSE_PROFILES=ai` + `EXTRACT_VISUAL=true` in `.env`); standardmäßig weder geladen noch gestartet.
5. **Ressourcen-Schutz:** 1 Worker, feste CPU-/RAM-Limits, vorherige Skalierung auf **384 px** über `ristretto`, kein separates Nacht-Zeitfenster.
6. **UI-Integration:** **Hybrid-Suche** mit Filter-Chip „Bildinhalt“ (nur sichtbar, wenn KI aktiv) plus **„Ähnliche Fotos“** in der Bildvorschau.
7. **Installer-Integration (`scripts/install.sh`):** Interaktive Abfrage bei der Erstinstallation (Standard: Aus) mit automatischer CPU-/RAM-Erkennung, Modell-Vorschlägen (`small` vs. `base`) samt Server-Minimalanforderungen und automatischem Eintrag in `.env`.
