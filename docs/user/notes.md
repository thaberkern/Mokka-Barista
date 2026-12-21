# Notes App

Open **Notes** (`/notes`) from the **3×3 App Switcher** in the header bar (or install it as a standalone iOS Home Screen app with its own Harbor-Mint notebook icon).

Notes are stored as real Markdown (`.md`) files on the server, **completely separated from Files (Drive)** — they do not appear in WebDAV or desktop sync unless you explicitly export a copy.

## 3-Column Layout

- **Left Sidebar:** Smart views (**All Notes**, **Pinned**, **Shared with me**, **Recently Deleted**), flat **Folders** (create, share, delete), and clickable **Tags** with counts.
- **Middle Column:** Searchable list of notes showing title (derived from the first non-empty line), 2-line preview, last modified date, pin badge, and tags. Pinned notes always stay at the top.
- **Right Pane:** Full Markdown editor and live preview. On mobile screens and iOS (< 900 px), columns stack cleanly with a back button.

## Markdown Editor, Checklists & Images

- **View Modes:** Switch anytime between **Preview**, **Edit**, and **Split** (side-by-side).
- **Formatting Toolbar:** Quick buttons for H1, H2, Bold, Italic, Bullet List, Checklist, Inline Code, Link, and Image upload.
- **Interactive Checklists:** Click any checkbox (`- [ ]` ↔ `- [x]`) directly in Preview or Split mode to toggle it in the Markdown source and trigger autosave.
- **Inline Tags:** Write `#tag` anywhere outside code blocks and Mokka Barista automatically indexes it as a clickable tag in the sidebar.
- **Embedding Images:** Paste an image (`Ctrl/⌘+V`), drag and drop an image onto the editor, or click **Img** in the toolbar. PNG, JPEG, WebP, and GIF images up to 10 MB are uploaded securely and inserted as `![alt](/api/notes/assets/{id})`.

## Autosave & Conflict Protection

Edits save automatically after a short debounce pause with a live **Saving… / Saved** indicator. Every save checks the note's version number (optimistic locking). If the same note was modified on another device or by a collaborator in the meantime, a conflict banner lets you **Reload** or **Save as copy** so no work is silently overwritten.

## Full-Text Search, Sharing, Trash & Export

- **Search:** Use the top search bar inside Notes for fast SQLite FTS5 full-text search across titles, Markdown bodies, and tags (with umlaut/diacritic folding).
- **Sharing:** Share individual notes or entire folders with users and groups (`read` or `write`). Embedded images are protected by the same note permissions.
- **Recently Deleted:** Deleted notes remain recoverable for **30 days** before automatic permanent cleanup (or restore / delete forever manually).
- **Export:** Click **Download .md** to save locally, or **Export to Files** to save a `.md` copy directly into any writable Drive folder.
