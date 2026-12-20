# Mokka Barista – Icons

Bildmarke: Kaffeetasse mit Mint-„Crema“ und Dampf auf marineblauer Kachel (Farbschema „Harbor Mint“).
Die SVG-Dateien sind die Quellen, alle Rasterdateien werden daraus erzeugt.

| Datei | Verwendung |
|---|---|
| `mokka-mark.svg` | Logo in der Seitenleiste und auf der Anmeldeseite (`ui::LOGO_SVG`), `/logo.svg` |
| `mokka-mark-small.svg` | Vereinfachte Marke für 16–48 px (ohne Untertasse, kräftigere Linien): `/favicon.svg`, `favicon.ico` |
| `mokka-mark-fullbleed.svg` | Randlos, Motiv in der Schutzzone (80 %): `apple-touch-icon.png`, `icon-192.png`, `icon-512.png` (maskable) |

**Erzeugt:** `favicon.ico` (16/32/48), `apple-touch-icon.png` (180), `icon-192.png`, `icon-512.png`.

Neu erzeugen (braucht Node und `sharp`):

```bash
SHARP_FROM=/pfad/mit/node_modules/sharp node crates/crema/assets/brand/render.mjs \
  crates/crema/assets/brand crates/crema/assets/brand /tmp/mokka-icons-preview.png
```

Die Dateien werden mit `include_bytes!`/`include_str!` in das `crema`-Binary eingebettet; nach Änderungen `crema` neu bauen.
