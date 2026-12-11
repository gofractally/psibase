// Renders the icon family as the store shows it: node sheet.mjs <icons dir> <out dir>
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";
const [dir, out] = process.argv.slice(2);
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const names = fs.readdirSync(dir).filter((n) => n.endsWith(".svg") && n !== "TEMPLATE.svg").sort();
const uri = (n) => `data:image/svg+xml;base64,${fs.readFileSync(path.join(dir, n)).toString("base64")}`;
// The store's mask: a rounded square with continuous corners (a superellipse), as a mask image.
const mask = (() => {
    const pts = [];
    for (let i = 0; i < 360; i += 3) {
        const t = (i * Math.PI) / 180, e = 2 / 5;
        const x = 50 + 50 * Math.sign(Math.cos(t)) * Math.abs(Math.cos(t)) ** e, y = 50 + 50 * Math.sign(Math.sin(t)) * Math.abs(Math.sin(t)) ** e;
        pts.push(`${x.toFixed(2)},${y.toFixed(2)}`);
    }
    return `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><polygon points='${pts.join(" ")}'/></svg>`)}")`;
})();
const sheet = (dark, sizes) => `<!doctype html><meta charset=utf-8><style>
body{margin:0;padding:32px;background:${dark ? "#0b0c0f" : "#f5f5f7"};color:${dark ? "#f5f5f7" : "#1d1d1f"};font:13px -apple-system,system-ui,sans-serif}
.row{display:flex;align-items:center;gap:28px;margin-bottom:22px}.name{width:110px}
.i{display:block;-webkit-mask:${mask} center/100% 100% no-repeat;mask:${mask} center/100% 100% no-repeat}
.w{filter:drop-shadow(0 0 .5px ${dark ? "rgba(255,255,255,.35)" : "rgba(0,0,0,.3)"}) drop-shadow(0 1px 2px rgba(0,0,0,.12))}
.grid{display:grid;grid-template-columns:repeat(5,1fr);gap:28px}.cell{text-align:center}
</style>${sizes
    ? names.map((n) => `<div class=row><span class=name>${n.replace(".svg", "")}</span>${sizes.map((s) => `<span class=w><img class=i width=${s} height=${s} src="${uri(n)}"></span>`).join("")}</div>`).join("")
    : `<div class=grid>${names.map((n) => `<div class=cell><span class=w><img class=i width=128 height=128 src="${uri(n)}"></span><div style="margin-top:8px">${n.replace(".svg", "")}</div></div>`).join("")}</div>`}`;
const browser = await chromium.launch({ executablePath: exe, headless: true });
for (const dark of [false, true]) {
    for (const [kind, sizes, width] of [["sizes", [32, 64, 128], 520], ["family", null, 900]]) {
        const page = await browser.newPage({ viewport: { width, height: 600 }, deviceScaleFactor: 2 });
        await page.setContent(sheet(dark, sizes));
        await page.screenshot({ path: path.join(out, `icons-${kind}-${dark ? "dark" : "light"}.png`), fullPage: true });
        await page.close();
    }
}
// One at 512, to look at the drawing itself.
const page = await browser.newPage({ viewport: { width: 2700, height: 1700 }, deviceScaleFactor: 1 });
await page.setContent(`<body style="margin:0;padding:20px;background:#f5f5f7;display:grid;grid-template-columns:repeat(5,512px);gap:20px">${names.map((n) => `<img width=512 height=512 src="${uri(n)}" style="-webkit-mask:${mask} center/100% 100% no-repeat">`).join("")}`);
await page.screenshot({ path: path.join(out, "icons-512.png"), fullPage: true });
await browser.close();
console.log(names.length, "icons");
