// THE WALK OF THE LANDING PAGE AND THE DOCS over the mock build (mock-dist/index.html), headless, opened from the
// file itself: nothing is served and no port is used.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-landing.mjs
//   EX_ENGINES=chromium,webkit   EX_FILE=<another build of the page>
//   EX_ONLY=root,early,fits,day,name,card,docs,chart,parts,scheme,nobody,review   (only these parts, by name)
//
// ONE THING OF THE MACHINE IT RUNS ON IS TOLD TO IT, and it is not guessed: EX_PLAYWRIGHT, the node_modules folder
// that holds playwright-core. Not set, or naming nothing that is there, is said and the walk ends.
//
// IT PRESSES ONLY WHAT A PERSON CAN SEE: before a press the control is scrolled to as a person scrolls, and is then
// wholly inside the window with itself (not something lying on it) at its centre; the press is made at that point.
//
// WHAT IT HOLDS, at 1280x800 and at 390x844, on a light and on a dark device:
//   - "root": the root is the landing page and not a market; its headline is in view when it opens; one primary
//     button is on the page; every section is there;
//   - "early": UNTIL THE LIST OF MARKETS HAS COME (the mock's ?markets=late) the landing page is whole, the cards'
//     place holds the outlines of a row of cards, the way into trading stands in its place and is not to be pressed,
//     and neither it nor the list of all markets says that there is no market;
//   - "fits": NOTHING IS WIDER THAN THE WINDOW on the landing page, the list of all markets, the docs' contents and
//     every page of the docs: the page does not scroll sideways, no panel, table or drawing reaches past the window,
//     and nothing of the landing page or the docs is cut off at the edge of the box it is in;
//     and A DRAWING IS LEGIBLE: its words are drawn at 10 px or more and none of them is outside its canvas;
//     (the landing page and the list of all markets twice: as the mock opens, and as a network draws them today)
//   - "day": WHERE NOTHING ANSWERS A MARKET'S 24 HOURS OR KEEPS A STAR (a network today: the mock's ?flags=network)
//     a card says its day's change beside the price, clear of it, in the colour of its way, and its day's volume
//     whole, with no line, no star and no room kept for one; the list has the day's two columns (on a narrow window
//     the change under the price, once), every row inside the window, no Favourites, and the new markets' tile alone;
//     a tile above the list is named where it is seen, and in its rows nothing lies on anything else, there and as
//     the mock opens;
//   - "name": ONE PRESS on the exchange's name leads to the landing page from a market, from the list of all markets,
//     from the docs' contents and from a page of the docs; the browser's Back returns and Forward leads there again;
//   - "card": a card of the top markets opens its market, and Back returns to the landing page;
//   - "docs": every door of the landing page opens its page of the docs under the door's own title; the contents
//     list opens each; each page's Next leads to the page after it and the last one's to the limits;
//   - "chart": a chart's slider is pressed where a person sees it, and what is read under it is then of another
//     point than the first;
//   - "parts": an address that names a part of a page opens with that part at the top of the window;
//   - "scheme": dark and light are the person's setting: set dark on a light device the page and its drawings are
//     dark, set light on a dark device they are light, and with nothing set they are the device's;
//   - "nobody": somebody not signed in sees the landing page whole, opens a market by its card and a page of the
//     docs without being asked to sign in (the market's form still offers Sign in), and is asked by Buy on a card;
//   - "review": the mock's ?review=1 lists the claims of the place shown, and none is without a source.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const at = process.env.EX_PLAYWRIGHT;
if (!at || !fs.existsSync(at)) {
    console.error(`ex-landing: EX_PLAYWRIGHT ${at ? `names ${at}, which is not there` : "is not set"}: the node_modules folder that holds playwright-core`);
    process.exit(2);
}
const pw = createRequire(path.join(at, path.sep))("playwright-core");
const FILE = process.env.EX_FILE ?? path.join(here, "..", "mock-dist", "index.html");
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");
const ONLY = process.env.EX_ONLY ? process.env.EX_ONLY.split(",") : null;
const part = (name) => !ONLY || ONLY.includes(name);
const SIZES = [[1280, 800], [390, 844]]; // prettier-ignore
const DEVICES = ["light", "dark"];
if (!fs.existsSync(FILE)) throw new Error("no mock build: run `yarn mock` first");

const HEADLINE = "An exchange that does not pool your funds";
const SECTIONS = ["pitch", "markets", "who", "different", "how", "questions", "limits", "status"];
/** The colour a drawing gives what is yours, and the page's ground, in each scheme (docs/kit.css, ex.css). */
const LOOK = { light: { yours: "rgb(0, 143, 122)", ground: "rgb(244, 245, 247)" }, dark: { yours: "rgb(31, 166, 166)", ground: "rgb(14, 17, 22)" } };

let checks = 0;
const failures = [];
let where = "";
function check(what, ok, detail = "") {
    checks++;
    if (!ok) {
        failures.push(`${where}: ${what}${detail ? " — " + detail : ""}`);
        console.log(`  FAIL ${where}: ${what}${detail ? " — " + detail : ""}`);
    }
}

const address = (query = "", place = "") => "file://" + FILE + "?tick=off" + (query ? "&" + query : "") + place;
async function open(page, query = "", place = "") {
    await page.goto(address(query, place));
    await page.waitForSelector("#app > *", { timeout: 8000 });
}
/** Where the page is, as a person sees it. */
const placeOf = (page) =>
    page.evaluate(() => {
        const place = document.querySelector("#app")?.getAttribute("data-at") ?? (document.querySelector("#strip") ? "market" : "nothing");
        const text = (s) => document.querySelector(s)?.textContent?.replace(/\s+/g, " ").trim() ?? "";
        return place + ": " + (place === "market" ? text("#strip #pair") : place === "docs" ? text("article.doc h1") || "contents" : place === "landing" ? text("#pitch h1") : "");
    });
const untilPlace = async (page, test, what) => {
    const ok = await page.waitForFunction((src) => {
        const place = document.querySelector("#app")?.getAttribute("data-at") ?? (document.querySelector("#strip") ? "market" : "nothing");
        const text = (s) => document.querySelector(s)?.textContent?.replace(/\s+/g, " ").trim() ?? "";
        const now = place + ": " + (place === "market" ? text("#strip #pair") : place === "docs" ? text("article.doc h1") || "contents" : place === "landing" ? text("#pitch h1") : "");
        return new RegExp(src).test(now);
    }, test.source, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
    check(what, ok, ok ? "" : "the page is at " + (await placeOf(page)));
    return ok;
};
const LANDING = new RegExp("^landing: " + HEADLINE + "$");

/**
 * A PRESS ON WHAT IS SEEN. The control is scrolled to; it must then be wholly inside the window, and at its centre
 * there must be itself or something of its own. The press is made there, with the pointer.
 */
async function press(page, selector, what) {
    const el = page.locator(selector).first();
    // (a person waits for what is being drawn: the cards come with the count that orders them)
    const there = await el.waitFor({ state: "attached", timeout: 5000 }).then(() => true, () => false); // prettier-ignore
    if (!there) return check(`${what}: there to press`, false, selector), false;
    const reached = await el.scrollIntoViewIfNeeded({ timeout: 5000 }).then(() => true, () => false); // prettier-ignore
    if (!reached) return check(`${what}: to be seen by scrolling to it`, false, selector), false;
    const seen = await el.evaluate((e) => {
        const r = e.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2; // prettier-ignore
        const top = document.elementFromPoint(x, y);
        return { inside: r.width > 0 && r.height > 0 && r.left >= -0.5 && r.top >= -0.5 && r.right <= innerWidth + 0.5 && r.bottom <= innerHeight + 0.5, own: !!top && (e === top || e.contains(top)), x, y, box: [r.left, r.top, r.right, r.bottom].map(Math.round).join(" ") };
    });
    check(`${what}: wholly in the window before the press`, seen.inside, `${selector} at ${seen.box}`);
    check(`${what}: nothing lies on it`, seen.own, selector);
    if (!seen.inside || !seen.own) return false;
    await page.mouse.click(seen.x, seen.y);
    return true;
}

/** What reaches past the window, and the words of drawings that are too small or outside their canvas. */
const measure = (page) =>
    page.evaluate(() => {
        const wide = [];
        if (document.documentElement.scrollWidth > innerWidth) wide.push(`the page is ${document.documentElement.scrollWidth} wide in a window of ${innerWidth}`);
        for (const el of document.querySelectorAll("#app .panel, #app table, #app figure.fig, #app figure.fig > svg, #app .card, #app section, #app article")) {
            const r = el.getBoundingClientRect();
            // (a table inside a box that scrolls sideways by itself is that box's)
            if (r.width > 0 && (r.right > innerWidth + 0.5 || r.left < -0.5) && !el.closest(".scroll")) wide.push(`${el.tagName.toLowerCase()}${el.id ? "#" + el.id : "." + el.className} ${Math.round(r.left)}..${Math.round(r.right)}`);
        }
        // CUT OFF: a box of the landing page or the docs that hides what does not fit it sideways, and holds more than fits
        // (a box that says so with an ellipsis, or scrolls by itself, is not cut).
        for (const el of document.querySelectorAll("#landing *, #docs *")) {
            // (a box of one pixel is kept for a screen reader alone: nothing of it is seen)
            if (!(el instanceof HTMLElement) || el.clientWidth <= 1 || el.scrollWidth <= el.clientWidth + 1) continue;
            const cs = getComputedStyle(el);
            if ((cs.overflowX === "hidden" || cs.overflowX === "clip") && cs.textOverflow !== "ellipsis") wide.push(`cut off in ${el.tagName.toLowerCase()}${el.id ? "#" + el.id : "." + el.className}: ${el.scrollWidth} in ${el.clientWidth}`);
        }
        const small = [], out = []; // prettier-ignore
        for (const svg of document.querySelectorAll("#app figure.fig > svg")) {
            const box = svg.getBoundingClientRect(), scale = box.width / svg.viewBox.baseVal.width; // prettier-ignore
            for (const t of svg.querySelectorAll("text")) {
                if (!t.textContent.trim()) continue;
                const size = parseFloat(getComputedStyle(t).fontSize) * scale, r = t.getBoundingClientRect(); // prettier-ignore
                if (size < 10) small.push(`"${t.textContent}" at ${size.toFixed(1)} px in ${svg.parentElement.id}`);
                if (r.left < box.left - 1 || r.right > box.right + 1 || r.top < box.top - 1 || r.bottom > box.bottom + 1) out.push(`"${t.textContent}" in ${svg.parentElement.id}`);
            }
        }
        return { wide, small, out, drawings: document.querySelectorAll("#app figure.fig > svg").length };
    });

async function walk(engine, [width, height], device) {
    const browser = await pw[engine].launch({ headless: true });
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: device });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    const tag = `${engine} ${width}x${height} ${device}`;
    const at = (name) => (where = `${tag} [${name}]`);
    try {
        await open(page);
        const docs = await page.evaluate(() => [...document.querySelectorAll("#how [data-door]")].map((d) => ({ name: d.getAttribute("data-door"), title: d.querySelector("b").textContent })));

        if (part("root")) {
            at("root");
            check("the root is the landing page", LANDING.test(await placeOf(page)), await placeOf(page));
            check("no market's strip is on it", (await page.locator("#strip").count()) === 0);
            const head = await page.locator("#pitch h1").evaluate((e) => { const r = e.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth; }); // prettier-ignore
            check("its headline is in view as it opens", head);
            const primary = await page.evaluate(() => [...document.querySelectorAll("#app .primary")].filter((b) => b.getClientRects().length).map((b) => b.textContent));
            check("one primary button is on the page", primary.length === 1 && primary[0] === "Start trading", JSON.stringify(primary));
            const there = await page.evaluate((ids) => ids.filter((id) => document.getElementById(id)?.getClientRects().length), SECTIONS);
            check("every section is there", there.length === SECTIONS.length, there.join(","));
            check("the doors are there", docs.length > 0);
        }

        if (part("early")) {
            at("before the list of markets has come");
            await open(page, "markets=late");
            check("the landing page is there, whole", LANDING.test(await placeOf(page)) && (await page.evaluate((ids) => ids.every((id) => document.getElementById(id)?.getClientRects().length), SECTIONS)), await placeOf(page));
            const s = await page.evaluate(() => {
                const box = document.querySelector("#landing #markets #groups"), r = box?.getBoundingClientRect(), way = document.querySelector("#trade"); // prettier-ignore
                // (an outline that is SEEN as one: as wide and as high as a card may be, inside the box)
                const seen = (e) => { const b = e.getBoundingClientRect(); return b.width > 200 && b.height > 150 && b.left < r.right && b.top < r.bottom && b.bottom > r.top; }; // prettier-ignore
                return {
                    busy: box?.getAttribute("aria-busy") ?? null, high: r ? Math.round(r.height) : 0, outlines: box ? [...box.children].filter(seen).length : 0,
                    cards: document.querySelectorAll("#landing .card").length, said: /no markets/i.test(document.body.innerText),
                    way: way ? [way.textContent, way.getAttribute("aria-disabled"), way.getClientRects().length > 0, getComputedStyle(way).pointerEvents] : null,
                }; // prettier-ignore
            });
            check("the cards' place is kept: outlines of cards in a row, and no card", s.busy === "true" && s.high >= 200 && s.outlines >= 1 && s.cards === 0, JSON.stringify(s));
            check("nothing says that there is no market", !s.said);
            check("the way into trading stands in its place and is not to be pressed yet", !!s.way && s.way[0] === "Start trading" && s.way[1] === "true" && s.way[2] && s.way[3] === "none", JSON.stringify(s.way));
            const m = await measure(page);
            check("nothing is wider than the window or cut off in its box", m.wide.length === 0, m.wide.slice(0, 4).join("; "));
            await open(page, "markets=late", "#markets");
            check("the list of all markets says nothing of the markets yet", !(await page.evaluate(() => /no markets/i.test(document.body.innerText) || !!document.querySelector("#app [data-mk]"))));
            await open(page);
        }

        if (part("fits")) {
            // (the three places of the markets twice: as the mock opens, and as a network draws them today, `flags=network`)
            const DAY = "flags=network";
            const places = [["the landing page", ""], ["the list of all markets", "#markets"], ["the markets as a list", "#markets&list"], ["the landing page, the markets by their day", "", DAY], ["the list of all markets by their day", "#markets", DAY], ["the markets as a list by their day", "#markets&list", DAY], ["the docs' contents", "#docs"], ...docs.map((d) => [`"${d.title}"`, "#doc=" + d.name])]; // prettier-ignore
            for (const [name, place, query = ""] of places) {
                at("fits: " + name);
                await open(page, query, place);
                // (every answer of the page's questions that folds is opened, and every table of a chart)
                await page.evaluate(() => document.querySelectorAll("#app details").forEach((d) => (d.open = true)));
                const m = await measure(page);
                check("nothing is wider than the window or cut off in its box", m.wide.length === 0, m.wide.slice(0, 4).join("; "));
                check("the words of its drawings are 10 px or more", m.small.length === 0, m.small.slice(0, 4).join("; "));
                check("no word of a drawing is outside its canvas", m.out.length === 0, m.out.slice(0, 4).join("; "));
                if (place.startsWith("#doc=")) check("it has a drawing", m.drawings > 0);
            }
        }

        if (part("day")) {
            // WHERE NOTHING ANSWERS A MARKET'S 24 HOURS OR KEEPS A STAR (a network today: the mock's flags=network)
            at("day: the cards");
            await open(page, "flags=network");
            await page.waitForSelector("#landing #markets .card", { timeout: 5000 }).catch(() => {});
            const cards = await page.evaluate(() =>
                // (the cards that are SEEN: a narrow window has the first shelves of them)
                [...document.querySelectorAll("#landing #markets .card")].filter((c) => c.getClientRects().length).map((c) => {
                    const box = c.getBoundingClientRect(), r = (s) => c.querySelector(s)?.getBoundingClientRect(), price = r(".px > b"), unit = r(".px > em"), day = r(".day"), vol = c.querySelector(".stat[data-day=volume] b"), acts = r(".acts"), stats = r(".stats"); // prettier-ignore
                    return {
                        id: c.getAttribute("data-mk"), word: c.querySelector(".day small")?.textContent, figure: c.querySelector(".day b")?.textContent ?? "",
                        // (the day's change beside the price, clear of it and inside the card; the volume whole)
                        clear: !!price && !!unit && !!day && day.width > 0 && unit.right <= day.left + 0.5 && day.right <= box.right + 0.5 && Math.abs(day.bottom - price.bottom) < 12,
                        whole: !!vol && vol.scrollWidth <= vol.clientWidth + 1, volume: vol?.textContent ?? "",
                        // (no room is kept for a line: the figures stand right under the price)
                        gap: price && stats ? Math.round(stats.top - price.bottom) : -1, under: !!acts && !!stats && acts.top >= stats.bottom - 0.5,
                        none: c.querySelectorAll(".sparkbox, .spark, .star, .chg").length, colour: getComputedStyle(c.querySelector(".day b") ?? c).color, ink: getComputedStyle(c.querySelector(".px > b") ?? c).color,
                    };
                }),
            );
            check("the cards are there", cards.length >= 4, String(cards.length));
            // (up and down are said by the arrow and the sign, and by a colour as well: one for each way, neither the price's)
            const ups = new Set(cards.filter((c) => c.figure.startsWith("▲")).map((c) => c.colour)), downs = new Set(cards.filter((c) => c.figure.startsWith("▼")).map((c) => c.colour)); // prettier-ignore
            check("a change up is of one colour and a change down of another, neither the colour of the price", ups.size === 1 && downs.size === 1 && [...ups][0] !== [...downs][0] && cards.every((c) => c.colour !== c.ink), JSON.stringify([[...ups], [...downs], cards[0]?.ink]));
            for (const c of cards) {
                where = `${tag} [day: the card of market ${c.id}]`;
                check("it says its day's change, an arrow and a sign with it", c.word === "Today" && /^(▲ \+|▼ -)\d+\.\d\d%$/.test(c.figure), JSON.stringify([c.word, c.figure]));
                check("the change stands beside the price, clear of it and inside the card", c.clear, JSON.stringify(c));
                check("the day's volume is written whole, short as the pool beside it", c.whole && /^[\d.,]+[KMB]? \S/.test(c.volume), c.volume);
                check("no line, no star and no place kept for one", c.none === 0 && c.gap >= 0 && c.gap < 30 && c.under, JSON.stringify([c.none, c.gap, c.under]));
            }
            // THE TILES above the list of all markets, as the mock opens and by the day: a tile is named, and in a row
            // the name, the figure and the change stand clear of each other inside the row
            for (const [name, query] of [["as the mock opens", ""], ["by the day", "flags=network"]]) {
                at("day: the tiles " + name);
                await open(page, query, "#markets");
                await page.waitForSelector("#tiles .trow", { timeout: 5000 }).catch(() => {});
                const tiles = await page.evaluate(() => {
                    const seen = (e) => !!e && e.getClientRects().length > 0, text = (e) => e?.textContent.replace(/\s+/g, " ").trim() ?? ""; // prettier-ignore
                    return [...document.querySelectorAll("#tiles .tile")].filter(seen).map((t) => {
                        const head = t.querySelector(".phead h2"), picked = document.querySelector("#tilepick button[aria-pressed=true]"); // prettier-ignore
                        const rows = [...t.querySelectorAll(".trow")].map((row) => {
                            const box = row.getBoundingClientRect(), parts = [...row.children].map((c) => c.getBoundingClientRect()); // prettier-ignore
                            const figure = row.querySelector(".val");
                            return { id: row.getAttribute("data-mk"), parts: parts.length, clear: parts.every((p, i) => p.width > 0 && p.left >= box.left - 0.5 && p.right <= box.right + 0.5 && (i === 0 || parts[i - 1].right <= p.left + 0.5)), whole: !!figure && figure.scrollWidth <= figure.clientWidth + 1 };
                        });
                        return { tile: t.getAttribute("data-tile"), named: seen(head) ? text(head) : seen(picked) ? text(picked) : "", rows };
                    });
                });
                check("a tile is there", tiles.length >= 1, String(tiles.length));
                for (const t of tiles) {
                    check(`the tile "${t.tile}" is named where a person sees it`, t.named === { movers: "Top movers", traded: "Most traded", fresh: "New" }[t.tile], JSON.stringify(t.named));
                    const bad = t.rows.filter((r) => r.parts !== 3 || !r.clear || !r.whole);
                    check(`in the rows of "${t.tile}" the name, the figure and the change stand clear of each other, the figure whole`, t.rows.length > 0 && bad.length === 0, JSON.stringify(bad.slice(0, 2)));
                }
            }
            at("day: the list");
            await open(page, "flags=network", "#markets&list");
            await page.waitForSelector("#mklist tr[data-mk]", { timeout: 5000 }).catch(() => {});
            const list = await page.evaluate(() => {
                const seen = (e) => e.getClientRects().length > 0, text = (e) => e.textContent.replace(/\s+/g, " ").trim(); // prettier-ignore
                const rows = [...document.querySelectorAll("#mklist tr[data-mk]")].slice(0, 6).map((row) => {
                    // (what of the row's day is SEEN: on a narrow window the change stands under the price)
                    const cells = [...row.querySelectorAll("td")].filter(seen), changes = [...row.querySelectorAll("td[data-day=change] b, td.pr .show-n b")].filter(seen); // prettier-ignore
                    return { id: row.getAttribute("data-mk"), changes: changes.map(text), inside: cells.every((c) => { const r = c.getBoundingClientRect(); return r.left >= -0.5 && r.right <= innerWidth + 0.5; }), price: (() => { const p = row.querySelector("td.pr > span"); return !!p && p.scrollWidth <= p.clientWidth + 1 && p.getBoundingClientRect().right <= innerWidth + 0.5; })() };
                });
                return { heads: [...document.querySelectorAll("#mklist thead th")].filter(seen).map(text).filter(Boolean), rows, none: document.querySelectorAll("#allmarkets .spark, #allmarkets .star, #allmarkets .chg").length, tabs: [...document.querySelectorAll("#hometabs button")].map(text), tiles: [...document.querySelectorAll("#tiles .tile")].filter(seen).map((t) => t.getAttribute("data-tile")) };
            });
            const narrow = width <= 700;
            check("its columns are the market, the price and (on a wide window) the day's change and volume, the pool and the fee", JSON.stringify(list.heads) === JSON.stringify(narrow ? ["Market", "Price"] : ["#", "Market", "Price", "Today", "Volume", "Pool", "Fee"]), JSON.stringify(list.heads));
            check("no line, no star, no change of 24 hours, no Favourites; the tiles are the new markets alone", list.none === 0 && !list.tabs.some((t) => /Favourites/.test(t)) && JSON.stringify(list.tiles) === '["fresh"]', JSON.stringify([list.none, list.tabs, list.tiles]));
            check("the rows are there", list.rows.length >= 4, String(list.rows.length));
            for (const r of list.rows) {
                where = `${tag} [day: the row of market ${r.id}]`;
                check("its day's change is seen once, an arrow and a sign with it", r.changes.length === 1 && /^(▲ \+|▼ -)\d+\.\d\d%$/.test(r.changes[0]), JSON.stringify(r.changes));
                check("the row is inside the window and its price is whole", r.inside && r.price, JSON.stringify(r));
            }
            await open(page);
        }

        if (part("name")) {
            for (const [name, place, was] of [["a market", "#market=3", /^market: ./], ["the list of all markets", "#markets", /^markets: /], ["the docs' contents", "#docs", /^docs: contents$/], ["a page of the docs", "#doc=" + docs[0].name, new RegExp("^docs: " + docs[0].title + "$")]]) {
                at("name: from " + name);
                await open(page, "", place);
                if (!(await untilPlace(page, was, "the place opens by its address"))) continue;
                const before = await placeOf(page);
                if (!(await press(page, "#brand", "the exchange's name"))) continue;
                await untilPlace(page, LANDING, "one press on the name leads to the landing page");
                check("the address says the landing page", (await page.evaluate(() => location.hash)) === "#home");
                await page.goBack();
                await untilPlace(page, was, "Back returns to where the press was made");
                check("Back shows the same place", (await placeOf(page)) === before, await placeOf(page));
                await page.goForward();
                await untilPlace(page, LANDING, "Forward leads to the landing page again");
            } // prettier-ignore
        }

        if (part("card")) {
            at("card");
            await open(page);
            const id = await page.locator("#landing #markets .card").first().getAttribute("data-mk");
            if (await press(page, `#landing #markets .card[data-mk="${id}"] .open`, "a card of the top markets")) {
                await untilPlace(page, /^market: ./, "the card opens a market");
                check("the market is the card's", (await page.evaluate(() => location.hash)) === "#market=" + id);
                await page.goBack();
                await untilPlace(page, LANDING, "Back returns to the landing page");
            }
            await open(page);
            if (await press(page, "#trade", "Start trading")) await untilPlace(page, /^market: ./, "the one primary button leads into a market");
        }

        if (part("docs")) {
            for (const d of docs) {
                at("docs: the door of " + d.name);
                await open(page);
                if (!(await press(page, `#how [data-door="${d.name}"]`, "the door"))) continue;
                await untilPlace(page, new RegExp("^docs: " + d.title + "$"), "the door opens its page, under the door's title");
                const top = await page.evaluate(() => scrollY);
                check("the page is read from its top", top === 0, String(top));
            }
            at("docs: contents");
            await open(page, "", "#docs");
            const listed = await page.evaluate(() => [...document.querySelectorAll("#doclist a")].map((a) => a.textContent));
            check("the contents list has every page, in the doors' order", JSON.stringify(listed) === JSON.stringify(docs.map((d) => d.title)), listed.join(" | "));
            if (await press(page, "#doclist a", "the first entry of the contents")) await untilPlace(page, new RegExp("^docs: " + docs[0].title + "$"), "the entry opens its page");
            // from the first page, Next by Next, to the limits on the landing page
            for (let i = 0; i < docs.length; i++) {
                at("docs: Next of " + docs[i].name);
                if (!(await press(page, "article.doc .next a", "Next"))) break;
                if (i + 1 < docs.length) await untilPlace(page, new RegExp("^docs: " + docs[i + 1].title + "$"), "Next leads to the page after it");
                else {
                    await untilPlace(page, LANDING, "the last page's Next leads to the landing page");
                    const y = await page.locator("#limits").evaluate((e) => e.getBoundingClientRect().top);
                    check("at its limits", y >= -1 && y < height / 2, String(Math.round(y)));
                }
            }
        }

        if (part("chart")) {
            for (const d of docs) {
                at("chart: " + d.name);
                await open(page, "", "#doc=" + d.name);
                const sliders = await page.locator("article.doc figure.fig .reader input").count();
                for (let i = 0; i < sliders; i++) {
                    const fig = page.locator("article.doc figure.fig:has(.reader)").nth(i), id = await fig.getAttribute("id"); // prettier-ignore
                    const said = () => fig.locator("output").textContent();
                    const first = await said();
                    check(`${id}: something is read before any press`, !!first && first.trim().length > 20, String(first));
                    const slider = fig.locator(".reader input");
                    await slider.scrollIntoViewIfNeeded();
                    const seen = await slider.evaluate((e) => { const r = e.getBoundingClientRect(); return { ok: r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth, x: r.left + r.width * 0.75, y: r.top + r.height / 2 }; }); // prettier-ignore
                    check(`${id}: the slider is wholly in the window`, seen.ok);
                    await page.mouse.click(seen.x, seen.y);
                    const moved = await page.waitForFunction(([sel, was]) => document.querySelector(sel)?.textContent !== was, [`#${id} output`, first], { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                    check(`${id}: a press on the slider reads another point`, moved, String(await said()));
                }
            }
        }

        if (part("parts")) {
            for (const [name, place, sel] of [["the landing page's limits", "#home&at=limits", "#limits"], ["the status box", "#home&at=status", "#status"], ["a part of a page of the docs", `#doc=${docs[0].name}&at=fine`, "#fine"]]) {
                at("parts: " + name);
                await open(page, "", place);
                const y = await page.locator(sel).evaluate((e) => e.getBoundingClientRect().top).catch(() => null);
                const end = await page.evaluate(() => Math.abs(document.documentElement.scrollHeight - innerHeight - scrollY) < 2);
                // (at the top of the window, or as near it as the page's end lets it come)
                check("the part named is at the top of the window", y !== null && y >= -1 && (y < 60 || end), String(y));
            } // prettier-ignore
        }

        if (part("scheme")) {
            const other = device === "light" ? "dark" : "light";
            const look = () => page.evaluate(() => ({ set: document.documentElement.getAttribute("data-scheme"), ground: getComputedStyle(document.body).backgroundColor, yours: getComputedStyle(document.querySelector("figure.fig .who-you .side")).fill }));
            for (const [name, query, want, set] of [["nothing set", "", device, null], ["set " + other, "scheme=" + other, other, other], ["set " + device, "scheme=" + device, device, device]]) {
                at(`scheme: ${name} on a ${device} device`);
                await open(page, query, "#doc=" + docs[0].name);
                const l = await look();
                check("the setting is on the page", l.set === set, String(l.set));
                check("the page's ground is that scheme's", l.ground === LOOK[want].ground, l.ground);
                check("a drawing's colours are that scheme's", l.yours === LOOK[want].yours, l.yours);
                await open(page, query);
                const ground = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
                check("the landing page's ground is that scheme's", ground === LOOK[want].ground, ground);
            }
        }

        if (part("nobody")) {
            at("nobody signed in");
            await open(page, "show=signedout");
            check("the landing page is shown", LANDING.test(await placeOf(page)));
            const there = await page.evaluate((ids) => ids.filter((id) => document.getElementById(id)?.getClientRects().length), SECTIONS);
            check("every section is there", there.length === SECTIONS.length, there.join(","));
            if (await press(page, `#how [data-door="${docs[0].name}"]`, "a door")) await untilPlace(page, new RegExp("^docs: " + docs[0].title + "$"), "a page of the docs opens");
            if (await press(page, "#brand", "the exchange's name")) await untilPlace(page, LANDING, "the name leads back");
            if (await press(page, "#landing #markets .card .open", "a card")) {
                await untilPlace(page, /^market: ./, "a market opens by its card");
                // (not asked: nobody is signed in still, so the market's form offers it)
                const offer = await page.locator("#go").first().textContent().catch(() => null);
                check("nobody was signed in on the way: the market's form offers Sign in", offer === "Sign in", String(offer));
                // (Back: the address still says who is shown; a load anew would say it again)
                await page.goBack();
                await untilPlace(page, LANDING, "Back returns to the landing page");
            }
            if (await press(page, "#landing #markets .card [data-buy]", "Buy on a card")) {
                await untilPlace(page, /^market: ./, "Buy opens the market");
                const side = await page.evaluate(() => location.hash);
                check("with the form on Buy", /&side=buy$/.test(side), side);
                // (the mock's Home signs the sample person in when it is asked)
                const ok = await page.waitForFunction(() => document.querySelector("#go") && document.querySelector("#go").textContent !== "Sign in", null, { timeout: 4000 }).then(() => true, () => false); // prettier-ignore
                check("Buy asked for somebody to be signed in", ok);
            }
        }

        if (part("review")) {
            for (const [name, place] of [["the landing page", ""], ...docs.map((d) => [`"${d.title}"`, "#doc=" + d.name])]) {
                at("review: " + name);
                await open(page, "review=1", place);
                const rows = await page.evaluate(() => [...document.querySelectorAll("#review tbody tr")].map((r) => [r.children[0].textContent, r.getAttribute("data-source")]));
                check("the claims of the place are listed", rows.length > 5, String(rows.length));
                check("none is without a source", rows.every((r) => r[1] === "yes"), rows.filter((r) => r[1] !== "yes").map((r) => r[0]).join(","));
                await open(page, "", place);
                check("without ?review=1 there is no such table", (await page.locator("#review").count()) === 0);
            } // prettier-ignore
        }

        where = tag;
        check("the page said no error", errors.length === 0, errors.slice(0, 3).join(" | "));
    } finally {
        await browser.close();
    }
}

const began = Date.now();
let walks = 0;
for (const engine of ENGINES)
    for (const size of SIZES)
        for (const device of DEVICES) {
            console.log(`${engine} ${size.join("x")} ${device}`);
            await walk(engine, size, device);
            walks++;
        }
console.log(`ex-landing: ${walks} walks, ${failures.length} failed checks of ${checks} (${((Date.now() - began) / 1000).toFixed(1)} s)`);
if (failures.length) {
    for (const f of failures) console.log("  " + f);
    process.exit(1);
}
