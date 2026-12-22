// THE WALK OF THE LANDING PAGE AND THE DOCS over the mock build (mock-dist/index.html), headless, opened from the
// file itself: nothing is served and no port is used.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-landing.mjs
//   EX_ENGINES=chromium,webkit   EX_FILE=<another build of the page>
//   EX_ONLY=root,early,first,fits,day,name,card,docs,chart,parts,scheme,nobody,unread,review   (only these parts, by name)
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
//   - "first": THE FIRST SCREEN HAS ONE BUTTON, WHOLE IN VIEW AS THE PAGE OPENS, in the window Home leaves the page
//     under its bar (the window less the bar's 44 px, which the mock stands without), and on a narrow window also in
//     a frame as short as a phone leaves a page between its own bars: Start trading where there are markets (and
//     on a wide window, under it, the top markets' heading and one whole row of their cards, in that same frame);
//     New market on a network whose list was answered and is empty, where it opens the sheet, with "No
//     markets" and no second button under it; Sign in for nobody signed in, whatever the list says; and while it is
//     not known who is signed in (the mock's ?session=late) the page stands as in "early", with no Sign in; and
//     where the list could not be read, Not available with its Refresh is whole in that frame: where the cards would
//     be on a wide window, directly under the pitch's sentence on a narrow one;
//   - "fits": NOTHING IS WIDER THAN THE WINDOW on the landing page, the list of all markets, the docs' contents and
//     every page of the docs: the page does not scroll sideways, no panel, table or drawing reaches past the window,
//     and nothing of the landing page or the docs is cut off at the edge of the box it is in, or behind a box's own
//     sideways scroll (every answer that folds, and every drawing's table, opened);
//     and A DRAWING IS LEGIBLE: its words are drawn at 10 px or more and none of them is outside its canvas;
//     (the landing page and the list of all markets twice: as the mock opens, and as a network draws them today)
//   - "day": WHERE NOTHING ANSWERS A MARKET'S 24 HOURS OR KEEPS A STAR (a network today: the mock's ?flags=network)
//     a card says its day's change beside the price, clear of it, in the colour of its way, and its day's volume
//     whole, with no line, no star and no room kept for one; the list has the day's two columns (on a narrow window
//     the change under the price, once), every row inside the window, no Favourites, and the new markets' tile alone;
//     and a market with no price from before today (the mock's ?candles=2) says no change at all, no arrow and no
//     percentage: its card draws none, its row's and its tile row's place is empty, its strip has a dash;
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
//   - "nobody": NOBODY SIGNED IN (the mock's ?show=signedout) sees the pitch and every section but the markets, of
//     which nothing is drawn or said, and reads the docs unasked; an address of the markets or of a market, opened
//     as it is, shows the landing page, and Sign in there leads to the place the address names; Markets pressed in
//     the bar leads into the sign-in round and back to the list (the mock's round signs the sample person in);
//   - "unread": THE LIST OF MARKETS COULD NOT BE READ (the mock's ?markets=failed): said where the cards would be as
//     "Not available" with Refresh, with no outline, no "No markets", no New market and no way into trading; the
//     same under the bar at the list's and at a market's address; Refresh pressed, the place asked for is there;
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
/** The height of Home's bar above the page's frame (Home/ui/src/dock.css `--bar-h`), which the mock stands without. */
const DOCK = 44;
/** The height of a frame as short as a phone leaves a page between its own bars: the first screen of a narrow window is measured in it too. */
const SHORT = 600;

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
/**
 * The page LOADED ANEW at an address. (An address that differs from the one shown only after `#` is a move on the
 * page that is open: what a press changed there, somebody signed in, a list read again, would still stand.)
 */
async function anew(page, query = "", place = "") {
    await page.goto("about:blank");
    await open(page, query, place);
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
        // (a box that says so with an ellipsis is not cut). A BOX THAT SCROLLS SIDEWAYS BY ITSELF hides what does not fit
        // it just the same, a table's last columns with nothing to say that they are there: no box of these pages holds
        // more than fits it. (The table of claims, `?review=1`, is the mock's own and not a page of the exchange.)
        for (const el of document.querySelectorAll("#landing *, #docs *")) {
            // (a box of one pixel is kept for a screen reader alone: nothing of it is seen)
            if (!(el instanceof HTMLElement) || el.clientWidth <= 1 || el.scrollWidth <= el.clientWidth + 1 || el.closest("#review")) continue;
            const cs = getComputedStyle(el), name = `${el.tagName.toLowerCase()}${el.id ? "#" + el.id : "." + el.className}${el.closest("figure")?.id ? " of " + el.closest("figure").id : ""}`; // prettier-ignore
            if ((cs.overflowX === "hidden" || cs.overflowX === "clip") && cs.textOverflow !== "ellipsis") wide.push(`cut off in ${name}: ${el.scrollWidth} in ${el.clientWidth}`);
            if (cs.overflowX === "auto" || cs.overflowX === "scroll") wide.push(`behind a sideways scroll in ${name}: ${el.scrollWidth} in ${el.clientWidth}`);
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

        if (part("first")) {
            // THE FIRST SCREEN is what is in the page's frame as it opens, nothing scrolled: the frame under Home's bar,
            // and of a narrow window also a frame as short as a phone leaves the page between its own bars.
            const screen = async (query, place = "") => {
                await anew(page, query, place);
                await page.waitForSelector("#pitch .acts .primary, #unlisted", { timeout: 5000 }).catch(() => undefined);
                return page.evaluate(() => {
                    const seen = (e) => e.getClientRects().length > 0;
                    const whole = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth; }; // prettier-ignore
                    const words = (s) => document.querySelector(s)?.textContent?.replace(/\s+/g, " ").trim() ?? null;
                    const outlines = [...(document.querySelector("#landing #groups[aria-busy]")?.children ?? [])].filter(seen).length;
                    return {
                        stand: [...document.querySelectorAll("#app .primary, #app .first")].filter(seen).map((b) => { const r = b.getBoundingClientRect(); return { id: b.id, says: b.textContent, is: b.tagName, off: b.getAttribute("aria-disabled"), whole: whole(b), box: [r.left, r.top, r.right, r.bottom].map(Math.round), first: b === document.querySelector("#pitch .acts").firstElementChild }; }),
                        scrolled: scrollY, high: innerHeight, section: !!document.getElementById("markets"), outlines, cards: document.querySelectorAll("#landing .card").length,
                        none: words("#landing #markets #nomarkets"), under: document.querySelectorAll("#landing #markets button").length, said: document.querySelector("#landing").innerText,
                        // (the list not read: its mark, where it stands, and whether it and its Refresh are whole in the frame)
                        mark: (() => {
                            const m = document.querySelector("#unlisted"), box = m?.getBoundingClientRect(), lead = document.querySelector("#pitch .lead")?.getBoundingClientRect(), promises = document.querySelector("#pitch .promises")?.getBoundingClientRect(); // prettier-ignore
                            if (!m || !seen(m)) return null;
                            return { says: [words("#unlisted .badge"), words("#unlisted button")], whole: whole(m) && whole(m.querySelector("button")), box: [Math.round(box.top), Math.round(box.bottom)], marks: document.querySelectorAll("#unlisted").length, inPitch: !!m.closest("#pitch"), underSentence: !!lead && !!promises && box.top >= lead.bottom - 1 && box.bottom <= promises.top + 1, heading: !!document.getElementById("markets-h") };
                        })(),
                        // (the first row of the top markets' cards, and their heading: where they stand in the frame)
                        row: (() => {
                            const boxes = [...document.querySelectorAll("#landing #markets .card")].filter(seen).map((c) => c.getBoundingClientRect()), top = Math.min(...boxes.map((r) => r.top)), first = boxes.filter((r) => r.top < top + 2); // prettier-ignore
                            const head = document.querySelector("#markets-h");
                            return { cards: first.length, top: Math.round(top), bottom: Math.round(Math.max(...first.map((r) => r.bottom))), whole: first.length > 0 && first.every((r) => r.top >= 0 && r.bottom <= innerHeight), head: !!head && whole(head) };
                        })(),
                    }; // prettier-ignore
                });
            };
            /** The one button of the first screen: which, what it says, whole in the frame with nothing scrolled, where Start trading stands. */
            const one = (s, id, says, is) => s.stand.length === 1 && s.stand[0].id === id && s.stand[0].says === says && s.stand[0].is === is && s.stand[0].whole && s.stand[0].first && s.scrolled === 0;
            for (const [frame, where] of [[height - DOCK, "under Home's bar"], ...(width <= 700 ? [[SHORT, "in a phone's short frame"]] : [])]) {
                await page.setViewportSize({ width, height: frame });
                const first = `first screen ${where}: `;

                at(first + "markets");
                let s = await screen("");
                check("the one button is Start trading, whole in view", one(s, "trade", "Start trading", "A") && s.stand[0].off === null, JSON.stringify(s.stand) + ` in ${s.high}`);
                // ON A WIDE WINDOW THE TOP MARKETS ARE ON THE FIRST SCREEN TOO: their heading and one whole row of their cards,
                // as the mock opens and as a network draws them today.
                if (width > 700)
                    for (const [name, query] of [["as the mock opens", ""], ["by their day", "flags=network"]]) {
                        s = await screen(query);
                        check(`under it the top markets' heading and one row of their cards are whole in view, ${name}`, s.row.head && s.row.whole && s.row.cards >= 2 && s.scrolled === 0, JSON.stringify(s.row) + ` in ${s.high}`);
                    }

                at(first + "a network with no market");
                s = await screen("markets=none");
                check("the one button is New market, where Start trading stands, whole in view", one(s, "firstmarket", "New market", "BUTTON"), JSON.stringify(s.stand) + ` in ${s.high}`);
                check("the markets' place says that there are none, with no second button and no outline", s.section && s.none === "No markets" && s.under === 0 && s.outlines === 0 && s.cards === 0, JSON.stringify({ none: s.none, under: s.under, outlines: s.outlines }));
                if (await press(page, "#firstmarket", "New market")) {
                    const sheet = await page.waitForSelector("#dlg h3", { timeout: 4000 }).then((h) => h.textContent(), () => null); // prettier-ignore
                    check("New market opens the sheet of a new market", sheet === "New market", String(sheet));
                }

                for (const [name, query] of [["nobody signed in", "show=signedout"], ["nobody signed in, a network with no market", "markets=none&show=signedout"], ["nobody signed in, the list not read", "markets=failed&show=signedout"]]) {
                    at(first + name);
                    s = await screen(query);
                    check("the one button is Sign in, where Start trading stands, whole in view", one(s, "signin", "Sign in", "BUTTON"), JSON.stringify(s.stand) + ` in ${s.high}`);
                    check("nothing of a market is drawn or said: no section, no outline, no card, no word of it", !s.section && s.outlines === 0 && s.cards === 0 && !/Top markets|All markets|No markets|New market|Not available/.test(s.said), JSON.stringify({ section: s.section, outlines: s.outlines, cards: s.cards }));
                }

                // THE LIST NOT READ: "Not available" with Refresh is on the first screen, whole. A wide window says it where
                // the cards would be; a narrow one directly under the pitch's sentence, before the promises, and has no
                // markets' heading with nothing under it. No button stands out, and it is said once.
                at(first + "the list not read");
                s = await screen("markets=failed");
                check("Not available and its Refresh are whole in view, with nothing scrolled, and no button stands out", !!s.mark && s.mark.says.join("|") === "Not available|Refresh" && s.mark.whole && s.mark.marks === 1 && s.stand.length === 0 && s.scrolled === 0, JSON.stringify(s.mark) + ` in ${s.high}`);
                check(width > 700 ? "it is said where the cards would be, under the markets' heading" : "it is said under the pitch's sentence, before the promises, and no markets' heading is drawn", !!s.mark && (width > 700 ? !s.mark.inPitch && s.mark.heading : s.mark.inPitch && s.mark.underSentence && !s.mark.heading), JSON.stringify(s.mark));
                if (await press(page, "#relist", "Refresh")) {
                    const came = await page.waitForSelector("#landing #markets .card", { timeout: 4000 }).then(() => true, () => false); // prettier-ignore
                    check("Refresh pressed, the markets are there and the way into trading is the one button", came && (await page.locator("#unlisted").count()) === 0 && (await page.locator("#pitch .acts #trade").count()) === 1);
                }

                at(first + "not known yet who is signed in");
                s = await screen("session=late");
                check("the way into trading stands in its place, whole in view, not to be pressed, and nothing offers Sign in", s.stand.length === 1 && s.stand[0].id === "trade" && s.stand[0].off === "true" && s.stand[0].whole && s.section && !/Sign in/.test(s.said), JSON.stringify(s.stand));
                // (the outlines of the cards are in the page, wherever the frame ends)
                check("and the cards' place is kept in outlines", s.outlines >= 1, String(s.outlines));
            }
            await page.setViewportSize({ width, height });
            await open(page);
        }

        if (part("fits")) {
            // (the three places of the markets twice: as the mock opens, and as a network draws them today, `flags=network`)
            const DAY = "flags=network";
            const places = [["the landing page", ""], ["the list of all markets", "#markets"], ["the markets as a list", "#markets&list"], ["the landing page, the markets by their day", "", DAY], ["the list of all markets by their day", "#markets", DAY], ["the markets as a list by their day", "#markets&list", DAY], ["the docs' contents", "#docs"], ...docs.map((d) => [`"${d.title}"`, "#doc=" + d.name])]; // prettier-ignore
            // (and the landing page as it stands for nobody, on a network with no market, and where the list could not be read)
            places.push(["the landing page for nobody", "", "show=signedout"], ["the landing page of a network with no market", "", "markets=none"], ["the landing page, the list not read", "", "markets=failed"], ["the list's place, the list not read", "#markets", "markets=failed"]);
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

            // A MARKET WITH NO PRICE FROM BEFORE TODAY (the mock's young markets, ?candles=2: every trade of theirs is
            // today's) has no close to compare with: NO CHANGE IS SAID of it, no arrow and no percentage, on its card, in
            // its row, in a tile's row and in its strip, where the price wears no colour of a way.
            const YOUNG = "flags=network&candles=2";
            at("day: no price from before today, the cards");
            await anew(page, YOUNG);
            await page.waitForSelector("#landing #markets .card", { timeout: 5000 }).catch(() => {});
            const young = await page.evaluate(() =>
                [...document.querySelectorAll("#landing #markets .card")].filter((c) => c.getClientRects().length).map((c) => {
                    const price = c.querySelector(".px > b")?.getBoundingClientRect(), stats = c.querySelector(".stats")?.getBoundingClientRect();
                    return { id: c.getAttribute("data-mk"), day: c.querySelectorAll(".day").length, px: c.querySelector(".px")?.innerText ?? "", price: c.querySelector(".px > b")?.textContent ?? "", gap: price && stats ? Math.round(stats.top - price.bottom) : -1 };
                }),
            );
            check("a card says its price and no change: no arrow, no percentage, no Today, and no room kept for one", young.length >= 4 && young.every((c) => c.day === 0 && /\d/.test(c.price) && !/[▲▼%—]|Today/.test(c.px) && c.gap >= 0 && c.gap < 30), JSON.stringify(young.slice(0, 3)));
            at("day: no price from before today, the list");
            await anew(page, YOUNG, "#markets&list");
            await page.waitForSelector("#mklist tr[data-mk]", { timeout: 5000 }).catch(() => {});
            const youngList = await page.evaluate(() => ({
                rows: [...document.querySelectorAll("#mklist tr[data-mk]")].slice(0, 6).map((row) => ({ id: row.getAttribute("data-mk"), change: [...row.querySelectorAll("td[data-day=change], td.pr .show-n")].map((c) => c.textContent.trim()).join("|"), price: row.querySelector("td.pr > span")?.textContent.trim() ?? "", arrows: /[▲▼]/.test(row.innerText) })),
                tiles: [...document.querySelectorAll("#tiles .trow")].filter((r) => r.getClientRects().length).map((r) => ({ parts: r.children.length, last: r.lastElementChild.textContent.trim(), wide: Math.round(r.lastElementChild.getBoundingClientRect().width), arrows: /[▲▼%]/.test(r.innerText) })),
            }));
            check("a row says its price and nothing in the day's place: no arrow, no percentage", youngList.rows.length >= 4 && youngList.rows.every((r) => r.change === "|" && /\d/.test(r.price) && !r.arrows), JSON.stringify(youngList.rows.slice(0, 3)));
            check("a tile's row keeps the change's place, empty", youngList.tiles.length > 0 && youngList.tiles.every((t) => t.parts === 3 && t.last === "" && t.wide > 0 && !t.arrows), JSON.stringify(youngList.tiles.slice(0, 3)));
            at("day: no price from before today, the strip");
            await anew(page, YOUNG, "#market=" + (young[0]?.id ?? 1));
            await page.waitForSelector("#strip #chg", { timeout: 5000 }).catch(() => {});
            const youngStrip = await page.evaluate(() => {
                const colour = (s) => { const e = document.querySelector(s); return e ? getComputedStyle(e).color : null; }; // prettier-ignore
                return { word: document.querySelector("#strip #today small")?.textContent, says: document.querySelector("#strip #chg")?.textContent, change: colour("#strip #chg"), price: colour("#strip #last"), plain: colour("#strip #feestat"), last: document.querySelector("#strip #last")?.textContent ?? "" };
            });
            check("the strip says Today with a dash, and neither it nor the price wears the colour of a way", youngStrip.word === "Today" && youngStrip.says === "—" && /\d/.test(youngStrip.last) && youngStrip.change === youngStrip.plain && youngStrip.price === youngStrip.plain, JSON.stringify(youngStrip));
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
            const VISITORS = SECTIONS.filter((id) => id !== "markets");
            const offered = () => page.evaluate(() => [...document.querySelectorAll("#app .primary, #app .first")].filter((b) => b.getClientRects().length).map((b) => b.textContent).join(","));
            await anew(page, "show=signedout");
            await page.waitForSelector("#signin", { timeout: 5000 }).catch(() => undefined);
            check("the landing page is shown", LANDING.test(await placeOf(page)));
            const there = await page.evaluate((ids) => ids.filter((id) => document.getElementById(id)?.getClientRects().length), SECTIONS);
            check("every section but the markets is there, and the markets' is not", there.join(",") === VISITORS.join(","), there.join(","));
            if (await press(page, `#how [data-door="${docs[0].name}"]`, "a door")) await untilPlace(page, new RegExp("^docs: " + docs[0].title + "$"), "a page of the docs opens");
            if (await press(page, "#brand", "the exchange's name")) await untilPlace(page, LANDING, "the name leads back");
            check("nobody was signed in on the way: the one button is still Sign in", (await offered()) === "Sign in", await offered());

            // AN ADDRESS OPENED AS IT IS starts nothing: the landing page stands there, and Sign in leads to the place it names.
            // (Had the page asked by itself, the mock's round would have signed the sample person in and the place would be shown.)
            for (const [name, place, test] of [["the list's address", "#markets", /^markets: /], ["a market's address", "#market=2", /^market: ./]]) {
                at("nobody signed in, at " + name);
                await anew(page, "show=signedout", place);
                await page.waitForSelector("#signin", { timeout: 5000 }).catch(() => undefined);
                const stands = await page.evaluate(() => ({ strip: !!document.querySelector("#strip"), cards: document.querySelectorAll("#app .card").length, hash: location.hash }));
                check("the landing page stands there with Sign in, nothing of a market drawn, the address as it was", LANDING.test(await placeOf(page)) && (await offered()) === "Sign in" && !stands.strip && stands.cards === 0 && stands.hash === place, `${await placeOf(page)}; ${await offered()}; ${JSON.stringify(stands)}`);
                if (await press(page, "#signin", "Sign in")) {
                    await untilPlace(page, test, "signed in, they are at the place the address names");
                    check("and that place is drawn", (await page.locator("#app .card, #strip #pair").count()) > 0);
                }
            }

            // MARKETS PRESSED IN THE BAR: the sign-in round, and back to the list.
            at("nobody signed in, Markets pressed");
            await anew(page, "show=signedout");
            await page.waitForSelector("#signin", { timeout: 5000 }).catch(() => undefined);
            if (await press(page, "#top nav a", "Markets, in the bar")) {
                await untilPlace(page, /^markets: /, "the press leads through the sign-in round to the list of markets");
                const list = await page.waitForSelector("#app .card", { timeout: 4000 }).then(() => true, () => false); // prettier-ignore
                check("the list is drawn, at its own address", list && (await page.evaluate(() => location.hash)) === "#markets", await page.evaluate(() => location.hash));
            }
            await open(page);
        }

        if (part("unread")) {
            const read = () =>
                page.evaluate(() => {
                    const seen = (e) => !!e && e.getClientRects().length > 0;
                    const mark = document.querySelector("#unlisted");
                    return {
                        mark: seen(mark) ? [mark.querySelector(".badge")?.textContent ?? null, mark.querySelector("button")?.textContent ?? null] : null, inMarkets: !!mark?.closest("#landing #markets"), inPitch: !!mark?.closest("#landing #pitch"), underBar: mark?.previousElementSibling?.id === "top",
                        stand: [...document.querySelectorAll("#app .primary, #app .first")].filter(seen).map((b) => b.textContent), outlines: document.querySelectorAll("#groups[aria-busy] i").length,
                        cards: document.querySelectorAll("#app .card, #app .trow").length, strip: !!document.querySelector("#strip"), said: document.querySelector("#app").innerText,
                    }; // prettier-ignore
                });
            const NOT = /No markets|New market|All markets|Start trading|Sign in|request 41|node-7/;

            at("the list not read: the landing page");
            await anew(page, "markets=failed");
            await page.waitForSelector("#unlisted", { timeout: 5000 }).catch(() => undefined);
            let u = await read();
            // (a wide window: where the cards would be; a narrow one: in the pitch, on its first screen, and then no markets' section. Part "first" measures where.)
            const wide = width > 700;
            check(`it is said ${wide ? "where the cards would be" : "in the pitch"}: Not available, with Refresh`, !!u.mark && u.mark[0] === "Not available" && u.mark[1] === "Refresh" && (wide ? u.inMarkets : u.inPitch), JSON.stringify([u.mark, u.inMarkets, u.inPitch]));
            check("and never as a network with no market: no outline, no card, no button that stands out, no word of either", u.outlines === 0 && u.cards === 0 && u.stand.length === 0 && !NOT.test(u.said), JSON.stringify({ outlines: u.outlines, cards: u.cards, stand: u.stand, said: (u.said.match(NOT) ?? [])[0] ?? "" }));
            const whole = await page.evaluate((ids) => ids.filter((id) => document.getElementById(id)?.getClientRects().length).join(","), SECTIONS);
            check("the rest of the landing page is whole", LANDING.test(await placeOf(page)) && whole === SECTIONS.filter((id) => wide || id !== "markets").join(","), `${await placeOf(page)}: ${whole}`);
            if (await press(page, "#relist", "Refresh")) {
                const came = await page.waitForSelector("#landing #markets .card", { timeout: 4000 }).then(() => true, () => false); // prettier-ignore
                u = await read();
                check("Refresh pressed, the markets are there, with the way into trading", came && u.mark === null && u.stand.join(",") === "Start trading", JSON.stringify({ mark: u.mark, stand: u.stand }));
            }

            for (const [name, place, test] of [["the list's address", "#markets", /^markets: /], ["a market's address", "#market=2", /^market: ./]]) {
                at("the list not read: " + name);
                await anew(page, "markets=failed", place);
                await page.waitForSelector("#unlisted", { timeout: 5000 }).catch(() => undefined);
                u = await read();
                check("it is said under the bar, with nothing else of a market", !!u.mark && u.mark[0] === "Not available" && u.mark[1] === "Refresh" && u.underBar && u.cards === 0 && !u.strip && !NOT.test(u.said), JSON.stringify(u));
                if (await press(page, "#relist", "Refresh")) {
                    await untilPlace(page, test, "Refresh pressed, they are at the place the address names");
                    check("and that place is drawn", (await page.waitForSelector("#app .card, #strip #pair", { timeout: 4000 }).then(() => true, () => false)) && (await page.locator("#unlisted").count()) === 0); // prettier-ignore
                }
            }
            await open(page);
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
            // (A page that drew nothing, or a step that could not be taken: the walk broke off there. That is a failure
            // of it, said where it happened, and the walks after it are still made.)
            await walk(engine, size, device).catch((e) => check("the walk goes to its end", false, String(e?.message ?? e).split("\n")[0]));
            walks++;
        }
console.log(`ex-landing: ${walks} walks, ${failures.length} failed checks of ${checks} (${((Date.now() - began) / 1000).toFixed(1)} s)`);
if (failures.length) {
    for (const f of failures) console.log("  " + f);
    process.exit(1);
}
