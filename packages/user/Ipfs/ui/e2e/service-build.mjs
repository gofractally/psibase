// Building a psibase service, on a local node (demo/local-node/node.sh start,
// which offers the compilers and the service SDK): a new account adds a
// one-file C++ service to its home and builds it twice, once in the page
// itself and once as jobs on the provider, with the same compilers and
// command lines. The two results are compared.
//
// Usage: SERVICE=<path to greeter.cpp> node service-build.mjs [name] [port]
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const name = process.argv[2] ?? "dev" + Date.now().toString(36).slice(-6);
const port = process.argv[3] ?? "8443";
const root = `psibase.localhost:${port}`;
const shots = process.env.SHOTS ?? path.join(os.homedir(), "psibase-local/shots");
fs.mkdirSync(shots, { recursive: true });
const exe = path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
    "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 1200 } });
const page = await context.newPage();
const log = [];
page.on("console", (m) => { if (m.type() !== "log") log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`); });
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("response", (r) => { if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 140)}`); });
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal",
    hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true } });

let n = 0;
const snap = async (label) => { await page.waitForTimeout(400); await page.screenshot({ path: `${shots}/jobs-${String(++n).padStart(2, "0")}-${label}.png` }); };
const activity = () => page.locator('[data-testid="activity-log"]').textContent();
const step = async (label, fn) => {
    const t0 = Date.now();
    try {
        const out = await fn();
        console.log(`ok   ${label}${out ? " — " + out : ""} (${((Date.now() - t0) / 1000).toFixed(1)} s)`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log("     at " + page.url());
        await page.screenshot({ path: `${shots}/jobs-fail.png` });
        console.log("     activity: " + (await activity().catch(() => "")).slice(-900));
        for (const l of log.slice(-20)) console.log("     " + l);
        await browser.close();
        process.exit(1);
    }
};

const source = process.env.SERVICE ?? path.join(os.homedir(), "psibase-verify-lean/demo/local-node/examples/greeter.cpp");
// A file's row in the home, and a file among a job's outputs
const row = (file) => page.locator("tr", { has: page.locator(`td > button:text-is("${file}")`) });
const outputs = (file) => page.locator('[data-testid^="outputs-"] > div', { has: page.locator(`span:has-text("${file}")`) }).last();
const idle = () => page.locator('[data-testid="activity"]', { hasText: "Last activity" }).waitFor({ timeout: 240000 });

await step("a new account signs up and lands on its empty home", async () => {
    await page.goto(`https://ipfs.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])");
    await page.fill("#start-name", name);
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: 60000 });
    await page.click("#acct-providers button >> nth=0");
    await page.waitForSelector("#login", { timeout: 30000 });
    await page.fill("#login", name);
    await page.click("#approve");
    await page.waitForURL((u) => u.host === `ipfs.${root}`, { timeout: 90000 });
    await page.waitForSelector("text=Your home is empty", { timeout: 90000 });
});

const local = (file) => page.locator('[data-testid="local-files"] > div > div', { has: page.locator(`span:has-text("${file}")`) }).last();
const sizeIn = async (locator) => (await locator.locator("span span").first().textContent()).trim();

await step("a one-file service is added to the home", async () => {
    await page.setInputFiles("#file-picker", source);
    await row("greeter.cpp").locator("button", { hasText: "Compile here" }).waitFor({ timeout: 120000 });
});

let here;
await step("the service is compiled and linked in the browser", async () => {
    await row("greeter.cpp").locator("button", { hasText: "Compile here" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("greeter.wasm is in this browser only")) throw new Error("the build did not finish");
    here = await sizeIn(local("greeter.wasm"));
    await snap("service-built-here");
    return said.split("\n").filter((l) => /^(clang|wasm-ld|Done)/.test(l)).join(" | ") + ` | ${here}`;
});

await step("built again in the browser, with everything already fetched", async () => {
    await row("greeter.cpp").locator("button", { hasText: "Compile here" }).click();
    await idle();
    return (await activity()).split("\n").filter((l) => /^(clang|wasm-ld|Done)/.test(l)).join(" | ");
});

await step("the same service is built as two jobs on the provider; the result is the same size", async () => {
    await row("greeter.cpp").locator("button", { hasText: /Compile$/ }).click();
    await idle();
    const said = await activity();
    if (!/Done: greeter\.wasm is with job \d+/.test(said)) throw new Error("the build did not finish");
    const there = await sizeIn(outputs("greeter.wasm"));
    console.log("     job " + said.match(/is with job (\d+)/)[1]);
    if (there !== here) throw new Error(`the browser made ${here}, the provider ${there}`);
    return said.split("\n").filter((l) => l.includes("billed")).map((l) => l.replace(/ \(finished.*/, "")).join("; ") + ` | ${there}`;
});

await browser.close();
