// first-run.mjs: THE FIRST RUN OF CHAT, as brand-new accounts, in Home, on a chain started as an operator starts one,
// in Chromium or in Playwright's WebKit (chat-lib.mjs: the browser, the devices with a software passkey each, the
// sign-up, an app added and opened, the end of a run).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//       node packages/user/Chat/e2e/first-run.mjs <https-port>
//
// NEEDS: the Chat and Contacts packages installed; the host's sign-up open with three invitations.
//
// WHAT IT PROVES.
//   - EVERY QUESTION a new account meets on the way to its first message is printed, in order: which app asks, its
//     exact words, its buttons. A question with NO BUTTON OF ITS OWN (only the dock's "Not now") is a FAIL.
//   - Opening Chat, opening "New message" and typing raise NO question of Contacts: Contacts is asked only when the
//     person presses "Search my contacts".
//   - That press shows Contacts' question with Allow and Not now. Allow: the nickname is found, and from then
//     typing finds nicknames with no press and no question.
//   - In another new account, Not now leaves Chat usable: the exact account name is found and a message is sent,
//     and Contacts asks nothing again in that session.
//   - Profiles' question ("may Chat show names and pictures?") is not raised before the first message is sent.
//
// Three NEW accounts each run (names with a digit; readable, or hashed with HASHED_USER=1: an account the page shows
// is compared under either of its texts). PASS / FAIL lines; exit 1 on any FAIL, on a RED (a press on something
// that is not in the window) and on a refused passkey prompt. Pictures: the run folder (chat-lib.mjs).
import path from "node:path";

import { appFrame, byAccount, finish, kindWords, launch, newDevice, openApp, originOf, press, runFolder, sheetOf, signUp, sleep, TAG, testName, textsOf, until } from "./chat-lib.mjs";

const SHOTS = runFolder("first-run");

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
const step = async (what, fn) => {
    const t0 = Date.now();
    for (const d of devices) d.doing = what;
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

// ------------------------------------------------------------------ what a person is asked

/** The words of the visible buttons under `scope` (a Frame or a Locator). */
const buttonsOf = async (scope) => {
    const all = scope.locator("button:visible");
    const words = [];
    for (let i = 0; i < (await all.count().catch(() => 0)); i++) words.push(flat(await all.nth(i).innerText().catch(() => "")));
    return words.filter(Boolean);
};

/**
 * For as long as the device is open: every sheet another app puts up over the app in front (its `approve.html`,
 * shown by the dock) and every screen of Chat's own that stands before the list (its gates) is written down in
 * `d.asked`, in order. A sheet is answered by `d.answers[app]`: the word of ONE OF ITS OWN buttons; where the walk
 * names none for the app, the sheet is left to the step that expects it. A sheet with no button of its own is put
 * off with the dock's "Not now", and written down as a dead end.
 */
const watch = (d) => {
    d.asked = [];
    d.answers = {};
    const seenSheets = new Set();
    const seenGates = new Set();
    d.watching = (async () => {
        let first = { url: "", at: 0 };
        while (!d.closed) {
            await sleep(150);
            try {
                if (!d.account) continue;
                const gate = F(d)?.locator('[data-testid^="gate-"]').first();
                const id = gate ? await gate.getAttribute("data-testid", { timeout: 300 }).catch(() => null) : null;
                if (id && id !== "gate-starting" && !seenGates.has(id)) {
                    seenGates.add(id);
                    d.asked.push({ app: "chat", where: "Chat's own page", id, text: flat(await gate.innerText()), buttons: await buttonsOf(gate), during: d.doing ?? "" });
                }
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const url = sheet.url();
                const app = new URL(url).host.split(".")[0];
                const text = flat(await sheet.locator("body").innerText({ timeout: 1500 }).catch(() => ""));
                const buttons = await buttonsOf(sheet);
                // (The sheet's words and buttons come after its frame: it is read once it has buttons, or after 4 s without.)
                if (first.url !== url) first = { url, at: Date.now() };
                if (!text || (!buttons.length && Date.now() - first.at < 4000)) continue;
                if (!seenSheets.has(url)) {
                    seenSheets.add(url);
                    // (The window's title bar, the dock's own words: "@<asking app> … wants to act through @<owning app> …".)
                    const dock = flat(await d.page.locator("#ask-app").innerText({ timeout: 1000 }).catch(() => ""));
                    // (Over which app: the one in front, as the tab's own address says it, "/@<app>/...".)
                    const front = new URL(d.page.url()).pathname.match(/^\/@([a-z0-9-]+)/)?.[1] ?? "";
                    d.asked.push({ app, where: `a sheet the dock shows over ${front ? `${front[0].toUpperCase()}${front.slice(1)}` : "Home's own screen"}`, id: url, dock, text, buttons, deadEnd: buttons.length === 0, during: d.doing ?? "" });
                    await shot(d, `asked-${d.label}-${d.asked.length}-${app}`);
                }
                if (!buttons.length) {
                    await press(d.page.locator('#ask [data-do="ask-close"]').first());
                    continue;
                }
                const answer = d.answers[app];
                if (!answer) continue;
                await press(sheet.locator("button:visible", { hasText: answer }).first());
                await until("the sheet to go", () => sheet.isDetached(), 4000, 100).catch(() => undefined);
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
const sheetsOf = (d, app) => d.asked.filter((q) => q.where.startsWith("a sheet") && (!app || q.app === app));
const printAsked = (d, from = 0) => {
    d.asked.slice(from).forEach((q, i) => {
        note(`${from + i + 1}. ${q.app === "chat" ? "Chat itself" : `"${q.app}"`} (${q.where}; during: ${q.during})`);
        if (q.dock) note(`     the dock's bar: "${q.dock}"`);
        note(`     words: "${q.text}"`);
        note(`     buttons: ${q.buttons.length ? q.buttons.map((b) => `[${b}]`).join(" ") : "NONE OF ITS OWN (only the dock's [Not now])"}`);
    });
    return d.asked.length;
};

/**
 * Chat in Home, at its list: through whatever the first open asks. THE FIRST USE'S ONE SCREEN ("Set up Chat") is a
 * question of Chat's own: its one button is pressed once the walk has written the screen down (`watch`).
 */
const openChat = async (d, at = "/") => {
    await openApp(d, "chat", { path: at });
    await until(
        `${d.account}'s Chat to show its list`,
        async () => {
            if (await F(d)?.locator('[data-testid="shell"]').count()) return true;
            const setUp = F(d)?.locator('[data-testid="gate-setup"] button');
            if (setUp && !d.setUp.has(F(d)) && d.asked.some((q) => q.id === "gate-setup") && (await setUp.isVisible())) {
                d.setUp.add(F(d));
                await press(setUp);
            }
            return undefined;
        },
        150000,
        250,
    );
    return F(d);
};
const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const quiet = async (d, app, ms, what) => {
    const before = sheetsOf(d, app).length;
    await sleep(ms);
    // (`app`: only that app's sheets count; none named: no sheet at all may be up.)
    hold((app || !sheetOf(d)) && sheetsOf(d, app).length === before, `${what}: a sheet came up (${sheetOf(d)?.url() ?? sheetsOf(d, app).at(-1)?.id})`);
};
const filterBox = (d) => F(d).locator('[data-testid="people-filter"]');
const person = (d, account) => F(d).locator(byAccount("person", "data-person", account));
const search = (d) => F(d).locator('[data-testid="contacts-search"]');
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const send = async (d, text) => {
    const box = F(d).locator('[data-testid="composer-text"]');
    await wait("the composer", () => box.isVisible());
    await press(box);
    await box.pressSequentially(text, { delay: 5 });
    // (A phone's width: Enter makes a line, the button sends.)
    await press(F(d).locator('[data-testid="send"]'));
    await wait("the bubble to say Sent", async () => ["sent", "delivered", "read"].includes(await msg(d, text).first().getAttribute("data-state")), 40000);
};

// ------------------------------------------------------------------ the walk

const [peer, allows, refuses] = [testName("p"), testName("a"), testName("n")];
const nick = `pal${Math.random().toString(36).slice(2, 7)}`;
console.log(`${TAG} accounts: ${peer} (the one written to), ${allows} (answers Allow), ${refuses} (answers Not now)   chain: ${originOf("home")}`);
console.log(`${TAG} ${kindWords(peer, allows, refuses)}`);
const browser = await launch();
const P = await device(browser, "peer");
const A = await device(browser, "allows");
const N = await device(browser, "refuses");
// (What the walk's person answers to the questions that stand before the list. Contacts' is answered by the steps.)
for (const d of [P, A, N]) d.answers = { ipfs: /^Allow/, files: /^Allow/, profiles: /^Allow/ };

try {
    for (const [d, name] of [[P, peer], [A, allows], [N, refuses]]) if (!(await step(`${name} signs up (a new account, a browser context of its own)`, async () => void (await signUp(d, name))))) throw new Error("stopped");

    // ============================================================ the first open
    for (const d of [P, A, N]) {
        await step(`${d.account} opens Chat for the first time and reaches the empty list`, async () => {
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
            await sleep(2500); // (anything the open still raises has come)
            return `${d.asked.length} question(s)`;
        });
    }
    console.log(`THE QUESTIONS ${allows} MET, opening Chat as a brand-new account (in order):`);
    A.told = printAsked(A);
    if (!A.told) note("(none)");
    say(sheetsOf(A, "contacts").length + sheetsOf(N, "contacts").length + sheetsOf(P, "contacts").length === 0, "opening Chat raises no question of Contacts");
    for (const d of [P, A, N]) say(d.asked.every((q) => !q.deadEnd), `${d.account}: every question of the first open has a button of its own`, d.asked.filter((q) => q.deadEnd).map((q) => `${q.app}: ${q.text}`).join(" | "));

    // ============================================================ a nickname, in Contacts (so that Contacts has something only it knows)
    await step(`${allows} adds ${peer} to Contacts as "${nick}" (in the Contacts app)`, async () => {
        const c = await openApp(A, "contacts");
        await wait("Contacts' Add", () => c.locator('[data-testid="add"]').isVisible());
        await press(c.locator('[data-testid="add"]'));
        await c.locator('[data-testid="add-form"] #contact-who').fill(peer);
        await c.locator('[data-testid="add-form"] #contact-called').fill(nick);
        await press(c.locator('[data-testid="add-form"] button[type="submit"]'));
        await wait("the contact in the list", () => c.locator('[data-testid="contact-row"]').first().isVisible());
    });

    // ============================================================ Allow
    await step(`${allows}: "New message" and typing a nickname raise no question; Chat offers "Search my contacts"`, async () => {
        await openChat(A, "/new");
        await wait("the picker", () => filterBox(A).isVisible());
        await quiet(A, undefined, 2000, "opening New message");
        await filterBox(A).pressSequentially(nick, { delay: 30 });
        await quiet(A, undefined, 2500, "typing a name");
        hold((await person(A, peer).count()) === 0, `${peer} is listed before Contacts was asked`);
        await wait("the button", () => search(A).isVisible(), 5000);
        const box = await search(A).boundingBox();
        hold(box.height >= 44, `the button is ${box.height} px high`);
        return `the button says "${flat(await search(A).innerText())}" (${Math.round(box.height)} px high)`;
    });
    let question;
    await step(`${allows} presses it: Contacts' question comes up, with Allow and Not now`, async () => {
        await press(search(A));
        question = await wait("Contacts' sheet", () => sheetsOf(A, "contacts").at(-1), 15000);
        hold(question.buttons.includes("Allow") && question.buttons.includes("Not now"), `its buttons: ${question.buttons.join(", ") || "none"}`);
        await shot(A, "allows-contacts-question");
        return `the dock's bar: "${question.dock}"; Contacts: "${question.text}"`;
    });
    await step(`${allows} presses Allow: the sheet goes, and "${nick}" is found as ${peer}`, async () => {
        const sheet = sheetOf(A);
        hold(sheet, "the sheet is not up");
        for (const button of ["Allow", "Not now"]) {
            const box = await sheet.locator("button:visible", { hasText: new RegExp(`^${button}$`) }).boundingBox();
            hold(box.height >= 44, `${button} is ${box.height} px high`);
        }
        await press(sheet.locator("button:visible", { hasText: /^Allow$/ }));
        await wait("the sheet to go", () => !sheetOf(A), 10000);
        await wait(`${peer} in the picker`, () => person(A, peer).isVisible(), 15000);
        return `the row says: ${flat(await person(A, peer).innerText())}`;
    });
    await step(`${allows}: from then typing finds the nickname with no press and no question`, async () => {
        await filterBox(A).fill("");
        await wait("the row to go", async () => (await person(A, peer).count()) === 0, 5000);
        await filterBox(A).pressSequentially(nick, { delay: 30 });
        await wait(`${peer} in the picker`, () => person(A, peer).isVisible(), 10000);
        hold((await search(A).count()) === 0, 'the "Search my contacts" button is still shown');
        hold(sheetsOf(A, "contacts").length === 1, "Contacts asked again");
    });
    await step(`${allows} picks ${peer} and sends a first message: Sent`, async () => {
        await press(person(A, peer));
        await send(A, "hello from the one who allowed");
        A.atFirstMessage = A.asked.length;
    });
    console.log(`WHAT ${allows} WAS ASKED AFTER THE FIRST OPEN (in order):`);
    printAsked(A, A.told);
    say(A.asked.every((q) => !q.deadEnd), `${allows}: no question without a button of its own`, A.asked.filter((q) => q.deadEnd).map((q) => `${q.app}: ${q.text}`).join(" | "));

    // ============================================================ Not now
    N.told = N.asked.length;
    await step(`${refuses}: "New message", types a name, presses "Search my contacts": Contacts' question, with Allow and Not now`, async () => {
        await press(F(N).locator('[data-testid="nav-new"]'));
        await wait("the picker", () => filterBox(N).isVisible());
        await filterBox(N).pressSequentially("somebody", { delay: 30 });
        await quiet(N, undefined, 2500, "typing a name");
        await wait("the button", () => search(N).isVisible(), 5000);
        await press(search(N));
        const q = await wait("Contacts' sheet", () => sheetsOf(N, "contacts").at(-1), 15000);
        hold(q.buttons.includes("Allow") && q.buttons.includes("Not now"), `its buttons: ${q.buttons.join(", ") || "none"}`);
    });
    await step(`${refuses} presses Contacts' own Not now: the sheet goes, and Chat says what that means`, async () => {
        await press(sheetOf(N).locator("button:visible", { hasText: /^Not now$/ }));
        await wait("the sheet to go", () => !sheetOf(N), 10000);
        const said = F(N).locator('[data-testid="contacts-refused"]');
        await wait("Chat's words", () => said.isVisible(), 10000);
        await shot(N, "refuses-after-not-now");
        return `Chat says: "${flat(await said.innerText())}"`;
    });
    await step(`${refuses} types on: no question again, and the exact account name ${peer} is found`, async () => {
        await filterBox(N).fill("");
        await filterBox(N).pressSequentially(nick, { delay: 30 });
        await quiet(N, undefined, 2000, "typing after Not now");
        await filterBox(N).fill("");
        await filterBox(N).pressSequentially(peer, { delay: 30 });
        await wait(`${peer} in the picker`, () => person(N, peer).isVisible(), 15000);
        hold(await person(N, peer).isEnabled(), `${peer} cannot be pressed`);
    });
    await step(`${refuses} picks ${peer} and sends a first message: Sent`, async () => {
        await press(person(N, peer));
        await send(N, "hello from the one who said not now");
        N.atFirstMessage = N.asked.length;
    });
    await step(`${refuses}: New message once more in the same session: Contacts asks nothing again`, async () => {
        // (A phone's width shows the conversation alone: back to the list first.)
        await press(F(N).locator('[data-testid="back"]'));
        await press(F(N).locator('[data-testid="nav-new"]'));
        await wait("the picker", () => filterBox(N).isVisible());
        await filterBox(N).pressSequentially("another", { delay: 30 });
        // (Profiles' one question may come here: the sheet now lists somebody the account talks to. It is not Contacts'.)
        await quiet(N, "contacts", 2500, "typing in a second New message");
        hold(sheetsOf(N, "contacts").length === 1, `Contacts asked ${sheetsOf(N, "contacts").length} times`);
    });
    console.log(`WHAT ${refuses} WAS ASKED AFTER THE FIRST OPEN (in order):`);
    printAsked(N, N.told);
    // (Profiles asks once, later: when Chat first lists the people the account talks to, which is after there is a conversation.)
    for (const d of [A, N]) {
        const before = d.asked.slice(0, d.atFirstMessage ?? d.asked.length).filter((q) => q.app === "profiles" && /^@chat\b/.test(q.dock));
        say(d.atFirstMessage !== undefined && before.length === 0, `${d.account}: Profiles asked nothing for Chat before the first message was sent`, before.map((q) => q.during).join(" | "));
    }
    say(sheetsOf(N, "contacts").length === 1, `${refuses}: Contacts asked once in the session, after a press that said so`, `${sheetsOf(N, "contacts").length} time(s)`);
    say(N.asked.every((q) => !q.deadEnd), `${refuses}: no question without a button of its own`);

    // ============================================================ the one written to
    await step(`${peer} has two message requests, one from each`, async () => {
        const rows = F(P).locator('[data-testid="request-row"]');
        await wait("two requests", async () => (await rows.count()) === 2, 60000);
        const text = flat(await F(P).locator("body").innerText());
        hold([allows, refuses].every((name) => textsOf(name).some((one) => text.includes(one))), `the page says: ${text.slice(0, 300)}`);
    });
    await sleep(1500);
    console.log(`WHAT ${peer} WAS ASKED, all of the walk (in order):`);
    printAsked(P);
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
}
await finish(failed);
