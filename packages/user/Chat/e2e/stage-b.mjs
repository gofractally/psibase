// stage-b.mjs: THE MAILBOX BETWEEN ACCOUNTS, AND A SECOND DEVICE OF ONE OF THEM, as brand-new accounts, in Home, on a
// chain started as an operator starts one, in Chromium or in Playwright's WebKit (chat-lib.mjs: the browser, the
// devices with a software passkey each, the sign-up, the sign-in on a second device, the app opened, a question put
// to the chain by the account's own page, the end of a run).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//       node packages/user/Chat/e2e/stage-b.mjs <https-port>
//
// NEEDS: the Chat package installed; the host's sign-up open with three invitations.
//
// WHAT IT HOLDS, and no other walk of this folder does (what the others hold is only walked here, to get there: a
// first open, a first message by the exact name, a request accepted, the unread mark, the thread after a reload):
//   - THE CHAT KEYS ARE ON THE CHAIN FOR ANOTHER PERSON TO FIND: each account's row (its version and two keys) is read
//     by the OTHER account, signed in, from its own Chat page.
//   - DELIVERED: the sender's bubble says so once a device of the receiver has the message, with nothing answered.
//   - A REACTION, and A REPLY WITH ITS QUOTE, are on the other side's page.
//   - AWAY: with the receiver's page gone a message stays Sent, and each one is a transaction of the sender's device;
//     he comes back: all of them, in order, and Delivered on her side.
//   - A SECOND DEVICE of the same account (a new browser context that has the first one's passkey, signed in by
//     today's sign-in page): Chat opens with no first-use screen and no question, the chain's key row is the one it
//     was, what was written while no device of the account was there arrives, in order, and an answer written there
//     reaches the other side and makes her bubbles say Read.
//   - A DRAFT that was not sent is in the field after a reload; A MESSAGE DELETED "for me" stays gone after one.
//   - A PICTURE ATTACHED is drawn on the other side from a blob, at its own size.
//   - FILES' QUESTION CLOSED UNANSWERED (Home's "×" on the sheet): Chat says what Files asks and does not ask again
//     by itself; "Ask me again" asks.
//   - A GROUP OF THREE: a member removed gets no later line, has no field to write in, and is told; a member who
//     leaves: the group's lines say so on every side.
//   - DARK AND LIGHT chosen in Home's Settings: Chat's page follows.
//   - A PHONE'S WIDTH: the list and the conversation each fill the frame, and what is pressed there is 44 px or more.
//   - EVERY TRANSACTION a device of the walk pushed was applied.
//
// WHAT IT SAYS AND DOES NOT HOLD: the mailbox's own rows on the chain. The node answers them to nobody but the account
// signed in to chat, and the account's own page is not that: the walk asks once and prints NOT RUN with the node's
// line. "Read" is not held here: reading sends nothing (tonight.mjs holds that), a bubble says Read after an answer.
//
// Three NEW accounts each run (names with a digit; readable, or hashed with HASHED_USER=1: an account the page or the
// chain shows is compared under either of its texts). PASS / FAIL lines; exit 1 on any FAIL, on a RED (a press on
// something that is not in the window) and on a refused passkey prompt. Pictures: the run folder (chat-lib.mjs).
import path from "node:path";
import zlib from "node:zlib";

import { leaveSettings } from "../../Home/ui/e2e/settings-steps.mjs";
import { appFrame, byAccount, chainSays, finish, isAccount, kindWords, launch, newDevice, openApp, openChat, originOf, press, runFolder, saysAccount, sheetOf, signIn, signUp, sleep, TAG, testName, textsOf, until } from "./chat-lib.mjs";

const SHOTS = runFolder("stage-b");

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const shot = (d, name) => d.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }).catch(() => undefined);
const F = (d) => appFrame(d, "chat");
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
 * For as long as the device is open, the questions other apps put over Chat are answered by the sheet's own buttons,
 * and kept in `d.asked`: as a person who agrees (the sheet's own "Allow ..."), or, for as many questions as
 * `d.putsOff` says, as one who answers nothing and closes the sheet (Home's own "×" on it). (Which questions a first
 * run raises is first-run.mjs's proof.)
 */
const watch = (d) => {
    const answers = new WeakMap();
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (!(await allow.count())) continue;
                // (The answer to a sheet is chosen once: a press that did nothing is made again on the same thing.)
                if (!answers.has(sheet)) {
                    answers.set(sheet, d.putsOff ? "off" : "allow");
                    if (d.putsOff) d.putsOff--;
                    d.asked.push({ app: new URL(sheet.url()).host.split(".")[0], text: flat(await sheet.locator("body").innerText({ timeout: 2000 }).catch(() => "")), answer: answers.get(sheet) });
                }
                const button = answers.get(sheet) === "off" ? d.page.locator("#ask #ask-x") : allow;
                await press(button);
                // (A press that came before the sheet's script listened does nothing: it is looked at again.)
                await until("the sheet to go", () => sheetOf(d) !== sheet || sheet.isDetached(), 3000, 100).catch(() => undefined);
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
/** A device, with what this walk counts: the transactions its pages pushed, and what the node answered each. */
const device = async (browser, options) => {
    const d = await newDevice(browser, { width: 1280, height: 800, ...options });
    devices.push(d);
    d.closed = false;
    d.asked = [];
    d.pushed = 0;
    d.answers = [];
    d.context.on("request", (r) => {
        if (r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) d.pushed++;
    });
    d.context.on("response", async (r) => {
        if (r.request().method() !== "POST" || !new URL(r.url()).pathname.endsWith("/push_transaction")) return;
        const text = await r.text().catch(() => "");
        let outcome;
        try {
            outcome = JSON.parse(text)?.outcome;
        } catch {
            // (not JSON: said as it is)
        }
        d.answers.push({ status: r.status(), outcome, said: flat(text).slice(0, 200) });
    });
    watch(d);
    return d;
};
const away = async (d) => {
    d.closed = true;
    await d.watching;
    await d.close();
    devices.splice(devices.indexOf(d), 1);
};

const SENT = ["sent", "delivered", "read"];
const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(byAccount("person", "data-person", account));
const member = (d, account) => F(d).locator(byAccount("member", "data-member", account));
/** The words of an account in a row's text, under either of its texts. */
const named = (account) => new RegExp(textsOf(account).map((text) => text.replace(/[.*+?^${}()|[\]\\#]/g, "\\$&")).join("|"));
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
const texts = async (d) => (await F(d).locator('[data-testid="message"] p.text').allInnerTexts()).map(flat);
/** The thread as it is drawn: each line's words and, for the device's own, its state. */
const thread = async (d) => (await F(d).locator('[data-testid="message"]').evaluateAll((rows) => rows.map((r) => `${r.querySelector("p.text")?.textContent ?? ""}${r.dataset.state ? ` [${r.dataset.state}]` : ""}`))).join(" | ");
const type = async (d, text) => {
    const box = at(d, "composer-text");
    await wait("the field to write in", () => box.isVisible());
    await press(box);
    await box.pressSequentially(text, { delay: 5 });
};
/** Writes `text` and presses Send; waits until its bubble says one of `states`. Its state. */
const send = async (d, text, states = SENT) => {
    await type(d, text);
    await press(at(d, "send"));
    await wait(`the bubble of "${text}" to say one of: ${states.join(", ")}`, async () => states.includes(await stateOf(d, text)), 40000);
    return stateOf(d, text);
};
const convOf = (d) => F(d).locator('[data-testid="conversation"]').first().getAttribute("data-conv");
const openConv = async (d, conv) => {
    const open = F(d).locator(`[data-testid="conversation"][data-conv="${conv}"]`);
    if (await open.count()) return;
    const row = F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
    await wait("the conversation's row", () => row.isVisible(), 60000);
    await press(row);
    await wait("the conversation", () => open.isVisible(), 20000);
};
/** The tab is loaded again, as a person's reload: Chat's own screens, and the conversation it was at. */
const reload = async (d, conv) => {
    await d.page.reload();
    await wait("Chat after the reload", async () => ((await F(d)?.locator('[data-testid="shell"]').count()) ? true : undefined), 90000);
    await openConv(d, conv);
};
/** The request or the conversation that `title` names, taken as it came: accepted, or opened. How it came. */
const take = async (d, title) => {
    const request = F(d).locator('[data-testid="request-row"]', { hasText: title });
    const known = F(d).locator('[data-testid="conv-row"]', { hasText: title });
    const how = await wait("a request or a conversation", async () => ((await request.first().isVisible()) ? "a request" : (await known.first().isVisible()) ? "a conversation" : undefined), 90000);
    if (how === "a request") await press(request.first().locator("button", { hasText: /^Accept$/ }));
    else await press(known.first());
    await wait("the conversation", () => F(d).locator('[data-testid="conversation"]').isVisible(), 30000);
    return how;
};
/** The row the chain keeps of an account's chat keys, as `asker` (another account, or the same on another device) is told it by its own Chat page. */
const keysOf = async (asker, name) => (await chainSays(asker, "chat", `{ keys(account: "${name}") { account version encKey signKey setAt } }`)).keys;
const sysLines = async (d) => (await F(d).locator('[data-testid="system-line"]').allInnerTexts()).map((t) => flat(t).replace(/ \d\d:\d\d$/, ""));
/** A small valid PNG (RGB, random dots, so that it is a few hundred bytes whatever the compression). */
const tinyPng = (width, height) => {
    const raw = Buffer.alloc((width * 3 + 1) * height);
    for (let y = 0; y < height; y++) for (let x = 0; x < width * 3; x++) raw[y * (width * 3 + 1) + 1 + x] = Math.floor(Math.random() * 256);
    const chunk = (kind, data) => {
        const body = Buffer.concat([Buffer.from(kind, "latin1"), data]);
        const head = Buffer.alloc(4);
        head.writeUInt32BE(data.length);
        const sum = Buffer.alloc(4);
        sum.writeUInt32BE(zlib.crc32(body) >>> 0);
        return Buffer.concat([head, body, sum]);
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(width, 0);
    header.writeUInt32BE(height, 4);
    header.set([8, 2, 0, 0, 0], 8);
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
};

// ------------------------------------------------------------------ the walk

const [alice, bob, carol] = [testName("a"), testName("b"), testName("c")];
console.log(`${TAG} accounts: ${alice}, ${bob} (who gets a second device), ${carol} (the third of the group)   chain: ${originOf("home")}`);
console.log(`${TAG} ${kindWords(alice, bob, carol)}`);
const browser = await launch();
const A = await device(browser, { label: "alice" });
let B = await device(browser, { label: "bob" });
const first = { bob: B };
const keys = {};
let conv;

try {
    // ============================================================ to get there (held by the other walks)
    for (const [d, name] of [[A, alice], [B, bob]]) {
        if (!(await step(`${name} signs up and opens Chat for the first time: the empty list`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 60000);
        }))) throw new Error("stopped");
    }

    // ============================================================ the keys, for another person to find
    for (const [asker, name] of [[A, bob], [B, alice]])
        await step(`the chain has ${name}'s chat keys, and says them to ${asker.account}, signed in, from its own Chat page`, async () => {
            const row = await keysOf(asker, name);
            hold(row && isAccount(row.account, name) && row.version === 1 && /^[0-9a-f]{66}$/.test(row.encKey) && /^[0-9a-f]{66}$/.test(row.signKey) && row.encKey !== row.signKey, `the row: ${JSON.stringify(row)}`);
            hold(Object.values(keys).every((other) => other.encKey !== row.encKey && other.signKey !== row.signKey), "two accounts have one key");
            keys[name] = row;
            return `account ${row.account}, version ${row.version}, sealing key ${row.encKey.slice(0, 12)}…, signing key ${row.signKey.slice(0, 12)}…`;
        });
    {
        const said = await chainSays(A, "chat", `{ inbox(user: "${alice}", first: 50) { edges { node { id from size } } } }`).then(
            (data) => ({ rows: data.inbox.edges.length }),
            (e) => ({ why: String(e.message ?? e).split("\n")[0] }),
        );
        if (said.why) console.log(`NOT RUN the mailbox's rows on the chain (a mail waits there while the receiver is away and is gone once a device of his took it): the node answers them to nobody but the account signed in to chat, and ${alice}'s own Chat page asking for her own is told: "${said.why}"`);
        else note(`the node answered ${alice}'s own page for her mailbox: ${said.rows} row(s). This walk holds nothing by it.`);
    }

    // ============================================================ a first message, accepted (held by the other walks)
    if (!(await step(`${alice} writes "hello bob" to ${bob} by the exact name; ${bob} accepts the request and has it`, async () => {
        await press(at(A, "nav-new"));
        await wait("the picker", () => at(A, "people-filter").isVisible());
        await at(A, "people-filter").pressSequentially(bob, { delay: 25 });
        await wait(`${bob} in the picker`, () => person(A, bob).isVisible(), 20000);
        await press(person(A, bob));
        const state = await send(A, "hello bob");
        conv = { [A.label]: await convOf(A) };
        const how = await take(B, named(alice));
        await wait("the message", () => msg(B, "hello bob").first().isVisible(), 30000);
        conv[B.label] = await convOf(B);
        return `her bubble said ${state}; it came to ${bob} as ${how}`;
    }))) throw new Error("stopped");

    // ============================================================ Delivered
    await step(`${alice}'s next message, with ${bob}'s page open and nothing answered: her bubble says Delivered`, async () => {
        await send(A, "are you there");
        await wait("Delivered", async () => (await stateOf(A, "are you there")) === "delivered", 40000);
        await wait("the message on his page", () => msg(B, "are you there").first().isVisible(), 30000);
        return `"are you there": ${await stateOf(A, "are you there")}; "hello bob": ${await stateOf(A, "hello bob")}`;
    });

    // ============================================================ a reaction, a reply with its quote
    await step(`${bob} reacts to "hello bob" and answers it with a quote: ${alice}'s page shows the quote and the reaction`, async () => {
        const line = msg(B, "hello bob").first();
        await line.hover();
        await press(line.locator('[data-testid="message-more"]'));
        await press(line.locator('[data-testid="message-actions"] button[aria-label^="React"]').first());
        await wait("his own reaction under the line", () => line.locator('[data-testid="reaction"]').first().isVisible(), 20000);
        if (!(await line.locator('[data-testid="message-actions"]').count())) {
            await line.hover();
            await press(line.locator('[data-testid="message-more"]'));
        }
        await press(line.locator('[data-testid="message-actions"] button', { hasText: "Reply" }));
        await wait("the bar that says what is answered", () => at(B, "reply-bar").isVisible(), 10000);
        const bar = flat(await at(B, "reply-bar").innerText());
        hold(bar.includes("hello bob"), `the bar says: ${bar}`);
        await send(B, "hi alice");
        const reply = msg(A, "hi alice").first();
        await wait("the reply on her page", () => reply.isVisible(), 60000);
        const quote = flat(await reply.locator('[data-testid="reply-quote"]').innerText());
        hold(quote.includes("hello bob") && !quote.includes("hi alice"), `the quote says: ${quote}`);
        const reaction = msg(A, "hello bob").first().locator('[data-testid="reaction"]');
        await wait("the reaction on her page", () => reaction.first().isVisible(), 60000);
        hold((await msg(A, "are you there").first().locator('[data-testid="reaction"]').count()) === 0, "the reaction is under another line as well");
        await shot(A, "alice-quote-and-reaction");
        return `the reply quotes "${quote}"; under her "hello bob": ${flat(await reaction.first().innerText())}; her bubbles now: ${await thread(A)}`;
    });

    // ============================================================ away, and back
    await step(`${bob}'s page is gone: two messages of ${alice}'s stay Sent, and each is a transaction of her device`, async () => {
        await B.page.goto("about:blank");
        const pushed = A.pushed;
        hold((await send(A, "offline one", ["sent"])) === "sent" && (await send(A, "offline two", ["sent"])) === "sent", "not Sent");
        // (For four seconds nothing takes them: they do not go past Sent.)
        await sleep(4000);
        hold((await stateOf(A, "offline one")) === "sent" && (await stateOf(A, "offline two")) === "sent", `with nobody there they say: ${await stateOf(A, "offline one")}, ${await stateOf(A, "offline two")}`);
        hold(A.pushed - pushed >= 2, `her device pushed ${A.pushed - pushed} transaction(s) for two messages`);
        return `her device pushed ${A.pushed - pushed} transactions for the two`;
    });
    await step(`${bob} opens Chat again on that device: both are there, in order, and ${alice}'s bubbles say Delivered`, async () => {
        const pushed = B.pushed;
        await openChat(B);
        await openConv(B, conv[B.label]);
        await wait("the two messages", async () => (await texts(B)).includes("offline two"), 60000);
        const seen = await texts(B);
        hold(seen.join("|").endsWith("offline one|offline two"), `his thread: ${seen.join(" | ")}`);
        await wait("Delivered on her side", async () => (await stateOf(A, "offline one")) === "delivered" && (await stateOf(A, "offline two")) === "delivered", 60000);
        return `his thread: ${seen.join(" | ")}; his device pushed ${B.pushed - pushed} transaction(s) to take them and say so`;
    });

    // ============================================================ a second device of the same account
    let came;
    await step(`every device of ${bob}'s is closed: two more of ${alice}'s stay Sent`, async () => {
        await away(B);
        hold((await send(A, "offline three", ["sent"])) === "sent" && (await send(A, "offline four", ["sent"])) === "sent", "not Sent");
        await sleep(4000);
        hold((await stateOf(A, "offline three")) === "sent" && (await stateOf(A, "offline four")) === "sent", `with nobody there they say: ${await stateOf(A, "offline three")}, ${await stateOf(A, "offline four")}`);
    });
    if (!(await step(`${bob} signs in on a SECOND DEVICE (a new browser context that has his passkey; today's sign-in page) and opens Chat: no first-use screen, no question, and the chain's key row is the one it was`, async () => {
        B = await device(browser, { label: "bob2", carries: first.bob });
        const button = await signIn(B, bob);
        const t0 = Date.now();
        const f = await openChat(B);
        const opened = Date.now() - t0;
        hold(!B.setUp.has(f) && (await f.locator('[data-testid^="gate-"]').count()) === 0, `the second device was shown a first-use screen: ${flat(await f.locator("body").innerText()).slice(0, 200)}`);
        hold(B.asked.length === 0, `the second device was asked: ${JSON.stringify(B.asked)}`);
        const now = await keysOf(B, bob);
        const was = keys[bob];
        hold(was && now.version === was.version && now.encKey === was.encKey && now.signKey === was.signKey && now.setAt === was.setAt, `the key row changed: ${JSON.stringify(was)} -> ${JSON.stringify(now)}`);
        return `the sign-in page's button said "${button}"; Chat's own screens ${opened} ms after its address was asked for; key row version ${now.version}, set at ${now.setAt}, as before; this device pushed ${B.pushed} transaction(s) to get here`;
    }))) throw new Error("stopped");
    await step(`on the second device what ${alice} wrote meanwhile arrives, in order; he answers from there: she has the answer, and her two bubbles say Read`, async () => {
        came = await take(B, named(alice));
        await wait("the two messages", async () => (await texts(B)).includes("offline four"), 60000);
        const seen = await texts(B);
        hold(seen.join("|").endsWith("offline three|offline four"), `the thread there: ${seen.join(" | ")}`);
        conv[B.label] = await convOf(B);
        // (Said, not held: what her bubbles say while he has them and has not answered. What comes as a request gets no Delivered mark.)
        const meanwhile = `${await stateOf(A, "offline three")}, ${await stateOf(A, "offline four")}`;
        await send(B, "from my second device");
        await wait("his answer on her page", () => msg(A, "from my second device").first().isVisible(), 60000);
        await wait("Read on her side", async () => (await stateOf(A, "offline three")) === "read" && (await stateOf(A, "offline four")) === "read", 60000);
        await shot(B, "bob-second-device");
        return `it came as ${came}; the thread there: ${seen.join(" | ")} (what was said before is on the first device); her bubbles while he had not answered: ${meanwhile}; after his answer: read, read`;
    });

    // ============================================================ a draft, and a reload
    await step(`${alice} types a draft and does not send it, then reloads: the thread with its states and the draft are there`, async () => {
        await type(A, "a draft not sent");
        // (The plugin is told the draft a moment after the last key: the list's row says it then.)
        await wait("the draft to be kept", async () => flat(await F(A).locator(`[data-testid="conv-row"][data-conv="${conv[A.label]}"]`).innerText()).includes("a draft not sent"), 5000).catch(() => undefined);
        const before = await thread(A);
        await reload(A, conv[A.label]);
        await wait("the same thread", async () => (await thread(A)) === before, 30000).catch(() => undefined);
        const after = await thread(A);
        hold(after === before, `before: ${before} ; after: ${after}`);
        await wait("the draft", async () => (await at(A, "composer-text").inputValue()) === "a draft not sent", 15000).catch(() => undefined);
        const draft = await at(A, "composer-text").inputValue();
        hold(draft === "a draft not sent", `the field holds "${draft}"`);
        return `the thread: ${after}; the field holds "${draft}"`;
    });

    // ============================================================ delete for me
    await step(`${alice} deletes "offline one" for herself: it is gone, and still gone after a reload`, async () => {
        const line = msg(A, "offline one").first();
        await line.hover();
        await press(line.locator('[data-testid="message-more"]'));
        await press(line.locator('[data-testid="message-actions"] button', { hasText: "Delete for me" }));
        await press(line.locator('[data-testid="message-actions"] button', { hasText: "Delete it on my devices" }));
        await wait("the message to go", async () => (await msg(A, "offline one").count()) === 0, 15000);
        hold((await msg(A, "offline two").count()) === 1, "another line went with it");
        await reload(A, conv[A.label]);
        await wait("the thread", async () => (await msg(A, "offline two").count()) > 0, 30000);
        hold((await msg(A, "offline one").count()) === 0, "it is back after the reload");
        return `after the reload: ${await thread(A)}`;
    });

    // ============================================================ a picture
    await step(`${alice} attaches a small PNG and sends it: ${bob}'s page draws it from a blob, 12 by 12`, async () => {
        // (The draft is taken out: the field is empty for what follows.)
        await at(A, "composer-text").fill("");
        const png = tinyPng(12, 12);
        await at(A, "file-input").setInputFiles({ name: "dots.png", mimeType: "image/png", buffer: png });
        await wait("the file in the field's bar", () => at(A, "picked").isVisible(), 10000);
        const picked = flat(await at(A, "picked").innerText());
        hold(picked.includes("dots.png"), `the bar says: ${picked}`);
        await press(at(A, "send"));
        const mine = F(A).locator('[data-testid="message"]:has([data-testid="attachment-picture"])');
        await wait("her own picture", () => mine.first().isVisible(), 30000);
        await wait("Sent", async () => SENT.includes(await mine.first().getAttribute("data-state")), 40000);
        const theirs = F(B).locator('[data-testid="message"] [data-testid="attachment-picture"]');
        await wait("the picture on his page", () => theirs.first().isVisible(), 60000);
        const drawn = await wait("the picture to be drawn", async () => {
            const d = await theirs.first().evaluate((img) => ({ src: img.src.slice(0, 5), width: img.naturalWidth, height: img.naturalHeight, complete: img.complete }));
            return d.complete && d.width > 0 ? d : undefined;
        }, 20000);
        hold(drawn.src === "blob:" && drawn.width === 12 && drawn.height === 12, JSON.stringify(drawn));
        await shot(B, "bob-picture");
        return `the PNG is ${png.length} bytes; the bar said "${picked}"; his page's picture: ${drawn.src}…, ${drawn.width}x${drawn.height}`;
    });

    // ============================================================ Files' question, put off once
    const C = await device(browser, { label: "carol" });
    if (!(await step(`${carol} signs up, presses "Set up Chat" and closes Files' question unanswered (the sheet's "×"): Chat says what Files asks, does not ask again by itself, and asks again when she presses "Ask me again"`, async () => {
        await signUp(C, carol);
        C.putsOff = 1;
        await openApp(C, "chat");
        const setUp = at(C, "gate-setup").locator("button");
        await wait(`"Set up Chat"`, () => setUp.isVisible(), 90000);
        await press(setUp);
        const gate = at(C, "gate-grant");
        await wait("the screen that says what Files asks", () => gate.isVisible(), 60000);
        const said = flat(await gate.innerText());
        const [question] = C.asked;
        hold(question?.app === "ipfs" && question.answer === "off", `what she was asked: ${JSON.stringify(C.asked)}`);
        hold(!/needs-user|could not start/i.test(said) && said.includes("Ask me again"), `it says: ${said}`);
        await shot(C, "carol-put-off");
        // (For three seconds nothing asks again by itself.)
        await sleep(3000);
        hold((await gate.isVisible()) && !sheetOf(C) && C.asked.length === 1, `the question came back, or the screen went, without her press: ${JSON.stringify(C.asked.map((q) => q.answer))}`);
        await press(gate.locator("button", { hasText: "Ask me again" }));
        await wait("the empty list", () => at(C, "list-empty").isVisible(), 90000);
        hold(C.asked.length === 2 && C.asked[1].app === "ipfs" && C.asked[1].answer === "allow", `what she was asked: ${JSON.stringify(C.asked.map((q) => `${q.app}: ${q.answer}`))}`);
        const row = await keysOf(A, carol);
        hold(row?.version === 1 && isAccount(row.account, carol), `her key row, as ${alice} is told it: ${JSON.stringify(row)}`);
        return `Files asked: "${question.text.slice(0, 160)}"; closed unanswered, Chat says: "${said}"; asked again and allowed: the list, and her keys are on the chain`;
    }))) throw new Error("stopped");

    // ============================================================ a group: a member removed, a member leaving
    const group = `trio ${Math.random().toString(36).slice(2, 6)}`;
    if (!(await step(`${alice} makes the group "${group}" with ${bob} and ${carol} and says hello: both have it`, async () => {
        await press(at(A, "nav-new-group"));
        await wait("the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill(group);
        for (const name of [bob, carol]) {
            if (!(await at(A, "people-filter").isVisible())) await press(at(A, "group-add"));
            await wait("the search", () => at(A, "people-filter").isVisible());
            await at(A, "people-filter").fill(name);
            await wait(`${name} in the results`, () => person(A, name).isVisible(), 20000);
            await press(person(A, name));
        }
        await wait("three members in the form", async () => (await at(A, "group-member").count()) === 3);
        await press(at(A, "group-create"));
        await wait("the group's sheet", () => at(A, "info").isVisible(), 60000);
        await wait("three members", async () => (await at(A, "member").count()) === 3);
        await press(at(A, "info-back"));
        await wait("the group's conversation", () => at(A, "composer-text").isVisible());
        await send(A, "hello trio");
        const how = {};
        for (const d of [B, C]) {
            how[d.label] = await take(d, group);
            await wait(`the message at ${d.account}`, () => msg(d, "hello trio").first().isVisible(), 60000);
        }
        return `it came to ${bob} as ${how[B.label]} and to ${carol} as ${how[C.label]}`;
    }))) throw new Error("stopped");
    await step(`${alice} removes ${carol} and writes again: ${bob} has the line, ${carol} has not; her page says she was removed and has no field to write in`, async () => {
        await press(at(A, "open-info"));
        await wait("the group's sheet", () => member(A, carol).isVisible());
        await press(member(A, carol).locator('[data-testid="member-remove"]'));
        await wait("two members", async () => (await at(A, "member").count()) === 2, 40000);
        await press(at(A, "info-back"));
        await wait("her page to say so", () => at(C, "left-bar").isVisible(), 60000);
        await send(A, "after carol left us");
        await wait(`the line at ${bob}`, () => msg(B, "after carol left us").first().isVisible(), 60000);
        // (For eight seconds, in which ${bob} had it: nothing of it comes to her.)
        await sleep(8000);
        hold((await msg(C, "after carol left us").count()) === 0, `${carol} was shown a line written after she was removed`);
        hold((await at(C, "composer").count()) === 0 && (await at(C, "composer-text").count()) === 0, `${carol} still has a field to write in`);
        const lines = await sysLines(C);
        hold(lines.some((l) => /removed/.test(l)), `her lines: ${lines.join(" / ")}`);
        await shot(C, "carol-removed");
        return `her page: "${flat(await at(C, "left-bar").innerText())}"; her lines: ${lines.join(" / ")}`;
    });
    await step(`${bob} leaves the group: the group's lines say so on ${alice}'s page, with who made it and who was removed, and his own page says he left`, async () => {
        await press(at(B, "open-info"));
        await press(at(B, "group-leave"));
        await press(at(B, "group-leave-sure"));
        await wait("the line that he left", async () => (await sysLines(A)).some((l) => saysAccount(l, bob) && /left the group/.test(l)), 60000);
        const a = await sysLines(A);
        hold(a.some((l) => /created the group/.test(l)) && a.some((l) => /removed/.test(l) && saysAccount(l, carol)), `${alice}'s lines: ${a.join(" / ")}`);
        const bar = at(B, "left-bar");
        const row = F(B).locator('[data-testid="conv-row"]', { hasText: group }).first();
        await wait("his page to say so", async () => {
            if (await bar.isVisible()) return true;
            if ((await row.isVisible()) && !(await F(B).locator('[data-testid="conversation"]').count())) await press(row);
            return undefined;
        }, 40000);
        const b = await sysLines(B);
        await shot(A, "alice-group-lines");
        return `${alice}: ${a.join(" / ")} ; ${bob}: "${flat(await bar.innerText())}", ${b.join(" / ")}`;
    });

    // ============================================================ dark and light
    const look = async (d, choice) => {
        const { page } = d;
        // (Appearance is in Home's Settings, General: the account's button in the bar, "Settings", the section's row.)
        if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page.locator("#me"));
        await press(page.locator('#panel-me.open [data-do="me-settings"]'));
        await page.locator("#settings:not([hidden])").waitFor({ timeout: 30000 });
        const general = page.locator('#settings .st-pane[data-section="general"]');
        if (!(await general.isVisible().catch(() => false))) await press(page.locator('#settings [data-settings-go="general"]'));
        await press(page.locator(`#settings [data-do="look-${choice}"]`));
        await page.locator(`#settings [data-do="look-${choice}"][aria-checked="true"]`).waitFor({ timeout: 30000 });
        await leaveSettings(page);
        // (How light a colour is, in percent: the L of `oklch(L C h)` as the browser says the page's colours, or of an rgb.)
        const lum = (c) => {
            const m = c.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0];
            return c.startsWith("oklch") || c.startsWith("oklab") || c.startsWith("lab") ? Math.round(m[0] * (c.includes("%") || m[0] > 1 ? 1 : 100)) : Math.round(((0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]) / 255) * 100);
        };
        const seen = await wait(`Chat's page to be ${choice}`, async () => {
            const r = await F(d).evaluate(() => ({ cls: document.documentElement.className, body: getComputedStyle(document.body).backgroundColor, ink: getComputedStyle(document.body).color }));
            return new RegExp(`\\b${choice}\\b`).test(r.cls) ? r : undefined;
        }, 30000);
        await shot(d, `alice-${choice}`);
        return { ...seen, ground: lum(seen.body), text: lum(seen.ink) };
    };
    await step(`${alice} chooses Dark, then Light, in Home's Settings: Chat's page follows each`, async () => {
        const dark = await look(A, "dark");
        hold(dark.ground < 30 && dark.text > 60, `dark: ${JSON.stringify(dark)}`);
        const light = await look(A, "light");
        hold(light.ground > 70 && light.text < 40, `light: ${JSON.stringify(light)}`);
        return `dark: class "${dark.cls}", ground ${dark.body} (${dark.ground}%), text ${dark.ink} (${dark.text}%); light: class "${light.cls}", ground ${light.body} (${light.ground}%), text ${light.ink} (${light.text}%)`;
    });

    // ============================================================ a phone's width
    await step(`at 390x844 the list and the conversation each fill the frame, the field to write in is in view, and what is pressed is 44 px or more`, async () => {
        await A.page.setViewportSize({ width: 390, height: 844 });
        await openChat(A);
        await wait("the rows", () => F(A).locator(`[data-testid="conv-row"][data-conv="${conv[A.label]}"]`).isVisible(), 30000);
        const measure = (rootSel) =>
            F(A).evaluate((rootSel) => {
                const box = (el) => {
                    const r = el.getBoundingClientRect();
                    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), bottom: Math.round(r.bottom) };
                };
                const root = document.querySelector(rootSel);
                const targets = [...document.querySelectorAll("button, a[href], textarea, input:not([hidden]):not([type=file]), select")]
                    .filter((el) => el.getClientRects().length && getComputedStyle(el).visibility !== "hidden")
                    .map((el) => ({ what: (el.getAttribute("aria-label") || el.getAttribute("data-testid") || el.textContent || el.tagName).trim().replace(/\s+/g, " ").slice(0, 30), ...box(el) }));
                return { frame: { w: innerWidth, h: innerHeight }, root: root ? box(root) : null, panes: document.querySelectorAll('[data-testid="pane-list"], [data-testid="pane-main"]').length, overflowX: document.documentElement.scrollWidth - innerWidth, targets };
            }, rootSel);
        const small = (m) => m.targets.filter((t) => t.w < 44 || t.h < 44);
        const list = await measure('[data-testid="pane-list"]');
        await shot(A, "phone-list");
        hold(list.panes === 1 && list.root?.w === list.frame.w && list.overflowX <= 0, `the list: ${JSON.stringify({ ...list, targets: undefined })}`);
        await press(F(A).locator(`[data-testid="conv-row"][data-conv="${conv[A.label]}"]`));
        await wait("the conversation", () => at(A, "composer-text").isVisible(), 20000);
        const c = await measure('[data-testid="conversation"]');
        const field = await F(A).evaluate(() => {
            const r = document.querySelector('[data-testid="composer"]').getBoundingClientRect();
            return { top: Math.round(r.top), bottom: Math.round(r.bottom), h: innerHeight };
        });
        await shot(A, "phone-conversation");
        hold(c.panes === 1 && c.root?.w === c.frame.w && c.overflowX <= 0, `the conversation: ${JSON.stringify({ ...c, targets: undefined })}`);
        hold(field.bottom <= field.h && field.top > 0, `the field to write in: ${JSON.stringify(field)}`);
        const tooSmall = [...small(list).map((t) => `list: ${t.what} ${t.w}x${t.h}`), ...small(c).map((t) => `conversation: ${t.what} ${t.w}x${t.h}`)];
        hold(tooSmall.length === 0, `smaller than 44 px: ${tooSmall.join("; ")}`);
        return `frame ${list.frame.w}x${list.frame.h}; the list ${list.root.w}x${list.root.h} with ${list.targets.length} things to press; the conversation ${c.root.w}x${c.root.h} with ${c.targets.length}; the field ${field.top}..${field.bottom} of ${field.h}`;
    });

    // ============================================================ what the node answered the walk's transactions
    const all = [...new Set([first.bob, ...devices])];
    const refused = all.flatMap((d) => d.answers.filter((a) => a.status !== 200 || a.outcome !== "ok").map((a) => `${d.label}: HTTP ${a.status}, outcome ${a.outcome}: ${a.said}`));
    const answered = all.reduce((n, d) => n + d.answers.length, 0);
    say(refused.length === 0 && answered > 0, `every transaction a device of the walk pushed was applied (${answered}: ${all.map((d) => `${d.label} ${d.answers.length}`).join(", ")})`, refused.slice(0, 4).join(" | "));
} catch (e) {
    if (e.message !== "stopped") say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
}
await finish(failed);
