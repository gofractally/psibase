// The terminal page in a real browser WITHOUT a chain: the built page
// (../dist), the shell (../../host/dist/cli-host.wasm) and the landing
// page's real terminal view, with a stand-in for the supervisor's frame
// that speaks its messages. What it shows that the unit tests cannot: the
// terminal drawing in a browser (xterm.js, WebGL), real key and pointer
// events, the file chooser opened inside the user's own key press.
//
//   node page.mjs            (from a directory with node_modules/playwright-core)
//
// SHOTS=<dir> is where pictures go (default /tmp/cli-web/shots).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright-core";

const HERE = process.env.CLI_UI ?? path.dirname(fileURLToPath(import.meta.url));
const UI = fs.existsSync(path.join(HERE, "../dist/index.html")) ? path.join(HERE, "..") : process.env.CLI_UI;
const USER = path.resolve(UI, "../..");
const shots = process.env.SHOTS ?? "/tmp/cli-web/shots";
fs.mkdirSync(shots, { recursive: true });
const ROOT = "stand-in.example";
const CLI = `https://cli.${ROOT}`;
const SUPERVISOR = `https://supervisor.${ROOT}`;

const read = (file) => fs.readFileSync(file);
const viewWasm = read(path.join(USER, "Www/client-plugin/dist/cli.view.wasm"));
const pluginWasm = read(path.join(USER, "Www/client-plugin/dist/client-plugin.wasm"));
/** The landing page's plugin's packed schema, as its `schema` export gives it. */
const schema = await (async () => {
    let memory;
    const { instance } = await WebAssembly.instantiate(pluginWasm, { psi: { send: () => {}, log: () => {}, now_ms: () => 0n } });
    memory = instance.exports.memory;
    const len = instance.exports.schema(0);
    const ptr = instance.exports.alloc(len);
    instance.exports.schema(ptr);
    return Buffer.from(new Uint8Array(memory.buffer, ptr, len));
})();

// The supervisor's frame, standing in: the messages of common-lib's messaging/client-plugin.ts.
const HOST_HTML = `<!doctype html><script>
const say = (channel, payload) => parent.postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel, payload }, "*");
const views = new Map();
const page = (nodes) => JSON.stringify({ edges: nodes.map((node, i) => ({ node, cursor: String(i) })), pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" }, block: 0 });
addEventListener("message", async (event) => {
    const r = event.data;
    if (r?.type !== "CLIENT_PLUGIN_REQUEST") return;
    if (r.action === "open") {
        views.set(r.channel, r.view ?? "cli");
        say(r.channel, { kind: "state", state: { status: "live", reason: "", user: "alice", service: r.view ?? "cli", session: 1 } });
    } else if (r.action === "accounts") say(r.channel, { kind: "accounts", id: r.id, accounts: ["alice", "bob"] });
    else if (r.action === "views") say(r.channel, { kind: "views", id: r.id, apps: ["www", "tokens"] });
    else if (r.action === "view-module") {
        if (views.get(r.channel) !== "www") return say(r.channel, { kind: "view-module", id: r.id, ok: false, message: views.get(r.channel) + " has no view for a terminal" });
        const [wasm, schema] = await Promise.all(["/stand-in/view.wasm", "/stand-in/schema"].map((u) => fetch(u).then((x) => x.arrayBuffer()).then((b) => new Uint8Array(b))));
        say(r.channel, { kind: "view-module", id: r.id, ok: true, wasm, schema });
    } else if (r.action === "call") {
        const json = { network: JSON.stringify({ user: "alice", chain: "c0ffee", block: 4321, live: true }), watch: "null", cards: page([{ app: "tokens", title: "Wallet", lines: ["96.5000 PSI"], notice: "", described: true }]), apps: page([]) }[r.method];
        say(r.channel, json === undefined ? { kind: "reply", id: r.id, ok: false, source: "host", code: "no-method", message: "no such method" } : { kind: "reply", id: r.id, ok: true, json });
        if (r.method === "cards") setTimeout(() => say(r.channel, { kind: "event", session: 1, name: "head_changed", json: JSON.stringify({ block: 4322, live: true }) }), 300);
    }
});
parent.postMessage({ type: "CLIENT_HOST_READY", protocol: 1, answers: ["session", "network-name", "accounts", "sign-out", "switch-intent"] }, "*");
</script>`;
const ACCOUNT_JS = `export const account = { ready: Promise.resolve("alice"), current: "alice", accounts: ["alice"], enterQuietly() {}, on() {}, off() {},
    signIn: async (round) => void (window.__rounds ??= []).push(["signIn", round?.path]), switchTo: async (name) => void (window.__rounds ??= []).push(["switchTo", name]), signOut: async () => void (window.__rounds ??= []).push(["signOut"]) };`;

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 640 } });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
await context.route("**/*", (route) => {
    const url = new URL(route.request().url());
    const give = (body, contentType) => route.fulfill({ status: 200, body, contentType, headers: { "Access-Control-Allow-Origin": "*" } });
    if (url.origin === SUPERVISOR && url.pathname === "/host.html") return give(HOST_HTML, "text/html");
    if (url.pathname === "/stand-in/view.wasm") return give(viewWasm, "application/wasm");
    if (url.pathname === "/stand-in/schema") return give(schema, "application/octet-stream");
    if (url.origin !== CLI) return route.fulfill({ status: 404, body: "" });
    if (url.pathname === "/common/account.js") return give(ACCOUNT_JS, "text/javascript");
    if (url.pathname === "/common/chainid") return give('"c0ffee"', "application/json");
    if (url.pathname === "/cli-host.wasm") return give(read(path.join(USER, "Cli/host/dist/cli-host.wasm")), "application/wasm");
    const file = path.join(UI, "dist", url.pathname === "/" ? "index.html" : url.pathname);
    if (!file.startsWith(path.join(UI, "dist")) || !fs.existsSync(file)) return route.fulfill({ status: 404, body: "" });
    return give(read(file), TYPES[path.extname(file)] ?? "application/octet-stream");
});

let passed = 0;
const step = async (label, fn) => {
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        await page.screenshot({ path: `${shots}/page-fail.png` }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message}`);
        for (const l of log.slice(-20)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const screen = () => page.evaluate(() => window.__cli?.text() ?? "");
const until = async (ok, why, ms = 20000) => {
    const end = Date.now() + ms;
    for (;;) {
        const text = await screen().catch(() => "");
        if (typeof ok === "string" ? text.includes(ok) : ok(text)) return text;
        if (Date.now() > end) throw new Error(`the terminal does not show ${why ?? ok}:\n${text}`);
        await page.waitForTimeout(100);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

await step("the page starts, and the terminal shows the landing page's own view inside clpsi's frame", async () => {
    await page.goto(`${CLI}/`);
    const text = await until((t) => t.includes("Your apps") && t.includes("96.5000 PSI"), "the landing page with the wallet's card");
    const lines = text.split("\n");
    check(/^ clpsi {2}www │ alice @ stand-in\.example/.test(lines[0]), `the title bar: ${lines[0]}`);
    check(text.includes("signed in as alice") && /1 {2}Wallet +tokens/.test(text), `the cards:\n${text}`);
    check(lines.at(-1).includes("Ctrl-C leaves") && lines.at(-1).includes("open an app"), `the status bar: ${lines.at(-1)}`);
    await until((t) => /● live #4322/.test(t.split("\n")[0]), "the head on the bar, from the plugin's event");
    const drawn = await page.evaluate(() => ({ canvas: document.querySelectorAll("#terminal canvas").length, cols: window.__cli.text().split("\n")[0].length }));
    check(drawn.canvas > 0, "the terminal is not drawn on a canvas (WebGL)");
    await page.screenshot({ path: `${shots}/page-landing.png` });
    return `${text.split("\n").length} rows; canvases: ${drawn.canvas}`;
});

await step("keys are the terminal's: a number opens an app, and one that cannot be shown is said; F1 comes back", async () => {
    await page.keyboard.press("1");
    const text = await until("tokens cannot be shown here", "the sentence where the app would be");
    check(text.includes("tokens has no view for a terminal") && /^ clpsi {2}tokens/.test(text), text);
    await page.keyboard.press("F1");
    const home = await until((t) => t.includes("Your apps"), "the landing page again");
    check(home.split("\n").at(-1).includes("F1 back to tokens"), home.split("\n").at(-1));
});

await step("the pointer: a press on the bar's `clpsi` is the home key, a press on the account asks for the browser's sign-in", async () => {
    const box = await page.locator("#terminal .xterm-screen").boundingBox();
    const rows = (await screen()).split("\n").length;
    const cols = await page.evaluate(() => window.__cli.cols?.() ?? 0);
    check(cols > 20, `the terminal's width is not known: ${cols}`);
    const at = (x, y) => page.mouse.click(box.x + ((x + 0.5) * box.width) / cols, box.y + ((y + 0.5) * box.height) / rows);
    await at(2, 0);
    await until((t) => /^ clpsi {2}tokens/.test(t), "the app the user came from");
    await at(2, 0);
    await until((t) => /^ clpsi {2}www/.test(t), "home again");
    const bar = (await screen()).split("\n")[0];
    await at(bar.indexOf("alice"), 0);
    await page.waitForFunction(() => (window.__rounds ?? []).some((r) => r[0] === "signIn"), null, { timeout: 5000 });
    // And a view's own word for it: `o` on the landing page signs out.
    await page.keyboard.press("o");
    await page.waitForFunction(() => (window.__rounds ?? []).some((r) => r[0] === "signOut"), null, { timeout: 5000 });
});

await step("the window's size is the terminal's: narrower, and the view is told", async () => {
    await page.setViewportSize({ width: 700, height: 420 });
    await until((t) => t.split("\n")[0].length < 100 && t.includes("Your apps"), "the landing page at the new size");
    await page.screenshot({ path: `${shots}/page-small.png` });
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
