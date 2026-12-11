// Makes the installed app's icons (public/icons/*.png) from THE DOCK'S OWN MARK: the picture index.html carries as
// its `<link rel="icon">` (a house, white on #14181d). Nothing is drawn that is not in that mark. Run by hand when
// the mark changes; the results are kept in the tree, so a build needs no browser:
//
//     PLAYWRIGHT=<a directory with node_modules/playwright-core> CHROME=<a Chromium> node make-icons.mjs
//
// - icon-192, icon-512: the mark as it is (its rounded square, nothing around it).
// - maskable-192, maskable-512: the mark's ground to every edge and the house at 60 %, inside the circle a launcher
//   may cut (the inner 80 %).
// - apple-touch-icon (180): the ground to every edge (an iPhone rounds the corners itself and shows no transparency)
//   and the house at 72 %.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const { chromium } = createRequire(path.join(process.env.PLAYWRIGHT ?? here, "x.js"))("playwright-core");
const page_ = fs.readFileSync(path.join(here, "index.html"), "utf8");
const mark = decodeURIComponent(/<link rel="icon" href="data:image\/svg\+xml,([^"]+)"/.exec(page_)[1]);
const ground = /<rect[^>]*fill='(#[0-9a-f]+)'/.exec(mark)[1];
const house = mark.replace(/<rect[^>]*\/>/, "").replace(/<\/?svg[^>]*>/g, "");
const bleed = (scale) => `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'><rect width='32' height='32' fill='${ground}'/><g transform='translate(16 16) scale(${scale}) translate(-16 -16)'>${house}</g></svg>`;
const wanted = [
    ["icon-192.png", 192, mark],
    ["icon-512.png", 512, mark],
    ["maskable-192.png", 192, bleed(0.6)],
    ["maskable-512.png", 512, bleed(0.6)],
    ["apple-touch-icon.png", 180, bleed(0.72)],
];
const browser = await chromium.launch({ executablePath: process.env.CHROME, headless: true });
fs.mkdirSync(path.join(here, "public/icons"), { recursive: true });
for (const [name, size, svg] of wanted) {
    const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
    await page.setContent(`<body style="margin:0;background:transparent"><img width="${size}" height="${size}" src="data:image/svg+xml,${encodeURIComponent(svg)}">`);
    await page.locator("img").evaluate((img) => img.decode());
    await page.screenshot({ path: path.join(here, "public/icons", name), omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } });
    await page.close();
    console.log(name, size);
}
await browser.close();
