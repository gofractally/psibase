// group-info.mjs: THE GROUP'S SHEET AND THE PEOPLE SEARCH, as they are drawn: wide and narrow, light and dark, in a
// headless Chromium through the Home dock against the scratch chain, AND THE SAME MARKUP AND STYLESHEET IN A
// HEADLESS WEBKIT (the engine of Safari), where the search row once came apart.
//
//   TAG=after /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/group-info.mjs
//
// WHAT IT PROVES
//   - The search row is ONE row in both engines: the magnifier left of the field, at the same height, and the
//     field fills the row (the owner's Safari, 2026-12-12: the magnifier sat above a narrow field).
//   - The field is a search field that no password manager has a reason to fill (its attributes; what Safari's
//     own list does with them CANNOT be seen in a headless browser, and is not claimed here).
//   - The pictures: <TAG>-<engine>-<wide|narrow>-<light|dark>-<what>.png in
//     SHOTS, or the system's temporary folder under chat-e2e/group-info.
//
// WHAT WEBKIT IS GIVEN: the Chat frame's document as Chromium has it (its markup, with the scripts taken out) and
// the page's own stylesheet, at the same size. WebKit cannot sign in here (the virtual passkey is Chromium's), so
// it draws; it does not run the page. Only a WebKit build that is already on this machine is used.
//
// Two NEW accounts each run. PASS / FAIL lines; exit 1 on any FAIL.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

// The scratch chain's e2e library is not in this repository: CHAT_LIB names it (as Home/ui/e2e/peer.mjs does).
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, openApp, appFrame, testName, until, sleep, originOf } = await import(libPath);
// (Asked before anything runs: the WebKit half at the end needs it.)
if (!process.env.PLAYWRIGHT_CORE) throw new Error("PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core");

const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "chat-e2e", "group-info");
const TAG = process.env.TAG ?? "after";
fs.mkdirSync(SHOTS, { recursive: true });

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => text.replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const F = (d) => appFrame(d, "chat");
const sheetOf = (d) => d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) {
            await d.page.screenshot({ path: path.join(SHOTS, `${TAG}-fail-${failed}-${d.label}.png`) }).catch(() => undefined);
            const frame = F(d);
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}`);
        }
        return false;
    }
};
const watch = (d) => {
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (await allow.count()) await allow.click({ timeout: 3000 });
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
const device = async (browser, label, size) => {
    const d = await newDevice(browser, { ...size, label });
    devices.push(d);
    d.closed = false;
    watch(d);
    return d;
};
const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const openChat = async (d, at = "/") => {
    await openApp(d, "chat", { path: at });
    await until(`${d.account}'s Chat to show its list`, async () => ((await F(d)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000, 250);
    return F(d);
};
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(`[data-testid="person"][data-person="${account}"]`);

const WIDE = { width: 1280, height: 860 };
const NARROW = { width: 393, height: 852 };

/** Where the magnifier and the field of the search row are, in the frame `f` (a Frame, or a Page of WebKit). */
const searchRow = (f) =>
    f.evaluate(() => {
        const field = document.querySelector('[data-testid="people-filter"]');
        if (!field) return null;
        const row = field.closest("label, .search, [data-search-row]") ?? field.parentElement;
        const icon = row.querySelector("svg");
        const box = (el) => (el ? (({ x, y, width, height }) => ({ x, y, width, height }))(el.getBoundingClientRect()) : null);
        return { row: box(row), icon: box(icon), field: box(field), direction: getComputedStyle(row).flexDirection };
    });
/** THE ROW IS ONE ROW: the magnifier left of the field, their middles at one height, the field most of the row. */
const oneRow = (r) => {
    hold(r && r.icon && r.field && r.row, "there is no search row with a magnifier and a field");
    const middle = (b) => b.y + b.height / 2;
    hold(r.icon.x + r.icon.width <= r.field.x + 1, `the magnifier (x ${r.icon.x.toFixed(0)}..${(r.icon.x + r.icon.width).toFixed(0)}) is not left of the field (x ${r.field.x.toFixed(0)})`);
    hold(Math.abs(middle(r.icon) - middle(r.field)) <= 3, `the magnifier's middle is at ${middle(r.icon).toFixed(0)}, the field's at ${middle(r.field).toFixed(0)}`);
    hold(r.field.width >= r.row.width * 0.7, `the field is ${r.field.width.toFixed(0)} px of a row of ${r.row.width.toFixed(0)}`);
    return `magnifier at x ${r.icon.x.toFixed(0)}, field ${r.field.width.toFixed(0)} of ${r.row.width.toFixed(0)} px, ${r.direction}`;
};

/** The frame's document for another engine: its markup without scripts, and the stylesheets it has, as text. */
const snapshot = (f) =>
    f.evaluate(async () => {
        const sheets = await Promise.all([...document.querySelectorAll('link[rel="stylesheet"]')].map((link) => fetch(link.href).then((r) => r.text())));
        const copy = document.documentElement.cloneNode(true);
        copy.querySelectorAll("script, link").forEach((el) => el.remove());
        // (What is typed is a property, not markup: it is written into the copy.)
        const typed = [...document.querySelectorAll("input, textarea")].map((el) => el.value);
        [...copy.querySelectorAll("input, textarea")].forEach((el, i) => (el.tagName === "TEXTAREA" ? (el.textContent = typed[i]) : el.setAttribute("value", typed[i] ?? "")));
        // (Pictures by an address only this page has are not another engine's to draw.)
        copy.querySelectorAll('img[src^="blob:"]').forEach((el) => el.removeAttribute("src"));
        return { html: copy.outerHTML, css: sheets.join("\n"), root: document.documentElement.className };
    });

const [maker, joiner] = [process.argv[2] ?? testName("gimake"), process.argv[3] ?? testName("gijoin")];
const group = `Hill walkers ${Math.random().toString(36).slice(2, 6)}`;
console.log(`accounts: ${maker} (makes the group), ${joiner} (is added)   chain: ${originOf("home")}   pictures: ${SHOTS} (${TAG}-*)`);
const browser = await launch();
const A = await device(browser, "maker", WIDE);
const B = await device(browser, "joiner", NARROW);
/** What WebKit is given to draw: { name, size, scheme, html, css }. */
const forWebkit = [];

try {
    for (const [d, name] of [[A, maker], [B, joiner]]) if (!(await step(`${name} signs up`, async () => void (await signUp(d, name))))) throw new Error("stopped");
    for (const d of [A, B]) {
        if (!(await step(`${d.account} opens Chat for the first time`, async () => {
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
        }))) throw new Error("stopped");
    }
    if (!(await step(`${maker} makes the group "${group}" with ${joiner} in it and opens its sheet`, async () => {
        await openChat(A, "/new-group");
        await wait("the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill(group);
        await at(A, "group-add").click();
        await wait("the search", () => at(A, "people-filter").isVisible());
        await at(A, "people-filter").fill(joiner);
        await wait(`${joiner} in the results`, () => person(A, joiner).isVisible(), 20000);
        await person(A, joiner).click();
        await wait("two members in the form", async () => (await at(A, "group-member").count()) === 2);
        await at(A, "group-create").click();
        await wait("the sheet", () => at(A, "info").isVisible(), 60000);
        await wait("two members", async () => (await at(A, "member").count()) === 2);
    }))) throw new Error("stopped");

    for (const [size, sizeName] of [[WIDE, "wide"], [NARROW, "narrow"]]) {
        for (const scheme of ["light", "dark"]) {
            await step(`the group's sheet, ${sizeName} and ${scheme}: drawn, and with "Add people" open the search row is one row`, async () => {
                await A.page.setViewportSize(size);
                await A.page.emulateMedia({ colorScheme: scheme });
                await sleep(400);
                const isDark = await F(A).evaluate(() => document.documentElement.classList.contains("dark"));
                hold(isDark === (scheme === "dark"), `the page is ${isDark ? "dark" : "light"} where the person's scheme is ${scheme}`);
                if (await at(A, "people-filter").count()) await F(A).locator('[data-testid="members-add-cancel"], [data-testid="info"] button:has-text("Cancel")').first().click();
                await wait("the sheet at rest", async () => (await at(A, "people-filter").count()) === 0);
                await A.page.screenshot({ path: path.join(SHOTS, `${TAG}-chromium-${sizeName}-${scheme}-sheet.png`) });
                forWebkit.push({ name: `${sizeName}-${scheme}-sheet`, size, scheme, ...(await snapshot(F(A))) });
                await at(A, "members-add").click();
                await wait("the search", () => at(A, "people-filter").isVisible());
                await at(A, "people-filter").fill("zz");
                await sleep(600);
                // (No other app's question is over the page when it is drawn.)
                await wait("no sheet over the page", async () => !sheetOf(A), 20000);
                await sleep(300);
                // (Drawn first: a row that is not one row is in the pictures too.)
                await A.page.screenshot({ path: path.join(SHOTS, `${TAG}-chromium-${sizeName}-${scheme}-add.png`) });
                forWebkit.push({ name: `${sizeName}-${scheme}-add`, size, scheme, search: true, ...(await snapshot(F(A))) });
                return oneRow(await searchRow(F(A)));
            });
        }
    }
    await step(`the search field gives no password manager a reason: its type, and nothing about it says "user", "name", "account", "login" or "email"`, async () => {
        const said = await at(A, "people-filter").evaluate((el) => Object.fromEntries([...el.attributes].map((a) => [a.name, a.value])));
        hold(said.type === "search", `its type is ${said.type}`);
        hold(said.autocomplete === "off", `autocomplete is ${said.autocomplete}`);
        for (const key of ["name", "id", "placeholder", "aria-label"]) hold(!/user|name|account|login|e-?mail/i.test(said[key] ?? ""), `${key}="${said[key]}"`);
        hold((await at(A, "people-filter").evaluate((el) => el.closest("form"))) === null, "it is inside a form");
        return JSON.stringify(said);
    });
    await step(`the new-group form, narrow and light, with its search open (the same parts)`, async () => {
        await A.page.setViewportSize(NARROW);
        await A.page.emulateMedia({ colorScheme: "light" });
        await openChat(A, "/new-group");
        await wait("the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill("Sunday lunch");
        await at(A, "group-add").click();
        await wait("the search", () => at(A, "people-filter").isVisible());
        const row = oneRow(await searchRow(F(A)));
        await A.page.screenshot({ path: path.join(SHOTS, `${TAG}-chromium-narrow-light-new-group.png`) });
        forWebkit.push({ name: "narrow-light-new-group", size: NARROW, scheme: "light", search: true, ...(await snapshot(F(A))) });
        return row;
    });
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
    await browser.close();
}

// ------------------------------------------------------------------ the same, drawn by WebKit
// playwright-core is found from PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core.
const require = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "node_modules") + path.sep);
const { webkit } = require("playwright-core");
const there = (() => {
    try {
        return fs.existsSync(webkit.executablePath());
    } catch {
        return false;
    }
})();
if (!there) {
    note("NO WEBKIT BUILD ON THIS MACHINE that this playwright-core takes: nothing was drawn by WebKit, and none was downloaded.");
} else if (forWebkit.length) {
    const wk = await webkit.launch({ headless: true });
    try {
        for (const one of forWebkit) {
            await step(`WebKit draws ${one.name}${one.search ? ": the search row is one row" : ""}`, async () => {
                const context = await wk.newContext({ viewport: one.size, colorScheme: one.scheme });
                const page = await context.newPage();
                // (The dock's bar is not there: the frame's document fills the window.)
                await page.setContent(`<!doctype html>${one.html.replace("</head>", `<style>${one.css}</style></head>`)}`, { waitUntil: "load" });
                await page.evaluate((root) => (document.documentElement.className = root), one.root);
                await page.screenshot({ path: path.join(SHOTS, `${TAG}-webkit-${one.name}.png`) });
                const row = one.search ? await searchRow(page) : null;
                await context.close();
                return row ? oneRow(row) : "";
            });
        }
        note(`WebKit ${wk.version()} (${webkit.executablePath()})`);
    } finally {
        await wk.close();
    }
}
console.log(failed ? `${failed} FAILED` : "ALL PASSED");
process.exit(failed ? 1 : 0);
