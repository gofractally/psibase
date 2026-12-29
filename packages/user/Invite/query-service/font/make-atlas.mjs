// Makes `atlas.bin`: the glyphs the invite preview picture is lettered with, rasterised ONCE, here, so that the
// query service carries no font engine. Manrope ExtraBold (SIL Open Font License 1.1, OFL-Manrope.txt beside
// this file), printable ASCII, 72 px, as coverage in 16 levels.
//
//   node make-atlas.mjs <manrope-latin-wght-normal.woff2> <playwright-core/index.mjs>
//
// The file (all numbers little-endian; it is this crate's own, read by src/font.rs):
//   u16 glyphs, u16 line height, u16 ascent (the baseline, from the top of the line)
//   per glyph, 10 bytes: u8 code, u8 advance, i8 left, u8 top (from the top of the line), u8 width, u8 height,
//                        u32 where its coverage begins (from the end of this table)
//   coverage: rows top to bottom, as runs: one byte each, high nibble the run's length less one, low nibble the level.
import { readFileSync, writeFileSync } from "node:fs";
const [font, playwright] = process.argv.slice(2);
const { chromium } = await import(playwright);
const SIZE = 72;
const browser = await chromium.launch();
const page = await browser.newPage();
const b64 = readFileSync(font).toString("base64");
await page.setContent(`<style>@font-face{font-family:M;src:url(data:font/woff2;base64,${b64});font-weight:200 800}</style><canvas id=c width=200 height=200></canvas><span style="font:800 ${SIZE}px M">x</span>`);
await page.evaluate(() => document.fonts.ready);
const glyphs = await page.evaluate(async (SIZE) => {
    await document.fonts.load(`800 ${SIZE}px M`);
    const c = document.getElementById("c");
    const g = c.getContext("2d", { willReadFrequently: true });
    g.font = `800 ${SIZE}px M`;
    g.textBaseline = "alphabetic";
    const all = g.measureText("Hg");
    const ascent = Math.ceil(all.fontBoundingBoxAscent), descent = Math.ceil(all.fontBoundingBoxDescent);
    const out = [];
    for (let code = 32; code < 127; code++) {
        const ch = String.fromCharCode(code);
        g.clearRect(0, 0, 200, 200);
        g.fillStyle = "#000";
        const X = 40;
        g.fillText(ch, X, ascent + 20);
        const px = g.getImageData(0, 0, 200, 200).data;
        let x0 = 200, y0 = 200, x1 = -1, y1 = -1;
        for (let y = 0; y < 200; y++) for (let x = 0; x < 200; x++) if (px[(y * 200 + x) * 4 + 3] > 8) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
        const rows = [];
        if (x1 >= 0) for (let y = y0; y <= y1; y++) { const row = []; for (let x = x0; x <= x1; x++) row.push(Math.round(px[(y * 200 + x) * 4 + 3] / 17)); rows.push(row); }
        out.push({ code, advance: Math.round(g.measureText(ch).width), left: x1 < 0 ? 0 : x0 - X, top: x1 < 0 ? 0 : y0 - 20, rows });
    }
    return { ascent, line: ascent + descent, out };
}, SIZE);
await browser.close();
const table = Buffer.alloc(6 + glyphs.out.length * 10);
table.writeUInt16LE(glyphs.out.length, 0); table.writeUInt16LE(glyphs.line, 2); table.writeUInt16LE(glyphs.ascent, 4);
const data = [];
glyphs.out.forEach((glyph, i) => {
    const at = 6 + i * 10, w = glyph.rows[0]?.length ?? 0, h = glyph.rows.length;
    table.writeUInt8(glyph.code, at); table.writeUInt8(glyph.advance, at + 1); table.writeInt8(glyph.left, at + 2); table.writeUInt8(glyph.top, at + 3);
    table.writeUInt8(w, at + 4); table.writeUInt8(h, at + 5); table.writeUInt32LE(data.length, at + 6);
    const flat = glyph.rows.flat();
    for (let j = 0; j < flat.length; ) { let n = 1; while (n < 16 && j + n < flat.length && flat[j + n] === flat[j]) n++; data.push(((n - 1) << 4) | flat[j]); j += n; }
});
const file = Buffer.concat([table, Buffer.from(data)]);
writeFileSync(new URL("./atlas.bin", import.meta.url), file);
console.log(`${glyphs.out.length} glyphs, line ${glyphs.line}, ascent ${glyphs.ascent}, ${file.length} bytes`);
