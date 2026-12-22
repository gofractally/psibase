// THE LOG OF WHAT THIS BROWSER SENT (src/host/signed-log.ts, signed-rows.ts, signed-reader.ts; ../../SIGNED-LOG.md),
// walked on a node: Chromium with a virtual passkey, one visitor, one window size.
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
//  10. WITH THAT LEAVE ACTIVITY SHOWS WHAT WAS SENT: the transfer of step 2 is in its list, and its own screen shows
//      EACH ACTION'S ARGUMENTS AS JSON, read with the schema the action's service publishes (packages/user/Activity,
//      packages/shared-ui/lib/action-arguments.ts): the transfer's receiver, amount and memo as they were sent. The
//      page asked the node, at its own address, for the schema of each service of that transaction, once each, and
//      for nothing before the transaction was opened. And "What it was billed": the screen's four lines are the
//      row's figures of step 3, set out by this program's own arithmetic.
//  11. Signed out, the log is not read (a page with nobody signed in is refused), and it is still there: the rows are
//      the person's own and are kept.
//
// NOT COVERED HERE (unit tests hold them; ../../SIGNED-LOG.md says what each is):
//   - "Not now" to Home's question, its one-a-minute bound, and the Settings switch (signed-ask.test.ts,
//     frame-signed-ask.test.ts; Home's own: Home/ui/e2e/signed-mock.mjs);
//   - the bytes that were sent, the space the records use and the two settings, inside Home: Home's carry does not
//     pass those requests on yet (../../SIGNED-LOG.md, "For Home");
//   - a page that ends between the note and the answer, a store that refuses the note, more notes than are kept
//     (signed-log.test.ts);
//   - a bill that cannot be tied to one row: two of the account's transactions in one block, a transaction another
//     account pays for, a frame closed before its answer was filed, a block given up and made again
//     (signed-billed.test.ts, billed-tap.test.ts, remote-billed.test.ts);
//   - Safari and Firefox: this walk is Chromium's;
//   - the sign-in pages' own pushes (a key added or replaced, an owner's transaction), each noted by the same call.
//
// THE CHAIN is any that bills and whose sign-up is open with the development sign-in, with the wallet installed:
// tools/page-load/boot-chain.sh boots one. AND THE ACTIVITY PACKAGE, which is in no default set yet:
// `psibase install Activity` on that chain. Its certificate is the developer CA's, which the system trusts.
//
//   PSIBASE_HOST=<host> [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>]
//   [CHROME=<Chromium's executable>] [SHOTS=<dir>]
//       node signed-log.mjs <https-port> [name]
//
// (with signup-steps.mjs beside it: the way through a sign-up is that file's). Every step prints "ok" or "FAIL"; the
// first failure ends the run with what the pages said.
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { carryOn } from "./signup-steps.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> node signed-log.mjs <https-port> [name]   (the chain to test against; there are no defaults)");
    process.exit(2);
}
const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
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
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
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
        }
        for (const line of log.slice(from).slice(-25)) console.log(`     ${line}`);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};

// ------------------------------------------------------------------ the passkey, and the wallet's page
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
// A HARNESS PAGE is a small document the node serves at every app's origin to anybody, with no script and no
// policy of its own (`/common/chainid`: a line of JSON); the script below is run in it as the document is made.
// It loads the node's `/common/common-lib.js` and uses `clientPlugin()`, as any page of that app does. Nothing is
// routed (client-host.mjs says why a route must not be).
const HARNESS_PATH = "/common/chainid";
await context.addInitScript((harnessPath) => {
    if (window.top !== window || window.location.pathname !== harnessPath) return;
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
    const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true };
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

await step("WITH THAT LEAVE ACTIVITY SHOWS WHAT WAS SENT: the transfer is in its list, and its screen shows each action's arguments as JSON, read with the schema the node served for its service, asked once a service", async () => {
    const activity = frameAt("activity");
    await activity.locator("a.li").first().waitFor({ state: "visible", timeout: 30000 });
    check(schemaAsks.filter((a) => a.from === "activity").length === 0, `the list asked the node for a schema: ${JSON.stringify(schemaAsks)}`);
    // (The row of step 2, by its time and its name, as the list links it.)
    const line = activity.locator(`a.li[href="#/tx/${row.at}/${row.name}"]`);
    check((await line.count()) === 1, `the list has no line for the transfer: ${JSON.stringify(await activity.locator("a.li").evaluateAll((all) => all.map((a) => a.getAttribute("href"))))}`);
    await line.click();
    await activity.locator(".li.flat .args").first().waitFor({ state: "visible", timeout: 30000 });
    await activity.waitForFunction(() => [...document.querySelectorAll(".args")].every((a) => !a.textContent.includes("is being read")), null, { timeout: 30000 });
    const actions = await activity.locator(".li.flat").evaluateAll((lines) =>
        lines.map((each) => {
            const holder = each.querySelector(".args");
            return { name: each.querySelector(".w")?.textContent, json: holder?.querySelector(".json")?.textContent, says: [...(holder?.querySelectorAll(":scope > .s") ?? [])].map((s) => s.firstChild?.textContent) };
        }),
    );
    if (shots) await page.screenshot({ path: `${shots}/activity-in-home.png` });
    // THE DECIDING CHECK: what the screen says of the transfer is what was sent, by name.
    check(same(actions.map((a) => a.name), row.actions.map((a) => `${a.service} · ${a.method}`)), `the screen names ${JSON.stringify(actions.map((a) => a.name))}; the row has ${JSON.stringify(row.actions.map((a) => `${a.service}/${a.method}`))}`);
    const transfer = actions.find((a) => a.name === `${WALLET} · transfer`);
    check(transfer?.json, `the transfer's arguments were not read: ${JSON.stringify(transfer)}; asked: ${JSON.stringify(schemaAsks)}`);
    const said = JSON.parse(transfer.json);
    check(said.memo === "walked into the log" && said.to?.beneficiary === "prod" && said.from?.beneficiary === A && String(said.amount) === "15000" && said.token_id === 1, `the transfer reads as ${transfer.json.replace(/\s+/g, " ")}`);
    check(transfer.says.includes("as the service's schema reads them today"), `the reading is not said to be by today's schema: ${JSON.stringify(transfer.says)}`);
    // (Every action of this transaction is of a service that publishes a schema: each is read, the one declared with a capital letter too.)
    const unread = actions.filter((a) => !a.json);
    check(unread.length === 0, `not read: ${JSON.stringify(unread)}`);
    // WHAT THE NODE WAS ASKED: the schema of each service of this transaction, once, at Activity's own address.
    const mine = schemaAsks.filter((a) => a.from === "activity");
    for (const end = Date.now() + 10000; mine.some((a) => a.status === undefined) && Date.now() < end; ) await page.waitForTimeout(100);
    const services = [...new Set(row.actions.map((a) => a.service))].sort();
    check(same(mine.map((a) => a.service).sort(), services) && mine.every((a) => a.status === 200 && a.path === "/proxy/packages/schema"), `the page asked ${JSON.stringify(mine)}; the transaction's services are ${services.join(", ")}`);
    check(schemaAsks.length === mine.length, `another page asked for a schema: ${JSON.stringify(schemaAsks)}`);
    // WHAT IT WAS BILLED: the row's figures of step 3, in the screen's four lines.
    const billed = await activity.evaluate(() => ({
        heads: [...document.querySelectorAll("h2")].filter((h) => h.textContent === "What it was billed").length,
        lines: [...document.querySelectorAll("dl.bill .kv")].map((kv) => [kv.querySelector("dt").textContent, kv.querySelector("dd").textContent]),
        sentence: document.querySelector("p.bill")?.textContent ?? null,
    }));
    check(billed.heads === 1 && billed.sentence === null && same(billed.lines, billLines(row.billed)), `the screen says of the bill ${JSON.stringify(billed)}; the row's figures are ${JSON.stringify(row.billed)}, which read ${JSON.stringify(billLines(row.billed))}`);
    if (shots) await activity.locator("dl.bill").scrollIntoViewIfNeeded().then(() => page.screenshot({ path: `${shots}/activity-bill-in-home.png` }));
    return `${billed.lines.map(([label, value]) => `${label} ${value}`).join(", ")} || ${actions.map((a) => `${a.name}: ${a.json.replace(/\s+/g, " ").slice(0, 160)}`).join(" || ")}; asked of the node: ${mine.map((a) => `${a.path}?service=${a.service} ${a.status}`).join(", ")}`;
});

await step("SIGNED OUT, the log is not read, and it is kept: the wallet's page is refused, and the rows are all there for the account", async () => {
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
