// THE "PUBLIC" WARNING, WALKED ON DUMMY HOOKS. The shared account's page (auth-multi: ../site/index.html and
// page-config.js over the account page's main.js and styles, packages/system/AuthSig/ui/site) in a headless
// browser, with the account page's SAMPLE hooks and the network played by this script: nothing is listened on and
// nothing leaves the machine. It checks what the page SAYS about making an account public:
//   1. the switch, turned on, says at once what public opens, before Save;
//   2. Save's confirmation says it again, with the change, before anything is proposed;
//   3. turning it off (a switch turned back, and an account that is public already) carries no warning;
//   4. whoever is asked to approve reads the same words on the proposal (in the list and opened); a proposal
//      that does not make the account public has none;
// and, of the page that takes the approval, what only a browser's layout can show:
//   5. a proposal in the list has one control, Review, and the proposer's reason is set apart as theirs;
//   6. opened, its approving controls are IN THE WINDOW, with what public opens in view above them, at 1280x800 and
//      at 390x844, at the top of the page and scrolled to its end, with a description many times the window long.
// The words themselves come from the plugin (`describe`), whose tests are in ../../plugin/tests.
//
// WHERE THE PAGE IS. An app is used in Home, never at its own address (gofractally/psibase#2892): the walk's own
// Home (`HOME_PAGE`: a frame of the app for the place its address names, as Home's page makes one) is where every
// place is opened, and what is pressed and read is in that frame (../../../../user/Home/ui/e2e/in-home.mjs). The
// frame is the whole window, so "in the window" is asked of the same sizes.
//
//   PLAYWRIGHT=<a directory that holds node_modules/playwright-core> [ENGINE=webkit] node <this file> [auth-multi's site-dir] [the account page's site-dir]
//   SHOTS=<dir> for the pictures; CHROME=<path> for another Chromium; SCHEME=dark for the dark palette.
//   PLANT=<name> serves the page with one fault, and the walk must then FAIL:
//     no-warning        the switch says nothing when turned on
//     no-confirm-words  Save's confirmation leaves the words out
//     warns-off         turning public off warns as turning it on does
//     no-caution        the opened proposal is drawn without what its service cautions
//     no-caution-in-list   the same, in the list
//     card-approves     a card in the list has an approving control again
//     not-held          the controls are not held to the window (they follow the description, as they did)
//     caution-scrolls   what public opens is above the description, and scrolls away from the controls
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { appIn } from "../../../../user/Home/ui/e2e/in-home.mjs";

if (!process.env.PLAYWRIGHT || !fs.existsSync(path.join(process.env.PLAYWRIGHT, "node_modules/playwright-core"))) {
    console.error("not started: PLAYWRIGHT names a directory that holds node_modules/playwright-core (see the top of this file)");
    process.exit(2);
}
const { chromium, webkit } = createRequire(path.join(process.env.PLAYWRIGHT, "/"))("playwright-core");
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";

const here = path.dirname(fileURLToPath(import.meta.url));
const OWN = path.resolve(process.argv[2] ?? path.join(here, "../site"));
const SHARED = path.resolve(process.argv[3] ?? path.join(here, "../../../AuthSig/ui/site"));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "auth-multi-public-walk");
fs.mkdirSync(SHOTS, { recursive: true });
const ROOT = "publicwalk.localhost";
const APP = `https://auth-multi.${ROOT}`;
const HOME = `https://home.${ROOT}`;
/** The walk's Home: the app's page in a frame of the stage, for the place the address names (`/@auth-multi<path>`). */
const HOME_PAGE = `<!doctype html><meta charset="utf-8"><title>Home (the walk's)</title><body style="margin:0">
<div id="stage"></div><script>
const place = /^\\/@auth-multi(\\/.*)?$/.exec(location.pathname);
if (place) {
  const app = document.createElement("iframe");
  app.dataset.app = "auth-multi"; app.style = "display:block;width:100%;height:100vh;border:0";
  app.src = "${APP}" + (place[1] ?? "/") + location.search + location.hash;
  document.getElementById("stage").append(app);
}
</script>`;
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";

// (A fault: the file it is planted in, the text taken out, the text put in.)
const PLANTS = {
    "no-warning": ["/main.js", "if (edit.public && !r.public) settings.append(", "if (false) settings.append("],
    "no-confirm-words": ["/main.js", "${edit.public && !r.public ? `${PUBLIC_MEANS} ` : \"\"}", ""],
    "warns-off": ["/main.js", "if (edit.public && !r.public) settings.append(", "if (edit.public !== r.public) settings.append("],
    "no-caution": ["/main.js", "cautionsOf(told), controlLine(p)), h(\"div\", { id: \"said-here\" })", "controlLine(p)), h(\"div\", { id: \"said-here\" })"], // (the opened proposal)
    "no-caution-in-list": ["/main.js", "            cautionsOf(says),\n", ""],
    "card-approves": ["/main.js", "h(\"div\", { class: \"acts one\" }, go(\"Review\", \"\", {", "h(\"div\", { class: \"acts\" }, go(\"Approve\", \"\", { data: { do: \"approve\" }, onclick: () => hooks.approve(p.id) }), go(\"Review\", \"\", {"],
    "not-held": ["/page.css", ".decide { position: sticky; bottom: 0;", ".decide { position: static; bottom: 0;"],
    "caution-scrolls": ["/main.js", "h(\"div\", { class: \"told\", data: { told: \"\" } },", "h(\"div\", { class: \"cautions\" }, cautionsOf(told)), h(\"div\", { class: \"told\", data: { told: \"\" } },"],
};
const plant = process.env.PLANT;
if (plant && !PLANTS[plant]) throw new Error(`no plant named ${plant}: ${Object.keys(PLANTS).join(", ")}`);
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json" };
const STUB = `export const account = { ready: Promise.resolve("carol"), current: "carol", on: () => {}, manage: () => {} };
export const ownsTab = () => window.top === window;
// (The hand-over, as the library makes it: the top of a tab goes to Home with this app at this place.)
export const onlyInHome = () => {
    if (window.top !== window) return false;
    const host = location.host;
    location.replace(location.protocol + "//home." + host.slice(host.indexOf(".") + 1) + "/@" + host.slice(0, host.indexOf(".")) + location.pathname + location.search + location.hash);
    return true;
};
`;
let alreadyPublic = false; // the sample account, as an account that is public already
let long = false; // the sample account, with forty more people in it: a description many windows long
const serve = async (route) => {
    const url = new URL(route.request().url());
    if (url.origin === HOME) return route.fulfill({ contentType: "text/html", body: HOME_PAGE });
    if (url.origin !== APP) return route.abort();
    const name = url.pathname === "/" ? "/index.html" : url.pathname;
    if (name === "/common/common-lib.js") return route.fulfill({ contentType: "text/javascript", body: STUB });
    if (name === "/common/preferences.js") return route.fulfill({ contentType: "text/javascript", body: "" });
    // The page's own files first (index.html, page-config.js), then the account page's; the hooks are the SAMPLE ones.
    const file = [name === "/hooks.js" ? null : path.join(OWN, name), path.join(SHARED, name)].find((f) => f && fs.existsSync(f));
    if (!file) return route.fulfill({ status: 404, body: "" });
    let body = fs.readFileSync(file, "utf8");
    const swap = (from, to) => {
        if (body.split(from).length !== 2) throw new Error(`${name}: "${from}" is there ${body.split(from).length - 1} times, wanted once`);
        body = body.replace(from, () => to);
    };
    if (plant && name === PLANTS[plant][0]) swap(...PLANTS[plant].slice(1));
    if (plant === "caution-scrolls" && name === "/main.js") swap("h(\"div\", { class: \"cautions\" }, cautionsOf(told), controlLine(p))", "h(\"div\", { class: \"cautions\" }, controlLine(p))");
    if (name === "/hooks.js" && alreadyPublic) swap("approvalsNeeded: 2, approvers: 3, public: false", "approvalsNeeded: 2, approvers: 3, public: true");
    if (name === "/hooks.js" && long) swap('line("carol", "Approve")];', 'line("carol", "Approve"), ...Array.from({ length: 40 }, (_, i) => line(`member${i + 1}`, "View"))];');
    return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "text/plain", body });
};

const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 1000 }, colorScheme: process.env.SCHEME === "dark" ? "dark" : "light" });
await context.route("**/*", serve);
const tab = await context.newPage();
const errors = [];
tab.on("pageerror", (e) => errors.push(e.message));
// `page`: the tab, answering as the app's document while Home shows it (in-home.mjs `asPage`).
const app = appIn(tab, "auth-multi", ROOT);
const page = app.asPage();
let n = 0, failed = 0;
const step = async (title, fn) => {
    n++;
    try {
        await fn();
        console.log(`ok     ${n} ${title}`);
    } catch (e) {
        failed++;
        console.log(`FAILED ${n} ${title}\n          ${e.message.split("\n")[0].slice(0, 400)}`);
    }
    await page.screenshot({ path: path.join(SHOTS, `${String(n).padStart(2, "0")}.png`), fullPage: true }).catch(() => {});
};
const check = (ok, why) => {
    if (!ok) throw new Error(why);
};
const text = async (sel) => ((await page.locator(sel).count()) ? (await page.locator(sel).first().innerText()).replace(/\s+/g, " ").trim() : null);
const open = async (hash, sel) => {
    await tab.goto("about:blank");
    await tab.goto(`${HOME}/@auth-multi/#/acme-treasury/${hash}`);
    await app.shown();
    await page.waitForSelector(sel, { timeout: 15000 });
};
const toggle = 'button[role="switch"][aria-label="Public"]';

await step("turned on, the switch says at once what public opens, before Save", async () => {
    await open("people", toggle);
    check((await page.locator(toggle).getAttribute("aria-checked")) === "false", "the sample account is public already");
    check((await text("[data-public-warning]")) === null, `a warning is up before anything was touched: ${await text("[data-public-warning]")}`);
    await page.click(toggle);
    const said = await text("[data-public-warning]");
    check(said !== null, "the switch is on and nothing under it says what public opens");
    check(said.includes("This makes") && said.includes(MEANS), `under the switch: ${said}`);
    check((await text('[data-do="save"]')) === "Save", `the button says "${await text('[data-do="save"]')}": nothing may be proposed yet`);
});
await step("Save's confirmation says it again with the change, before anything is proposed", async () => {
    await page.click('[data-do="save"]');
    const said = await text("[data-preview]");
    check(said !== null, "Save went on without a confirmation");
    check(/becomes public/.test(said) && said.includes(MEANS), `the confirmation: ${said}`);
    check((await text('[data-do="save"]')) === "Confirm and save", `the button says "${await text('[data-do="save"]')}"`);
});
await step("turned back off, the warning is gone", async () => {
    await open("people", toggle);
    await page.click(toggle);
    await page.waitForSelector("[data-public-warning]");
    await page.click(toggle);
    check((await text("[data-public-warning]")) === null, `off again, and it still says: ${await text("[data-public-warning]")}`);
});
await step("an account that is public is turned off plainly: no warning under the switch or in the confirmation", async () => {
    alreadyPublic = true;
    await open("people", toggle);
    check((await page.locator(toggle).getAttribute("aria-checked")) === "true", "the account was to be public already");
    check((await text("[data-public-warning]")) === null, `a public account, untouched, warns: ${await text("[data-public-warning]")}`);
    await page.click(toggle);
    check((await text("[data-public-warning]")) === null, `turning it off warns: ${await text("[data-public-warning]")}`);
    await page.click('[data-do="save"]');
    const said = await text("[data-preview]");
    check(said !== null && /no longer public/.test(said) && !said.includes("meant for an audit"), `the confirmation: ${said}`);
    alreadyPublic = false;
});
await step("whoever is asked to approve reads what public opens, on the proposal in the list and opened", async () => {
    await open("waiting", '[data-proposal="55"]');
    const inList = await text('[data-proposal="55"] [data-caution]');
    check(inList !== null && inList.includes("would be public") && inList.includes(MEANS), `proposal 55 in the list: ${inList}`);
    check((await page.locator('[data-proposal="53"]').count()) >= 1 && (await page.locator('[data-proposal="53"] [data-caution]').count()) === 0, "proposal 53 does not make the account public, and carries a caution (or is not listed)");
    await open("waiting/55", ".says");
    const opened = await text("[data-caution]");
    check(opened !== null && opened.includes("would be public") && opened.includes(MEANS), `proposal 55 opened: ${opened}`);
    await open("waiting/53", ".says");
    check((await page.locator("[data-caution]").count()) === 0, `proposal 53 opened carries: ${await text("[data-caution]")}`);
});
await step("a proposal in the list has one control, Review, and the proposer's reason is set apart under their name", async () => {
    await open("waiting", '[data-proposal="55"]');
    const cards = await page.locator("[data-proposal]").evaluateAll((all) => all.map((card) => ({ id: card.dataset.proposal, controls: [...card.querySelectorAll("button, a, [role=button]")].map((control) => control.textContent.trim()) })));
    check(cards.length >= 4, `the list shows ${cards.length} proposals`);
    for (const card of cards) check(card.controls.length === 1 && card.controls[0] === "Review", `the card of proposal ${card.id} has [${card.controls.join(", ")}]`);
    const quoted = page.locator('[data-proposal="55"] blockquote.said[data-said-by="bob"]');
    check((await quoted.count()) === 1, "the reason of proposal 55 is not set apart as bob's");
    check((await quoted.locator("q").innerText()) === "The auditors start on Monday" && /^bob\b/.test(await quoted.locator("cite").innerText()), `as quoted: ${await quoted.innerText()}`);
    const title = await text('[data-proposal="55"] .title');
    check(!title.includes("auditors"), `the card's title: ${title}`);
    await page.click('[data-proposal="55"] [data-do="open"]');
    await page.waitForSelector(".decide .finish [data-do=approve]", { timeout: 15000 });
    check(new URL(page.url()).hash === "#/acme-treasury/waiting/55", `Review went to ${new URL(page.url()).hash}`);
});
// THE WINDOW: where the approving controls and what must be known before approving are, as a person's window has
// them. `held` measures; a control that is on the page and not in the window is not in view.
const held = () =>
    page.evaluate(() => {
        const box = (sel) => {
            const e = document.querySelector(sel);
            if (!e) return null;
            const r = e.getBoundingClientRect();
            // (In view: inside the window, and the topmost thing at its own middle: nothing lies over it.)
            const on = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
            return { top: Math.round(r.top), bottom: Math.round(r.bottom), left: Math.round(r.left), right: Math.round(r.right), uncovered: Boolean(on && (on === e || e.contains(on))) };
        };
        const bar = document.querySelector("nav.sa-tabs");
        return { window: [window.innerWidth, window.innerHeight], page: document.documentElement.scrollHeight, scrolled: Math.round(window.scrollY), approve: box(".decide [data-do=approve]"), reject: box(".decide [data-do=reject]"), caution: box(".decide [data-caution]"), anyCaution: box("[data-caution]"), tabs: bar && getComputedStyle(bar).display !== "none" ? Math.round(bar.getBoundingClientRect().top) : null, wide: document.documentElement.scrollWidth - window.innerWidth };
    });
const inWindow = (m, what) => {
    const b = m[what], floor = m.tabs ?? m.window[1];
    check(b !== null, `${what}: not on the page (${JSON.stringify(m)})`);
    check(b.top >= 0 && b.bottom <= floor && b.left >= 0 && b.right <= m.window[0], `${what} is at y ${b.top} to ${b.bottom} in a window ${m.window.join("x")}${m.tabs === null ? "" : ` whose tab bar begins at ${m.tabs}`}, scrolled ${m.scrolled} of ${m.page}`);
    check(b.uncovered, `${what} is in the window and something lies over it (${JSON.stringify(m)})`);
};
for (const [width, height] of [[1280, 800], [390, 844]]) {
    await step(`opened, the approving controls are in the window (${width}x${height}) with what public opens in view above them, however long the description, at the top and scrolled to the end`, async () => {
        long = true;
        await page.setViewportSize({ width, height });
        await open("waiting/55", ".decide .finish [data-do=approve]");
        await page.waitForSelector(`body[data-width="${width <= 700 ? "narrow" : "wide"}"]`);
        const lines = await page.locator(".told [data-line]").count();
        check(lines >= 49, `the description has ${lines} lines: the long one was to be shown`);
        for (const where of ["top", "middle", "end"]) {
            await page.evaluate((to) => window.scrollTo(0, to === "top" ? 0 : to === "middle" ? document.documentElement.scrollHeight / 2 : document.documentElement.scrollHeight), where);
            const m = await held();
            check(m.page > 2 * m.window[1], `the page is ${m.page} high in a window of ${m.window[1]}: not long enough to say anything`);
            if (where !== "top") check(m.scrolled > 0, `the page did not scroll (${JSON.stringify(m)})`);
            for (const what of ["approve", "reject", "caution"]) inWindow(m, what);
            check(m.caution.bottom <= m.approve.top, `what public opens ends at y ${m.caution.bottom}, the approving control begins at ${m.approve.top} (${where})`);
            check(m.wide <= 0, `the page is ${m.wide} px wider than the window`);
            // (The window as a person has it, not the whole page.)
            await page.screenshot({ path: path.join(SHOTS, `window-${width}x${height}-${where}.png`) }).catch(() => {});
        }
        const words = await text(".decide [data-caution]");
        check(words.includes("would be public") && words.includes(MEANS), `beside the controls: ${words}`);
    });
    long = false;
}
check(errors.length === 0 || (console.log(`page errors: ${errors.join(" | ").slice(0, 400)}`), failed++, true), "");
await browser.close();
console.log(`${n - Math.min(failed, n)} of ${n} steps passed (${ENGINE})${plant ? ` (PLANT=${plant})` : ""}`);
process.exit(failed ? 1 : 0);
