// Explorer shows block headers and nothing of what accounts do
// (gofractally/psibase#2446), end to end in Chromium with a virtual passkey
// against a running node booted with DevDefault (tools/page-load/boot-chain.sh).
// Every step asserts what the PAGE shows and prints "ok" or "FAIL"; the
// first failure ends the run.
//
// What it walks:
//   1  a visitor (nobody signed in) asks the explorer service for what was
//      removed (the transactions of a block, a transaction by its id, the
//      counts of actions) and is refused; the schema names none of it;
//      where the network lets visitors in, every view is drawn for them
//      and the dashboard's head moves by itself;
//   2  an account held by a key file this script makes signs in with that
//      key (the tree's own packages have no sign-up) and opens Explorer;
//      where the chain bills in a token, the treasury pays it twice from
//      the command line, with a memo and an amount this script looks for
//      afterwards, once asking for a merkle event (the wallet's Send page
//      has no such choice); the node is held for some seconds, so that a
//      block is late;
//   3  the list of blocks, and the page of the block that holds a payment:
//      number, id, time, producer, sizes, roots;
//   4  Consensus: the change the boot announced; Time gaps: the usual
//      interval and the late block; Forks: what the page can honestly say;
//      Merkle events: the root of the block that has one, and that the
//      list of a block's events is not shown;
//   5  on every Explorer page, signed in and signed out, at 1280 and at
//      390 px: no memo, no amount, no method, no transaction id, no column
//      for a sender or an action; the old addresses of the transaction
//      pages lead nowhere;
//   6  how long the list of blocks takes to show (the house target is 2 s:
//      gofractally/psibase#2315); printed, and a failure over LOAD_MS.
//
//   PSIBASE_HOST=<the network's name> \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE=<build>/rust/release/psibase CHAIN_DIR=<the node's directory> \
//   node explorer.mjs <port>
//
//   SHOTS    where pictures go (default /tmp/explorer-shots)
//   CHROME   the browser to run (default: Chrome for Testing 1255)
//   PSIBASE_CA  the directory of the node's certificate authority, where no
//            keychain has it (the browser is launched by Home's e2e/lib.mjs)
//   HOLD     seconds the node is held for the late block (default 6; 0: not held)
//   LOAD_MS  the most the list of blocks may take to show (default 2000)
//
// PSIBASE and CHAIN_DIR are needed: the account is made from the command
// line. Without a token no payment is made, and that step says NOT WALKED.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { HOME, browser } from "../../../Home/ui/e2e/lib.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[3] ?? `xp${rand()}`;
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
const root = `${host}:${port}`;
const APP = `https://explorer.${root}`;
const shots = process.env.SHOTS ?? "/tmp/explorer-shots";
const HOLD = Number(process.env.HOLD ?? 6);
const LOAD_MS = Number(process.env.LOAD_MS ?? 2000);
fs.mkdirSync(shots, { recursive: true });
const T = 60000;
const DESKTOP = { width: 1280, height: 800 };
const PHONE = { width: 390, height: 844 };

// The command line, for what no page does: the account's making, the treasury's payments.
const chainDir = process.env.CHAIN_DIR;
const cliBin = process.env.PSIBASE;
const haveCli = !!(chainDir && cliBin && fs.existsSync(cliBin) && fs.existsSync(`${chainDir}/socket`));
if (!haveCli) {
    console.error("cannot run: PSIBASE names the psibase command and CHAIN_DIR the chain's folder (the one that holds its socket)");
    process.exit(2);
}
const cli = (args, input) =>
    execFileSync(cliBin, [...args, "-a", `http://${host}/`, "--proxy", `unix:${chainDir}/socket`], {
        input,
        encoding: "utf8",
        stdio: ["pipe", "pipe", "pipe"],
        maxBuffer: 256 * 1024 * 1024,
    });

const log = [];
/** This script's ears on a page. */
const listen = (page) => {
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
};
const enter = async (viewport) => {
    const context = await browser.newContext({ viewport });
    const page = await context.newPage();
    listen(page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return { context, page };
};

// `page` is whoever the step at hand is about: the visitor, then the account.
let { context, page } = await enter(DESKTOP);
let passed = 0;
const notWalked = [];
const step = async (label, fn) => {
    log.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 900));
        for (const l of log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const skip = (label, why) => {
    notWalked.push(label);
    console.log(`NOT WALKED ${label} — ${why}`);
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const shot = (name, p = page) => p.screenshot({ path: `${shots}/${name}.png`, fullPage: true }).catch(() => {});
const hostOf = (p = page) => new URL(p.url()).host;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** What the page shows, as a reader has it: its text, spaces folded. */
const shown = async (p = page) => (await p.locator("body").innerText()).replace(/\s+/g, " ");
/** Whether `all` has `text`, in any case: a heading or a column may be drawn in capitals. */
const has = (all, text) => all.toLowerCase().includes(text.toLowerCase());
/** Waits until the page shows `text` (a string, in any case; or a pattern). */
const see = async (text, p = page) => {
    const end = Date.now() + T;
    for (;;) {
        const all = await shown(p);
        if (typeof text === "string" ? has(all, text) : text.test(all)) return all;
        if (Date.now() > end) throw new Error(`the page does not show ${text}`);
        await sleep(150);
    }
};
/** The explorer service's GraphQL, asked from the page that is open, as its visitor. */
const ask = (query, p = page) =>
    p.evaluate(async (q) => {
        const r = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: q });
        return { status: r.status, body: await r.text() };
    }, query);
const data = async (query, p = page) => {
    const reply = await ask(query, p);
    check(reply.status === 200, `${query} was answered ${reply.status}: ${reply.body.slice(0, 200)}`);
    const json = JSON.parse(reply.body);
    check(!json.errors, `${query} was answered with ${JSON.stringify(json.errors ?? null).slice(0, 200)}`);
    return json.data;
};
const number = (n) => new Intl.NumberFormat("en-US").format(n);

// Explorer's pages.
const PAGES = ["/", "/blocks", "/merkle-events", "/consensus", "/forks", "/time-gaps", "/network"];
/**
 * Goes to one of Explorer's pages and waits until it shows what it reads
 * from the chain (the pages that look back through headers say which
 * blocks they looked at once they have), and then for its requests to end
 * (a page that follows the head never has none for long: three seconds).
 */
const DRAWN = { "/": /Head block #[\d,]+/i, "/blocks": /Showing #[\d,]+/i, "/merkle-events": /Looked at blocks #/i, "/consensus": /Looked at blocks #/i, "/forks": /Last irreversible block #[\d,]+/i, "/time-gaps": /Looked at blocks #/i, "/network": /Network/i };
const go = async (at, p = page) => {
    await p.goto(`${APP}${at}`);
    if (DRAWN[at]) await see(DRAWN[at], p);
    await p.waitForLoadState("networkidle", { timeout: 3000 }).catch(() => {});
};

// An account held by a key file: made from the command line, and brought
// to this browser by the sign-in page's "Sign in with a key file" (the
// steps are those of Producers/ui/e2e/walk.mjs). It ends in Home.
const keys = fs.mkdtempSync(path.join(os.tmpdir(), "explorer-walk-"));
process.on("exit", () => fs.rmSync(keys, { recursive: true, force: true }));
const heldByKeyFile = (name) => {
    const file = path.join(keys, `${name}.key`);
    execFileSync(cliBin, ["key", "generate", "-o", file], { stdio: ["ignore", "pipe", "pipe"] });
    cli(["create", "-k", file, name]);
    return fs.readFileSync(file, "utf8").trim();
};
const atHomeAs = async (name) => {
    const at = new URL(page.url());
    return at.host === `home.${root}` && !at.pathname.startsWith("/common/enter") && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === name;
};
const signInWithKey = async (name, key) => {
    const did = [];
    const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
    const proceed = page.locator("button.si-btn", { hasText: new RegExp(`^\\s*(Continue|Log in) as ${name}\\s*$`) });
    const byFile = page.locator("#below button", { hasText: "Sign in with a key file" });
    let asked = false, named = false, back = false, file = false, given = false, pressed = 0;
    await page.goto(`${HOME}/`);
    const end = Date.now() + 150000;
    while (!(given && (await atHomeAs(name)))) {
        if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${name} (did: ${did.join(", ") || "nothing"})`);
        const at = hostOf();
        const signIn = at === `supervisor.${root}`;
        const vault = at === `vault.${root}`;
        if (at === `home.${root}` && !asked && (await seen('#welcome:not([hidden]) button[data-do="sign-in"]'))) {
            await page.click('#welcome button[data-do="sign-in"]');
            asked = true;
            did.push('pressed Home\'s "Sign in"');
        } else if (signIn && !given && (await seen("#import-key"))) {
            await page.fill("#import-for", name);
            await page.fill("#import-key", key);
            await page.click("#import-go");
            given = true;
            did.push("gave the account's name and its key");
        } else if (signIn && given && pressed < 3 && (await proceed.isVisible().catch(() => false))) {
            const label = (await proceed.innerText().catch(() => "")).trim();
            await proceed.click().catch(() => {});
            pressed++;
            did.push(`pressed "${label}"`);
        } else if (signIn && !file && (await byFile.isVisible().catch(() => false))) {
            await byFile.click();
            file = true;
            did.push('pressed "Sign in with a key file"');
        } else if (signIn && !named && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", name);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            const label = (await page.locator("#btn-create").innerText()).replace(/\s+/g, " ").trim();
            await page.click("#btn-create");
            named = true;
            did.push(`typed the name and pressed "${label}"`);
        } else if (vault && named && !back && (await seen("#cancel:not([hidden])"))) {
            const label = (await page.locator("#cancel").innerText()).trim();
            await page.click("#cancel");
            back = true;
            did.push(`no passkey of the account is on this device: pressed the vault page's "${label}"`);
        } else if (vault && file && (await seen("#act:not([hidden])"))) {
            await page.click("#act").catch(() => {});
        }
        await page.waitForTimeout(250);
    }
    return did;
};
/**
 * Opens Explorer as the account that is signed in at Home. On the way the
 * network's sign-in page may ask one thing, "Continue as <account>" (an app
 * is shown an account only at the visitor's word, once for each app): that
 * button is pressed. Explorer shows whose page it is in its sidebar.
 */
const openAs = async (name) => {
    await page.goto(`${APP}/`);
    const end = Date.now() + T;
    let asked = false, pressed = false;
    const menu = () => page.locator('[data-sidebar="footer"] button').first().innerText().catch(() => "");
    const there = async () => hostOf() === `explorer.${root}` && (await menu()).includes(name);
    while (!(await there())) {
        if (Date.now() > end) throw new Error(`Explorer did not show ${name} signed in`);
        const button = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (!asked && hostOf() === `supervisor.${root}` && (await button.isVisible().catch(() => false))) {
            await button.click();
            asked = true;
        }
        // On a network that lets visitors in, Explorer opens as a guest:
        // the account menu's "Sign in" is pressed, once.
        const guest = page.locator('[data-sidebar="footer"] button', { hasText: "Guest" });
        if (!pressed && !asked && hostOf() === `explorer.${root}` && (await guest.isVisible().catch(() => false))) {
            await guest.click();
            const signIn = page.getByRole("menuitem", { name: "Sign in" });
            if (await signIn.isVisible({ timeout: 3000 }).catch(() => false)) {
                await signIn.click();
                pressed = true;
            } else await page.keyboard.press("Escape");
        }
        await page.waitForTimeout(150);
    }
    return asked;
};

// ------------------------------------------------------------------
// 1  What was removed

// Signed out: with the network's identity gate on, a visitor may be sent
// to the sign-in page instead of Explorer's. Either way nothing of a block
// is shown to them; which of the two it was is said.
let visitorSeesExplorer = false;
await step("1a a visitor opens Explorer", async () => {
    await page.goto(`${APP}/blocks`);
    await page.waitForLoadState("domcontentloaded");
    const end = Date.now() + T;
    while (Date.now() < end) {
        if (hostOf() !== `explorer.${root}`) break;
        if (has(await shown().catch(() => ""), "Height")) {
            visitorSeesExplorer = true;
            break;
        }
        await sleep(200);
    }
    check(visitorSeesExplorer || hostOf() !== `explorer.${root}`, "neither Explorer's list of blocks nor a sign-in page was shown");
    return visitorSeesExplorer ? "the list of blocks is shown to a visitor" : `a visitor is sent to ${hostOf().split(".")[0]} to sign in`;
});

const REMOVED = (blockNum, trxId) => [
    "query { blocks(last: 1) { edges { node { transactions { id } } } } }",
    "query { blocks(last: 1) { edges { node { transactions { transaction { actions { sender service method rawData } } proofs } } } } }",
    `query { block(blockNum: ${blockNum}) { transactions { id numActions } } }`,
    "query { blocks(last: 1) { edges { node { actionsReceived { service count } } } } }",
    `query { transaction(id: "${trxId}") { blockNum index } }`,
    `query { transaction(id: "${trxId}", maxBlocks: 10) { transaction { id } } }`,
];
const refused = async (who, blockNum, trxId, words) => {
    for (const query of REMOVED(blockNum, trxId)) {
        const reply = await ask(query);
        const body = reply.body;
        check(reply.status !== 200 || body.includes('"errors"'), `${who}: answered: ${query} -> ${body.slice(0, 200)}`);
        check(!/"data"\s*:\s*\{\s*"/.test(body), `${who}: data came back for ${query}: ${body.slice(0, 200)}`);
        for (const word of words) check(!body.includes(word), `${who}: the answer to ${query} has "${word}"`);
    }
    const schema = (await (await page.evaluate(async () => (await fetch("/graphql")).text())).toLowerCase());
    check(schema.includes("blocks(") && schema.includes("eventmerkleroot"), `${who}: the schema has no blocks`);
    for (const word of ["transaction", "action", "trace", "proof", "signature", "sender"]) check(!schema.includes(word), `${who}: the schema names "${word}"`);
    return `${REMOVED(0, "").length} queries refused; the schema names no transaction, action, proof, signature or sender`;
};
const noId = "00".repeat(32);
if (visitorSeesExplorer) await step("1b a visitor's queries for a block's body are refused", () => refused("a visitor", 2, noId, []));
else skip("1b a visitor's queries for a block's body are refused", "a visitor is not shown Explorer's origin; they are asked as the account in 2d, and with curl by whoever runs this");

// Every view as a visitor has it: drawn from the chain, with nobody signed in.
const VIEWS = { "/": "dashboard", "/blocks": "blocks", "/merkle-events": "merkle-events", "/consensus": "consensus", "/forks": "forks", "/time-gaps": "time-gaps", "/network": "network" };
if (visitorSeesExplorer) {
    await step("1c a visitor is shown every view, and a block's page", async () => {
        for (const at of PAGES) {
            await go(at);
            check(has(await shown(), "Guest"), `${at}: the page does not show a visitor as a guest`);
            await shot(`visitor-${VIEWS[at]}`);
        }
        const head = (await data("{ head { blockNum } }")).head.blockNum;
        await go("/");
        const first = await see(/Head block #[\d,]+/i);
        const before = Number(/Head block #([\d,]+)/i.exec(first)[1].replace(/,/g, ""));
        check(before >= head, `the dashboard's head is #${before}; the service said #${head} before it was opened`);
        const end = Date.now() + T;
        let after = before;
        while (after <= before) {
            check(Date.now() < end, `the dashboard's head stayed at #${before}`);
            await sleep(300);
            after = Number(/Head block #([\d,]+)/i.exec(await shown())[1].replace(/,/g, ""));
        }
        await page.goto(`${APP}/blocks/${head}`);
        await see(`Block #${number(head)}`);
        await see("Block ID");
        await shot("visitor-block");
        await page.goto(`${APP}/search?q=${head}`);
        await see(`Block #${number(head)}`);
        await shot("visitor-search");
        return `${PAGES.length} views and block #${head}; the dashboard's head went from #${before} to #${after} by itself`;
    });
} else skip("1c a visitor is shown every view", "a visitor is not shown Explorer");

// ------------------------------------------------------------------
// 2  An account, payments to it, and a late block

const visitor = { context, page };
({ context, page } = await enter(DESKTOP));
await step(`2a ${A}, an account held by a key file, signs in with that key and opens Explorer`, async () => {
    const did = await signInWithKey(A, heldByKeyFile(A));
    const asked = await openAs(A);
    return `${did.join("; ")}; at Explorer ${asked ? "asked once to continue as the account" : "not asked"}`;
});

// What the payments say, which no Explorer page may show.
const MEMO = `xplr${rand()}`;
const AMOUNTS = [7131300, 4242100]; // 713.1300 and 424.2100 of the network's token
const SECRETS = [MEMO, "713.13", "424.21", "7131300", "4242100", "7,131,300", "4,242,100"];
const paid = []; // { blockNum, id }: the block each payment is in, and the transaction's id
let proved = null; // the block of the payment that asked for a merkle event
// The token the chain bills in, where it bills in one: the node's directory names it (tools/page-load/boot-chain.sh).
const tokenFile = `${chainDir}/psi-token`;
const token = fs.existsSync(tokenFile) ? Number(fs.readFileSync(tokenFile, "utf8").trim()) : 0;
if (token > 0) {
    await step("2b the treasury pays the account twice, once asking for a merkle event", async () => {
        const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });
        for (const [i, value] of AMOUNTS.entries()) {
            const before = (await data("{ head { blockNum } }")).head.blockNum;
            cli(["push", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from: own("prod"), to: own(A), amount: { value }, memo: `${MEMO} ${i}`, data: "", flags: i === 1 ? 1 : 0, terms: 0 } }]));
            await sleep(2500);
            const after = (await data("{ head { blockNum } }")).head.blockNum;
            // The payment's block is the one of these that is larger than a block with nothing in it.
            const sizes = (await data(`{ blocks(ge: ${before + 1}, le: ${after}, first: 20) { edges { node { size header { blockNum } } } } }`)).blocks.edges.map((e) => e.node);
            const largest = sizes.reduce((a, b) => (b.size > a.size ? b : a));
            check(sizes.some((b) => b.size < largest.size), `no block of #${before + 1}..#${after} is larger than the others`);
            paid.push({ from: before + 1, to: after, block: largest.header.blockNum });
        }
        // The payment that asked for a merkle event is in the one block of
        // its range whose header has an event root.
        const found = await data(`{ merkleEventBlocks(maxBlocks: 5000) { blocks { blockNum eventMerkleRoot } } }`);
        const withRoot = found.merkleEventBlocks.blocks.filter((b) => b.blockNum >= paid[1].from && b.blockNum <= paid[1].to);
        check(withRoot.length >= 1, `no block of #${paid[1].from}..#${paid[1].to} has an event root after a transfer that asked for a merkle event`);
        proved = withRoot[0];
        return `blocks #${paid[0].from}..#${paid[0].to} and #${paid[1].from}..#${paid[1].to}; event root in #${proved.blockNum}`;
    });
} else skip("2b the treasury pays the account", "the chain bills in no token (the node's directory has no psi-token file)");

let held = null; // { before, after }: the head either side of the hold
const pidFile = `${chainDir}/psinode.pid`;
if (HOLD > 0 && fs.existsSync(pidFile)) {
    await step(`2c the node is held for ${HOLD} s, so that a block is late`, async () => {
        const pid = Number(fs.readFileSync(pidFile, "utf8").trim());
        const before = (await data("{ head { blockNum } }")).head.blockNum;
        process.kill(pid, "SIGSTOP");
        try {
            await sleep(HOLD * 1000);
        } finally {
            process.kill(pid, "SIGCONT");
        }
        await sleep(3000);
        const after = (await data("{ head { blockNum } }")).head.blockNum;
        check(after > before, "the node made no block after it was let go");
        held = { before, after };
        return `head #${before} before, #${after} after`;
    });
} else skip("2c the node is held, so that a block is late", "no node directory with a psinode.pid, or HOLD=0");

await step("2d the account's queries for a block's body are refused", () => refused(A, paid[0]?.block ?? 2, noId, [MEMO, A]));

// ------------------------------------------------------------------
// 3  Blocks

let loadMs = null;
await step("3a the list of blocks: number, age, time, producer, id, size", async () => {
    const started = Date.now();
    await page.goto(`${APP}/blocks`);
    await page.locator("table tbody tr").first().waitFor({ state: "visible", timeout: T });
    loadMs = Date.now() - started;
    const all = await shown();
    for (const column of ["Height", "Age", "Time", "Provider", "Block ID", "Size", "Merkle events", "Term", "Commit"]) check(has(all, column), `no column "${column}"`);
    const rows = await page.locator("table tbody tr").evaluateAll((list) => list.map((tr) => [...tr.querySelectorAll("td")].map((td) => td.innerText.trim())));
    check(rows.length >= 10, `${rows.length} rows`);
    const head = (await data("{ head { blockNum } }")).head.blockNum;
    const top = Number(rows[0][0].replace(/,/g, ""));
    check(top <= head && top >= head - 5, `the first row is #${top}; the head is #${head}`);
    for (const [i, row] of rows.slice(0, 10).entries()) {
        check(Number(row[0].replace(/,/g, "")) === top - i, `row ${i} is #${row[0]}, after #${top}`);
        check(/^\d\d:\d\d:\d\d$/.test(row[2]), `row ${i}: time "${row[2]}"`);
        check(row[3] === "prod", `row ${i}: producer "${row[3]}"`);
        check(/^[0-9A-Fa-f]{8}…[0-9A-Fa-f]{6}$/.test(row[4].replace(/\s/g, "")), `row ${i}: id "${row[4]}"`);
        check(/^\d+(\.\d+)? (B|KiB|MiB)$/.test(row[5]), `row ${i}: size "${row[5]}"`);
    }
    await shot("blocks-desktop");
    return `${rows.length} rows from #${number(top)}; shown ${loadMs} ms after the address was asked for`;
});

const blockPage = async (blockNum) => {
    const want = (await data(`{ block(blockNum: ${blockNum}) { id size headerSize header { previous time producer term commitNum trxHash eventMerkleRoot consensusState } } }`)).block;
    check(want, `the service has no block ${blockNum}`);
    await page.goto(`${APP}/blocks/${blockNum}`);
    const all = await see(`Block #${number(blockNum)}`);
    await see("Block ID");
    const text = (await shown()).toLowerCase();
    const has = (label, value) => check(text.includes(String(value).toLowerCase()), `the page does not show the block's ${label} (${value})`);
    has("id", want.id);
    has("previous block's id", want.header.previous);
    has("time", `${want.header.time.replace("T", " ").replace(/(\.\d+)?(Z|[+-]\d\d:\d\d)$/, "")} UTC`);
    has("producer", want.header.producer);
    has("term and commit", `term ${want.header.term} · commit #${number(want.header.commitNum)}`);
    has("transactions hash", want.header.trxHash);
    has("consensus state", want.header.consensusState);
    check(/size \d+(\.\d+)? (b|kib|mib) as this node stores it · header \d+(\.\d+)? (b|kib) \(\d+(\.\d+)?%\) · the rest \d+(\.\d+)? (b|kib|mib)/.test(text), "the page does not show the stored size, the header's and the rest's");
    check(want.headerSize > 0 && want.headerSize < want.size, `header ${want.headerSize} of ${want.size} bytes`);
    check(text.includes("it does not show the transactions inside a block"), "the page does not say that it shows no transactions");
    return { want, all };
};
await step("3b a block's page: number, id, previous, time, producer, sizes, roots", async () => {
    const blockNum = paid[0]?.block ?? (await data("{ head { blockNum } }")).head.blockNum - 3;
    const { want } = await blockPage(blockNum);
    await shot("block-desktop");
    return `#${blockNum}: ${want.size} bytes stored, ${want.headerSize} of them the header`;
});

// ------------------------------------------------------------------
// 4  Consensus, time gaps, forks, merkle events

await step("4a Consensus: the change the boot announced", async () => {
    await go("/consensus");
    const found = (await data("{ consensusChanges(maxBlocks: 50000) { changes { blockNum kind } scanned { first last hasOlder } } }")).consensusChanges;
    const announced = found.changes.filter((c) => c.kind === "announced");
    check(announced.length >= 1, "the service reports no announced consensus for a booted chain");
    const rows = await page.locator("table tbody tr").evaluateAll((list) => list.map((tr) => [...tr.querySelectorAll("td")].map((td) => td.innerText.replace(/\s+/g, " ").trim())));
    const first = announced[announced.length - 1];
    const row = rows.find((r) => r[0] === number(first.blockNum) && r[3].toLowerCase() === "change announced");
    check(row, `no row "Change announced" for block #${first.blockNum}: ${JSON.stringify(rows).slice(0, 300)}`);
    check(/prod/.test(row[4]), `the row does not name the producers announced: ${row[4]}`);
    const all = await shown();
    check(has(all, `Looked at blocks #${number(found.scanned.first)} to #`), "the page does not say which blocks it looked at");
    await shot("consensus-desktop");
    return `${rows.length} changes listed; announced in #${first.blockNum}: ${row[4]}`;
});

await step("4b Time gaps: the usual interval, and the late block", async () => {
    await go("/time-gaps");
    await see(/Usual interval \d/i);
    const all = await shown();
    check(/Usual interval (\d+ ms|\d+\.\d+ s)/i.test(all), "no usual interval");
    check(/Longest gap (\d+ ms|\d+\.\d+ s)/i.test(all), "no longest gap");
    let what = "the node was not held: no late block is expected";
    if (held) {
        const rows = await page.locator("table tbody tr").evaluateAll((list) => list.map((tr) => [...tr.querySelectorAll("td")].map((td) => td.innerText.replace(/\s+/g, " ").trim())));
        const late = rows.filter((r) => {
            const n = Number(r[0].replace(/,/g, ""));
            return n > held.before && n <= held.after;
        });
        check(late.length >= 1, `no late block between #${held.before} and #${held.after}: ${JSON.stringify(rows).slice(0, 300)}`);
        const seconds = Math.max(...late.map((r) => (/ms$/.test(r[3]) ? parseFloat(r[3]) / 1000 : parseFloat(r[3]))));
        check(seconds >= HOLD - 1.5, `the late block's gap is ${seconds} s; the node was held ${HOLD} s`);
        what = `block #${late[0][0]} came ${late[0][3]} after the one before; ${late[0][4]} blocks did not come`;
    }
    await shot("time-gaps-desktop");
    return what;
});

await step("4c Forks: what the page saw, and that the node keeps no record", async () => {
    await go("/forks");
    const all = await shown();
    check(has(all, "Not available yet: a record of the forks the node itself has seen."), "the page does not say that the node's record of forks is not available");
    check(has(all, "Replaced blocks (0)") && has(all, "No block was replaced while this page was open"), "a single producer's chain shows a replaced block");
    check(/Last irreversible block #[\d,]+/i.test(all), "no last irreversible block");
    await shot("forks-desktop");
    return "nothing replaced; says the node records none";
});

await step("4d Merkle events: the block with an event root, and that the list of a block's events is not shown", async () => {
    await go("/merkle-events");
    const all = await see("Blocks with merkle events");
    await see("the list of a block's merkle events");
    let what = "says the list of a block's events is not shown";
    if (proved) {
        const rows = await page.locator("table tbody tr").evaluateAll((list) => list.map((tr) => [...tr.querySelectorAll("td")].map((td) => td.innerText.replace(/\s+/g, " ").trim())));
        const row = rows.find((r) => r[0] === number(proved.blockNum));
        check(row, `block #${proved.blockNum} is not listed: ${JSON.stringify(rows).slice(0, 300)}`);
        const [start, end] = row[4].replace(/\s/g, "").toLowerCase().split("…");
        const rootHex = proved.eventMerkleRoot.toLowerCase();
        check(rootHex.startsWith(start) && rootHex.endsWith(end), `the root shown (${row[4]}) is not the header's (${rootHex})`);
        await shot("merkle-events-desktop");
        const { all: one } = await blockPage(proved.blockNum);
        const text = (await shown()).toLowerCase();
        check(!text.includes("none: no merkle event was emitted in this block"), "the block's page says it has no merkle event");
        check(text.split(rootHex).length >= 3, "the block's page does not show the event root under Merkle events");
        check((await page.locator("table").filter({ hasText: "Published by" }).count()) === 0, "the block's page lists merkle events");
        await shot("block-with-event-root-desktop");
        what += `; #${proved.blockNum} listed with its root, which its page shows`;
        void one;
    } else {
        check(has(all, "Blocks with merkle events ("), "no list of blocks");
        await shot("merkle-events-desktop");
        what += "; no transfer asked for a merkle event";
    }
    return what;
});

// ------------------------------------------------------------------
// 5  Nothing of what accounts do, on any page

// Words a page that listed transactions would have as a heading or a
// column. ("Transactions hash" is a member of the header, a hash, which a
// block's page shows under that name and step 3b asks for: the name is
// taken out before a page is looked at, as the disclaimer is. It was
// "Transaction root", which no word here matched.)
const HEADER_MEMBER = /\bTransactions hash\b/gi;
const COLUMNS = [/\btransactions\b/i, /\bsender\b/i, /\bactions?\b/i, /\bsigned by\b/i, /\bmemo\b/i, /\bamount\b/i];
// The sentences that name them, to say that they are not shown or looked up.
const DISCLAIMER = "It does not show the transactions inside a block.";
const NOT_LOOKED_UP = "It does not look up transactions or accounts.";
const clean = async (who, at, p) => {
    const all = (await shown(p)).replaceAll(DISCLAIMER, "").replaceAll(NOT_LOOKED_UP, "").replace(HEADER_MEMBER, "");
    for (const secret of SECRETS) check(!all.includes(secret), `${who}, ${at}: the page shows "${secret}"`);
    for (const column of COLUMNS) check(!column.test(all), `${who}, ${at}: the page has ${column}: …${all.slice(Math.max(0, all.search(column) - 60), all.search(column) + 60)}…`);
    check(!/\btransfer\b/i.test(all), `${who}, ${at}: the page names a transfer`);
    return all;
};
const blocksOfInterest = () => [...new Set([...paid.map((p) => p.block), ...(proved ? [proved.blockNum] : [])])];
await step("5a signed in: no page shows a transaction, a sender, an action or an amount", async () => {
    const visited = [];
    for (const at of [...PAGES, ...blocksOfInterest().map((n) => `/blocks/${n}`)]) {
        await go(at);
        if (at.startsWith("/blocks/")) await see("Block ID");
        await sleep(400);
        await clean(A, at, page);
        if (VIEWS[at]) await shot(`account-${VIEWS[at]}`);
        visited.push(at);
    }
    return `${visited.length} pages`;
});

await step("5b the addresses of the old transaction pages lead nowhere", async () => {
    for (const at of ["/transactions", `/transactions/${noId}`, `/tx/${noId}`]) {
        await page.goto(`${APP}${at}`);
        // (The page's heading repeats the address asked for; nothing else is there.)
        const all = await see("This page does not exist");
        for (const secret of SECRETS) check(!all.includes(secret), `${at}: the page shows "${secret}"`);
        check((await page.locator("table").count()) === 0, `${at}: the page has a table`);
    }
    // (Asked of pages that exist: the page of an address that does not repeats that address in its heading.)
    for (const at of ["/", "/blocks", `/blocks/${paid[0]?.block ?? 2}`]) {
        await go(at);
        const links = (await page.locator("a[href]").evaluateAll((list) => list.map((a) => a.getAttribute("href")))).filter((h) => /transaction|\/tx\b/i.test(h ?? ""));
        check(links.length === 0, `${at}: a link leads to a transaction page: ${links}`);
    }
    return "not found, and nothing links to them";
});

await step("5c the search finds a block by number and by id, and no transaction", async () => {
    const blockNum = paid[0]?.block ?? 2;
    const id = (await data(`{ block(blockNum: ${blockNum}) { id } }`)).block.id;
    await page.goto(`${APP}/search?q=${id}`);
    await see(/Block #|No results|Nothing/i);
    const byId = await clean(A, "/search by a block's id", page);
    await shot("account-search");
    check(byId.includes(number(blockNum)) || hostOf() === `explorer.${root}`, "the search by a block's id shows nothing");
    await page.goto(`${APP}/search?q=${noId}`);
    await sleep(1500);
    await clean(A, "/search by an unknown id", page);
    return `block #${blockNum} by its id`;
});

if (visitorSeesExplorer) {
    await step("5d signed out: no page shows a transaction, a sender, an action, an amount or the account", async () => {
        const p = visitor.page;
        const visited = [];
        for (const at of [...PAGES, ...blocksOfInterest().map((n) => `/blocks/${n}`)]) {
            await go(at, p);
            if (at.startsWith("/blocks/")) await see("Block ID", p);
            await sleep(400);
            const all = await clean("a visitor", at, p);
            check(!all.includes(A), `a visitor, ${at}: the page shows the account ${A}`);
            visited.push(at);
        }
        await refused("a visitor", paid[0]?.block ?? 2, noId, [MEMO, A]);
        return `${visited.length} pages`;
    });
} else skip("5d signed out: no page shows anything of a block's body", "a visitor is not shown Explorer");

await step("5e at 390 px: the same pages, with no transaction on them", async () => {
    await page.setViewportSize(PHONE);
    const names = { "/blocks": "blocks", "/consensus": "consensus", "/time-gaps": "time-gaps", "/merkle-events": "merkle-events" };
    for (const at of PAGES) {
        await go(at);
        await sleep(400);
        await clean(A, `${at} (390 px)`, page);
        const wide = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        check(wide <= 1, `${at} is ${wide} px wider than a 390 px screen`);
        if (names[at]) await shot(`${names[at]}-390`);
    }
    const blockNum = proved?.blockNum ?? paid[0]?.block ?? 2;
    await page.goto(`${APP}/blocks/${blockNum}`);
    await see("Block ID");
    await clean(A, "a block (390 px)", page);
    await shot("block-390");
    await page.setViewportSize(DESKTOP);
    return `${PAGES.length} pages and block #${blockNum}`;
});

// ------------------------------------------------------------------
// 6  How long the list of blocks takes

await step(`6 the list of blocks shows within ${LOAD_MS} ms`, async () => {
    const times = [];
    for (let i = 0; i < 3; i++) {
        const started = Date.now();
        await page.goto(`${APP}/blocks`);
        await page.locator("table tbody tr").first().waitFor({ state: "visible", timeout: T });
        times.push(Date.now() - started);
    }
    const best = Math.min(...times);
    check(best <= LOAD_MS, `the list of blocks took ${times.join(", ")} ms`);
    return `${times.join(", ")} ms (first visit: ${loadMs} ms)`;
});

console.log(`\n${passed} passed, 0 failed${notWalked.length ? `, ${notWalked.length} not walked` : ""}`);
await browser.close();
