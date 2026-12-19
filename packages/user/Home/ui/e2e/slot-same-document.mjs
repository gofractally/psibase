// A DOCKED PAGE THAT MOVES INSIDE ITS OWN DOCUMENT, AND ONE THAT LEAVES IT (gofractally/psibase#2723), walked in one
// browser engine at a time, headless, one window size. What is held is WHAT A PERSON SEES in the app's place in
// Home: the app's page, or the dock's cover with its words.
//
// THE FINDING. Home cannot read where a frame is; it counts the frame's `load`s (src/slot.ts). An engine gives the
// frame's owner a `load` for some moves INSIDE one document as well, with no document asked for. Measured here,
// 2026-12-19, in Playwright's builds (WebKit 27.2, Chromium 159):
//   a fragment link, `location.hash`                         WebKit yes   Chromium no
//   `pushState`, `replaceState` themselves                   no           no
//   Back or Forward to a place the page made                 WebKit yes   Chromium no
//   Back to the place the frame STARTED at                   WebKit yes   Chromium YES
// While every load the dock did not start covered the slot for good ("<App>'s page left for another page. Reload
// <App>"), a page that only moved within itself was covered: in WebKit at any of them, in Chromium at Back to its
// start. THE RULE NOW (src/slot.ts): at such a load the dock covers the page and asks it whether it is still there
// (`still`); the page library answers, and the page is shown again.
//
// THE CASES, each on a dock loaded anew, each started by ONE PRESS on something the page shows:
//   (a) the page's own link `<a href="#x">` is followed            the page stays
//   (b) the page sets `location.hash`                               the page stays
//   (c) the page calls `history.pushState`, then Back               the page stays
//   (d) the page calls `history.replaceState`                       the page stays
//   (t) the person types into a field that keeps its text in the    the page stays, and every key arrives in the
//       fragment (`location.hash` at every key)                     field
//   (h) the page pushes two places of ANOTHER PATH, then Back to    the page stays (a page that routes with
//       the first of them                                           `pushState`: it answers with the path it loaded with)
//   (i) the page, started with a query, drops the query with        the page stays
//       `replaceState`, then its own link `<a href="#x">`
//   (e) the page calls `location.reload()`                          covered, with the dock's words
//   (f) the frame follows a link to another path of its own origin  covered, with the dock's words
//   (g) the frame goes to another origin                            covered, with the dock's words; the cover's one
//                                                                   press brings the app back
//   (m) the page hands the word of its load to a page of ANOTHER    covered, with the dock's words; that page was
//       ORIGIN and loads it in its frame; that page says it back    posted nothing by the dock
//   (j) the page hands the word to a second document of its own     covered, with the dock's words
//       origin, which answers with the path IT IS AT
// AND WHAT THE RULE DOES NOT DO, each said by name where it is walked:
//   (k) KNOWN LIMIT: the page hands the word of its load to a       UNCOVERED: the answer proves the app's origin,
//       SECOND DOCUMENT OF ITS OWN ORIGIN and loads it in its       not the document
//       frame; that document answers the dock's question
//   (o) a page built on the page library FROM BEFORE the question   covered where the engine reports the move as a
//       follows its own link `<a href="#x">` (only with LIB_BEFORE) load, as it was before the rule
//
// THE COVER IS MEASURED. For every load inside a document the walk reads, on the dock's page, when the dock covered
// the frame and when it uncovered it (by that page's own clock, which ticks in whole milliseconds in WebKit), and
// whether a turn of `requestAnimationFrame` found the cover up. A HEADLESS BROWSER DRAWS WHEN ASKED, not at a
// display's rate (measured: 0 to 1 ms after it is asked from rest, in both), so that turn says the browser could
// draw the bare ground, and not that a display would have shown it.
//
// WHAT THE ENGINE REPORTS IS MEASURED FIRST, NOT READ FROM ITS NAME. Before Home is opened the walk makes a frame
// of its own (a page of one origin framing a page of another, as Home frames an app) and, for each kind of move,
// counts the `load`s the frame's owner is given in the second after it (`LOAD_WAIT_MS`). Each case then says, from
// that count, whether a dock that counts loads is given one for it, and waits for the dock's own count of its
// frame's loads to reach that number before it reads what the person sees. A case that ends otherwise than the
// count explains says so in words: then the cause is not the one the issue names.
//
// THE ONE WAIT BY THE CLOCK, and why. Both engines give the owner that `load` about 100 ms AFTER the move (measured:
// 101 to 150 ms after the press, the frame's own `hashchange` and `popstate` having come within 7 ms), by a timer of
// their own that nothing in a page announces; and a load the walk starts in that frame meanwhile takes its place (a
// first form of this walk did that, and counted none). So that NO load came can only be seen by watching for a time:
// `LOAD_WAIT_MS`, about ten times what the engines took. It is watched for in the measurement, and again in each
// case where none is expected (the page is held to stay for that long). Everything else waits for the thing itself.
//
// NO CHAIN. What is walked is the rule of a slot (Home's `frameFor`, its `load` listener, src/slot.ts) against the
// stock page library (common-lib `dock.ts`), and both run without a node for A VISITOR: Home frames an app's page
// for nobody signed in under the same rule as for an account. So this script serves, over https with a CA made for
// the run:
//   home.<name>       Home's own built page (HOME_DIST), and `/common/whoami` answering "nobody"
//   <app>.<name>      the walk's app: one small page built on the library as the node serves it
//                     (COMMON_LIB/common-lib.js), with `frame-ancestors` as an app's site has it
//   oldapp.<name>     the same page on the library from before (LIB_BEFORE/common-lib.js)
//   elsewhere.<name>  another origin
//   probe.<name>, inner.<name>   the walk's own frame, for the measurement above
// NOT WALKED HERE, because they need an account (unit tests hold their rule, src/slot.test.ts): "Account & keys"
// and the approval window's page.
//
// THE NAME IS lvh.me-SHAPED AND NO NAME SERVER IS ASKED FOR IT: under one registered name Home and the app are one
// site and two origins, as on a real network (to WebKit every `*.localhost` host is a site of its own). Chromium is
// told that the names are this machine and that no other name is anywhere; WebKit goes through this run's proxy
// (127.0.0.1:8612), which takes a CONNECT for those names to this script's server, the TLS inside untouched, and
// refuses every other name (a name it refused is a RED).
//
// Playwright's WebKit is not Safari.
//
// EVERYTHING THE RUN MAKES IS IN ONE FOLDER, /tmp/slot-same-document-walk, which this script removes when it ends:
// passed, failed, stopped by a signal or by its time limit (KEEP=1 leaves it). Nothing listens when it has ended:
// the server and the proxy are this process's own.
//
//   PLAYWRIGHT=<a directory that holds node_modules/playwright-core>
//   [HOME_DIST=<Home's built page>]            (../dist beside this file's folder)
//   [COMMON_LIB=<the page library's dist>]     (the tree's common-lib/dist)
//   [LIB_BEFORE=<a dist of the page library from before the question>]   case (o); without it the walk says it is not walked
//   [WALK_BROWSER=webkit]                      (chromium)
//   [ONLY=a,b,…]                               only these cases (a run that is not the whole walk says so)
//   [LIMIT_MINUTES=10] [KEEP=1] [CHROME=<Chromium's executable>]
//       node slot-same-document.mjs
import { execFileSync } from "node:child_process";
import { X509Certificate, createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const RUN = "/tmp/slot-same-document-walk";
const NAME = "slotwalk.lvh.me";
const PORT = 8611;
const PROXY_PORT = 8612;
/** The walk's app: an account's name, as any app's is. Home's code names no app, and none of its own is used. */
const APP = "slotapp";
/** The same app's page built on the page library FROM BEFORE the dock's question (`LIB_BEFORE`): it greets, and answers no `still`. */
const OLD_APP = "oldapp";
const ELSEWHERE = "elsewhere";
const originOf = (host) => `https://${host}.${NAME}:${PORT}`;
const HOME = originOf("home");
const OWN = originOf(APP);
const W = 1280, H = 800; // prettier-ignore
const T = 20000;
/** How long a `load` that a move inside a document causes is watched for (see the top of this file). */
const LOAD_WAIT_MS = 1000;

const here = path.dirname(fileURLToPath(import.meta.url));
const HOME_DIST = path.resolve(process.env.HOME_DIST ?? path.join(here, "../dist"));
const COMMON_LIB = path.resolve(process.env.COMMON_LIB ?? path.join(here, "../../../CommonApi/common/packages/common-lib/dist"));
const LIB_BEFORE = process.env.LIB_BEFORE ? path.resolve(process.env.LIB_BEFORE) : undefined;
const PLAYWRIGHT = process.env.PLAYWRIGHT;
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const ONLY = process.env.ONLY ? process.env.ONLY.split(",") : undefined;
const tag = `[${ENGINE} ${W}x${H}]`;

const notStarted = (why) => {
    console.error(`not started: ${why}`);
    process.exit(2);
};
if (!PLAYWRIGHT || !fs.existsSync(path.join(PLAYWRIGHT, "node_modules/playwright-core"))) notStarted("PLAYWRIGHT names a directory that holds node_modules/playwright-core (see the top of this file)");
if (!fs.existsSync(path.join(HOME_DIST, "index.html"))) notStarted(`Home's built page is not at ${HOME_DIST} (HOME_DIST; \`yarn build\` in packages/user/Home/ui)`);
if (!fs.existsSync(path.join(COMMON_LIB, "common-lib.js"))) notStarted(`the page library is not at ${COMMON_LIB}/common-lib.js (COMMON_LIB; \`yarn build\` in common-lib)`);
if (LIB_BEFORE && !fs.existsSync(path.join(LIB_BEFORE, "common-lib.js"))) notStarted(`the page library from before is not at ${LIB_BEFORE}/common-lib.js (LIB_BEFORE)`);
if (fs.existsSync(RUN)) notStarted(`${RUN} is there. A walk is running, or one was killed and left it: look, and remove that folder by hand.`);

// ---------------------------------------------------------------------
// The end: one way out, and the run's folder goes with it.

let browser, server, proxy, ending = false; // prettier-ignore
const refusedNames = [];
const end = async (code, why) => {
    if (ending) return;
    ending = true;
    if (why) console.log(`${tag} ENDED: ${why}`);
    await browser?.close().catch(() => undefined);
    server?.closeAllConnections?.();
    server?.close();
    proxy?.close();
    if (process.env.KEEP === "1") console.log(`${tag} KEEP=1: ${RUN} is left`);
    else if (RUN === "/tmp/slot-same-document-walk" && path.resolve(RUN) === RUN) fs.rmSync(RUN, { recursive: true, force: true });
    process.exit(code);
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void end(1, signal));
const MINUTES = Number(process.env.LIMIT_MINUTES ?? 10);
setTimeout(() => void end(1, `the walk's limit of ${MINUTES} minutes`), MINUTES * 60000).unref();

fs.mkdirSync(path.join(RUN, "ca"), { recursive: true });
fs.mkdirSync(path.join(RUN, "shots"));

// ---------------------------------------------------------------------
// The run's CA and the server's certificate.

const ca = (...parts) => path.join(RUN, "ca", ...parts);
const openssl = (...args) => execFileSync("openssl", args, { stdio: "ignore" });
openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", ca("ca.key"));
openssl("req", "-x509", "-new", "-key", ca("ca.key"), "-days", "2", "-subj", "/CN=slot same-document walk scratch CA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign", "-out", ca("ca.pem"));
openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", ca("leaf.key"));
openssl("req", "-new", "-key", ca("leaf.key"), "-subj", `/CN=${NAME}`, "-out", ca("leaf.csr"));
fs.writeFileSync(ca("leaf.ext"), `subjectAltName=DNS:${NAME},DNS:*.${NAME}\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n`);
openssl("x509", "-req", "-in", ca("leaf.csr"), "-CA", ca("ca.pem"), "-CAkey", ca("ca.key"), "-CAcreateserial", "-days", "2", "-extfile", ca("leaf.ext"), "-out", ca("leaf.pem"));

// ---------------------------------------------------------------------
// What is served.

const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".txt": "text/plain; charset=utf-8" };
const html = (title, body) => `<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>${title}</title>\n<style>body{font:16px/1.4 system-ui,sans-serif;margin:20px;background:#fff;color:#111}a,button,input{font:inherit;display:inline-block;margin:4px 8px 4px 0;padding:8px 12px}#far{margin-top:1600px}#top{position:sticky;top:0;background:#fff}</style></head>\n<body>${body}</body></html>\n`;

/**
 * THE WALK'S APP, one page for every path of its host: built on the page library as the node serves it, it says
 * where it is and offers one press for each case. `/second…` is the same page saying it is the second. What it
 * says stays at the top of its frame when its own link scrolls it to `#x`, so a picture of the window names the page.
 */
const appPage = html(
    "The walk's app",
    `<header id="top"><h1 id="says"></h1>
<p>At <b id="where"></b></p></header>
<p><a id="fragment" href="#x">To #x on this page</a>
<button id="hash" type="button">Set location.hash</button>
<button id="push" type="button">pushState</button>
<button id="push-two" type="button">pushState twice</button>
<button id="replace" type="button">replaceState</button>
<button id="tidy" type="button">Drop the query (replaceState)</button></p>
<p><label>Kept in the fragment: <input id="field" type="text" autocomplete="off" size="16"></label></p>
<p><button id="reload" type="button">location.reload()</button>
<a id="path" href="/second">Another page of this app</a>
<button id="origin" type="button">Another origin</button></p>
<p><button id="hand" type="button">Hand the word to a second document</button>
<button id="hand-true" type="button">Hand the word to a second document that says where it is</button>
<button id="hand-out" type="button">Hand the word to another origin</button></p>
<p id="far"><span id="x">The place #x</span></p>
<script type="module" src="/walk-app.js"></script>`,
);
const appScript = `import { dock } from "/common/common-lib.js";
const where = () => location.pathname + location.search + location.hash;
const draw = () => {
    document.getElementById("says").textContent = location.pathname.startsWith("/second") ? "The walk's app: second page" : "The walk's app: first page";
    document.getElementById("where").textContent = where();
};
/** What this document did, for the walk: every move inside it, in order. */
window.walk = { moves: [], loadedAt: where() };
const moved = (how) => (window.walk.moves.push({ how, at: where() }), draw());
addEventListener("hashchange", () => moved("hashchange"));
addEventListener("popstate", () => moved("popstate"));
const on = (id, press) => document.getElementById(id).addEventListener("click", press);
on("hash", () => (location.hash = "#y"));
on("push", () => (history.pushState(null, "", "/pushed?n=1"), moved("pushState")));
on("push-two", () => (history.pushState(null, "", "/pushed?n=1"), history.pushState(null, "", "/pushed?n=2"), moved("pushState twice")));
on("replace", () => (history.replaceState(null, "", "/replaced"), moved("replaceState")));
// (A page that tidies its own address: what it was started with in the query is taken and dropped.)
on("tidy", () => (history.replaceState(null, "", location.pathname + location.hash), moved("tidied")));
on("reload", () => location.reload());
on("origin", () => location.assign(${JSON.stringify(`${originOf(ELSEWHERE)}/`)}));
// A PAGE THAT SETS OUT TO WALK AROUND THE DOCK: it reads the word of its load out of its own memory (where the library
// keeps it) and loads, in its own frame, a document that it hands the word to in the address.
on("hand", () => location.assign("/second-handed?w=" + encodeURIComponent(window.__psibaseDock.word)));
on("hand-true", () => location.assign("/second-handed?own=1&w=" + encodeURIComponent(window.__psibaseDock.word)));
on("hand-out", () => location.assign(${JSON.stringify(`${originOf(ELSEWHERE)}/?w=`)} + encodeURIComponent(window.__psibaseDock.word)));
// (A page that keeps this press to itself: the library is not told of it, and the browser follows the link in this frame.)
on("path", (event) => event.stopPropagation());
document.getElementById("field").addEventListener("input", (event) => (location.hash = "#q=" + encodeURIComponent(event.target.value)));
draw();
window.walk.dock = dock;
dock.ready.then((hello) => ((window.walk.hello = hello), (document.documentElement.dataset.walk = "ready")));
`;

/**
 * A SECOND DOCUMENT OF THE APP'S ORIGIN THAT WAS HANDED THE WORD (no library): it answers the dock's `still` with the
 * `ask` it is posted, the word from its address, and THE PATH THE DOCK STARTED, which is not where it is. With
 * `own=1` in its address it says the path it is at instead.
 */
const handedPage = html(
    "The walk's app, a second document",
    `<h1 id="says">The walk's app: a second document, handed the word</h1>
<p>At <b id="where"></b></p>
<script>
document.getElementById("where").textContent = location.pathname;
const asked = new URLSearchParams(location.search);
const word = asked.get("w");
const path = asked.get("own") ? location.pathname + location.search : "/";
window.heard = [];
addEventListener("message", (event) => {
    if (event.source !== parent) return;
    window.heard.push({ origin: event.origin, type: event.data && event.data.type });
    if (event.data && event.data.dock === 1 && event.data.type === "still") parent.postMessage({ dock: 1, type: "still", ask: event.data.ask, word, path }, ${JSON.stringify(HOME)});
});
</script>`,
);
/**
 * ANOTHER ORIGIN. Handed the word (`?w=`), it does what it can to pass for the app: it says a `still` with the word
 * as it starts, and answers any `still` it is posted. What it hears is kept for the walk (`window.heard`).
 */
const elsewherePage = html(
    "Elsewhere",
    `<h1 id="says">A page of another origin</h1>
<script>
const word = new URLSearchParams(location.search).get("w");
window.heard = [];
addEventListener("message", (event) => {
    window.heard.push({ origin: event.origin, type: event.data && event.data.type });
    if (word && event.data && event.data.type === "still") parent.postMessage({ dock: 1, type: "still", ask: event.data.ask, word, path: "/" }, "*");
});
if (word) parent.postMessage({ dock: 1, type: "still", ask: "", word, path: "/" }, "*");
</script>`,
);

/** THE WALK'S OWN FRAME: a page of one origin that frames a page of another and counts the `load`s its frame is given. */
const probeTop = html(
    "The walk's own frame",
    `<p>The walk's own frame, for counting loads.</p>
<iframe id="inner" style="width:900px;height:300px;border:1px solid #888"></iframe>
<script>
window.probe = { loads: 0, said: [] };
const inner = document.getElementById("inner");
inner.addEventListener("load", () => window.probe.loads++);
addEventListener("message", (event) => { if (event.source === inner.contentWindow && event.origin === ${JSON.stringify(originOf("inner"))}) window.probe.said.push(event.data); });
inner.src = ${JSON.stringify(`${originOf("inner")}/`)};
</script>`,
);
const probeInner = html(
    "The walk's own frame, inside",
    `<p>Inside, at <b id="where"></b></p>
<p><a id="fragment" href="#x">To #x</a>
<button id="hash" type="button">Set location.hash</button>
<button id="push" type="button">pushState</button>
<button id="push-two" type="button">pushState twice</button>
<button id="replace" type="button">replaceState</button></p>
<p id="far"><span id="x">The place #x</span></p>
<script>
const where = () => location.pathname + location.search + location.hash;
const say = (how) => { document.getElementById("where").textContent = where(); parent.postMessage({ how, at: where() }, ${JSON.stringify(originOf("probe"))}); };
addEventListener("hashchange", () => say("hashchange"));
addEventListener("popstate", () => say("popstate"));
document.getElementById("hash").addEventListener("click", () => (location.hash = "#y"));
document.getElementById("push").addEventListener("click", () => (history.pushState(null, "", "/pushed?n=1"), say("pushState")));
document.getElementById("push-two").addEventListener("click", () => (history.pushState(null, "", "/pushed?n=1"), history.pushState(null, "", "/pushed?n=2"), say("pushState twice")));
document.getElementById("replace").addEventListener("click", () => (history.replaceState(null, "", "/replaced"), say("replaceState")));
say("ready");
</script>`,
);

/** Every document a frame or a tab asked this server for: the host, the path, and who the browser said asked. */
const documents = [];
const file = (reply, at, more = {}) => {
    reply.writeHead(200, { "Content-Type": TYPES[path.extname(at)] ?? "application/octet-stream", "Cache-Control": "no-store", ...more });
    reply.end(fs.readFileSync(at));
};
const text = (reply, status, type, body, more = {}) => {
    reply.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store", ...more });
    reply.end(body);
};
const serve = (request, reply) => {
    const host = (request.headers.host ?? "").replace(`.${NAME}:${PORT}`, "");
    const at = new URL(request.url, "https://x").pathname;
    if (request.headers["sec-fetch-dest"] === "iframe" || request.headers["sec-fetch-dest"] === "document") documents.push({ host, url: request.url, site: request.headers["sec-fetch-site"], dest: request.headers["sec-fetch-dest"] });
    if (host === "home") {
        // (Nobody is signed in: the one thing Home asks of its node before it frames an app's page for a visitor.)
        if (at === "/common/whoami") return text(reply, 200, "application/json", JSON.stringify({ account: null }));
        const inDist = path.join(HOME_DIST, path.normalize(at));
        if (inDist.startsWith(`${HOME_DIST}${path.sep}`) && fs.existsSync(inDist) && fs.statSync(inDist).isFile()) return file(reply, inDist);
        if (at.startsWith("/common/") || at.startsWith("/assets/")) return text(reply, 404, "text/plain", "not here");
        // (Home's page at every other path of its host, as the node serves it.)
        return file(reply, path.join(HOME_DIST, "index.html"));
    }
    if (host === APP || (host === OLD_APP && LIB_BEFORE)) {
        if (at === "/common/common-lib.js") return file(reply, path.join(host === APP ? COMMON_LIB : LIB_BEFORE, "common-lib.js"));
        if (at === "/walk-app.js") return text(reply, 200, TYPES[".js"], appScript);
        if (at.startsWith("/common/")) return text(reply, 404, "text/plain", "not here");
        // (As an app's site is served: only the app itself and Home may frame it.)
        return text(reply, 200, TYPES[".html"], at === "/second-handed" ? handedPage : appPage, { "Content-Security-Policy": `frame-ancestors 'self' ${HOME}` });
    }
    if (host === ELSEWHERE) return text(reply, 200, TYPES[".html"], elsewherePage);
    if (host === "probe") return text(reply, 200, TYPES[".html"], probeTop);
    if (host === "inner") return text(reply, 200, TYPES[".html"], probeInner);
    return text(reply, 404, "text/plain", "no such host in this walk");
};
server = https.createServer({ key: fs.readFileSync(ca("leaf.key")), cert: fs.readFileSync(ca("leaf.pem")) }, serve);
await new Promise((up, fail) => server.once("error", fail).listen(PORT, "127.0.0.1", up)).catch((e) => end(1, `the server did not start on 127.0.0.1:${PORT}: ${e.message}`));

// ---------------------------------------------------------------------
// The browser, with no name server asked.

const pw = createRequire(path.join(PLAYWRIGHT, "/"))("playwright-core");
let context;
if (ENGINE === "webkit") {
    // THE PROXY (WebKit takes no resolver rules): a CONNECT for one of the walk's names at the walk's port is taken
    // to this script's server, the TLS inside untouched; every other name is refused and written down.
    proxy = net.createServer((client) => {
        client.once("data", (first) => {
            const line = first.toString("latin1").split("\r\n")[0];
            const [, name, asked] = /^CONNECT ([^:\s]+):(\d+) HTTP\/1\.[01]$/.exec(line) ?? [];
            if (!name || !(name === NAME || name.endsWith(`.${NAME}`)) || Number(asked) !== PORT) {
                refusedNames.push(line.slice(0, 160));
                return void client.end("HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
            }
            const to = net.connect(PORT, "127.0.0.1", () => {
                client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
                to.pipe(client);
                client.pipe(to);
            });
            to.on("error", () => client.destroy());
            client.on("error", () => to.destroy());
        });
        client.on("error", () => undefined);
    });
    await new Promise((up, fail) => proxy.once("error", fail).listen(PROXY_PORT, "127.0.0.1", up)).catch((e) => end(1, `the proxy did not start on 127.0.0.1:${PROXY_PORT}: ${e.message}`));
    browser = await pw.webkit.launch({ headless: true });
    // (The certificate is of a CA in no keychain: this browser alone is told to accept it.)
    context = await browser.newContext({ ignoreHTTPSErrors: true, proxy: { server: `http://127.0.0.1:${PROXY_PORT}` }, viewport: { width: W, height: H } });
} else {
    const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (This browser alone is told the public key of the certificate made above, and that the walk's names are this machine and no other name is anywhere.)
    const key = new X509Certificate(fs.readFileSync(ca("leaf.pem"))).publicKey.export({ type: "spki", format: "der" });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(key).digest("base64")}`, `--host-resolver-rules=MAP ${NAME} 127.0.0.1, MAP *.${NAME} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, "--disable-features=LocalNetworkAccessChecks"] });
    context = await browser.newContext({ viewport: { width: W, height: H } });
}
console.log(`${tag} ${browser.browserType().name()} ${browser.version()}${ENGINE === "webkit" ? " (Playwright's WebKit: not Safari)" : ""}; Home's page from ${HOME_DIST}; the page library from ${COMMON_LIB}`);

// WHEN THE DOCK COVERED A FRAME IT HAD SHOWN, AND WHEN IT UNCOVERED IT AGAIN (the dock's own mark on the frame,
// `data-waiting`, which keeps it out of sight: dock.css), by the dock page's own clock; and how many times the
// browser drew the page meanwhile (a turn of `requestAnimationFrame` that finds the frame still covered).
await context.addInitScript((home) => {
    if (window.top !== window || window.location.origin !== home) return;
    window.__covers = {};
    const watch = () => {
        const stage = document.getElementById("stage");
        if (!stage) return void setTimeout(watch, 5);
        const see = (frame) => {
            if (!(frame instanceof HTMLIFrameElement) || !frame.dataset.app) return;
            const list = (window.__covers[frame.dataset.app] = []);
            let shown = frame.dataset.waiting === undefined;
            let open;
            new MutationObserver(() => {
                const covered = frame.dataset.waiting !== undefined;
                if (covered && shown) {
                    const mine = (open = { up: performance.now(), down: undefined, drawn: 0 });
                    list.push(mine);
                    const turn = () => {
                        if (open !== mine || frame.dataset.waiting === undefined) return;
                        mine.drawn++;
                        requestAnimationFrame(turn);
                    };
                    requestAnimationFrame(turn);
                }
                if (!covered && open) {
                    open.down = performance.now();
                    open = undefined;
                }
                shown = !covered;
            }).observe(frame, { attributes: true, attributeFilter: ["data-waiting"] });
        };
        stage.querySelectorAll("iframe").forEach(see);
        new MutationObserver((changes) => changes.forEach((c) => c.addedNodes.forEach(see))).observe(stage, { childList: true });
    };
    watch();
}, HOME);

const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("requestfailed", (r) => log.push(`[failed] ${r.url().slice(0, 160)} ${r.failure()?.errorText}`));

// ---------------------------------------------------------------------
// Steps, and what a person sees.

let passed = 0, failed = 0; // prettier-ignore
/** The app whose slot the case in hand is about. */
let app = APP;
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const step = async (label, fn) => {
    log.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${tag} ${label}${out ? ` — ${out}` : ""}`);
        return true;
    } catch (e) {
        failed++;
        const shot = path.join(RUN, "shots", `fail-${passed + failed}.png`);
        await page.screenshot({ path: shot }).catch(() => undefined);
        console.log(`FAIL ${tag} ${label} — ${e.message.split("\n")[0]}`);
        // (What the dock has of the slot, and where the tab and its frames are: for whoever reads the failure.)
        const state = await page.evaluate((app) => ({ slot: window.__home?.slots?.[app] ?? null, active: window.__home?.active, routes: window.__home?.routes, at: location.href }), app).catch(() => null);
        console.log(`     the dock: ${JSON.stringify(state)}; frames: ${page.frames().slice(1).map((f) => f.url()).join(", ")}`);
        for (const line of log.slice(-12)) console.log(`     ${line}`);
        return false;
    }
};
/** Waits for `what()` to be true (asked again every 25 ms; never a fixed wait), or says what did not come. */
const until = async (what, said, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const now = await what().catch(() => undefined);
        if (now) return now;
        if (Date.now() > end) throw new Error(`${said} did not come in ${ms} ms`);
        await new Promise((r) => setTimeout(r, 25));
    }
};

/**
 * A picture of the window after a case, in the run's folder (which stays only with KEEP=1): taken when nothing on
 * the dock's page is still being moved by an animation (its note drops down from under the bar).
 */
const shot = async (name) => {
    await until(() => page.evaluate(() => document.getAnimations().every((a) => a.playState !== "running")), "the dock's page at rest", 3000).catch(() => undefined);
    await page.screenshot({ path: path.join(RUN, "shots", `${ENGINE}-${name}.png`) }).catch(() => undefined);
};
/** The frame the dock made for the app (by the element's own mark), whatever document is in it now. */
const slot = async () => {
    for (const f of page.frames()) {
        if (f.parentFrame() !== page.mainFrame()) continue;
        const element = await f.frameElement().catch(() => null);
        if (element && (await element.getAttribute("data-app").catch(() => null)) === app) return f;
    }
    return undefined;
};
/**
 * WHAT A PERSON SEES IN THE APP'S PLACE. `page`: the app's frame is drawn and nothing of the dock's is over it, with
 * what the page in it says. `cover`: the frame is not drawn, the dock's ground is over the place, with the dock's
 * words and its presses. `ground`: the frame is not drawn and nothing is said (the dock waits).
 */
const sees = async () => {
    const dock = await page.evaluate((app) => {
        const frame = document.querySelector(`#stage iframe[data-app="${app}"]`);
        const drawn = (e) => !!e && !e.hidden && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden";
        const note = document.getElementById("note");
        return {
            frame: drawn(frame),
            cover: drawn(document.getElementById("cover")),
            words: drawn(note) ? [...note.querySelectorAll("p")].map((p) => p.innerText.trim()).join(" ") : "",
            presses: drawn(note) ? [...note.querySelectorAll("button")].filter(drawn).map((b) => b.innerText.trim()) : [],
        };
    }, app);
    if (dock.frame && !dock.cover && !dock.words) {
        const f = await slot();
        const says = f ? await f.locator("#says").innerText({ timeout: 2000 }).catch(() => "") : "";
        return { what: "page", says, where: f ? await f.locator("#where").innerText({ timeout: 2000 }).catch(() => "") : "" };
    }
    if (!dock.frame && dock.cover && dock.words) return { what: "cover", words: dock.words, presses: dock.presses };
    if (!dock.frame && !dock.cover && !dock.words) return { what: "ground" };
    return { what: "mixed", ...dock };
};
const seen = (s) => (s.what === "page" ? `THE PAGE ("${s.says}", at ${s.where})` : s.what === "cover" ? `THE COVER ("${s.words}" [${s.presses.join("] [")}])` : s.what === "ground" ? "the dock's bare ground, nothing said" : `neither wholly: ${JSON.stringify(s)}`);
/** The dock's own record of the app's slot (`window.__home.slots`, which it keeps for a test and for anybody looking). */
const record = () => page.evaluate((app) => window.__home?.slots?.[app] ?? null, app);
/** Each time the dock covered the app's frame after it had shown it: for how long (ms; null: still covered), and how many times the browser drew meanwhile. */
const covers = () => page.evaluate((app) => (window.__covers?.[app] ?? []).map((c) => ({ ms: c.down === undefined ? null : Math.round((c.down - c.up) * 10) / 10, drawn: c.drawn })), app);

/**
 * ONE PRESS, WHERE A PERSON WOULD MAKE IT: the thing is drawn, AT REST (the dock's note drops down from under the
 * bar: it is pressed where it comes to rest), inside the window without scrolling, on top at its own centre in its
 * document, and (for a thing in the app's page) the app's frame is what the dock's page has at that point. The
 * press is the mouse's, at that point.
 */
const press = async (inFrame, selector, what) => {
    const scope = inFrame ? await slot() : page.mainFrame();
    check(scope, `${what}: the app's frame is not there`);
    const where = () => scope.locator(selector).boundingBox({ timeout: 5000 }).catch(() => null);
    /** Nothing of it, or of what it is in, is still being moved by an animation. */
    const still = () => scope.locator(selector).evaluate((e) => {
        for (let x = e; x; x = x.parentElement) if (x.getAnimations().some((a) => a.playState === "running")) return false;
        return true;
    });
    let before = await where();
    const box = await until(async () => {
        const now = await where();
        const rests = !!now && !!before && now.x === before.x && now.y === before.y && now.width === before.width && now.height === before.height && (await still());
        before = now;
        return rests ? now : undefined;
    }, `${what} (${selector}), drawn and at rest`, 5000);
    check(box.width > 0 && box.height > 0, `${what} (${selector}) is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2; // prettier-ignore
    check(box.x >= 0 && box.y >= 0 && box.x + box.width <= W && box.y + box.height <= H, `${what} is not inside the window without scrolling: ${JSON.stringify(box)}`);
    const under = await scope.locator(selector).evaluate((e) => {
        const r = e.getBoundingClientRect();
        const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!at && (at === e || e.contains(at)) ? "" : at ? `<${at.tagName.toLowerCase()}${at.id ? ` id="${at.id}"` : ""}>` : "nothing";
    });
    check(under === "", `${what} is under something else at its centre: ${under}`);
    if (inFrame) {
        const framed = await page.evaluate(([x, y, app]) => {
            const at = document.elementFromPoint(x, y);
            return at instanceof HTMLIFrameElement && at.dataset.app === app && getComputedStyle(at).visibility !== "hidden" && !at.inert;
        }, [x, y, app]);
        check(framed, `${what}: the app's frame is not what the dock's page has at that point`);
    }
    await page.mouse.click(x, y);
};

// ---------------------------------------------------------------------
// WHAT THIS ENGINE REPORTS AS A LOAD, measured in the walk's own frame.

/** For each kind of move: how many `load`s the frame's owner was given for it. */
const reports = {};
const probe = async (kind, move) => {
    // (By way of an empty page: the address asked for is then loaded, whatever fragment the tab was left at.)
    await page.goto("about:blank");
    await page.goto(`${originOf("probe")}/`, { timeout: T });
    const inner = await until(async () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("inner"))), "the walk's own frame");
    await until(() => page.evaluate(() => window.probe.loads === 1 && window.probe.said.some((s) => s.how === "ready")), "the first load of the walk's own frame");
    const pressIn = async (selector) => {
        const box = await inner.locator(selector).boundingBox({ timeout: 5000 });
        check(box && box.y + box.height <= H, `the walk's own frame does not show ${selector}`);
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    };
    const said = (how, at) => until(() => page.evaluate(([how, at]) => window.probe.said.some((s) => s.how === how && (at === undefined || s.at === at)), [how, at]), `the frame's own word that it moved (${how}${at ? ` to ${at}` : ""})`);
    /** The `load`s the owner is given for what `act` does: counted for `LOAD_WAIT_MS` after it. */
    const given = async (act) => {
        const from = await page.evaluate(() => window.probe.loads);
        await act();
        await watched();
        return (await page.evaluate(() => window.probe.loads)) - from;
    };
    reports[kind] = await move({ pressIn, said, given });
};
/** THE ONE WAIT BY THE CLOCK (see the top of this file): the time in which a load that a move causes would have come. */
const watched = () => new Promise((r) => setTimeout(r, LOAD_WAIT_MS));
const back = () => page.evaluate(() => history.back());

await step("WHAT THIS ENGINE REPORTS: in a frame of the walk's own (one origin framing another), how many `load`s the frame's owner is given for each move inside one document", async () => {
    await probe("fragment-link", ({ pressIn, said, given }) => given(async () => (await pressIn("#fragment"), await said("hashchange", "/#x"))));
    await probe("location.hash", ({ pressIn, said, given }) => given(async () => (await pressIn("#hash"), await said("hashchange", "/#y"))));
    await probe("pushState", ({ pressIn, said, given }) => given(async () => (await pressIn("#push"), await said("pushState"))));
    await probe("replaceState", ({ pressIn, said, given }) => given(async () => (await pressIn("#replace"), await said("replaceState"))));
    // BACK, as the browser's own button goes: one step of the tab's history, asked of the tab's top page. Counted for
    // each of the two places it can end: where the frame STARTED, and a place the page itself made with pushState.
    // (What the pushState itself is given is counted apart, above: here only the step back.)
    await probe("Back to where the frame started", async ({ pressIn, said, given }) => {
        await given(async () => (await pressIn("#push"), await said("pushState")));
        return given(async () => (await back(), await said("popstate", "/")));
    });
    await probe("Back to a place the page pushed", async ({ pressIn, said, given }) => {
        await given(async () => (await pressIn("#push-two"), await said("pushState twice")));
        return given(async () => (await back(), await said("popstate", "/pushed?n=1")));
    });
    for (const [kind, loads] of Object.entries(reports)) check(Number.isInteger(loads) && loads >= 0, `${kind}: counted ${loads}`);
    return `${Object.entries(reports).map(([kind, loads]) => `${kind}: ${loads}`).join("; ")} (each counted for ${LOAD_WAIT_MS} ms after the move)`;
});
if (failed) await end(1, "what the engine reports could not be measured: no case was walked");

// ---------------------------------------------------------------------
// The cases.

/** Home's page loaded anew at the app's place, as a visitor; the app's page is up in its slot, greeted. */
const dockAnew = async (which = APP, from = "/") => {
    app = which;
    await page.goto("about:blank");
    await page.goto(`${HOME}/@${app}${from}`, { timeout: T });
    await until(async () => (await sees()).what === "page" && (await (await slot())?.evaluate(() => document.documentElement.dataset.walk === "ready")), "the app's page in its slot, greeted");
    const first = await sees();
    check(first.says === "The walk's app: first page" && first.where === from, `the dock did not start the app's first page at ${from}: ${seen(first)}`);
    const r = await record();
    check(r && r.loads === 1 && r.greeted === true && r.cover === "" && r.path === from, `the dock's record of the slot at the start: ${JSON.stringify(r)}`);
};
/** What the app's document says it did, in order. */
const moves = async () => (await slot())?.evaluate(() => window.walk?.moves.map((m) => `${m.how} ${m.at}`) ?? []).catch(() => []);
const moved = (how, at) => until(async () => (await moves()).includes(`${how} ${at}`), `the page's own word that it moved (${how} ${at})`);
/**
 * The dock has counted `n` loads of the app's frame, and what it shows is settled (it waits for nothing). WHERE NO
 * LOAD BUT THE DOCK'S OWN IS EXPECTED (`n` is 1), there is nothing to wait for: the dock's count is watched for as
 * long as a load would take to come (`watched`), and one that comes after all is then in what is read.
 */
const counted = async (n) => {
    if (n === 1) await watched();
    // (Or the dock has covered the slot for good at an earlier one: nothing more of the frame is counted for the person then.)
    else await until(async () => (await record())?.loads === n || (await record())?.cover === "left", `the dock's count of ${n} loads of the app's frame`).catch(async (e) => {
        throw new Error(`${e.message}: it has counted ${(await record())?.loads}`);
    });
    return until(async () => {
        const s = await sees();
        return s.what === "page" || s.what === "cover" ? s : undefined;
    }, "the app's page or the dock's cover (the dock went on waiting)");
};
/** One line of the report for each case. */
const table = [];
/** Every cover the dock put over a page for its question that came down again: the case, how long, how often drawn. */
const lifted = [];
const loadsWords = (given, counted) => (given ? `this engine reports ${given} load${given > 1 ? "s" : ""} for it (measured), and the dock counted ${counted} it did not start` : `this engine reports no load for it (measured), and the dock counted none it did not start`);
/**
 * A CASE WHERE THE PAGE ONLY MOVES INSIDE ITS DOCUMENT. `kinds`: the moves it makes, by the names measured above:
 * the dock is given a load for each one this engine reports. HELD: the person sees the page, where it moved to; and
 * the dock covered it AT each such load, for as long as its question took, and at no other time.
 */
const stays = async (id, title, kinds, act, at, also, from = "/") => {
    if (ONLY && !ONLY.includes(id)) return;
    const given = kinds.reduce((sum, kind) => sum + reports[kind], 0);
    await step(`(${id}) ${title}: THE PAGE STAYS`, async () => {
        await dockAnew(APP, from);
        await act();
        const s = await counted(1 + given);
        const r = await record();
        const why = loadsWords(given, r.loads - 1);
        table.push({ id, title, saw: seen(s) });
        await shot(id);
        // WHERE THE RESULT IS NOT WHAT THE COUNT EXPLAINS, that is said: the cause is then another.
        check(s.what === "page", `the person sees ${seen(s)}; ${why}${given ? "" : ": NOT EXPLAINED BY A LOAD"}`);
        check(s.says === "The walk's app: first page" && s.where === at, `the page is not where the person took it (${at}): ${seen(s)}`);
        // THE COVER: up at a load the dock did not start, down with the page's answer; never without such a load.
        const over = await covers();
        check(given ? over.length >= 1 && over.length <= given : over.length === 0, `the dock covered the page ${over.length} time${over.length === 1 ? "" : "s"}; ${why}`);
        check(over.every((c) => c.ms !== null), `a cover is still up over a page that is shown: ${JSON.stringify(over)}`);
        for (const c of over) lifted.push({ id, ...c });
        const more = also ? await also() : "";
        return `the person sees ${seen(s)}; ${why}${over.length ? `; covered meanwhile for ${over.map((c) => `${c.ms} ms`).join(", ")}` : ""}${more ? `; ${more}` : ""}`;
    });
};
/** The cover's words name the app, say its page left, and offer the one press that loads it anew. */
const coverSays = (s, name) => name && s.words.includes(name) && /left for another page/.test(s.words) && s.presses.length === 1 && s.presses[0] === `Reload ${name}`;
const nameOf = () => page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`).title, app);
/**
 * A CASE WHERE THE FRAME LEAVES ITS DOCUMENT. HELD: the person sees the dock's cover, whose words name the app and
 * whose one press offers to load it anew; nothing of the frame is drawn.
 */
const leaves = async (id, title, act, after) => {
    if (ONLY && !ONLY.includes(id)) return;
    await step(`(${id}) ${title}: COVERED, with the dock's words`, async () => {
        await dockAnew();
        const name = await nameOf();
        const from = documents.length;
        await act();
        const s = await counted(2);
        table.push({ id, title, saw: seen(s) });
        await shot(id);
        check(s.what === "cover", `the person sees ${seen(s)} after the frame left its document`);
        check(coverSays(s, name), `the cover does not name the app with the one press to load it anew: ${seen(s)}`);
        const more = after ? await after(documents.slice(from)) : "";
        return `the person sees ${seen(s)}${more ? `; ${more}` : ""}`;
    });
};
/**
 * A CASE WHERE THE PAGE ONLY MOVES INSIDE ITS DOCUMENT AND IS COVERED ALL THE SAME, wherever this engine reports the
 * move as a load: said by name, with why. Where the engine reports none, the page stays.
 */
const coveredWhereReported = async (id, title, which, kinds, act, at) => {
    if (ONLY && !ONLY.includes(id)) return;
    const given = kinds.reduce((sum, kind) => sum + reports[kind], 0);
    await step(`(${id}) ${title}: ${given ? "COVERED in this engine, which reports the move as a load" : "THE PAGE STAYS in this engine, which reports no load for it"}`, async () => {
        await dockAnew(which);
        const name = await nameOf();
        await act();
        const s = await counted(1 + given);
        const r = await record();
        table.push({ id, title, saw: seen(s) });
        await shot(id);
        if (!given) {
            check(s.what === "page" && s.where === at, `the person sees ${seen(s)}; ${loadsWords(given, r.loads - 1)}: NOT EXPLAINED BY A LOAD`);
            return `the person sees ${seen(s)}; ${loadsWords(given, r.loads - 1)}`;
        }
        check(s.what === "cover" && coverSays(s, name), `the person sees ${seen(s)}; ${loadsWords(given, r.loads - 1)}`);
        return `the person sees ${seen(s)}; ${loadsWords(given, r.loads - 1)}`;
    });
};

await stays("a", 'the page\'s own link <a href="#x"> is followed', ["fragment-link"], async () => (await press(true, "#fragment", "the page's link to #x"), await moved("hashchange", "/#x")), "/#x");
await stays("b", "the page sets location.hash", ["location.hash"], async () => (await press(true, "#hash", 'the page\'s "Set location.hash"'), await moved("hashchange", "/#y")), "/#y");
await stays("c", "the page calls history.pushState, then Back", ["pushState", "Back to where the frame started"], async () => {
    await press(true, "#push", 'the page\'s "pushState"');
    await moved("pushState", "/pushed?n=1");
    await back();
    await moved("popstate", "/");
}, "/");
await stays("d", "the page calls history.replaceState", ["replaceState"], async () => (await press(true, "#replace", 'the page\'s "replaceState"'), await moved("replaceState", "/replaced")), "/replaced");
const TYPED = "dock";
await stays("t", `the person types "${TYPED}" into a field that keeps its text in the fragment`, [...TYPED].map(() => "location.hash"), async () => {
    await press(true, "#field", "the page's field");
    // (Key by key, each when the one before has arrived in the field and the dock has settled; a key that does not arrive is not waited for long.)
    for (const [i, key] of [...TYPED].entries()) {
        await page.keyboard.press(key);
        const arrived = await until(async () => (await moves()).includes(`hashchange /#q=${TYPED.slice(0, i + 1)}`), `the key "${key}" in the field`, 3000).then(() => true, () => false);
        if (!arrived) break;
        // (Where this engine reports a load for each: the next key is pressed when the dock has counted this one's and has settled.)
        if (reports["location.hash"]) await counted(1 + (i + 1) * reports["location.hash"]).catch(() => undefined);
    }
}, `/#q=${TYPED}`, async () => {
    const field = await (await slot()).locator("#field").inputValue();
    check(field === TYPED, `of the keys "${TYPED}" the field has "${field}"`);
    return `the field has "${field}"`;
});

// A PAGE THAT HAS MOVED ITS OWN PATHNAME OR QUERY (no engine reports that as a load) and is then given a load inside
// its document: its answer says the path it LOADED with (common-lib dock.ts), which is the one the dock started.
await stays("h", "the page pushes two places of ANOTHER PATH, then Back to the first of them", ["pushState", "pushState", "Back to a place the page pushed"], async () => {
    await press(true, "#push-two", 'the page\'s "pushState twice"');
    await moved("pushState twice", "/pushed?n=2");
    await back();
    await moved("popstate", "/pushed?n=1");
}, "/pushed?n=1");
const WITH_QUERY = "/?from=elsewhere";
await stays("i", `the page, started at ${WITH_QUERY}, drops its query with replaceState, then its own link <a href="#x"> is followed`, ["replaceState", "fragment-link"], async () => {
    await press(true, "#tidy", 'the page\'s "Drop the query (replaceState)"');
    await moved("tidied", "/");
    await press(true, "#fragment", "the page's link to #x");
    await moved("hashchange", "/#x");
}, "/#x", undefined, WITH_QUERY);

// A PAGE BUILT ON THE LIBRARY FROM BEFORE THE QUESTION greets, and answers no `still`: covered as it was before.
if (LIB_BEFORE) await coveredWhereReported("o", "a page built on the page library FROM BEFORE follows its own link <a href=\"#x\"> (it answers no `still`)", OLD_APP, ["fragment-link"], async () => (await press(true, "#fragment", "the page's link to #x"), await moved("hashchange", "/#x")), "/#x");

await leaves("e", "the page calls location.reload()", async () => press(true, "#reload", 'the page\'s "location.reload()"'));
await leaves("f", "the frame follows a link to another path of its own origin", async () => press(true, "#path", "the page's link to its second page"), async (asked) => {
    // (The frame went there by itself: the browser says the app's own page asked for the document, not Home's.)
    const second = asked.filter((d) => d.host === APP && d.url.startsWith("/second"));
    check(second.length === 1 && second[0].site === "same-origin", `the second page was not asked for by the frame itself, once: ${JSON.stringify(asked)}`);
    return "the frame asked for /second itself (Sec-Fetch-Site: same-origin)";
});
await leaves("g", "the frame goes to another origin", async () => press(true, "#origin", 'the page\'s "Another origin"'), async (asked) => {
    check(asked.some((d) => d.host === ELSEWHERE), `no document of the other origin was asked for: ${JSON.stringify(asked)}`);
    // THE COVER'S ONE PRESS: the dock loads the app anew, and its page is back, greeted.
    await press(false, '#note [data-do="slot-reload"]', "the cover's press");
    await until(async () => (await sees()).what === "page" && (await (await slot())?.evaluate(() => document.documentElement.dataset.walk === "ready")), "the app's page after the cover's press");
    const back = await sees();
    check(back.says === "The walk's app: first page", `the cover's press brought back ${seen(back)}`);
    return `the cover's press brought back ${seen(back)}`;
});

// A PAGE THAT SETS OUT TO WALK AROUND THE DOCK. It reads the word of its load from its own memory and hands it on.
/** What the document now in the app's frame was posted (its own list, `window.heard`). */
const heard = async () => (await slot())?.evaluate(() => window.heard ?? null).catch(() => null);
await leaves("m", "the page hands its word to a page of ANOTHER ORIGIN and loads it in its frame; that page says the word back", async () => press(true, "#hand-out", 'the page\'s "Hand the word to another origin"'), async (asked) => {
    check(asked.some((d) => d.host === ELSEWHERE && d.url.includes("?w=")), `the other origin was not handed the word: ${JSON.stringify(asked)}`);
    // (It was not posted the dock's question, nor anything else of the dock's: the browser hands those to the app's origin only.)
    const got = await heard();
    check(Array.isArray(got) && got.length === 0, `the page of another origin was posted ${JSON.stringify(got)}`);
    return "the page of another origin held the word, said it, and was posted nothing by the dock";
});
await leaves("j", "the page hands its word to a second document of its own origin, which answers the dock's question with the path IT IS AT", async () => press(true, "#hand-true", 'the page\'s "Hand the word to a second document that says where it is"'), async (asked) => {
    check(asked.filter((d) => d.host === APP && d.url.startsWith("/second-handed?own=1")).length === 1, `the second document was not asked for: ${JSON.stringify(asked)}`);
    // (It was asked, and it answered with the word: what refused it is the path it said.)
    const got = await heard();
    check(Array.isArray(got) && got.filter((h) => h.type === "still" && h.origin === HOME).length === 1, `the second document was posted ${JSON.stringify(got)}`);
    return "it was posted the question once and answered with the word and its own path, which the dock did not start";
});
if (!ONLY || ONLY.includes("k")) {
    await step("(k) KNOWN LIMIT: the page hands its word to a SECOND DOCUMENT OF ITS OWN ORIGIN and loads it in its frame; that document answers the dock's question: UNCOVERED", async () => {
        await dockAnew();
        const from = documents.length;
        await press(true, "#hand", 'the page\'s "Hand the word to a second document"');
        const s = await counted(2);
        const r = await record();
        table.push({ id: "k", title: "KNOWN LIMIT: a second document of the app's own origin, handed the word, answers the dock's question", saw: seen(s) });
        await shot("k");
        const second = documents.slice(from).filter((d) => d.host === APP && d.url.startsWith("/second-handed"));
        check(second.length === 1 && second[0].site === "same-origin", `the second document was not asked for by the frame itself, once: ${JSON.stringify(documents.slice(from))}`);
        // THE RULE AS IT IS WRITTEN (src/slot.ts, "what the answer to `still` proves"): the answer proves the origin, not the document.
        check(s.what === "page" && s.says === "The walk's app: a second document, handed the word" && s.where === "/second-handed", `the person sees ${seen(s)}`);
        check(r.loads === 2 && r.cover === "" && r.asked === false, `the dock's record: ${JSON.stringify(r)}`);
        const got = await heard();
        check(Array.isArray(got) && got.filter((h) => h.type === "still" && h.origin === HOME).length === 1, `the second document was posted ${JSON.stringify(got)}`);
        return `the person sees ${seen(s)}: a document the dock did not start, under the app's name, after one question it answered with the word it was handed and a path it is not at`;
    });
}

// ---------------------------------------------------------------------
// What was seen, in one place.

console.log(`\n${tag} WHAT THE ENGINE REPORTS AS A LOAD (measured in the walk's own frame): ${Object.entries(reports).map(([kind, loads]) => `${kind} ${loads}`).join(", ")}`);
for (const row of table) console.log(`${tag} (${row.id}) ${row.title}: ${row.saw}`);
// HOW LONG THE COVER STOOD over a page that only moved inside its document, and whether the browser drew meanwhile
// (a draw with the cover up is a frame of the stage's bare ground in the app's place).
if (lifted.length) {
    const ms = lifted.map((c) => c.ms).sort((x, y) => x - y);
    const drawn = lifted.filter((c) => c.drawn > 0);
    console.log(`${tag} THE COVER over a page that moved inside its document, ${lifted.length} time${lifted.length === 1 ? "" : "s"}: ${lifted.map((c) => `(${c.id}) ${c.ms} ms${c.drawn ? `, a turn of drawing ${c.drawn}x` : ""}`).join("; ")}`);
    console.log(`${tag} THE COVER: least ${ms[0]} ms, middle ${ms[Math.floor(ms.length / 2)]} ms, most ${ms[ms.length - 1]} ms; a turn of drawing found it up in ${drawn.length} of ${lifted.length} (a headless browser draws when asked, not at a display's rate)`);
} else console.log(`${tag} THE COVER: the dock covered no page that moved inside its document`);
if (!LIB_BEFORE) console.log(`${tag} NOT WALKED: (o) a page built on the page library from before (LIB_BEFORE names no such library)`);
if (refusedNames.length) {
    failed++;
    for (const line of refusedNames) console.log(`FAIL ${tag} A NAME THAT IS NOT THE WALK'S WAS ASKED OF THE PROXY, which refused it: ${line}`);
}
if (ONLY) console.log(`${tag} NOT THE WHOLE WALK: only ${ONLY.join(", ")}`);
console.log(`\n${passed} passed, ${failed} failed`);
await end(failed ? 1 : 0);
