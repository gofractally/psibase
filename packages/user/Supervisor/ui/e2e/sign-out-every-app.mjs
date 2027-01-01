// HOME'S "SIGN OUT" ENDS THE ACCOUNT'S SESSION AT EVERY APP (host/sign-out.ts), walked on a node as a person does
// it: one browser, two people one after the other. Headless, one window size (1280x800).
//
//   1. ONE signs up by passkey from Home: the bar's "Sign in", the provider's button on the sign-in page's first
//      screen, the sign-up service's page, and the name chosen on the invitation's own page.
//   2. ONE opens the wallet and Profile AT THEIR OWN ADDRESSES, in a tab, as a bookmark or a link from outside Home
//      opens them (an app shown inside Home takes no session of its own; one opened at its own address does). WHICH
//      HOSTS THEN HOLD A SESSION AS ONE is read from the browser's own cookies and written down: Home's, the
//      wallet's and Profile's. Each is asked who it takes the browser for, and says ONE.
//   3. ONE presses Home's "Sign out", in the account's menu. Home is nobody's, and the sign-in page asked nothing.
//      WHAT IS IN TRANSIT AT THE VAULT'S HOST ENDS WITH IT (gofractally/psibase#3641; 3a and 3b: SEEN TO HOLD IN
//      BOTH ENGINES, in Chromium and in Playwright's WebKit, each with the node's identity gate on: WHAT WAS SEEN,
//      below). 3a, before the press: a note is left in transit at the vault's host, as the vault's frame in the
//      sign-in page leaves one (which account was chosen for an app: no key), and the browser then holds the cookie
//      of that slot. 3b, after it: the vault's host was asked to end its session; the cookie of the slot is gone
//      long before its own two minutes are up, which only the node's answer to a request that carried it does (no
//      script reads or writes that cookie), so the request left with the browser's cookies and was answered,
//      whatever became of the frame that made it; and the slot gives nothing. OF A COOKIE OF A SLOT THE WALK READS
//      THE NAME AND NEVER THE VALUE, there and in the request's own record. A RUN SO SLOW THAT 3b LOOKS 90 s OR MORE
//      AFTER THE NOTE WAS LEFT cannot tell the node's answer from the cookie's own end: where nothing it looked at
//      failed, 3b then says NOT JUDGED, in a line that is neither ok nor FAIL, and the walk's last line says that a
//      step was not judged.
//   4. THE DECIDING STEP, for every host written down in 2, before any other page is opened:
//        - the browser holds no session cookie for the host any more;
//        - `GET /common/whoami` with the browser's cookies answers {"account":null};
//        - the same request with THE TOKEN THE COOKIE HELD put back answers {"account":null}: the token itself is
//          retired at the node, so a copy of it is worth nothing;
//      and the sign-in pages' record says of no app that it is entered as ONE, and lists ONE as signed out.
//      Then each app's own address is opened in a tab: it does not come up as ONE, and nothing offers
//      "Continue as ONE" (the way back is "Log in as ONE", which takes the passkey).
//   5. TWO signs up at Home in the same browser. Each of those apps, opened by TWO from Home, names TWO; its host,
//      asked from that page each time it is looked at, never answers as ONE; no cookie of that host names ONE; and
//      Home asks nothing. Opened by TWO at its own address it is TWO's. THE SUPERVISOR'S OWN HOST IS NO APP: Home
//      has no icon for it and a person opens it nowhere. Where it is among the hosts written down in 2, it is not
//      opened from Home: it is asked directly, as soon as TWO is in Home, and is not ONE's.
//   6. ONE comes back: "Log in to another account" in Home's menu, the row "Log in as ONE", ONE touch of the
//      passkey. Home is ONE's again, and the wallet opened from Home then shows ONE's.
//   7. THE SUPERVISOR'S OWN HOST, which the sign-in pages' record never lists. A log-in by passkey (6) signs that host
//      in as ONE; a sign-up (1) does not, so the sign-out of 3 says nothing of it. 7a: that host holds a session as
//      ONE, and names ONE when asked with the browser's cookies and with the token alone. 7b: ONE presses "Sign out"
//      again. 7c: the three things of step 4, held of the supervisor's own host, before any other page is opened.
//      WHERE THE BROWSER KEEPS THE FRAME UNDER HOME'S PAGE APART from the sign-in pages' storage (the frame says so
//      itself, by noting the account for them), the token is in a key store that frame cannot reach: the third thing
//      is then held once ONE has opened the sign-in page from Home, which is what gives the token up there.
//
// Every press is made where the thing is drawn, once it is at rest; one that is not inside the window without
// scrolling, or has something else drawn over it, is a RED (said, and the walk fails). Each step says how many
// presses it took (a click on a field to type in it is one), what was asked of the passkey, and how many
// transactions the browser pushed. A step of 4 or 5 that fails does not stop the walk: every host is said.
// THE WALK ENDS WITH STATUS 0 where every step passed, 1 where a step failed or a press was a RED, and 3 where
// nothing failed and a step could not judge what it holds (NOT JUDGED): such a run is run again.
//
// THE OTHER WALK, REFUSE=<app>: A HOST THAT WILL NOT END ITS SESSION. Steps 1 and 2 as above, then, instead of 3 to 6:
//   R1. The refusal is PLANTED BY THIS PROGRAM, in the browser: the one request that tells that app's host to drop
//       its session cookie is answered 500 and never reaches the node. ONE presses "Sign out". Home does NOT take it
//       as done: the window is taken to the sign-in page, which asks.
//   R2. Every other host is ended all the same (the three things of step 4), and the app that refused stays NOTED
//       for the sign-in pages.
//   R3. The refusal is lifted. ONE answers "Log out" and opens the next sign-in page from Home: the app's session is
//       ended there (the three things of step 4), and it is noted no longer.
//
// NOT COVERED HERE (host/sign-out.ts says what becomes of each; unit tests hold them):
//   - a second window of Home left open on an app while the first signs out;
//   - the tab closed while the sign-out is under way;
//   - a host that goes on refusing (here the refusal is lifted before the next sign-in page);
//   - an app whose session the sign-in pages' key store never heard of;
//   - a browser that keeps a framed page's storage apart from the sign-in pages' own, for the apps of steps 2 to 5
//     (step 7 holds the supervisor's own host there too).
// AND NOT THIS CHANGE'S: an app that TWO entered at its own address stays TWO's there after ONE logs in at Home
// over TWO, who never signed out. Each app's own address has a session of its own.
//
// THE PASSKEY. Chromium: its own virtual passkey device, which is ONE WINDOW'S, and a passkey copied to another
// window no longer gives its secret. So ONE's return (6) is made in the window ONE's passkey was made in: TWO's
// window is closed first, and Home is opened in ONE's. A person's device has no such limit. WebKit
// (WALK_BROWSER=webkit) is Playwright's WebKit, which is not Safari, with a software passkey
// (Vault e2e/soft-passkey.mjs), because it has no passkey device to drive.
//
// THE CHAIN is any whose sign-up is open with a way that asks nothing of a person but a name: the first provider on
// the sign-in page's first screen, and the first on the sign-up service's page, lead to an invitation's page. One
// invitation of the sign-up service is used for each account made: two by the walk, one by the other walk.
// ITS NODE'S IDENTITY GATE MUST REQUIRE A SESSION (x-http's `identity_gate`; packages/local/XHttp/src/XHttp.cpp,
// `identityGate`): an app's own address, opened by a browser with no session there, is then answered with the way
// to the sign-in page before any page is served, which is the road step 2 takes and step 4 judges. A test node has
// the gate off unless an admin set it. With it off the wallet's own address serves its page to nobody, Profile's
// has nothing to press that leads to sign-in, and step 2 fails (that was seen on one chain: step 2 failed where
// the wallet's own address served its page to nobody; with the gate set on, every step ran).
// IN WEBKIT THE CHAIN'S NAME DECIDES TOO. To WebKit every *.localhost host is a site of its own, and the sign-up's
// last step, from the vault's window into Home, does not end there (Home ui/e2e/figures.mjs, its header): the
// account is made, the window rests at the sign-in page's form, and step 1 fails. That was seen, on such a name.
// On a name under one registered name the walk was seen to run to its end in WebKit.
//
// WHAT WAS SEEN, each time on a node whose identity gate requires a session and whose Home is not this tree's:
//   - Chromium, on a name under .localhost: every step ok, 3a, 3b and all of 4 among them, and one RED: in 7b,
//     with two accounts on the device, that Home's "Sign out" row is drawn past the window's lower edge. It was
//     brought into view and pressed, and 7b held. With REFUSE: every step ok, no RED.
//   - WebKit (Playwright's), on a name under one registered name: every step ok, 3a, 3b and all of 4 among them,
//     and the same one RED, at the same row. On a name under .localhost: step 1 failed, as said above.
//   - WebKit with REFUSE, on a name under one registered name: NOT RUN GREEN. R1 and R2 were ok; R3's first line
//     failed (the app still noted for the sign-in pages); R3's three things of that host were ok, and no session
//     was left. WHY, AS READ AND NOT SEEN: R3 reads the note the moment the refusing app's session cookie is gone,
//     and in WebKit that cookie was gone at R2 already, so the note is read before the sign-in page has had its
//     turn. The walk's route refused 2 requests there against 3 in Chromium. NOT SETTLED: why the planted refusal
//     meets one request fewer in WebKit. So the walk with REFUSE says nothing either way of the product in WebKit.
//   - NOT RUN: Safari itself; the iPhone simulator; Chromium on a name under one registered name.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [APPS=tokens,profiles] [SHOTS=<dir>]
//   [REFUSE=profiles] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>]
//   [CHROME=<Chromium's executable>]
//       node sign-out-every-app.mjs <https-port>
//   APPS: the apps ONE opens at their own addresses, the wallet among them (default: tokens,profiles; each one an
//   app a new account has). At least two of them must then hold a session as ONE, or step 2 fails.
//   REFUSE: one of APPS; the other walk. Both are run: once without it, once with it.
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import path from "node:path";
import tls from "node:tls";
import { menuDrawnForGood, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "./first-contact.mjs";
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
const caDir = process.env.PSIBASE_CA;
if (!/^\d+$/.test(port ?? "") || !host || !caDir || !fs.existsSync(path.join(caDir, "ca.pem"))) {
    console.error("usage: PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds the CA's ca.pem> node sign-out-every-app.mjs <https-port>   (there are no defaults)");
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const W = 1280, H = 800;
const root = `${host}:${port}`;
const caPem = fs.readFileSync(path.join(caDir, "ca.pem"));
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const HOME = origin("home");
const WALLET = "tokens";
/** The supervisor's own host: one that can hold a session as an account, and no app a person opens (steps 5 and 7). */
const OWN = "supervisor";
const APPS = (process.env.APPS ?? `${WALLET},profiles`).split(",").map((name) => name.trim()).filter(Boolean);
/** REFUSE=<one of APPS>: the other walk, of a host that will not end its session (the header says what it holds). */
const REFUSE = process.env.REFUSE?.trim() || undefined;
if (REFUSE && !APPS.includes(REFUSE)) {
    console.error(`REFUSE=${REFUSE}: not one of the apps opened (${APPS.join(", ")})`);
    process.exit(2);
}
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
// (A free name: nine characters with a digit. Of common letters only: a name of rare ones may not fit an account's.)
const ONE = readableName("one1");
const TWO = readableName("two1");
console.log(`names: ONE = ${kindOf(ONE)}; TWO = ${kindOf(TWO)}`);
const tag = `[${ENGINE} ${W}x${H}]`;

// ------------------------------------------------------------------ the count
let passed = 0, failed = 0, notJudged = 0, presses = 0;
// (The reds are kept in the walks' library's `reds`: what its press says of a row of Home's menus is among this walk's.)
/**
 * What a step throws where IT COULD NOT JUDGE what it holds, for a reason that is this run's and not the product's
 * (the run was too slow for what the step reads). The step is then neither passed nor failed: it is said in a line
 * of its own, counted apart, and the walk's last line says that a step was not judged.
 */
class NotJudged extends Error {}
/** Every request made of the passkey, in order: { op, at, immediate, ok }. */
const asked = [];
/** Every transaction the browser pushed: the node's answer. */
const pushes = [];
/** What the pages said (warnings, errors) and what was asked and not answered, for a failure's report. */
const said = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let context, browser, page;
const promptsSince = (from) => asked.slice(from).filter((a) => a.ok || !a.immediate).map((a) => `${a.op}@${a.at.split(".")[0]}${a.ok ? "" : "(refused)"}`);
/**
 * A step. `fatal`: the walk cannot go on without it. Otherwise the walk goes on, and fails at its end. A step that
 * could not judge (`NotJudged`) is neither `ok` nor `FAIL`, whatever `fatal` says: the walk goes on.
 */
const step = async (label, fn, { fatal = true } = {}) => {
    const from = { presses, asked: asked.length, pushes: pushes.length, said: said.length, at: Date.now() };
    const took = () => `${presses - from.presses} presses, passkey [${promptsSince(from.asked).join(", ")}], ${pushes.length - from.pushes} transactions, ${((Date.now() - from.at) / 1000).toFixed(1)} s`;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${out ? ` — ${out}` : ""} (${took()})`);
        return true;
    } catch (e) {
        if (e instanceof NotJudged) {
            notJudged += 1;
            console.log(`NOT JUDGED ${tag} ${label} — ${e.message.slice(0, 3000)} (${took()})`);
            return false;
        }
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)} (${took()})`);
        let n = 0;
        for (const p of context?.pages() ?? []) {
            if (shots) await p.screenshot({ path: `${shots}/fail-${ENGINE}-${failed}-${n++}.png` }).catch(() => {});
            console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        }
        for (const line of said.slice(from.said).slice(-30)) console.log(`     ${line}`);
        if (fatal) await finish();
        return false;
    }
};
// (THE LAST LINE. Where a step could not judge what it holds, it says so: such a run has not shown what that step is
// for, whatever else passed. It then ends with a status of its own, 3, where nothing failed: neither 0 nor 1.)
const finish = async () => {
    const unjudged = notJudged ? `, ${notJudged} NOT JUDGED (a step could not judge what it holds: this run does not say it, run the walk again)` : "";
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED${unjudged}; ${presses} presses, ${pushes.length} transactions, the passkey asked: ${promptsSince(0).join(", ") || "never"}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : notJudged ? 3 : 0);
};

// ------------------------------------------------------------------ the browser
// Chromium is told the public key of the node's own certificate, which is first CHECKED AGAINST THE CA here, and
// that the network's names are this machine and no other name is anywhere. WebKit cannot be told a key: its pages
// accept the node's certificate (checked against the CA all the same), and the names are looked up as the machine
// does.
const nodeKey = await new Promise((resolve, reject) => {
    const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${host}`, ca: caPem }, () => {
        const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
        socket.end();
        resolve(key);
    });
    socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA in ${caDir} for home.${host}: ${e.message}`)));
});
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: H } });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    browser = await pw.chromium.launch({
        executablePath: exe,
        headless: true,
        args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(nodeKey).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, "--disable-features=LocalNetworkAccessChecks"],
    });
    context = await browser.newContext({ viewport: { width: W, height: H } });
}

// ------------------------------------------------------------------ the passkey
// WebKit: one software device for the browser. Chromium: a virtual device for each window, given the passkeys the
// windows before it hold (without their secrets: see the head).
const soft = ENGINE === "webkit" ? await softPasskeys(context, { prf: true }) : undefined;
const devices = new Map();
const equip = async (p) => {
    if (soft) return;
    const cdp = await context.newCDPSession(p);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    const has = new Set();
    for (const [other, device] of devices) {
        if (other.isClosed()) continue;
        const held = await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId }).catch(() => ({ credentials: [] }));
        for (const credential of held.credentials) {
            if (has.has(credential.credentialId)) continue;
            has.add(credential.credentialId);
            await cdp.send("WebAuthn.addCredential", { authenticatorId, credential }).catch(() => {});
        }
    }
    devices.set(p, { cdp, authenticatorId });
};
// Every request a page makes of the passkey is counted where the page makes it, in both engines.
await context.exposeBinding("__walkPasskey", (_source, text) => void asked.push(JSON.parse(text)));
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    const where = Object.getPrototypeOf(navigator.credentials);
    if (where.__walkEars) return;
    where.__walkEars = true;
    for (const op of ["create", "get"]) {
        const real = where[op];
        where[op] = function (options) {
            if (!options?.publicKey) return real.call(this, options);
            const note = (ok) => {
                try {
                    window.__walkPasskey(JSON.stringify({ op, at: location.host, immediate: options.uiMode === "immediate", ok }));
                } catch {
                    // The walk is gone.
                }
            };
            return real.call(this, options).then(
                (made) => (note(true), made),
                (e) => {
                    note(false);
                    throw e;
                },
            );
        };
    }
});

// ------------------------------------------------------------------ ears
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
const at = () => new Date().toISOString().slice(11, 23);
const waiting = new Map();
context.on("request", (r) => waiting.set(r, { since: Date.now(), what: `${r.method()} ${r.url().slice(0, 160)}` }));
context.on("requestfinished", (r) => waiting.delete(r));
context.on("requestfailed", (r) => {
    waiting.delete(r);
    said.push(`${at()} [request failed] ${r.method()} ${r.url().slice(0, 160)} (${r.failure()?.errorText ?? "no reason"})`);
});
context.on("response", async (response) => {
    const request = response.request();
    // (And every hand-over between the vault's documents, whatever was answered: where a sign-up does not end in Home, these say why.)
    if (response.status() >= 400 || response.url().includes("/common/transit/")) said.push(`${at()} [http ${response.status()}] ${request.method()} ${response.url().slice(0, 160)}`);
    if (request.method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
    pushes.push({ status: response.status(), at: new URL(response.url()).host });
});
/** What has been asked and not answered for longer than `ms`: what a page that does not go on is waiting for. */
const unanswered = (ms = 5000) => [...waiting.values()].filter((w) => Date.now() - w.since > ms).map((w) => `${Math.round((Date.now() - w.since) / 1000)} s: ${w.what}`);
/** The cookies of the vault's host that hold what is in transit there, one for each slot. */
const TRANSIT = "__Host-TRANSIT-";
/** THE NAMES in a request's `Cookie` header. No value is kept: each is cut off as the header is read. */
const cookieNames = (header) => (header ?? "").split(";").map((pair) => pair.split("=")[0].trim()).filter(Boolean);
/**
 * EACH REQUEST THAT ASKED THE VAULT'S HOST TO END ITS SESSION, as the browser's own record has it: the document that
 * made it (`by`; null where the record names none), the names of the cookies it left with (`names`; null while, or
 * where, the record gives no headers for it), and the status of its answer (`answered`; null while, or where, the
 * record has none: the page that made the request may be gone by then). Neither of the last two is waited for here.
 */
const endsAsked = [];
context.on("request", (r) => {
    if (r.method() !== "POST" || r.url().split(/[?#]/)[0] !== `${origin("vault")}/common/end-session`) return;
    const noted = { by: null, names: null, answered: null };
    try {
        noted.by = short(r.frame().url());
    } catch {
        // (No document is named for it.)
    }
    endsAsked.push(noted);
    void r.allHeaders().then((headers) => void (noted.names = cookieNames(headers.cookie)), () => {});
    void r.response().then((reply) => void (noted.answered = reply ? reply.status() : null), () => {});
});
let opened;
/** Where each tab's own document went, in order, of EVERY tab; and beside each the tab it was (`navTabs`, as long). */
const navs = [];
const navTabs = [];
/** The tabs THIS PROGRAM opens for itself: to ask the vault's host as a script of its own (`asVault`), and to read the sign-in pages' record (`record`). No window of the person's. */
const ownTabs = new Set();
/** `navs` from the `from`th on, WITHOUT what this program's own tabs did: where the person's windows went. */
const wentSince = (from) => navs.slice(from).filter((_, i) => !ownTabs.has(navTabs[from + i]));
const listen = (p) => {
    p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && said.push(`${at()} [console.${m.type()} at ${short(p.url())}] ${m.text().slice(0, 300)}`));
    p.on("pageerror", (e) => said.push(`${at()} [page error at ${short(p.url())}] ${String(e?.message ?? e).slice(0, 300)}`));
    p.on("framenavigated", (f) => {
        if (f !== p.mainFrame()) return;
        navs.push(short(f.url()));
        navTabs.push(p);
    });
};
context.on("page", (p) => {
    listen(p);
    if (page && p !== page) opened = p;
});
page = await context.newPage();
await equip(page);
// (A window a page opens: it has the device before its first script runs.)
context.on("page", (p) => void equip(p).catch((e) => said.push(`${at()} [walk] a new window was given no passkey device: ${e.message}`)));

// ------------------------------------------------------------------ looking, then pressing where it is drawn
/**
 * Where a thing is drawn once it has stopped moving (a menu that opens slides into place). THIS WALK'S OWN, for what
 * is not a row of Home's menus: a page that goes to another address under the look is looked at again, which the
 * walks' library's `atRest` does not do.
 */
const atRest = async (p, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await p.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)))).catch(() => {});
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/**
 * A ROW OF ONE OF HOME'S MENUS is pressed by the library's own press: once its menu has stopped moving, where the row
 * is drawn then, and a row that Home drew anew under the look is found again. Counted as a press of this walk.
 */
const pressRow = async (p, selector, what) => {
    const label = await pressByTheLibrary({ tag, presses: 0 }, p, p, selector, what);
    presses += 1;
    return label;
};
/** A row of the account's menu: looked for once the menu is drawn for good (the library's wait), then pressed the same way. */
const pressMenuRow = async (p, selector, what) => {
    await menuDrawnForGood(p, "#panel-me.open", "the account's menu");
    return pressRow(p, selector, what);
};
/** A press, where the thing is drawn: shown, at rest, inside the window without scrolling, on top at its own centre. */
const press = async (p, selector, what) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(p, loc);
    const vp = p.viewportSize();
    if (!box || box.y < 0 || box.y + box.height > vp.height || box.x < 0 || box.x + box.width > vp.width) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}": at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(p, loc);
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (What is on top at its centre, where that is not the thing itself: said by its tag, id and class.)
    const over = await loc
        .evaluate((el) => {
            const r = el.getBoundingClientRect();
            const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (top && (el === top || el.contains(top) || top.contains(el))) return "";
            return top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}${typeof top.className === "string" && top.className ? `.${top.className.trim().split(/\s+/).join(".")}` : ""}` : "nothing of the page";
        })
        .catch(() => "");
    if (over) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" (on top: ${over})`);
    await p.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    presses += 1;
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        if (Date.now() > end) throw new Error(`${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 200)})` : ""}${unanswered().length ? `; asked and not answered: ${unanswered().slice(0, 6).join(" | ")}` : ""}`);
        await new Promise((next) => setTimeout(next, 150));
    }
};
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, apart: window.__home?.apart ?? null, active: window.__home?.active ?? null })).catch(() => ({}));
const atHomeAs = async (p, who) => !p.isClosed() && hostOf(p) === `home.${root}` && (await homeState(p)).account === who;
/** The frame of `app` in Home, or undefined. */
const frameOf = (p, app) => p.frames().find((f) => f.parentFrame() === p.mainFrame() && hostOf(f) === `${app}.${root}`);

// ------------------------------------------------------------------ the node, asked by this program
/** `GET <app's host><target>` with the cookies given, as a program on this machine asks: checked against the CA. */
const askNode = (app, target, cookie) =>
    new Promise((resolve, reject) => {
        const request = https.request({ host: "127.0.0.1", port: Number(port), servername: `${app}.${host}`, path: target, method: "GET", ca: caPem, headers: { Host: `${app}.${root}`, Accept: "application/json", ...(cookie ? { Cookie: cookie } : {}) } }, (reply) => {
            const chunks = [];
            reply.on("data", (c) => chunks.push(c));
            reply.on("end", () => resolve({ status: reply.statusCode, text: Buffer.concat(chunks).toString() }));
        });
        request.on("error", reject);
        request.setTimeout(15000, () => request.destroy(new Error("no answer in 15 s")));
        request.end();
    });
const SESSION = "__Host-SESSION";
/** The cookies the browser would send `app`'s host; `put`: one of them given another value (or added). */
const cookiesFor = async (app, put) => {
    const held = (await context.cookies(`${origin(app)}/`)).filter((c) => !put || c.name !== put.name).map((c) => `${c.name}=${c.value}`);
    return [...held, ...(put ? [`${put.name}=${put.value}`] : [])].join("; ");
};
/** Whose a session token says it is. */
const subOf = (token) => {
    try {
        return JSON.parse(Buffer.from(token.split(".")[1], "base64url").toString()).sub ?? null;
    } catch {
        return null;
    }
};
/** Every host of the network the browser holds a session cookie for, with whose it is: { app, sub, token }. */
const sessions = async () =>
    (await context.cookies())
        .filter((c) => c.name === SESSION && c.value && (c.domain === host || c.domain.endsWith(`.${host}`)))
        .map((c) => ({ app: c.domain.slice(0, -host.length - 1), sub: subOf(c.value), token: c.value }));
const whoami = async (app, cookie) => {
    const reply = await askNode(app, "/common/whoami", cookie);
    return `${reply.status} ${reply.text.trim().slice(0, 120)}`;
};
const NOBODY = '200 {"account":null}';
/** The sign-in pages' record (the supervisor's own storage), read from a document of that host that is no page. */
const record = async () => {
    const tab = await context.newPage();
    // (This program's own, as `asVault`'s is: wherever it is called, it is not told as a window of the person's. `wentSince`.)
    ownTabs.add(tab);
    try {
        await tab.goto(`${origin("supervisor")}/common/rootdomain`);
        return JSON.parse((await tab.evaluate(() => window.localStorage.getItem("psibase.accounts.v1"))) ?? "null");
    } finally {
        await tab.close().catch(() => {});
    }
};
/** Something asked of the vault's host as a script of its own asks: from a tab at an address of that host where it has no file. */
const asVault = async (fn, arg) => {
    const tab = await context.newPage();
    // (This program's own: what it does is not told as where a window of the person's went. `wentSince`.)
    ownTabs.add(tab);
    try {
        await tab.goto(`${origin("vault")}/assets/nothing-here`);
        return await tab.evaluate(fn, arg);
    } finally {
        await tab.close().catch(() => {});
    }
};
/** What is in transit at the vault's host, BY THE NAMES of the cookies of its slots: the walk reads no value of one. */
const inTransit = async () => (await context.cookies(`${origin("vault")}/`)).map((cookie) => cookie.name).filter((name) => name.startsWith(TRANSIT));

// ------------------------------------------------------------------ the sign-up, as a person takes it
/** The vault's window, from the press that opens it to `done()`. */
const throughVault = async (done, what, ms = 150000) => {
    const end = Date.now() + ms;
    let acted = "";
    for (;;) {
        if (await done()) return;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s; windows: ${context.pages().map((p) => short(p.url())).join(" | ")}${unanswered().length ? `; asked and not answered: ${unanswered().slice(0, 8).join(" | ")}` : ""}`);
        for (const v of context.pages()) {
            if (v.isClosed() || hostOf(v) !== `vault.${root}`) continue;
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's page, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's page: the passkey is kept");
        }
        await new Promise((next) => setTimeout(next, 300));
    }
};
/** From the sign-up service's page to Home as `name`, in the window the vault opens. Returns that window. */
const signUp = async (p, name) => {
    await p.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(p, "#providers button >> nth=0", "the sign-up service's page");
    await p.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await press(p, "form #handle:not([disabled])", "the invite's page, the name's field");
    await p.keyboard.type(name, { delay: 15 });
    await p.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    opened = undefined;
    await press(p, 'form button[type="submit"]', "the invite's page");
    let home;
    await throughVault(async () => {
        for (const each of context.pages()) if (await atHomeAs(each, name)) return (home = each), true;
        return false;
    }, `the sign-up did not end in Home as ${name}`);
    return home;
};

// ====================================================================== the walk
let first;
await step(`1. ${ONE} signs up by passkey from Home's "Sign in": in Home as ${ONE}`, async () => {
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page's first screen, the provider's button");
    const home = await signUp(page, ONE);
    // (The invite's page, which says the account is made, is closed: the person goes on in the window that is Home.)
    if (home !== page) await page.close().catch(() => {});
    page = first = home;
    return `Home: ${JSON.stringify(await homeState(page))}`;
});

// (`>> visible=true` after an attribute's brackets, never a colon and "visible": the page's stylesheet is made from
// every word in this folder that looks like a style's name, and brackets followed by that do. Written that way,
// in a selector or in a comment, this file would change the bytes of the page.)
/**
 * `app` opened from Home as a person opens it: by its icon on Home's home screen, which is brought to the front first
 * where it is not (another app is in front: the network's menu, "Home"). The icon is pressed under the rule of
 * `press`: one that is not in the window as it stands (on another page of the home screen) is a RED, and an app in a
 * folder has no icon there to press; these people have few apps and arrange none. Its frame.
 *
 * HOME HAS SHOWN SOMETHING OF ITS OWN FIRST: its home screen, or an app in front. Right after a sign-up Home shows
 * neither: only its bar over its plain ground, until the store has said which apps are the account's, and then the
 * welcome's first step comes to the front (Home's desk.ts `welcomeOnStart`, main.ts `stepWelcome`). A person has
 * nothing to go by in that moment and presses nothing; a walk that pressed the menu's "Home" then had the welcome come
 * to the front AFTER its press, over the home screen it went on to wait for (measured when Home also waited there for
 * the record of the invite, which it reads no longer: that answer held back 8 s in the page, the press came first 3
 * times of 3 and the icon was never there to press). So the walk waits for what the person waits for, a state and no
 * length of time, and then does what it did.
 */
const openInHome = async (p, app) => {
    const screen = p.locator("#launcher-root:not([hidden]) #track");
    const inFront = p.locator("#stage iframe.on").first();
    await until("Home shows its home screen or an app in front", async () => (await screen.isVisible()) || (await inFront.isVisible()));
    if (!(await screen.isVisible().catch(() => false))) {
        await press(p, "#net", "Home's bar, the network's menu");
        await pressRow(p, '#panel-net.open [data-do="desktop"] >> visible=true', "the network's menu, Home");
    }
    await screen.waitFor({ state: "visible", timeout: T });
    await press(p, `#track .slot[data-key="${app}"] .launch`, `Home's home screen, the icon of ${app}`);
    return until(`the frame of ${app} in Home`, async () => frameOf(p, app));
};
/** Who `app`'s own host takes the page in `frame` (or the tab `frame`) for, asked by that page. */
const pageWhoami = (frame) => frame.evaluate(async () => (await (await fetch("/common/whoami", { cache: "no-store" })).json()).account);
/**
 * `app`'s OWN ADDRESS, opened in the tab `tab` by somebody signed in as `who`: what is asked on the way is answered,
 * each question once. The sign-in page's ("Continue as <who>", for an app that is not the network's own); and, in a
 * browser that keeps the vault's frames apart, THE VAULT'S OWN PAGE'S ("Let <app> use <who>?"), which is asked where
 * nobody pressed for the round on the sign-in page. Returns what was asked.
 */
const openOwn = async (tab, app, who) => {
    const questions = [];
    let signInAsked = false;
    let vaultAsked = false;
    await tab.goto(`${origin(app)}/`).catch(() => {});
    await until(`${app}'s own page, with a session as ${who}`, async () => {
        const u = new URL(tab.url());
        if (u.host === `${app}.${root}` && !u.pathname.startsWith("/common/enter")) return (await sessions()).some((s) => s.app === app && s.sub === who);
        const go = tab.locator("button.si-btn", { hasText: new RegExp(`^\\s*Continue as ${who}\\s*$`) }).first();
        if (u.host === `supervisor.${root}` && !signInAsked && (await go.isVisible().catch(() => false))) {
            signInAsked = true;
            questions.push(await press(tab, go, `the sign-in page's question for ${app}`));
        }
        // (The vault's page: its one control, once it is active. It is not active for the first second it is shown.)
        const yes = tab.locator("#act:not([hidden]):not([disabled])").first();
        if (u.host === `vault.${root}` && u.pathname === "/grant.html" && !vaultAsked && (await yes.isVisible().catch(() => false))) {
            const title = words(await tab.locator("#title").innerText().catch(() => ""));
            if (title === `Let ${app}.${root.replace(/:\d+$/, "")} use ${who}?`) {
                vaultAsked = true;
                questions.push(`${title} > ${await press(tab, yes, `the vault's question for ${app}`)}`);
            }
        }
        return false;
    });
    return questions;
};

/** The hosts that held a session as ONE: { app, token }. */
let held = [];
await step(`2. ${ONE} opens ${APPS.join(" and ")} at their own addresses: which hosts hold a session as ${ONE}`, async () => {
    // (A tab of its own, as a bookmark opens one; closed when the person is done with the apps.)
    const tab = await context.newPage();
    const answers = [];
    for (const app of APPS) {
        const questions = await openOwn(tab, app, ONE);
        const who = await pageWhoami(tab).catch(() => undefined);
        check(who === ONE, `${app}'s own page is up as ${who}`);
        answers.push(`${app}: ${questions.length ? `asked ${JSON.stringify(questions)}` : "no question"}`);
    }
    await tab.close();
    const all = await sessions();
    held = all.filter((s) => s.sub === ONE).map(({ app, token }) => ({ app, token }));
    // (Apps: the supervisor's own host, where it holds a session as ONE too, is none.)
    const others = held.filter((s) => s.app !== "home" && s.app !== OWN);
    check(held.some((s) => s.app === "home"), `Home's own host holds no session as ${ONE}: ${JSON.stringify(all.map((s) => `${s.app}=${s.sub}`))}`);
    check(held.some((s) => s.app === WALLET), `the wallet's host holds no session as ${ONE}: ${JSON.stringify(all.map((s) => `${s.app}=${s.sub}`))}`);
    check(others.length >= 2, `fewer than two apps beside Home hold a session as ${ONE}: ${JSON.stringify(all.map((s) => `${s.app}=${s.sub}`))}`);
    // (What the deciding step is held against: each of them answers as ONE now, with the browser's cookies.)
    for (const { app } of held) {
        const now = await whoami(app, await cookiesFor(app));
        check(now === `200 {"account":"${ONE}"}`, `${app}'s host, asked with the browser's cookies before the sign-out, says ${now}`);
    }
    return `SESSIONS AS ${ONE}: ${held.map((s) => s.app).join(", ")}; ${answers.join("; ")}; every session cookie the browser holds: ${all.map((s) => `${s.app}=${s.sub}`).join(", ")}`;
});

/** What is held of a host whose session as ONE was ended: three lines, each said, any one of which fails the walk. */
const ended = async (n, app, token) => {
    await step(`${n}. ${app}: the browser holds no session cookie for its host`, async () => {
        const now = (await sessions()).find((s) => s.app === app);
        if (now) throw new Error(`the browser still holds a session cookie for ${app}'s host (${now.token === token ? "the one it had" : "another"}), and it is ${now.sub}'s`);
    }, { fatal: false });
    await step(`${n}. ${app}: GET /common/whoami with the browser's cookies answers {"account":null}`, async () => {
        const now = await whoami(app, await cookiesFor(app));
        check(now === NOBODY, `it answers ${now}`);
        return now;
    }, { fatal: false });
    await step(`${n}. ${app}: GET /common/whoami with the token the cookie held answers {"account":null}`, async () => {
        const now = await whoami(app, await cookiesFor(app, { name: SESSION, value: token }));
        check(now === NOBODY, `the token ${ONE}'s cookie held is still taken: it answers ${now}`);
        return now;
    }, { fatal: false });
};
const signedOutHome = async (p) => (await atHomeAs(p, null)) && ((await p.locator("#welcome:not([hidden])").isVisible().catch(() => false)) || (await p.getByText("Sign in", { exact: true }).first().isVisible().catch(() => false)));

// ====================================================================== the other walk: a host that will not
if (REFUSE) {
    // THE REFUSAL IS PLANTED HERE, in the browser: the request that tells REFUSE's host to drop its session cookie
    // is answered 500 and never reaches the node. Nothing else is touched, and it is lifted before R3.
    const theirs = (u) => u.hostname === `${REFUSE}.${host}` && u.pathname === "/common/set-host-cookie";
    let refused = 0;
    const refuse = async (route) => {
        if (route.request().method() !== "POST") return route.continue();
        refused += 1;
        await route.fulfill({ status: 500, contentType: "text/plain", headers: { "access-control-allow-origin": origin("supervisor"), "access-control-allow-credentials": "true" }, body: "refused (planted by the walk)" });
    };
    /** The apps noted for the sign-in pages (left-list.ts: a cookie of the supervisor's host). */
    const noted = async () => ((await context.cookies(`${origin("supervisor")}/`)).find((c) => c.name === "__Host-LEFT")?.value ?? "").split(".").filter(Boolean);
    const theirToken = held.find((s) => s.app === REFUSE)?.token;
    await context.route(theirs, refuse);
    await step(`R1. with ${REFUSE}'s host refusing to end its session, ${ONE} presses Home's "Sign out": Home does not say it is done, the sign-in page asks`, async () => {
        const from = navs.length;
        await press(page, "#me", "Home's bar, the account's menu");
        await pressMenuRow(page, '#panel-me.open [data-do="sign-out"] >> visible=true', "the account's menu");
        const where = await until(`where "Sign out" leaves the window`, async () => {
            if (hostOf(page) === `supervisor.${root}` && (await page.locator("#leave-go").isVisible().catch(() => false))) return "asked";
            return (await signedOutHome(page)) ? "home" : false;
        });
        check(refused > 0, `the refusal planted here was never met: nothing told ${REFUSE}'s host to drop its session (the window went ${navs.slice(from).join(" > ")})`);
        check(where === "asked", `Home took the sign-out as done and is nobody's, with nothing asked, while ${REFUSE}'s host had refused ${refused} time(s) to end its session (the window went ${navs.slice(from).join(" > ") || "nowhere"})`);
        return `the sign-in page: "${words(await page.locator("#view-leave").innerText().catch(() => "")).slice(0, 160)}"; ${REFUSE}'s host refused ${refused} time(s)`;
    });
    // (The others are ended all the same.)
    for (const { app, token } of held.filter((s) => s.app !== REFUSE)) await ended("R2", app, token);
    await step(`R2. ${REFUSE}, whose host refused, stays noted for the sign-in pages`, async () => {
        const names = await until(`the note of ${REFUSE}`, async () => {
            const now = await noted();
            return now.includes(REFUSE) ? now : undefined;
        }, 20000);
        const cookie = (await sessions()).find((s) => s.app === REFUSE);
        return `noted: ${names.join(", ")}; its cookie is ${cookie ? `still held, and names ${cookie.sub}` : "gone"}; asked with it, its host says ${await whoami(REFUSE, await cookiesFor(REFUSE))}`;
    }, { fatal: false });
    await context.unroute(theirs, refuse);
    await step(`R3. the refusal over, ${ONE} answers "Log out" and opens the next sign-in page from Home: ${REFUSE}'s session is ended there`, async () => {
        await press(page, "#leave-go", "the sign-in page's question, Log out?");
        await until(`Home as nobody after "Log out"`, () => signedOutHome(page));
        const before = (await sessions()).some((s) => s.app === REFUSE);
        await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
        await until(`${REFUSE}'s session cookie gone, with a sign-in page open`, async () => hostOf(page) === `supervisor.${root}` && !(await sessions()).some((s) => s.app === REFUSE), 30000);
        const left = await noted();
        check(!left.includes(REFUSE), `${REFUSE} is still noted: ${left.join(", ")}`);
        return `back in Home after "Log out" its cookie was ${before ? "still held" : "gone already"}; with the sign-in page open it is gone; noted now: ${left.join(", ") || "none"}`;
    }, { fatal: false });
    await ended("R3", REFUSE, theirToken);
    await finish();
}

// 3a AND 3b: WHAT IS IN TRANSIT AT THE VAULT'S HOST ENDS WITH THE SIGN-OUT (the header's point 3). The note is no key:
// which account was chosen for an app, as the vault's frame in the sign-in page leaves it (Vault transit.ts, the slot
// `chosen`). It is taken by the vault's own page that gives an app its keys and by nothing else (Vault
// enter/chosen.ts), and no such page is opened between 3a and 3b. A SLOT'S COOKIE ENDS BY ITSELF two minutes after
// it was left, so 3b holds only what it sees well inside that time. `noteLeft`: when the note was asked to be kept,
// and where the browser's records stood then; null where 3a did not leave one.
const NOTE = `${TRANSIT}chosen`;
const NOTE_LASTS = 120000;
let noteLeft = null;
await step(`3a. before the sign-out a note is left in transit at the vault's host: the browser holds the cookie of its slot`, async () => {
    const since = Date.now();
    const note = Buffer.from(JSON.stringify({ v: 1, at: since, app: WALLET, account: ONE })).toString("base64url");
    const kept = await asVault(async (value) => (await fetch("/common/transit/chosen", { method: "PUT", headers: { "Content-Type": "text/plain" }, body: value })).status, note);
    check(kept === 204, `the vault's host did not keep the note: it answered ${kept}`);
    const slots = await inTransit();
    check(slots.includes(NOTE), `the vault's host kept the note, and the browser holds no cookie of its slot; of that host's slots it holds: ${slots.join(", ") || "none"}`);
    noteLeft = { since, ends: endsAsked.length, navs: navs.length };
    return `in transit: ${slots.join(", ")}`;
}, { fatal: false });

await step(`3. ${ONE} presses Home's "Sign out": Home is nobody's`, async () => {
    await press(page, "#me", "Home's bar, the account's menu");
    await pressMenuRow(page, '#panel-me.open [data-do="sign-out"] >> visible=true', "the account's menu");
    // (Where the sign-out could not be done by Home's own frame the page goes to the sign-in page, which asks.)
    let asks = 0;
    await until(`Home as nobody after "Sign out"`, async () => {
        if (await signedOutHome(page)) return true;
        if (hostOf(page) === `supervisor.${root}` && (await page.locator("#leave-go").isVisible().catch(() => false))) {
            asks += 1;
            await press(page, "#leave-go", "the sign-in page's question, Log out?");
        }
        return false;
    });
    check(asks === 0, `the sign-out was not done in Home: the sign-in page asked ${asks} time(s)`);
    return `Home: ${JSON.stringify(await homeState(page))}`;
});

// 3b. HELD: the vault's host was asked to end its session after the note was left; the cookie of the note's slot is
// gone while the note's own time was far from up; and the slot gives nothing. TOLD, and not held: which document
// asked, the status of each answer and the names of the slots' cookies each request left with, where the browser's
// record has them (the frame that asked may be gone before its answer came, and not every browser's record names a
// request's cookies); and the slots in transit afterwards (a page that starts after the sign-out may leave its own).
// NOT JUDGED, where the look came 90 s or more after the note was left and the cookie is gone, the host was asked and
// the slot gives nothing: the cookie's own time is then too near for its absence to say what took it. The step says
// so in a line of its own (`NotJudged`), which is neither `ok` nor `FAIL`. A slot that still gives something FAILS
// whenever it is looked at.
await step(`3b. the vault's host was asked to end its session and the note in transit there is gone: the request left with the browser's cookies and was answered`, async () => {
    check(noteLeft !== null, "no note was in transit before the sign-out (3a): nothing is held here");
    const ends = () => endsAsked.slice(noteLeft.ends);
    const slotsOf = (end) => (end.names ?? []).filter((name) => name.startsWith(TRANSIT));
    // (WHERE THE WINDOW WENT is told of the person's windows alone: the tab this step itself opens at the vault's
    // host, to ask the note's slot, is not among them. `wentSince`.)
    const told = () =>
        `asked ${ends().length} time(s)${ends().map((end) => `; by ${end.by ?? "a document the browser's record does not name"}, answered ${end.answered ?? "nothing the browser's record has"}, ${end.names === null ? "no headers in the browser's record" : `left with ${slotsOf(end).join(", ") || "no cookie of a slot the browser's record names"}`}`).join("")}; the window went ${wentSince(noteLeft.navs).join(" > ") || "nowhere"}`;
    let slots = await inTransit();
    const gone = await until("the cookie of the note's slot gone", async () => !(slots = await inTransit()).includes(NOTE), 20000).catch(() => false);
    const after = Date.now() - noteLeft.since;
    // (The slot is asked whatever was seen, and only for the status of its answer: a note that was still there is
    // taken by this, so none is left for the steps that follow.)
    const left = await asVault(async () => (await fetch("/common/transit/chosen/take", { method: "POST" })).status);
    check(gone, `the note is still in transit ${Math.round(after / 1000)} s after it was left (the browser holds: ${slots.join(", ")}; asked then, its slot answered ${left}); ${told()}`);
    check(ends().length > 0, `the cookie of the note's slot is gone, and nothing asked the vault's host to end its session: ${told()}`);
    check(left === 404, `the note's slot still gives something after the sign-out: the vault's host answered ${left}; ${told()}`);
    // TOO LATE TO JUDGE. A slot's cookie ends by itself, so a cookie that is gone this long after the note was left
    // says nothing of what took it, and neither does a slot that gives nothing. That is this run's slowness and not
    // the product's: the step says that it could not judge, and is neither passed nor failed. (The three lines above
    // are judged whenever they are looked at: a note that is still there was ended by nothing, a host that was never
    // asked was not asked, and a slot that still gives something was not emptied.)
    if (after >= NOTE_LASTS - 30000)
        throw new NotJudged(`the note's slot was looked at ${Math.round(after / 1000)} s after the note was left, and a slot's cookie ends by itself after ${NOTE_LASTS / 1000} s: that it is gone, and that its slot answers ${left}, says nothing here; ${told()}`);
    return `gone ${Math.round(after / 1000)} s after the note was left; the note's slot answers ${left}; in transit now: ${slots.join(", ") || "nothing"}; ${told()}`;
}, { fatal: false });

// THE DECIDING STEP. Each line is one host and one thing held of it; all are said, and any one fails the walk.
// (No page is opened meanwhile: a sign-in page, as it starts, ends what the sign-out left noted. 3b's tab is at an
// address of the vault's host where it has no file, and shows no page.)
for (const { app, token } of held) await ended("4", app, token);
await step(`4. the sign-in pages' record says of no app that it is entered as ${ONE}, and lists ${ONE} as signed out`, async () => {
    const device = await record();
    const theirs = Object.entries(device?.apps ?? {}).filter(([, account]) => account === ONE).map(([app]) => app);
    check(theirs.length === 0, `the record says these are entered as ${ONE}: ${theirs.join(", ")}`);
    const entry = (device?.accounts ?? []).find((a) => a.name === ONE);
    check(entry?.signedOut === true, `the record's entry for ${ONE}: ${JSON.stringify(entry)}`);
    return `apps: ${JSON.stringify(device?.apps ?? {})}`;
}, { fatal: false });
/**
 * `app`'s own address in a new tab, to where the tab rests. `as`: the sign-in page's "Continue as <as>", if it asks,
 * is answered once. Says where the tab rests, who the app's host takes it for there, what the sign-in page offered
 * on the way and what was answered.
 */
const ownAddress = async (app, { as } = {}) => {
    const tab = await context.newPage();
    const offers = new Set(), questions = [];
    try {
        await tab.goto(`${origin(app)}/`).catch(() => {});
        let rest = "", since = Date.now();
        await until(`${app}'s own address comes to rest`, async () => {
            const now = tab.url();
            if (now !== rest) (rest = now), (since = Date.now());
            if (hostOf(tab) === `supervisor.${root}`) {
                for (const label of await tab.locator("button.si-btn:visible").allInnerTexts().catch(() => [])) offers.add(words(label));
                const go = tab.locator("button.si-btn:visible", { hasText: new RegExp(`^\\s*Continue as ${as}\\s*$`) }).first();
                if (as && !questions.length && (await go.isVisible().catch(() => false))) {
                    questions.push(await press(tab, go, `the sign-in page's question for ${app}`));
                    since = Date.now();
                }
            }
            return Date.now() - since > 2500;
        });
        const there = hostOf(tab) === `${app}.${root}` && !new URL(tab.url()).pathname.startsWith("/common/enter");
        const who = there ? await pageWhoami(tab).catch(() => undefined) : undefined;
        return { there, who, at: short(tab.url()), text: words(await tab.locator("body").innerText().catch(() => "")).slice(0, 200), offers: [...offers], questions };
    } finally {
        await tab.close().catch(() => {});
    }
};
for (const { app } of held.filter((s) => s.app !== "home")) {
    await step(`4. ${app}'s own address, opened in a tab, does not come up as ${ONE}`, async () => {
        const seen = await ownAddress(app);
        check(!(seen.there && seen.who === ONE), `${app}'s own page is up as ${ONE}: "${seen.text}"`);
        check(!seen.offers.includes(`Continue as ${ONE}`), `the sign-in page offers "Continue as ${ONE}", with no passkey: ${JSON.stringify(seen.offers)}`);
        return `rests at ${seen.at}${seen.there ? `, as ${seen.who ?? "nobody"}` : ""}; offered: ${JSON.stringify(seen.offers)}`;
    }, { fatal: false });
}

let second;
await step(`5. ${TWO} signs up at Home in the same browser: in Home as ${TWO}, and nothing on the way offers to go on as ${ONE} without the passkey`, async () => {
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    // (The sign-in page of a browser that lists an account: the way to a new one is a row under the accounts.)
    const fresh = page.locator('#view-welcome:not([hidden]) #start-providers button, #acct-list:not([hidden]) [data-signup="provider"]').first();
    await fresh.waitFor({ state: "visible", timeout: T });
    const offered = (await page.locator("button.si-btn:visible").allInnerTexts()).map(words);
    check(!offered.includes(`Continue as ${ONE}`), `the sign-in page offers "Continue as ${ONE}": ${JSON.stringify(offered)}`);
    await press(page, fresh, "the sign-in page, a new account");
    second = await signUp(page, TWO);
    const state = await homeState(second);
    check(state.apart === null, `Home asks which account this device is to be: ${JSON.stringify(state)}`);
    return `Home: ${JSON.stringify(state)}; the sign-in page had offered ${JSON.stringify(offered)}`;
});
// THE SUPERVISOR'S OWN HOST IS NO APP A PERSON OPENS: Home has no icon for it, and its own address shows no page of
// an account. It is among the hosts written down in 2 where an app's first opening at its own address took the
// passkey (a sign-in page that is answered by the passkey signs this host in as the account: sign-in/device.ts
// `claimByName`). It is then ASKED DIRECTLY, here, before TWO opens anything: the next touch of TWO's passkey at a
// sign-in page makes this host TWO's whatever the sign-out of 3 did, and after it this line could not fail.
if (held.some((s) => s.app === OWN)) {
    await step(`5. ${OWN}: with ${TWO} in Home its host is not ${ONE}'s: no session cookie of it names ${ONE}, and GET /common/whoami with the browser's cookies answers nobody or ${TWO}`, async () => {
        // FAULT CAUGHT: a sign-out that leaves this host ONE's (host/sign-out.ts without `SUPERVISOR_APP`;
        // bytemaster/head 1a5a44bcba): the next person at this browser is in Home while this host still answers as ONE.
        const cookie = (await sessions()).find((s) => s.app === OWN);
        check(cookie?.sub !== ONE, `the browser holds a session cookie for ${OWN}'s host that names ${ONE}, with ${TWO} in Home`);
        const now = await whoami(OWN, await cookiesFor(OWN));
        check(now === NOBODY || now === `200 {"account":"${TWO}"}`, `${OWN}'s host, asked with the browser's cookies with ${TWO} in Home, answers ${now}`);
        return `${cookie ? `its session cookie is ${cookie.sub}'s` : "no session cookie"}; ${now}`;
    }, { fatal: false });
}
for (const { app } of held.filter((s) => s.app !== "home" && s.app !== OWN)) {
    await step(`5. ${TWO} opens ${app} from Home: its page there is ${TWO}'s and never ${ONE}'s, and Home asks nothing`, async () => {
        const frame = await openInHome(second, app);
        // (Asked each time it is looked at, from the moment the page is there until it names whose it is: an app
        // that came up as ONE for a moment is caught.)
        const answered = new Set();
        const kept = new Set();
        const text = await until(`${app}'s page in ${TWO}'s Home names whose it is`, async () => {
            const at = frameOf(second, app) ?? frame;
            const who = await pageWhoami(at).catch(() => undefined);
            if (who !== undefined) answered.add(who);
            const cookie = (await sessions()).find((s) => s.app === app);
            if (cookie) kept.add(cookie.sub);
            const now = words(await at.locator("body").innerText().catch(() => ""));
            return now.includes(TWO) || now.includes(ONE) ? now : undefined;
        }, 45000);
        check(!text.includes(ONE), `${app}'s page in ${TWO}'s Home shows ${ONE}: "${text.slice(0, 200)}"`);
        check(!answered.has(ONE), `${app}'s host, asked from its page in ${TWO}'s Home, answered as ${ONE}: ${JSON.stringify([...answered])}`);
        check(!kept.has(ONE), `the browser holds a session cookie for ${app}'s host that names ${ONE}, with ${TWO} in Home`);
        const question = await second.locator("#note:not([hidden]) [data-continue] >> visible=true").allInnerTexts().catch(() => []);
        check(question.length === 0, `Home asks: ${JSON.stringify(question)}`);
        return `its page names ${TWO}; its host, asked from that page, answers ${JSON.stringify([...answered])}`;
    }, { fatal: false });
    await step(`5. ${app}'s own address, opened in a tab by ${TWO}: ${TWO}'s, never ${ONE}'s`, async () => {
        const seen = await ownAddress(app, { as: TWO });
        check(!(seen.there && seen.who === ONE), `${app}'s own page is up as ${ONE}, for ${TWO}: "${seen.text}"`);
        check(!seen.offers.includes(`Continue as ${ONE}`), `the sign-in page offers "Continue as ${ONE}", with no passkey: ${JSON.stringify(seen.offers)}`);
        check(seen.there && seen.who === TWO, `${app}'s own page is not up as ${TWO}: it rests at ${seen.at} as ${seen.who ?? "nobody"}`);
        return `as ${seen.who}; ${seen.questions.length ? `asked ${JSON.stringify(seen.questions)}` : "no question"}`;
    }, { fatal: false });
}

await step(`6. ${ONE} comes back: "Log in to another account", the row "Log in as ${ONE}", ONE touch of the passkey: Home is ${ONE}'s`, async () => {
    // (The passkey is used in the window it was made in: see the head. The person closes TWO's window and goes on in the other.)
    const from = asked.length;
    if (first.isClosed()) throw new Error(`${ONE}'s window is closed`);
    if (second !== first) await second.close().catch(() => {});
    page = first;
    await page.bringToFront().catch(() => {});
    await page.goto(`${HOME}/`);
    await until(`Home as ${TWO} in the first window`, () => atHomeAs(page, TWO));
    await press(page, "#me", "Home's bar, the account's menu");
    await pressMenuRow(page, '#panel-me.open [data-do="switch"] >> visible=true', "the account's menu, Log in to another account");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    const row = page.locator("button.si-btn:visible", { hasText: new RegExp(`^\\s*Log in as ${ONE}\\s*$`) }).first();
    await row.waitFor({ state: "visible", timeout: T });
    const offered = (await page.locator("button.si-btn:visible").allInnerTexts()).map(words);
    check(!offered.includes(`Continue as ${ONE}`), `the sign-in page offers "Continue as ${ONE}": ${JSON.stringify(offered)}`);
    await press(page, row, "the sign-in page's accounts");
    await throughVault(() => atHomeAs(page, ONE), `the log-in did not end in Home as ${ONE}`, 90000);
    const touches = asked.slice(from).filter((a) => a.ok);
    check(touches.length === 1 && touches[0].op === "get" && touches[0].at === `vault.${root}`, `the passkey was touched ${touches.length} time(s): ${promptsSince(from).join(", ")}`);
    return `Home: ${JSON.stringify(await homeState(page))}; the passkey: ${promptsSince(from).join(", ")}`;
});
await step(`6. the wallet ${ONE} then opens from Home shows ${ONE}'s, not ${TWO}'s`, async () => {
    const frame = await openInHome(page, WALLET);
    const text = await until(`the wallet's page in Home names ${ONE}`, async () => {
        const now = words(await (frameOf(page, WALLET) ?? frame).locator("body").innerText().catch(() => ""));
        return now.includes(ONE) ? now : undefined;
    }, 45000);
    check(!text.includes(TWO), `the wallet's page in ${ONE}'s Home shows ${TWO}: "${text.slice(0, 200)}"`);
    return `"${text.slice(0, 120)}"`;
});

// ====================================================================== 7. the supervisor's own host
// THE HOST NO RECORD LISTS. ONE came back in 6 by the sign-in page and the passkey, and a sign-in page signs THE
// SUPERVISOR'S OWN HOST in as the account it brings to the browser that way (sign-in/device.ts `claimByName`); the
// sign-up of 1 does not, which is why the sign-out of 3 could say nothing of that host. Now it holds a session as
// ONE: that is held FIRST (7a: without it, what follows would pass with nothing ended). Then ONE signs out of Home
// again (7b), and the three things of step 4 are held of the supervisor's own host (7c), before any page is opened.
// ON A NODE WHOSE SUPERVISOR IS FROM BEFORE host/sign-out.ts ENDED THAT HOST (bytemaster/head 1a5a44bcba) 7a and 7b
// pass and each line of 7c is a FAIL, in either kind of browser: this step runs to its end against either node, and
// says each line.
/** The token the supervisor's own host's cookie held as ONE, before the sign-out of 7b. */
let ownToken;
await step(`7a. after ${ONE}'s log-in by passkey the supervisor's own host holds a session as ${ONE}: asked with the browser's cookies, and with that token alone, it names ${ONE}`, async () => {
    const all = await sessions();
    const own = all.find((s) => s.app === OWN);
    // FAULT CAUGHT: a walk in which this host was never signed in as ONE (a sign-in page that no longer does it, or
    // this step moved before the log-in by passkey): every line of 7c would then pass with nothing having been ended.
    check(own?.sub === ONE, `the supervisor's own host holds ${own ? `a session as ${own.sub}` : "no session"}, not one as ${ONE}: 7c would prove nothing. Every session cookie the browser holds: ${all.map((s) => `${s.app}=${s.sub}`).join(", ")}`);
    const now = await whoami(OWN, await cookiesFor(OWN));
    check(now === `200 {"account":"${ONE}"}`, `the supervisor's own host, asked with the browser's cookies before the sign-out, says ${now}`);
    // FAULT CAUGHT: a node that names nobody for a token put in the cookie by this program (the question 7c ends
    // with would then answer {"account":null} whether or not the token was retired).
    const alone = await whoami(OWN, `${SESSION}=${own.token}`);
    check(alone === `200 {"account":"${ONE}"}`, `the supervisor's own host, asked with the token its cookie holds and nothing else, says ${alone}`);
    ownToken = own.token;
    return `with the browser's cookies: ${now}; with the token alone: ${alone}`;
});
await step(`7b. ${ONE} presses Home's "Sign out" again, from Home's first page: Home is nobody's, and the sign-in page asked nothing`, async () => {
    // (Home's first page, as in 3: with an app that is not public in front, a dock that is nobody's takes the tab to
    // the sign-in page, and a sign-in page, as it starts, ends what a sign-out left noted.)
    await page.goto(`${HOME}/`);
    await until(`Home as ${ONE}`, () => atHomeAs(page, ONE));
    await press(page, "#me", "Home's bar, the account's menu");
    await pressMenuRow(page, '#panel-me.open [data-do="sign-out"] >> visible=true', "the account's menu");
    let asks = 0;
    await until(`Home as nobody after "Sign out"`, async () => {
        if (await signedOutHome(page)) return true;
        if (hostOf(page) === `supervisor.${root}` && (await page.locator("#leave-go").isVisible().catch(() => false))) {
            asks += 1;
            await press(page, "#leave-go", "the sign-in page's question, Log out?");
        }
        return false;
    });
    check(asks === 0, `the sign-out was not done in Home: the sign-in page asked ${asks} time(s)`);
    return `Home: ${JSON.stringify(await homeState(page))}`;
});
// 7c. Each line is said, and any one fails the walk. (Nothing is opened meanwhile.)
// WHETHER THE FRAME THAT SIGNED ONE OUT IS KEPT APART from the sign-in pages' storage is the frame's own word, read
// here before any sign-in page takes it up: kept apart, it NOTES the account for them in a cookie of this host
// (left-list.ts); otherwise it writes their record itself and notes no account. Kept apart, the token this host's
// cookie held is in a key store that frame cannot reach: it has the host drop its cookie (the first two lines, at
// once, in either case), and A SIGN-IN PAGE gives the token up as it starts (left-list.ts `endOwn`). So the third
// line is held at once where the frame is not kept apart, and, where it is, once ONE has opened the sign-in page by
// the one press a signed-out Home offers. The line says which it was.
const keptApart = ((await context.cookies(`${origin(OWN)}/`)).find((c) => c.name === "__Host-OUT")?.value ?? "").split(".").includes(ONE);
await step(`7c. the supervisor's own host: GET /common/whoami with the browser's cookies answers {"account":null}`, async () => {
    // FAULT CAUGHT: the dock's sign-out ending only the apps the sign-in pages' record lists (host/sign-out.ts
    // without `SUPERVISOR_APP` among them; bytemaster/head 1a5a44bcba): this host goes on answering as ONE.
    const now = await whoami(OWN, await cookiesFor(OWN));
    check(now === NOBODY, `it answers ${now}`);
    return now;
}, { fatal: false });
await step(`7c. the supervisor's own host: the browser holds no session cookie for it`, async () => {
    // FAULT CAUGHT: the same; and a sign-out that gives the token up at the node and leaves this host's cookie in
    // the browser (the host not told to drop it).
    const now = (await sessions()).find((s) => s.app === OWN);
    if (now) throw new Error(`the browser still holds a session cookie for the supervisor's own host (${now.token === ownToken ? "the one it had" : "another"}), and it is ${now.sub}'s`);
}, { fatal: false });
await step(`7c. the supervisor's own host: GET /common/whoami with the token the cookie held answers {"account":null}${keptApart ? `, once ${ONE} has opened the sign-in page from Home (the frame that signed out is kept apart from the key store that holds the token)` : ""}`, async () => {
    check(ownToken, `no token was read in 7a: nothing to ask with`);
    const ask = () => whoami(OWN, `${SESSION}=${ownToken}`);
    if (!keptApart) {
        // FAULT CAUGHT: a sign-out that only has this host drop its cookie and never gives the token up at the node
        // (no key store's part for the app \`supervisor\`): a copy of the token still opens this host as ONE. (7a
        // held that the node names ONE for this very question before the sign-out.)
        const now = await ask();
        check(now === NOBODY, `the token ${ONE}'s cookie held at the supervisor's own host is still taken: it answers ${now}`);
        return now;
    }
    // FAULT CAUGHT: a sign-in page that does not log this host out where its key store still has it entered as an
    // account its record marks as signed out (no \`endOwn\`, or one that does not find the account the frame noted):
    // the token stays the account's at the node for as long as it lives, whoever opens the sign-in page.
    const before = await ask();
    await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
    let now = before;
    await until(`the token given up at the node, with a sign-in page open`, async () => hostOf(page) === `supervisor.${root}` && (now = await ask()) === NOBODY, 30000).catch(() => {});
    check(now === NOBODY, `the token ${ONE}'s cookie held at the supervisor's own host is still taken with the sign-in page open (${short(page.url())}): it answers ${now}`);
    return `before the sign-in page was opened: ${before}; with it open: ${now}`;
}, { fatal: false });
await finish();
