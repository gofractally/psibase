// ONE PRESS SENDS AS A SHARED ACCOUNT, ON A NODE (gofractally/psibase#3031), WALKED AS TWO PEOPLE WOULD: one engine
// a run (ENGINE=chromium|webkit), two people with a browser profile and a passkey each, who enter by the network's
// front page and do everything from Home.
//
// THE RULE: where one person's approval is enough for a shared account, what an app sends while that account is in
// use goes out AS THE ACCOUNT, in one transaction, after ONE press on the dock's own sheet; the account pays.
// Where several must approve, the account's own page asks and the person sends a proposal, which they pay for.
//
// THE CHAIN is the keeper's (chain.mjs: a node with no test flag, its vault unlocked by the admin's passkey, every
// visitor signs in, sign-up open), with the packages of the build that is walked installed.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE and TWO sign up by passkey and are in Home
//   0  THE PLUGINS THE CHAIN SERVES ARE THE BUILD'S (only with PLUGINS=<folder of the four built components:
//      auth_multi.wasm, auth_sig.wasm, transact.wasm, transact_admin.wasm>): each file as ONE's browser is served it
//      has the SHA-256 of the built file. Without PLUGINS the step says what is served and holds nothing
//   2  ONE makes three shared accounts on "New shared account": SOLO (ONE alone, 1 of 1), EITHER (ONE and TWO, the
//      stepper pressed down to "1 of 2") and BOTH (ONE and TWO, "2 of 2"). One transaction each
//   3  TWO accepts both invitations, one press and one transaction each: EITHER needs 1 of 2, BOTH 2 of 2
//   4  SOLO, WHICH NOBODY GAVE FUEL (this chain bills): ONE reads their own fuel on their Resources page, opens
//      Profile, enters SOLO by its row in the account menu (the Profile page is then told SOLO), types a name,
//      "Save". THE DOCK'S OWN SHEET: "As SOLO", "Sent by SOLO", what Approve does, with no word of a proposal or of
//      waiting; what the app asked to send; ONE primary action; nothing pushed and no passkey asked while it is up.
//      ONE press of "Approve": ONE transaction, REFUSED BY THE NODE (the account pays for what is sent as it, and
//      has nothing). THE WINDOW SAYS, in the dock's plain words, "It was not sent: SOLO is out of fuel", with no
//      word of the node's, "Close" and "See SOLO's page" in the window. ONE press of "See SOLO's page": no
//      transaction, the window is gone and the page of SOLO's own sign-in service is in front. (WHAT THAT PAGE
//      SHOWS IS SAID, NOT HELD: the dock opens it with no account in its address, so it asks "Which account?", as it
//      does from the account menu's "Sign-in & security": gofractally/psibase#3067. The walk notes it for as long
//      as it is so.) Nothing was stored: SOLO has no proposal, open or closed
//   5  SOLO WITH FUEL (SET-UP, not walked: the command line's account buys fuel for it, as anybody may for any
//      account): SOLO's Resources page by its icon on the home screen (its fuel, as that page's plugin tells it
//      while SOLO is in use), back on Profile by the network menu's row, a name typed, "Save", the sheet, ONE press
//      of "Approve": ONE TRANSACTION, APPLIED, and by the node's own answer EVERY ACTION OF IT IS SENT BY SOLO and
//      is what the sheet listed, in order. The page says "Saved"; the dock says nothing of a proposal; no passkey
//      prompt. SOLO has no proposal, open or closed: nothing is left waiting. SOLO's fuel went down
//   6  EITHER (1 of 2, fuel bought for it the same way): ONE returns to their own account: THEIR OWN FUEL IS WHAT IT
//      WAS BEFORE THE TWO SENDS AS SOLO. Then the same as 5 in EITHER: one person's approval being enough, the
//      account itself sends after ONE press; TWO's browser pushed nothing and TWO's fuel is what it was
//   7  BOTH (2 of 2, NO FUEL GIVEN): ONE returns (their fuel is still what it was), enters BOTH; the same Save
//      brings up THE ACCOUNT'S OWN PAGE in the dock's window ("BOTH sends by proposal", "2 of its 2 approvers must
//      approve before this is sent", what is to be sent), and the dock's own sheet does not ask as well.
//      "Continue": ONE transaction, APPLIED, SENT BY ONE: the proposal. The Profile page says "Proposed for BOTH —
//      waiting for approval"; the dock's notice says so; the chain has ONE open proposal of BOTH, by ONE, 1 of 2
//      approved
//   8  WHO PAID FOR THE PROPOSAL: ONE returns to their own account: THEIR FUEL WENT DOWN (the person pays for what
//      they propose; BOTH has none, and the send went through). ONE withdraws the proposal (asked of the plugin
//      from ONE's page's own document: no page of this walk offers the press)
//   9  SIGNED IN AGAIN BY THE PASSKEY (till here every key of ONE's was the one their sign-up made): ONE signs out
//      by the account menu's row and signs in again on the same device: Home's "Sign in", the sign-in page's
//      "Log in as ONE", the passkey asked for at the vault's page and nowhere else. Then, in EITHER, the same Save:
//      the sheet, ONE press of "Approve", ONE transaction, applied, every action sent by EITHER, which pays
//  10  SET-DOWN: both sign out by the account menu's own row
//  11  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// WHAT ONLY A NODE SHOWS, AND HOW FAR THIS WALK SHOWS IT (said again in the line of step 5):
//   - that the member's proof is made at all: the account's send carries no key of the account's, only the proof of
//     ONE's own sign-in key, made by the sign-in service's plugin with the host's key store when the shared
//     account's plugin asks it. The node applied the transaction, so the proof was made and holds.
//   - who the sign-in service's plugin is told is signed in during the send: THE PERSON. This is read from the
//     outcome, not seen: that plugin gives a proof only for the account it is told is signed in (its own check,
//     held by its unit tests), and the proof was given for ONE. Nothing a page or the node says tells what a
//     plugin was told.
//
// FUEL IS READ ON THE RESOURCES PAGE'S OWN PLUGIN (the billing app's, asked from that page's own document as its
// hooks ask it): a person's own on the page the account menu's "Fuel" opens; a shared account's on the page its
// home screen's icon opens while the account is in use.
//
// A PRESS IS COUNTED: before each, the transactions the person's browser has pushed and the requests made of their
// passkey are noted, and the step says how many of each the press cost (`costs`). Any other number fails the step.
//
//   [ENGINE=webkit] [STOP=<step number>] [PLUGINS=<folder>] [PICTURES=<folder>] node one-press.mjs
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { ROOT, handOff, originOf, pushAsProducer } from "./chain-lib.mjs";
import {
    ENGINE, T, accountMenu, askPlugin, check, closeBrowser, costs, counted, counts, frameOf, freeName, fromAccountMenu, fromHomeScreen, homeState, hostOf, inView, note, notes, outcomeOf, person, press, reads,
    red, reds, refusedNames, signUp, since, step, tally, toldTo, type, until, words,
} from "./walk-lib.mjs"; // prettier-ignore

const APP = "auth-multi";
const PROFILES = "profiles";
/** The app that says an account's fuel ("Resources"). */
const BILLING = "vserver";
/** What the command line's account pays into an account's fuel: 1,000 PSI, in the token's units (4 decimal places). */
const FUEL = 1000 * 10000;
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const producer = handOff().chain.producer;
const same = (got, want) => JSON.stringify(got) === JSON.stringify(want);
/** People that come back from the chain as a list are compared SORTED: the chain's own order is by account number, not the alphabet's. */
const sorted = (list) => [...list].sort();
const text = async (scope, selector) => words(await scope.locator(selector).first().innerText());
const picture = async (p, name) => {
    if (!process.env.PICTURES) return;
    fs.mkdirSync(process.env.PICTURES, { recursive: true });
    await p.page.screenshot({ path: path.join(process.env.PICTURES, `${ENGINE}-${p.view}-${p.label}-${name}.png`) }).catch(() => {});
};

// ------------------------------------------------------------------ fuel
/**
 * THE FUEL THE RESOURCES PAGE IN `frame` IS TOLD by the billing app's own plugin (asked from the page's own
 * document): what the account in use there has to spend, in the smallest unit of the network's token.
 * `told: false`, with the plugin's words, where it is not told.
 */
const fuelOn = async (frame) => {
    const read = await askPlugin(frame, "fuel", {});
    if (read.ok && read.value?.enabled === true && /^\d+$/.test(String(read.value.balance ?? ""))) return { told: true, units: BigInt(read.value.balance) };
    return { told: false, why: words(read.ok ? `the plugin answered ${JSON.stringify(read.value)}` : read.error).slice(0, 200) };
};
const fuelWords = (fuel) => (fuel.told ? `${fuel.units}` : `not told ("${fuel.why}")`);
/** A PERSON'S OWN FUEL, read as a person finds it: the account menu's one row "Fuel" opens their Resources page. */
const ownFuel = async (p, name) => {
    const frame = await fromAccountMenu(p, "#me-fuel", BILLING, 'the account menu: "Fuel"');
    check((await toldTo(frame)) === name, `${name}'s Resources page is told ${await toldTo(frame)}`);
    const fuel = await fuelOn(frame);
    check(fuel.told, `${name}'s own fuel is not told on their own Resources page: ${fuel.why}`);
    return fuel.units;
};
/**
 * THE RESOURCES PAGE OF THE SHARED ACCOUNT IN USE, opened as a person opens an app there: its icon on Home's home
 * screen. Its frame, once it is told `account`.
 */
const resourcesAs = async (p, account) => {
    const frame = await fromHomeScreen(p, BILLING, `the home screen: Resources, in use as ${account}`);
    await until(`the Resources page told ${account}`, async () => ((await toldTo(frame)) === account ? true : undefined));
    return frame;
};
/** The fuel of the shared account in use, as its own Resources page (`meter`) is told it now. */
const fuelOfRole = async (meter, account) => {
    const fuel = await fuelOn(meter);
    check(fuel.told, `the fuel of ${account} is not told on its Resources page while it is in use: ${fuel.why}`);
    return fuel.units;
};
/** SET-UP, NOT WALKED: the command line's account buys fuel for `account` out of its own PSI (./shared-account.mjs, 5f). */
const buyFuel = async (account) => {
    const token = await reads("genesis", "get_token", {});
    check(Number.isInteger(token), `this chain names no token to buy fuel with (genesis::get_token: ${JSON.stringify(token)})`);
    const held = await reads("tokens", "getBalance", { token_id: token, account: producer });
    check(Number(held?.value ?? held) >= FUEL, `${producer} holds too little of token ${token} to buy fuel (tokens::getBalance: ${JSON.stringify(held)})`);
    const bought = await pushAsProducer([{ sender: producer, service: "tokens", method: "transfer", data: { token_id: token, from: { trustee: producer, beneficiary: producer, kind: 0, tag: "0" }, to: { trustee: BILLING, beneficiary: account, kind: 31, tag: "0" }, amount: { value: FUEL }, memo: "fuel for the walk", data: "", flags: 0, terms: 0 } }]); // prettier-ignore
    check(bought.code === 0, `${producer} could not buy fuel for ${account}: ${words(bought.said).slice(-300)}`);
    return `${producer} paid ${FUEL / 10000} PSI into the fuel of ${account}, in one transaction of its own from the command line`;
};

// ------------------------------------------------------------------ the chain, asked beside the pages
/**
 * WHAT A PUSHED TRANSACTION WAS, BY THE NODE'S OWN ANSWER TO THE PUSH: each action of the transaction, who sent it
 * and what it is. The trace's one root is the transaction service running the whole (sender "", no method); what
 * it ran is directly under it: its own calls of other services (their sender is the transaction service: the
 * checks of who may send, the billing) and THE TRANSACTION'S ACTIONS, each with the sender the transaction names.
 * Null: the answer has no such trace.
 */
const actionsOf = (push) => {
    try {
        const traces = JSON.parse(push.text)?.trace?.actionTraces;
        if (!Array.isArray(traces) || traces.length !== 1 || traces[0].action?.sender !== "" || traces[0].action?.service !== "transact") return null;
        return traces[0].innerTraces
            .map((t) => t.inner?.ActionTrace?.action)
            .filter((action) => action && action.sender !== "transact")
            .map((action) => ({ sender: action.sender, line: `${action.service} · ${action.method}` }));
    } catch {
        return null;
    }
};
/** Why the node refused a push, in the node's own words (its answer's `error`, of the trace where it has one). */
const refusalOf = (push) => {
    try {
        const said = JSON.parse(push.text);
        return words(String(said.trace?.error ?? said.error ?? said.refusal ?? push.text));
    } catch {
        return words(push.text);
    }
};
/** The account's record as the chain answers the person of `frame`. */
const recordOf = async (frame, account) => {
    const read = await askPlugin(frame, "record", { account });
    check(read.ok && read.value, `the record of ${account} could not be read: ${JSON.stringify(read).slice(0, 300)}`);
    return { members: sorted(read.value.members.map((m) => `${m.account}:${m.level}`)), invited: sorted((read.value.invited ?? []).map((i) => i.account)), needed: Number(read.value.approvals_needed), approvers: Number(read.value.approvers) };
};
/** What waits and what ended at `account`, as the chain answers the person of `frame` (a page of the shared accounts' app). */
const proposalsOf = async (frame, account) => {
    const open = await askPlugin(frame, "proposals_of", { account });
    check(open.ok, `the proposals of ${account} could not be read: ${open.error}`);
    const closed = await askPlugin(frame, "history", { account });
    check(closed.ok, `the history of ${account} could not be read: ${closed.error}`);
    return { open: open.value, closed: closed.value };
};

// ------------------------------------------------------------------ "New shared account"
/** Home's account menu, "＋ New shared account": the page under the dock, with its form or (one was just made there) what it made. */
const openNew = async (p) => {
    await accountMenu(p);
    await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
    const frame = await until('"New shared account" under the dock', async () => {
        const at = frameOf(p.page, APP);
        return at && new URL(at.url()).pathname === "/new.html" ? at : undefined;
    });
    await frame.locator("#new-shared #handle, #created, #shared").first().waitFor({ state: "visible", timeout: T });
    return frame;
};
/** ONE shared account made on that page: (after another, the page's own "＋ New shared account" first) named, `others` added, the stepper pressed down to `needed`, "Create shared account". */
const make = async (p, frame, name, others, needed) => {
    if (await frame.locator("#created #another").isVisible()) await press(p, p.page, frame, "#another", 'Shared account created: "＋ New shared account"');
    // (The field of the account's name: MultiAuth ui/new/src/quiet.ts `CALLED_WORDS`.)
    await frame.locator("#new-shared #handle").waitFor({ state: "visible", timeout: T });
    await press(p, p.page, frame, "#handle", "New shared account: the name");
    await p.page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
    await p.page.keyboard.type(name, { delay: 10 });
    check((await frame.locator("#handle").inputValue()) === name, `the field holds "${await frame.locator("#handle").inputValue()}"`);
    for (const other of others) {
        if (await frame.locator(`#people [data-person="${other}"]`).count()) continue;
        await type(p, p.page, frame, "#add-person", other, "New shared account: add a person");
        await press(p, p.page, frame, "#add", "New shared account: Add");
        await frame.locator(`#people [data-person="${other}"]`).waitFor({ state: "visible", timeout: T });
    }
    const asks = () => frame.locator("#needed-count").getAttribute("data-needed").then(Number);
    for (let now = await asks(); now > needed; now = await asks()) {
        await press(p, p.page, frame, "#fewer", 'New shared account: "Fewer approvals"');
        await until("the count one lower", async () => (await asks()) === now - 1);
    }
    const asked = await text(frame, "#needed-count");
    check(asked === `${needed} of ${others.length + 1}`, `the page asks for "${asked}", not "${needed} of ${others.length + 1}"`);
    const before = counted(p);
    await press(p, p.page, frame, "#create", "New shared account: Create shared account");
    await frame.locator(`#created-row[data-account="${name}"]`).waitFor({ state: "visible", timeout: T });
    await frame.locator(`#shared [data-group="${name}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
    return { asked, cost: await costs(p, before, { pushes: 1 }, `Create shared account (${name})`) };
};

// ------------------------------------------------------------------ in a shared account
/**
 * As the person, the account menu's "Profile" (so that Profile is the app in front), then the menu's row of
 * `account`: Home is in use as it, AND THE PAGE IN FRONT HAS COME BACK AS THE ACCOUNT. That is when the switch is
 * over as a person sees it, and nothing is pressed before: Home brings the app that was in front back once its
 * host knows the account, also over a press of the network menu's "Home" made in between (seen in Playwright's
 * WebKit after a fresh sign-in, where the switch takes longest).
 */
const enter = async (p, name, account) => {
    const asPerson = await fromAccountMenu(p, `[data-open="${PROFILES}"]`, PROFILES, 'the account menu: "Profile"');
    await until(`the Profile page told ${name}`, async () => ((await toldTo(asPerson)) === name ? true : undefined));
    const menu = await accountMenu(p);
    await press(p, p.page, p.page, menu.locator(`[data-role-enter="${account}"]`), `the account menu: the row of ${account}`);
    await until(`Home in use as ${account}`, async () => ((await homeState(p.page)).role?.account === account ? true : undefined));
    await until(`the Profile page in front again, told ${account}`, async () => {
        const at = (await homeState(p.page)).active === PROFILES ? frameOf(p.page, PROFILES) : undefined;
        return at && (await toldTo(at)) === account ? true : undefined;
    });
};
/** The account menu's "← Return to @person": Home is the person's again. */
const leave = async (p, name) => {
    const menu = await accountMenu(p);
    await press(p, p.page, p.page, menu.locator("#role-return"), "the account menu: Return");
    await until(`Home in use as ${name}`, async () => {
        const st = await homeState(p.page);
        return st.role === null && st.account === name ? true : undefined;
    });
};
/** The Profile page under the dock with its form ready, told `account` by the network's own library; brought to the front by the network menu's row where another app is. */
const profileAs = async (p, account) => {
    if ((await homeState(p.page)).active !== PROFILES) {
        if (!(await p.page.locator("#panel-net.open").count())) await press(p, p.page, p.page, "#net", "Home's bar: the network's button");
        await p.page.waitForSelector("#panel-net.open", { timeout: T });
        await press(p, p.page, p.page, `#panel-net.open [data-open="${PROFILES}"]:visible`, 'the network\'s panel: the open app "Profile"');
    }
    const frame = await until(`the Profile page under the dock, told ${account}`, async () => {
        const at = (await homeState(p.page)).active === PROFILES ? frameOf(p.page, PROFILES) : undefined;
        if (!at || new URL(at.url()).pathname !== "/") return undefined;
        if (!(await at.locator("#display-name:not([disabled])").isVisible().catch(() => false))) return undefined;
        return (await toldTo(at)) === account ? at : undefined;
    });
    const says = words(await p.page.locator("body").innerText());
    check(!/Can't confirm/.test(says), `the dock says "${/Can't confirm.{0,40}/.exec(says)?.[0]}" with ${account} in use`);
    return frame;
};
/** A name typed over the Profile form's, and "Save" pressed. What was counted before the press. */
const save = async (p, frame, name) => {
    await press(p, p.page, frame, "#display-name", "Profile: the display name");
    await p.page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
    await p.page.keyboard.type(name, { delay: 10 });
    check((await frame.locator("#display-name").inputValue()) === name, `the field holds "${await frame.locator("#display-name").inputValue()}"`);
    await until("Save can be pressed", async () => !(await frame.locator("#save").isDisabled()));
    const before = counted(p);
    await press(p, p.page, frame, "#save", "Profile: Save");
    return before;
};
/** What the Profile page says became of the save, once it says `wanted` (the page says "Saving…" first); what it says instead where it does not come to that. */
const saidOfSave = (frame, wanted) => {
    const says = () => text(frame, "#save-status").catch(() => "");
    return until(`the Profile page saying "${wanted}"`, async () => ((await says()) === wanted ? wanted : undefined), 30000).catch(async () => (await says()) || "(nothing)");
};
/** THE DOCK'S WINDOW over a send in a shared account, as a person reads it. `up`: it is there. */
const windowOf = (p) =>
    p.page.evaluate(() => {
        const root = document.getElementById("ask-role");
        const shown = (el) => !!el && el.checkVisibility();
        const said = (id) => (shown(document.getElementById(id)) ? (document.getElementById(id).textContent ?? "").replace(/\s+/g, " ").trim() : null);
        return {
            up: !!document.getElementById("ask-strip"),
            refused: root?.dataset.outcome === "refused",
            title: said("ask-app"),
            why: said("ask-why"),
            sender: said("ask-approve-sender"),
            says: said("ask-approve-says"),
            lines: [...document.querySelectorAll("#ask-approve-list .what")].filter(shown).map((x) => x.textContent ?? ""),
            quoted: said("ask-said"),
            buttons: [...(root?.querySelectorAll("button") ?? [])].filter(shown).map((b) => ({ id: b.id, text: (b.textContent ?? "").trim(), quiet: b.classList.contains("quiet") })),
            layer: document.getElementById("ask-layer")?.dataset.service ?? null,
            signed: window.__home?.roleSigned?.length ?? null,
        };
    });
/**
 * THE DOCK'S OWN SHEET for a send as `account` itself, read and held: whose send, who sends, what "Approve" does with
 * no word of a proposal, what the app asked for, ONE primary action, both buttons in the window, and that nothing
 * was pushed and no passkey asked while it is up.
 */
const sheetFor = async (p, account, before) => {
    await p.page.locator("#ask-role-approve").waitFor({ state: "visible", timeout: T });
    const up = await windowOf(p);
    check(up.title === `As ${account}` && up.sender === `Sent by ${account}`, `the sheet says "${up.title}", "${up.sender}"`);
    check(up.says === "Approve signs the actions below on this device.", `the sheet says of Approve: "${up.says}"`);
    check(!/propos|wait/i.test(`${up.title} ${up.sender} ${up.says}`), `the sheet speaks of a proposal or of waiting: "${up.title} / ${up.sender} / ${up.says}"`);
    check(up.lines.length > 0 && up.lines.every((line) => line.startsWith(`${PROFILES} · `)), `the sheet lists ${JSON.stringify(up.lines)}`);
    check(up.layer === null, `a page of ${up.layer} is up in the window as well as the dock's sheet`);
    const primaries = up.buttons.filter((b) => !b.quiet).map((b) => b.id);
    check(same(primaries, ["ask-role-approve"]), `the sheet's primary actions are ${JSON.stringify(primaries)}, not "Approve" alone`);
    check(same(up.buttons.map((b) => b.text), ["Approve", "Cancel"]), `the sheet's buttons are ${JSON.stringify(up.buttons.map((b) => b.text))}`); // prettier-ignore
    await inView(p.page, p.page.locator("#ask-role-approve"), "Approve");
    await inView(p.page, p.page.locator("#ask-role-close"), "Cancel");
    const cost = await costs(p, before, { pushes: 0 }, "Save, with the sheet up");
    return { ...up, cost };
};
/** The window gone (sent), or saying that it was not. */
const afterApprove = (p) =>
    until("the dock's window closed, or saying it was not sent", async () => {
        const now = await windowOf(p);
        return !now.up || now.refused ? now : undefined;
    }, 120000); // prettier-ignore
/**
 * ONE SAVE AS `account`, WHICH IS IN USE, WHICH ONE PERSON'S APPROVAL IS ENOUGH FOR, AND WHICH HAS FUEL: its fuel
 * (as its own Resources page is told it), the sheet, ONE press of "Approve", ONE transaction that the node applied
 * and whose every action `account` sent; the page says "Saved"; no proposal is said, none is stored; the
 * account's fuel went down. `reader`: a page of the shared accounts' app whose person is a member (for what waits).
 */
const sendsInOnePress = async (p, account, typed, reader) => {
    const meter = await resourcesAs(p, account);
    const its = await fuelOfRole(meter, account);
    const frame = await profileAs(p, account);
    const before = await save(p, frame, typed);
    const sheet = await sheetFor(p, account, before);
    await picture(p, `sheet-${account}`);
    const pressed = counted(p);
    await press(p, p.page, p.page, "#ask-role-approve", "the dock's sheet: Approve");
    const at = Date.now();
    const after = await afterApprove(p);
    const gone = ((Date.now() - at) / 1000).toFixed(1);
    await Promise.all(since(p, pressed).pushes.map((x) => x.read));
    check(!after.up, `after Approve the window says "${after.title}" (${since(p, pressed).pushes.map((x) => `${outcomeOf(x)} ${words(x.text).slice(0, 200)}`).join(" | ")})`);
    const cost = await costs(p, pressed, { pushes: 1 }, "Approve");
    const sent = actionsOf(since(p, pressed).pushes[0]);
    check(sent, `the node's answer to the push has no trace: ${words(since(p, pressed).pushes[0].text).slice(0, 300)}`);
    check(sent.every((a) => a.sender === account), `not every action of the one transaction was sent by ${account}: ${JSON.stringify(sent)}`);
    check(same(sent.map((a) => a.line.toLowerCase()), sheet.lines.map((line) => line.toLowerCase())), `what was sent (${JSON.stringify(sent.map((a) => a.line))}) is not what the sheet listed (${JSON.stringify(sheet.lines)})`); // prettier-ignore
    const status = await saidOfSave(frame, "Saved");
    const saved = ((Date.now() - at) / 1000).toFixed(1);
    check(status === "Saved", `the Profile page says "${status}"`);
    // (What a failure would say is read only where there is something to read: a locator of nothing waits its whole time.)
    const noticed = await p.page.locator("#role-note").count();
    check(noticed === 0, `the dock gives a notice after a send as the account itself: "${noticed ? words(await p.page.locator("#role-note").first().innerText()) : ""}"`);
    check((await windowOf(p)).signed === sheet.signed + 1, "the dock does not count one more send signed in a shared account");
    const waits = await proposalsOf(reader, account);
    check(waits.open.length === 0 && waits.closed.length === 0, `${account} has proposals after its own send: open ${JSON.stringify(waits.open).slice(0, 200)}, closed ${JSON.stringify(waits.closed).slice(0, 200)}`);
    const itsAfter = await fuelOfRole(meter, account);
    check(itsAfter < its, `the fuel of ${account} did not go down over its own send: ${its} before, ${itsAfter} after`);
    await picture(p, `sent-${account}`);
    return `fuel of ${account}: ${its} before; the sheet: "${sheet.title}", "${sheet.sender}", "${sheet.says}", lists ${JSON.stringify(sheet.lines)}, one primary action; with it up: ${sheet.cost}; ONE press of Approve: ${cost}, the window gone ${gone} s after the press; the node's answer: ${JSON.stringify(sent.map((a) => `${a.sender} > ${a.line}`))}; the page: "${status}" ${saved} s after the press; no notice of a proposal; ${account} has no proposal, open or closed; fuel of ${account} after: ${itsAfter}`;
};

let one, two;
try {
    const ONE = freeName("o1"), TWO = freeName("o2"), SOLO = freeName("sa"), EITHER = freeName("sb"), BOTH = freeName("sc"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} and ${TWO}; shared accounts ${SOLO} (1 of 1), ${EITHER} (1 of 2), ${BOTH} (2 of 2) at https://home.${ROOT}`);
    one = await person("one", { width: 1280, height: 800 });
    two = await person("two", { width: 1280, height: 800 });
    /** ONE's and TWO's page of "New shared account". */
    let page1, page2;
    /** ONE's own fuel, as last read on their own Resources page. */
    let mine;
    /** The proposal step 7 leaves open, for the set-down. */
    let left;

    await step(one, `1a. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));
    await step(two, `1b. ${TWO} signs up by passkey, in a browser of their own`, () => signUp(two, TWO));

    await step(one, `0. the four plugins the chain serves ${ONE}'s browser${process.env.PLUGINS ? " are the build's, by their SHA-256" : " (PLUGINS is not set: said, not held)"}`, async () => {
        const files = [[APP, "/plugin.wasm", "auth_multi.wasm"], ["auth-sig", "/plugin.wasm", "auth_sig.wasm"], ["transact", "/plugin.wasm", "transact.wasm"], ["transact", "/admin.wasm", "transact_admin.wasm"]]; // prettier-ignore
        // (Asked from the network's own host page in ONE's window, as that page downloads a plugin: with the session
        // it holds in its own storage, which stays there. Only each answer's status and SHA-256 come out.)
        const host = one.page.frames().find((f) => f.url().startsWith(`${originOf("supervisor")}/`));
        check(host, "no page of the network's host is in the window");
        const served = await host.evaluate(async (urls) => {
            let session;
            try {
                session = JSON.parse(localStorage.getItem("psibase.guest-session.v1") ?? "null")?.token;
            } catch {
                /* asked without one */
            }
            const out = [];
            for (const url of urls) {
                const r = await fetch(url, session ? { headers: { Authorization: `Bearer ${session}` } } : {});
                const hash = await crypto.subtle.digest("SHA-256", await r.arrayBuffer());
                out.push({ status: r.status, sha256: [...new Uint8Array(hash)].map((x) => x.toString(16).padStart(2, "0")).join("") });
            }
            return out;
        }, files.map(([app, at]) => `${originOf(app)}${at}`)); // prettier-ignore
        const said = [];
        files.forEach(([app, at, built], i) => {
            check(served[i].status === 200, `${app}${at} is answered ${served[i].status}`);
            if (process.env.PLUGINS) {
                const want = createHash("sha256").update(fs.readFileSync(path.join(process.env.PLUGINS, built))).digest("hex");
                check(served[i].sha256 === want, `${app}${at} as served is ${served[i].sha256}; the built ${built} is ${want}`);
            }
            said.push(`${app}${at} ${served[i].sha256.slice(0, 12)}`);
        });
        return said.join(", ");
    });

    if (stopAt >= 2)
        await step(one, `2. ${ONE} makes ${SOLO} (alone: 1 of 1), ${EITHER} (with ${TWO}, the stepper pressed to "1 of 2") and ${BOTH} (with ${TWO}, "2 of 2"): one transaction each`, async () => {
            page1 = await openNew(one);
            const solo = await make(one, page1, SOLO, [], 1);
            check(same(await recordOf(page1, SOLO), { members: [`${ONE}:approve`], invited: [], needed: 1, approvers: 1 }), `the record of ${SOLO}: ${JSON.stringify(await recordOf(page1, SOLO))}`);
            const either = await make(one, page1, EITHER, [TWO], 1);
            const both = await make(one, page1, BOTH, [TWO], 2);
            await picture(one, "2-made");
            return `${SOLO}: asked "${solo.asked}", ${solo.cost}; ${EITHER}: asked "${either.asked}", ${either.cost}; ${BOTH}: asked "${both.asked}", ${both.cost}`;
        });

    if (stopAt >= 3)
        await step(two, `3. ${TWO} accepts both invitations, ONE press and one transaction each: ${EITHER} needs 1 of 2, ${BOTH} needs 2 of 2`, async () => {
            page2 = await openNew(two);
            const said = [];
            for (const account of [EITHER, BOTH]) {
                const invite = page2.locator(`#invites [data-invite="${account}"]`);
                await invite.waitFor({ state: "visible", timeout: T });
                const before = counted(two);
                await press(two, two.page, page2, invite.locator(`button[aria-label="Accept @${account}"]`), `Invitations: Accept @${account}`);
                await page2.locator(`#shared [data-group="${account}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
                await until(`the invitation of ${account} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
                said.push(`${account}: ${await costs(two, before, { pushes: 1 }, `Accept @${account}`)}`);
            }
            const either = await recordOf(page2, EITHER), both = await recordOf(page2, BOTH); // prettier-ignore
            check(same(either, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 1, approvers: 2 }), `the record of ${EITHER}: ${JSON.stringify(either)}`);
            check(same(both, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 2, approvers: 2 }), `the record of ${BOTH}: ${JSON.stringify(both)}`);
            return `${said.join("; ")}; the records: ${EITHER} needs ${either.needed} of ${either.approvers}, ${BOTH} needs ${both.needed} of ${both.approvers}`;
        });

    if (stopAt >= 4)
        await step(one, `4. ${SOLO} (1 of 1) WAS GIVEN NO FUEL: ${ONE} reads their own fuel, opens Profile, enters ${SOLO} by its row, "Save": the dock's sheet; ONE press of "Approve": one transaction, refused by the node; the window says in plain words that it was not sent because ${SOLO} is out of fuel, with "See ${SOLO}'s page"; ONE press of that: no transaction, the page of ${SOLO}'s sign-in service in front; nothing was stored`, async () => {
            const bills = await reads(BILLING, "is_billing_enabled", {});
            check(bills === true, `this chain does not bill (vserver::is_billing_enabled: ${JSON.stringify(bills)}): no send is refused for want of fuel on it`);
            mine = await ownFuel(one, ONE);
            await enter(one, ONE, SOLO);
            const frame = await profileAs(one, SOLO);
            const before = await save(one, frame, `Team ${SOLO}`);
            const sheet = await sheetFor(one, SOLO, before);
            await picture(one, "4-sheet");
            const pressed = counted(one);
            await press(one, one.page, one.page, "#ask-role-approve", "the dock's sheet: Approve");
            const after = await afterApprove(one);
            const cost = await costs(one, pressed, { pushes: 1, refused: 1 }, "Approve");
            await Promise.all(since(one, pressed).pushes.map((x) => x.read));
            const node = refusalOf(since(one, pressed).pushes[0]);
            check(node.includes(`${SOLO} has insufficient resource balance`), `the node refused it for another reason than ${SOLO}'s fuel: ${node.slice(0, 400)}`);
            await picture(one, "4-not-sent");
            // WHAT THE SCREEN READS: the dock's plain line, nothing of the node's; no reason quoted; the two ways on, both in the window.
            check(after.up && after.refused, "after the refused send the window is gone: nothing says it was not sent");
            check(after.title === `It was not sent: ${SOLO} is out of fuel`, `the window's title is "${after.title}"`);
            const read = words(await one.page.locator("#ask").innerText());
            check(!/insufficient|resource balance|transact|roles:|plugin/i.test(read), `the window has words of the node or the host: "${read}"`);
            check(after.quoted === null, `the window quotes a reason: "${after.quoted}"`);
            check(same(after.buttons, [{ id: "ask-role-close", text: "Close", quiet: false }, { id: "ask-role-page", text: `See ${SOLO}'s page`, quiet: true }]), `the window offers ${JSON.stringify(after.buttons)}`); // prettier-ignore
            await inView(one.page, one.page.locator("#ask-role-close"), "Close");
            await inView(one.page, one.page.locator("#ask-role-page"), `See ${SOLO}'s page`);
            check(after.signed === sheet.signed, "the dock counts a send signed in a shared account though the node refused it");
            // THE WAY TO THE ACCOUNT'S PAGE: one press, no transaction; its own page at its sign-in service, told the person.
            const going = counted(one);
            await press(one, one.page, one.page, "#ask-role-page", `the window: See ${SOLO}'s page`);
            const own = await until(`the page of ${SOLO}'s own sign-in service in front, and drawn`, async () => {
                const at = (await homeState(one.page)).active === APP ? frameOf(one.page, APP) : undefined;
                return at && new URL(at.url()).pathname === "/" && (await at.locator("#page").count()) && !(await at.locator("#starting").count()) ? at : undefined;
            });
            const wentCost = await costs(one, going, { pushes: 0 }, `See ${SOLO}'s page`);
            check(!(await windowOf(one)).up, "the window stays up over the account's page");
            check((await toldTo(own)) === ONE, `${SOLO}'s own page is told ${await toldTo(own)}`);
            // WHICH ACCOUNT THE PAGE SHOWS is the address's (`#/<account>/…`), and the dock gives it none
            // (gofractally/psibase#3067): said as it is found, not held.
            const shows = { address: decodeURIComponent(new URL(own.url()).hash), reads: words(await own.locator("#page").innerText()).slice(0, 160) };
            if (!shows.address.startsWith(`#/${SOLO}`)) note(one.tag, `"SEE ${SOLO}'S PAGE" DOES NOT ARRIVE AT ${SOLO} (gofractally/psibase#3067): the dock opens its sign-in service's page with no account in the address ("${shows.address}"), and the page reads "${shows.reads}"`);
            const waits = await proposalsOf(own, SOLO);
            check(waits.open.length === 0 && waits.closed.length === 0, `${SOLO} has proposals after a send that was refused: open ${JSON.stringify(waits.open).slice(0, 200)}, closed ${JSON.stringify(waits.closed).slice(0, 200)}`);
            const status = await text(frame, "#save-status").catch(() => "(nothing)");
            await picture(one, "4-account-page");
            return `${ONE}'s own fuel: ${mine}; the Profile page told ${SOLO}; the sheet: "${sheet.title}", "${sheet.sender}", "${sheet.says}", lists ${JSON.stringify(sheet.lines)}; with it up: ${sheet.cost}; ONE press of Approve: ${cost}; the node: "${node.slice(0, 220)}"; THE SCREEN READS: title "${after.title}", under it "${after.why}", buttons [${after.buttons.map((b) => b.text).join(", ")}], no reason quoted, no word of the node's; "See ${SOLO}'s page": ${wentCost}, in front: ${new URL(own.url()).host.split(".")[0]}/${shows.address}, told ${ONE}, reading "${shows.reads}"; ${SOLO} has no proposal, open or closed; the Profile page behind says "${status}"`;
        });

    if (stopAt >= 5)
        await step(one, `5. ${SOLO} WITH FUEL (set-up: ${producer} buys it from the command line): ${SOLO}'s fuel on its Resources page, Profile again by the network menu's row, "Save", the sheet, ONE press of "Approve": ONE transaction, applied, every action sent by ${SOLO}; "Saved"; nothing waits; ${SOLO}'s fuel went down`, async () => {
            const bought = await buyFuel(SOLO);
            const said = await sendsInOnePress(one, SOLO, `Shop ${SOLO}`, frameOf(one.page, APP));
            return `SET-UP: ${bought}; ${said}. WHAT ONLY A NODE SHOWS: the node applied a transaction of ${SOLO}'s that carries the proof of ${ONE}'s own sign-in key and no key of ${SOLO}'s, so the sign-in service's plugin made that proof with the host's key store when the shared account's plugin asked. It gives a proof only for the account it is told is signed in: it was told ${ONE}, the person (read from the outcome, not seen)`;
        });

    if (stopAt >= 6)
        await step(one, `6. ${EITHER} NEEDS 1 OF ITS 2 APPROVERS (fuel bought the same way): ${ONE} returns: their own fuel is what it was before the two sends as ${SOLO}; enters ${EITHER}, "Save", the sheet, ONE press of "Approve": ONE transaction, applied, every action sent by ${EITHER}; nothing waits; ${TWO}'s browser pushed nothing and ${TWO}'s fuel is what it was`, async () => {
            const bought = await buyFuel(EITHER);
            await leave(one, ONE);
            const now = await ownFuel(one, ONE);
            check(now === mine, `${ONE}'s own fuel changed over the two sends as ${SOLO} (one refused, one applied): ${mine} before, ${now} after`);
            const theirs = await ownFuel(two, TWO);
            const pushed = counted(two);
            await enter(one, ONE, EITHER);
            const said = await sendsInOnePress(one, EITHER, `Team ${EITHER}`, page2);
            const theirsAfter = await fuelOn(frameOf(two.page, BILLING));
            check(since(two, pushed).pushes.length === 0, `${TWO}'s browser pushed ${since(two, pushed).pushes.length} transaction(s) over ${ONE}'s send as ${EITHER}`);
            check(theirsAfter.told && theirsAfter.units === theirs, `${TWO}'s fuel changed over ${ONE}'s send as ${EITHER}: ${theirs} before, ${fuelWords(theirsAfter)} after`);
            return `SET-UP: ${bought}; ${ONE}'s own fuel after the sends as ${SOLO}: ${now} (before them: ${mine}); ${said}; ${TWO}: nothing pushed, fuel ${theirs} before and after`;
        });

    if (stopAt >= 7)
        await step(one, `7. ${BOTH} NEEDS 2 OF 2 (no fuel given): ${ONE} returns (their fuel is what it was), enters ${BOTH}, "Save": ${BOTH}'s own page asks in the dock's window, the dock's sheet does not; "Continue": ONE transaction, applied, sent by ${ONE}: a proposal, stored, 1 of 2 approved`, async () => {
            await leave(one, ONE);
            const now = await ownFuel(one, ONE);
            check(now === mine, `${ONE}'s own fuel changed over the send as ${EITHER}: ${mine} before, ${now} after`);
            await enter(one, ONE, BOTH);
            const frame = await profileAs(one, BOTH);
            const before = await save(one, frame, `Team ${BOTH}`);
            const ask = await until(`${BOTH}'s own page in the dock's window`, async () => {
                const at = one.page.frames().find((f) => f.parentFrame() === one.page.mainFrame() && f.url().startsWith(`${originOf(APP)}/ask.html`));
                return at && (await at.locator('[data-do="continue"]').isVisible().catch(() => false)) ? at : undefined;
            });
            const up = await windowOf(one);
            check(up.layer === APP && !up.buttons.some((b) => b.id === "ask-role-approve"), `with the account's own page up the window has ${JSON.stringify(up.buttons)} (layer: ${up.layer})`);
            const asks = { title: await text(ask, "h1"), rule: await text(ask, "[data-rule]"), whole: await ask.locator("[data-whole] li").evaluateAll((all) => all.map((li) => li.dataset.action)) };
            check(asks.title === `${BOTH} sends by proposal`, `the page is titled "${asks.title}"`);
            check(asks.rule.startsWith("2 of its 2 approvers must approve before this is sent."), `the page says of the rule: "${asks.rule}"`);
            check(asks.whole.length > 0 && asks.whole.every((a) => a.startsWith(`${PROFILES}/`)), `the page lists ${JSON.stringify(asks.whole)}`);
            const shown = await costs(one, before, { pushes: 0 }, "Save, with the account's page up");
            await picture(one, "7-ask");
            const pressed = counted(one);
            await press(one, one.page, ask, '[data-do="continue"]', `${BOTH}'s own page: Continue`);
            const after = await afterApprove(one);
            await Promise.all(since(one, pressed).pushes.map((x) => x.read));
            check(!after.up, `after Continue the window says "${after.title}" (${since(one, pressed).pushes.map((x) => `${outcomeOf(x)} ${words(x.text).slice(0, 200)}`).join(" | ")})`);
            const cost = await costs(one, pressed, { pushes: 1 }, "Continue");
            const sent = actionsOf(since(one, pressed).pushes[0]);
            check(sent && same(sent.map((a) => `${a.sender} > ${a.line.toLowerCase()}`), [`${ONE} > ${APP} · propose`]), `what was sent is ${JSON.stringify(sent)}, not ${ONE}'s one proposal`);
            const status = await saidOfSave(frame, `Proposed for ${BOTH} — waiting for approval`);
            check(status === `Proposed for ${BOTH} — waiting for approval`, `the Profile page says "${status}"`);
            const notice = words(await one.page.locator("#role-note").innerText({ timeout: T }));
            check(/propos/i.test(notice) && notice.includes(BOTH), `the dock's notice says "${notice}"`);
            const waits = await proposalsOf(page2, BOTH);
            check(waits.open.length === 1 && waits.closed.length === 0, `${BOTH} has ${waits.open.length} open and ${waits.closed.length} closed proposals`);
            const stored = waits.open[0];
            left = Number(stored.id);
            check(stored.proposer === ONE && Number(stored.approvals) === 1 && Number(stored.approvals_needed) === 2 && !stored.complete, `the proposal on the chain: ${JSON.stringify(stored).slice(0, 400)}`);
            await picture(one, "7-proposed");
            return `${ONE}'s own fuel after the send as ${EITHER}: ${now}; the account's page: "${asks.title}", "${asks.rule}", lists ${JSON.stringify(asks.whole)}; with it up: ${shown}, no sheet of the dock's; Continue: ${cost}; the node's answer: ${JSON.stringify(sent.map((a) => `${a.sender} > ${a.line}`))}; the page: "${status}"; the dock: "${notice}"; the chain: proposal ${left} of ${BOTH} by ${stored.proposer}, ${stored.approvals} of ${stored.approvals_needed} approved, open`;
        });

    if (stopAt >= 8)
        await step(one, `8. WHO PAID FOR THE PROPOSAL: ${ONE} returns to their own account: their fuel went down; they withdraw the proposal (asked of the plugin: no page of this walk offers the press)`, async () => {
            if ((await homeState(one.page)).role) await leave(one, ONE);
            const now = await ownFuel(one, ONE);
            if (left !== undefined) check(now < mine, `${ONE}'s own fuel did not go down over their own proposal for ${BOTH}: ${mine} before, ${now} after`);
            let withdrew = "no proposal was left open";
            if (left !== undefined) {
                page1 = await openNew(one);
                const before = counted(one);
                const asked = await askPlugin(page1, "withdraw", { id: left }, ONE);
                check(asked.ok, `the proposal was not withdrawn: ${asked.error}`);
                withdrew = `proposal ${left} withdrawn (${await costs(one, before, { pushes: 1 }, "the withdrawal")})`;
                const waits = await proposalsOf(page1, BOTH);
                check(waits.open.length === 0, `${BOTH} still has an open proposal: ${JSON.stringify(waits.open).slice(0, 200)}`);
            }
            return `${ONE}'s own fuel: ${mine} before the proposal, ${now} after; ${withdrew}`;
        });

    if (stopAt >= 9)
        await step(one, `9. SIGNED IN AGAIN BY THE PASSKEY: ${ONE} signs out by the account menu's row and signs in again on the same device ("Sign in", "Log in as ${ONE}", the passkey asked for at the vault's page and nowhere else); in ${EITHER}, "Save", the sheet, ONE press of "Approve": ONE transaction, applied, every action sent by ${EITHER}; ${ONE}'s own fuel is what it was`, async () => {
            await signOut(one);
            const back = await signInAgain(one, ONE);
            // (Read anew: the withdrawal of step 8 was the person's own transaction, and cost them.)
            const had = await ownFuel(one, ONE);
            await enter(one, ONE, EITHER);
            const said = await sendsInOnePress(one, EITHER, `Crew ${EITHER}`, page2);
            await leave(one, ONE);
            const now = await ownFuel(one, ONE);
            check(now === had, `${ONE}'s own fuel changed over the send as ${EITHER} after signing in again: ${had} before, ${now} after`);
            return `${back}; ${said}; ${ONE}'s own fuel: ${had} before and after`;
        });

    if (stopAt >= 10)
        await step(one, `10. SET-DOWN: ${ONE} and ${TWO} sign out by the account menu's row`, async () => {
            for (const p of [one, two]) await signOut(p);
            return `${ONE} and ${TWO} signed out`;
        });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    // (A walk that stopped on the way still closes what it opened, where it can: out of the account, signed out.)
    for (const p of [one, two]) {
        if (!p || p.signedOut) continue;
        await signOut(p).catch((e) => console.log(`     ${p.tag} NOT SIGNED OUT by the menu's press: ${String(e?.message ?? e).split("\n")[0].slice(0, 200)}`));
    }
    for (const p of [one, two]) if (p?.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    const cost = [];
    for (const p of [one, two]) if (p) cost.push(await tally(p).catch((e) => `${p.label}: not counted: ${e?.message ?? e}`));
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 11. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const c of cost) console.log(`cost [${ENGINE}] ${c}`);
    console.log(`one-press walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}

/**
 * SIGNED IN AGAIN ON THE SAME DEVICE, as a person does it after signing out: Home's "Sign in", the sign-in page's
 * "Log in as <name>" (the account this device signed out of), the vault's page and its one button where it has
 * one, back in Home as the person. THE PASSKEY IS ASKED FOR AT THE VAULT'S PAGE AND NOWHERE ELSE, and none is made.
 */
async function signInAgain(p, name) {
    const from = counted(p);
    let began = false, went = false, acted = ""; // prettier-ignore
    const home = await until(`Home as ${name} again`, async () => {
        for (const page of p.context.pages()) {
            if (page.isClosed()) continue;
            if (hostOf(page) === `home.${ROOT}` && (await homeState(page)).account === name) return page;
            const go = page.locator("button.si-btn", { hasText: `Log in as ${name}` });
            // (Home as nobody shows its "Sign in"; where the place needs an account it goes to the sign-in page by itself.)
            if (!began && !went && hostOf(page) === `home.${ROOT}` && (await page.locator('#welcome [data-do="sign-in"]:visible').isVisible().catch(() => false))) {
                began = true;
                await press(p, page, page, '#welcome [data-do="sign-in"]:visible', "Home, signed out: Sign in");
            } else if (!went && hostOf(page) === `supervisor.${ROOT}` && (await go.isVisible().catch(() => false))) {
                went = true;
                await press(p, page, page, go, `the sign-in page: Log in as ${name}`);
            } else if (hostOf(page) === `vault.${ROOT}` && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                // (The vault's page offers its one button where the passkey was asked for before a press: once per screen.)
                const screen = `${words(await page.locator("#title").innerText({ timeout: 1000 }).catch(() => ""))}/${words(await page.locator("#act").innerText({ timeout: 1000 }).catch(() => ""))}`;
                if (screen !== acted) {
                    acted = screen;
                    await press(p, page, page, "#act", `the vault's page, "${screen.split("/")[0]}"`);
                }
            }
        }
        return undefined;
    }, 120000);
    for (const page of p.context.pages()) if (page !== home) await page.close().catch(() => {});
    p.page = home;
    p.signedOut = false;
    const asked = since(p, from).prompts;
    check(asked.some((x) => x === "get@vault") && asked.every((x) => x === "get@vault"), `signing in again asked the passkey: ${asked.join(", ") || "nothing"} (it is presented at the vault's page and nowhere else, and none is made)`);
    check((await p.passkeys()).length === 1, `the device holds ${(await p.passkeys()).length} passkeys after signing in again`);
    return `signed out and in again: asked of the passkey: ${asked.join(", ")}; the device holds 1 passkey`;
}

/** Signed out as a person does it: any window of the dock's closed, out of the account in use, the account menu's "Sign out". */
async function signOut(p) {
    const { page } = p;
    if (page.isClosed() || !(await homeState(page)).account) return;
    if (await page.locator("#ask-role-close").isVisible().catch(() => false)) await press(p, page, page, "#ask-role-close", "the dock's window: its close");
    if ((await homeState(page)).role) {
        const menu = await accountMenu(p);
        await press(p, page, page, menu.locator("#role-return"), "the account menu: Return");
        await until("Home in use as the person", async () => ((await homeState(page)).role === null ? true : undefined));
    }
    await accountMenu(p);
    // (THE MENU IS A LIST THAT SCROLLS IN ITSELF: with this walk's three shared accounts in it, it is longer than the
    // window and its last row is below the edge. It is scrolled to the row, as a person does; the press is then
    // made where the row is drawn.)
    await page.locator('#panel-me.open [data-do="sign-out"]:visible').scrollIntoViewIfNeeded();
    await press(p, page, page, '#panel-me.open [data-do="sign-out"]:visible', "the account menu: Sign out");
    await until("Home as nobody after signing out", async () => {
        if (await page.locator("#leave-go").isVisible().catch(() => false)) await press(p, page, page, "#leave-go", "signing out: its one button");
        return (await page.evaluate(() => !!window.__home && window.__home.account === null).catch(() => false)) ? true : undefined;
    });
    p.signedOut = true;
}
