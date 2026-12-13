// solo.mjs: A GROUP OF ONE, NOTES TO SELF, AND WRITING TO AN ACCOUNT THAT IS NOT IN CHAT YET, as brand-new accounts,
// in a headless Chromium through the Home dock, against the scratch chain
// (~/agents/app/forum-build/chat/notes/README.md; chain-up.sh).
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/solo.mjs
//
// WHAT IT PROVES (the owner, 2026-12-12: "I can't create a group with just me and add people later? It doesn't
// recognize my account, nor other accounts like genesis.")
//   - A new account makes a group with ONLY ITSELF (a name, nobody picked), writes in it ("Sent"), reloads, and
//     the group and the line are there. It adds a second account LATER; that account gets what is written from
//     then on and not what was written before.
//   - The account's own name is the first line of the picker, "Notes to self"; a note is "Read" at once and is
//     there after a reload.
//   - Typing the exact name of an account that EXISTS AND NEVER OPENED CHAT (a third new account; and accounts of
//     the chain itself: whichever of genesis, root, prod, chat exist) is recognised, A
//     signed-up account is READY though it never opened Chat (its keys come from its key roots); an account that never
//     signed in (the chain's own) says "Waiting". When the third account then opens Chat for the first time, the
//     message is delivered.
//   - A made-up name says "No such account".
//
// Three NEW accounts each run. PASS / FAIL lines; exit 1 on any FAIL.
// Pictures: ~/agents/app/forum-build/chat/logs/solo/.
import fs from "node:fs";
import path from "node:path";

import { launch, newDevice, signUp, openApp, appFrame, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/solo";
fs.mkdirSync(SHOTS, { recursive: true });

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => text.replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const shot = (d, name) => d.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }).catch(() => undefined);
const F = (d) => appFrame(d, "chat");
const sheetOf = (d) => d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) {
            await shot(d, `fail-${failed}-${d.label}`);
            const frame = F(d);
            const sheet = sheetOf(d);
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}${sheet ? ` | sheet ${sheet.url()}: ${flat(await sheet.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 300)}` : ""}`);
        }
        return false;
    }
};

/**
 * For as long as the device is open, the questions other apps put over Chat on a first run (Files: may Chat keep
 * files; Profiles: may Chat show names) are answered as a person who agrees answers them: the sheet's own
 * "Allow ..." button. (Which questions a first run raises, and that each has a button, is first-run.mjs's proof.)
 */
const watch = (d) => {
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (await allow.count()) await allow.click({ timeout: 3000 });
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
const device = async (browser, label) => {
    const d = await newDevice(browser, { width: 393, height: 852, label });
    devices.push(d);
    d.closed = false;
    watch(d);
    return d;
};

const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
/** Chat in the dock, at its list: through whatever the first open asks. */
const openChat = async (d, at = "/") => {
    await openApp(d, "chat", { path: at });
    await until(`${d.account}'s Chat to show its list`, async () => ((await F(d)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000, 250);
    return F(d);
};
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(`[data-testid="person"][data-person="${account}"]`);
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
/** Writes `text` and presses Send; waits until its bubble says one of `states`. Its state. */
const write = async (d, text, states = ["sent", "delivered", "read"]) => {
    const box = at(d, "composer-text");
    await wait("the composer", () => box.isVisible());
    await box.click();
    await box.pressSequentially(text, { delay: 5 });
    // (A phone's width: Enter makes a line, the button sends.)
    await at(d, "send").click();
    await wait(`the bubble to say one of: ${states.join(", ")}`, async () => states.includes(await stateOf(d, text)), 40000);
    return stateOf(d, text);
};
/** A press target is at least 44 px high at a phone's width. */
const tall = async (locator, what) => {
    const box = await locator.boundingBox();
    hold(box && box.height >= 44, `${what} is ${box?.height} px high`);
    return Math.round(box.height);
};
const typeName = async (d, name) => {
    await at(d, "people-filter").fill("");
    await at(d, "people-filter").pressSequentially(name, { delay: 25 });
};
const newMessage = async (d) => {
    if (await at(d, "back").count()) await at(d, "back").click();
    await at(d, "nav-new").click();
    await wait("the picker", () => at(d, "people-filter").isVisible());
};
const rowOf = (d, title) => F(d).locator('[data-testid="conv-row"]', { hasText: title });

// ------------------------------------------------------------------ the walk

const CASE_2 = (name) => `Waiting for @${name} to sign in: until then nothing can be sealed to them. You can write now: the message waits on this device and is sent when they do.`;
let rootless = null;
const [solo, second, third] = [process.argv[2] ?? testName("sosolo"), process.argv[3] ?? testName("sosecd"), process.argv[4] ?? testName("sothrd")];
const group = `Lists ${Math.random().toString(36).slice(2, 6)}`;
console.log(`accounts: ${solo} (alone at first), ${second} (added later), ${third} (never opened Chat until the end)   chain: ${originOf("home")}   pictures: ${SHOTS}`);
const browser = await launch();
const S = await device(browser, "solo");
const B = await device(browser, "second");
const T = await device(browser, "third");

try {
    for (const [d, name] of [[S, solo], [B, second], [T, third]]) if (!(await step(`${name} signs up (a new account, a browser context of its own)`, async () => void (await signUp(d, name))))) throw new Error("stopped");
    for (const d of [S, B]) {
        if (!(await step(`${d.account} opens Chat for the first time and reaches the empty list`, async () => {
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
        }))) throw new Error("stopped");
    }
    note(`(${third} has an account and does NOT open Chat: its key roots were published when it signed up.)`);

    // ============================================================ a group of one
    await step(`${solo}: New group starts with its maker in it ("You"), has "+" and no "only me" button, and can be created once it has a name`, async () => {
        await at(S, "nav-new-group").click();
        await wait("the form", () => at(S, "group-name").isVisible());
        hold(await at(S, "group-create").isDisabled(), "Create is offered before a name is typed");
        const members = await at(S, "group-member").evaluateAll((rows) => rows.map((r) => r.dataset.member));
        hold(members.length === 1 && members[0] === solo, `the member list starts as: ${members}`);
        const you = flat(await at(S, "group-member").first().innerText());
        hold(/^You\b/.test(you) && you.includes(`@${solo}`), `the maker's row says "${you}"`);
        hold((await at(S, "group-member-remove").count()) === 0, "the maker can be taken out of the group");
        const form = flat(await at(S, "new-group").innerText());
        hold(!/only me|2 to 32|at most/i.test(form), `the form says: "${form}"`);
        await at(S, "group-name").fill(group);
        hold(await at(S, "group-create").isEnabled(), "Create is not offered with a name and no other member");
        const height = await tall(at(S, "group-create"), "the Create button");
        const plus = await tall(at(S, "group-add"), '"+"');
        // (The picker of a group does not offer the account itself: it is in the group already.)
        await at(S, "group-add").click();
        await wait("the picker", () => at(S, "people-filter").isVisible());
        hold((await person(S, solo).count()) === 0, "the account itself is offered as a member to pick");
        await shot(S, "solo-new-group");
        return `members: "${you}"; "+": "${flat(await at(S, "group-add").innerText())}" (${plus} px); button: "${flat(await at(S, "group-create").innerText())}" (${height} px)`;
    });
    await step(`${solo} creates it: the group's sheet shows one member, and "Add people"`, async () => {
        await at(S, "group-create").click();
        await wait("the sheet", () => at(S, "info").isVisible());
        await wait("one member", async () => (await at(S, "member").count()) === 1);
        hold((await at(S, "member").first().getAttribute("data-member")) === solo, "the member is not the maker");
        const height = await tall(at(S, "members-add"), "Add people");
        await shot(S, "solo-group-sheet");
        return `sheet: "${flat(await at(S, "group-alone").innerText())}"; button: "${flat(await at(S, "members-add").innerText())}" (${height} px)`;
    });
    await step(`${solo} writes in the group of one: Sent`, async () => {
        await at(S, "info-back").click();
        await wait("the conversation", () => at(S, "alone-bar").isVisible());
        const state = await write(S, "milk, written alone");
        hold(state === "sent", `the bubble says ${state}`);
        await shot(S, "solo-group-written");
        return `the conversation says: "${flat(await at(S, "alone-bar").locator("span").first().innerText())}"; the line: ${state}`;
    });
    await step(`${solo} reloads: the group and the line are there`, async () => {
        await openChat(S);
        await wait("the group in the list", () => rowOf(S, group).isVisible(), 30000);
        await rowOf(S, group).click();
        await wait("the line", () => msg(S, "milk, written alone").isVisible());
        hold((await stateOf(S, "milk, written alone")) === "sent", "the line is not Sent after a reload");
    });
    await step(`${solo} adds ${second} later, from the group's sheet`, async () => {
        await at(S, "alone-add").click();
        await wait("the sheet", () => at(S, "members-add").isVisible());
        await at(S, "members-add").click();
        const said = flat(await at(S, "members-add-note").innerText());
        await typeName(S, second);
        await wait(`${second} in the picker`, () => person(S, second).isVisible(), 15000);
        await person(S, second).click();
        await at(S, "members-add-done").click();
        await wait("two members", async () => (await at(S, "member").count()) === 2, 40000);
        return `the sheet says: "${said}"`;
    });
    await step(`${solo} writes again: ${second} gets that line, and not the one written before it joined`, async () => {
        await at(S, "info-back").click();
        await write(S, "eggs, written for two");
        const request = F(B).locator('[data-testid="request-row"]', { hasText: group });
        await wait(`the group at ${second}`, () => request.isVisible(), 60000);
        await request.locator("a").first().click();
        await wait("the later line", () => msg(B, "eggs, written for two").isVisible(), 30000);
        hold((await msg(B, "milk, written alone").count()) === 0, `${second} reads what was written before it joined`);
        await shot(B, "second-in-the-group");
    });

    // ============================================================ notes to self
    await step(`${solo}: its own account is the first line of the picker, "Notes to self"`, async () => {
        await newMessage(S);
        await wait("the account's own line", () => person(S, solo).isVisible(), 15000);
        const first = F(S).locator('[data-testid="person"]').first();
        hold((await first.getAttribute("data-person")) === solo, "the account itself is not the first line");
        await tall(first, "the line");
        await shot(S, "solo-picker");
        return `the line says: "${flat(await first.innerText())}"`;
    });
    await step(`${solo} opens it and writes a note: Read at once; after a reload it is there`, async () => {
        await person(S, solo).click();
        await wait("the title", async () => flat(await at(S, "conv-title").innerText()) === "Notes to self");
        const said = flat(await at(S, "notes-bar").innerText());
        const state = await write(S, "a note to myself");
        hold(state === "read", `the note says ${state}`);
        await openChat(S);
        await wait("Notes to self in the list", () => rowOf(S, "Notes to self").isVisible(), 30000);
        await rowOf(S, "Notes to self").click();
        await wait("the note", () => msg(S, "a note to myself").isVisible());
        hold((await stateOf(S, "a note to myself")) === "read", "the note is not Read after a reload");
        return `the conversation says: "${said}"`;
    });
    await step(`${solo} types its own exact name: recognised, not an error`, async () => {
        await newMessage(S);
        await typeName(S, solo);
        await wait("the account's own line", () => person(S, solo).isVisible(), 15000);
        await sleep(800);
        hold((await at(S, "person-gone").count()) === 0, "its own name is said to be no account");
    });

    // ============================================================ the three cases
    await step(`a made-up name says "No such account"`, async () => {
        const nobody = `zz${Math.random().toString(36).slice(2, 9)}`;
        await typeName(S, nobody);
        await wait("the words", () => at(S, "person-gone").isVisible(), 15000);
        const said = flat(await at(S, "person-gone").innerText());
        hold(said.startsWith("No such account"), said);
        hold((await F(S).locator('[data-testid="person"]').count()) === 0, "something is offered to press");
        await shot(S, "case-1-no-such-account");
        return `"${said}"`;
    });
    await step(`accounts of the chain itself are recognised as what they are (genesis, root, prod, chat)`, async () => {
        const found = [];
        for (const name of ["genesis", "root", "prod", "chat"]) {
            await typeName(S, name);
            const what = await wait(`what ${name} is`, async () => ((await person(S, name).count()) ? person(S, name).getAttribute("data-state") : (await at(S, "person-gone").count()) && flat(await at(S, "person-gone").innerText()).includes(`“${name}”`) ? "no-account" : undefined), 15000);
            found.push(`${name}: ${what === "no-key" ? "an account that has not signed in: no key roots (can be written to; waits)" : what === "ready" ? "an account, ready" : "NO SUCH ACCOUNT ON THIS CHAIN"}`);
            if (what === "no-key") rootless ??= name;
            if (what === "no-key") hold(flat(await at(S, "person-waits").innerText()) === CASE_2(name), `the words for ${name}: ${flat(await at(S, "person-waits").innerText())}`);
        }
        hold(found.some((line) => line.includes("has not signed in")), `none of them is recognised: ${found.join("; ")}`);
        return found.join("; ");
    });
    // (THE ACCOUNT'S KEYS IN CHAT COME FROM ITS KEY ROOTS, published when it first signs in anywhere: an account that
    // signed up is ready at once, whether or not it ever opened Chat. Only an account that never signed in waits.)
    await step(`${third}, which signed up and never opened Chat, is READY: nothing is said about it, and a message to it is sent at once`, async () => {
        await typeName(S, third);
        await wait(`${third} in the picker`, () => person(S, third).isVisible(), 15000);
        hold((await person(S, third).getAttribute("data-state")) === "ready", `its state is ${await person(S, third).getAttribute("data-state")}`);
        hold((await at(S, "person-waits").count()) === 0 && (await at(S, "person-gone").count()) === 0, "something is said about a ready account");
        await person(S, third).click();
        const state = await write(S, "hello before you came", ["sent", "delivered"]);
        await shot(S, "never-opened-sent");
        return `the line: ${state}`;
    });
    await step(`${solo} writes to an account that never signed in: the message says Waiting, and why, and nothing is sent`, async () => {
        hold(rootless, "no account of the chain without key roots was found");
        const pushed = S.pushed;
        await newMessage(S);
        await typeName(S, rootless);
        await wait(`${rootless} in the picker`, () => person(S, rootless).isVisible(), 15000);
        await person(S, rootless).click();
        const state = await write(S, "this waits for a sign-in", ["waiting"]);
        const said = flat(await msg(S, "this waits for a sign-in").first().locator('[data-testid="state"]').innerText());
        hold(said.includes(`Waiting for @${rootless} to sign in`), said);
        await shot(S, "case-2-waiting");
        return `to ${rootless}; the line: ${state}; it says: "${said}"${pushed === undefined ? "" : `; transactions pushed for it: ${S.pushed - pushed}`}`;
    });
    await step(`${second} (which opened Chat) is ready: nothing is said about it`, async () => {
        await newMessage(S);
        await typeName(S, second);
        await wait(`${second} in the picker`, () => person(S, second).isVisible(), 15000);
        hold((await person(S, second).getAttribute("data-state")) === "ready", `its state is ${await person(S, second).getAttribute("data-state")}`);
        hold((await at(S, "person-waits").count()) === 0 && (await at(S, "person-gone").count()) === 0, "something is said about a ready account");
    });

    // ============================================================ the account opens Chat: what waited is delivered
    await step(`${third} opens Chat for the first time: what ${solo} wrote before it ever did is there`, async () => {
        await F(S).locator('[data-testid="tabs"] a').first().click();
        await wait("the list", () => rowOf(S, third).isVisible());
        await rowOf(S, third).click();
        await wait("the line", async () => ["sent", "delivered"].includes(await stateOf(S, "hello before you came")));
        const f = await openChat(T);
        const request = f.locator('[data-testid="request-row"]', { hasText: solo });
        await wait(`the message at ${third}`, () => request.isVisible(), 90000);
        hold(flat(await request.innerText()).includes("hello before you came"), `the request says: ${flat(await request.innerText())}`);
        await wait(`the line at ${solo} to say Sent`, async () => ["sent", "delivered", "read"].includes(await stateOf(S, "hello before you came")), 30000);
        await shot(T, "third-got-it");
        await shot(S, "solo-sent-it");
        return `at ${solo} the line now says ${await stateOf(S, "hello before you came")}`;
    });
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASSED");
process.exit(failed ? 1 : 0);
