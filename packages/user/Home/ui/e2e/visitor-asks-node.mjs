// "AN APP'S OWN PAGE ASKS THE DOCK FOR SIGN-IN", WALKED ON A CHAIN: what the walk on a made-up network
// (visitor-asks.mjs, whose steps and rule are in visitor-asks-steps.mjs) cannot show. Here the node is real, the
// sign-in page is the network's own, the page that asks is a real app's, the passkey is asked for, and the person
// comes back to the place as their account.
//
// THE APP IS INVITE, AND THE ASKING IS A PRESS. For a page's asking to reach the dock from a visitor, the app's own
// host must answer nobody (it made itself public, `http.setPublic`), so that its page comes up under the dock, AND its
// page must call the library's sign-in (common-lib `account.signIn()`). On head two apps of the default set do both,
// each from the person's own action: Invite (the "Sign in" of the screen it shows nobody) and the web terminal (its
// sign-in command). Teams and Chat do neither: they are not public (the node sends a visitor's frame of theirs to
// the sign-in page: visitor-taken.mjs) and they call nothing.
//
// "WITH NO PRESS" IS NOT WALKED HERE, AND CANNOT BE ON HEAD: no app on head asks for sign-in by itself. Every call of
// the library's sign-in in an app's page is made by a press of the person's. So on a chain the visitor presses
// Invite's own "Sign in", ONCE, and that is the asking. That the dock takes an asking made with nobody's press in the
// same way is shown only on the made-up network (visitor-asks.mjs: its made-up page asks by itself).
//
//   a  A VISITOR (a browser nobody has signed in with), come from the network's front page, opens the dock at the
//      app's address: the app's page comes up and is what the window shows; its "Sign in" is in the window and is the
//      screen's one primary action; it has asked for nothing
//   b  ONE press on it: the tab is at the network's sign-in page; the place to come back to, read as that page was
//      given it, is the dock's own address for the app; on the way the dock said so over the place, and the page that
//      asked was not drawn; no press but that one, no passkey prompt, no transaction
//   c  Back: the app's page is shown again. The same button pressed again within the ten minutes: no second round:
//      the dock's line is over the place and points to the bar's call, which is in the window; the app's page is not
//      drawn; the tab stays. Back again leaves the dock (the tab is at the front page they came from)
//   d  SOMEBODY SIGNED OUT WHOSE PASSKEY IS ON THE DEVICE (the walk's footing makes the account first, from the front
//      page as a person does, and signs out by Home's own menu), at the same address: one press, the sign-in page,
//      signed in there by passkey as that account, and BACK AT THE SAME PLACE AS THAT ACCOUNT. What is in front then
//      is said as it is: the app's page, or (the app is not on that account's Home) no page and the dock's line
//   e  SIGNED IN, the same address opened again: never taken anywhere
//
// d and e are walked by two people: one whose name is readable and one whose name is stored hashed
// (Tokens ui/e2e/names.mjs). Who is signed in is compared by the account's NUMBER, never by its spelling.
//
// A CHECK IS ONE LINE ("ok" or "FAIL", with what was seen as it was); a check that fails is counted and the walk goes
// on, so that one run says every one. What a part stands on is no check: where it does not hold the part ends
// ("COULD NOT GO ON", counted as a failure). Every press is made where the thing is drawn, in the window, with
// nothing over it (MultiAuth ui/e2e/press.mjs: one that is not is a RED, and fails the walk). Nothing waits a fixed
// time.
//
// THE CHAIN IS THE KEEPER'S (MultiAuth ui/e2e/chain.mjs: a production node, no test flag; walk-lib.mjs refuses any
// other). From this folder:
//
//   [ENGINE=webkit] [VIEW=390x844] [PARTS=visitor,readable,hashed] [SHOTS=<a folder for pictures>] node visitor-asks-node.mjs
//
// ENGINE: chromium unless webkit (run the press probe first there). VIEW: 1280x900 (the device set to light) unless
// 390x844 (dark); the two who sign up do so in a wide window and are given the size when they have signed out.
// PARTS=none: no browser is started and the chain is asked nothing (the names are drawn and said). It makes two
// accounts on the chain and changes nothing else; it writes nothing but the pictures it is asked for.
//
// NOT WALKED: an asking with no press (above). A new account made in the round (the sign-in page's way to one goes
// by Home's welcome). The web terminal's sign-in command. A browser that showed the dock's page again as it was
// after Back took that branch only if this run says so. Real Safari: Playwright's WebKit is not Safari.
import fs from "node:fs";
import path from "node:path";

import { accountNumber, accountNumberFromString } from "../../../../shared-ui/lib/account-codec.ts";
import { ROOT } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { CALL, SENT_KEY, ears, placeOf, slotFrame } from "./visitor-asks-steps.mjs";

// ------------------------------------------------------------------ the app, its place, its button
/** The app: its own host answers nobody, and its own page calls the library's sign-in when its button is pressed. */
const APP = "invite";
/** The place: the dock's own address for the app (`ROUTE`: the page in the app). */
const ROUTE = "/";
const PLACE = `/@${APP}${ROUTE}`;
/** The button: the app's own "Sign in", on the screen it shows nobody. */
const BUTTON = "#sign-in";

const NARROW = process.env.VIEW === "390x844";
const WIDE = { width: 1280, height: 900 };
const VIEW = NARROW ? { width: 390, height: 844 } : WIDE;
const VIEW_TEXT = `${VIEW.width}x${VIEW.height}`;
const PARTS = (process.env.PARTS ?? "visitor,readable,hashed").split(",").map((one) => one.trim());
const SHOTS = process.env.SHOTS ? path.resolve(process.env.SHOTS) : "";
/** The two who sign in: free names (a digit in each), one of each kind. */
const NAMES = { readable: readableName("vn7"), hashed: hashedName("vn7") };

// (The keeper's chain is asked for as this is loaded: with none up there is nothing to walk.)
const lib = await import("../../../../system/MultiAuth/ui/e2e/walk-lib.mjs").catch((e) => {
    console.error(`not started: the keeper's chain could not be reached (${String(e?.message ?? e).split("\n")[0]})`);
    process.exit(2);
});
const { ENGINE, HOME, T, WWW, accountMenu, check, closeBrowser, counted, counts, hostOf, homeState, inView, notes, person, press, red, reds, refusedNames, signUp, tally, toldTo, type, until, words } = lib;

const HOME_HOST = new URL(HOME).host;
const WWW_HOST = new URL(WWW).host;
const VAULT_HOST = `vault.${ROOT}`;
const GOING = /opens for somebody who is signed in\. Taking you to the sign-in page\./;
const LINE = /did not open here for somebody who is not signed in/;
const isSignIn = (url) => {
    try {
        const u = new URL(url);
        return u.host === `supervisor.${ROOT}` && u.pathname === "/sign-in.html";
    } catch {
        return false;
    }
};
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
/** Whether `said`, an account as a page says it (its name, or its number as `#` and letters), is `name`: by the account's NUMBER. */
const same = (said, name) => typeof said === "string" && accountNumber(name) !== 0n && accountNumberFromString(said) === accountNumber(name);

// ------------------------------------------------------------------ what is said, and what is counted
/** A CHECK: one line, counted; the walk goes on. `said`: what was seen, as it was. */
const hold = (p, id, ok, what, said = "") => {
    counts[ok ? "ok" : "fail"] += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${p.tag} ${id}. ${what}${said ? ` — ${said}` : ""}`);
    return !!ok;
};
/** WHAT A PART STANDS ON: said only where it does not hold, and the part ends there. No check. */
const need = (p, ok, what) => {
    if (ok) return true;
    counts.fail += 1;
    console.log(`FAIL ${p.tag} COULD NOT GO ON: ${what}`);
    return false;
};
/** Asked again and again until it answers something, and no longer than `ms`: undefined where it never did. */
const soon = async (fn, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) return undefined;
        await new Promise((next) => setTimeout(next, 50));
    }
};
/** Where a person's walk stands: for what a step cost, and for what the tab heard and where it was sent since. */
const mark = (p) => ({ heard: p.heard.length, went: p.went.length, presses: p.presses, cost: counted(p) });
/** What it cost since `from`: the presses made, the presses a top document took, the transactions pushed, the requests made of the passkey. */
const costOf = async (p, from) => {
    await Promise.all(p.pushes.slice(from.cost.pushes).map((x) => x.read));
    return {
        presses: p.presses - from.presses,
        top: p.heard.slice(from.heard).filter((h) => h.press !== undefined),
        pushes: p.pushes.length - from.cost.pushes,
        prompts: p.asked.slice(from.cost.prompts).map((a) => `${a.op}@${a.at}${a.ok ? "" : "(refused)"}`),
    };
};
const costSaid = (cost) =>
    `${cost.presses} press${cost.presses === 1 ? "" : "es"} made, ${cost.top.length} taken by the top of a page, ${cost.prompts.length} passkey prompt${cost.prompts.length === 1 ? "" : "s"}${cost.prompts.length ? ` (${cost.prompts.join(", ")})` : ""}, ${cost.pushes} transaction${cost.pushes === 1 ? "" : "s"}`;
/** What the dock's document was sent about an account since `from`, as its own ears heard it. */
const asksSince = (p, from) => p.heard.slice(from.heard).filter((h) => h.asks !== undefined);
/** The library's asking for sign-in, heard from the slot's own frame at the app's own origin, the dock knowing that nobody is signed in. */
const askedByThePage = (p, from) => asksSince(p, from).some((h) => h.asks === `https://${APP}.${ROOT}` && h.slot === APP && h.want === "sign-in" && h.known === "nobody");

// ------------------------------------------------------------------ a person
const people = [];
/**
 * A person of the walk: walk-lib's (a browser of their own, a passkey device), with the walk's ears in every top
 * document (visitor-asks-steps.mjs `ears`) and every address a tab of theirs is sent to, as it was asked for.
 */
const someone = async (label, size) => {
    const p = await person(label, { ...size, scheme: NARROW ? "dark" : "light" });
    p.tag = `[${ENGINE} ${VIEW_TEXT} ${label}]`;
    p.heard = [];
    p.went = [];
    await ears(p.context, p.heard);
    p.context.on("request", (request) => {
        try {
            if (request.isNavigationRequest() && !request.frame().parentFrame()) p.went.push(request.url());
        } catch {
            // (A worker's request has no frame.)
        }
    });
    people.push(p);
    return p;
};
/** What is in the person's windows, said after a part in which something failed. */
const lookAround = async (p, n) => {
    let i = 0;
    for (const page of p.context.pages()) {
        let shot = "";
        if (SHOTS) {
            fs.mkdirSync(SHOTS, { recursive: true });
            shot = path.join(SHOTS, `fail-${ENGINE}-${VIEW_TEXT}-${p.label}-${n}-${i++}.png`);
            await page.screenshot({ path: shot }).catch(() => {});
        }
        console.log(`     at ${page.url().slice(0, 160)}${shot ? ` (${shot})` : ""}: "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        for (const frame of page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith("https://"))) console.log(`       frame ${frame.url().slice(0, 100)}: "${words(await frame.locator("body").innerText().catch(() => "")).slice(0, 300)}"`);
    }
    for (const line of p.log.slice(-20)) console.log(`     ${line}`);
};
/** A part of the walk, one person's: its checks, and what is in their windows where one of them failed. */
const part = async (p, label, fn) => {
    console.log(`== ${p.tag} ${label}`);
    p.log.length = 0;
    const from = Date.now(), failed = counts.fail; // prettier-ignore
    try {
        await fn();
    } catch (e) {
        counts.fail += 1;
        const where = String(e?.stack ?? "").split("\n").map((l) => l.match(/([\w-]+\.mjs:\d+)/)?.[1]).filter(Boolean).slice(0, 4).join(" < "); // prettier-ignore
        console.log(`FAIL ${p.tag} COULD NOT GO ON: ${String(e?.message ?? e).split("\n")[0].slice(0, 1500)}${where ? ` [${where}]` : ""}`);
    }
    if (counts.fail > failed) await lookAround(p, counts.fail);
    if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    p.cost = await tally(p).catch((e) => `${p.label}: not counted: ${e?.message ?? e}`);
    console.log(`     ${p.tag} ${((Date.now() - from) / 1000).toFixed(1)} s`);
    await p.context.close().catch(() => {});
};
const picture = async (p, name) => {
    if (!SHOTS) return;
    fs.mkdirSync(SHOTS, { recursive: true });
    await p.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${VIEW_TEXT}-${p.label}-${name}.png`) }).catch(() => {});
};

// ------------------------------------------------------------------ looking
const spot = (p) => placeOf({ page: p.page }, APP);
/** Which build of the dock's page the chain serves, by the name its build gave its script: said, so that a run says what it walked. */
const builtAs = (page) =>
    page
        .evaluate(() => [...document.scripts].map((one) => one.src.split("/").pop()).filter(Boolean).join(", "))
        .catch(() => "")
        .then((names) => names || "not read");
/**
 * THE APP'S PAGE HAS COME UP IN THE DOCK FOR NOBODY: the dock knows nobody is signed in, the app is in front and its
 * page said hello, and the page shows its own "Sign in". Its frame; undefined where it did not (the part ends).
 */
const shownToNobody = async (p, where) => {
    const { page } = p;
    const up = await soon(() => page.evaluate((a) => window.__home?.account === null && window.__home.active === a && window.__home.slots?.[a]?.greeted === true, APP));
    if (!need(p, up, `${where}: the page of @${APP} did not come up in the dock for somebody who is not signed in (the tab is at ${page.url().slice(0, 140)}; ${JSON.stringify(await spot(p))})`)) return undefined;
    const frame = await slotFrame({ page }, APP);
    const drawn = await frame
        .locator(BUTTON)
        .waitFor({ state: "visible", timeout: T })
        .then(() => true, () => false); // prettier-ignore
    if (!need(p, drawn, `${where}: the page of @${APP} shows no "Sign in" (${BUTTON}) to somebody who is not signed in: "${words(await frame.locator("body").innerText().catch(() => "")).slice(0, 300)}"`)) return undefined;
    return frame;
};
/** The app's own "Sign in" as a person finds it: in the window, and the one primary action its page shows. "": it is. */
const buttonSeen = async (p, frame) => {
    const seen = await inView(p.page, frame.locator(BUTTON), `the page's own "Sign in" (${BUTTON})`).then(() => "", (e) => String(e.message)); // prettier-ignore
    const primaries = await frame.locator("button.primary:visible").evaluateAll((all, it) => all.map((b) => ({ words: b.textContent.trim(), it: b.matches(it) })), BUTTON);
    const one = primaries.length === 1 && primaries[0].it ? "" : `the page shows ${primaries.length} primary action(s): ${primaries.map((b) => `"${b.words}"`).join(", ") || "none"}`;
    return [seen, one].filter(Boolean).join("; ");
};
/** The sign-in page's address as the tab was sent to it since `from`: what it was given, and how often the tab was sent there. */
const givenTo = (p, from) => {
    const sent = p.went.slice(from.went).filter(isSignIn);
    const u = new URL(sent[0] ?? p.page.url());
    return { app: u.searchParams.get("app"), path: u.searchParams.get("path"), asked: u.searchParams.get("asked"), times: sent.length, read: sent.length ? "the request the tab made" : "the tab's address (its request was not seen)" };
};
const givenSaid = (given) => `app=${given.app} path=${given.path} asked=${given.asked}, read from ${given.read}${given.times > 1 ? `; THE TAB WAS SENT THERE ${given.times} TIMES` : ""}`;
/** What the dock has in front, for somebody signed in: as its own page says it. Null: the tab is not the dock's. */
const frontOf = (page) =>
    page
        .evaluate((key) => {
            const h = window.__home;
            if (!h) return null;
            const active = h.active ?? null;
            const frame = active ? document.querySelector(`#stage > iframe[data-app="${active}"]`) : null;
            const note = document.getElementById("note");
            const cover = document.getElementById("cover");
            const line = document.getElementById("stray");
            const text = (el) => (el?.innerText ?? "").replace(/\s+/g, " ").trim();
            return {
                account: h.account === undefined ? "not yet" : h.account,
                active,
                greeted: active ? (h.slots?.[active]?.greeted ?? null) : null,
                drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
                covered: !!cover && !cover.hidden,
                stray: h.stray ?? null,
                strayLine: line && line.getClientRects().length ? text(line) : "",
                note: !note || note.hidden ? "" : text(note),
                kept: sessionStorage.getItem(key),
                at: `${location.pathname}${location.search}`,
            };
        }, SENT_KEY)
        .catch(() => null);
/**
 * THE DOCK HAS SETTLED FOR `name` AT THE PLACE: it has that account, and in front is the app itself, its page having
 * said hello, or no app and the dock's line about the app (it is not on that account's Home). `done`: whether it
 * did; `st`: what the dock had last, either way.
 */
const settled = async (p, name) => {
    let last = null;
    const st = await soon(async () => {
        last = await frontOf(p.page);
        if (!last || !same(last.account, name)) return undefined;
        return (last.active === APP && last.greeted === true) || (!last.active && last.stray === APP && last.strayLine !== "") ? last : undefined;
    }, 90000);
    return { st: st ?? last, done: !!st };
};
/**
 * What a label says of the half of its hold that was written from the dock's source and run on no chain: the tab's
 * address, and what is in front, where the app is NOT on the account's Home.
 */
const NOT_ON_HOME = " (where the app is not on the account's Home: NOT RUN (written by reading))";
/** THE SAME PLACE: the tab at the place's own address, with the app's page in front, or no app and the dock's line about the app. */
const atThePlace = (st) => !!st && st.at === PLACE && (st.active === APP || (!st.active && st.stray === APP));
const inFrontSaid = (st) => {
    if (!st) return `the tab is not the dock's`;
    const who = `the dock's account: ${st.account === null ? "nobody" : st.account}`;
    if (st.active === APP) return `${who}; IN FRONT: the page of @${APP}, the tab at ${st.at}${st.note ? `; the dock's line "${st.note}"` : ""}`;
    if (!st.active && st.stray === APP) return `${who}; IN FRONT: no app, the tab at ${st.at}, and the dock's own line "${st.strayLine}"`;
    return `${who}; IN FRONT: ${st.active ? `the page of @${st.active}` : "no app"}, the tab at ${st.at}${st.stray ? `; the dock's line is about @${st.stray}` : ""}${st.note ? `; "${st.note}"` : ""}`;
};

// ------------------------------------------------------------------ signing in, as a person does
/** The row of `name` in the sign-in page's list of the accounts this device knows ("Log in as", "Continue as"): by the account's number. */
const rowOf = async (tab, name) => {
    const rows = tab.locator("#acct-list button.si-btn");
    const said = await rows.evaluateAll((all) => all.map((b) => (b.getClientRects().length ? b.innerText.replace(/\s+/g, " ").trim() : ""))).catch(() => []);
    const at = said.findIndex((text) => {
        const as = text.match(/^(?:Continue|Log in) as (\S+)$/);
        return !!as && same(as[1], name);
    });
    return at < 0 ? undefined : { row: rows.nth(at), words: said[at] };
};
/**
 * AT THE NETWORK'S SIGN-IN PAGE, ONE SIGN-IN AS `name`: the account's own row where the page lists it, or its name
 * typed into the page's form; then the vault's one button where its page offers one. Each a press where the thing is
 * drawn, each screen's once. Until a tab of theirs is the dock's as that account (`p.page` is then that tab). What
 * was pressed, in order.
 */
const signInAs = async (p, name) => {
    const did = [];
    let row = false, typed = false, acted = ""; // prettier-ignore
    for (const end = Date.now() + 120000; ; ) {
        for (const page of p.context.pages()) {
            if (page.isClosed() || hostOf(page) !== HOME_HOST) continue;
            if (!same((await homeState(page)).account, name)) continue;
            p.page = page;
            return did;
        }
        if (Date.now() >= end) check(false, `the sign-in did not end in the dock as ${name} in 120 s (pressed: ${did.join(", ") || "nothing"}); the tab is at ${p.page.url().slice(0, 140)}`);
        const tab = p.page;
        if (isSignIn(tab.url())) {
            const listed = row ? undefined : await rowOf(tab, name);
            const field = tab.locator("#view-welcome:not([hidden]) #start-name");
            if (listed) {
                await press(p, tab, tab, listed.row, `the sign-in page: "${listed.words}"`);
                row = true;
                did.push(`the sign-in page's "${listed.words}"`);
                continue;
            }
            if (!row && !typed && (await field.isVisible().catch(() => false))) {
                await type(p, tab, tab, field, name, "the sign-in page: the name");
                await press(p, tab, tab, '#start-form button[type="submit"]', "the sign-in page: its form's button");
                typed = true;
                did.push("the sign-in page's form: the name typed, its button");
                continue;
            }
        }
        for (const v of p.context.pages()) {
            if (v.isClosed() || hostOf(v) !== VAULT_HOST) continue;
            if (!(await v.locator("#act:not([hidden])").isVisible().catch(() => false))) continue;
            const title = words(await v.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
            const label = words(await v.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
            // (The vault's page offers its one button where the passkey was asked for before a press: once per screen.)
            if (`${title}/${label}` === acted) continue;
            acted = `${title}/${label}`;
            await press(p, v, v, "#act", `the vault's page, "${title}"`);
            did.push(`the vault's "${label}"`);
        }
        await new Promise((next) => setTimeout(next, 100));
    }
};

// ------------------------------------------------------------------ a, b, c: a visitor
const visitorPart = async (p) => {
    const { page } = p;
    // WHERE THEY COME FROM: the network's front page, which anybody is shown. (So that Back, at the end, has somewhere to go.)
    await page.goto(`${WWW}/`, { waitUntil: "domcontentloaded" });
    if (!need(p, hostOf(page) === WWW_HOST, `the network's front page is not what the tab shows: it is at ${page.url().slice(0, 140)}`)) return;

    // a. THE DOCK, AT THE APP'S ADDRESS, as nobody.
    let from = mark(p);
    await page.goto(`${HOME}${PLACE}`, { waitUntil: "domcontentloaded" });
    let frame = await shownToNobody(p, "a");
    if (!frame) return;
    console.log(`     ${p.tag} the dock's page on this chain is built as ${await builtAs(page)}`);
    let now = await spot(p);
    hold(
        p,
        "a1",
        now.drawn && !now.inert && !now.covered && now.note === "" && now.at === PLACE,
        `nobody signed in, the dock opened at ${PLACE}: the page of @${APP} came up (its own host answers nobody) and is what the window shows, with nothing of the dock's over it`,
        `the tab at ${now.at}; the page ${now.drawn ? "drawn" : "NOT DRAWN"}${now.inert ? ", TAKES NO PRESS" : ""}${now.covered ? ", COVERED" : ""}; the dock's line: ${now.note ? `"${now.note}"` : "none"}; the bar's account control: "${now.call}"`,
    );
    let seen = await buttonSeen(p, frame);
    hold(p, "a2", seen === "", `the page's own "Sign in" is in the window, and is the one primary action of the screen it shows nobody`, seen || `"${words(await frame.locator(BUTTON).innerText())}"`);
    const early = asksSince(p, from).filter((h) => h.want === "sign-in" || h.want === "switch" || h.want === "go");
    if (!need(p, early.length === 0 && !p.went.slice(from.went).some(isSignIn), `the page asked for sign-in by itself, before any press (${JSON.stringify(early)}): this walk is of a page that asks when its button is pressed`)) return;
    await picture(p, "a-the-apps-page");

    // b. ONE PRESS, on the page's own button.
    from = mark(p);
    const label = await press(p, page, frame, BUTTON, `the page of @${APP}, shown to nobody: its own "Sign in"`);
    const arrived = await page.waitForURL((u) => isSignIn(u.href), { timeout: T }).then(() => true, () => false); // prettier-ignore
    if (!hold(p, "b1", arrived, `ONE press, on the page's own "${label}": the tab is at the network's sign-in page`, arrived ? short(page.url()) : `THE TAB IS AT ${page.url().slice(0, 140)}; the dock was sent ${JSON.stringify(asksSince(p, from))}; ${JSON.stringify(await spot(p))}`)) {
        console.log(`     ${p.tag} not reached: b2, b3, b4, and all of c`);
        return;
    }
    const given = givenTo(p, from);
    hold(p, "b2", given.app === "home" && given.path === PLACE && given.asked === "1" && given.times <= 1, `the place to come back to, as the sign-in page was given it, is the dock's own address for the app (app=home, path=${PLACE}; asked=1: a round somebody asked for)`, givenSaid(given));
    const lines = p.heard.slice(from.heard).filter((h) => h.note !== undefined);
    const going = lines.filter((n) => GOING.test(n.note));
    // WHAT TURNS IT RED: a dock that takes the tab away and says nothing over the place, or leaves the page that asked drawn under its words.
    hold(
        p,
        "b3",
        going.length > 0 && lines.every((n) => n.presses === 0 && !LINE.test(n.note)) && going[0].greeted === true && !going[0].drawn && going[0].inert && !going[0].keys,
        "on the way the dock said over the place that it was taking them to the sign-in page, with no press of its own in its words; from the asking on, the page that asked was not drawn and took no press and no key",
        going.length ? `"${going[0].note}" (the page under it: ${going[0].drawn ? "DRAWN" : "not drawn"}, ${going[0].inert ? "takes no press" : "TAKES PRESSES"}, ${going[0].keys ? "HAS THE KEYS" : "has no keys"})` : `the dock said ${lines.length ? JSON.stringify(lines.map((n) => n.note)) : "nothing"} over the place`,
    );
    let cost = await costOf(p, from);
    hold(p, "b4", cost.presses === 1 && cost.top.length === 0 && cost.prompts.length === 0 && cost.pushes === 0, "what it took: that one press, in the app's own page; no press in the dock or at the top of any page, no passkey prompt, no transaction", costSaid(cost));
    // (The sign-in page is the network's own, with its form: said, and no check of this walk's.)
    const form = await page
        .locator("#view-welcome:not([hidden]) #start-name")
        .waitFor({ state: "visible", timeout: 15000 })
        .then(() => true, () => false); // prettier-ignore
    console.log(`     ${p.tag} the sign-in page ${form ? "shows its form to log in" : `shows no form to log in: "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 200)}"`}`);
    await picture(p, "b-the-sign-in-page");

    // c. BACK, nobody still.
    from = mark(p);
    await page.goBack({ waitUntil: "commit" }).catch(() => null);
    const back = await soon(async () => {
        const at = await spot(p);
        if (at.account !== null || at.at !== PLACE) return undefined;
        if (LINE.test(at.note)) return { line: true, at };
        if (at.active !== APP || at.greeted !== true || !at.drawn) return undefined;
        const its = await slotFrame({ page }, APP).catch(() => undefined);
        return its && (await its.locator(BUTTON).isVisible().catch(() => false)) ? { line: false, at, frame: its } : undefined;
    });
    if (!need(p, back, `Back from the sign-in page: the visitor is not at ${PLACE} as nobody, with the app's page or the dock's line in front (the tab is at ${page.url().slice(0, 140)}; ${JSON.stringify(await spot(p))})`)) return;
    const again = p.went.slice(from.went).filter(isSignIn).length;
    // (What follows is counted from here: the way back is behind.)
    from = mark(p);
    const how = back.at.restored ? "the browser showed the dock's page again as it was" : "the dock's page was loaded anew";
    if (back.line) {
        // (Shown again as it was while it was leaving: the page that asked is under the dock's line already, and has no
        // button to press. Loaded anew, a line over a page that has asked for nothing is a fault.)
        hold(p, "c1", back.at.restored && again === 0, "Back from the sign-in page: at the place again, nobody still; the page that asked is under the dock's line already, and coming back took nobody anywhere", `${how}; "${back.at.note}"; the tab was sent to the sign-in page ${again} time(s) on the way back`);
        now = back.at;
    } else {
        frame = back.frame;
        seen = await buttonSeen(p, frame);
        hold(
            p,
            "c1",
            !back.at.inert && !back.at.covered && back.at.note === "" && again === 0 && seen === "",
            `Back from the sign-in page: at the place again, nobody still; the app's page is shown again, its "Sign in" in the window; coming back took nobody anywhere`,
            `${how}; the dock's line: ${back.at.note ? `"${back.at.note}"` : "none"}; the dock ${back.at.kept === null ? "keeps nothing of having taken them" : "keeps that it took them from here"}${seen ? `; ${seen}` : ""}; the tab was sent to the sign-in page ${again} time(s) on the way back`,
        );
        // THE SAME BUTTON AGAIN, at the same place, within the ten minutes.
        from = mark(p);
        await press(p, page, frame, BUTTON, `back at the place, the page's own "Sign in" a second time`);
        const then = (await soon(async () => (isSignIn(page.url()) ? "away" : LINE.test((await spot(p)).note) ? "line" : undefined), 30000)) ?? "never";
        now = await spot(p);
        // WHAT TURNS IT RED: a dock that starts a round at every asking of a page's (a visitor who came back to decide is taken away again by the next press).
        if (
            !hold(
                p,
                "c2",
                then === "line",
                "the same button pressed again at the same place, within the ten minutes: NO SECOND ROUND: the dock's line is over the place, and the tab is not taken to the sign-in page again",
                then === "line" ? `"${now.note}"` : then === "away" ? `THE TAB IS AT ${page.url().slice(0, 140)}` : `the dock's line never came; the dock was sent ${JSON.stringify(asksSince(p, from))}; ${JSON.stringify(now)}`,
            )
        ) {
            console.log(`     ${p.tag} not reached: c3, c4, c5, c6, c7`);
            return;
        }
    }
    await picture(p, "c-the-docks-line");
    const call = await inView(page, page.locator("#me"), "the bar's account control").then(() => "", (e) => String(e.message)); // prettier-ignore
    hold(p, "c3", LINE.test(now.note) && now.note.includes(CALL) && now.presses === 0 && now.call === CALL && call === "", `the dock's line points to the bar's call ("${CALL}"), with no press of its own; the bar's call is in the window`, `"${now.note}"; ${now.presses} press(es) in the line; the bar's account control: "${now.call}"${call ? `; ${call}` : ""}`);
    hold(p, "c4", now.frame && !now.drawn && now.inert && now.covered, "under the line the app's page is not drawn and takes no press", `the page ${now.drawn ? "DRAWN" : "not drawn"}, ${now.inert ? "takes no press" : "TAKES PRESSES"}, ${now.covered ? "the dock's cover over its place" : "NO COVER OVER ITS PLACE"}`);
    const since = p.heard.slice(from.heard);
    const sent = p.went.slice(from.went);
    // (THE TAB STAYS, held by what did happen: the dock's own ears heard the asking arrive, the dock rules on an asking
    // at once, and its ruling is before it: the line, no words that it is taking them, no place kept for a round.)
    hold(
        p,
        "c5",
        now.at === PLACE && now.account === null && (back.line || askedByThePage(p, from)) && !since.some((h) => h.note !== undefined && GOING.test(h.note)) && now.kept === null && sent.length === 0,
        "THE TAB STAYS: the dock heard the page's asking and ruled on it at once: it did not say it was taking them, the tab was sent nowhere, and nothing is kept of having taken them (asked for again after this, they are taken)",
        `the tab at ${now.at}; the dock was sent ${JSON.stringify(asksSince(p, from).map((h) => `${h.want} from @${h.slot} at ${h.asks}, knowing ${h.known}`))}; the tab was sent to ${sent.length ? sent.map(short).join(", ") : "nothing"}; kept: ${now.kept ?? "nothing"}`,
    );
    cost = await costOf(p, from);
    hold(p, "c6", cost.presses === (back.line ? 0 : 1) && cost.top.length === 0 && cost.prompts.length === 0 && cost.pushes === 0, `what it took: ${back.line ? "no press" : "the one press, in the app's own page"}; no passkey prompt, no transaction`, costSaid(cost));
    // BACK AGAIN LEAVES THE DOCK: the front page they came from.
    await page.goBack({ waitUntil: "commit" }).catch(() => null);
    const left = await soon(async () => hostOf(page) === WWW_HOST, 30000);
    hold(p, "c7", !!left, "Back again leaves the dock: the tab is at the network's front page, where they came from", `the tab is at ${short(page.url())}`);
};

// ------------------------------------------------------------------ d, e: somebody with an account
const accountPart = async (p, name) => {
    // THE FOOTING: an account, made as a person makes one (from the network's front page), then signed out by Home's
    // own menu. Their passkey stays on their device. (Signed up in a wide window; given the walk's size here.)
    console.log(`     ${p.tag} footing: ${await signUp(p, name)}`);
    await press(p, p.page, p.page, (await accountMenu(p)).locator('[data-do="sign-out"]:visible').first(), "the account menu: Sign out");
    await until("Home as nobody, after signing out", async () => hostOf(p.page) === HOME_HOST && (await p.page.evaluate(() => !!window.__home && window.__home.account === null).catch(() => false)));
    if (NARROW) await p.page.setViewportSize(VIEW);
    console.log(`     ${p.tag} footing: signed out by Home's own menu; their device holds ${(await p.passkeys()).length} passkey(s)`);

    // d. SIGNED OUT, AT THE APP'S ADDRESS: one press, the sign-in page, signed in there, and back.
    await p.page.goto(`${HOME}${PLACE}`, { waitUntil: "domcontentloaded" });
    const frame = await shownToNobody(p, "d");
    if (!frame) return;
    const seen = await buttonSeen(p, frame);
    let from = mark(p);
    const label = await press(p, p.page, frame, BUTTON, `the page of @${APP}, shown to nobody: its own "Sign in"`);
    const arrived = await p.page.waitForURL((u) => isSignIn(u.href), { timeout: T }).then(() => true, () => false); // prettier-ignore
    const given = givenTo(p, from);
    if (
        !hold(
            p,
            "d1",
            arrived && seen === "" && given.app === "home" && given.path === PLACE && given.asked === "1" && given.times <= 1,
            `signed out, their passkey on the device, the dock opened at ${PLACE}: ONE press on the page's own "${label}" (in the window), and the tab is at the network's sign-in page, given the dock's own address for the app to come back to`,
            arrived ? `${givenSaid(given)}${seen ? `; ${seen}` : ""}` : `THE TAB IS AT ${p.page.url().slice(0, 140)}; the dock was sent ${JSON.stringify(asksSince(p, from))}`,
        )
    ) {
        // (Where the tab is at the sign-in page all the same, the walk goes on: what was wrong is said above.)
        if (!arrived) return void console.log(`     ${p.tag} not reached: d2, d3, d4, d5, and all of e`);
    }
    const did = await signInAs(p, name);
    let cost = await costOf(p, from);
    hold(
        p,
        "d2",
        cost.prompts.length >= 1 && cost.prompts.every((x) => x === "get@vault") && cost.pushes === 0,
        `signed in there by passkey as ${name}: the passkey is asked for at the vault's own page and nowhere else, and nothing is sent to the chain`,
        `pressed after the app's "Sign in": ${did.join(", ") || "nothing"}; ${costSaid(cost)}`,
    );
    const after = await settled(p, name);
    const st = after.st;
    hold(p, "d3", after.done && same(st?.account, name) && atThePlace(st), `BACK AT THE SAME PLACE AS THAT ACCOUNT (${name}, by its number)${NOT_ON_HOME}`, inFrontSaid(st));
    if (st?.active === APP) {
        const mine = await slotFrame({ page: p.page }, APP);
        const told = await toldTo(mine).catch((e) => `(not asked: ${e?.message ?? e})`);
        const screen = await soon(() => mine.evaluate(() => ["signed-out", "new", "ready"].find((id) => document.getElementById(id) && !document.getElementById(id).hidden)), 30000);
        hold(p, "d4", st.drawn && !st.covered && st.note === "" && same(told, name) && !!screen && screen !== "signed-out", "what is in front is the app's own page, drawn, with nothing of the dock's over it: it is told the account (by number) and no longer says to sign in", `the page is told ${told}; its screen: ${screen ?? "none"}`);
    } else {
        hold(p, "d4", !!st && !st.active && st.stray === APP && st.strayLine !== "", "what is in front is the dock's own line and no app's page: the app is not on the account's Home, and the line says how it is added (NOT RUN (written by reading))", st ? `the dock's line: "${st.strayLine}"; in front: ${st.active ? `the page of @${st.active}` : "no app"}` : "the tab is not the dock's");
    }
    const visitors = p.heard.slice(from.heard).filter((h) => h.note !== undefined && h.known === "somebody" && (GOING.test(h.note) || LINE.test(h.note)));
    hold(p, "d5", !!st && st.kept === null && visitors.length === 0 && !GOING.test(st.note) && !LINE.test(st.note), "signed in, the dock keeps nothing of having taken them, and none of its words for a visitor is over the place", st ? `kept: ${st.kept ?? "nothing"}; the dock's words for a visitor since they are known: ${visitors.length ? JSON.stringify(visitors.map((n) => n.note)) : "none"}` : "the tab is not the dock's");
    await picture(p, "d-back-as-the-account");

    // e. SIGNED IN, THE SAME ADDRESS OPENED AGAIN.
    from = mark(p);
    await p.page.goto(`${HOME}${PLACE}`, { waitUntil: "domcontentloaded" });
    const then = await settled(p, name);
    const sent = p.went.slice(from.went);
    const said = p.heard.slice(from.heard).filter((h) => h.note !== undefined && (GOING.test(h.note) || LINE.test(h.note)));
    hold(
        p,
        "e1",
        then.done && hostOf(p.page) === HOME_HOST && sent.every((u) => new URL(u).host === HOME_HOST) && said.length === 0 && then.st.kept === null,
        `signed in as ${name}, the same address opened again: NEVER TAKEN ANYWHERE: the tab stays in the dock, the sign-in page is asked for by nothing, the dock says none of its words for a visitor and keeps no place for a round`,
        `the tab was sent to ${sent.map(short).join(", ") || "nothing"}; the dock's words for a visitor: ${said.length ? JSON.stringify(said.map((n) => n.note)) : "none"}; kept: ${then.st?.kept ?? "nothing"}`,
    );
    hold(p, "e2", same(then.st?.account, name) && atThePlace(then.st) && then.st.active === st?.active, `still ${name} (by its number), at the same place, with the same in front as after signing in${NOT_ON_HOME}`, inFrontSaid(then.st));
    cost = await costOf(p, from);
    hold(p, "e3", cost.presses === 0 && cost.top.length === 0 && cost.prompts.length === 0 && cost.pushes === 0, "what it took: no press, no passkey prompt, no transaction", costSaid(cost));
    await picture(p, "e-signed-in-again");
};

// ------------------------------------------------------------------ the walk
const began = Date.now();
console.log(`an app's own page asks the dock for sign-in, on a chain: ${ENGINE} ${VIEW_TEXT}; the app is @${APP} at ${PLACE}, its button ${BUTTON}; Home is ${HOME}`);
console.log(`the two who sign in: ${kindOf(NAMES.readable)}; ${kindOf(NAMES.hashed)}`);
console.log(`"with no press" is not walked here: no app on head asks for sign-in by itself, so the asking is one press on the app's own "Sign in" (the made-up network's walk, visitor-asks.mjs, shows an asking with nobody's press)`);
try {
    if (PARTS.includes("visitor")) {
        const visitor = await someone("visitor", VIEW);
        await part(visitor, `a, b, c: a visitor at ${PLACE}`, () => visitorPart(visitor));
    }
    for (const kind of ["readable", "hashed"]) {
        if (!PARTS.includes(kind)) continue;
        const p = await someone(kind, WIDE);
        await part(p, `d, e: ${NAMES[kind]} (a name that is ${kind === "hashed" ? "stored hashed" : "readable"}), signed out and then signed in, at ${PLACE}`, () => accountPart(p, NAMES[kind]));
    }
} catch (e) {
    counts.fail += 1;
    console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
} finally {
    await closeBrowser();
    // (With no part run, nobody was at the chain: its keeper is asked nothing either.)
    const refused = people.length ? await refusedNames() : [];
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    if (people.length) console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE} ${VIEW_TEXT}] every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const p of people) if (p.cost) console.log(`cost [${ENGINE} ${VIEW_TEXT}] ${p.cost}`);
    const pressed = people.length ? (reds.length ? [0, 1] : [1, 0]) : [0, 0];
    console.log(`visitor asks on a chain ${ENGINE} ${VIEW_TEXT}: ${counts.ok + pressed[0]} held, ${counts.fail + pressed[1]} failed, ${((Date.now() - began) / 1000).toFixed(0)} s${people.length ? "" : " (no part was run)"}`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
