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
    { n: "01", name: "provide-hosting", at: "view=provider&me=acmehosting", check: async (p) => is(await p.locator("h1").innerText(), "Provide hosting", "the head") },
    { n: "02", name: "registered", at: "view=provider&me=acmehosting", act: (p) => p.click("[data-do=register]"), check: async (p) => (is(await p.locator("h1").innerText(), "acmehosting is a provider", "the head"), is(await said(p), "acmehosting is registered.", "what the page says")) },
    { n: "03", name: "your-providers", at: "me=alice", check: async (p) => (is(await p.locator("h1").innerText(), "Your providers", "the head"), is(await p.locator("[data-balance]").innerText(), "12.40 PSI", "the balance")) },
    {
        n: "04",
        name: "money-added",
        at: "me=alice",
        act: (p) => p.click("[data-do=pay]"),
        check: async (p) => (is(await said(p), "5.00 PSI paid in advance to Acme Hosting.", "what the page says"), is(await p.locator("[data-balance]").innerText(), "17.40 PSI", "the balance after")),
    },
    {
        n: "05",
        name: "limit-for-a-shared-account",
        at: "me=bob&as=larimerllc",
        act: async (p) => (await p.fill("input[name=limit]", "8.00"), await p.click("[data-do=limit]")),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the page says");
            is(await p.locator("[data-limit]").innerText(), "Acme Hosting may take at most 5.00 PSI a month. Lowering it counts from next month.", "the limit that holds until it is approved");
        },
    },
];
const PLUMBING = /host key|root update|session|signature|multi-?sig|auth service|\baction\b|pssz|\bcid\b|\bcap\b|deposit|writer/i;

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
