# Spec 006: Foto-Stream-Ansicht im Dateibrowser

Status: Umgesetzt (v0.28.0) · Stand: 2026-12-21 · Betroffen: `core`, `boiler`, `crema`

## 1. Ziel

Für Verzeichnisse mit vielen Fotos erhält der Dateibrowser in `crema` neben **Liste** und **Raster** eine dritte Ansicht: **Foto-Stream** (inspiriert von der Apple-Foto-Mediathek). Fotos und Videos werden im **Justified-Layout** (Original-Seitenverhältnis pro Zeile, ohne Beschneidung) chronologisch nach **Aufnahmedatum** gruppiert, mit Sticky-Tagesüberschriften, einem **Zeitleisten-Scrubber** (Jahr/Monat) am rechten Rand, optionalem Einbeziehen von Unterordnern und flüssigem Nachladen (Pagination/Infinite Scroll) auch bei großen Fotobeständen.

## 2. Ist-Zustand

- Der Dateibrowser (`crates/crema/src/ui/browser.rs`, `browser.css`, `browser.js`) unterstützt derzeit zwei Ansichten: **Liste** (`list`) und **Raster** (`grid`, feste Kacheln mit Dateinamen darunter). Die Wahl wird global im Browser gemerkt.
- `crema` bezieht Ordnerinhalte per WebDAV `PROPFIND` (alle Einträge eines Ordners auf einmal, ohne Aufnahmedatum und ohne Bildabmessungen).
- `boiler` besitzt bereits `crates/boiler/src/image_meta.rs` (`imagesize` + `kamadak-exif`), liest Abmessungen und EXIF `DateTimeOriginal` aber bisher nur on-demand über `GET /api/image-meta?path=` — in der SQLite-Tabelle `nodes` sind `taken_at`, `width` und `height` noch nicht gespeichert.
- Thumbnails werden über `crema` → `ristretto` → `imagor` generiert und gecacht. Die Lightbox-Vorschau (`←`/`→`, EXIF-Seitenleiste, OpenStreetMap-Karte) und die Mehrfachauswahl (ZIP, Verschieben, Kopieren, Favorit, Papierkorb) existieren bereits in `browser.js`.

## 3. Anforderungen

### Funktional

| # | Anforderung |
|---|---|
| F1 | Der Ansichts-Umschalter im Dateibrowser bietet drei Modi: **Liste**, **Raster** und **Foto-Stream**. |
| F2 | Die gewählte Ansicht wird **pro Ordner** im Browser (`localStorage`) gemerkt (mit globalem Fallback für noch nicht besuchte Ordner). |
| F3 | Standardmäßig zeigt der Foto-Stream Medien direkt im **aktuellen Ordner** (Unterordner erscheinen kompakt als horizontale Chip-/Ordnerleiste oben). Ein Umschalter **„Unterordner einbeziehen“** (`recursive`) führt rekursiv alle Fotos/Videos des Ordners und seiner Unterordner in einem Stream zusammen. |
| F4 | Enthalten sind **Bilder und Videos** (Videos mit Play-/Video-Badge). Andere Dateien im selben Ordner werden im Stream ausgeblendet und über einen kompakten Hinweis angezeigt („N weitere Dateien in Listen-/Rasteransicht“ mit Direkt-Umschalter). |
| F5 | **Justified-Layout:** Fotos/Videos werden bündig in Zeilen im **Original-Seitenverhältnis** dargestellt (keine Beschneidung, 3–4 px Abstand, keine Dateinamen unter den Kacheln). Drei umschaltbare **Dichte-Stufen** (Kompakt / Mittel / Groß, gemerkt im Browser) steuern die Ziel-Zeilenhöhe. |
| F6 | **Chronologische Zeitleiste:** Sortiert nach **Aufnahmedatum** (EXIF `taken_at`, Fallback `updated_at`), **neueste zuerst**, gruppiert **nach Tag** mit Sticky-Datumsüberschriften (z. B. „14. Juli 2026“, lokalisiert DE/EN). |
| F7 | **Zeitleisten-Scrubber:** Am rechten Rand zeigt eine kompakte Jahres-/Monats-Leiste die vorhandenen Zeiträume und ermöglicht den direkten Sprung zu einem bestimmten Monat/Jahr. |
| F8 | **Nahtlose Aktionen:** Klick auf ein Foto/Video öffnet die bestehende **Lightbox-Vorschau** (`←`/`→` innerhalb des Streams, EXIF-Seitenleiste, Karte). Hover-/Auswahl-Checkboxen unterstützen die bestehende **Mehrfachauswahl** (ZIP-Download, Verschieben, Kopieren, Favorit, Papierkorb). |

### Nicht-funktional

| # | Anforderung |
|---|---|
| N1 | **Performance bei großen Ordnern:** Verzeichnisse mit tausenden Fotos laden seitenweise (**Pagination / Infinite Scroll**, z. B. 200 Einträge pro Seite) ohne den gesamten Ordner per `PROPFIND` laden zu müssen. |
| N2 | **Kein Layout-Shift:** `width`, `height` und `taken_at` kommen direkt aus der `boiler`-Datenbank, sodass das Justified-Layout die exakte Kachelgeometrie bereits vor dem Laden der Thumbnails berechnet. |
| N3 | **Bandbreitenschonung:** Thumbnails laden per `loading="lazy"` über `ristretto` in einer zur Dichte-Stufe passenden Auflösung (`w=400` / `600` / `800`). |
| N4 | **Zugriffskontrolle:** Sowohl die Fotoliste als auch die Scrubber-Zähler enthalten ausschließlich Dateien, die der Benutzer lesen darf (`Storage::check_node_access`), und niemals Dateien im Papierkorb. |
| N5 | **Design & Sprache:** Harbor-Mint-Tokens (Light & Dark Mode), responsive auf Desktop und Mobilgeräten, vollständige Lokalisierung (DE/EN) inkl. Datumsformatierung. |

## 4. Nicht-Ziele

- Gesichtserkennung, Objekterkennung oder automatische KI-Alben.
- Separate Foto-App außerhalb von „Dateien“ (der Foto-Stream ist eine Ansicht innerhalb von „Dateien“).
- Filmstrip-Leiste oder Diashow-Modus in der Lightbox (späterer Schritt).
- Server-seitiges Video-Transcoding oder Video-Frame-Extraktion (Videos nutzen zunächst ein sauberes Video-Platzhalter-/Thumbnail-Overlay mit Play-Badge).

## 5. Entwurf

### 5.1 Gecachte Medien-Metadaten in `boiler` (`crates/boiler/src/storage.rs`)

Die Tabelle `nodes` erhält drei optionale Spalten per bestehendem ad-hoc-Migrationsmuster (`ALTER TABLE nodes ADD COLUMN …` in `Storage::open`, Fehler bei bereits vorhandener Spalte ignorieren):

```sql
ALTER TABLE nodes ADD COLUMN taken_at     INTEGER;  -- Unix-Sekunden (aus EXIF DateTimeOriginal; NULL = Fallback updated_at)
ALTER TABLE nodes ADD COLUMN media_width  INTEGER;  -- Ausrichtung bereits berücksichtigt
ALTER TABLE nodes ADD COLUMN media_height INTEGER;

CREATE INDEX IF NOT EXISTS idx_nodes_media_time
  ON nodes(kind, COALESCE(taken_at, updated_at) DESC, id DESC);
```

- **Befüllung bei Schreibvorgängen:** Beim Anlegen/Aktualisieren einer Bilddatei (WebDAV `PUT`, Chunking, TUS) liest `boiler` asynchron bzw. über `spawn_blocking` mit `image_meta::read_image_meta` nur den Dateikopf und speichert `taken_at`, `media_width`, `media_height` an der Node-Zeile.
- **Einmaliger Backfill beim Start:** Ein niedrig priorisierter Hintergrund-Task in `boiler::main` iteriert in kleinen Batches (z. B. 50 Dateien) über bestehende Bild-Nodes mit `media_width IS NULL` und füllt die drei Spalten nach, ohne den Serverstart zu blockieren.
- **Fallback-Seitenverhältnis:** Für Videos oder Bilder ohne erkannte Abmessungen liefert die API `width: null, height: null`; das Frontend verwendet dafür `4:3` (Bilder) bzw. `16:9` (Videos) als neutralen Platzhalter.

### 5.2 Domain-Modelle (`mokkabarista-core`)

Neue Typen in `crates/core/src/model.rs`:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoStreamItem {
    pub id: String,
    pub path: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub etag: String,
    pub kind: String,          // "image" | "video"
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Effektiver Sortierzeitpunkt (Unix-Sekunden): EXIF taken_at oder Fallback updated_at
    pub timestamp: i64,
    /// ISO-Tag "YYYY-MM-DD" in lokaler Aufnahmezeit (falls EXIF) bzw. UTC für Tagesgruppierung
    pub day_key: String,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoStreamPage {
    pub items: Vec<PhotoStreamItem>,
    pub next_cursor: Option<String>,
    pub total_media: u64,
    pub other_files_count: u64,
    pub subfolders: Vec<NodeMetadata>, // direkte Unterordner (für die kompakte Leiste oben)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoTimelineBucket {
    pub year: i32,
    pub month: u32,            // 1..=12
    pub count: u64,
}
```

### 5.3 API-Endpunkte (`mokkabarista-boiler`)

- **`GET /api/photos?path=<dir>&recursive=0|1&limit=200&cursor=<tok>&jump_month=YYYY-MM`**
  - Prüft Leserecht auf `path` (`Storage::check_node_access`).
  - Nicht-rekursiv (`recursive=0`): direkte Kinder von `path`; liefert zusätzlich `subfolders` und `other_files_count`.
  - Rekursiv (`recursive=1`): nutzt `storage::below()` (niemals `LIKE`) für alle Dateien unterhalb von `path`, schließt `is_trash_path` aus und prüft für geteilte Teilbäume/Spaces die Leserechte.
  - Sortierung: `COALESCE(taken_at, updated_at) DESC, id DESC` mit stabilem Keyset-Cursor (`<timestamp>:<id>`).
  - Mit optionalem `jump_month=YYYY-MM` startet die Seite direkt beim ersten Foto dieses Monats (oder dem nächstälteren), sodass Sprünge über den Scrubber sofort laden, ohne alle Seiten dazwischen abrufen zu müssen.
- **`GET /api/photos/timeline?path=<dir>&recursive=0|1`**
  - Liefert `Vec<PhotoTimelineBucket>` (Jahr, Monat, Anzahl) für den Zeitleisten-Scrubber am rechten Rand, basierend auf exakt derselben Rechte- und Papierkorb-Filterung wie `/api/photos`.

### 5.4 Web-UI (`mokkabarista-crema`)

- **Proxy-Routen in `crema`:** `GET /api/photos` und `GET /api/photos/timeline` leiten mit den Cookie-Credentials des Benutzers an `boiler` weiter.
- **Toolbar im Dateibrowser (`crates/crema/src/ui/browser.rs`):**
  - Bestehender Ansichts-Umschalter erhält den dritten Button **Foto-Stream** (`data-view="stream"`, Icon: Foto-/Stream-Symbol).
  - Wenn `stream` aktiv ist, erscheinen in der Toolbar zusätzlich:
    - Toggle **„Unterordner einbeziehen“** (`recursive`)
    - 3-stufiger **Dichte-Umschalter** (**Kompakt** ~140 px · **Mittel** ~200 px · **Groß** ~280 px Ziel-Zeilenhöhe)
- **Pro-Ordner-Speicherung (`localStorage`):**
  - Schlüssel `mokka_view_by_dir` (JSON-Map `{ "<pfad>": "list" | "grid" | "stream" }`, begrenzt auf die letzten z. B. 200 Ordner) + Fallback `mokka_view` (Standard-Ansicht).
  - Beim Öffnen eines Ordners wendet `browser.js` sofort die für diesen Ordner gemerkte Ansicht an.
- **Justified-Layout-Engine (`crates/crema/src/ui/browser.js`):**
  - Gruppiert geladene `PhotoStreamItem`s nach `day_key` in Tages-Abschnitte (`<section class="ps-day">`) mit Sticky-Überschrift (`position: sticky; top: 0`) — Formatierung lokalisiert (z. B. „Heute“, „Gestern“, „14. Juli 2026“ / „July 14, 2026“).
  - Berechnet pro Tages-Abschnitt aus der verfügbaren Container-Breite (`ResizeObserver`), der Ziel-Zeilenhöhe (140 / 200 / 280 px) und den Seitenverhältnissen (`width / height`) die optimalen Zeilen: jede volle Zeile wird exakt auf 100 % Breite skaliert (`gap: 4px`); die letzte unvollständige Zeile eines Tages bleibt auf Zielhöhe linksbündig, damit Einzelbilder nicht extrem vergrößert werden.
  - Infinite Scroll über `IntersectionObserver` am Listenende lädt automatisch die nächste Seite (`next_cursor`).
- **Zeitleisten-Scrubber (rechter Rand):**
  - Kompakte schwebende Leiste rechts neben dem Stream (ausgeblendet bei ≤ 1 Monat oder schmalem Screen; auf Touch-Geräten beim Scrollen kurz einblendbar).
  - Zeigt Jahresmarkierungen (und beim Hover/Ziehen Monat + Fotoanzahl als kleines Tooltip-Label). Klick auf Jahr/Monat springt direkt über `GET /api/photos?jump_month=YYYY-MM` zu diesem Zeitraum.
- **Kachel-Interaktion & Lightbox:**
  - Hover zeigt Auswahl-Checkbox (oben links), Favoriten-Stern (oben rechts) und bei Videos ein Play-/Video-Badge (unten rechts).
  - Klick auf ein Bild/Video öffnet die bestehende Lightbox-Vorschau (`openPreview`) mit dem geladenen Stream als Navigationsliste (`←`/`→`), inklusive EXIF-Details und OpenStreetMap-Karte.
  - Mehrfachauswahl nutzt exakt dieselbe Aktionsleiste oben (ZIP, Verschieben, Kopieren, Favorit, Papierkorb) wie Liste und Raster.
- **Unterordner & Hinweis für Nicht-Medien:**
  - Wenn `recursive=0` und `subfolders` vorhanden sind: kompakte Ordner-Chip-Leiste ganz oben über dem ersten Tag.
  - Wenn `other_files_count > 0`: dezente Info-Zeile oben/unten („N weitere Dateien in diesem Ordner — zur Listenansicht wechseln“).

## 6. Sicherheit und Datenschutz

- **Strenge Rechteprüfung:** Sowohl `/api/photos` als auch `/api/photos/timeline` prüfen `Storage::check_node_access` auf den Ordner (und bei rekursiven Abfragen auf enthaltene Knoten/Spaces) und filtern `storage::is_trash_path` aus. Scrubber-Zähler geben niemals Informationen über unberechtigte oder gelöschte Dateien preis.
- **Thumbnails:** Laufen unverändert über den bestehenden `crema`-Thumbnail-Proxy (der `GET /api/access/{node_id}` prüft, bevor `ristretto` angefragt wird).
- **Sichere Pfadabfragen:** Rekursive Ordner-Abfragen verwenden ausschließlich `storage::below()` (Substr-Vergleich, kein `LIKE`), sodass `_` und `%` in Ordnernamen keine Wildcard-Fehler verursachen.

## 7. Tests

**`boiler` (Unit & Integration):**
- EXIF-Caching: Upload eines JPEG mit `DateTimeOriginal` speichert `taken_at`, `media_width`, `media_height` in `nodes`; Backfill ergänzt fehlende Metadaten bei Bestandsbildern.
- `GET /api/photos`: Sortierung nach `COALESCE(taken_at, updated_at) DESC`, Keyset-Pagination (`cursor`) ohne Duplikate oder Lücken, `other_files_count` und `subfolders` korrekt gezählt.
- `recursive=0` vs. `recursive=1` inkl. Ordnernamen mit `_` und `%`, Ausschluss von Dateien im Papierkorb.
- `jump_month=YYYY-MM` springt korrekt zum gewünschten Monat; `GET /api/photos/timeline` liefert exakte Jahres-/Monats-Zähler.
- Autorisierung: Fremde/unberechtigte Ordner und Dateien liefern `403`/`404` und tauchen weder in `/api/photos` noch in `/api/photos/timeline` auf.

**`crema` (`crates/crema/tests/web_ui.rs`):**
- Dateibrowser-Toolbar enthält den dritten Ansichts-Button **Foto-Stream** (DE/EN).
- Proxy-Routen `GET /api/photos` und `GET /api/photos/timeline` verlangen Anmeldung (`401`/`303` ohne Cookie) und leiten gültige Anfragen an `boiler` weiter.

## 8. Umsetzung in Schritten

1. **Core & Boiler-Metadaten + API:** Neue `nodes`-Spalten (`taken_at`, `media_width`, `media_height`), Befüllung bei Upload + Hintergrund-Backfill, `GET /api/photos` (inkl. `recursive`, `cursor`, `jump_month`) und `GET /api/photos/timeline` inkl. Tests.
2. **Crema Foto-Stream & Justified-Layout:** Dritter Ansichts-Button, Pro-Ordner-Speicherung (`localStorage`), Proxy-Routen, Justified-Layout-Berechnung, Sticky-Tagesüberschriften, 3 Dichte-Stufen, Rekursiv-Toggle, Unterordner-Leiste und Hinweis für Nicht-Medien.
3. **Zeitleisten-Scrubber, Infinite Scroll & Integration:** Jahres-/Monats-Scrubber mit Direktsprung, `IntersectionObserver`-Nachladen, Anbindung an bestehende Lightbox und Mehrfachauswahl sowie i18n (DE/EN) und Tests.

## 9. Getroffene Entscheidungen

1. **Umfang:** Standardmäßig aktueller Ordner (Unterordner kompakt oben) + Umschalter „Unterordner einbeziehen“ (`recursive`).
2. **Medientypen:** Bilder und Videos (mit Play-Badge); sonstige Dateien ausgeblendet mit Hinweis auf Listen-/Rasteransicht.
3. **Zeitleiste:** Gruppierung nach **Tag** (EXIF `taken_at`, Fallback Änderungsdatum, neueste zuerst) mit Sticky-Datumsüberschriften und **Zeitleisten-Scrubber** (Sprung nach Jahr/Monat) am rechten Rand.
4. **Layout & Dichte:** **Justified-Layout** im Original-Seitenverhältnis (keine Beschneidung) mit **3 Dichte-Stufen** (Kompakt / Mittel / Groß).
5. **Ansicht merken:** **Pro Ordner** im Browser (`localStorage`) mit globalem Fallback.
6. **Lightbox & Aktionen:** Bestehende Lightbox-Vorschau (`←`/`→`, EXIF, Karte) und Mehrfachauswahl (ZIP, Verschieben, Favorit, Papierkorb) werden nahtlos wiederverwendet.
