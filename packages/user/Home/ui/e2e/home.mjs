// The dock (gofractally/psibase#2444), end to end in Chromium with a
// virtual passkey against a running node booted by demo-chain.sh: someone
// signs up, opens their apps from the dock, and one app asks another for
// something the person must approve, WITH NO PAGE NAVIGATING: the owning
// app's own approval page comes up on top, inside the dock, and goes away.
//
// IT STARTS WHERE A NEW ACCOUNT STARTS: in the dock's WELCOME. Every new
// account enters by an invite (gofractally/psibase#2532) and its sign-up
// ends in Home at /?welcome=<inviter>&invite=<id>, with the first page of
// the itinerary in front (main.ts, "the welcome"). The walk's three
// accounts leave it the three ways there are: "Not now" on each page, the
// bar's Home, and an app the person opens themselves (the bar's Home, then
// the app's icon on the home screen); and it holds that no welcome
// comes up for an account that did not come by its own invite.
//
// THE DOCK IS THE ONE BAR: an app is opened by its icon on the landing page's home screen
// (`#track .slot`); one that is open already, also by its row in the network's panel (`#net`, `#panel-net`);
// the account's panel is `#me` / `#panel-me`. An app in the account's dock
// opens as the account at once: no round per app, no note to press.
//
// THE CHAIN IS CHANGED WHILE IT RUNS, and put back: the apps the walk
// opens that a new account does not have are put on the store's pre-added
// list (see NEEDED below), and the list is set back when the walk ends.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> \
//   PSIBASE=<psibase> CHAIN_DIR=<the chain's directory> SHOP_PLUGIN=<echo_plugin.wasm> \
//   VERIFY_WASM=<VerifyMirror.wasm> VERIFY_SCHEMA=<VerifyMirror-schema.json> \
//   node home.mjs <port>
//
// ALL OF THESE ARE NEEDED, and the walk says so and does not start without
// them. VERIFY_WASM and VERIFY_SCHEMA are a service that takes any action
// (services/psibase_tests VerifyMirror), put at the asking app's account so
// that its own action in the one transaction is applied: the walk claims
// "paid", in the dock and at the app's own host, and without a service
// there the chain refuses the transaction ("unknown service account").
//
// Run IN THE TREE (the kinds of names are another package's, Tokens ui/e2e/names.mjs, taken from where it is), with
// lib.mjs, chain-tool.mjs and held-steps.mjs beside it and `playwright-core` found by its name (lib.mjs asks for it).
// As a browser that keeps a framed origin's storage apart for each top-level
// page (Safari's rule), with Vault/e2e/partitioned.mjs beside it (NOT RUN
// since the walk was moved to the one bar and the welcome, 2026-12-13):
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 node --import ./partitioned.mjs home.mjs <port>
//
// THE ASKING APP is clpsi's test plugin (rust/clpsi/tests/echo-plugin) put
// on the chain as the app `echo`: its `shop_buy` opens a transaction, asks
// the wallet's plugin for a payment (`request_payment`), adds an action of
// its own and submits. Its page is a document the node serves at every
// host (`/common/chainid`), with this script's harness run in it: it uses
// `clientPlugin()` and `dock` from the node's common-lib, as any app's page.
import fs from "node:fs";
import path from "node:path";

import { chainTool } from "./chain-tool.mjs";
import { earsOn, frameHeld, frameIs, heard, keyboardAt, keysAsItComesUp, openInstants, pageOn } from "./held-steps.mjs";
import { leaveSettings, openSettingsAt } from "./settings-steps.mjs";
import { HOME, SHIM, T, carryOn, check, done, dockState, frameOf, needsNewAccounts, originOf, person, pressSignInAtWww, root, shots, step } from "./lib.mjs";
import { readableName } from "../../../Tokens/ui/e2e/names.mjs";

// EACH ACCOUNT'S NAME IS DRAWN READABLE (gofractally/psibase#3248; Tokens ui/e2e/names.mjs): two letters and six at
// random, as before, but never one that is stored hashed. A hashed name reads back as `#` and thirteen letters where
// the chain writes an account by its number, and a step that looks for the name there fails by the draw alone (of
// these shapes, 2 to 17 names in 100 were hashed).
const A = readableName("dk");
// THE ASKING APP STANDS AT AN ACCOUNT OF ITS OWN, WHICH NO PACKAGE HAS (a name with a digit in it, as a free name
// has): the walk makes the account, puts a service that takes any action there, stores its site in the account's
// files as an app folder (a front page, the test plugin (clpsi's), and a listing), LISTS IT IN THE APP STORE as the
// account itself, and puts it on the store's pre-added list. The dock shows an account only if a listing names it
// (Home ui/src/store.ts `dockOf`), which is why it is listed and not only pre-added. (It stood at `bridge` until
// 2026-12-16, which a chain with the Bridge package cannot give it: the walk's service could not be deployed over
// the real one.)
const SHOP = "shop7walk";
const SHOP_NAME = "Walk Shop";
/** The asking app as the dock's sentences name it: its account, and its listing's name. */
const SHOP_SAID = `@${SHOP} ("${SHOP_NAME}")`;
const HARNESS = "/common/chainid";
const OTHER = "https://bridge.other-network.example";

await needsNewAccounts("home.mjs");
/**
 * PROFILE'S WELCOME PAGE ASKS WHO YOU ARE AND NOTHING ELSE (a name, a picture). It says nothing of the invite that
 * made the account: nobody it is "From", no amount, no gift or fuel, and no favor. And it did not ask for the invite's
 * record: no request of this browser went to the invite app by Profile's host (`toInviteByProfiles`, heard from the
 * walk's start).
 */
const toInviteByProfiles = [];
const hearProfilesAskingInvite = (context) => context.on("request", (r) => void (new URL(r.url()).host === `profiles.${root}` && /^\/proxy\/invite\b/.test(new URL(r.url()).pathname) && toInviteByProfiles.push(r.url())));
const asksOnlyWhoYouAre = async (frame, when) => {
    const said = (await frame.locator("body").innerText()).replace(/\s+/g, " ").trim();
    check((await frame.locator("#from, #from-who, #from-what").count()) === 0, `Profile's welcome page (${when}) has a place for who it is from`);
    check(!/From @|\b(favor|gift|fuel|invit\w*)\b/i.test(said) && !/\d\s*psi\b/.test(said), `Profile's welcome page (${when}) speaks of the invite: "${said.slice(0, 200)}"`);
    check((await frame.locator("#display-name").isVisible()) && (await frame.locator("#choose").isVisible()), `Profile's welcome page (${when}) does not ask for a name and a picture`);
    check(toInviteByProfiles.length === 0, `Profile's page asked the invite app: ${toInviteByProfiles.slice(0, 3).join(", ")}`);
};
const p = await person();
const { page, context } = p;
hearProfilesAskingInvite(context);
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});

// The asking app's page: the harness, run where the node serves that document at the app's host, top or framed.
await context.addInitScript(
    ([harness, shop, shim]) => {
        // (At the asking app's host, and at the wallet's: the wallet's own view, for the claim below.)
        // (And at the test app's further pages, `/page/…`, which the walk answers itself: see PAGES.)
        if ((window.location.pathname !== harness && !window.location.pathname.startsWith("/page/")) || !["tokens.", `${shop}.`].some((h) => window.location.hostname.startsWith(h))) return;
        const run = async () => {
            // (`/page/mute…` has NO library: it says to the dock only what the walk tells it to.)
            if (window.location.pathname.startsWith("/page/mute")) return void (window.ready = true);
            const lib = await import("/common/common-lib.js");
            // (`/page/rewrite`: the page changes its own address as soon as its library is there, before the dock's
            // word can have come: the hello is to say the path the document LOADED with.)
            if (window.location.pathname === "/page/rewrite") {
                window.rewroteAt = { greeted: window.__dockHello === true };
                window.history.replaceState(null, "", "/page/rewritten");
            }
            window.lib = lib;
            window.plugin = lib.clientPlugin();
            window.heard = [];
            window.ready = true;
        };
        // (THE PRESS THAT TAKES THE PAGE AWAY, for the step "an app's page that leaves": any page can do this to
        // its own frame, and the sign-in page lets the dock's host frame it.)
        const leave = () => {
            if (!window.location.hostname.startsWith(`${shop}.`)) return;
            const press = document.createElement("button");
            press.id = "leave";
            press.textContent = "Account & keys";
            press.style.cssText = "position:fixed;left:40px;top:120px;padding:12px 18px;font-size:16px";
            press.addEventListener("click", () => window.location.assign(`${window.location.origin.replace(`//${shop}.`, "//supervisor.")}/sign-in.html?step=manage`));
            document.body.append(press);
        };
        // THE WORD OF THIS LOAD is brought back by the page library (common-lib dock.ts), which the harness loads:
        // the dock shows a slot only when the word of the frame's load comes back in a hello with the path the
        // dock started (Home's slot.ts). Each word is kept where the next document of this host can read it, for
        // the step that says an OLD word again.
        // (LIB_WORD_SHIM=1, for a chain whose library is from before the word: the walk brings it back BY HAND,
        // as the library does: it asks for the word as it starts and also hears the one posted at the load; the
        // first wins, ONE hello per load, with the page's own path.)
        let greeted = false;
        // (Whether the dock has answered this document's hello with its own: what a walk reads to know which came first.)
        window.addEventListener("message", (e) => { if (e.source === window.parent && e.data?.dock === 1 && e.data.type === "hello") window.__dockHello = true; });
        const loadedAt = `${window.location.pathname}${window.location.search}${window.location.hash}`;
        window.addEventListener("message", (e) => {
            const m = e.data;
            if (e.source !== window.parent || !m || m.dock !== 1 || m.type !== "word") return;
            sessionStorage.setItem("walk.words", JSON.stringify([...new Set([...JSON.parse(sessionStorage.getItem("walk.words") ?? "[]"), m.word])]));
            if (!shim || greeted || window.location.pathname.startsWith("/page/mute")) return;
            greeted = true;
            window.parent.postMessage({ dock: 1, type: "hello", word: m.word, path: loadedAt }, e.origin);
        });
        if (shim && window.top !== window && !window.location.pathname.startsWith("/page/mute")) window.parent.postMessage({ dock: 1, type: "ask-word" }, "*");
        const start = () => (leave(), run().catch((e) => console.error("harness:", e)));
        if (document.body) start();
        else document.addEventListener("DOMContentLoaded", start);
    },
    [HARNESS, SHOP, SHIM],
);
// THE TEST APP'S FURTHER PAGES (`/page/<n>` at its host), answered here: a document of the app's own origin with
// nothing in it, in which the harness runs like at its first page. For the steps in which the app's page asks the
// dock to go on to another page of the app.
const PAGES = `${originOf(SHOP)}/page/`;
await context.route(`${PAGES}**`, (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>a further page</title><body><p>A further page of the test app.</p></body>" }));
// A page of ANOTHER NETWORK: answered here, so that nothing outside this machine is asked. It says hello to whoever
// opened it, answers each message with what it was sent and who sent it, and TRIES TO SEND THE DOCK'S TAB AWAY.
await context.route(`${OTHER}/**`, (route) =>
    route.fulfill({
        status: 200,
        contentType: "text/html",
        body: `<!doctype html><title>another network</title><p>The other network's page.</p><script>
            const seen = { hasOpener: !!window.opener };
            try { seen.openerIsItsTop = window.opener === window.opener.top; } catch (x) { seen.openerIsItsTop = x.name; }
            try { window.opener.top.location.href = location.origin + "/taken-over"; seen.sentTheTabAway = "no error"; } catch (x) { seen.sentTheTabAway = x.name; }
            addEventListener("message", (e) => e.source.postMessage({ echo: e.data, from: e.origin, sourceIsOpener: e.source === window.opener }, e.origin));
            window.opener.postMessage({ hello: "from the other network", seen }, "*");
        </script>`,
    }),
);

/** Every transaction pushed by any page, frame or worker of this browser. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
    const entry = { status: undefined };
    pushes.push(entry);
    request.response().then((r) => (entry.status = r?.status()), () => undefined);
});
/** The addresses the TAB was at: a navigation of the top-level page, by anybody. */
const tops = () => p.navigations.filter((n) => n.top).map((n) => n.url);

const cli = process.env.PSIBASE;
const shopPlugin = process.env.SHOP_PLUGIN;
const verify = [process.env.VERIFY_WASM, process.env.VERIFY_SCHEMA];
const lacking = [
    !cli && "PSIBASE (the psibase command line)",
    !process.env.CHAIN_DIR && "CHAIN_DIR (the chain's directory, for its socket)",
    !(shopPlugin && fs.existsSync(shopPlugin)) && "SHOP_PLUGIN (echo_plugin.wasm, the asking app's plugin)",
    !(verify[0] && fs.existsSync(verify[0])) && "VERIFY_WASM (VerifyMirror.wasm, the asking app's service)",
    !(verify[1] && fs.existsSync(verify[1])) && "VERIFY_SCHEMA (VerifyMirror-schema.json)",
].filter(Boolean);
if (lacking.length) {
    console.error(`not started: the asking app is put on the chain by this walk, with a service of its own, and these are not given or are not files:\n  ${lacking.join("\n  ")}`);
    process.exit(2);
}
/** The chain's command line and what a walk prepares its chain with (chain-tool.mjs, beside this). */
const { P, fuel, setPreAdded } = chainTool({ cli, chainDir: process.env.CHAIN_DIR, host: process.env.PSIBASE_HOST ?? "psibase.localhost" });

const atHome = (who) => async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === who;

/**
 * A NEW ACCOUNT, AND WHERE ITS SIGN-UP ENDS. Every new account enters by an invite (gofractally/psibase#2532): the
 * vault's window ends in Home at `/?welcome=<inviter>&invite=<id>`, signed in, and the visitor STAYS there (lib.mjs
 * `signUpAtWww` ends there too, and its walks go on to another page at once). The address they arrived at.
 */
const signUp = async (q, name) => {
    await pressSignInAtWww(q.page);
    q.arrived = undefined;
    const from = q.navigations.length;
    await carryOn(q, name, async () => q.arrived !== undefined, 90000);
    // (WHERE THE VAULT'S WINDOW WAS SENT, from the navigations of the tab: the dock takes the invite out of its
    // address as soon as it has read it, so the address a moment later no longer says how the visitor came.)
    const sent = q.navigations.slice(from).filter((n) => n.top && n.url.startsWith(`${HOME}/`));
    return sent.find((n) => new URL(n.url).searchParams.has("welcome"))?.url ?? sent[0]?.url ?? q.arrived;
};

/** What the dock's page shows and holds: its own account of itself (`window.__home`), and what is on the page. */
const seen = (tab) =>
    tab.evaluate(() => {
        const h = window.__home;
        const shown = (id) => {
            const e = document.getElementById(id);
            return !!e && !e.hidden && e.getClientRects().length > 0;
        };
        const words = (id) => (document.getElementById(id)?.innerText ?? "").replace(/\s+/g, " ").trim();
        return JSON.parse(
            JSON.stringify({
                account: h.account,
                active: h.active ?? null,
                frames: h.frames,
                routes: h.routes,
                welcome: h.welcome,
                apps: h.store.apps,
                desktop: shown("desktop"),
                // (Every frame in the stage, as the document has it: an app's page, whatever the dock says it holds.)
                staged: [...document.querySelectorAll("#stage iframe")].map((f) => f.getAttribute("src") ?? ""),
                here: words("here"),
                me: document.getElementById("me").getAttribute("aria-label") ?? "",
                lead: words("lead"),
                // (The home screen's icons of the account's apps, by the names under them: launcher.tsx. The way to the store is an icon too, counted only where the store is one of the account's apps.)
                tiles: [...document.querySelectorAll("#track .slot")].filter((slot) => h.store.apps.includes(slot.dataset.key)).map((slot) => slot.querySelector(".name")?.textContent ?? ""),
                address: location.pathname + location.search,
                kept: localStorage.getItem("home.desk.v1"),
            }),
        );
    });
/**
 * The frame of `app` in the dock, WAITED FOR. The dock lists a frame (`window.__home.frames`) as soon as it has made
 * the element and given it its address; the browser's own account of the frame has that address only once the
 * document is on its way, and until then `frameOf` finds none. (A person meets nothing of this: the element is in
 * the stage from the first moment, empty until its page draws, as any page that is loading.)
 */
const framed = async (tab, app, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const f = frameOf(tab, app);
        if (f) return f;
        if (Date.now() > end) throw new Error(`the dock lists a frame of ${app} and the browser has none at ${app}'s host`);
        await tab.waitForTimeout(100);
    }
};
/** What this device keeps of `who`'s desk (the dock's own storage): the next visit starts from it. */
const keptOf = (s, who) => JSON.parse(s.kept ?? "{}").desks?.[who] ?? {};
/** No itinerary, and nothing of one: the dock holds none, keeps none for the next visit, and no app stands at a welcome page. */
const noWelcome = (s, who, where) => {
    check(s.welcome === null, `${where}: the dock is in a welcome: ${JSON.stringify(s.welcome)}`);
    check(!("welcome" in keptOf(s, who)), `${where}: this device keeps a welcome for the next visit: ${JSON.stringify(keptOf(s, who))}`);
    const at = [...Object.values(s.routes), ...Object.values(keptOf(s, who).routes ?? {}), ...s.staged].filter((r) => /welcome\.html/.test(r));
    check(at.length === 0, `${where}: a welcome page is still held: ${at.join(", ")}`);
};
/** The dock's own landing page, in front, with no app's frame. */
const landed = (s, who, where) => {
    check(s.account === who && s.active === null && s.frames.length === 0 && s.staged.length === 0, `${where}: the dock has ${JSON.stringify({ account: s.account, active: s.active, frames: s.frames, staged: s.staged })}`);
    check(s.desktop && s.here.endsWith("Home") && s.address === "/", `${where}: the landing page is not in front (the bar says "${s.here}", at ${s.address})`);
};
/**
 * The invite's own record on the chain, asked as the account through the dock's host (as the dock asks it), and
 * what that host is told of WHETHER IT MADE `who` and whether it made `other`. Which account an invite made is told
 * to its inviter alone (gofractally/psibase#2532): the record this page is given names no account (`account` is "").
 * Whether it made an account is answered to that account's OWN SESSION with the invite service (and to the inviter);
 * a request through the dock's host carries no session, and is told no of everybody. The dock therefore asks the
 * invite app's plugin, as the account (`made_me`): that it was told yes is what the welcome starting shows.
 */
const inviteRecord = (tab, id, who, other) =>
    tab.evaluate(
        async ([n, who, other]) => {
            const r = await fetch("/proxy/invite/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ giftInvite(id: ${n}) { state account inviter fromHost } mine: made(id: ${n}, account: "${who}") others: made(id: ${n}, account: "${other}") }`, cache: "no-store" });
            if (!r.ok) return { status: r.status };
            const reply = await r.json();
            return reply.data ? { ...(reply.data.giftInvite ?? {}), mine: reply.data.mine, others: reply.data.others } : { errors: reply.errors };
        },
        [parseInt(id, 36), who, other],
    );

/**
 * THE PERSON BRINGS AN APP TO THE FRONT: the network's button (the bar's first), and in what drops down the app's row
 * among the open apps; an app that is not open, by "Home" there and its icon on the home screen.
 */
const pressApp = async (tab, app) => {
    await tab.click("#net");
    await tab.waitForSelector("#panel-net.open", { timeout: T });
    const row = tab.locator(`#panel-net.open [data-open="${app}"]:visible`).first();
    if (await row.isVisible().catch(() => false)) return void (await row.click({ timeout: T }));
    await tab.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await tab.locator(`#track .slot[data-key="${app}"] .launch`).click({ timeout: T });
};
/** The bar's Home: the network's button, then Home. */
const pressHome = async (tab) => {
    await tab.click("#net");
    await tab.waitForSelector("#panel-net.open", { timeout: T });
    await tab.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await tab.waitForSelector("#desktop:not([hidden])", { timeout: T });
};
/** The dock's own page loaded anew, as `who`, with the store's answer for the account read. */
const reloadHome = async (q, who, at = "/") => {
    await q.page.goto(`${HOME}${at}`);
    await carryOn(q, who, async () => new URL(q.page.url()).host === `home.${root}` && (await q.page.evaluate(() => window.__home?.account)) === who, 60000);
    await q.page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
};

/**
 * Opens `app` from the bar and waits for its page in its frame. NOTHING IS ASKED FIRST: an app of the account's dock
 * opens as the account at once (the round per app at the sign-in page is gone, 2026-12-10), so the tab goes nowhere
 * and the dock puts no note over it. Both are held here, for every app this walk opens.
 */
const openFor = async (q, who, app, up) => {
    const tab = q.page;
    const before = q.navigations.filter((n) => n.top).length;
    await pressApp(tab, app);
    const end = Date.now() + T;
    for (;;) {
        const f = frameOf(tab, app);
        if (f && (await f.evaluate(up).catch(() => false))) break;
        if (Date.now() > end) throw new Error(`${app} did not come up in its frame; the dock says: "${(await tab.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
        await tab.waitForTimeout(150);
    }
    check(!(await tab.locator("#note:not([hidden])").isVisible().catch(() => false)), `the dock's note is over ${app}: ${(await tab.locator("#note").innerText().catch(() => "")).replace(/\s+/g, " ")}`);
    // (The dock writes the app's address in the tab's own history: that is no leaving. A round would pass another host.)
    const went = q.navigations.filter((n) => n.top).slice(before).map((n) => n.url).filter((url) => new URL(url).host !== `home.${root}`);
    check(went.length === 0 && new URL(tab.url()).host === `home.${root}`, `opening ${app} took the tab to ${went.join(", ")}`);
    check((await tab.evaluate(() => window.__home.account)) === who && (await tab.evaluate(() => window.__home.active)) === app, `${app} is not in front in ${who}'s dock`);
    return "nothing asked, the tab stayed in the dock";
};
const open = (app, up) => openFor(p, A, app, up);

// THE WELCOME (Home's main.ts, "the welcome"; desk.ts `WELCOME_APPS`): the apps whose welcome pages a new account is
// shown, in this order, each only if it is in the account's dock. THAT IS THE WELCOME AFTER A PERSON'S INVITE: Contacts
// and Favor ask about the person who invited. AFTER A HOST'S SIGN-UP (the node's own sign-up, which every `signUp`
// here goes through: the invite's record says `fromHost`) nobody invited, no favor came of it, and the welcome is
// Profile's page alone (desk.ts `welcomeBorneOut`).
const WELCOME = ["profiles", "contacts", "favor"];
const WELCOME_FROM_A_HOST = ["profiles"];
/** The host as the acceptance page names it: the network's own name as the visitor's address has it, without the port. */
const HOST_NAME = root.replace(/:\d+$/, "");
/**
 * THE ACCEPTANCE PAGE OF A HOST'S SIGN-UP (`p.inviteSaid`, what the invite's page said before the name was given):
 * a welcome gift FROM THE HOST, by the host's name; NO ACCOUNT is named (the account that host signs people up as is
 * nobody to the newcomer) and NOTHING OF A FAVOR is said (none comes of it).
 */
/**
 * THE PICTURE A LINK TO AN INVITE IS SHOWN WITH (the invite service draws it, `card.rs`), read in a tab of its own:
 * `block`: whether the dark square an account's identicon is drawn on is there (left of the lettering; a person's
 * invite has it, a host's has no account to draw); `lettered`: whether there is white lettering where that square
 * would be (a host's: its first line, "A welcome gift", begins at the margin).
 * (Read after the invite was taken: the picture then says "Already used" and has its colour taken out, its lettering
 * a light grey for white; who it is from is drawn as before.)
 */
const pictureOf = async (context, address) => {
    const tab = await context.newPage();
    try {
        await tab.goto(address);
        return await tab.evaluate(async () => {
            const image = document.images[0];
            await image.decode();
            const canvas = document.createElement("canvas");
            [canvas.width, canvas.height] = [image.naturalWidth, image.naturalHeight];
            const pen = canvas.getContext("2d");
            pen.drawImage(image, 0, 0);
            const at = (x, y) => [...pen.getImageData(x, y, 1, 1).data.slice(0, 3)].join();
            const span = Array.from({ length: 168 }, (_, i) => at(84 + i, 226 + 74 - 30));
            return { width: canvas.width, height: canvas.height, block: at(84 + 84, 226 + 4) === "39,39,42", lettered: span.includes("255,255,255") || span.includes("180,184,194") };
        });
    } finally {
        await tab.close();
    }
};
const saidByAHost = async (context, said, who) => {
    check(said, `the invite's page was not read on ${who}'s way in`);
    // (The one "@" on the page stands before the box the visitor types their own name in: it is no account's.)
    check(!/@[a-z0-9]/i.test(said.words) && !said.title.includes("@"), `the acceptance page of ${who}'s host sign-up names an account: "${said.words.slice(0, 200)}" (its title: "${said.title}")`);
    check(!/favor/i.test(said.words) && !/favor/i.test(said.title), `the acceptance page of ${who}'s host sign-up speaks of a favor: "${said.words.slice(0, 300)}"`);
    const gives = new RegExp(`A welcome gift from ${HOST_NAME.replace(/\./g, "\\.")}: [\\d.]+ psi, and [\\d.]+ psi of fuel to get started\\.`);
    check(gives.test(said.words), `the acceptance page of ${who}'s host sign-up does not say what the host gives, by the host's name (${HOST_NAME}): "${said.words.slice(0, 300)}"`);
    // WHAT A LINK TO IT IS SHOWN WITH ELSEWHERE: a title that names no account, and a picture that draws none (no
    // identicon's square) and is lettered from the margin, where the host's gift is said.
    check(said.shared && !said.shared.includes("@"), `a link to ${who}'s host sign-up is titled "${said.shared}"`);
    const picture = await pictureOf(context, said.picture);
    check(picture.width === 1200 && picture.height === 630 && !picture.block && picture.lettered, `the picture of ${who}'s host sign-up (${said.picture}) draws an account, or does not letter the host's gift: ${JSON.stringify(picture)}`);
    return gives.exec(said.words)[0];
};
/** Who invited A, and by which invite, as the address A arrived at names them. */
let inviter = "";
let invite = "";

await step(p, `${A} signs up and ARRIVES IN THE WELCOME: the sign-up ends in Home at /?welcome=<inviter>&invite=<id>&next=home/; Profile's welcome page is in front and no other frame; it greets ${A}, asks for a name and a picture, and says nothing of the invite (nobody it is from, no amount, no favor); ON THE WAY IN THE INVITE'S PAGE said a welcome gift from the host, by the host's name, named no account and spoke of no favor, and the picture a link to it is shown with draws no account; the welcome names nobody (a host's sign-up); the address's inviter is who the invite's record on the chain says paid for ${A}'s account`, async () => {
    const arrived = new URL(await signUp(p, A));
    // (`next`: where the visitor was going when they chose to sign up, carried through the sign-up: this one started
    // at the network's front page, whose "Sign in" is the sign-in FOR HOME: `home/`. Written with every byte but letters, digits and -._~/ percent-encoded.)
    check(arrived.origin === HOME && arrived.pathname === "/" && [...arrived.searchParams.keys()].join() === "welcome,invite,next", `the sign-up ended at ${arrived}`);
    check(arrived.searchParams.get("next") === "home/" && arrived.search.endsWith("&next=home/"), `the sign-up started at the front page, whose "Sign in" is the sign-in for Home, and its arrival carries next=${arrived.searchParams.get("next")} (${arrived.search})`);
    inviter = arrived.searchParams.get("welcome");
    invite = arrived.searchParams.get("invite");
    // (A dock that does not take the invite's record for its account's starts no welcome: said, not waited out.)
    await page.waitForFunction(() => !!window.__home?.welcome?.step && window.__home.frames.length > 0, null, { timeout: 20000 }).catch(() => undefined);
    check(await page.evaluate(() => !!window.__home?.welcome?.step), `arrived at ${arrived.search}, the dock started no welcome: ${JSON.stringify(await seen(page).then((x) => ({ welcome: x.welcome ?? null, active: x.active, desktop: x.desktop })))}`);
    // WHO INVITED, AS THE CHAIN SAYS IT: read here apart from the dock, so that "From @x" below is held to the record
    // and not to the address (which anybody can write).
    const record = await inviteRecord(page, invite, A, inviter);
    check(record?.state === "used" && record.inviter === inviter, `the invite ${invite} on the chain: ${JSON.stringify(record)}; the address named ${inviter}`);
    // A HOST'S SIGN-UP MADE IT (the record's own word), and the invite's page said so on the way in.
    check(record.fromHost === true, `the invite ${invite} of the node's sign-up is not marked a host's: ${JSON.stringify(record)}`);
    const gives = await saidByAHost(context, p.inviteSaid, A);
    // THE NEW ACCOUNT IS NOT THE INVITER, and is not told which account the invite made. And a request through the
    // dock's host, which is nobody's session, is told "no" of whether it made ${A} as of anybody: the yes that
    // started this welcome came by the invite app's plugin, asked as ${A}.
    check(record.account === "", `${A} is not the invite's inviter and was told which account it made: ${JSON.stringify(record)}`);
    check(record.mine === false && record.others === false, `asked through the dock's host whether invite ${invite} made ${A}, and whether it made ${inviter}: ${JSON.stringify(record)}`);
    const s = await seen(page);
    // THE WELCOME NAMES NOBODY: the account that paid is the one the host signs people up as.
    check(s.account === A && s.welcome?.inviter === "" && s.welcome.invite === undefined && s.welcome.at === 0 && s.welcome.step?.app === "profiles", `the dock's welcome: ${JSON.stringify(s.welcome)}`);
    const page1 = `${originOf("profiles")}/welcome.html`;
    check(s.active === "profiles" && s.frames.join() === "profiles" && s.staged.join() === page1, `in the stage: ${JSON.stringify({ active: s.active, frames: s.frames, staged: s.staged })}`);
    check(!s.desktop, "the landing page is shown with the welcome");
    // (The dock's address for the step is the app's alone, and the invite is no longer in it: a reload asks nothing again.)
    check(s.address === "/@profiles/", `the dock's address is ${s.address}`);
    check(s.here.endsWith("Profile") && s.me.startsWith(`Your account: ${A}`), `the bar says "${s.here}" and "${s.me}"`);
    const f = await framed(page, "profiles");
    await f.waitForFunction(() => /,/.test(document.getElementById("title")?.textContent ?? ""), null, { timeout: 20000 }).catch(() => undefined);
    const title = await f.locator("#title").innerText();
    check(title === `Welcome, ${A}`, `the page greets: ${title}`);
    // THE PAGE IS FOR A NAME AND A PICTURE: the invite was accepted before it, and what it gave is not said here.
    await asksOnlyWhoYouAre(f, "after a sign-up through the node");
    check((await f.locator("#skip").innerText()) === "Not now" && (await f.locator("#skip").isVisible()), "the page has no Not now");
    check(await page.evaluate(() => window.__home.oneSupervisor === true), "the dock holds no supervisor");
    // The dock asked for nothing that is not there: no 404 of its own making (it once probed each app for a page).
    const missing = p.log.filter((l) => /\[http 404\].*https:\/\/home\./.test(l));
    check(missing.length === 0, `the dock's page asked for what is not there: ${missing.join(" | ")}`);
    await shot("1-welcome");
    return `the invite's page: "${gives}"; arrived at ${arrived.pathname}${arrived.search}; "${title}", and nothing of the invite (the chain: invite ${invite}, used, paid by ${record.inviter}; which account it made, told to ${A}: "${record.account}"; whether it made ${A}, told to a request with no session: ${record.mine})`;
});

await step(p, `AFTER A HOST'S SIGN-UP THE WELCOME IS PROFILE'S PAGE ALONE (no Contacts step, and NO FAVOR STEP though Favor is in ${A}'s apps); "Not now" on each page of the welcome goes on to the next and takes that page away; after the last the itinerary is OVER: the landing page with ${A}'s apps and no frame, nothing was signed, nothing of it is kept, a reload starts none, and Profile then opens at its own first page`, async () => {
    const mine = (await seen(page)).apps;
    const steps = WELCOME_FROM_A_HOST.filter((app) => mine.includes(app));
    check(steps[0] === "profiles", `the welcome's steps on this network: ${steps.join(", ")}`);
    // (Favor IS one of ${A}'s apps: that it has no step is not for want of the app.)
    check(mine.includes("favor") && mine.includes("contacts"), `${A}'s apps have no Favor or no Contacts: ${mine.join(", ")}`);
    const from = pushes.length;
    const said = [];
    for (const [i, app] of steps.entries()) {
        await page.waitForFunction((a) => window.__home.welcome?.step?.app === a && window.__home.active === a && window.__home.frames.includes(a), app, { timeout: T });
        const f = await framed(page, app);
        await f.locator("#skip").waitFor({ timeout: T });
        // (The steps after the first ask about the inviter: each names them, once it has read the invite's record.)
        if (i > 0) await f.waitForFunction((who) => document.body.innerText.includes(who), `@${inviter}`, { timeout: 20000 }).catch(() => undefined);
        const text = (await f.locator("body").innerText()).replace(/\s+/g, " ");
        if (i > 0) check(text.includes(`@${inviter}`), `${app}'s welcome page does not name the inviter: ${text.slice(0, 160)}`);
        said.push(`${app}: "${text.slice(0, 50)}"`);
        await f.locator("#skip").click();
        // The step that was declined is no longer the dock's step, and ITS PAGE IS GONE (not merely behind the next).
        await page.waitForFunction((a) => window.__home.welcome?.step?.app !== a && !window.__home.frames.includes(a), app, { timeout: T });
        check(!frameOf(page, app), `${app}'s welcome page is still in the stage after "Not now"`);
        const s = await seen(page);
        if (i < steps.length - 1) check(s.welcome?.at === i + 1 && s.welcome.step?.app === steps[i + 1] && s.welcome.inviter === inviter, `after "Not now" on ${app} the dock's welcome is ${JSON.stringify(s.welcome)}`);
        // AFTER THE LAST PAGE NO OTHER COMES: no step of Contacts or of Favor (looked at for longer than a step takes).
        else {
            await page.waitForTimeout(2500);
            check(!s.welcome && !(await seen(page)).welcome && !frameOf(page, "favor") && !frameOf(page, "contacts"), `after "Not now" on ${app}, the last page of a host sign-up's welcome, the dock has: ${JSON.stringify((await seen(page)).welcome)}; frames: ${(await seen(page)).frames.join()}`);
        }
    }
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    let s = await seen(page);
    noWelcome(s, A, 'after the last "Not now"');
    landed(s, A, 'after the last "Not now"');
    check(s.lead === "" && (await page.locator('#launcher[aria-label="Your apps"]').isVisible()), `the landing page is not the home screen of the account's apps alone: it says "${s.lead}"`);
    check(s.tiles.includes("Wallet") && s.tiles.includes("Profile") && s.tiles.length === s.apps.length, `the landing page lists ${s.tiles.join(", ")}; the account's apps: ${s.apps.join(", ")}`);
    check(s.me.startsWith(`Your account: ${A}`), `the bar says "${s.me}"`);
    // "Not now" DECLINES: no transaction was signed for any step.
    await page.waitForTimeout(1500);
    check(pushes.length === from, `${pushes.length - from} transaction(s) were pushed by pressing "Not now"`);
    await shot("1-home");
    // GONE FOR GOOD: the dock's page loaded anew starts none (looked at for longer than a step took to come up).
    await reloadHome(p, A);
    await page.waitForTimeout(2500);
    s = await seen(page);
    noWelcome(s, A, "loaded anew");
    landed(s, A, "loaded anew");
    // Profile, opened by the person: its own first page, not the page of the welcome.
    await page.click('#track .slot[data-key="profiles"] .launch');
    await page.waitForFunction(() => window.__home.active === "profiles" && window.__home.frames.includes("profiles"), null, { timeout: T });
    s = await seen(page);
    check(s.staged.join() === `${originOf("profiles")}/`, `Profile opens at ${s.staged.join(", ")}`);
    noWelcome(s, A, "with Profile open");
    // (The bar's Home: the landing page in front again. An app that was opened stays loaded behind it.)
    await pressHome(page);
    s = await seen(page);
    check(s.active === null && s.desktop && s.here.endsWith("Home") && s.address === "/", `the bar's Home: ${JSON.stringify({ active: s.active, desktop: s.desktop, here: s.here, address: s.address })}`);
    return `${said.join("; ")}; then the landing page: ${s.tiles.join(", ")}`;
});

await step(p, `NO WELCOME WHERE NONE IS DUE: an address that names an inviter who did NOT invite ${A} (with ${A}'s real invite) starts nothing and names nobody, after the dock read the invite's record; and a device that holds no desk of ${A}'s starts none either`, async () => {
    const forged = "prod";
    check(forged !== inviter, `the walk's forged inviter is the real one (${inviter})`);
    // (The dock's own reading of the record is waited for: what is claimed is its verdict, not a look that came too soon.)
    const [asked] = await Promise.all([page.waitForResponse((r) => new URL(r.url()).host === `home.${root}` && new URL(r.url()).pathname === "/proxy/invite/graphql", { timeout: T }), page.goto(`${HOME}/?welcome=${forged}&invite=${invite}`)]);
    check(asked.status() === 200, `the invite's record was answered ${asked.status()} to the dock`);
    await carryOn(p, A, atHome(A), 60000);
    // (Looked at for longer than a welcome's first page took to come up; what is there then is said below.)
    await page.waitForSelector("#desktop:not([hidden])", { timeout: 10000 }).catch(() => undefined);
    await page.waitForTimeout(2500);
    let s = await seen(page);
    noWelcome(s, A, `at /?welcome=${forged}`);
    landed(s, A, `at /?welcome=${forged}`);
    const text = await page.locator("body").innerText();
    check(!text.includes(`@${forged}`) && !/invited you/i.test(text), `the dock's page speaks of an inviter: ${text.replace(/\s+/g, " ").slice(0, 200)}`);
    // THIS DEVICE FORGETS THE DESK (as a device the account never used holds none): an account that comes to the
    // dock's own address, not from an invite, is not taken for a new one.
    await page.evaluate(() => localStorage.removeItem("home.desk.v1"));
    await reloadHome(p, A);
    await page.waitForTimeout(2500);
    s = await seen(page);
    noWelcome(s, A, "with no desk kept on this device");
    landed(s, A, "with no desk kept on this device");
    return `/?welcome=${forged}&invite=${invite}: the landing page, nobody named (the dock asked the record: ${asked.status()}); no desk kept: the landing page`;
}, false);

// "YOUR APPS" OF A NEW PERSON, WHO ADDED NOTHING: the standard apps are there. Favor (a favor is recorded for
// every new person at sign-up), the App Store itself and Invite (bringing someone in), each under its own name, with the wallet. They come from
// the store's own answer: the network's pre-added list (the AppStore package's `initPreAdded`) and each app's
// listing, which its package makes at the boot.
// (The faults: an app the chain uses for a person that the person cannot open, because it is not on the pre-added
// list, or is on it with no listing and no name in the dock's list; a chain whose list was set before the app was
// added to the package's.)
await step(p, `"Your apps" of ${A}, who added nothing, has Favor, the App Store and Invite, each by its name`, async () => {
    await reloadHome(p, A);
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    await page.waitForSelector('#track .slot[data-key="tokens"]', { timeout: T });
    check(await page.locator('#launcher[aria-label="Your apps"]').isVisible(), "the home screen of the account's apps is not shown");
    const mine = Object.fromEntries(await page.evaluate(() => [...document.querySelectorAll("#track .slot")].map((slot) => [slot.dataset.key, slot.querySelector(".name")?.textContent ?? ""])));
    check(mine.favor === "Favor", `"Your apps" has ${JSON.stringify(mine)}: Favor is not there by its name`);
    check(mine.appstore === "App Store", `"Your apps" has ${JSON.stringify(mine)}: the App Store is not there by its name`);
    check(mine.invite === "Invite", `"Your apps" has ${JSON.stringify(mine)}: Invite is not there by its name`);
    await shot("your-apps-new-person");
    return Object.entries(mine).map(([app, name]) => `${app} "${name}"`).join(", ");
}, false);

// THE APPS THIS WALK OPENS, IN THE DOCK. The dock shows and frames only what the App Store says is the account's
// (README, decision 45): the network's pre-added apps and what the account added from the store's list. A chain
// booted by demo-chain.sh pre-adds the Wallet, Files, Profile, Resources, Contacts and Favor, and its store lists
// the apps whose packages carry a listing (the packages list themselves, at a boot and at an install:
// packages/user/AppStore/STORE.md, "A package that lists itself"; nothing is uploaded or listed by hand). The
// test's asking app is in no package (the walk lists it itself), and a new account has not added the Terminal
// or Invite. The walk therefore PUTS WHAT IT OPENS IN THE NETWORK'S PRE-ADDED LIST for as long as it
// runs (the store's own `setPreAdded`, as the store's account), and puts the list back as it was when it ends.
const NEEDED = ["cli", SHOP, "favor", "invite"];
await step(p, `the apps this walk opens are put on the chain's pre-added list (${NEEDED.join(", ")}; the test's asking app is made first), and ${A}'s dock has them the next time it is loaded, with no welcome started by it`, async () => {
    try {
        P(["create", "-i", SHOP]);
    } catch {
        // (It exists: this chain was used before.)
    }
    // (100 of the network's token that wait for it, released by the producer from what genesis holds; its fuel is the transfer below.)
    P(["push", "-"], JSON.stringify([{ sender: "prod", service: "genesis", method: "release", data: { to: SHOP, amount: { value: 1000000 } } }]));
    fuel(SHOP);
    // THE APP'S FOLDER (packages/user/Ipfs/APP.md), made here: a front page of its own, the test plugin, and what
    // the store says of it. Stored in the account's files, deployed as its site, and listed, each as the account.
    const folder = path.join(process.env.CHAIN_DIR, `${SHOP}-app`);
    const put = (file, content) => {
        fs.mkdirSync(path.dirname(path.join(folder, file)), { recursive: true });
        fs.writeFileSync(path.join(folder, file), content);
    };
    put("psibase.json", "{}\n");
    put("profile.json", JSON.stringify({ name: SHOP_NAME, summary: "The asking app of Home's own walk.", category: "tools" }));
    put("appstore/listing.md", "The asking app of Home's own walk. It asks other apps for things so that the walk can see what Home shows.\n");
    put("appstore/img/icon.svg", '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#17594f"/><path d="M20 26h24l-3 20H23z" fill="none" stroke="#fff" stroke-width="4" stroke-linejoin="round"/></svg>\n');
    put("site/index.html", "<!doctype html><title>The test's asking app</title><p>The test's asking app.</p>");
    // (The plugin stands at the folder's own top, `client/`: a file under `site/client/` never answers, APP.md.)
    put("client/client-plugin.wasm", fs.readFileSync(shopPlugin));
    P(["files", "upload", "-S", SHOP, folder]);
    P(["files", "deploy", "-S", SHOP, folder]);
    P(["files", "list", "-S", SHOP, folder]);
    // (So that the shop's own action is applied: a service that takes any action.)
    P(["deploy", SHOP, verify[0], verify[1]]);
    const before = await page.evaluate(async () => {
        const r = await fetch("/proxy/appstore/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ preAdded }", cache: "no-store" });
        return r.ok ? (await r.json()).data?.preAdded : undefined;
    });
    check(Array.isArray(before) && before.includes("tokens"), `the store's pre-added list could not be read: ${JSON.stringify(before)}`);
    const had = (await seen(page)).apps;
    check(!had.includes(SHOP), `${SHOP} is in ${A}'s dock before the walk put it there: an earlier run did not put the list back`);
    const wanted = [...before, ...NEEDED.filter((app) => !before.includes(app))];
    // (The store's account pays for its own action.)
    fuel("appstore");
    setPreAdded(wanted);
    // (Put back however the walk ends: a failed step ends the process.)
    process.on("exit", () => {
        try {
            setPreAdded(before);
        } catch (e) {
            console.log(`THE CHAIN'S PRE-ADDED LIST WAS NOT PUT BACK (${String(e.message).split("\n")[0]}); it was: ${JSON.stringify(before)}`);
        }
    });
    await reloadHome(p, A);
    await page.waitForFunction((need) => need.every((app) => window.__home.store.apps.includes(app)), NEEDED, { timeout: T });
    const s = await seen(page);
    check(s.tiles.length === s.apps.length && NEEDED.every((app) => s.apps.includes(app)), `the landing page lists ${s.tiles.join(", ")}; the dock's apps: ${s.apps.join(", ")}`);
    // (Favor is one of the welcome's apps, and is in the dock only now: an itinerary that is over does not start again for it.)
    noWelcome(s, A, "with the walk's apps added");
    landed(s, A, "with the walk's apps added");
    return `before: ${had.join(", ")}; now: ${s.tiles.join(", ")}`;
});

await step(p, `an address that names an account that is NOT one of the dock's apps (home/@${A}/, the person's own account's site): a plain line saying where the link leads and one press, "Open it", to a tab of its own; no frame, nothing told, nothing kept`, async () => {
    await page.goto(`${HOME}/@${A}/some/page?x=1`);
    await carryOn(p, A, atHome(A), 60000);
    await page.waitForSelector("#stray", { timeout: T });
    const words = (await page.locator("#lead").innerText()).replace(/\s+/g, " ");
    check(words.includes(`You were sent a link to ${new URL(originOf(A)).hostname}.`), `the dock says: ${words}`);
    const link = page.locator("#stray-open");
    check((await link.innerText()).trim() === "Open it", `the press says: ${await link.innerText()}`);
    check((await link.getAttribute("href")) === `${originOf(A)}/some/page?x=1` && (await link.getAttribute("target")) === "_blank", `the link: ${await link.getAttribute("href")}`);
    check((await page.locator("#lead a, #lead button").count()) === 1, `the line has more than its one press: ${await page.locator("#lead").evaluate((n) => n.innerHTML)}`);
    // Looked at for longer than a frame would take to come: none was made, for any host.
    await page.waitForTimeout(1500);
    check((await page.locator("#stage iframe").count()) === 0, "a frame was made for an account that is not in the list");
    const state = await dockState(page);
    check(state.active === undefined && !state.open.includes(A) && !(A in state.routes) && state.frames.length === 0, `the dock kept it: ${JSON.stringify(state)}`);
    check(!(await page.locator(`#track .slot[data-key="${A}"], #panel-net [data-open="${A}"]`).count()), "the account is listed among the dock's apps");
    // Nothing of it is in what the dock keeps for the next visit: not in the desk, and not as the place the
    // installed app starts at the next time (pwa.ts `home.pwa.last`, written as the tab leaves the address).
    await reloadHome(p, A);
    await page.waitForSelector('#track .slot[data-key="tokens"]', { timeout: T });
    const kept = await page.evaluate(() => JSON.stringify(Object.entries(localStorage)));
    check(!kept.includes(`"${A}/some`) && !kept.includes("/some/page"), `the address was kept in the dock's storage: ${JSON.parse(kept).filter(([, v]) => v.includes("/some")).map(([k, v]) => `${k} = ${v.slice(Math.max(0, v.indexOf("/some") - 200), v.indexOf("/some") + 60)}`).join(" | ")}`);
    return `the dock: "${words}"; no frame`;
}, false);

/** The dock at an app's route, and that app's page (the harness) started in its frame. */
const harnessIn = async (app, who = A) => {
    await page.goto(`${HOME}/@${app}${HARNESS}`);
    await carryOn(p, who, atHome(who), 60000);
    const end = Date.now() + T;
    while (!(await frameOf(page, app)?.evaluate(() => window.ready === true).catch(() => false))) {
        if (Date.now() > end) throw new Error(`${app}'s page did not start in its frame`);
        await page.waitForTimeout(150);
    }
    return frameOf(page, app);
};
const PARTITIONED = process.env.FRAMES_PARTITIONED === "1";

await step(p, "the wallet's own page, opened from the dock: it runs in a frame beside the list (where frames' storage is kept apart its page does not come up yet: reported)", async () => {
    // The wallet's page still uses the older supervisor for part of what it shows, in a frame of its own. Where the
    // browser shares a frame's storage that works in the dock; where it keeps it apart, that frame has no session
    // and the page stays empty. Its builder is moving it; here it is said, not failed.
    let asked = "";
    let up = true;
    try {
        asked = await open("tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    } catch (e) {
        if (!PARTITIONED) throw e;
        up = false;
    }
    const f = frameOf(page, "tokens");
    const own = f ? page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url() || "about:blank").host.split(".")[0]) : [];
    await shot("2-wallet");
    return up ? `${asked}; frames of the wallet's own: ${own.join(", ") || "none"}` : `NOT UP in this mode (the wallet's page uses the older supervisor in a frame of its own: ${own.join(", ") || "none"}); the steps below reach the wallet's plugin through the dock`;
});

await step(p, "the wallet's PLUGIN through the dock's one supervisor: 100 psi that wait for the account (released to it by the producer, here) are accepted, a signed transaction, and the balance is 100 psi more than the invite's gift left it", async () => {
    // (A new account's tokens are its invite's gift, in its balance already: nothing waits for it. So that the
    // wallet's plugin has something to sign for, the producer releases 100 psi of what genesis holds to the account,
    // which wait for it until it accepts them: as the walk does for the asking app's account.)
    P(["push", "-"], JSON.stringify([{ sender: "prod", service: "genesis", method: "release", data: { to: A, amount: { value: 1000000 } } }]));
    const f = await harnessIn("tokens");
    const state = await f.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
    check(state.status === "live" && state.user === A, `the wallet's plugin is ${JSON.stringify(state)}`);
    check((await page.frames().filter((x) => x.parentFrame() === f)).length === 0, "the page made a frame of its own");
    const page1 = { page: { first: 20, after: null, last: null, before: null } };
    const balanceNow = async () => (await f.evaluate((a) => window.plugin.call("balances", a), page1)).edges.map((e) => e.node).find((n) => n.token?.id === 1)?.amount;
    const had = await balanceNow();
    check(/^\d+\.\d{4}$/.test(had ?? ""), `the balance before: ${had}`);
    const want = (Number(had) + 100).toFixed(4);
    const end = Date.now() + T;
    let mine;
    for (;;) {
        mine = (await f.evaluate((a) => window.plugin.call("waiting", a), page1)).edges.map((e) => e.node).find((n) => n.incoming && n.creditor === "genesis");
        if (mine || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(mine, "the 100 psi the producer released do not wait for the account");
    const from = pushes.length;
    await f.evaluate((a) => window.plugin.call("accept", a), { token: mine.token_id, creditor: "genesis", tag: mine.tag, memo: "" });
    let balance;
    for (;;) {
        balance = await balanceNow();
        if (balance === want || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(balance === want, `the balance is ${balance}; it was ${had}, and 100 psi were accepted`);
    check(pushes.length > from, "accepting pushed no transaction from this browser");
    return `${had} psi before (the invite's gift), ${balance} after: accepted by the wallet's own plugin through the dock`;
});

await step(p, `a second app (${SHOP}, the test's asking app, put on the chain above) is opened in the dock beside the wallet: two apps, one supervisor`, async () => {
    const f = await harnessIn(SHOP);
    const state = await f.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
    check(state.status === "live" && state.user === A, `the asking app's plugin is ${JSON.stringify(state)}`);
    check(await f.evaluate(() => window.lib.dock.framed === true), "the page does not know it is in the dock");
    const inner = page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url() || "about:blank").host);
    check(inner.length === 0, `the asking app's page made frames of its own: ${inner.join(", ")}`);
    // Both apps loaded, side by side: the wallet is brought to the front and the asking app again. (The dock's page
    // was loaded anew at the asking app's address just now, and an app's page is loaded when it is first shown.)
    await pressApp(page, "tokens");
    await page.waitForFunction(() => window.__home.active === "tokens" && window.__home.frames.includes("tokens"), null, { timeout: T });
    // (The dock has made the frame; its document is waited for, not assumed.)
    for (const end = Date.now() + T; !frameOf(page, "tokens") && Date.now() < end; ) await page.waitForTimeout(100);
    check(frameOf(page, "tokens"), "the wallet's frame is not there");
    await pressApp(page, SHOP);
    await page.waitForFunction((shop) => window.__home.active === shop, SHOP, { timeout: T });
    check((await f.evaluate(() => window.ready)) === true, "the asking app's page was loaded again by switching");
    // EXACTLY WHAT IS THERE of the supervisor's host, and whose each frame is. The dock's own page holds ONE frame
    // of it, `/host.html`: every app's page here reaches its plugin through that one, and so does the dock's own
    // account module (who has been signed in here), which finds that frame and makes none of its own. Any other
    // frame of the supervisor's host on this tab belongs to an app's page that still makes one for itself, and is
    // named: today the wallet's, for the parts of its page that use the older supervisor.
    const ofSupervisor = page
        .frames()
        .filter((x) => new URL(x.url() || "about:blank").host === `supervisor.${root}`)
        .map((x) => ({ path: new URL(x.url()).pathname, under: x.parentFrame() === page.mainFrame() ? "the dock" : new URL(x.parentFrame()?.url() || "about:blank").host.split(".")[0] }));
    const docks = ofSupervisor.filter((x) => x.under === "the dock");
    check(docks.length === 1 && docks[0].path === "/host.html", `the dock's own page holds these frames of the supervisor's host: ${JSON.stringify(docks)}`);
    const made = await page.evaluate(() => [...document.querySelectorAll("iframe")].filter((x) => new URL(x.src, location.href).host.startsWith("supervisor.")).map((x) => ({ id: x.id, dock: x.dataset.dock, ready: x.dataset.ready })));
    check(made.length === 1 && made[0].id === "iframe-client-host" && made[0].dock === "1" && made[0].ready === "1", `the dock's document has ${JSON.stringify(made)}`);
    const others = ofSupervisor.filter((x) => x.under !== "the dock");
    check(others.every((x) => x.under === "tokens"), `a frame of the supervisor's host under a page that is not the wallet's: ${JSON.stringify(others)}`);
    // (Step 2 found the wallet's own frame; with the wallet loaded here it is found again, and named.)
    check(!ofSupervisor.some((x) => x.under === SHOP), "the asking app's page made a supervisor frame of its own");
    const state2 = await dockState(page);
    check(state2.open.includes("tokens") && state2.open.includes(SHOP) && state2.active === SHOP, `the dock has ${JSON.stringify(state2)}`);
    return `open: ${state2.open.join(", ")}; frames of the supervisor's host on this tab: the dock's one /host.html${others.length ? `, and ${others.map((x) => `${x.path} under the ${x.under === "tokens" ? "wallet" : x.under}'s page`).join(", ")} (the wallet's own, reported)` : " and no other"}`;
});

const buy = (memo) => ({ token: 1, amount: "0.2500", to: "prod", memo, method: "anything", data: "", standing: false, back: "" });
/** Starts the shop's purchase in its frame and leaves it waiting; `window.bought` holds what became of it. */
const startBuying = (memo) =>
    frameOf(page, SHOP).evaluate((args) => {
        window.bought = undefined;
        window.plugin.call("shop_buy", args).then(
            (value) => (window.bought = { ok: true, value }),
            (error) => (window.bought = { ok: false, error: String(error?.message ?? error) }),
        );
    }, buy(memo));
const bought = async (ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const b = await frameOf(page, SHOP).evaluate(() => window.bought);
        if (b) return b;
        if (Date.now() > end) throw new Error("the shop's call was not answered");
        await page.waitForTimeout(150);
    }
};
/** Longer than the dock's two seconds (arrive.ts ASK_AGAIN_MS), so that the next request is not "at once". */
const QUIET = 2400;
const approval = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}` && new URL(f.url()).pathname === "/approve.html");

await step(p, "the shop asks the wallet for a payment nothing covers: THE WALLET'S OWN approval page comes up on top of the shop, inside the dock, named as the wallet's; the tab went nowhere and the shop's call waits", async () => {
    const before = tops().length;
    const from = pushes.length;
    await startBuying("dock one");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    const said = (await page.locator("#ask > header").innerText()).replace(/\s+/g, " ");
    // THE WINDOW'S TITLE BAR IS THE DOCK'S, AND SAYS A GRANT: who wants to act through whom, both by their accounts
    // first (the asking app is named as the dock names the account it stands at: its account and its listing's name).
    // The words are the dock's own from the two accounts it knows; the framed page has no say in them.
    check(said.includes(`${SHOP_SAID} wants to act through @tokens ("Wallet")`) && said.includes("@tokens's own page"), `the window's title bar says: ${said}`);
    // A WINDOW, NOT THE WHOLE SCREEN (on a desktop): narrower than the stage, hanging from the dock's bar (dock.css
    // `#ask`: it comes down from the bar and rests against it), with the app visible beside and below it.
    const measured = () =>
        page.evaluate(() => {
            const r = (e) => e.getBoundingClientRect();
            const head = r(document.querySelector("#ask > header"));
            const body = r(document.getElementById("ask-body"));
            const stage = r(document.getElementById("stage"));
            return { width: head.width, bodyWidth: body.width, top: head.top - stage.top, bottom: stage.bottom - body.bottom, stage: stage.width, joined: Math.abs(head.bottom - body.top) < 2 };
        });
    // (The window comes down from the bar: it is measured where it comes to rest, two looks alike.)
    let box = await measured();
    for (const end = Date.now() + 10000; Date.now() < end; ) {
        await page.waitForTimeout(150);
        const next = await measured();
        const still = JSON.stringify(next) === JSON.stringify(box);
        box = next;
        if (still) break;
    }
    check(box.width <= 520 && box.width === box.bodyWidth && box.joined && box.stage - box.width > 200 && Math.abs(box.top) < 2 && box.bottom > 20, `the window in the stage: ${JSON.stringify(box)}`);
    // THE APP UNDERNEATH TAKES NO PRESS AND NO KEY. A press on the dimmed part does nothing: the window stays, the
    // asking page hears no click, and its call still waits. Tab never reaches the asking app's frame.
    await frameOf(page, SHOP).evaluate(() => {
        window.clicks = 0;
        document.addEventListener("click", () => window.clicks++, true);
    });
    await page.mouse.click(40, 300);
    await page.mouse.click(1240, 860);
    await page.waitForTimeout(300);
    check(await page.locator("#ask").isVisible(), "a press on the dimmed part closed the window");
    check((await frameOf(page, SHOP).evaluate(() => window.clicks)) === 0, "a press on the dimmed part reached the app underneath");
    check(await page.evaluate((shop) => document.querySelector(`#stage iframe[data-app="${shop}"]`).inert === true, SHOP), "the asking app's frame is not inert under the window");
    const walked = [];
    for (let i = 0; i < 10; i++) {
        await page.keyboard.press("Tab");
        walked.push(await page.evaluate(() => { const a = document.activeElement; return a?.tagName === "IFRAME" ? `iframe:${a.dataset.app ?? a.id ?? ""}:${a.closest("#ask") ? "window" : "under"}` : (a?.id || a?.tagName || ""); }));
    }
    check(!walked.some((w) => w.endsWith(":under")), `Tab reached a frame under the window: ${walked.join(" > ")}`);
    // (That the page on top takes no press and no key at first is a step of its own, below: "AS THE WINDOW COMES UP".
    // Here it would be looked at after a second of other looks, which is most of that moment.)
    const f = approval();
    check(f, "the page on top is not the wallet's approval page");
    const url = new URL(f.url());
    check(/^[0-9a-f]{32}$/.test(url.searchParams.get("request") ?? "") && url.searchParams.get("user") === A && [...url.searchParams.keys()].length === 2, `its address is ${f.url()}`);
    await f.getByTestId("approve-yes").waitFor({ timeout: T });
    const text = (await f.locator("main").innerText()).replace(/\s+/g, " ");
    check(text.includes("0.2500") && text.includes(`@${SHOP}`), `the wallet's page shows: ${text.slice(0, 200)}`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    check((await frameOf(page, SHOP).evaluate(() => window.bought)) === undefined, "the shop's call was answered before the person decided");
    check(pushes.length === from, `${pushes.length - from} transaction(s) were pushed before the person decided`);
    await shot("3-asked");
    return `the dock: "${said}"; the wallet's page: "${text.slice(0, 120)}"`;
});

await step(p, "the person approves ON THE WALLET'S PAGE: it comes down, the shop's same call is answered, ONE transaction of both apps' actions was signed with no further question, and nobody navigated", async () => {
    const before = tops().length;
    const from = pushes.length;
    // (The wallet's page holds Approve for a moment after it comes into view or is given the focus.)
    await page.waitForTimeout(1500);
    await pageOn(page, T);
    await approval().getByTestId("approve-yes").click();
    const result = await bought();
    // THE WINDOW GOES when the owning app says it is done (the supervisor's dock-dismiss), with its page.
    await page.waitForSelector("#ask", { state: "hidden", timeout: 10000 }).catch(() => undefined);
    check(!(await page.locator("#ask").isVisible()), `the window is still up after the wallet's page was answered (the shop's call: ${JSON.stringify(result).slice(0, 80)})`);
    check(!approval(), "the wallet's approval page is still there");
    check(pushes.length === from + 1, `pushed ${pushes.length - from} transaction(s); the call: ${JSON.stringify(result)}`);
    check(result.ok && String(result.value).startsWith("paid"), `the shop's call: ${JSON.stringify(result)}`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    check((await dockState(page)).active === SHOP && (await frameOf(page, SHOP).evaluate(() => window.ready)) === true, "the shop's page is not where it was");
    await shot("4-approved");
    return `the shop was answered ${JSON.stringify(result).slice(0, 120)}`;
});

await step(p, "asked again and closed with \"Not now\": the page comes down, the shop's call is answered with the wallet's own refusal, nothing is pushed, nobody navigated", async () => {
    const before = tops().length;
    const from = pushes.length;
    // (More than the dock's two seconds after the last window went: an app that asks again at once is offered a block,
    // and that is the step after these.)
    await page.waitForTimeout(QUIET);
    await startBuying("dock two");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    // (The place for it is shown before its frame has an address: waited for, not assumed.)
    for (const end = Date.now() + T; !approval(); ) {
        if (Date.now() > end) throw new Error("the wallet's approval page did not come up");
        await page.waitForTimeout(100);
    }
    await approval().getByTestId("approve-yes").waitFor({ timeout: T });
    check((await page.locator("#ask-x").getAttribute("aria-label")) === "Close: nothing is decided", "the window's close control does not say what it does");
    await page.click('#ask [data-do="ask-close"]');
    const result = await bought();
    check(!result.ok && /needs-user: tokens [0-9a-f]{32}/.test(result.error), `the shop's call: ${JSON.stringify(result)}`);
    check(!(await page.locator("#ask").isVisible()) && !approval(), "the approval page is still there");
    check(pushes.length === from && tops().length === before, `pushed ${pushes.length - from}; navigations ${tops().length - before}`);
    return result.error.slice(0, 100);
});

await step(p, "asked again and closed with ESCAPE from the window's title bar: the same as its close control; and the keys go back to where they were", async () => {
    const from = pushes.length;
    await page.waitForTimeout(QUIET);
    await startBuying("dock escape");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    for (const end = Date.now() + T; !approval(); ) {
        if (Date.now() > end) throw new Error("the wallet's approval page did not come up");
        await page.waitForTimeout(100);
    }
    await approval().getByTestId("approve-yes").waitFor({ timeout: T });
    // (Escape is heard by the dock where the dock's own page has the keys: its title bar. A key pressed inside the
    // owning app's page is that page's, and the dock does not hear it.)
    await page.focus("#ask-x");
    await page.keyboard.press("Escape");
    const result = await bought();
    check(!result.ok && /needs-user: tokens [0-9a-f]{32}/.test(result.error), `the shop's call: ${JSON.stringify(result)}`);
    check(!(await page.locator("#ask").isVisible()) && !approval() && pushes.length === from, "after Escape the window, or its page, is still there, or something was pushed");
    check(await page.evaluate((shop) => document.querySelector(`#stage iframe[data-app="${shop}"]`).inert === false, SHOP), "the asking app's frame is still inert after the window is gone");
    return result.error.slice(0, 80);
});

await step(p, "declined on the wallet's page: it comes down and the shop hears \"declined\"", async () => {
    const from = pushes.length;
    await page.waitForTimeout(QUIET);
    await startBuying("dock three");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    await page.waitForTimeout(1500);
    await pageOn(page, T);
    await approval().getByTestId("approve-no").click();
    const result = await bought();
    check(result.ok && result.value === "declined" && pushes.length === from, `the shop's call: ${JSON.stringify(result)}; pushed ${pushes.length - from}`);
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
});

// THE WALLET'S REAL PAGE, HELD (issue 3037; src/hold.ts `holdFrame`, wired in main.ts `ask`). The wallet's approval
// page is another host's (another origin), in a frame over https: the dock cannot turn its answers off. It holds
// the frame (inert, drawn pale) and keeps the keyboard out of it, and that is looked at here, where the frame is a
// real one.
/** The frame of the wallet's page in the window, as the dock's page has it. */
const WALLET_FRAME = "#ask-body iframe";
const keyboardIn = () => keyboardAt(page, approval(), WALLET_FRAME);

// (NOT FATAL: a red here is said, and the walk goes on. Whatever it finds, it ends by declining its own request on
// the wallet's page, so that nothing of it waits in the wallet.)
await step(
    p,
    "asked again, and looked at AS THE WINDOW COMES UP with the wallet's own page loaded in it: the frame says it is held, and is drawn so; Enter and Space in that moment are not taken; Tab does not walk to the wallet's page, and no key reaches it; and when the moment is over the wallet's page can be pressed",
    async () => {
        const bad = [];
        let said = "";
        await page.waitForTimeout(QUIET);
        await startBuying("dock held");
        await page.waitForSelector("#ask:not([hidden])", { timeout: T });
        for (const end = Date.now() + T; !approval(); ) {
            if (Date.now() > end) throw new Error("the wallet's approval page did not come up");
            await page.waitForTimeout(50);
        }
        try {
            const seen = await keysAsItComesUp(page, approval(), WALLET_FRAME);
            // (THE OPEN INSTANT on this frame, measured after the looks above and said below; nothing is held of it.)
            const instants = approval() ? await openInstants(page, approval(), WALLET_FRAME, "decline").catch((e) => ({ error: String(e.message).split("\n")[0] })) : { error: "the page is gone" };
            if (!frameHeld(seen.first)) bad.push(`when the wallet's page had loaded its frame did not say it was held, or was not drawn so: ${JSON.stringify(seen.first)}`);
            if (!(seen.still && seen.still.inert && seen.still.marked)) bad.push(`the frame was no longer held when the walk's keys had been pressed (${JSON.stringify(seen.still)}): they showed nothing`);
            if (seen.stood !== "the window's title bar") bad.push(`as the wallet's page had loaded the keyboard stood on ${seen.stood}, not on the window's title bar: Enter and Space were not pressed there`);
            if (seen.walked.some((w) => w.startsWith("page:"))) bad.push(`Tab walked to the wallet's page while it was held: ${seen.stood} > ${seen.walked.join(" > ")}`);
            if (!seen.keys || seen.keys.length) bad.push(`the wallet's page was given keys in that moment: ${JSON.stringify(seen.keys)}`);
            said = `the frame as its page had loaded: ${JSON.stringify(seen.first)}; the keyboard stood on ${seen.stood}, Enter and Space pressed there; Tab from there: ${seen.walked.join(" > ")}; keys the wallet's page was given: ${JSON.stringify(seen.keys)}; ${seen.own ? `THE WALLET'S PAGE PUT THE KEYBOARD ON ITS OWN "${seen.own}" as it loaded` : "the wallet's page put the keyboard on nothing of its own as it loaded"}; the open instant (the page's own focus() on its "Decline" while held, the dock's clock): ${JSON.stringify(instants)}`;
        } finally {
            // WHEN THE MOMENT IS OVER THE WALLET'S PAGE CAN BE PRESSED: "Decline", whatever was found. The wait before
            // the press holds nothing (a hold that is never over is said by the press), and nothing is held here of
            // what the press does: the shop's answer and the window coming down are the step before this one, and
            // are only waited for, so that the next step starts where this one ended.
            await pageOn(page, T).catch(() => undefined);
            const unpressed = await (approval()
                ?.getByTestId("approve-no")
                .click({ timeout: 10000 })
                .then(() => "", (e) => String(e.message).split("\n")[0]) ?? "the page is gone");
            if (unpressed) bad.push(`the wallet's page could not be pressed after the moment: ${unpressed}`);
            await bought().catch(() => undefined);
            await page.waitForSelector("#ask", { state: "hidden", timeout: T }).catch(() => undefined);
        }
        check(!bad.length, bad.join("; "));
        return said;
    },
    false,
);

/** What is on top at a point of the dock's tab, and what the dock says of the slots. */
const topAt = (x, y) =>
    page.evaluate(([x, y]) => {
        const at = document.elementFromPoint(x, y);
        return { tag: at?.tagName ?? "", id: at?.id ?? "", inCover: !!at?.closest("#cover, #note"), left: window.__home.left, silent: window.__home.silent, cover: !document.getElementById("cover").hidden, note: document.getElementById("note").hidden ? "" : document.getElementById("note").innerText.replace(/\s+/g, " ").trim() };
    }, [x, y]);
/** The frame in an app's slot, WHATEVER DOCUMENT IT HOLDS (`frameOf` finds a frame by its host). */
const slotFrame = async (app) => (await page.locator(`#stage > iframe[data-app="${app}"]`).elementHandle({ timeout: T })).contentFrame();
/** The slot as the dock's rule has it: { cover: "" | "wait" | "left" | "silent", loads, worded (its word lives), keyed, greeted, path }. */
const wordsOf = async (f) => [...new Set((await saidTo(f, "word")).map((m) => m.word))];
/** The document in a frame says hello by hand: with a word, and its path (its own unless another is given; null: none). */
const sayHello = (f, word, path) => f.evaluate(([word, path]) => window.parent.postMessage({ dock: 1, type: "hello", ...(word === undefined || word === null ? {} : { word }), ...(path === null ? {} : { path: path ?? `${window.location.pathname}${window.location.search}${window.location.hash}` }) }, "*"), [word ?? null, path]);
const slotOf = (app) => page.evaluate((a) => window.__home.slots[a] ?? null, app);
const shownSlot = (app, ms = T) => page.waitForFunction((a) => window.__home.slots[a]?.cover === "", app, { timeout: ms });
/** What the dock posted to the document now in a frame (lib.mjs `dockEars`), of one kind. */
const saidTo = async (f, type) => (await f.evaluate(() => window.__dockSaid ?? [])).filter((m) => m.type === type);
/** The document in a frame asks the dock to go on, as a page's library is to: `{ dock: 1, type: "go", path }`. */
const askGo = (f, message) => f.evaluate((m) => window.parent.postMessage({ dock: 1, type: "go", ...m }, "*"), message);
/**
 * ONE GO THAT MUST BE REFUSED, asked from `f`, the document in `app`'s slot: the dock's refusal of it, with `why`
 * and the path exactly as asked. If the dock TOOK it (the frame that asked is gone and another page is loaded in the
 * slot), or said nothing, the walk says which, by `what` the go was.
 */
const mustRefuse = async (f, app, message, why, what) => {
    const asker = await f.frameElement();
    const had = (await saidTo(f, "refused")).length;
    await askGo(f, message);
    for (const end = Date.now() + 5000; Date.now() < end; await page.waitForTimeout(100)) {
        if (!(await asker.evaluate((e) => e.isConnected).catch(() => false))) {
            const now = await page.evaluate((a) => ({ place: window.__home.routes[a], src: document.querySelector(`#stage > iframe[data-app="${a}"]`)?.src ?? "no frame" }), app);
            throw new Error(`${what} WAS NOT REFUSED: the dock took ${JSON.stringify(message)}, removed the frame that asked and loaded ${now.src} in ${app}'s slot (its place: ${now.place}); expected the refusal "${why}"`);
        }
        const refused = await saidTo(f, "refused").catch(() => undefined);
        if (refused && refused.length > had) {
            const r = refused.at(-1);
            check(refused.length === had + 1 && r.why === why && r.path === message.path, `${what}: asked ${JSON.stringify(message)}, the dock answered ${JSON.stringify(refused.slice(had))}; expected one refusal with the reason "${why}" and the path as asked`);
            return r;
        }
    }
    throw new Error(`${what}: the dock neither refused ${JSON.stringify(message)} nor loaded it within 5 s (expected the refusal "${why}" said to the page); the frame is at ${f.url()}`);
};
const harnessUp = async (f, what) => {
    for (const end = Date.now() + T; !(await f.evaluate(() => window.ready === true).catch(() => false)); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error(`${SHOP}'s page did not start ${what}: the frame is at ${f.url()}, the slot ${JSON.stringify(await slotOf(SHOP))}`);
};
/** Everything of the dock's own that a person could see change: its notes, bars and windows. */
const dockFace = () => page.evaluate(() => ({ note: !document.getElementById("note").hidden, cover: !document.getElementById("cover").hidden, bar: !document.getElementById("bar").hidden, ask: !document.getElementById("ask").hidden, panel: !!document.querySelector(".panel.open"), top: document.getElementById("top")?.innerText.replace(/\s+/g, " ").trim() ?? "" }));

await step(p, `EVERY PAGE CHANGE GOES THROUGH THE DOCK: ${SHOP}'s page got ONE word at its load and is shown for bringing it back; it asks to go on ("go") and THE DOCK loads the page, which gets a NEW word and is shown, the place and the tab's address with it; a go that is not a path of the app ("//host", a scheme, a backslash), one that names another app and one while the wallet's question is over the app are each REFUSED to the page with the reason, load nothing and show nothing in the dock; of two asked in one breath one page is loaded`, async () => {
    let f = await slotFrame(SHOP);
    // (ONE word for the load, however often it was handed over: answered to the page's asking, and posted at the load.)
    const first = (await wordsOf(f)).map((word) => ({ word }));
    check(first.length === 1 && /^[0-9a-f]{32,}$/.test(first[0].word), `the words ${SHOP}'s page was given for its load: ${JSON.stringify(await saidTo(f, "word"))}`);
    check((await slotOf(SHOP)).cover === "" && (await slotOf(SHOP)).loads === 1 && (await slotOf(SHOP)).path === HARNESS, `${SHOP}'s slot is ${JSON.stringify(await slotOf(SHOP))}`);

    // GO: the dock loads it.
    const two = "/page/2?from=1#top";
    const asker = await page.locator(`#stage > iframe[data-app="${SHOP}"]`).elementHandle();
    await askGo(f, { path: two });
    await page.waitForFunction(([a, to]) => window.__home.routes[a] === to && window.__home.slots[a]?.cover === "", [SHOP, two], { timeout: T }).catch(() => undefined);
    // (THE DOCK MADE A NEW FRAME for it: the frame that asked is gone, with its document.)
    check(!(await asker.evaluate((e) => e.isConnected)), `the frame that asked to go on is still in the dock's page, at ${f.url()}`);
    f = await slotFrame(SHOP);
    const after = { url: f.url(), slot: await slotOf(SHOP), route: (await dockState(page)).routes[SHOP], tab: `${new URL(page.url()).pathname}${new URL(page.url()).search}${new URL(page.url()).hash}`, frames: await page.locator(`#stage > iframe[data-app="${SHOP}"]`).count() };
    check(after.url === `${originOf(SHOP)}${two}` && after.slot.cover === "" && after.route === two && after.tab === `/@${SHOP}${two}` && after.frames === 1, `after the go: ${JSON.stringify(after)}`);
    await harnessUp(f, "after the go");
    await f.waitForLoadState("load");
    await page.waitForTimeout(200);
    const second = (await wordsOf(f)).map((word) => ({ word }));
    check(second.length === 1 && /^[0-9a-f]{32,}$/.test(second[0].word) && second[0].word !== first[0].word && (await saidTo(f, "word")).length >= 1, `the new page's words: ${JSON.stringify(await saidTo(f, "word"))}; the first page's: ${first[0].word}`);
    check((await saidTo(f, "refused")).length === 0, `the dock refused something: ${JSON.stringify(await saidTo(f, "refused"))}`);

    // REFUSED, each with its reason, said to the page; nothing loads, and the dock shows nothing.
    const face = await dockFace();
    const from = p.navigations.length;
    const NOT_A_PATH = "bad-path";
    const asks = [
        [{ path: "//evil.example/x" }, NOT_A_PATH, "a go to another host's address (//host/…)"],
        [{ path: "https://evil.example/" }, NOT_A_PATH, "a go to a whole address of another site"],
        [{ path: "javascript:alert(1)" }, NOT_A_PATH, "a go to a javascript: address"],
        [{ path: "/\\evil.example" }, NOT_A_PATH, "a go to a path with a backslash (another host's, as a browser reads it)"],
        [{ path: "page-three" }, NOT_A_PATH, "a go to a path that does not start at the app's root"],
        [{}, NOT_A_PATH, "a go with no path"],
        [{ path: "/page/3", app: "tokens" }, "not-your-slot", "a go to ANOTHER APP's path (it names tokens)"],
    ];
    for (const [message, why, what] of asks) await mustRefuse(f, SHOP, message, why, what);
    const refused = await saidTo(f, "refused");
    check(refused.length === asks.length, `${asks.length} were asked and ${refused.length} refused: ${JSON.stringify(refused)}`);
    await page.waitForTimeout(400);
    const moved = p.navigations.slice(from).map((n) => n.url);
    check(moved.length === 0 && f.url() === `${originOf(SHOP)}${two}` && (await dockState(page)).routes[SHOP] === two, `after the refusals a frame or the tab went to ${moved.join(", ")}; ${SHOP}'s frame is at ${f.url()}`);
    check(JSON.stringify(await dockFace()) === JSON.stringify(face) && !face.note && !face.cover && !face.bar && !face.ask, `the dock's own face changed at a refusal: ${JSON.stringify(face)} → ${JSON.stringify(await dockFace())}`);
    check((await slotOf(SHOP)).cover === "", `${SHOP}'s slot after the refusals: ${JSON.stringify(await slotOf(SHOP))}`);
    await shot("go-refused");

    // ONE GO PER DOCUMENT: two asked in one breath. The first is loaded; the document that asked is gone with its
    // frame, and its second is nobody's: nothing is loaded for it, ever.
    const asked = p.navigations.length;
    await f.evaluate(() => { for (const n of [4, 5]) window.parent.postMessage({ dock: 1, type: "go", path: `/page/${n}` }, "*"); });
    await page.waitForFunction(([a, to]) => window.__home.routes[a] === to && window.__home.slots[a]?.cover === "", [SHOP, "/page/4"], { timeout: T }).catch(() => undefined);
    f = await slotFrame(SHOP);
    await harnessUp(f, "after two were asked at once");
    await page.waitForTimeout(800);
    const loaded = p.navigations.slice(asked).map((n) => n.url).filter((url) => url.startsWith(PAGES));
    check(f.url() === `${PAGES}4` && loaded.length === 1 && loaded[0] === `${PAGES}4` && (await dockState(page)).routes[SHOP] === "/page/4" && (await page.locator(`#stage > iframe[data-app="${SHOP}"]`).count()) === 1, `two asked at once: the frame is at ${f.url()}, loaded ${loaded.join(", ")}`);

    // WHILE THE WALLET'S QUESTION IS OVER THE APP: nothing under it moves.
    const pushed = pushes.length;
    await page.waitForTimeout(QUIET);
    await startBuying("dock go");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    await mustRefuse(f, SHOP, { path: "/page/6" }, "approval-open", "a go while the wallet's question is open over the app");
    const under = await saidTo(f, "refused");
    check(under.length === 1 && under[0].why === "approval-open" && under[0].path === "/page/6" && f.url() === `${PAGES}4`, `asked to go on under the wallet's question: ${JSON.stringify(under)}; the frame is at ${f.url()}`);
    await page.waitForTimeout(1500);
    await pageOn(page, T);
    await approval().getByTestId("approve-no").click();
    const result = await bought();
    check(result.ok && result.value === "declined" && pushes.length === pushed, `the shop's call: ${JSON.stringify(result)}; pushed ${pushes.length - pushed}`);
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    await page.waitForTimeout(QUIET);
    return `words ${first[0].word.length * 4} bits; the go loaded ${two} in a new frame; ${refused.length + 1} refusals, each with its reason; nothing of the dock's changed at a refusal`;
});

await step(p, `A HELLO MUST SAY THE PATH THE DOCK STARTED, AND A LOAD THE DOCK DID NOT START STAYS COVERED: a page that greets with the word of its load and another path, or none, is refused and covered; a path with spaces is greeted as asked and as the browser encodes it. ${SHOP}'s page takes ITSELF to another page of its own, which is given no word and is covered at the frame's load; the word of the page before, no word and a made-up word lift nothing, and its go is refused; "Reload" brings the app back. Then it says its word AGAIN and leaves for the supervisor's sign-in.html?step=manage: covered at the load, nothing of that page is drawn, a press where its controls are meets the dock's cover, no key reaches it, it was handed no word and its hello lifts nothing. Then a go the dock takes ends at ANOTHER ORIGIN (the node redirects it): the word posted for ${SHOP}'s origin never arrives there and the slot is never shown`, async () => {
    let f = await slotFrame(SHOP);
    const first = (await f.evaluate(() => JSON.parse(sessionStorage.getItem("walk.words") ?? "[]")))[0];
    const before = await topAt(60, 200);
    check(!before.cover && before.left.length === 0 && before.tag === "IFRAME", `before anything the dock has ${JSON.stringify(before)}`);
    const coveredSoon = async (what) => {
        const loadedAt = Date.now();
        let c;
        for (const end = loadedAt + 600; !(c = await topAt(60, 200)).cover && Date.now() < end; ) await page.waitForTimeout(25);
        const took = Date.now() - loadedAt;
        check(c.cover && c.left.includes(SHOP), `${took} ms after the frame's load (${what}) the slot of ${SHOP} is NOT covered, and what it holds is ${f.url()}: ${JSON.stringify(c)}; the slot ${JSON.stringify(await slotOf(SHOP))}`);
        check(/left for another page/.test(c.note) && !c.note.includes("supervisor") && !/sign/i.test(c.note), `the dock's note says: "${c.note}"`);
        return took;
    };
    const reload = async (what) => {
        await page.locator('#note [data-do="slot-reload"]').click();
        await shownSlot(SHOP).catch(() => undefined);
        f = await slotFrame(SHOP);
        await harnessUp(f, `after "Reload" (${what})`);
        const back = await topAt(60, 200);
        check(!back.cover && back.left.length === 0 && back.tag === "IFRAME" && new URL(f.url()).origin === originOf(SHOP) && new URL(f.url()).pathname === "/page/4", `after "Reload" (${what}) the dock has ${JSON.stringify(back)} and the frame is at ${f.url()}`);
    };

    // 0. THE WORD WITH ANOTHER PATH. A page the dock loaded (`/page/mute`, which says only what this walk tells it
    // to) greets with the word of its load and a path that is not the one the dock started: REFUSED, the word is
    // dead and the slot covered; the true path after it lifts nothing, nor is the word given again. The same for
    // the word with no path at all. With the word and its own path it is shown.
    const mutePage = async (what) => {
        f = await slotFrame(SHOP);
        await page.waitForFunction((a) => window.__home.slots[a]?.loads === 1 && window.__home.slots[a]?.path === "/page/mute", SHOP, { timeout: T }).catch(() => undefined);
        await harnessUp(f, `at /page/mute (${what})`);
        const slot = await slotOf(SHOP);
        const got = await wordsOf(f);
        check(f.url() === `${PAGES}mute` && slot.cover !== "" && slot.cover !== "left" && got.length === 1, `at /page/mute (${what}), before it said anything: the frame is at ${f.url()}, the slot ${JSON.stringify(slot)}, its words ${JSON.stringify(got)}`);
        return got[0];
    };
    const refusedThere = async (what) => {
        await page.waitForTimeout(400);
        const c = await topAt(60, 200);
        const slot = await slotOf(SHOP);
        check(slot.cover === "left" && !slot.worded && c.cover && c.inCover, `${what}: the slot is ${JSON.stringify(slot)}, the dock has ${JSON.stringify(c)}`);
    };
    await askGo(f, { path: "/page/mute" });
    let w = await mutePage("first");
    // (No word, and a word that is not this load's, each with the true path: nothing, and the word lives on.)
    await sayHello(f, undefined, undefined);
    await sayHello(f, "0".repeat(48), undefined);
    await sayHello(f, first, undefined);
    await page.waitForTimeout(400);
    const unmoved = await slotOf(SHOP);
    check(unmoved.cover !== "" && unmoved.cover !== "left" && unmoved.worded && !unmoved.greeted, `after hellos with no word, a made-up word and an earlier load's word, each with the true path: ${JSON.stringify(unmoved)}`);
    await sayHello(f, w, "/page/4");
    await refusedThere("after a hello with the load's word and ANOTHER path (/page/4)");
    const handed = (await saidTo(f, "word")).length;
    await sayHello(f, w, "/page/mute");
    await f.evaluate(() => window.parent.postMessage({ dock: 1, type: "ask-word" }, "*"));
    await refusedThere("after the true path was said too");
    check((await saidTo(f, "word")).length === handed, `the refused page asked for the word and was answered: ${JSON.stringify(await saidTo(f, "word"))}`);
    await page.locator('#note [data-do="slot-reload"]').click();
    await page.waitForFunction((a) => window.__home.slots[a]?.cover !== "left", SHOP, { timeout: T });
    w = await mutePage("after Reload");
    await sayHello(f, w, null);
    await refusedThere("after a hello with the load's word and NO path");
    await page.locator('#note [data-do="slot-reload"]').click();
    await page.waitForFunction((a) => window.__home.slots[a]?.cover !== "left", SHOP, { timeout: T });
    // (The true path written as an address of ANOTHER origin is no path of this app.)
    w = await mutePage("after the second Reload");
    await sayHello(f, w, `${originOf("supervisor")}/page/mute`);
    await refusedThere("after a hello with the load's word and its path as an address of another origin");
    await page.locator('#note [data-do="slot-reload"]').click();
    await page.waitForFunction((a) => window.__home.slots[a]?.cover !== "left", SHOP, { timeout: T });
    w = await mutePage("after the third Reload");
    await sayHello(f, w, undefined);
    await shownSlot(SHOP, 5000).catch(() => undefined);
    check((await slotOf(SHOP)).cover === "" && (await topAt(60, 200)).tag === "IFRAME", `after a hello with the word and its own path the slot is ${JSON.stringify(await slotOf(SHOP))}`);

    // A PATH THE BROWSER WRITES ITS OWN WAY IS THE SAME PATH. The page asks to go on to a path with spaces and
    // letters the browser encodes; the document there reads its own address encoded. Greeted when it says the path
    // AS IT WAS ASKED (not encoded: the two are compared as the browser reads them, not letter by letter), and
    // the next page, which says its own address as it reads it, is greeted too.
    const spaced = "/page/mute sp?q=a b#é f";
    await askGo(f, { path: spaced });
    await page.waitForFunction((a) => window.__home.slots[a]?.loads === 1 && window.__home.slots[a]?.path.startsWith("/page/mute%20sp"), SHOP, { timeout: T }).catch(() => undefined);
    f = await slotFrame(SHOP);
    await harnessUp(f, "at the path with spaces");
    const read = await f.evaluate(() => `${window.location.pathname}${window.location.search}${window.location.hash}`);
    w = (await wordsOf(f))[0];
    check(read !== spaced && read.includes("%20") && (await slotOf(SHOP)).path === read && (await slotOf(SHOP)).cover === "wait" && typeof w === "string", `at the path with spaces the document reads its address as ${read}, the slot is ${JSON.stringify(await slotOf(SHOP))}`);
    await sayHello(f, w, spaced);
    await shownSlot(SHOP, 5000).catch(() => undefined);
    check((await slotOf(SHOP)).cover === "" && (await topAt(60, 200)).tag === "IFRAME", `after a hello with the word and the path AS ASKED ("${spaced}", which the document reads as ${read}) the slot is ${JSON.stringify(await slotOf(SHOP))}`);
    const spaced2 = "/page/5 sp?q=a b#é f";
    await askGo(f, { path: spaced2 });
    await page.waitForFunction((a) => window.__home.slots[a]?.path.startsWith("/page/5%20sp") && window.__home.slots[a]?.cover === "", SHOP, { timeout: T }).catch(() => undefined);
    f = await slotFrame(SHOP);
    check((await slotOf(SHOP)).cover === "" && new URL(f.url()).pathname === "/page/5%20sp", `a page at a path with spaces that says its own address as it reads it (${f.url()}): the slot is ${JSON.stringify(await slotOf(SHOP))}`);
    await harnessUp(f, "at the second path with spaces");
    await askGo(f, { path: "/page/4" });
    await page.waitForFunction(([a, to]) => window.__home.routes[a] === to && window.__home.slots[a]?.cover === "", [SHOP, "/page/4"], { timeout: T }).catch(() => undefined);
    f = await slotFrame(SHOP);
    await harnessUp(f, "back at /page/4");

    // 1. ITS OWN ORIGIN, BY ITSELF. Not the dock's load: no word, covered, and nothing the page can say lifts it.
    const words = await f.evaluate(() => JSON.parse(sessionStorage.getItem("walk.words") ?? "[]"));
    check(words.length >= 3, `the words ${SHOP}'s pages have had: ${words.length}`);
    const self = page.waitForEvent("framenavigated", { predicate: (x) => x === f && x.url().includes("/page/self"), timeout: T });
    await f.evaluate(() => window.location.assign("/page/self"));
    await self;
    await f.waitForLoadState("load");
    const tookSelf = await coveredSoon("its own move to another page of its own");
    await harnessUp(f, "at the page it took itself to");
    await page.waitForTimeout(300);
    check((await saidTo(f, "word")).length === 0 && !(await slotOf(SHOP)).worded, `the page that loaded itself was given a word: ${JSON.stringify(await saidTo(f, "word"))}; the slot ${JSON.stringify(await slotOf(SHOP))}`);
    // (IT ASKS FOR THE WORD, as its library would and by hand: no answer, the frame has loaded twice.)
    await f.evaluate(() => window.parent.postMessage({ dock: 1, type: "ask-word" }, "*"));
    await page.waitForTimeout(400);
    check((await saidTo(f, "word")).length === 0, `the page that loaded itself asked for the word and was answered: ${JSON.stringify(await saidTo(f, "word"))}`);
    for (const word of [...words, "0".repeat(48)]) for (const path of [undefined, "/page/4", null]) await sayHello(f, word, path);
    await sayHello(f, undefined, undefined);
    await askGo(f, { path: HARNESS });
    for (const end = Date.now() + 5000; (await saidTo(f, "refused")).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    await page.waitForTimeout(400);
    const stillSelf = await topAt(60, 200);
    check(stillSelf.cover && stillSelf.inCover && stillSelf.left.includes(SHOP), `after every word ${SHOP}'s pages ever had (${words.length}), a made-up one and a hello with none, the dock has ${JSON.stringify(stillSelf)}`);
    // (And what it says of its place is not taken: the dock's address and the app's place are the last page's the dock loaded.)
    await f.evaluate(() => window.parent.postMessage({ dock: 1, type: "route", path: "/page/self", title: "taken" }, "*"));
    await page.waitForTimeout(300);
    check((await dockState(page)).routes[SHOP] === "/page/4" && new URL(page.url()).pathname === `/@${SHOP}/page/4` && !(await page.title()).includes("taken"), `the covered page's word on its place was taken: the dock is at ${page.url()}, titled "${await page.title()}", the place ${(await dockState(page)).routes[SHOP]}`);
    const refusedSelf = await saidTo(f, "refused");
    check(refusedSelf.length === 1 && refusedSelf[0].why === "not-your-slot" && f.url().includes("/page/self"), `a go from the covered page: ${JSON.stringify(refusedSelf)}; the frame is at ${f.url()}`);
    await reload("its own move");

    // 2. ITS WORD SAID AGAIN, THEN AWAY TO ANOTHER ORIGIN. The frame is the same window; its document becomes the supervisor's.
    const away = `${originOf("supervisor")}/sign-in.html`;
    await f.waitForLoadState("load");
    const mine = (await wordsOf(f))[0];
    check(typeof mine === "string", `the reloaded page has no word: ${JSON.stringify(await saidTo(f, "word"))}`);
    const went = page.waitForEvent("framenavigated", { predicate: (x) => x === f && x.url().startsWith(away), timeout: T });
    await f.evaluate((word) => {
        const path = `${window.location.pathname}${window.location.search}${window.location.hash}`;
        window.parent.postMessage({ dock: 1, type: "hello", word, path }, "*");
        document.getElementById("leave").click();
        window.parent.postMessage({ dock: 1, type: "hello", word, path }, "*");
    }, mine);
    await went;
    await f.waitForLoadState("load");
    const took = await coveredSoon("after its word was said again and it left for the sign-in page");
    check((await dockState(page)).active === SHOP && new URL(page.url()).pathname.startsWith(`/@${SHOP}`), `the dock is at ${page.url()}`);
    await page.waitForTimeout(300);
    check((await f.evaluate(() => window.__dockSaid)).length === 0, `the sign-in page in ${SHOP}'s slot was handed ${JSON.stringify(await f.evaluate(() => window.__dockSaid))}`);

    // NOTHING OF THAT PAGE IS DRAWN OR PRESSABLE. Every button and field of it, where it lies on the tab: the
    // dock's cover is what is on top there, and the browser does not draw the frame.
    const parts = f.locator("button, a[href], input, select, [role=button]");
    await parts.first().waitFor({ state: "attached", timeout: T }).catch(() => undefined);
    const boxes = [];
    for (const part of await parts.all()) {
        const box = await part.boundingBox().catch(() => null);
        if (box && box.width > 0 && box.height > 0) boxes.push({ x: box.x + box.width / 2, y: box.y + box.height / 2 });
    }
    const frameBox = await page.locator(`#stage > iframe[data-app="${SHOP}"]`).boundingBox();
    check(frameBox && frameBox.width > 200 && frameBox.height > 200, `the frame's box is ${JSON.stringify(frameBox)}`);
    // (A sign-in page that knows it was not opened as the dock's keys view draws NOTHING there, no control at all:
    // then the presses are made across the frame's box instead. One from before that draws its controls: at each.)
    const controls = boxes.length;
    const drew = (await f.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim();
    check(controls > 0 || drew === "", `the sign-in page in the frame shows no control and yet says: "${drew.slice(0, 200)}"`);
    for (const fx of [0.2, 0.5, 0.8]) for (const fy of [0.2, 0.5, 0.8]) boxes.push({ x: frameBox.x + frameBox.width * fx, y: frameBox.y + frameBox.height * fy });
    const drawn = await page.evaluate((app) => {
        const frame = document.querySelector(`#stage > iframe[data-app="${app}"]`);
        return { visibility: getComputedStyle(frame).visibility, inert: frame.inert, waiting: frame.dataset.waiting ?? "" };
    }, SHOP);
    check(drawn.visibility === "hidden" && drawn.inert === true, `the frame that holds the sign-in page is ${JSON.stringify(drawn)}`);
    await f.evaluate(() => {
        window.__reached = [];
        for (const kind of ["pointerdown", "mousedown", "click", "keydown", "focusin"]) window.addEventListener(kind, (e) => window.__reached.push(e.type), true);
        // (For the step after this one: the next "Account & keys" of this browser does not answer `keys-open` by itself.)
        sessionStorage.setItem("walk.keys.mute", "1");
    });
    for (const b of boxes) {
        const at = await topAt(b.x, b.y);
        check(at.inCover, `at (${Math.round(b.x)}, ${Math.round(b.y)}), over the sign-in page, the top element is <${at.tag} id="${at.id}">, not the dock's cover`);
        await page.mouse.click(b.x, b.y);
    }
    await page.locator('#note [data-do="slot-reload"]').focus();
    for (let i = 0; i < 12; i++) await page.keyboard.press("Tab");
    await page.keyboard.type("x");
    check(await page.evaluate(() => !(document.activeElement instanceof HTMLIFrameElement)), "the keys are in a frame after Tab from the dock's note");
    const reached = await f.evaluate(() => ({ events: window.__reached, focused: document.hasFocus() }));
    check(reached.events.length === 0 && !reached.focused, `the covered page was reached: ${JSON.stringify(reached)}`);
    // A HELLO FROM THAT PAGE (the supervisor's origin, in the app's own frame), with the app's last word too, lifts nothing.
    await f.evaluate((word) => {
        for (const path of ["/page/4", `${window.location.pathname}${window.location.search}`, undefined]) {
            window.parent.postMessage({ dock: 1, type: "hello", path }, "*");
            window.parent.postMessage({ dock: 1, type: "hello", word, path }, "*");
        }
        window.parent.postMessage({ dock: 1, type: "ask-word" }, "*");
        window.parent.postMessage({ dock: 1, type: "keys-ready", word }, "*");
        window.parent.postMessage({ dock: 1, type: "keys-ready" }, "*");
    }, mine);
    await page.waitForTimeout(500);
    const still = await topAt(frameBox.x + frameBox.width / 2, frameBox.y + frameBox.height / 2);
    check(still.cover && still.inCover && still.left.includes(SHOP) && f.url().startsWith(away), `after hellos from the supervisor's origin in ${SHOP}'s frame the dock has ${JSON.stringify(still)}`);

    // THE COVERED SLOT, wide and narrow, light and dark.
    for (const [name, size, scheme] of [["wide-light", { width: 1280, height: 900 }, "light"], ["wide-dark", { width: 1280, height: 900 }, "dark"], ["narrow-light", { width: 390, height: 844 }, "light"], ["narrow-dark", { width: 390, height: 844 }, "dark"]]) {
        await page.setViewportSize(size);
        await page.emulateMedia({ colorScheme: scheme });
        await page.waitForTimeout(300);
        const s = await page.evaluate(() => ({ cover: !document.getElementById("cover").hidden, note: getComputedStyle(document.getElementById("note")).display !== "none" && !document.getElementById("note").hidden }));
        check(s.cover && s.note, `${name}: the cover and its note are ${JSON.stringify(s)}`);
        await shot(`slot-left-${name}`);
    }
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.emulateMedia({ colorScheme: null });
    await reload("the sign-in page");
    check(!page.frames().some((x) => x.parentFrame() === page.mainFrame() && x.url().startsWith(away)), "a frame of the dock's is still at the sign-in page");

    // 3. THE DOCK'S OWN LOAD ENDS AT ANOTHER ORIGIN. (Answered here: the app's host sends this path on to the
    // sign-in page, as a node's gate does for a frame without a session.) The dock posts the load's word FOR THE
    // APP'S ORIGIN; the browser hands it to no document of the supervisor's.
    const elsewhere = `${originOf(SHOP)}/elsewhere`;
    await context.route(elsewhere, (route) => route.fulfill({ status: 302, headers: { location: `${away}?step=manage` }, body: "" }));
    const sent = page.waitForEvent("framenavigated", { predicate: (x) => x.parentFrame() === page.mainFrame() && x.url().startsWith(away), timeout: T });
    await askGo(f, { path: "/elsewhere" });
    await sent;
    f = await slotFrame(SHOP);
    check(f.url().startsWith(away), `the frame in ${SHOP}'s slot after the go is at ${f.url()}`);
    await f.waitForLoadState("load");
    await page.waitForTimeout(500);
    const out = { said: await f.evaluate(() => window.__dockSaid), slot: await slotOf(SHOP), top: await topAt(60, 200) };
    check(out.said.length === 0, `the sign-in page the dock's own load ended at was handed ${JSON.stringify(out.said)}`);
    check(out.slot.cover === "wait" && out.slot.worded && out.top.tag !== "IFRAME", `half a second after that load: ${JSON.stringify(out)}`);
    await f.evaluate(() => { for (const word of [undefined, "0".repeat(48)]) window.parent.postMessage({ dock: 1, type: "hello", word, path: "/elsewhere" }, "*"); window.parent.postMessage({ dock: 1, type: "ask-word" }, "*"); });
    await page.waitForFunction((a) => window.__home.slots[a]?.cover === "silent", SHOP, { timeout: 6000 }).catch(() => undefined);
    const quiet = { slot: await slotOf(SHOP), top: await topAt(60, 200), said: await f.evaluate(() => window.__dockSaid) };
    check(quiet.slot.cover === "silent" && quiet.top.cover && quiet.top.silent.includes(SHOP) && /cannot open/.test(quiet.top.note) && quiet.said.length === 0, `when the wait ran out: ${JSON.stringify(quiet)}`);
    await context.unroute(elsewhere);
    // (Back to the app's own page, by its address in the dock.)
    await harnessIn(SHOP);
    await shownSlot(SHOP);
    return `covered ${tookSelf} ms after its own move's load and ${took} ms after the sign-in page's; ${controls ? `${controls} controls of the sign-in page and 9 more points tested` : "the sign-in page drew nothing there (no control, no text); 9 points over it tested"}, the cover on top at each; no word reached a page the dock did not load or a page of another origin`;
});

await step(p, `A SLOT IS STARTED AT THE PATH THE NODE SERVES: a go to a folder of an app's site without its last slash (which the node answers with a redirect to the path with it) is taken and started with the slash, so the app's place and the tab's address say the path the dock started (a test folder of ${SHOP}'s, answered here)`, async () => {
    // A GO TO A FOLDER WITHOUT ITS SLASH. (Answered here as the node answers: the path redirects to the one with
    // the slash, and through the dock's own host the first is "a redirect" and the second "a page". The page there
    // has no library: it says nothing of its place, so the place and the tab's address are the dock's own doing.)
    let f = await harnessIn(SHOP);
    await shownSlot(SHOP);
    const folder = `${PAGES}mutefolder`;
    const proxied = `${HOME}/proxy/${SHOP}/page/mutefolder`;
    const routes = [
        [(url) => url.origin + url.pathname === folder, (route) => route.fulfill({ status: 302, headers: { location: `/page/mutefolder/${new URL(route.request().url()).search}` }, body: "" })],
        [(url) => url.href === proxied, (route) => route.fulfill({ status: 502, contentType: "application/json", body: JSON.stringify({ error: "the service answered with a redirect, which a proxied request does not follow" }) })],
        [(url) => url.href === `${proxied}/`, (route) => route.fulfill({ status: 403, contentType: "application/json", body: JSON.stringify({ error: "a reply through /proxy/ is data for the page that asks" }) })],
    ];
    for (const [where, how] of routes) await context.route(where, how);
    const started = "/page/mutefolder/?x=1#y";
    try {
        const from = p.navigations.length;
        await askGo(f, { path: "/page/mutefolder?x=1#y" });
        await page.waitForFunction(([a, to]) => window.__home.slots[a]?.path === to && window.__home.slots[a]?.loads === 1, [SHOP, started], { timeout: 8000 }).catch(() => undefined);
        f = await slotFrame(SHOP);
        await harnessUp(f, "at the folder");
        const loaded = p.navigations.slice(from).map((n) => n.url).filter((url) => url.startsWith(PAGES));
        const g = { slot: await slotOf(SHOP), place: (await dockState(page)).routes[SHOP], tab: `${new URL(page.url()).pathname}${new URL(page.url()).search}${new URL(page.url()).hash}` };
        check(g.slot.path === started && g.slot.cover === "wait" && f.url() === `${folder}/?x=1#y` && loaded.length === 1, `a go to /page/mutefolder?x=1#y: the slot is ${JSON.stringify(g.slot)}, the frame at ${f.url()}, loaded ${loaded.join(", ")}`);
        // FAULT CAUGHT: the dock starts the path with the slash and still says the path without it.
        check(g.place === started && g.tab === `/@${SHOP}${started}`, `before the page said anything the app's place is ${g.place} and the tab at ${g.tab}; the dock started ${started}`);
        await sayHello(f, (await wordsOf(f))[0], undefined);
        await shownSlot(SHOP, 5000).catch(() => undefined);
        check((await slotOf(SHOP)).cover === "", `after its hello with the path it is at, the slot is ${JSON.stringify(await slotOf(SHOP))}`);
        await askGo(f, { path: HARNESS });
        await page.waitForFunction(([a, to]) => window.__home.routes[a] === to && window.__home.slots[a]?.cover === "", [SHOP, HARNESS], { timeout: T });
        await harnessUp(await slotFrame(SHOP), "back at the test page");
    } finally {
        for (const [where, how] of routes) await context.unroute(where, how);
    }
    return `a go to /page/mutefolder?x=1#y was started at /page/mutefolder/?x=1#y, the place and the tab's address with it`;
});

await step(p, `A PAGE THAT REWRITES ITS OWN ADDRESS AS IT STARTS IS GREETED: a page of ${SHOP}'s that the dock starts at /page/rewrite?funds=back and that turns its address into /page/rewritten as soon as its library is loaded (as an app's page does that drops a mark from its address on mount); its hello says the path it LOADED with, the one the dock started, and the slot is shown`, async () => {
    // (NOT THE EXPLORER, whose page does this at /producers: it has no listing in the store, cannot have one (the
    // store lists only apps whose site is in Files) and is not in the one list of apps' names, so no dock holds it.)
    let f = await slotFrame(SHOP);
    await askGo(f, { path: "/page/rewrite?funds=back" });
    await page.waitForFunction((a) => window.__home.slots[a]?.path === "/page/rewrite?funds=back" && window.__home.slots[a]?.loads === 1, SHOP, { timeout: T }).catch(() => undefined);
    await shownSlot(SHOP, 8000).catch(() => undefined);
    f = await slotFrame(SHOP);
    const e = { slot: await slotOf(SHOP), frame: f.url(), note: await page.evaluate(() => (document.getElementById("note").hidden ? "" : document.getElementById("note").innerText.replace(/\s+/g, " "))) };
    // (That the page did rewrite its address, and before its hello could have been said, is what makes this a test.)
    const rewrote = await f.evaluate(() => window.rewroteAt ?? null);
    // (With the stand-in the hello is said at the frame's load, before the page's library is there: the page then
    // rewrites after it, and what this step holds is only that the place it reports afterwards covers nothing.)
    check(new URL(e.frame).pathname === "/page/rewritten" && rewrote && (SHIM || rewrote.greeted === false), `the test page is at ${e.frame} and rewrote its address ${JSON.stringify(rewrote)}: it is to do so before its hello is taken, or this step holds nothing`);
    // FAULT CAUGHT (the library's, or the dock's): the hello says the address the page has made of its own since it loaded, and is refused.
    check(e.slot?.cover === "" && e.slot.path === "/page/rewrite?funds=back" && e.slot.loads === 1, `a page that rewrote its address as it started: the slot is ${JSON.stringify(e.slot)}, the frame at ${e.frame}, the dock says "${e.note}"`);
    await askGo(f, { path: HARNESS });
    await page.waitForFunction(([a, to]) => window.__home.routes[a] === to && window.__home.slots[a]?.cover === "", [SHOP, HARNESS], { timeout: T });
    await harnessUp(await slotFrame(SHOP), "back at the test page");
    return "started at /page/rewrite?funds=back, greeted with that path, its page at /page/rewritten in the same load";
});

await step(p, `A RELOAD ASKED OF THE DOCK IS NOT COVERED, AND A PLAIN ONE IS: ${SHOP}'s page asks its library to load it again (dock.reload) and the dock loads the page in a new frame, with a new word, shown; then it calls location.reload() itself, a load the dock did not start: covered at once, and "Reload" brings it back`, async () => {
    let f = await slotFrame(SHOP);
    await harnessUp(f, "before the reloads");
    const asker = await f.frameElement();
    const word = (await wordsOf(f))[0];
    check((await f.evaluate(() => typeof window.lib.dock.reload)) === "function", "the node's page library has no dock.reload: this chain's library is from before it");
    await f.evaluate(() => void window.lib.dock.reload());
    for (const end = Date.now() + T; await asker.evaluate((e) => e.isConnected).catch(() => false); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error(`dock.reload() was asked and the dock did not load the page again: the frame that asked is still there, the slot ${JSON.stringify(await slotOf(SHOP))}`);
    await shownSlot(SHOP, 8000).catch(() => undefined);
    f = await slotFrame(SHOP);
    await harnessUp(f, "after dock.reload()");
    const again = { slot: await slotOf(SHOP), word: (await wordsOf(f))[0], top: await topAt(60, 200) };
    // FAULT CAUGHT: a reload asked through the library is a load the frame makes itself, and is covered.
    check(again.slot.cover === "" && again.slot.loads === 1 && again.slot.path === HARNESS && f.url() === `${originOf(SHOP)}${HARNESS}` && !again.top.cover && again.top.tag === "IFRAME", `after dock.reload(): the slot is ${JSON.stringify(again.slot)}, the frame at ${f.url()}, the dock has ${JSON.stringify(again.top)}`);
    check(typeof again.word === "string" && again.word !== word, `the page loaded again has the word ${again.word}; the one before had ${word}`);
    // A PLAIN RELOAD.
    await f.evaluate(() => window.location.reload());
    await page.waitForFunction((a) => window.__home.slots[a]?.cover === "left", SHOP, { timeout: 5000 }).catch(() => undefined);
    const plain = { slot: await slotOf(SHOP), top: await topAt(60, 200) };
    // FAULT CAUGHT: a load the dock did not start is shown as the app.
    check(plain.slot.cover === "left" && plain.top.cover && plain.top.inCover && /left for another page/.test(plain.top.note), `after location.reload(): the slot is ${JSON.stringify(plain.slot)}, the dock has ${JSON.stringify(plain.top)}`);
    await page.locator('#note [data-do="slot-reload"]').click();
    await shownSlot(SHOP);
    await harnessUp(await slotFrame(SHOP), 'after "Reload"');
    return "dock.reload(): a new frame, a new word, shown; location.reload(): covered, and Reload brought it back";
});

await step(p, `"ACCOUNT & KEYS" IS TOLD IT IS THE DOCK'S KEYS VIEW, AND NO OTHER SLOT IS: opened from the account's panel, its page is handed the word of its load and NOTHING ELSE until its hello is taken; then "keys-open" with a second word, and no other frame is handed a keys-open; it is shown only when BOTH came back, the load's word in a hello and the other in "keys-ready" (neither alone, neither in the other's place); its go is refused`, async () => {
    const KEYS = "supervisor";
    await page.click("#me");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await page.locator('#panel-me.open [data-do="manage"]:visible').first().click({ timeout: T });
    await page.waitForFunction((k) => window.__home.active === k && window.__home.slots[k]?.loads === 1, KEYS, { timeout: T });
    const k = await slotFrame(KEYS);
    await k.waitForLoadState("load");
    for (const end = Date.now() + 5000; (await wordsOf(k).catch(() => [])).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const word = (await wordsOf(k)).map((word) => ({ word }));
    check(new URL(k.url()).origin === originOf("supervisor") && new URL(k.url()).pathname === "/sign-in.html" && word.length === 1, `"Account & keys" (${k.url()}) was handed ${JSON.stringify(await k.evaluate(() => window.__dockSaid))}`);
    // THE WALK ANSWERS BY HAND HERE (this browser's stand-ins were told to keep quiet for this page, the step before;
    // a page that answers by itself, the real one, has greeted already and the "not yet" claims are left out).
    await page.waitForTimeout(600);
    const byHand = (await slotOf(KEYS)).greeted !== true;
    const say = (type, w) => k.evaluate(([type, w]) => window.parent.postMessage({ dock: 1, type, ...(w === null ? {} : { word: w }), path: `${window.location.pathname}${window.location.search}${window.location.hash}` }, "*"), [type, w ?? null]);
    const stays = async (what) => {
        await page.waitForTimeout(400);
        check((await slotOf(KEYS)).cover !== "", `"Account & keys" was shown ${what}: ${JSON.stringify(await slotOf(KEYS))}`);
    };
    if (byHand) {
        // NOT AT THE LOAD: 600 ms after it, with no hello said, no keys-open has come; nor for a hello that is not taken.
        check((await saidTo(k, "keys-open")).length === 0 && (await slotOf(KEYS)).keyed === true, `before its hello "Account & keys" was handed ${JSON.stringify(await saidTo(k, "keys-open"))}; the slot ${JSON.stringify(await slotOf(KEYS))}`);
        await say("hello", undefined);
        await say("hello", "0".repeat(48));
        await say("keys-ready", undefined);
        await stays("for a hello with no word, a made-up word, or keys-ready with no word");
        check((await saidTo(k, "keys-open")).length === 0, `after hellos that are not its load's word "Account & keys" was handed ${JSON.stringify(await saidTo(k, "keys-open"))}`);
        await say("hello", word[0].word);
    }
    for (const end = Date.now() + 5000; (await saidTo(k, "keys-open").catch(() => [])).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const open = await saidTo(k, "keys-open");
    check(open.length === 1 && /^[0-9a-f]{32,}$/.test(open[0].word) && open[0].word !== word[0].word, `after its hello "Account & keys" was handed ${JSON.stringify({ word, open })}`);
    // (Every other frame the dock's page holds, the supervisor's own /host.html among them: none was told.)
    const others = [];
    for (const x of page.frames().filter((x) => x.parentFrame() === page.mainFrame() && x !== k)) others.push({ url: x.url().slice(0, 80), open: await x.evaluate(() => (window.__dockSaid ?? []).filter((m) => m.type === "keys-open").length).catch(() => "?") });
    check(others.length >= 2 && others.every((o) => o.open === 0), `"keys-open" in the other frames: ${JSON.stringify(others)}`);
    if (byHand) {
        await stays("for the hello with its load's word alone");
        await say("hello", open[0].word);
        await say("keys-ready", word[0].word);
        await stays("for keys-ready with the LOAD's word, and the keys-open word in a hello");
        // (The hello said again: no second keys-open.)
        await say("hello", word[0].word);
        await page.waitForTimeout(300);
        check((await saidTo(k, "keys-open")).length === 1, `the hello said again brought ${JSON.stringify(await saidTo(k, "keys-open"))}`);
        await say("keys-ready", open[0].word);
    }
    await shownSlot(KEYS, 5000).catch(() => undefined);
    check((await slotOf(KEYS)).cover === "", `after its hello and keys-ready, each with its word, "Account & keys" is ${JSON.stringify(await slotOf(KEYS))}`);
    await mustRefuse(k, KEYS, { path: "/sign-in.html?step=account" }, "keys-slot", 'a go from "Account & keys"');
    const refused = await saidTo(k, "refused");
    check(refused.length === 1 && refused[0].why === "keys-slot" && refused[0].path === "/sign-in.html?step=account" && new URL(k.url()).searchParams.get("step") === "manage", `a go from "Account & keys": ${JSON.stringify(refused)}; it is at ${k.url()}`);
    await k.evaluate(() => sessionStorage.removeItem("walk.keys.mute"));
    await shot("keys-open");
    // (Back to the asking app, whose page is still loaded and shown: no load was made.)
    await pressApp(page, SHOP);
    await page.waitForFunction((shop) => window.__home.active === shop, SHOP, { timeout: T });
    check((await slotOf(SHOP)).cover === "" && (await frameOf(page, SHOP).evaluate(() => window.ready)) === true, `back at ${SHOP}: ${JSON.stringify(await slotOf(SHOP))}`);
    return `the load's word and the keys-open word are two; ${others.length} other frames were told nothing; ${byHand ? "shown only when both came back (answered by hand)" : "the page answered both by itself"}`;
});

/** A second call of the shop's, beside the first: `window.also` holds what became of it. */
const startAlso = (memo) =>
    frameOf(page, SHOP).evaluate((args) => {
        window.also = undefined;
        window.plugin.call("shop_buy", args).then(
            (value) => (window.also = { ok: true, value }),
            (error) => (window.also = { ok: false, error: String(error?.message ?? error) }),
        );
    }, buy(memo));
const also = async (ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const b = await frameOf(page, SHOP).evaluate(() => window.also);
        if (b) return b;
        if (Date.now() > end) throw new Error("the shop's second call was not answered");
        await page.waitForTimeout(100);
    }
};
/** The approval pages the dock has up now: their addresses. */
const approvals = () => page.frames().filter((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").pathname === "/approve.html").map((f) => f.url());
const windowUp = async () => {
    // (A call that is answered with no window having come up is said with its answer, not as a wait that ran out.)
    for (const end = Date.now() + T; !(await page.locator("#ask").isVisible()); ) {
        const answered = await frameOf(page, SHOP).evaluate(() => window.bought);
        if (answered && !(await page.locator("#ask").isVisible())) throw new Error(`no window came up, and the shop's call was answered: ${JSON.stringify(answered).slice(0, 300)}`);
        if (Date.now() > end) throw new Error("no window came up, and the shop's call was not answered");
        await page.waitForTimeout(100);
    }
    for (const end = Date.now() + T; !approval(); ) {
        if (Date.now() > end) throw new Error("the wallet's approval page did not come up");
        await page.waitForTimeout(100);
    }
};
/**
 * Decline on the wallet's page: DECIDED, so the request no longer waits in the wallet. (The wallet takes eight
 * waiting requests of one app for one account and then no more until they are decided or run out; a request that the
 * dock closes, refuses as busy or shows nothing for is still waiting there. These steps leave seven.)
 */
const declineIt = async () => {
    await page.waitForTimeout(1500);
    // (Nor does the window take a press for a moment after the dock's small bar moved it, coming or going: src/bar-room.ts.
    // WAITED FOR AS A PERSON SEES IT: the window's own close is off for that moment, and on again when it is over; and
    // the wallet's own page, in its frame, is held and drawn pale for that moment and for the one after the window
    // comes up: held-steps.mjs `pageOn`.)
    await pageOn(page, T);
    await page.waitForSelector("#ask-x:enabled", { timeout: T });
    await approval().getByTestId("approve-no").click();
    const result = await bought();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    check(result.ok && result.value === "declined", `declined on the wallet's page, the call: ${JSON.stringify(result)}`);
};
const offerText = async () => (await page.locator("#block-offer").isVisible().catch(() => false)) ? (await page.locator("#bar").innerText()).replace(/\s+/g, " ").trim() : "";
/** Which apps are blocked, as the dock holds it now; and as the account's settings record has it (what was last written or read). */
const blockedNow = () => page.evaluate(() => window.__home.asks);
const blockedStored = () => page.evaluate(() => window.__home.settings.values?.asks ?? {});
const OFFER = `Block ${SHOP_SAID} from making requests? You can re-enable it in Settings.`;

await step(p, `THE APPROVAL WINDOW'S PAGE IS UNDER THE SAME RULE: the wallet's approval page is answered here by a page with no library, which says only what this walk tells it to. Before any hello nothing of it is drawn; a hello with NO word, and one with a made-up word, each with the true path, do not show it and it is told nothing of who is signed in; the window then says the wallet could not show its question; the word of its load with ANOTHER path does not show it either; the shop's call is answered undecided when the window is closed; and the SAME request, asked again with the wallet's own page back, is declined there, so this step leaves nothing waiting`, async () => {
    const approveAt = `${originOf("tokens")}/approve.html`;
    const bare = (url) => url.href.startsWith(approveAt);
    await context.route(bare, (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>not the wallet's page</title><body><p id=\"bare\">A page that says no hello of its own.</p><button id=\"yes\">Approve</button></body>" }));
    // (A request cannot be decided on a page that is not the wallet's, and an undecided one stays waiting in the
    // wallet, which takes eight of one app for one account. So this step ends by DECLINING its own request on the
    // wallet's real page: it leaves nothing waiting, and may stand anywhere in the walk.)
    await harnessIn(SHOP);
    await shownSlot(SHOP);
    let routed = true;
    try {
        await page.waitForTimeout(QUIET);
        await startBuying("dock bare approval");
        await page.waitForSelector("#ask:not([hidden])", { timeout: T });
        for (const end = Date.now() + T; !approval(); ) {
            if (Date.now() > end) throw new Error("no approval frame came up");
            await page.waitForTimeout(100);
        }
        const a = approval();
        await a.waitForLoadState("load");
        await a.waitForSelector("#bare", { state: "attached", timeout: T });
        for (const end = Date.now() + 5000; (await saidTo(a, "word")).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
        const word = (await wordsOf(a))[0];
        const waiting = new URL(a.url()).searchParams.get("request");
        check(/^[0-9a-f]{32}$/.test(waiting ?? ""), `the approval frame names no request: ${a.url()}`);
        check(typeof word === "string", `the approval frame was handed no word: ${JSON.stringify(await a.evaluate(() => window.__dockSaid))}`);
        /** The window as a person has it: whether the frame's page is drawn and takes a press, and the dock's own words in it. */
        const windowNow = () =>
            page.evaluate(() => {
                const frame = document.querySelector("#ask-body iframe");
                const words = document.querySelector("#ask-body .waiting");
                return { up: !document.getElementById("ask").hidden, drawn: !!frame && !frame.hidden && getComputedStyle(frame).visibility !== "hidden", inert: !!frame?.inert, words: words ? words.innerText.replace(/\s+/g, " ").trim() : "" };
            });
        await a.evaluate(() => {
            window.__told = [];
            window.addEventListener("message", (e) => { if (e.data?.dock === 1 && e.data.type === "hello") window.__told.push(e.data); });
        });
        const notShown = async (what) => {
            await page.waitForTimeout(400);
            const w = await windowNow();
            const told = await a.evaluate(() => window.__told);
            // FAULT CAUGHT: the window takes a hello for its page's greeting without the word of the frame's load.
            check(w.up && !w.drawn && w.inert, `${what}, the approval window's page is shown: ${JSON.stringify(w)}`);
            check(told.length === 0, `${what}, the page was told who is signed in: ${JSON.stringify(told)}`);
            return w;
        };
        await notShown("before any hello");
        await sayHello(a, undefined, undefined);
        await notShown("after a hello with NO word and the true path");
        await sayHello(a, "0".repeat(48), undefined);
        await notShown("after a hello with a made-up word and the true path");
        // (The wait runs out: the dock's own words, and still nothing of the page.)
        await page.waitForFunction(() => !!document.querySelector("#ask-body .waiting"), null, { timeout: 8000 }).catch(() => undefined);
        const said = await notShown("when the wait ran out");
        check(/could not show its question here/.test(said.words) && /Nothing was decided/.test(said.words), `the window says: "${said.words}"`);
        await shot("ask-no-page");
        await sayHello(a, word, "/approve.html");
        const after = await notShown("after the word of its load with ANOTHER path");
        await sayHello(a, word, undefined);
        await notShown("after the true path was said too");
        check(/could not show its question here/.test(after.words), `the window says: "${after.words}"`);
        await page.click('#ask-body [data-do="ask-close"]');
        const result = await bought();
        await page.waitForSelector("#ask", { state: "hidden", timeout: T });
        check(!result.ok || result.value !== "approved", `the shop's call: ${JSON.stringify(result)}`);
        // The step's own request is still waiting. With the wallet's page back, the same call brings the SAME request
        // up again, and it is declined on the wallet's page: nothing of this step waits after it.
        await context.unroute(bare);
        routed = false;
        await page.waitForTimeout(QUIET);
        await startBuying("dock bare approval");
        await page.waitForSelector("#ask:not([hidden])", { timeout: T });
        await page.waitForTimeout(1500);
        await pageOn(page, T);
        const again = new URL(approval().url()).searchParams.get("request");
        check(again === waiting, `asked again, the wallet shows request ${again}, not the one this step left waiting (${waiting}): that one still waits`);
        await approval().getByTestId("approve-no").click();
        const declined = await bought();
        check(declined.ok && declined.value === "declined", `the request this step left waiting was not declined: ${JSON.stringify(declined)}`);
        await page.waitForSelector("#ask", { state: "hidden", timeout: T });
        return `not drawn and inert before any hello, after a hello with no word and with a made-up word, and after its word with another path; the window: "${said.words.slice(0, 60)}…"; the shop's call: ${JSON.stringify(result).slice(0, 80)}; the same request (${waiting.slice(0, 8)}…) was then declined on the wallet's own page`;
    } finally {
        if (routed) await context.unroute(bare);
    }
});

await step(p, "ONE WINDOW AT A TIME, and an app that asks again at once: a second request while the window is up is neither stacked nor kept (answered with the wallet's refusal at once, the first still waits); the dock's own bar then offers to block the ASKING app, and \"Not now\" takes the bar away and leaves the window", async () => {
    const from = pushes.length;
    // (The last window went more than two seconds ago: this one is not "at once", and nothing is offered for it.)
    await page.waitForTimeout(QUIET);
    await startBuying("one at a time: first");
    await windowUp();
    const first = approvals();
    check(first.length === 1, `the approval pages up: ${first.join(", ")}`);
    await page.waitForTimeout(400);
    check((await offerText()) === "" && (await page.evaluate(() => window.__home.offer)) === null, `a request that came ${QUIET} ms after the last one ended is offered a block: "${await offerText()}"`);
    // THE KEYBOARD ON AN ANSWER OF THE WALLET'S PAGE WHEN THE BAR MOVES THE WINDOW (issue 3037; src/hold.ts `holdFrame`).
    // Nothing was pressed since the window came up: when its moment is over the keyboard is the wallet's page's, on
    // no button of it, and one Tab is the page's own first stop.
    // (Everything of it that is not so is said in ONE red, at the end of these looks: a run says all of it.)
    const bad = [];
    await pageOn(page, T);
    const given = await keyboardIn();
    if (given !== "page:body") bad.push(`the window came up and nothing was pressed: when its moment was over the keyboard stood on ${given}, not on the wallet's page (and no button of it)`);
    await page.keyboard.press("Tab");
    const stoodOn = await keyboardIn();
    if (!(stoodOn.startsWith("page:") && stoodOn !== "page:body")) bad.push(`one Tab from there stands on ${stoodOn}, not on a thing of the wallet's page`);
    await earsOn(approval());
    await startAlso("one at a time: second");
    // THE BAR COMES AND MOVES THE WINDOW (looked at first, before what the second call was answered: the moment is
    // short): the wallet's page is held, and the keyboard, which stood on an answer of its own, is on the window's
    // title bar. Enter and Space in that moment reach nothing of the wallet's.
    await page.waitForSelector("#block-offer", { timeout: T });
    const movedHeld = await frameIs(page, WALLET_FRAME);
    const keptAt = await keyboardIn();
    // (A person's Enter and Space in that moment: pressed where the keyboard is on the window's title bar or in the
    // wallet's page. On another thing of the dock's they would be the person's own press of that thing.)
    if (keptAt === "the window's title bar" || keptAt.startsWith("page:")) {
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
    }
    const keysNow = approval() ? await heard(approval()) : null;
    const stillHeld = await frameIs(page, WALLET_FRAME);
    if (!(movedHeld && movedHeld.inert && movedHeld.marked)) bad.push(`the bar moved the window and the wallet's page was not held: ${JSON.stringify(movedHeld)}`);
    if (!(stillHeld && stillHeld.inert)) bad.push(`the wallet's page was no longer held when the walk's Enter and Space had been pressed (${JSON.stringify(stillHeld)}): they showed nothing`);
    if (keptAt !== "the window's title bar") bad.push(`when the bar moved the window the keyboard was on ${keptAt}, not on the window's title bar`);
    if (!keysNow || keysNow.length) bad.push(`Enter and Space in that moment gave the wallet's page ${JSON.stringify(keysNow)}`);
    // (And when that moment is over the keyboard is the wallet's page's again, on no button of it. Looked at where
    // the page is still there to be waited for. That the first call still waits is the step's own line, below.)
    let givenBack = "not looked at";
    if (approvals().length === 1 && (await page.locator("#ask").isVisible())) {
        await pageOn(page, T);
        givenBack = await keyboardIn();
        if (givenBack !== "page:body") bad.push(`when the moment after the bar's move was over the keyboard stood on ${givenBack}, not on the wallet's page (and no button of it)`);
    }
    check(!bad.length, bad.join("; "));
    const second = await also();
    check(!second.ok && /needs-user: tokens [0-9a-f]{32}/.test(second.error), `the second call, made while the window was up: ${JSON.stringify(second)}`);
    const now = approvals();
    check(now.length === 1 && now[0] === first[0] && (await page.locator("#ask-body iframe").count()) === 1, `after the second request the approval pages up are: ${now.join(", ")} (the first was ${first[0]})`);
    check((await frameOf(page, SHOP).evaluate(() => window.bought)) === undefined, "the first call was answered when the second was refused");
    // THE BAR IS THE DOCK'S OWN, names the app WHOSE PAGE ASKED (not the wallet), and is over the dimmed part: it
    // takes a press while the window is up.
    await page.waitForSelector("#block-offer", { timeout: T });
    const said = await offerText();
    check(said.startsWith(OFFER) && !/@tokens/.test(said), `the bar says: ${said}`);
    check(JSON.stringify(await page.evaluate(() => window.__home.offer)) === JSON.stringify({ askerApp: SHOP }), `the dock offers to block ${JSON.stringify(await page.evaluate(() => window.__home.offer))}`);
    await shot("5-block-offer");
    await page.click('#bar [data-do="block-no"]');
    check((await offerText()) === "" && (await page.locator("#ask").isVisible()) && approvals().length === 1, "after \"Not now\" on the bar: the bar is still there, or the window is not");
    check(JSON.stringify(await blockedNow()) === "{}", `"Not now" blocked something: ${JSON.stringify(await blockedNow())}`);
    await declineIt();
    check(pushes.length === from, `pushed ${pushes.length - from}`);
    return `the second call: ${second.error.slice(0, 60)}; the bar: "${said}"; the keyboard: ${given} when the window's moment was over, one Tab on the wallet's "${stoodOn.slice(5)}", on ${keptAt} while the bar's move held the page (Enter and Space gave the page ${JSON.stringify(keysNow)}), and ${givenBack} after`;
});

// A BLOCKED APP'S REQUEST SHOWS NOTHING, at once or later: watched from before the call until after its answer.
const watch = async (memo) => {
    await page.evaluate(() => {
        window.__sawAsk = 0;
        window.__askWatch = new MutationObserver(() => { if (!document.getElementById("ask").hidden || document.querySelector("#ask-body iframe") || document.getElementById("block-offer")) window.__sawAsk++; });
        window.__askWatch.observe(document.body, { subtree: true, childList: true, attributes: true });
    });
    await startBuying(memo);
    // (Until the call is answered, or something is shown: a window that came up is said, not waited out.)
    let answer;
    for (const end = Date.now() + T; Date.now() < end; ) {
        answer = await frameOf(page, SHOP).evaluate(() => window.bought);
        if (answer || (await page.evaluate(() => window.__sawAsk)) > 0) break;
        await page.waitForTimeout(100);
    }
    await page.waitForTimeout(500);
    const saw = await page.evaluate(() => { window.__askWatch.disconnect(); return window.__sawAsk; });
    return { answer: answer ?? { ok: false, error: "not answered" }, saw, frames: approvals() };
};

await step(p, `BLOCK: the app asks again under two seconds after its last request was decided; its window comes up AND the bar offers the block; on Block the window comes down undecided and the setting names ${SHOP} (the asking app) and not the wallet; its next request shows NOTHING and is refused at once; one transaction, the account's settings file`, async () => {
    const from = pushes.length;
    await page.evaluate(() => (window.__sameLoad = true));
    await startBuying("block: asked again at once");
    await windowUp();
    await page.waitForSelector("#block-offer", { timeout: T });
    check((await offerText()).startsWith(OFFER), `the bar says: ${await offerText()}`);
    await page.click('#bar [data-do="block-yes"]');
    const closed = await bought();
    check(!closed.ok && /needs-user: tokens [0-9a-f]{32}/.test(closed.error), `the call whose window was up when the app was blocked: ${JSON.stringify(closed)}`);
    check(!(await page.locator("#ask").isVisible()) && approvals().length === 0 && (await offerText()) === "", "after Block the window, its page or the bar is still there");
    check(JSON.stringify(await blockedNow()) === JSON.stringify({ [SHOP]: false }), `the account's setting after Block: ${JSON.stringify(await blockedNow())}`);
    await page.waitForTimeout(QUIET);
    const later = await watch("block: blocked, asked later");
    check(!later.answer.ok && /needs-user: tokens [0-9a-f]{32}/.test(later.answer.error) && later.saw === 0 && later.frames.length === 0, `a blocked app asked: ${JSON.stringify(later)}`);
    // ONE TRANSACTION, AND IT IS THE ACCOUNT'S SETTINGS FILE (the person pressed Block: the setting is written to
    // their files as every setting of the dock's is). No payment: nothing of the shop's or the wallet's.
    for (const end = Date.now() + 10000; pushes.length === from && Date.now() < end; ) await page.waitForTimeout(200);
    check(pushes.length === from + 1, `${pushes.length - from} transaction(s) were pushed (one is due: the settings file)`);
    return `blocked: ${JSON.stringify(await blockedNow())}; its call: ${later.answer.error.slice(0, 60)}`;
});

await step(p, `ALLOW AGAIN, in the account's panel: the row names @${SHOP} and says its approval requests are blocked; one press and the row is gone, and the app's NEXT request brings the wallet's page up, in the SAME load of the dock's page in which it was blocked`, async () => {
    // (The mark was put on the dock's page before the app was blocked: block, allow and the request are one load.)
    // (Settings is the dock's own page: the app that was in front is under it, loaded, and Back returns to it.)
    await openSettingsAt(page, "apps");
    const row = page.locator(`#settings [data-do="asks-allow"][data-app="${SHOP}"]`);
    await row.waitFor({ timeout: T });
    const text = (await row.innerText()).replace(/\s+/g, " ");
    check(text.includes(SHOP_SAID) && text.includes("Approval requests: blocked") && text.includes("Allow again"), `the row says: ${text}`);
    check((await page.locator('#settings [data-do="asks-allow"]').count()) === 1, "more than one app is shown as blocked");
    await shot("6-blocked-row");
    await row.click();
    await page.waitForFunction((shop) => !document.querySelector(`#settings [data-do="asks-allow"][data-app="${shop}"]`), SHOP, { timeout: T });
    check(JSON.stringify(await blockedNow()) === "{}", `after "Allow again" the setting is ${JSON.stringify(await blockedNow())}`);
    await leaveSettings(page);
    await startBuying("allowed again");
    await windowUp();
    check((await page.evaluate(() => window.__sameLoad)) === true, "the dock's page was loaded again before the app could ask");
    check((await offerText()) === "", `the first request after "Allow again" is offered a block: ${await offerText()}`);
    await declineIt();
    return text;
});

await step(p, `A BLOCK IS KEPT WITH THE ACCOUNT'S SETTINGS AND DOES NOT OUTLIVE THE APP'S REMOVAL: ${SHOP} is blocked again and the dock loaded anew still shows nothing for it; then it leaves the account's list (the chain's pre-added list, here) and the dock reads its list: the setting no longer names it; put back, its request brings the wallet's page up`, async () => {
    await startBuying("removal: asked again at once");
    await windowUp();
    await page.waitForSelector("#block-offer", { timeout: T });
    const start = pushes.length;
    await page.click('#bar [data-do="block-yes"]');
    await bought();
    check(JSON.stringify(await blockedNow()) === JSON.stringify({ [SHOP]: false }), `blocked again: ${JSON.stringify(await blockedNow())}`);
    // (The person's press on Block wrote the settings file: one transaction, waited for so that it is not counted below.)
    for (const end = Date.now() + 15000; pushes.length === start && Date.now() < end; ) await page.waitForTimeout(200);
    await page.waitForTimeout(1500);
    check(pushes.length === start + 1, `Block pushed ${pushes.length - start} transaction(s)`);
    // KEPT WITH THE ACCOUNT'S SETTINGS: the dock loaded anew still has it, and still shows nothing.
    await harnessIn(SHOP);
    await page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
    check(JSON.stringify(await blockedNow()) === JSON.stringify({ [SHOP]: false }), `loaded anew, the setting is ${JSON.stringify(await blockedNow())}`);
    const anew = await watch("block: blocked, the dock loaded anew");
    check(!anew.answer.ok && /needs-user: tokens [0-9a-f]{32}/.test(anew.answer.error) && anew.saw === 0 && anew.frames.length === 0, `loaded anew, a blocked app asked: ${JSON.stringify(anew)}`);
    const list = await page.evaluate(async () => {
        const r = await fetch("/proxy/appstore/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ preAdded }", cache: "no-store" });
        return (await r.json()).data.preAdded;
    });
    check(list.includes(SHOP), `the pre-added list is ${JSON.stringify(list)}`);
    setPreAdded(list.filter((app) => app !== SHOP));
    try {
        await reloadHome(p, A);
        check(!(await seen(page)).apps.includes(SHOP), `${SHOP} is still one of ${A}'s apps`);
        await page.waitForFunction(() => Object.keys(window.__home.asks).length === 0, null, { timeout: 5000 }).catch(() => undefined);
        check(JSON.stringify(await blockedNow()) === "{}", `with ${SHOP} gone from the account's list the dock still holds ${JSON.stringify(await blockedNow())} blocked`);
        // DROPPING IT SIGNED NOTHING: the person pressed nothing, so no transaction is theirs to sign. (The account's
        // settings file still names the app; the drop is this device's until a write the person causes.)
        await page.waitForTimeout(3000);
        check(pushes.length === start + 1, `${pushes.length - start - 1} transaction(s) were signed with no press, when ${SHOP} left the account's list`);
        check(JSON.stringify(await blockedStored()) === JSON.stringify({ [SHOP]: false }), `the settings record, with nothing written: ${JSON.stringify(await blockedStored())}`);
    } finally {
        setPreAdded(list);
    }
    await harnessIn(SHOP);
    await page.waitForFunction((shop) => window.__home.store.read === true && window.__home.store.apps.includes(shop), SHOP, { timeout: T });
    // (Loaded anew with the app back in the list: the drop was kept on this device, not only in the page that saw it gone.)
    check(JSON.stringify(await blockedNow()) === "{}", `with ${SHOP} back and the dock loaded anew, the dock holds ${JSON.stringify(await blockedNow())} blocked`);
    // (The frame the dock made for the harness's address is the app's, in front: its request is one for the app in front.)
    await pressApp(page, "tokens");
    await page.waitForFunction(() => window.__home.active === "tokens" && window.__home.frames.includes("tokens"), null, { timeout: T });
    await pressApp(page, SHOP);
    await page.waitForFunction((shop) => window.__home.active === shop, SHOP, { timeout: T });
    await startBuying("removal: back, and asks");
    await windowUp();
    await declineIt();
    check(pushes.length === start + 1, `${pushes.length - start - 1} transaction(s) were signed with no press by now`);
    // THE DROP RIDES THE NEXT SETTINGS WRITE THE PERSON CAUSES: they choose Dark, ONE transaction, and the record no
    // longer names the app. (Then Auto again, as the walk found it.)
    await openSettingsAt(page, "general");
    await page.click('#settings [data-do="look-dark"]');
    for (const end = Date.now() + 15000; pushes.length === start + 1 && Date.now() < end; ) await page.waitForTimeout(200);
    await page.waitForTimeout(1500);
    check(pushes.length === start + 2, `choosing Dark pushed ${pushes.length - start - 1} transaction(s)`);
    check(JSON.stringify(await blockedStored()) === "{}" && JSON.stringify(await blockedNow()) === "{}", `after a settings write of the person's own the record still names ${JSON.stringify(await blockedStored())}`);
    await page.click('#settings [data-do="look-auto"]');
    for (const end = Date.now() + 15000; pushes.length === start + 2 && Date.now() < end; ) await page.waitForTimeout(200);
    await leaveSettings(page);
    return "the block went with the app, and nothing was signed for it";
});

await step(p, "a WINDOW of another network: the app asks, the dock asks the person in its own bar naming the host, nothing opens before Open; the window is told which app asks, messages pass both ways, and it cannot send the dock's tab away", async () => {
    const f = frameOf(page, SHOP);
    const before = tops().length;
    await f.evaluate((to) => {
        window.other = undefined;
        window.lib.dock.window(to).then(
            (w) => {
                window.other = w;
                w.onMessage((data) => window.heard.push(data));
            },
            (e) => (window.otherRefused = String(e.message)),
        );
    }, `${OTHER}/embed`);
    await page.waitForSelector("#bar:not([hidden])", { timeout: T });
    const said = (await page.locator("#bar").innerText()).replace(/\s+/g, " ");
    check(said.includes("bridge.other-network.example") && /wants to open/.test(said), `the dock's bar says: ${said}`);
    check(context.pages().length === 1, "a window was opened before the person pressed Open");
    const [opened] = await Promise.all([context.waitForEvent("page", { timeout: T }), page.click('#bar [data-do="outside-open"]')]);
    await f.waitForFunction(() => !!window.other && window.heard.some((m) => m?.hello), null, { timeout: T });
    const hello = (await f.evaluate(() => window.heard)).find((m) => m.hello);
    // What that window could see and do of the page that opened it.
    check(hello.seen.hasOpener && hello.seen.openerIsItsTop === false, `its opener: ${JSON.stringify(hello.seen)}`);
    check(hello.seen.sentTheTabAway === "SecurityError" && new URL(page.url()).host === `home.${root}` && tops().length === before, `it tried to send the dock's tab away: ${hello.seen.sentTheTabAway}; the tab is at ${page.url()}`);
    await f.evaluate(() => window.other.post({ ask: "would you take 5 psi?" }));
    await f.waitForFunction(() => window.heard.some((m) => m?.echo?.ask), null, { timeout: T });
    const heard = await f.evaluate(() => window.heard);
    const answer = heard.find((m) => m.echo?.ask);
    check(answer.echo.ask === "would you take 5 psi?" && answer.from === HOME, `the window heard the app's message from ${answer.from}: ${JSON.stringify(answer)}`);
    // The first thing it was told, in answer to its hello, is the dock's own word on which app asks.
    const first = heard.find((m) => m.echo);
    check(first.echo.dock === 1 && first.echo.type === "from" && first.echo.app === SHOP && first.from === HOME, `what the window was told first: ${JSON.stringify(first)}`);
    // Another app's page cannot post into it: the wallet's frame asks, and nothing reaches the window.
    await frameOf(page, "tokens")?.evaluate(() => window.parent.postMessage({ dock: 1, type: "window-post", id: 1, data: { intruder: true } }, "*")).catch(() => undefined);
    await page.waitForTimeout(500);
    check(!(await f.evaluate(() => window.heard)).some((m) => m.echo?.intruder), "another app's page posted into the window");
    await shot("5-other-network");
    // WHILE IT IS OPEN the dock says so in its own header, and nothing of the dock's lies over the app's page.
    const note = (await page.locator("#win").innerText()).replace(/\s+/g, " ");
    check(/bridge\.other-network\.example is open in another window/.test(note), `while it is open the dock's header says: ${note}`);
    check(!(await page.locator("#bar").isVisible()), "the dock's bar still lies over the app's page while the window is open");
    const over = await page.evaluate(() => {
        const win = document.getElementById("win").getBoundingClientRect();
        const stage = document.getElementById("stage").getBoundingClientRect();
        return win.bottom <= stage.top + 1;
    });
    check(over, "the note of the open window reaches into the app's area");
    // Closed from the dock: the window closes and the app is told.
    await page.click('#win [data-do="outside-close"]');
    await f.evaluate(() => window.other.closed);
    await opened.waitForEvent("close", { timeout: 5000 }).catch(() => undefined);
    check(opened.isClosed(), "the window is still open");
    // An address of THIS network is not opened this way.
    const refused = await f.evaluate((to) => window.lib.dock.window(to).then(() => "opened", (e) => String(e.message)), `${originOf("tokens")}/`);
    check(refused === "not an address of another network", `asked for an app of this network: ${refused}`);
    return `the bar: "${said}"; the window's opener is not the dock's page, and its try at sending the tab away gave ${hello.seen.sentTheTabAway}`;
});

await step(p, "the Terminal, from the dock: every app's text screen in a page, through the dock's one supervisor like any app; the wallet's screen opens in it and shows the account's psi", async () => {
    const asked = await open("cli", () => window.__cli?.ready === true);
    const disagreed = p.log.filter((l) => /do not agree on who is signed in/.test(l));
    check(disagreed.length === 0, `the terminal's page said: ${disagreed.join(" | ")}`);
    const f = frameOf(page, "cli");
    const screen = () => f.evaluate(() => window.__cli?.text() ?? "");
    const until = async (ok, why) => {
        const end = Date.now() + T;
        for (;;) {
            const text = await screen().catch(() => "");
            if (ok(text)) return text;
            if (Date.now() > end) throw new Error(`the terminal does not show ${why}:\n${text}`);
            await page.waitForTimeout(150);
        }
    };
    const landing = await until((t) => t.split("\n")[0].includes(A) && /Wallet/.test(t), "its landing screen as this account");
    // The wallet's card: its number is the key that opens it.
    const card = /(\d)\s+Wallet/.exec(landing)?.[1];
    check(card, `no card for the wallet on the landing screen:\n${landing}`);
    await f.locator("#terminal").click();
    await page.keyboard.press(card);
    const wallet = await until((t) => t.split("\n")[0].includes("clpsi  tokens") && /psi\s+\d+\.\d{4}/.test(t), "the wallet's screen with the psi balance");
    const line = wallet.split("\n").find((l) => /psi\s+\d+\.\d{4}/.test(l)).trim().replace(/\s+/g, " ");
    check(new URL(page.url()).host === `home.${root}` && (await dockState(page)).active === "cli", "the terminal is not in front in the dock");
    // WHOSE SUPERVISOR: the dock's one. The terminal's page makes no frame of the supervisor's host of its own; the
    // dock carries its channels, marked as the terminal page's, and the dock's page still holds exactly one such frame.
    const own = page.frames().filter((x) => x.parentFrame() === f).map((x) => `${new URL(x.url() || "about:blank").host.split(".")[0]}${new URL(x.url() || "about:blank").pathname}`);
    check(!own.some((x) => x.startsWith("supervisor")), `the terminal's page made frames of its own: ${own.join(", ")}`);
    const docks = page.frames().filter((x) => x.parentFrame() === page.mainFrame() && new URL(x.url() || "about:blank").host === `supervisor.${root}`);
    check(docks.length === 1 && new URL(docks[0].url()).pathname === "/host.html", `the dock's page holds ${docks.length} frames of the supervisor's host`);
    // The Terminal is listed, so the bar shows its listing's icon beside the app's name, in place of the letter (a page's own icon is used only for an app that is not listed).
    // (The faults: the bar showing no icon, or another app's listing icon, for a listed app.)
    await page.waitForSelector("#here img.mark.icon", { timeout: T });
    const icon = await page.locator("#here img.mark.icon").getAttribute("src");
    // (Held on the path and query, whether the address is written from the root or in full.)
    const iconAt = /^https?:\/\//.test(icon ?? "") ? `${new URL(icon).pathname}${new URL(icon).search}` : (icon ?? "");
    check(/^\/proxy\/appstore\/listing\/cli\/icon\?v=[A-Za-z0-9]+$/.test(iconAt), `the bar shows ${String(icon).slice(0, 40)} for the Terminal`);
    await shot("6-terminal");
    return `${asked}; the wallet's screen: "${line}"; the terminal's page has no supervisor frame of its own`;
});

await step(p, "ON AN APP'S OWN HOST (not in the dock): the same request is refused with a hop, the page shows the wallet's sentence and ONE button, the press takes the tab to the wallet's approval page, and after Approve the person is back and the same call is paid", async () => {
    if (PARTITIONED)
        return "NOT RUN in this mode: on pages of their own the request the wallet's plugin recorded under the asking app's page is not in the store the wallet's own page sees (gofractally/psibase#2376); the dock is the path there";
    const tab = await context.newPage();
    const q = { page: tab, log: [], navigations: [] };
    tab.on("console", (m) => q.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    try {
        // The asking app is opened as the account at its own address, as any app is (the network's own round).
        await tab.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "account", app: SHOP, path: HARNESS })}`);
        const atShop = async () => new URL(tab.url()).host === `${SHOP}.${root}` && new URL(tab.url()).pathname === HARNESS && (await tab.evaluate(() => window.ready === true).catch(() => false));
        await carryOn(q, A, atShop, 90000);
        const state = await tab.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
        check(state.status === "live" && state.user === A, `the asking app's plugin, at its own address, is ${JSON.stringify(state)}`);
        const back = `${HARNESS}?from=approve`;
        const from = pushes.length;
        // What a page does with the library (DOCK-APPS.md, section 5): the call, `needsUser`, the sentence and one button.
        const need = await tab.evaluate(async (args) => {
            try {
                return { paid: await window.plugin.call("shop_buy", args) };
            } catch (e) {
                const need = window.lib.needsUser(e);
                if (!need) return { raw: String(e?.message ?? e), needs: e?.needs ?? null };
                window.need = need;
                const button = document.createElement("button");
                button.id = "decide";
                button.textContent = "Decide in your wallet";
                button.onclick = () => window.plugin.proceed(window.need);
                document.body.append(document.createTextNode(need.sentence), button);
                return { app: need.app, sentence: need.sentence, hop: need.hop };
            }
        }, { ...buy("own host"), back });
        check(need.app === "tokens" && /^[0-9a-f]{32}$/.test(need.hop ?? "") && need.sentence, `the refusal gave no hop: ${JSON.stringify(need)}`);
        check(!/needs-user|[0-9a-f]{32}/.test(need.sentence) && need.sentence.includes("0.2500"), `the sentence a person is shown: ${need.sentence}`);
        check(new URL(tab.url()).host === `${SHOP}.${root}` && pushes.length === from, "the page left, or something was pushed, before the person pressed");
        // The press: the supervisor says where to go, and the library goes there.
        await Promise.all([tab.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/approve.html", { timeout: T }), tab.click("#decide")]);
        const at = new URL(tab.url());
        check(/^[0-9a-f]{32}$/.test(at.searchParams.get("request") ?? "") && at.searchParams.get("user") === A && [...at.searchParams.keys()].length === 2, `the wallet's approval page was opened at ${tab.url()}`);
        check(at.searchParams.get("request") !== need.hop, "the hop the page held is the request's id");
        await tab.getByTestId("approve-yes").waitFor({ timeout: T });
        await tab.waitForTimeout(1500);
        await Promise.all([tab.waitForURL((u) => u.host === `${SHOP}.${root}` && u.pathname === HARNESS && u.search === "?from=approve", { timeout: T }), tab.getByTestId("approve-yes").click()]);
        await tab.waitForFunction(() => window.ready === true, null, { timeout: T });
        // Back at the asking app: the same call, asked again, is paid: one transaction.
        const again = await tab.evaluate((args) => window.plugin.call("shop_buy", args).then((value) => ({ ok: true, value }), (e) => ({ ok: false, error: String(e?.message ?? e) })), { ...buy("own host"), back });
        check(again.ok && String(again.value).startsWith("paid") && pushes.length === from + 1, `asked again: ${JSON.stringify(again)}; pushed ${pushes.length - from}`);
        return `the page was shown "${need.sentence.slice(0, 80)}" and one button; the press led to ${at.host}${at.pathname}; back at the asking app the same call answered ${JSON.stringify(again.value)}`;
    } finally {
        await tab.close().catch(() => undefined);
    }
    // (In a tab of its own, closed above: red, it does not end the walk.)
}, false);

await step(p, "a browser that does not say where a request comes from: the app's host refuses the dock, and the dock says so in plain words with NO link to the app's own host, what it knows of the cause behind 'Details', and one press, 'Try again'; once what refused it is gone, that press brings the app up", async () => {
    // WHAT THE NODE DOES with a frame's document asked for by a page of this network that does not say which page:
    // asked here directly, with the browser's own labels for such a request and no Referer; and with the dock's
    // Referer, for comparison.
    const files = originOf("ipfs");
    const asFrame = { "sec-fetch-site": "same-site", "sec-fetch-mode": "navigate", "sec-fetch-dest": "iframe" };
    const unsaid = await context.request.get(`${files}/`, { headers: asFrame, maxRedirects: 0 });
    const said = await context.request.get(`${files}/`, { headers: { ...asFrame, referer: `${HOME}/` }, maxRedirects: 0 });
    check(unsaid.status() === 403 && (await unsaid.text()).includes("a page may not ask another app's host"), `with no Referer the node answered ${unsaid.status()}`);
    check(said.status() !== 403, `with the dock's Referer the node answered ${said.status()}`);
    // IN THE BROWSER the same answer is given to the Files app's frame here (a browser does not let a test take
    // one header off a request it makes, so the node's own refusal, as just read, is what the frame is answered).
    const refusal = { status: unsaid.status(), contentType: "application/json", body: await unsaid.text() };
    let stripped = 0;
    await context.route(`${files}/**`, (route) => {
        const request = route.request();
        if (!request.isNavigationRequest() || request.frame().parentFrame() === null) return route.continue();
        stripped++;
        return route.fulfill(refusal);
    });
    await pressApp(page, "ipfs");
    const note = page.locator("#note:not([hidden])");
    await note.waitFor({ timeout: T });
    // The app's page did not come up in its frame, and the dock says so.
    await page.waitForFunction(() => /cannot open inside this page/.test(document.getElementById("note")?.textContent ?? ""), null, { timeout: T });
    const words = (await note.innerText()).replace(/\s+/g, " ");
    // (This browser does say who asks for the dock's own small frame, so the dock cannot know the request was stripped
    // on the way: it says the app cannot open here, and does not blame the browser. The browser's own sentence is
    // for one that says nothing anywhere: desk.test.ts.)
    check(words.includes("Files cannot open inside this page."), `the dock says: ${words}`);
    // NO LINK AT ALL, to the app's own host or anywhere: an app the dock lists opens in the dock or not at all.
    check((await note.locator("a").count()) === 0 && (await page.locator(`a[href^="${files}"]`).count()) === 0, `the note links somewhere: ${await note.evaluate((n) => n.innerHTML)}`);
    // THE MAIN LINE HAS NO PLUMBING: what the dock knows of the cause is behind "Details", closed until pressed.
    const details = note.locator("details");
    check(!(await details.evaluate((d) => d.open)) && !/frame|announce/.test(words), `the cause is on the main line: ${words}`);
    await details.locator("summary").click();
    const cause = (await details.innerText()).replace(/\s+/g, " ");
    check(/The frame finished loading, and the page in it did not announce itself to Home within [\d.]+ seconds\. Home cannot see into another site's frame/.test(cause), `Details says: ${cause}`);
    const tryAgain = note.locator("button", { hasText: "Try again" });
    check((await note.locator("button").count()) === 1 && (await tryAgain.isVisible()), "the note's one press is not \"Try again\"");
    check(stripped > 0, "the frame's document was never asked for");
    const refused = await frameOf(page, "ipfs")?.evaluate(() => document.body?.innerText ?? "").catch(() => "");
    await context.unroute(`${files}/**`);
    await shot("7-no-referer");
    // "TRY AGAIN" IS THE SECOND TRY. What refused it is gone (it was this walk's own doing): the dock makes the
    // frame anew, Files comes up in it, and the note is gone. The dock's page was not loaded again.
    const loadsBefore = tops().length;
    await tryAgain.click();
    let again = "";
    for (const end = Date.now() + T; !/Your files/.test(again); ) {
        if (Date.now() > end) throw new Error(`pressed again, Files did not come up: the dock says "${(await note.innerText().catch(() => "")).replace(/\s+/g, " ")}"; its frame holds "${again.slice(0, 120)}"`);
        await page.waitForTimeout(200);
        again = (await frameOf(page, "ipfs")?.evaluate(() => document.body?.innerText ?? "").catch(() => "")) ?? "";
    }
    check(!(await note.isVisible()) && !(await page.evaluate(() => window.__home.silent.includes("ipfs"))), "Files is up and the dock's note is still over it");
    check(tops().slice(loadsBefore).every((url) => new URL(url).host === `home.${root}`), "the tab left the dock for the second try");
    return `the node: 403 with no Referer, ${said.status()} with the dock's; the dock: "${words}"; the frame held the node's refusal: ${String(refused).slice(0, 90)}; 'Try again' pressed, Files came up`;
});

// EVERY APP OF THE DOCK'S LIST, one by one, as a person opens it: after its one round its page is in its frame,
// its own host says it is this account, and it shows its first screen. (The Wallet, the Terminal and the asking app
// are walked above.) An app that does not come up framed fails here.
const LISTED = [
    { app: "ipfs", name: "Files", shows: /Your files/ },
    { app: "contacts", name: "Contacts", shows: /Add a contact/ },
    { app: "profiles", name: "Profile", shows: /Display name/ },
    { app: "vserver", name: "Resources", shows: /fuel|disk|Resources/i },
    // Favor still uses the older supervisor in a frame of its own: where frames' storage is kept apart it comes up but
    // not signed in (it has no client plugin to be moved to yet). Said, not failed, in that mode only.
    // OPENING FAVOR ASKS NOTHING. (This account came by a host's sign-up: it has nobody in Favor to show. The press
    // that brings Profile's own question up over Favor is walked by an account a PERSON invited, in the last step.)
    { app: "favor", name: "Favor", shows: /Extend good will/, legacy: true },
];
// FAVOR WOULD SHOW PEOPLE'S NAMES AND PICTURES, which are Profile's to give and need the person's yes: the people are
// there by account name, with a line that offers the names. The person's press on that line is what brings Profile's
// own question up, which the dock puts on top naming both.
const FAVOR_ASKS = { press: '[data-testid="profiles-show"]', owner: "profiles", says: '@favor wants to act through @profiles ("Profile")', why: "@profiles's own page" };
for (const each of LISTED)
    await step(p, `${each.name}, from the dock: its page comes up in its frame as ${A} and shows its first screen`, async () => {
        let asked;
        try {
            asked = await open(each.app, () => (document.body?.innerText ?? "").trim().length > 40);
        } catch (e) {
            throw new Error(`${e.message}; the dock: ${(await page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}; ${p.log.filter((l) => /Content Security|frame-ancestors|pageerror/.test(l)).slice(-2).join(" | ")}`);
        }
        const f = frameOf(page, each.app);
        const end = Date.now() + T;
        let text = "";
        while (!each.shows.test(text)) {
            if (Date.now() > end) {
                if (each.legacy && PARTITIONED) return `${asked}; up, NOT SIGNED IN in this mode (the older supervisor in a frame of its own): "${text.slice(0, 80)}"`;
                throw new Error(`its first screen does not show: "${text.slice(0, 200)}"`);
            }
            await page.waitForTimeout(200);
            text = (await f.evaluate(() => document.body?.innerText ?? "").catch(() => "")).replace(/\s+/g, " ");
        }
        const named = await page.locator("#here b").innerText();
        check(named === each.name, `the bar names it "${named}"`);
        check(!(await page.locator("#note:not([hidden])").isVisible()), "the dock's note is still over it");
        // WHAT COMES UP ON TOP OF IT, UNASKED: NOTHING, for every app: a question appears when the person does
        // something that needs it, not when a page opens. (Looked at for longer than a question took to come.)
        const question = page.locator("#ask:not([hidden])");
        await question.waitFor({ timeout: 4000 }).catch(() => undefined);
        const unasked = (await question.isVisible()) ? (await page.locator("#ask > header").innerText()).replace(/\s+/g, " ") : "";
        check(!unasked, `a question came up over it, unasked: ${unasked}`);
        check(new URL(page.url()).host === `home.${root}` && (await dockState(page)).active === each.app, "it is not in front in the dock");
        return `${asked}; "${text.slice(0, 70)}"`;
    }, false);

// SWITCHING ACCOUNTS. A second account of the same person in the SAME browser. When the dock's account changes,
// every app's frame goes with it: none goes on showing or acting as the account that was left. THE SECOND ACCOUNT IS
// NEW, so it arrives in a welcome of its own, and leaves it the other way: by going somewhere itself.
const C = readableName("dm");
const toAccounts = () => page.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "account", app: "home", path: "/", asked: "1" })}`);
const noTrace = async (of, where) => {
    for (const f of page.frames().filter((x) => x.parentFrame() === page.mainFrame())) {
        const text = await f.evaluate(() => document.body?.innerText ?? "").catch(() => "");
        check(!text.includes(of), `${where}: a frame of ${new URL(f.url() || "about:blank").host} still shows ${of}`);
    }
};
/** Who the wallet's plugin acts as, asked in the wallet's frame through the dock's one supervisor. */
const walletUser = async (who) => {
    const f = await harnessIn("tokens", who);
    return (await f.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }))).user;
};
const walletUp = () => !!document.querySelector('[data-testid="token-row"]');
await step(p, `a second account (${C}) made in the same browser ARRIVES IN A WELCOME OF ITS OWN: Profile's welcome page greets ${C}, and it is the only frame (none of ${A}'s); ${C} leaves it by the bar's Home and it is over; the Wallet then opens as ${C} and shows nothing of ${A}`, async () => {
    // As A: the wallet and Files are open.
    await reloadHome(p, A, "/@tokens/");
    await open("tokens", walletUp);
    await open("ipfs", () => /Your files/.test(document.body?.innerText ?? ""));
    check((await dockState(page)).frames.length >= 2, "the two apps are not both loaded");
    await toAccounts();
    // (The accounts page's own "New account" button, for a browser that already knows somebody's accounts.)
    await page.locator('button[data-signup="provider"]').first().click({ timeout: T });
    p.arrived = undefined;
    const navigated = p.navigations.length;
    const did = await carryOn(p, C, async () => p.arrived !== undefined && (await atHome(C)()), 120000);
    await page.waitForFunction(() => !!window.__home?.welcome?.step && window.__home.frames.length > 0, null, { timeout: T });
    let s = await seen(page);
    check(s.account === C && s.me.startsWith(`Your account: ${C}`), `the dock is ${s.account}'s and the bar says "${s.me}"`);
    check(s.welcome?.step?.app === "profiles" && s.welcome.at === 0 && s.active === "profiles", `the second account's welcome: ${JSON.stringify(s.welcome)}; in front: ${s.active}`);
    // EVERY FRAME IN THE STAGE: the one page of the welcome. The first account's Wallet and Files are gone.
    check(s.frames.join() === "profiles" && s.staged.length === 1 && s.staged[0] === `${originOf("profiles")}/welcome.html`, `in the stage after the switch: ${JSON.stringify({ frames: s.frames, staged: s.staged })}`);
    // (The page writes the name once its plugin has said who the account is: waited for, then read.)
    const greeting = await framed(page, "profiles");
    await greeting.waitForFunction(() => /,/.test(document.getElementById("title")?.textContent ?? ""), null, { timeout: 20000 }).catch(() => undefined);
    const title = await greeting.locator("#title").innerText();
    check(title === `Welcome, ${C}`, `the welcome greets: ${title}`);
    await noTrace(A, "in the second account's welcome");
    // (The first account's desk on this device is not given a welcome by it.)
    check(!("welcome" in keptOf(s, A)), `this device now keeps a welcome for ${A}: ${JSON.stringify(keptOf(s, A))}`);
    // LEFT BY GOING SOMEWHERE: the bar's Home. The itinerary is over and its page is taken away.
    await pressHome(page);
    s = await seen(page);
    noWelcome(s, C, "after the bar's Home");
    landed(s, C, "after the bar's Home");
    // ANOTHER ACCOUNT'S INVITE IS NOT THIS ACCOUNT'S WELCOME. ${A}'s invite is real, used, and paid for by the same
    // inviter that paid for ${C}'s: everything an address can say of it is true but that it made ${C}. The dock asks
    // the invite service whether it did (`made`), is told no, and starts nothing.
    // (Where the vault's window sent the tab, from its navigations: `signUp` says why.)
    const own = new URL(p.navigations.slice(navigated).find((n) => n.top && n.url.startsWith(`${HOME}/`) && new URL(n.url).searchParams.has("welcome"))?.url ?? HOME);
    check(own.searchParams.get("welcome") === inviter && own.searchParams.get("invite") !== invite, `${C} arrived at ${own.search}; ${A} at welcome=${inviter}&invite=${invite}`);
    const [answer] = await Promise.all([page.waitForResponse((r) => new URL(r.url()).host === `home.${root}` && new URL(r.url()).pathname === "/proxy/invite/graphql", { timeout: T }), page.goto(`${HOME}/?welcome=${inviter}&invite=${invite}`)]);
    check(answer.status() === 200, `the invite's record was answered ${answer.status()} to the dock`);
    await carryOn(p, C, atHome(C), 60000);
    await page.waitForSelector("#desktop:not([hidden])", { timeout: 10000 }).catch(() => undefined);
    await page.waitForTimeout(2500);
    s = await seen(page);
    noWelcome(s, C, `at ${A}'s arrival address`);
    landed(s, C, `at ${A}'s arrival address`);
    // (And the same address with ${C}'s OWN invite does start one: the address is read, and it is the invite that decides.)
    await page.goto(`${HOME}/?welcome=${inviter}&invite=${own.searchParams.get("invite")}`);
    await carryOn(p, C, atHome(C), 60000);
    await page.waitForFunction(() => !!window.__home?.welcome?.step && window.__home.frames.length > 0, null, { timeout: 20000 }).catch(() => undefined);
    s = await seen(page);
    check(s.welcome?.step?.app === "profiles" && s.welcome.inviter === "", `at its own arrival address again ${C}'s dock has: ${JSON.stringify(s.welcome)}`);
    await pressHome(page);
    s = await seen(page);
    noWelcome(s, C, "after the bar's Home, the second time");
    // (This sign-up began at the dock's own accounts page, and its arrival says so: `next=home/`.)
    check([...own.searchParams.keys()].join() === "welcome,invite,next" && own.searchParams.get("next") === "home/", `${C}'s sign-up began at the dock's accounts page and ended at ${own.pathname}${own.search}`);
    // The wallet: C's, with nothing asked.
    const asked = await openFor(p, C, "tokens", walletUp);
    await noTrace(A, "with the wallet open as the second account");
    const user = await walletUser(C);
    check(user === C, `the wallet's plugin acts as ${user}`);
    await noTrace(A, "after the wallet's plugin answered");
    s = await seen(page);
    check(s.account === C && s.active === "tokens", `the dock: ${JSON.stringify({ account: s.account, active: s.active })}`);
    noWelcome(s, C, "with the wallet open");
    return `${did.join(", ") || "entered"}; "${title}"; left by Home; the wallet: ${asked}, its plugin acts as ${user}`;
}, false);

await step(p, `back to ${A}, who comes by the accounts page and NOT from an invite: no welcome, and no frame of ${C}'s stays; the wallet is ${A}'s again; and signing out leaves no frame at all`, async () => {
    check((await dockState(page)).account === C, "the dock is not the second account's: the step before did not get there");
    await toAccounts();
    await carryOn(p, A, atHome(A), 120000);
    await page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
    // (Looked at for longer than a welcome's first page took to come up.)
    await page.waitForTimeout(2500);
    let s = await seen(page);
    check(s.account === A && s.frames.length === 0 && s.staged.length === 0, `the dock after switching back: ${JSON.stringify({ account: s.account, frames: s.frames, staged: s.staged })}`);
    noWelcome(s, A, `back as ${A}`);
    const asked = await open("tokens", walletUp);
    await noTrace(C, "back as the first account");
    const user = await walletUser(A);
    check(user === A, `the wallet's plugin acts as ${user}`);
    // Signing out, from the account's panel of the bar.
    await page.click("#me");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await page.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
    const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    await carryOn(p, "", out, 60000).catch(async () => check(await out(), `signing out did not end at the dock as nobody: ${page.url()}`));
    await page.waitForSelector("#welcome:not([hidden])", { timeout: T });
    const state = await dockState(page);
    check(state.account === null && state.frames.length === 0 && (await page.locator("#stage iframe").count()) === 0, `after signing out: ${JSON.stringify(state)}`);
    return `${asked}; its plugin acts as ${user}; signed out: no frame, the signed-out page`;
}, false);

// THE OTHER ORDER, by somebody else in a browser of their own: the walk above opens the Wallet first and the Terminal
// after it; here the Terminal is the first app the account opens, and the Wallet the second. AND THE THIRD WAY OUT OF
// A WELCOME: this account opens an app themselves while the welcome's first page is in front (`pressApp`: the bar's
// Home, then the app's icon on the home screen; the network's panel lists only the apps that are open).
const B = readableName("dl");
await step(p, `somebody else (${B}), in the welcome, opens the Terminal from the bar FIRST: the welcome is over and its page gone, the terminal is ${B}'s; the Wallet opens beside it second, and back at the terminal it is still ${B}'s`, async () => {
    const q = await person();
    hearProfilesAskingInvite(q.context);
    const tab = q.page;
    await signUp(q, B);
    await tab.waitForFunction(() => window.__home?.welcome?.step?.app === "profiles" && window.__home.frames.includes("profiles"), null, { timeout: T });
    const asked = await openFor(q, B, "cli", () => window.__cli?.ready === true);
    let s = await seen(tab);
    noWelcome(s, B, "after opening the Terminal from the bar");
    check(s.active === "cli" && !s.frames.includes("profiles") && !frameOf(tab, "profiles"), `the welcome's page stayed behind the Terminal: ${JSON.stringify({ active: s.active, frames: s.frames, staged: s.staged })}`);
    const loads = () => q.navigations.filter((n) => !n.top && new URL(n.url || "about:blank").host === `cli.${root}`).length;
    const screen = () => frameOf(tab, "cli")?.evaluate(() => window.__cli?.text() ?? "").catch(() => "") ?? "";
    const end = Date.now() + T;
    let landing = "";
    // (Its first screen lists the apps by their accounts for somebody who has used none yet: the wallet is "tokens" there.)
    while (!(landing.split("\n")[0].includes(B) && /Your apps/.test(landing) && /\d\s+(Wallet|tokens)/.test(landing))) {
        if (Date.now() > end) {
            await tab.screenshot({ path: `${shots}/fail-terminal-first.png` }).catch(() => {});
            throw new Error(`the terminal does not show its landing screen as ${B}: "${landing.replace(/\s+/g, " ").slice(0, 200)}"; its frame was loaded ${loads()} times; the dock: ${JSON.stringify(await dockState(tab).catch(() => null))}; ${q.log.slice(-8).join(" | ")}`);
        }
        await tab.waitForTimeout(150);
        landing = await screen();
    }
    // The Wallet second. (Where frames' storage is kept apart its own page does not come up yet, as in the step above: said, not failed.)
    let wallet = "the wallet's page is up beside it";
    try {
        await openFor(q, B, "tokens", walletUp);
    } catch (e) {
        if (!PARTITIONED) throw e;
        wallet = "the wallet's own page NOT UP in this mode (as above)";
    }
    const state = await dockState(tab);
    check(state.active === "tokens" && state.open.includes("cli") && state.open.includes("tokens"), `the dock: ${JSON.stringify(state)}`);
    // Back to the Terminal: still this account's, and not started again as anybody else.
    await pressApp(tab, "cli");
    let after = "";
    for (const until = Date.now() + T; !(after.split("\n")[0].includes(B) && /Your apps/.test(after)); ) {
        if (Date.now() > until) throw new Error(`back at the terminal it shows: "${after.replace(/\s+/g, " ").slice(0, 200)}"; the dock: ${JSON.stringify(await dockState(tab).catch(() => null))}`);
        await tab.waitForTimeout(150);
        after = await screen();
    }
    check(!/session is over/.test(after) && !(await tab.locator("#note:not([hidden])").isVisible()), `back at the terminal: ${after.replace(/\s+/g, " ").slice(0, 200)}`);
    const said = q.log.filter((l) => /do not agree on who is signed in/.test(l));
    check(said.length === 0, `the terminal's page said: ${said.join(" | ")}`);
    s = await seen(tab);
    noWelcome(s, B, "at the end");
    await tab.screenshot({ path: `${shots}/8-terminal-first.png` }).catch(() => {});
    await q.context.close();
    return `${asked}; the terminal's first line: ${landing.split("\n")[0].trim().replace(/\s+/g, " ").slice(0, 60)}; ${wallet}`;
}, false);

const D = readableName("dn");
/** The invite D makes, for the step after: its link as the Invite app gave it. */
let madeByD;
await step(p, `${D} signs up at the host: its welcome is Profile's page alone; then AN INVITER'S OWN INVITES, in the Invite app under the dock: ${D} makes an invite, paying on the wallet's own page, and the app lists it as ${D}'s, open, with what it carries, when the dock is loaded anew; and the invite service refuses ${D} the list of ANOTHER inviter's invites (which account an invite made is its inviter's alone to read, gofractally/psibase#2532)`, async () => {
    const q = await person();
    hearProfilesAskingInvite(q.context);
    const tab = q.page;
    await signUp(q, D);
    await saidByAHost(q.context, q.inviteSaid, D);
    // ITS WELCOME FIRST: A HOST'S SIGN-UP, so Profile's page alone (Favor and Contacts are in the dock by now, and
    // have no step). Profile asks who the account is (a name, a picture) and says nothing of the invite.
    const pages = [];
    {
        await tab.waitForFunction(() => window.__home.welcome?.step?.app === "profiles" && window.__home.active === "profiles" && window.__home.frames.includes("profiles"), null, { timeout: T });
        const w = await framed(tab, "profiles");
        await w.locator("#skip").waitFor({ timeout: T });
        const text = (await w.locator("body").innerText()).replace(/\s+/g, " ").trim();
        pages.push(`profiles: "${text.slice(0, 70)}"`);
        await w.waitForFunction(() => /,/.test(document.getElementById("title")?.textContent ?? ""), null, { timeout: 20000 }).catch(() => undefined);
        check((await w.locator("#title").innerText()) === `Welcome, ${D}`, `Profile's welcome page says: ${text.slice(0, 200)}`);
        await asksOnlyWhoYouAre(w, `of ${D}`);
        const mine = (await seen(tab)).apps;
        check(mine.includes("favor") && mine.includes("contacts"), `${D}'s apps have no Favor or no Contacts: ${mine.join(", ")}`);
        await w.locator("#skip").click();
        await tab.waitForFunction(() => !window.__home.welcome && !window.__home.frames.includes("profiles"), null, { timeout: T });
    }
    await tab.waitForSelector("#desktop:not([hidden])", { timeout: T });
    await pressApp(tab, "invite");
    await tab.waitForFunction(() => window.__home.active === "invite" && window.__home.frames.includes("invite"), null, { timeout: T });
    let f = await framed(tab, "invite");
    // (The list is read through the app's plugin, which asks the invite service as the account: `giftInvites(inviter: <the account>)`.)
    await f.locator("#list .empty, #list .row, #list > *").first().waitFor({ timeout: T });
    await f.waitForFunction(() => !/Reading/.test(document.getElementById("list")?.innerText ?? "Reading"), null, { timeout: T });
    const before = (await f.locator("#list").innerText()).replace(/\s+/g, " ").trim();
    check(before === "No invites yet." && !(await f.locator("#banner").isVisible()), `a new account's invites, before it made any: "${before}"; the page's banner: "${await f.locator("#banner").innerText().catch(() => "")}"`);
    await f.locator("#fuel").fill("10");
    await f.locator("#gift").fill("1");
    await f.locator("#create-invite").click();
    // (The payment is the wallet's question, on the wallet's own page in the dock.)
    await tab.waitForSelector("#ask:not([hidden])", { timeout: T });
    await tab.waitForTimeout(1500);
    await pageOn(tab, T);
    const asked = tab.frames().find((x) => x.parentFrame() === tab.mainFrame() && new URL(x.url() || "about:blank").host === `tokens.${root}` && new URL(x.url()).pathname === "/approve.html");
    check(asked, "the page on top is not the wallet's approval page");
    await asked.getByTestId("approve-yes").click();
    await f.locator("#ready:not([hidden]) #link").waitFor({ timeout: T });
    const link = await f.locator("#link").innerText();
    const id = /\/i\/([0-9a-z]+)#/.exec(link)?.[1];
    check(id, `the invite's link: ${link}`);
    madeByD = { link, id };
    // THE DOCK LOADED ANEW: the list is read from the invite service, not from what the page just made.
    await tab.goto(`${HOME}/@invite/`);
    await carryOn(q, D, async () => new URL(tab.url()).host === `home.${root}` && (await tab.evaluate(() => window.__home?.account)) === D, 60000);
    f = await framed(tab, "invite");
    await f.waitForFunction(() => { const t = document.getElementById("list")?.innerText ?? "Reading"; return !/Reading/.test(t) && t.trim() !== ""; }, null, { timeout: T });
    const listed = (await f.locator("#list").innerText()).replace(/\s+/g, " ").trim();
    check(/^OPEN/i.test(listed) && listed.includes("10 psi fuel") && listed.includes("1 psi gift") && !(await f.locator("#banner").isVisible()), `${D}'s own invites under the dock: "${listed}"; the page's banner: "${await f.locator("#banner").innerText().catch(() => "")}"`);
    // ANOTHER INVITER'S LIST IS REFUSED, and so is this one to a request that is nobody's: asked of the invite service
    // through the dock's own host, as the dock's page asks it.
    const others = await tab.evaluate(async (who) => {
        const r = await fetch("/proxy/invite/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ giftInvites(inviter: "${who}") { id state account } }`, cache: "no-store" });
        return { status: r.status, body: (await r.text()).slice(0, 300) };
    }, inviter);
    check(!/"giftInvites":\s*\[/.test(others.body) && /error/i.test(others.body), `${D} asked for ${inviter}'s invites and was answered: ${JSON.stringify(others)}`);
    await tab.screenshot({ path: `${shots}/9-own-invites.png` }).catch(() => {});
    await q.context.close();
    return `the welcome's pages: ${pages.join("; ")}; invite ${id}: "${listed.slice(0, 60)}"; ${inviter}'s list, asked by ${D}: ${others.body.slice(0, 80)}`;
}, false);

// A PERSON'S INVITE, TAKEN: the acceptance page names the person who invites and the favor that comes of it, and the
// welcome it ends in has all three pages, Contacts and Favor about that person. (A host's sign-up has neither: above.)
const E = readableName("do");
await step(p, `A PERSON'S INVITE, TAKEN: a visitor opens the link ${D} made; the invite's page names @${D}, lists the fuel, the gift and "Favor from @${D}", and says nothing of the host; they take it as ${E} and ARRIVE IN THE WELCOME OF ALL THREE PAGES: Profile asks only who they are; Contacts and Favor name @${D}; and in Favor, which now has @${D} to show, the press for names brings Profile's own question up over it`, async () => {
    check(madeByD, `${D} made no invite in the step before`);
    const q = await person();
    hearProfilesAskingInvite(q.context);
    // (The app shows the link without its scheme.)
    await q.page.goto(/^https?:/.test(madeByD.link) ? madeByD.link : `https://${madeByD.link}`);
    q.arrived = undefined;
    const from = q.navigations.length;
    await carryOn(q, E, async () => q.arrived !== undefined, 120000);
    const tab = q.page;
    // THE INVITE'S PAGE, as it stood before the name was given.
    const said = q.inviteSaid;
    check(said, "the invite's page was not read on the way in");
    check(said.words.startsWith(`@${D} has invited you to `) && said.title.includes(`@${D}`), `the page of ${D}'s invite says: "${said.words.slice(0, 200)}" (its title: "${said.title}")`);
    check(said.words.includes(`Favor from @${D}`) && /Fuel to get started.*10 psi/.test(said.words) && /Welcome gift.*1 psi/.test(said.words), `the page of ${D}'s invite lists: "${said.words.slice(0, 400)}"`);
    check(!said.words.includes(`from ${HOST_NAME}`) && !/A welcome gift from/.test(said.words), `the page of ${D}'s invite speaks as a host's: "${said.words.slice(0, 400)}"`);
    // (What a link to it is shown with: the title names @${D}, and the picture draws their identicon.)
    const picture = await pictureOf(q.context, said.picture);
    check(said.shared?.includes(`@${D}`) && picture.block && !picture.lettered, `a link to ${D}'s invite is titled "${said.shared}" and its picture: ${JSON.stringify(picture)}`);
    // WHERE THEY ARRIVED: the address names ${D} and this invite, and the record bears it out as a person's.
    const sent = q.navigations.slice(from).filter((n) => n.top && n.url.startsWith(`${HOME}/`));
    const arrived = new URL(sent.find((n) => new URL(n.url).searchParams.has("welcome"))?.url ?? q.arrived);
    check(arrived.searchParams.get("welcome") === D && arrived.searchParams.get("invite") === madeByD.id, `${E} arrived at ${arrived.search}`);
    await tab.waitForFunction(() => !!window.__home?.welcome?.step && window.__home.frames.length > 0, null, { timeout: 20000 }).catch(() => undefined);
    const record = await inviteRecord(tab, madeByD.id, E, D);
    check(record?.state === "used" && record.inviter === D && record.fromHost === false, `${D}'s invite on the chain: ${JSON.stringify(record)}`);
    let s = await seen(tab);
    check(s.account === E && s.welcome?.inviter === D && s.welcome.invite === madeByD.id && s.welcome.at === 0, `the dock's welcome: ${JSON.stringify(s.welcome)}`);
    // ALL THREE PAGES. Contacts and Favor each ask the invite service for themselves whether the invite made THIS
    // account before they name the inviter: Contacts offers them as a contact; Favor speaks of their favor.
    const pages = [];
    for (const app of WELCOME) {
        await tab.waitForFunction((a) => window.__home.welcome?.step?.app === a && window.__home.active === a && window.__home.frames.includes(a), app, { timeout: T });
        const w = await framed(tab, app);
        await w.locator("#skip").waitFor({ timeout: T });
        // (Profile's page names no inviter: it is not waited for there.)
        if (app !== "profiles") await w.waitForFunction((who) => document.body.innerText.includes(who), `@${D}`, { timeout: 20000 }).catch(() => undefined);
        const text = (await w.locator("body").innerText()).replace(/\s+/g, " ").trim();
        pages.push(`${app}: "${text.slice(0, 70)}"`);
        if (app === "profiles") {
            await w.waitForFunction(() => /,/.test(document.getElementById("title")?.textContent ?? ""), null, { timeout: 20000 }).catch(() => undefined);
            check((await w.locator("#title").innerText()) === `Welcome, ${E}`, `Profile's welcome page says: ${text.slice(0, 200)}`);
        } else if (app === "contacts") {
            check((await w.locator("#title").innerText()) === `Add @${D} as a contact?` && (await w.locator("#about").innerText()).startsWith("They invited you.") && (await w.locator("#add").isVisible()), `Contacts' welcome page says: ${text.slice(0, 200)}`);
        } else {
            check(text.includes(`@${D}`) && !/Nobody was named/.test(text), `Favor's welcome page says: ${text.slice(0, 240)}`);
        }
        await w.locator("#skip").click();
        await tab.waitForFunction((a) => window.__home.welcome?.step?.app !== a && !window.__home.frames.includes(a), app, { timeout: T });
    }
    await tab.waitForSelector("#desktop:not([hidden])", { timeout: T });
    s = await seen(tab);
    noWelcome(s, E, "after the last page");
    await tab.screenshot({ path: `${shots}/9-person-invite.png` }).catch(() => {});
    // FAVOR, OPENED BY ${E}, HAS SOMEBODY TO SHOW (@${D}, who invited them). Opening it asks nothing; THE PRESS THAT
    // NEEDS ANOTHER APP'S ANSWER brings that app's own question up, named as its own. It is left with the bar's
    // "Not now", and is gone.
    await openFor(q, E, "favor", () => /Extend good will/.test(document.body?.innerText ?? ""));
    const f = frameOf(tab, "favor");
    const question = tab.locator("#ask:not([hidden])");
    await question.waitFor({ timeout: 4000 }).catch(() => undefined);
    check(!(await question.isVisible()), `a question came up over Favor, unasked: ${(await tab.locator("#ask > header").innerText().catch(() => "")).replace(/\s+/g, " ")}`);
    await f.locator(FAVOR_ASKS.press).click({ timeout: T });
    await question.waitFor({ timeout: T });
    const over = (await tab.locator("#ask > header").innerText()).replace(/\s+/g, " ");
    check(over.includes(FAVOR_ASKS.says) && over.includes(FAVOR_ASKS.why), `the question over it: "${over}"`);
    // (The dock shows its words over the question as it gives the frame its address: the frame is at that address a
    // moment later, and is looked for until it is.)
    const ownerOf = () => tab.frames().find((x) => x.parentFrame() === tab.mainFrame() && new URL(x.url() || "about:blank").host === `${FAVOR_ASKS.owner}.${root}` && new URL(x.url()).pathname === "/approve.html");
    for (const until = Date.now() + T; !ownerOf() && Date.now() < until; ) await tab.waitForTimeout(100);
    check(ownerOf(), `the page on top is not ${FAVOR_ASKS.owner}'s own approval page: the dock's frames hold ${tab.frames().filter((x) => x.parentFrame() === tab.mainFrame()).map((x) => x.url() || "nothing").join(", ")}`);
    await tab.click('#ask [data-do="ask-close"]');
    await tab.waitForSelector("#ask", { state: "hidden", timeout: T });
    await q.context.close();
    return `the invite's page: "${said.words.slice(0, 150)}"; arrived at ${arrived.search}; the welcome's pages: ${pages.join("; ")}; in Favor, ${FAVOR_ASKS.owner}'s question came up ("${over.slice(0, 70)}") and was closed with Not now`;
}, false);

await done();
