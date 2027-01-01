// Walks "AN APP'S OWN PAGE ASKS THE DOCK FOR SIGN-IN" (visitor-asks-steps.mjs says the rule and holds the steps) in
// THE DOCK'S OWN BUILT PAGE, headless, ON A NETWORK THE WALK MAKES UP: no node, no chain, no port. Every address the
// browser asks for is answered here, from memory:
//
//   home.<made-up network>        the dock's page as its build left it (`dist/`: index.html for `/` and `/@<app>/…`, and
//                                 its files); `/common/whoami` answers who this walk says is signed in;
//                                 `/common/chainid` answers the made-up chain's id as a node does (the id as a line
//                                 of JSON, to anybody, never out of a cache); no worker
//   <any app>.<made-up network>   a made-up app's page that carries THE LIBRARY'S OWN ACCOUNT MODULE as its build left
//                                 it (common-lib `dist/account.js`, served as `/common/account.js`):
//                                   `/`      for somebody only: told that nobody is signed in, it asks for sign-in by
//                                            itself, with nobody's press (`account.signIn()`)
//                                   `/read`  for anybody: it shows a "Sign in" button and asks only when that is
//                                            pressed; it holds a frame of its own origin (`/inner`)
//   supervisor.<made-up network>  `/sign-in.html`: a page that says only that it is the walk's sign-in page (nobody
//                                 signs in here); anything else of that host, and of the vault's, is an empty page,
//                                 but for the vault's `/enter.html`, which answers a round's request as the vault does
//
// SO WHAT IS WALKED IS HOME'S PAGE AND THE LIBRARY, AS BUILT, and nothing else is real: who is signed in is this
// walk's word, and so is the chain's id. AN ACCOUNT'S LIST OF APPS is this device's copy of the account's settings,
// left by the walk before the dock's page is loaded as a visit before would have left it (the account's own list in
// it: empty), under the name the dock files it by on this chain (filed.mjs). The dock reads what a device kept only
// with the chain's id, and takes the account's apps for known only with a list to draw. THE ACCOUNT'S SETTINGS FILE
// IS NEVER READ HERE (there is no supervisor to read it through: an empty page), so the list stays the device's copy
// for the whole walk and the dock frames no app FROM it. The one app framed for an account is the store's own name:
// one of the dock's own two, in nobody's list, which wait for no reading (arrive.ts `waitsForList`); the dock frames
// it before the store has answered (there is no store here).
//
//   node e2e/visitor-asks.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]
//
// Build first, from this package's folder: common-lib's `vite build --config vite.preferences.config.ts` and
// `vite build --config vite.account.config.ts`, then here `vite build` (it writes `dist/`). ONE ENGINE A RUN, both
// sizes in it (1280x900 with the device set to light, 390x844 to dark; WALK_SIZES="1280x900" for one). A check that
// fails is counted and the walk GOES ON ("== part n" where a part begins; WALK_STOP=1: a part ends at its first check
// that fails; WALK_PARTS="2,6": only those). PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core
// (nothing is installed or downloaded). It writes nothing but the pictures it is asked for.
//
// EVERY CHECK HERE IS TURNED RED BY A FAULT PLANTED IN THE DOCK'S PAGE: visitor-asks-faults.mjs plants them and says
// which fault turns which check red. What the walk only stands on is no check (the steps' `need`).
//
// WHAT THIS CANNOT SHOW: an app of the account's own list framed once its settings file has been read (the reading
// never ends here); the network's own sign-in page, signing in and coming back to the place as the account, and
// an app's real page asking (visitor-asks-node.mjs, on a chain: there the asking is one press on Invite's own
// "Sign in", because no app on head asks by itself; an asking with nobody's press is shown only here); the node
// sending a frame to the sign-in page (visitor-taken.mjs, on a chain); a browser that shows the dock's page again as
// it was after Back (a browser whose every request the walk answers keeps no page: here the page is always loaded
// anew, and the steps' branch for a page shown as it was is taken by no run of this file). A real finger. Real
// Safari: Playwright's WebKit is not Safari.
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { filed } from "./filed.mjs";
import { account, behind, ears, notKnownYet, planted, pressed, startsNothing, unpressed } from "./visitor-asks-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, distArg = path.join(here, "..", "dist"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/visitor-asks.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]");
    process.exit(2);
}
const dist = path.resolve(distArg);
const LIBRARY = path.resolve(process.env.ACCOUNT_JS ?? path.join(here, "../../../CommonApi/common/packages/common-lib/dist/account.js"));
for (const [file, how] of [
    [path.join(dist, "index.html"), "vite build  (in packages/user/Home/ui)"],
    [LIBRARY, "vite build --config vite.account.config.ts  (in common-lib)"],
]) {
    if (!existsSync(file)) {
        console.error(`no ${file}: run  ${how}  first`);
        process.exit(2);
    }
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const STOP = process.env.WALK_STOP === "1";
const SIZES = (process.env.WALK_SIZES ?? "1280x900,390x844").split(",").map((size) => size.split("x").map(Number));
const ONLY = process.env.WALK_PARTS ? new Set(process.env.WALK_PARTS.split(",").map(Number)) : null;

/** The made-up network, and what is on it. */
const NETWORK = "walk.test";
const originOf = (app) => `https://${app}.${NETWORK}`;
const HOME = originOf("home");
const signIn = (url) => url.host === `supervisor.${NETWORK}` && url.pathname === "/sign-in.html";
/**
 * The made-up chain's id: 32 bytes, said as 64 hex letters. (In capitals here: the dock takes either and files what it
 * keeps by the small ones, src/by-network.ts `chainIdOf`, and filed.mjs names an item the same way.)
 */
const CHAIN_ID = "5A".repeat(32);
/** A made-up app, which no network has: the dock names no app for a visitor. And the store's own name, for an account. */
const APP = "asks7";
const STORE = "appstore";
const FOR_SOMEBODY = { app: APP, place: `/@${APP}/` };
const PUBLIC = { app: APP, place: `/@${APP}/read`, press: "#in", asks: "/" };
const OWN = { app: STORE, place: `/@${STORE}/read`, press: "#in" };
const OWN_FOR_SOMEBODY = { app: STORE, place: `/@${STORE}/` };

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".ico": "image/x-icon", ".txt": "text/plain" };
const page = (title, body) => `<!doctype html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><meta name="color-scheme" content="dark light" /><title>${title}</title></head><body>${body}</body></html>`;
/** The made-up app's two pages. Both carry the library's account module and say what they were told (`data-who`). */
const appPage = (asksByItself) =>
    page(
        "A made-up app",
        `<p id="own">${asksByItself ? "A page for somebody who is signed in." : "A page anybody may read."}</p>${asksByItself ? "" : '<button id="in" type="button">Sign in</button><iframe id="inner" src="/inner" title="A frame of the app\'s own"></iframe>'}
<script type="module">
import { account } from "/common/account.js";
window.__ask = () => account.signIn();
await account.ready;
document.body.dataset.who = String(account.current);
${asksByItself ? "if (account.current === null) void account.signIn();" : 'document.getElementById("in").addEventListener("click", () => void account.signIn());'}
</script>`,
    );
const EMPTY = page("nothing", "");
/** The vault's frame, as far as a round needs it: it answers the request a round asks for (common-lib `enterRequest`). */
const VAULT_ENTER = page("the walk's vault", `<script>addEventListener("message", (e) => { const m = e.data; if (m && m.v === 1 && m.type === "enter/begin") e.source.postMessage({ v: 1, id: m.id, type: "enter/begun", request: "walk" }, e.origin); });</script>`);
const SIGN_IN_PAGE = page("Sign in (the walk's)", '<h1 id="walk-sign-in">The walk\'s sign-in page: nobody signs in here.</h1>');
const PIXEL = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", "base64");

let bad = 0;
let held = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (ok) held++;
    else bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return !!ok;
};
/** What the walk itself stands on: said only where it does not hold, and no check of the list (the steps' header). */
const need = (ok, what) => {
    if (ok) return true;
    bad++;
    console.log(`FAIL ${where}: THE WALK COULD NOT GO ON: ${what}`);
    if (STOP) throw new Stopped();
    return false;
};
const same = (a, b) => {
    try {
        return accountNumber(a) === accountNumber(b) && accountNumber(a) !== 0n;
    } catch {
        return false;
    }
};

/**
 * A person's browser on the made-up network. `who`: who the network says is signed in (none: nobody); `unanswered`:
 * the network does not say until `t.answer()` is called.
 */
const open = async (browser, { width, height, who = null, unanswered = false, tag }) => {
    // (The phone's browser is set to dark, the wide one to light: the dock follows the device for a visitor.)
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: width < 600 ? "dark" : "light" });
    const heard = [];
    const asked = [];
    const errors = [];
    /** What is held back until the walk lets it go: an app's answers, the other origin's last picture, who is signed in. */
    const holds = new Map();
    const hold = (key) => {
        let go;
        const until = new Promise((resolve) => (go = resolve));
        holds.set(key, until);
        return async () => go();
    };
    const answer = unanswered ? hold("whoami") : undefined;
    let said = null;
    await ears(context, heard);
    await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        const name = url.host.split(".")[0];
        asked.push(`${url.host}${url.pathname}${url.search}`);
        const html = (body) => route.fulfill({ status: 200, contentType: "text/html", body });
        const none = () => route.fulfill({ status: 404, contentType: "text/plain", body: "none" });
        // (The page is on a made-up network: anything asked of anywhere else is a fault.)
        if (!url.host.endsWith(`.${NETWORK}`)) {
            errors.push(`something was asked of another network: ${url.href.slice(0, 160)}`);
            return route.abort();
        }
        if (name === "home") {
            if (url.pathname === "/common/whoami") {
                await holds.get("whoami");
                return route.fulfill({ status: 200, contentType: "application/json", headers: { "cache-control": "no-store" }, body: JSON.stringify({ account: who }) });
            }
            // (As a node answers it, CommonApi: the id as JSON, to anybody, and never out of a cache.)
            if (url.pathname === "/common/chainid") return route.fulfill({ status: 200, contentType: "application/json", headers: { "cache-control": "no-store", "access-control-allow-origin": "*" }, body: JSON.stringify(CHAIN_ID) });
            if (url.pathname === "/" || url.pathname.startsWith("/@")) return html(readFileSync(path.join(dist, "index.html")));
            const file = path.join(dist, path.normalize(url.pathname));
            // (No worker on this network: the page goes on without one.)
            if (url.pathname !== "/sw.js" && file.startsWith(dist + path.sep) && existsSync(file) && statSync(file).isFile()) return route.fulfill({ status: 200, contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: readFileSync(file) });
            return none();
        }
        if (name === "supervisor") return html(signIn(url) ? SIGN_IN_PAGE : EMPTY);
        if (name === "vault") return html(url.pathname === "/enter.html" ? VAULT_ENTER : EMPTY);
        // An app's host: whichever name.
        await holds.get(name);
        if (url.pathname === "/common/account.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: readFileSync(LIBRARY) });
        if (url.pathname.startsWith("/common/")) return none();
        if (url.pathname === "/inner") return html(page("inner", "<p>A frame of the app's own.</p>"));
        // (A document that says words of the walk's to the dock as it starts, and whose load is held open by its picture.)
        if (url.pathname === "/early") return html(page("elsewhere", `<script>window.top.postMessage(${JSON.stringify(said)}, "*");</script><img src="/held.png" alt="" />`));
        if (url.pathname === "/held.png") {
            await holds.get("picture");
            return route.fulfill({ status: 200, contentType: "image/png", body: PIXEL });
        }
        if (url.pathname === "/") return html(appPage(true));
        if (url.pathname === "/read") return html(appPage(false));
        return none();
    });
    const tab = await context.newPage();
    // (A press or a wait of a step that cannot hold ends in fifteen seconds, not in Playwright's thirty.)
    tab.setDefaultTimeout(15000);
    tab.on("pageerror", (error) => errors.push(`a script of a page threw: ${String(error.message).slice(0, 200)}`));
    // THIS DEVICE'S COPY OF THE ACCOUNT'S SETTINGS, as a visit before left it (common-lib settings.ts `Cached`), with
    // the account's own list of apps in it: empty. Written at an address of the dock's host that runs no script,
    // before the dock's page is loaded, under the name the dock files it by on this chain. There is no store to ask.
    if (who) {
        await tab.goto(`${HOME}/common/chainid`);
        await tab.evaluate(([name, text]) => localStorage.setItem(name, text), [await filed(tab, `home.settings.v1.${who}`), JSON.stringify({ v: 1, at: Date.now(), values: { apps: [] } })]);
    }
    const t = {
        page: tab,
        engine,
        home: HOME,
        originOf,
        signIn,
        heard,
        check,
        need,
        asked: () => [...asked],
        FOR_SOMEBODY,
        PUBLIC,
        OWN,
        OWN_FOR_SOMEBODY,
        ask: (frame) => frame.evaluate(() => void window.__ask()),
        say: (frame, words) => frame.evaluate((w) => window.top.postMessage(w, "*"), words),
        inner: async (frame) => (await frame.locator("#inner").elementHandle()).contentFrame(),
        elsewhere: async (frame, words) => {
            said = words;
            const release = hold("picture");
            const origin = originOf("other9");
            await frame.evaluate((to) => window.location.replace(to), `${origin}/early`);
            return { origin, release };
        },
        hold: async (app) => hold(app),
        answer,
        picture: async (name) => {
            if (!shots) return;
            // (The dock's note drops from under the bar: pictured when it has come to rest.)
            await tab.evaluate(() => Promise.all(document.getAnimations().map((moving) => moving.finished.catch(() => undefined)))).catch(() => {});
            await tab.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) }).catch(() => {});
        },
    };
    return { context, t, errors };
};

const part = (name, options, steps) => async (browser, size) => {
    where = `${engine} ${size.join("x")} ${name}`;
    const { context, t, errors } = await open(browser, { width: size[0], height: size[1], tag: `${size[0]}-${name.replace(/[^a-z0-9]+/gi, "-")}`, ...options });
    try {
        await steps(t);
        // FAULT CAUGHT: the dock's page, or the library, throws on the way.
        check(errors.length === 0, `nothing threw, and nothing was asked of another network (${JSON.stringify(errors)})`);
    } finally {
        await context.close();
    }
};

const READABLE = readableName("vis");
const HASHED = hashedName("vis");
/** The parts of the walk: each a person's browser of its own. */
const parts = [
    part("a page that asks by itself", {}, unpressed),
    part("a page whose own button is pressed", {}, pressed),
    part("words that start nothing", {}, startsNothing),
    part("an asking dressed with an address", {}, planted),
    part("a page that asks behind the welcome", {}, behind),
    part("an account (readable name)", { who: READABLE }, (t) => account(t, READABLE, same)),
    part("an account (hashed name)", { who: HASHED }, (t) => account(t, HASHED, same)),
    ...[READABLE, HASHED].map((name, n) =>
        part(`not known yet who is signed in (${n ? "hashed" : "readable"} name)`, { who: name, unanswered: true }, async (t) => {
            const walked = await notKnownYet(t, name, same, t.answer);
            if (!walked) console.log(`NOT WALKED ${where}: this browser made no frame of the app before the network had answered who is signed in, so there was no asking to rule on (held by the unit test of the rule, arrive.test.ts, and of the wiring).`);
        }),
    ),
];

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than eight minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 480_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const from = Date.now();
try {
    browser = await pw[engine].launch({ headless: true });
    console.log(`== ${engine} ${browser.version()}  the dock's page of ${dist}  on the made-up network ${NETWORK}`);
    console.log(`== signed in, where a part has somebody: ${kindOf(READABLE)}; ${kindOf(HASHED)}`);
    for (const size of SIZES) {
        for (const [n, one] of parts.entries()) {
            if (ONLY && !ONLY.has(n + 1)) continue;
            console.log(`== part ${n + 1} at ${size.join("x")}`);
            try {
                await one(browser, size);
            } catch (error) {
                if (error instanceof Stopped) continue;
                check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
            }
        }
    }
} catch (error) {
    if (!(error instanceof Stopped)) throw error;
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"}: ${held} held${bad ? `, ${bad} did not` : ""} (${engine}, ${SIZES.map((size) => size.join("x")).join(" and ")}; ${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
