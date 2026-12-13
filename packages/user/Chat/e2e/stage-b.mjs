// stage-b.mjs: Chat's stages A and B (and D as far as the mailbox carries it) in a headless Chromium, through
// the Home dock, against the scratch chain (~/agents/app/forum-build/chat/notes/README.md; chain-up.sh).
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/stage-b.mjs
//
// Three NEW accounts each run. Everything is pressed and typed in the app's frame and read from what the frame
// shows; the chain is asked directly where a step says so (pql-cli.mjs). PASS / FAIL / SKIP lines; exit 1 on FAIL.
//
// WHAT THE COSTS HERE ARE OF. Since stage C two devices whose pages are both open in the dock connect directly
// once a request is accepted, and what they then say to each other costs no transaction: every step from B3 on
// that has both pages open measures THAT (its COST line says DIRECT, from what was counted). The mailbox's own
// costs are measured in one step (B3m) with the other side AWAY each time, which is when the mailbox is used:
// those lines say MAILBOX, and the step fails if no transaction was counted.
// Pictures: ~/agents/app/forum-build/chat/logs/stage-b/.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { execFileSync } from "node:child_process";

import { launch, newDevice, signUp, signIn, openApp, appFrame, fund, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/stage-b";
fs.mkdirSync(SHOTS, { recursive: true });
const UPTO = Number(process.env.UPTO ?? 99);

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const skip = (what, why) => console.log(`SKIP ${what}: ${why}`);
const note = (text) => console.log(`     ${text}`);
const step = async (what, fn) => {
    const t0 = Date.now();
    for (const d of devices) d.doing = what.slice(0, 70);
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        // What each device shows when a step fails: a picture, and the words of the app's frame and of a sheet.
        for (const d of devices) {
            await d.page.screenshot({ path: path.join(SHOTS, `fail-${failed}-${d.label}.png`) }).catch(() => undefined);
            fs.writeFileSync(path.join(SHOTS, `fail-${failed}-${d.label}.log`), `${d.log.join("\n")}\n\npushed: ${JSON.stringify(d.pushed)}\n`);
            const frame = appFrame(d, "chat");
            const sheet = d.page.frames().find((f) => f.url().includes("/approve.html"));
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}${sheet ? ` | sheet ${sheet.url()}: ${flat(await sheet.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 300)}` : ""}`);
            const errors = d.log.filter((l) => /^\[(console\.error|pageerror|http )/.test(l)).slice(-5);
            if (errors.length) note(`${d.label} errors: ${errors.join(" | ")}`);
        }
        if (process.env.KEEP_GOING !== "1") throw new Error("stopped (a step failed)");
        return false;
    }
};
/** Every device of the walk (for the pictures of a failure). */
const devices = [];
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const flat = (text) => text.replace(/\s+/g, " ").trim();

// ------------------------------------------------------------------ the chain, asked directly

/** One query of Chat's query service (pql only), as `token`'s account or as nobody. */
const chat = (query, token) => {
    const out = execFileSync(process.execPath, ["--experimental-transform-types", "--no-warnings", path.join(HERE, "pql-cli.mjs"), originOf("chat"), query, ...(token ? [token] : [])], { encoding: "utf8" });
    const answer = JSON.parse(out);
    if (answer.errors?.length) throw new Error(`chat's query service: ${answer.errors[0].message}`);
    return answer.data;
};
/** The account's key roots as the chain has them (the service key-roots, asked as nobody): Chat keeps no key of its own. */
const tokensEver = new Set();
const keysOf = (account) => {
    // (The key roots are read by a signed-in account: any token a device of this walk was seen to send.)
    for (const d of devices) for (const t of [d.chatToken, ...(d.seenTokens ?? [])]) if (t) tokensEver.add(t);
    let last = "no device has signed in yet";
    for (const token of [...tokensEver].reverse()) {
        const out = execFileSync("/usr/bin/curl", ["-s", "--resolve", `${new URL(originOf("key-roots")).host}:127.0.0.1`, `${originOf("key-roots")}/graphql`, "-H", "Content-Type: application/graphql", "-H", `Authorization: ${token}`, "-d", `{ roots(account: "${account}") { state roots { version encRoot sigRoot setAt } } }`], { encoding: "utf8" });
        const answer = JSON.parse(out);
        if (!answer.errors?.length) return answer.data.roots?.roots ?? null;
        last = answer.errors[0].message;
    }
    throw new Error(`key-roots: ${last}`);
};
/**
 * The mails in the account's inbox on the chain, asked AS THE ACCOUNT: with a token the device's own host sent the
 * node (the host's requests for chat are made in its worker, which this walk cannot watch, so the tokens seen for
 * the network's other apps are tried, the newest first, and the one chat takes is kept).
 */
const inboxOf = (device) => {
    const query = `{ inbox(user: "${device.account}", first: 50) { edges { node { id from size expires } } } }`;
    let last;
    for (const token of [device.chatToken, ...[...device.seenTokens].reverse()].filter(Boolean)) {
        try {
            const rows = chat(query, token).inbox.edges.map((e) => e.node);
            device.chatToken = token;
            return rows;
        } catch (e) {
            last = e;
        }
    }
    throw last ?? new Error("no token of the account's was seen");
};
/** The account's resources as `vserver` says them to the account itself (a token of the device's host, as above). */
const resources = async (device) => {
    let last = "no token of the account's was seen";
    for (const token of [device.vserverToken, ...[...device.seenTokens].reverse()].filter(Boolean)) {
        const r = await fetch(`${originOf("vserver")}/graphql`, {
            method: "POST",
            headers: { "Content-Type": "application/graphql", Authorization: token },
            body: `{ userResources(account: "${device.account}") { balance balanceUnits billingEvents } }`,
        });
        const j = await r.json().catch(() => null);
        if (j?.data?.userResources) {
            device.vserverToken = token;
            return j.data.userResources;
        }
        last = j?.errors?.[0]?.message ?? `HTTP ${r.status}`;
    }
    if (!device.resourcesSaid) note(`${device.account}'s resources cannot be read: ${last}`);
    device.resourcesSaid = true;
    return null;
};

/** A small valid PNG (RGB, random dots, so that it is a few hundred bytes whatever the compression). */
const tinyPng = (width, height) => {
    const raw = Buffer.alloc((width * 3 + 1) * height);
    for (let y = 0; y < height; y++) for (let x = 0; x < width * 3; x++) raw[y * (width * 3 + 1) + 1 + x] = Math.floor(Math.random() * 256);
    const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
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

// ------------------------------------------------------------------ a device

/** A device, with what this walk watches: the tokens its host uses, the transactions it pushes, errors. */
const device = async (browser, options) => {
    const d = await newDevice(browser, options);
    d.tokens = {};
    d.seenTokens = new Set();
    d.pushed = [];
    d.posts = new Map();
    devices.push(d);
    d.closed = false;
    const close = d.close;
    d.close = async () => ((d.closed = true), await d.answering, close());
    answerSheets(d);
    d.context.on("request", (r) => {
        const url = new URL(r.url());
        const app = url.host.split(".")[0];
        const auth = r.headers()["authorization"];
        if (auth) {
            d.tokens[app] = auth;
            d.seenTokens.delete(auth);
            d.seenTokens.add(auth);
        }
        if (r.method() === "POST") {
            const key = `${app}${url.pathname}`;
            d.posts.set(key, (d.posts.get(key) ?? 0) + 1);
            if (/push_transaction|\/push/.test(url.pathname)) d.pushed.push({ at: Date.now(), url: key });
        }
    });
    // What the node answered each pushed transaction (packages/system/Transact/PUSH-LEVELS.md): kept where it is not "ok".
    d.notApplied = [];
    d.context.on("response", async (r) => {
        if (!new URL(r.url()).pathname.endsWith("/push_transaction")) return;
        const text = await r.text().catch(() => "");
        let reply = null;
        try {
            reply = JSON.parse(text);
        } catch {
            // (not JSON: said as it is)
        }
        if (r.status() !== 200 || reply?.outcome !== "ok") {
            const actions = (reply?.trace?.actionTraces?.[0]?.innerTraces ?? []).map((t) => t?.inner?.ActionTrace?.action).filter((a) => a && a.service !== "transact").map((a) => `${a.service}.${a.method}`);
            const errors = [...text.matchAll(/"error":"((?:[^"\\]|\\.)+)"/g)].map((m) => m[1]);
            d.notApplied.push(`at ${new Date().toISOString().slice(11, 23)}, during "${d.doing ?? ""}": HTTP ${r.status()} level ${reply?.level} outcome ${reply?.outcome}${actions.length ? `, actions ${[...new Set(actions)].join(" ")}` : ""}; error: ${errors.at(-1) ?? text.replace(/\s+/g, " ").slice(0, 300)}`);
        }
    });
    return d;
};
const shot = (d, name) => d.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }).catch(() => undefined);
/** The errors the device's pages said (console errors, uncaught errors, HTTP 4xx/5xx) since `from`. */
const errorsOf = (d, from = 0) => d.log.slice(from).filter((l) => /^\[(console\.error|pageerror|http )/.test(l));

/** A sheet of another app that the dock shows (its `approve.html`), if one is up. */
const sheetOf = (d) => d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
/**
 * WHAT A PERSON IS ASKED. For as long as the device is open, every sheet another app puts up over Chat is read,
 * kept in `asked[account]`, and answered as a person who agrees answers: its "Allow ..." button; where the sheet
 * offers no answer, the dock's own "Not now".
 */
const asked = {};
const answerSheets = (d) => {
    const answered = new Set();
    let seen = { url: "", text: "", at: 0 };
    d.answering = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet || !d.account) continue;
                const text = flat(await sheet.locator("body").innerText({ timeout: 2000 }).catch(() => ""));
                if (!text) continue;
                const allow = sheet.locator("button", { hasText: /^Allow/ }).first();
                const can = (await allow.isVisible().catch(() => false)) && !d.putOff;
                // (A sheet is taken to offer no answer only when it said the same for a second: its buttons come after its frame.)
                if (!can && !d.putOff && (seen.url !== sheet.url() || seen.text !== text || Date.now() - seen.at < 1000)) {
                    if (seen.url !== sheet.url() || seen.text !== text) seen = { url: sheet.url(), text, at: Date.now() };
                    continue;
                }
                const press = can ? allow : d.page.locator("button", { hasText: /^Not now$/ }).first();
                if (!(await press.isVisible().catch(() => false))) continue;
                const app = new URL(sheet.url()).host.split(".")[0];
                const dock = flat(await d.page.locator("body").innerText({ timeout: 2000 }).catch(() => ""));
                const list = (asked[d.account] ??= []);
                const button = `${flat(await press.innerText())}${can ? "" : d.putOff ? " (the dock's own: put off, to see what Chat says)" : " (the dock's own; the sheet offers no answer)"}`;
                const first = !answered.has(sheet.url());
                if (first) await shot(d, `asked-${d.label}-${app}-${list.length + 1}`);
                await press.click({ timeout: 5000 });
                // (A press that came before the sheet's script listened does nothing: it is looked at again, and pressed again.)
                const gone = await until("the sheet to go", () => sheet.isDetached() || sheetOf(d) !== sheet, 3000, 100).catch(() => false);
                if (first) list.push({ app, text, button, dock, during: d.doing ?? "" });
                answered.add(sheet.url());
                // (`putOff`: this walk's person puts the next question off once, with the dock's "Not now"; the same sheet comes again.)
                if (gone && d.putOff) (d.putOff--, answered.delete(sheet.url()));
            } catch (e) {
                // (The page went on meanwhile: looked at again.)
                if (process.env.DEBUG) console.log(`     (sheet of ${d.label}: ${String(e.message).split("\n")[0]})`);
            }
        }
    })();
};
const saidAsked = (name, from = 0) => {
    for (const q of (asked[name] ?? []).slice(from)) note(`${name} was asked by "${q.app}"${q.during ? ` (during ${q.during})` : ""}: "${q.text}"  -> pressed "${q.button}"`);
    return (asked[name] ?? []).length;
};

/** Chat in the dock, at its list: through whatever the first open asks. Returns the frame. */
const openChat = async (d, at = "/") => {
    const t0 = Date.now();
    await openApp(d, "chat", { path: at });
    await until(`${d.account}'s Chat to show its list`, async () => ((await appFrame(d, "chat")?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000, 250);
    d.opened = Date.now() - t0;
    return appFrame(d, "chat");
};
const F = (d) => appFrame(d, "chat");
const gateOf = async (d) => (await F(d)?.locator('[data-testid^="gate-"]').first().getAttribute("data-testid").catch(() => null)) ?? null;

// ------------------------------------------------------------------ the walk

const [alice, bob, carol] = [process.argv[2] ?? testName("chatal"), process.argv[3] ?? testName("chatbo"), process.argv[4] ?? testName("chatca")];
console.log(`accounts: ${alice}, ${bob}, ${carol}   chain: ${originOf("home")}   pictures: ${SHOTS}`);
const browser = await launch();
const A = await device(browser, { label: "alice" });
let B = await device(browser, { label: "bob" });
const told = {};
const who = [
    [A, alice],
    [B, bob],
];

try {
    // ================================================================ STAGE A
    for (const [d, name] of who)
        await step(`A: ${name} signs up (a new account, its own browser context)`, async () => {
            await signUp(d, name);
        });
    for (const [d, name] of who) {
        const from = d.log.length;
        await step(`A: ${name} opens Chat in the dock and reaches the empty list (nothing is made, saved or published for Chat: its keys come from the account's key roots)`, async () => {
            d.doing = "the first open";
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
            d.firstOpen = d.opened;
            await shot(d, `a-${d.label}-list`);
            return `first open took ${(d.opened / 1000).toFixed(1)} s, ${(asked[name] ?? []).length} question(s); the list says: ${flat(await f.locator('[data-testid="list-empty"]').innerText())}`;
        });
        told[name] = saidAsked(name);
        await step(`A: the chain has ${name}'s key roots (the service key-roots, asked as a signed-in account), and Chat's own queries have no keys`, async () => {
            const row = keysOf(name);
            hold(row && row.version >= 1 && /^[0-9a-f]{130}$/.test(row.encRoot) && /^[0-9a-f]{130}$/.test(row.sigRoot), `the row: ${JSON.stringify(row)}`);
            let gone = "";
            try { chat(`{ keys(account: "${name}") { account } }`); } catch (e) { gone = String(e.message).split("\n")[0].slice(0, 160); }
            hold(gone, "Chat's query service still answers `keys`");
            d.keys = row;
            return `roots version ${row.version}, enc root ${row.encRoot.slice(0, 12)}…, sig root ${row.sigRoot.slice(0, 12)}…; chat's query \`keys\`: ${gone}`;
        });
        const errors = errorsOf(d, from);
        say(errors.length === 0, `A: no console error, uncaught error or failed request while ${name} opened Chat`, errors.slice(0, 6).join(" | "));
    }
    if (UPTO < 1) throw new Error("stopped (UPTO)");

    // ================================================================ STAGE B
    // What each account's device pushed and what it cost, around one thing done.
    const meter = async (devices) => {
        const before = await Promise.all(devices.map(async (d) => ({ d, pushed: d.pushed.length, res: await resources(d) })));
        return async () =>
            (await Promise.all(
                before.map(async ({ d, pushed, res }) => {
                    const now = await resources(d);
                    const cost = res && now ? Number(res.balance) - Number(now.balance) : null;
                    return { account: d.account, transactions: d.pushed.length - pushed, cost, units: now?.balanceUnits ?? null };
                }),
            ));
    };
    /** How it travelled, from what was counted: nothing by the chain is the direct channel. */
    const travelled = (rows) => (!rows ? "not measured" : rows.every((r) => r.transactions === 0) ? "DIRECT, over the channel: no transaction" : "MAILBOX, by the chain");
    const costWords = (rows) => rows.map((r) => `${r.account}: ${r.transactions} transaction(s), ${r.cost === null ? "fuel ?" : `${r.cost.toFixed(4)} PSI of fuel`}`).join("; ");
    const measured = {};

    const wait = (d, what, fn, ms = 60000) => until(what, fn, ms, 200);
    const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
    const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
    const type = async (d, text) => {
        const box = F(d).locator('[data-testid="composer-text"]');
        await box.click();
        await box.pressSequentially(text, { delay: 5 });
    };
    const sendText = async (d, text) => {
        await type(d, text);
        await F(d).locator('[data-testid="composer-text"]').press("Enter");
        return Date.now();
    };

    let conv, sentAt;
    await step(`B1: ${alice} opens New message, types ${bob}'s exact name, sends "hello bob": her bubble says Sent`, async () => {
        const done = await meter([A]);
        await F(A).locator('[data-testid="nav-new"]').click();
        await F(A).locator('[data-testid="people-filter"]').fill(bob);
        const person = F(A).locator(`[data-testid="person"][data-person="${bob}"]`);
        await wait(A, `${bob} in the picker`, () => person.isVisible());
        hold(await person.isEnabled(), `${bob} is offered but cannot be pressed: ${flat(await person.innerText())}`);
        await person.click();
        await wait(A, "the conversation", () => F(A).locator('[data-testid="composer-text"]').isVisible());
        conv = await F(A).locator('[data-testid="conversation"]').getAttribute("data-conv");
        sentAt = await sendText(A, "hello bob");
        await wait(A, "the bubble", () => msg(A, "hello bob").isVisible(), 20000);
        const first = await stateOf(A, "hello bob");
        await wait(A, "Sent", async () => ["sent", "delivered", "read"].includes(await stateOf(A, "hello bob")), 30000);
        measured.send = await done();
        measured.sendMs = Date.now() - sentAt;
        await shot(A, "b1-alice-sent");
        return `conversation ${conv}; the bubble first said "${first}", then "${await stateOf(A, "hello bob")}" after ${measured.sendMs} ms; ${costWords(measured.send)}`;
    });
    told[alice] = saidAsked(alice, told[alice]);

    await step(`B2: ${bob} (page open) sees a Request from ${alice}, with the text`, async () => {
        const row = F(B).locator('[data-testid="request-row"]');
        await wait(B, "the request", () => row.first().isVisible(), 60000);
        measured.shownMs = Date.now() - sentAt;
        const text = flat(await row.first().innerText());
        hold(text.includes("hello bob") && text.includes(alice), `the request says: ${text}`);
        hold((await F(B).locator('[data-testid="conv-row"]').count()) === 0, "it is listed as a conversation too");
        await shot(B, "b2-bob-request");
        return `shown ${measured.shownMs} ms after ${alice} pressed Enter (the bubble said Sent after ${measured.sendMs} ms): ${text}`;
    });
    await step(`B2: ${bob}'s inbox on the chain is empty after his device acknowledged (query inbox, as ${bob})`, async () => {
        const rows = await until("the inbox to be empty", () => { const r = inboxOf(B); return r.length === 0 ? [r] : undefined; }, 30000, 1000);
        return `inbox rows: ${rows[0].length}; ${alice}'s bubble says "${await stateOf(A, "hello bob")}" (a request is not receipted)`;
    });
    await step(`B2: ${bob} accepts; the text is shown; ${alice}'s bubble becomes Delivered, then Read`, async () => {
        const done = await meter([A, B]);
        const before = await stateOf(A, "hello bob");
        await F(B).locator('[data-testid="request-row"] button', { hasText: /^Accept$/ }).click();
        await wait(B, "the message in the conversation", () => msg(B, "hello bob").isVisible(), 30000);
        const seen = [];
        await wait(A, "Read", async () => {
            const s = await stateOf(A, "hello bob");
            if (seen.at(-1) !== s) seen.push(s);
            return s === "read";
        }, 60000);
        await sleep(3000);
        measured.accept = await done();
        await shot(A, "b2-alice-read");
        await shot(B, "b2-bob-accepted");
        return `${alice}'s bubble: ${before} -> ${seen.join(" -> ")}; ${costWords(measured.accept)}`;
    });
    told[bob] = saidAsked(bob, told[bob]);
    if (UPTO < 2) throw new Error("stopped (UPTO)");

    await step(`B3: ${bob} reacts to ${alice}'s message and answers it with a quote; ${alice} sees both`, async () => {
        const line = msg(B, "hello bob").first();
        await line.locator('[data-testid="message-more"]').click();
        await line.locator('[data-testid="message-actions"] button[aria-label^="React"]').first().click();
        await wait(B, "bob's own reaction", () => line.locator('[data-testid="reaction"]').isVisible(), 20000);
        await line.locator('[data-testid="message-more"]').click();
        await line.locator('[data-testid="message-actions"] button', { hasText: "Reply" }).click();
        await wait(B, "the reply bar", () => F(B).locator('[data-testid="reply-bar"]').isVisible(), 5000);
        await sendText(B, "hi alice");
        const reply = msg(A, "hi alice").first();
        await wait(A, "the reply", () => reply.isVisible(), 60000);
        const quote = flat(await reply.locator('[data-testid="reply-quote"]').innerText());
        hold(quote.includes("hello bob"), `the quote says: ${quote}`);
        const reaction = msg(A, "hello bob").first().locator('[data-testid="reaction"]');
        await wait(A, "the reaction", () => reaction.isVisible(), 60000);
        await shot(A, "b3-alice-quote-reaction");
        return `the reply quotes "${quote}"; the reaction on her message: ${flat(await reaction.first().innerText())}`;
    });
    if (UPTO < 3) throw new Error("stopped (UPTO)");

    // (The receipts apart: a message that comes while the receiver's page shows something else is DELIVERED; opening it makes it READ.)
    await step(`B3: ${bob} is elsewhere in Chat: ${alice}'s next message becomes Delivered; he opens it: Read`, async () => {
        await F(B).locator('[data-testid="nav-new"]').click();
        await wait(B, "the New message sheet", () => F(B).locator('[data-testid="new-message"]').isVisible(), 10000);
        await sleep(2500); // (what the reply and the reaction still owed the chain is done: the next counts are this message's)
        let done = await meter([A, B]);
        const at = await sendText(A, "are you there");
        await wait(A, "Sent", async () => ["sent", "delivered", "read"].includes(await stateOf(A, "are you there")), 30000);
        measured.send2 = (await done()).filter((r) => r.account === alice);
        const unread = F(B).locator(`[data-testid="conv-row"][data-conv="${conv}"] [data-testid="unread"]`);
        await wait(B, "the unread mark", () => unread.isVisible(), 30000);
        measured.shown2Ms = Date.now() - at;
        await wait(A, "Delivered", async () => (await stateOf(A, "are you there")) === "delivered", 30000);
        measured.deliveredMs = Date.now() - at;
        await sleep(3000); // (alice's device acknowledges the receipt's mail)
        measured.delivered = await done();
        hold((await stateOf(A, "are you there")) === "delivered", "it is not Delivered any more before he opened it");
        done = await meter([A, B]);
        const opened = Date.now();
        await F(B).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
        await wait(A, "Read", async () => (await stateOf(A, "are you there")) === "read", 30000);
        measured.readMs = Date.now() - opened;
        await sleep(3000);
        measured.read = await done();
        await shot(A, "b3-alice-read");
        return `shown to ${bob} (unread mark) ${measured.shown2Ms} ms after Enter; Delivered on ${alice}'s bubble after ${measured.deliveredMs} ms; Read ${measured.readMs} ms after he opened it. Both pages are open, so this is ${travelled(measured.send2)}: the send: ${costWords(measured.send2)}. Its Delivered mark (${travelled(measured.delivered)}): ${costWords(measured.delivered)}. Its Read mark (${travelled(measured.read)}): ${costWords(measured.read)}`;
    });
    await step(`B3: ${bob}'s inbox on the chain is empty again, and so is ${alice}'s (every mail and receipt was acknowledged)`, async () => {
        let last = "";
        const look = (d) => {
            try {
                return inboxOf(d);
            } catch (e) {
                return [{ error: String(e.message).slice(0, 200) }];
            }
        };
        await until("both inboxes empty", () => {
            const [a, b] = [look(A), look(B)];
            last = `${alice}: ${JSON.stringify(a)}; ${bob}: ${JSON.stringify(b)}`;
            return a.length === 0 && b.length === 0 ? true : undefined;
        }, 30000, 1000).catch(() => {
            throw new Error(`after 30 s: ${last}`);
        });
    });
    await step(`B3m: THE MAILBOX'S OWN COSTS, measured with the other side AWAY each time (with both pages open the devices are connected directly and the chain is not used)`, async () => {
        const row = (d) => F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
        await sleep(2500);
        // ---- bob away: the send.
        await B.page.goto("about:blank");
        await sleep(2000);
        let done = await meter([A]);
        await sendText(A, "by the mailbox, measured");
        await wait(A, "Sent", async () => (await stateOf(A, "by the mailbox, measured")) === "sent", 40000);
        await sleep(3000);
        measured.mailSend = await done();
        hold((await stateOf(A, "by the mailbox, measured")) === "sent", "it went past Sent with nobody there");
        hold(inboxOf(B).length === 1, `the inbox of ${bob}: ${JSON.stringify(inboxOf(B))}`);
        // ---- alice away, bob back (at his list): his ack and the Delivered receipt, by the mailbox.
        await A.page.goto("about:blank");
        const had = inboxOf(A).length;
        done = await meter([B]);
        await openChat(B);
        await wait(B, "the unread mark", () => row(B).locator('[data-testid="unread"]').isVisible(), 60000);
        await until(`${bob}'s inbox to be empty and ${alice}'s to hold the Delivered receipt`, () => (inboxOf(B).length === 0 && inboxOf(A).length > had ? true : undefined), 60000, 1000);
        await sleep(3000);
        measured.mailReceived = await done();
        const delivered = inboxOf(A).length;
        // ---- he opens it: the Read receipt, by the mailbox.
        done = await meter([B]);
        await row(B).click();
        await until(`${alice}'s inbox to hold the Read receipt too`, () => (inboxOf(A).length > delivered ? true : undefined), 60000, 1000);
        await sleep(3000);
        measured.mailRead = await done();
        const receipts = inboxOf(A);
        // ---- alice back: her ack of the receipts.
        done = await meter([A]);
        await openChat(A);
        await row(A).click();
        await wait(A, "Read", async () => (await stateOf(A, "by the mailbox, measured")) === "read", 60000);
        await until(`${alice}'s inbox to be empty`, () => (inboxOf(A).length === 0 ? true : undefined), 60000, 1000);
        await sleep(3000);
        measured.mailAcks = await done();
        for (const [what, rows] of [["the send", measured.mailSend], ["the receiver's ack and Delivered receipt", measured.mailReceived], ["the Read receipt", measured.mailRead], ["the sender's ack of the receipts", measured.mailAcks]])
            hold(rows.every((r) => r.transactions >= 1), `${what} made no transaction: ${costWords(rows)}`);
        return `the send: ${costWords(measured.mailSend)}. The receiver comes back (ack + Delivered receipt): ${costWords(measured.mailReceived)}. He opens it (Read receipt): ${costWords(measured.mailRead)}. The sender comes back (ack of ${receipts.length} receipt(s): ${receipts.map((r) => `${r.size} bytes`).join(", ")}): ${costWords(measured.mailAcks)}`;
    });
    if (UPTO < 4) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 4: offline
    const texts = async (d) => (await F(d).locator('[data-testid="message"] p.text').allInnerTexts()).map(flat);
    await step(`B4a: ${bob}'s page is gone (same device); ${alice} sends two: Sent, not Delivered; the chain holds both for ${bob}`, async () => {
        await B.page.goto("about:blank");
        await sendText(A, "offline one");
        await wait(A, "Sent", async () => (await stateOf(A, "offline one")) === "sent", 30000);
        await sendText(A, "offline two");
        await wait(A, "Sent", async () => (await stateOf(A, "offline two")) === "sent", 30000);
        await sleep(4000);
        hold((await stateOf(A, "offline one")) === "sent" && (await stateOf(A, "offline two")) === "sent", "a message to somebody offline went past Sent");
        const rows = inboxOf(B);
        hold(rows.length === 2 && rows.every((r) => r.from === alice), `the inbox of ${bob}: ${JSON.stringify(rows)}`);
        return `inbox of ${bob} on the chain: ${rows.map((r) => `mail ${r.id} from ${r.from}, ${r.size} bytes, expires ${new Date(r.expires * 1000).toISOString().slice(0, 10)}`).join("; ")}`;
    });
    await step(`B4a: ${bob} opens Chat again on that device: both are there, in order; ${alice} sees Delivered; the chain's rows are gone`, async () => {
        await openChat(B);
        await wait(A, "Delivered", async () => (await stateOf(A, "offline one")) === "delivered" && (await stateOf(A, "offline two")) === "delivered", 60000);
        await F(B).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
        await wait(B, "the two messages", async () => (await texts(B)).includes("offline two"), 30000);
        const seen = await texts(B);
        hold(seen.join("|").endsWith("offline one|offline two"), `the thread: ${seen.join(" | ")}`);
        await until("the inbox to be empty", () => (inboxOf(B).length === 0 ? true : undefined), 30000, 1000);
        return `${bob}'s thread: ${seen.join(" | ")}; opening Chat again took ${(B.opened / 1000).toFixed(1)} s`;
    });
    let before4b;
    await step(`B4b: ${bob}'s browser context is closed entirely; ${alice} sends two more: Sent, not Delivered; the chain holds both`, async () => {
        before4b = { token: B.chatToken, keys: keysOf(bob) };
        await wait(A, "Read", async () => (await stateOf(A, "offline two")) === "read", 30000);
        await sleep(3000);
        await B.close();
        devices.splice(devices.indexOf(B), 1);
        await sendText(A, "offline three");
        await wait(A, "Sent", async () => (await stateOf(A, "offline three")) === "sent", 30000);
        await sendText(A, "offline four");
        await wait(A, "Sent", async () => (await stateOf(A, "offline four")) === "sent", 30000);
        await sleep(4000);
        hold((await stateOf(A, "offline three")) === "sent" && (await stateOf(A, "offline four")) === "sent", "a message to somebody offline went past Sent");
        const rows = chat(`{ inbox(user: "${bob}", first: 50) { edges { node { id from size } } } }`, before4b.token).inbox.edges.map((e) => e.node);
        hold(rows.length === 2 && rows.every((r) => r.from === alice), `the inbox of ${bob}: ${JSON.stringify(rows)}`);
        return `inbox of ${bob} on the chain: ${rows.map((r) => `mail ${r.id} from ${r.from}, ${r.size} bytes`).join("; ")}`;
    });
    await step(`B4b: ${bob} signs in in a NEW context (second device: the passkey carried, its password typed): Chat opens with nothing asked and nothing published`, async () => {
        B = await device(browser, { label: "bob2" });
        const from = (asked[bob] ?? []).length;
        await signIn(B, bob);
        await openChat(B);
        const gate = await gateOf(B);
        hold(!gate, `Chat stands at ${gate}`);
        const now = keysOf(bob);
        hold(now.version === before4b.keys.version && now.encRoot === before4b.keys.encRoot && now.sigRoot === before4b.keys.sigRoot && now.setAt === before4b.keys.setAt, `the key row changed: ${JSON.stringify(before4b.keys)} -> ${JSON.stringify(now)}`);
        const transactions = B.pushed.length;
        const q = (asked[bob] ?? []).slice(from);
        return `the list is shown (no gate); the account's key roots are the same (version ${now.version}, set at ${now.setAt}); this device pushed ${transactions} transaction(s) to get here; opening took ${(B.opened / 1000).toFixed(1)} s; asked ${q.length} question(s)${q.length ? `: ${q.map((x) => x.app).join(", ")}` : ""}`;
    });
    await step(`B4b: on the new device the two messages arrive (as a Request: this device's store is new); accepted, they are shown in order; ${alice} sees them delivered or read`, async () => {
        const row = F(B).locator('[data-testid="request-row"]');
        const known = F(B).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
        const how = await wait(B, "the conversation or a request", async () => ((await row.first().isVisible()) ? "request" : (await known.isVisible()) ? "conversation" : undefined), 60000);
        if (how === "request") await row.first().locator("button", { hasText: /^Accept$/ }).click();
        else await known.click();
        await wait(B, "the two messages", async () => (await texts(B)).includes("offline four"), 30000);
        const seen = await texts(B);
        hold(seen.join("|").endsWith("offline three|offline four"), `the thread: ${seen.join(" | ")}`);
        await wait(A, "Delivered or Read", async () => ["delivered", "read"].includes(await stateOf(A, "offline three")) && ["delivered", "read"].includes(await stateOf(A, "offline four")), 60000);
        await until("the inbox to be empty", () => (inboxOf(B).length === 0 ? true : undefined), 30000, 1000);
        await shot(B, "b4-bob-second-device");
        return `it came as a ${how}; ${bob}'s thread on the new device: ${seen.join(" | ")} (what was said before is on the first device only); ${alice}'s bubbles: ${await stateOf(A, "offline three")}, ${await stateOf(A, "offline four")}; inbox on the chain empty`;
    });
    told[bob] = saidAsked(bob, told[bob]);
    if (UPTO < 5) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 5: reload
    const picture = async (d) => (await F(d).locator('[data-testid="message"]').evaluateAll((rows) => rows.map((r) => `${r.querySelector("p.text")?.textContent ?? ""}${r.dataset.state ? ` [${r.dataset.state}]` : ""}`))).join(" | ");
    await step(`B5: ${alice} reloads the page: the conversation, the messages, their states and a typed, unsent draft are there`, async () => {
        await type(A, "a draft not sent");
        await sleep(1200);
        const before = await picture(A);
        const t0 = Date.now();
        await A.page.reload();
        await wait(A, "Chat after the reload", async () => ((await F(A)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000);
        measured.reopenMs = Date.now() - t0;
        const row = F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
        await wait(A, "the conversation in the list", () => row.isVisible(), 30000);
        const at = (await F(A).locator(`[data-testid="conversation"][data-conv="${conv}"]`).count()) ? "the conversation (the dock kept the place)" : "the list";
        if (at === "the list") await row.click();
        await wait(A, "the messages", async () => (await F(A).locator('[data-testid="message"]').count()) > 0, 30000);
        await wait(A, "the same thread", async () => (await picture(A)) === before, 15000).catch(() => undefined);
        const after = await picture(A);
        hold(after === before, `before: ${before} ; after: ${after}`);
        const draft = await F(A).locator('[data-testid="composer-text"]').inputValue();
        hold(draft === "a draft not sent", `the composer says "${draft}"`);
        await shot(A, "b5-alice-reloaded");
        return `after the reload the page opened at ${at}, Chat was up again after ${(measured.reopenMs / 1000).toFixed(1)} s; thread: ${after}; draft: "${draft}"`;
    });
    if (UPTO < 6) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 6: delete for me
    await step(`B6: ${alice} deletes one message for herself: it is gone, and stays gone after a reload`, async () => {
        const line = msg(A, "offline one").first();
        await line.locator('[data-testid="message-more"]').click();
        await line.locator('[data-testid="message-actions"] button', { hasText: "Delete for me" }).click();
        await line.locator('[data-testid="message-actions"] button', { hasText: "Delete it on my devices" }).click();
        await wait(A, "the message to go", async () => (await msg(A, "offline one").count()) === 0, 15000);
        await A.page.reload();
        await wait(A, "Chat after the reload", async () => ((await F(A)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000);
        if (!(await F(A).locator(`[data-testid="conversation"][data-conv="${conv}"]`).count())) await F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
        await wait(A, "the messages", async () => (await msg(A, "offline two").count()) > 0, 30000);
        hold((await msg(A, "offline one").count()) === 0, "it is back after the reload");
        // (The draft of step 5 is taken out again: the next steps type into an empty composer.)
        await F(A).locator('[data-testid="composer-text"]').fill("");
        await sleep(800);
        return `thread after the reload: ${await picture(A)}`;
    });
    if (UPTO < 7) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 7: a picture
    await step(`B7: ${alice} attaches a small PNG (the file input) and sends it; ${bob} sees the thumbnail, drawn from a blob`, async () => {
        const png = tinyPng(12, 12);
        await F(A).locator('[data-testid="file-input"]').setInputFiles({ name: "dots.png", mimeType: "image/png", buffer: png });
        await wait(A, "the file in the composer", () => F(A).locator('[data-testid="picked"]').isVisible(), 10000);
        const picked = flat(await F(A).locator('[data-testid="picked"]').innerText());
        const done = await meter([A]);
        await F(A).locator('[data-testid="send"]').click();
        const mine = F(A).locator('[data-testid="message"] [data-testid="attachment-picture"]');
        await wait(A, "her own thumbnail", () => mine.isVisible(), 30000);
        await wait(A, "Sent", async () => ["sent", "delivered", "read"].includes(await F(A).locator('[data-testid="message"]:has([data-testid="attachment-picture"])').first().getAttribute("data-state")), 30000);
        measured.picture = await done();
        const theirs = F(B).locator('[data-testid="message"] [data-testid="attachment-picture"]');
        await wait(B, "the thumbnail", () => theirs.isVisible(), 60000);
        const drawn = await wait(B, "the picture to decode", async () => {
            const d = await theirs.first().evaluate((img) => ({ src: img.src.slice(0, 5), width: img.naturalWidth, height: img.naturalHeight, complete: img.complete }));
            return d.complete && d.width > 0 ? d : undefined;
        }, 20000);
        hold(drawn.src === "blob:" && drawn.width === 12 && drawn.height === 12, JSON.stringify(drawn));
        await shot(B, "b7-bob-picture");
        return `the PNG is ${png.length} bytes; the composer said "${picked}"; ${bob}'s img: src ${drawn.src}…, ${drawn.width}x${drawn.height}; ${costWords(measured.picture)}`;
    });
    if (UPTO < 8) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 8: a group (stage D, over the mailbox)
    const C = await device(browser, { label: "carol" });
    await step(`B8: ${carol} signs up and opens Chat: nothing is asked (Files is not used for a key any more), and the list is shown`, async () => {
        await signUp(C, carol);
        const from = (asked[carol] ?? []).length;
        await openApp(C, "chat");
        await wait(C, "the empty list", () => F(C).locator('[data-testid="list-empty"]').isVisible(), 60000);
        await shot(C, "b8-carol-list");
        const q = (asked[carol] ?? []).slice(from);
        hold(q.length === 0, `she was asked: ${q.map((x) => x.app).join(", ")}`);
        hold(keysOf(carol)?.version >= 1, "her key roots are not on the chain");
        return `the list is shown, no question; her key roots are on the chain (version ${keysOf(carol).version})`;
    });
    told[carol] = saidAsked(carol);
    const sysLines = async (d) => (await F(d).locator('[data-testid="system-line"]').allInnerTexts()).map((t) => flat(t).replace(/ \d\d:\d\d$/, ""));
    let group;
    const openGroup = async (d) => {
        const request = F(d).locator('[data-testid="request-row"]', { hasText: "trio" });
        const known = F(d).locator('[data-testid="conv-row"]', { hasText: "trio" });
        const how = await wait(d, "the group", async () => ((await request.first().isVisible()) ? "a request" : (await known.first().isVisible()) ? "a conversation" : undefined), 60000);
        if (how === "a request") await request.first().locator("button", { hasText: /^Accept$/ }).click();
        else await known.first().click();
        await wait(d, "the group's conversation", () => F(d).locator('[data-testid="conversation"]').isVisible(), 20000);
        return how;
    };
    await step(`B8: ${alice} makes the group "trio" with ${bob} and ${carol} and says hello; both see it`, async () => {
        const done = await meter([A]);
        await F(A).locator('[data-testid="nav-new-group"]').click();
        await F(A).locator('[data-testid="new-group"] [data-testid="group-name"]').fill("trio");
        await F(A).locator('[data-testid="group-add"]').click();
        for (const name of [bob, carol]) {
            await F(A).locator('[data-testid="people-filter"]').fill(name);
            const person = F(A).locator(`[data-testid="person"][data-person="${name}"]`);
            await wait(A, `${name} in the picker`, () => person.isVisible(), 30000);
            await person.click();
        }
        const count = `${await F(A).locator('[data-testid="group-member"]').count()} members in the form, the maker first`;
        await F(A).locator('[data-testid="group-create"]').click();
        await wait(A, "the group's sheet", () => F(A).locator('[data-testid="info"] [data-testid="member"]').first().isVisible(), 30000);
        const members = await F(A).locator('[data-testid="member"]').evaluateAll((rows) => rows.map((r) => r.dataset.member));
        hold(members.length === 3 && [alice, bob, carol].every((m) => members.includes(m)), `members: ${members}`);
        await F(A).locator('[data-testid="info-back"]').click();
        group = await F(A).locator('[data-testid="conversation"]').getAttribute("data-conv");
        await sendText(A, "hello trio");
        await wait(A, "Sent", async () => ["sent", "delivered", "read"].includes(await stateOf(A, "hello trio")), 30000);
        measured.group = await done();
        const how = {};
        for (const d of [B, C]) {
            how[d.account] = await openGroup(d);
            await wait(d, "the message", () => msg(d, "hello trio").isVisible(), 30000);
        }
        await shot(C, "b8-carol-group");
        return `"${count}"; group ${group}; it came to ${bob} as ${how[bob]} and to ${carol} as ${how[carol]}; creating it and the first message: ${costWords(measured.group)}; ${carol}'s lines: ${(await sysLines(C)).join(" / ")}`;
    });
    await step(`B8: ${alice} removes ${carol} and writes again: ${bob} sees it, ${carol} does not, and her view says she was removed`, async () => {
        await wait(A, "everybody to have read", async () => (await stateOf(A, "hello trio")) === "read", 60000).catch(() => undefined);
        const state = await stateOf(A, "hello trio");
        await F(A).locator('[data-testid="open-info"]').click();
        await F(A).locator(`[data-testid="member"][data-member="${carol}"] [data-testid="member-remove"]`).click();
        await wait(A, "two members", async () => (await F(A).locator('[data-testid="member"]').count()) === 2, 30000);
        await F(A).locator('[data-testid="info-back"]').click();
        await wait(C, "her view to say so", () => F(C).locator('[data-testid="left-bar"]').isVisible(), 60000);
        await sendText(A, "after carol left us");
        await wait(B, "the message", () => msg(B, "after carol left us").isVisible(), 60000);
        await sleep(8000);
        hold((await msg(C, "after carol left us").count()) === 0, `${carol} was shown a message sent after she was removed`);
        hold((await F(C).locator('[data-testid="composer"]').count()) === 0, `${carol} still has a composer`);
        const lines = await sysLines(C);
        hold(lines.some((l) => /removed/.test(l)), `her lines: ${lines.join(" / ")}`);
        const rows = inboxOf(C);
        await shot(C, "b8-carol-removed");
        return `"hello trio" had reached "${state}" (every other member); ${carol}'s view: "${flat(await F(C).locator('[data-testid="left-bar"]').innerText())}"; her lines: ${lines.join(" / ")}; her inbox on the chain holds ${rows.length} mail(s) (a message after the removal has no slot and no mail for her)`;
    });
    await step(`B8: ${bob} leaves the group; the lines of the group say what happened, on every side`, async () => {
        await F(B).locator('[data-testid="open-info"]').click();
        await F(B).locator('[data-testid="group-leave"]').click();
        await F(B).locator('[data-testid="group-leave-sure"]').click();
        await wait(A, "the line that he left", async () => (await sysLines(A)).some((l) => l.includes(bob) && /left the group/.test(l)), 60000);
        const a = await sysLines(A);
        hold(a.some((l) => /created the group/.test(l)) && a.some((l) => /removed/.test(l) && l.includes(carol)), `${alice}'s lines: ${a.join(" / ")}`);
        await F(B).locator('[data-testid="conv-row"]', { hasText: "trio" }).first().click();
        await wait(B, "his view to say so", () => F(B).locator('[data-testid="left-bar"]').isVisible(), 30000);
        const b = await sysLines(B);
        await shot(A, "b8-alice-group-lines");
        await shot(B, "b8-bob-left");
        return `${alice}: ${a.join(" / ")} ; ${bob}: ${b.join(" / ")}`;
    });
    if (UPTO < 9) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 10: dark and light (before the phone: the dock's panel as on a desk)
    const look = async (d, choice) => {
        const { page } = d;
        if (!(await page.locator("#me-appearance").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-me .item").first().isVisible().catch(() => false))) await page.click("#me");
            await page.locator('#panel-me [data-do="me-settings"]').click();
        }
        await page.locator(`#me-appearance [data-do="look-${choice}"]`).click();
        // (How light a colour is, in percent: the L of `oklch(L C h)` as the browser says the theme's colours, or of an rgb.)
        const lum = (c) => {
            const m = c.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0];
            return c.startsWith("oklch") ? Math.round(m[0] * (c.includes("%") ? 1 : 100)) : Math.round(((0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]) / 255) * 100);
        };
        const seen = await wait(d, `Chat's root to be ${choice}`, async () => {
            const r = await F(d).evaluate(() => ({ scheme: document.documentElement.dataset.scheme, cls: document.documentElement.className, bg: getComputedStyle(document.querySelector('[data-testid="shell"]')).backgroundColor, body: getComputedStyle(document.body).backgroundColor, ink: getComputedStyle(document.body).color }));
            return r.scheme === choice ? r : undefined;
        }, 30000);
        // (The dock's panel is put away again for the picture.)
        if (await page.locator("#panel-me").isVisible().catch(() => false)) await page.keyboard.press("Escape");
        if (await page.locator("#panel-me").isVisible().catch(() => false)) await page.click("#me");
        await sleep(500);
        await shot(d, `b10-${choice}`);
        return { ...seen, ground: lum(seen.body), text: lum(seen.ink) };
    };
    await step(`B10: with ${alice}'s appearance set to Dark, then Light (the dock's Settings), Chat's root follows`, async () => {
        await F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
        const dark = await look(A, "dark");
        hold(/\bdark\b/.test(dark.cls) && dark.ground < 30 && dark.text > 60, `dark: ${JSON.stringify(dark)}`);
        const light = await look(A, "light");
        hold(/\blight\b/.test(light.cls) && light.ground > 70 && light.text < 40, `light: ${JSON.stringify(light)}`);
        return `dark: root data-scheme=${dark.scheme} class="${dark.cls}", ground ${dark.body} (luminance ${dark.ground}%), text ${dark.ink}; light: data-scheme=${light.scheme} class="${light.cls}", ground ${light.body} (${light.ground}%), text ${light.ink}`;
    });
    if (UPTO < 10) throw new Error("stopped (UPTO)");

    // ---------------------------------------------------------------- 9: a phone's width
    await step(`B9: at 390x844 the list and the conversation each fill the frame, the composer is in view, and what is pressed is 44 px or more`, async () => {
        await A.page.setViewportSize({ width: 390, height: 844 });
        await A.page.goto(`${originOf("home")}/@chat/`);
        await wait(A, "the list, narrow", async () => (await F(A)?.locator('[data-testid="shell"][data-narrow="1"] [data-testid="pane-list"]').count().catch(() => 0)) === 1, 90000);
        await wait(A, "the rows", () => F(A).locator('[data-testid="conv-row"]').first().isVisible(), 30000);
        const measure = (rootSel) =>
            F(A).evaluate((rootSel) => {
                const box = (el) => {
                    const r = el.getBoundingClientRect();
                    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), bottom: Math.round(r.bottom) };
                };
                const root = document.querySelector(rootSel);
                const targets = [...document.querySelectorAll("button, a[href], textarea, input:not([hidden]), select")]
                    .filter((el) => el.getClientRects().length && getComputedStyle(el).visibility !== "hidden")
                    .map((el) => ({ what: (el.getAttribute("aria-label") || el.getAttribute("data-testid") || el.textContent || el.tagName).trim().replace(/\s+/g, " ").slice(0, 30), ...box(el) }));
                return { frame: { w: innerWidth, h: innerHeight }, root: root ? box(root) : null, panes: document.querySelectorAll('[data-testid="pane-list"], [data-testid="pane-main"]').length, overflowX: document.documentElement.scrollWidth - innerWidth, targets };
            }, rootSel);
        const small = (m) => m.targets.filter((t) => t.w < 44 || t.h < 44);
        const list = await measure('[data-testid="pane-list"]');
        await shot(A, "b9-phone-list");
        hold(list.panes === 1 && list.root.w === list.frame.w && list.overflowX <= 0, `the list: ${JSON.stringify({ ...list, targets: undefined })}`);
        const tabs = await F(A).locator('[data-testid="tabs"]').boundingBox();
        await F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
        await wait(A, "the conversation", () => F(A).locator('[data-testid="composer-text"]').isVisible(), 20000);
        await sleep(500);
        const c = await measure('[data-testid="conversation"]');
        const composer = await F(A).evaluate(() => {
            const el = document.querySelector('[data-testid="composer"]');
            const r = el.getBoundingClientRect();
            const s = getComputedStyle(el);
            return { top: Math.round(r.top), bottom: Math.round(r.bottom), padBottom: s.paddingBottom, h: innerHeight };
        });
        await shot(A, "b9-phone-conversation");
        hold(c.panes === 1 && c.root.w === c.frame.w && c.root.h >= c.frame.h - 1 && c.overflowX <= 0, `the conversation: ${JSON.stringify({ ...c, targets: undefined })}`);
        hold(composer.bottom <= composer.h && composer.top > 0, `the composer: ${JSON.stringify(composer)}`);
        hold((await F(A).locator('[data-testid="tabs"]').count()) === 0 && (await F(A).locator('[data-testid="back"]').isVisible()), "the conversation has no way back of its own, or the tabs are still there");
        const tooSmall = [...small(list).map((t) => `list: ${t.what} ${t.w}x${t.h}`), ...small(c).map((t) => `conversation: ${t.what} ${t.w}x${t.h}`)];
        hold(tooSmall.length === 0, `smaller than 44 px: ${tooSmall.join("; ")}`);
        const sizes = (m) => m.targets.map((t) => `${t.what} ${t.w}x${t.h}`).join(", ");
        return `frame ${list.frame.w}x${list.frame.h}; the list ${list.root.w}x${list.root.h}, tabs at the bottom (${Math.round(tabs.y)}..${Math.round(tabs.y + tabs.height)}); the conversation ${c.root.w}x${c.root.h}; the composer ${composer.top}..${composer.bottom} of ${composer.h} (padding-bottom ${composer.padBottom}: 6 px + the safe area, which is 0 in this browser); pressed things on the list: ${sizes(list)}; in the conversation: ${sizes(c)}`;
    });
    if (UPTO < 11) throw new Error("stopped (UPTO)");

    // ================================================================ what it cost, and what the consoles said
    const all = devices.flatMap((d) => errorsOf(d).map((l) => `${d.label}: ${l}`));
    say(all.length === 0, "the whole walk: no console error, uncaught error or failed request on any device", all.slice(0, 8).join(" | "));
    const unapplied = devices.flatMap((d) => d.notApplied.map((l) => `${d.label}: ${l}`));
    say(unapplied.length === 0, "the whole walk: every transaction a device pushed was applied (none refused by the node)", unapplied.slice(0, 4).join(" | "));
    const line = (what, rows) => console.log(`COST [${travelled(rows)}] ${what}: ${rows ? costWords(rows) : "not measured"}`);
    console.log("");
    console.log("COST (each line says how it travelled, from what was counted: a transaction of anybody's is the mailbox)");
    line("the first message of a conversation: a request, and no channel is made for a request (1 send; new rows)", measured.send);
    line("a request accepted and opened: the read receipt, and the sender's ack of it (the channel comes up after this)", measured.accept);
    line("a later message, both pages open", measured.send2);
    line("its Delivered mark, both pages open (the receiver elsewhere in Chat)", measured.delivered);
    line("its Read mark, both pages open", measured.read);
    line("a message with a 512-byte picture, both pages open", measured.picture);
    line("a group of three made, and its first message (a group's operations and a message to a member who is not connected go by the chain)", measured.group);
    console.log("COST the mailbox's own, each measured with the other side away (step B3m):");
    line("  a message to somebody whose page is closed (1 send)", measured.mailSend);
    line("  the receiver comes back while the sender is away: the ack + the Delivered receipt", measured.mailReceived);
    line("  the receiver opens it: the Read receipt", measured.mailRead);
    line("  the sender comes back: the ack of the two receipts", measured.mailAcks);
    console.log(`TIME Enter -> the sender's bubble says Sent: ${measured.sendMs} ms (first message); Enter -> shown on an online receiver's page: ${measured.shownMs} ms (first message, as a request), ${measured.shown2Ms} ms (a later one); Enter -> Delivered on the sender's bubble: ${measured.deliveredMs} ms; the receiver opens it -> Read on the sender's bubble: ${measured.readMs} ms`);
    console.log(`TIME the first open of Chat (plugin wasm 2.2 MB; nothing asked, no transaction: no file and no key of Chat's own): ${who.map(([d, n]) => `${n} ${(d.firstOpen / 1000).toFixed(1)} s`).join(", ")}; opened again after a reload: ${(measured.reopenMs / 1000).toFixed(1)} s`);
    for (const d of [A, B, C]) {
        const r = await resources(d);
        if (r) console.log(`FUEL ${d.account} (${d.label}) has ${r.balance} PSI of fuel left (a new account is given 10.25 by the sponsor here); its devices of this walk pushed ${d.label === "bob2" ? `${d.pushed.length} (the second device only)` : d.pushed.length} transactions`);
    }
} catch (e) {
    if (!/stopped \(/.test(e.message)) say(false, "the walk ended early", e.message.split("\n")[0].slice(0, 500));
} finally {
    // What the devices' consoles said that a reader wants to know of: the plugin's own lines, and pushes the node did not apply.
    for (const d of devices) {
        const lines = d.log.filter((l) => /\bchat: |not said by the node's reply/.test(l));
        const counted = new Map();
        for (const l of lines) counted.set(l, (counted.get(l) ?? 0) + 1);
        for (const [l, n] of counted) note(`${d.label}'s console, ${n}x: ${l.slice(0, 300)}`);
        for (const l of d.notApplied) note(`${d.label}: a pushed transaction the node did not apply: ${l}`);
    }
    for (const d of devices) d.closed = true;
    await browser.close();
}
console.log(failed ? `\nFAILED: ${failed}` : "\nALL PASS");
process.exit(failed ? 1 : 0);
