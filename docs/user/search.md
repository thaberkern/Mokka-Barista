# Full-Text Search

Use the top search bar in **Files** to search across your accessible files, documents, and photos.

## What Is Indexed

- **File names and paths** (with accent/umlaut folding — searching `munchen` finds `München`).
- **Plain text & code files** (`.txt`, `.md`, `.json`, `.rs`, `.py`, etc.).
- **Office documents** (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`, including document metadata).
- **PDF documents** — both selectable text (`pdftotext`) and scanned PDFs (first 10 pages via Tesseract OCR).
- **Photos** — EXIF metadata (camera make/model, lens, capture date/month), offline reverse-geocoded city names from GPS coordinates, and text recognized inside images via Tesseract OCR (`deu+eng+spa`).

## Scope Filter Chips & Snippets

Refine search results with the scope chips above the result list:

- **All** — filenames, document content, OCR, and photo metadata
- **Filename** — match file names only
- **Content** — match extracted document/text bodies
- **OCR / Photos** — match recognized image text and photo EXIF/location metadata
- **Image content** *(optional AI)* — semantic visual search across photos when the optional local `vision` service is enabled

Matching passages appear as highlighted snippets, and image hits display a preview thumbnail. Search results are always filtered to files you have read access to.

## Optional Local Visual Image Search & Similar Photos

When your server administrator enables the optional local AI service (`vision`), you can also:

- **Search by visual content** in **German or English** (e.g. `dog in forest`, `Sonnenuntergang am Meer`, `bicycle`) — either combined with text results in **All** or exclusively via the **Image content** filter chip. Matches show the **Image content** badge.
- **Find similar photos:** Open any photo in the lightbox preview and click **Similar photos** to find visually related images across your accessible folders and Spaces.

All visual embeddings are computed 100% locally on the server CPU; no photo or search query ever leaves your server.

## Searching Inside Tasks & Notes

When you are inside **Tasks** or **Notes**, the top search bar searches directly within that app (SQLite search for Tasks; SQLite FTS5 with diacritics folding for Notes).
