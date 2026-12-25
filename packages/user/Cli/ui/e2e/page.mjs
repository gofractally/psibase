// The terminal page in a real browser WITHOUT a chain: the built page
// (../dist), the shell (../../host/dist/cli-host.wasm) and the landing
// page's real terminal view. What it shows that the unit tests cannot: the
// terminal drawing in a browser (xterm.js, WebGL), real key and pointer
// events, the browser's rounds of signing in and out, the file chooser
// opened inside the user's own key press.
//
// THE NETWORK IS STOOD IN FOR, and nothing listens anywhere: every address
// is answered here. What stands in is what the page itself speaks to:
//   - the node's word on who is signed in to this app (/common/whoami),
//     which the page's own account module asks (common-lib, built into the
//     page);
//   - the supervisor's frame (/host.html), in the messages of common-lib's
//     messaging/client-plugin.ts: the views' channels, and "sign-out";
//   - the supervisor's sign-in page (/sign-in.html), where a round of the
//     account module goes: one button, which enters the app that asked and
//     sends the person back to the path it named;
//   - the vault's frame (/enter.html), asked before a round leaves.
//
//   [WALK_BROWSER=webkit] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] node page.mjs
//
// The page, the shell and the landing page's modules are the build's (the
// page: `yarn build` here; the modules: `ninja ClientPlugins`, or the cargo
// lines of the root CMakeLists.txt for cli-host, www-client-plugin and
// www-cli-view, copied to their dist folders). CLI_UI=<this ui folder> when
// the script is run from a copy elsewhere. WALK_BROWSER=webkit is
// Playwright's WebKit, which is not Safari. Without PLAYWRIGHT_CORE the
// library is looked for from the directory this is run in.
// SHOTS=<dir> is where pictures go (default /tmp/cli-web/shots).
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";

const HERE = process.env.CLI_UI ?? path.dirname(fileURLToPath(import.meta.url));
const UI = fs.existsSync(path.join(HERE, "../dist/index.html")) ? path.join(HERE, "..") : process.env.CLI_UI;
const USER = path.resolve(UI, "../..");
const shots = process.env.SHOTS ?? "/tmp/cli-web/shots";
fs.mkdirSync(shots, { recursive: true });
const ROOT = "stand-in.example";
const CLI = `https://cli.${ROOT}`;
const SUPERVISOR = `https://supervisor.${ROOT}`;
const VAULT = `https://vault.${ROOT}`;
/** Who the stand-in network says this app is entered as ("": nobody): the node's whoami, the frame, the sign-in page. */
let who = "alice";

const read = (file) => fs.readFileSync(file);
const viewWasm = read(path.join(USER, "Www/client-plugin/dist/cli/cli.wasm"));
const pluginWasm = read(path.join(USER, "Www/client-plugin/dist/client/client-plugin.wasm"));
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

// The supervisor's frame, standing in: the messages of common-lib's messaging/client-plugin.ts, for whoever is signed in.
const hostHtml = (user) => `<!doctype html><script>
const USER = ${JSON.stringify(user)};
const say = (channel, payload) => parent.postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel, payload }, "*");
const views = new Map();
const page = (nodes) => JSON.stringify({ edges: nodes.map((node, i) => ({ node, cursor: String(i) })), pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" }, block: 0 });
addEventListener("message", async (event) => {
    const r = event.data;
    // (The test itself: have the host ask the terminal page, as a plugin's pick_files or read_file would.)
    if (r?.type === "STAND_IN_ASK") return say([...views].find(([, app]) => app === "www")[0], { kind: "host-ask", id: r.id, method: r.method, json: JSON.stringify(r.args) });
    if (r?.type !== "CLIENT_PLUGIN_REQUEST") return;
    if (r.action === "host-answer") return parent.postMessage({ type: "STAND_IN_ANSWER", id: r.id, ok: r.ok, json: r.json }, "*");
    if (r.action === "open") {
        views.set(r.channel, r.view ?? "cli");
        say(r.channel, { kind: "state", state: { status: "live", reason: "", user: USER, service: r.view ?? "cli", session: 1 } });
    } else if (r.action === "accounts") say(r.channel, { kind: "accounts", id: r.id, accounts: ["alice", "bob"] });
    // (The page's account module asks the frame to sign this app out: done, and the network says so from then on.)
    else if (r.action === "sign-out") fetch("/stand-in/sign-out").then(() => say(r.channel, { kind: "sign-out", id: r.id, done: true }));
    else if (r.action === "views") say(r.channel, { kind: "views", id: r.id, apps: ["www", "tokens"] });
    else if (r.action === "view-module") {
        if (views.get(r.channel) !== "www") return say(r.channel, { kind: "view-module", id: r.id, ok: false, message: views.get(r.channel) + " has no view for a terminal" });
        const [wasm, schema] = await Promise.all(["/stand-in/view.wasm", "/stand-in/schema"].map((u) => fetch(u).then((x) => x.arrayBuffer()).then((b) => new Uint8Array(b))));
        say(r.channel, { kind: "view-module", id: r.id, ok: true, wasm, schema });
    } else if (r.action === "call") {
        const json = { network: JSON.stringify({ user: USER, chain: "c0ffee", block: 4321, live: true }), watch: "null", cards: page(USER ? [{ app: "tokens", title: "Wallet", lines: ["96.5000 psi"], notice: "", described: true }] : []), apps: page([]) }[r.method];
        say(r.channel, json === undefined ? { kind: "reply", id: r.id, ok: false, source: "host", code: "no-method", message: "no such method" } : { kind: "reply", id: r.id, ok: true, json });
        if (r.method === "cards") setTimeout(() => say(r.channel, { kind: "event", session: 1, name: "head_changed", json: JSON.stringify({ block: 4322, live: true }) }), 300);
    }
});
parent.postMessage({ type: "CLIENT_HOST_READY", protocol: 1, answers: ["session", "network-name", "accounts", "sign-out", "switch-intent"] }, "*");
</script>`;
// The supervisor's sign-in page, standing in: where a round of the page's account module goes. As the network's own, it
// takes a press only for a round somebody asked for (asked=1), enters the app the address names, and sends the person
// back to the path it names.
const SIGN_IN_HTML = `<!doctype html><title>Sign in</title><body><script>
const q = new URLSearchParams(location.search);
const app = q.get("app");
if (q.get("asked") !== "1" || !app) document.body.textContent = "Nobody asked for this.";
else {
    const enter = document.body.appendChild(document.createElement("button"));
    enter.id = "enter";
    enter.textContent = "Enter " + app + " as alice";
    enter.onclick = () => fetch("/stand-in/enter").then(() => location.assign(location.protocol + "//" + app + "." + location.host.split(".").slice(1).join(".") + (q.get("path") ?? "/")));
}
</script>`;
// The vault's frame, standing in: asked to make ready before a round leaves, it answers at once (the account module waits for it).
const VAULT_HTML = `<!doctype html><script>
addEventListener("message", (e) => e.data?.type === "enter/begin" && e.source.postMessage({ v: 1, id: e.data.id, type: "enter/begun", request: "stand-in" }, e.origin));
</script>`;

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 640 }, acceptDownloads: true });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
await context.route("**/*", (route) => {
    const url = new URL(route.request().url());
    const give = (body, contentType) => route.fulfill({ status: 200, body, contentType, headers: { "Access-Control-Allow-Origin": "*" } });
    if (url.origin === SUPERVISOR && url.pathname === "/host.html") return give(hostHtml(who), "text/html");
    if (url.origin === SUPERVISOR && url.pathname === "/sign-in.html") return give(SIGN_IN_HTML, "text/html");
    if (url.origin === SUPERVISOR && url.pathname === "/stand-in/sign-out") return (who = ""), give("", "text/plain");
    if (url.origin === SUPERVISOR && url.pathname === "/stand-in/enter") return (who = "alice"), give("", "text/plain");
    if (url.origin === VAULT && url.pathname === "/enter.html") return give(VAULT_HTML, "text/html");
    if (url.pathname === "/stand-in/view.wasm") return give(viewWasm, "application/wasm");
    if (url.pathname === "/stand-in/schema") return give(schema, "application/octet-stream");
    if (url.origin !== CLI) return route.fulfill({ status: 404, body: "" });
    if (url.pathname === "/common/whoami") return give(JSON.stringify({ account: who || null }), "application/json");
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
    const text = await until((t) => t.includes("Your apps") && t.includes("96.5000 psi"), "the landing page with the wallet's card");
    const lines = text.split("\n");
    check(/^ clpsi {2}www │ alice @ stand-in\.example/.test(lines[0]), `the title bar: ${lines[0]}`);
    // (By the name a person reads, never the account's name beside it: src/terminal.test.ts.)
    check(text.includes("signed in as alice") && /1 {2}Wallet/.test(text) && !/Wallet +tokens/.test(text), `the cards:\n${text}`);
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

/** The supervisor's sign-in page is what the browser shows, for this app; its one button is pressed, and the terminal is back as alice. */
const throughSignIn = async () => {
    await page.waitForURL((u) => u.origin === SUPERVISOR && u.pathname === "/sign-in.html", { timeout: 10000 });
    const enter = page.locator("#enter");
    await enter.waitFor({ timeout: 10000 }).catch(async () => check(false, `the sign-in page takes no press: "${await page.locator("body").innerText()}" at ${page.url()}`));
    check((await enter.innerText()) === "Enter cli as alice", `the sign-in page was asked for another app: ${await enter.innerText()}`);
    await enter.click();
    await page.waitForURL(`${CLI}/`, { timeout: 10000 });
    const text = await until((t) => t.includes("Your apps") && t.includes("96.5000 psi"), "the landing page again, after the round");
    check(/^ clpsi {2}www │ alice @ stand-in\.example/.test(text), `the title bar after the round: ${text.split("\n")[0]}`);
};

await step("the pointer: a press on the bar's `clpsi` is the home key, a press on the account is the browser's round of signing in", async () => {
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
    await throughSignIn();
});

await step("a view's own words for it: `o` on the landing page signs out, and Enter on its Sign in is the browser's round", async () => {
    // Signing out is the supervisor's frame's to do, asked by the page; done, the page starts again, for nobody.
    await page.keyboard.press("o");
    const nobody = await until((t) => /^ clpsi {2}www │ not signed in @ stand-in\.example/.test(t) && t.includes("▸ Sign in"), "the landing page for nobody, after signing out");
    check(!nobody.includes("signed in as alice") && !nobody.includes("96.5000 psi"), `what was alice's is still shown:\n${nobody}`);
    check(!/[●◍○◌]/.test(nobody.split("\n")[0]), `the bar says something of a connection, for nobody: ${nobody.split("\n")[0]}`);
    await page.keyboard.press("Enter");
    await throughSignIn();
});

await step("the window's size is the terminal's: narrower and shorter, then wide again; the whole screen each time, and a key is answered", async () => {
    /** The landing page from its first row to its last: clpsi's title bar, the view, clpsi's status bar. */
    const whole = (t) => /^ clpsi {2}www │ alice @ stand-in\.example/.test(t.split("\n")[0]) && t.includes("Your apps") && t.split("\n").at(-1).includes("Ctrl-C leaves");
    const cols = () => page.evaluate(() => window.__cli.cols());
    const wide = await cols();
    await page.setViewportSize({ width: 700, height: 420 });
    await until((t) => t.split("\n")[0].length < 100 && whole(t), "the landing page at the narrower size, the title bar its first row and the status bar its last");
    check((await cols()) < wide, `the terminal is as wide as it was: ${await cols()} of ${wide}`);
    await page.screenshot({ path: `${shots}/page-small.png` });
    await page.setViewportSize({ width: 1100, height: 640 });
    await until((t) => t.split("\n")[0].length > 100 && whole(t), "the landing page at the first size again, the title bar its first row and the status bar its last");
    check((await cols()) === wide, `the terminal is not as wide as it was: ${await cols()} of ${wide}`);
    // And the terminal still answers: a key shows.
    await page.keyboard.press("1");
    await until("tokens cannot be shown here", "an app opened after the window was wide again");
    await page.keyboard.press("F1");
    await until(whole, "the landing page again");
    const threw = log.filter((line) => line.startsWith("[pageerror]"));
    check(threw.length === 0, `the page threw ${threw.length} times; first: ${threw[0]}`);
    await page.screenshot({ path: `${shots}/page-wide-again.png` });
});

await step("the user's files: the terminal's own question first, the browser's chooser on Enter, and bytes read by the number given", async () => {
    await page.evaluate(() => {
        window.__answers = {};
        addEventListener("message", (e) => e.data?.type === "STAND_IN_ANSWER" && (window.__answers[e.data.id] = e.data));
    });
    const ask = (id, method, args) => page.evaluate((m) => document.querySelector("iframe").contentWindow.postMessage({ type: "STAND_IN_ASK", ...m }, "*"), { id, method, args });
    const answer = async (id) => (await page.waitForFunction((n) => window.__answers[n], id, { timeout: 10000 })).jsonValue();
    await ask(7, "pick_files", { app: "www", title: "Add files", multiple: true, folders: false });
    const asked = await until("www asks for files of yours", "the terminal's own question");
    check(asked.includes("clpsi asks, for the app www") && asked.includes("▶ 1. Choose files") && asked.includes("2. Choose nothing"), asked);
    // A key that is not the question's goes to nobody. (`q` is the landing page's quit: had it reached the view, the page
    // would have left for the network's first page, and no chooser would come.)
    await page.keyboard.press("q");
    // THE BROWSER HANDS ITS CHOOSER TO THE WALK ONLY ONCE THE PAGE'S OWN PROCESS HAS BEEN TOLD TO, and Playwright tells
    // it when the wait below starts, without waiting to be answered. Enter sent in the same moment is at times taken
    // there first (about one run in four, where it was counted: at a later version of this walk): the browser then
    // raises its own chooser, which a headless browser closes at once with nothing chosen, the page answers the host
    // "[]", and no event ever comes. So the terminal's document is asked one thing after the wait has started and
    // before Enter: what a document is asked it takes in order, and when it has answered, it has been told.
    const [chooser] = await Promise.all([page.waitForEvent("filechooser", { timeout: 10000 }), page.evaluate(() => undefined).then(() => page.keyboard.press("Enter"))]);
    check(chooser.isMultiple(), "the chooser takes one file only");
    await chooser.setFiles([{ name: "a.txt", mimeType: "text/plain", buffer: Buffer.from("hello world") }, { name: "b.bin", mimeType: "application/octet-stream", buffer: Buffer.from([0, 1, 2, 255]) }]);
    const picked = await answer(7);
    check(picked.ok && JSON.stringify(JSON.parse(picked.json)) === JSON.stringify([{ key: 1, name: "a.txt", path: "a.txt", size: 11 }, { key: 2, name: "b.bin", path: "b.bin", size: 4 }]), `chosen: ${picked.json}`);
    await until((t) => !t.includes("asks for files of yours"), "the question gone");
    await ask(8, "read_file", { key: 1, offset: 6, length: 100 });
    check(JSON.parse((await answer(8)).json) === Buffer.from("world").toString("hex"), "the bytes read");
    await ask(9, "read_file", { key: 3, offset: 0, length: 1 });
    const none = await answer(9);
    check(!none.ok && none.json === "no such file was chosen", `a number nobody was given: ${JSON.stringify(none)}`);
    // Esc on the question: nothing is chosen, and no chooser was shown.
    await ask(10, "pick_files", { app: "www", title: "Add files", multiple: false, folders: false });
    await until("www asks for a file of yours", "the question for one file");
    await page.keyboard.press("Escape");
    const nothing = await answer(10);
    check(nothing.ok && nothing.json === "[]", `nothing chosen: ${JSON.stringify(nothing)}`);
    // A file to keep is saved by the browser when it is whole.
    await ask(11, "save_file", { app: "www", name: "kept.txt" });
    const kept = JSON.parse((await answer(11)).json)[0];
    await ask(12, "write_file", { key: kept.key, offset: 0, bytes: Buffer.from("kept bytes").toString("hex") });
    await answer(12);
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: 10000 }), ask(13, "finish_file", { key: kept.key })]);
    check(download.suggestedFilename() === "kept.txt", `saved as ${download.suggestedFilename()}`);
    const to = `${shots}/kept.txt`;
    await download.saveAs(to);
    check(fs.readFileSync(to, "utf8") === "kept bytes", "what was saved");
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
