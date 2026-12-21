// badges-node.mjs: THE APPS' BADGES IN HOME ITSELF ON A CHAIN, AS ONE NEW PERSON MEETS THEM. The steps are
// badges-node-steps.mjs; here the page is Home's own, the apps are the network's, and each app's own client plugin
// answers as that app's view. (The same things on stand-ins, with every edge a node cannot stage: badges-mock.mjs.)
//
// WRITTEN BEFORE THERE WAS A CHAIN THAT HOLDS THESE PIECES, AND NEVER RUN ON ONE: `node --check` and the linter have
// read it, and the two scripts it adds to its browser (`watch` below, notify-steps.mjs `played`) were tried on a page
// of two files, in both engines. What it expects of the wallet is
// READ FROM THE WALLET'S OWN CHANGE (gofractally/psibase#2795 at e6a793591d, Tokens
// client-plugin src/show.rs `badge`), not seen on a page: its count is the transfers that wait for the account to
// accept; it says a notice for each of the newest eight, whose id is the transfer's number, whose time is the
// seconds of the block it was sent in, and whose place is that transfer's own, "/waiting/<its number>". The wallet is
// one of the apps every account has (AppStore, the pre-added list). Selectors of other packages' pages are those their
// own walks press (packages/system/MultiAuth/ui/e2e/shared-account.mjs).
//
// THE APPS THAT SAY A BADGE ARE ONE TABLE, `APPS`, below: the app, how the walk makes its count go up by one, and the
// place a notice of it opens (of the notice's id). Another app is another row; nothing else here or in the steps
// knows an app. ONE ROW A RUN (APP=<app>; the first, where none is named).
//
//   1.  nobody signed in, at Home's address: the dock asks no plugin for the chain's time and no app for a badge;
//   --  the person signs up by passkey from the network's front page and is in Home (walk-lib `signUp`). The name is
//       drawn on purpose (Tokens e2e/names.mjs): READABLE, or with HASHED_USER=1 one that is stored hashed;
//   2.  the page loaded anew: Home's own plugin is asked the chain's time once each time Home's host says it is live
//       (and at nothing else), and the time is known within a block;
//   3.  only then each of the account's apps whose switch is on is asked `badge`, ONCE, each as its own view;
//   4.  one more for the account: the icon's count and the bell's number go up with no reload and nobody asked;
//   5.  "ago" follows the CHAIN'S time: the device's clock is put a day ahead and the list says "now", then a minute
//       later "1m", by itself;
//   6.  opening the list clears the bell's number; it stays cleared after a reload, kept under the account's NUMBER;
//   7.  a press on a notice shows the app at the notice's place: two presses, nothing asked;
//   8.  the app's switch off (Settings, "Badges and alerts"): no number, no notice, and after a reload that app is not
//       asked; on again: asked once;
//   9.  another account in use, one the person acts as (made on the page "New shared account", entered by its row in
//       the account's menu; its name READABLE, or with HASHED_ACCOUNT=1 hashed, and found in a page by its NUMBER):
//       each of its apps is asked as that account, nothing of the person's is shown; back, the person's own. WHAT
//       WAITS FOR THAT ACCOUNT is counted where the app's plugin says it: where the plugin, asked as the account,
//       says none (as it was found on a chain: its own query is refused there), that line is OPEN under issue 2855,
//       printed with what the plugin said and counted apart (see `OPEN_ISSUE`);
//   10. a notification of the system: none while the window is in sight; out of sight one, and its press opens the
//       notice's place;
//   11. A NODE AT ITS LIMIT (AT_LIMIT=1, and nothing else is walked then): what is shown is brought up to date at a
//       moment only, by one request of the node's head; the grey line under the account and by the list's title.
//
// AT_LIMIT=1 IS FOR A CHAIN WHOSE NODE HAS NO PLACE FOR THIS BROWSER'S SOCKETS. The node's option is
// `--max-websockets <N>` (the most sockets subscribed at once; read in rust/node/psinode-native/src/ui_events.rs and
// psinode-options, NEVER TRIED). THE STATE STEP 11 IS WRITTEN FOR: every one of the N places is taken before the
// browser comes, by N other sockets that are subscribed and stay, and N is no less than the sockets one browser
// opens (one for each host of the supervisor; not counted). Each of the browser's sockets is then answered its
// questions, subscribed to nothing, and closed with 1013 two seconds after it last asked, ten at the most.
// `--max-websockets 0` IS HARDER THAN THAT, and not that state: the node holds no more sockets that only answer than
// that number either, so each is closed with 1013 at its first subscription, and a plugin that learns what it holds
// over its socket learns nothing. The keeper that starts the walk's node (packages/system/MultiAuth/ui/e2e/chain.mjs)
// has no switch for that option, and nothing here holds the places: neither is Home's to add. On any other chain
// step 11 is said as not walked.
//
// WHAT THIS CANNOT SHOW, AND SAYS SO:
//   - that the head is followed by ONE subscription: the supervisor's host keeps its socket in a worker of its own,
//     which no page sees (Home's client plugin's tests hold it);
//   - a notice HELD BACK until its block: on a node the page is a block behind at the most (the reader's tests and
//     the made-up page's walk hold it);
//   - another PERSON signing in on the same device: walk-lib's sign-up holds that the device has one passkey;
//   - a notification of the SYSTEM pressed, a window really out of sight: no headless browser has either, so the
//     browser's `Notification` and the window's sight are played (notify-steps.mjs `played`), in both engines;
//   - that nothing is asked ON A CLOCK at a node at its limit: the unit tests hold that, with a clock of their own.
//
// A PRESS IS walk-lib's `press`, every one: the thing is drawn, in the window, with nothing over it, and each is
// counted. Nothing waits on a clock: every wait is on something the page shows or says.
//
// ONE SIZE A RUN (VIEW); with no VIEW, 1280x900 and then 390x844, a run and a person each. THE SIGN-UP IS MADE IN A
// 1280x900 WINDOW IN BOTH (its pages are not this walk's); for 390x844 the window is made that size, dark, when Home
// is reached.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs, chain-lib.mjs: a production chain on https,
// no test flag); this walk boots none and stops none. Chromium has its own virtual passkey device; WebKit is
// Playwright's WebKit with a software passkey (walk-lib.mjs says both): NOT Safari.
//
//   [ENGINE=webkit] [VIEW=1280x900|390x844] [HASHED_USER=1] [HASHED_ACCOUNT=1] [APP=<a row's app>] [AT_LIMIT=1]
//   [SHOTS=<a folder for pictures>] [WALK_STOP=1] [STOP_AFTER_POINT=3]
//       node badges-node.mjs
// STOP_AFTER_POINT=3 IS FOR A CHAIN ON WHICH NO APP SAYS A BADGE: the walk ends after point 3, point 4 is not
// begun, and the last line says "points 1-3 only" (./badges-node-plan.mjs, held by its selftest with faults
// planted). Such a run is never a whole run of this walk.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { handOff, keeper, pushAsProducer } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { hashedName, kindOf, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { lastLine, lastPointOf, leftOut, walkPoints } from "./badges-node-plan.mjs";
import { ago, askedOnce, atLimit, counted, inRole, leftSignedOut, notified, placed, seen, signedOut, switchedOff } from "./badges-node-steps.mjs";
import { played } from "./notify-steps.mjs";
import { leaveSettings } from "./settings-steps.mjs";

// ------------------------------------------------------------------ THE APPS THAT SAY A BADGE: one row each
const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
/** The flag of a transfer that WAITS, whatever the receiver does with what it is sent (Tokens e2e/accept-all.mjs `sendWaiting`). */
const WAIT = 2;
/**
 *   app     the app's account
 *   raise   how the walk makes its count go up by one for `account`: ONE MORE ON ITS ICON AND ONE NOTICE MORE. `chain`
 *           is the command line as the producer's account ({ producer, token(), push(actions) }); `n` numbers the raises
 *   place   the place inside the app that its notice `id` opens
 */
const APPS = [
    {
        // (The wallet: one more transfer waits for the account. The producer's account sends it a little of the network's token.)
        app: "tokens",
        raise: async (chain, account, n) => chain.push([{ sender: chain.producer, service: "tokens", method: "transfer", data: { token_id: await chain.token(), from: own(chain.producer), to: own(account), amount: { value: n }, memo: `waits for the walk (${n})`, data: "", flags: WAIT, terms: 0 } }]),
        // (The place of that one waiting transfer: the notice's id is the transfer's number.)
        place: (id) => `/waiting/${id}`,
    },
];
/** WHERE THE PERSON MAKES AN ACCOUNT TO ACT AS (step 9): the app whose page the row "＋ New shared account" of Home's account menu opens. */
const SHARED_APP = "auth-multi";

/** HOW FAR THIS RUN WALKS (./badges-node-plan.mjs): null, the whole walk; 3, it ends after point 3 (STOP_AFTER_POINT=3: a chain on which no app says a badge). */
let UNTIL;
try {
    UNTIL = lastPointOf(process.env);
    if (UNTIL !== null && process.env.AT_LIMIT === "1") throw new Error("a node at its limit is walked by point 11 alone (AT_LIMIT=1), which no run that ends after point 3 reaches");
} catch (e) {
    console.error(`not started: ${e.message}`);
    process.exit(2);
}
const VIEWS = ["1280x900", "390x844"];
// (No size named: each size is walked by a run of its own, one after the other.)
if (process.env.VIEW === undefined) {
    let bad = 0;
    for (const VIEW of VIEWS) bad += spawnSync(process.execPath, [...process.execArgv, fileURLToPath(import.meta.url)], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const ROW = APPS.find((row) => row.app === (process.env.APP ?? APPS[0].app));
if (!VIEWS.includes(process.env.VIEW) || !ROW) {
    console.error(`not started: VIEW is one of ${VIEWS.join(", ")}, APP one of ${APPS.map((row) => row.app).join(", ")} (see the top of this file)`);
    process.exit(2);
}
const VIEW = process.env.VIEW;
const [W, Hh] = VIEW.split("x").map(Number);
const NARROW = W <= 700;
const SHOTS = process.env.SHOTS ? path.resolve(process.env.SHOTS) : null;
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
const STOP = process.env.WALK_STOP === "1";
const AT_LIMIT = process.env.AT_LIMIT === "1";

// (The keeper's chain is asked for as this is loaded: with none up there is nothing to walk.)
const lib = await import("../../../../system/MultiAuth/ui/e2e/walk-lib.mjs").catch((e) => {
    console.error(`not started: the keeper's chain could not be reached (${String(e?.message ?? e).split("\n")[0]})`);
    process.exit(2);
});
const { ENGINE, HOME, T, accountMenu, check: need, closeBrowser, counted: costNow, counts, costs, frameOf, freeName, fromHomeScreen, homeScreen, homeState, hostOf, notes, person, press, reads, reds, signUp, since, tally, type, until, words } = lib;

const NAME = process.env.HASHED_USER === "1" ? hashedName("bn4") : readableName("bn4");
/** The account the person acts as: eight characters with a digit, as a name made by an auth service needs (walk-lib `freeName`; HASHED_ACCOUNT=1: ten, stored hashed). */
const ROLE = freeName("sa");
/** An account is the same as another BY ITS NUMBER. */
const sameAccount = (a, b) => numberText(a) === numberText(b);
/**
 * THE ONE AMONG `selector`'S ELEMENTS WHOSE `attr` NAMES `account`, BY ITS NUMBER: a page spells a hashed account as
 * the chain's row has it (by its number), not as the person typed it. Null: none does.
 */
const byAccount = async (root, selector, attr, account) => {
    const all = root.locator(selector);
    const said = await all.evaluateAll((every, name) => every.map((one) => one.getAttribute(name)), attr);
    const at = said.findIndex((one) => {
        try {
            return typeof one === "string" && sameAccount(one, account);
        } catch {
            return false;
        }
    });
    return at === -1 ? null : all.nth(at);
};
/** The same, once it is drawn (waited on the condition): the element. */
const shownByAccount = (what, root, selector, attr, account) =>
    until(what, async () => {
        const one = await byAccount(root, selector, attr, account);
        return one && (await one.isVisible()) ? one : undefined;
    });
const HOME_HOST = new URL(HOME).host;
/** The dock's own account: the name its address begins with. */
const DOCK = HOME_HOST.split(".")[0];
const began = Date.now();
console.log(`the apps' badges in Home, on a chain${AT_LIMIT ? " whose node is at its limit" : ""}: ${ENGINE} ${VIEW}; ${kindOf(NAME)}; the account acted as: ${kindOf(ROLE)}; the app: ${ROW.app}; Home is ${HOME}`);

class Stopped extends Error {}
/**
 * OPEN ON HEAD (issue 2855, "Reading as a role: the role-path session token is not built"): an app's queries carry
 * the person's sign-in and not the account's acted as, so an app's plugin, asked as that account, reads nothing of
 * it. ONE LINE OF STEP 9 STANDS ON THAT: "one more for the account acted as is one more on its icon". It is walked
 * as every other line. Where the app's plugin said no count, it is printed in full with "OPEN (issue 2855)" where
 * "FAIL" would stand, and counted apart in the last line. WHERE IT HOLDS IT IS A FAILURE ("no longer open"): the
 * day the node's side is built, this mark is taken away or the walk is red. Nothing else is softened: a count the
 * plugin SAID and Home did not show is a failure of Home's, as before.
 */
const OPEN_ISSUE = "2855";
let opened = 0;
/** What the walk is at, for an error of the page to be placed. */
let doing = "before the walk";
/** The person. Their window is 1280x900 until Home is reached. */
const p = await person("one", { width: 1280, height: 900, scheme: NARROW ? "dark" : "light" });
p.tag = `[${ENGINE} ${VIEW} ${p.label}]`;

// ------------------------------------------------------------------ what is noted in the person's browser
/** Where the walk says, for Home's page, how far ahead the device's clock is to be (the tab's own keeping: it stands across a reload). */
const CLOCK_KEY = "walk.clock.ahead";
/** Each load of a page of Home's, and each question the dock put to a plugin, in the order they came. */
const noted = [];
await p.context.exposeBinding("__walkNote", (source, note) => {
    if (note?.kind === "load") return void noted.push({ kind: "load", at: Date.now() });
    if (typeof note?.channel !== "string" || !note.channel.startsWith("dock/") || hostOf(source.page) !== HOME_HOST) return;
    if (note.kind === "event") return void noted.push({ kind: "event", app: note.channel.slice(5), name: String(note.name), said: String(note.said ?? ""), at: Date.now() });
    if (note.kind === "state") return void noted.push({ kind: "state", app: note.channel.slice(5), status: String(note.status), session: note.session, user: note.user, at: Date.now() });
    if (note.kind === "reply") return void noted.push({ kind: "reply", app: note.channel.slice(5), id: note.id, ok: note.ok === true, said: String(note.said), at: Date.now() });
    if (note.kind === "ask") noted.push({ kind: "ask", app: note.channel.slice(5), action: note.action, id: note.id, method: note.method, view: note.view, at: Date.now() });
});
/**
 * IN EVERY FRAME, BEFORE ITS OWN CODE. In Home's own page: its load is said, each event the supervisor's frame tells
 * it of is said, and the device's clock is put ahead where the walk asked for it. In the supervisor's host frame:
 * what its parent posts to it on a channel is said (the dock's own channels are told from a page's by their name,
 * where it is noted).
 */
const watch = ({ home, request, message, clock }) => {
    if (window.top === window) {
        if (location.host !== home) return;
        window.__walkNote?.({ kind: "load" });
        // (What the supervisor's frame tells this page by itself: each EVENT of a plugin, by its channel and its name.)
        window.addEventListener(
            "message",
            (event) => {
                const said = event.data;
                if (!said || said.type !== message || typeof said.channel !== "string" || !said.payload) return;
                if (event.source !== document.getElementById("iframe-client-host")?.contentWindow) return;
                const tells = said.payload;
                if (tells.kind === "event" && typeof tells.name === "string") window.__walkNote?.({ kind: "event", channel: said.channel, name: tells.name, said: String(tells.json ?? "").slice(0, 700) });
                // (And what a host says of itself: its state, and which session of it says so.)
                if (tells.kind === "state" && typeof tells.state?.status === "string") window.__walkNote?.({ kind: "state", channel: said.channel, status: tells.state.status, session: typeof tells.state.session === "number" ? tells.state.session : null, user: typeof tells.state.user === "string" ? tells.state.user : null });
                // (And each answer to a call, by the call's number: its first letters, for whoever reads a failure.)
                if (tells.kind === "reply" && typeof tells.id === "number") window.__walkNote?.({ kind: "reply", channel: said.channel, id: tells.id, ok: tells.ok === true, said: String(tells.ok === true ? (tells.json ?? "") : (tells.message ?? "")).slice(0, 700) });
            },
            true,
        );
        const ahead = Number(sessionStorage.getItem(clock) ?? 0);
        if (!(ahead > 0)) return;
        const Real = Date;
        function Ahead(...at) {
            if (!new.target) return new Real(Real.now() + ahead).toString();
            return Reflect.construct(Real, at.length ? at : [Real.now() + ahead], new.target);
        }
        Ahead.prototype = Real.prototype;
        Ahead.now = () => Real.now() + ahead;
        Ahead.parse = Real.parse;
        Ahead.UTC = Real.UTC;
        window.Date = Ahead;
        return;
    }
    if (!location.pathname.endsWith("/host.html")) return;
    window.addEventListener(
        "message",
        (event) => {
            const said = event.data;
            if (event.source !== window.parent || !said || said.type !== request || typeof said.channel !== "string") return;
            if (said.action === "open" || said.action === "call") window.__walkNote?.({ kind: "ask", channel: said.channel, action: said.action, id: typeof said.id === "number" ? said.id : null, method: typeof said.method === "string" ? said.method : null, view: typeof said.view === "string" ? said.view : null });
        },
        true,
    );
};
await p.context.addInitScript(watch, { home: HOME_HOST, request: "CLIENT_PLUGIN_REQUEST", message: "CLIENT_PLUGIN_MESSAGE", clock: CLOCK_KEY });
// (The browser's notifications and the window's sight, played in Home's own page: allowed from the start. The
// question that allows them is the made-up page's walk's, notify-mock.mjs.)
await p.context.addInitScript(`if (window.top === window && location.host === ${JSON.stringify(HOME_HOST)}) (${played})(${JSON.stringify({ permission: "granted", none: false })});`);
/** Each request Home's own page made of the node's head. */
const heads = [];
p.context.on("request", (request) => {
    try {
        const to = new URL(request.url());
        const frame = request.frame();
        if (to.host === HOME_HOST && to.pathname === "/common/tapos/head" && frame.parentFrame() === null && hostOf(frame.page()) === HOME_HOST) heads.push(Date.now());
    } catch {
        // (A request that no frame made is not the page's.)
    }
});

// ------------------------------------------------------------------ what is said, and what is counted
/** A check of the steps: one line, counted; the walk goes on (WALK_STOP=1: it ends at the first that fails). */
const say = (ok, what) => {
    counts[ok ? "ok" : "fail"] += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${p.tag} ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};
const picture = async (name) => {
    if (SHOTS) await p.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${VIEW}-${name}.png`) }).catch(() => {});
};
/** A step: what it found, the presses it made, how long it took. One that cannot go on ends the walk: the next stands on it. */
const step = async (label, fn) => {
    p.log.length = 0;
    doing = label.slice(0, 60);
    const from = Date.now(), pressed = p.presses; // prettier-ignore
    try {
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   ${p.tag} ${label}${said ? ` — ${said}` : ""} (${p.presses - pressed} press${p.presses - pressed === 1 ? "" : "es"}, ${((Date.now() - from) / 1000).toFixed(1)} s)`);
    } catch (e) {
        if (e instanceof Stopped) throw e;
        counts.fail += 1;
        console.log(`FAIL ${p.tag} ${label} — ${String(e?.message ?? e).split("\n")[0].slice(0, 1500)}`);
        await picture(`fail-${counts.fail}`);
        console.log(`     at ${p.page.url().slice(0, 160)}: "${words(await p.page.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        for (const line of p.log.slice(-20)) console.log(`     ${line}`);
        throw new Stopped();
    }
};

// ------------------------------------------------------------------ Home's window, the chain, the device: as the steps are handed them
/** What went wrong in Home's own page while it was walked (an app's own page is not Home's). */
const errors = [];
/** What Home calls each of the account's apps. */
const names = {};
const home = () =>
    p.page
        .evaluate(() => {
            const has = window.__home;
            if (!has) return null;
            return {
                account: has.account ?? null,
                role: has.role ? { account: has.role.account } : null,
                active: has.active ?? null,
                badges: has.badges,
                apps: [...has.store.apps],
                read: has.store.read === true,
                names: has.appNames,
                off: Object.entries(has.settings?.values?.badges ?? {}).filter(([, on]) => on === false).map(([app]) => app), // prettier-ignore
                written: has.settings?.synced === true && has.settings?.unwritten === false,
                routes: has.routes,
                slots: has.slots,
            };
        })
        .catch(() => null);
const loads = () => noted.filter((one) => one.kind === "load").length;
/** The walk's own reload of Home's page is under way: from the reload until Home is up again. */
let reloading = false;
/** What the engine wrote of a request that the walk's reload took the page away from (see where the page's errors are heard). */
const cut = [];
const up = async () => {
    const has = await until(`Home up as ${NAME}, the account's apps read`, async () => {
        const has = await home();
        return !!has && typeof has.account === "string" && sameAccount(has.account, NAME) && has.read;
    });
    reloading = false;
    return has;
};
const reloaded = async () => {
    const before = loads();
    reloading = true;
    await p.page.reload({ waitUntil: "commit" });
    await until("Home's page to be loaded anew", async () => loads() > before);
};
/** The head's time, in seconds, asked of the node by the keeper (as the chain's admin): no request of this browser's. */
const chainTime = async () => {
    const said = await keeper({ cmd: "ask", service: DOCK, target: "/common/tapos/head" });
    const seconds = said.status === 200 ? Math.floor(Date.parse(JSON.parse(said.text).time) / 1000) : NaN;
    need(Number.isFinite(seconds), `the node's head could not be read (status ${said.status}: ${words(said.text).slice(0, 200)})`);
    return seconds;
};
/** The command line, as the producer's account. */
const producer = handOff().chain.producer;
let token;
const chain = {
    producer,
    // (The network's own token, of which the first producer holds the treasury: asked of the chain.)
    token: async () => (token ??= await reads("genesis", "get_token", {})),
    push: (actions) => pushAsProducer(actions),
};
/** Each raise the walk made: for whom, of which app, and the chain's times just before and just after. */
const made = [];
const t = {
    get page() {
        return p.page;
    },
    engine: ENGINE,
    narrow: NARROW,
    me: NAME,
    number: String(accountNumber(NAME)),
    dock: DOCK,
    sameAccount,
    names,
    errors,
    check: say,
    need,
    until,
    picture,
    press: (selector, what) => press(p, p.page, p.page, selector, what),
    pressed: () => p.presses,
    cost: () => costNow(p),
    costs: async (from) => {
        const cost = since(p, from);
        await Promise.all(cost.pushes.map((push) => push.read));
        return { pushes: cost.pushes.length, prompts: cost.prompts.length };
    },
    home,
    arrive: async () => {
        await p.page.goto(`${HOME}/`, { waitUntil: "commit" });
        return until("Home's page to say that nobody is signed in, or the tab to be taken to the network's sign-in", async () => {
            if (hostOf(p.page) !== HOME_HOST) return `the tab was taken to ${hostOf(p.page)}`;
            // (Home's page has heard that nobody is signed in, and is loaded. For a visitor it starts no frame of the
            // supervisor at all, as it was found on a chain: said, not asked for.)
            const there = await p.page.evaluate(() => (window.__home?.account === null && document.readyState === "complete" ? { frame: !!document.getElementById("iframe-client-host") } : null)).catch(() => null);
            return there ? `Home's own page, ${there.frame ? "the supervisor's frame in it" : "no frame of the supervisor in it"}` : undefined;
        });
    },
    /** What the dock asked, and how many heads Home's page read, while the FIRST page of Home's stood: from its load to the next load of a page of Home's. Null: there was no next. */
    firstStay: () => {
        const first = noted.findIndex((one) => one.kind === "load");
        const next = noted.findIndex((one, i) => i > first && one.kind === "load");
        if (first === -1 || next === -1) return null;
        return { asks: noted.slice(first, next).filter((one) => one.kind === "ask"), heads: heads.filter((at) => at < noted[next].at).length };
    },
    reloaded,
    up,
    reload: async () => {
        await reloaded();
        await up();
    },
    loads,
    mark: () => noted.length,
    asks: (from) => noted.slice(from).filter((one) => one.kind === "ask"),
    events: (from) => noted.slice(from).filter((one) => one.kind === "event"),
    states: (from) => noted.slice(from).filter((one) => one.kind === "state"),
    /** Everything noted from `from` on, in the order it came: loads, the dock's questions, their answers, events, hosts' states. */
    told: (from) => noted.slice(from),
    /** The issue a line of this walk is OPEN under on head, and such a line as it was found: printed in full, counted apart from what passed and what failed. */
    issue: OPEN_ISSUE,
    openLine: (what) => {
        opened += 1;
        console.log(`OPEN (issue ${OPEN_ISSUE}) ${p.tag} ${what}`);
    },
    /** What `app`'s plugin answered to each call of `method` the dock made from `from` on, in order: { ok, said } (said: the answer's first letters, or why not). */
    answers: (from, app, method) => {
        const since = noted.slice(from);
        return since.filter((one) => one.kind === "ask" && one.app === app && one.action === "call" && one.method === method).map((call) => since.find((one) => one.kind === "reply" && one.app === app && one.id === call.id && one.at >= call.at) ?? { ok: false, said: "(no answer noted)" });
    },
    /** Everything noted of the page that is up now, in the order it came: the dock's questions, the events and the hosts' states it was told. */
    pageNotes: () => noted.slice(noted.map((one) => one.kind).lastIndexOf("load")),
    sinceLoad: () => noted.slice(noted.map((one) => one.kind).lastIndexOf("load") + 1).filter((one) => one.kind === "ask"),
    heads: () => heads.length,
    chainTime,
    goHome: () => homeScreen(p),
    open: (app) => fromHomeScreen(p, app, `the home screen: the icon of ${names[app] ?? app}`),
    settings: async () => {
        const menu = await accountMenu(p);
        await press(p, p.page, p.page, menu.locator('[data-do="me-settings"]'), 'the account menu: "Settings"');
        await p.page.waitForSelector("#settings:not([hidden])", { timeout: T });
        // (Wide: "General" is open beside the sections. Narrow: the sections come first.)
        const pane = p.page.locator('#settings .st-pane[data-section="general"]');
        if (!(await pane.isVisible().catch(() => false))) await press(p, p.page, p.page, '#settings [data-settings-go="general"]', 'Settings: "General"');
        await pane.waitFor({ state: "visible", timeout: T });
    },
    leaveSettings: () => leaveSettings(p.page),
    raise: async (row, account = NAME) => {
        const from = await chainTime();
        const did = await row.raise(chain, account, made.length + 1);
        need(did.code === 0, `the walk could not make the count of ${row.app} go up for ${account}: ${words(did.said).slice(-300)}`);
        made.push({ app: row.app, account, from, to: await chainTime() });
    },
    raised: (row, account = NAME) => made.filter((one) => one.app === row.app && one.account === account),
    role: {
        account: ROLE,
        enter: async () => {
            const row = await shownByAccount(`the row of ${ROLE} in the account menu`, await accountMenu(p), "[data-role-enter]", "data-role-enter", ROLE);
            await press(p, p.page, p.page, row, `the account menu: the row of ${ROLE}`);
            await until(`${ROLE} to be the account in use`, async () => {
                const role = (await homeState(p.page)).role;
                return !!role && sameAccount(role.account, ROLE);
            });
        },
        leave: async () => {
            await press(p, p.page, p.page, (await accountMenu(p)).locator("#role-return"), "the account menu: the way back to the person");
            await until("the person's own account to be the one in use", async () => (await homeState(p.page)).role === null);
        },
    },
    device: {
        raised: () => p.page.evaluate(() => window.__played.raised.map((one) => ({ title: one.title, body: one.body, tag: one.tag }))),
        press: (n) => p.page.evaluate((n) => window.__played.raised[n]?.onclick?.(new Event("click")), n),
        hide: () => p.page.evaluate(() => window.__played.sight(true)),
        show: () => p.page.evaluate(() => window.__played.sight(false)),
        forward: () => p.page.evaluate(() => window.__played.forward),
        clockAhead: (ms) => p.page.evaluate(([key, ms]) => sessionStorage.setItem(key, String(ms)), [CLOCK_KEY, ms]),
        clockOff: async () => (await p.page.evaluate(() => Date.now())) - Date.now(),
    },
};

/**
 * SET-UP FOR STEP 9, as a person does it: the row "＋ New shared account" of Home's account menu, a name, "Create
 * shared account" (the presses of shared-account.mjs, steps 2 and 3, for an account of one). One transaction.
 */
/** Why the page made no such account (its own words); undefined: it made it. */
let roleRefused;
const makeRole = async () => {
    await accountMenu(p);
    await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
    const page = await until('the page "New shared account" in front', async () => ((await homeState(p.page)).active === SHARED_APP ? frameOf(p.page, SHARED_APP) : undefined));
    await type(p, p.page, page, "#name", ROLE, "New shared account: the name");
    await until('"Create shared account" to take a press', () => page.locator("#create").isEnabled());
    await page.locator("#create").scrollIntoViewIfNeeded();
    const from = costNow(p);
    await press(p, p.page, page, "#create", "New shared account: Create shared account");
    // (The page says the account is made, or says why it is not. A name the page does not make is the page's own
    // word, said here as it stands: that is nothing of the badges', and step 9 is then not walked.)
    const said = await until("the page to say that the account is made, or why it is not", async () => {
        if (await page.locator("#created").isVisible()) return { made: true };
        const problem = words((await page.locator('[role="alert"]').allInnerTexts()).join(" "));
        return problem ? { made: false, problem } : undefined;
    });
    if (!said.made) {
        roleRefused = said.problem;
        return `NOT MADE, by the page's own word: "${said.problem}"`;
    }
    await shownByAccount(`${ROLE} among the page's shared accounts, made`, page, '#shared [data-group][data-pending="false"]', "data-group", ROLE);
    return `${ROLE} made on the page: ${await costs(p, from, { pushes: 1, prompts: 0 }, "Create shared account")}`;
};

// ------------------------------------------------------------------ the walk
try {
    if (!AT_LIMIT) await step("1. nobody is signed in, at Home's address: nothing is asked", () => signedOut(t));
    await step(`${NAME} signs up by passkey from the network's front page and is in Home`, () => signUp(p, NAME));
    if (!AT_LIMIT) await step("1, at its end. for as long as that first page stood, nothing was asked", async () => leftSignedOut(t));
    p.page.on("pageerror", (e) => {
        const from = String(e?.stack ?? "");
        // (A REQUEST THE WALK'S OWN RELOAD CUT OFF. WebKit writes a line of its own for a request that was still on its
        // way when the page was taken away, and Playwright hands every such line on as an error of the page. The page
        // that asked is gone, and its code catches what it asks. That line, and only while the walk's reload is under
        // way, is counted apart and said at the end; anything else is the page's.)
        if (reloading && /^Fetch API cannot load \S+ due to access control checks\.$/.test(from.split("\n")[0])) return void cut.push(from.split("\n")[0]);
        // (Said by Home's own code, or by nobody that can be named: an app's own page is not Home's.)
        if (/\/\/home\./.test(from) || !/https?:\/\//.test(from)) errors.push(`${String(e?.message ?? e).slice(0, 300)} [while: ${doing}; its stack begins: ${from.split("\n")[0].slice(0, 160) || "none"}]`);
    });
    if (NARROW) await p.page.setViewportSize({ width: W, height: Hh });
    await step(`the home screen is in front, and ${ROW.app} is one of the person's apps`, async () => {
        await up();
        await homeScreen(p);
        const has = await home();
        Object.assign(names, has.names);
        need(has.apps.includes(ROW.app), `a new person does not have ${ROW.app} (their apps: ${has.apps.join(", ")}): this walk adds none`);
        await picture("home-screen");
        return `the person's apps: ${has.apps.map((app) => `"${names[app] ?? app}"`).join(", ")}`;
    });
    if (AT_LIMIT) await step("11. a node at its limit: what is shown is as of a moment, and says so", () => atLimit(t, ROW));
    else {
        // (The walk's parts, each from the point it begins at: the plan begins those this run walks, and no other.)
        await walkPoints(
            [
                { from: 2, run: () => step("2, 3. loaded anew: the chain's time is asked once for each \"live\" of Home's host and known within a block; then each app is asked once, as its own view", () => askedOnce(t)) },
                {
                    from: 4,
                    run: async () => {
                        await step("4. counts change with no reload", () => counted(t, ROW));
                        await step('5. "ago" follows the chain\'s time, the device\'s clock a day ahead', () => ago(t, ROW));
                        await step("6. opening the list clears the bell's number, and it stays cleared", () => seen(t, ROW));
                        await step("7. a press on a notice shows the app at the notice's place", () => placed(t, ROW));
                        await step("8. the app's switch: off, it is not asked after a reload; on again, asked once", () => switchedOff(t, ROW));
                        await step(`set-up for 9: ${NAME} makes ${ROLE}, an account to act as, on the page "New shared account"`, makeRole);
                        if (roleRefused === undefined) await step("9. another account in use: its own badges, nothing of the person's; back, the person's own", () => inRole(t, ROW));
                        else console.log(`     NOT WALKED ${p.tag} step 9, another account in use: the page "New shared account" makes no account named ${ROLE} ("${roleRefused}")`);
                        await step("10. a notification of the system: none in sight; out of sight one, and its press opens the place", () => notified(t, ROW));
                    },
                },
            ],
            UNTIL,
        );
        say(heads.length === 0, `on a node that tells the page of its blocks, Home's own page asked for no head in all that was walked (${heads.length} requests)`);
    }
    say(errors.length === 0, `Home's own page said no error (${errors.length}${errors.length ? `: ${errors.slice(0, 3).join(" | ")}` : ""})`);
    if (cut.length) console.log(`     ${cut.length} request${cut.length === 1 ? "" : "s"} of the page cut off by a reload of the walk's own, which ${ENGINE} writes as an error: ${[...new Set(cut)].join(" | ")}`);
} catch (e) {
    if (!(e instanceof Stopped)) {
        counts.fail += 1;
        console.log(`FAIL ${p.tag} the walk could not go on: ${String(e?.stack ?? e).split("\n").slice(0, 3).join(" | ")}`);
    }
}

// ------------------------------------------------------------------ what it cost, and how it ended
console.log(`${reds.length ? "FAIL" : "ok  "} ${p.tag} every press was made where the thing is drawn${reds.length ? `: NOT ${reds.length} (${reds.join(" | ")})` : ""}`);
if (notes.length) console.log(`     ${notes.length} note(s), above`);
if (leftOut(UNTIL)) console.log(`     NOT WALKED ${p.tag} ${leftOut(UNTIL)}`);
console.log(`     NOT WALKED ${p.tag} ${AT_LIMIT ? "steps 1 to 10: the node is at its limit, where nothing changes by itself" : "step 11, a node at its limit: this chain's node has a place for the browser's socket (AT_LIMIT=1, on a chain started so)"}`);
// (WHAT HOME'S OWN HOST SAID OF ITSELF AFTER EACH LOAD of a page of Home's, with its time since that load: for whoever
// reads the host's states. Said by the supervisor's frame in Home's page, on the dock's own channel.)
{
    const starts = noted.flatMap((one, i) => (one.kind === "load" ? [i] : []));
    starts.forEach((from, n) => {
        const page = noted.slice(from, starts[n + 1] ?? noted.length);
        const states = page.filter((one) => one.kind === "state" && one.app === DOCK);
        if (states.length) console.log(`     load ${n + 1} of Home's page: its own host said ${states.map((one) => `"${one.status}" at ${one.at - page[0].at} ms`).join(", ")} (session${new Set(states.map((one) => one.session)).size === 1 ? "" : "s"} ${[...new Set(states.map((one) => one.session))].join(", ")})`);
    });
}
console.log(`cost [${ENGINE} ${VIEW}] ${await tally(p).catch((e) => `not counted: ${e.message}`)}`);
await closeBrowser();
const failed = counts.fail + (reds.length ? 1 : 0);
console.log(lastLine({ engine: ENGINE, view: VIEW, until: UNTIL, passed: counts.ok, failed, opened, issue: OPEN_ISSUE, seconds: Math.round((Date.now() - began) / 1000) }));
process.exit(failed ? 1 : 0);
