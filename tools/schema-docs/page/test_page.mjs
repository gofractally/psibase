// Test of the reference page, in a real browser, from disk (file://).
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> \
//     node tools/schema-docs/page/test_page.mjs [--dir <built page dir>]
//
// Chromium is taken from CHROME, else from ~/Library/Caches/ms-playwright (the
// way packages/user/*/e2e/*.mjs do it). Nothing is installed or downloaded.
// Without playwright-core the model alone is checked, and the run says so and
// exits 2: the browser assertions were not made.
import { createRequire } from "node:module";
import path from "node:path";
import os from "node:os";
import fs from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const argDir = process.argv.indexOf("--dir");
const dir = path.resolve(argDir > 0 ? process.argv[argDir + 1] : here);
const model = JSON.parse(fs.readFileSync(path.join(dir, "tokens.docs.json"), "utf8"));
const byId = new Map(model.members.map((m) => [m.id, m]));

// a change of the fragment is handled in a later task: let it run
const settle = (p) => p.evaluate(() => new Promise((r) => setTimeout(r, 60)));
let failed = 0;
function check(name, ok, detail) {
    if (ok) console.log(`ok   ${name}`);
    else { failed++; console.log(`FAIL ${name}${detail ? "\n     " + String(detail).slice(0, 1500) : ""}`); }
}

// ---- the model alone -------------------------------------------------------
{
    const ids = new Set(model.members.map((m) => m.id));
    check("model: ids are unique", ids.size === model.members.length);
    const grouped = new Set(model.groups.flatMap((g) => g.members));
    check("model: every member is in a group", model.members.every((m) => grouped.has(m.id)),
        model.members.filter((m) => !grouped.has(m.id)).map((m) => m.id).join(" "));
    const t = byId.get("action-transfer"), ev = byId.get("ui-event-Transferred");
    check("model: transfer emits Transferred, and Transferred is emitted by transfer",
        !!t && !!ev && (t.emits || []).includes(ev.id) && (ev.emittedBy || []).includes(t.id));
    const oneWay = [];
    for (const m of model.members) for (const e of m.emits || []) if (!(byId.get(e)?.emittedBy || []).includes(m.id)) oneWay.push(`${m.id}->${e}`);
    check("model: every Emits has its Emitted by", oneWay.length === 0, oneWay.join(" "));
    const untypedModel = [];
    for (const m of model.members) {
        if (!/^(action|query-field|query-action|plugin-method|plugin-event|ui-event|history-event|merkle-event|table|type)$/.test(m.kind)) continue;
        for (const r of (m.args || []).concat(m.fields || [])) if (!r.const && !(r.types && r.types.length === r.names.length && r.types.every(Boolean))) untypedModel.push(m.id + "." + r.names.join("/"));
    }
    check("model: every argument and field has a type for each of its names", untypedModel.length === 0, untypedModel.slice(0, 40).join(" "));
    check("model: the declared schema was joined", Array.isArray(model.declaredFrom) && model.declaredFrom.length >= 3 && Array.isArray(model.mismatches));
    const noBrief = model.members.filter((m) => /^(action|query-field|plugin-method|plugin-event|ui-event)$/.test(m.kind) && !m.brief);
    check("model: every action, event, query field and plugin method has a brief", noBrief.length === 0, noBrief.map((m) => m.id).join(" "));
}

// ---- the page --------------------------------------------------------------
let pw = null;
for (const base of [process.env.PLAYWRIGHT_CORE, process.cwd(), here].filter(Boolean)) {
    try { pw = createRequire(path.join(base, "/"))("playwright-core"); break; } catch { /* next */ }
}
if (!pw) {
    console.log("NO BROWSER: playwright-core was not found (set PLAYWRIGHT_CORE). Only the model was checked.");
    process.exit(failed ? 1 : 2);
}
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
    "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await pw.chromium.launch(fs.existsSync(exe) ? { executablePath: exe } : {});
const timer = setTimeout(() => { console.log("FAIL time limit (120 s)"); process.exit(1); }, 120000);
try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await context.newPage();
    const requests = [], errors = [];
    page.on("request", (r) => requests.push(r.url()));
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    const url = pathToFileURL(path.join(dir, "index.html")).href;
    await page.goto(url);
    await page.waitForSelector("#tab-overview:not([hidden])");

    // every member has a row in a summary table, inside its own tab
    const rows = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll(".group > .m")].map((n) =>
        [n.id, { tab: n.closest(".tab").id, row: !!n.querySelector(":scope > .row"), text: n.querySelector(":scope > .row").textContent.length }])));
    const missing = model.members.filter((m) => !rows[m.id] || !rows[m.id].row || rows[m.id].tab !== "tab-" + m.face || rows[m.id].text < 2);
    check(`page: each of the ${model.members.length} members has a row in a summary table of its tab`, missing.length === 0,
        missing.map((m) => m.id).join(" "));

    // collapsed by default (but for the groups the model marks open)
    const openGroups = new Set(model.groups.filter((g) => g.open).flatMap((g) => g.members));
    const openAtStart = await page.evaluate(() => [...document.querySelectorAll(".m.open")].map((n) => n.id));
    check("page: members are collapsed at first", openAtStart.every((i) => openGroups.has(i)), openAtStart.filter((i) => !openGroups.has(i)).join(" "));

    // a click on a row expands its detail in place; a second click folds it
    await page.goto(url + "#tab-transactions");
    await page.click("#action-setOffer > .row .brief");
    const opened = await page.evaluate(() => {
        const n = document.getElementById("action-setOffer"), d = n.querySelector(".detail");
        return { vis: !d.hidden && d.offsetHeight > 40, text: d.textContent, expanded: n.querySelector(".row").getAttribute("aria-expanded"), hash: location.hash };
    });
    check("page: a row click expands that member's detail in place", opened.vis && opened.expanded === "true" && /Refused when/i.test(opened.text) && opened.hash === "#action-setOffer", JSON.stringify(opened).slice(0, 300));
    await page.click("#action-setOffer > .row .brief");
    check("page: a second click folds it", await page.evaluate(() => document.querySelector("#action-setOffer > .detail").hidden));

    // every member's detail can be drawn, and says something
    const empty = await page.evaluate(() => {
        const bad = [];
        for (const n of document.querySelectorAll(".group > .m")) {
            if (!n.classList.contains("open")) n.querySelector(":scope > .row").click();
            const d = n.querySelector(":scope > .detail");
            if (d.hidden || d.textContent.trim().length < 20) bad.push(n.id);
        }
        return bad;
    });
    check("page: every member expands to a detail with words in it", empty.length === 0, empty.join(" "));

    // every field and argument has its type: declared in the built package, joined by name
    const TYPED = /^(action|query-field|query-action|plugin-method|plugin-event|ui-event|history-event|merkle-event|table|type)$/;
    const untyped = await page.evaluate((typed) => {
        const bad = [];
        let rows = 0, tables = 0;
        for (const n of document.querySelectorAll(".group > .m")) {
            if (!new RegExp(typed).test(n.dataset.kind)) continue;
            for (const t of n.querySelectorAll(":scope > .detail table.ft")) {
                const heads = [...t.querySelectorAll("thead th")].map((th) => th.textContent);
                if (heads[0] === "Constant") continue;       // constants have a value, not a type
                tables++;
                const col = heads.indexOf("Type");
                for (const tr of t.querySelectorAll("tbody tr")) {
                    rows++;
                    const cell = tr.querySelector("td.ty");
                    if (col < 0 || !cell || !(cell.querySelector("code")?.textContent.trim())) bad.push(n.id + "." + tr.querySelector("td").textContent);
                }
            }
        }
        return { bad, rows, tables };
    }, TYPED.source);
    check(`page: each of ${untyped.rows} field and argument rows (${untyped.tables} tables) has a type`, untyped.rows > 900 && untyped.bad.length === 0,
        `${untyped.bad.length} without: ` + untyped.bad.slice(0, 40).join(" "));
    const two = await page.evaluate(() => [...document.querySelectorAll("#table-TokenTable .detail table.ft tbody tr")]
        .filter((tr) => /^volume_(hi|lo)$/.test(tr.querySelector("td").textContent)).map((tr) => tr.querySelector("td.ty")?.textContent.trim()));
    check("page: TokenTable shows volume_hi and volume_lo each with its type (u64)", two.length === 2 && two.every((t) => t === "u64"), JSON.stringify(two));
    const typeLink = await page.evaluate(() => !!document.querySelector('#table-TokenTable .detail table.ft td.ty a.ref.t[href="#type-AccountNumber"]'));
    check("page: a named type in a Type cell is a link to its definition", typeLink);

    // with everything drawn: every link in the page resolves to an element
    const links = await page.evaluate(() => {
        const bad = [], all = document.querySelectorAll('a[href^="#"]');
        for (const a of all) {
            const id = decodeURIComponent(a.getAttribute("href").slice(1));
            if (!id || !document.getElementById(id)) bad.push(a.getAttribute("href") + " in " + (a.closest(".m")?.id ?? a.closest("section,aside,nav")?.id));
        }
        return { n: all.length, bad };
    });
    check(`page: every one of ${links.n} links resolves to an element`, links.n > 2000 && links.bad.length === 0, links.bad.slice(0, 20).join("; "));

    // a URL with a fragment opens the right tab, expands the member and brings it into view
    const p2 = await context.newPage();
    p2.on("request", (r) => requests.push(r.url()));
    await p2.goto(url + "#action-transfer");
    const frag = await p2.evaluate(() => {
        const n = document.getElementById("action-transfer"), r = n.getBoundingClientRect();
        return { tab: !document.getElementById("tab-transactions").hidden, others: [...document.querySelectorAll(".tab:not([hidden])")].length,
            open: n.classList.contains("open"), detail: n.querySelector(".detail").textContent.includes("amount must be more than zero"),
            top: r.top, sel: document.querySelector('#tabs [aria-selected="true"]').textContent };
    });
    check("page: #action-transfer opens Transactions, expands transfer and scrolls to it",
        frag.tab && frag.others === 1 && frag.open && frag.detail && frag.top >= 0 && frag.top < 400 && frag.sel === "Transactions", JSON.stringify(frag));

    // a type link goes to the type's definition, in another tab; back and forward work
    await p2.click('#action-transfer .detail a.ref.t[href="#type-Address"]');
    await settle(p2);
    const atType = await p2.evaluate(() => ({ hash: location.hash, open: document.getElementById("type-Address").classList.contains("open"),
        vis: document.getElementById("type-Address").getBoundingClientRect().top < 500 }));
    check("page: a type name is a link to its definition, which opens", atType.hash === "#type-Address" && atType.open && atType.vis, JSON.stringify(atType));
    await p2.click('#tabs a[href="#tab-queries"]');
    await settle(p2);
    const atQueries = await p2.evaluate(() => !document.getElementById("tab-queries").hidden);
    await p2.goBack(); await settle(p2);
    const back1 = await p2.evaluate(() => location.hash + " " + !document.getElementById("tab-transactions").hidden);
    await p2.goBack(); await settle(p2);
    const back2 = await p2.evaluate(() => location.hash);
    await p2.goForward(); await settle(p2); await p2.goForward(); await settle(p2);
    const fwd = await p2.evaluate(() => location.hash + " " + !document.getElementById("tab-queries").hidden);
    check("page: back and forward walk the tabs and members visited",
        atQueries && back1 === "#type-Address true" && back2 === "#action-transfer" && fwd === "#tab-queries true", [atQueries, back1, back2, fwd].join(" | "));

    // the document's own anchors still work
    await p2.goto(url + "#24-address");
    check("page: an anchor of the Markdown (#24-address) opens the same entry",
        await p2.evaluate(() => !document.getElementById("tab-concepts").hidden && document.getElementById("concept-Address").classList.contains("open")));

    // hover card of a type
    await p2.goto(url + "#action-transfer");
    await p2.hover('#action-transfer > .row a.ref.t[href="#type-Address"]');
    const cardText = await p2.evaluate(() => { const c = document.getElementById("card"); return c.hidden ? "" : c.textContent; });
    check("page: hovering a type shows a card with its brief and members", /trustee/.test(cardText) && /beneficiary/.test(cardText) && /Where funds of one token are/.test(cardText), cardText.slice(0, 200));

    // search: "/" focuses; an argument's name finds its action; arrows move; Enter opens
    await p2.goto(url);
    await p2.keyboard.press("/");
    const focused = await p2.evaluate(() => document.activeElement.id);
    await p2.keyboard.type("max_issued");
    const found = await p2.evaluate(() => [...document.querySelectorAll("#results a")].map((a) => a.getAttribute("href")));
    check('search: "/" focuses the box and the argument max_issued finds the action create',
        focused === "q" && found.includes("#action-create") && found.includes("#action-createWith"), focused + " " + found.slice(0, 8).join(" "));
    await p2.keyboard.press("ArrowDown");
    await p2.keyboard.press("ArrowUp");
    await p2.keyboard.press("Enter");
    await settle(p2);
    const went = await p2.evaluate(() => ({ hash: location.hash, open: document.querySelector(location.hash)?.classList.contains("open") }));
    check("search: Enter opens the result", went.hash === found[0] && went.open === true, JSON.stringify(went));
    await p2.fill("#q", "require_ack");
    const ack = await p2.evaluate(() => [...document.querySelectorAll("#results a")].map((a) => a.getAttribute("href")));
    check("search: the argument require_ack finds the plugin method send", ack.includes("#plugin-method-send"), ack.join(" "));
    await p2.fill("#q", "Receipt");
    const byType = await p2.evaluate(() => [...document.querySelectorAll("#results a")].map((a) => a.getAttribute("href")));
    check("search: a type's name finds the type first and the methods that return it",
        byType[0] === "#plugin-type-Receipt" && byType.includes("#plugin-method-send"), byType.slice(0, 6).join(" "));

    // the diagram is drawn from the data
    await p2.goto(url);
    const dia = await p2.evaluate(() => ({ nodes: document.querySelectorAll(".diagram g.nd[data-id]").length, edges: document.querySelectorAll(".diagram path.e[data-a]").length,
        t: !!document.querySelector('.diagram g.nd[data-id="table-AddressTable"]'), w: !!document.querySelector('.diagram path.e.w[data-a="action-transfer"][data-b="table-AddressTable"]') }));
    check("overview: the diagram has the tables, actions and events, and transfer writes AddressTable", dia.nodes > 50 && dia.edges > 60 && dia.t && dia.w, JSON.stringify(dia));

    // narrow: nothing wider than the screen; the index folds away
    const narrow = await browser.newContext({ viewport: { width: 390, height: 800 } });
    const p3 = await narrow.newPage();
    p3.on("request", (r) => requests.push(r.url()));
    await p3.goto(url + "#action-transfer");
    const n = await p3.evaluate(() => ({ sw: document.documentElement.scrollWidth, side: getComputedStyle(document.getElementById("side")).display }));
    check("narrow (390 px): no sideways scroll of the page, and the index is folded away", n.sw <= 390 && n.side === "none", JSON.stringify(n));

    // no network: only the page's own files, from disk
    const outside = requests.filter((u) => !u.startsWith(pathToFileURL(dir).href));
    check(`network: the page asked for nothing but its own files (${new Set(requests).size} files)`, outside.length === 0 && requests.length >= 4, outside.join(" "));
    check("page: no script error", errors.length === 0, errors.join(" | "));
} catch (e) {
    check("page: the run came to its end", false, e.message);
} finally {
    clearTimeout(timer);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
