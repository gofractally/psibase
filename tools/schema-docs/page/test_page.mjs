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
    await page.waitForSelector("#tab-schema:not([hidden])");

    // ---- the Schema tab: the generated .graphql documents, drawn
    const schemas = model.schemas || [];
    const chain = schemas.find((s) => s.id === "tokens"), client = schemas.find((s) => s.id === "tokens-client");
    check("schema: the model carries the chain schema and the client plugin's, each the text of its .graphql file",
        !!chain && !!client && schemas.every((s) => fs.existsSync(path.join(dir, s.file)) && fs.readFileSync(path.join(dir, s.file), "utf8") === s.text),
        schemas.map((s) => s.file).join(" "));
    // graphql-js, where one can be loaded without installing anything: a second reader of the same text
    let gjs = null;
    for (const base of [process.env.GRAPHQL_JS, process.env.PLAYWRIGHT_CORE, process.cwd(), here, path.join(here, "../../..")].filter(Boolean)) {
        try { gjs = createRequire(path.join(base, "/"))("graphql"); break; } catch { /* next */ }
    }
    if (gjs) {
        for (const s of schemas) {
            let err = "";
            try { gjs.assertValidSchema(gjs.buildSchema(s.text)); } catch (e) { err = e.message; }
            check(`schema: graphql-js builds ${s.file} as a valid schema`, !err, err);
        }
    } else {
        console.log("note graphql-js was not found (GRAPHQL_JS, PLAYWRIGHT_CORE, the repository): the documents are parsed and validated by gql.py in test_sdl.py only");
    }
    const first = await page.evaluate(() => ({ tab: document.querySelector("#tabs a").textContent, sel: document.querySelector('#tabs [aria-selected="true"]').textContent,
        shown: [...document.querySelectorAll(".schema:not([hidden])")].map((n) => n.id), lead: document.querySelector(".schema:not([hidden]) .lead").textContent,
        open: document.querySelectorAll(".sd.open").length, rows: document.querySelectorAll("#schema-tokens .sroot > .sd").length }));
    check("schema: Schema is the first tab and the page opens on it, on the chain schema, every definition folded",
        first.tab === "Schema" && first.sel === "Schema" && first.shown.join() === "schema-tokens" && first.open === 0 && first.rows === 17 + 35 + 18, JSON.stringify(first).slice(0, 300));
    check("schema: the note at the top says queries are sent compiled (pql) and actions in signed transactions",
        /compiled \(pql/.test(first.lead) && /packed bytes/.test(first.lead) && /signed transaction/.test(first.lead) && /not a second way to call it/.test(first.lead), first.lead);
    const folded = await page.evaluate(() => { const n = document.getElementById("s-tokens-Mutation.transfer");
        return { sig: n.querySelector(".srow .sg").textContent, sum: n.querySelector(".srow .sum").textContent, body: n.querySelector(".sbody").hidden }; });
    check("schema: a folded definition shows its signature and the first sentence of its description",
        folded.body && /^transfer\(token_id: U32!, from: AddressInput!/.test(folded.sig) && /: Void$/.test(folded.sig) && /^THE ONE RULE THAT MOVES FUNDS/.test(folded.sum) && folded.sum.length < 200, JSON.stringify(folded));
    // a Mutation, expanded: its description, its arguments, and its Emits as links that resolve both ways
    await page.click('[id="s-tokens-Mutation.transfer"] > .srow .sum');
    const tr = chain.defs.find((d) => d.name === "Mutation").fields.find((f) => f.name === "transfer");
    const want = tr.directives.find((x) => x.name === "emits").args.events;
    const ex = await page.evaluate(() => {
        const n = document.getElementById("s-tokens-Mutation.transfer"), b = n.querySelector(".sbody");
        const dts = [...b.querySelectorAll("dl.tr > dt")];
        const dd = (k) => dts.find((d) => d.textContent === k)?.nextElementSibling;
        const links = [...(dd("Emits")?.querySelectorAll("a") ?? [])].map((a) => a.getAttribute("href"));
        return { vis: !b.hidden && b.offsetHeight > 100, hash: location.hash, args: [...b.querySelectorAll("dl.ar > dt")].map((d) => d.textContent),
            links, resolve: links.map((h) => !!document.getElementById(decodeURIComponent(h.slice(1)))), who: dd("May call")?.textContent ?? "", refused: dd("Refused when")?.textContent ?? "",
            entry: !!b.querySelector("details.entry .detail"), text: b.textContent.length };
    });
    check("schema: expanding a Mutation shows its description, its arguments and the fixed lines (May call, Emits, Refused when)",
        ex.vis && ex.hash === "#s-tokens-Mutation.transfer" && ex.args.length === 8 && ex.args[0] === "token_id: U32!" && ex.who.length > 20 && /amount must be more than zero/.test(ex.refused) && ex.entry,
        JSON.stringify(ex).slice(0, 500));
    check(`schema: its Emits are links to the Subscription fields (${want.join(", ")}), and each resolves`,
        want.length >= 3 && ex.links.join() === want.map((e) => "#s-tokens-Subscription." + e).join() && ex.resolve.every(Boolean), JSON.stringify([ex.links, ex.resolve]));
    await page.click('[id="s-tokens-Mutation.transfer"] dl.tr a[href="#s-tokens-Subscription.Transferred"]');
    await settle(page);
    const ev = await page.evaluate(() => {
        const n = document.getElementById("s-tokens-Subscription.Transferred");
        const dts = [...n.querySelectorAll(".sbody dl.tr > dt")];
        const by = dts.find((d) => d.textContent === "Emitted by")?.nextElementSibling;
        return { hash: location.hash, open: n.classList.contains("open"), top: n.getBoundingClientRect().top,
            back: [...(by?.querySelectorAll("a") ?? [])].map((a) => a.getAttribute("href")), readers: dts.some((d) => d.textContent === "Readers") };
    });
    check("schema: the link opens the Subscription field, whose Emitted by links back to the Mutation",
        ev.hash === "#s-tokens-Subscription.Transferred" && ev.open && ev.top >= 0 && ev.top < 500 && ev.back.includes("#s-tokens-Mutation.transfer") && ev.readers, JSON.stringify(ev));
    // a type name is a link to its definition, which opens with its fields
    await page.click('[id="s-tokens-Mutation.transfer"] > .srow a.ty[href="#s-tokens-AddressInput"]');
    await settle(page);
    const ty = await page.evaluate(() => { const n = document.getElementById("s-tokens-AddressInput");
        return { hash: location.hash, open: n.classList.contains("open"), fields: [...n.querySelectorAll(".tf .f .fn")].map((x) => x.textContent), kindLink: !!n.querySelector('.tf a.ty[href="#s-tokens-Kind"]') }; });
    check("schema: a type name is a link to its definition, which opens with its members", ty.hash === "#s-tokens-AddressInput" && ty.open && ty.fields.join() === "trustee,beneficiary,kind,tag" && ty.kindLink, JSON.stringify(ty));
    // a Query, expanded
    await page.goto(url + "#s-tokens-Query.offer");
    await settle(page);
    const qo = await page.evaluate(() => { const n = document.getElementById("s-tokens-Query.offer"); return { open: n.classList.contains("open"), sig: n.querySelector(".srow .sg").textContent,
        args: [...n.querySelectorAll(".sbody dl.ar > dt")].map((d) => d.textContent), dd: [...n.querySelectorAll(".sbody dl.ar > dd")].every((d) => d.textContent.trim().length > 8) }; });
    check("schema: a URL of a Query field opens it; its signature is the published one and every argument is described",
        qo.open && qo.sig === "offer(tokenId: Int!, account: AccountNumber!, kind: Int!): Int" && qo.args.length === 3 && qo.dd, JSON.stringify(qo));
    // the switch, and the client plugin's schema with the source of each field
    await page.click("#sw-tokens-client");
    const sw = await page.evaluate(() => ({ shown: [...document.querySelectorAll(".schema:not([hidden])")].map((n) => n.id), file: document.getElementById("sfile").textContent,
        lead: document.querySelector("#schema-tokens-client .lead").textContent, hash: location.hash }));
    check("schema: the switch shows the client plugin's schema, with its note", sw.shown.join() === "schema-tokens-client" && sw.file === "tokens.client.schema.graphql" &&
        /written in schema form/.test(sw.lead) && /is planned/.test(sw.lead) && sw.hash === "#s-tokens-client", JSON.stringify(sw).slice(0, 300));
    await page.goto(url + "#s-tokens-client-BalanceLine.amount");
    await settle(page);
    const bl = await page.evaluate(() => { const f = document.getElementById("s-tokens-client-BalanceLine.amount"); return f ? { badge: f.querySelector(".src-k")?.textContent, title: f.querySelector(".src-k")?.title,
        open: f.closest(".sd").classList.contains("open"), shown: !document.getElementById("schema-tokens-client").hidden, labels: [...f.closest(".tf").querySelectorAll(".src-k")].map((x) => x.textContent) } : null; });
    check("schema: a field of a client plugin type has a label saying where its value comes from (BalanceLine.amount: derived; frozen: chain)",
        !!bl && bl.open && bl.shown && bl.badge === "derived" && /precision/.test(bl.title) && bl.labels.includes("chain") && bl.labels.length === 7, JSON.stringify(bl));
    const person = client.defs.find((d) => d.name === "Person").fields.map((f) => f.directives.find((x) => x.name === "source")?.args);
    check("schema: Person's fields are resolved from the profiles app's plugin, in the document itself",
        person.length === 3 && person.every((a) => a && a.kind === "resolved" && a.app === "profiles" && a.method === "profile"), JSON.stringify(person));
    // copy and download hand over the file's text
    await page.click("#sw-tokens");
    await page.click("#scopy");
    const copied = await page.evaluate(() => window.__copied);
    const [download] = await Promise.all([page.waitForEvent("download"), page.click("#sdown")]);
    const saved = fs.readFileSync(await download.path(), "utf8");
    check("schema: Copy schema and Download .graphql give the text of tokens.schema.graphql", copied === chain.text && download.suggestedFilename() === "tokens.schema.graphql" && saved === chain.text,
        `${copied?.length} ${saved.length} ${chain.text.length} ${download.suggestedFilename()}`);
    // the Dependencies tab lists what other apps' plugins supply
    const sup = await page.evaluate(() => [...document.querySelectorAll("#group-supplied tbody tr")].map((r) => ({ call: r.cells[0].textContent, links: [...r.cells[2].querySelectorAll("a")].map((a) => a.getAttribute("href")) })));
    const prof = sup.find((r) => r.call === "profiles.profile");
    check("dependencies: the table of other apps' plugins has profiles.profile with the fields it supplies, as links into the schema",
        !!prof && prof.links.includes("#s-tokens-client-Person.display_name") && sup.length >= 5 && /calls no Contacts plugin/.test(await page.evaluate(() => document.getElementById("group-supplied").textContent)), JSON.stringify(sup).slice(0, 400));
    await page.goto(url + "#s-tokens-client-Person.display_name");
    await settle(page);
    check("dependencies: such a link opens the type in the client plugin's schema, at the field",
        await page.evaluate(() => { const f = document.getElementById("s-tokens-client-Person.display_name"); return !!f && !document.getElementById("schema-tokens-client").hidden && f.classList.contains("hit") && /resolved: profiles\.profile/.test(f.textContent); }));
    // planned changes are a tab of their own, not among the open questions
    const pl = await page.evaluate(() => ({ tab: [...document.querySelectorAll("#tabs a")].map((a) => a.textContent), inPlanned: [...document.querySelectorAll("#tab-planned .m")].map((n) => n.id),
        inOpen: [...document.querySelectorAll("#tab-open .m")].map((n) => n.querySelector(".row").textContent).filter((t) => /Planned changes/.test(t)).length }));
    check('page: "Planned" is its own tab with the planned changes, and Open questions has none of them',
        pl.tab.includes("Planned") && pl.inPlanned.length === 1 && pl.inOpen === 0 && byId.get(pl.inPlanned[0])?.kind === "planned", JSON.stringify(pl).slice(0, 300));
    await page.goto(url);
    await page.waitForSelector("#tab-schema:not([hidden])");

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
    const drawn = await page.evaluate(() => {
        let n = 0;
        for (let pass = 0; pass < 2; pass++) for (const d of document.querySelectorAll(".sd:not(.open) > .srow")) { d.click(); n++; }
        const bad = [...document.querySelectorAll(".sd")].filter((d) => d.querySelector(":scope > .sbody").textContent.trim().length < 12).map((d) => d.id);
        return { n, bad, none: document.querySelectorAll(".schema .nodesc, .schema .sum.none").length };
    });
    check(`schema: each of ${drawn.n} definitions of the two schemas expands to words, and none is without a description`,
        drawn.n > 300 && drawn.bad.length === 0 && drawn.none === 0, `${drawn.none} undescribed; ` + drawn.bad.slice(0, 20).join(" "));
    const links = await page.evaluate(() => {
        const bad = [], all = document.querySelectorAll('a[href^="#"]');
        for (const a of all) {
            const id = decodeURIComponent(a.getAttribute("href").slice(1));
            if (!id || !document.getElementById(id)) bad.push(a.getAttribute("href") + " in " + (a.closest(".m")?.id ?? a.closest("section,aside,nav")?.id));
        }
        return { n: all.length, bad };
    });
    check(`page: every one of ${links.n} links resolves to an element`, links.n > 4000 && links.bad.length === 0, links.bad.slice(0, 20).join("; "));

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

    await p2.fill("#q", "setOffer");
    const sres = await p2.evaluate(() => [...document.querySelectorAll("#results a")].map((a) => a.getAttribute("href")));
    await p2.fill("#q", "TransferFlags");
    const sres2 = await p2.evaluate(() => [...document.querySelectorAll("#results a")].map((a) => a.getAttribute("href")));
    check("search: covers the schema: setOffer finds the action and the Mutation field; a scalar's name finds the scalar and the fields that use it",
        sres[0] === "#action-setOffer" && sres.includes("#s-tokens-Mutation.setOffer") && sres2[0] === "#s-tokens-TransferFlags" && sres2.includes("#s-tokens-Mutation.transfer"), sres.slice(0, 6).join(" ") + " | " + sres2.slice(0, 6).join(" "));
    await p2.click('#results a[href="#s-tokens-TransferFlags"]');
    await settle(p2);
    check("search: a schema result opens the definition in the Schema tab",
        await p2.evaluate(() => !document.getElementById("tab-schema").hidden && document.getElementById("s-tokens-TransferFlags").classList.contains("open") && /PROVE/.test(document.getElementById("s-tokens-TransferFlags").textContent)));
    await p2.fill("#q", "");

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

    await p3.goto(url + "#s-tokens-Mutation.transfer");
    await settle(p3);
    const n2 = await p3.evaluate(() => ({ sw: document.documentElement.scrollWidth, open: document.getElementById("s-tokens-Mutation.transfer").classList.contains("open") }));
    await p3.goto(url + "#s-tokens-client-BalanceLine");
    await settle(p3);
    const n3 = await p3.evaluate(() => document.documentElement.scrollWidth);
    check("narrow (390 px): the Schema tab with a Mutation open, and a client type open, have no sideways scroll", n2.sw <= 390 && n2.open && n3 <= 390, JSON.stringify([n2, n3]));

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
