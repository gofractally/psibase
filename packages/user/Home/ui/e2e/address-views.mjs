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
//                               of the host is that page; it says where it is (`#at`) and has
//                                 `#within`  a button that takes the page to another place of its own, as a page that
//                                            moves within itself does (`history.pushState`)
//                                 `#linked`  a plain link to another page of the app (the library asks the dock, and
//                                            the dock loads it)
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
//   1  an app's icon on the home screen
//   2  THE APP STORE'S ICON: the store's own page, at the store's address, as every other icon opens its app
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

import { addressOf, roundTrips, until } from "./round-trip.mjs";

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
/** The dummy hooks' sample, as the walk expects it (src/hooks-dummy.ts), written here on its own: three of the person's apps, and the store. */
const WALLET = "tokens";
const FILES = "ipfs";
const STORE = "appstore";
const NAMES = { [WALLET]: "Wallet", [FILES]: "Files", [STORE]: "App Store" };
/** Where each made-up page goes when its `#within` is pressed: the store's, to its page of one app, as the store's own page does. */
const WITHIN = { [STORE]: `/app/${WALLET}` };
const withinOf = (app) => WITHIN[app] ?? "/within";

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".ico": "image/x-icon", ".txt": "text/plain" };
/** A made-up app's page: the library, where it is, and its two ways to another place. */
const appPage = (app) => `<!doctype html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><meta name="color-scheme" content="dark light" /><title>A made-up app</title></head><body>
<p id="own">The page of the made-up app ${app}.</p><p>It is at <code id="at"></code></p>
<p><button id="within" type="button">Another place of this page</button> <a id="linked" href="/linked">Another page of this app</a></p>
<script type="module">
import { account } from "/common/account.js";
const said = () => void (document.getElementById("at").textContent = location.pathname + location.search + location.hash);
addEventListener("popstate", said);
document.getElementById("within").addEventListener("click", () => {
    history.pushState(null, "", ${JSON.stringify(withinOf(app))});
    said();
});
said();
await account.ready;
document.body.dataset.who = String(account.current);
if (${JSON.stringify(app === FILES)} && location.pathname === "/" && account.current) {
    history.replaceState(null, "", "/@" + account.current + "/");
    said();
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

/** What Home's page draws now, as a person would read it: the bar's word for where they are, and what the stage shows. */
const seen = (page) =>
    page.evaluate(() => {
        const drawn = (el) => !!el && !el.hidden && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
        return {
            bar: (document.getElementById("here")?.innerText ?? "").replace(/\s+/g, " ").trim(),
            home: drawn(document.getElementById("launcher-root")) && !!document.querySelector("#track .slot"),
            settings: drawn(document.getElementById("settings")),
            cover: drawn(document.getElementById("cover")),
            frames: [...document.querySelectorAll("#stage > iframe")].filter(drawn).map((frame) => frame.dataset.app),
            entries: history.length,
        };
    });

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

    /** The frame Home draws for `app`, if it draws one and shows its page (not one that waits for its page's first word). */
    const frameOf = async (app) => {
        const element = await page.$(`#stage > iframe.on[data-app="${app}"]:not([data-waiting])`);
        return (await element?.contentFrame()) ?? undefined;
    };
    /** THE HOME SCREEN: the person's icons on the stage, the bar says Home, and no app's page, no settings, no cover. */
    const home = {
        address: "/",
        what: "the home screen",
        shown: async () => {
            const now = await seen(page);
            return now.home && !now.frames.length && !now.settings && !now.cover && now.bar.endsWith("Home");
        },
    };
    /** AN APP'S PAGE AT `place` OF ITS OWN: the one frame drawn is that app's, its page says it is at `place`, and the bar names the app. */
    const app = (name, place = "/") => ({
        address: `/@${name}${place}`,
        what: `${NAMES[name]}'s page at ${place}`,
        shown: async () => {
            const now = await seen(page);
            if (now.home || now.settings || now.cover || now.frames.length !== 1 || now.frames[0] !== name || !now.bar.endsWith(NAMES[name])) return false;
            const frame = await frameOf(name);
            return !!frame && (await frame.locator("#at").innerText({ timeout: 1000 })) === place;
        },
    });
    /** A real press where the thing is drawn: on an icon of the home screen, on something of Home's own, on something of an app's page. */
    const press = async (target, what) => {
        const drawn = await until(() => target.isVisible(), T);
        if (!need(drawn, `${what} is not drawn, so it cannot be pressed`)) return false;
        await target.click({ timeout: T });
        return true;
    };
    const t = {
        page,
        home,
        app,
        trip: roundTrips({ page, check, need, wait: T }),
        seen: () => seen(page),
        icon: (name) => press(page.locator(`#track .slot[data-key="${name}"] .launch`), `the icon of ${NAMES[name]} on the home screen`),
        inPage: async (name, selector, what) => {
            const frame = await until(() => frameOf(name), T);
            return need(frame, `${NAMES[name]}'s page is not shown, so nothing in it can be pressed`) && press(frame.locator(selector), what);
        },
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

/** The parts of the walk: each a person's browser of its own, which starts at Home's own address. */
const parts = [
    part("an app's icon", {}, async (t) => {
        await t.trip.round("the Wallet's icon", { from: t.home, to: t.app(WALLET), open: () => t.icon(WALLET) });
        await t.picture("wallet");
    }),
    part("the App Store's icon", {}, async (t) => {
        await t.trip.round("the App Store's icon", { from: t.home, to: t.app(STORE), open: () => t.icon(STORE) });
        await t.picture("store");
    }),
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
