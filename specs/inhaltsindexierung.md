# Spec: Inhaltsindexierung für Fotos, PDF und Office

Status: Entwurf · Stand: 2026-12-21 · Betroffen: `cupping`, `boiler` (klein), `crema`, `core`, `Dockerfile`, `compose.yaml`

## 1. Ziel

Die Volltextsuche soll nicht nur Textdateien durchsuchen, sondern auch

- **Text in Fotos** (Schilder, abfotografierte Dokumente, Screenshots) per OCR,
- **Foto-Metadaten** (Kamera, Objektiv, Aufnahmedatum, „hat GPS“),
- **Text in PDFs** und
- **Text in Office-Dateien** (OOXML: docx/xlsx/pptx, ODF: odt/ods/odp).

Wer nach „Rechnung Stadtwerke“ sucht, findet damit auch das abfotografierte Schreiben. Wer „Canon 2023“ sucht, findet die Fotos dieser Kamera aus diesem Jahr.

## 2. Ist-Zustand

- `cupping` ist eine echte Volltextsuche auf Basis von Tantivy 0.22 (`crates/cupping/src/index.rs`). Sie indiziert die Felder `name`, `path` und `body`. Ist der Suchbegriff ein einzelnes Wort, findet sie Name und Pfad zusätzlich per Teilwort (Regex).
- In `body` landet nur der Inhalt von Textdateien (`is_text_extractable`: `text/*`, JSON, XML, `.md`, `.csv`, …), höchstens `MAX_INDEX_BYTES` (Standard 2 MB). Bei allen anderen Dateien ist nur der Name auffindbar.
- Indiziert wird synchron im Handler von `POST /events`: Datei holen, `upsert`, `commit`, `reload`, alles für jedes einzelne Ereignis.
- `boiler` sendet beim **Start** für jede Datei erneut `FileUpserted`, damit sich der Index aufbaut.

Dabei aufgefallene Mängel, die diese Spec mitbehebt:

1. **`NodeMoved` lädt die ganze Datei als Text**, unabhängig von Typ und Größe. Ein verschobenes 14-MB-JPEG landet als Zeichensalat in `body`, und `content_type` wird auf `application/octet-stream` gesetzt.
2. **Ein Commit pro Dokument.** Beim Neuaufbau beim Start ist das sehr langsam. Mit OCR (Sekunden pro Bild) würde der Handler außerdem den Ereignis-POST von boiler blockieren.
3. **Kein Zwischenspeicher.** Ohne Cache würde jeder Neustart von boiler alle Fotos erneut durch die OCR schicken.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Bilder (JPEG, PNG, WebP, TIFF, HEIC wenn möglich) werden per OCR in Deutsch und Englisch erkannt; der Text ist durchsuchbar. |
| F2 | EXIF-Felder werden als durchsuchbarer Text indiziert: Kamerahersteller und -modell, Objektiv, Aufnahmejahr, -monat und -datum. |
| F3 | Der Text aus PDFs mit Textebene wird indiziert. Bei PDFs ohne Textebene (Scans) werden die ersten `OCR_PDF_MAX_PAGES` Seiten per OCR erkannt. |
| F4 | Der Text aus docx, xlsx, pptx, odt, ods und odp wird indiziert, ebenso Titel und Autor aus den Dokument-Metadaten. |
| F5 | Ein Treffer zeigt in crema einen **Ausschnitt** des gefundenen Texts mit hervorgehobenem Suchwort und der **Fundstelle** („im Bildtext“, „im Dokument“, „in den Fotodaten“). |
| F6 | Ein Suchfilter für die Art des Treffers: alle, Dateiname, Inhalt, Bildtext. |
| F7 | Jeder Extraktor lässt sich per Konfiguration abschalten; die OCR ist standardmäßig an, aber leicht abschaltbar. |
| F8 | Der Fortschritt der Indexierung ist sichtbar: im Admin-Bereich, Tab „Übersicht“ oder ein eigener Abschnitt mit „x von y Dateien indiziert, z in Warteschlange“. |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | `POST /events` antwortet sofort (< 50 ms). Extraktion und OCR laufen im Hintergrund. |
| N2 | Ein Neustart von boiler und das erneute Senden aller `FileUpserted` lösen **keine** neue OCR aus, solange sich die ETag einer Datei nicht geändert hat. |
| N3 | CPU- und Speicherbedarf sind begrenzt: höchstens `EXTRACT_WORKERS` gleichzeitige Extraktionen (Standard 1) und je Datei ein Zeitlimit (`EXTRACT_TIMEOUT_SECS`, Standard 60). |
| N4 | Schutz gegen schädliche Dateien: Größenlimits vor dem Laden, ZIP-Bomben-Schutz bei Office-Dateien, Seitenlimit bei PDFs, Pixellimit bei Bildern. |
| N5 | Die Zugriffsprüfung bleibt in crema (`POST /api/access/filter`). Auch die Textausschnitte geben nur Dateien preis, die der Benutzer lesen darf. |
| N6 | Ohne OCR wächst das cupping-Image höchstens um wenige MB. Mit Tesseract und Sprachdaten für Deutsch und Englisch sind etwa 40 MB akzeptabel. |

## 4. Nicht-Ziele

- Inhaltliche Bildsuche („Hund am Strand“) per KI-Modell; das ist ein eigener, späterer Schritt.
- Ortsnamen aus GPS-Koordinaten (Reverse-Geocoding). Dafür bräuchte es einen externen Dienst oder große Ortsdaten; die Datenschutzfrage wäre separat zu klären.
- Handschrifterkennung.
- Text aus Audio und Video.
- Indexierung im Papierkorb; der bleibt ausgeschlossen wie bisher.

## 5. Entwurf

### 5.1 Überblick

```
boiler ──POST /events──▶ cupping: Handler ──▶ Warteschlange (SQLite, auf Platte)
                                                   │
                              Worker (EXTRACT_WORKERS) ◀┘
                                 │  1. Cache-Treffer? (node_id + etag) → fertig
                                 │  2. Datei von boiler holen (Service-Token, Streaming, Limit)
                                 │  3. Extraktor nach Typ: text | pdf | office | image(OCR+EXIF)
                                 │  4. Ergebnis in Cache schreiben
                                 ▼
                              Tantivy-Writer (Sammel-Commit alle COMMIT_INTERVAL_MS oder N Dokumente)
```

### 5.2 Warteschlange und Cache

cupping bekommt eine kleine SQLite-Datei unter `INDEX_DIR/jobs.sqlite`. `rusqlite` mit `bundled` ist im Workspace schon vorhanden.

```sql
CREATE TABLE jobs (
  node_id     TEXT PRIMARY KEY,   -- neuere Ereignisse ersetzen ältere (Upsert)
  path        TEXT NOT NULL,
  content_type TEXT NOT NULL,
  size        INTEGER NOT NULL,
  etag        TEXT NOT NULL,
  kind        TEXT NOT NULL,      -- 'upsert' | 'delete' | 'move'
  attempts    INTEGER NOT NULL DEFAULT 0,
  not_before  INTEGER NOT NULL DEFAULT 0, -- Backoff bei Fehlern
  queued_at   INTEGER NOT NULL
);

CREATE TABLE extracted (
  node_id     TEXT PRIMARY KEY,
  etag        TEXT NOT NULL,
  extractor   TEXT NOT NULL,      -- z. B. 'ocr-tesseract-5/deu+eng', 'pdf-text', 'office'
  extractor_version INTEGER NOT NULL,
  body        TEXT NOT NULL,      -- Dateiinhalt (Text, PDF, Office)
  ocr_text    TEXT NOT NULL,      -- erkannter Bildtext
  photo_text  TEXT NOT NULL,      -- EXIF als Suchtext
  taken_at    INTEGER,            -- Unix-Zeit der Aufnahme, für spätere Sortierung/Filter
  error       TEXT,               -- letzte Fehlermeldung, falls die Extraktion scheiterte
  extracted_at INTEGER NOT NULL
);
```

- **`FileUpserted`** legt einen Job an oder ersetzt ihn. Haben `extracted.etag` und `extractor_version` bereits den aktuellen Stand, wird nur das Indexdokument aktualisiert (Pfad, Name, Größe); es gibt **keinen** Download und keine Extraktion. Das erfüllt N2.
- **`NodeMoved`** ändert nur Pfad und Name im Index und übernimmt den Rest aus `extracted`, ohne die Datei herunterzuladen. Behebt Mangel 1.
- **`FileDeleted`** löscht das Indexdokument und die Zeile in `extracted`.
- Ein gescheiterter Job wird mit Backoff wiederholt (1 min, 10 min, 1 h), höchstens drei Mal. Danach bleibt `error` stehen, und die Datei bleibt über ihren Namen auffindbar.
- Ändert sich `extractor_version` im Code, etwa bei besserer OCR oder neuen Sprachen, werden betroffene Dateien beim nächsten `FileUpserted` neu extrahiert.

### 5.3 Extraktoren

Gemeinsame Schnittstelle in `crates/cupping/src/extract/mod.rs`:

```rust
pub struct Extracted {
    pub body: String,
    pub ocr_text: String,
    pub photo_text: String,
    pub taken_at: Option<i64>,
}

pub trait Extractor: Send + Sync {
    fn id(&self) -> &'static str;
    fn version(&self) -> u32;
    fn accepts(&self, content_type: &str, name: &str, size: u64) -> bool;
    fn extract(&self, file: &Path, ctx: &ExtractCtx) -> anyhow::Result<Extracted>;
}
```

Die Datei wird per Streaming in eine Temp-Datei unter `INDEX_DIR/tmp` geladen, mit festem Größenlimit je Extraktor, und nach der Extraktion gelöscht.

| Extraktor | Dateien | Umsetzung | Grenzen |
|---|---|---|---|
| `text` | wie heute `is_text_extractable` | wie bisher, UTF-8 verlustbehaftet | `MAX_INDEX_BYTES` (2 MB) |
| `office` | docx, xlsx, pptx, odt, ods, odp | Rust: `zip` + `quick-xml`; liest `word/document.xml`, `xl/sharedStrings.xml`, `ppt/slides/*.xml`, `content.xml`, außerdem `docProps/core.xml` bzw. `meta.xml` | Datei ≤ 100 MB; entpackt insgesamt ≤ 50 MB; ≤ 2000 Einträge; Text ≤ 1 MB |
| `pdf` | `application/pdf` | `pdftotext` (poppler-utils) als Unterprozess mit `-l <max>`; bei < 20 Zeichen je Seite gilt das PDF als Scan → `pdftoppm -r 200` der ersten Seiten → OCR | Datei ≤ 200 MB; Text höchstens `PDF_MAX_PAGES` (200) Seiten; OCR höchstens `OCR_PDF_MAX_PAGES` (10) Seiten |
| `image` | jpg, jpeg, png, webp, tif, tiff, heic | **EXIF:** `GET {BOILER_URL}/api/image-meta?path=` mit Service-Token (Endpunkt ab boiler 0.11.0, keine doppelte EXIF-Logik). **OCR:** `tesseract <datei> stdout -l deu+eng --psm 3` als Unterprozess | Datei ≤ 50 MB; ≤ 50 Megapixel (über die Abmessungen aus `image-meta`); kleiner als 300 px an der kürzeren Seite → keine OCR |

**Warum Unterprozesse statt Bibliotheksbindungen?** `tesseract` und `poppler` sind C/C++-Bibliotheken. Bindungen (`leptess`, `poppler-rs`) bräuchten Build-Abhängigkeiten im gemeinsamen Builder-Image. Ein Absturz würde dann außerdem den ganzen Dienst mitreißen. Unterprozesse lassen sich mit Zeitlimit beenden und über `nice` niedrig priorisieren, und sie sind optional: Fehlt das Programm, meldet der Extraktor beim Start „nicht verfügbar“ und wird übersprungen.

**OCR-Qualität und Kosten:**

- Vorab wird nur skaliert: Bilder über 4000 px an der längeren Seite werden über ristretto/imagor auf 4000 px verkleinert. Sonst schickt cupping das Original an Tesseract.
- Erkannte Wörter unter Konfidenz 60 verwirft cupping (Ausgabe per `tsv`). Damit landet in Fotos ohne Text kein Rauschen wie „lll ;: ,“ im Index.
- Als Richtwert braucht ein 12-MP-Foto mit `deu+eng` auf einem Kern 1–5 s. Bei 10 000 Fotos bedeutet das einmalig etwa 3–14 Stunden im Hintergrund.

**EXIF als Suchtext** (`photo_text`): Daraus wird ein Fließtext gebaut, zum Beispiel
`Canon EOS 1200D 70-300mm 2023 Mai May 2023-05-06 GPS`. Das Jahr, der Monat (deutsch und englisch) und das ISO-Datum werden als einzelne Wörter abgelegt, damit „Mai 2023“ und „2023-05“ treffen.

### 5.4 Index-Schema

Neue Felder in Tantivy:

| Feld | Typ | Zweck |
|---|---|---|
| `body` | TEXT | wie bisher: Text-, PDF- und Office-Inhalt; **neu: STORED**, für Textausschnitte |
| `ocr` | TEXT \| STORED | erkannter Bildtext |
| `photo` | TEXT | EXIF-Suchtext |
| `taken_at` | i64, FAST | Aufnahmezeit, für eine spätere Sortierung oder einen Zeitfilter |
| `etag` | STRING \| STORED | zur Kontrolle |

- **Tokenizer:** Für `body`, `ocr` und `photo` gilt ein eigener Tokenizer: Kleinschreibung, ASCII-Folding (damit „Strasse“ „Straße“ findet) und **kein** Stemming. Stemming macht bei gemischten Sprachen eher Fehler.
- **Gewichtung im `QueryParser`:** `name` ×3, `path` ×1,5, `body` ×1, `ocr` ×0,8, `photo` ×0,8.
- **Schema-Version:** In `INDEX_DIR/schema_version` steht eine Zahl. Passt sie nicht zum Code, löscht cupping den Tantivy-Index beim Start und baut ihn aus der Tabelle `extracted` neu auf, ohne erneute Extraktion. Fehlende Dateien kommen über die `FileUpserted`-Welle von boiler hinzu.
- **Sammel-Commit:** Der Writer schreibt höchstens alle `COMMIT_INTERVAL_MS` (Standard 2000 ms) oder nach 200 Dokumenten. Behebt Mangel 2.

### 5.5 Such-API

`GET /search?q=&limit=&scope=all|name|content|ocr` liefert je Treffer zusätzlich:

```json
{
  "node_id": "…", "path": "/Belege/IMG_4711.jpg", "name": "IMG_4711.jpg",
  "content_type": "image/jpeg", "size": 2345678, "score": 7.1,
  "matched_in": ["ocr"],
  "snippet": "… Stadtwerke München · <b>Rechnung</b> Nr. 2024-118 …"
}
```

- `matched_in` enthält `name`, `content`, `ocr` und/oder `photo`.
- `snippet` entsteht mit Tantivys `SnippetGenerator` aus `body` bzw. `ocr`, höchstens 180 Zeichen. Er ist bereits HTML-escaped; nur `<b>` ist erlaubt. crema baut ihn darum nicht als Roh-HTML ein, sondern prüft ihn bzw. setzt die Hervorhebung selbst um (siehe 5.7).
- `scope=name` durchsucht nur `name` und `path`, `content` nur `body`, `ocr` nur `ocr` und `photo`.

Zusätzlich gibt `GET /status` Folgendes zurück:
`{ "indexed": 1234, "queued": 56, "failed": 3, "extractors": { "ocr": true, "pdf": true, "office": true } }`.

### 5.6 boiler

- Nichts Neues nötig: `GET /api/image-meta` gibt es seit boiler 0.11.0.
- Das erneute Senden beim Start bleibt. Dank Cache ist es nun billig.
- Optional: ein Admin-Endpunkt `POST /api/admin/reindex`, der alle `FileUpserted` erneut sendet und cupping mit `force=true` signalisiert, `extracted` zu ignorieren.

### 5.7 crema

- Suchseite:
  - Unter jedem Treffer stehen ein Textausschnitt und ein kleines Etikett zur Fundstelle (`Bildtext`, `Dokument`, `Fotodaten`).
  - Bei Bildtreffern erscheint ein Vorschaubild über den bestehenden Thumbnail-Proxy.
- Der Ausschnitt wird sicher gerendert: crema escaped ihn vollständig und wandelt danach nur die Markierung `\u{1}…\u{2}` in `<mark>` um. cupping liefert dazu Markierungen statt HTML; das ist zu entscheiden, siehe Abschnitt 9.
- Filter-Chips über der Trefferliste: Alle · Dateiname · Inhalt · Bildtext.
- Im Admin-Bereich steht ein Kasten „Suchindex“ mit den Werten aus `GET /status` (über die crema-Proxy-Route, nur für Admins).
- Die Texte kommen in `i18n.rs` (en/de) und `BROWSER_TEXTS`.

### 5.8 Konfiguration (cupping)

| Variable | Standard | Bedeutung |
|---|---|---|
| `EXTRACT_OCR` | `true` | OCR für Bilder (und PDF-Scans) |
| `EXTRACT_PDF` | `true` | PDF-Text |
| `EXTRACT_OFFICE` | `true` | Office-Text |
| `EXTRACT_PHOTO_META` | `true` | EXIF als Suchtext |
| `OCR_LANGUAGES` | `deu+eng` | Tesseract-Sprachen; weitere Sprachpakete müssen im Image sein |
| `OCR_MIN_CONFIDENCE` | `60` | Wörter darunter werden verworfen |
| `OCR_PDF_MAX_PAGES` | `10` | OCR-Seiten bei gescannten PDFs |
| `PDF_MAX_PAGES` | `200` | Textseiten bei PDFs |
| `EXTRACT_WORKERS` | `1` | gleichzeitige Extraktionen |
| `EXTRACT_TIMEOUT_SECS` | `60` | Zeitlimit je Datei |
| `COMMIT_INTERVAL_MS` | `2000` | Sammel-Commit |
| `MAX_INDEX_BYTES` | `2097152` | wie bisher, für reine Textdateien |

### 5.9 Docker

Das gemeinsame `Dockerfile` bekommt in der Runtime-Stage optionale Pakete pro Crate:

```dockerfile
ARG CRATE
ARG EXTRA_APT=""
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl ${EXTRA_APT} \
    && rm -rf /var/lib/apt/lists/*
```

In `compose.yaml` erhält cupping dann:

```yaml
cupping:
  build:
    args:
      CRATE: mokkabarista-cupping
      EXTRA_APT: "tesseract-ocr tesseract-ocr-deu tesseract-ocr-eng poppler-utils"
  deploy:
    resources:
      limits:
        cpus: "1.0"
        memory: 1g
```

Der Healthcheck bleibt `/healthz`. Fehlt ein Programm, startet cupping trotzdem und meldet das in `/status`.

## 6. Sicherheit und Datenschutz

- Alles läuft lokal; kein Inhalt verlässt den Server.
- Der erkannte Text ist so vertraulich wie die Datei selbst. Er steht nur im Index und in `extracted`, beide im Volume `cupping_index`. Im Backup-Skript (`scripts/backup.sh`) ist dieses Volume schon enthalten.
- Textausschnitte erscheinen nur für Treffer, die `POST /api/access/filter` freigegeben hat. Die Reihenfolge in crema bleibt: Suche → filtern → erst dann rendern.
- Unterprozesse laufen ohne Shell mit fester Argumentliste (`std::process::Command`, kein Pfad aus Benutzereingaben). Die Eingabedatei ist die Temp-Datei, nicht der Originalname, damit kein Argument-Injection über Dateinamen mit `-` möglich ist.
- Zeitlimit und `kill` für hängende Prozesse; Office-Dateien mit den ZIP-Limits aus 5.3.

## 7. Tests

**cupping, Unit:**

- Office-Extraktor mit kleinen docx-, xlsx- und odt-Dateien, im Test aus XML zusammengebaut.
- ZIP-Bombe wird abgewiesen.
- EXIF → `photo_text` (Monatsnamen, ISO-Datum).
- Tokenizer: „Straße“ findet „strasse“.
- Snippet enthält die Markierung.

**cupping, Integration** (ohne Netz; boiler wird durch einen Mock-Router ersetzt wie in `crema/tests`):

- `FileUpserted` → Job → Worker → Treffer im Index.
- Ein zweites `FileUpserted` mit gleicher ETag löst **keine** Extraktion aus (Zähler im Test-Extraktor).
- `NodeMoved` ändert den Pfad ohne Download (der Mock zählt Downloads).
- Ein gescheiterter Extraktor verursacht Backoff und `error`; die Datei bleibt über den Namen auffindbar.
- Index-Neuaufbau bei geänderter `schema_version` aus `extracted`.

**OCR:** Nur, wenn `tesseract` im Pfad ist (`#[ignore]` + eigener CI-Job bzw. Test im Docker-Image). Ein generiertes PNG mit bekanntem Text, z. B. „MOKKA 2026“, muss gefunden werden.

**crema:**

- Snippet wird escaped, nur `<mark>` bleibt.
- Filter-Chips setzen `scope`.
- Der Admin-Kasten zeigt die Status-Zahlen; der Mock liefert `/status`.

**Smoke** (`scripts/smoke_compose.sh`): PNG mit Text hochladen, mit kurzem Polling auf den Treffer warten.

## 8. Umsetzung in Schritten

1. **Fundament** (ohne neue Formate): Warteschlange, Cache, Sammel-Commit, `NodeMoved` ohne Download, `/status`. Behebt die Mängel aus Abschnitt 2 und lässt sich einzeln ausliefern. cupping minor.
2. **Office und PDF-Text**: reiner Rust- bzw. `pdftotext`-Weg, mit Snippets und `matched_in` in der Such-API und in crema.
3. **Fotos**: EXIF-Suchtext über boiler `image-meta`, danach OCR mit Tesseract; Filter-Chips; Admin-Kasten.
4. **Scans in PDFs**: OCR der ersten Seiten.

Jeder Schritt erhöht die Versionen der betroffenen Crates und bekommt einen CHANGELOG-Eintrag. Neue Umgebungsvariablen kommen ins README.

## 9. Offene Fragen

1. **Hervorhebung im Snippet:** Soll cupping HTML mit `<b>` liefern (Tantivy-Standard) oder neutrale Markierungen? Empfehlung: Markierungen, weil crema dann alles selbst escaped.
2. **Weitere OCR-Sprachen:** Reichen `deu+eng`? Jede Sprache kostet etwa 10–15 MB Image und etwas Laufzeit.
3. **HEIC:** iPhone-Fotos. Tesseract liest HEIC nicht direkt. Umwandlung über ristretto/imagor, sofern imagor HEIC kann (prüfen), sonst `libheif-examples` (`heif-convert`) im cupping-Image.
4. **Neuaufbau beim ersten Start:** Mit OCR kann das bei großen Fotobeständen Stunden dauern. Reicht `EXTRACT_WORKERS=1` mit niedriger Priorität, oder soll es ein Zeitfenster geben, etwa nur nachts?
5. **Reverse-Geocoding** (Ortsnamen aus GPS durchsuchbar) ist bewusst Nicht-Ziel. Soll es später mit Offline-Daten (z. B. GeoNames cities15000, ~3 MB) kommen?
