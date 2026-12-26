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
// And, after all of that, of the Waiting list, which changes by what the account's other people do:
//   7. told by its hooks that what waits changed, the page reads its lists again;
//   8. it asks nothing while nothing happens: a minute of the page's own clock passes and it reads nothing. (For
//      these two the sample hooks are served saying that they are a network's, SAMPLE = false, with their watch in
//      this script's hand and their readings counted: the page watches nothing of a sample.)
// And of a save on the People tab whose proposal is the person's to send as it is (gofractally/psibase#3031), what
// only a browser can show:
//   9. the page opens that proposal and says what it still takes beside "Send now", both IN THE WINDOW at 390x844
//      under a description many windows long; and the browser's own Back is the People tab: the proposal's address
//      is one more entry of the window's history, not put in the People tab's place. (The sample hooks are served
//      saying that they are a network's, that one approval is enough at the account, and that the save's proposal
//      is number 53, which has its approval.)
// And, before all of that, of the People tab's field that takes who to add, which is nobody's sign-in:
//   0. to this engine it says what the library has such a field say (common-lib quiet-field.ts), has no `name`, none
//      of a password manager's words, and the rule that keeps Safari's own buttons out of it; and it is left as the
//      tab changes. (The list a password manager draws is not something a headless engine has, and no engine here
//      is Safari: what is held is what a manager reads.)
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
//     field-named       the field that takes who to add has a `name` again
//     field-describes   its placeholder describes ("Add person: account name") instead of giving an example
//     field-buttons     the stylesheet's rule that keeps Safari's buttons out of it is for another field
//     field-stays       the field is not left as what is drawn goes
//     told-unheard      told that what waits changed, the page reads nothing
//     timer-back        the Waiting list is read every 5 seconds again, as it was
//     saved-back        a save where one approval is enough says "Saved as change number N." and stays, as it did
//     replace-entry     the proposal's address is put in the People tab's place: Back is not the People tab
import fs from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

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
const APP = "https://auth-multi.publicwalk.localhost";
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
    "field-named": ["/main.js", "quietField(h(\"input\", { class: \"plain-input\", maxlength: \"18\" }), ADD_WORDS);", "Object.assign(quietField(h(\"input\", { class: \"plain-input\", maxlength: \"18\" }), ADD_WORDS), { name: \"account\" });"],
    "field-describes": ["/main.js", "quietField(h(\"input\", { class: \"plain-input\", maxlength: \"18\" }), ADD_WORDS);", "Object.assign(quietField(h(\"input\", { class: \"plain-input\", maxlength: \"18\" }), ADD_WORDS), { placeholder: \"Add person: account name\" });"],
    "field-buttons": ["/base.css", "input[data-form-type=\"other\"]::-webkit-credentials-auto-fill-button,", "input[data-form-type=\"none\"]::-webkit-credentials-auto-fill-button,"],
    "field-stays": ["/main.js", "import { account, dock, leaveField, ownsTab, quietField } from \"/common/common-lib.js\";", "import { account, dock, ownsTab, quietField } from \"/common/common-lib.js\";\nconst leaveField = () => false;"],
    "caution-scrolls": ["/main.js", "h(\"div\", { class: \"told\", data: { told: \"\" } },", "h(\"div\", { class: \"cautions\" }, cautionsOf(told)), h(\"div\", { class: \"told\", data: { told: \"\" } },"],
    "told-unheard": ["/main.js", "        if (document.visibilityState === \"visible\" && tabNow().id === undefined && !said) void drawWaiting().catch(() => {});\n", ""],
    // (The timer as it was, word for word, after the last line of what took its place.)
    "timer-back": [
        "/main.js",
        "window.addEventListener(\"pageshow\", cameBack);",
        "window.addEventListener(\"pageshow\", cameBack);\nsetInterval(() => {\n    const now = tabNow();\n    if (!SAMPLE && config.shared && me && document.visibilityState === \"visible\" && now.tab === \"waiting\" && now.id === undefined && !said) void drawWaiting().catch(() => {});\n}, 5000);",
    ],
    // (The rule as it was, word for word, before the one that took its place.)
    "saved-back": ["/main.js", "if (made.sendable && !SAMPLE) {", "if (r.controlNeeded <= 1 && !SAMPLE) return await drawPeople(), say(`Saved as change number ${made.id}.`);\n                        if (made.sendable && !SAMPLE) {"],
    "replace-entry": ["/main.js", "void (location.hash = at(\"waiting\", made.id));", "void location.replace(at(\"waiting\", made.id));"],
};
const plant = process.env.PLANT;
if (plant && !PLANTS[plant]) throw new Error(`no plant named ${plant}: ${Object.keys(PLANTS).join(", ")}`);
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json" };
// A FIELD THAT IS NOBODY'S SIGN-IN is the library's (common-lib quiet-field.ts, which imports nothing): the page is
// handed its own source with the types taken out, as the network's library hands it on, and the walk reads the same
// file for what such a field says and for the words a password manager reads.
const QUIET = path.resolve(here, "../../../../user/CommonApi/common/packages/common-lib/src/quiet-field.ts");
const { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } = await import(pathToFileURL(QUIET).href);
const STUB = `export const account = { ready: Promise.resolve("carol"), current: "carol", on: () => {}, manage: () => {} };
export const ownsTab = () => true;
export const dock = { onVisibility: () => () => {} };
${stripTypeScriptTypes(fs.readFileSync(QUIET, "utf8"))}
`;
let alreadyPublic = false; // the sample account, as an account that is public already
let long = false; // the sample account, with forty more people in it: a description many windows long
// THE SAMPLE SAID TO BE A NETWORK'S (SAMPLE = false), for the Waiting list's two steps: the page watches what waits
// only where its hooks are not a sample. The watch the page opens is put in this script's hand (`__watches`: the
// account, what the page wants to be told, whether the page closed it), and each reading of the lists is counted
// (`__read`: a reading asks what waits for the person once).
let watched = false;
const WATCHED = [
    ["export const SAMPLE = true;", "export const SAMPLE = false;"],
    ["    onWaitingChanged: (account, fn) => () => {},", "    onWaitingChanged: (account, fn) => {\n        const watch = { account, fn, closed: false };\n        (globalThis.__watches ??= []).push(watch);\n        return () => void (watch.closed = true);\n    },"],
    ["    awaiting: (person) => ok(open(person).filter((p) => p.canStillApprove.includes(person))),", "    awaiting: (person) => ((globalThis.__read = (globalThis.__read ?? 0) + 1), ok(open(person).filter((p) => p.canStillApprove.includes(person)))),"],
];
// THE SAMPLE SAID TO BE A NETWORK'S WHERE THE PERSON'S OWN APPROVAL IS ENOUGH, for the save's step: one approval
// changes the account, the save's answer is proposal 53 and that the person's own send is all it still takes, and
// proposal 53 (the person's own, approved by them) has the one approval it takes.
let alone = false;
const ALONE = [
    ["export const SAMPLE = true;", "export const SAMPLE = false;"],
    ["approvalsNeeded: 2, approvers: 3, public: false, controlNeeded: 2", "approvalsNeeded: 1, approvers: 3, public: false, controlNeeded: 1"],
    ["proposeSetRecord: (account, record, reason) => ok({ id: 54, sendable: false }),", "proposeSetRecord: (account, record, reason) => ok({ id: 53, sendable: true }),"],
    ['approved: [{ member: person, when: ago(20 * HOUR) }], canStillApprove: ["bob", "carol"] },', "approved: [{ member: person, when: ago(20 * HOUR) }], canStillApprove: [], approvalsNeeded: 1, complete: true },"],
];
const serve = async (route) => {
    const url = new URL(route.request().url());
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
    if (name === "/hooks.js" && watched) for (const [from, to] of WATCHED) swap(from, to);
    if (name === "/hooks.js" && alone) for (const [from, to] of ALONE) swap(from, to);
    return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "text/plain", body });
};

const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 1000 }, colorScheme: process.env.SCHEME === "dark" ? "dark" : "light" });
await context.route("**/*", serve);
const page = await context.newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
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
    await page.goto("about:blank");
    await page.goto(`${APP}/#/acme-treasury/${hash}`);
    await page.waitForSelector(sel, { timeout: 15000 });
};
const toggle = 'button[role="switch"][aria-label="Public"]';

// EVERY TEXT FIELD OF THE PEOPLE TAB IS NOBODY'S SIGN-IN, as this engine has it: what the library has such a field
// say (its attributes), no `name`, none of a manager's words in its id, its placeholder or what labels it, and the
// rule that keeps Safari's own two buttons out of it among the page's styles.
const loud = () =>
    page.evaluate(
        ({ attributes, words }) => {
            const reads = new RegExp(words, "i");
            const faults = [];
            const fields = [...document.querySelectorAll("#page input, #page textarea")].filter((field) => !["checkbox", "radio", "file", "hidden"].includes(field.getAttribute("type") ?? "text"));
            for (const field of fields) {
                const what = field.id || field.tagName;
                for (const [name, value] of Object.entries(attributes)) if (field.getAttribute(name) !== value) faults.push(`${what}: ${name} is ${field.getAttribute(name)}`);
                if (field.hasAttribute("name")) faults.push(`${what}: has a name`);
                if (field.type !== "text") faults.push(`${what}: is of type ${field.type}`);
                const said = { id: field.id, placeholder: field.placeholder, "aria-label": field.getAttribute("aria-label") ?? "", title: field.title, label: [...(field.labels ?? [])].map((label) => label.textContent).join(" ") };
                for (const [where, text] of Object.entries(said)) if (reads.test(text)) faults.push(`${what}: its ${where} says "${text}"`);
                if (!said["aria-label"].trim()) faults.push(`${what}: nothing is said to a screen reader`);
                if (!field.placeholder) faults.push(`${what}: no example`);
            }
            if (fields.length !== 1) faults.push(`${fields.length} text fields, not 1`);
            const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).map((rule) => rule.selectorText ?? "");
            for (const button of ["credentials-auto-fill-button", "contacts-auto-fill-button"]) if (!rules.some((selector) => selector.includes(`input[data-form-type="other"]::-webkit-${button}`))) faults.push(`no style rule keeps Safari's ${button} out of a field`);
            return faults;
        },
        { attributes: QUIET_ATTRIBUTES, words: WORDS_A_MANAGER_READS.source },
    );
await step("the field that takes who to add is nobody's sign-in to this engine, and is left as the tab changes", async () => {
    await open("people", toggle);
    const faults = await loud();
    check(faults.length === 0, `a field a password manager would read as a sign-in's: ${faults.join("; ")}`);
    // (Typed into as a person would; then the address goes to another tab with no press, as Back does. What is
    // counted is the page itself taking the focus away: an engine's own blur of a field that is taken out of the
    // page, which Chromium has and Safari has not, is not the page leaving it.)
    const field = page.locator("#page input").first();
    await field.click();
    await field.pressSequentially("dav");
    check(await field.evaluate((one) => document.activeElement === one && one.value === "dav"), "what was typed is not in the field, or the field is not the one in use");
    await field.evaluate((one) => {
        window.__leftByPage = 0;
        one.blur = () => (window.__leftByPage++, HTMLElement.prototype.blur.call(one));
    });
    await page.evaluate(() => (location.hash = "#/acme-treasury/waiting"));
    await page.waitForSelector('#tab[data-tab="waiting"]', { timeout: 15000 });
    check((await page.evaluate(() => window.__leftByPage)) >= 1, "the tab changed and the page did not leave the field first");
});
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
        return { window: [window.innerWidth, window.innerHeight], page: document.documentElement.scrollHeight, scrolled: Math.round(window.scrollY), approve: box(".decide [data-do=approve]"), reject: box(".decide [data-do=reject]"), send: box(".decide [data-do=send]"), said: box(".decide #said"), caution: box(".decide [data-caution]"), anyCaution: box("[data-caution]"), tabs: bar && getComputedStyle(bar).display !== "none" ? Math.round(bar.getBoundingClientRect().top) : null, wide: document.documentElement.scrollWidth - window.innerWidth };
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
// A SAVE WHOSE PROPOSAL IS THE PERSON'S TO SEND AS IT IS: nothing took effect yet, and the page takes the person to
// where it does. (Pressed as a person would: the switch, Save, the confirmation.)
alone = true;
long = true;
await step('a save whose proposal is the person\'s to send as it is opens that proposal: what it still takes is said beside "Send now", both in the window (390x844); "Saved" is said nowhere; and Back is the People tab', async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    await open("people", toggle);
    await page.click(toggle);
    await page.click('[data-do="save"]');
    await page.waitForSelector("[data-preview]");
    await page.click('[data-do="save"]');
    // (What the page says of the save, wherever it says it.)
    await page.waitForSelector("#said", { timeout: 15000 });
    const hash = new URL(page.url()).hash;
    check(hash === "#/acme-treasury/waiting/53", `after the save the address is ${hash}, and the page says: ${await text("#said")}`);
    await page.waitForSelector(".decide [data-do=send]", { timeout: 15000 });
    const said = await text(".decide #said");
    check(said === "Proposed as number 53. It takes effect when you press Send now.", `beside the proposal's controls: ${said}`);
    check((await text(".decide [data-do=send]")) === "Send now", `the control says "${await text(".decide [data-do=send]")}"`);
    const m = await held();
    check(m.page > 2 * m.window[1], `the page is ${m.page} high in a window of ${m.window[1]}: not long enough to say anything`);
    for (const what of ["said", "send"]) inWindow(m, what);
    check(m.said.bottom <= m.send.top, `what it still takes ends at y ${m.said.bottom}, "Send now" begins at ${m.send.top}`);
    const all = (await page.locator("#page").innerText()).replace(/\s+/g, " ");
    check(!/saved/i.test(all), `the page says "saved": …${all.slice(Math.max(0, all.search(/saved/i) - 60), all.search(/saved/i) + 40)}…`);
    await page.screenshot({ path: path.join(SHOTS, "save-opens-proposal.png") }).catch(() => {});
    // THE BROWSER'S OWN BACK.
    await page.goBack();
    check(page.url().startsWith(`${APP}/`) && new URL(page.url()).hash === "#/acme-treasury/people", `Back went to ${page.url()}`);
    await page.waitForSelector(`#tab[data-tab="people"] ${toggle}`, { timeout: 15000 });
    check((await page.locator(toggle).getAttribute("aria-checked")) === "false", "back on the People tab, what was changed is still on it as not saved");
});
alone = false;
long = false;
// THE WAITING LIST CHANGES BY WHAT THE ACCOUNT'S OTHER PEOPLE DO: its hooks tell the page, and no clock reads.
watched = true;
await page.setViewportSize({ width: 1100, height: 1000 });
const readings = () => page.evaluate(() => globalThis.__read ?? 0);
await step("told by its hooks that what waits in the account changed, the page reads its lists again", async () => {
    await open("waiting", '[data-proposal="51"]');
    const watches = await page.evaluate(() => (globalThis.__watches ?? []).map((watch) => `${watch.account}${watch.closed ? ", closed" : ""}`));
    check(watches.length === 1 && watches[0] === "acme-treasury", `the page's watches: [${watches.join("; ")}], not one, open, of acme-treasury`);
    const before = await readings();
    await page.evaluate(() => globalThis.__watches[0].fn({ followed: true }));
    const read = await page.waitForFunction((n) => (globalThis.__read ?? 0) > n, before, { timeout: 5000 }).then(() => true, () => false);
    check(read, `told that what waits changed, the page read nothing (${before} reading(s) before, ${await readings()} after)`);
});
await step("the Waiting list asks nothing while nothing happens: a minute of the page's own clock passes and it reads nothing", async () => {
    await page.clock.install();
    await open("waiting", '[data-proposal="51"]');
    const before = await readings();
    check(before >= 1, "the list is drawn and nothing was read for it: the count says nothing");
    await page.clock.runFor(61_000);
    const after = await readings();
    check(after === before, `over 61 s of the page's clock the page read its lists ${after - before} time(s) that nobody asked for`);
});
check(errors.length === 0 || (console.log(`page errors: ${errors.join(" | ").slice(0, 400)}`), failed++, true), "");
await browser.close();
console.log(`${n - Math.min(failed, n)} of ${n} steps passed (${ENGINE})${plant ? ` (PLANT=${plant})` : ""}`);
process.exit(failed ? 1 : 0);
