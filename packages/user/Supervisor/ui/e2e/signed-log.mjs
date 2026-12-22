// THE LOG OF WHAT THIS BROWSER SENT (src/host/signed-log.ts, signed-rows.ts, signed-reader.ts; ../../SIGNED-LOG.md),
// walked on a node: one visitor, one window size; Chromium with its virtual passkey, or (WALK_BROWSER=webkit)
// Playwright's WebKit with a passkey of the walk's own. BOTH ENGINES TAKE EVERY STEP; where they are seen to differ
// the step says so (11 and 18; and "IN WEBKIT", below).
//
//   1. A signs up by passkey on the way to the wallet. EVERY transaction the browser pushes, from the first page on,
//      is heard where it leaves the browser (the POST to /push_transaction): its bytes, the document that sent it and
//      the node's answer.
//   2. A sends 1.5 psi from a page of the wallet (the wallet's client plugin, `send`): one transaction.
//   3. THE DECIDING STEP. The log, read in the supervisor's own frame, has that transaction:
//        - the row's id is the id THE NODE answered, and the SHA-256 this program takes of the transaction's bytes as
//          they left the browser (a reader of its own, not the supervisor's);
//        - the row holds those bytes, byte for byte;
//        - it says what was sent (the sender, the service, the method), for which app, by which path, to which
//          address, and when (between the press and the answer, by this program's clock);
//        - its answer is the node's: the level, the outcome, the block's number and the block's id; its state is
//          "in-block" (or "final").
//      AND WHAT THE NETWORK BILLED FOR IT (src/host/billed-tap.ts; ../../SIGNED-LOG.md, "What a transaction was
//      billed"): the row has the bill's five figures, and they are the figures of THE BILLING PLUGIN'S OWN ROW for
//      that block on this device (the plugin of `vserver` keeps each bill it hears: its table `Charge`, read here
//      from the browser's database by a reader of this program's own). Two readers of the one event, and one
//      transaction in the block: the figures must be the same.
//   4. EVERY push heard since the first page, whoever sent it: one sent by a document of the supervisor's origin has
//      a row with the node's id. One that a page of another origin sent by itself has none, and is SAID. A sign-up has
//      two such: the invite's own page sends the transaction that makes the account (signed with the invite's key)
//      and THE NEW ACCOUNT'S FIRST TRANSACTION, which takes the invite's gift and which the vault signed with the
//      account's own key (packages/user/Invite/ui/src/accept.ts). That second one is the person's and is not in the
//      log: ../../SIGNED-LOG.md, "Not built".
//   5. A push the node refuses is a row too: its state is "not-in" and it keeps the node's words. (Asked of the node
//      with a transfer of more than the account holds. If the wallet's plugin refuses before anything is sent, the
//      step says so and holds only that nothing was sent and no row was written.)
//   6. THE LOG OUTLIVES THE PAGE: read from a new tab, after the first is closed, it has the same rows.
//   7. NO APP READS IT WITHOUT LEAVE. The wallet's own page asks (`clientPlugin().signedLog`) and is refused,
//      "no-leave", and nobody is asked anything (a page at its own address is not carried by Home, and only Home
//      asks). Another account's log is refused as "another-account".
//   8. WITH LEAVE the same call gives the rows: the transfer, with the node's id, its state and its block, and the
//      bytes only when one row is asked for. Taken back, the call is refused again.
//      THE LEAVE IS WRITTEN BY THIS PROGRAM, in the supervisor's own frame (`signedLog.setReader`, which no page of an
//      app can reach), STANDING IN FOR HOME: the wallet's page is at its own address here, where nobody asks.
//   9. AN APP SHOWN INSIDE HOME. Activity's own address takes the tab to Home, at Activity's page in the App Store
//      (an app is used in Home, and Home opens only an app the person has added). "Add app" there is a transaction
//      of the App Store's page, which Home shows: its row names THE APP STORE as the app, and Home as the page that
//      showed it (not Home as the app); and it has its bill, as the transfer's has (it was sent from an app's frame
//      under Home, another document than the tab of step 2). Activity then opens in Home, and HOME ASKS THE PERSON whether it may see
//      their activity (Home/ui/src/signed.tsx). Until the answer Activity is shown nothing of the log. "Allow" is
//      pressed, as a person does, once its answers are no longer dim.
//  10. THE WALLET INSIDE HOME SENDS 1 psi from its own Send screen (the App Store's page adds the wallet first where
//      it is not one of the account's apps). Its row names the wallet as the app and Home as the page that showed
//      it, holds the bytes that left, and has its bill. THIS IS THE TRANSFER ACTIVITY IS HELD TO in the steps after:
//      it is in the log Home's Activity reads in every engine. (The transfer of step 2 left the wallet's own tab:
//      Chromium has one database of the supervisor's whatever page shows its frame; WebKit has one for each address
//      in the address bar. "IN WEBKIT", below.)
//  11. WITH THAT LEAVE ACTIVITY SHOWS WHAT WAS SENT: that transfer is in its list, and its own screen shows
//      EACH ACTION'S ARGUMENTS AS JSON, read with the schema the action's service publishes (packages/user/Activity,
//      packages/shared-ui/lib/action-arguments.ts): the transfer's receiver, amount and memo as they were sent. The
//      page asked the node, at its own address, for the schema of each service of that transaction, once each, and
//      for nothing before the transaction was opened. And "What it was billed": the screen's four lines are the
//      row's own figures, set out by this program's own arithmetic. HOME GOES ON SHOWING ACTIVITY after the press
//      on the list's line (WebKit fires a frame's `load` when the page in it follows a link to a place of its own
//      address, and Home covers a page whose frame loads twice: Activity goes to its places itself). The transfer
//      of step 2 is in the list too in Chromium; in WebKit the step says whether it is.
//  12. INSIDE HOME THE BYTES ARRIVE (Home's carry hands `whole`, `space` and `keep` on: Home/ui/src/carry.ts). The
//      transfer's screen in Activity has "The bytes that were sent", and they are the bytes that left the browser.
//  13. WHAT THIS DEVICE KEEPS. The line under Activity's list and its screen "Kept on this device" say what THIS
//      PROGRAM counts in the browser's database of the log (a reader of its own: every row with what it weighs, every
//      remembered line), which is also what the supervisor's running count says. In a browser tab HOME'S OWN SHEET
//      ("Improve your experience", from Home's bar) warns that history may be lost, for every app.
//  14. A LIMIT RAISED IS TAKEN AT ONCE AND NOBODY IS ASKED: the space from 256 MiB to 1 GiB; the device has it.
//  15. A LIMIT LOWERED IS PUT TO THE PERSON BY HOME (Home/ui/src/signed-keep.tsx), in Home's own page: "Keep less
//      history on this device?", the new limit with the present one beside it, and what would go today (nothing:
//      30 days, set today). Until the answer nothing changes on the device. "Keep less", and the device has it.
//  16. A LIMIT THAT REMOVES SOMETHING TODAY: a space that holds all but the oldest two rows (one, where the log has
//      two), to the byte (the page
//      offers no space this small; the walk adds the choice to the page's own list in the browser, and Activity's own
//      code asks for it). Home says how many transactions go; after "Keep less" EXACTLY those are gone from the
//      device, the oldest, half of each id and its date stay, and Activity's screen and list show what is left.
//  17. "Not now" CHANGES NOTHING, and the same change asked again within the minute is refused at once: Home's
//      question does not come up a second time.
//  18. Signed out, the log is not read (a page with nobody signed in is refused), and it is still there: the rows are
//      the person's own and are kept. (Counted under the wallet's own tab before and after.)
//
// IN WEBKIT (Playwright's WebKit 27.2; NOT SAFARI, and nothing here was seen in Safari itself):
//   - THE NAME: every `<app>.<name>.localhost` is a site of its own to WebKit, and the sign-up does not carry from
//     the vault's window to Home; under `<name>.lvh.me` it does (Home/ui/e2e/safari-walk.mjs says the same). The
//     chain is booted under such a name, with the certificate authority for it (PSIBASE_CA).
//   - THE PASSKEY is Vault/e2e/soft-passkey.mjs (no device to drive); THE CERTIFICATE is accepted by the browser
//     being told to, and the supervisor's worker is helped to its first contact with each host (first-contact.mjs).
//   - A PRESS is aimed by a measure the walk makes first, and heard in the thing's own document ("WHERE A PRESS
//     LANDS", below): Playwright's own `click` is not used in that run.
//   - ONE LOG FOR EACH ADDRESS IN THE ADDRESS BAR: what the supervisor's frame writes to its database under the
//     wallet's own tab is not there under Home, nor in the supervisor's own tab (its localStorage is). So a
//     transaction sent from an app's own tab is not in the list Activity shows in Home, and the half of an id kept
//     for it is not in Home's log either. Seen, and said by step 11; nothing is built against it.
//   - A FRAME FIRES `load` when the page in it moves to a place of its own address by a link or `location.hash`
//     (not by `history.pushState`); Chromium fires none. Home covers a page whose frame loads twice ("<app>'s page
//     left for another page"). Step 11 holds that Activity is not covered.
//
// NOT COVERED HERE (unit tests hold them; ../../SIGNED-LOG.md says what each is):
//   - "Not now" to Home's question, its one-a-minute bound, and the Settings switch (signed-ask.test.ts,
//     frame-signed-ask.test.ts; Home's own: Home/ui/e2e/signed-mock.mjs);
//   - of Home's question about keeping less: closed with nothing pressed, no answer for five minutes, figures that
//     change between the question and the yes, a yes the supervisor does not take (signed-keep.test.ts,
//     frame-signed-keep.test.ts; Home's own: Home/ui/e2e/signed-keep-mock.mjs);
//   - a row kept in its shorter form (no transaction of this walk has a large part), and a limit of age that
//     removes something (no row here is a day old): signed-depths.test.ts, signed-space.test.ts;
//   - the installed app and a node of the person's own, where everything is kept and nothing warns;
//   - Activity's own sentence for a browser tab on its screen of what is kept, and its press to Home's sheet: the
//     dock's hello does not say how its window runs, and the dock has no `improve`, yet (seen on the page's preview
//     only: packages/user/Activity/README.md);
//   - a page that ends between the note and the answer, a store that refuses the note, more notes than are kept
//     (signed-log.test.ts);
//   - a bill that cannot be tied to one row: two of the account's transactions in one block, a transaction another
//     account pays for, a frame closed before its answer was filed, a block given up and made again
//     (signed-billed.test.ts, billed-tap.test.ts, remote-billed.test.ts);
//   - Safari itself, and Firefox;
//   - Back and Forward inside an app's frame (both engines are seen to fire the frame's `load` for some of them);
//   - the sign-in pages' own pushes (a key added or replaced, an owner's transaction), each noted by the same call.
//
// THE CHAIN is any that bills and whose sign-up is open with the development sign-in, with the wallet installed:
// tools/page-load/boot-chain.sh boots one. AND THE ACTIVITY PACKAGE, which is in no default set yet:
// `psibase install Activity` on that chain. Its certificate is the developer CA's, which the system trusts; under
// another name (lvh.me) the authority's directory is given, and Chromium is told the node's own key from it.
//
//   PSIBASE_HOST=<host> [PSIBASE_CA=<the directory of the chain's certificate authority>] [WALK_BROWSER=webkit]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [SHOTS=<dir>]
//       node signed-log.mjs <https-port> [name]
//
// (with signup-steps.mjs beside it: the way through a sign-up is that file's). Every step prints "ok" or "FAIL"; the
// first failure ends the run with what the pages said.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { firstContact } from "./first-contact.mjs";
import { carryOn } from "./signup-steps.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> node signed-log.mjs <https-port> [name]   (the chain to test against; there are no defaults)");
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
// WALK_BROWSER=webkit: Playwright's WebKit, which is Safari's engine and not Safari. It has no passkey device to be
// driven, so the passkeys are the walk's own (Vault e2e/soft-passkey.mjs says what that stand-in does and does not).
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const rand = () => Array.from({ length: 5 }, () => "aeinorst"[Math.floor(Math.random() * 8)]).join("");
const A = process.argv[3] ?? `log${rand()}${Math.floor(Math.random() * 10)}`;
const root = `${host}:${port}`;
const WALLET = "tokens";
const origin = (app) => `https://${app}.${root}`;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// (PSIBASE_CA: the directory of a certificate authority the system does not trust, as the one for names under
// lvh.me. Chromium is then told the node's own key, the leaf that authority signed; WebKit is told to accept.)
const leaf = process.env.PSIBASE_CA ? path.join(process.env.PSIBASE_CA, `${host}.pem`) : "";
const pinned = [];
if (ENGINE === "chromium" && leaf && fs.existsSync(leaf)) {
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: execFileSync("openssl", ["x509", "-in", leaf, "-pubkey", "-noout"]) });
    pinned.push(`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`);
}
const browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ executablePath: exe, headless: true, args: [...pinned, "--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true } : {}) });
await firstContact(context, ENGINE);
const soft = ENGINE === "webkit" ? await softPasskeys(context, { prf: true }) : null;
// WHERE A PRESS LANDS, in the WebKit run. SEEN ON ONE MAC ON 2026-12-22 (playwright-core 1.65.1, WebKit 27.2, three
// displays, all asleep): a mouse press of Playwright's lands about a thousand pixels from where it is aimed, in
// every page and at every window size, by one shift and one scale (100,100 arrives as -1168,1236); Playwright's own
// `click` then waits for ever, saying the document "intercepts pointer events". It began when the displays went
// off; with them on it was not tried here, and why is not known. So the walk
// measures it on an empty page before anything else (two presses), aims each press so that it lands where the
// thing is drawn, and checks a third; `click` of a page and of a locator are this walk's own in that run: the thing
// is waited for, at rest, the first thing drawn at its middle, and pressed there. Where a press lands where it is
// aimed, the measure says so and the aim is the place itself.
if (ENGINE === "webkit") {
    const probe = await context.newPage();
    await probe.setContent("<body style='margin:0;height:100vh'></body>");
    await probe.evaluate(() => window.addEventListener("mousedown", (e) => (window.landed = [e.clientX, e.clientY]), true));
    const lands = async (x, y) => {
        await probe.evaluate(() => (window.landed = null));
        await probe.mouse.click(x, y);
        await probe.waitForFunction(() => window.landed, null, { timeout: 5000 });
        return probe.evaluate(() => window.landed);
    };
    const a = await lands(100, 100);
    const b = await lands(1100, 700);
    const scale = [(b[0] - a[0]) / 1000, (b[1] - a[1]) / 600];
    const shift = [a[0] - scale[0] * 100, a[1] - scale[1] * 100];
    const aim = (x, y) => [(x - shift[0]) / scale[0], (y - shift[1]) / scale[1]];
    const c = await lands(...aim(640, 400));
    console.log(`     a press aimed at 100,100 lands at ${a.map(Math.round)}; aimed for 640,400 after the measure, it lands at ${c.map(Math.round)}`);
    if (Math.abs(c[0] - 640) > 2 || Math.abs(c[1] - 400) > 2) {
        console.log("FAIL a press cannot be aimed in this browser: nothing was walked\n\n0 passed, 1 failed");
        await browser.close();
        process.exit(1);
    }
    const boxOf = (loc) => loc.boundingBox().then((r) => (r ? [r.x, r.y, r.width, r.height].map((n) => Math.round(n * 2) / 2).join() : ""));
    const pressAt = async (loc, { timeout = 30000 } = {}) => {
        const end = Date.now() + timeout;
        await loc.waitFor({ state: "visible", timeout });
        await loc.scrollIntoViewIfNeeded({ timeout });
        for (;;) {
            const was = await boxOf(loc);
            await loc.page().waitForTimeout(120);
            const first = await loc.evaluate((el) => {
                const r = el.getBoundingClientRect();
                const at = el.ownerDocument.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
                return !at ? "nothing" : el === at || el.contains(at) ? "" : `<${at.tagName.toLowerCase()}${at.id ? ` id="${at.id}"` : ""}>`;
            });
            // (For a thing in an app's frame: the frame itself is what the window's own document has at that place.
            // Home keeps an app's frame from presses while something of its own is settling.)
            const over = await (async () => {
                const frame = await (await loc.elementHandle({ timeout: 2000 }).catch(() => null))?.ownerFrame();
                const r = await loc.boundingBox();
                if (!frame || !r || frame === loc.page().mainFrame()) return "";
                return (await frame.frameElement()).evaluate((el, [x, y]) => {
                    const at = document.elementFromPoint(x, y);
                    return at === el ? "" : !at ? "nothing" : `the window's own <${at.tagName.toLowerCase()}${at.id ? ` id="${at.id}"` : ""}>, and not the frame`;
                }, [r.x + r.width / 2, r.y + r.height / 2]);
            })().catch(() => "");
            if (was && was === (await boxOf(loc)) && !first && !over && !(await loc.isDisabled().catch(() => false))) break;
            if (Date.now() > end) throw new Error(`a press on ${loc}: not in ${timeout} ms${first || over ? ` (at its middle is ${first || over})` : " (it does not come to rest, or is disabled)"}`);
        }
        // (And the press is heard in the thing's own document, or the step ends here: an aim is not taken on trust.)
        await loc.evaluate((el) => {
            const view = el.ownerDocument.defaultView;
            view.pressLanded = null;
            el.ownerDocument.addEventListener("mousedown", (e) => (view.pressLanded = el === e.target || el.contains(e.target) ? "it" : `<${e.target.tagName.toLowerCase()}>`), { capture: true, once: true });
        });
        const r = await loc.boundingBox();
        const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
        const top = loc.page();
        const named = (el) => (el ? `<${el.tagName.toLowerCase()}${el.id ? ` id="${el.id}"` : ""}${el.className && typeof el.className === "string" ? ` class="${el.className}"` : ""}>` : "nothing");
        await top.evaluate(`window.pressSeen = null; window.addEventListener("mousedown", (e) => (window.pressSeen = [Math.round(e.clientX), Math.round(e.clientY), (${named})(e.target)].join(" ")), { capture: true, once: true }); undefined`);
        const drawnThere = await top.evaluate(`(${named})(document.elementFromPoint(${x}, ${y}))`);
        await top.mouse.click(...aim(x, y));
        // (A document that went away with the press cannot be asked: the press did something.)
        const landed = await loc.evaluate((el) => el.ownerDocument.defaultView.pressLanded, null, { timeout: 2000 }).catch(() => "it");
        if (landed !== "it")
            throw new Error(
                `a press aimed at the middle of ${loc} (${Math.round(x)},${Math.round(y)} in the window) landed on ${landed ?? "nothing in its document"}; the window's own document has ${drawnThere} there, and heard the press at ${await top.evaluate("window.pressSeen").catch(() => "(gone)")}`,
            );
    };
    Object.getPrototypeOf(probe.locator("body")).click = function (options) {
        return pressAt(this, options);
    };
    Object.getPrototypeOf(probe).click = function (selector, options) {
        return pressAt(this.locator(selector).first(), options);
    };
    await probe.close();
}
let page = await context.newPage();

// ------------------------------------------------------------------ ears
const log = [];
const at = () => new Date().toISOString().slice(11, 23);
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
const watch = (p) => {
    p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && log.push(`${at()} [console.${m.type()} at ${short(p.url())}] ${m.text().slice(0, 300)}`));
    p.on("pageerror", (e) => log.push(`${at()} [page error at ${short(p.url())}] ${String(e?.message ?? e).slice(0, 300)}`));
};
watch(page);
context.on("page", watch);
// (Every request the node, or anything else, refused: said after a step that fails.)
context.on("response", (r) => r.status() >= 400 && log.push(`${at()} [http ${r.status()}] ${r.request().method()} ${r.url().replace(/[?#].*/, "").slice(0, 160)}`));

// THE PUSHED TRANSACTION, read from the bytes that leave the browser by a reader of its own (not
// src/host/signed-rows.ts, which is what is under test): the packed `SignedTransaction` of rust/psibase/src/block.rs.
// A record is the u32 size of its fixed part, then the fixed part (a member of no fixed size is a u32 offset from the
// fixed part's start), then the members' bytes; `transaction` is the first member and `proofs` the second, so the
// packed `Transaction` lies between their two offsets. ITS SHA-256 IS THE TRANSACTION'S ID.
const idOf = (body) => {
    const u32 = (i) => body.readUInt32LE(i);
    return createHash("sha256").update(body.subarray(4 + u32(4), 4 + u32(8))).digest("hex");
};
/** Every transaction pushed by any page, frame or worker of this browser, in order. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
    const body = request.postDataBuffer();
    let from = "(a worker)";
    try {
        from = new URL(request.frame().url()).origin;
    } catch {
        // No frame: a worker sent it.
    }
    const entry = { to: new URL(request.url()).origin, from, body, id: undefined, heardAt: Date.now(), status: undefined, reply: undefined };
    try {
        if (body) entry.id = idOf(body);
    } catch {
        // (Bytes this reader cannot read have no id here: the step that needs it says so.)
    }
    pushes.push(entry);
    request
        .response()
        .then(async (response) => {
            // The reply is a PushReply (packages/system/Transact/PUSH-LEVELS.md).
            entry.reply = await response?.json().catch(() => undefined);
            entry.status = response?.status() ?? 0;
        })
        .catch(() => (entry.status = 0));
});
/** The pushes made while `act` ran, once the node has answered each. */
const pushedBy = async (act) => {
    const from = pushes.length;
    const result = await act();
    for (const end = Date.now() + 30000; pushes.slice(from).some((p) => p.status === undefined) && Date.now() < end; ) await new Promise((next) => setTimeout(next, 100));
    return { result, sent: pushes.slice(from) };
};
const where = (p) => `${p.from === origin("supervisor") ? "the supervisor's" : new URL(p.from).host.split(".")[0] + "'s page"} -> ${new URL(p.to).host.split(".")[0]}`;

// ------------------------------------------------------------------ steps
let passed = 0;
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const step = async (label, fn) => {
    const from = log.length;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${label}${out ? ` — ${out}` : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${String(e?.message ?? e).slice(0, 2000)}`);
        let n = 0;
        for (const p of context.pages()) {
            if (shots) await p.screenshot({ path: `${shots}/fail-${n++}.png` }).catch(() => {});
            console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${(await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}"`);
            // (And each app's page it shows in a frame; the supervisor's and the vault's frames draw nothing.)
            for (const f of p.frames())
                if (f !== p.mainFrame() && !/^https:\/\/(supervisor|vault)\./.test(f.url()))
                    console.log(`       in it, ${short(f.url())}: "${(await f.locator("body").innerText({ timeout: 2000 }).catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}"`);
        }
        for (const line of log.slice(from).slice(-25)) console.log(`     ${line}`);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};

// ------------------------------------------------------------------ the passkey, and the wallet's page
// Chromium: its virtual passkey device, one page's. WebKit: the walk's own passkeys, in every page of the context;
// the sign-up's steps (signup-steps.mjs) ask a device for each window, and are answered by one that holds nothing.
const noDevice = { send: async (what) => (what === "WebAuthn.addVirtualAuthenticator" ? { authenticatorId: "none" } : what === "WebAuthn.getCredentials" ? { credentials: [] } : {}) };
const cdp = soft ? noDevice : await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
/** The visitor's windows, as signup-steps.mjs asks for them. */
const windows = soft ? { newCDPSession: async () => noDevice, waitForEvent: (...args) => context.waitForEvent(...args) } : context;
// A HARNESS PAGE is a small document the node serves at every app's origin to anybody, with no script and no
// policy of its own (`/common/chainid`: a line of JSON); the script below is run in it as the document is made.
// It loads the node's `/common/common-lib.js` and uses `clientPlugin()`, as any page of that app does. Nothing is
// routed (client-host.mjs says why a route must not be).
const HARNESS_PATH = "/common/chainid";
await context.addInitScript((harnessPath) => {
    if (window.top !== window || window.location.pathname !== harnessPath) return;
    const run = async () => {
        // (By its whole address: WebKit resolves an address in a script given this way against its own inspector's.)
        const lib = await import(new URL("/common/common-lib.js", window.location.href).href);
        const plugin = lib.clientPlugin();
        window.plugin = plugin;
        window.live = () =>
            new Promise((resolve) => {
                const stop = plugin.onState((s) => {
                    if (s.status !== "starting") {
                        resolve(s);
                        setTimeout(() => stop(), 0);
                    }
                });
            });
        /** A reading of the log, as a value: the rows, or the refusal's code and words. */
        window.readLog = (account, query) =>
            plugin.signedLog(account, query).then(
                (said) => ({ ok: true, rows: said.rows, more: said.more }),
                (e) => ({ ok: false, code: e?.code, message: String(e?.message ?? e) }),
            );
        window.ready = true;
    };
    const start = () => run().catch((e) => console.error("harness:", e));
    if (document.body) start();
    else document.addEventListener("DOMContentLoaded", start);
}, HARNESS_PATH);
const harness = async (app, p = page) => {
    await p.goto(`${origin(app)}${HARNESS_PATH}`);
    await p.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
};
/** The supervisor's own frame in a page: the only place the log's own calls can be made from. */
const hostFrameOf = (p = page) => {
    const frame = p.frames().find((f) => f !== p.mainFrame() && f.url().startsWith(`${origin("supervisor")}/host.html`));
    check(frame, `the page has no frame of the supervisor's host: ${p.frames().map((f) => short(f.url())).join(", ")}`);
    return frame;
};
const hex = (bytes) => Buffer.from(bytes).toString("hex");
/** The account's rows as the supervisor's frame reads them, newest first; each row's bytes as hex. */
const rowsOf = (account, p = page) =>
    hostFrameOf(p).evaluate(async (who) => {
        if (!globalThis.signedLog) throw new Error("this supervisor keeps no log of what was sent (its frame has no `signedLog`)");
        const rows = await globalThis.signedLog.rows(who);
        return rows.map((row) => ({ ...row, bytes: row.bytes ? Array.from(row.bytes, (b) => b.toString(16).padStart(2, "0")).join("") : undefined }));
    }, account);
/**
 * THE BILLING PLUGIN'S OWN ROWS on this device for `account` (the plugin of `vserver` keeps each bill it hears in its
 * table `Charge`), as hex: read from the browser's database of the plugins' tables, whose keys are [chain, user, app,
 * table, key]. (A database that is not there yet is not opened: opening it would make it, without its store.)
 */
const chargesOf = (account, p = page) =>
    hostFrameOf(p).evaluate(async (who) => {
        const NAME = "psibase-client-plugin-tables";
        if (!(await indexedDB.databases()).some((db) => db.name === NAME)) return [];
        return new Promise((resolve, reject) => {
            const open = indexedDB.open(NAME);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const db = open.result;
                const names = [...db.objectStoreNames];
                if (names.length === 0) return resolve([]);
                const out = [];
                const cursor = db.transaction(names, "readonly").objectStore(names[0]).openCursor();
                cursor.onerror = () => reject(cursor.error);
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at) return resolve((db.close(), out));
                    const key = at.key;
                    if (Array.isArray(key) && key[1] === who && key[2] === "vserver" && key[3] === "Charge") out.push(String(at.value));
                    at.continue();
                };
            };
        });
    }, account);
/**
 * One such row, read by this program (packages/system/VirtualServer/client-plugin `Charge`: every member of a fixed
 * size, packed in the order of its declaration; 213 bytes, after the one byte that says so: a record this small
 * says its size in one byte):
 * account u64, newest_first u64, block u32, reserve u8, then net_bytes, cpu_ns, disk_bytes, net_cost, cpu_cost,
 * disk_cost, cost, credit, disk_added, disk_removed, ... each 8 bytes. `fits`: the row's key part says the same block
 * (`newest_first` is all ones less (block << 16 | n)): this reading has the members where they are.
 */
const chargeOf = (row) => {
    const b = Buffer.from(row, "hex");
    const head = 1;
    if (b.length !== head + 213 || b[0] !== 213) return { fits: false, length: b.length, first: b[0] };
    const u64 = (at) => b.readBigUInt64LE(head + at);
    const block = b.readUInt32LE(head + 16);
    const n = 0xffff_ffff_ffff_ffffn - u64(8) - (BigInt(block) << 16n);
    return { fits: n >= 0n && n < 0x10000n && b[head + 20] <= 1, length: b.length, block, bill: { cpuNs: String(u64(29)), netBytes: String(u64(21)), diskAdded: String(u64(85)), diskRemoved: String(u64(93)), cost: String(b.readBigInt64LE(head + 69)) } };
};
/** The row's own word of its bill, once it has one: the bill is tied when the answer is folded, a moment after it. */
const billedRow = async (id, p = page) => {
    for (const end = Date.now() + 20000; ; ) {
        const found = (await rowsOf(A, p)).find((r) => r.id === id);
        if (found?.billed || found?.billShared || Date.now() > end) return found;
        await p.waitForTimeout(250);
    }
};
/** A bill's four lines as Activity sets them out, by this program's own arithmetic. */
const grouped = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
const billLines = (b) => {
    const [cpu, net, added, removed, cost] = [b.cpuNs, b.netBytes, b.diskAdded, b.diskRemoved, b.cost].map(BigInt);
    const micro = (cpu + 500n) / 1000n;
    const bytes = (n) => `${grouped(n)} ${n === 1n ? "byte" : "bytes"}`;
    return [
        ["CPU time", cpu < 1000n ? `${cpu} ns` : `${grouped(micro / 1000n)}.${String(micro % 1000n).padStart(3, "0")} ms`],
        ["Disk", added === 0n && removed === 0n ? "none" : [added > 0n ? `+${bytes(added)}` : "", removed > 0n ? `-${bytes(removed)}` : ""].filter(Boolean).join(", ")],
        ["Network", bytes(net)],
        ["Fuel", cost < 0n ? `${grouped(-cost)} given back` : grouped(cost)],
    ];
};
const leave = (account, app, allowed, p = page) => hostFrameOf(p).evaluate(([who, name, on]) => globalThis.signedLog.setReader(who, name, on), [account, app, allowed]);
const readersOf = (account, p = page) => hostFrameOf(p).evaluate((who) => globalThis.signedLog.readers(who), account);
const stateOfRow = (row) => {
    const a = row.answer;
    if (!a || a.status === 0) return "sent";
    if (a.status !== 200 || a.outcome !== "ok") return "not-in";
    return a.block ? (a.level === "final" ? "final" : "in-block") : "accepted";
};
const psi = async () => (await page.evaluate(() => window.plugin.call("balances", { page: { first: 20, after: null, last: null, before: null } }))).edges.find((e) => e.node.token.id === 1)?.node.amount;

// ------------------------------------------------------------------ the walk
await step(`${A} signs up by passkey on the way to the wallet`, async () => {
    await page.goto(`${origin(WALLET)}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    const visitor = { context: windows, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true };
    await carryOn(visitor, A, { host: `${WALLET}.${root}` });
    page = visitor.page;
    await page.waitForURL((u) => u.host === `${WALLET}.${root}` && u.pathname === "/", { timeout: 60000 });
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.status === "live" && state.user === A, `the wallet's page is ${JSON.stringify(state)}`);
    await page.waitForFunction(async () => (await window.plugin.call("balances", { page: { first: 20, after: null, last: null, before: null } })).edges.some((e) => e.node.token.id === 1 && Number(e.node.amount) > 2), null, { timeout: 30000, polling: 500 });
    return `${pushes.length} transaction(s) pushed on the way: ${pushes.map(where).join("; ") || "none"}; ${await psi()} psi`;
});

let sent, pressedAt, answeredAt, receipt;
await step("send 1.5 psi from the wallet's page: one transaction leaves the browser, and the node says which block it is in", async () => {
    pressedAt = Date.now();
    const made = await pushedBy(() => page.evaluate(() => window.plugin.call("send", { token: 1, to: "prod", amount: "1.5000", memo: "walked into the log", require_ack: false })));
    answeredAt = Date.now();
    receipt = made.result;
    check(made.sent.length === 1, `${made.sent.length} transactions were pushed for one transfer`);
    sent = made.sent[0];
    check(sent.status === 200 && sent.reply?.outcome === "ok", `the node answered ${sent.status} ${JSON.stringify(sent.reply)?.slice(0, 300)}`);
    check(/^[0-9a-f]{64}$/.test(sent.reply.id ?? ""), `the node's answer names no transaction id: ${JSON.stringify(sent.reply).slice(0, 300)}`);
    check(sent.id === sent.reply.id, `this program reads the id ${sent.id} from the bytes; the node says ${sent.reply.id}`);
    check(Number.isInteger(sent.reply.block?.number) && sent.reply.block.number > 0, `the node's answer names no block: ${JSON.stringify(sent.reply.block)}`);
    return `id ${sent.id.slice(0, 16)}…, ${sent.body.length} bytes, sent by ${where(sent)}; the node: level ${sent.reply.level}, block ${sent.reply.block.number}`;
});

let row;
await step("THE LOG HAS IT: the row's id is the node's and this program's own, its bytes are the bytes that left, and its answer is the node's", async () => {
    const rows = await rowsOf(A);
    row = rows.find((r) => r.id === sent.reply.id);
    check(row, `no row has the id ${sent.reply.id}; the log's rows: ${rows.map((r) => `${r.id.slice(0, 12) || "(unread)"} ${r.path}`).join(", ") || "none"}`);
    check(rows.filter((r) => r.id === sent.reply.id).length === 1, "the transaction has more than one row");
    check(row.bytes === hex(sent.body), `the row's bytes are not what left the browser (${row.bytes?.length / 2} bytes kept, ${sent.body.length} sent)`);
    check(row.size === sent.body.length, `the row says ${row.size} bytes; ${sent.body.length} were sent`);
    check(row.account === A, `the row is filed under ${row.account}`);
    check(row.app === WALLET, `the row says it was sent for the app "${row.app}"`);
    check(row.to === sent.to, `the row says it was posted to ${row.to}; it was posted to ${sent.to}`);
    check(row.at >= pressedAt && row.at <= answeredAt, `the row's time ${row.at} is not between the press (${pressedAt}) and the answer (${answeredAt})`);
    const acts = row.actions.map((a) => `${a.sender}:${a.service}/${a.method}`);
    check(row.actionCount === row.actions.length && row.actions.length >= 1 && row.actions.every((a) => a.sender === A), `the row's actions are ${acts.join(", ")}`);
    // (An account's first transaction through the supervisor also publishes its key roots: more actions than the one asked for.)
    check(row.actions.some((a) => a.service === "tokens" && a.method === "transfer"), `the row names no transfer at tokens: ${acts.join(", ")}`);
    check(row.proofs >= 1 && row.claims === row.proofs, `the row says ${row.claims} claims and ${row.proofs} proofs`);
    // (What a person confirms is SEQUENCED, common-lib tapos.ts: the field that is otherwise the expiration carries the
    // sender's sequence, which starts from the head block's time in seconds. Otherwise it is a time just ahead.)
    const sequenced = ((row.tapos?.flags ?? 0) & 2) !== 0;
    check(row.tapos && Math.abs(row.tapos.expiration - pressedAt / 1000) < (sequenced ? 3600 : 60), `the row's ${sequenced ? "sequence" : "expiration"} is ${row.tapos?.expiration} (flags ${row.tapos?.flags}); pressed at ${pressedAt}`);
    const a = row.answer;
    check(a && a.status === 200 && a.outcome === "ok" && a.level === sent.reply.level, `the row's answer is ${JSON.stringify(a)}; the node said level ${sent.reply.level}, outcome ${sent.reply.outcome}`);
    check(a.id === sent.reply.id, `the row keeps the node's id as ${a.id}`);
    check(a.block?.number === sent.reply.block.number && a.block?.id === sent.reply.block.id, `the row's block is ${JSON.stringify(a.block)}; the node said ${JSON.stringify(sent.reply.block)}`);
    check(["in-block", "final"].includes(stateOfRow(row)), `the row's state is ${stateOfRow(row)}`);
    check(receipt?.block === a.block.number, `the wallet's receipt names block ${receipt?.block}; the row ${a.block.number}`);
    return `${acts.join(", ")} for ${row.app}, by the path "${row.path}", ${row.size} bytes, ${sequenced ? "sequence" : "good until"} ${row.tapos.expiration}, ${stateOfRow(row)} ${a.block.number} (${a.block.id.slice(0, 16)}…)`;
});

await step("THE ROW SAYS WHAT THE NETWORK BILLED FOR IT: the five figures, and they are the billing plugin's own for that block on this device", async () => {
    const mine = await billedRow(sent.reply.id);
    check(mine?.billed && !mine.billShared, `the transfer's row says of its bill: ${JSON.stringify({ billed: mine?.billed, billShared: mine?.billShared })}`);
    const b = mine.billed;
    check(same(Object.keys(b).sort(), ["cost", "cpuNs", "diskAdded", "diskRemoved", "netBytes"]) && Object.values(b).every((v) => typeof v === "string" && /^(0|-?[1-9][0-9]*)$/.test(v)), `the row's bill is ${JSON.stringify(b)}`);
    check(BigInt(b.cpuNs) > 0n && BigInt(b.netBytes) > 0n, `a transfer that ran for no time, or had no size: ${JSON.stringify(b)}`);
    // THE DEVICE'S OWN STATEMENT: the one row the billing plugin wrote for that block.
    const charges = (await chargesOf(A)).map(chargeOf);
    check(charges.length > 0 && charges.every((c) => c.fits), `this program cannot read the billing plugin's rows: ${JSON.stringify(charges.map((c) => ({ fits: c.fits, length: c.length, first: c.first, block: c.block })))}`);
    const ofBlock = charges.filter((c) => c.block === sent.reply.block.number);
    check(ofBlock.length === 1, `the billing plugin has ${ofBlock.length} rows for block ${sent.reply.block.number}; its blocks: ${charges.map((c) => c.block).join(", ")}`);
    check(same({ cpuNs: b.cpuNs, netBytes: b.netBytes, diskAdded: b.diskAdded, diskRemoved: b.diskRemoved, cost: b.cost }, ofBlock[0].bill), `the row says ${JSON.stringify(b)}; the billing plugin's row for the block says ${JSON.stringify(ofBlock[0].bill)}`);
    row = { ...row, billed: b };
    return `block ${sent.reply.block.number}: ran ${b.cpuNs} ns, ${b.netBytes} bytes on the network, disk +${b.diskAdded} -${b.diskRemoved}, cost ${b.cost}; the billing plugin's row says the same`;
});

await step("EVERY push the browser made since the first page: one a document of the supervisor's sent has a row with the node's id; one another page sent by itself has none", async () => {
    const rows = await rowsOf(A);
    const ids = new Set(rows.map((r) => r.id));
    const mine = pushes.filter((p) => p.from === origin("supervisor"));
    const others = pushes.filter((p) => p.from !== origin("supervisor"));
    const missing = mine.filter((p) => !p.id || !ids.has(p.id));
    check(missing.length === 0, `${missing.length} of the supervisor's ${mine.length} pushes have no row: ${missing.map((p) => `${p.id?.slice(0, 12)} to ${p.to}`).join(", ")}`);
    for (const p of mine) {
        const r = rows.find((each) => each.id === p.id);
        check(r.answer?.id === p.reply?.id && r.answer?.block?.number === p.reply?.block?.number, `the row of ${p.id.slice(0, 12)} answers ${JSON.stringify(r.answer)?.slice(0, 200)}; the node said ${JSON.stringify(p.reply)?.slice(0, 200)}`);
    }
    const strays = rows.filter((r) => !pushes.some((p) => p.id === r.id));
    check(strays.length === 0, `the log has ${strays.length} row(s) of nothing this browser pushed: ${strays.map((r) => r.id.slice(0, 12)).join(", ")}`);
    const logged = others.filter((p) => p.id && ids.has(p.id));
    check(logged.length === 0, `a row exists for a push that no document of the supervisor's sent: ${logged.map(where).join("; ")}`);
    return `${mine.length} sent by the supervisor's documents, ${rows.length} rows (paths: ${[...new Set(rows.map((r) => r.path))].join(", ")}); NOT IN THE LOG, sent by another origin's own page: ${others.map(where).join("; ") || "none"}`;
});

await step("a push the node REFUSES is a row too: not-in, with the node's words (a transfer of more than the account holds)", async () => {
    const before = (await rowsOf(A)).length;
    const made = await pushedBy(() => page.evaluate(() => window.plugin.attempt("send", { token: 1, to: "prod", amount: "1000000.0000", memo: "more than there is", require_ack: false })));
    check(made.result?.ok === false, `the transfer of 1,000,000 psi was not refused: ${JSON.stringify(made.result).slice(0, 200)}`);
    const rows = await rowsOf(A);
    if (made.sent.length === 0) {
        check(rows.length === before, `nothing was pushed, and the log grew from ${before} to ${rows.length} rows`);
        return `NOT ASKED OF THE NODE: the wallet's plugin refused first ("${String(made.result.error?.message ?? "").slice(0, 80)}"); nothing was pushed and no row was written`;
    }
    const refused = made.sent.at(-1);
    check(refused.status !== 200 || refused.reply?.outcome !== "ok", `the node took it: ${JSON.stringify(refused.reply).slice(0, 200)}`);
    const r = rows.find((each) => each.id === refused.id);
    check(r, `the refused push ${refused.id?.slice(0, 12)} has no row`);
    check(stateOfRow(r) === "not-in", `the refused push's row is "${stateOfRow(r)}": ${JSON.stringify(r.answer).slice(0, 200)}`);
    check(!r.answer.block, `the refused push's row names a block: ${JSON.stringify(r.answer.block)}`);
    check(typeof r.answer.error === "string" && r.answer.error.length > 0, `the refused push's row keeps no words: ${JSON.stringify(r.answer).slice(0, 200)}`);
    return `status ${refused.status}, outcome ${refused.reply?.outcome}; the row: not-in, "${r.answer.error.slice(0, 80)}"`;
});

await step("THE LOG OUTLIVES THE PAGE: the first tab closed, a new one reads the same rows", async () => {
    const had = (await rowsOf(A)).map((r) => `${r.at} ${r.name} ${r.id} ${JSON.stringify(r.answer)}`);
    const next = await context.newPage();
    await page.close();
    page = next;
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.status === "live" && state.user === A, `the wallet's page is ${JSON.stringify(state)}`);
    const has = (await rowsOf(A)).map((r) => `${r.at} ${r.name} ${r.id} ${JSON.stringify(r.answer)}`);
    check(JSON.stringify(has) === JSON.stringify(had), `the rows changed: ${had.length} before, ${has.length} after`);
    return `${has.length} rows, each as it was`;
});

await step("NO APP READS IT WITHOUT LEAVE: the wallet's own page is refused (no-leave) and nobody is asked; another account's log is refused (another-account)", async () => {
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === false && said.code === "no-leave", `the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const other = await page.evaluate(() => window.readLog("prod"));
    check(other.ok === false && other.code === "another-account", `asked for prod's log, the page was answered ${JSON.stringify(other).slice(0, 300)}`);
    const one = await page.evaluate(([who, r]) => window.readLog(who, { at: r.at, name: r.name }), [A, row]);
    check(one.ok === false && one.code === "no-leave", `asked for one row, the page was answered ${JSON.stringify(one).slice(0, 300)}`);
    const readers = await readersOf(A);
    check(readers.length === 0, `an app is on the list of those that asked, though no Home asked the person: ${JSON.stringify(readers)}`);
    return `"${said.message}"`;
});

await step("WITH LEAVE (written by this program in the supervisor's frame, standing in for Home's switch) the same call gives the rows; taken back, it is refused again", async () => {
    await leave(A, WALLET, true);
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === true, `with leave, the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const mine = said.rows.find((r) => r.id === sent.reply.id);
    check(mine, `the rows given to the page do not have the transfer: ${said.rows.map((r) => r.id.slice(0, 12)).join(", ")}`);
    check(["in-block", "final"].includes(mine.state) && mine.differs === false, `the page is told the state "${mine.state}", differs ${mine.differs}`);
    check(mine.answer?.block?.number === sent.reply.block.number && mine.answer?.block?.id === sent.reply.block.id, `the page is told the block ${JSON.stringify(mine.answer?.block)}`);
    check(mine.bytes === undefined, "a list of rows carries a row's bytes");
    check(said.rows.every((r, i) => i === 0 || r.at <= said.rows[i - 1].at), "the rows are not newest first");
    const one = await page.evaluate(([who, r]) => window.readLog(who, { at: r.at, name: r.name }), [A, mine]);
    check(one.ok === true && one.rows.length === 1 && one.rows[0].id === mine.id, `asked for the one row, the page was answered ${JSON.stringify(one).slice(0, 300)}`);
    check(one.rows[0].bytes === undefined, "the one row carries the bytes that were sent, though the page did not ask for them whole");
    check(one.rows[0].holds === "whole", `the one row says this device holds "${one.rows[0].holds}" of a small transaction`);
    check(one.rows[0].actions.every((a) => typeof a.data === "string" && a.data.length === 2 * a.size && hex(sent.body).includes(a.data)), `the one row's actions do not each carry their arguments as they left the browser: ${JSON.stringify(one.rows[0].actions).slice(0, 300)}`);
    const whole = await page.evaluate(([who, r]) => window.readLog(who, { at: r.at, name: r.name, whole: true }), [A, mine]);
    check(whole.ok === true && whole.rows.length === 1 && whole.rows[0].bytes === hex(sent.body), "asked for whole, the one row's bytes are not what left the browser");
    const stillNot = await page.evaluate(() => window.readLog("prod"));
    check(stillNot.ok === false && stillNot.code === "another-account", `with leave for ${A}'s log, prod's was answered ${JSON.stringify(stillNot).slice(0, 200)}`);
    await leave(A, WALLET, false);
    const after = await page.evaluate((who) => window.readLog(who), A);
    check(after.ok === false && after.code === "no-leave", `the leave taken back, the page was answered ${JSON.stringify(after).slice(0, 300)}`);
    const readers = await readersOf(A);
    check(readers.length === 1 && readers[0].app === WALLET && readers[0].allowed === false, `the list of apps that asked is ${JSON.stringify(readers)}`);
    return `${said.rows.length} rows to the page, the transfer ${mine.state} ${mine.answer.block.number}; the wallet stays on the list as an app without leave`;
});

// What any page asks the node for a schema (`packages`' `/schema?service=`, through the asking page's own address).
const schemaAsks = [];
context.on("request", (request) => {
    const u = new URL(request.url());
    if (!u.pathname.endsWith("/schema")) return;
    const entry = { from: u.host.split(".")[0], path: u.pathname, service: u.searchParams.get("service"), status: undefined };
    schemaAsks.push(entry);
    request
        .response()
        .then((response) => (entry.status = response?.status() ?? 0))
        .catch(() => (entry.status = 0));
});
const frameAt = (app) => page.frames().find((f) => f !== page.mainFrame() && f.url().startsWith(`${origin(app)}/`));
await step("AN APP SHOWN INSIDE HOME: Activity's address opens its page in the App Store, in Home; \"Add app\" is a row that names the App Store, shown in Home; Activity opens, HOME ASKS, and until the answer Activity shows nothing of the log", async () => {
    await page.goto(`${origin("activity")}/`);
    await page.waitForURL((u) => u.host === `home.${root}`, { timeout: 60000 });
    const store = await (async () => {
        for (const end = Date.now() + 60000; Date.now() < end; await page.waitForTimeout(200)) if (frameAt("appstore")) return frameAt("appstore");
        throw new Error(`Home did not show the App Store for Activity's address; it is at ${page.url()} (is the Activity package installed on this chain?)`);
    })();
    const add = store.locator('button:has-text("Add app")').first();
    await add.waitFor({ state: "visible", timeout: 60000 });
    const made = await pushedBy(async () => {
        await add.click();
        for (const end = Date.now() + 60000; Date.now() < end && !frameAt("activity"); ) await page.waitForTimeout(200);
    });
    check(made.sent.length === 1, `${made.sent.length} transactions were pushed for "Add app"`);
    const added = made.sent[0];
    check(added.status === 200 && added.reply?.outcome === "ok", `the node answered ${added.status} ${JSON.stringify(added.reply)?.slice(0, 300)}`);
    check(added.from === origin("supervisor"), `"Add app" was pushed by ${added.from}`);
    const r = (await rowsOf(A)).find((each) => each.id === added.reply.id);
    check(r, `the push of "Add app" (${added.reply.id.slice(0, 12)}) has no row`);
    const acts = r.actions.map((a) => `${a.service}/${a.method}`);
    check(acts.includes("appstore/add"), `the row's actions are ${acts.join(", ")}`);
    check(r.app === "appstore" && r.shell === "home", `the row says it was sent for the app "${r.app}", shown in "${r.shell}"`);
    check(r.answer?.block?.number === added.reply.block?.number && r.answer.block.id === added.reply.block.id, `the row's block is ${JSON.stringify(r.answer?.block)}; the node said ${JSON.stringify(added.reply.block)}`);
    // ITS BILL TOO: sent from an app's frame under Home, another document than the wallet's tab of step 2.
    const bill = (await billedRow(added.reply.id))?.billed;
    check(bill && BigInt(bill.cpuNs) > 0n, `the row of "Add app" has no bill: ${JSON.stringify((await rowsOf(A)).find((each) => each.id === added.reply.id))?.slice(0, 600)}`);
    const activity = frameAt("activity");
    check(activity, `Activity did not open in Home after it was added; Home is at ${page.url()}`);
    // HOME'S QUESTION, in Home's own page (not in the app's frame).
    await page.locator("#signed-ask-allow").waitFor({ state: "visible", timeout: 30000 });
    const title = (await page.locator("#signed-ask-title").innerText()).trim();
    check(/activity/i.test(title), `Home's question is "${title}"`);
    const says = (await activity.locator("body").innerText()).replace(/\s+/g, " ").trim();
    check((await activity.locator("a.li").count()) === 0 && !says.includes(added.reply.id.slice(0, 8)) && !says.includes(sent.reply.id.slice(0, 8)) && !/appstore|tokens/.test(says), `before the answer Activity shows something of the log: "${says.slice(0, 200)}"`);
    check(schemaAsks.filter((a) => a.from === "activity").length === 0, `Activity asked the node for a schema before anything was opened: ${JSON.stringify(schemaAsks)}`);
    if (shots) await page.screenshot({ path: `${shots}/home-asks.png` });
    // (A press is taken once the answers are no longer dim: Home holds them a moment, so that a press meant for the page under the sheet is not an answer.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("signed-ask-allow")).opacity === "1", null, { timeout: 15000 });
    await page.locator("#signed-ask-allow").click();
    return `${acts.join(", ")} for ${r.app}, shown in ${r.shell}, in block ${r.answer.block.number}, billed ${bill.cpuNs} ns and ${bill.cost}; Home asked "${title}"; Activity until then: "${says.slice(0, 100)}"`;
});

// THE TRANSFER ACTIVITY IS HELD TO from here on is one THE WALLET SENDS INSIDE HOME, by its own Send screen: every
// engine keeps it where Home's Activity reads. (The transfer of step 2 left the wallet's own tab. Chromium has one
// database of the supervisor's whatever page shows its frame. WEBKIT KEEPS A FRAME'S DATABASE APART FOR EACH ADDRESS
// IN THE ADDRESS BAR, on one site too: seen 2026-12-22 in Playwright's WebKit 27.2 on a name under lvh.me, by a
// probe of its own: a record written in the supervisor's frame under the wallet's address is not there under
// Home's, nor in the supervisor's own tab; localStorage is the same in all three. So in that engine the log under
// Home is another than the log under an app's own tab, and the next step SAYS which it found without holding it.)
const MEMO_IN_HOME = "sent inside home";
let shownSent, shownRow;
await step("THE WALLET INSIDE HOME SENDS 1 psi from its own Send screen: a row that names the wallet, shown in Home, with the bytes that left and its bill (where the wallet is not one of the account's apps yet, the App Store's page adds it first)", async () => {
    // (The answer of the step before is seen to have been taken, by Activity's list, before Home is sent elsewhere.)
    await frameAt("activity").locator("a.li").first().waitFor({ state: "visible", timeout: 30000 });
    await page.goto(`${origin("home")}/@${WALLET}/`);
    let addedIt = false;
    for (const end = Date.now() + 90000; !frameAt(WALLET); await page.waitForTimeout(300)) {
        check(Date.now() < end, `neither the wallet nor the App Store's page for it came up in Home; it is at ${page.url()}`);
        const add = frameAt("appstore")?.locator('button:has-text("Add app")').first();
        if (!addedIt && add && (await add.isVisible().catch(() => false))) {
            await add.click();
            addedIt = true;
        }
    }
    const wallet = frameAt(WALLET);
    const toSend = wallet.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true });
    await toSend.waitFor({ state: "visible", timeout: 90000 });
    await toSend.click();
    await wallet.locator("#send-to").waitFor({ state: "visible", timeout: 30000 });
    await wallet.fill("#send-to", "prod");
    await wallet.fill("#send-amount", "1");
    await wallet.fill("#send-memo", MEMO_IN_HOME);
    const made = await pushedBy(async () => {
        await wallet.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        await wallet.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: 60000 });
    });
    check(made.sent.length === 1, `${made.sent.length} transactions were pushed for one Send: ${made.sent.map(where).join("; ")}`);
    shownSent = made.sent[0];
    check(shownSent.status === 200 && shownSent.reply?.outcome === "ok", `the node answered ${shownSent.status} ${JSON.stringify(shownSent.reply)?.slice(0, 300)}`);
    check(shownSent.from === origin("supervisor") && shownSent.id === shownSent.reply.id, `the Send was pushed by ${shownSent.from}; this program reads the id ${shownSent.id}, the node says ${shownSent.reply.id}`);
    shownRow = await billedRow(shownSent.reply.id);
    check(shownRow, `the Send (${shownSent.reply.id.slice(0, 12)}) has no row; the log's rows: ${(await rowsOf(A)).map((r) => `${r.id.slice(0, 12)} ${r.app}`).join(", ") || "none"}`);
    const acts = shownRow.actions.map((a) => `${a.service}/${a.method}`);
    check(acts.includes(`${WALLET}/transfer`), `the row's actions are ${acts.join(", ")}`);
    check(shownRow.app === WALLET && shownRow.shell === "home", `the row says it was sent for the app "${shownRow.app}", shown in "${shownRow.shell}"`);
    check(shownRow.bytes === hex(shownSent.body), `the row's bytes are not what left the browser (${shownRow.bytes?.length / 2} bytes kept, ${shownSent.body.length} sent)`);
    check(shownRow.billed && !shownRow.billShared && BigInt(shownRow.billed.cpuNs) > 0n, `the row says of its bill: ${JSON.stringify({ billed: shownRow.billed, billShared: shownRow.billShared })}`);
    // (Back to Activity, which has its leave: its list is the next step's.)
    await page.goto(`${origin("home")}/@activity/`);
    for (const end = Date.now() + 60000; !frameAt("activity"); await page.waitForTimeout(200)) check(Date.now() < end, `Activity did not open in Home; it is at ${page.url()}`);
    return `${acts.join(", ")} for ${shownRow.app}, shown in ${shownRow.shell}, ${shownSent.body.length} bytes, block ${shownSent.reply.block.number}, billed ${shownRow.billed.cpuNs} ns and ${shownRow.billed.cost}${addedIt ? "; the App Store's page added the wallet first" : "; the wallet was one of the account's apps"}`;
});

await step("WITH THAT LEAVE ACTIVITY SHOWS WHAT WAS SENT: the transfer sent inside Home is in its list, and its screen shows each action's arguments as JSON, read with the schema the node served for its service, asked once a service", async () => {
    const activity = frameAt("activity");
    await activity.locator("a.li").first().waitFor({ state: "visible", timeout: 30000 });
    check(schemaAsks.filter((a) => a.from === "activity").length === 0, `the list asked the node for a schema: ${JSON.stringify(schemaAsks)}`);
    // (The row of the step before, by its time and its name, as the list links it.)
    const line = activity.locator(`a.li[href="#/tx/${shownRow.at}/${shownRow.name}"]`);
    const listed = await activity.locator("a.li").evaluateAll((all) => all.map((a) => a.getAttribute("href")));
    check((await line.count()) === 1, `the list has no line for the transfer sent inside Home: ${JSON.stringify(listed)}`);
    // THE TRANSFER THE WALLET'S OWN TAB SENT (step 2): held where the engine has one database; said where it has not.
    const fromTheTab = listed.includes(`#/tx/${row.at}/${row.name}`);
    if (ENGINE !== "webkit") check(fromTheTab, `the list has no line for the transfer the wallet's own tab sent: ${JSON.stringify(listed)}`);
    // HOME GOES ON SHOWING ACTIVITY after a press on a line of its list (a link to a place in the page's own
    // address). What the frame and its document did at the press is counted here, and said if Home covers the page.
    const frameOfActivity = await activity.frameElement();
    await frameOfActivity.evaluate((el) => {
        window.frameLoads = 0;
        el.addEventListener("load", () => (window.frameLoads += 1));
    });
    await activity.evaluate(() => {
        window.sameDocument = true;
        window.hashChanges = 0;
        window.addEventListener("hashchange", () => (window.hashChanges += 1));
    });
    await line.click();
    await activity.locator(".li.flat .args").first().waitFor({ state: "visible", timeout: 30000 });
    await page.waitForTimeout(1500);
    const coverNow = await page.evaluate(() => {
        const cover = document.getElementById("cover");
        return cover && !cover.hidden && cover.getBoundingClientRect().height > 0 ? (cover.innerText || "(no words)").replace(/\s+/g, " ").trim() : "";
    });
    check(
        !coverNow,
        `after a press on a line of Activity's list Home covers Activity: "${coverNow}"; at the press the frame fired "load" ${await page.evaluate(() => window.frameLoads)} time(s); its document ${(await activity.evaluate(() => window.sameDocument === true).catch(() => false)) ? `is the one that was there, and heard "hashchange" ${await activity.evaluate(() => window.hashChanges)} time(s)` : "is another than was there"}; it is at ${activity.url().replace(/^https:\/\/[^/]+/, "")}`,
    );
    await activity.waitForFunction(() => [...document.querySelectorAll(".args")].every((a) => !a.textContent.includes("is being read")), null, { timeout: 30000 });
    const actions = await activity.locator(".li.flat").evaluateAll((lines) =>
        lines.map((each) => {
            const holder = each.querySelector(".args");
            return { name: each.querySelector(".w")?.textContent, json: holder?.querySelector(".json")?.textContent, says: [...(holder?.querySelectorAll(":scope > .s") ?? [])].map((s) => s.firstChild?.textContent) };
        }),
    );
    if (shots) await page.screenshot({ path: `${shots}/activity-in-home.png` });
    // THE DECIDING CHECK: what the screen says of the transfer is what was sent, by name.
    check(same(actions.map((a) => a.name), shownRow.actions.map((a) => `${a.service} · ${a.method}`)), `the screen names ${JSON.stringify(actions.map((a) => a.name))}; the row has ${JSON.stringify(shownRow.actions.map((a) => `${a.service}/${a.method}`))}`);
    const transfer = actions.find((a) => a.name === `${WALLET} · transfer`);
    check(transfer?.json, `the transfer's arguments were not read: ${JSON.stringify(transfer)}; asked: ${JSON.stringify(schemaAsks)}`);
    const said = JSON.parse(transfer.json);
    check(said.memo === MEMO_IN_HOME && said.to?.beneficiary === "prod" && said.from?.beneficiary === A && String(said.amount) === "10000" && said.token_id === 1, `the transfer reads as ${transfer.json.replace(/\s+/g, " ")}`);
    check(transfer.says.includes("as the service's schema reads them today"), `the reading is not said to be by today's schema: ${JSON.stringify(transfer.says)}`);
    // (Every action of this transaction is of a service that publishes a schema: each is read, the one declared with a capital letter too.)
    const unread = actions.filter((a) => !a.json);
    check(unread.length === 0, `not read: ${JSON.stringify(unread)}`);
    // WHAT THE NODE WAS ASKED: the schema of each service of this transaction, once, at Activity's own address.
    const mine = schemaAsks.filter((a) => a.from === "activity");
    for (const end = Date.now() + 10000; mine.some((a) => a.status === undefined) && Date.now() < end; ) await page.waitForTimeout(100);
    const services = [...new Set(shownRow.actions.map((a) => a.service))].sort();
    check(same(mine.map((a) => a.service).sort(), services) && mine.every((a) => a.status === 200 && a.path === "/proxy/packages/schema"), `the page asked ${JSON.stringify(mine)}; the transaction's services are ${services.join(", ")}`);
    check(schemaAsks.length === mine.length, `another page asked for a schema: ${JSON.stringify(schemaAsks)}`);
    // WHAT IT WAS BILLED: the row's own figures, in the screen's four lines.
    const billed = await activity.evaluate(() => ({
        heads: [...document.querySelectorAll("h2")].filter((h) => h.textContent === "What it was billed").length,
        lines: [...document.querySelectorAll("dl.bill .kv")].map((kv) => [kv.querySelector("dt").textContent, kv.querySelector("dd").textContent]),
        sentence: document.querySelector("p.bill")?.textContent ?? null,
    }));
    check(billed.heads === 1 && billed.sentence === null && same(billed.lines, billLines(shownRow.billed)), `the screen says of the bill ${JSON.stringify(billed)}; the row's figures are ${JSON.stringify(shownRow.billed)}, which read ${JSON.stringify(billLines(shownRow.billed))}`);
    if (shots) await activity.locator("dl.bill").scrollIntoViewIfNeeded().then(() => page.screenshot({ path: `${shots}/activity-bill-in-home.png` }));
    return `${billed.lines.map(([label, value]) => `${label} ${value}`).join(", ")} || ${actions.map((a) => `${a.name}: ${a.json.replace(/\s+/g, " ").slice(0, 160)}`).join(" || ")}; asked of the node: ${mine.map((a) => `${a.path}?service=${a.service} ${a.status}`).join(", ")}; the transfer the wallet's own tab sent: ${fromTheTab ? "in the list too" : "NOT IN THIS LIST (this engine keeps the supervisor's database apart for each address in the address bar)"}`;
});

// ------------------------------------------------------------------ inside Home: the bytes, the space, the two settings
// WHAT THE DEVICE HOLDS for an account, read from the browser's database of the log BY A READER OF THIS PROGRAM'S OWN
// (not src/host/signed-rows.ts, which is under test; the supervisor's frame is only where that database can be opened
// from): the account's running count and its settings as they are written there, every row with what it weighs, and
// every remembered line (half of a transaction's id, hex). A row weighs 256 bytes and what it keeps of the
// transaction; a remembered line 24 (signed-rows.ts `ROW_BYTES`, `weightOf`, `LINE_BYTES`: said again here on purpose,
// so that the count the supervisor keeps running is held against a count made anew).
const ROW_WEIGHT = 256;
const LINE_WEIGHT = 24;
const deviceOf = (account, p = page) =>
    hostFrameOf(p).evaluate(
        async ([who, rowWeight]) => {
            const NAME = "psibase-client-host-signed";
            // (A database that is not there is not opened: opening it would make it.)
            if (!(await indexedDB.databases()).some((d) => d.name === NAME)) return null;
            const db = await new Promise((resolve, reject) => {
                const request = indexedDB.open(NAME);
                request.onsuccess = () => resolve(request.result);
                request.onerror = () => reject(request.error);
            });
            try {
                const all = (store) =>
                    new Promise((resolve, reject) => {
                        const out = [];
                        const cursor = db.transaction(store, "readonly").objectStore(store).openCursor();
                        cursor.onerror = () => reject(cursor.error);
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return resolve(out);
                            if (at.key[1] === who) out.push([at.key, at.value]);
                            at.continue();
                        };
                    });
                // (A key's bytes come back as an ArrayBuffer; a value's as the Uint8Array that was put.)
                const hexOf = (bytes) => Array.from(bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : bytes, (b) => b.toString(16).padStart(2, "0")).join("");
                const account = (await all("accounts"))[0]?.[1];
                return {
                    keep: account?.keep ?? null,
                    counted: account ? { bytes: account.bytes, whole: account.whole, pruned: account.pruned, remembered: account.remembered, lines: account.lines } : null,
                    rows: (await all("sent")).map(([key, row]) => ({ at: key[2], name: key[3], id: hexOf(row.id), whole: Boolean(row.bytes), weight: rowWeight + (row.bytes ? row.bytes.length : row.actions.reduce((sum, a) => sum + (a.data ?? a.hash ?? []).length, 0)) })).sort((a, b) => a.at - b.at),
                    lines: (await all("remembered")).map(([key]) => hexOf(key[2])),
                };
            } finally {
                db.close();
            }
        },
        [account, ROW_WEIGHT],
    );
/** A size as Activity writes one (site/js/ways.js `sizeOf`), by this program's own arithmetic. */
const sizeInActivity = (n) => (n < 1024 ? `${n} ${n === 1 ? "byte" : "bytes"}` : n < 1024 ** 2 ? `${(Math.floor((n / 1024) * 10) / 10).toFixed(1)} KiB` : `${(Math.floor((n / 1024 ** 2) * 10) / 10).toFixed(1)} MiB`);
const MIB = 1024 ** 2;
const GIB = 1024 ** 3;
/** How many times Home's question about keeping less came up in Home's page, from here on (a question that is up and stays up is one). */
const countKeepQuestions = () =>
    page.evaluate(() => {
        window.keepQuestions = 0;
        let up = false;
        new MutationObserver(() => {
            const now = Boolean(document.querySelector('#signed-ask[data-asks="keep"]'));
            if (now && !up) window.keepQuestions += 1;
            up = now;
        }).observe(document.getElementById("signed-keep-root"), { childList: true, subtree: true });
    });
const keepQuestions = () => page.evaluate(() => window.keepQuestions);
/** The storage screen's two settings and what it says under them, as they are drawn now. */
const settingsShown = (activity) =>
    activity.evaluate(() => {
        const keep = document.getElementById("keep-for");
        const quota = document.getElementById("use-at-most");
        return { keepDays: keep?.value, quota: quota?.value, held: Boolean(keep?.disabled || quota?.disabled), says: document.querySelector('p[role="status"]')?.textContent ?? "" };
    });
/** The screen at rest (no change on its way) with these two settings in force. */
const settled = (activity, keepDays, quota) =>
    activity.waitForFunction(([days, bytes]) => !document.getElementById("keep-for")?.disabled && document.getElementById("keep-for")?.value === days && document.getElementById("use-at-most")?.value === bytes, [String(keepDays), String(quota)], { timeout: 30000 });
/** Chooses a space on the storage screen. One the page does not offer is added to the page's own list first, in the browser: a page may ask for any number, and this is how the walk has Activity's own code ask for one. */
const chooseSpace = (activity, bytes) =>
    activity.evaluate((value) => {
        const select = document.getElementById("use-at-most");
        if (![...select.options].some((o) => o.value === value)) select.append(Object.assign(document.createElement("option"), { value, textContent: `${value} bytes` }));
        select.value = value;
        select.dispatchEvent(new Event("change", { bubbles: true }));
    }, String(bytes));
/** Waits until a thing that slides in has stopped: the same place and size on two looks, a moment apart. */
const atRest = async (locator) => {
    let last = "";
    for (const end = Date.now() + 10000; Date.now() < end; await page.waitForTimeout(120)) {
        const now = JSON.stringify(await locator.boundingBox());
        if (now === last && now !== "null") return;
        last = now;
    }
    throw new Error(`it did not come to rest in 10 s: ${last}`);
};
/** Home's question about keeping less, once it is up in Home's own page and at rest: what it says. */
const keepQuestion = async () => {
    await page.locator('#signed-ask[data-asks="keep"] #signed-keep-yes').waitFor({ state: "visible", timeout: 30000 });
    // (Read where it comes to rest, once its answers are no longer dim: Home holds them a moment, and the sheet slides in.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("signed-keep-yes")).opacity === "1", null, { timeout: 15000 });
    await atRest(page.locator("#signed-ask"));
    const said = await page.evaluate(() => {
        const text = (id) => (document.getElementById(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
        const box = (id) => document.getElementById(id).getBoundingClientRect();
        return {
            app: text("signed-ask-title"),
            asks: text("signed-keep-asks"),
            changes: [...document.querySelectorAll("#signed-keep-changes li")].map((li) => [li.dataset.setting, li.textContent.replace(/\s+/g, " ").trim()]),
            today: text("signed-keep-today"),
            // (All of it is in the window: from its title to its two answers.)
            inWindow: box("signed-ask-title").top >= 0 && box("signed-keep-asks").top >= 0 && box("signed-keep-yes").bottom <= window.innerHeight && box("signed-keep-no").bottom <= window.innerHeight,
        };
    });
    check(said.inWindow, `Home's question is not all in the window: ${JSON.stringify(await page.locator("#signed-ask").boundingBox())}`);
    return said;
};
/** A press on one of the question's two answers, as a person makes it (the question is at rest and its answers are no longer dim: `keepQuestion`). */
const answerKeep = async (id) => {
    await page.locator(`#${id}`).click();
    await page.locator('#signed-ask[data-asks="keep"]').waitFor({ state: "detached", timeout: 30000 });
};

await step("INSIDE HOME THE BYTES ARRIVE: the transfer's screen has \"The bytes that were sent\", and they are the bytes that left the browser", async () => {
    const activity = frameAt("activity");
    const held = activity.locator("details").filter({ has: activity.locator("summary", { hasText: "The bytes that were sent" }) });
    await held.waitFor({ state: "attached", timeout: 30000 });
    const shown = (await held.locator("p").textContent()) ?? "";
    check(shown === hex(shownSent.body), `the screen has ${shown.length / 2} bytes (${shown.slice(0, 24)}…); ${shownSent.body.length} left the browser (${hex(shownSent.body).slice(0, 24)}…)`);
    const kept = await activity.locator(".kv", { has: activity.locator("dt", { hasText: "Kept here" }) }).locator("dd").textContent();
    check(kept === "the whole transaction", `the screen says of what is kept: "${kept}"`);
    return `${shown.length / 2} bytes, the same; "Kept here: ${kept}"`;
});

let device;
await step("WHAT THIS DEVICE KEEPS: the line under the list and the screen say what this program counts in the browser's database; in a browser tab Home's own sheet warns that history may be lost", async () => {
    const activity = frameAt("activity");
    device = await deviceOf(A);
    check(device && device.rows.length >= 2 && device.rows.every((r) => r.whole), `the device holds ${JSON.stringify(device)?.slice(0, 600)}`);
    // THE COUNT THE SUPERVISOR KEEPS RUNNING, against one made anew here from every row and line.
    const rowBytes = device.rows.reduce((sum, r) => sum + r.weight, 0);
    const total = rowBytes + device.lines.length * LINE_WEIGHT;
    check(device.counted.bytes === rowBytes && device.counted.lines === device.lines.length && device.counted.whole === device.rows.length && device.counted.pruned === 0 && device.counted.remembered === 0, `the running count is ${JSON.stringify(device.counted)}; counted anew: ${rowBytes} bytes in ${device.rows.length} rows, ${device.lines.length} lines`);
    // (Every transaction has its remembered line from the moment it is written.)
    check(device.rows.every((r) => device.lines.includes(r.id.slice(0, 32))), `a row has no remembered line: rows ${device.rows.map((r) => r.id.slice(0, 8)).join(", ")}; lines ${device.lines.map((l) => l.slice(0, 8)).join(", ")}`);
    check(device.keep === null, `the person set nothing yet, and the device has the settings ${JSON.stringify(device.keep)}`);
    await activity.locator("a.back").click();
    const line = activity.locator('p.kept a[href="#/storage"]');
    await line.waitFor({ state: "visible", timeout: 30000 });
    const under = (await line.textContent()) ?? "";
    check(under === `${sizeInActivity(total)} kept on this device`, `under the list: "${under}"; the device holds ${total} bytes, which reads "${sizeInActivity(total)}"`);
    await line.click();
    await activity.locator("#use-at-most").waitFor({ state: "visible", timeout: 30000 });
    const screen = await activity.evaluate(() => ({
        head: document.querySelector("h1")?.textContent,
        used: document.querySelector("p.used")?.textContent,
        lines: [...(document.querySelector("dl.card")?.querySelectorAll(".kv") ?? [])].map((kv) => [kv.querySelector("dt").textContent, kv.querySelector("dd").textContent]),
        warns: (document.querySelector(".warn p")?.textContent ?? "").replace(/\s+/g, " ").trim(),
        press: document.querySelector(".warn button")?.textContent ?? "",
    }));
    if (shots) await page.screenshot({ path: `${shots}/activity-storage-in-home.png` });
    check(screen.head === "Kept on this device" && screen.used === sizeInActivity(total), `the screen is headed "${screen.head}" and says "${screen.used}"`);
    check(same(screen.lines.slice(0, 3), [["Whole", String(device.rows.length)], ["Pruned", "0"], ["Hash and date only", "0"]]), `the screen's lines are ${JSON.stringify(screen.lines)}`);
    // (Where storage is not kept the settings that hold are: no limit of age, 256 MiB.)
    const shown = await settingsShown(activity);
    check(shown.keepDays === "0" && shown.quota === String(256 * MIB) && !shown.held, `the two settings are shown as ${JSON.stringify(shown)}`);
    // IN A BROWSER TAB HOME'S OWN SHEET SAYS IT, for every app: opened from Home's bar ("Improve your experience").
    // (Activity has a sentence of its own for this screen, with a press that opens that sheet, for a dock whose hello
    // says how its window runs and that has `improve`: this dock's does not yet, so the page says nothing of it and
    // the step holds nothing about it. Where the page has the press, the sheet is opened by it.)
    if (screen.press) await activity.locator(".warn button").click();
    else await page.locator('#up[data-pwa="improve"]').click();
    await page.locator("#improve-warn").waitFor({ state: "visible", timeout: 30000 });
    await atRest(page.locator("#improve-warn"));
    const homes = ((await page.locator("#improve-warn").textContent()) ?? "").replace(/\s+/g, " ").trim();
    check(/may be lost in a browser tab/.test(homes), `Home's sheet warns: "${homes}"`);
    const warnAt = await page.locator("#improve-warn").boundingBox();
    check(warnAt && warnAt.y >= 0 && warnAt.y + warnAt.height <= page.viewportSize().height, `Home's warning is not in the window: ${JSON.stringify(warnAt)}`);
    if (shots) await page.screenshot({ path: `${shots}/home-improve-warns.png` });
    await page.locator('[data-pwa="improve-close"]').first().click();
    await page.locator("#improve-warn").waitFor({ state: "hidden", timeout: 30000 });
    return `${device.rows.length} rows and ${device.lines.length} lines, ${total} bytes: "${under}"; ${screen.lines.map(([label, value]) => `${label} ${value}`).join(", ")}; Activity's own sentence for a tab: ${screen.warns ? `"${screen.warns}"` : "none (this dock's hello does not say how its window runs)"}; Home's sheet: "${homes}"`;
});

await countKeepQuestions();
await step("A LIMIT RAISED IS TAKEN AT ONCE AND NOBODY IS ASKED: 256 MiB to 1 GiB, and the device has it", async () => {
    const activity = frameAt("activity");
    await activity.locator("#use-at-most").selectOption(String(GIB));
    const weighed = await settingsShown(activity);
    check(weighed.says === "Nothing is removed by this.", `before the press the screen says "${weighed.says}"`);
    await activity.locator('button:text-is("Save")').click();
    await settled(activity, 0, GIB);
    const now = await deviceOf(A);
    check(same(now.keep, { keepDays: 0, quota: GIB }), `the device's settings are ${JSON.stringify(now.keep)}`);
    check(same(now.rows, device.rows) && same(now.lines, device.lines), "a row or a line changed");
    check((await keepQuestions()) === 0, "Home asked about a limit that was raised");
    return `the device: ${JSON.stringify(now.keep)}; Home asked nothing`;
});

await step("A LIMIT LOWERED IS PUT TO THE PERSON BY HOME, in Home's own page, with what would go today; until the answer nothing changes; \"Keep less\", and it holds", async () => {
    const activity = frameAt("activity");
    await activity.locator("#keep-for").selectOption("30");
    const weighed = await settingsShown(activity);
    check(weighed.says === "Home asks you first, and shows what would be removed.", `before the press the screen says "${weighed.says}"`);
    await activity.locator('button:text-is("Save")').click();
    const asked = await keepQuestion();
    if (shots) await page.screenshot({ path: `${shots}/home-asks-keep-less.png` });
    check(/activity/i.test(asked.app) && asked.asks === "Keep less history on this device?", `Home's question is "${asked.asks}", of "${asked.app}"`);
    // (Only the setting that changes is said: the new value first, the present one after it.)
    check(same(asked.changes, [["days", "Keep for 30 days (now: no limit)"]]), `the question says what changes as ${JSON.stringify(asked.changes)}`);
    check(asked.today === "Nothing would be removed today.", `of today the question says "${asked.today}"`);
    const waiting = await settingsShown(activity);
    check(waiting.says === "Home is asking you." && waiting.held, `while Home asks, Activity shows ${JSON.stringify(waiting)}`);
    const until = await deviceOf(A);
    check(same(until.keep, { keepDays: 0, quota: GIB }), `before the answer the device's settings are ${JSON.stringify(until.keep)}`);
    await answerKeep("signed-keep-yes");
    await settled(activity, 30, GIB);
    const now = await deviceOf(A);
    check(same(now.keep, { keepDays: 30, quota: GIB }), `after "Keep less" the device's settings are ${JSON.stringify(now.keep)}`);
    check(same(now.rows, device.rows) && same(now.lines, device.lines), "a row or a line changed, and nothing was to go today");
    check((await keepQuestions()) === 1, `Home's question came up ${await keepQuestions()} times`);
    return `Home: "${asked.asks}" ${asked.changes.map(([, said]) => said).join("; ")}. ${asked.today} The device after "Keep less": ${JSON.stringify(now.keep)}`;
});

let afterRemoval;
await step("A LIMIT THAT REMOVES SOMETHING TODAY: Home says how many transactions go; after \"Keep less\" exactly the oldest that many are gone, half of each id and its date stay, and Activity lists and counts what is left", async () => {
    const activity = frameAt("activity");
    // A SPACE THAT HOLDS ALL BUT THE OLDEST `gone` ROWS, to the byte (oldest first is the supervisor's rule, and no row
    // here has a large part to prune): by this program's own count, exactly those must go.
    const gone = Math.min(2, device.rows.length - 1);
    const stay = device.rows.slice(gone);
    const space = stay.reduce((sum, r) => sum + r.weight, 0);
    const frees = device.rows.slice(0, gone).reduce((sum, r) => sum + r.weight, 0);
    check(device.rows.some((r) => r.id === shownSent.reply.id), "the transfer sent inside Home is not among the device's rows");
    await chooseSpace(activity, space);
    check((await settingsShown(activity)).says === "Home asks you first, and shows what would be removed.", "the screen does not say that Home asks first");
    await activity.locator('button:text-is("Save")').click();
    const asked = await keepQuestion();
    if (shots) await page.screenshot({ path: `${shots}/home-asks-what-goes.png` });
    check(asked.changes.length === 1 && asked.changes[0][0] === "space" && asked.changes[0][1].startsWith("Use at most ") && asked.changes[0][1].endsWith("(now: 1 GB)"), `the question says what changes as ${JSON.stringify(asked.changes)}`);
    // WHAT WOULD GO TODAY, in Home's words: that many transactions, kept only as their date, and none in a shorter form.
    check(asked.today.startsWith(`Today ${gone === 1 ? "1 transaction" : `${gone} transactions`} would be kept only as the date `) && !/shorter form/.test(asked.today), `of today the question says "${asked.today}"; this program counts ${gone} to go (${frees} bytes)`);
    const until = await deviceOf(A);
    check(same(until.rows, device.rows) && same(until.keep, { keepDays: 30, quota: GIB }), "something changed before the answer");
    await answerKeep("signed-keep-yes");
    await settled(activity, 30, space);
    const now = await deviceOf(A);
    afterRemoval = now;
    check(same(now.keep, { keepDays: 30, quota: space }), `the device's settings are ${JSON.stringify(now.keep)}`);
    // EXACTLY WHAT HOME SHOWED WENT: the oldest `gone` rows, and no other.
    check(same(now.rows, stay), `the device's rows are ${JSON.stringify(now.rows.map((r) => r.id.slice(0, 8)))}; the ${gone} oldest of ${JSON.stringify(device.rows.map((r) => r.id.slice(0, 8)))} were to go`);
    check(now.counted.bytes === space && now.counted.whole === stay.length && now.counted.remembered === gone, `the running count is ${JSON.stringify(now.counted)}; ${space} bytes in ${stay.length} rows and ${gone} remembered were expected`);
    // (Half of each id and its date stay: no line went with its row.)
    check(same(now.lines, device.lines), `the remembered lines are ${now.lines.length}; there were ${device.lines.length}`);
    // ACTIVITY, after it: the screen's counts, and the list without what went.
    const lines = await activity.evaluate(() => [...(document.querySelector("dl.card")?.querySelectorAll(".kv") ?? [])].map((kv) => [kv.querySelector("dt").textContent, kv.querySelector("dd").textContent]));
    check(same(lines.slice(0, 3), [["Whole", String(stay.length)], ["Pruned", "0"], ["Hash and date only", String(gone)]]), `the screen's lines are ${JSON.stringify(lines)}`);
    if (shots) await page.screenshot({ path: `${shots}/activity-storage-after.png` });
    await activity.locator("a.back").click();
    await activity.locator('p.kept a[href="#/storage"]').waitFor({ state: "visible", timeout: 30000 });
    await activity.waitForFunction((n) => document.querySelectorAll("a.li").length === n, stay.length, { timeout: 30000 });
    const listed = await activity.locator("a.li").evaluateAll((all) => all.map((a) => a.getAttribute("href")));
    check(same([...listed].sort(), stay.map((r) => `#/tx/${r.at}/${r.name}`).sort()), `the list links ${JSON.stringify(listed)}; the rows left are ${JSON.stringify(stay.map((r) => `${r.at}/${r.name}`))}`);
    await activity.locator('p.kept a[href="#/storage"]').click();
    await activity.locator("#use-at-most").waitFor({ state: "visible", timeout: 30000 });
    return `Home: ${asked.changes[0][1]}. ${asked.today} Gone: ${gone} of ${device.rows.length}, the oldest; the device: ${JSON.stringify(now.counted)}; the list has ${listed.length}`;
});

await step("\"Not now\" CHANGES NOTHING, and the same change asked again within the minute is refused at once with nobody asked", async () => {
    const activity = frameAt("activity");
    const space = afterRemoval.keep.quota;
    const asksBefore = await keepQuestions();
    // (One byte: every row left would go.)
    await chooseSpace(activity, 1);
    await activity.locator('button:text-is("Save")').click();
    const asked = await keepQuestion();
    check(asked.changes.length === 1 && asked.changes[0][0] === "space" && asked.changes[0][1].startsWith("Use at most 1 byte "), `the question says what changes as ${JSON.stringify(asked.changes)}`);
    check(asked.today.startsWith(`Today ${afterRemoval.rows.length === 1 ? "1 transaction" : `${afterRemoval.rows.length} transactions`} would be kept only as the date `), `of today the question says "${asked.today}"; ${afterRemoval.rows.length} rows are left`);
    await answerKeep("signed-keep-no");
    await settled(activity, 30, space);
    const said = (await settingsShown(activity)).says;
    check(said !== "" && said !== "Home is asking you." && said !== "Saving…", `after "Not now" the screen says "${said}"`);
    const now = await deviceOf(A);
    check(same(now.keep, afterRemoval.keep) && same(now.rows, afterRemoval.rows) && same(now.lines, afterRemoval.lines), `after "Not now" the device changed: ${JSON.stringify(now.keep)}, ${now.rows.length} rows`);
    // AGAIN, AT ONCE: refused, and Home's question does not come up.
    await chooseSpace(activity, 1);
    await activity.locator('button:text-is("Save")').click();
    await activity.waitForFunction(() => !document.getElementById("keep-for")?.disabled && (document.querySelector('p[role="status"]')?.textContent ?? "") !== "" && document.querySelector('p[role="status"]').textContent !== "Saving…", null, { timeout: 30000 });
    const again = (await settingsShown(activity)).says;
    check((await keepQuestions()) === asksBefore + 1, `Home's question came up ${(await keepQuestions()) - asksBefore} times for the two asks`);
    const then = await deviceOf(A);
    check(same(then.keep, afterRemoval.keep) && same(then.rows, afterRemoval.rows), "the device changed at the second ask");
    return `Home: ${asked.changes[0][1]}. ${asked.today} After "Not now": "${said}"; asked again at once: "${again}", and Home asked nothing; the device: ${JSON.stringify(then.keep)}, ${then.rows.length} rows`;
});

await step("SIGNED OUT, the log is not read, and it is kept: the wallet's page is refused, and the rows are all there for the account", async () => {
    // (Counted where they are counted again after the sign-out, under the wallet's own tab: WebKit keeps the log
    // under that address apart from the log under Home's, see the step of the wallet inside Home.)
    await harness(WALLET);
    const before = await page.evaluate(() => window.live());
    check(before.status === "live" && before.user === A, `before the sign-out the wallet's page is ${JSON.stringify(before)}`);
    const had = (await rowsOf(A)).length;
    await page.goto(`${origin("supervisor")}/sign-in.html?step=manage&app=${WALLET}&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: 30000 });
    await page.click("#btn-forget");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    // (A harness page of an app nobody is signed in to: the node serves the document to anybody.)
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.user !== A, `signed out, the wallet's page is ${JSON.stringify(state)}`);
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === false && said.code !== "no-leave", `signed out, the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const has = (await rowsOf(A)).length;
    check(has === had && has > 0, `${had} rows before the sign-out, ${has} after`);
    return `the page: ${said.code}; ${has} rows kept`;
});

console.log(`\n${passed} passed, 0 failed`);
console.log(`account: ${A}; ${pushes.length} transactions pushed by the browser`);
await browser.close();
