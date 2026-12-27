// An account's keys after sign-in, end to end in a browser (gofractally/
// psibase#2334): the owner actions of the manage step, which ask for the
// passkey on the vault's page and are carried on when the visitor is back;
// the signing key shown on the vault's page and used by the command-line
// client; what a sign-out leaves in the vault's key store; and a signature
// with a key the caller passes.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node manage-keys.mjs <port>
//
// (with signin-lib.mjs beside it). Without CHAIN_DIR and PSIBASE the
// command-line check is skipped, and the run says so. (Supervisor ui e2e
// production-signed-log.mjs hands both to the walk it starts. The client
// first signs in as the account with the exported key file, `psibase
// login`: a node that asks its visitors to sign in answers the client's own
// questions to nobody else. It reaches the node through its socket, never
// by plain http on a port.)
// The Tokens suite's welcome.mjs and groups.mjs are beside it too, or their
// directory is named with TOKENS_E2E: the account that sends a transfer is
// first seen to have the sign-up's gift as its own, in the wallet.
//
// IN HOME (gofractally/psibase#2905): a transfer pressed in the wallet, in
// Home, in a browser whose vault keeps a key that was replaced elsewhere, is
// not sent, and the dock leads the person: the tab goes BY ITSELF, once for
// the account, to the network's sign-in page and the account's passkey, and
// comes back to Home's own address of the same place; done again, the
// transfer is sent. A round that was left at the passkey takes nobody a
// second time: Home's note is over the wallet, with the reason and ONE
// press, and that press makes the round. The Home suite's in-home.mjs is
// taken from Home ui e2e, or from the directory HOME_E2E names.
// THE DOCK'S ROUND AND THE PAGE'S OWN ASKING (gofractally/psibase#3359), in
// this browser, which shares its storage: the transfer that takes the tab
// by itself does so again IN THE SAME TAB for the next key lost, after a
// round that went well; the note's press ends at the passkey whenever it is
// made (at once; more than a minute after the transfer was refused; with
// the supervisor frame's note of it gone; with that note naming another
// account), always for the account the dock is entered as. No minute is
// waited: the walk makes the frame's note what a person's hour away would
// have made it, and each step says what it wrote. WITH THE VAULT LOCKED by
// its holder the first transfer takes the tab by itself to the vault's own
// page, which unlocks it. After a round that was LEFT there the vault keeps
// no key (its page forgot, as it started, the one kept before the lock), so
// the second ask speaks of a key that is not there, where a person who
// locked the vault would expect "locked": a matter of wording. The steps
// HOLD what is right either way (nobody is taken a second time; one note
// with one press; the press ends at a passkey page for the account and
// nowhere else; after the passkey the transfer is sent), and TELL the words
// as found, each line marked TOLD (the note's sentence, the road its press
// takes, the end screen's sentence).
// A `relogin=<name>` address typed by hand asks for nothing, even straight
// after the page's own. Never, in this browser, the sentence about a
// browser that keeps apps from seeing the sign-in.
// AT THE WALLET'S OWN ADDRESS, outside Home, no dock leads: a transfer
// pressed there with a replaced key is not sent, the passkey is not asked
// for, and the vault keeps the old key; that the press leads the person on
// to their passkey and back is the walk's one OPEN check (open-lines.mjs,
// issue 2905), and what the wallet's page says is told as found. The
// sign-in page's own asking for an app at its own address is NOT
// REACHED by this walk: its end says so in three lines, each with the unit
// test that holds it.
// "REMOVE FROM THIS BROWSER", on the accounts screen, with two accounts in
// the browser: the one it is pressed for leaves the list, the page says so
// and what brings it back, the vault keeps no key of that account's, and
// keeps the other account's. Walked for an account whose key in the vault
// is the chain's present one; what is not walked is said at the step.
// THE ACCOUNT THAT WAS REMOVED IS THEN SIGNED IN AGAIN, which is what the
// page said brings it back, by the accounts screen's own road ("Choose an
// account", "Log in to another account", its name, "Log in") and its
// passkey: the app is entered as it, the accounts screen lists both accounts
// again, and the vault keeps its present key again beside the other
// account's. The walk's last step signs the browser out from there.
// AN APP NAME THAT BEGINS `x-` (gofractally/psibase#3386) is one of the
// node's own services and no app. The sign-in page's address with
// `app=x-events`, typed by hand where an account is signed in, ends on a
// page that says so, with one press, to the accounts: no account is offered
// to press, no passkey is asked for, and that host is asked nothing and has
// no session. Walked for the name the address gives; the two other roads to
// such a name are named at the step, with the unit tests that hold them.
//
// LAST_STEP=<n>: the walk ends after its step n has passed (its steps are
// counted from 1 in the order they are run; a step that is not run is not
// counted), as it ends after its last, and says in a line that it was
// stopped there: no step after it is run, and none of them is counted as
// passed.
// TERMINAL=0: the two steps that hand a key to a terminal are NOT WALKED, and
// each says so in a line. They are walked against the terminal client's own
// listener (CLPSI: the built clpsi), which not every run has. Every other
// step is walked as it is: a line that says which of an account's keys a
// vault keeps says the number the chain had for that key, read by the walk,
// with those two steps and without them.
// PLANTS=1: THE WRONG-EXPECTATION LINES. The holds of the steps in Home, at
// the wallet's own address, of "Remove from this browser", of the sign-in
// after it and of the refused `x-` name are each made
// with a wrong expectation, which is then compared at the same line and must
// turn it red; the walk says so
// of each, with what was read there, and goes on, and ends well only if
// every one of them was red. What is right is held first at every line, so
// such a run is the walk as well. It shows which hold lines a run reached
// and what was read at each; it does NOT show that a fault of the pages
// would be seen (that is with the pages' own unit tests): see `hold`.
// PLAYWRIGHT_CORE and PSIBASE_CA: as signin-lib.mjs takes them.
import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

import {
    S,
    SIGN_IN,
    T,
    accounts,
    app,
    browser,
    buttonSays,
    carryOn,
    chainId,
    check,
    done,
    equip,
    goesOnIn,
    held,
    newAccount,
    openOn,
    passkeys,
    person,
    prompts,
    readableName,
    record,
    root,
    sessionSub,
    signOutEverywhere,
    signUp,
    snap,
    spelled,
    step as oneStep,
    vaultKeys,
    visible,
    wallet,
    welcome,
} from "./signin-lib.mjs";
import { giftInList, refusedForSignature } from "./manage-keys-decide.mjs";
import { openLines } from "./open-lines.mjs";

/** The step the walk ends after (LAST_STEP); undefined: its last. */
const lastStep = process.env.LAST_STEP === undefined ? undefined : Number(process.env.LAST_STEP);
if (lastStep !== undefined && !(Number.isInteger(lastStep) && lastStep >= 1)) {
    console.error(`manage-keys.mjs: LAST_STEP is ${JSON.stringify(process.env.LAST_STEP)}: it is the number of the step the walk ends after, 1 or more. No step was run.`);
    await browser.close();
    process.exit(2);
}
/** How many of the walk's steps have passed. */
let passed = 0;
// THE WALK'S ONE OPEN CHECK (open-lines.mjs; gofractally/psibase#2905, which decides who leads a page at its own
// address): a transfer pressed in the wallet at its own address, with a replaced key in the vault, leads nowhere; the
// person is told and left on the page. It is held where that press is made (the step "AT THE WALLET'S OWN ADDRESS",
// below), and is red the day the press leads on.
const LED_AT_OWN_ADDRESS = "replaced-key-at-own-address-led-to-the-passkey-and-back";
const OPEN_CHECKS = { [LED_AT_OWN_ADDRESS]: { issue: "2905", says: [/^pressed "Send" in the wallet at its own address with a replaced key of \S+ in the vault: led nowhere, the page is still \/send$/] } };
openOn(OPEN_CHECKS);
/** Whether the open check's press was made in this run. */
let pressedAtOwnAddress = false;

// THE WRONG-EXPECTATION LINES. The holds of the steps in Home and at the wallet's own address that a fault of the
// pages would turn on (whose passkey a round asks for, what a round's address asks, what the vault keeps after a
// round that was left, where the tab is taken, how often the passkey is asked for), the four of the step
// "Remove from this browser", the five of the step that signs that account in again and the five of the step of
// the refused `x-` name, are made by `hold`, each
// with what was READ, what is held, and a wrong expectation. PLANTS=1 holds that too, in the same comparison at the same
// line, which must then turn red; the walk says so of each and goes on. Such a walk ends well only if every wrong
// expectation turned its line red (`wrongEnd`). It is the walk as it is otherwise: what is right is held first at
// every line. (The form of the terminal's walk: rust/clpsi tests/new_form_walk.py `hold`.)
// WHAT THAT SHOWS, AND WHAT NOT. With the comparison `same`, a line that held what is right is red for every other
// expectation BY CONSTRUCTION: it can never come out NOT RED. So such a run shows which hold lines the run REACHED and
// what was read at each; of a comparison of its own (`holds`) that it tells the two answers apart; and the open
// check's two judgements, which are real. It does NOT show that a fault of the pages would be seen at these lines:
// that is with the pages' own unit tests. A failing line says what was read and what is held, with PLANTS or without.
const PLANTS = process.env.PLANTS === "1";
/** Each wrong expectation that was held: its line, in words, and whether it turned red. */
const wrong = [];
/**
 * THE HOLD LINES A WHOLE WALK MAKES: each line of `hold` and each of `heldOpen` that held counts one, with PLANTS and
 * without, and a walk that came to its last step with TERMINAL=0 and the open check's press made has made
 * HOLDS_WHOLE of them. Another number at the walk's end is a line that holds something and was NOT REACHED, or one
 * made twice: the walk fails there, saying both numbers (`holdsEnd`). `offRoad`: lines this run's road did not pass
 * where the road itself is told and not held; they are said and count as passed.
 * THE NUMBER: 72 is what the first whole run with PLANTS=1 printed line by line. The 4 more are the lines of the step
 * "Remove from this browser", and the 5 after them the lines of the step that signs that account in again: set by
 * counting, and then printed line by line, the 81, by a whole run with PLANTS=1 on the pages that have that press.
 * The last 5 are the lines of the step of the refused `x-` name, by counting them.
 */
const HOLDS_WHOLE = 72 + 4 + 5 + 5;
let holdsMade = 0;
let offRoad = 0;
/** What was read is what is expected: the same when written out (a list in its order, a record in the order of its names). */
const same = (found, expected) => JSON.stringify(found) === JSON.stringify(expected);
/**
 * HELD: `found`, what was read, is what is `wanted`, or the step fails here, saying both (`what`: of what, in words,
 * with whatever tells a reader where the tab was). `fault` is the wrong expectation of this line (above). `holds`:
 * the comparison, where it is not `same`.
 */
const hold = (what, found, wanted, fault, holds = same) => {
    if (!holds(found, wanted)) throw new Error(`${what}: found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
    holdsMade += 1;
    if (!PLANTS) return;
    const red = !holds(found, fault);
    wrong.push({ what, red });
    console.log(`     WRONG EXPECTATION, ${what}: ${JSON.stringify(fault)} held in place of ${JSON.stringify(wanted)}: ${red ? "RED at this line, as it must be" : "NOT RED: THIS LINE HOLDS NOTHING"}`);
};
/**
 * `held` (signin-lib.mjs), for a check on the walk's list of open ones, WITH ITS TWO WRONG LISTS, each judged by a
 * list of its own (open-lines.mjs `openLines`), which leaves the run's list as it is: the same failure against a
 * list that names other words (`otherWords`), which must not come back open ("NOT AS LISTED"); and the check as if
 * it held, against the walk's own list, which must not come back open either ("NO LONGER OPEN").
 */
const heldOpen = (id, ok, what, otherWords) => {
    held(id, ok, what);
    holdsMade += 1;
    if (!PLANTS) return;
    const tried = [
        [`the open check ${id}, failing as it does, against a list that says ${otherWords.map(String).join(", ")}`, openLines({ [id]: { ...OPEN_CHECKS[id], says: otherWords } }).judge(id, ok ? [] : [what])],
        [`the open check ${id}, were it to hold, against the walk's own list`, openLines(OPEN_CHECKS).judge(id, [])],
    ];
    for (const [plant, judged] of tried) {
        const red = !judged.open;
        wrong.push({ what: plant, red });
        console.log(`     WRONG EXPECTATION, ${plant}: ${red ? `RED at this line, as it must be ("${(judged.fails[0] ?? "").slice(0, 40)}...")` : "NOT RED: THIS LINE HOLDS NOTHING"}`);
    }
};
/**
 * For the walk's end with PLANTS=1: every wrong expectation that was held, RED or NOT RED, and whether the run ends
 * well for them (at least one was held, and each turned its line red). Gives the lines, and whether it does.
 */
const wrongEnd = () => {
    if (!PLANTS) return { lines: "", well: true };
    const well = wrong.length > 0 && wrong.every((p) => p.red);
    return {
        lines: `\nTHE WRONG-EXPECTATION LINES (PLANTS=1): ${wrong.length} were held, each in place of what is right, at its own line:${wrong.map((p) => `\n   ${p.red ? "RED    " : "NOT RED"} ${p.what}`).join("")}\n${well ? "EVERY WRONG EXPECTATION TURNED ITS LINE RED." : "NOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above."}`,
        well,
    };
};
/**
 * For the end of a WHOLE walk: how many hold lines it made, held against HOLDS_WHOLE where the road is the one that
 * number was read on (TERMINAL=0, the open check's press made). On another road the number is said and not held.
 * Gives the line, and whether the run ends well for it.
 */
const holdsEnd = () => {
    const made = `\nTHE HOLD LINES: ${holdsMade} were made${offRoad ? `, and ${offRoad} more were not on this run's road, which is told and not held` : ""}`;
    if (TERMINAL || !pressedAtOwnAddress) return { line: `${made}. The count is not held in this run (${TERMINAL ? "the terminal's steps were walked: no run has read the number on that road" : "the open check's press was not made"}).`, well: true };
    const well = holdsMade + offRoad === HOLDS_WHOLE;
    return { line: `${made}: ${well ? "as many as a whole walk makes." : `A WHOLE WALK MAKES ${HOLDS_WHOLE}. A LINE THAT HOLDS SOMETHING WAS NOT REACHED, OR ONE WAS MADE TWICE.`}`, well };
};
/**
 * THE OPEN CHECK'S PRESS WAS NOT MADE IN THIS RUN: the run was stopped before that step (LAST_STEP), or the wallet's
 * Send form did not come up at the wallet's own address. A listed check the walk did not reach is a failure of the
 * walk's end (signin-lib.mjs `openEnd`), which is right for a check that was passed by, and not for a press that was
 * never made: the check is taken off this run's list, and the line that tells of it says so. Gives those words.
 */
const openNotReached = () => {
    openOn({});
    return `THE OPEN CHECK ${LED_AT_OWN_ADDRESS} (issue 2905) WAS NOT REACHED: its press was not made in this run, and it is off this run's list`;
};
/**
 * One step of the walk (signin-lib.mjs's `step`: a step that fails ends the run there). After the step LAST_STEP
 * names the walk ends as it does after its last, and says that it was stopped: what comes after is not run.
 */
const step = async (p, label, fn) => {
    await oneStep(p, label, fn);
    passed += 1;
    if (passed !== lastStep) return;
    await finish(`stopped after step ${lastStep} by LAST_STEP: EVERY STEP AFTER IT WAS NOT RUN.${pressedAtOwnAddress ? "" : `\n${openNotReached()}.`}`);
    process.exit(0);
};
/**
 * The walk's end (signin-lib.mjs `done`: the count, the note, the browser closed), with the wrong-expectation lines
 * where PLANTS=1; such a run fails where one of them was not red, or none was held. `whole`: the walk came to its
 * last step, and the number of hold lines it made is said and held too (`holdsEnd`).
 */
const finish = async (note, whole = false) => {
    const end = wrongEnd();
    const count = whole ? holdsEnd() : { line: "", well: true };
    await done(`${note}${count.line}${end.lines}`);
    if (!end.well || !count.well) process.exit(1);
};

const tokensE2e = process.env.TOKENS_E2E ?? new URL("./", import.meta.url).href;
const { NETWORK_TOKEN, WELCOME, giftIsOwn } = await import(new URL("welcome.mjs", tokensE2e).href);

const A = readableName("ma1");
const B = readableName("mb1");
accounts({ A, B });
const a = await newAccount("A", A);
// THE WALK'S DEVICE IS NOT A PERSON'S IN ONE THING: a passkey of Chromium's virtual device is one window's, and a
// passkey copied to another window no longer gives its secret (signup-steps.mjs `openVault`; sign-out-kept-apart.mjs
// keeps two windows for the same reason). The vault's page then asks for "your passkey's password", which this
// passkey never had. ${A}'s passkey was made in the window its sign-up ended in: THAT WINDOW IS KEPT. The second
// account's sign-up is started in a tab of its own, and what ${A} does with its passkey once ${B} is made is done in
// ${A}'s window again. The browser is one all along, and so is what it keeps (the list of accounts, the vault). A
// person's device has no such limit.
const windowOfA = { page: a.page, cdp: a.cdp, authenticatorId: a.authenticatorId };

const manage = async (page, name) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
};
const mgNotice = async (page, includes) => {
    await page.waitForFunction(
        (want) => (document.getElementById("mg-notice")?.textContent ?? "").includes(want) && !document.getElementById("view-manage").hidden,
        includes,
        { timeout: 60000 },
    );
    return (await page.locator("#mg-notice").innerText()).trim();
};
/**
 * The accounts the accounts screen lists: the names of its rows as a person reads them, SORTED (the order of the rows
 * is the browser's own record's, and no step holds it).
 */
const listedAccounts = async (page) => (await page.locator("#view-manage button.si-acct .si-dest-host").allInnerTexts()).map((name) => name.trim()).sort();
/** Clicks one of the manage step's actions; the ones that can do harm take a second click. */
const act = async (page, label, twice = false) => {
    const button = page.locator(`#view-manage button:has-text("${label}")`).first();
    await button.click({ timeout: T });
    if (twice) await page.locator('#view-manage button:has-text("click again to confirm")').first().click({ timeout: T });
};
const security = (page) => page.click('#view-manage .si-tab:has-text("Security")');
/** How often the visitor was on the vault's passkey page in this step, and the one prompt made there. */
const hopped = (p) => ({
    hops: p.visited.filter((u) => u.includes("/passkey.html")).length,
    ...prompts(p),
});
/**
 * A LOOK, NOT A CHECK: the passkey the vault's page was opened for in this step (the first 8 characters of its id,
 * from that page's address), and whose passkey the device of the window at hand says that is. A passkey says whose
 * it is as `<account>@<the chain>`.
 */
const passkeyAsked = async (p) => {
    const hop = p.visited.find((u) => u.includes("/passkey.html"));
    const asked = hop ? new URL(hop).searchParams.get("credential") : null;
    if (!asked) return "the vault's page was not opened for a passkey named by its id";
    const held = (await passkeys(p)).map((c) => ({ id: Buffer.from(c.credentialId, "base64").toString("base64url"), whose: c.says.split("@")[0] }));
    const one = held.find((c) => c.id === asked);
    return `the passkey asked for is ${asked.slice(0, 8)}…, ${one ? `${one.whose}'s on this window's device` : "which this window's device does NOT hold"} (it holds: ${held.map((c) => `${c.id.slice(0, 8)}… of ${c.whose}`).join(", ") || "none"})`;
};
/**
 * A LOOK, NOT A CHECK: what the chain's own record says of `name` now (auth-sig, asked as `record` asks it): its
 * state, its recovery partner, and the change that waits with it, if one does.
 */
const chainSays = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner pending { kind partner } } }`,
    });
    if (!r.ok()) return `its record could not be read (${r.status()})`;
    const { data, errors } = await r.json();
    const got = data?.account;
    if (!got) return errors ? `its record could not be read (${JSON.stringify(errors).slice(0, 140)})` : "it has no record";
    const waits = got.pending ? `a change waits (${String(got.pending.kind).toLowerCase()}) that names ${got.pending.partner ?? "NO partner"}` : "no change waits";
    return `${String(got.state).toLowerCase()}, partner ${got.partner ?? "nobody"}, ${waits}`;
};
/** A LOOK, NOT A CHECK: what the page at hand says to the person: where it is, the headings it shows and its notices. */
const pageSays = (page) =>
    page
        .evaluate(() => {
            const shown = (el) => !el.hidden && el.getClientRects().length > 0 && (el.textContent ?? "").trim() !== "";
            const words = (selector) => [...document.querySelectorAll(selector)].filter(shown).map((el) => `"${el.textContent.replace(/\s+/g, " ").trim().slice(0, 140)}"`);
            return `${location.host.split(".")[0]}${location.pathname}: ${[...words("h1, h2"), ...words(".si-notice, #notice")].join(" | ") || "no heading and no notice"}`;
        })
        .catch(() => "a page on its way");
const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();
/**
 * The sign-up service, as an account's recovery partner, is asked for
 * something: the visitor signs in with the provider as they did when they
 * made the account, and `settled` says when the chain shows the result.
 * `pressed`: told what was pressed here, right after each press.
 */
const throughProvider = async (p, name, settled, pressed = async () => {}) => {
    const { page } = p;
    const did = new Set();
    for (const end = Date.now() + 120000; ; ) {
        if (Date.now() > end) throw new Error(`the sign-up service did not act; did: ${[...did].join(", ")}; the page says: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        if (await settled()) return [...did];
        if (!did.has("provider") && (await visible(page, "#acct-providers button"))) {
            did.add("provider");
            await page.click("#acct-providers button >> nth=0");
            await pressed("the provider's button");
        } else if (!did.has("provider-page") && (await visible(page, "#login"))) {
            did.add("provider-page");
            await page.fill("#login", name);
            await page.click("#approve");
            await pressed("the provider's own page");
        }
        await page.waitForTimeout(400);
    }
};

await step(a, `sign out other devices: ${A}'s signing key is replaced after one use of the passkey on the vault's page, with nothing chosen twice; the vault keeps the new key and no other, and it signs`, async (page) => {
    const before = await vaultKeys(a);
    check(before.length === 1 && before[0].account === A, `before: the vault keeps ${JSON.stringify(before)}`);
    await manage(page, A);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Sign out other devices");
    const said = await mgNotice(page, "Other devices can no longer sign");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1 && did.create === 0, `the passkey: ${JSON.stringify(did)}`);
    const r = await record(a, A);
    check(String(r.active.seq) === "1" && String(r.owner.seq) === "0", `the keys are now ${JSON.stringify(r)}`);
    const after = await vaultKeys(a);
    check(after.length === 1 && after[0].account === A && after[0].id !== before[0].id, `after: the vault keeps ${JSON.stringify(after)}`);
    // The new key signs: entering another app is a login it signs.
    await page.goto(`${SIGN_IN}?step=account&app=ipfs&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await carryOn(a, A, { host: `ipfs.${root}` });
    check((await sessionSub(a, "ipfs")) === A, `ipfs's session is ${await sessionSub(a, "ipfs")}`);
    return `"${said}"; signing key #${r.active.seq}`;
});

await step(a, `the keys of ${A} are rows of the panel under "Key name" and "Key ID": each key by what it does and its number as #N, and its id pressed shows the account's own public key under its row`, async (page) => {
    await manage(page, A);
    const table = page.locator('[data-testid="keys"]');
    await table.waitFor({ timeout: T });
    // (The fault: the table put in one of the two columns the account's facts are laid in, half the panel wide,
    // so that a key shown in full breaks in the middle of its first line.)
    const [wide, within] = [await table.boundingBox(), await table.locator("xpath=..").boundingBox()];
    check(wide.width >= within.width * 0.9, `the table is ${Math.round(wide.width)} px wide in a panel of ${Math.round(within.width)} px`);
    // (As written, not as drawn: the caption is shown in capitals.)
    const headings = (await table.locator(".si-mkeys-head span").allTextContents()).map((t) => t.trim());
    check(JSON.stringify(headings) === JSON.stringify(["Key name", "Key ID"]), `the caption says ${JSON.stringify(headings)}`);
    // (The fault: a table again.)
    check((await table.locator("table, th, td").count()) === 0, "the keys are a table");
    // (The chain's own record of the two keys, asked of the chain and not of the page.)
    const asked = await a.context.request.post(`${S}://auth-sig.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: `{ account(name: "${A}") { owner { key seq } active { key seq } } }` });
    const r = (await asked.json()).data.account;
    // What a key's text is, as bytes: the chain gives it as PEM or as hex of the same bytes
    const bytes = (key) => (key.includes("BEGIN") ? Buffer.from(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, ""), "base64") : Buffer.from(key.trim(), "hex")).toString("hex");
    const shown = [];
    const ids = [];
    for (const [use, key, name] of [["signing", r.active, `Signing key #${r.active.seq}`], ["owner", r.owner, `Owner key #${r.owner.seq}`]]) {
        const row = table.locator(`[data-key="${use}"]`);
        const said = (await row.locator(".si-mkey-name").evaluate((span) => span.firstChild.textContent)).trim();
        // (The fault: "number 0", which reads as "no key".)
        check(said === name, `the ${use} key is named "${said}", not "${name}"`);
        const id = row.locator(`[data-testid="key-id-${use}"]`);
        const short = (await id.innerText()).trim();
        // THE ID IS THE ONE EVERY SCREEN SHOWS FOR THE KEY: the first 8 hex characters of SHA-256 over the key's DER
        // bytes as the chain holds them, in two groups of four. Worked out here from the chain's own answer.
        // (The fault: an id by another rule than the hand-over pages', so that one key has two ids.)
        const digest = crypto.createHash("sha256").update(Buffer.from(bytes(key.key), "hex")).digest("hex");
        check(short === `${digest.slice(0, 4)} ${digest.slice(4, 8)}`, `the ${use} key's id is shown as "${short}", not "${digest.slice(0, 4)} ${digest.slice(4, 8)}"`);
        // (The id at the panel's right edge, the name at its left.)
        const [rowBox, idBox, nameBox] = [await row.boundingBox(), await id.boundingBox(), await row.locator(".si-mkey-name").boundingBox()];
        check(Math.abs(rowBox.x + rowBox.width - (idBox.x + idBox.width)) <= 1 && Math.abs(nameBox.x - rowBox.x) <= 1, `the ${use} key's name is at ${Math.round(nameBox.x - rowBox.x)} px from the left and its id ends ${Math.round(rowBox.x + rowBox.width - idBox.x - idBox.width)} px from the right`);
        check((await id.getAttribute("aria-label")) === `Show the full key for ${name}`, `the id's label is "${await id.getAttribute("aria-label")}"`);
        check(!(await row.locator(`[data-testid="key-full-${use}"]`).isVisible()), `the ${use} key is shown in full before it is asked for`);
        await id.click();
        const full = (await row.locator(`[data-testid="key-full-${use}"]`).innerText()).trim();
        // (The fault: the page showing a key other than the account's.)
        check(bytes(full) === bytes(key.key), `the ${use} key shown in full is not the chain's key for ${A}`);
        // (The fault: a key whose lines break where the panel ends and not where the key's text does.)
        const [high, unbroken] = await row.locator(`[data-testid="key-full-${use}"]`).evaluate((pre) => {
            const high = pre.offsetHeight;
            const was = pre.style.whiteSpace;
            pre.style.whiteSpace = "pre";
            const unbroken = pre.offsetHeight;
            pre.style.whiteSpace = was;
            return [high, unbroken];
        });
        check(high === unbroken, `the ${use} key shown in full is ${high} px high; with no line of it broken it is ${unbroken} px`);
        check(await row.locator(`[data-testid="key-copy-${use}"]`).isVisible(), "no Copy beside the key");
        // (For a person to look at once: the table with one key shown in full.)
        if (use === "signing") await snap(a, "keys-table-revealed");
        await id.click();
        check(!(await row.locator(`[data-testid="key-full-${use}"]`).isVisible()), `the ${use} key is still shown after its id was pressed again`);
        shown.push(`${name} ${short}`);
        ids.push(short);
    }
    // (The fault: an id taken from what every key begins with.)
    check(new Set(ids).size === 2, `the two keys have one id: ${shown.join(", ")}`);
    return shown.join("; ");
});

// THE COMMAND-LINE CLIENT, for the one check that needs it. PSIBASE is the client and CHAIN_DIR the node's
// directory: the client reaches the node THROUGH ITS SOCKET there (a node started as a person starts one answers it
// there as it answers anybody: the socket is nobody's way round signing in). Never plain http on a port.
const toNode = process.env.PSIBASE && process.env.CHAIN_DIR ? ["-a", `http://${root.replace(/:\d+$/, "")}/`, "--proxy", `unix:${process.env.CHAIN_DIR}/socket`] : undefined;
/**
 * The client. `token`: who is asking, as `psibase login` printed it; it is handed to the client IN ITS ENVIRONMENT
 * (PSIBASE_TOKEN), never as an argument, and is printed nowhere.
 */
const cli = (token, ...args) => {
    const env = { ...process.env };
    delete env.PSIBASE_TOKEN;
    if (token) env.PSIBASE_TOKEN = token;
    return execFileSync(process.env.PSIBASE, [...args, ...toNode], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 60000, env });
};
/** What the client said of a failure: its lines that name one, or all it said. */
const clientSaid = (e) => {
    const said = String(e.stderr ?? "") + String(e.stdout ?? "") || String(e.message);
    return (said.split("\n").filter((l) => /abort|error|invalid|refus|fail|denied/i.test(l)).join(" | ") || said).replace(/\s+/g, " ").trim();
};

await step(a, `export signing key: shown on the vault's page after the passkey, as text and as a key file, and nowhere else; the command-line client signs as ${A} with either`, async (page) => {
    await manage(page, A);
    a.log.length = 0;
    await act(page, "Export signing key");
    await page.waitForSelector("#export:not([hidden]) #export-wif", { timeout: T });
    const shownAt = new URL(page.url());
    check(shownAt.host === `vault.${root}` && shownAt.pathname === "/passkey.html", `the key is shown at ${page.url()}`);
    check(prompts(a).get === 1, `the passkey was asked for ${prompts(a).get} times`);
    const wif = (await page.locator("#export-wif").innerText()).trim();
    check(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/.test(wif), "what is shown is not a key in the usual text form");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#export-download")]);
    check(download.suggestedFilename() === `${A}.active.pem`, `the file is called ${download.suggestedFilename()}`);
    const pem = fs.readFileSync(await download.path(), "utf8");
    check(pem.includes("BEGIN PRIVATE KEY"), "the file is not a private key file");
    const said = (await page.locator("#export-warn").innerText()).trim();
    check(said.includes(`act as ${A}`) && said.includes("signing key #1."), `the page says: "${said}"`);
    await page.click("#export-done");
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check(!(await page.content()).includes(wif), "the key is on the manage page");
    // The key is the account's signing key on the chain: the command-line
    // client pushes an action as the account with it.
    if (!toNode) return "shown and downloaded; the command-line check was skipped (set PSIBASE and CHAIN_DIR)";
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "export-key-"));
    // (The four files this part writes, by their names: they and the folder are gone when the part ends, passed or failed.)
    const files = { actions: path.join(dir, "actions.json"), key: path.join(dir, `${A}.active.pem`), wif: path.join(dir, `${A}.active.wif`), other: path.join(dir, "other.pem") };
    try {
        // An ordinary action, sent by the account: the chain takes it only with the account's signature. (It asks the
        // node which token the network bills in and changes nothing: no token's number is needed for it, and none is
        // read from a file.)
        fs.writeFileSync(files.actions, JSON.stringify([{ sender: A, service: "genesis", method: "get_token", data: {} }]));
        fs.writeFileSync(files.key, pem, { mode: 0o600 });
        fs.writeFileSync(files.wif, wif + "\n", { mode: 0o600 });
        // THE CLIENT SIGNS IN AS THE ACCOUNT WITH THE KEY FILE, `psibase login`, as packages/local/XAdmin/ui/e2e/
        // production-handover.mjs's command line does: a node that asks its visitors to sign in answers the client's
        // own question before a push (the schema the action is packed with) to nobody else.
        let token = "";
        try {
            token = cli(undefined, "login", "--sign", files.key, A).trim().split("\n").filter(Boolean).pop() ?? "";
        } catch (e) {
            check(false, `the client could not sign in as ${A} with the key file: ${clientSaid(e).slice(-300)}`);
        }
        check(token.length > 20, "psibase login printed no token");
        const push = (key) => {
            try {
                return { ok: true, out: cli(token, "push", "-s", key, files.actions) };
            } catch (e) {
                return { ok: false, out: clientSaid(e) };
            }
        };
        const withPem = push(files.key);
        check(withPem.ok, `the client could not sign with the key file: ${withPem.out.slice(-300)}`);
        const withWif = push(files.wif);
        check(withWif.ok, `the client could not sign with the key text: ${withWif.out.slice(-300)}`);
        // And not with some other key. (Signed in as the account all the same, so that what is refused is the
        // signature; and REFUSED IN THE NODE'S OWN WORDS for the account's missing authorization: a push that fails
        // for anything else, a key file the client cannot read or a node it did not reach, is no such refusal.
        // manage-keys-decide.mjs `refusedForSignature`.)
        fs.writeFileSync(files.other, crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
        const withOther = push(files.other);
        const notRefused = refusedForSignature(withOther, { account: A, action: "genesis::get_token", spelled });
        check(!notRefused, notRefused);
        return `shown, downloaded, and used by the command-line client through the node's socket, signed in as ${A} with the key file, as a key file and as text; another key is refused, in the node's words: "${withOther.out.slice(-200)}"`;
    } finally {
        for (const file of Object.values(files)) fs.rmSync(file, { force: true });
        try {
            fs.rmdirSync(dir);
        } catch (e) {
            console.log(`     LEFT BEHIND: ${dir} (${e.code ?? e.message})`);
        }
    }
});

await step(a, `pause, and the sign-up service, ${A}'s recovery partner, ends it after a provider sign-in: ${A} is in use again and signs`, async (page) => {
    await manage(page, A);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Pause this account", true);
    await mgNotice(page, "is paused");
    check((await state(a, A)) === "paused", `${A} is ${await state(a, A)}`);
    check(hopped(a).narrowed === 1, `the passkey asked for was not ${A}'s own: ${JSON.stringify(hopped(a))}`);
    await act(page, "End the pause now");
    const did = await throughProvider(a, A, async () => (await state(a, A)) === "normal");
    await carryOn(a, A);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `did: ${did.join(", ")}`;
});

// NOT WALKED ANY MORE, because what it tested was removed on purpose: "${B} is created BY ${A}, to have an account
// with a recovery partner of the visitor's own" (the supervisor's create-from-account screen: an account is not made
// from another account). What stands in its place: a second account of the same visitor, made through the sign-up
// service as every account is, with its own passkey and the service as its recovery partner.
await step(a, `${B} is a second account of the same visitor, made through the sign-up service as every account is: it has its own record, and ${A} is not its recovery partner`, async () => {
    // (In a tab of its own, with the passkeys the visitor has: a sign-up closes the tab it was started in on its way,
    // and ${A}'s window is to stay. See `windowOfA`.)
    const tab = await a.context.newPage();
    Object.assign(a, { page: tab }, await equip(a, tab, a.hasPrf, windowOfA));
    await tab.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await tab.click('#acct-list button[data-signup="provider"]', { timeout: 30000 });
    a.handle = B;
    await carryOn(a, B);
    const made = await record(a, B);
    check(!!made && made.partner !== A, `${B}'s record is ${JSON.stringify(made)}`);
    return `${B}'s recovery partner is ${made?.partner}`;
});

await step(a, `pause: chosen and confirmed once, the passkey used on the vault's page, and ${B} is paused when the visitor is back`, async (page) => {
    await manage(page, B);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Pause this account", true);
    const said = await mgNotice(page, "is paused");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, B)) === "paused", `${B} is ${await state(a, B)}`);
    return `"${said}"`;
});

await step(a, `freeze: carried through the vault's page, and the paused ${B} is frozen`, async (page) => {
    await manage(page, B);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Freeze this account", true);
    const said = await mgNotice(page, "is frozen");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, B)) === "frozen", `${B} is ${await state(a, B)}`);
    return `"${said}"`;
});

// NOT WALKED ANY MORE: "send new keys to the recovery partner: carried through the vault's page the same way, for the
// frozen ${B}". The page offers that for an account whose recovery partner is ANOTHER ACCOUNT, and this suite had
// one only because ${B} was created by ${A} with ${A} as its partner, on the screen that was removed on purpose. An
// account made through the sign-up service has the service as its partner, and what the page offers for it, frozen,
// is "Recover this account" (a sign-in with the provider, as when it was made; the pause step above walks that way
// for ${A}). What is checked here is what the page offers.
await step(a, `for the frozen ${B}, whose recovery partner is the sign-up service, the page offers "Recover this account" and no "Send new keys to the recovery partner"`, async (page) => {
    await manage(page, B);
    await page.locator('.si-actions >> text="Recover this account"').first().waitFor({ state: "visible", timeout: 30000 });
    const offered = (await page.locator(".si-actions button").allInnerTexts()).map((t) => t.split("\n")[0].trim());
    check(!offered.some((t) => t.includes("Send new keys to the recovery partner")), `the page offers: ${offered.join(" | ")}`);
    return `offered: ${offered.join(" | ")}`;
});

// (What ${B} had to do with its passkey is done. The tab it was made in is closed, and the visitor is in ${A}'s
// window again, where ${A}'s passkey gives its secret: see `windowOfA`.)
await a.page.close();
Object.assign(a, windowOfA);

await step(a, `change recovery partner: the name typed is carried through the vault's page, and ${A} waits for its present partner`, async (page) => {
    await manage(page, A);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    // (The field is found by what it is called, "New recovery partner": the page gives it that as its accessible name
    // (sign-in/name-fields.ts, set by common-lib's quiet-field as `aria-label`). Never by the example drawn in it.)
    await page.locator("#view-manage").getByRole("textbox", { name: "New recovery partner", exact: true }).fill(B);
    await page.click('#view-manage button:has-text("Change recovery partner")');
    // (Where the notice does not come, the failure says which passkey was asked for: see `windowOfA`.)
    const said = await mgNotice(page, "Requested.").catch(async (e) => {
        throw new Error(`${e.message.split("\n")[0]}; ${await passkeyAsked(a).catch(() => "what the device holds could not be read")}`);
    });
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, A)) === "paused", `${A} is ${await state(a, A)}`);
    // (And a look at what the chain holds for it: the page's notice does not name the partner asked for.)
    return `"${said}"; ${await passkeyAsked(a)}; the chain's record of ${A}: ${await chainSays(a, A)}`;
});

await step(a, `the sign-up service, still ${A}'s partner, approves the change after a provider sign-in: ${B} is ${A}'s recovery partner`, async (page) => {
    await manage(page, A);
    // LOOKS, NOT CHECKS, said in the step's line and in its failure. The step's end is the chain's, and a page that
    // says it is done proves nothing of it; so, with the seconds since the first look: what the chain's record said
    // of ${A} and what the page said to the person, at each press and each time either changed, and what the browser
    // asked the sign-up service (its provider and partner paths) and the chain (a push) for, with each answer's
    // status. A request's body is not looked at; of an answer only a refusal's words.
    const began = Date.now();
    const when = () => `${((Date.now() - began) / 1000).toFixed(1)} s`;
    const seen = { chain: [], page: [], asked: [] };
    const note = (list, what, at) => {
        if (!at && list.at(-1)?.what === what) return;
        list.push({ what, said: `${when()}${at ? ` (${at})` : ""}: ${what}` });
    };
    const look = async (at) => {
        note(seen.chain, await chainSays(a, A).catch((e) => `its record could not be read (${e.message.split("\n")[0].slice(0, 100)})`), at);
        note(seen.page, await pageSays(a.page), at);
    };
    const hear = async (answer) => {
        const to = new URL(answer.url());
        const service = to.host.split(".")[0];
        if (!(service === "x-signup" && /^\/(oauth|partner)\//.test(to.pathname)) && !to.pathname.endsWith("/push_transaction")) return;
        const line = `${when()}: ${answer.request().method()} ${service}${to.pathname} answered ${answer.status()}`;
        const why = answer.status() < 400 ? "" : await answer.text().then((text) => `, "${text.replace(/\s+/g, " ").slice(0, 140)}"`, () => "");
        seen.asked.push(line + why);
    };
    // (A long list is said by its first ten and its last six: the end is what the failure is about.)
    const told = (list) => (list.length <= 16 ? list : [...list.slice(0, 10), { said: `(${list.length - 16} more left out here)` }, ...list.slice(-6)]).map((one) => one.said).join("; ");
    const story = () => `THE CHAIN'S RECORD of ${A}: ${told(seen.chain)}. THE PAGE SAID: ${told(seen.page)}. ASKED FOR, as the browser's events showed it: ${seen.asked.join("; ") || "nothing on those paths"}`;
    a.context.on("response", hear);
    try {
        await look("before the press");
        await act(page, "Approve now");
        await look('"Approve now" pressed');
        const did = await throughProvider(
            a,
            A,
            async () => {
                await look();
                return (await record(a, A))?.partner === B;
            },
            (what) => look(`${what} pressed`),
        );
        return `did: ${did.join(", ")}; partner ${(await record(a, A)).partner}. ${story()}`;
    } catch (e) {
        await look("at the failure").catch(() => {});
        throw new Error(`${e.message.split("\n")[0]}. ${story()}`);
    } finally {
        a.context.off("response", hear);
    }
});

await step(a, "a signature with a key the caller passes (sign-explicit) is made for it and is valid; nothing of the key is kept", async (page) => {
    const kept = (await vaultKeys(a)).length;
    await page.goto(`${S}://supervisor.${root}/common/chainid`);
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
    const message = crypto.randomBytes(40);
    const digest = [...crypto.createHash("sha256").update(message).digest()];
    const der = [...pair.privateKey.export({ format: "der", type: "pkcs8" })];
    const signature = await page.evaluate(
        async ([digest, der]) => {
            const { getSupervisor } = await import("/common/common-lib.js");
            const out = await getSupervisor().functionCall({
                service: "auth-sig",
                plugin: "plugin",
                intf: "keyvault",
                method: "signExplicit",
                params: [Uint8Array.from(digest), Uint8Array.from(der)],
            });
            return [...out];
        },
        [digest, der],
    );
    check(signature.length === 64, `the signature is ${signature.length} bytes`);
    check(crypto.verify("sha256", message, { key: pair.publicKey, dsaEncoding: "ieee-p1363" }, Buffer.from(signature)), "the signature is not valid for the key");
    check((await vaultKeys(a)).length === kept, "the key was kept");
});

// ------------------------------------------------ a key replaced elsewhere
//
// An account's signing key is replaced on ANOTHER device ("Sign out other
// devices" there), and what this browser, which still keeps the old one,
// then does. Two devices need one passkey on both: the virtual
// authenticator's passkeys can be copied, but not the secret a passkey
// derives, so the account here has a passkey that works with a password
// (the password is the part that travels).

const C = readableName("mc1");
accounts({ C });
const clpsi = process.env.CLPSI ?? path.join(os.homedir(), "clpsi-signin-test/clpsi");
/** Whether the steps that hand a key to a terminal are walked (TERMINAL=0: they are not, and say so). */
const TERMINAL = process.env.TERMINAL !== "0";
/**
 * A STEP THAT HANDS A KEY TO A TERMINAL: walked against the terminal client's listener (`terminal`), or, with
 * TERMINAL=0, NOT WALKED and said so in a line of its own. A step that is not walked is not counted (LAST_STEP).
 */
const terminalStep = async (p, label, fn) => {
    if (TERMINAL) return step(p, label, fn);
    console.log(`NOT WALKED ${label} (TERMINAL=0): it needs the terminal client, CLPSI=<the built clpsi>`);
};
const work = fs.mkdtempSync(path.join(os.tmpdir(), "manage-keys-"));
const children = [];
// ON ANY END OF THE WALK FROM HERE (its last step, a step that failed, LAST_STEP, a signal the browser library ends
// the run on): the terminal clients it started are ended, and ITS WORK FOLDER GOES: the one file that is ever written
// in it, by its name, and then the folder itself, which is removed only if it is empty. Nothing is removed by a
// pattern. (An end nothing can act at, a kill that cannot be caught, leaves the folder.)
process.on("exit", () => {
    children.forEach((child) => child.kill());
    try {
        fs.rmSync(path.join(work, "onetime.pem"), { force: true });
        fs.rmdirSync(work);
    } catch (e) {
        console.log(`LEFT BEHIND: the walk's work folder ${work} (${e.code ?? e.message})`);
    }
});
const text = async (page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
/** The number the chain had for each signing key the walk read there, by the account and the key. */
const numbers = new Map();
const chainKey = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { active { key seq } } }`,
    });
    const active = (await r.json()).data.account.active;
    numbers.set(`${name} ${xOf(active.key)}`, String(active.seq));
    return active;
};
/**
 * WHICH OF AN ACCOUNT'S KEYS A VAULT KEEPS (`id`), as the number the chain had for it when the walk read it there
 * (`chainKey`). Never written from what the steps before are thought to have left: a step that is not walked
 * (TERMINAL=0) leaves a vault with another key than the walk with it does. A key the walk never read on the chain
 * has no number, and is said so.
 */
const numberOf = (name, id) => numbers.get(`${name} ${xOf(id)}`) ?? "(a key the walk never read on the chain)";
// A public key however it is written (PEM, the hex of its DER, or the vault's "k1:<point>"), as its x.
const xOf = (key) => {
    const der = key.startsWith("k1:") ? "3036301006072a8648ce3d020106052b8104000a032200" + key.slice(3) : key;
    const k = der.includes("BEGIN") ? crypto.createPublicKey(der) : crypto.createPublicKey({ key: Buffer.from(der, "hex"), format: "der", type: "spki" });
    return k.export({ format: "jwk" }).x;
};
/** Answers the vault's page when it asks for the passkey's password, until `over` says the step is done. */
const withPassword = async (p, password, over) => {
    for (const end = Date.now() + 90000; ; ) {
        if (Date.now() > end) throw new Error(`not done in 90 s; the page says: ${(await text(p.page)).slice(0, 300)}`);
        if (await over()) return;
        if (await visible(p.page, "#fb-ask:not([hidden]) #fb-input")) {
            await p.page.fill("#fb-input", password);
            await p.page.click('#fb-form button[type="submit"]');
        } else if (await visible(p.page, "#view-password:not([hidden]) #pw-input")) {
            await p.page.fill("#pw-input", password);
            await p.page.click('#pw-form button[type="submit"]');
        }
        await p.page.waitForTimeout(300);
    }
};
/** The terminal client's listener in its test mode (it asks no node), told the account it is for: the link, its code, and what arrived. */
const terminal = async (chain, account) => {
    const keyFile = path.join(work, "onetime.pem");
    if (!fs.existsSync(keyFile)) {
        const ec = execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout"]);
        fs.writeFileSync(keyFile, execFileSync("openssl", ["pkcs8", "-topk8", "-nocrypt"], { input: ec }), { mode: 0o600 });
    }
    const port = await new Promise((resolve, reject) => {
        const s = net.createServer();
        s.on("error", reject);
        s.listen(0, "127.0.0.1", () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
    const child = spawn(clpsi, ["sign-in", "--test-key", keyFile, "--account", account, "--port", String(port), "--chain", chain, "--root", root, "--json"], {
        env: { ...process.env, CLPSI_TEST_SIGN_IN: "1", CLPSI_SIGNIN_TIMEOUT_S: "120" },
        stdio: ["ignore", "pipe", "pipe"],
    });
    children.push(child);
    const lines = [];
    let pending = "";
    child.stdout.on("data", (d) => {
        pending += d;
        for (let at; (at = pending.indexOf("\n")) >= 0; pending = pending.slice(at + 1)) {
            const line = pending.slice(0, at).trim();
            if (line) lines.push(JSON.parse(line));
        }
    });
    const next = async () => {
        for (const end = Date.now() + 60000; Date.now() < end; ) {
            if (lines.length) return lines.shift();
            await new Promise((r) => setTimeout(r, 100));
        }
        throw new Error("the terminal client said nothing in 60 s");
    };
    return { ...(await next()), next, stop: () => child.kill() };
};
/** Hands the account's key to a terminal from the vault's page; what the listener says arrived, and its tab. */
const handOver = async (p, name, password) => {
    const t = await terminal(await chainId(p), name);
    try {
        await p.page.goto("about:blank");
        await p.page.goto(t.link);
        await p.page.waitForSelector("#view-start:not([hidden])", { timeout: T });
        await p.page.fill("#cl-name", name);
        // (The terminal's code, typed before the passkey is asked for.)
        await p.page.fill("#cl-code", t.code);
        const opened = p.context.waitForEvent("page", { timeout: 90000 });
        await p.page.click("#cl-approve");
        await withPassword(p, password, async () => (await visible(p.page, "#view-send:not([hidden])")) || (await visible(p.page, "#notice:not([hidden])")));
        // (The password took longer than the browser remembers a click: one more press sends it.)
        if (await visible(p.page, "#cl-send:not([hidden])")) await p.page.click("#cl-send");
        const tab = await opened;
        const arrived = await t.next();
        await tab.waitForLoadState("domcontentloaded").catch(() => {});
        const said = (await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
        await tab.close();
        return { arrived, said };
    } finally {
        t.stop();
    }
};

// THE WALLET IN HOME (gofractally/psibase#2905). A person uses the wallet in Home, `home.<network>/@<wallet>/…`, where
// Home has the wallet's page in its frame. A transfer there that this device cannot sign (its vault keeps a key that
// was replaced on another device) is answered to the wallet's page as not sent, and THE DOCK LEADS THE PERSON (Home
// ui key-round.ts): the tab goes, by itself and once for the account, to the network's sign-in page in the round that
// mends it (the account's passkey on the vault's page; the vault takes the present key) and comes back to Home's own
// address of the same place. After that, and until this device has signed for the account again, nobody is taken
// anywhere: Home's note is over the wallet with the reason and one press, which makes the same round.
const HOME = `${S}://home.${root}`;
/** Home as the sign-in page's end screen names it, `home.<the network>`: what that name begins with. */
const HOME_NAME = `home.${root.split(":")[0]}`;
/** Home's own address of the wallet's Send page: the place the tab is at, and is brought back to. */
const SEND_PLACE = `/@${wallet}/send`;
const { appIn } = await import(new URL("in-home.mjs", process.env.HOME_E2E ?? new URL("../../../Home/ui/e2e/", import.meta.url).href).href);
/** Whether the tab is on a page of Home (the node's own page on the way in to it, `/common/…`, is not one). */
const atHome = (tab) => {
    const at = new URL(tab.url());
    return at.host === `home.${root}` && !at.pathname.startsWith("/common/");
};
/**
 * THE WALLET'S SEND FORM IN HOME, in `p`'s tab: Home's address of it typed, the form filled in for a transfer of 1,
 * its button ready. Gives the wallet's page: the tab, answering as the wallet's document while Home shows it (Home
 * ui e2e in-home.mjs `asPage`).
 */
const sendFormInHome = async (p) => {
    const inHome = appIn(p.page, wallet, root);
    const page = inHome.asPage();
    await page.goto(`${HOME}${SEND_PLACE}`);
    await inHome.shown();
    const at = new URL(p.page.url());
    check(inHome.where() === "home" && `${at.pathname}${at.search}` === SEND_PLACE, `the wallet's Send page is not in Home's frame at ${SEND_PLACE}: the tab is at ${at.href}`);
    await page.waitForSelector("#send-to", { timeout: T });
    await page.fill("#send-to", "prod");
    await page.fill("#send-amount", "1");
    await page.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: T });
    return page;
};
/**
 * HOME'S NOTE OVER THE APP IN FRONT, where one is up (Home ui main.ts: `#note`, on `#cover`): what it says, its
 * presses (their words, and what each does), and whether the cover is over the app's page. Nothing where none is up.
 */
const homeNote = async (tab) => {
    if (!atHome(tab) || !(await visible(tab, "#note:not([hidden])"))) return undefined;
    return tab.evaluate(() => ({
        said: [...document.querySelectorAll("#note p")].map((p) => p.textContent.trim()).join(" "),
        presses: [...document.querySelectorAll("#note button")].map((b) => ({ says: b.textContent.trim(), does: b.dataset.do ?? "" })),
        cover: document.getElementById("cover")?.hidden === false,
    }));
};
/**
 * THE ACCOUNTS HOME'S TAB KEEPS AS TAKEN TO THE PASSKEY BY ITSELF (Home ui key-round.ts `KEY_MARK`: a list in the
 * tab's own storage under Home's pages), as the walk names them.
 */
const keyMarks = async (tab) => {
    check(atHome(tab), `the tab is at ${tab.url()}: what it keeps under Home's pages cannot be read there`);
    const kept = await tab.evaluate(() => window.sessionStorage.getItem("psibase-home-key-round"));
    const list = kept ? JSON.parse(kept) : [];
    check(Array.isArray(list), `Home's tab keeps ${kept} where its list of accounts is`);
    return list.map(spelled);
};
/**
 * WHAT CAME OF A PRESS OF "Send" IN HOME, looked for 20 s at most: `left` (the tab left Home: its address), `note`
 * (Home's note came up over the wallet), `sent` (the wallet's page went on to the token's own screen), or, where
 * none of them came, `said`: what the wallet's page says of it.
 */
const afterSend = async (p, page) => {
    for (const end = Date.now() + 20000; Date.now() < end; ) {
        if (!atHome(p.page)) return { left: p.page.url() };
        const note = await homeNote(p.page);
        if (note) return { note };
        if (new URL(page.url()).pathname.startsWith("/token/")) return { sent: true };
        await p.page.waitForTimeout(200);
    }
    const now = await text(page);
    return { said: now.includes("Could not send") ? now.slice(now.indexOf("Could not send")).slice(0, 220) : `(neither sent nor refused in 20 s) ${now.slice(-200)}` };
};
/** The sign-in page's sentence about a browser that keeps each site's storage apart (Supervisor ui sign-in/main.ts): words of it. */
const KEPT_APART_SAID = "this browser keeps apps from seeing it";
/**
 * NEVER IN THIS BROWSER, WHICH SHARES ITS STORAGE (gofractally/psibase#3359): the sign-in page does not say that the
 * browser keeps apps from seeing the sign-in. It said so to every arrival its own mark stopped, and to every press
 * later than a minute. Looked for wherever a step waits with the tab at the sign-in page; it fails at once, saying
 * `what` the step was doing.
 */
const notKeptApart = async (tab, what) => {
    if (new URL(tab.url()).host !== `supervisor.${root}`) return;
    const says = await text(tab);
    if (says.includes(KEPT_APART_SAID)) throw new Error(`${what}: the sign-in page says, in a browser that shares its storage, "${says.slice(Math.max(0, says.indexOf("You are signed in"))).slice(0, 200)}"; the tab is at ${tab.url().slice(0, 200)}`);
};
/** THE END OF THE ROUND where no key was kept: the sign-in page's end screen, with its way back. */
const atEndScreen = (tab) => visible(tab, "#view-done:not([hidden]) #done-go:not([hidden])");
/** THE END OF THE ROUND where the vault was locked: the vault's own page says that it is unlocked. */
const atUnlocked = async (tab) => new URL(tab.url()).host === `vault.${root}` && ((await tab.locator("#title").textContent({ timeout: 300 }).catch(() => "")) ?? "").trim() === "Your vault is unlocked";
/**
 * THE ROUND, FROM A PRESS IN HOME TO ITS END (`ended`: the sign-in page's end screen, or the vault's own page saying
 * that it is unlocked). `what`: the press (the wallet's "Send" where this device cannot sign, or the one press of
 * Home's note). The tab leaves Home within 20 s; the passkey's password is typed where it is asked for; the end is
 * shown. It fails, saying where the tab is and what Home and the wallet say, where the tab does not leave, where it
 * comes back to Home without that end, and where the sign-in page says that the browser keeps storage apart.
 */
const roundFromHome = async (p, page, password, what, ended = atEndScreen) => {
    const pressed = Date.now();
    let away = false;
    await withPassword(p, password, async () => {
        await notKeptApart(p.page, what);
        if (await ended(p.page)) return true;
        if (!atHome(p.page)) {
            away = true;
            return false;
        }
        if (away) throw new Error(`${what}: the tab left Home and is back at ${p.page.url()} without the round's end; the passkey was asked for ${prompts(p).get} time(s)`);
        if (Date.now() - pressed < 20000) return false;
        const note = await homeNote(p.page);
        const says = await text(page);
        throw new Error(
            `${what}: 20 s later the tab is still at ${p.page.url()}; Home's note: ${note ? `"${note.said}" ${JSON.stringify(note.presses)}` : "none"}; the wallet's page: ${says.includes("Could not send") ? `"${says.slice(says.indexOf("Could not send")).slice(0, 220)}"` : "says nothing of it"}`,
        );
    });
};
/**
 * THE ROUND, AS FAR AS THE QUESTION A PERSON CAN LEAVE. After `what` (the transfer that takes the tab by itself, or
 * the one press of Home's note) the tab leaves Home and the account's passkey is asked for; for this passkey the
 * vault's page then asks for its password, and there the step stands: nothing is typed. It fails, saying where the
 * tab is and what it shows, where that question is not there within a minute, and at once where the sign-in page
 * says that the browser keeps storage apart. Gives where the tab stands.
 */
const toThePasskey = async (p, what) => {
    const tab = p.page;
    for (const pressed = Date.now(); ; ) {
        await notKeptApart(tab, what);
        if ((await visible(tab, "#fb-ask:not([hidden]) #fb-input")) || (await visible(tab, "#view-password:not([hidden]) #pw-input"))) return new URL(tab.url());
        if (Date.now() - pressed > 60000) {
            const note = atHome(tab) ? await homeNote(tab) : undefined;
            throw new Error(`${what}: 60 s later the passkey's password is not asked for; the tab is at ${tab.url().slice(0, 200)}${note ? `; Home's note: "${note.said}"` : ""}: ${(await text(tab)).slice(0, 300)}`);
        }
        await tab.waitForTimeout(200);
    }
};
/**
 * WHAT THE ROUND'S ADDRESS ASKED: the sign-in page's address the tab was first taken to in this step, which is the
 * dock's own (Home ui key-round.ts `roundAddress`): for Home, back to the place the tab was at, in the round that
 * mends a key, never the dock's quiet look, and WITH ITS CAUSE (`why`: "no-key" or "locked"), so that the sign-in
 * page needs no note of the supervisor's frame to know it. Gives what it asks.
 */
const roundAsked = (p, why) => {
    const first = p.visited.map((u) => new URL(u)).find((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html");
    const asked = first ? Object.fromEntries(first.searchParams) : {};
    // (Wrong expectation: the dock's quiet look, which mends nothing; and the dock's other cause.)
    hold(
        `what the round's address asks of the sign-in page (the tab went by ${wayOf(p) || "nowhere"})`,
        first ? { app: asked.app ?? null, path: asked.path ?? null, refresh: asked.refresh ?? null, asked: asked.asked ?? null } : "the tab was never at the sign-in page",
        { app: "home", path: SEND_PLACE, refresh: "1", asked: "1" },
        { app: "home", path: SEND_PLACE, refresh: null, asked: null },
    );
    hold(`the cause the round's address says`, asked.why ?? null, why, why === "locked" ? "no-key" : "locked");
    return asked;
};
/**
 * WHOSE PASSKEY THE ROUND IS FOR, WHERE NO KEY IS KEPT: the sign-in page sends itself to log ONE account in again and
 * names it in its own address (`relogin=<name>`, Supervisor ui sign-in/main.ts `toRelogin`). Read from the addresses
 * the tab went by in this step. Held: it is `name`, the account the dock is entered as, and no other, whatever a note
 * of the supervisor's frame names. Gives that address as the tab went to it: the page's own, value and all.
 */
const reloggedAs = (p, name) => {
    const own = p.visited.map((u) => new URL(u)).filter((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html" && u.searchParams.has("relogin"));
    const names = [...new Set(own.map((u) => spelled(u.searchParams.get("relogin"))))];
    // (Wrong expectation: another account of the network, as a note of the supervisor's frame can name one.)
    hold(`the accounts the sign-in page logs in again, by its own address (\`relogin\`), where the dock is entered as ${name}`, names, [name], [name === A ? B : A]);
    return own[0].href;
};
/**
 * WHOSE VAULT THE ROUND UNLOCKS, WHERE IT WAS LOCKED: the vault's own page is opened to unlock ONE account's vault
 * and to send the visitor back (`do=vault`, `account`, `return`; Supervisor ui sign-in/main.ts). Read from the
 * addresses the tab went by in this step. Held: the account is `name`, the one the dock is entered as, whatever a
 * note of the supervisor's frame names, and the way back is Home's own address of the place the tab was at.
 */
const unlocksFor = (p, name) => {
    const hop = p.visited.map((u) => new URL(u)).find((u) => u.host === `vault.${root}` && u.pathname === "/passkey.html");
    const asked = hop?.searchParams;
    // (Wrong expectation: the vault of another account of the network, as a note of the supervisor's frame can name one; and a
    // way back to Home's front page, which loses the place the tab was at.)
    hold(
        `what the vault's page was opened to do, and for whom, where the dock is entered as ${name} (the tab went by ${wayOf(p) || "nowhere"})`,
        hop ? { do: asked.get("do"), account: asked.get("account") ? spelled(asked.get("account")) : null } : "the tab was never at the vault's page",
        { do: "vault", account: name },
        { do: "vault", account: name === A ? B : A },
    );
    hold(`where the vault's page sends the visitor back to`, asked.get("return"), `${HOME}${SEND_PLACE}`, `${HOME}/`);
    return hop.href;
};
/**
 * THE ROUND'S END SCREEN, AND THE WAY BACK. The sign-in page says why (the key was changed on another device), that
 * what was being done IN HOME was not sent, and that it can be done again; the vault keeps the account's present key
 * and no other; the one button goes back to Home, and the tab is at Home's own address of the wallet's Send page
 * with that page in Home's frame. Gives what was said, the button's words and the key's number on the chain.
 */
const endOfRound = async (p, page) => {
    const tab = p.page;
    const told = (await tab.locator("#done-detail").innerText()).trim();
    check(new URL(tab.url()).host === `supervisor.${root}`, `the visitor is at ${tab.url()}`);
    check(told.includes(`${C}'s signing key was changed on another device`) && told.includes(`What you were doing on ${HOME_NAME}`) && told.includes("was not sent") && told.includes("do it again"), `the page says: ${told}`);
    const now = await chainKey(p, C);
    const kept = await vaultKeys(p);
    check(kept.length === 1 && kept[0].account === C && xOf(kept[0].id) === xOf(now.key), `the vault keeps ${JSON.stringify(kept)}`);
    const button = (await tab.locator("#done-go").innerText()).trim();
    check(button.startsWith(`Back to ${HOME_NAME}`), `the way back says "${button}"`);
    await tab.click("#done-go");
    await page.waitForURL((u) => u.host === `${wallet}.${root}` && u.pathname === "/send", { timeout: T });
    const at = new URL(tab.url());
    check(atHome(tab) && `${at.pathname}${at.search}` === SEND_PLACE, `the way back ended at ${at.href}`);
    return { told, button, seq: now.seq };
};
/**
 * DONE AGAIN IN HOME: the transfer is sent, the passkey is not asked for, the tab never leaves Home, and Home lets
 * its mark for the account go: this device signed a transaction the person made, which is the one thing that does.
 */
const doneAgainInHome = async (p) => {
    const page = await sendFormInHome(p);
    p.log.length = 0;
    p.visited.length = 0;
    await page.click('form button[type="submit"]');
    const came = await afterSend(p, page);
    // (Wrong expectation: Home's note again, as where the round mended nothing; the passkey asked for once more; the tab taken
    // to the sign-in page; and Home's mark for the account kept.)
    hold(`what came of "Send" in Home, done again (${JSON.stringify(came).slice(0, 300)})`, Object.keys(came)[0], "sent", "note");
    hold(`how often the passkey was asked for, the transfer done again`, prompts(p).get, 0, 1);
    const elsewhere = p.visited.filter((u) => new URL(u).host !== `home.${root}`);
    hold(`the addresses outside Home the tab went by, the transfer done again`, elsewhere, [], [SIGN_IN]);
    // (Home hears that this device signed from the supervisor's frame, beside the wallet's own answer: read until
    // the mark is gone, 10 s at most.)
    let marks = await keyMarks(p.page);
    for (const end = Date.now() + 10000; marks.includes(C) && Date.now() < end; marks = await keyMarks(p.page)) await p.page.waitForTimeout(200);
    hold(`of ${C}, what Home's tab still keeps as taken to the passkey once this device has signed a transfer of ${C}'s (it keeps ${JSON.stringify(marks)})`, marks.filter((n) => n === C), [], [C]);
    return `sent, in Home; the passkey not asked for; Home's tab keeps ${JSON.stringify(marks)} as taken to the passkey`;
};
/**
 * THE VAULT OF `name` IS LOCKED BY ITS HOLDER: on the vault's own page, in another tab of the same browser, by its
 * "Lock"; that page says "Locked". The tab the person is in is not touched.
 */
const lockedByHolder = async (p, name) => {
    const other = await p.context.newPage();
    try {
        await other.goto(`${S}://vault.${root}/?account=${name}`);
        await other.waitForSelector("#lock:not([hidden])", { timeout: T });
        await other.click("#lock");
        await other.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    } finally {
        await other.close();
    }
};
/** What the vault's own page says of `name`'s vault ("Locked", "Unlocked"), read in another tab of the same browser. */
const vaultSays = async (p, name) => {
    const other = await p.context.newPage();
    try {
        await other.goto(`${S}://vault.${root}/?account=${name}`);
        await other.waitForFunction(() => (document.getElementById("state-text")?.textContent ?? "").trim() !== "", null, { timeout: T });
        return ((await other.locator("#state-text").textContent()) ?? "").trim();
    } finally {
        await other.close();
    }
};
/**
 * THE SUPERVISOR FRAME'S TWO NOTES OF A CAUSE (Supervisor ui vault-locked.ts), left in its origin's storage when a
 * call could not be signed: of a key that is not there, and of a locked vault. The sign-in page takes one for new for
 * a minute; the dock's round says its cause in its own address and needs neither to be new.
 */
const MISSING_NOTE = "psibase.key-missing.v1";
const LOCKED_NOTE = "psibase.vault-locked.v1";
/** The sign-in page's own mark, in the tab, of the key it asked for an account's passkey for BY ITSELF (Supervisor ui sign-in/key-again.ts `markKey`): what its name begins with. */
const AGAIN_MARK = "psibase.sign-in.key-again.";
/**
 * WHAT THE SIGN-IN PAGES WILL FIND WHEN THIS TAB COMES TO THEM, read while the tab is in Home: the supervisor's frame
 * under Home's page is of the sign-in pages' origin and in the same tab, so the tab's own storage there is the one
 * the sign-in page reads (`tab`: the names of all it keeps; `marked`: the accounts its own mark names), and the
 * origin's storage holds the frame's two notes (`notes`: for each that is there, the account it names and its age
 * in ms). A reading: nothing is written.
 */
const supervisorUnderHome = async (tab) => {
    check(atHome(tab), `the tab is at ${tab.url()}: the supervisor's frame under Home's page cannot be read there`);
    let frame;
    for (const end = Date.now() + 10000; !(frame = tab.frames().find((f) => f.url().startsWith(`${S}://supervisor.${root}/`))) && Date.now() < end; ) await tab.waitForTimeout(100);
    check(frame, `no frame of the supervisor's is under Home's page at ${tab.url()}`);
    return frame;
};
/**
 * A TAB THAT COMES TO THE SIGN-IN PAGE WITHIN EIGHT SECONDS OF BEING SENT INTO AN APP is taken to have been sent back
 * by that app (Supervisor ui sign-in/main.ts `returnedRecently`), which an address a person types is not. When the
 * tab was last sent into `app` is read where the sign-in page keeps it (the tab's own storage under the sign-in
 * pages, through the supervisor's frame under Home's page), and the step waits until those eight seconds are over,
 * and no longer. Gives how long it waited, in ms.
 * THE EIGHT SECONDS ARE THE PAGE'S: `BOUNCE_WINDOW_MS` (8000) in Supervisor ui src/sign-in/main.ts. The 8500 here is
 * that and half a second, a number of the walk's own: where the page's changes, this one follows it.
 */
const pastTheReturn = async (tab, app) => {
    const frame = await supervisorUnderHome(tab);
    const sent = Number((await frame.evaluate((key) => window.sessionStorage.getItem(key), `psibase.sign-in.returned.${app}`)) ?? 0);
    const left = Math.max(0, 8500 - (Date.now() - sent));
    if (left) await tab.waitForTimeout(left);
    return left;
};
const signInKeeps = async (tab) => {
    const frame = await supervisorUnderHome(tab);
    const read = await frame.evaluate((keys) => {
        const names = [];
        for (let i = 0; i < window.sessionStorage.length; i++) names.push(window.sessionStorage.key(i));
        const notes = {};
        for (const key of keys) {
            try {
                const note = JSON.parse(window.localStorage.getItem(key) ?? "null");
                if (typeof note?.account === "string") notes[key] = { account: note.account, age: typeof note.at === "number" ? Date.now() - note.at : null };
            } catch {
                // (Not a note: said as none.)
            }
        }
        return { tab: names.sort(), notes };
    }, [MISSING_NOTE, LOCKED_NOTE]);
    for (const note of Object.values(read.notes)) note.account = spelled(note.account);
    return { ...read, marked: read.tab.filter((n) => n.startsWith(AGAIN_MARK)).map((n) => spelled(n.slice(AGAIN_MARK.length))) };
};
/** `signInKeeps`, in words. */
const keepsSaid = (k) =>
    `the tab keeps ${JSON.stringify(k.tab)} under the sign-in pages (their own mark names ${JSON.stringify(k.marked)}); the supervisor frame's notes: ${
        Object.entries(k.notes)
            .map(([key, note]) => `"${key}" for ${note.account}, ${note.age} ms old`)
            .join("; ") || "none"
    }`;
/**
 * A NOTE OF THE SUPERVISOR'S FRAME, CHANGED BY THE WALK AS TIME OR ANOTHER TAB WOULD CHANGE IT, before a press of
 * Home's note. WHAT IS WRITTEN, from a tab at the supervisor's own address that runs no script (`/common/chainid`),
 * to the ONE note `key` names in that origin's storage, and nothing else:
 *   - `older`: its time (`at`) is lowered by 61 000 ms: as when the person presses more than a minute after the call
 *     that failed. No minute is waited.
 *   - `out`: the note is removed: as when it was taken meanwhile, or the browser cleared that storage.
 *   - `names`: the account in it is written as another account's: as when a page of an app at its own address, in
 *     another tab, entered as that account, had a call refused for the same cause after the dock's own.
 * Gives what the note said before and after (`before`, `after`: the account, and its age in ms; `after` null: no
 * note). `was`: what stood there where it was no note.
 */
const frameNote = async (p, key, { older = false, out = false, names } = {}) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://supervisor.${root}/common/chainid`);
        return await tab.evaluate(
            ([key, older, out, names]) => {
                const kept = window.localStorage.getItem(key);
                let note = null;
                try {
                    note = JSON.parse(kept ?? "null");
                } catch {
                    // (Not a note: said below.)
                }
                if (!note || typeof note.account !== "string" || typeof note.at !== "number") return { was: String(kept) };
                const said = (n) => ({ account: n.account, age: Date.now() - n.at });
                const before = said(note);
                if (out) window.localStorage.removeItem(key);
                else window.localStorage.setItem(key, JSON.stringify({ ...note, ...(names === null ? {} : { account: names }), at: note.at - (older ? 61000 : 0) }));
                const now = JSON.parse(window.localStorage.getItem(key) ?? "null");
                return { before, after: now ? said(now) : null };
            },
            [key, older, out, names ?? null],
        );
    } finally {
        await tab.close();
    }
};
/**
 * THE TWO CAUSES THE DOCK LEADS A PERSON FOR (Home ui key-round.ts), as the steps walk each: the word the round's
 * address says (`why`); the supervisor frame's note of it (`note`); what Home's note says (`says`); whom the round is
 * held to be for, from the addresses the tab went by (`heldFor`); what stands where a round was left (`unmended`,
 * which holds that nothing was mended and gives it in words); and, where the person goes through with the round,
 * how its end is known (`ended`) and read (`end`).
 * OF THE LOCKED VAULT ONLY THE FIRST ROUND IS WALKED BY ITS CAUSE (`takenAndLeft`): what Home's note says after that
 * round was left, which road its press takes and how that round ends are told, not held (the steps under "WHERE
 * THE VAULT IS LOCKED BY ITS HOLDER", below). So `LOCKED` says nothing of them.
 */
const NO_KEY = {
    why: "no-key",
    note: MISSING_NOTE,
    says: (said) => {
        const named = /^This device has no key for (.+)\.$/.exec(said);
        return !!named && spelled(named[1]) === C;
    },
    heldFor: (p) => reloggedAs(p, C),
    unmended: async (p) => {
        const now = await chainKey(p, C);
        const kept = await vaultKeys(p);
        // (Wrong expectation: the vault keeps the present key, as where the round that was left had mended it all the same.)
        hold(
            `the keys the vault keeps where nothing was mended, each as the one on the chain or an older one (#${now.seq} is on the chain; the vault keeps ${JSON.stringify(kept)})`,
            kept.map((k) => (xOf(k.id) === xOf(now.key) ? "the present key" : "an older key")),
            ["an older key"],
            ["the present key"],
        );
        return `the vault still keeps #${numberOf(C, kept[0].id)}, the chain has #${now.seq}`;
    },
    ended: atEndScreen,
    end: endOfRound,
};
const LOCKED = {
    why: "locked",
    heldFor: (p) => unlocksFor(p, C),
    unmended: async (p) => {
        const says = await vaultSays(p, C);
        // (Wrong expectation: the vault unlocked, as where the round that was left had opened it all the same.)
        hold(`what the vault's own page says of ${C}'s vault where the round was left`, says, "Locked", "Unlocked");
        return `the vault's own page still says "${says}"`;
    },
};
/**
 * HOME'S NOTE OVER THE WALLET IS AS THE DOCK MAKES IT for `cause`: the reason in one sentence, ONE press, "Use your
 * passkey", which makes the round, and its cover over the wallet's page. Gives it in words.
 */
const noteHeld = (note, cause) => {
    const { said, presses, cover } = note;
    check(cause.says(said), `Home's note says "${said}"`);
    check(presses.length === 1 && presses[0].says === "Use your passkey" && presses[0].does === "key-round", `the note's presses: ${JSON.stringify(presses)}`);
    check(cover, "Home's note is up and its cover is not over the wallet's page");
    return `"${said}" [${presses[0].says}]`;
};
/** The mark of a line that is TOLD AS FOUND and held by nothing, of a vault its holder locked (the steps under "WHERE THE VAULT IS LOCKED BY ITS HOLDER", below). */
const TOLD = "TOLD (a locked vault's second ask speaks of no key: wording, on the list)";
/**
 * HOME'S NOTE OVER THE WALLET, WHATEVER IT SAYS: ONE note with exactly ONE press, the press that makes the dock's
 * round, and its cover over the wallet's page. Gives its sentence and the press's words, which the caller tells.
 */
const oneNote = (note) => {
    const { said, presses, cover } = note;
    // (Wrong expectation: a second press beside the one that makes the round; and the wallet's page left uncovered under the note.)
    hold(`the presses of Home's note, each by what it does (${JSON.stringify(presses)})`, presses.map((b) => b.does), ["key-round"], ["key-round", "accounts"]);
    hold(`whether Home's cover is over the wallet's page while its note is up`, cover, true, false);
    return { said, press: presses[0].says };
};
/** The pages the tab went by in this step, in order, each as its host's first name and its path. */
const wayOf = (p) =>
    p.visited
        .map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname)
        .filter((v, i, all) => v !== all[i - 1])
        .join(" > ");
/**
 * THE TRANSFER THAT TAKES THE TAB BY ITSELF, AND THE PERSON LEAVES THE ROUND. In Home, at the wallet's Send form;
 * `before`: what happens first while Home's page stands (the vault locked, or nothing). To begin with, Home's tab
 * does not keep the account as taken, and THE SIGN-IN PAGES' OWN MARK NAMES NOBODY IN THIS TAB: only the dock's rounds
 * were made in it, and a round of the dock's neither reads nor writes that mark (Supervisor ui sign-in/key-again.ts,
 * R2; before gofractally/psibase#3359 it was written at every such round, and stopped the next). "Send" is not sent;
 * the tab is taken to the round, which is held as far as the question a person can leave (`toThePasskey`): its
 * address says the cause, and it is for the account the dock is entered as. THEN THE PERSON LEAVES: nothing is typed
 * there, Home's address of the same place is typed, nothing is mended, and the tab keeps that it was taken for the
 * account. Gives what was found, in words.
 */
const takenAndLeft = async (p, cause, what, before = async () => {}) => {
    const tab = p.page;
    const page = await sendFormInHome(p);
    const taken = await keyMarks(tab);
    // (Wrong expectations, in turn: the tab keeps the account as taken before anything was pressed, so that it would be taken
    // nowhere; the sign-in pages' own mark names the account, which stopped the next arrival before
    // gofractally/psibase#3359; the tab stands at Home's front page; and, after the round was left, the tab does not
    // keep the account as taken, so that the next transfer would take it away again.)
    hold(`of ${C}, what Home's tab keeps as taken to the passkey before anything was pressed (it keeps ${JSON.stringify(taken)})`, taken.filter((n) => n === C), [], [C]);
    const kept = await signInKeeps(tab);
    hold(`the accounts the sign-in pages' own mark names in this tab, where only the dock's rounds were made`, kept.marked, [], [C]);
    await before();
    const at = new URL(tab.url());
    hold(`where the tab is before "Send" is pressed (${tab.url().slice(0, 200)})`, { inHome: atHome(tab), place: `${at.pathname}${at.search}` }, { inHome: true, place: SEND_PLACE }, { inHome: true, place: "/" });
    p.log.length = 0;
    p.visited.length = 0;
    await page.click('form button[type="submit"]');
    const stood = await toThePasskey(p, what);
    const asked = roundAsked(p, cause.why);
    cause.heldFor(p);
    const way = wayOf(p);
    const prompted = prompts(p).get;
    // LEFT: nothing is typed there, and Home's address of the wallet's Send page is typed into the tab.
    await sendFormInHome(p);
    const marks = await keyMarks(tab);
    hold(`of ${C}, what Home's tab keeps as taken to the passkey after the round that was left (it keeps ${JSON.stringify(marks)})`, marks.filter((n) => n === C), [C], []);
    const unmended = await cause.unmended(p);
    return `taken by itself to the sign-in page for ${asked.app}, back to ${asked.path}, the cause "${asked.why}", by way of ${way}; left at ${stood.host.split(".")[0]}${stood.pathname}, the passkey asked for ${prompted} time(s) and its password not typed; back at Home's ${SEND_PLACE}; ${unmended}; the tab keeps ${JSON.stringify(marks)} as taken. BEFORE THE TRANSFER ${keepsSaid(kept)}`;
};
/**
 * THE TRANSFER AGAIN, IN HOME, AFTER A ROUND THAT WAS LEFT: Home's address of the wallet's Send page is typed, "Send"
 * is pressed, and NOBODY IS TAKEN ANYWHERE a second time: Home's note is over the wallet as the dock makes it for
 * `cause`, the passkey is not asked for, and the tab stays. Gives the note in words.
 */
const refusedWithNote = async (p, cause) => {
    const tab = p.page;
    const page = await sendFormInHome(p);
    p.log.length = 0;
    p.visited.length = 0;
    await page.click('form button[type="submit"]');
    const came = await afterSend(p, page);
    check(came.note, `Home put no note over the wallet: ${JSON.stringify(came)}`);
    const said = noteHeld(came.note, cause);
    check(prompts(p).get === 0, `the passkey was asked for ${prompts(p).get} time(s)`);
    // (Read last: the tab was taken nowhere meanwhile, and the note stands. The step after begins by reading it again.)
    const elsewhere = p.visited.filter((u) => new URL(u).host !== `home.${root}`);
    check(atHome(tab) && elsewhere.length === 0, `the tab was taken to ${JSON.stringify(elsewhere)} and is at ${tab.url()}`);
    return said;
};
/**
 * THE FOUR PRESSES OF HOME'S NOTE, by what the supervisor frame's note of the cause is when the press is made
 * (`form`: what the walk does to it first, `frameNote`; `says`: how the step says so). The dock's round says its
 * cause in its own address and takes the account from the sign-in page's own record, so every one of them ends at
 * the passkey of the account the dock is entered as (gofractally/psibase#3359: the first three did not, and the
 * fourth asked for the account the note named).
 */
const PRESSES = {
    atOnce: { says: "AT ONCE, as a person who reads the note and presses" },
    late: {
        form: { older: true },
        says: "MORE THAN A MINUTE AFTER THE CALL THAT FAILED, AS THE WALK MAKES IT (no minute is waited: the time in the note the supervisor's frame left in its origin's storage when the transfer was refused is lowered by 61 000 ms, from a tab at the supervisor's own address that runs no script; the account in it stays, and nothing else is written)",
    },
    noNote: {
        form: { out: true },
        says: "WITH THE SUPERVISOR FRAME'S NOTE GONE, AS THE WALK MAKES IT (the note the frame left when the transfer was refused is removed, from a tab at the supervisor's own address that runs no script, as when it was taken meanwhile or the browser cleared that storage; nothing else is written)",
    },
    another: {
        form: { older: true, names: A },
        says: `WITH THE SUPERVISOR FRAME'S NOTE NAMING ANOTHER ACCOUNT, AND OLD, AS THE WALK MAKES IT (in the note the frame left when the transfer was refused, the account is written as ${A}, another account of the network, and the time lowered by 61 000 ms, from a tab at the supervisor's own address that runs no script; nothing else is written. A PERSON'S WAY TO SUCH A NOTE: a page of an app at its own address, in another tab, entered as ${A}, has a call refused for the same cause after the dock's own)`,
    },
};
/** The supervisor frame's note of `cause`, changed as `form` says before a press (`frameNote`) and held to be as meant. Gives it in words; where nothing is changed, that it was left as it was. */
const noteMade = async (p, cause, form) => {
    if (!form) return `the frame's note "${cause.note}" left as it was`;
    const made = await frameNote(p, cause.note, form);
    check(made.was === undefined && spelled(made.before.account) === C, `the supervisor frame's note "${cause.note}" is not ${C}'s, from the transfer that was just refused: ${JSON.stringify(made)}`);
    if (form.out) check(made.after === null, `the supervisor frame's note "${cause.note}" was not taken out: ${JSON.stringify(made)}`);
    else check(made.after && (!form.older || made.after.age > 60000) && spelled(made.after.account) === (form.names ?? C), `the supervisor frame's note "${cause.note}" was not made as meant: ${JSON.stringify(made)}`);
    return `the frame's note "${cause.note}" was for ${spelled(made.before.account)}, ${made.before.age} ms old, and ${made.after ? `was made to be for ${spelled(made.after.account)}, ${made.after.age} ms old` : "was taken out"}`;
};
/**
 * THE NOTE IS UP, ITS FRAME'S NOTE IS MADE AS THE PRESS FINDS IT, AND THE ONE PRESS IS MADE. Home's note is up for
 * `cause` (read first, and again after the frame's note was changed: it stays). Gives the note's press in words, what
 * was made of the frame's note, and what the sign-in pages will find, read before the press.
 */
const pressOfTheNote = async (p, cause, press) => {
    const tab = p.page;
    const up = await homeNote(tab);
    check(up, `Home's note is not up: the tab is at ${tab.url()}`);
    noteHeld(up, cause);
    const made = await noteMade(p, cause, press.form);
    const still = await homeNote(tab);
    check(still && still.said === up.said, `Home's note did not stay up while the frame's note was changed: ${JSON.stringify(still)} with the tab at ${tab.url()}`);
    const stood = `BEFORE THE PRESS ${made}; ${keepsSaid(await signInKeeps(tab))}`;
    p.log.length = 0;
    p.visited.length = 0;
    await tab.click('#note button[data-do="key-round"]');
    return { what: `the one press of Home's note, "${up.presses[0].says}",`, stood };
};
/**
 * ONE PRESS OF HOME'S NOTE, WHICH THE PERSON THEN LEAVES (`pressOfTheNote`). The press takes the tab to the round,
 * which is held AS FAR AS THE QUESTION A PERSON CAN LEAVE (`toThePasskey`): its address says the cause, and it is for
 * the account the dock is entered as. Then the person leaves: nothing is typed, nothing is mended, and the transfer
 * pressed again in Home brings Home's note back (`refusedWithNote`): the step after begins with it up. Gives what
 * was found, in words.
 */
const pressedAndLeft = async (p, cause, press) => {
    const { what, stood } = await pressOfTheNote(p, cause, press);
    let at;
    try {
        at = await toThePasskey(p, what);
    } catch (e) {
        throw new Error(`${e.message.split("\n")[0]} | ${stood}`);
    }
    const asked = roundAsked(p, cause.why);
    cause.heldFor(p);
    const way = wayOf(p);
    const prompted = prompts(p).get;
    // LEFT: nothing is typed there. Home's address of the same place is typed, and the transfer is pressed again.
    const note = await refusedWithNote(p, cause);
    const marks = await keyMarks(p.page);
    check(marks.includes(C), `back in Home the tab keeps ${JSON.stringify(marks)} as taken to the passkey, and not ${C}`);
    const unmended = await cause.unmended(p);
    return `the press took the tab to the sign-in page for ${asked.app}, back to ${asked.path}, the cause "${asked.why}", by way of ${way}; it stood at ${at.host.split(".")[0]}${at.pathname} with the passkey asked for ${prompted} time(s), FOR ${C}; LEFT there, its password not typed; ${unmended}; the transfer again: ${note}. ${stood}`;
};
/**
 * ONE PRESS OF HOME'S NOTE, AND THE PERSON GOES THROUGH WITH THE ROUND (`pressOfTheNote`): the passkey's password is
 * typed where it is asked for, the round's address says the cause, it is for the account the dock is entered as, the
 * passkey was used once, and the round ends as it does for `cause` (`cause.end`: what is said, and the way back to
 * Home's own address of the wallet's Send page). No note is over the wallet then, and THE SUPERVISOR FRAME'S NOTE OF
 * THE CAUSE IS GONE: the round took it out, whatever it named. Gives what was found, in words.
 */
const pressedThrough = async (p, cause, press) => {
    const tab = p.page;
    const page = appIn(tab, wallet, root).asPage();
    const { what, stood } = await pressOfTheNote(p, cause, press);
    try {
        await roundFromHome(p, page, p.password, what, cause.ended);
    } catch (e) {
        throw new Error(`${e.message.split("\n")[0]} | the tab is at ${tab.url().slice(0, 200)} | ${stood}`);
    }
    const asked = roundAsked(p, cause.why);
    cause.heldFor(p);
    const way = wayOf(p);
    const did = hopped(p);
    check(did.get === 1 && did.create === 0, `the passkey: ${JSON.stringify(did)}`);
    const end = await cause.end(p, page);
    const note = await homeNote(tab);
    check(!note, `back in Home a note is over the wallet: ${JSON.stringify(note)}`);
    const after = await signInKeeps(tab);
    check(after.notes[cause.note] === undefined, `after the round the supervisor's frame still keeps its note "${cause.note}": ${keepsSaid(after)}`);
    return `the press took the tab to the sign-in page for ${asked.app}, back to ${asked.path}, the cause "${asked.why}", by way of ${way}, FOR ${C}; "${end.told}" [${end.button}]; passkey used ${did.get} time(s)${end.seq === undefined ? "" : `; the vault keeps signing key #${end.seq}`}; back at Home's ${SEND_PLACE} with no note, and the frame's note of the cause gone. ${stood}`;
};

/**
 * WHAT A SIGN-UP THROUGH THE PAGES LEAVES IN THE WALLET (gofractally/psibase#2532): the account's first transaction,
 * signed in the vault's window, accepted the network's token and took the invite's gift. NOTHING WAITS, and the
 * person has nothing to press before they can send. What they see: the wallet's list has ONE row of the network's
 * token, named as the wallet names it, with the gift as the amount that is theirs and no line of something waiting;
 * and that token's own screen shows the gift as the account's own, with no acceptance asked and nothing held for it
 * by `genesis` (Tokens e2e welcome.mjs `giftIsOwn`). The token's number is read from the row. Returns what was
 * seen, of which token.
 *
 * THE LIST IS READ HERE AND JUDGED BY manage-keys-decide.mjs `giftInList`, a function of the reading alone (its
 * three conditions are held without a browser, manage-keys-decide.selftest.mjs). A list is drawn as its answers
 * arrive: it is read until it is as a sign-up leaves it, a minute at most, and what it failed with is the reason
 * for what was read last.
 */
const giftArrived = async (p) => {
    await p.page.goto(`${S}://${wallet}.${root}/`);
    const row = p.page.locator('a[data-testid="token-row"]').filter({ has: p.page.locator('[data-testid="token-name"]', { hasText: new RegExp(`^\\s*${NETWORK_TOKEN}\\s*$`) }) });
    await row.first().waitFor({ timeout: 60000 });
    const words = async (locator) => ((await locator.count()) ? (await locator.first().innerText({ timeout: 2000 })).replace(/\s+/g, " ").trim() : undefined);
    /** The list's rows of the network's token; of the first, the amount that is the person's own and the line of something waiting. */
    const reading = async () => ({ rows: await row.count(), amount: await words(row.first().locator('[data-testid="token-amount"]')), waiting: await words(row.first().locator('[data-testid="token-waiting"]')) });
    let why = "the wallet's list could not be read";
    for (const end = Date.now() + 60000; ; ) {
        // (A row redrawn between two questions answers neither: that reading is left out, and the list is read again.)
        const read = await reading().catch(() => undefined);
        if (read) why = giftInList(read, { token: NETWORK_TOKEN, gift: WELCOME });
        if (!why || Date.now() > end) break;
        await p.page.waitForTimeout(300);
    }
    check(!why, why);
    const psi = (await row.getAttribute("data-token")) ?? "";
    check(/^\d+$/.test(psi), `the row of ${NETWORK_TOKEN} names its token as ${JSON.stringify(psi)}`);
    return `${await giftIsOwn(p.page, { root, psi })} (token ${psi})`;
};

let c;
let d;
let stale;
/** The address the sign-in page sent itself to, to log the account in again, in the first round the dock made (the step that reads it says so). */
let ownRelogin;
/** When that round ended: the tab was back in Home. */
let roundEnded;
await step(a, `${C} is made in a first browser and signed in to in a second with the same passkey; in the SECOND, "Sign out other devices" replaces ${C}'s signing key`, async () => {
    // The first browser signs up at the wallet. (The step is in ITS window from here: what a failure records is of
    // the window the step stands in, signin-lib.mjs `goesOnIn`.)
    c = goesOnIn(await person("C", false));
    await c.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(c.page);
    await signUp(c, C, { host: `${wallet}.${root}` });
    check(c.password, "the passkey's password was not shown");
    const first = await chainKey(c, C);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && xOf(kept[0].id) === xOf(first.key), `the first browser's vault keeps ${JSON.stringify(kept)}`);
    stale = kept[0].id;
    // While its key is the chain's: what the sign-up gave is the account's own, in the wallet, with nothing for the
    // person to press: there is something to send.
    const gift = await giftArrived(c);
    // The second browser: the same passkey, and its password typed. (The step is in its window from here.)
    d = goesOnIn(await person("D", false));
    for (const credential of (await c.cdp.send("WebAuthn.getCredentials", { authenticatorId: c.authenticatorId })).credentials)
        await d.cdp.send("WebAuthn.addCredential", { authenticatorId: d.authenticatorId, credential });
    await d.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(d.page);
    await d.page.fill("#start-name", C);
    await buttonSays(d.page, "Log in");
    await d.page.click("#btn-create");
    await carryOn(d, C, { host: `${wallet}.${root}`, password: c.password });
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    check(String(now.seq) === "1" && xOf(now.key) !== xOf(first.key), `the chain's signing key is ${JSON.stringify(now)}`);
    check(xOf((await vaultKeys(c))[0].id) === xOf(first.key), "the first browser's vault changed by itself");
    return `${gift}; signing key #${now.seq} on the chain; the first browser's vault still keeps #${numberOf(C, stale)}`;
});

await terminalStep(c, `the terminal sign-in page, in the first browser, which still keeps the OLD key: it reads ${C}'s present key from the chain, the passkey is used once, and the PRESENT key is handed over; the vault keeps the present key afterwards`, async () => {
    c.log.length = 0;
    const { arrived, said } = await handOver(c, C, c.password);
    const now = await chainKey(c, C);
    check(arrived.ok && arrived.account === C, `the listener says ${JSON.stringify(arrived)}`);
    check(xOf(arrived.publicKey) === xOf(now.key), "the key handed over is not the account's present signing key");
    check(xOf(arrived.publicKey) !== xOf(stale), "the key handed over is the old one");
    check(prompts(c).get === 1, `the passkey was asked for ${prompts(c).get} times`);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && kept[0].account === C && xOf(kept[0].id) === xOf(now.key), `the vault keeps ${JSON.stringify(kept)}`);
    return `handed over signing key #${now.seq} with one use of the passkey; the vault keeps it; the listener's tab: "${said.slice(0, 60)}"`;
});

await step(c, `the signing key is replaced on the other device again, so that the first browser keeps an old key once more`, async () => {
    // (Done in the second browser's window: the step stands there.)
    goesOnIn(d);
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    const kept = await vaultKeys(c);
    check(String(now.seq) === "2" && kept.length === 1 && xOf(kept[0].id) !== xOf(now.key), `the chain has ${JSON.stringify(now.seq)}; the first browser's vault keeps ${JSON.stringify(kept)}`);
    return `signing key #${now.seq} on the chain; the first browser's vault keeps #${numberOf(C, kept[0].id)}`;
});

await step(c, `in the first browser, NOT signed out, IN HOME: a transfer in the wallet there is not sent; the tab is taken BY ITSELF through ${C}'s passkey, the vault takes the PRESENT key, and they are told why (the key was changed on another device), that the transfer was not sent and that it can be done again; the way back ends at Home's own address of the wallet's Send page`, async (tab) => {
    const signedIn = await sessionSub(c, "home");
    check(signedIn === C, `Home's session in the first browser is ${signedIn ? `${signedIn}'s` : "nobody's"}`);
    const page = await sendFormInHome(c);
    const before = await keyMarks(tab);
    check(!before.includes(C), `before anything was pressed Home's tab keeps ${JSON.stringify(before)} as taken to the passkey`);
    c.log.length = 0;
    c.visited.length = 0;
    await page.click('form button[type="submit"]');
    // The dock takes the tab to the sign-in page, which asks for the account's passkey (and, for this passkey, its
    // password) on the vault's page, and then says what happened.
    await roundFromHome(c, page, c.password, `"Send" was pressed in Home with a replaced key of ${C} in this browser's vault`);
    const asked = roundAsked(c, "no-key");
    // (The address the sign-in page sent itself to, to log the account in again: kept for the step after this one.)
    ownRelogin = reloggedAs(c, C);
    const did = hopped(c);
    check(did.get === 1 && did.create === 0, `the passkey: ${JSON.stringify(did)}`);
    const end = await endOfRound(c, page);
    roundEnded = Date.now();
    // THE TAB KEEPS THAT IT WAS TAKEN FOR THE ACCOUNT: what makes "by itself" once.
    const marks = await keyMarks(tab);
    check(marks.includes(C), `back in Home the tab keeps ${JSON.stringify(marks)} as taken to the passkey, and not ${C}`);
    return `taken by itself to the sign-in page for ${asked.app}, back to ${asked.path}, the cause "${asked.why}"${asked.enter ? `, with a request of the vault's frame of ${asked.enter.length} characters` : ""}; "${end.told}" [${end.button}]; passkey used ${did.get} time(s); the vault keeps signing key #${end.seq}; back at Home's ${SEND_PLACE}; the tab keeps ${JSON.stringify(marks)} as taken`;
});

// `relogin=<name>` IS THE SIGN-IN PAGE'S OWN SENDING (Supervisor ui sign-in/switch-sent.ts `reloginParams`): the page
// sends itself to an address that names the account and carries a value it kept in the tab; the arrival is its own
// where the two are the same, and the note is taken out as it is read. One note, one arrival, and no clock
// (gofractally/psibase#3359: before, the note stood for half a minute for ANY address that named the same app and
// account). So the address typed by hand asks for nothing, EVEN STRAIGHT AFTER THE PAGE'S OWN, and even where it is
// the page's own address again, value and all: the note is gone.
await step(c, `STRAIGHT AFTER THE SIGN-IN PAGE'S OWN \`relogin\`, THE SAME ADDRESS TYPED BY HAND ASKS FOR NOTHING: first the very address the page sent itself to in the round above (the name and the page's own value), then one that names ${C} alone and says "replaced": for each, no passkey is asked for, nothing is said of a key changed or replaced on another device, and the tab ends in Home at the place the address names, with nothing mended and nothing lost`, async (tab) => {
    check(ownRelogin, "the round above left no address of the sign-in page's own to type again");
    const own = new URL(ownRelogin);
    check(spelled(own.searchParams.get("relogin")) === C && /^[0-9a-f]{32}$/.test(own.searchParams.get("relogin_state") ?? ""), `the sign-in page's own address was ${own.search.replace(/relogin_state=[^&]*/, "relogin_state=(its value)").slice(0, 300)}`);
    const byHand = `${SIGN_IN}?${new URLSearchParams({ app: "home", path: SEND_PLACE, relogin: C, why: "replaced" })}`;
    const said = [];
    for (const [what, address] of [
        ["the page's own address again, value and all", own.href],
        [`relogin=${C}&why=replaced, with no value`, byHand],
    ]) {
        // (A person's typing is not an app sending the tab back: `pastTheReturn`.)
        const waited = await pastTheReturn(tab, "home");
        c.log.length = 0;
        c.visited.length = 0;
        // (What the page says is looked at while the tab is on its way: a sentence shown for a moment is still one.)
        let told = "";
        let busy = false;
        const watch = setInterval(() => {
            if (busy) return;
            busy = true;
            void text(tab)
                .then((t) => (/(replaced|changed) on another device/.test(t) ? (told = t) : undefined))
                .finally(() => (busy = false));
        }, 150);
        try {
            await tab.goto(address).catch(() => undefined);
            for (const end = Date.now() + T; ; ) {
                await notKeptApart(tab, what);
                const at = new URL(tab.url());
                if (atHome(tab) && `${at.pathname}${at.search}` === SEND_PLACE) break;
                if (Date.now() > end) throw new Error(`${what}: ${T / 1000} s later the tab is at ${tab.url().slice(0, 200)}: ${(await text(tab)).slice(0, 300)}`);
                await tab.waitForTimeout(150);
            }
        } finally {
            clearInterval(watch);
        }
        check(!told, `${what}: the sign-in page said "${told.replace(/^.*?(.{0,60}(replaced|changed) on another device.{0,80}).*$/, "$1")}"`);
        const did = hopped(c);
        check(did.get === 0 && did.create === 0 && did.hops === 0, `${what}: the passkey: ${JSON.stringify(did)}`);
        said.push(`${what} (typed ${Math.round((Date.now() - roundEnded) / 1000)} s after the page's own round ended${waited ? `, ${waited} ms of them waited` : ""}): by way of ${wayOf(c)}, no passkey, nothing said`);
    }
    const signedIn = await sessionSub(c, "home");
    check(signedIn === C, `Home's session is ${signedIn ? `${signedIn}'s` : "nobody's"}`);
    const marks = await keyMarks(tab);
    check(marks.includes(C), `Home's tab keeps ${JSON.stringify(marks)} as taken to the passkey, and not ${C}`);
    const now = await chainKey(c, C);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && xOf(kept[0].id) === xOf(now.key), `the vault keeps ${JSON.stringify(kept)} with #${now.seq} on the chain`);
    return `${said.join("; ")}; Home is ${C}'s, its tab keeps ${JSON.stringify(marks)} as taken, the vault keeps signing key #${now.seq}`;
});

await step(c, `done again, in Home: the transfer goes through, the passkey is not asked for, and Home lets go that the tab was taken for ${C}`, () => doneAgainInHome(c));

await terminalStep(c, `AFTER: the terminal sign-in page hands over ${C}'s PRESENT signing key`, async () => {
    const { arrived, said } = await handOver(c, C, c.password);
    const now = await chainKey(c, C);
    check(arrived.ok && arrived.account === C, `the listener says ${JSON.stringify(arrived)}`);
    check(xOf(arrived.publicKey) === xOf(now.key), "the key handed over is not the account's signing key");
    return `signing key #${now.seq}; the listener's tab: "${said.slice(0, 60)}"`;
});

// AFTER A ROUND THAT WENT WELL, THE NEXT KEY LOST IN THE SAME TAB IS ASKED FOR BY ITSELF AGAIN; A ROUND THAT WAS LEFT
// BUYS NO SECOND ONE (Home ui key-round.ts; gofractally/psibase#3359). The transfer this device signed let the tab's
// mark for the account go, so the next key that is replaced elsewhere takes the tab by itself once more, IN THE TAB
// THE FIRST ROUND WAS MADE IN: the sign-in page keeps nothing of the dock's rounds (Supervisor ui
// sign-in/key-again.ts, R2). The person LEAVES that round where the passkey is asked for and is back in Home with
// nothing mended. From then on nobody is taken anywhere: the transfer puts Home's note over the wallet, with the
// reason and ONE press, and it is that press, the person's own, that makes the round: whenever it is made, whatever
// the supervisor's frame still keeps of the call that failed, and for the account the dock is entered as. The press
// is walked FOUR times (`PRESSES`): three are left where the passkey is asked for, and each of those brings Home's
// note back; the fourth is gone through with.
await step(c, `the signing key is replaced on the other device a third time: the first browser, which has just signed with its key, keeps an old one again`, async () => {
    // (Done in the second browser's window: the step stands there.)
    goesOnIn(d);
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    const kept = await vaultKeys(c);
    check(String(now.seq) === "3" && kept.length === 1 && xOf(kept[0].id) !== xOf(now.key), `the chain has ${JSON.stringify(now.seq)}; the first browser's vault keeps ${JSON.stringify(kept)}`);
    return `signing key #${now.seq} on the chain; the first browser's vault keeps #${numberOf(C, kept[0].id)}`;
});

await step(c, `in Home, IN THE TAB OF THE ROUND THAT WENT WELL, the transfer takes the tab BY ITSELF once more, as far as ${C}'s passkey, and THE PERSON LEAVES THE ROUND where the passkey's password is asked for, typing Home's address of the same place: nothing is mended, and the tab keeps that it was taken for ${C}`, () =>
    takenAndLeft(c, NO_KEY, `"Send" was pressed in Home, in the tab of a round that went well, with a key of ${C} replaced again,`),
);

await step(c, `the transfer again, in Home: NOBODY IS TAKEN ANYWHERE a second time; Home's note is over the wallet, with the reason and ONE press`, async () => {
    const said = await refusedWithNote(c, NO_KEY);
    return `${said}; the tab stayed at Home's ${SEND_PLACE}; the passkey not asked for; ${await NO_KEY.unmended(c)}`;
});

// THE PRESS, WHENEVER IT IS MADE. Home's note stays up for as long as the person leaves it, and the supervisor's frame
// left a note of its own when the transfer was refused, which the sign-in page takes for new for one minute
// (Supervisor ui vault-locked.ts). The dock's round needs neither that note nor its minute: it says its cause in its
// own address, and the account is the one the sign-in page's record has the dock entered as. NO MINUTE IS WAITED AND
// NO OTHER TAB LOSES A KEY: before a press the walk makes the frame's note what time, or another tab, would have made
// it (`frameNote`, and each step says exactly what is written).
for (const press of [PRESSES.atOnce, PRESSES.late, PRESSES.noNote])
    await step(c, `the note's ONE press, ${press.says}: the tab is taken to ${C}'s passkey, and THE PERSON LEAVES where its password is asked for: nothing is mended, and the transfer again brings Home's note back`, () => pressedAndLeft(c, NO_KEY, press));

await step(c, `the note's ONE press, ${PRESSES.another.says}: the round is made FOR ${C}, the account Home is entered as, and gone through with: ${C}'s passkey, the vault takes the PRESENT key, they are told why and that the transfer was not sent, and the way back ends at Home's own address of the wallet's Send page`, () =>
    pressedThrough(c, NO_KEY, PRESSES.another),
);

await step(c, `done again, in Home, after the note's round: the transfer goes through, the passkey is not asked for, and Home lets go that the tab was taken for ${C}`, () => doneAgainInHome(c));

// WHERE THE VAULT IS LOCKED BY ITS HOLDER (the dock's other cause, `why=locked`). Nothing of a key is replaced: the
// person locks the vault on the vault's own page, in another tab, while Home's page stands. The transfer is not
// sent, and the dock leads as it does for a key that is not there: by itself, once, to the vault's own page, which
// unlocks the vault with the passkey; and there the person leaves.
//
// AFTER THAT ROUND WAS LEFT THE SECOND ASK SPEAKS OF A KEY THAT IS NOT THERE. Every page of the vault forgets, as it
// starts, a signing key kept before the account's present epoch (Vault ui keystore.ts `forgetStaleKeys`), and a
// holder's lock raises that epoch: so the unlock page the first round opened took the key away, by design; the
// vault's frame under Home's page answers "no key" from then on, where it answered "locked"; and the dock's note and
// its road are those of a key that is not there, while the vault's own page says "Locked". What is said is true; a
// person who locked the vault would expect to read "locked". That is a matter of wording, which these steps do not
// decide.
//   HELD: at the second "Send" nobody is taken anywhere; ONE note of Home's is over the wallet, with exactly ONE
//   press; that press leads to a passkey page FOR THE ACCOUNT the dock is entered as, and nowhere else; the passkey is
//   used once; the round ends at Home's own address of the same place; and after it the transfer is sent with no
//   further question.
//   TOLD AS FOUND, each marked `TOLD`, and held by nothing: the note's sentence; which road the press took (the
//   vault's unlock page, or the sign-in page's log-in); and the end screen's sentence, whole.
// No step holds, of a vault its holder locked, the words "This device has no key" or "Your vault is locked" as the
// ones to read there. (The note's press is walked once, at once: the four forms of the press, by what the supervisor
// frame's note is when it is made, are walked above for a key that is not there, and are not repeated here.)
await step(c, `${C}'s VAULT IS LOCKED BY ITS HOLDER, on the vault's own page in another tab, while Home's page stands with the transfer filled in: "Send" is not sent, the tab is taken BY ITSELF to the vault's own page, which asks for ${C}'s passkey to unlock it, and THE PERSON LEAVES where the passkey's password is asked for, typing Home's address of the same place: the vault stays locked, and the tab keeps that it was taken for ${C}`, () =>
    takenAndLeft(c, LOCKED, `"Send" was pressed in Home with ${C}'s vault locked by its holder,`, () => lockedByHolder(c, C)),
);

await step(c, `the transfer again, in Home, after the round that was left with the vault locked: NOBODY IS TAKEN ANYWHERE a second time; ONE note of Home's is over the wallet, with exactly ONE press. What the note says is told as found`, async () => {
    const tab = c.page;
    const page = await sendFormInHome(c);
    c.log.length = 0;
    c.visited.length = 0;
    await page.click('form button[type="submit"]');
    const came = await afterSend(c, page);
    // (Wrong expectations, in turn: the tab taken away a second time; the passkey asked for; and the tab taken to the sign-in
    // page and standing there.)
    hold(`what came of "Send" in Home after the round that was left with the vault locked (${JSON.stringify(came).slice(0, 300)})`, Object.keys(came)[0], "note", "left");
    const note = oneNote(came.note);
    hold(`how often the passkey was asked for at that "Send"`, prompts(c).get, 0, 1);
    // (Read last: the tab was taken nowhere meanwhile, and the note stands. The step after begins by reading it again.)
    const elsewhere = c.visited.filter((u) => new URL(u).host !== `home.${root}`);
    hold(`whether the tab is in Home, and the addresses outside Home it was taken to (it is at ${tab.url().slice(0, 200)})`, { inHome: atHome(tab), elsewhere }, { inHome: true, elsewhere: [] }, { inHome: false, elsewhere: [SIGN_IN] });
    return `the tab stayed at Home's ${SEND_PLACE}; the passkey not asked for; ${await LOCKED.unmended(c)}. ${TOLD}, THE NOTE'S SENTENCE: "${note.said}" [${note.press}]`;
});

await step(c, `that note's ONE press, and the person goes through with it: the tab is taken to a passkey page FOR ${C}, the account Home is entered as, and nowhere else; ${C}'s passkey is used once; and the round ends at Home's own address of the wallet's Send page (by the one button of its end screen, where it shows one), with no note over the wallet. Which road the press took and what the end screen says are told as found`, async () => {
    const tab = c.page;
    const page = appIn(tab, wallet, root).asPage();
    const up = await homeNote(tab);
    // (Wrong expectation: no note is up, as where it had gone with the address typed again.)
    hold(`how many notes of Home's are over the wallet before the press (the tab is at ${tab.url().slice(0, 200)})`, up ? 1 : 0, 1, 0);
    const note = oneNote(up);
    const stood = `BEFORE THE PRESS ${keepsSaid(await signInKeeps(tab))}`;
    c.log.length = 0;
    c.visited.length = 0;
    await tab.click('#note button[data-do="key-round"]');
    const what = `the one press of Home's note, "${note.press}", after a round that was left with the vault locked,`;
    // (The round's end, whichever road it took: the sign-in page's end screen; the vault's own page saying that it is
    // unlocked; or the tab back in Home after the passkey was asked for, with no screen between.)
    try {
        await roundFromHome(c, page, c.password, what, async (at) => (await atEndScreen(at)) || (await atUnlocked(at)) || (atHome(at) && prompts(c).get > 0));
    } catch (e) {
        throw new Error(`${e.message.split("\n")[0]} | the tab is at ${tab.url().slice(0, 200)} | ${stood}`);
    }
    const went = c.visited.map((u) => new URL(u));
    const way = wayOf(c);
    const atSignIn = (u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html";
    const atPasskey = (u) => u.host === `vault.${root}` && u.pathname === "/passkey.html";
    // NOWHERE ELSE: from the press to the round's end the tab was at the sign-in page and at the vault's passkey page.
    const elsewhere = went.filter((u) => !atSignIn(u) && !atPasskey(u) && u.host !== `home.${root}`);
    // (Wrong expectations, in turn: the tab taken to the vault's front page on the way; the round never at a passkey page; the
    // dock's quiet look, which mends nothing; the round made for another account of the network, as a note of the
    // supervisor's frame can name one; and the passkey asked for a second time.)
    hold(`the addresses the press took the tab to that are not the sign-in page's, the vault's passkey page's or Home's (by way of ${way})`, elsewhere.map((u) => u.href.slice(0, 160)), [], [`${S}://vault.${root}/`]);
    hold(`whether the tab was at the sign-in page and at the vault's passkey page on the way (by way of ${way})`, { signIn: went.some(atSignIn), passkey: went.some(atPasskey) }, { signIn: true, passkey: true }, { signIn: true, passkey: false });
    // THE DOCK'S OWN ROUND: for Home, back to the place the tab was at, in the round that mends. (Its cause is told below.)
    const first = went.find(atSignIn);
    const asked = Object.fromEntries(first.searchParams);
    hold(`what the round's address asks of the sign-in page`, { app: asked.app ?? null, path: asked.path ?? null, refresh: asked.refresh ?? null, asked: asked.asked ?? null }, { app: "home", path: SEND_PLACE, refresh: "1", asked: "1" }, { app: "home", path: SEND_PLACE, refresh: null, asked: null });
    // FOR THAT ACCOUNT, whichever road: every account the round's addresses name (the sign-in page logging ONE account
    // in again, `relogin`; the vault's passkey page opened for ONE account, `account`) is the one the dock is entered as.
    const named = [...new Set([...went.filter((u) => atSignIn(u) && u.searchParams.has("relogin")).map((u) => u.searchParams.get("relogin")), ...went.filter((u) => atPasskey(u) && u.searchParams.has("account")).map((u) => u.searchParams.get("account"))].map(spelled))];
    hold(`the accounts the round's addresses name, where the dock is entered as ${C} (by way of ${way})`, named, [C], [A]);
    const did = hopped(c);
    hold(`the passkey in that round: how often asked for, how often made`, { get: did.get, create: did.create }, { get: 1, create: 0 }, { get: 2, create: 0 });
    // WHICH ROAD (told): the sign-in page's log-in, or the vault's own page opened to unlock the vault.
    const relogs = went.some((u) => atSignIn(u) && u.searchParams.has("relogin"));
    const unlocks = went.some((u) => atPasskey(u) && u.searchParams.get("do") === "vault");
    const road = `${relogs ? `the sign-in page's log-in for ${C} (its address says \`relogin\`)` : "no log-in of the sign-in page's"}, and ${unlocks ? "the vault's own page opened to unlock the vault (`do=vault`)" : "no page of the vault's opened to unlock it"}`;
    // THE END SCREEN, read whole (told), and its ONE button, pressed. (Where the tab came back to Home with no screen
    // between, that is what is told.)
    const words = async (selector) => ((await tab.locator(selector).first().innerText({ timeout: 2000 }).catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
    const end = (await atUnlocked(tab))
        ? { at: "the vault's own page", said: `${await words("#title")} | ${await words("#lede")}`, go: "#act" }
        : (await atEndScreen(tab))
          ? { at: "the sign-in page's end screen", said: `${await words("#view-done h2")} | ${await words("#done-detail")}`, go: "#done-go" }
          : undefined;
    let button = "";
    if (end) {
        button = await words(end.go);
        // (Wrong expectation: an end screen with no button to go back by. The button's words are told, not held: `holds` asks
        // only whether it has any.)
        hold(`whether the round's end, on ${end.at}, shows a button with words to go back by (the tab is at ${tab.url().slice(0, 200)}; the button says "${button}")`, button, true, false, (found, expected) => (found !== "") === expected);
        await tab.click(end.go);
    } else offRoad += 1; // (No end screen: told below and not held, so the button's line is not on this run's road.)
    await page.waitForURL((u) => u.host === `${wallet}.${root}` && u.pathname === "/send", { timeout: T });
    const back = new URL(tab.url());
    // (Wrong expectation: the way back ends at Home's front page, the place lost; and Home's note is over the wallet again.)
    hold(`where the way back ended (${back.href.slice(0, 200)})`, { inHome: atHome(tab), place: `${back.pathname}${back.search}` }, { inHome: true, place: SEND_PLACE }, { inHome: true, place: "/" });
    const after = await homeNote(tab);
    hold(`how many notes of Home's are over the wallet, back in Home after the round (${JSON.stringify(after ?? null).slice(0, 200)})`, after ? 1 : 0, 0, 1);
    const ended = end ? `on ${end.at}: "${end.said}" [${button}]` : "NONE: after the passkey the tab came back to Home with no screen between";
    return `the press took the tab to the sign-in page for ${asked.app}, back to ${asked.path}, by way of ${way}, FOR ${C}; passkey used ${did.get} time(s); the tab is back at Home's ${SEND_PLACE} with no note. ${TOLD}, THE ROAD THE PRESS TOOK: the round's address says its cause as "${asked.why}"; it went by ${road}. ${TOLD}, THE END SCREEN'S SENTENCE, ${ended}. ${stood}; AFTER THE ROUND ${keepsSaid(await signInKeeps(tab))}`;
});

await step(c, `done again, in Home, after that round: the transfer goes through with no further question, the passkey is not asked for, and Home lets go that the tab was taken for ${C}`, async () => {
    const done = await doneAgainInHome(c);
    return `${done}; afterwards the vault's own page says "${await vaultSays(c, C)}" of ${C}'s vault`;
});

// AT THE WALLET'S OWN ADDRESS, OUTSIDE HOME, NO DOCK LEADS (gofractally/psibase#2905). A transfer pressed in the
// wallet at its own address, in a browser whose vault keeps a key that was replaced elsewhere, is not sent, and the
// wallet's page is answered in the host's own sentence. Who takes the person to their passkey from there is open: the
// supervisor's host tells only a page the dock carries, and a page at its own address is led by nobody (Supervisor ui
// host/host.ts `sayKeyNeeded`).
//   HELD: the transfer is NOT SENT; the passkey is not asked for, which nobody pressed for; and the vault still keeps
//   the old key.
//   OPEN (`LED_AT_OWN_ADDRESS`, on the walk's list of open checks for that issue): the press leads the person on to
//   their passkey and back. It fails as listed, "led nowhere", and is red the day it holds.
//   TOLD AS FOUND: what the wallet's page says.
// NOTHING IS HELD OF HOW THE WALLET COMES TO BE ENTERED THERE: today it is by the session the browser kept from before
// the key was replaced. Where that session is no longer taken and the wallet's Send page does not come up, the step
// says where the tab is and what it shows, holds that the vault still keeps the old key, and nothing more; the open
// check, whose press cannot be made, is then off the run's list (`openNotReached`).
//
// NOT REACHED BY THIS WALK: THE SIGN-IN PAGE'S OWN ASKING FOR AN APP AT ITS OWN ADDRESS (Supervisor ui
// sign-in/key-again.ts, R3; main.ts `keyAgain`). The page asks for an account's passkey by itself where an app's login
// has to be SIGNED anew and cannot be for want of the key: a person comes to that only once the app holds no session
// of theirs any more (they logged out of the app, or what it kept ran out or is refused), which no step here makes.
// So three things are said as NOT REACHED, each with the unit test that holds it (`NOT_REACHED`, below): the asking
// by itself, once for one key in a tab; the page's own screen where it does not ask, "This device has no key for
// <account>." with the one press "Use your passkey"; and the screen at which it stops for a tab an app sent straight
// back a second time.
/** The wallet's Send page at the wallet's own address. */
const WALLET_SEND = `${S}://${wallet}.${root}/send`;
/**
 * WHAT THIS WALK DOES NOT REACH of the sign-in page's own asking for an app at its own address, each with the unit
 * test that holds it (Supervisor ui src/sign-in: the file, and the test's name). Said at the walk's end.
 */
const NOT_REACHED = [
    `the sign-in page asking for an account's passkey BY ITSELF for an app at its own address, once for one key in a tab (key-again.test.ts, "by itself: asked once for the key, then the page says so; asked again once the key was replaced")`,
    `the sign-in page's own screen where it does not ask by itself, "This device has no key for <account>." with the one press "Use your passkey" (key-again.test.ts, "in the words of the dock's note, naming the account, with ONE press")`,
    `the screen at which the sign-in page stops for a tab an app sent straight back a second time (once-more.test.ts, "here again after that try: the page stops, whatever the vault keeps")`,
];

await step(c, `the signing key is replaced on the other device a fourth time: the first browser keeps an old key again`, async () => {
    // (First in the second browser's window, then in the first's again: the step stands where it acts.)
    goesOnIn(d);
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    const kept = await vaultKeys(c);
    // (Wrong expectation: the first browser's vault keeps the key that is on the chain, as where nothing had been replaced.)
    hold(
        `the number of the signing key on the chain, and the keys the first browser's vault keeps, each as that one or an older one (it keeps ${JSON.stringify(kept)})`,
        { onChain: String(now.seq), kept: kept.map((k) => (xOf(k.id) === xOf(now.key) ? "the present key" : "an older key")) },
        { onChain: "4", kept: ["an older key"] },
        { onChain: "4", kept: ["the present key"] },
    );
    goesOnIn(c);
    return `signing key #${now.seq} on the chain; the first browser's vault keeps #${numberOf(C, kept[0].id)}`;
});

await step(c, `AT THE WALLET'S OWN ADDRESS, outside Home, in the tab of the steps above: a transfer is pressed with a replaced key of ${C} in this browser's vault. IT IS NOT SENT; the passkey is asked for neither as the wallet's page comes up, where nothing was pressed, nor after the press; and the vault still keeps the old key. That the press leads the person on to their passkey and back is the walk's OPEN check (issue 2905); what the wallet's page says is told as found`, async (tab) => {
    await tab.goto(WALLET_SEND).catch(() => undefined);
    // (HOW THE WALLET COMES TO BE ENTERED HERE IS NOT HELD, above: where its Send form does not come up, that is told,
    // and the open check, whose press cannot be made, is off this run's list.)
    const entered = await tab.waitForSelector("#send-to", { timeout: T }).then(
        () => true,
        () => false,
    );
    if (!entered)
        return `TOLD (how the wallet is entered at its own address is not held): the wallet's Send form did not come up there, and NOTHING WAS PRESSED: the tab is at ${tab.url().slice(0, 200)}, having gone by ${wayOf(c)}, and shows "${(await text(tab)).slice(0, 300)}"; the passkey: ${JSON.stringify(hopped(c))}; nothing was typed; ${await NO_KEY.unmended(c)}. ${openNotReached()}`;
    const stood = new URL(tab.url());
    // (Wrong expectations, in turn: the wallet's Send form in Home's frame, where the dock leads; and the passkey asked for as
    // the page came up, on the vault's page, which nobody pressed for.)
    hold(`where the tab is with the wallet's Send form up`, { host: stood.host, path: stood.pathname }, { host: `${wallet}.${root}`, path: "/send" }, { host: `home.${root}`, path: SEND_PLACE });
    const came = hopped(c);
    hold(`the passkey as the wallet's Send page came up at its own address, nothing pressed: how often asked for, how often made, how often the tab was at the vault's passkey page`, { get: came.get, create: came.create, hops: came.hops }, { get: 0, create: 0, hops: 0 }, { get: 1, create: 0, hops: 1 });
    const way = wayOf(c);
    await tab.fill("#send-to", "prod");
    await tab.fill("#send-amount", "1");
    await tab.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: T });
    c.log.length = 0;
    c.visited.length = 0;
    await tab.click('form button[type="submit"]');
    // WHAT COMES OF THE PRESS, looked for 20 s at most: the tab is taken from the wallet (`left`: where to), or the
    // wallet's page goes on to the token's own screen (`sent`), or neither. WHAT THE WALLET'S PAGE SAYS OF IT IS READ AS
    // IT IS SAID (`said`: the words, and how long after the press they were first read): the page says it in a notice
    // that comes and goes (Tokens ui pages/send.tsx), which a look at the end of the 20 s no longer finds.
    let left;
    let sent = false;
    let said;
    const pressed = Date.now();
    for (const end = pressed + 20000; Date.now() < end && !left && !sent; ) {
        const at = new URL(tab.url());
        if (at.host !== `${wallet}.${root}`) left = at;
        else if (at.pathname.startsWith("/token/")) sent = true;
        else {
            const now = await text(tab);
            if (!said && now.includes("Could not send")) said = { words: now.slice(now.indexOf("Could not send")).slice(0, 220), after: Date.now() - pressed };
            await tab.waitForTimeout(200);
        }
    }
    // (Wrong expectation: the transfer sent, with a key that was replaced.)
    hold(`whether the transfer pressed in the wallet at its own address, with a replaced key in this browser's vault, was sent (the tab is at ${tab.url().slice(0, 200)})`, sent ? "sent: the page went on to the token's own screen" : "not sent", "not sent", "sent: the page went on to the token's own screen");
    // LED TO THE PASSKEY AND BROUGHT BACK to this page (gofractally/psibase#2905 decides who leads). It is open: the
    // person is left on the wallet's page. The day the press leads on, this check holds, which is a failure here
    // ("NO LONGER OPEN"), and the round it leads through is walked from then on.
    // (Wrong expectation: a list that says the page went on to another place of the wallet's; and the check as if it held.)
    pressedAtOwnAddress = true;
    heldOpen(LED_AT_OWN_ADDRESS, !!left, `pressed "Send" in the wallet at its own address with a replaced key of ${C} in the vault: led nowhere, the page is still ${new URL(tab.url()).pathname}`, [/: led nowhere, the page is still \/$/]);
    const did = hopped(c);
    // (Wrong expectation: the passkey asked for after the press with the tab still at the wallet, out of the person's sight.)
    hold(`the passkey in the 20 s after "Send", the tab still at the wallet: how often asked for, how often made, how often the tab was at the vault's passkey page`, { get: did.get, create: did.create, hops: did.hops }, { get: 0, create: 0, hops: 0 }, { get: 1, create: 0, hops: 0 });
    const still = (await text(tab)).includes("Could not send");
    return `the wallet's Send page came up at its own address by way of ${way}, with the passkey not asked for; the transfer was NOT SENT, and the passkey was not asked for after the press; ${await NO_KEY.unmended(c)}. TOLD AS FOUND, WHAT THE WALLET'S PAGE SAID OF IT: ${said ? `"${said.words}", first read ${said.after} ms after "Send"; 20 s after the press ${still ? "it still says so" : "it no longer says so"}` : "nothing, in the 20 s after the press"}`;
});

await step(c, `the first browser, which keeps an old key, is signed out: the vault keeps no key of ${C}'s`, async (page) => {
    const now = await chainKey(c, C);
    const before = await vaultKeys(c);
    check(before.length === 1 && xOf(before[0].id) !== xOf(now.key), `the first browser's vault keeps ${JSON.stringify(before)}`);
    await page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await page.click("#btn-forget");
    await welcome(page);
    const left = await vaultKeys(c);
    check(left.length === 0, `after the sign-out the vault still keeps ${JSON.stringify(left)}`);
    return `signing key #${now.seq} on the chain; the vault kept an older one, and keeps none after the sign-out`;
});

// "REMOVE FROM THIS BROWSER", on the sign-in page's accounts screen (Supervisor ui src/sign-in/manage.ts `remove`;
// the rule is src/sign-in/remove-here.ts `removeHere`): the account leaves this browser's list where the plugins
// forgot it, AND ONLY THERE. Forgetting it, the plugins sign it out of its apps and delete the key the vault kept for
// it (Host plugin login src/sign_out.rs `forget_account`), and the key of no other account. The page then says that
// the account is no longer here and what brings it back (src/sign-in/manage-words.ts `removedHere`).
//
// WALKED: two accounts in the browser, ${A} and ${B}, each with one key in the vault; the press for ${A}, whose key
// in the vault is the one the chain has for it now. THAT IS HELD BEFORE THE PRESS, because it is the only case in
// which the key goes (below). ${B} stays; the step after this one signs ${A} in again, and the walk's last step
// signs the browser out.
//
// NOT WALKED, AND WHY:
//   AN ACCOUNT WHOSE KEY IN THE VAULT WAS REPLACED ELSEWHERE. The plugins delete the key that belongs to the account's
//   PRESENT signing key, as the chain has it (Host plugin login src/session.rs `delete_key`), so a replaced key
//   stays in the vault after the press, though the account leaves the list. A later change of the pages mends
//   that; its step belongs here then (the first browser of ${C} above keeps such a key before it is signed out).
//   PLUGINS THAT DO NOT FORGET (an app whose session could not be ended): the account stays listed, nothing of the
//   page's is changed, no key is touched, and the page says "<account> was not removed from this browser: it is
//   still signed in to <app host>." That needs a host that refuses, which a walk does not have: it is with the unit
//   tests (Supervisor ui src/sign-in/remove-here.test.ts; Host plugin login tests/sign_out.rs).
await step(a, `"Remove from this browser", pressed for ${A} on the accounts screen with ${B} listed beside it: the page says that ${A} is no longer on this browser and what brings it back, ${A}'s row is gone, the vault keeps no key of ${A}'s, and it keeps ${B}'s as it was`, async (page) => {
    const now = await chainKey(a, A);
    const before = await vaultKeys(a);
    const [ofA, ofB] = [A, B].map((name) => before.filter((kept) => kept.account === name));
    // (What the step starts from. No key's id is written out: whose each is, and how many.)
    check(before.length === 2 && ofA.length === 1 && ofB.length === 1, `before the press the vault keeps ${before.length} key(s), of: ${before.map((kept) => kept.account).join(", ") || "nobody"}; the step starts from one of ${A} and one of ${B}`);
    check(xOf(ofA[0].id) === xOf(now.key), `before the press the vault's key of ${A} is not the one the chain has for it now (signing key #${now.seq}): this step walks the case where it is`);
    await manage(page, A);
    const listed = await listedAccounts(page);
    check(same(listed, [A, B].sort()), `before the press the accounts screen lists ${JSON.stringify(listed)}`);
    check(!(await visible(page, "#mg-notice")), `before the press the accounts screen already says "${(await page.locator("#mg-notice").innerText().catch(() => "")).trim()}"`);
    // (The press is in the panel of the account that is open, and there is one such press on the screen.)
    const open = (await page.locator("#view-manage .si-panel-title").allInnerTexts()).map((name) => name.trim());
    check(same(open, [A]), `the account open on the accounts screen: ${JSON.stringify(open)}`);
    const press = page.locator('#view-manage button:has-text("Remove from this browser")');
    check((await press.count()) === 1, `the accounts screen has ${await press.count()} presses "Remove from this browser"`);
    await press.scrollIntoViewIfNeeded();
    await press.click({ timeout: T });
    // (Either sentence of the page's ends the wait, removed or not: which it is, is held.)
    const said = await mgNotice(page, "this browser");
    // (Wrong expectation: what the page says where the plugins did not forget the account and no app is found.)
    hold(`what the accounts screen says after "Remove from this browser" was pressed for ${A}`, said, `${A} is no longer on this browser. Signing in again brings it back.`, `${A} was not removed from this browser.`);
    // (Wrong expectation: the list as it stood.)
    hold(`the accounts the accounts screen lists after "Remove from this browser" was pressed for ${A}`, await listedAccounts(page), [B], [A, B].sort());
    const after = await vaultKeys(a);
    // (Wrong expectation: its key still kept.)
    hold(`how many keys of ${A} the vault keeps after "Remove from this browser" was pressed for ${A}`, after.filter((kept) => kept.account === A).length, 0, 1);
    // (Wrong expectation: the other account's key gone with it.)
    hold(
        `the keys of ${B} the vault keeps after "Remove from this browser" was pressed for ${A}: how many, and whether the one it kept before is among them`,
        { keys: after.filter((kept) => kept.account === B).length, theOneKeptBefore: after.some((kept) => kept.account === B && kept.id === ofB[0].id) },
        { keys: 1, theOneKeptBefore: true },
        { keys: 0, theOneKeptBefore: false },
    );
    // (A look, not a check: whose session the app's host has in this browser now.)
    const session = await sessionSub(a).catch(() => "one that could not be read");
    return `"${said}"; ${A}'s key in the vault was the chain's signing key #${now.seq} and is gone, ${B}'s is kept; TOLD AS FOUND: ${app}'s session in this browser is now ${session ?? "nobody's"}`;
});

// ${A} IS SIGNED IN AGAIN, which is what the accounts screen said brings it back (src/sign-in/manage-words.ts
// `removedHere`: "Signing in again brings it back."). It follows the step above, and walks the same pages.
//
// THE ROAD IS THE PAGES' OWN, from the accounts screen a person is left on, each press made where it is drawn: the
// screen's link "Choose an account" (src/sign-in/manage.ts); the accounts' row "Log in to another account", which is
// there for an account that exists and that this browser does not list (src/sign-in/account.ts `showChooser`); the
// first screen's form under that headline (src/sign-in/login-link.ts `logInWords`), ${A}'s name typed in it, and "Log
// in"; then the passkey, on the vault's page. They named the account and proved it is theirs, so the page asks
// nothing more and goes on to the app as ${A} (src/sign-in/main.ts `signIn`).
//
// IN ${A}'S WINDOW (`windowOfA`), where its passkey gives its secret, as everything ${A} does with its passkey.
//
// HELD, each by `hold` with a wrong expectation of its own: whose session the app's host has once the tab is there;
// how often the tab passed the vault's passkey page and the passkey was asked for; the accounts the accounts screen
// then lists; the key of ${A}'s the vault keeps again, and that it is the one the chain has for it now; and ${B}'s
// key, as it was. THE WALK'S LAST STEP THEN STARTS FROM TWO ACCOUNTS' KEYS, as it did before the step above was there.
await step(a, `${A} is signed in again, by the accounts screen's own road ("Choose an account", "Log in to another account", its name, "Log in") and its passkey: ${app} is entered as ${A}, the accounts screen lists ${A} beside ${B} again, and the vault keeps a key of ${A}'s again, the one the chain has for it now, with ${B}'s as it was`, async (page) => {
    const before = await vaultKeys(a);
    // (What the step starts from: one key, ${B}'s. No key's id is written out: whose each is, and how many.)
    check(before.length === 1 && before[0].account === B, `before ${A} is signed in again the vault keeps ${before.length} key(s), of: ${before.map((kept) => kept.account).join(", ") || "nobody"}; the step starts from one, of ${B}`);
    await manage(page, B);
    const listed = await listedAccounts(page);
    check(same(listed, [B]), `before ${A} is signed in again the accounts screen lists ${JSON.stringify(listed)}`);
    /** One press of the road: there is one such thing on the screen, it is shown, and it is in view when it is pressed. */
    const pressTheOne = async (selector, what) => {
        const press = page.locator(selector);
        await press.first().waitFor({ state: "visible", timeout: T });
        check((await press.count()) === 1, `${what}: the screen has ${await press.count()} of them`);
        await press.scrollIntoViewIfNeeded();
        await press.click({ timeout: T });
    };
    await pressTheOne('#view-manage #mg-below button.si-link:has-text("Choose an account")', `the accounts screen's link "Choose an account"`);
    await pressTheOne('#view-account:not([hidden]) #acct-list button[data-login="another"]', `the accounts' row "Log in to another account"`);
    await welcome(page);
    const headline = (await page.locator("#headline").innerText()).trim();
    check(headline === "Log in to another account", `the form ${A}'s name is typed in has the headline "${headline}"`);
    // (Counted from here: the passkey pages passed and the passkey asked for are the sign-in's own.)
    a.log.length = 0;
    a.visited.length = 0;
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    await carryOn(a, A);
    const did = hopped(a);
    // (Wrong expectation: the app still entered as the account that stayed.)
    hold(`whose session ${app}'s host has in this browser, the tab being at ${app} after ${A} was signed in again`, await sessionSub(a), A, B);
    // (Wrong expectation: signed in with the passkey never asked for.)
    hold(`the passkey while ${A} was signed in again: how often the tab passed the vault's passkey page, and how often the passkey was asked for`, { passkeyPages: did.hops, asked: did.get }, { passkeyPages: 1, asked: 1 }, { passkeyPages: 0, asked: 0 });
    await manage(page, A);
    // (Wrong expectation: the list as the step found it.)
    hold(`the accounts the accounts screen lists after ${A} was signed in again`, await listedAccounts(page), [A, B].sort(), [B]);
    const now = await chainKey(a, A);
    const after = await vaultKeys(a);
    const ofA = after.filter((kept) => kept.account === A);
    // (Wrong expectation: no key of its own kept.)
    hold(
        `the keys of ${A} the vault keeps after ${A} was signed in again: how many, and whether one of them is the key the chain has for it now`,
        { keys: ofA.length, theChainsPresentKey: ofA.some((kept) => xOf(kept.id) === xOf(now.key)) },
        { keys: 1, theChainsPresentKey: true },
        { keys: 0, theChainsPresentKey: false },
    );
    // (Wrong expectation: the other account's key gone.)
    hold(
        `the keys of ${B} the vault keeps after ${A} was signed in again: how many, and whether the one it kept before is among them`,
        { keys: after.filter((kept) => kept.account === B).length, theOneKeptBefore: after.some((kept) => kept.account === B && kept.id === before[0].id) },
        { keys: 1, theOneKeptBefore: true },
        { keys: 0, theOneKeptBefore: false },
    );
    return `under "${headline}", with the passkey asked for once on the vault's page; ${app} is entered as ${A}; the accounts screen lists both; the vault keeps ${A}'s signing key #${now.seq} again, and ${B}'s as it was`;
});

// AN APP NAME THAT BEGINS `x-` IS REFUSED BY THE SIGN-IN PAGE (gofractally/psibase#3386; Supervisor ui
// src/sign-in/node-own.ts). Such a name is one of the node's own services (its event socket, its sign-up desk, its
// admin page): it is served at a host of the network as an app is, and no account is entered into one. A sign-in page
// that took `app=x-events` for an app showed the person their accounts and, on one press, posted the account's
// session to that host. So the page says that it is no app, by the host it refuses, and nothing else of it runs
// (src/sign-in/main.ts `showNotAnApp`): no account is shown to press, no log-in is signed, and that host is asked
// nothing. ONE PRESS, "Your accounts", leads to the accounts with no app named.
//
// WALKED: THE NAME THE ADDRESS GIVES (src/sign-in/destination.ts `readDestination`). Nothing is typed into a field:
// the sign-in page's address with `app=x-events&path=/` is typed by hand, in ${A}'s window, where ${A} is signed in
// and the browser lists ${A} and ${B} (the step above left it so): the accounts the page used to show for such a name.
//
// NOT WALKED, each held by the pages' unit tests only:
//   A NAME WHOSE HOST THE NODE REDIRECTS TO ONE OF ITS OWN SERVICES (destination.ts `nodeOwnAnswers`). That needs an
//   account whose host is redirected to an `x-` host, which this walk does not make (src/sign-in/node-own.test.ts).
//   WHAT A TAB KEPT OF A ROUND INTO ONE (src/sign-in/enter.ts `returnsTo`, src/sign-in/last-step.ts). Such a record is
//   a browser's that entered one before the page refused it (src/sign-in/node-own-roads.test.ts).
//
// HELD, each by `hold` with a wrong expectation of its own: what the page says and the presses it shows; that the
// refusal is the one screen shown, with no account to press; that the tab passed no passkey page, the passkey was
// neither asked for nor made, and the tab asked that host nothing; whose session that host and ${app}'s have in this
// browser; and where the one press leads. THE WALK'S LAST STEP STARTS AS IT DID: nothing of an account is changed here.
const NODE_OWN = "x-events";
await step(a, `an app name that begins x- is refused by the sign-in page: its address with app=${NODE_OWN} is typed by hand in the window where ${A} is signed in and the browser lists ${A} and ${B}. The page says that ${NODE_OWN}'s host is not an app the accounts can sign in to, with ONE press and no account to press; no passkey is asked for, that host is asked nothing and has no session; the press leads to the accounts, with no app named`, async (page) => {
    const network = root.replace(/:\d+$/, "");
    // (What the step starts from: both accounts listed, ${app} entered as ${A}, no session at the host named.)
    await manage(page, A);
    const listed = await listedAccounts(page);
    check(same(listed, [A, B].sort()), `before the address is typed the accounts screen lists ${JSON.stringify(listed)}`);
    const entered = await sessionSub(a);
    check(entered === A, `before the address is typed ${app}'s session in this browser is ${entered ?? "nobody's"}`);
    const there = await sessionSub(a, NODE_OWN);
    check(there === undefined, `before the address is typed ${NODE_OWN}'s host has a session in this browser already, ${there}'s`);
    // (Counted from here: the passkey pages passed, the passkey asked for or made, and what this tab asks of that host.)
    a.log.length = 0;
    a.visited.length = 0;
    const askedOfIt = [];
    const note = (request) => {
        const to = new URL(request.url());
        if (to.host === `${NODE_OWN}.${root}`) askedOfIt.push(`${request.method()} ${to.pathname}`);
    };
    page.on("request", note);
    let shown = [];
    let refusal;
    try {
        await page.goto(`${SIGN_IN}?${new URLSearchParams({ app: NODE_OWN, path: "/" })}`).catch(() => undefined);
        // (Any screen the page rests on ends the wait, and so does the tab leaving the page: which it is, is held.)
        for (const end = Date.now() + T; ; ) {
            shown =
                new URL(page.url()).host === `supervisor.${root}`
                    ? await page.evaluate(() => [...document.querySelectorAll(".si-view")].filter((view) => !view.hidden).map((view) => view.id)).catch(() => [])
                    : [`the tab left the sign-in page for ${page.url().slice(0, 120)}`];
            if ((shown.length && !shown.includes("view-working")) || Date.now() > end) break;
            await page.waitForTimeout(150);
        }
        refusal = await page
            .evaluate(() => {
                const seen = (element) => !!element && element.getClientRects().length > 0;
                const words = (element) => (element.innerText ?? "").replace(/\s+/g, " ").trim();
                const said = (id) => (seen(document.getElementById(id)) ? words(document.getElementById(id)) : null);
                return {
                    title: said("refused-title"),
                    detail: said("refused-detail"),
                    presses: [...document.querySelectorAll("#view-refused button")].filter(seen).map(words),
                    accountsToPress: [...document.querySelectorAll("#acct-list button[data-how], #view-manage button.si-acct")].filter(seen).length,
                };
            })
            .catch(() => ({ title: null, detail: null, presses: [], accountsToPress: 0 }));
    } finally {
        page.off("request", note);
    }
    const did = hopped(a);
    // (Wrong expectation: the same screen as the page has it for an app that refused a sign-in, with its two presses.)
    hold(
        `what the sign-in page says of app=${NODE_OWN}, typed by hand with ${A} signed in: its title, its second line, and the presses it shows`,
        { title: refusal.title, detail: refusal.detail, presses: refusal.presses },
        { title: `${NODE_OWN}.${network} is not an app your accounts can sign in to.`, detail: null, presses: ["Your accounts"] },
        { title: `You are signed in as ${A}`, detail: null, presses: ["Try again", "Your accounts"] },
    );
    // (Wrong expectation: the accounts to choose from, as the page showed them for such a name.)
    hold(`the screens the sign-in page shows for app=${NODE_OWN}, and how many accounts it offers to press`, { shown, accountsToPress: refusal.accountsToPress }, { shown: ["view-refused"], accountsToPress: 0 }, { shown: ["view-account"], accountsToPress: 2 });
    // (Wrong expectation: the host asked where it answers from, which is the page's first ask for an app's name.)
    hold(
        `for app=${NODE_OWN}: how often the tab passed the vault's passkey page, how often the passkey was asked for and made, and what the tab asked of ${NODE_OWN}'s host`,
        { passkeyPages: did.hops, asked: did.get, made: did.create, askedOfThatHost: askedOfIt },
        { passkeyPages: 0, asked: 0, made: 0, askedOfThatHost: [] },
        { passkeyPages: 0, asked: 0, made: 0, askedOfThatHost: ["GET /common/rootdomain"] },
    );
    // (Wrong expectation: that host entered as the account, which is what one press did.)
    hold(
        `whose session ${NODE_OWN}'s host and ${app}'s have in this browser after the sign-in page was asked for app=${NODE_OWN}`,
        { [NODE_OWN]: (await sessionSub(a, NODE_OWN)) ?? null, [app]: (await sessionSub(a)) ?? null },
        { [NODE_OWN]: null, [app]: A },
        { [NODE_OWN]: A, [app]: A },
    );
    // THE ONE PRESS. (There is one such press on the screen, it is shown, and it is in view when it is pressed.)
    const press = page.locator('#view-refused button:has-text("Your accounts"):visible');
    check((await press.count()) === 1, `the screen has ${await press.count()} presses "Your accounts" that are shown`);
    await press.scrollIntoViewIfNeeded();
    await press.click({ timeout: T });
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    const at = new URL(page.url());
    // (Wrong expectation: an address that names the same app again, which would end on the refusal again.)
    hold(
        `where the press "Your accounts" leads from the refusal of app=${NODE_OWN}: the step and the app its address names, and the accounts listed there`,
        { step: at.searchParams.get("step"), app: at.searchParams.get("app"), listed: await listedAccounts(page) },
        { step: "manage", app: null, listed: [A, B].sort() },
        { step: "manage", app: NODE_OWN, listed: [A, B].sort() },
    );
    return `"${refusal.title}" [${refusal.presses.join(" | ")}]; no account to press, no passkey, nothing asked of ${NODE_OWN}.${network}, no session there; "Your accounts" leads to the accounts screen, which names no app and lists both`;
});

await step(a, "signing out of the browser removes every key the vault kept for its accounts", async () => {
    const before = await vaultKeys(a);
    check(before.length >= 1, "the vault kept no key before the sign-out");
    await signOutEverywhere(a);
    const left = await vaultKeys(a);
    check(left.length === 0, `the vault still keeps ${JSON.stringify(left)}`);
    return `${before.length} key(s) before, none after`;
});

// (A LAST_STEP beyond the walk's last step ended nothing early: said, so that nobody reads it as having.)
// (And the steps that were not walked are said again here: the count above it is of the steps that were run.)
// (And what the walk does not reach at an app's own address, each line with the unit test that holds it.)
await finish(`accounts: ${A}, ${B}${TERMINAL ? "" : "\nNOT WALKED: 2 steps, which hand a key to a terminal (TERMINAL=0)."}${NOT_REACHED.map((line) => `\nNOT REACHED: ${line}.`).join("")}${lastStep !== undefined && lastStep > passed ? `\nLAST_STEP=${lastStep}: the walk ran ${passed} steps to its last, and LAST_STEP ended nothing early.` : ""}`, true);
