// Rendert die Icon-Rasterdateien für crema aus den SVG-Quellen.
// Aufruf (aus dem Repo-Root): SHARP_FROM=/pfad/zu/einem/projekt/mit/sharp node crates/crema/assets/brand/render.mjs crates/crema/assets/brand crates/crema/assets/brand /tmp/preview.png
// SHARP_FROM zeigt auf ein Verzeichnis, dessen node_modules `sharp` enthält (z. B. nach `npm i sharp`).
import { createRequire } from "node:module";
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const require = createRequire(path.join(process.env.SHARP_FROM ?? process.cwd(), "package.json"));
const sharp = require("sharp");

const [brandDir, outDir, previewPath] = process.argv.slice(2);
const src = (f) => readFile(path.join(brandDir, f));

async function png(file, size) {
  const svg = await src(file);
  const { width: intrinsic = size } = await sharp(svg).metadata();
  // In 4-facher Zielgröße rastern und verkleinern, damit Kanten sauber bleiben.
  return sharp(svg, { density: (72 * 4 * size) / intrinsic })
    .resize(size, size)
    .png({ compressionLevel: 9 })
    .toBuffer();
}

function ico(images) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  const entries = [];
  let offset = 6 + 16 * images.length;
  for (const { size, data } of images) {
    const e = Buffer.alloc(16);
    e.writeUInt8(size >= 256 ? 0 : size, 0);
    e.writeUInt8(size >= 256 ? 0 : size, 1);
    e.writeUInt16LE(1, 4);
    e.writeUInt16LE(32, 6);
    e.writeUInt32LE(data.length, 8);
    e.writeUInt32LE(offset, 12);
    offset += data.length;
    entries.push(e);
  }
  return Buffer.concat([header, ...entries, ...images.map((i) => i.data)]);
}

const icoImages = [];
for (const size of [16, 32, 48]) icoImages.push({ size, data: await png("mokka-mark-small.svg", size) });
await writeFile(path.join(outDir, "favicon.ico"), ico(icoImages));
await writeFile(path.join(outDir, "apple-touch-icon.png"), await png("mokka-mark-fullbleed.svg", 180));
await writeFile(path.join(outDir, "icon-192.png"), await png("mokka-mark-fullbleed.svg", 192));
await writeFile(path.join(outDir, "icon-512.png"), await png("mokka-mark-fullbleed.svg", 512));

// Vorschau: alle Größen auf hellem und dunklem Grund
const sizes = [
  ["mokka-mark-small.svg", 16], ["mokka-mark-small.svg", 32], ["mokka-mark-small.svg", 48],
  ["mokka-mark.svg", 64], ["mokka-mark.svg", 128], ["mokka-mark-fullbleed.svg", 180],
];
const pad = 24;
const width = sizes.reduce((w, [, s]) => w + s + pad, pad);
const rowH = 180 + 2 * pad;
const composites = [];
for (const [row, bg] of [[0, "#F5F7FA"], [1, "#0B2545"]]) {
  composites.push({ input: { create: { width, height: rowH, channels: 4, background: bg } }, left: 0, top: row * rowH });
  let x = pad;
  for (const [file, s] of sizes) {
    composites.push({ input: await png(file, s), left: x, top: row * rowH + pad + (180 - s) });
    x += s + pad;
  }
}
await sharp({ create: { width, height: 2 * rowH, channels: 4, background: "#ffffff" } })
  .composite(composites)
  .png()
  .toFile(previewPath);
console.log("ok", width, 2 * rowH);
