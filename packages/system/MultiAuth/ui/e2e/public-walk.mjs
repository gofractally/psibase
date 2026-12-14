// THE "PUBLIC" WARNING, WALKED ON DUMMY HOOKS. The shared account's page (auth-multi: ../site/index.html and
// page-config.js over the account page's main.js and styles, packages/system/AuthSig/ui/site) in a headless
// browser, with the account page's SAMPLE hooks and the network played by this script: nothing is listened on and
// nothing leaves the machine. It checks what the page SAYS about making an account public:
//   1. the switch, turned on, says at once what public opens, before Save;
//   2. Save's confirmation says it again, with the change, before anything is proposed;
//   3. turning it off (a switch turned back, and an account that is public already) carries no warning;
//   4. whoever is asked to approve reads the same words on the proposal (in the list and opened); a proposal
//      that does not make the account public has none.
// The words themselves come from the plugin (`cautions`), whose tests are in ../../plugin/tests.
//
//   cd <a directory with node_modules/playwright-core> && node <this file> [auth-multi's site-dir] [the account page's site-dir]
//   SHOTS=<dir> for the pictures; CHROME=<path> for another browser.
//   PLANT=<name> serves the page with one fault, and the walk must then FAIL:
//     no-warning        the switch says nothing when turned on
//     no-confirm-words  Save's confirmation leaves the words out
//     warns-off         turning public off warns as turning it on does
//     no-caution        the opened proposal is drawn without what its service cautions
//     no-caution-in-list   the same, in the list
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const here = path.dirname(fileURLToPath(import.meta.url));
const OWN = path.resolve(process.argv[2] ?? path.join(here, "../site"));
const SHARED = path.resolve(process.argv[3] ?? path.join(here, "../../../AuthSig/ui/site"));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "auth-multi-public-walk");
fs.mkdirSync(SHOTS, { recursive: true });
const APP = "https://auth-multi.publicwalk.localhost";
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";

const PLANTS = {
    "no-warning": ["if (edit.public && !r.public) settings.append(", "if (false) settings.append("],
    "no-confirm-words": ["${edit.public && !r.public ? `${PUBLIC_MEANS} ` : \"\"}", ""],
    "warns-off": ["if (edit.public && !r.public) settings.append(", "if (edit.public !== r.public) settings.append("],
    "no-caution": ["(told.cautions ?? [])", "([])"], // (the opened proposal)
    "no-caution-in-list": ["(told.get(p.id).cautions ?? [])", "([])"],
};
const plant = process.env.PLANT;
if (plant && !PLANTS[plant]) throw new Error(`no plant named ${plant}: ${Object.keys(PLANTS).join(", ")}`);
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json" };
const STUB = `export const account = { ready: Promise.resolve("carol"), current: "carol", on: () => {}, manage: () => {} };
export const ownsTab = () => true;
`;
let alreadyPublic = false; // the sample account, as an account that is public already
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
    if (name === "/main.js" && plant) swap(...PLANTS[plant]);
    if (name === "/hooks.js" && alreadyPublic) swap("approvalsNeeded: 2, approvers: 3, public: false", "approvalsNeeded: 2, approvers: 3, public: true");
    return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "text/plain", body });
};

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 1000 } });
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
check(errors.length === 0 || (console.log(`page errors: ${errors.join(" | ").slice(0, 400)}`), failed++, true), "");
await browser.close();
console.log(`${n - Math.min(failed, n)} of ${n} steps passed${plant ? ` (PLANT=${plant})` : ""}`);
process.exit(failed ? 1 : 0);
