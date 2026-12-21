// role-front.mjs: WHAT IS IN FRONT ACROSS A CHANGE OF ROLE (gofractally/psibase#2930), on a node, as one new person
// meets it. When the role in use changes, Home takes every app's page down and loads the app that was in front
// afresh, as the account now in use, once the role is taken. What the person opened meanwhile stays in front: the app
// does not come back over it (src/role-front.ts, the one rule; src/main.ts tells its keeper what the person opens).
//
//   1. the person signs up by the host's invitation and is in Home; an account of the walk's makes a shared account
//      on the chain and invites them;
//   2. they accept, as the page offers it (the account's menu, "＋ New shared account", the invitation's "Accept"):
//      that page is the app in front from here;
//   3. A PLAIN SWITCH, nothing opened meanwhile: the shared account is entered by the account's menu, and the app
//      that was in front is in front again, loaded afresh;
//   4. and the same on "Return to";
//   5. the page is loaded again (the browser's reload). The supervisor's frame fetches what confirms a role once for
//      as long as its page lives, so only the FIRST entering after a load leaves a person the time to open something;
//   6. SETTINGS OPENED WHILE THE ROLE IS NOT TAKEN YET stays in front when it is. What the supervisor's frame fetches
//      to confirm the role is held by a route of the walk's own (so that there is a "meanwhile" a walk can press in);
//      the shared account is entered, "Settings" is opened from the account's menu, the route lets go, and
//      `window.__home.roleConfirmed` is waited for (no clock). All the while, and then: Settings is in front, at its
//      own address, and no app's page was loaded;
//   7. Back from there: the app is in front again at its address, loaded afresh;
//   8. the person's own "Sign-in & security" page is put in front and taken into the role (two plain switches);
//   9. THE APP THAT HAS TO WAIT BEFORE IT MAY BE FRAMED. After "Return to", Home may not frame that page until the
//      accounts service has said whose sign-in service it is; Home's question is held by a route of the walk's own.
//      THE PAGE REALLY WAITS THERE: the role is taken, the question is unanswered, and the dock has made no frame;
//      the route lets go, and the page is in front, loaded afresh (nothing was opened meanwhile);
//  10. and it does not come out of that wait over what was opened meanwhile: the shared account is entered again,
//      "Return to" with the question held (the page waits, as in 9), "Settings" is opened, the route lets go, and
//      `window.__home.authAnswered` is waited for: Settings is in front, and nothing was loaded.
//
// LEAVING A ROLE IS CONFIRMED WITHOUT THE NODE (the frame is told that nobody's role is in use): no route can hold
// that, so "Settings opened before the role is taken" is walked for the entering, and the leaving by steps 9 and 10.
//
// WHAT A ROUTE OF THE WALK HOLDS is only a request the page makes without stopping (a fetch). The supervisor's frame
// also asks the node by requests that stop its thread until they are answered, and the dock's page shares that
// thread: one of those held would stop the dock itself, and nothing could be pressed.
//
// A press is made where the thing is drawn, by the rules of a press (MultiAuth e2e/press.mjs): out of the window, or
// under something else, is a RED. One engine a run. WebKit is Playwright's WebKit with a software passkey (Vault
// e2e/soft-passkey.mjs): NOT Safari; and its run lets Home register no service worker (see where it is launched).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> PSIBASE=<the psibase command line> CHAIN_DIR=<the chain's
//   directory: its socket and psi-token> [WALK_BROWSER=webkit] [WALK_NAME_KIND=readable|hashed: the kind of the
//   person's name (Tokens e2e/names.mjs); not named: as it is drawn] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [WALK_PROXY=http://127.0.0.1:<port>: in WebKit, a proxy that takes the chain's names to the node]
//       node role-front.mjs <https-port>
// In WebKit, with that proxy brought up for the run and stopped after it (./with-proxy.mjs):
//       node with-proxy.mjs role-front.mjs <https-port>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { isHashed, kindOf } from "../../../Tokens/ui/e2e/names.mjs";
import { T, check, inView, menuDrawnForGood, press, reds, words } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { chainTool } from "./chain-tool.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "PSIBASE", "CHAIN_DIR"].filter((name) => !process.env[name]);
const KIND = process.env.WALK_NAME_KIND;
if (!/^\d+$/.test(port ?? "") || lacking.length || (KIND !== undefined && KIND !== "readable" && KIND !== "hashed")) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : KIND !== undefined && KIND !== "readable" && KIND !== "hashed" ? "WALK_NAME_KIND is readable or hashed" : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/** A free name (four characters or more, with a digit) under `prefix`, of the kind asked for; `hashed` undefined: as it is drawn. */
const named = (prefix, hashed) => {
    for (let i = 0; i < 100000; i++) {
        const name = `${prefix}${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
        if (hashed === undefined || isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix}`);
};
const NAME = named("r", KIND === undefined ? undefined : KIND === "hashed");
// (THE SHARED ACCOUNT IS MADE BY ITS SERVICE, auth-multi::newAccount: the accounts service takes from a service only a
// name whose number reads back as the name.)
const TEAM = named("tm", false);
const MATE = named("mt", undefined);
/** The shared accounts' service: its page "New shared account" is the app in front, from step 2 to step 7. */
const SHARED = "auth-multi";
const tag = `[${ENGINE} ${W}x${Hh}]`;
const p = { tag, presses: 0 };
const { P, fuel } = chainTool({ cli: process.env.PSIBASE, chainDir: process.env.CHAIN_DIR, host });

let failed = 0, passed = 0; // prettier-ignore
let page, context, browser, soft;
/** The routes of the walk's own that are holding something: let go before the walk ends, however it ends. */
const holding = new Set();
const prompts = () => soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
const finish = async () => {
    for (const one of [...holding]) await one.letGo().catch(() => {});
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; ${p.presses} presses; prompts of the passkey: ${prompts().join(", ") || "none"}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
/** A picture of the page as it is, for somebody to look at (SHOTS). */
const shot = async (name) => {
    if (shots) await page.screenshot({ path: `${shots}/role-front-${ENGINE}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const q of context?.pages() ?? []) await q.screenshot({ path: `${shots}/role-front-fail-${ENGINE}-${failed}-${n++}.png` }).catch(() => {});
        for (const q of context?.pages() ?? []) console.log(`     at ${q.url().slice(0, 200)}: "${words(await q.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};

// ------------------------------------------------------------------ the browser
// (WALK_PROXY, in WebKit: where no name server is to be asked for the chain's names, a proxy on this machine that
// takes the browser's connections to them to the node. Chromium is told the names itself, below.)
const proxied = process.env.WALK_PROXY ? { proxy: { server: process.env.WALK_PROXY } } : {};
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    // (NO SERVICE WORKER IN THIS ENGINE'S RUN: a route of Playwright's WebKit is not shown what a page asks once a
    // worker controls it, the dock's own question of step 9 among it. Home runs here as on a browser's first visit,
    // before its worker is there. Chromium's run has the worker.)
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, serviceWorkers: "block", ...proxied });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (THE CHAIN'S NAMES ARE THIS MACHINE AND NO OTHER NAME IS ANY ADDRESS, as lib.mjs launches it.)
    const only = `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", only] });
    context = await browser.newContext({ viewport: { width: W, height: Hh } });
}
soft = await softPasskeys(context, { prf: true });
let opened;
context.on("page", (q) => {
    if (page && q !== page) opened = q;
});
page = await context.newPage();

// ------------------------------------------------------------------ looking
const hostOf = (q) => {
    try {
        return new URL(q.url()).host;
    } catch {
        return "";
    }
};
const until = async (what, fn, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await page.waitForTimeout(100);
    }
};
/**
 * What the dock says it has (`window.__home`), and `made`: the apps it has made a frame for (its own document says
 * so the moment it makes one, before anything of the page is loaded). `confirmed`, `answered`: undefined on a Home
 * that does not say them.
 */
const homeState = (q = page) =>
    q
        .evaluate(() => ({
            account: window.__home?.account ?? null,
            active: window.__home?.active ?? null,
            known: window.__home?.welcomeKnown ?? null,
            role: window.__home?.role?.path?.slice(1) ?? [],
            confirmed: window.__home?.roleConfirmed,
            answered: window.__home?.authAnswered,
            made: [...document.querySelectorAll("iframe[data-app]")].map((frame) => frame.dataset.app),
        }))
        .catch(() => ({ role: [], made: [] }));
/** The frame of `app`'s page under the dock, where one stands. */
const frameOf = (app) =>
    page.frames().find((frame) => {
        if (frame.isDetached() || frame.parentFrame() !== page.mainFrame()) return false;
        try {
            return new URL(frame.url()).host === `${app}.${root}`;
        } catch {
            return false;
        }
    });
/**
 * WHAT IS IN FRONT, in one look: Settings (drawn, its heading, the tab's title), the address, the app the dock says is
 * in front, the apps the dock has made a frame for (`made`), and `app`'s page where its document is there (`framed`)
 * with what is drawn in it.
 */
const front = async (app) => {
    const dock = await page.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const settings = document.getElementById("settings");
        const made = [...document.querySelectorAll("iframe[data-app]")].map((frame) => frame.dataset.app);
        return { settings: seen(settings), heading: text(settings?.querySelector("#st-top, #st-title")), address: location.pathname + location.hash, tab: document.title, bar: text(document.getElementById("me")), active: window.__home?.active ?? null, made };
    });
    const frame = app ? frameOf(app) : undefined;
    const drawn = frame ? words(await frame.locator("body").innerText({ timeout: 2000 }).catch(() => "")) : "";
    return { ...dock, framed: !!frame, drawn };
};
const SETTINGS_AT = "/#settings";
/** The heading of Settings: "Settings" over the person's own (the list's), the role's own title in a role (one page, no list). */
const HEADING = "#settings #st-top, #settings #st-title";
/**
 * Why Settings is not what is in front after a change of role, in words; "" where it is: drawn, at its own address,
 * no app in front, and no app's page loaded (the change took every page down, and the dock made no frame since).
 */
const notSettings = (now) => {
    const loaded = now.made.length ? `the dock loaded ${now.made.join(", ")}` : "";
    return !now.settings
        ? `Settings is not drawn any more: ${now.active ?? "no app"} is in front, at ${now.address}${loaded ? `, and ${loaded}` : ""}`
        : now.address !== SETTINGS_AT
          ? `Settings is drawn, and the address is ${now.address}`
          : now.active !== null
            ? `Settings is drawn, and the dock says ${now.active} is in front`
            : loaded
              ? `Settings is drawn, and ${loaded} behind it`
              : "";
};
/** The app's page in front, drawn: its frame on the stage with `says` in it, at `at`, and Settings not there. */
const appInFront = (app, at, says) =>
    until(`${app}'s page in front at ${at}, saying "${says}"`, async () => {
        const now = await front(app);
        return now.active === app && now.address === at && now.framed && !now.settings && now.drawn.includes(says) ? now : undefined;
    });
/**
 * SETTINGS STAYS IN FRONT UNTIL `done` (what the dock says it has): looked at all the while, so that a Home that takes
 * it from the front is caught in the act, and once more when `done`. Answers what was in front last; throws, saying
 * what came over it, where Settings was taken.
 */
const settingsStays = async (what, done) => {
    for (const end = Date.now() + T; ; ) {
        const state = await homeState();
        const now = await front();
        const why = notSettings(now);
        check(!why, `SETTINGS WAS TAKEN FROM THE FRONT (${what}: ${done(state) ? "there" : "not there yet"}): ${why}`);
        if (done(state)) return now;
        check(Date.now() < end, `${what}: not in ${T / 1000} s, with Settings in front all the while`);
        await page.waitForTimeout(100);
    }
};
/** A mark of the walk's own on the document `app`'s frame shows now: a page loaded afresh is another document, without it. */
const mark = (app) => frameOf(app).evaluate(() => void (window.__walkSaw = true));
const marked = (app) => frameOf(app).evaluate(() => window.__walkSaw === true);

// ------------------------------------------------------------------ pressing
const openMe = async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) {
        // (In a role the button's left part is the way back out of the role: the role's own name is pressed.)
        const inRole = (await page.locator("#me .crumb.last").count()) > 0;
        await press(p, page, page, inRole ? "#me .crumb.last" : "#me", "the bar's account button");
    }
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
    // (Home draws the menu's rows anew whenever what they say changes: a row is pressed once the menu stands.)
    await menuDrawnForGood(page, "#panel-me.open", "the account's menu");
};
const enterTeam = async () => {
    await openMe();
    await press(p, page, page, `#panel-me [data-role-enter="${TEAM}"]`, "the account's menu, the shared accounts");
    await until(`the bar says ${NAME} acts as ${TEAM}`, async () => (await homeState()).role.join() === TEAM && (await front()).bar.includes(TEAM));
};
const returnToPerson = async () => {
    await openMe();
    await press(p, page, page, "#panel-me #role-return", 'the account\'s menu in a role, "Return to"');
    await until(`the bar says ${NAME} acts as themselves`, async () => (await homeState()).role.length === 0 && !(await front()).bar.includes(TEAM));
};
const openSettings = async (heading) => {
    await openMe();
    await press(p, page, page, '#panel-me [data-do="me-settings"]', 'the account\'s menu, "Settings"');
    const now = await until(`Settings on the stage, headed "${heading}"`, async () => {
        const seen = await front();
        return seen.settings && seen.heading === heading ? seen : undefined;
    });
    await inView(page, page.locator(HEADING).first(), "the heading of Settings");
    check(now.address === SETTINGS_AT, `Settings is drawn at the address ${now.address}, not ${SETTINGS_AT}`);
    return now;
};

// ------------------------------------------------------------------ a route of the walk's own
/**
 * HOLDS THE REQUESTS `which` SAYS, of those to `urls`, until `letGo`: each is sent on then, as it was. `held`: what is
 * being held, in words. Every other request goes on at once.
 */
const hold = async (urls, which) => {
    let open;
    const gate = new Promise((go) => (open = go));
    const held = [], sent = []; // prettier-ignore
    const handler = (route) => {
        const request = route.request();
        let from = "";
        try {
            from = request.frame().url();
        } catch {
            /* a request no frame made (a worker's): not one this walk holds */
        }
        if (!which(request, from)) return route.continue();
        held.push(`${request.method()} ${request.url().slice(0, 120)}`);
        sent.push(gate.then(() => route.continue()).catch(() => {}));
    };
    await context.route(urls, handler);
    const one = {
        held,
        letGo: async () => {
            holding.delete(one);
            open();
            await Promise.all(sent);
            await context.unroute(urls, handler);
        },
    };
    holding.add(one);
    return one;
};
const SUPERVISOR_FRAME = `https://supervisor.${root}/host.html`;
/**
 * WHAT THE SUPERVISOR'S FRAME FETCHES TO CONFIRM A ROLE: it loads the plugin of the account's sign-in service, to
 * ask it the person's level there (what that plugin needs, and the plugin). Held, the role is not taken.
 */
const holdConfirmation = () =>
    hold(
        (url) => (url.host === `dyn-ld.${root}` && url.pathname === "/graphql") || (url.host === `${SHARED}.${root}` && url.pathname === "/plugin.wasm"),
        (request, from) => from.startsWith(SUPERVISOR_FRAME) && (request.method() === "GET" || (request.postData() ?? "").includes(SHARED)),
    );
/** HOME'S QUESTION TO THE ACCOUNTS SERVICE: which sign-in service the account now in use has. Held, it is unanswered. */
const holdAuthQuestion = () =>
    hold(
        (url) => url.host === `home.${root}` && url.pathname === "/proxy/accounts/graphql",
        (request, from) => from.startsWith(`${HOME}/`) && request.method() === "POST" && (request.postData() ?? "").includes("authService"),
    );

// ------------------------------------------------------------------ 1: a new person, and a shared account that invites them
await step(`1. ${NAME} signs up by the host's invitation and is in Home; ${TEAM} is made on the chain and invites them`, async () => {
    await page.goto(`${HOME}/`);
    await press(p, page, page, page.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(p, page, page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(p, page, page, "#providers button >> nth=0", "the sign-up service's page");
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await page.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    await press(p, page, page, "form #handle", "the invite's page, the name");
    await page.keyboard.type(NAME, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), NAME, { timeout: T });
    await press(p, page, page, 'form button[type="submit"]', "the invite's page");
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0; // prettier-ignore
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${NAME} in 150 s`);
        for (const q of context.pages()) {
            if (q.isClosed() || hostOf(q) !== `home.${root}`) continue;
            const st = await homeState(q);
            if (st.account !== NAME) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = q;
        }
        const v = opened && !opened.isClosed() ? opened : undefined;
        if (!home && v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(p, v, v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v, v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await page.waitForTimeout(100);
    }
    const invite = page;
    page = home;
    if (invite !== home) await invite.close().catch(() => {});
    opened = undefined;
    // THE SHARED ACCOUNT, made now on the chain (its own socket lets a walk act as an account of the walk's): MATE
    // makes it and is its one member, and the person is INVITED. They are no member until they accept: step 2.
    P(["create", "-i", MATE]);
    fuel(MATE);
    P(["push", "-"], JSON.stringify([{ sender: MATE, service: SHARED, method: "newAccount", data: { name: TEAM, needed: 1, control: 1, invited: [{ person: NAME, level: 3 }] } }]));
    fuel(TEAM);
    return `in Home: ${kindOf(NAME)}; ${MATE} made ${TEAM} and invited ${NAME}`;
});

// ------------------------------------------------------------------ 2: the invitation, accepted where a person does
const NEW_AT = `/@${SHARED}/new.html`;
const NEW_SAYS = "New shared account";
await step(`2. ${NAME} accepts the invitation to ${TEAM}: the account's menu, "＋ New shared account", "Accept"`, async () => {
    await openMe();
    await press(p, page, page, "#panel-me.open #me-make-shared:visible", 'the account\'s menu, "＋ New shared account"');
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    const frame = frameOf(SHARED);
    const invite = frame.locator(`#invites [data-invite="${TEAM}"]`);
    await invite.waitFor({ state: "visible", timeout: T });
    await press(p, page, frame, invite.locator(`button[aria-label="Accept @${TEAM}"]`), `Invitations: Accept @${TEAM}`);
    await frame.locator(`#shared [data-group="${TEAM}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
    await until(`the invitation to @${TEAM} gone from the page`, async () => (await invite.count()) === 0);
    return `"${NEW_SAYS}" is the app in front, at ${NEW_AT}`;
});

// ------------------------------------------------------------------ 3, 4: a plain switch
await step(`3. PLAIN: ${TEAM} is entered by the account's menu, nothing opened meanwhile: "${NEW_SAYS}" is in front again, loaded afresh`, async () => {
    await mark(SHARED);
    await enterTeam();
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    check(!(await marked(SHARED)), `${SHARED}'s page went on as it was: it is the document that was in front before the role was entered`);
    await shot("plain-entered");
    return `the bar: "${(await front()).bar}"`;
});
await step(`4. PLAIN: "Return to", nothing opened meanwhile: "${NEW_SAYS}" is in front again, loaded afresh`, async () => {
    await mark(SHARED);
    await returnToPerson();
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    check(!(await marked(SHARED)), `${SHARED}'s page went on as it was: it is the document that was in front in the role`);
    return `the bar: "${(await front()).bar}"`;
});

// ------------------------------------------------------------------ 5: the page loaded again
// THE SUPERVISOR'S FRAME FETCHES WHAT CONFIRMS A ROLE ONCE, for as long as its page lives: after the entering of step 3
// a second entering asks the node only by requests that stop its thread (and the dock's with it), and there is no
// meanwhile to press in. A page loaded again has a new frame, which fetches it again: the first entering after a load
// is where a person has the time to open something else.
await step(`5. the page is loaded again (the browser's reload): Home as ${NAME}, "${NEW_SAYS}" in front at its address`, async () => {
    await page.reload();
    await until(`Home as ${NAME} after the reload`, async () => (await homeState()).account === NAME);
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    return `the bar: "${(await front()).bar}"`;
});

// ------------------------------------------------------------------ 6: Settings opened before the role is taken
await step(`6. "Settings", opened from the account's menu while ${TEAM} is entered and not taken yet, STAYS IN FRONT when the role is taken`, async () => {
    await openMe();
    const held = await holdConfirmation();
    await press(p, page, page, `#panel-me [data-role-enter="${TEAM}"]`, "the account's menu, the shared accounts");
    await until(`the bar says ${NAME} acts as ${TEAM}`, async () => (await homeState()).role.join() === TEAM && (await front()).bar.includes(TEAM));
    await until("the supervisor's frame asking for what this walk holds (the sign-in service's plugin, to confirm the role)", async () => held.held.length > 0, 20000);
    const entered = await homeState();
    check(entered.confirmed !== true, "the role is taken although what its confirmation fetches is held: there is no meanwhile to press in");
    check(!entered.made.length, `the dock has a page of ${entered.made.join(", ")} although the role changed and is not taken yet`);
    const heading = `Settings for you in ${TEAM}`;
    await openSettings(heading);
    await shot("settings-before-the-role-is-taken");
    check((await homeState()).confirmed !== true, "the role was taken before the walk let its requests go: Settings was not opened meanwhile");
    await held.letGo();
    // (`roleConfirmed` and `authAnswered`: the role is taken, and the app that comes back, had the dock shown it, was
    // let through to the stage.)
    await settingsStays("the role taken (window.__home.roleConfirmed, and authAnswered)", (state) => state.confirmed === true && state.answered === true);
    const now = await front();
    check(!notSettings(now), `SETTINGS WAS TAKEN FROM THE FRONT once the role was taken: ${notSettings(now)}`);
    check(now.heading === heading && now.tab === "Settings", `Settings is headed "${now.heading}" (the tab: "${now.tab}")`);
    await inView(page, page.locator(HEADING).first(), "the heading of Settings");
    await shot("settings-once-the-role-is-taken");
    return `held meanwhile: ${held.held.join("; ")}; then "${now.heading}" at ${now.address}, and no app's page was loaded`;
});

// ------------------------------------------------------------------ 7: Back
await step(`7. Back from Settings: "${NEW_SAYS}" is in front again at its address, loaded afresh, in the role`, async () => {
    // (Loaded afresh: step 6 ended with no app's page loaded, so the page that is drawn now was loaded in the role.)
    await page.goBack();
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    const now = await front(SHARED);
    check(now.bar.includes(TEAM), `the bar says "${now.bar}", not that ${NAME} acts as ${TEAM}`);
    return `the bar: "${now.bar}"`;
});

// ------------------------------------------------------------------ 8: the person's own sign-in page, taken into the role
/** The service the person signs in by: its page is their own "Sign-in & security". Read from what Home puts in front. */
let OWN, OWN_AT;
const OWN_SAYS = "Sign-in & security";
await step(`8. PLAIN: back as ${NAME}, their own "Sign-in & security" page is opened, and ${TEAM} is entered: that page is in front in the role`, async () => {
    await returnToPerson();
    await appInFront(SHARED, NEW_AT, NEW_SAYS);
    await openMe();
    await press(p, page, page, "#panel-me #me-security", 'the account\'s menu, "Sign-in & security"');
    OWN = await until('the person\'s own "Sign-in & security" page in front', async () => {
        const { active } = await homeState();
        return active && active !== SHARED ? active : undefined;
    });
    OWN_AT = `/@${OWN}/`;
    await appInFront(OWN, OWN_AT, OWN_SAYS);
    await mark(OWN);
    await enterTeam();
    await appInFront(OWN, OWN_AT, OWN_SAYS);
    check(!(await marked(OWN)), `${OWN}'s page went on as it was: it is the document that was in front before the role was entered`);
    return `${OWN}'s page, at ${OWN_AT}; the bar: "${(await front()).bar}"`;
});

// ------------------------------------------------------------------ 9, 10: the app that has to wait
/**
 * "Return to" WITH HOME'S QUESTION HELD, AND THE PAGE REALLY WAITS THERE: at the look where the dock says the role is
 * taken (it has shown by then, or put to wait, the app that comes back), the question is unanswered and the dock has
 * made no frame for the page. A page the dock frames at once cannot play the steps below: said, and the walk ends.
 */
const returnWaiting = async () => {
    await openMe();
    const held = await holdAuthQuestion();
    await press(p, page, page, "#panel-me #role-return", 'the account\'s menu in a role, "Return to"');
    await until(`the bar says ${NAME} acts as themselves`, async () => (await homeState()).role.length === 0 && !(await front()).bar.includes(TEAM));
    await until("Home asking the accounts service which sign-in service the person has", async () => held.held.length > 0, 20000);
    const waiting = await until("the role taken (window.__home.roleConfirmed)", async () => {
        const state = await homeState();
        return state.confirmed === true ? state : undefined;
    });
    check(waiting.answered === false, `Home says the sign-in service is answered (${JSON.stringify(waiting.answered)}) while its question is held`);
    check(!waiting.made.length, `THE PAGE DOES NOT WAIT THERE: the dock framed ${waiting.made.join(", ")} while its question was unanswered; this step cannot be walked with that page`);
    return held;
};
await step(`9. "Return to" with Home's question for the sign-in service unanswered, nothing opened meanwhile: THE PAGE WAITS, and is in front, loaded afresh, when the answer is there`, async () => {
    const held = await returnWaiting();
    await shot("the-page-waits");
    await held.letGo();
    await appInFront(OWN, OWN_AT, OWN_SAYS);
    return `while unanswered the dock made no frame (held: ${held.held.join("; ")}); then ${OWN}'s page at ${OWN_AT}; the bar: "${(await front()).bar}"`;
});
await step(`10. ${TEAM} entered again, and "Return to" with the question unanswered: "Settings", opened while the page waits, STAYS IN FRONT when the answer is there`, async () => {
    await enterTeam();
    await appInFront(OWN, OWN_AT, OWN_SAYS);
    const held = await returnWaiting();
    const heading = "Settings";
    await openSettings(heading);
    await shot("settings-before-the-answer");
    const before = await homeState();
    check(before.answered === false, `the answer was there before the walk let it go (${JSON.stringify(before.answered)}): Settings was not opened meanwhile`);
    check(!before.made.length, `THE PAGE DOES NOT WAIT THERE: the dock framed ${before.made.join(", ")} while its question was unanswered`);
    await held.letGo();
    await settingsStays("the accounts service's answer (window.__home.authAnswered)", (state) => state.answered === true);
    const now = await front();
    check(!notSettings(now), `SETTINGS WAS TAKEN FROM THE FRONT once the answer was there: ${notSettings(now)}`);
    check(now.heading === heading && now.tab === "Settings", `Settings is headed "${now.heading}" (the tab: "${now.tab}")`);
    await inView(page, page.locator(HEADING).first(), "the heading of Settings");
    await shot("settings-once-answered");
    return `the page waited (held: ${held.held.join("; ")}); then "${now.heading}" at ${now.address}, and no app's page was loaded`;
});

await finish();
