// PICTURES OF THE MOCK, and a check that each state says what it should. The mock's folder in a headless browser;
// the network is this script (every request is answered from the folder; nothing is listened on, nothing leaves).
//
//   cd <a directory with node_modules/playwright-core> && node <a copy of this file there> <mock dir> <pictures dir>
//   CHROME=<path> for another browser.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

const MOCK = path.resolve(process.argv[2]);
const OUT = path.resolve(process.argv[3]);
fs.mkdirSync(OUT, { recursive: true });
const APP = "https://hosts.mock.localhost";
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const LOOKS = [
    { name: "wide-light", width: 1100, height: 800, scheme: "light" },
    { name: "wide-dark", width: 1100, height: 800, scheme: "dark" },
    { name: "narrow-light", width: 390, height: 780, scheme: "light" },
    { name: "narrow-dark", width: 390, height: 780, scheme: "dark" },
];
const said = (page) => page.locator("#said").innerText();
const is = (got, want, what) => {
    if (got !== want) throw new Error(`${what}: "${got}", not "${want}"`);
};
/** The states, in the story's order: where it starts, what is pressed, what must be on the screen. */
const STATES = [
    { n: "01", name: "nobody-yet", at: "me=alice&as=larimerllc&state=empty", check: async (p) => is(await p.locator(".empty").innerText(), "Nobody yet. Until somebody is added, nobody can write files for larimerllc.", "the empty list") },
    { n: "02", name: "adding-alice", at: "me=alice&as=larimerllc&state=empty&typed=alice", check: async (p) => is(await p.locator("input[name=person]").inputValue(), "alice", "what is typed") },
    {
        n: "03",
        name: "proposed",
        at: "me=alice&as=larimerllc&state=empty&typed=alice",
        act: (p) => p.click("[data-do=add]"),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the page says");
            is(await p.locator("#said").getAttribute("data-kind"), "proposed", "its kind");
            is(await p.locator("[data-waiting=alice] small").innerText(), "Proposed by alice · 1 of 2 approvals", "the waiting row");
            is(await p.locator("[data-writer]").count(), 0, "people listed before the approval");
        },
    },
    { n: "04", name: "approver-reads", at: "view=approve&me=bob&state=proposed", check: async (p) => is(await p.locator(".sheet b").innerText(), "Let alice write files for larimerllc", "the sentence an approver reads") },
    { n: "05", name: "approved-and-sent", at: "view=approve&me=bob&state=proposed", act: (p) => p.click("[data-do=approve]"), check: async (p) => is(await said(p), "Approved and sent.", "what the page says") },
    { n: "06", name: "listed", at: "me=bob&as=larimerllc&state=listed", check: async (p) => is(await p.locator("[data-writer=alice] small").innerText(), "Since Dec 14 · approved by alice and bob", "the listed row") },
    {
        n: "07",
        name: "removal-proposed",
        at: "me=bob&as=larimerllc&state=listed",
        act: (p) => p.click("[data-remove=alice]"),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the page says");
            is(await p.locator("[data-writer=alice] .chip").innerText(), "Removal waiting for approval", "the row");
        },
    },
    { n: "08", name: "writer-as-herself", at: "me=alice&state=listed", check: async (p) => is(await p.locator("[data-leave=larimerllc]").innerText(), "Stop writing for larimerllc", "the writer's own button") },
    { n: "09", name: "stop-writing-asked", at: "me=alice&state=listed", act: (p) => p.click("[data-leave=larimerllc]"), check: async (p) => is(await p.locator(".sheet b").innerText(), "Stop writing files for larimerllc?", "the question") },
    {
        n: "10",
        name: "stopped-writing",
        at: "me=alice&state=listed",
        act: async (p) => (await p.click("[data-leave=larimerllc]"), await p.click("[data-do=leave]")),
        check: async (p) => {
            is(await said(p), "You no longer write files for larimerllc.", "what the page says");
            is(await p.locator("[data-writes-for]").count(), 0, "accounts she still writes for");
        },
    },
    { n: "11", name: "not-on-the-list", at: "view=files&me=carol&as=larimerllc&state=listed", check: async (p) => is(await said(p), "carol is not allowed to write files for larimerllc. Nothing was uploaded.", "the refusal") },
    { n: "12", name: "one-person", at: "me=dave&state=own", check: async (p) => is(await p.locator("[data-writer=erin] small").innerText(), "Since Dec 12 · added by you", "one person's list") },
    {
        n: "13",
        name: "one-person-adds",
        at: "me=dave&state=own&typed=bob",
        act: (p) => p.click("[data-do=add]"),
        check: async (p) => {
            is(await said(p), "bob may write files for dave now.", "what the page says");
            is(await p.locator("#said").getAttribute("data-kind"), "done", "its kind (no approvals for one person)");
        },
    },
    { n: "14", name: "provide-hosting", at: "view=provider&me=acmehosting", check: async (p) => is(await p.locator("h1").innerText(), "Provide hosting", "the head") },
    { n: "15", name: "registered", at: "view=provider&me=acmehosting", act: (p) => p.click("[data-do=register]"), check: async (p) => is(await p.locator("h1").innerText(), "acmehosting is a provider", "the head") },
];
const PLUMBING = /host key|root update|session|signature|multi-?sig|auth service|\baction\b|pssz|\bcid\b/i;

const browser = await chromium.launch({ executablePath: exe, headless: true });
let failed = 0;
for (const look of LOOKS) {
    const context = await browser.newContext({ viewport: { width: look.width, height: look.height }, deviceScaleFactor: 2, colorScheme: look.scheme });
    const problems = [];
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        const file = path.join(MOCK, url.pathname === "/" ? "index.html" : url.pathname);
        if (url.origin !== APP || !file.startsWith(MOCK) || !fs.existsSync(file)) return problems.push(`asked for ${url.href}`), route.abort();
        return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: fs.readFileSync(file) });
    });
    const page = await context.newPage();
    page.on("pageerror", (e) => problems.push(`script: ${e.message}`));
    for (const s of STATES) {
        try {
            // (The scheme is the device's here, as "Auto" takes it; `?scheme=` is for looking by hand.)
            await page.goto(`${APP}/?${s.at}`);
            await page.locator("#page > *").first().waitFor();
            if (s.act) await s.act(page);
            await s.check(page);
            const text = await page.locator("body").innerText();
            if (PLUMBING.test(text)) throw new Error(`plumbing words on the screen: ${PLUMBING.exec(text)[0]}`);
            const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            if (over > 0) throw new Error(`the page is ${over}px wider than the screen`);
            const small = await page.locator("button:visible, .tabs a:visible").evaluateAll((all) => all.filter((b) => b.getBoundingClientRect().height < 38).map((b) => b.textContent));
            if (small.length) throw new Error(`controls under 38px high: ${small.join(", ")}`);
            await page.screenshot({ path: path.join(OUT, `social-hosts-writers-${s.n}-${s.name}-${look.name}.png`), fullPage: true });
            console.log(`ok    ${look.name} ${s.n} ${s.name}`);
        } catch (e) {
            failed++;
            console.log(`FAIL  ${look.name} ${s.n} ${s.name}: ${e.message.split("\n")[0]}`);
        }
    }
    if (problems.length) (failed++, console.log(`FAIL  ${look.name}: ${problems.join("; ")}`));
    await context.close();
}
await browser.close();
console.log(failed ? `${failed} FAILED` : "all states drawn");
process.exit(failed ? 1 : 0);
