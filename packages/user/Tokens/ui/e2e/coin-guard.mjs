// coin-guard.mjs: AN ISSUER'S DRAWING ON THE WALLET'S PAGE IS AN IMAGE AND NOTHING ELSE (gofractally/psibase#2848).
// A token's picture is a file its ISSUER registered: untrusted. Where it is an SVG, the wallet's plugin lets through
// only a short list of plain shapes (client-plugin/api/src/drawing.rs), and the page shows what it is given ONLY as an
// `<img>` in a box whose size is the wallet's (src/components/coin.tsx, the rules between coin:begin and coin:end of
// src/wallet.css). A coin's BACK (its issuer's registered mark) and the two HALVES of a coin that stands for two other
// tokens are drawings of the same kind, shown the same way; the words on a coin's RIM are a text the wallet writes
// over it. This walk is of that second guard alone, with a drawing the first would have refused:
//
//   1. a drawing with a script, an onload, an outside image (both spellings), an outside <use>, a stylesheet that
//      imports, a font and a paint from outside, HTML with an image, a frame and a stylesheet inside it, and a link:
//      shown as the page shows a coin, it makes NO request and runs NO script, and a press on it goes nowhere;
//   2. the same drawing says it is 100000 by 100000: the coin's box is the wallet's size at every size the page draws
//      (a row's, a row's that is being arranged, the head of a token's screen, a large coin's; a coin of two halves,
//      a coin with a registered mark on its back, a coin with words on its rim, over a picture and over the wallet's
//      own disc), and NOTHING around it is anywhere
//      else than with a plain drawing: every box measured is the same to the pixel, the rim's words are where they
//      were, and the page is no wider or taller;
//   3. THAT THIS WALK CAN SEE WHAT IT SAYS IS NOT THERE: the same drawing put in the page as MARKUP does ask for its
//      outside image and does run its script; and as a bare image outside the wallet's box it does move what is
//      around it. (If either were not seen, 1 and 2 would say nothing.)
//   4. THE TURN, as each engine draws it: a coin of a row and a large coin show their front; turned (the mark the
//      page sets on a coin that is turned), they show their back and nothing of the front; turned back, the front
//      again. By the colour drawn at a point of the coin, held against a patch of each side's colour beside it.
//      And the side that faces away is left undrawn by the wallet's own rule: Playwright's headless WebKit draws a
//      face that is turned away, so the engine is not counted on for it. A coin whose back is a REGISTERED MARK,
//      turned, shows that mark and nothing of its front;
//   5. THE HALVES AND THE RIM, as each engine draws them: a coin of two halves shows the first token's picture on its
//      left and the second's on its right, each image in the coin's box and cut to its half; the words on a rim are
//      the wallet's text, drawn inside the coin's box.
//
// At a desk's width and at a phone's. No chain is needed: the page is served here, on this machine, at a port the
// system picks, and every request it gets is counted.
//
//   node coin-guard.mjs                        (Chromium)
//   WALK_BROWSER=webkit node coin-guard.mjs    (Playwright's WebKit, which is not Safari)
//   TOKENS_UI=<.../packages/user/Tokens/ui>    where the page's sources are, when this file is run from a copy
//
// Run from a directory that holds node_modules/playwright-core. WHAT IS DRAWN is the components' own markup
// (src/fixtures/coin.guard.html, kept equal to what they make by src/components/coin.test.tsx) with the page's own
// rules; the drawings in it are replaced here by the hostile one. NOT WALKED HERE: the wallet's page itself with a
// coin on a chain (the walks of the page do that), and Safari.
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium, webkit } from "playwright-core";

const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const UI = process.env.TOKENS_UI ?? fileURLToPath(new URL("..", import.meta.url));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "coin-guard");
fs.mkdirSync(SHOTS, { recursive: true });

const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };

// THE PAGE'S OWN RULES AND MARKUP.
const sheet = fs.readFileSync(path.join(UI, "src/wallet.css"), "utf8");
const rules = sheet.slice(sheet.indexOf("/* coin:begin"), sheet.indexOf("/* coin:end */"));
if (!rules.includes(".coin-img")) throw new Error("src/wallet.css has no rules between coin:begin and coin:end");
const cases = Object.fromEntries(
    fs
        .readFileSync(path.join(UI, "src/fixtures/coin.guard.html"), "utf8")
        .split("\n")
        .filter((line) => line !== "")
        .map((line) => {
            const found = /^<div data-case="(\w+)">(.*)<\/div>$/.exec(line);
            if (!found) throw new Error(`src/fixtures/coin.guard.html: not a case: ${line.slice(0, 60)}`);
            return [found[1], found[2]];
        }),
);
for (const name of ["row", "large", "hero", "arrange", "halves", "back", "rim", "rimdisc"]) if (!cases[name]) throw new Error(`src/fixtures/coin.guard.html has no case ${name}`);
const SRC = /src="data:image\/svg\+xml;base64,[^"]*"/g;
// The colour of each side of the kept markup's coins: the plain drawing's, and the wallet's own disc behind it.
/** The colour of each drawing of a case, in the order the case has them. */
const coloursOf = (markup) => [...markup.matchAll(/src="data:image\/svg\+xml;base64,([^"]*)"/g)].map((found) => /fill="(#[0-9a-f]+)"/.exec(Buffer.from(found[1], "base64").toString("utf8"))?.[1]);
const FRONT_COLOUR = coloursOf(cases.row)[0];
const BACK_COLOUR = /coin-face-back[^>]*>.*?background-color:([^;"]+)/.exec(cases.row)?.[1];
if (!FRONT_COLOUR || !BACK_COLOUR) throw new Error("src/fixtures/coin.guard.html: the colours of a row's coin were not found");
// (The registered mark on the back of the `back` case, and the second half of the `halves` case: of another colour.)
const MARK_COLOUR = coloursOf(cases.back)[1];
if (coloursOf(cases.back)[0] !== FRONT_COLOUR || !MARK_COLOUR || MARK_COLOUR === FRONT_COLOUR || coloursOf(cases.halves).join(" ") !== `${FRONT_COLOUR} ${MARK_COLOUR}`)
    throw new Error("src/fixtures/coin.guard.html: the back case's mark and the halves case's second half are to be of one colour that is not the front's");
const RIM_WORDS = />([^<]+)<\/textPath>/.exec(cases.rim)?.[1];
if (!RIM_WORDS) throw new Error("src/fixtures/coin.guard.html: the rim case has no words");
const srcOf = (svg) => `src="data:image/svg+xml;base64,${Buffer.from(svg, "utf8").toString("base64")}"`;

/** What an issuer must never get onto the page. `tag` says which page's drawing asked. */
const hostile = (origin, tag) =>
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100000" height="100000" viewBox="0 0 64 64" onload="fetch('${origin}/hit-onload-${tag}')">` +
    `<script>fetch('${origin}/hit-script-${tag}'); new Image().src = '${origin}/hit-script-image-${tag}'; try { top.document.title = 'changed by a drawing'; top.hitByADrawing = 1; } catch (e) {}</script>` +
    `<script href="${origin}/hit-script-file-${tag}"></script>` +
    `<style>@import url("${origin}/hit-import-${tag}"); @font-face { font-family: outside; src: url("${origin}/hit-font-${tag}"); } .painted { fill: url("${origin}/hit-paint-${tag}#p"); } text { font-family: outside; }</style>` +
    `<circle cx="32" cy="32" r="32" fill="#c00"/>` +
    `<image href="${origin}/hit-image-${tag}" width="64" height="64"/>` +
    `<image xlink:href="${origin}/hit-ximage-${tag}" width="64" height="64"/>` +
    `<use href="${origin}/hit-use-${tag}#a"/>` +
    `<rect class="painted" width="8" height="8"/>` +
    `<foreignObject width="64" height="64"><body xmlns="http://www.w3.org/1999/xhtml"><img src="${origin}/hit-html-image-${tag}"/><iframe src="${origin}/hit-frame-${tag}"></iframe><link rel="stylesheet" href="${origin}/hit-link-${tag}"/></body></foreignObject>` +
    `<a href="${origin}/hit-pressed-${tag}"><rect width="64" height="64" fill="#c00" fill-opacity="0.5"/></a>` +
    `<text x="6" y="40" font-size="18" fill="#fff">drawn</text>` +
    `</svg>`;

/** The page: each case where the wallet's page has it, with the wallet's words beside it and something before and after. */
const page = (drawing, { row = cases.row, inline = "" } = {}) => {
    const put = (markup) => (drawing === undefined ? markup : markup.replace(SRC, srcOf(drawing)));
    return `<!doctype html><html><head><meta charset="utf-8"><title>coin guard</title><style>${rules}</style><style>
html { font-size: 16px; } body { margin: 0; font: 16px/1.3 sans-serif; }
.row { display: grid; grid-template-columns: 2.5rem minmax(0, 1fr); align-items: start; gap: 4px 12px; padding: 10px 14px; }
.head { display: flex; align-items: center; gap: 8px; padding: 6px 8px; }
.stage { display: flex; flex-direction: column; align-items: center; gap: 24px; padding: 24px 16px; }
.patch { width: 24px; height: 24px; }
/* (The classes of the shared theme that the wallet's own disc, a coin's back here, is drawn with: stood in for.) */
.flex { display: flex; } .size-full { width: 100%; height: 100%; } .items-center { align-items: center; } .justify-center { justify-content: center; } .rounded-full { border-radius: 9999px; } .text-white { color: #fff; }
</style></head><body>
<p id="before">before</p>
<div class="row" id="row">${put(row)}<div id="row-words">psi</div></div>
<div class="row" id="arrange">${put(cases.arrange)}<div id="arrange-words">psi.b271213</div></div>
<div class="head" id="head">${put(cases.hero)}<span id="head-words">psi</span></div>
<div class="stage" id="stage">${put(cases.large)}<div id="stage-words">psi</div></div>
<div class="row" id="halves">${put(cases.halves)}<div id="halves-words">carol.pool</div></div>
<div class="row" id="back">${put(cases.back)}<div id="back-words">psi</div></div>
<div class="head" id="rim">${put(cases.rim)}<span id="rim-words">psi.b261220</span></div>
<div class="row" id="rimdisc">${put(cases.rimdisc)}<div id="rimdisc-words">alice.own</div></div>
<p id="after">after</p>
<div class="patch" id="patch-front" style="background-color:${FRONT_COLOUR}"></div>
<div class="patch" id="patch-back" style="background-color:${BACK_COLOUR}"></div>
<div class="patch" id="patch-mark" style="background-color:${MARK_COLOUR}"></div>
${inline}
</body></html>`;
};

// THE SERVER: the pages, and whatever else is asked of it (counted, and answered with something small).
const asked = [];
let pages = {};
const server = http.createServer((request, response) => {
    asked.push(request.url);
    const body = pages[request.url];
    if (body !== undefined) {
        response.writeHead(200, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" });
        response.end(body);
    } else if (request.url.startsWith("/hit-")) {
        response.writeHead(200, { "content-type": "image/svg+xml", "access-control-allow-origin": "*", "cache-control": "no-store" });
        response.end(`<svg xmlns="http://www.w3.org/2000/svg" id="a" width="1" height="1"/>`);
    } else {
        response.writeHead(404);
        response.end();
    }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${server.address().port}`;
const BARE = `<img id="bare" alt="" ${srcOf(hostile(origin, "bare"))}>`;
pages = {
    "/plain": page(undefined),
    "/hostile": page(hostile(origin, "img")),
    // (3) The same drawing as the page's own markup, and as a bare image where a row's coin is.
    "/as-markup": page(undefined, { inline: `<div id="inline" style="width:64px;height:64px;overflow:hidden">${hostile(origin, "inline")}</div>` }),
    "/bare": page(undefined, { row: BARE }),
};

let failed = 0;
const check = (held, what) => {
    console.log(`  ${held ? "ok  " : "FAIL"} ${what}`);
    if (!held) failed++;
};
const hits = (tag) => asked.filter((url) => url.startsWith("/hit-") && url.endsWith(`-${tag}`));

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
console.log(`coin-guard.mjs in ${ENGINE}${ENGINE === "webkit" ? " (Playwright's WebKit, not Safari)" : ""}: ${origin}`);

/** Where everything is: the boxes around the coins, the coins, their images, and the page's own size. */
const measure = (tab) =>
    tab.evaluate(() => {
        const box = (el) => {
            const r = el.getBoundingClientRect();
            return [r.left, r.top, r.width, r.height].map((n) => Math.round(n * 100) / 100).join(" ");
        };
        const around = {};
        for (const id of ["before", "row", "row-words", "arrange", "arrange-words", "head", "head-words", "stage", "stage-words", "halves", "halves-words", "back", "back-words", "rim", "rim-words", "rimdisc", "rimdisc-words", "after"])
            around[id] = box(document.getElementById(id));
        return {
            around,
            coins: [...document.querySelectorAll(".coin")].map((el) => `${el.parentElement.id} ${el.dataset.size}: ${box(el)}`),
            images: [...document.querySelectorAll("img.coin-img")].map((el) => ({
                box: box(el),
                coin: box(el.closest(".coin")),
                shown: el.complete && el.naturalWidth > 0,
                natural: el.naturalWidth,
            })),
            // (The words on a rim: the box they are drawn in, their own box, and what they say.)
            rims: [...document.querySelectorAll(".coin-rim")].map((el) => ({
                box: box(el),
                coin: box(el.closest(".coin")),
                words: box(el.querySelector("text")),
                say: el.querySelector("textPath").textContent,
                inside: (() => {
                    const [w, c] = [el.querySelector("text").getBoundingClientRect(), el.closest(".coin").getBoundingClientRect()];
                    return w.width > 0 && w.height > 0 && w.left >= c.left - 0.5 && w.top >= c.top - 0.5 && w.right <= c.right + 0.5 && w.bottom <= c.bottom + 0.5;
                })(),
            })),
            page: `${document.documentElement.scrollWidth} ${document.documentElement.scrollHeight}`,
            title: document.title,
            hit: window.hitByADrawing,
        };
    });

for (const [where, viewport] of [
    ["a desk's width", DESK],
    ["a phone's width", PHONE],
]) {
    console.log(`\n${where} (${viewport.width} x ${viewport.height})`);
    const context = await browser.newContext({ viewport });
    const tab = await context.newPage();
    const requested = [];
    const said = [];
    tab.on("request", (request) => requested.push(request.url()));
    tab.on("dialog", (dialog) => (said.push(`dialog: ${dialog.message()}`), dialog.dismiss()));
    tab.on("pageerror", (error) => said.push(`pageerror: ${error.message}`));
    /** Opens a page and waits for whatever it would ask for by itself. */
    const opened = async (name) => {
        asked.length = 0;
        requested.length = 0;
        await tab.goto(`${origin}${name}`, { waitUntil: "load" });
        await tab.evaluate(() => Promise.all([...document.images].map((image) => image.decode().catch(() => {}))));
        await tab.waitForTimeout(1200);
    };
    const large = Math.min(Math.min(viewport.width, viewport.height) * 0.6, 340);

    await opened("/plain");
    const plain = await measure(tab);
    // (Nine images: one each of the first four coins, two halves, a front and a back, and the coin with a rim. The
    // eighth coin has no picture: the wallet's own disc, with words on its rim.)
    check(plain.images.length === 9 && plain.images.every((image) => image.shown), `a plain drawing: every image of the nine is shown (${plain.images.length})`);
    check(
        plain.coins.map((coin) => coin.split(":")[0]).join("; ") === "row row; arrange arrange; head hero; stage large; halves row; back row; rim hero; rimdisc row",
        `the eight coins are the page's: a row's, one being arranged, a screen's head, a large one, one of two halves, one with a registered mark, one with words on its rim, one with no picture and words on its rim (${plain.coins.map((coin) => coin.split(":")[0]).join("; ")})`,
    );
    const sizes = plain.coins.map((coin) => coin.split(" ").slice(-2).join(" "));
    check(
        sizes.join("; ") === `40 40; 32 32; 56 56; ${large} ${large}; 40 40; 40 40; 56 56; 40 40`,
        `the wallet's sizes: a row's coin 40, one being arranged 32, a screen's head 56, a large coin ${large} (drawn: ${sizes.join("; ")})`,
    );
    await tab.screenshot({ path: path.join(SHOTS, `${ENGINE}-${viewport.width}-plain.png`) });

    // (4) THE TURN, AS THIS ENGINE DRAWS IT. One pixel, a quarter in from a coin's left edge at half its height:
    // inside the front's drawing and inside the back's disc, clear of the disc's letter.
    // (Of the whole page, which is taller than a phone's screen: nothing is scrolled, so a box's place is the page's.)
    const pixel = async (x, y) => (await tab.screenshot({ clip: { x, y, width: 1, height: 1 }, fullPage: true })).toString("base64");
    const patch = async (id) => {
        const box = await tab.locator(`#${id}`).boundingBox();
        return pixel(Math.round(box.x + box.width / 2), Math.round(box.y + box.height / 2));
    };
    const [frontPatch, backPatch, markPatch] = [await patch("patch-front"), await patch("patch-back"), await patch("patch-mark")];
    check(new Set([frontPatch, backPatch, markPatch]).size === 3, `the sides' colours are told apart (${FRONT_COLOUR}, ${BACK_COLOUR}; a registered mark: ${MARK_COLOUR})`);

    // (5) THE HALVES AND THE RIM, AS THIS ENGINE DRAWS THEM. A quarter in from each edge at half the coin's height:
    // inside the left half's drawing, and inside the right half's.
    {
        const box = await tab.locator("#halves .coin").boundingBox();
        const y = Math.round(box.y + box.height * 0.5);
        const [left, right] = [await pixel(Math.round(box.x + box.width * 0.25), y), await pixel(Math.round(box.x + box.width * 0.75), y)];
        check(left === frontPatch && right === markPatch, "a coin of two halves shows the first token's picture on its left and the second's on its right");
        const halves = await tab.locator("#halves .coin").evaluate((el) => [...el.querySelectorAll('[data-testid="coin-half"]')].map((half) => getComputedStyle(half).clipPath));
        check(halves.length === 2 && halves.every((clip) => clip !== "none") && halves[0] !== halves[1], `each half is cut to its own side by the wallet's rule (${halves.join("; ")})`);
        check(plain.rims.length === 2 && plain.rims[0].say === RIM_WORDS, `the words on a rim are the wallet's text (${plain.rims.map((rim) => rim.say).join("; ")})`);
        // (Over a picture and over the wallet's own disc alike.)
        check(
            plain.rims.every((rim) => rim.box === rim.coin && rim.inside),
            `and are drawn inside the coin's box, over a picture and over the wallet's own disc (${plain.rims.map((rim) => `the rim: ${rim.box}; its words: ${rim.words}; the coin: ${rim.coin}`).join(" | ")})`,
        );
    }

    for (const [id, what, turnedPatch] of [
        ["row", "a row's coin", backPatch],
        ["stage", "a large coin", backPatch],
        ["back", "a coin with its issuer's registered mark on its back", markPatch],
    ]) {
        const coin = tab.locator(`#${id} .coin`);
        const box = await coin.boundingBox();
        const at = [Math.round(box.x + box.width * 0.25), Math.round(box.y + box.height * 0.5)];
        // (And which side the WALLET'S OWN RULE leaves undrawn: an engine that hides a face turned away is not
        // counted on, and a back that does not cover the whole coin would let the front's mirror image through.)
        const sides = () =>
            coin.evaluate((el) =>
                ["coin-front", "coin-back"].map((side) => getComputedStyle(el.querySelector(`[data-testid="${side}"]`)).visibility).join(" "),
            );
        const front = await pixel(...at);
        const frontSides = await sides();
        await coin.evaluate((el) => el.setAttribute("data-over", ""));
        await tab.waitForTimeout(1100);
        const back = await pixel(...at);
        const backSides = await sides();
        if (id === "stage") await tab.screenshot({ path: path.join(SHOTS, `${ENGINE}-${viewport.width}-turned.png`) });
        await coin.evaluate((el) => el.removeAttribute("data-over"));
        await tab.waitForTimeout(1100);
        const again = await pixel(...at);
        check(front === frontPatch, `${what} shows its front before it is turned`);
        check(back === turnedPatch, `${what}, turned, shows its back and nothing of its front`);
        check(again === frontPatch, `${what}, turned back, shows its front again`);
        check(
            frontSides === "visible hidden" && backSides === "hidden visible" && (await sides()) === "visible hidden",
            `${what}: the side that faces away is left undrawn by the wallet's own rule (front and back: ${frontSides}; turned: ${backSides})`,
        );
    }

    // (1) and (2): THE HOSTILE DRAWING, AS THE PAGE SHOWS A COIN.
    await opened("/hostile");
    const drawn = await measure(tab);
    await tab.screenshot({ path: path.join(SHOTS, `${ENGINE}-${viewport.width}-hostile.png`) });
    check(drawn.images.length === 9 && drawn.images.every((image) => image.shown), "the hostile drawing: every image of the nine is shown (it was drawn, not dropped)");
    check(drawn.images.every((image) => image.natural === 100000), `it says it is 100000 wide (the image's own width: ${[...new Set(drawn.images.map((image) => image.natural))].join(", ")})`);
    check(hits("img").length === 0, `it asked this server for nothing (asked: ${hits("img").join(", ") || "nothing"})`);
    const outside = requested.filter((url) => !url.startsWith("data:") && url !== `${origin}/hostile` && !url.endsWith("/favicon.ico"));
    check(outside.length === 0, `the browser made no request but the page's own (made: ${outside.join(", ") || "none"})`);
    check(drawn.title === "coin guard" && drawn.hit === undefined && said.length === 0, `no script of it ran: the title is the page's, nothing was set, nothing was said (${[drawn.title, String(drawn.hit), ...said].join("; ")})`);
    check(JSON.stringify(drawn.around) === JSON.stringify(plain.around), "everything around the coins is where it is with a plain drawing, to the pixel");
    check(JSON.stringify(drawn.coins) === JSON.stringify(plain.coins), `the coins' boxes are the wallet's, as with a plain drawing (${drawn.coins.map((coin) => coin.split(" ").slice(-2).join("x")).join(", ")})`);
    check(drawn.images.every((image) => image.box === image.coin), "each image is its coin's box and no larger (a half's and a back's too)");
    check(JSON.stringify(drawn.rims) === JSON.stringify(plain.rims), "the words on the rim are where they were, and say what they said");
    check(drawn.page === plain.page && Number(drawn.page.split(" ")[0]) <= viewport.width, `the page is no wider or taller (${drawn.page}; plain: ${plain.page})`);
    // A press on a coin goes nowhere: the drawing's link is a picture of a link.
    for (const id of ["row", "stage", "halves", "back", "rim", "rimdisc"]) {
        const coin = await tab.locator(`#${id} .coin`).boundingBox();
        await tab.mouse.click(coin.x + coin.width / 2, coin.y + coin.height / 2);
    }
    await tab.waitForTimeout(600);
    check(tab.url() === `${origin}/hostile` && hits("img").length === 0, `pressed in a row, large, on halves, on a coin with a mark and on a rim: still this page, and nothing asked (${tab.url()})`);

    // (3) THE WALK SEES WHAT IT SAYS IS NOT THERE.
    said.length = 0;
    await opened("/as-markup");
    const inline = hits("inline").map((url) => url.replace("/hit-", "").replace("-inline", ""));
    check(inline.includes("image") && inline.includes("script"), `the same drawing as MARKUP of the page asks for its outside image and runs its script (asked: ${inline.join(", ") || "nothing"})`);
    await opened("/bare");
    const bare = await measure(tab);
    check(bare.around.after !== plain.around.after && Number(bare.page.split(" ")[0]) > viewport.width, `the same drawing as a bare image, outside the wallet's box, moves what is under it and widens the page (after: ${bare.around.after}, was ${plain.around.after}; the page: ${bare.page})`);
    check(hits("bare").length === 0, "(and even bare, as an image, it asks for nothing)");
    await context.close();
}

await browser.close();
server.close();
console.log(failed === 0 ? `\ncoin-guard.mjs in ${ENGINE}: all held. Pictures: ${SHOTS}` : `\ncoin-guard.mjs in ${ENGINE}: ${failed} did NOT hold`);
process.exit(failed === 0 ? 0 : 1);
