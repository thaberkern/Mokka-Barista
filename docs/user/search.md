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

Matching passages appear as highlighted snippets, and image hits display a preview thumbnail. Search results are always filtered to files you have read access to.

## Searching Inside Tasks & Notes

When you are inside **Tasks** or **Notes**, the top search bar searches directly within that app (SQLite search for Tasks; SQLite FTS5 with diacritics folding for Notes).
