# Photo Stream

The **Photo Stream** is a dedicated gallery view inside **Files** designed for folders with many photos and videos (inspired by Apple Photos).

![Photo folder in dark mode](../screenshots/photos-grid-dark.jpg)

## Switching to Photo Stream

Click the **Photo Stream** icon in the file browser toolbar (next to **List** and **Grid**). Mokka Barista remembers your chosen view **per folder** in your browser (`localStorage`), so your photo folders can open in Photo Stream while document folders stay in List view.

## Justified Layout & Density

- Photos and videos are arranged in flush rows using their **original aspect ratios** — no cropping and no filenames cluttering the tiles.
- Choose from three row densities in the stream bar:
  - **Compact** (~140 px row height, `400 px` thumbnails)
  - **Medium** (~200 px row height, `600 px` thumbnails)
  - **Large** (~280 px row height, `800 px` thumbnails)
- Dimensions (`width`, `height`) and EXIF capture timestamps (`taken_at`) are cached in `boiler`, eliminating layout shift while thumbnails lazy-load via `ristretto`.

## Timeline, Day Headers & Scrubber

- Media is sorted **newest first** by EXIF `DateTimeOriginal` (falling back to the file's modification time).
- Sticky day headers (**Today**, **Yesterday**, or localized date) group photos by capture day.
- For folders spanning multiple months, a floating **Timeline Scrubber** appears on the right edge. Click any year or month marker to jump directly to that period without scrolling through intermediate pages.
- Large folders load smoothly in pages of 200 items via infinite scroll.

## Subfolders, Non-Media Files & Videos

- By default, Photo Stream shows media directly inside the current folder, with subfolders shown as compact chips at the top.
- Enable **Include subfolders** to merge photos and videos from all nested folders into one unified timeline.
- Non-media files in the same folder are hidden from the stream with a compact notice bar allowing one-click switching back to List view.
- Videos display a **Play / Video** badge on their tile.

## Lightbox & Bulk Actions

- Click any tile to open the **Lightbox preview** (`←` / `→` navigation, EXIF camera metadata, and OpenStreetMap location view).
- Hover over tiles to select multiple photos using the top-left checkbox for ZIP downloads, moving, copying, favoriting, or moving to Trash.
