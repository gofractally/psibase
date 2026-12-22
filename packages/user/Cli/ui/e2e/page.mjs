// The terminal page in a real browser WITHOUT a chain: the built page
// (../dist), the shell (../../host/dist/cli-host.wasm) and the landing
// page's real terminal view. What it shows that the unit tests cannot: the
// terminal drawing in a browser (xterm.js, WebGL), real key and pointer
// events, the tab handed to Home from the terminal's own address, what the
// page asks of Home for the account, the file chooser opened inside the
// user's own key press.
//
// WHERE THE PAGE IS. An app is used in Home, never at its own address
// (gofractally/psibase#2892), and the terminal is one: typed into a tab,
// `https://cli.<network>/<place>` hands the tab to
// `https://home.<network>/@cli/<place>` and starts nothing. The terminal
// runs in Home's frame of it. There Home says who is signed in, the
// supervisor is reached through Home, and signing in and out are asked of
// Home: the page makes no round of its own and is never at the network's
// sign-in page.
//
// THE NETWORK IS STOOD IN FOR, and nothing listens anywhere: every address
// is answered here. What stands in is what the page itself speaks to:
//   - Home (`home.<network>/@cli/...`), in the page's own words for it
//     (common-lib's dock.ts): a frame of the terminal's page made as Home's
//     page makes one (the same sandbox, Home/ui/src/main.ts `frameFor`), the
//     word of the load, the hello that says who is signed in, and the
//     keyboard handed to the frame then. For an account it answers what the
//     supervisor's frame would, as Home carries it (the messages of
//     common-lib's messaging/client-plugin.ts; Home/ui/src/carry.ts); for
//     nobody it carries nothing. What the page asks for the account
//     (`account`) is written in the stand-in's bar, beside the one button
//     that changes who the stand-in says is signed in;
//   - the supervisor's frame (/host.html), which the page makes for itself
//     only where Home says nobody is signed in;
//   - the terminal's own host: the built page, /cli-host.wasm and
//     /common/chainid. Its /common/whoami ANSWERS NOBODY: who is signed in
//     is Home's word, and a page that took its own host's would show nobody.
// The network's sign-in page and the vault's frame are not stood in for:
// the page has nothing to ask there, and an address nobody answers is
// written out when a step fails.
//
//   [WALK_BROWSER=webkit] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] node page.mjs
//
// The page, the shell and the landing page's modules are the build's (the
// page: `yarn build` here; the modules: `ninja ClientPlugins`, or the cargo
// lines of the root CMakeLists.txt for cli-host, www-client-plugin and
// www-cli-view, copied to their dist folders). CLI_UI=<this ui folder> when
// the script is run from a copy elsewhere (Home's e2e library is read from
// that tree too). WALK_BROWSER=webkit is Playwright's WebKit, which is not
// Safari. Without PLAYWRIGHT_CORE the library is looked for from the
// directory this is run in.
// SHOTS=<dir> is where pictures go, and they stay there. Without it they go
// to a folder of this run's own, removed when the run ends, however it ends
// (KEEP_ON_FAILURE=1 leaves it after a failure and says where it is).
// LIMIT_S=<seconds> is how long the run may take (240).
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";

const HERE = process.env.CLI_UI ?? path.dirname(fileURLToPath(import.meta.url));
const UI = fs.existsSync(path.join(HERE, "../dist/index.html")) ? path.join(HERE, "..") : process.env.CLI_UI;
const USER = path.resolve(UI, "../..");
// An app's page wherever it is, for a walk: here, Home's frame of the terminal.
const { appIn } = await import(pathToFileURL(path.join(USER, "Home/ui/e2e/in-home.mjs")).href);

let passed = 0;
let failed = false;
// THE RUN'S OWN FOLDER, where the caller named none: made here, and removed when the run ends, however it ends.
const ownFolder = process.env.SHOTS ? undefined : fs.mkdtempSync(path.join(os.tmpdir(), "cli-page-"));
const shots = process.env.SHOTS ?? ownFolder;
fs.mkdirSync(shots, { recursive: true });
process.on("exit", () => {
    if (!ownFolder) return;
    if (failed && process.env.KEEP_ON_FAILURE === "1") return void console.log(`kept: ${ownFolder}`);
    fs.rmSync(ownFolder, { recursive: true, force: true });
});
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(1));
const LIMIT_S = Number(process.env.LIMIT_S ?? 240);
setTimeout(() => {
    failed = true;
    console.log(`FAIL the run was not done in ${LIMIT_S} s`);
    console.log(`\n${passed} passed, 1 failed`);
    process.exit(1);
}, LIMIT_S * 1000).unref();

const ROOT = "stand-in.example";
const CLI = `https://cli.${ROOT}`;
const HOME = `https://home.${ROOT}`;
const SUPERVISOR = `https://supervisor.${ROOT}`;
/** The account of this walk. */
const PERSON = "alice7";
/** Who the stand-in Home says is signed in ("": nobody). */
let who = PERSON;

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

// WHAT THE SUPERVISOR'S FRAME ANSWERS THE TERMINAL'S PAGE, standing in: the messages of common-lib's
// messaging/client-plugin.ts, for whoever is signed in. The text of a script, for the two documents the page reaches
// it in: Home, which carries them for an account, and the frame the page makes for itself where nobody is signed in.
// `say(channel, payload)` is each document's own way back to the page. A request that is not answered here is not
// answered at all: Home carries nothing else for the terminal's frame.
const hostAnswers = (user) => `
const USER = ${JSON.stringify(user)};
const views = new Map();
const connection = (nodes) => JSON.stringify({ edges: nodes.map((node, i) => ({ node, cursor: String(i) })), pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" }, block: 0 });
const host = async (r) => {
    if (r.action === "open") {
        views.set(r.channel, r.view ?? "cli");
        say(r.channel, { kind: "state", state: { status: "live", reason: "", user: USER, service: r.view ?? "cli", session: 1 } });
    } else if (r.action === "accounts") say(r.channel, { kind: "accounts", id: r.id, accounts: USER ? [USER] : [] });
    else if (r.action === "views") say(r.channel, { kind: "views", id: r.id, apps: ["www", "tokens"] });
    else if (r.action === "view-module") {
        if (views.get(r.channel) !== "www") return say(r.channel, { kind: "view-module", id: r.id, ok: false, message: views.get(r.channel) + " has no view for a terminal" });
        const [wasm, schema] = await Promise.all(["/stand-in/view.wasm", "/stand-in/schema"].map((u) => fetch(u).then((x) => x.arrayBuffer()).then((b) => new Uint8Array(b))));
        say(r.channel, { kind: "view-module", id: r.id, ok: true, wasm, schema });
    } else if (r.action === "call") {
        const json = { network: JSON.stringify({ user: USER, chain: "c0ffee", block: 4321, live: true }), watch: "null", cards: connection(USER ? [{ app: "tokens", title: "Wallet", lines: ["96.5000 psi"], notice: "", described: true }] : []), apps: connection([]) }[r.method];
        say(r.channel, json === undefined ? { kind: "reply", id: r.id, ok: false, source: "host", code: "no-method", message: "no such method" } : { kind: "reply", id: r.id, ok: true, json });
        if (r.method === "cards") setTimeout(() => say(r.channel, { kind: "event", session: 1, name: "head_changed", json: JSON.stringify({ block: 4322, live: true }) }), 300);
    }
};
`;
// The supervisor's frame, standing in: made by the terminal's page itself, where Home says nobody is signed in.
const hostHtml = (user) => `<!doctype html><script>
${hostAnswers(user)}
const say = (channel, payload) => parent.postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel, payload }, "*");
addEventListener("message", (event) => event.data?.type === "CLIENT_PLUGIN_REQUEST" && host(event.data));
parent.postMessage({ type: "CLIENT_HOST_READY", protocol: 1, answers: ["session", "network-name", "accounts", "sign-out", "switch-intent"] }, "*");
</script>`;
// Home, standing in: the place an address of the terminal's names (`/@cli<path>`), in a frame under its own bar.
const homeHtml = (user) => `<!doctype html><meta charset="utf-8"><title>Home (standing in)</title><link rel="icon" href="data:,">
<body style="margin:0;background:#1c1c24;color:#e4e4ea;font:13px/32px system-ui,sans-serif">
<div id="top" style="height:32px;padding:0 10px;white-space:nowrap;overflow:hidden">Home, standing in · signed in: <b id="who">${user || "nobody"}</b> <span id="panel"></span></div>
<div id="stage" style="position:fixed;inset:32px 0 0 0"></div>
<script>
${hostAnswers(user)}
const APP = ${JSON.stringify(CLI)};
const place = /^\\/@cli(\\/.*)?$/.exec(location.pathname);
/** The path this load is started at, as the document there reads its own. */
const path = (place?.[1] ?? "/") + location.search + location.hash;
/** The word of this load: handed to the frame's document, which brings it back in its hello. */
const word = crypto.randomUUID();
const frame = document.createElement("iframe");
// (As Home's page makes an app's frame: the app keeps its own origin; it cannot move this tab or open windows.)
frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-downloads");
frame.setAttribute("allow", "clipboard-write");
frame.dataset.app = "cli";
frame.title = "Terminal";
frame.style.cssText = "display:block;width:100%;height:100%;border:0";
const tell = (message) => frame.contentWindow?.postMessage({ dock: 1, ...message }, APP);
const say = (channel, payload) => frame.contentWindow?.postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel, payload }, APP);
let loads = 0;
frame.addEventListener("load", () => ++loads === 1 && tell({ type: "word", word }));
// What the terminal's page asked Home for the account, in the order it asked; and the one button of the stand-in.
const asked = [];
const panel = document.getElementById("panel");
const accountAsked = (want) => {
    asked.push(String(want));
    panel.dataset.asked = asked.join(" ");
    const press = document.createElement("button");
    press.id = "panel-press";
    press.textContent = USER ? "Sign out" : "Sign in as ${PERSON}";
    press.onclick = () => fetch(USER ? "/stand-in/sign-out" : "/stand-in/enter").then(() => location.reload());
    panel.replaceChildren("· the terminal asks: " + asked.join(", ") + " ", press);
};
/** What the terminal's page answered the host (the user's files), by the host's number. */
const answers = {};
addEventListener("message", (event) => {
    // (Heard only from the frame made here, at the terminal's own origin: as Home hears a page.)
    if (event.source !== frame.contentWindow || event.origin !== APP || !event.data) return;
    const m = event.data;
    if (m.type === "CLIENT_PLUGIN_REQUEST") {
        // (Carried for an account and never for a visitor.)
        if (!USER) return;
        if (m.action === "host-answer") return void (answers[m.id] = { ok: m.ok, json: m.json });
        return void host(m);
    }
    if (m.dock !== 1) return;
    if (m.type === "ask-word") return void (loads <= 1 && tell({ type: "word", word }));
    if (m.type === "hello") {
        if (m.word !== word || m.path !== path) return;
        tell({ type: "hello", account: USER || null, supervisor: !!USER, carries: [], shown: true });
        return frame.focus({ preventScroll: true });
    }
    if (m.type === "account") accountAsked(m.want);
});
// (The test itself: the host asks the terminal's page, as a plugin's pick_files or read_file would.)
window.standIn = { answers, ask: (id, method, args) => say([...views].find(([, app]) => app === "www")[0], { kind: "host-ask", id, method, json: JSON.stringify(args) }) };
if (place) {
    frame.src = APP + path;
    document.getElementById("stage").append(frame);
}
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
/** What the terminal starts with: its shell, its host's word on the chain and on who is signed in. */
const STARTS_WITH = new Set(["/cli-host.wasm", "/common/chainid", "/common/whoami"]);
/** What the tab's OWN document asked for of those, and each frame of the supervisor's it made: at the terminal's own address, where nothing starts. */
const startedInTab = [];
/** Each frame of the supervisor's that a page made for itself. */
const ownHostFrames = [];
/** The addresses nobody answered. */
const unanswered = [];
// (Every request that would go to a network is answered here. An address the browser itself made for bytes it holds,
// `blob:`, is no such request and is left to the browser.)
await context.route((url) => url.protocol !== "blob:" && url.protocol !== "data:", (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const give = (body, contentType) => route.fulfill({ status: 200, body, contentType, headers: { "Access-Control-Allow-Origin": "*" } });
    const none = () => {
        unanswered.push(`${request.isNavigationRequest() ? "document" : request.resourceType()} ${url.href}`);
        return route.fulfill({ status: 404, body: "" });
    };
    /** The document that asks: the tab's own, or one a frame of the tab's own document was made for. */
    const asker = (() => {
        try {
            const frame = request.frame();
            return frame === page.mainFrame() ? "tab" : frame.parentFrame() === page.mainFrame() ? "frame of the tab" : "deeper";
        } catch {
            return "unknown";
        }
    })();
    if (url.pathname === "/stand-in/view.wasm") return give(viewWasm, "application/wasm");
    if (url.pathname === "/stand-in/schema") return give(schema, "application/octet-stream");
    // (The stand-in Home's own button: who it says is signed in from its next load on.)
    if (url.origin === HOME && url.pathname === "/stand-in/sign-out") return (who = ""), give("", "text/plain");
    if (url.origin === HOME && url.pathname === "/stand-in/enter") return (who = PERSON), give("", "text/plain");
    if (url.origin === HOME && request.isNavigationRequest()) return give(homeHtml(who), "text/html");
    if (url.origin === SUPERVISOR && url.pathname === "/host.html") {
        ownHostFrames.push(asker);
        // (The stand-in Home makes no such frame: one right under the tab's document is the terminal's page's, at its own address.)
        if (asker === "frame of the tab") startedInTab.push(`a frame of ${url.href}`);
        return give(hostHtml(who), "text/html");
    }
    if (url.origin !== CLI) return none();
    if (asker === "tab" && STARTS_WITH.has(url.pathname)) startedInTab.push(url.pathname);
    if (url.pathname === "/common/whoami") return give(JSON.stringify({ account: null }), "application/json");
    if (url.pathname === "/common/chainid") return give('"c0ffee"', "application/json");
    if (url.pathname === "/cli-host.wasm") return give(read(path.join(USER, "Cli/host/dist/cli-host.wasm")), "application/wasm");
    const file = path.join(UI, "dist", url.pathname === "/" ? "index.html" : url.pathname);
    if (!file.startsWith(path.join(UI, "dist")) || !fs.existsSync(file)) return none();
    return give(read(file), TYPES[path.extname(file)] ?? "application/octet-stream");
});

const terminal = appIn(page, "cli", ROOT);
const step = async (label, fn) => {
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        failed = true;
        await page.screenshot({ path: `${shots}/page-fail.png` }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message}`);
        for (const l of log.slice(-20)) console.log("     " + l);
        for (const address of unanswered) console.log(`     [nobody answered] ${address}`);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
/** The terminal's screen as text: of the terminal in Home's frame, and of no other ("": there is none there). */
const screen = async () => (await terminal.frame()?.evaluate(() => window.__cli?.text() ?? "")) ?? "";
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
/** An address typed into the tab. (A load that the hand-over to Home takes over is no error.) */
const typed = (address) =>
    page.goto(address).catch((e) => {
        if (!/interrupted by another navigation|net::ERR_ABORTED|NS_BINDING_ABORTED|Navigation.*superseded|frame was detached/i.test(String(e?.message))) throw e;
    });
/** The tab is at Home's address `place`, or the step fails saying where it is. */
const inHomeAt = (place) => page.waitForURL(`${HOME}${place}`, { timeout: 10000 }).catch(() => check(false, `the tab was not handed to Home at ${HOME}${place}: it is at ${page.url()}`));
/** Where the frames of the tab's own document are. */
const framesAt = () => page.frames().filter((f) => f.parentFrame() === page.mainFrame()).map((f) => f.url()).join(", ") || "no frame";
/** What the terminal's page has asked Home for the account, as the stand-in's bar shows it: `want`, or the step fails saying what it shows. */
const homeAsked = (want, what) =>
    page.waitForFunction((w) => document.getElementById("panel")?.dataset.asked === w, want, { timeout: 10000 }).catch(async () => {
        const shown = await page.evaluate(() => document.getElementById("top")?.innerText ?? "").catch(() => "");
        check(false, `Home was not asked ${what}: its bar shows "${shown}" at ${page.url()}, with ${framesAt()} in it`);
    });
/** The stand-in Home's one button, pressed as a person presses it. */
const pressInHome = async (label) => {
    const press = page.locator("#panel-press");
    check((await press.innerText()) === label, `the stand-in's button is "${await press.innerText()}", not "${label}"`);
    await press.click();
};
/** The landing page as `PERSON` sees it, from the title bar to the wallet's card. */
const landing = (t) => new RegExp(`^ clpsi {2}www │ ${PERSON} @ stand-in\\.example`).test(t) && t.includes("Your apps") && t.includes("96.5000 psi");

await step("the terminal's own address hands the tab to Home with the terminal open at the same place, and starts nothing where it was typed", async () => {
    await typed(`${CLI}/?open=tokens`);
    await inHomeAt("/@cli/?open=tokens");
    check(startedInTab.length === 0, `at its own address the terminal's page started all the same: it asked for ${startedInTab.join(", ")}`);
    const text = await until((t) => /^ clpsi {2}tokens/.test(t) && t.includes("tokens cannot be shown here"), "the app the address names, in Home's frame");
    check(terminal.where() === "home", `the terminal is ${terminal.where() ?? "nowhere"}, not in Home's frame`);
    return text.split("\n")[0].trim();
});

await step("in Home's frame the page starts for the account Home says, and the terminal shows the landing page's own view inside clpsi's frame", async () => {
    await typed(`${CLI}/`);
    await inHomeAt("/@cli/");
    const text = await until(landing, `the landing page with the wallet's card, for ${PERSON}`);
    const lines = text.split("\n");
    // (By the name a person reads, never the account's name beside it: src/terminal.test.ts.)
    check(text.includes(`signed in as ${PERSON}`) && /1 {2}Wallet/.test(text) && !/Wallet +tokens/.test(text), `the cards:\n${text}`);
    check(lines.at(-1).includes("Ctrl-C leaves") && lines.at(-1).includes("open an app"), `the status bar: ${lines.at(-1)}`);
    await until((t) => /● live #4322/.test(t.split("\n")[0]), "the head on the bar, from the plugin's event");
    check(ownHostFrames.length === 0, `Home carries for ${PERSON}, and the terminal's page made a frame of the supervisor's for itself all the same (${ownHostFrames.length})`);
    const drawn = await terminal.frame().evaluate(() => ({ canvas: document.querySelectorAll("#terminal canvas").length, cols: window.__cli.text().split("\n")[0].length }));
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

await step("the pointer: a press on the bar's `clpsi` is the home key; a press on the account asks Home, and the terminal stays and answers", async () => {
    const box = await terminal.locator("#terminal .xterm-screen").boundingBox();
    const rows = (await screen()).split("\n").length;
    const cols = await terminal.frame().evaluate(() => window.__cli.cols?.() ?? 0);
    check(cols > 20, `the terminal's width is not known: ${cols}`);
    const at = (x, y) => page.mouse.click(box.x + ((x + 0.5) * box.width) / cols, box.y + ((y + 0.5) * box.height) / rows);
    await at(2, 0);
    await until((t) => /^ clpsi {2}tokens/.test(t), "the app the user came from");
    await at(2, 0);
    await until((t) => /^ clpsi {2}www/.test(t), "home again");
    const bar = (await screen()).split("\n")[0];
    await at(bar.indexOf(PERSON), 0);
    await homeAsked("sign-in", "for the account, by the press on the bar's account");
    // The page went nowhere for it: the same terminal answers the next key.
    await page.keyboard.press("1");
    await until("tokens cannot be shown here", "an app opened after Home was asked", 10000).catch(() => check(false, `after it asked Home the terminal's page is gone: the tab at ${page.url()} holds ${framesAt()}`));
    await page.keyboard.press("F1");
    await until(landing, "the landing page again");
});

await step("a view's own words for it: `o` on the landing page asks Home to sign out; signed out in Home the terminal is nobody's, and Enter on its Sign in asks Home", async () => {
    await page.keyboard.press("o");
    await homeAsked("sign-in sign-out", "to sign out, by the landing page's `o`");
    // Signing out is Home's to do. The stand-in does it at its own button, and shows the terminal again, to nobody.
    await pressInHome("Sign out");
    const nobody = await until((t) => /^ clpsi {2}www │ not signed in @ stand-in\.example/.test(t) && t.includes("▸ Sign in"), "the landing page for nobody, after Home signed out");
    check(!nobody.includes(`signed in as ${PERSON}`) && !nobody.includes("96.5000 psi"), `what was ${PERSON}'s is still shown:\n${nobody}`);
    check(!/[●◍○◌]/.test(nobody.split("\n")[0]), `the bar says something of a connection, for nobody: ${nobody.split("\n")[0]}`);
    await page.keyboard.press("Enter");
    await homeAsked("sign-in", "to sign in, by Enter on the landing page's Sign in");
    // Signing in is Home's too: the stand-in's button, and the terminal is back as the account Home then says.
    await pressInHome(`Sign in as ${PERSON}`);
    await until(landing, `the landing page again, for ${PERSON}, after Home signed in`);
});

await step("the window's size is the terminal's: narrower and shorter, then wide again; the whole screen each time, and a key is answered", async () => {
    /** The landing page from its first row to its last: clpsi's title bar, the view, clpsi's status bar. */
    const whole = (t) => new RegExp(`^ clpsi {2}www │ ${PERSON} @ stand-in\\.example`).test(t.split("\n")[0]) && t.includes("Your apps") && t.split("\n").at(-1).includes("Ctrl-C leaves");
    const cols = () => terminal.frame().evaluate(() => window.__cli.cols());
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
    // (The host's questions come through Home, and the page's answers go back through it: the stand-in keeps them.)
    const ask = (id, method, args) => page.evaluate((m) => window.standIn.ask(m.id, m.method, m.args), { id, method, args });
    const answer = async (id) => (await page.waitForFunction((n) => window.standIn.answers[n], id, { timeout: 10000 })).jsonValue();
    await ask(7, "pick_files", { app: "www", title: "Add files", multiple: true, folders: false });
    const asked = await until("www asks for files of yours", "the terminal's own question");
    check(asked.includes("clpsi asks, for the app www") && asked.includes("▶ 1. Choose files") && asked.includes("2. Choose nothing"), asked);
    // A key that is not the question's goes to nobody. (`q` is the landing page's quit: had it reached the view, the page
    // would have left for the network's first page, and no chooser would come.)
    await page.keyboard.press("q");
    // THE BROWSER HANDS ITS CHOOSER TO THE WALK ONLY ONCE THE PROCESS OF THE DOCUMENT THAT OPENS IT HAS BEEN TOLD TO, and
    // Playwright tells it when the wait below starts, without waiting to be answered. Enter sent in the same moment is
    // at times taken there first: the browser then raises its own chooser, which a headless browser closes at once
    // with nothing chosen, the page answers the host "[]", and no event ever comes. So the terminal's document (Home's
    // frame of it, which opens the chooser) is asked one thing after the wait has started and before Enter: what a
    // document is asked it takes in order, and when it has answered, it has been told.
    const [chooser] = await Promise.all([page.waitForEvent("filechooser", { timeout: 10000 }), terminal.frame().evaluate(() => undefined).then(() => page.keyboard.press("Enter"))]);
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
