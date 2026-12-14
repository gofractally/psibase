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
    {
        n: "01",
        name: "provide-hosting",
        at: "view=provider&me=acmehost",
        check: async (p) => {
            is(await p.locator("h1").innerText(), "Provide hosting", "the head");
            is(await p.locator("input[name=kind]:checked").inputValue(), "state", "the kind chosen first");
            is(await p.locator("[data-upstream=northhost] .from").innerText(), "0.20 PSI a day", "North Host's fee for that kind");
            is(await p.locator("[data-through-cost]").innerText(), "Each of them has to approve you. Once connected you pay 0.80 PSI a day in all.", "what connecting costs");
        },
    },
    {
        n: "02",
        name: "the-other-kind",
        plumbing: true,
        at: "view=provider&me=acmehost&details=1",
        act: (p) => p.click("input[name=kind][value=replay]"),
        check: async (p) => {
            is(await p.locator("[data-upstream=northhost] .from").innerText(), "0.80 PSI a day", "North Host's fee for the other kind");
            is(await p.locator("[data-through-cost]").innerText(), "Each of them has to approve you. Once connected you pay 2.00 PSI a day in all.", "what connecting costs");
            is(await p.locator("details p").innerText(), "Keeps the current state: a delta state provider. Replays every transaction: an action replay provider. The provider you connect through knows which one you are.", "what Details says");
        },
    },
    {
        n: "03",
        name: "registered-waiting",
        at: "view=provider&me=acmehost",
        act: (p) => p.click("[data-do=register]"),
        check: async (p) => {
            is(await p.locator("h1").innerText(), "acmehost is registered", "the head");
            is(await said(p), "acmehost is registered. It waits for approval.", "what the page says");
            is(await p.locator("[data-through=northhost] small").innerText(), "Waiting for North Host to approve you", "the first line");
            is(await p.locator("[data-through=betaprod] small").innerText(), "Waiting for Beta to approve you", "the second line");
        },
    },
    {
        n: "04",
        name: "asking-to-connect",
        at: "view=through&me=northhost&state=pending",
        check: async (p) => {
            is(await p.locator("[data-asking=acmehost] small").innerText(), "acmehost · keeps the current state · would pay you 0.20 PSI a day", "who asks");
            is(await p.locator("[data-connected=tinyhost] small").innerText(), "Behind by 12 blocks · 180 ms · keeps the current state · 0.20 PSI a day", "one that is behind");
            is(await p.locator("[data-connected=oldhost] small").innerText(), "Disconnected since Dec 13, 14:02 · keeps the current state · 0.20 PSI a day", "one that is disconnected");
            is(await p.locator("[data-connected=acmehost]").count(), 0, "connected before the approval");
        },
    },
    {
        n: "05",
        name: "approved",
        at: "view=through&me=northhost&state=pending",
        act: (p) => p.click("[data-approve=acmehost]"),
        check: async (p) => {
            is(await said(p), "Approved. Acme Hosting can connect through you now.", "what the page says");
            is(await p.locator("[data-asking]").count(), 0, "who still asks");
            is(await p.locator("[data-connected=acmehost]").getAttribute("data-status"), "sync", "what it says of the new one");
        },
    },
    {
        n: "06",
        name: "one-approved",
        at: "view=provider&me=acmehost&state=partly",
        check: async (p) => {
            is(await p.locator("h1").innerText(), "acmehost is a provider", "the head");
            is(await p.locator("[data-through=northhost] small").innerText(), "Approved · keeps the current state · 0.20 PSI a day", "the approved line");
            is(await p.locator("[data-through=betaprod]").getAttribute("data-state"), "waiting", "the other line");
        },
    },
    {
        n: "07",
        name: "network",
        at: "view=network&me=alice",
        check: async (p) => {
            is(await p.locator("[data-place]").innerText(), "You connect through Acme Hosting, which connects through North Host, then Alpha.", "the person's place");
            is(await p.locator("[data-node=alice]").getAttribute("data-depth"), "3", "how deep the person's leaf is");
            is(await p.locator("[data-node=oldhost] small").innerText(), "Provider · keeps the current state · Disconnected since Dec 13, 14:02", "a disconnected one");
        },
    },
    { n: "08", name: "network-terminal", at: "view=terminal&me=alice", check: async (p) => is((await p.locator("pre").innerText()).includes("      + alice (you)"), true, "the person's leaf in the terminal") },
    { n: "09", name: "your-providers", at: "me=alice", check: async (p) => (is(await p.locator("h1").innerText(), "Your providers", "the head"), is(await p.locator("[data-balance]").innerText(), "12.40 PSI", "the balance")) },
    {
        n: "10",
        name: "money-added",
        at: "me=alice",
        act: (p) => p.click("[data-do=pay]"),
        check: async (p) => (is(await said(p), "5.00 PSI paid in advance to Acme Hosting.", "what the page says"), is(await p.locator("[data-balance]").innerText(), "17.40 PSI", "the balance after")),
    },
    {
        n: "11",
        name: "limit-for-a-shared-account",
        at: "me=bob&as=larimerllc",
        act: async (p) => (await p.fill("input[name=limit]", "8.00"), await p.click("[data-do=limit]")),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the page says");
            is(await p.locator("[data-limit]").innerText(), "Acme Hosting may take at most 5.00 PSI a month. Lowering it counts from next month.", "the limit that holds until it is approved");
        },
    },
];
const PLUMBING = /host key|root update|session|signature|multi-?sig|auth service|\baction\b|pssz|\bcid\b|\bcap\b|deposit|writer|delta|replay provider/i;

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
            if (!s.plumbing && PLUMBING.test(text)) throw new Error(`plumbing words on the screen: ${PLUMBING.exec(text)[0]}`);
            const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            if (over > 0) throw new Error(`the page is ${over}px wider than the screen`);
            const small = await page.locator("button:visible, .tabs a:visible, a.btn:visible").evaluateAll((all) => all.filter((b) => b.getBoundingClientRect().height < 38).map((b) => b.textContent));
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
