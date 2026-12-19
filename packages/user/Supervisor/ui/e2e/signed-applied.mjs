// NO SURPRISES (src/host/signed-applied.ts; ../../SIGNED-LOG.md), walked on a node: ONE ACCOUNT ON TWO DEVICES.
// Chromium, two browser profiles that share nothing (device A, device B), and the command line.
//
//   1. K, an account held by a key file, is brought to device A with its key (the sign-in page's import), and
//      claims its welcome in the wallet: transactions device A sends.
//   2. Device A has HOME open in one tab, as K, and a page of the wallet in another. Home's top window is listened
//      to by this program for the supervisor's notice (`dock-signed-elsewhere`), as Home's own script would. The
//      frame's ready message, heard there, names what it has ("signed", "signed-elsewhere") and the app that shows
//      the log.
//   3. WHAT DEVICE A SENDS IS NEVER CALLED ANOTHER'S. A sends 0.5 psi. Its row is its own (`path` "plugin"); the
//      chain's event is written on it (`applied`: the block the node answered the push with); no row says
//      "elsewhere"; Home is posted nothing.
//   4. K is brought to device B, another browser profile, with the same key.
//   5. THE DECIDING STEP. Device B sends 0.25 psi. DEVICE A, WHICH DID NOTHING, has within seconds a row of `path`
//      "elsewhere" whose id is the id of the transaction that left device B (the SHA-256 this program takes of the
//      bytes as they left B, and the id the node answered B), in the block the node told B. And Home's top window
//      on A was posted ONE notice, from the supervisor's origin: which account, that id, that block, when, and
//      the row's place. Asked from Home's top window (`signed-missed`), it is what the person was not told of; the
//      wallet's page, asking the same of its own frame, is refused. Device B's own log has it as its own row, and
//      no row "elsewhere".
//   6. THE OTHER WAY. A sends; B has it as "elsewhere"; A does not.
//   7. WHAT IS APPLIED AS ANOTHER ACCOUNT IS NOT K'S: the command line pays K (K is paid, not the sender). Neither
//      device gets a row or a notice for it.
//   8. ONCE. Home's tab on A is loaded again (the host goes on in its worker): nothing is posted for what was
//      already told. Then every tab of A is closed (the worker ends) and opened again: the rows are there, nothing
//      is posted for them, and the next transaction B sends is posted once.
//   9. HOME WAS CLOSED. Home's tab on A closes and B sends: A, with only the wallet's page open, writes the row.
//      Home, opened after, is posted nothing; asked from its top window, the supervisor gives it every row nobody
//      said the person was shown, that one first. Home says they were told (`signed-told`): none is given again,
//      nor after a reload, and the rows are kept with the time.
//  10. AN APP WITH LEAVE READS THEM (`clientPlugin().signedLog`): a row "elsewhere" comes with its id, its block and
//      "in-block", no bytes, no app, no action; and by its time and name, alone. (The leave is written by this
//      program in the supervisor's own frame, standing in for Home: signed-log.mjs says why.)
//
// NOT COVERED HERE:
//   - Home's own notification (its words, where it is drawn, the system notification) and its asking when it
//     loads: Home's, not built in this tree. Steps 5 and 9 hold what the supervisor posts to Home's top window and
//     answers it there; this program posts the dock's actions from that window, as Home's script would.
//   - What was applied while no tab of the account was open: not noticed (../../SIGNED-LOG.md, "Not built").
//   - A page that ends between its note and its answer, several hosts hearing one event, an event handed twice by
//     the node (signed-applied.test.ts, host-applied.test.ts, frame-background.test.ts).
//
// THE CHAIN is any that bills and has the wallet: tools/page-load/boot-chain.sh boots one.
//
//   PSIBASE_HOST=<host> PSIBASE=<the psibase client> CHAIN_DIR=<the node's directory>
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium>] [SHOTS=<dir>]
//   [WALK_ACCOUNT=<a new account's name; default a short one made here>]
//       node signed-applied.mjs <https-port>
//
// (with signup-steps.mjs beside it, and ../../../Tokens/ui/e2e/{chain-cli,welcome,groups}.mjs). Every step prints
// "ok" or "FAIL"; the first failure ends the run with what the pages said.
import crypto, { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { accountNumber, accountNumberFromString } from "../../../../shared-ui/lib/account-codec.ts";
import { carryOn, equip } from "./signup-steps.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> PSIBASE=<client> CHAIN_DIR=<dir> node signed-applied.mjs <https-port>   (the chain to test against; there are no defaults)");
    process.exit(2);
}
const tokensE2e = new URL("../../../Tokens/ui/e2e/", import.meta.url).href;
const { findCli } = await import(new URL("chain-cli.mjs", tokensE2e).href);
const { claimWelcome } = await import(new URL("welcome.mjs", tokensE2e).href);
const cli = findCli(port);
if (!cli) {
    console.error("cannot run: the command-line client or the node's socket was not found: set PSIBASE and CHAIN_DIR");
    process.exit(2);
}
const PSI = cli.networkToken();
if (!PSI) {
    console.error("cannot run: this chain has no network token, and the walk sends it");
    process.exit(2);
}
const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const rand = () => Array.from({ length: 5 }, () => "aeinorst"[Math.floor(Math.random() * 8)]).join("");
const K = process.env.WALK_ACCOUNT || `ns${rand()}1`; // the account of the walk: on two devices (WALK_ACCOUNT: a name of the caller's, e.g. one too long to be spelled in its number)
const R = `nr${rand()}1`; // who is paid: the command line's
const root = `${host}:${port}`;
const WALLET = "tokens";
const origin = (app) => `https://${app}.${root}`;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "signed-applied-"));
process.on("exit", () => fs.rmSync(dir, { recursive: true, force: true }));

const at = () => new Date().toISOString().slice(11, 23);
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
const sleep = (ms) => new Promise((next) => setTimeout(next, ms));

// THE PUSHED TRANSACTION'S ID, read from the bytes that leave a browser by a reader of this program's own (not
// src/host/signed-rows.ts, which is what is under test): signed-log.mjs says how.
const idOf = (body) => {
    const u32 = (i) => body.readUInt32LE(i);
    return createHash("sha256").update(body.subarray(4 + u32(4), 4 + u32(8))).digest("hex");
};

// ------------------------------------------------------------------ a device
const HARNESS_PATH = "/common/chainid";
const devices = [];
/** A device: a browser profile with its own storage and passkeys. What its pages say and every transaction it pushes are kept. */
const device = async (label) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    context.setDefaultTimeout(45000);
    const d = { label, context, log: [], visited: [], pushes: [], hasPrf: true };
    const watch = (p) => {
        p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && d.log.push(`${at()} [${label} console.${m.type()} at ${short(p.url())}] ${m.text().slice(0, 300)}`));
        p.on("pageerror", (e) => d.log.push(`${at()} [${label} page error at ${short(p.url())}] ${String(e?.message ?? e).slice(0, 300)}`));
    };
    context.on("page", watch);
    context.on("request", (request) => {
        if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
        const body = request.postDataBuffer();
        // `answeredAt`: when THE BROWSER had the whole answer, by its own clock for the request (`timing()`). `readAt`:
        // when this program had read the answer's body through the browser's debugging channel, which is later by
        // however long that took: it is printed beside every figure that is counted from the answer.
        const entry = { body, id: undefined, heardAt: Date.now(), answeredAt: undefined, readAt: undefined, status: undefined, reply: undefined };
        try {
            if (body) entry.id = idOf(body);
        } catch {
            // (Bytes this reader cannot read have no id here: the step that needs it says so.)
        }
        d.pushes.push(entry);
        request
            .response()
            .then(async (response) => {
                entry.reply = await response?.json().catch(() => undefined);
                entry.readAt = Date.now();
                await response?.finished().catch(() => undefined);
                const timing = request.timing();
                entry.answeredAt = timing && timing.responseEnd >= 0 ? Math.round(timing.startTime + timing.responseEnd) : entry.readAt;
                entry.status = response?.status() ?? 0;
            })
            .catch(() => (entry.status = 0));
    });
    // IN EVERY TOP WINDOW of the device: what the supervisor posts to a dock's top page for a transaction this
    // browser did not send is kept, as Home's script would hear it (the message, and the origin the browser says
    // it came from). And at an app's harness page (signed-log.mjs): the network's page library, as an app's page
    // has it.
    await context.addInitScript((harnessPath) => {
        if (window.top !== window) return;
        window.heardElsewhere = [];
        // What a frame of the supervisor's says it has when it is ready, and the frame that said it first: the one
        // this top window holds. `askDock` posts it one of the dock's actions, as Home's script would, and gives the
        // answer with the origin the browser says it came from.
        window.heardReady = [];
        let held;
        const waiting = new Map();
        window.addEventListener("message", (event) => {
            const data = event.data;
            const payload = data && data.payload;
            if (payload && payload.kind === "dock-signed-elsewhere") window.heardElsewhere.push({ from: event.origin, type: data.type, channel: data.channel, payload, heardAt: Date.now() });
            if (data && data.type === "CLIENT_HOST_READY") {
                window.heardReady.push({ from: event.origin, answers: data.answers, signedReader: data.signedReader });
                held ??= { window: event.source, origin: event.origin };
            }
            if (data && data.action === "reply" && waiting.has(data.id)) {
                waiting.get(data.id)({ from: event.origin, answer: payload });
                waiting.delete(data.id);
            }
        });
        window.askDock = (action, rest = {}, channel = "dock") =>
            new Promise((resolve) => {
                if (!held) return resolve({ none: "no frame of the supervisor's said it is ready" });
                const id = 1_900_000_000 + Math.floor(Math.random() * 100_000_000);
                waiting.set(id, resolve);
                setTimeout(() => waiting.delete(id) && resolve({ none: "no answer in 5 s" }), 5000);
                held.window.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel, action, id, ...rest }, held.origin);
            });
        if (window.location.pathname !== harnessPath) return;
        const run = async () => {
            const lib = await import("/common/common-lib.js");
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
    d.page = await context.newPage();
    Object.assign(d, await equip(d, d.page, true));
    devices.push(d);
    return d;
};
/** A page of the wallet's origin with the network's page library, entered as `K`. */
const harness = async (d, page = d.page) => {
    await page.goto(`${origin(WALLET)}${HARNESS_PATH}`);
    await page.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
    const state = await page.evaluate(() => window.live());
    check(state.status === "live" && state.user === K, `device ${d.label}'s page of the wallet is ${JSON.stringify(state)}`);
};
/** The supervisor's own frame in a page: the only place the log's own calls can be made from. */
const hostFrameOf = (page) => {
    const frame = page.frames().find((f) => f !== page.mainFrame() && f.url().startsWith(`${origin("supervisor")}/host.html`));
    check(frame, `the page has no frame of the supervisor's host: ${page.frames().map((f) => short(f.url())).join(", ")}`);
    return frame;
};
/** The account's rows on a device, as the supervisor's frame reads them, newest first (without their bytes). */
const rowsOf = (d, page = d.page) =>
    hostFrameOf(page).evaluate(async (who) => {
        if (!globalThis.signedLog) throw new Error("this supervisor keeps no log of what was sent (its frame has no `signedLog`)");
        return (await globalThis.signedLog.rows(who)).map(({ bytes: _bytes, ...row }) => row);
    }, K);
const elsewhereOf = async (d, page) => (await rowsOf(d, page)).filter((row) => row.path === "elsewhere");
/** What Home's top window on a device was posted. */
const heardBy = (page) => page.evaluate(() => window.heardElsewhere ?? []);
/** One of the dock's actions, posted from `page`'s top window to the supervisor's frame it holds: `{ from, answer }`. */
const askDock = (page, action, rest = {}, channel = "dock") => page.evaluate(([act, more, on]) => window.askDock(act, more, on), [action, rest, channel]);
/** What `signed-missed` lists for Home's top window on a device: `[id, block, at, name]` of each, newest first. */
const missedBy = async (page) => {
    const said = await askDock(page, "signed-missed");
    check(said.from === origin("supervisor") && said.answer?.ok === true && Array.isArray(said.answer.missed), `asked what was missed, Home's top window was answered ${JSON.stringify(said).slice(0, 300)}`);
    return said.answer.missed.map((m) => [m.id, m.block, m.at, m.name]);
};
/** Sends `amount` psi to R from a device's page of the wallet (the wallet's client plugin): the push as it left, once the node answered. */
const sendFrom = async (d, amount, memo) => {
    const from = d.pushes.length;
    await d.page.evaluate(([token, to, value, words]) => window.plugin.call("send", { token, to, amount: value, memo: words, require_ack: false }), [PSI, R, amount, memo]);
    for (const end = Date.now() + 30000; d.pushes.slice(from).some((p) => p.status === undefined) && Date.now() < end; ) await sleep(100);
    const sent = d.pushes.slice(from);
    check(sent.length === 1, `${sent.length} transactions left device ${d.label} for one send`);
    const [push] = sent;
    check(push.status === 200 && push.reply?.outcome === "ok" && push.reply?.block?.number > 0, `the node answered device ${d.label} ${push.status} ${JSON.stringify(push.reply).slice(0, 300)}`);
    check(push.id && push.reply.id === push.id, `the node named ${push.reply.id}; the bytes that left are ${push.id}`);
    return push;
};
/** Until `look` gives something (asked every 200 ms), or `ms` have passed: what it gave, or undefined. */
const until = async (look, ms) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await look();
        if (got) return got;
        if (Date.now() > end) return undefined;
        await sleep(200);
    }
};

// ------------------------------------------------------------------ steps
let passed = 0;
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const step = async (label, fn) => {
    const marks = devices.map((d) => d.log.length);
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${label}${out ? ` — ${out}` : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${String(e?.message ?? e).slice(0, 2000)}`);
        let n = 0;
        for (const [i, d] of devices.entries()) {
            for (const p of d.context.pages()) {
                if (shots) await p.screenshot({ path: `${shots}/fail-${d.label}-${n++}.png` }).catch(() => {});
                console.log(`     device ${d.label} at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${(await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}"`);
            }
            for (const line of d.log.slice(marks[i] ?? 0).slice(-20)) console.log(`     ${line}`);
        }
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};

// ------------------------------------------------------------------ the account, and its key
/** An account of `name` held by a new secp256k1 key file, with fuel and a welcome that waits (replay-modes.mjs). */
const heldByKeyFile = (name) => {
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    fs.writeFileSync(path.join(dir, `${name}.pub`), pair.publicKey.export({ format: "pem", type: "spki" }));
    cli.run(["create", "-k", path.join(dir, `${name}.pub`), name]);
    cli.fund(name);
    return { pair };
};
const toWif = (pair) => {
    const A58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    const payload = Buffer.concat([Buffer.from([0x80]), Buffer.from(pair.privateKey.export({ format: "jwk" }).d, "base64url"), Buffer.from([1])]);
    const sum = createHash("sha256").update(createHash("sha256").update(payload).digest()).digest().subarray(0, 4);
    let n = BigInt("0x" + Buffer.concat([payload, sum]).toString("hex"));
    let out = "";
    for (; n > 0n; n /= 58n) out = A58[Number(n % 58n)] + out;
    return out;
};
/** Brings the account to the device with its key, pasted on the sign-in page (as import-key.mjs does). */
const importKey = async (d, key) => {
    const page = d.page;
    await page.goto(`${origin(WALLET)}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    await page.fill("#start-name", K);
    await page.waitForSelector("#btn-create:not([disabled])");
    await page.click("#btn-create");
    // No passkey on this device: the vault's page says so, with a way back.
    await page.waitForSelector("#cancel:not([hidden])");
    await page.click("#cancel");
    await page.waitForSelector("#below button");
    await page.click('#below button:has-text("Sign in with a key file")');
    // A passkey is made for the visitor on the vault's page; then the key is asked for.
    await page.waitForSelector("#import-key", { timeout: 60000 });
    await page.fill("#import-for", K);
    await page.fill("#import-key", toWif(key.pair));
    await page.click("#import-go");
    await carryOn(d, K, { host: `${WALLET}.${root}` });
    d.page = d.page ?? page;
};

// ------------------------------------------------------------------ the walk
const key = heldByKeyFile(K);
cli.account(R);
const a = await device("A");
const b = await device("B");

await step(`${K}, held by a key file, is brought to device A with its key, and claims its welcome in the wallet`, async () => {
    await importKey(a, key);
    await claimWelcome(a.page, { root, psi: PSI });
    await harness(a);
    const mine = await rowsOf(a);
    check(mine.length > 0 && mine.every((row) => row.path !== "elsewhere"), `device A's log: ${JSON.stringify(mine.map((row) => [row.path, row.actions.map((x) => x.method)]))}`);
    return `${a.pushes.length} transaction(s) left device A; ${mine.length} row(s), none "elsewhere"`;
});

await step("device A has Home open in another tab, as the same account; this program listens in Home's top window as Home's script would", async () => {
    a.home = await a.context.newPage();
    await a.home.goto(`${origin("home")}/`);
    await a.home.waitForFunction(() => Array.isArray(window.heardElsewhere), null, { timeout: 30000 });
    const there = await until(async () => a.home.frames().some((f) => f !== a.home.mainFrame() && f.url().startsWith(`${origin("supervisor")}/host.html`)), 30000);
    check(there, `Home's page has no frame of the supervisor's host: ${a.home.frames().map((f) => short(f.url())).join(", ")}`);
    const sub = (await a.context.cookies(`${origin("home")}/`)).find((c) => c.name === "__Host-SESSION")?.value;
    const who = sub ? JSON.parse(Buffer.from(sub.split(".")[1], "base64url").toString()).sub : undefined;
    // (The node's token names the account by its number's text: for a name too long to be spelled in its number that is "#" and 13 characters.)
    check(who === K || (typeof who === "string" && accountNumberFromString(who) === accountNumber(K)), `Home is entered as ${who}`);
    // WHAT THE FRAME SAYS IT HAS, to the window that holds it: the page's call and the dock's actions on the leave
    // ("signed"), the notice and what was missed ("signed-elsewhere"), and the app that shows the log.
    const ready = (await a.home.evaluate(() => window.heardReady)).filter((r) => r.from === origin("supervisor"));
    check(ready.length > 0 && ready.every((r) => r.answers?.includes("signed") && r.answers.includes("signed-elsewhere") && r.signedReader === "activity"), `the supervisor's frame told Home's top window ${JSON.stringify(ready)}`);
    check(JSON.stringify(await missedBy(a.home)) === "[]", "Home is told of something missed before anything was sent");
    if (shots) await a.home.screenshot({ path: `${shots}/a-home.png` });
    return `Home at ${short(a.home.url())}, entered as ${who}`;
});

let own;
await step("WHAT DEVICE A SENDS IS NEVER CALLED ANOTHER'S: its row is its own, the chain's event is written on it, and Home is posted nothing", async () => {
    own = await sendFrom(a, "0.5000", "no surprises: from device A");
    const row = await until(async () => (await rowsOf(a)).find((r) => r.id === own.id && r.applied), 15000);
    const rows = await rowsOf(a);
    check(row, `the row of ${own.id} has no \`applied\` after 15 s: ${JSON.stringify(rows.find((r) => r.id === own.id) ?? "no such row").slice(0, 400)}`);
    check(row.path === "plugin" && row.app === WALLET, `the row is ${row.path} of ${row.app}`);
    check(row.applied.block === own.reply.block.number, `the event named block ${row.applied.block}; the node answered the push with block ${own.reply.block.number}`);
    check(row.applied.at >= own.heardAt - 2000 && row.applied.at <= Date.now(), `the event was heard at ${row.applied.at}; the push left at ${own.heardAt}`);
    // (Longer than the reader ever waits before it says "elsewhere": signed-applied.ts `LAST_MS`.)
    await sleep(7000);
    const strangers = await elsewhereOf(a);
    check(strangers.length === 0, `device A calls ${strangers.length} transaction(s) another's: ${JSON.stringify(strangers.map((r) => r.id))}`);
    check((await rowsOf(a)).filter((r) => r.id === own.id).length === 1, "the transaction has more than one row");
    const heard = await heardBy(a.home);
    check(heard.length === 0, `Home was posted ${JSON.stringify(heard)}`);
    return `block ${row.applied.block}, heard ${row.applied.at - own.answeredAt} ms after the browser had the node's answer to the push (this program read that answer ${own.readAt - own.answeredAt} ms later); no row "elsewhere"; Home posted nothing`;
});

await step(`${K} is brought to device B, another browser profile, with the same key`, async () => {
    await importKey(b, key);
    await harness(b);
    return `device B's page of the wallet is live as ${K}`;
});

let other;
await step('THE DECIDING STEP: device B sends, and DEVICE A, WHICH DID NOTHING, has a row "elsewhere" with that id and block, and Home on A is posted one notice', async () => {
    const before = { rows: (await rowsOf(a)).length, pushes: a.pushes.length };
    other = await sendFrom(b, "0.2500", "no surprises: from device B");
    const row = await until(async () => (await elsewhereOf(a)).find((r) => r.id === other.id), 20000);
    check(row, `20 s after device B's transaction ${other.id} was applied, device A has no row for it: ${JSON.stringify((await rowsOf(a)).map((r) => [r.path, r.id.slice(0, 12)]))}`);
    const told = Date.now();
    check(a.pushes.length === before.pushes, "device A pushed something meanwhile");
    check(row.account === K && row.app === "" && row.actions.length === 0 && row.size === 0 && row.answer === undefined, `the row says more than is known: ${JSON.stringify(row)}`);
    check(row.applied?.block === other.reply.block.number, `the row says block ${row.applied?.block}; the node told device B block ${other.reply.block.number}`);
    check(row.at === row.applied.at && row.at >= other.heardAt - 2000 && row.at <= told, `the row's time is ${row.at}; device B's push left at ${other.heardAt}`);
    const all = await rowsOf(a);
    check(all.length === before.rows + 1 && all.filter((r) => r.id === other.id).length === 1, `device A's log went from ${before.rows} to ${all.length} rows`);
    // HOME'S TOP WINDOW ON A: one notice, from the supervisor's origin, saying exactly that.
    const heard = await until(async () => ((await heardBy(a.home)).length ? heardBy(a.home) : undefined), 5000);
    check(heard && heard.length === 1, `Home's top window on A was posted ${heard ? heard.length : 0} notice(s): ${JSON.stringify(heard)}`);
    const [notice] = heard;
    check(notice.from === origin("supervisor"), `the notice came from ${notice.from}`);
    check(notice.type === "CLIENT_PLUGIN_MESSAGE" && typeof notice.channel === "string", `it is not in the envelope a page's messages come in: ${JSON.stringify(notice)}`);
    const { kind, session, ...said } = notice.payload;
    check(typeof session === "number", "the notice names no session of the host");
    check(JSON.stringify(said) === JSON.stringify({ account: K, id: other.id, block: other.reply.block.number, at: row.at, name: row.name }), `the notice says ${JSON.stringify(said)}`);
    // NOBODY SAID THE PERSON WAS SHOWN IT: asked from Home's top window, it is what was missed, with the row's place.
    // The wallet's page, an app's top window at its own address, is refused the same question.
    const missed = await missedBy(a.home);
    check(JSON.stringify(missed) === JSON.stringify([[other.id, other.reply.block.number, row.at, row.name]]), `what Home missed is ${JSON.stringify(missed)}`);
    const app = await askDock(a.page, "signed-missed");
    check(app.answer?.ok === false && app.answer.why === "not-the-dock", `the wallet's page asked what was missed and was answered ${JSON.stringify(app).slice(0, 300)}`);
    const appTold = await askDock(a.page, "signed-told", { ids: [other.id] });
    check(appTold.answer?.ok === false && appTold.answer.why === "not-the-dock", `the wallet's page said the person was told and was answered ${JSON.stringify(appTold).slice(0, 300)}`);
    check(JSON.stringify(await missedBy(a.home)) === JSON.stringify(missed), "an app's word changed what Home is given");
    // DEVICE B: its own, and nothing else.
    const theirs = await until(async () => (await rowsOf(b)).find((r) => r.id === other.id && r.applied), 15000);
    check(theirs && theirs.path === "plugin" && theirs.applied.block === other.reply.block.number, `device B's row of its own transaction is ${JSON.stringify(theirs ?? "missing").slice(0, 300)}`);
    check((await elsewhereOf(b)).length === 0, "device B calls a transaction another's");
    if (shots) await a.home.screenshot({ path: `${shots}/a-home-told.png` });
    return `id ${other.id.slice(0, 16)}… in block ${row.applied.block}; counted from when device B's browser had the node's answer: A heard the chain's event ${row.at - other.answeredAt} ms after, and Home on A was posted ${notice.heardAt - other.answeredAt} ms after (on channel "${notice.channel}"); this program read B's answer ${other.readAt - other.answeredAt} ms after B had it`;
});

let back;
await step('THE OTHER WAY: device A sends; device B has it as "elsewhere", and A does not', async () => {
    back = await sendFrom(a, "0.1250", "no surprises: from device A again");
    const row = await until(async () => (await elsewhereOf(b)).find((r) => r.id === back.id), 20000);
    check(row && row.applied.block === back.reply.block.number, `device B has no row "elsewhere" for ${back.id}: ${JSON.stringify((await rowsOf(b)).map((r) => [r.path, r.id.slice(0, 12)]))}`);
    await sleep(7000);
    const mine = (await rowsOf(a)).filter((r) => r.id === back.id);
    check(mine.length === 1 && mine[0].path === "plugin" && mine[0].applied?.block === back.reply.block.number, `device A's row(s) of its own transaction: ${JSON.stringify(mine).slice(0, 400)}`);
    const heard = await heardBy(a.home);
    check(heard.length === 1, `Home on A has been posted ${heard.length} notices: one was for device B's transaction, and none is for A's own`);
    return `device B: "elsewhere", block ${row.applied.block}; device A: its own, and Home was posted nothing for it`;
});

await step(`WHAT IS APPLIED AS ANOTHER ACCOUNT IS NOT ${K}'S: the command line pays ${K}, and neither device gets a row or a notice`, async () => {
    const before = { a: (await rowsOf(a)).length, b: (await rowsOf(b)).length };
    cli.fuel(K, 1_000_000);
    await sleep(8000);
    const after = { a: (await rowsOf(a)).length, b: (await rowsOf(b)).length };
    check(after.a === before.a && after.b === before.b, `the logs went from ${JSON.stringify(before)} to ${JSON.stringify(after)}`);
    check((await heardBy(a.home)).length === 1, "Home on A was posted a notice for it");
    return `still ${after.a} rows on A and ${after.b} on B`;
});

await step("ONCE: Home's tab loaded again is posted nothing for what was told; every tab closed and opened again, the rows are there and nothing is posted for them; the next one is posted once", async () => {
    await a.home.reload();
    await a.home.waitForFunction(() => Array.isArray(window.heardElsewhere), null, { timeout: 30000 });
    await sleep(7000);
    check((await heardBy(a.home)).length === 0, `Home, loaded again, was posted ${JSON.stringify(await heardBy(a.home))}`);
    const before = await rowsOf(a);
    // Every tab of device A closes: its host's worker ends with the last of them.
    await a.home.close();
    await a.page.close();
    await sleep(1500);
    a.page = await a.context.newPage();
    Object.assign(a, await equip(a, a.page, true));
    await harness(a);
    a.home = await a.context.newPage();
    await a.home.goto(`${origin("home")}/`);
    await a.home.waitForFunction(() => Array.isArray(window.heardElsewhere), null, { timeout: 30000 });
    await until(async () => a.home.frames().some((f) => f !== a.home.mainFrame() && f.url().startsWith(`${origin("supervisor")}/host.html`)), 30000);
    await sleep(7000);
    const after = await rowsOf(a);
    check(JSON.stringify(after.map((r) => [r.path, r.id, r.applied?.block])) === JSON.stringify(before.map((r) => [r.path, r.id, r.applied?.block])), `the rows changed: ${before.length} before, ${after.length} after`);
    check((await heardBy(a.home)).length === 0, `Home, opened again, was posted ${JSON.stringify(await heardBy(a.home))}`);
    const next = await sendFrom(b, "0.0625", "no surprises: from device B again");
    const heard = await until(async () => ((await heardBy(a.home)).length ? heardBy(a.home) : undefined), 20000);
    check(heard && heard.length === 1 && heard[0].payload.id === next.id && heard[0].payload.block === next.reply.block.number, `Home on A was posted ${JSON.stringify(heard)} for ${next.id}`);
    await sleep(7000);
    check((await heardBy(a.home)).length === 1, "the notice was posted again");
    check((await elsewhereOf(a)).filter((r) => r.id === next.id).length === 1, "the transaction has not exactly one row");
    return `${after.length} rows kept over the closing; the next transaction from device B was posted once, ${heard[0].heardAt - next.answeredAt} ms after B's browser had the node's answer (this program read it ${next.readAt - next.answeredAt} ms later)`;
});

await step("HOME WAS CLOSED: device B sends while device A has only the wallet's page open. Home, opened after, is posted nothing, and is given it when it asks; told, it is not given again", async () => {
    await a.home.close();
    await sleep(1000);
    const late = await sendFrom(b, "0.0312", "no surprises: while Home on A is closed");
    const row = await until(async () => (await elsewhereOf(a)).find((r) => r.id === late.id), 20000);
    check(row && row.applied?.block === late.reply.block.number && row.told === undefined, `device A, with no Home open, has ${JSON.stringify(row ?? "no row")} for ${late.id}`);
    a.home = await a.context.newPage();
    await a.home.goto(`${origin("home")}/`);
    await a.home.waitForFunction(() => Array.isArray(window.heardElsewhere) && window.heardReady.length > 0, null, { timeout: 30000 });
    await sleep(7000);
    check((await heardBy(a.home)).length === 0, `Home, opened after, was posted ${JSON.stringify(await heardBy(a.home))}`);
    // WHAT HOME IS GIVEN WHEN IT ASKS: every row "elsewhere" nobody said the person was shown, the newest first.
    const untold = (await elsewhereOf(a)).filter((r) => r.told === undefined).map((r) => [r.id, r.applied.block, r.at, r.name]);
    const missed = await missedBy(a.home);
    check(JSON.stringify(missed) === JSON.stringify(untold) && missed[0][0] === late.id && missed[0][1] === late.reply.block.number, `Home was given ${JSON.stringify(missed)}; the rows not told of are ${JSON.stringify(untold)}`);
    // (The row's place reads that one row.)
    const [, , at, name] = missed[0];
    const one = (await rowsOf(a)).find((r) => r.at === at && r.name === name);
    check(one && one.id === late.id, `the place Home was given is the row ${JSON.stringify(one ?? "none").slice(0, 200)}`);
    // HOME SAYS THE PERSON WAS SHOWN THEM: none is given again, here or after a reload, and each row is kept.
    const before = Date.now();
    const told = await askDock(a.home, "signed-told", { ids: missed.map(([id]) => id) });
    check(told.answer?.ok === true, `Home said the person was told and was answered ${JSON.stringify(told).slice(0, 300)}`);
    check(JSON.stringify(await missedBy(a.home)) === "[]", "what was told is given again");
    const kept = (await elsewhereOf(a)).filter((r) => missed.some(([id]) => id === r.id));
    check(kept.length === missed.length && kept.every((r) => r.told >= before - 1000 && r.told <= Date.now()), `the rows told of are ${JSON.stringify(kept.map((r) => [r.id.slice(0, 12), r.told]))}`);
    await a.home.reload();
    await a.home.waitForFunction(() => Array.isArray(window.heardElsewhere) && window.heardReady.length > 0, null, { timeout: 30000 });
    check(JSON.stringify(await missedBy(a.home)) === "[]", "after a reload, what was told is given again");
    // What is not a list of ids is refused, and so is the question on another channel than the dock's own.
    const bad = await askDock(a.home, "signed-told", { ids: "all" });
    check(bad.answer?.ok === false && bad.answer.why === "not-a-line", `"all" was answered ${JSON.stringify(bad).slice(0, 200)}`);
    const off = await askDock(a.home, "signed-missed", {}, "dock/appstore");
    check(off.answer?.ok === false && off.answer.why === "not-the-dock", `on dock/appstore it was answered ${JSON.stringify(off).slice(0, 200)}`);
    return `${missed.length} given to Home when it asked, the newest ${late.id.slice(0, 16)}… in block ${late.reply.block.number}; none after it said they were told`;
});

await step('AN APP WITH LEAVE READS THEM: a row "elsewhere" comes with its id, its block and "in-block", and nothing that is not known', async () => {
    const refused = await a.page.evaluate((who) => window.readLog(who, {}), K);
    check(refused.ok === false && refused.code === "no-leave", `without leave the wallet's page was answered ${JSON.stringify(refused).slice(0, 200)}`);
    await hostFrameOf(a.page).evaluate(([who, app]) => globalThis.signedLog.setReader(who, app, true), [K, WALLET]);
    const said = await a.page.evaluate((who) => window.readLog(who, {}), K);
    check(said.ok === true, `with leave the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const row = said.rows.find((r) => r.id === other.id);
    check(row, `the rows given have no ${other.id}`);
    check(row.path === "elsewhere" && row.state === "in-block" && row.differs === false && row.applied.block === other.reply.block.number, `the row given is ${JSON.stringify(row)}`);
    check(row.app === "" && row.actions.length === 0 && row.bytes === undefined && row.answer === undefined, `the row says more than is known: ${JSON.stringify(row)}`);
    const mine = said.rows.find((r) => r.id === own.id);
    check(mine && mine.path === "plugin" && mine.state === "in-block" && mine.applied.block === own.reply.block.number, `device A's own row is given as ${JSON.stringify(mine).slice(0, 300)}`);
    const one = await a.page.evaluate(([who, at_, name]) => window.readLog(who, { at: at_, name }), [K, row.at, row.name]);
    check(one.ok === true && one.rows.length === 1 && one.rows[0].id === other.id && one.rows[0].bytes === undefined, `asked for alone, it is ${JSON.stringify(one).slice(0, 300)}`);
    await hostFrameOf(a.page).evaluate(([who, app]) => globalThis.signedLog.setReader(who, app, false), [K, WALLET]);
    return `${said.rows.filter((r) => r.path === "elsewhere").length} row(s) "elsewhere" of ${said.rows.length} given`;
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
