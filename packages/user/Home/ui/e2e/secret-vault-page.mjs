// AN ACCOUNT THAT IS OPENED WITH ITS SECRET KEY, ON THE TWO ROADS WHERE THE VAULT ITSELF ASKS WHAT OPENS IT
// (gofractally/psibase#3314): the vault's own page while the vault is locked, and the page that signs a terminal in.
// End to end against a running node, in Chromium or (WALK_BROWSER=webkit) in Playwright's WebKit, which is not
// Safari. The browser is given NO virtual authenticator and no stand-in for `navigator.credentials`: every passkey
// request any page makes is heard (secret-key-steps.mjs `passkeyEars`), and the walk holds that there was none.
//
// Once at 1280x800 and once at 390x844 (touch), each with a new account and a new key:
//
//   sign up        with the key, as secret-signin.mjs does: in Home as the account
//   the vault      its own page says the vault is unlocked, by "the secret key you sign in with"
//   lock           "Lock the vault": locked, and what the page offers is "Unlock with your secret key"
//   unlock         that button: the vault's page asks for the key AT ONCE, with nothing in the address saying which
//                  (the vault's own record says it). ANOTHER key is typed first: refused in the key's own words,
//                  and typed again. The account's key: unlocked
//   backup         locked again, "Save a backup file…": the key at once, the file's form, and the saved file says
//                  in the clear that the key opened the vault it was saved from
//   a terminal     the REAL listener of the terminal client in its test mode (`clpsi sign-in --test-key`), as
//                  Supervisor's e2e/cli-login.mjs runs it: its link in a tab of its own, the name, and the button
//                  reads "Approve with secret key" by itself; the code, the key typed on that page, and the terminal
//                  says what it unsealed: the account, and the signing key the chain has for it
//   restore        the browser's copy of the vault gone, the saved file and its password: the key at once, by the
//                  file's word alone (there is no record yet), and the vault is back, unlocked
//   passkeys       asked for nowhere, by nobody: 0 requests a person would have been shown; and nothing a person
//                  reads on any of these screens says "passkey" but the one small way round to one
//
//   PSIBASE_HOST=<name> PSIBASE_CA=<the chain's CA directory> CLPSI=<the terminal client> node secret-vault-page.mjs <port>
//
// (With lib.mjs and secret-key-steps.mjs beside it. VIEWS=wide or VIEWS=phone walks one of the two.)
//
// THE TERMINAL NEEDS THE TERMINAL CLIENT. A walk cannot sign a terminal in by itself: the link's one-time key, the
// code the person types and the opening of what the page seals are the terminal's (rust clpsi), and a second
// making of them here would prove this file and not the page. CLPSI names the built client; without it the walk
// ends before its first step and says so. TERMINAL=0 walks everything else and says that the terminal was NOT walked.
//
// THE FAULTS THESE STEPS ARE THERE FOR, each to be planted in the page set a run is made against (the step named is
// the one that is to go red):
//   - the vault's record is never marked (Vault ui store.ts `noteOpenedBy`): the vault "says what opens it", "lock",
//     "unlock" (the page waits for a passkey: its "Other options" is up and no key field)
//   - the vault's passkey page takes no word in the address as "a passkey" (passkey/way-asked.ts): "unlock"
//   - a typed key that opens nothing is taken (passkey/ops.ts): "unlock" (the other key is not refused)
//   - the backup file never says what opened the vault (session.ts `backupFile`): "backup"
//   - the restore does not carry the file's word (store.ts `holdRestore`, `markOf`): "restore"
//   - the terminal page never reads the record (cli-login/ways.ts `offered`, `wayPressed`): "a terminal" (the
//     button reads "Approve with passkey")
//   - the terminal page's words are the passkey's (cli-login/words.ts): "a terminal" (a screen says "passkey")
//   - what is handed over is not made of the key typed (cli-login/handed.ts): "a terminal" (the key that arrived
//     is not the chain's)
import { spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

import { ENGINE, HOME, T, browser, check, dockEars, done, needsNewAccounts, originOf, rand, root, step } from "./lib.mjs";
import { newSecretKey, passkeyEars, signUpWithSecretKey, typeSecretKey } from "./secret-key-steps.mjs";

const VIEWS = { wide: { viewport: { width: 1280, height: 800 } }, phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } };
const views = (process.env.VIEWS ?? "wide,phone").split(",");
for (const view of views) {
    if (!VIEWS[view]) {
        console.error(`VIEWS names ${view}: wide or phone`);
        process.exit(2);
    }
}

const VAULT = originOf("vault");
const PASSWORD = "correct horse battery";

// ------------------------------------------------ the terminal's side

const TERMINAL = process.env.TERMINAL !== "0";
const clpsi = process.env.CLPSI ?? "";
if (TERMINAL && !(clpsi && fs.existsSync(clpsi))) {
    console.log(`THE TERMINAL CLIENT IS NOT HERE (CLPSI is ${clpsi ? `${clpsi}, which is no file` : "not set"}): signing a terminal in is walked against its real listener, and NONE of this walk's steps was run. Set CLPSI to the built clpsi, or TERMINAL=0 to walk the vault's own page without the terminal.`);
    process.exit(2);
}
/** The name the terminals of this walk say their machine has. */
const MACHINE = "walk-terminal";
const children = [];
// (A one-time P-256 key for the terminal's test mode, PKCS #8 PEM, in a folder of this walk's own: the one file and
// then the folder are taken away however the walk ends, and so is every terminal client it started.)
const work = TERMINAL ? fs.mkdtempSync(path.join(os.tmpdir(), "secret-vault-page-")) : "";
const keyFile = TERMINAL ? path.join(work, "onetime.pem") : "";
if (TERMINAL) fs.writeFileSync(keyFile, crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" }).privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600 });
process.on("exit", () => {
    for (const child of children) child.kill();
    if (!TERMINAL) return;
    try {
        fs.unlinkSync(keyFile);
        fs.rmdirSync(work);
    } catch {
        // (Something else is in the folder, or it is gone already: nothing more is removed.)
    }
});
const freePort = () =>
    new Promise((resolve, reject) => {
        const s = net.createServer();
        s.on("error", reject);
        s.listen(0, "127.0.0.1", () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
/**
 * The terminal client's listener, as it runs for a person who told it `account`: its first line is the link and the
 * code (`link`, `code`, `port`), its second (`next()`) what arrived, or why nothing did.
 */
const terminal = async (chain, account) => {
    const p = await freePort();
    const args = ["sign-in", "--test-key", keyFile, "--account", account, "--machine", MACHINE, "--port", String(p), "--chain", chain, "--root", root, "--json"];
    const child = spawn(clpsi, args, { env: { ...process.env, CLPSI_TEST_SIGN_IN: "1", CLPSI_SIGNIN_TIMEOUT_S: "120" }, stdio: ["ignore", "pipe", "pipe"] });
    children.push(child);
    const lines = [];
    const waiting = [];
    let pending = "";
    let errors = "";
    const ended = () => new Error(`the terminal client ended: ${errors.trim().slice(-300) || "(it said nothing)"}`);
    child.stdout.on("data", (d) => {
        pending += d;
        for (let at; (at = pending.indexOf("\n")) >= 0; pending = pending.slice(at + 1)) {
            const line = pending.slice(0, at).trim();
            if (!line) continue;
            const value = JSON.parse(line);
            const w = waiting.shift();
            if (w) w.resolve(value);
            else lines.push(value);
        }
    });
    child.stderr.on("data", (d) => (errors += d));
    child.on("error", (e) => {
        errors += e.message;
        for (const w of waiting.splice(0)) w.reject(ended());
    });
    child.on("exit", () => {
        for (const w of waiting.splice(0)) w.reject(ended());
    });
    const next = () =>
        new Promise((resolve, reject) => {
            if (lines.length) return resolve(lines.shift());
            if (child.exitCode !== null) return reject(ended());
            const late = setTimeout(() => reject(new Error("the terminal client said nothing in 90 s")), 90000);
            waiting.push({ resolve: (v) => (clearTimeout(late), resolve(v)), reject: (e) => (clearTimeout(late), reject(e)) });
        });
    const offer = await next();
    return { ...offer, next, stop: () => child.kill() };
};
/** A public key however it is written (PEM, or the hex of its DER), as its point. */
const pointOf = (key) => {
    const k = key.includes("BEGIN") ? crypto.createPublicKey(key) : crypto.createPublicKey({ key: Buffer.from(key, "hex"), format: "der", type: "spki" });
    const jwk = k.export({ format: "jwk" });
    return `${jwk.crv}:${jwk.x}:${jwk.y}`;
};

await needsNewAccounts("secret-vault-page.mjs");

// ------------------------------------------------------------- the walk

const walk = async (view) => {
    const touch = VIEWS[view].hasTouch === true;
    const context = await browser.newContext(VIEWS[view]);
    await dockEars(context);
    const asked = await passkeyEars(context);
    // (A name the network gives for nothing has a digit in it.)
    const A = `v${rand().slice(0, 5)}7${view === "phone" ? "p" : "w"}`;
    const secret = newSecretKey();
    const p = { context, log: [], page: await context.newPage() };
    const tag = `[${ENGINE} ${view}]`;
    const press = (locator) => (touch ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));
    const says = async (page = p.page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
    const text = async (selector, page = p.page) => ((await page.locator(selector).innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
    const shown = (selector, page = p.page) => page.locator(selector).first().isVisible().catch(() => false);
    const none = (when) => check(asked.prompts().length === 0, `${when}, a passkey was asked for: ${asked.prompts().map((a) => `${a.op} at ${a.at} under ${a.top}`).join("; ")}`);

    /**
     * A press of what a person can see: the control is brought into the window as a person scrolls to it, is drawn
     * whole inside the window, and is pressed there.
     */
    const pressInView = async (locator, what, page = p.page) => {
        await locator.waitFor({ state: "visible", timeout: T });
        await locator.scrollIntoViewIfNeeded({ timeout: T });
        const box = await locator.boundingBox();
        const size = page.viewportSize();
        check(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= size.width + 0.5 && box.y + box.height <= size.height + 0.5, `${what} is not inside the window (${size.width}x${size.height}) after scrolling to it: ${JSON.stringify(box)}`);
        await press(locator);
    };

    /**
     * NOTHING A PERSON CAN READ ON THE PAGE SAYS "PASSKEY", its tab's title with it. `wayRound`: the one control that
     * is the way to a passkey, one press away, which reads exactly `words`: it is there, and its own words are not
     * counted.
     */
    const namesNoPasskey = async (where, wayRound, page = p.page) => {
        let read = `${await page.title()} ${await says(page)}`;
        if (wayRound) {
            const label = await text(wayRound.at, page);
            check(label === wayRound.words, `${where}: the way round reads "${label}", not "${wayRound.words}"`);
            read = read.replace(label, "");
        }
        const at = read.search(/passkey/i);
        check(at < 0, `${where} says "passkey" to an account that has none: "…${read.slice(Math.max(0, at - 70), at + 70)}…"`);
    };
    /**
     * The key's screen on the vault's passkey page, where the key is what is asked for first: its way back is the one
     * way round to a passkey, and neither it nor the screen's title says "instead".
     */
    const KEY_SCREEN = { at: "#sk-back", words: "Use a passkey" };

    /** The vault's own page says its vault is `state` ("none", "locked", "unlocked"). */
    const stateIs = async (state) => {
        const is = await p.page
            .waitForFunction(
                (state) => {
                    const el = document.getElementById("state");
                    return !!el && !el.hidden && el.dataset.state === state;
                },
                state,
                { timeout: T },
            )
            .then(
                () => true,
                () => false,
            );
        check(is, `the vault's page does not say its vault is ${state}: at ${p.page.url().slice(0, 120)} it says "${(await says()).slice(0, 240)}"`);
    };
    /** The vault's own page for the account, loaded anew. */
    const toVaultPage = () => p.page.goto(`${VAULT}/?account=${A}`);
    /**
     * THE VAULT'S PASSKEY PAGE ASKS FOR THE KEY AT ONCE: the tab is there for the vault's own unlock with NO word in
     * the address saying which of the two to ask for, the key's field is up, the link that waits beside a passkey
     * request ("Other options") is not, and nothing a person reads says "passkey" but the way round.
     */
    const keyAskedAtOnce = async (where) => {
        await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/passkey.html", { timeout: T });
        const at = new URL(p.page.url());
        check(at.searchParams.get("do") === "vault" && at.searchParams.get("account") === A, `${where}: the vault's page was asked ${at.search.slice(0, 160)}`);
        check(!at.searchParams.has("other"), `${where}: the address says which to ask for (other=${at.searchParams.get("other")}): the vault's own record was not what decided`);
        const up = await p.page
            .waitForFunction(() => !!document.getElementById("sk-field")?.getClientRects().length || !!document.getElementById("other-way")?.getClientRects().length, null, { timeout: T })
            .then(
                () => true,
                () => false,
            );
        check(up, `${where}: the vault's page shows neither the key's field nor a passkey's wait: "${(await says()).slice(0, 240)}"`);
        check(await shown("#sk-field"), `${where}: the vault's page waits for a passkey ("${await text("#title")}": "${await text("#lede")}"): the key is not asked for at once`);
        check(!(await shown("#other-way")), `${where}: "Other options" is up beside the key's field`);
        await namesNoPasskey(`${where}, the key's screen`, KEY_SCREEN);
        none(where);
    };

    await step(p, `${tag} a new person with no passkey device signs up as ${A} with a secret key, and is in Home as themselves`, async () => {
        await p.page.goto(`${HOME}/`);
        await p.page.waitForSelector('#welcome [data-do="sign-in"]', { timeout: T });
        await press(p.page.locator('#welcome [data-do="sign-in"]:visible').first());
        const came = await signUpWithSecretKey({ page: p.page, context, root, name: A, secret, touch });
        p.page = came.page;
        none("signing up");
        return came.did.join("; ");
    });

    await step(p, `${tag} the vault's own page for ${A} says the vault is unlocked, by the secret key they sign in with, and says "passkey" nowhere`, async () => {
        await toVaultPage();
        await stateIs("unlocked");
        const by = await text("#opened-with");
        check(by === "secret key", `the page says the keys are unlocked by the "${by}" you sign in with`);
        check((await shown("#lock")) && (await shown("#show-backup")), `the page does not offer to lock the vault and to save a backup file: "${(await says()).slice(0, 240)}"`);
        await namesNoPasskey("the vault's own page, unlocked");
        return `"${await text("main ul li >> nth=0")}"`;
    });

    const lock = async () => {
        await toVaultPage();
        await stateIs("unlocked");
        await pressInView(p.page.locator("#lock"), '"Lock the vault"');
        await stateIs("locked");
    };

    await step(p, `${tag} ${A} locks the vault: the page says "Locked" and offers "Unlock with your secret key", and says "passkey" nowhere`, async () => {
        await lock();
        const lede = await text("#lede");
        const act = await text("#act");
        check(lede === "Use your secret key to unlock the vault. Apps you use can then ask it for signatures until it locks again.", `locked, the page says: "${lede}"`);
        check(act === "Unlock with your secret key", `locked, the page's button reads "${act}"`);
        await namesNoPasskey("the vault's own page, locked");
        none("locking the vault");
        return `"${lede}" [${act}]`;
    });

    await step(p, `${tag} "Unlock with your secret key": the vault's page asks for the key at once; another key is refused in the key's own words and typed again; ${A}'s key unlocks the vault`, async () => {
        await pressInView(p.page.locator("#act"), '"Unlock with your secret key"');
        await keyAskedAtOnce("unlocking the vault");
        // ANOTHER KEY: it opens nothing here, the page says so of a secret key, and the key is asked for again.
        const said = await typeSecretKey(p.page, root, A, newSecretKey(), { touch });
        check(said.title === "Use your secret key", `the key's screen is headed "${said.title}"`);
        const refused = await p.page
            .waitForFunction(() => document.getElementById("title")?.textContent === "The vault was not opened" && !!document.getElementById("act")?.getClientRects().length, null, { timeout: T })
            .then(
                () => true,
                () => false,
            );
        check(refused, `another key was not refused: at ${p.page.url().slice(0, 120)} the page says "${(await says()).slice(0, 240)}"`);
        const why = await text("#lede");
        check(why === `That secret key does not open ${A}'s vault in this browser.`, `another key was refused with: "${why}"`);
        check((await text("#act")) === "Use your secret key", `after another key the page's button reads "${await text("#act")}"`);
        await namesNoPasskey("the vault's page, after a key that opens nothing");
        await pressInView(p.page.locator("#act"), '"Use your secret key"');
        await keyAskedAtOnce("unlocking the vault, the second time");
        // THE ACCOUNT'S KEY.
        await typeSecretKey(p.page, root, A, secret, { touch });
        await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/", { timeout: T });
        await stateIs("unlocked");
        check((await text("#opened-with")) === "secret key", `unlocked again, the page says the keys are unlocked by the "${await text("#opened-with")}"`);
        await namesNoPasskey("the vault's own page, unlocked again");
        none("unlocking the vault");
        return `another key: "${why}"; ${A}'s key: unlocked`;
    });

    let backup = "";
    await step(p, `${tag} locked again, "Save a backup file…": the key at once, then the file's form, which says the file opens "without your secret key"; the saved file says in the clear that the key opened this vault`, async () => {
        await lock();
        await pressInView(p.page.locator("#show-backup"), '"Save a backup file…"');
        await keyAskedAtOnce("saving a backup file");
        await typeSecretKey(p.page, root, A, secret, { touch });
        await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/", { timeout: T });
        const form = await p.page.waitForSelector("#backup:not([hidden])", { timeout: T }).then(
            () => true,
            () => false,
        );
        check(form, `back from the key, the file's form is not up: "${(await says()).slice(0, 240)}"`);
        const note = await text("#backup-note");
        check(note === "At least 12 characters. The file opens with this password alone, without your secret key: choose one nobody could guess, and keep the file where others cannot get it.", `the file's form says: "${note}"`);
        await namesNoPasskey("the backup file's form");
        await p.page.fill("#backup-pass", PASSWORD);
        await p.page.fill("#backup-pass2", PASSWORD);
        const [download] = await Promise.all([p.page.waitForEvent("download", { timeout: T }), pressInView(p.page.locator('#backup button[type="submit"]'), '"Save the backup file"')]);
        backup = fs.readFileSync(await download.path(), "utf8");
        const file = JSON.parse(backup);
        check(file.kind === "psibase-vault-backup" && file.account === A, `the file is not ${A}'s vault backup: ${JSON.stringify({ kind: file.kind, account: file.account })}`);
        check(file.byKey === true, `the file does not say that the key opened the vault it was saved from: byKey is ${JSON.stringify(file.byKey)}`);
        await stateIs("unlocked");
        none("saving a backup file");
        return `${download.suggestedFilename()}, ${backup.length} bytes, byKey: true`;
    });

    if (TERMINAL)
        await step(p, `${tag} a terminal asks to act as ${A}: its page's button reads "Approve with secret key" by itself, the key is typed on that page, and the terminal has ${A}'s signing key; nothing says "passkey" but the way round`, async () => {
            // (This network's id, and later the account's record, as the vault's own host gives them to its pages.)
            const chain = (await p.page.evaluate(async () => (await fetch("/common/chainid")).json())).toLowerCase();
            const t = await terminal(chain, A);
            check(typeof t.link === "string" && typeof t.code === "string", `the terminal client's first line is ${JSON.stringify(t).slice(0, 200)}`);
            // THE LINK, IN A TAB OF ITS OWN, as a person opens it from the terminal.
            const home = p.page;
            const page = await context.newPage();
            p.page = page;
            const tabs = [];
            const opened = (tab) => tabs.push(tab);
            context.on("page", opened);
            await page.goto(t.link);
            await page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/cli-login.html", { timeout: T });
            await page.waitForSelector("#view-start:not([hidden])", { timeout: T });
            await page.fill("#cl-name", A);
            // THE BUTTON, BY ITSELF, once the name is typed: what the record of this account's vault says opens it.
            const drawn = await page
                .waitForFunction(() => document.getElementById("cl-approve")?.textContent?.trim() === "Approve with secret key", null, { timeout: T })
                .then(
                    () => true,
                    () => false,
                );
            check(drawn, `with ${A} typed, the page's button reads "${await text("#cl-approve")}"`);
            // (Small text under the one button, as on the sign-in page: no second button.)
            check(await page.locator("#cl-other-way").evaluate((b) => b.classList.contains("link") && !b.classList.contains("primary")), "the way round under the button is drawn as a second button");
            const what = await text("#cl-what");
            check(what.includes(`It is handed ${A}'s vault secret:`), `the page says of what the terminal is handed: "${what}"`);
            const about = await text("#cl-about");
            check(about.startsWith("The account's owner key stays with its secret key."), `the page's list says: "${about}"`);
            const WAY_ROUND = { at: "#cl-other-way", words: "Use a passkey" };
            await namesNoPasskey("the terminal's page, with the name typed", WAY_ROUND);
            await page.fill("#cl-code", t.code);
            await pressInView(page.locator("#cl-approve"), '"Approve with secret key"', page);
            // THE KEY, ON THIS PAGE: the account's name and the key as a username and its password, one button, off
            // with the reason beside it until the key is whole (Vault ui passkey/secret-key.ts `secretKeyForm`).
            await page.waitForSelector("#view-key:not([hidden]) #sk-field", { state: "visible", timeout: T });
            check(new URL(page.url()).host === `vault.${root}` && (await page.evaluate(() => window.top === window)), `the key is asked for at ${page.url().slice(0, 120)}`);
            const title = await text("#key-title");
            const detail = await text("#key-detail");
            check(title === "Confirm with your secret key", `the key's screen is headed "${title}"`);
            check(detail.includes(`Handing the signing key of ${A}, and ${A}'s vault secret `), `the key's screen says: "${detail}"`);
            check((await text("#sk-back")) === "Back", `the key's screen's way back reads "${await text("#sk-back")}"`);
            await namesNoPasskey("the terminal's page, the key's screen", undefined, page);
            const drawnKey = () =>
                page.evaluate(() => {
                    const up = (el) => el.getClientRects().length > 0;
                    const why = document.getElementById("sk-why");
                    return {
                        fields: [...document.querySelectorAll("input")].filter(up).map((el) => el.id),
                        primary: [...document.querySelectorAll("button.primary")].filter(up).map((b) => b.textContent.trim()),
                        off: document.getElementById("sk-go").getAttribute("aria-disabled") === "true",
                        why: up(why) ? why.textContent.trim() : "",
                        account: document.getElementById("sk-name").value,
                        hidden: document.getElementById("sk-field").type === "password",
                    };
                });
            const form = await drawnKey();
            check(form.fields.join() === "sk-name,sk-field" && form.primary.length === 1, `the key's screen shows the fields ${JSON.stringify(form.fields)} and the primary buttons ${JSON.stringify(form.primary)}: the account's name, the key, and one button`);
            check(form.account === A, `the key's screen names "${form.account}" as the account: ${A}`);
            check(form.off && !form.why && form.hidden, `before a key is typed, the key's button is ${form.off ? "off" : "on"}, beside it: "${form.why}", and the key's field ${form.hidden ? "hides" : "shows"} what is typed`);
            // (Part of the key, as it stands while a person types: the button stays off, and the count is beside it.)
            await page.locator("#sk-field").fill(secret.slice(0, 20));
            const part = await drawnKey();
            check(part.off && part.why === `Too short: 20 of ${secret.length} characters.`, `with 20 characters typed, the key's button is ${part.off ? "off" : "on"} and beside it: "${part.why}"`);
            await page.locator("#sk-field").fill(secret);
            await page.waitForSelector('#sk-go[aria-disabled="false"]', { timeout: T });
            const whole = await drawnKey();
            check(!whole.off && !whole.why, `with the whole key in the field, the key's button is ${whole.off ? "off" : "on"} and beside it: "${whole.why}"`);
            await pressInView(page.locator("#sk-go"), `the key's "${form.primary[0]}"`, page);
            // WHAT ARRIVED AT THE TERMINAL. (A browser opens the terminal's tab only for a press it still counts:
            // where it does not, the page asks for one more, and it is given.)
            let arrived;
            void t.next().then(
                (v) => (arrived = v),
                (e) => (arrived = { ok: false, error: e.message }),
            );
            for (const end = Date.now() + 2 * T; !arrived; ) {
                check(Date.now() < end, `nothing arrived at the terminal: the page says "${(await says(page)).slice(0, 240)}"`);
                check(!(await shown("#view-start:not([hidden]) #notice:not([hidden])", page)), `nothing was handed over: "${await text("#notice", page)}"`);
                if (await shown("#view-send:not([hidden]) #cl-send", page)) await pressInView(page.locator("#cl-send"), '"Sign the terminal in"', page).catch(() => {});
                await page.waitForTimeout(250);
            }
            context.off("page", opened);
            check(arrived.ok, `the terminal refused what arrived: ${arrived.error}`);
            await page.waitForSelector("#view-send:not([hidden])", { timeout: T });
            await namesNoPasskey("the terminal's page, after the approval", undefined, page);
            // (The one place the page sends anything: the terminal's own port on this computer, in a tab of its own.)
            for (const tab of tabs) await tab.waitForLoadState("domcontentloaded").catch(() => {});
            check(tabs.length === 1 && tabs[0].url().startsWith(`http://127.0.0.1:${t.port}/`), `the tabs that opened are at ${JSON.stringify(tabs.map((tab) => tab.url().slice(0, 80)))}`);
            for (const tab of tabs) await tab.close().catch(() => {});
            const record = await page.evaluate(async (name) => {
                const reply = await fetch("/proxy/auth-sig/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ account(name: ${JSON.stringify(name)}) { state owner { key seq } active { key seq } } }`, cache: "no-store" });
                return { status: reply.status, account: reply.ok ? (await reply.json()).data?.account : undefined };
            }, A);
            check(record.account, `${A}'s record could not be read through the vault's host: ${record.status}`);
            check(arrived.account === A && String(arrived.chain).toLowerCase() === chain, `what arrived is for ${arrived.account} on ${String(arrived.chain).slice(0, 16)}…`);
            check(pointOf(arrived.publicKey) === pointOf(record.account.active.key), "the key that arrived at the terminal is not the account's signing key on the chain");
            none("signing a terminal in");
            const sent = await text("#send-title", page);
            await page.close();
            p.page = home;
            return `code ${t.code}; the terminal has ${arrived.account}'s signing key (number ${record.account.active.seq}); the page: "${sent}"`;
        });
    else console.log(`NOT WALKED ${tag} signing a terminal in as ${A} (TERMINAL=0): it needs the terminal client, CLPSI=<the built clpsi>`);

    await step(p, `${tag} with the browser's copy of the vault gone, the saved file and its password bring it back: the key is asked for at once, by the file's word, and the vault is unlocked by the secret key`, async () => {
        await toVaultPage();
        await p.page.evaluate(
            () =>
                new Promise((resolve, reject) => {
                    const req = indexedDB.deleteDatabase("psibase-vault");
                    req.onsuccess = resolve;
                    req.onerror = reject;
                }),
        );
        await p.page.reload();
        await stateIs("none");
        // (No record is here to say what opens this account: until the file is read the page speaks as it does to
        // anybody. Its words on this screen are not held here.)
        await pressInView(p.page.locator("#show-restore"), '"Restore from a backup file…"');
        await p.page.waitForSelector("#restore:not([hidden])", { timeout: T });
        await p.page.setInputFiles("#restore-file", { name: `${A}-vault-backup.json`, mimeType: "application/json", buffer: Buffer.from(backup, "utf8") });
        await p.page.fill("#restore-pass", PASSWORD);
        await pressInView(p.page.locator('#restore button[type="submit"]'), '"Restore the vault"');
        await keyAskedAtOnce("after the restore");
        await typeSecretKey(p.page, root, A, secret, { touch });
        const back = await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/", { timeout: T }).then(
            () => true,
            () => false,
        );
        check(back, `the key did not bring the vault back: at ${p.page.url().slice(0, 120)} the page says "${(await says()).slice(0, 240)}"`);
        await stateIs("unlocked");
        check((await text("#opened-with")) === "secret key", `restored, the page says the keys are unlocked by the "${await text("#opened-with")}"`);
        await namesNoPasskey("the vault's own page, restored");
        none("restoring the vault");
        return "restored and unlocked";
    });

    await step(p, `${tag} in the whole walk a passkey was asked for nowhere, by nobody`, async () => {
        none("in the whole walk");
        const silent = asked.all.filter((a) => a.silent);
        return `0 requests a person would be shown${silent.length ? `; ${silent.length} silent look(s) that show nothing: ${[...new Set(silent.map((a) => `${a.op} at ${a.at}`))].join(", ")}` : ", and no silent look either"}`;
    });

    await context.close();
};

for (const view of views) await walk(view);
await done();
