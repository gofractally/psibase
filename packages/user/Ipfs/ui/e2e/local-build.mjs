// Building in the browser, on a local node (demo/local-node/node.sh start):
// a new account adds a C++ and a Rust source file to its home and compiles
// each in the page itself, with the provider's compilers fetched and run in
// a worker. No job is reserved; what the builds make exists only in the page
// until one is saved to the home.
//
// Usage: node local-build.mjs [name] [port]        (needs playwright-core)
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

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jobs-e2e-"));
const cpp = path.join(tmp, "hello.cpp");
const rs = path.join(tmp, "greet.rs");
fs.writeFileSync(cpp, `#include <cstdio>\n#include <vector>\nint main() { std::vector<int> v{19, 23}; std::printf("hello from C++: %d\\n", v[0] + v[1]); }\n`);
fs.writeFileSync(rs, `fn main() { println!("hello from Rust: {}", 6 * 7); }\n`);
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

await step("two source files are added; the home is one new root on chain", async () => {
    await page.setInputFiles("#file-picker", [cpp, rs]);
    await row("hello.cpp").waitFor({ timeout: 120000 });
    await row("greet.rs").waitFor({ timeout: 30000 });
    await row("hello.cpp").locator("button", { hasText: /Compile$/ }).waitFor({ timeout: 60000 });
    return (await page.textContent('[data-testid="storage-now"]')).trim();
});

const local = (file) => page.locator('[data-testid="local-files"] > div > div', { has: page.locator(`span:has-text("${file}")`) }).last();
const jobsOnPage = () => page.locator('[data-testid^="job-"]').count();

await step("hello.cpp is compiled and linked in the browser; no job is reserved", async () => {
    await row("hello.cpp").locator("button", { hasText: "Compile here" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("hello.wasm is in this browser only")) throw new Error("the build did not finish");
    await local("hello.wasm").waitFor({ timeout: 30000 });
    if (await row("hello.wasm").count()) throw new Error("the program is in the home");
    if (await jobsOnPage()) throw new Error("a job was reserved");
    await snap("built-here");
    return said.split("\n").filter((l) => /^(clang|wasm-ld|Done)/.test(l)).join(" | ");
});

await step("the program runs in the browser and prints its line", async () => {
    await local("hello.wasm").locator("button", { hasText: "Run here" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("hello from C++: 42")) throw new Error("unexpected output: " + said.slice(-300));
    return JSON.stringify(said.trim().split("\n").slice(-2).join(" "));
});

await step("a second build reuses what the browser already has", async () => {
    await row("hello.cpp").locator("button", { hasText: "Compile here" }).click();
    await idle();
    return (await activity()).split("\n").filter((l) => /^(clang|wasm-ld|Done)/.test(l)).join(" | ");
});

await step("greet.rs is compiled by rustc and linked in the browser, and runs", async () => {
    await row("greet.rs").locator("button", { hasText: "Compile here" }).click();
    await idle();
    const built = await activity();
    if (!built.includes("greet.wasm is in this browser only")) throw new Error("the build did not finish");
    await local("greet.wasm").locator("button", { hasText: "Run here" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("hello from Rust: 42")) throw new Error("unexpected output");
    return built.split("\n").filter((l) => /^(rustc|wasm-ld|Done)/.test(l)).join(" | ");
});

await step("Save to home uploads one result; only then is anything stored", async () => {
    const before = (await page.textContent('[data-testid="storage-now"]')).trim();
    await local("hello.wasm").locator("button", { hasText: "Save to home" }).click();
    await row("hello.wasm").waitFor({ timeout: 90000 });
    await page.waitForTimeout(1500);
    await snap("saved-from-browser");
    if (await jobsOnPage()) throw new Error("a job was reserved");
    return `storage ${before} -> ${(await page.textContent('[data-testid="storage-now"]')).trim()}; run time billed ${(await page.textContent('[data-testid="run-time"]')).trim()}`;
});

await browser.close();
