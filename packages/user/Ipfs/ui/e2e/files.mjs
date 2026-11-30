// The files-and-jobs app end to end on a local node (demo/local-node/node.sh
// start, which also offers the compilers): a new account adds a C++ and a
// Rust source file to its home, edits one in the page, builds each with the
// provider's tools (compiler job, then linker job), runs the programs from
// the jobs that made them, saves one to its home, and deletes a job. Every
// job is reserved on chain through the app's plugin and its result is posted
// by the node.
//
// Usage: node files.mjs [name] [port]        (needs playwright-core)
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

await step("a source file opens in the page, is edited and saved back to the home", async () => {
    await row("hello.cpp").locator("td > button").first().click();
    const text = page.locator('textarea[data-testid="viewer-text"]');
    await text.waitFor({ timeout: 30000 });
    const before = await text.inputValue();
    if (!before.includes("hello from C++")) throw new Error("the file's text is not shown");
    await snap("viewer");
    await text.fill(before.replace("hello from C++", "edited in the page"));
    await page.locator("button", { hasText: /^Save$/ }).click();
    await page.locator('[data-testid="viewer-title"]').waitFor({ state: "detached", timeout: 60000 });
    await page.waitForTimeout(1500);
});

await step("a folder is made", async () => {
    await page.locator("button", { hasText: "New folder" }).click();
    await page.fill("#folder-name", "notes");
    await page.locator("button", { hasText: /^Create$/ }).click();
    await row("notes").waitFor({ timeout: 60000 });
});

await step("hello.cpp is built as two jobs; the program stays with the job that made it", async () => {
    await row("hello.cpp").locator("button", { hasText: /Compile$/ }).click();
    await idle();
    const said = await activity();
    if (!/Done: hello\.wasm is with job \d+/.test(said)) throw new Error("the build did not finish");
    await outputs("hello.wasm").waitFor({ timeout: 30000 });
    if (await row("hello.wasm").count()) throw new Error("the program was put in the home without being asked");
    await snap("built");
    return said.split("\n").filter((l) => l.includes("billed")).map((l) => l.replace(/ \(finished.*/, "")).join("; ");
});

let builtJob;
await step("the program is run from the job's outputs and prints the edited line", async () => {
    builtJob = Number((await activity()).match(/is with job (\d+)/)[1]);
    await outputs("hello.wasm").locator("button", { hasText: "Run" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("edited in the page: 42")) throw new Error("unexpected output: " + said.slice(-200));
    return JSON.stringify(said.trim().split("\n").pop());
});

await step("Save to home puts the program in the home, marked with the job that made it", async () => {
    await page.locator(`[data-testid="job-${builtJob}"]`).click();
    await outputs("hello.wasm").locator("button", { hasText: "Save to home" }).click();
    await row("hello.wasm").waitFor({ timeout: 60000 });
    await row("hello.wasm").locator(`text=job ${builtJob}`).waitFor({ timeout: 30000 });
    await snap("saved");
    return `hello.wasm, job ${builtJob}`;
});

await step("greet.rs is built by rustc.wasm and wasm-ld.wasm, and runs", async () => {
    await row("greet.rs").locator("button", { hasText: /Compile$/ }).click();
    await idle();
    if (!/Done: greet\.wasm is with job \d+/.test(await activity())) throw new Error("the build did not finish");
    await outputs("greet.wasm").locator("button", { hasText: "Run" }).click();
    await idle();
    const said = await activity();
    if (!said.includes("hello from Rust: 42")) throw new Error("unexpected output");
    return JSON.stringify(said.trim().split("\n").pop());
});

await step("deleting a job removes it; what was saved to the home stays", async () => {
    const before = await page.locator('[data-testid^="job-"]').count();
    await page.locator(`[data-testid="job-${builtJob}"]`).click();
    await page.locator("button", { hasText: "Delete job" }).click();
    await page.locator(`[data-testid="job-${builtJob}"]`).waitFor({ state: "detached", timeout: 60000 });
    await row("hello.wasm").waitFor({ timeout: 10000 });
    await snap("after-delete");
    return `${before} jobs before, ${await page.locator('[data-testid^="job-"]').count()} after; run time billed ${(await page.textContent('[data-testid="run-time"]')).trim()}`;
});

await browser.close();
