// Walks "THE ADDRESS DECIDES THE VIEW" in HOME'S OWN PAGE (index.html and src/main.ts) ON THE DUMMY HOOKS, headless, ON
// A NETWORK THE WALK MAKES UP: no node, no chain, no port. Every address the browser asks for is answered here, from
// memory:
//
//   home.<made-up network>      Home's page as `yarn played` left it (`played-dist/`: the page a network serves, built
//                               with src/hooks-dummy.ts in place of the live hooks, so that somebody is signed in and
//                               has apps with no supervisor and no plugin); `/common/whoami` answers who this walk says
//                               is signed in; `/proxy/…` answers that every path is served as it is; no worker
//   <any app>.<made-up network> a made-up app's page, IN A REAL FRAME OF ANOTHER ORIGIN, which carries THE LIBRARY'S OWN
//                               ACCOUNT MODULE as its build left it (common-lib `dist/account.js`, served as
//                               `/common/account.js`; it holds the library's part of the dock, `dock.ts`). Every path
//                               of the host is that page. IT DRAWS THE PLACE IT SHOWS (`#at`), what it kept for that
//                               place when it went there (`#kept`), and how many keys it was given (`#keys`). THREE
//                               KINDS, by the app's name (`KIND`):
//                                 a router   the page moves within itself with `history.pushState` (`#within`,
//                                            `#deeper`) and draws again when the browser says `popstate`, as a page
//                                            built on a router does; `#tidy` writes another address for the place it
//                                            is at (`history.replaceState`); `#flood` pushes `FLOOD` times, more
//                                            than a browser takes in a short time
//                                 told       the page moves within itself the same way, hears no `popstate`, and
//                                            told the library how it goes to a place (`dock.onRoute`); that handler
//                                            itself pushes, as a page's own "go to" function does, and goes on
//                                            from `/told` to `/told/inside` at once, as a page that redirects does
//                                 told later the same, but its handler pushes a moment later (another turn of the
//                                            page), as a router that settles a move after its own work does
//                                 no views   every place is a document of its own: plain links (`#second`, `#third`)
//                               Every kind has the plain links, and `#other`, a link to a place of ANOTHER app.
//                               The page at Files' name does what Files' own page does at `/`: it puts the account's
//                               own folder in its address, in place of the one it was opened at (`replaceState`).
//
// SO WHAT IS WALKED IS HOME'S PAGE AND THE LIBRARY, AS BUILT, IN A REAL ENGINE; who is signed in, which apps are
// theirs and what the store lists are the dummy hooks' sample, and the apps' pages are made up.
//
// THE RULE (the owner, 2026-12-21): every view a person can be at has its own address, and loading that address shows
// that view; a person's move adds one entry to the tab's history, so that Back returns to where they were; only a
// correction of the same place replaces the entry. Each part opens a view AS A PERSON DOES, BY A PRESS, and holds it
// to the round trip of round-trip.mjs: the address AND what is in front after the press, after a reload at that
// address, after Back, and after Forward.
//
//    1  an app's icon on the home screen
//    2  THE APP STORE'S ICON: the store's own page, at the store's address, as every other icon opens its app; a page
//       of one app inside it, and Back twice
//    3  a page that moves within itself and follows the browser's Back (a router): in, in again, Back and Forward in
//       the same document with what the page kept for each place, a reload, and Back three times: no Back does nothing
//    4  the same for a page that is TOLD its place (`dock.onRoute`): by its handler, and by no `popstate`
//    5  the same for a page whose handler goes to the place a moment later: no entry more for it
//    6  the same for a page with no views (each place a document of its own)
//    7  two apps, one after the other, each moved within: Back four times
//    8  another app brought forward by the Network menu: Back shows the first app where it was
//    9  a page that corrects its own address (Files; a `replaceState` at a press): no entry is added, Back never bounces
//   10  a link in one app's page to a place of another: one entry, though the page told the place pushes in its
//       handler, and goes on to a page inside it
//   11  a page that floods the history, beyond what the browser takes: the person's next move is in the address
//   12  Settings, and a section of it
//   13  the keyboard, after Back or Forward brought a loaded app to the front
//
//   node e2e/address-views.mjs <chromium|webkit> [the played page's folder] [a folder for pictures | none]
//
// Build first: in common-lib `vite build --config vite.account.config.ts`, then in this package `yarn played` (it
// writes `played-dist/`). ONE ENGINE A RUN, one size (1280x900; WALK_SIZE="390x844" for a phone's). A check that fails
// is counted and the walk GOES ON ("== part n" where a part begins; WALK_STOP=1: a part ends at its first check that
// fails; WALK_PARTS="1,3": only those). PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is
// installed or downloaded). WALK_MAY_RUN: a command that is run, and waited for, before the browser is started; if it
// does not end well the walk is NOT run, says so, and ends with 3 (where a machine has rules of its own for when a
// walk may start). It writes nothing but the pictures it is asked for.
//
// EVERY CHECK HERE IS TURNED RED BY A FAULT PLANTED IN HOME'S PAGE: address-faults.mjs plants them and says which
// fault turns which check red. What the walk only stands on is no check (`need`).
//
// WHAT THIS CANNOT SHOW: an app's real page, the store's real answers, a supervisor, signing in or out, a role (the
// dummy hooks stand in for all of them): address-node.mjs walks the same round trips on a chain. A browser that shows
// Home's page again as it was after the tab left it (here the page is always loaded anew). A real finger. Real Safari:
// Playwright's WebKit is not Safari.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { places } from "./address-places.mjs";
import { roundTrips, until } from "./round-trip.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, distArg = path.join(here, "..", "played-dist"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/address-views.mjs <chromium|webkit> [the played page's folder] [a folder for pictures | none]");
    process.exit(2);
}
// (Given the page's file, as a faults run gives it: the folder it is in.)
const dist = path.resolve(distArg.endsWith(".html") ? path.dirname(distArg) : distArg);
const LIBRARY = path.resolve(process.env.ACCOUNT_JS ?? path.join(here, "../../../CommonApi/common/packages/common-lib/dist/account.js"));
for (const [file, how] of [
    [path.join(dist, "index.html"), "yarn played  (in packages/user/Home/ui)"],
    [LIBRARY, "vite build --config vite.account.config.ts  (in common-lib)"],
]) {
    if (!existsSync(file)) {
        console.error(`no ${file}: run  ${how}  first`);
        process.exit(2);
    }
}
if (process.env.WALK_MAY_RUN) {
    const may = spawnSync(process.env.WALK_MAY_RUN, { shell: true, encoding: "utf8", timeout: 3_600_000 });
    if (may.status !== 0) {
        console.log(`NOT WALKED: the walk may not be run now (${process.env.WALK_MAY_RUN} ended ${may.status}: ${`${may.stdout}${may.stderr}`.trim().split("\n").slice(-2).join(" | ")})`);
        process.exit(3);
    }
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const STOP = process.env.WALK_STOP === "1";
const ONLY = process.env.WALK_PARTS ? new Set(process.env.WALK_PARTS.split(",").map(Number)) : null;
const SIZE = (process.env.WALK_SIZE ?? "1280x900").split("x").map(Number);
/** How long a place may take to be in front. */
const T = Number(process.env.WALK_WAIT ?? 8000);

/** The made-up network, and who the walk says is signed in there (a name with a digit: no account anybody has). */
const NETWORK = "walk.test";
const originOf = (app) => `https://${app}.${NETWORK}`;
const HOME = originOf("home");
const WHO = "walker7";
/** The auth service the made-up accounts service says that account has. */
const AUTH = "auth-sig";
/** The dummy hooks' sample, as the walk expects it (src/hooks-dummy.ts), written here on its own: six of the person's apps, and the store. */
const WALLET = "tokens";
const CHAT = "chat";
const PROFILE = "profiles";
const CONTACTS = "contacts";
const FILES = "ipfs";
const STORE = "appstore";
const NAMES = { [WALLET]: "Wallet", [CHAT]: "Chat", [PROFILE]: "Profile", [CONTACTS]: "Contacts", [FILES]: "Files", [STORE]: "App Store" };
/** What kind of page each made-up app has (the header): any other name, a page with no views. */
const KIND = { [WALLET]: "router", [STORE]: "router", [CHAT]: "told", [PROFILE]: "told later" };
/** Where each made-up page goes when its `#within` is pressed: the store's, to its page of one app, as the store's own page does. */
const WITHIN = { [STORE]: `/app/${WALLET}` };
const withinOf = (app) => WITHIN[app] ?? "/within";
const DEEPER = "/within/deeper";
/**
 * How many times `#flood` pushes: more than either engine takes in ten seconds, whichever way it counts (WebKit: a
 * hundred, every frame of the tab together, and it throws; Chromium: two hundred for each frame, twice that where the
 * frame's count begins anew on the way, and it drops the rest without a word).
 */
const FLOOD = 450;
/** A browser counts the writes of the history over ten seconds: a page older than this has a count that begins anew at its next write. */
const COUNTED_MS = 10_500;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".ico": "image/x-icon", ".txt": "text/plain" };
/** A made-up app's page: the library, the place it draws, and its ways to another place. */
const appPage = (app) => `<!doctype html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><meta name="color-scheme" content="dark light" /><title>A made-up app</title></head><body>
<p id="own">The page of the made-up app ${app}.</p>
<p>It shows the place <code id="at"></code>, and kept for it: <code id="kept"></code>. Keys it was given: <code id="keys">0</code></p>
<p id="moves"><button id="within" type="button">Another place of this page</button> <button id="deeper" type="button">A place further in</button> <button id="tidy" type="button">Another address for this place</button> <button id="flood" type="button">Push ${FLOOD} times</button></p>
<p><a id="second" href="/second">Another page of this app</a> <a id="third" href="/third">A third page of this app</a> <a id="other" href="${originOf(CHAT)}/told">A place of another app</a></p>
<p><input id="field" aria-label="A field of this page" /></p>
<script type="module">
import { account, dock } from "/common/account.js";
const KIND = ${JSON.stringify(KIND[app] ?? "plain")};
const $ = (id) => document.getElementById(id);
// THE PAGE DRAWS WHERE IT IS, and what it kept for the place: a view, which follows the address only when the page draws again.
const draw = () => {
    $("at").textContent = location.pathname + location.search + location.hash;
    $("kept").textContent = String(history.state?.kept ?? "nothing");
};
const go = (to) => {
    history.pushState({ kept: "kept at " + to }, "", to);
    draw();
};
let keys = 0;
addEventListener("keydown", () => void ($("keys").textContent = String(++keys)), true);
if (KIND === "plain") $("moves").remove();
else {
    $("within").addEventListener("click", () => go(${JSON.stringify(withinOf(app))}));
    $("deeper").addEventListener("click", () => go(${JSON.stringify(DEEPER)}));
    $("tidy").addEventListener("click", () => {
        history.replaceState(history.state, "", "/tidied");
        draw();
    });
    $("flood").addEventListener("click", () => {
        // (A browser refuses in one of two ways: it throws, or it drops the write without a word and the address stays.)
        let refused = 0;
        for (let n = 0; n < ${FLOOD}; n++) {
            try {
                history.pushState(null, "", "/flood/" + n);
            } catch {
                refused++;
                continue;
            }
            if (location.pathname !== "/flood/" + n) refused++;
        }
        draw();
        document.body.dataset.flooded = String(refused);
    });
}
if (KIND === "router") addEventListener("popstate", draw);
if (KIND === "told") {
    // (The handler is the page's own "go to", which pushes: a push made while the page is told a place. A place it
    // has a first page inside of, it goes on to at once, as a page that redirects does.)
    dock.onRoute((path) => go(path === "/told" ? "/told/inside" : path));
    addEventListener("popstate", () => void (document.body.dataset.popped = "1"));
}
// (And one whose "go to" pushes a moment later, as a router that settles a move after its own work does.)
if (KIND === "told later") dock.onRoute((path) => void setTimeout(() => go(path), 0));
draw();
await account.ready;
document.body.dataset.who = String(account.current);
if (${JSON.stringify(app === FILES)} && location.pathname === "/" && account.current) {
    history.replaceState(null, "", "/@" + account.current + "/");
    draw();
}
</script></body></html>`;
const EMPTY = `<!doctype html><html lang="en"><head><meta charset="utf-8" /><title>nothing</title></head><body></body></html>`;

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
/** What the walk itself stands on: said only where it does not hold, and no check of the list. */
const need = (ok, what) => {
    if (ok) return true;
    bad++;
    console.log(`FAIL ${where}: THE WALK COULD NOT GO ON: ${what}`);
    if (STOP) throw new Stopped();
    return false;
};
/** Something measured or seen that is no check: said as it is. */
const say = (what) => console.log(`     ${where}: ${what}`);

/** A person's browser on the made-up network, signed in as `WHO`, at `at` of Home. */
const open = async (browser, { at = "/", tag }) => {
    const context = await browser.newContext({ viewport: { width: SIZE[0], height: SIZE[1] }, colorScheme: "light" });
    const errors = [];
    await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        const name = url.host.split(".")[0];
        const html = (body) => route.fulfill({ status: 200, contentType: "text/html", headers: { "cache-control": "no-store" }, body });
        const none = () => route.fulfill({ status: 404, contentType: "text/plain", body: "none" });
        // (The page is on a made-up network: anything asked of anywhere else is a fault.)
        if (!url.host.endsWith(`.${NETWORK}`)) {
            errors.push(`something was asked of another network: ${url.href.slice(0, 160)}`);
            return route.abort();
        }
        if (name === "home") {
            if (url.pathname === "/common/whoami") return route.fulfill({ status: 200, contentType: "application/json", headers: { "cache-control": "no-store" }, body: JSON.stringify({ account: WHO }) });
            // (Home asks the accounts service, through its own host, which auth service the account has: answered as that
            // service answers, with one that is no app of this walk. Any other query service: an answer that says nothing.)
            if (url.pathname.startsWith("/proxy/") && route.request().method() === "POST") {
                const data = url.pathname === "/proxy/accounts/graphql" ? { getAccount: { authService: AUTH } } : {};
                return route.fulfill({ status: 200, contentType: "application/json", headers: { "cache-control": "no-store" }, body: JSON.stringify({ data }) });
            }
            // (Home asks its own host whether a path of an app is served as it is: here every path is.)
            if (url.pathname.startsWith("/proxy/")) return route.fulfill({ status: 200, contentType: "text/plain", body: "" });
            if (url.pathname === "/" || url.pathname.startsWith("/@")) return html(readFileSync(path.join(dist, "index.html")));
            const file = path.join(dist, path.normalize(url.pathname));
            if (file.startsWith(dist + path.sep) && existsSync(file) && statSync(file).isFile()) return route.fulfill({ status: 200, contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: readFileSync(file) });
            return none();
        }
        if (name === "supervisor" || name === "vault") return html(EMPTY);
        // An app's host: whichever name, whichever path.
        if (url.pathname === "/common/account.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: readFileSync(LIBRARY) });
        if (url.pathname.startsWith("/common/") || url.pathname === "/message-schema" || url.pathname === "/favicon.ico") return none();
        return html(appPage(name));
    });
    const page = await context.newPage();
    page.setDefaultTimeout(15000);
    page.on("pageerror", (error) => errors.push(`a script of a page threw: ${String(error.message).slice(0, 200)}`));
    await page.goto(`${HOME}${at}`, { waitUntil: "domcontentloaded" });

    /** The places of Home's page (address-places.mjs); an app's page is there when IT DRAWS that it is. */
    const { home, app, settings, seen, frameOf } = places(page, { names: NAMES, draws: (frame) => frame.locator("#at").innerText({ timeout: 1000 }) });
    /** A real press where the thing is drawn: on an icon of the home screen, on something of Home's own, on something of an app's page. */
    const press = async (target, what) => {
        const drawn = await until(() => target.isVisible(), T);
        if (!need(drawn, `${what} is not drawn, so it cannot be pressed`)) return false;
        await target.click({ timeout: T });
        return true;
    };
    /** A row of one of the bar's two menus: the menu is opened by its button, and the row pressed where it is drawn. */
    const menu = async (button, row, what) => (await press(page.locator(button), `the bar's button for ${what}`)) && press(page.locator(row), what);
    const t = {
        page,
        home,
        app,
        settings,
        frameOf,
        trip: roundTrips({ page, check, need, wait: T }),
        /** The same, for a step where the browser itself may hold the address back for a while (a flood, in WebKit). */
        patient: roundTrips({ page, check, need, wait: Math.max(T, 15000) }),
        seen,
        icon: (name) => press(page.locator(`#track .slot[data-key="${name}"] .launch`), `the icon of ${NAMES[name]} on the home screen`),
        inPage: async (name, selector, what) => {
            const frame = await until(() => frameOf(name), T);
            return need(frame, `${NAMES[name]}'s page is not shown, so nothing in it can be pressed`) && press(frame.locator(selector), what);
        },
        /** What the page of `name` says in `selector`, once it says `wanted` (or what it says when the wait is over). */
        says: async (name, selector, wanted) => {
            const read = async () => (await (await frameOf(name))?.locator(selector).innerText({ timeout: 1000 })) ?? "";
            return (await until(async () => (await read()) === wanted, T)) ? wanted : await read().catch(() => "");
        },
        /** Something of the page of `name`, read in its own document. */
        inside: async (name, read, given) => (await frameOf(name))?.evaluate(read, given),
        menuHome: () => menu("#net", '#panel-net.open [data-do="desktop"]', "the Network menu's Home"),
        menuApp: (name) => menu("#net", `#panel-net.open #net-open [data-open="${name}"]`, `the Network menu's row of ${NAMES[name]}`),
        menuSettings: () => menu("#me", '#panel-me.open [data-do="me-settings"]', "the account menu's Settings"),
        section: (id) => press(page.locator(`#settings [data-settings-go="${id}"]:not(.st-back)`), `the row of Settings' section "${id}"`),
        picture: async (name) => {
            if (!shots) return;
            await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) }).catch(() => {});
        },
    };
    return { context, t, errors };
};

const part = (name, options, steps) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, t, errors } = await open(browser, { tag: name.replace(/[^a-z0-9]+/gi, "-"), ...options });
    try {
        await steps(t);
        // FAULT CAUGHT: Home's page, or the library, throws on the way.
        check(errors.length === 0, `nothing threw, and nothing was asked of another network${errors.length ? ` (${JSON.stringify(errors)})` : ""}`);
    } finally {
        await context.close();
    }
};

/**
 * A PAGE WITH PLACES OF ITS OWN, HELD TO THE BROWSER'S BACK: from the home screen its icon, a place inside (`first`), a
 * place further in (`second`), Back and Forward, a reload, and Back three times. At every stop the address AND what
 * the page draws; no Back does nothing. `sameDocument`: the page moves within itself, so Back and Forward must not
 * load it again. `keeps`: what the page kept for a place when it went there is there again when Back shows the place.
 * `toldAlone`: the page gave the library its own way to a place, and says (`data-popped`) when it hears `popstate`.
 */
const withPlaces = async (t, name, { first, second, sameDocument, keeps, toldAlone }) => {
    const label = NAMES[name];
    const [a, b] = [first.place, second.place];
    if (!need((await t.trip.reaches(t.home)) && (await t.icon(name)), `${label}'s icon could not be pressed from the home screen`)) return;
    await t.trip.at(`${label}, its icon`, t.app(name));
    await t.inPage(name, first.press, `${label}'s way to ${a}`);
    await t.trip.at(`${label}, a place inside`, t.app(name, a));
    await t.inPage(name, second.press, `${label}'s way to ${b}`);
    await t.trip.at(`${label}, a place further in`, t.app(name, b));
    if (sameDocument) await t.inside(name, () => void (document.body.dataset.walk = "the same document"));
    await t.trip.back();
    await t.trip.at(`${label}, Back from the place further in`, t.app(name, a));
    // FAULT CAUGHT: Back inside an app loads its page again.
    if (sameDocument) check((await t.inside(name, () => document.body.dataset.walk)) === "the same document", `${label}, Back from the place further in: the page was not loaded again`);
    // FAULT CAUGHT: the place is told with nothing of what the page kept for it.
    if (keeps) {
        const kept = await t.says(name, "#kept", `kept at ${a}`);
        check(kept === `kept at ${a}`, `${label}, Back from the place further in: the page has what it kept for that place (it says "${kept}")`);
    }
    // FAULT CAUGHT: a page that told the library how it goes to a place is ALSO sent the browser's `popstate`. (Read
    // here, in the document that was told: the reload below makes another.)
    if (toldAlone) check((await t.inside(name, () => document.body.dataset.popped)) === undefined, `${label}, Back from the place further in: the page was told by the way it gave the library, and heard no \`popstate\``);
    await t.trip.forward();
    await t.trip.at(`${label}, Forward to the place further in`, t.app(name, b));
    await t.trip.reload();
    await t.trip.at(`${label}, the place further in loaded by itself (a reload)`, t.app(name, b));
    await t.trip.back();
    await t.trip.at(`${label}, Back after the reload`, t.app(name, a));
    await t.trip.back();
    await t.trip.at(`${label}, Back a second time after the reload`, t.app(name));
    await t.trip.back();
    await t.trip.at(`${label}, Back a third time after the reload`, t.home);
    await t.trip.forward();
    await t.trip.at(`${label}, Forward after the three`, t.app(name));
};

/** The parts of the walk: each a person's browser of its own, which starts at Home's own address. */
const parts = [
    part("an app's icon", {}, async (t) => {
        await t.trip.round("the Wallet's icon", { from: t.home, to: t.app(WALLET), open: () => t.icon(WALLET) });
        await t.picture("wallet");
    }),
    part("the App Store's icon", {}, async (t) => {
        await t.trip.round("the App Store's icon", { from: t.home, to: t.app(STORE), open: () => t.icon(STORE) });
        await t.picture("store");
        // (The page of one app inside the store, and Back twice: the store's front, then the home screen.)
        await t.inPage(STORE, "#within", "the store's way to the page of one app");
        await t.trip.at("the store's page of one app", t.app(STORE, withinOf(STORE)));
        await t.trip.back();
        await t.trip.at("the store's page of one app, then Back", t.app(STORE));
        await t.trip.back();
        await t.trip.at("the store's page of one app, then Back twice", t.home);
    }),
    part("a page that follows the browser's Back", {}, async (t) => {
        await withPlaces(t, WALLET, { first: { press: "#within", place: withinOf(WALLET) }, second: { press: "#deeper", place: DEEPER }, sameDocument: true, keeps: true });
    }),
    part("a page that is told its place", {}, async (t) => {
        await withPlaces(t, CHAT, { first: { press: "#within", place: withinOf(CHAT) }, second: { press: "#deeper", place: DEEPER }, sameDocument: true, toldAlone: true });
    }),
    part("a page that is told its place and goes there a moment later", {}, async (t) => {
        await withPlaces(t, PROFILE, { first: { press: "#within", place: withinOf(PROFILE) }, second: { press: "#deeper", place: DEEPER }, sameDocument: true });
    }),
    part("a page with no views", {}, async (t) => {
        await withPlaces(t, CONTACTS, { first: { press: "#second", place: "/second" }, second: { press: "#third", place: "/third" } });
    }),
    part("two apps, one after the other", {}, async (t) => {
        if (!need((await t.icon(WALLET)) && (await t.inPage(WALLET, "#within", "the Wallet's way to a place inside")), "the Wallet could not be opened and moved")) return;
        if (!need((await t.trip.reaches(t.app(WALLET, withinOf(WALLET)))) && (await t.menuHome()), "the walk could not go home from the Wallet")) return;
        if (!need((await t.trip.reaches(t.home)) && (await t.icon(CHAT)) && (await t.inPage(CHAT, "#within", "Chat's way to a place inside")), "Chat could not be opened and moved")) return;
        if (!need(await t.trip.reaches(t.app(CHAT, withinOf(CHAT))), "Chat did not come to the place inside it")) return;
        await t.trip.back();
        await t.trip.at("two apps: Back, Chat's first page", t.app(CHAT));
        await t.trip.back();
        await t.trip.at("two apps: Back twice, the home screen", t.home);
        await t.trip.back();
        await t.trip.at("two apps: Back three times, the Wallet where it was", t.app(WALLET, withinOf(WALLET)));
        await t.trip.back();
        await t.trip.at("two apps: Back four times, the Wallet's first page", t.app(WALLET));
    }),
    part("another app by the menu", {}, async (t) => {
        // (Chat is opened first, so that the menu has a row of it; then the Wallet, moved within.)
        if (!need((await t.icon(CHAT)) && (await t.trip.reaches(t.app(CHAT))) && (await t.menuHome()), "Chat could not be opened and left for the home screen")) return;
        if (!need((await t.trip.reaches(t.home)) && (await t.icon(WALLET)) && (await t.inPage(WALLET, "#within", "the Wallet's way to a place inside")), "the Wallet could not be opened and moved")) return;
        if (!need((await t.trip.reaches(t.app(WALLET, withinOf(WALLET)))) && (await t.menuApp(CHAT)), "the menu's row of Chat could not be pressed")) return;
        await t.trip.at("by the menu: Chat, from its row", t.app(CHAT));
        await t.trip.back();
        await t.trip.at("by the menu: Back, the Wallet where it was", t.app(WALLET, withinOf(WALLET)));
        await t.trip.back();
        await t.trip.at("by the menu: Back twice, the Wallet's first page", t.app(WALLET));
        await t.trip.forward();
        await t.trip.forward();
        await t.trip.at("by the menu: Forward twice, Chat again", t.app(CHAT));
    }),
    part("a page that corrects its own address", {}, async (t) => {
        // (Files opened at `/` writes the account's own folder in its address: the same place, and no entry of its own.)
        await t.trip.round("Files' icon", { from: t.home, to: t.app(FILES, `/@${WHO}/`), open: () => t.icon(FILES) });
        // (Home by the menu, which is there whatever the entries before are: what follows is held by itself.)
        if (!need((await t.menuHome()) && (await t.trip.reaches(t.home)) && (await t.icon(WALLET)) && (await t.trip.reaches(t.app(WALLET))) && (await t.inPage(WALLET, "#tidy", "the Wallet's way to another address for the place it is at")), "the Wallet could not be opened and its address written again")) return;
        await t.trip.at("another address for the place, written by the page", t.app(WALLET, "/tidied"));
        await t.trip.back();
        // FAULT CAUGHT: a page's `replaceState` is taken for a move, and adds an entry.
        await t.trip.at("another address for the place, then Back", t.home);
    }),
    part("a link to a place of another app", {}, async (t) => {
        if (!need((await t.icon(CHAT)) && (await t.trip.reaches(t.app(CHAT))) && (await t.menuHome()), "Chat could not be opened and left for the home screen")) return;
        if (!need((await t.trip.reaches(t.home)) && (await t.icon(WALLET)) && (await t.trip.reaches(t.app(WALLET))), "the Wallet could not be opened")) return;
        await t.inPage(WALLET, "#other", "the Wallet's link to a place of Chat");
        // (Chat's page goes on from the place the link named to its first page inside it, while it is told the place.)
        await t.trip.at("a link to another app: Chat at the place the link named, and on to its first page there", t.app(CHAT, "/told/inside"));
        await t.trip.back();
        // FAULT CAUGHT: the push Chat's page makes while it is told the place adds an entry of its own (Back then
        // comes to the place the link named, and the page goes on from it again: a trap).
        await t.trip.at("a link to another app, then Back", t.app(WALLET));
    }),
    part("a page that floods", {}, async (t) => {
        if (!need((await t.icon(WALLET)) && (await t.trip.reaches(t.app(WALLET))), "the Wallet could not be opened")) return;
        // (THE FLOOD BEGINS WHERE THE BROWSER'S COUNT OF EACH PAGE'S WRITES BEGINS ANEW: the dock's page and the
        // Wallet's have been open longer than the time a browser counts over. So what the browser then refuses, it
        // refuses for that long from the flood on, however long the way here took: the press below falls within it.)
        const old = (ms) => performance.now() >= ms;
        if (!need(await until(async () => (await t.page.evaluate(old, COUNTED_MS)) && (await t.inside(WALLET, old, COUNTED_MS)), 2 * COUNTED_MS + T), "the pages did not come to the age the flood waits for")) return;
        if (!need(await t.inPage(WALLET, "#flood", "the Wallet's button that floods"), "the Wallet could not be made to flood")) return;
        const flooded = await until(async () => (await t.inside(WALLET, () => document.body.dataset.flooded)) ?? undefined, T);
        if (!need(flooded !== undefined, "the page did not come to the end of its flood")) return;
        say(`the page pushed ${FLOOD} times; its own browser refused ${flooded} of them`);
        // FAULT CAUGHT, in either engine: every push of a page is written to the tab's history AND what the browser
        // then refuses of the dock's own is not tried again. (Chromium counts each frame's writes by itself: with the
        // budget the dock's own never come near what it refuses. WebKit counts the whole tab's together, so that the
        // page's own flood uses them up: the dock's move is refused for some seconds, the view changes at once, and
        // the address is owed. Hence the longer wait there.)
        if (!need(await t.menuHome(), "the Network menu's Home could not be pressed after the flood")) return;
        await (engine === "webkit" ? t.patient : t.trip).at("a flood, then the menu's Home", t.home);
    }),
    part("Settings", {}, async (t) => {
        const wide = SIZE[0] >= 700;
        // (Wide, the bare address shows the first section beside the list; on a phone, the list alone.)
        const front = t.settings("", wide ? "general" : "");
        await t.trip.round("Settings", { from: t.home, to: front, open: () => t.menuSettings() });
        await t.trip.round("a section of Settings", { from: front, to: t.settings("apps"), open: () => t.section("apps") });
    }),
    part("the keyboard after Back and Forward", {}, async (t) => {
        const keysOf = () => t.inside(WALLET, () => Number(document.getElementById("keys").textContent));
        if (!need((await t.icon(WALLET)) && (await t.trip.reaches(t.app(WALLET))), "the Wallet could not be opened")) return;
        await t.trip.back();
        if (!need(await t.trip.reaches(t.home), "the walk is not at the home screen")) return;
        await t.trip.forward();
        if (!need(await t.trip.reaches(t.app(WALLET)), "the Wallet is not in front after Forward")) return;
        let before = await keysOf();
        await t.page.keyboard.press("k");
        // FAULT CAUGHT: Forward brings a loaded app to the front and leaves the keyboard with the dock.
        check(await until(async () => (await keysOf()) === before + 1, 3000), "the keyboard: after Forward to a loaded app, a key typed is the app's");
        if (!need((await t.menuHome()) && (await t.trip.reaches(t.home)), "the walk could not go home by the menu")) return;
        await t.trip.back();
        if (!need(await t.trip.reaches(t.app(WALLET)), "the Wallet is not in front after Back")) return;
        before = await keysOf();
        await t.page.keyboard.press("k");
        check(await until(async () => (await keysOf()) === before + 1, 3000), "the keyboard: after Back to a loaded app, a key typed is the app's");
    }),
];

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than fourteen minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 840_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const from = Date.now();
try {
    // (A BROWSER AS A PERSON HAS IT: Playwright starts Chromium with the browser's own guard against a flood of
    // history writes turned off; here it is left on, so that Chromium refuses what a person's Chromium refuses.)
    browser = await pw[engine].launch({ headless: true, ...(engine === "chromium" ? { ignoreDefaultArgs: ["--disable-ipc-flooding-protection"] } : {}) });
    console.log(`== ${engine} ${browser.version()}  Home's page of ${path.relative(process.cwd(), dist) || "."}  on the made-up network ${NETWORK}, signed in as ${WHO}, ${SIZE.join("x")}`);
    for (const [n, one] of parts.entries()) {
        if (ONLY && !ONLY.has(n + 1)) continue;
        console.log(`== part ${n + 1}`);
        try {
            await one(browser);
        } catch (error) {
            if (error instanceof Stopped) continue;
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} catch (error) {
    if (!(error instanceof Stopped)) throw error;
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"}: ${held} held${bad ? `, ${bad} did not` : ""} (${engine}, ${SIZE.join("x")}; ${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
