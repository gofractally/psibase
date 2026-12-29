// The host of client plugins (src/host/), end to end in Chromium with a
// virtual passkey against a running node: a page calls its own app's
// `/client/client-plugin.wasm` through `supervisor.wasm` in the supervisor's frame.
//
// The pages are HARNESS PAGES: blank documents this script serves, by
// answering the browser's request, at a path of an app's origin. They load
// the node's `/common/common-lib.js` and use `clientPlugin()`, as any page
// does. So the chain needs: the Supervisor package built with host/ and
// `supervisor.wasm` in it, common-lib with client-plugin.ts, and
// `/client/client-plugin.wasm` on the sites of tokens and nft.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> PSIBASE_HOST=<host> \
//   node client-host.mjs <port> [name]
//
// (with signup-steps.mjs beside it: the way through a sign-up is that file's).
//
// (On a chain whose certificate is the developer CA's, as tools/page-load/boot-chain.sh
// boots one, also NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem: some steps ask the node
// from this script's own process (the chain's id, a plugin's file, the supervisor's module,
// the list of key checkers), which trusts only what Node does.)
//
// Every step asserts what it says and prints PASS or FAIL.
//
// ON A NETWORK THAT BILLS (a chain booted from the Genesis package, as
// tools/tokens-demo/demo-chain.sh boots one) it also proves what is SIGNED
// when the account's fuel is below its auto-fill threshold, by reading the
// transaction that is PUSHED (the body of the POST to /push_transaction,
// unpacked here by a reader of its own, not the host's): see "FUEL" below.
// The auto-fill setting is the DEVICE's (one row the host keeps for the
// user in this browser, changed with no transaction): those steps change
// it, prove that nothing is pushed for it, and end with it on, below 20%,
// up to the initial amount; on a network that does not bill they print one
// SKIP line and assert nothing.
import { execFileSync } from "node:child_process";
import { createHash, X509Certificate } from "node:crypto";
import fs from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";
// (The way through a sign-up, as every script of this directory takes it: beside this file.)
import { carryOn } from "./signup-steps.mjs";
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
// (`apiRequest`: a request from this script's own process with a cookie jar of its own, for what is asked AS NOBODY.)
const { chromium, request: apiRequest } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

// The port is always given: a default would be somebody's chain.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node client-host.mjs <port> [name]   (the port of the chain to test against; there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? readableName("host1");
console.log(`names: A = ${kindOf(A)}`);
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const here = path.dirname(new URL(import.meta.url).pathname);
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
// PSIBASE_CA: the folder of a CA made for the run (`ca.pem`; `ca.key` for the outside host below). Chromium is told
// that CA's KEY and nothing else: it takes a server that presents a certificate with that key, which the node does by
// sending the CA's certificate after its own (as signin-lib.mjs and production-walk.mjs `trustOnly` have it). Without
// PSIBASE_CA nothing is told, and the browser trusts what the system does.
const runCa = process.env.PSIBASE_CA;
const trusted = runCa ? [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(new X509Certificate(fs.readFileSync(path.join(runCa, "ca.pem"))).publicKey.export({ type: "spki", format: "der" })).digest("base64")}`] : [];
// (Kept from when a harness document did not come from the node: Chrome
// will not let such a page embed a frame from a loopback address unless its
// local-network check is off. A page the node serves needs no such flag.)
const browser = await chromium.launch({
    executablePath: exe,
    headless: true,
    args: ["--disable-features=LocalNetworkAccessChecks", ...trusted],
});
const context = await browser.newContext({ viewport: { width: 1100, height: 800 } });
// (`page` is the visitor's window. A sign-up ends in another: the vault's, where the passkey is made and which goes
// on to Home and to the app; `signedUp` below makes that one `page`.)
let page = await context.newPage();
const log = [];
const requests = [];
const watch = (p) => {
    p.on("console", (m) => {
        log.push(`[${m.type()}] ${m.text().slice(0, 300)}`);
        // CONSOLE=<file>: everything every tab says, whole, as it is said.
        if (process.env.CONSOLE) fs.appendFileSync(process.env.CONSOLE, `[${m.type()}] ${m.text()}\n`);
    });
    p.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    p.on("request", (r) => requests.push(r.url()));
};
watch(page);
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
        protocol: "ctap2",
        ctap2Version: "ctap2_1",
        transport: "internal",
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        hasLargeBlob: true,
        automaticPresenceSimulation: true,
    },
});

// THE HARNESS PAGES, and why NOTHING IS ROUTED in this script.
//
// A harness is a page at an app's own origin that this script wrote. It
// used to be put there by a route (the answer to a made-up address was
// fulfilled by the script). But a route on a context, whatever it matches,
// makes EVERY request of that context pause in the browser until this
// script's process lets it go; and a legacy plugin's call is a SYNCHRONOUS
// request on the page's own thread (src/plugin/plugin-host.ts,
// `sendRequestNow`). A tab navigated on while such a request waited for the
// script did not move for 30 s and more (seen here with the legacy wallet;
// found by the tokens track in its own script). So no route is installed,
// ever, on anything: this script opens legacy pages.
//
// Instead a harness is a small document the NODE serves at every app's
// origin to anybody, with no content policy of its own and no script
// (`/common/chainid`, `/common/rootdomain`: a line of JSON), and the
// harness's script is run in it as the document is made (an init script:
// nothing of the network is touched). Which address is which harness is
// all that tells them apart.
const HARNESS_PATH = "/common/chainid";
// A page that uses the LEGACY supervisor, to ask it what the host's page is answered without it.
const LEGACY_HARNESS_PATH = "/common/rootdomain";
// For three steps the supervisor's host-only frame must fail. With no route
// to answer `/host.html` otherwise, the frame's own document is made to:
// this item of the supervisor origin's localStorage, set by `hostFrame()`
// below for the length of a step, is read as that frame's document is made.
//   "absent"          the frame's document is replaced by an empty one
//                     before its script is asked for: it loads and says
//                     nothing, as the answer to an address that is not
//                     there does;
//   "other-protocol"  it says it is ready with a protocol nobody speaks,
//                     before its own script can say anything.
// And one mode in which it does NOT fail:
//   "in-frame"        the frame's address is given `?host=frame` before its
//                     script runs (src/host/frame.ts: the host then lives in
//                     the frame, as in a browser with no SharedWorker).
const HOST_FRAME_SWITCH = "__e2e-host-frame";
await context.addInitScript(
    ([clientPath, legacyPath, hostFrameSwitch]) => {
        if (window.top !== window) {
            // The supervisor's host-only frame, in a step that needs it to fail.
            if (window.location.pathname !== "/host.html" || !window.location.hostname.startsWith("supervisor.")) return;
            let mode = null;
            try {
                mode = window.localStorage.getItem(hostFrameSwitch);
            } catch {
                // No storage here: the frame is left as it is.
            }
            if (mode === "absent") window.location.replace("about:blank");
            else if (mode === "other-protocol") window.parent.postMessage({ type: "CLIENT_HOST_READY", protocol: 99 }, "*");
            else if (mode === "in-frame") window.history.replaceState(null, "", "/host.html?host=frame");
            return;
        }
        const client = async () => {
        const lib = await import("/common/common-lib.js");
        const plugin = lib.clientPlugin();
        window.states = [];
        window.events = [];
        plugin.onState((s) => window.states.push(s));
        for (const name of ["synced", "stale", "balance_changed"])
            plugin.on(name, (args) => window.events.push({ name, args }));
        window.plugin = plugin;
        window.lib = lib;
        window.sessions = [];
        plugin.onSession?.((s) => window.sessions.push(s));
        window.changes = 0;
        plugin.onSessionChanged?.(() => (window.changes += 1));
        window.page1 = { page: { first: 20, after: null, last: null, before: null } };
        window.live = () => new Promise((resolve) => {
            const stop = plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } });
        });
        window.ready = true;
        };
        const legacy = async () => {
        const lib = await import("/common/common-lib.js");
        const supervisor = lib.getSupervisor();
        window.accounts = (intf, method, params = []) => supervisor.functionCall({ service: "host", plugin: "accounts", intf, method, params });
        window.login = (intf, method, params = []) => supervisor.functionCall({ service: "host", plugin: "login", intf, method, params });
        window.legacy = (service, intf, method, params = []) => supervisor.functionCall({ service, plugin: "plugin", intf, method, params });
        window.ready = true;
        };
        const run = window.location.pathname === clientPath ? client : window.location.pathname === legacyPath ? legacy : undefined;
        if (!run) return;
        const start = () => run().catch((e) => console.error("harness:", e));
        // (The supervisor's frame is appended to the body: not before there is one.)
        if (document.body) start();
        else document.addEventListener("DOMContentLoaded", start);
    },
    [HARNESS_PATH, LEGACY_HARNESS_PATH, HOST_FRAME_SWITCH],
);
/**
 * Makes `tab` a page of the supervisor's origin that has the two removers of
 * what the host keeps (src/host/storage-keys.ts, which imports nothing) as
 * `window.forgetHostSession` and `window.eraseHostKept`: a document the node
 * serves there, and the functions imported into it as a module from a blob.
 * Nothing is routed.
 */
const hostKeptPage = async (tab) => {
    const source = fs.readFileSync(path.join(here, "../src/host/storage-keys.ts"), "utf8");
    const script = `${stripTypeScriptTypes(source)}\nwindow.forgetHostSession = forgetHostSession; window.eraseHostKept = eraseHostKept; window.ready = true;`;
    await tab.goto(`https://supervisor.${root}/common/chainid`);
    await tab.evaluate(async (text) => {
        const url = URL.createObjectURL(new Blob([text], { type: "text/javascript" }));
        try {
            await import(url);
        } finally {
            URL.revokeObjectURL(url);
        }
    }, script);
    await tab.waitForFunction(() => window.ready === true, null, { timeout: 20000 });
};
/** Runs `during` with the supervisor's host-only frame failing as `mode` says (see HOST_FRAME_SWITCH), in every tab; then as served again. */
const hostFrame = async (mode, during) => {
    const at = await context.newPage();
    try {
        await at.goto(`https://supervisor.${root}/common/chainid`);
        await at.evaluate(([name, value]) => window.localStorage.setItem(name, value), [HOST_FRAME_SWITCH, mode]);
        try {
            return await during();
        } finally {
            await at.evaluate((name) => window.localStorage.removeItem(name), HOST_FRAME_SWITCH);
        }
    } finally {
        await at.close();
    }
};

// ---------------------------------------------------------------------
// THE PUSHED TRANSACTION, read from the bytes that leave the browser.
// THE PACKED `Transaction` IS READ BY THE ONE READER OF ITS FORM, the shared
// library's (common-lib src/transaction-bytes.ts `readTransaction`: strict,
// it throws on bytes that are not exactly a transaction in its one form), so
// a change of the form turns this walk with it and no place inside a
// transaction is counted here. (It is not src/host/transaction.ts, which is
// what is under test.)
// THE ENVELOPE around it, `SignedTransaction { transaction, proofs, .. }` of
// rust/psibase/src/block.rs, has no reader in the shared library yet, so its
// two members are taken out here: a record is `u32 size of its fixed part`,
// the fixed part (a member of no fixed size is a u32 offset from the fixed
// part's start), then the members' bytes; the list of proofs is its u32
// offsets (from the list's start; the first says how many) and then each
// proof's bytes; the last member ends where its container ends. THESE LINES
// GO when the shared library reads the envelope too.
const u32 = (b, at) => b.readUInt32LE(at);
const u64 = (b, at) => b.readBigUInt64LE(at);
/** The same bytes as a Buffer: the steps read numbers and text out of them. */
const buffer = (bytes) => Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
/** The envelope's two members: the packed transaction's bytes, and the proofs (each its bytes), in order. */
const pushedEnvelope = (body) => {
    const proofsAt = 4 + u32(body, 8);
    const list = body.subarray(proofsAt);
    const count = list.length === 0 ? 0 : u32(list, 0) / 4;
    return {
        transaction: body.subarray(4 + u32(body, 4), proofsAt),
        proofs: Array.from({ length: count }, (_, i) => list.subarray(u32(list, 4 * i), i + 1 < count ? u32(list, 4 * (i + 1)) : list.length)),
    };
};
/**
 * What a pushed `SignedTransaction` says, in order: `actions` (each `{ sender, service, method, data }`), `claims`
 * (each `{ checker, data }`) and `proofs` (each its bytes). For EVIDENCE: a claim after the signer's own and, at the
 * same place among the proofs, its proof.
 * `checker`: the claim's first member AS IT STANDS (the shared reader's `verifier`, 32 bytes). It names what checks
 * the claim BY THE HASH OF ITS CODE (gofractally/psibase#3275), never by an account: it is read as no number here,
 * and compared with none.
 */
const pushedBody = (body) => {
    const { transaction, proofs } = pushedEnvelope(body);
    const { actions, claims } = readTransaction(new Uint8Array(transaction));
    return {
        actions: actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, data: buffer(a.rawData) })),
        claims: claims.map((c) => ({ checker: buffer(c.verifier), data: buffer(c.rawData) })),
        proofs,
    };
};
/**
 * tokens's transfer(token_id, from, to, amount, memo, data, flags, terms), from its packed arguments: the fixed part
 * (68 bytes after its size) is the token, the two addresses in line (25 bytes each: trustee, beneficiary, kind, and
 * the tag, a 64-bit number, 0 for none), where the amount, the memo and the data are, the flags and the terms.
 */
const transferArgs = (d) => {
    const at = (i) => 4 + u32(d, 58 + 4 * i); // amount, memo, data
    const address = (from) => ({ trustee: u64(d, from), beneficiary: u64(d, from + 8), kind: d[from + 16], tag: u64(d, from + 17) });
    return {
        token: u32(d, 4),
        from: address(8),
        to: address(33),
        amount: u64(d, at(0) + 1),
        memo: d.subarray(at(1), at(2)).toString("utf8"),
        data: d.subarray(at(2)),
        flags: d[70],
        terms: d[71],
    };
};
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
// (The chain's checker ACCOUNTS, from the one table of them in JavaScript; the one reader in JavaScript of the
// packed list the node answers of them, and where it is answered; and the one reader of a packed transaction, for
// what is pushed, above.)
import { checkerAccounts } from "../../../CommonApi/common/packages/common-lib/src/verifier.ts";
import { CHECKERS_PATH, readCheckers } from "../../../CommonApi/common/packages/common-lib/src/checkers.ts";
import { readTransaction } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes.ts";
// Method numbers as the Rust type gave them (src/host/transaction.fixture.json).
const { methods } = JSON.parse(fs.readFileSync(path.join(here, "../src/host/transaction.fixture.json"), "utf8"));
const METHOD = { transfer: BigInt(methods.transfer), refresh_res: BigInt(methods.refresh_res) };
const SERVICES = Object.fromEntries(["tokens", "vserver", "transact", "accounts", "auth-sig"].map((name) => [accountNumber(name), name]));
/** Every transaction pushed by any page, frame or worker of this browser, in order. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
    const body = request.postDataBuffer();
    const entry = { url: request.url(), actions: undefined, status: undefined, error: undefined };
    try {
        Object.assign(entry, body ? pushedBody(body) : {});
    } catch (e) {
        // A BODY THE ONE READER REFUSES is not an empty transaction: a step that asks for its actions is told the
        // reader's own words and fails with them (a check that "no action is a refill" must not pass on nothing read).
        // Its claims and proofs are left out: a step that reads them says so.
        const why = `a pushed body was not read: ${e?.message ?? e}`;
        Object.defineProperty(entry, "actions", {
            get() {
                throw new Error(why);
            },
        });
    }
    pushes.push(entry);
    request
        .response()
        .then(async (response) => {
            // The reply is a PushReply (packages/system/Transact/PUSH-LEVELS.md): `error` is there iff the outcome is not ok.
            const reply = await response?.json().catch(() => undefined);
            entry.error = reply?.error ?? (reply && reply.outcome !== "ok" ? `outcome ${reply.outcome}` : null);
            // What the node said of the block: in the reply's body (the block the transaction is IN), and the reply's stamp.
            const headers = response?.headers() ?? {};
            entry.node = { level: reply?.level, outcome: reply?.outcome, inBlock: reply?.block?.number, block: headers["psibase-block"] };
            entry.status = response?.status() ?? 0;
        })
        .catch(() => (entry.status = 0));
});
// What the node REFUSED, and every answer about a client plugin's file, as the browser's network layer saw it
// (a page's, a frame's or a worker's request): kept with what the tabs say, so that a step that fails shows the
// answer it failed on. (A host that is told "not there" for an app's plugin says "<app> has no client plugin"
// and keeps to that: which answer it was is only known here.)
context.on("response", (response) => {
    const url = response.url();
    const plugin = /\/client-plugin\.wasm(\?|$)/.test(url);
    if (response.status() < 400 && !plugin) return;
    const line = `[response] ${response.status()} ${response.request().method()} ${url.slice(0, 200)}${plugin ? ` (block ${response.headers()["psibase-block"] ?? "not said"})` : ""}`;
    log.push(line);
    if (process.env.CONSOLE) fs.appendFileSync(process.env.CONSOLE, line + "\n");
});
/** One action in words: `service.method` where the name is known, and for a transfer where it goes. */
const told = (a, user) => {
    const service = SERVICES[a.service] ?? `service#${a.service}`;
    const method = Object.entries(METHOD).find(([, n]) => n === a.method)?.[0] ?? `method#${a.method}`;
    if (service !== "tokens" || method !== "transfer") return `${service}.${method}`;
    const t = transferArgs(a.data);
    const fuel = t.to.trustee === accountNumber("vserver") && t.to.beneficiary === accountNumber(user) && t.to.kind === 31;
    return `tokens.transfer(${fuel ? `to ${user}'s own fuel` : "to another account"}, ${t.amount} units, memo "${t.memo}")`;
};

let failed = 0;
const step = async (label, fn) => {
    try {
        const note = await fn();
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 500)}`);
        console.log("     at " + page.url());
        // SHOTS=<dir>: what every tab shows when a step fails.
        if (process.env.SHOTS)
            for (const [i, p] of context.pages().entries()) {
                console.log(`     tab ${i} at ${p.url()}`);
                await p.screenshot({ path: path.join(process.env.SHOTS, `client-host-fail-${failed}-tab${i}.png`) }).catch(() => undefined);
            }
        for (const l of log.slice(-12)) console.log("     " + l);
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
/**
 * A page that was sent to the sign-in page to LOG OUT does not stay where it was sent: that page, having logged
 * out, goes on by itself to the app's own address, and the node sends a signed-out visit back to the sign-in
 * page (without `intent`). Until that has ended, a `goto` of this script is "interrupted by another navigation".
 * So a step that logs out waits here until the tab has arrived: at the sign-in page with no `intent` left (or,
 * on a network that lets a signed-out visitor in, at the app), with its document loaded.
 */
const loggedOutSettled = async (p = page) => {
    // (On its way the tab passes the app's `/common/accept-session`, which has no `intent` either and is not where it stays.)
    await p.waitForURL((u) => !u.searchParams.has("intent") && u.pathname !== "/common/accept-session", { waitUntil: "load", timeout: 60000 });
    // Arrived: the address is the same at three looks a quarter of a second apart, and its document is loaded.
    // (A `goto` made before that lands on a page the tab then leaves by itself: a click there is a click on another page.)
    for (let same = 0, last = p.url(), looks = 0; same < 2 && looks < 80; ++looks) {
        await p.waitForTimeout(250);
        same = p.url() === last ? same + 1 : 0;
        last = p.url();
    }
    await p.waitForLoadState("load", { timeout: 60000 }).catch(() => undefined);
};
/**
 * `goto`, for a tab that may still be moving by itself: a navigation of the page's own that ends ours is waited
 * out and ours is made again (twice at most; anything else that fails, fails).
 */
const go = async (p, url) => {
    for (let attempt = 0; ; ++attempt) {
        try {
            return await p.goto(url);
        } catch (e) {
            if (attempt === 2 || !/interrupted by another navigation/.test(String(e.message))) throw e;
            console.log(`     (a navigation of the page's own ended the script's to ${url.slice(0, 120)}: waited out, made again)`);
            await p.waitForLoadState("load", { timeout: 60000 }).catch(() => undefined);
        }
    }
};
const harness = async (app, p = page) => {
    await go(p, `https://${app}.${root}${HARNESS_PATH}`);
    await p.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
};
const legacyPluginRequests = () => requests.filter((u) => /\/plugin\.wasm|\/[a-z-]+\.wasm/.test(u) && !/client-plugin\.wasm|supervisor\.wasm/.test(u));

/**
 * THE VISITOR, as signup-steps.mjs walks one through a sign-up (gofractally/psibase#2532): the sign-up service's
 * first page, its provider (a stand-in with a page of its own, #login and #approve, is signed in to as the name;
 * the development provider, tools/page-load/boot-chain.sh, has no page), the invite's own page where the name is
 * chosen, the vault's window where the passkey is made, Home, and on to the wallet.
 *
 * The passkey is on the device of the window it was made in, and opens its account only there: that window is
 * `page` from then on.
 */
const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true };
/** From the sign-up service's first page (after "Create an account") to the wallet, as the new account `name`. */
const signedUp = async (name) => {
    visitor.page = page;
    const did = await carryOn(visitor, name, { host: `tokens.${root}` });
    page = visitor.page;
    watch(page);
    return did;
};

await step(`${A}: an account made in the browser with a passkey`, async () => {
    await page.goto(`https://tokens.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    await signedUp(A);
    await page.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/", { timeout: 60000 });
    await page.waitForTimeout(1500);
});

const frameList = (p = page) => p.evaluate(() => [...document.querySelectorAll("iframe")].map((f) => `${f.id} ${new URL(f.src).pathname}`));
// The legacy supervisor's own bundle (its startup, its plugin loader).
const legacyBundleRequests = () => requests.filter((u) => /\/assets\/(main|supervisor|legacy-start)-/.test(u));

await step("a page that only uses clientPlugin() gets the HOST-ONLY frame: live as the user with none of the legacy supervisor loaded (the token is read directly from the key store's record)", async () => {
    requests.length = 0;
    await harness("tokens");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
    const frames = await frameList();
    expect(frames.length === 1 && frames[0] === "iframe-client-host /host.html", `the frames are ${JSON.stringify(frames)}`);
    expect(legacyBundleRequests().length === 0, `the legacy supervisor was loaded: ${legacyBundleRequests().join(" ")}`);
    expect(legacyPluginRequests().length === 0, `legacy plugin files were fetched: ${legacyPluginRequests().slice(0, 3).join(" ")}`);
    expect(!log.some((l) => /read the legacy way/.test(l)), `the direct reader had no answer: ${log.find((l) => /read the legacy way/.test(l))}`);
    return `${requests.length} requests by the page and its frame, 0 of the legacy supervisor's`;
});

await step("a page of tokens reaches its client plugin: the state is live, as the user", async () => {
    await harness("tokens");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live", `the state is ${JSON.stringify(state)}`);
    expect(state.user === A && state.service === "tokens", `it is ${state.user} at ${state.service}`);
    expect(state.session > 0, "no session number");
    return `session ${state.session}`;
});

// A SIGN-UP TAKES THE INVITE'S GIFT (gofractally/psibase#2532): the account's first transaction, signed in the
// vault's window as the sign-up ends, accepts psi and takes what the invite carried (100.0000 as
// tools/signup/open-signup.sh sets the sign-up service). So a new account has its psi when it first reaches the
// wallet, and nothing waits for it. (Before, 100.0000 waited from genesis until the user accepted and claimed them
// with the wallet plugin's `accept`; a claim through the plugin is walked on the wallet's page by
// Tokens/ui/e2e/wallet.mjs, and no longer here: nothing is left waiting to claim.)
await step("a new account has the invite's gift as its own: 100.0000 psi, taken in the sign-up; nothing waits for it", async () => {
    await page.waitForFunction(async () => (await window.plugin.call("balances", window.page1)).edges.find((e) => e.node.token.id === 1)?.node.amount === "100.0000", null, { timeout: 30000, polling: 500 }).catch(() => undefined);
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const own = got.edges.find((e) => e.node.token.id === 1)?.node;
    expect(own?.amount === "100.0000", `psi is ${own?.amount} when the new account first reaches the wallet`);
    const waits = (await page.evaluate(() => window.plugin.call("waiting", window.page1))).edges.map((e) => e.node).filter((n) => n.incoming);
    expect(waits.length === 0, `something still waits for the new account: ${JSON.stringify(waits)}`);
    return "100.0000 psi, nothing waiting";
});

await step("balances: 100.0000 psi, read at a block, from the plugin", async () => {
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const psi = got.edges.find((e) => e.node.token.id === 1)?.node;
    expect(psi?.amount === "100.0000", `psi is ${psi?.amount}`);
    expect(got.block > 0, `the answer names no block (${got.block})`);
    return `as of block ${got.block}`;
});

await step("the plugin says each block: `synced` arrives with a block that grows", async () => {
    await page.waitForFunction(() => window.events.filter((e) => e.name === "synced").length >= 3, null, { timeout: 20000 });
    const blocks = await page.evaluate(() => window.events.filter((e) => e.name === "synced").map((e) => e.args.block));
    expect(blocks.every((b, i) => i === 0 || b > blocks[i - 1]), `the blocks are ${blocks}`);
    return `blocks ${blocks.slice(0, 3).join(", ")}…`;
});

await step("a wrong method and wrong arguments are refused by the host, as values", async () => {
    const [none, bad] = await page.evaluate(async () => {
        const a = await window.plugin.attempt("no_such_method", {});
        const b = await window.plugin.attempt("balances", {});
        return [a, b].map((r) => (r.ok ? "ok" : `${r.error.source}/${r.error.code}`));
    });
    expect(none.startsWith("host/"), `no_such_method gave ${none}`);
    expect(bad === "host/bad-arguments", `balances({}) gave ${bad}`);
    return `${none}, ${bad}`;
});

await step("send 1.5 psi: the command resolves when applied; the balance changes by the block's event", async () => {
    await page.evaluate(() => (window.events.length = 0));
    const sendBegan = Date.now();
    const receipt = await page.evaluate(() =>
        window.plugin.call("send", { token: 1, to: "prod", amount: "1.5000", memo: "from the browser host", require_ack: false }),
    );
    const sendMs = Date.now() - sendBegan;
    // (Said at once, whatever the assertions below find: how long a transaction takes from the call to its receipt.)
    console.log(`TIMING the first transaction of the page (the legacy key store is loaded for it): ${sendMs} ms`);
    expect(receipt && typeof receipt === "object", `the receipt is ${JSON.stringify(receipt)}`);
    // THE RECEIPT NAMES ITS BLOCK (the node's word for the block the transaction is in), and a read
    // made right after it is of that block or later: the session never reads below its own write.
    expect(Number.isInteger(receipt.block) && receipt.block > 0, `the receipt names no block: ${JSON.stringify(receipt)}`);
    const after = await page.evaluate(() => window.plugin.call("history", { token: 1, page: window.page1.page }));
    expect(Number.isInteger(after.block) && after.block >= receipt.block, `a read made after the write is of block ${after.block}, the write is in block ${receipt.block}`);
    expect(after.edges.length > 0, "the history read after the write does not have it");
    await page.waitForFunction(
        () => window.events.some((e) => e.name === "balance_changed" && e.args.balance.token.id === 1 && e.args.balance.amount === "98.5000"),
        null,
        { timeout: 20000 },
    );
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const psi = got.edges.find((e) => e.node.token.id === 1)?.node;
    expect(psi?.amount === "98.5000", `psi is ${psi?.amount}`);
    // THE NODE'S OWN WORD for the block, in the body of the reply to the push, which waits for the BLOCK to be
    // published (not finality): it names the block the transaction is in, and the reply's stamp is of that
    // block or later, so the read made on receipt has the write. Asserted, not assumed.
    const pushed = pushes.at(-1);
    expect(new URL(pushed.url).searchParams.get("wait_for") === "block", `the push was sent to ${pushed.url}`);
    const node = pushed.node ?? {};
    expect(node.level === "block" && node.outcome === "ok", `the node's reply to the push is level ${node.level}, outcome ${node.outcome}`);
    expect(Number.isInteger(node.inBlock) && node.inBlock > 0, `the node's reply to the push names no block: block.number ${node.inBlock ?? "absent"}, Psibase-Block ${node.block ?? "absent"}`);
    expect(Number(node.block) >= node.inBlock, `the reply was stamped Psibase-Block ${node.block ?? "absent"}, below the block the transaction is in, ${node.inBlock}`);
    expect(receipt.block === node.inBlock, `the receipt names block ${receipt.block}, the node said ${node.inBlock}`);
    expect(after.block >= node.inBlock, `the history read after the write is of block ${after.block}, below ${node.inBlock}`);
    // The block the signing frame took from the reply, as it said it.
    const said = log.map((l) => /the pushed transaction's block is (\d+)/.exec(l)?.[1]).filter(Boolean).pop();
    expect(Number(said) === node.inBlock, `the frame took the block ${said}, the node said ${node.inBlock}`);
    return `in block ${receipt.block} (the reply's block.number ${node.inBlock}; the reply was stamped Psibase-Block ${node.block}); the push waited for its block and took ${sendMs} ms; the history read right after it is of block ${after.block}`;
});

/**
 * WHAT A SEND OF MORE THAN THE BALANCE COMES TO, in the product's own words: the PLUGIN's failure (`source`: the plugin
 * answered, common-lib client-plugin.ts), of the kind `chain` (the chain refused the transaction: the supervisor hands
 * its refusal on as one text, `chain: <the service's words>`, src/supervisor.ts `hostSubmit`), with the token service's
 * sentence for an amount the balance does not hold (packages/user/Tokens/core/src/lib.rs, `Insufficient`). A send that
 * failed any other way (not signed in, no fuel, the node not reached, a plugin that did not answer) was not refused
 * by the chain for want of balance.
 */
const OVER_THE_BALANCE = "plugin: chain: insufficient balance";
/** A send of more than the balance, through `attempt`: "ok", or the failure's source and its words. */
const sendOverTheBalance = () =>
    page.evaluate(async () => {
        const a = await window.plugin.attempt("send", { token: 1, to: "prod", amount: "100000.0000", memo: "", require_ack: false });
        return a.ok ? "ok" : `${a.error.source}: ${a.error.message}`;
    });
/** Fails unless `came` (of `sendOverTheBalance`) is the chain's refusal for want of balance; says what it was. */
const refusedOverTheBalance = (came) => expect(came === OVER_THE_BALANCE, came === "ok" ? "a send of more than the balance was applied" : `a send of more than the balance failed, but not with the chain's refusal for want of balance: ${came}`);

await step("that first transaction, and only it, loaded the legacy path into the host-only frame (the key store signs)", async () => {
    expect(legacyBundleRequests().some((u) => /legacy-start-/.test(u)), "the legacy supervisor was not loaded, yet a transaction was signed");
    const files = requests.filter((u) => new URL(u).host.startsWith("supervisor.") || /\.wasm/.test(u)).length;
    const before = requests.length;
    // One the chain refuses: it is signed and sent all the same, and nothing changes.
    refusedOverTheBalance(await sendOverTheBalance());
    const after = requests.slice(before).filter((u) => /\/assets\/|\.wasm/.test(u));
    expect(after.length === 0, `a later transaction fetched files again: ${after.slice(0, 3).join(" ")}`);
    return `${files} supervisor and plugin files so far; the next transaction fetched none`;
});

await step("two transactions back to back, the second depending on the first: a sub-account is made with an amount, and that amount is withdrawn from it as soon as the first receipt is in (the host waits for the node's head to reach the first's block: not refused, not re-sent)", async () => {
    // A receipt names the block its transaction is IN while that block is still being produced, and the
    // node tries the next transaction against its last head: sent at once, the withdrawal would be tried
    // on a state that has no such sub-account.
    const name = `e2e${Date.now() % 100000}`;
    const from = pushes.length;
    const result = await page.evaluate(async (name) => {
        const began = performance.now();
        const first = await window.plugin.attempt("create_sub_account", { token: 1, name, amount: "0.2500", keep_when_empty: true });
        const between = performance.now();
        const second = first.ok ? await window.plugin.attempt("sub_withdraw", { token: 1, name, amount: "0.2500" }) : undefined;
        return { first, second, firstMs: Math.round(between - began), secondMs: Math.round(performance.now() - between) };
    }, name);
    console.log(`TIMING two dependent transactions back to back: the first ${result.firstMs} ms, the second (given at once, sent when the head reached the first's block) ${result.secondMs} ms`);
    expect(result.first.ok, `the first failed: ${JSON.stringify(result.first.error)}`);
    expect(result.second.ok, `the second, given right after the first's receipt, failed: ${JSON.stringify(result.second.error)}`);
    const [a, b] = [result.first.value, result.second.value];
    expect(Number.isInteger(a.block) && Number.isInteger(b.block) && b.block > a.block, `the receipts' blocks are ${a.block} and ${b.block}`);
    // Exactly two were pushed: nothing was refused and sent again.
    const sent = pushes.slice(from);
    expect(sent.length === 2, `${sent.length} transactions were pushed for the two commands`);
    return `blocks ${a.block} then ${b.block}; the second took ${result.secondMs} ms from its call to its receipt`;
});

await step("a send the chain refuses rejects with the reason, and nothing changes", async () => {
    const r = await sendOverTheBalance();
    refusedOverTheBalance(r);
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.find((e) => e.node.token.id === 1)?.node.amount === "98.5000", "the balance moved");
    return r.slice(0, 120);
});

/** The supervisor's frame of `p`: the host-only frame, or the legacy one. */
const supFrame = (p = page) => p.frames().find((f) => f.url().startsWith(`https://supervisor.${root}`));
/**
 * A write whose receipt names its block and that leaves the balance as it was: a sub-account made with an
 * amount, and the amount withdrawn again. A read as of the block BEFORE the withdrawal shows the balance
 * 0.2500 short: that is how a read below the write is told from one at it.
 */
const writeAndBack = (p = page) =>
    p.evaluate(async (name) => {
        await window.plugin.call("create_sub_account", { token: 1, name, amount: "0.2500", keep_when_empty: true });
        return window.plugin.call("sub_withdraw", { token: 1, name, amount: "0.2500" });
    }, `r${Date.now() % 1000000}`);
const psiOf = (got) => got.edges.find((e) => e.node.token.id === 1)?.node.amount;
/**
 * THE RELOAD RIGHT AFTER A WRITE. A receipt is of APPLICATION: it names block N while the node's head is
 * N-1. The host keeps the session from reading below N, but the host ENDS with its last tab; the only tab
 * loaded again at once starts a new host, and its first read must still not be below the write (the
 * Profiles page showed an empty profile after "Saved"). Returns what it saw.
 */
const reloadedAfterWrite = async (expected) => {
    const before = await page.evaluate(() => window.live());
    const receipt = await writeAndBack();
    expect(Number.isInteger(receipt.block) && receipt.block > 0, `the receipt names no block: ${JSON.stringify(receipt)}`);
    // What the signing frame wrote down as the receipt passed: the block, and a time. Read before the page goes.
    const record = await supFrame().evaluate((name) => window.localStorage.getItem(name), `psibase-client-host-floor:${await page.evaluate(async () => (await fetch("/common/chainid")).json())}:${A}`);
    expect(JSON.parse(record ?? "{}").floor === receipt.block, `the record of the last transaction's block is ${record}, the receipt names block ${receipt.block}`);
    // At once: nothing is waited for between the receipt and the navigation.
    await harness("tokens");
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
    // It is ANOTHER host (the one that held the floor is gone): otherwise this step proved nothing.
    expect(state.session !== before.session, `the host survived the reload (session ${state.session}): nothing was proved`);
    expect(Number.isInteger(got.block) && got.block >= receipt.block, `the new host's FIRST read is of block ${got.block}: below the write, which is in block ${receipt.block}`);
    expect(psiOf(got) === expected, `the first read after the reload shows ${psiOf(got)} psi: the state before the write (expected ${expected})`);
    return `the write is in block ${receipt.block}; a new host (session ${state.session}, was ${before.session}); its first read is of block ${got.block}`;
};

await step("the only tab loaded again RIGHT AFTER a receipt (the host that held the floor ends with it): the new host's first read is not below the write (the signing frame wrote the block down, the new frame stated it)", async () => {
    return reloadedAfterWrite("98.5000");
});

await step("the same with the host IN THE FRAME (no SharedWorker: every reload ends the host): the first read after the reload is not below the write", async () => {
    return hostFrame("in-frame", async () => {
        // (The frame's address, once the browser lists the frame under it: right after a load it may not yet, and
        // one run of this step failed there with no frame to ask.)
        const frameAddress = async () => {
            for (let i = 0; i < 100 && !supFrame(); ++i) await page.waitForTimeout(100);
            return supFrame()?.url() ?? "no frame of the supervisor's";
        };
        const inFrame = (address) => address.startsWith("https://") && new URL(address).search === "?host=frame";
        await harness("tokens");
        const first = await frameAddress();
        expect(inFrame(first), `the supervisor's frame is at ${first}`);
        await page.evaluate(() => window.live());
        const note = await reloadedAfterWrite("98.5000");
        const second = await frameAddress();
        expect(inFrame(second), `after the reload the supervisor's frame is at ${second}`);
        return note;
    });
});

await step("loaded again, the page is live as the user and answered (the token is read from the key store each start: nothing of it is at rest)", async () => {
    requests.length = 0;
    await harness("tokens");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
    await page.evaluate(() => window.plugin.call("balances", window.page1));
    // What the host has at rest in localStorage: only the record of the block of the user's last transaction
    // (src/host/floor-record.ts), which is a block number and a time and NOTHING else: no token is in it.
    const atRest = await supFrame().evaluate(() =>
        Object.keys(window.localStorage)
            .filter((k) => k.includes("client-host"))
            .map((k) => [k, window.localStorage.getItem(k)]),
    );
    const chainId = await page.evaluate(async () => (await fetch("/common/chainid")).json());
    for (const [name, value] of atRest) {
        expect(name === `psibase-client-host-floor:${chainId}:${A}`, `the supervisor's localStorage holds ${name}`);
        expect(/^\{"floor":[0-9]{1,10},"at":[0-9]{13}\}$/.test(value), `the record of the last transaction's block is ${value}: more than a block number and a time`);
    }
    expect(atRest.length === 1, `the supervisor's localStorage holds ${JSON.stringify(atRest.map(([k]) => k))}: the record of the last transaction's block was expected, alone`);
    return `${requests.length} requests in all, ${legacyPluginRequests().length} of them legacy plugin files`;
});

await step("a second tab of the same user is served by the SAME host: one session, and an event of the plugin reaches both", async () => {
    const other = await context.newPage();
    watch(other);
    requests.length = 0;
    await harness("tokens", other);
    const [mine, theirs] = [await page.evaluate(() => window.live()), await other.evaluate(() => window.live())];
    await other.evaluate(() => window.plugin.call("balances", window.page1));
    // The host already has the user's token: the second tab reads no key
    // store, so it fetches no legacy plugin file and asks no query of its own.
    const secondTab = `${requests.length} requests, ${legacyPluginRequests().length} legacy plugin files, ${requests.filter((u) => /\/graphql/.test(u)).length} queries`;
    expect(legacyPluginRequests().length === 0, `the second tab fetched legacy plugin files: ${legacyPluginRequests().slice(0, 3).join(" ")}`);
    expect(theirs.status === "live" && theirs.user === A, `the second tab's state is ${JSON.stringify(theirs)}`);
    expect(mine.session === theirs.session, `two hosts: sessions ${mine.session} and ${theirs.session}`);
    await other.evaluate(() => (window.events.length = 0));
    await page.evaluate(() =>
        window.plugin.call("send", { token: 1, to: "prod", amount: "0.5000", memo: "seen in both tabs", require_ack: false }),
    );
    await other.waitForFunction(
        () => window.events.some((e) => e.name === "balance_changed" && e.args.balance.amount === "98.0000"),
        null,
        { timeout: 20000 },
    );
    await other.close();
    // The first tab goes on when the second is gone.
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.find((e) => e.node.token.id === 1)?.node.amount === "98.0000", "the first tab's balance is not 98.0000");
    return `session ${mine.session}; the second tab: ${secondTab}`;
});

await step("a tab that JOINS a live host right after a write in another tab reads nothing below it: it is the same host, which holds the floor", async () => {
    const mine = await page.evaluate(() => window.live());
    const receipt = await writeAndBack();
    const other = await context.newPage();
    watch(other);
    try {
        await harness("tokens", other);
        const got = await other.evaluate(() => window.plugin.call("balances", window.page1));
        const theirs = await other.evaluate(() => window.live());
        expect(theirs.session === mine.session, `two hosts: sessions ${mine.session} and ${theirs.session}`);
        expect(Number.isInteger(got.block) && got.block >= receipt.block, `the joining tab's first read is of block ${got.block}, the write is in block ${receipt.block}`);
        expect(psiOf(got) === "98.0000", `the joining tab's first read shows ${psiOf(got)} psi`);
        return `the write is in block ${receipt.block}; the joining tab's first read is of block ${got.block}, in the same session ${theirs.session}`;
    } finally {
        await other.close();
    }
});

await step('eraseHostKept(), as "Erase what this browser kept" calls it, while a tab\'s host holds the tables open: it resolves at once with the database gone, and the host goes on; forgetHostSession(), as a sign-out calls it, removes the records of a last transaction\'s block', async () => {
    // The functions themselves (src/host/storage-keys.ts, which imports nothing),
    // run in a page of the supervisor's origin in a second tab. A host that
    // did not close its connection when told would hold the deletion up.
    // The plugin keeps a row on the device first, so there is something to remove.
    await page.evaluate(() => window.plugin.call("watch", { token: 1, on: true }));
    const other = await context.newPage();
    await hostKeptPage(other);
    const rowsBefore = await other.evaluate(
        () =>
            new Promise((resolve) => {
                const open = indexedDB.open("psibase-client-plugin-tables", 1);
                open.onupgradeneeded = () => open.result.createObjectStore("rows");
                open.onsuccess = () => {
                    const count = open.result.transaction("rows").objectStore("rows").count();
                    count.onsuccess = () => (open.result.close(), resolve(count.result));
                };
            }),
    );
    expect(rowsBefore > 0, "the plugin kept nothing on the device, so the step proves nothing");
    // The records of the last transaction's block (floor-record.ts) go with the host's session part: this
    // user's, written by the signing frame in the steps above, and one of another user on another network.
    const floors = () => other.evaluate(() => Object.keys(window.localStorage).filter((k) => k.startsWith("psibase-client-host-floor:")));
    await other.evaluate(() => window.localStorage.setItem("psibase-client-host-floor:beef:somebody", JSON.stringify({ floor: 7, at: Date.now() })));
    const floorsBefore = await floors();
    expect(floorsBefore.length === 2, `the records of a last transaction's block before it are ${JSON.stringify(floorsBefore)}`);
    const took = await other.evaluate(async () => {
        const began = performance.now();
        await window.forgetHostSession();
        await window.eraseHostKept();
        return Math.round(performance.now() - began);
    });
    const floorsAfter = await floors();
    expect(floorsAfter.length === 0, `after forgetHostSession() these records are left: ${JSON.stringify(floorsAfter)}`);
    const left = await other.evaluate(async () => (await indexedDB.databases()).map((d) => d.name));
    await other.close();
    expect(took < 1500, `it took ${took} ms: the deletion was held up`);
    expect(!left.includes("psibase-client-plugin-tables"), "the database is still there");
    // The plugin's persistent tables are written and read again afterwards.
    await page.evaluate(() => window.plugin.call("watch", { token: 1, on: true }));
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.length > 0, "the plugin no longer answers");
    return `${rowsBefore} row(s) removed, database deleted, in ${took} ms; ${floorsBefore.length} records of a last transaction's block removed`;
});

await step("a page of another app reaches that app's plugin, not tokens's", async () => {
    await harness("nft");
    const state = await page.evaluate(() => window.live());
    expect(state.service === "nft", `it is at ${state.service}`);
    const r = await page.evaluate(async () => {
        const a = await window.plugin.attempt("balances", window.page1);
        return a.ok ? "ok" : `${a.error.source}/${a.error.code}`;
    });
    expect(r !== "ok", "nft's page was answered tokens's balances");
    return r;
});

await step("an app with no client plugin: the state says so and a call is `unavailable`; nothing else breaks", async () => {
    await harness("branding");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "stale" && /no client plugin/.test(state.reason), `the state is ${JSON.stringify(state)}`);
    const r = await page.evaluate(async () => {
        const a = await window.plugin.attempt("anything", {});
        return a.ok ? "ok" : `${a.error.source}/${a.error.code}`;
    });
    expect(r === "host/unavailable", `the call gave ${r}`);
    // What is not the plugin's still answers there: who the app is entered as (the frame's own
    // read) and the network's name (the host's own query).
    const session = await page.evaluate(() => window.plugin.session());
    expect(JSON.stringify(session) === JSON.stringify({ user: null, accounts: [] }), `session() is ${JSON.stringify(session)}`);
    const name = await page.evaluate(() => window.plugin.networkName());
    expect(typeof name.name === "string" && name.name.length > 0, `networkName() is ${JSON.stringify(name)}`);
    return `session() ${JSON.stringify(session)}, networkName() ${JSON.stringify(name)}`;
});

await step("a supervisor with no host-only frame (what answers at host.html loads and says nothing, as an address that is not there does): the page uses the legacy frame and is answered", async () => {
    await hostFrame("absent", async () => {
        await harness("tokens");
        const state = await page.evaluate(() => window.live());
        expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
        const frames = await frameList();
        expect(frames.length === 1 && frames[0] === "iframe-supervisor /", `the frames are ${JSON.stringify(frames)}`);
        const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
        expect(got.edges.length > 0, "no balances");
    });
});

await step("a host-only frame that speaks other messages: the same, at once", async () => {
    return hostFrame("other-protocol", async () => {
        const began = Date.now();
        await harness("tokens");
        const state = await page.evaluate(() => window.live());
        expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
        const frames = await frameList();
        expect(frames.length === 1 && frames[0] === "iframe-supervisor /", `the frames are ${JSON.stringify(frames)}`);
        return `live in ${Date.now() - began} ms`;
    });
});

await step("the wallet's own page (the legacy path) still shows the balance", async () => {
    // In a tab of its own, closed afterwards: the steps below go on in the first tab. (The
    // legacy page has been seen to keep its tab from navigating on for 30 s and more.)
    const wallet = await context.newPage();
    try {
        await wallet.goto(`https://tokens.${root}/`);
        await wallet.waitForFunction(() => /98\.[05]/.test(document.body.innerText), null, { timeout: 60000 });
    } finally {
        await wallet.close();
    }
});

// ---------------------------------------------------------------------
// FUEL, on a network that bills: what is SIGNED when the account's fuel is
// below its auto-fill threshold. Every assertion reads the PUSHED
// transaction's action list.
//
// THE AUTO-FILL SETTING IS THE DEVICE'S, NOT THE CHAIN'S: whether it is on,
// the percent below which the fuel is filled and the level it is topped up
// to are ONE ROW the host keeps for the user in this browser (the resource
// app's client plugin's `AutoFill` table; `set_auto_fill` writes it,
// `auto_fill` reads it, and the host reads the same row when it bounds a
// fill before signing). Changing it pushes NO transaction. With nothing
// kept: on, below 20%, up to the INITIAL AMOUNT (the fuel the account was
// made with). The chain's `conf_buffer` row is read by nothing here.
{
    const SIGN_IN_PAGE = `https://supervisor.${root}/sign-in.html`;
    // WHO BILLS, in this walk: `vserver`, the billing service of the chain it is run on (what that chain's
    // `transact` answers to `billingService`). The host has the name from the chain and from nowhere else; the
    // walk writes it out to read what was pushed, and proves nothing on a chain that names another app.
    const VSERVER = accountNumber("vserver");
    const TOKENS = accountNumber("tokens");
    const ME = accountNumber(A);
    const isRefill = (a) => {
        if (a.service !== TOKENS || a.method !== METHOD.transfer) return false;
        const t = transferArgs(a.data);
        return t.to.trustee === VSERVER && t.to.beneficiary === ME && t.to.kind === 31;
    };
    const isRefresh = (a) => a.service === VSERVER && a.method === METHOD.refresh_res;
    /** Runs `act` and answers the transactions pushed meanwhile, once the node has answered each. */
    const pushedBy = async (act) => {
        const from = pushes.length;
        const called = Date.now();
        const result = await act().then((value) => ({ ok: true, value }), (error) => ({ ok: false, error: String(error?.message ?? error) }));
        const took = Date.now() - called;
        const began = Date.now();
        while (pushes.slice(from).some((p) => p.status === undefined) && Date.now() - began < 10000) await page.waitForTimeout(100);
        return { result, sent: pushes.slice(from), took };
    };
    const words = (sent) => sent.map((p) => `[${p.actions.map((a) => told(a, A)).join(", ")}]`).join(" ");
    const applied = (p) => p.status === 200 && p.error === null;
    /** The resource app's own page, entered as the account. */
    const resourcesPage = async () => {
        await harness("vserver");
        const state = await page.evaluate(() => window.live());
        if (state.user === A && state.status === "live") return;
        // Not entered at that app in this browser yet: entered as an account the device already has.
        await page.bringToFront();
        await page.goto(`${SIGN_IN_PAGE}?step=account&app=vserver&path=${encodeURIComponent(HARNESS_PATH)}`);
        await page.click(`button:has-text("Continue as ${A}")`, { timeout: 60000 });
        await page.waitForURL((u) => u.host === `vserver.${root}` && u.pathname === HARNESS_PATH, { timeout: 60000 });
        await page.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
        await page.waitForFunction((u) => window.plugin.state().user === u && window.plugin.state().status === "live", A, { timeout: 30000 });
    };
    const fuelNow = () => page.evaluate(() => window.plugin.call("fuel", {}));
    /** An amount of units written with the decimals `like` is written with. */
    const written = (units, like) => {
        const decimals = like.includes(".") ? like.length - like.indexOf(".") - 1 : 0;
        const digits = units.toString().padStart(decimals + 1, "0");
        return decimals ? `${digits.slice(0, -decimals)}.${digits.slice(-decimals)}` : digits;
    };
    const autoFillNow = () => page.evaluate(() => window.plugin.call("auto_fill", {}));
    /**
     * Keeps the setting on this device, and answers what was pushed meanwhile (nothing, if it is what it says).
     * `topUp`: the level in the token's smallest unit, as digits; "": the account's initial amount.
     */
    const setAutoFill = (on, threshold, topUp) =>
        pushedBy(async () => {
            const value = await page.evaluate(([on, threshold_percent, top_up]) => window.plugin.call("set_auto_fill", { on, threshold_percent, top_up, at: Date.now() }), [on, threshold, String(topUp)]);
            // (A transaction would be on its way by now; one that is not yet gets this long to show itself.)
            await page.waitForTimeout(1000);
            return value;
        });
    /** The rows the host keeps in this browser for the resource app's `AutoFill` table, as [chain, user, app, table, key]: read in a tab of the supervisor's origin, from its IndexedDB. */
    const keptRows = async () => {
        const tab = await context.newPage();
        try {
            await tab.goto(`https://supervisor.${root}/common/chainid`);
            return await tab.evaluate(async () => {
                if (!(await indexedDB.databases()).some((d) => d.name === "psibase-client-plugin-tables")) return [];
                const db = await new Promise((resolve, reject) => {
                    const open = indexedDB.open("psibase-client-plugin-tables");
                    open.onsuccess = () => resolve(open.result);
                    open.onerror = () => reject(open.error);
                });
                try {
                    const keys = await new Promise((resolve, reject) => {
                        const all = db.transaction("rows", "readonly").objectStore("rows").getAllKeys();
                        all.onsuccess = () => resolve(all.result);
                        all.onerror = () => reject(all.error);
                    });
                    return keys.filter((k) => Array.isArray(k) && k[2] === "vserver" && k[3] === "AutoFill");
                } finally {
                    db.close();
                }
            });
        } finally {
            await tab.close();
        }
    };
    const hostSend = (memo) =>
        pushedBy(() => page.evaluate((memo) => window.plugin.call("send", { token: 1, to: "prod", amount: "0.1000", memo, require_ack: false }), memo));
    const legacySend = async (memo) => {
        await page.goto(`https://tokens.${root}${LEGACY_HARNESS_PATH}`);
        await page.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
        return pushedBy(() =>
            page.evaluate(
                (memo) => window.legacy("tokens", "transfer", "send", [1, "prod", "0.1000", memo, false]),
                memo,
            ),
        );
    };

    let before; // the account's fuel as found, with nothing kept on this device
    let billed = false;
    let asked = false; // whether the network could be asked at all
    await step("FUEL: the resource app's own page says the account's fuel; NOTHING IS KEPT on this device, so auto-fill is on, below 20%, up to the initial amount", async () => {
        await resourcesPage();
        before = await fuelNow();
        asked = true;
        billed = before.enabled === true;
        if (!billed) return "this network does not bill";
        expect(/^[0-9]+$/.test(before.balance) && /^[0-9]+$/.test(before.capacity) && BigInt(before.capacity) > 0n, `fuel() is ${JSON.stringify(before)}`);
        const kept = await autoFillNow();
        expect(kept.on === true && kept.threshold_percent === 20 && kept.top_up === "" && Number(kept.at) === 0, `with nothing kept, auto_fill() is ${JSON.stringify(kept)}`);
        expect((await keptRows()).length === 0, "the host keeps an auto-fill row in this browser already");
        expect(/^[0-9]+$/.test(before.initial) && BigInt(before.initial) > 0n, `the account has no initial amount: ${JSON.stringify(before)}`);
        expect(before.threshold_percent === 20 && before.capacity === before.initial, `the defaults are not below 20% up to the initial amount: ${JSON.stringify(before)}`);
        expect(BigInt(before.balance) <= BigInt(before.initial), `the fuel ${before.balance} is above the initial amount ${before.initial}`);
        return `fuel ${before.balance_text} of ${before.capacity_text} (token ${before.token}), refilled below ${before.threshold_percent}%; the initial amount is ${before.initial_text}`;
    });
    if (!asked) {
        // (The step above failed and said why: this is not a network that does not bill.)
        console.log("NOT RUN FUEL: the steps that read the pushed transactions were not run, because the account's fuel could not be read");
    } else if (!billed) {
        console.log("SKIP FUEL: this network does not bill: the fuel steps prove nothing here and assert nothing");
    } else {
        // A level a quarter above what the account holds, filled below 90%: the fuel is then below
        // its threshold, and after ONE refill it is above it again (a transaction costs far less than a tenth).
        const raised = () => fuelNow().then((f) => ((BigInt(f.balance) * 5n) / 4n).toString());
        const below = (f, percent) => BigInt(f.balance) * 100n < BigInt(f.capacity) * BigInt(percent);
        let lowAt; // the level under which the fuel is low, in units
        try {
            await step("FUEL: the setting is changed ON THIS DEVICE and NO transaction is pushed for it: on, below 90%, up to a level above what the account holds; the fuel is what it was", async () => {
                const had = await fuelNow();
                lowAt = await raised();
                const { result, sent } = await setAutoFill(true, 90, lowAt);
                expect(result.ok, `set_auto_fill failed: ${result.error}`);
                expect(sent.length === 0, `changing the setting pushed ${sent.length} transaction(s): ${words(sent)}`);
                const kept = await autoFillNow();
                expect(kept.on === true && kept.threshold_percent === 90 && kept.top_up === lowAt && Number(kept.at) > 0, `auto_fill() is ${JSON.stringify(kept)}`);
                const now = await fuelNow();
                expect(now.threshold_percent === 90 && now.capacity === lowAt && below(now, 90), `the fuel is not below its threshold: ${JSON.stringify(now)}`);
                expect(now.balance === had.balance, `the fuel went from ${had.balance} to ${now.balance}: something was paid`);
                return `nothing pushed; fuel ${now.balance_text} of ${now.capacity_text}, refilled below 90%`;
            });

            await step(`FUEL: it is kept for THIS USER in THIS BROWSER: one row of the host's own table, under ${A} and vserver; the page loaded again reads the same; a setting that is refused (in words) leaves it`, async () => {
                const rows = await keptRows();
                expect(rows.length === 1 && rows[0][1] === A && rows[0][4] === "00", `the host's rows for vserver's AutoFill are ${JSON.stringify(rows)}`);
                // A new document (and with it a new frame of the supervisor): what it reads is what is kept.
                await resourcesPage();
                const kept = await autoFillNow();
                expect(kept.on === true && kept.threshold_percent === 90 && kept.top_up === lowAt, `loaded again, auto_fill() is ${JSON.stringify(kept)}`);
                const percent = await setAutoFill(true, 0, lowAt);
                expect(!percent.result.ok && /1 to 100 percent/.test(percent.result.error) && percent.sent.length === 0, `a percent of 0 was answered ${JSON.stringify(percent.result)}`);
                const least = await fuelNow().then((f) => f.least);
                const level = await setAutoFill(true, 90, (BigInt(least) - 1n).toString());
                expect(!level.result.ok && /at least/.test(level.result.error) && level.sent.length === 0, `a level below the least (${least}) was answered ${JSON.stringify(level.result)}`);
                const still = await autoFillNow();
                expect(still.on === kept.on && still.threshold_percent === 90 && still.top_up === lowAt && Number(still.at) === Number(kept.at), `after two refusals auto_fill() is ${JSON.stringify(still)}`);
                return `the row ${JSON.stringify(rows[0].slice(1))}; refused: "${percent.result.error}", "${level.result.error}"`;
            });

            await step("FUEL: the resource app's OWN transaction carries no refill though one is due (the broker asks no fuel for a transaction of the fuel app itself, so no action of vserver ever follows a fuel prefix)", async () => {
                const low = await fuelNow();
                expect(low.threshold_percent === 90 && below(low, 90), `the fuel is not below its threshold: ${JSON.stringify(low)}`);
                // (Its one transaction that asks nobody: the account's billing history, which is off, is turned off.)
                const { result, sent } = await pushedBy(() => page.evaluate(() => window.plugin.call("keep_history", { on: false })));
                expect(result.ok, `keep_history failed: ${result.error}`);
                expect(sent.length === 1 && sent[0].actions.length === 1 && sent[0].actions[0].service === VSERVER && sent[0].actions[0].sender === ME && applied(sent[0]), `pushed: ${words(sent)}`);
                const now = await fuelNow();
                expect(below(now, 90), `the fuel is not below its threshold: ${JSON.stringify(now)}`);
                return `pushed ${words(sent)} with fuel ${now.balance_text} of ${now.capacity_text}, refilled below 90%`;
            });

            await step("FUEL (a) ON: with fuel below the threshold, a page's own transaction through the host is signed with EXACTLY the two pinned fuel actions and then the page's action, and applies; the fill is up to the level chosen on this device", async () => {
                const low = await fuelNow();
                await harness("tokens");
                await page.evaluate(() => window.live());
                const psi = async () => (await page.evaluate(() => window.plugin.call("balances", window.page1))).edges.find((e) => e.node.token.id === 1)?.node.amount;
                const had = await psi();
                const { result, sent } = await hostSend("with a refill");
                expect(result.ok, `the send failed: ${result.error}`);
                expect(sent.length === 1, `${sent.length} transactions were pushed: ${words(sent)}`);
                const actions = sent[0].actions;
                expect(actions.length === 3, `the pushed transaction has ${actions.length} actions: ${words(sent)}`);
                expect(actions.every((a) => a.sender === ME), "an action is sent by another account");
                // 1. tokens.transfer from the user's own balance into the user's own fuel, as the check pins it.
                const refill = transferArgs(actions[0].data);
                expect(actions[0].service === TOKENS && actions[0].method === METHOD.transfer, `the first action is ${told(actions[0], A)}`);
                expect(refill.from.trustee === ME && refill.from.beneficiary === ME && refill.from.kind === 0 && refill.from.tag === 0n, `it is not from the user's own balance: ${JSON.stringify(refill.from, (_, v) => (typeof v === "bigint" ? String(v) : v))}`);
                expect(refill.to.trustee === VSERVER && refill.to.beneficiary === ME && refill.to.kind === 31 && refill.to.tag === 0n, "it is not to the user's own fuel");
                expect(refill.token === low.token && refill.memo === "Refilling resource buffer" && refill.data.length === 0 && refill.flags === 0, `the refill is ${told(actions[0], A)}, token ${refill.token}`);
                // Exactly what is missing to the level chosen on this device: neither the chain's row nor the initial amount.
                expect(refill.amount === BigInt(lowAt) - BigInt(low.balance), `the refill of ${refill.amount} is not what is missing to the level ${lowAt} from ${low.balance}`);
                // 2. vserver.refresh_res with no arguments: the one byte 00.
                expect(isRefresh(actions[1]) && actions[1].data.length === 1 && actions[1].data[0] === 0, `the second action is ${told(actions[1], A)} with ${actions[1].data.toString("hex")}`);
                // 3. the page's own action: tokens.transfer to another account.
                const send = transferArgs(actions[2].data);
                expect(actions[2].service === TOKENS && actions[2].method === METHOD.transfer && !isRefill(actions[2]) && send.memo === "with a refill" && send.amount === 1000n, `the third action is ${told(actions[2], A)}`);
                expect(applied(sent[0]), `the node answered ${sent[0].status}: ${JSON.stringify(sent[0].error)}`);
                // It applied: the balance is less by what was sent and by what went into the fuel.
                const units = (text) => BigInt(text.replace(".", ""));
                await page.waitForFunction(async (had) => (await window.plugin.call("balances", window.page1)).edges.find((e) => e.node.token.id === 1)?.node.amount !== had, had, { timeout: 20000 });
                const has = await psi();
                expect(units(had) - units(has) === 1000n + refill.amount, `the balance went from ${had} to ${has}, the refill was ${refill.amount} units`);
                // And the fuel is at the level, less what this transaction itself cost.
                await resourcesPage();
                const full = await fuelNow();
                expect(BigInt(full.balance) <= BigInt(lowAt) && !below(full, 90), `after the fill the fuel is ${full.balance} of ${full.capacity}`);
                return `pushed ${words(sent)}; the balance went from ${had} to ${has}; fuel ${low.balance_text} -> ${full.balance_text} of ${full.capacity_text}`;
            });

            await step("FUEL: the fuel is at its level again, so the next transaction of the page carries no refill", async () => {
                await harness("tokens");
                await page.evaluate(() => window.live());
                const { result, sent, took } = await hostSend("no refill is due");
                console.log(`TIMING a later transaction of the page (everything loaded): ${took} ms`);
                expect(result.ok, `the send failed: ${result.error}`);
                expect(sent.length === 1 && sent[0].actions.length === 1 && !isRefill(sent[0].actions[0]) && applied(sent[0]), `pushed: ${words(sent)}`);
                return `pushed ${words(sent)}`;
            });

            await step("FUEL (b): a LEGACY page's transaction carries NO refill though the device's setting says one is due: the legacy path adds none any more (the setting is the device's, read by the host of client plugins alone), and the transaction applies", async () => {
                await resourcesPage();
                lowAt = await raised();
                const { result: set, sent: setting } = await setAutoFill(true, 90, lowAt);
                expect(set.ok && setting.length === 0, `set_auto_fill: ${JSON.stringify(set)}, pushed ${words(setting)}`);
                const low = await fuelNow();
                expect(low.capacity === lowAt && below(low, 90), `the fuel is not below its threshold: ${JSON.stringify(low)}`);
                const { result, sent } = await legacySend("legacy, no refill");
                expect(result.ok, `the legacy send failed: ${result.error}`);
                expect(sent.length === 1 && applied(sent[0]), `pushed ${sent.length}: ${JSON.stringify(sent.map((p) => [p.status, p.error]))}`);
                const actions = sent[0].actions;
                expect(!actions.some((a) => isRefill(a) || isRefresh(a)), `the legacy transaction carries a refill: ${words(sent)}`);
                expect(actions.some((a) => a.service === TOKENS && transferArgs(a.data).memo === "legacy, no refill"), `the legacy transaction has no send: ${words(sent)}`);
                await resourcesPage();
                const now = await fuelNow();
                expect(BigInt(now.balance) <= BigInt(low.balance) && below(now, 90), `the fuel rose: ${low.balance} -> ${now.balance}`);
                return `pushed ${words(sent)}; fuel ${low.balance_text} -> ${now.balance_text} of ${now.capacity_text}`;
            });

            await step("FUEL (c) OFF: with auto-fill turned off on this device (no transaction for that either) no fuel action is added, by the host or by the legacy path, though the fuel is below the threshold that is kept", async () => {
                await resourcesPage();
                const { result: set, sent: setting } = await setAutoFill(false, 90, lowAt);
                expect(set.ok, `set_auto_fill failed: ${set.error}`);
                expect(setting.length === 0, `turning auto-fill off pushed ${words(setting)}`);
                const kept = await autoFillNow();
                expect(kept.on === false && kept.threshold_percent === 90 && kept.top_up === lowAt, `turned off, auto_fill() is ${JSON.stringify(kept)}`);
                const low = await fuelNow();
                // (fuel() says 0 while it is off; the percent is kept for when it is turned on again.)
                expect(low.threshold_percent === 0 && low.capacity === lowAt && below(low, 90), `the setting is ${JSON.stringify(low)}`);
                await harness("tokens");
                await page.evaluate(() => window.live());
                const host = await hostSend("no auto-fill");
                expect(host.result.ok, `the send failed: ${host.result.error}`);
                expect(host.sent.length === 1 && host.sent[0].actions.length === 1 && !host.sent[0].actions.some((a) => isRefill(a) || isRefresh(a)) && applied(host.sent[0]), `the host pushed ${words(host.sent)}`);
                const legacy = await legacySend("legacy, no auto-fill");
                expect(legacy.result.ok, `the legacy send failed: ${legacy.result.error}`);
                expect(legacy.sent.length === 1 && !legacy.sent[0].actions.some((a) => isRefill(a) || isRefresh(a)) && applied(legacy.sent[0]), `the legacy path pushed ${words(legacy.sent)}`);
                await resourcesPage();
                const now = await fuelNow();
                expect(BigInt(now.balance) < BigInt(low.balance), `the fuel did not fall: ${low.balance} -> ${now.balance}`);
                return `the host pushed ${words(host.sent)}; the legacy path pushed ${words(legacy.sent)}; fuel ${low.balance_text} -> ${now.balance_text} of ${low.capacity_text}`;
            });

            await step("FUEL (d) ON again, the same row: the next transaction of the page carries the fill, to the level that was kept while it was off", async () => {
                await resourcesPage();
                const { result: set, sent: setting } = await setAutoFill(true, 90, lowAt);
                expect(set.ok && setting.length === 0, `set_auto_fill: ${JSON.stringify(set)}, pushed ${words(setting)}`);
                const low = await fuelNow();
                expect(low.threshold_percent === 90 && below(low, 90), `the fuel is not below its threshold: ${JSON.stringify(low)}`);
                await harness("tokens");
                await page.evaluate(() => window.live());
                const { result, sent } = await hostSend("filled again");
                expect(result.ok, `the send failed: ${result.error}`);
                expect(sent.length === 1 && sent[0].actions.length === 3 && isRefill(sent[0].actions[0]) && isRefresh(sent[0].actions[1]) && applied(sent[0]), `pushed: ${words(sent)}`);
                const refill = transferArgs(sent[0].actions[0].data);
                expect(refill.amount === BigInt(lowAt) - BigInt(low.balance), `the refill of ${refill.amount} is not what is missing to the level ${lowAt} from ${low.balance}`);
                return `pushed ${words(sent)}`;
            });
        } finally {
            await step("FUEL: the setting is put back to what nothing kept means (on, below 20%, no level of the user's own: the initial amount), again with no transaction", async () => {
                await resourcesPage();
                const { result, sent } = await setAutoFill(true, 20, "");
                expect(result.ok, `set_auto_fill failed: ${result.error}`);
                expect(sent.length === 0, `putting the setting back pushed ${words(sent)}`);
                const now = await fuelNow();
                expect(now.threshold_percent === 20 && now.capacity === before.initial, `the setting is ${JSON.stringify(now)}`);
                return `refilled below ${now.threshold_percent}% of ${now.capacity_text}`;
            });
        }
    }

    // -----------------------------------------------------------------
    // A STANDING PERMISSION: another app's page pays through the wallet
    // without the user being asked each time. The check where it is signed
    // (STANDING): the wallet's plugin submitted under a permission
    // (`under`), which is the wallet's plugin's own row and its own decision
    // (the host keeps no record of one), and both apps are entered as the user.
    //
    // No app on a chain takes such payments through a client plugin yet,
    // so the shop is psicl's test plugin (rust/psicl/tests/echo-plugin: its
    // `shop_*` methods call the wallet's `pay`), served as the
    // `/client/client-plugin.wasm` of a throwaway app account this script makes as
    // tools/tokens-demo/store.sh makes one. It needs the node's own client
    // and that plugin built:
    //   cargo build --release --target wasm32-unknown-unknown \
    //       --manifest-path rust/psicl/tests/echo-plugin/Cargo.toml --target-dir <dir>
    //   PSIBASE=<psibase> CHAIN_DIR=<the chain's directory> \
    //   SHOP_PLUGIN=<dir>/wasm32-unknown-unknown/release/echo_plugin.wasm node client-host.mjs <port>
    // Without them these steps print one SKIP line and assert nothing.
    // For a transaction with EVIDENCE to be APPLIED (and a wrong proof refused by the chain), also:
    //   VERIFY_WASM=<build>/VerifyMirror.wasm VERIFY_SCHEMA=<build>/VerifyMirror-schema.json
    // the test packages' verify service (packages/psibase_tests/src/VerifyMirror.cpp; the `wasm` build's
    // target VerifyMirror). Without them the shop's account holds no code, and the evidence steps show the HOST
    // refusing evidence for such an account, with nothing pushed. A NOTE line then says so. Either way the Supervisor package
    // of the chain must carry THIS tree's supervisor.wasm (the broker): an older one refuses every evidence.
    const SHOP = "echo";
    const cli = process.env.PSIBASE;
    const socket = process.env.CHAIN_DIR && path.join(process.env.CHAIN_DIR, "socket");
    const shopPlugin = process.env.SHOP_PLUGIN;
    if (!cli || !socket || !shopPlugin || !fs.existsSync(cli) || !fs.existsSync(socket) || !fs.existsSync(shopPlugin)) {
        console.log("SKIP STANDING: the steps of a payment under a standing permission were not run: they need PSIBASE, CHAIN_DIR and SHOP_PLUGIN (see the script)");
    } else {
        const P = (args, input) => execFileSync(cli, [...args, "-a", `http://${process.env.PSIBASE_HOST ?? "psibase.localhost"}/`, "--proxy", `unix:${socket}`], { input, stdio: ["pipe", "pipe", "pipe"] }).toString();
        const SHOP_N = accountNumber(SHOP);
        /** A second app with the same test plugin: a third app's page, in the step A SIGN-IN RENEWED. */
        const OTHER = "echob";
        let otherTab;
        const chain = (await (await context.request.get(`https://${root}/common/chainid`)).text()).replace(/"/g, "");
        // A page of the supervisor's origin: `eraseHostKept()` is called there, in the last STANDING step.
        const sup = await context.newPage();
        await hostKeptPage(sup);
        await sup.waitForFunction(() => window.ready === true, null, { timeout: 20000 });
        /** Enters the account at an app in this browser (the first tab has the passkey), coming back to `to`. */
        const enter = async (app, to) => {
            await page.bringToFront();
            await go(page, `${SIGN_IN_PAGE}?step=account&app=${app}&path=${encodeURIComponent(to)}`);
            await page.click(`button:has-text("Continue as ${A}")`, { timeout: 60000 });
            await page.waitForURL((u) => u.host === `${app}.${root}` && u.pathname === to, { timeout: 60000 });
        };
        let walletLoggedOut = false;
        const walletTab = await context.newPage();
        const shopTab = await context.newPage();
        watch(walletTab);
        watch(shopTab);
        const grant = () => walletTab.evaluate((shop) => window.plugin.call("allow", { app: shop, token: 1, each: "1.0000", total: "4.0000", days: 1 }), SHOP);
        const charge = (memo) => pushedBy(() => shopTab.evaluate((memo) => window.plugin.call("shop_charge", { token: 1, amount: "0.5000", memo }), memo));
        const said = (result) => String(result.error).replace(/^.*ClientPluginError: /s, "").split("\n")[0];
        /** THE WALLET'S REFUSAL of a payment by an app that holds no permission in the token, in the wallet's own words (packages/user/Tokens/plugin/src/errors.rs, `NoStanding`: its `pay` answers it before anything is signed). */
        const NO_STANDING = `${SHOP} has no permission to take payments in this token. It asks for one at the wallet.`;
        /**
         * The shop's payment REFUSED FOR WANT OF A PERMISSION: the call failed WITH THE WALLET'S REFUSAL ITSELF, and
         * nothing was pushed. `pushedBy` hands every throw of the call as `ok: false` (a page with no plugin on it, a
         * closed page, a timeout), so "it failed" alone is no refusal: the wallet's words are what tells a refusal from
         * those, and any other failure fails the step with what was thrown.
         */
        const refusedForNoStanding = ({ result, sent }) => {
            expect(!result.ok, `the payment was applied; pushed ${words(sent)}`);
            expect(String(result.error).includes(NO_STANDING), `the payment failed, but not with the wallet's refusal for want of a permission: ${String(result.error).slice(0, 300)}`);
            expect(sent.length === 0, `refused, yet a transaction was pushed: ${words(sent)}`);
            return said(result);
        };
        /** A tuple (bool, String) as the test plugin's `call` answers it, checked and handed on: [made, the words]. */
        const pair = (value, call) => {
            expect(Array.isArray(value) && value.length === 2 && typeof value[0] === "boolean" && typeof value[1] === "string", `${call} answered ${String(JSON.stringify(value)).slice(0, 200)}`);
            return value;
        };
        // A REQUEST ANOTHER APP'S PAGE MAKES OF THE WALLET (the steps "REQUEST" below, and one of STANDING).
        /** What a page of an app is told when its plugin recorded a request made for another app's page (src/host/host.ts, REQUEST_WAITING). */
        const REQUEST_WAITING = "host:request-waiting";
        /** Within this a refusal counts as given AT ONCE (a call between plugins and the wallet's writes to its table; nothing waits for a person). */
        const AT_ONCE_MS = 5000;
        /**
         * How long a call is waited for before this script says it is HELD (the broker holds a call for a decision for
         * up to 30 minutes: no step waits that out). HELD_CAP_MS: longer, to see how long a held call stays unanswered.
         */
        const HELD_CAP_MS = Number(process.env.HELD_CAP_MS ?? 15000);
        /** A page's call of its own plugin, with what was pushed meanwhile and how long the answer took; unanswered within the cap is a failure that says HELD. */
        const answered = (tab, method, args) =>
            pushedBy(() =>
                tab.evaluate(
                    ([method, args, cap]) =>
                        Promise.race([
                            window.plugin.call(method, args),
                            new Promise((_, reject) => setTimeout(() => reject(new Error(`HELD: the call had no answer after ${cap} ms`)), cap)),
                        ]),
                    [method, args, HELD_CAP_MS],
                ),
            );
        /** The id in the wallet's refusal "the user has to decide": 128 random bits, hex. */
        const idOf = (result) => /needs-user: tokens ([0-9a-f]{32}): /.exec(String(result.error))?.[1];
        /** The payment in a pushed transaction: the wallet's transfer from the user's own balance to the shop's. */
        const payment = (sent) => {
            const rest = sent[0].actions.filter((a) => !isRefill(a) && !isRefresh(a));
            if (rest.length !== 1 || rest[0].service !== TOKENS || rest[0].method !== METHOD.transfer || rest[0].sender !== ME) return undefined;
            const t = transferArgs(rest[0].data);
            return t.from.trustee === ME && t.from.beneficiary === ME && t.from.kind === 0 && t.to.trustee === SHOP_N && t.to.beneficiary === SHOP_N && t.to.kind === 0 ? t : undefined;
        };
        /**
         * Puts an app on the chain: the account, funded as a sign-up is, with psicl's test plugin as its /client/client-plugin.wasm.
         * ONCE for a chain and a plugin: a run on a chain where an earlier run of this script put the same app with the
         * same plugin's bytes changes nothing there (no second welcome, no more fuel, no second upload). What says so
         * is a file of this script's own in the system's temporary directory, named by the chain's id, the app and the
         * plugin's hash, written when the upload has been applied: nothing can be asked of the node about an app's
         * files without a token (it answers 401 to that, whether the file is there or not).
         */
        const putOnChain = async (app) => {
            const marker = path.join(os.tmpdir(), `client-host-e2e-${chain.slice(0, 16)}-${app}-${createHash("sha256").update(fs.readFileSync(shopPlugin)).digest("hex").slice(0, 16)}`);
            // (REUPLOAD=1: everything is sent again all the same, as every run did before.)
            if (!process.env.REUPLOAD && fs.existsSync(marker)) return `${app} is on this chain with this plugin already (an earlier run): nothing was sent`;
            try {
                P(["create", "-i", app]);
            } catch {
                // (It exists: this chain was used before.)
            }
            try {
                P(["push", "-"], JSON.stringify([{ sender: "prod", service: "genesis", method: "release", data: { to: app, amount: { value: 1000000 } } }]));
            } catch (e) {
                throw new Error(`${app} could not be funded (was the chain booted by demo-chain.sh?): ${String(e.stderr ?? e).slice(0, 300)}`);
            }
            // Its page's files are paid from its own fuel: more of it, from the treasury (as tools/tokens-demo/fuel.sh).
            const token = Number(fs.readFileSync(path.join(process.env.CHAIN_DIR, "psi-token"), "utf8").trim() || 1);
            const own = { trustee: "prod", beneficiary: "prod", kind: 0, tag: "0" };
            const fuel = { trustee: "vserver", beneficiary: app, kind: 31, tag: "0" };
            P(["push", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from: own, to: fuel, amount: { value: 50000000 }, memo: "fuel from the treasury", data: "", flags: 0, terms: 0 } }]));
            P(["upload", "-S", app, "-t", "application/wasm", shopPlugin, "/client/client-plugin.wasm"]);
            const served = await context.request.get(`https://${app}.${root}/client/client-plugin.wasm`);
            // (A network that lets nobody in unidentified answers 401 to a request with no token: the file is there.)
            expect(served.status() === 200 || served.status() === 401, `/client/client-plugin.wasm of ${app} answers ${served.status()}`);
            fs.writeFileSync(marker, new Date().toISOString());
            return undefined;
        };
        try {
            await step(`STANDING: a shop is put on the chain: the app account ${SHOP}, funded as a sign-up is, with psicl's test plugin as its /client/client-plugin.wasm`, async () => {
                return putOnChain(SHOP);
            });

            await step(`STANDING: ${A} is entered at the shop too, and the wallet's own page and the shop's page are open (one host: the wallet's plugin is loaded because its page is open)`, async () => {
                await enter(SHOP, HARNESS_PATH);
                await harness("tokens", walletTab);
                await harness(SHOP, shopTab);
                const [wallet, shop] = [await walletTab.evaluate(() => window.live()), await shopTab.evaluate(() => window.live())];
                expect(wallet.status === "live" && wallet.user === A, `the wallet's page is ${JSON.stringify(wallet)}`);
                expect(shop.status === "live" && shop.user === A && shop.service === SHOP, `the shop's page is ${JSON.stringify(shop)}`);
                expect(wallet.session === shop.session, `two hosts: sessions ${wallet.session} and ${shop.session}`);
            });

            await step("STANDING: with no permission given the shop's payment is refused, and nothing is pushed", async () => {
                return refusedForNoStanding(await charge("before any permission"));
            });

            await step("STANDING: the user gives the shop a standing permission ON THE WALLET'S OWN PAGE: the wallet's plugin writes it down, and nothing is signed for that", async () => {
                const from = pushes.length;
                await grant();
                expect(pushes.length === from, "giving a permission pushed a transaction");
            });

            await step("STANDING: a payment by the shop's page under that permission is signed, unasked, and applies: the pushed transaction is the wallet's transfer from the user to the shop", async () => {
                const before = (await walletTab.evaluate(() => window.plugin.call("balances", window.page1))).edges.find((e) => e.node.token.id === 1)?.node.amount;
                const { result, sent } = await charge("under a standing permission");
                expect(result.ok, `the payment failed: ${said(result)}`);
                expect(sent.length === 1 && applied(sent[0]), `pushed ${sent.length}: ${JSON.stringify(sent.map((p) => [p.status, p.error]))}`);
                const paid = payment(sent);
                expect(paid && paid.amount === 5000n && paid.memo === "under a standing permission", `the pushed transaction is ${words(sent)}`);
                await walletTab.waitForFunction(async (before) => (await window.plugin.call("balances", window.page1)).edges.find((e) => e.node.token.id === 1)?.node.amount !== before, before, { timeout: 20000 });
                return `pushed ${words(sent)}`;
            });

            await step("STANDING: with the WALLET logged out in this browser (one app's log-out; the shop stays entered) the payment is refused: a kept grant needs its app's session", async () => {
                await page.bringToFront();
                await page.goto(`${SIGN_IN_PAGE}?step=account&intent=guest&app=tokens&path=${encodeURIComponent("/")}`);
                // (The address only asks: the press logs out. sign-in/main.ts `intent=guest`.)
                await page.click("#leave-go", { timeout: 30000 });
                walletLoggedOut = true;
                await loggedOutSettled();
                await walletTab.waitForFunction(() => window.plugin.state().user === "" && window.plugin.state().session !== 0, null, { timeout: 30000 });
                const { result, sent } = await charge("the wallet is logged out");
                expect(!result.ok, "the payment was applied");
                expect(sent.length === 0, `a transaction was pushed: ${words(sent)}`);
                const why = said(result);
                // Entered again, as before.
                await enter("tokens", HARNESS_PATH);
                walletLoggedOut = false;
                await walletTab.waitForFunction((u) => window.plugin.state().user === u && window.plugin.state().status === "live", A, { timeout: 30000 });
                expect(/not-signed-in|not entered as/.test(result.error), `it was refused, but with: ${why}`);
                return why;
            });

            await step("STANDING: entered again, the payment passes again (the wallet's row outlived the log-out); after the user takes the permission back on the wallet's page the payment is refused", async () => {
                const again = await charge("entered again");
                expect(again.result.ok && again.sent.length === 1 && payment(again.sent) && applied(again.sent[0]), `the payment ${again.result.ok ? "pushed " + words(again.sent) : "failed: " + said(again.result)}`);
                await walletTab.evaluate((shop) => window.plugin.call("revoke", { app: shop, token: 1 }), SHOP);
                return refusedForNoStanding(await charge("after revocation"));
            });

            await step("STANDING: nothing a page of the ASKING app does gives a permission: the shop asks for one from its own page, is answered at once that the user has to decide in the wallet (needs-user with the request's id: nothing is held, though the wallet's page is open), and its payment is still refused", async () => {
                // The shop's plugin asks the wallet's for a permission. In a browser a request made for another app's
                // page is never held for a view: the wallet's plugin records it and the shop's page has the refusal
                // with the id at once (src/host/host.ts, `present`).
                const { result: asked, took } = await answered(shopTab, "shop_ask", { token: 1, each: "1.0000", total: "4.0000", days: 1 });
                expect(!asked.ok && idOf(asked) !== undefined, `shop_ask ${asked.ok ? `answered ${JSON.stringify(asked.value)}` : `failed with: ${said(asked)}`}`);
                expect(took < AT_ONCE_MS, `shop_ask was answered after ${took} ms`);
                const refusal = refusedForNoStanding(await charge("asked for, not given"));
                return `shop_ask answered in ${took} ms: ${said(asked)}; the payment: ${refusal}`;
            });

            // WHICH TOKEN THE HOST PRESENTS FOR THE THIRD APP'S FILE IS A RACE, AND BOTH ENDS OF IT ARE RIGHT. The host
            // has ONE token for all its user's apps (the one a frame stated), and by the time the third app's page
            // opens the node has retired it for certain: the wallet was logged out and entered again above, the
            // shop is in this step.
            //   - TOLD AT A JOIN (since c3332f5004 of 11 December 2026, "token check after a switch"; src/host/
            //     remote.ts, `stillTaken`): a frame that joins a host which holds a token, and a page attached to
            //     one, has that token checked with the node. The node says it is nobody's, the frames state the
            //     new one, and the third app's file is asked for with a living token: served at once.
            //   - REFUSED ONCE: that check is made AT MOST ONCE IN 5 SECONDS (`CHECK_AGAIN_MS`), and a page is
            //     attached without waiting for it. Where the shop's new sign-in comes within 5 s of the check
            //     before it, nobody has told the host: the file is asked for with the retired token, the node
            //     refuses it, the frames are asked for the token again, and the second request is served.
            // So this step holds NEITHER ORDER. It holds what is true in both: every answer of the node to the
            // host's request for the file is 200 or 401, and THE LAST IS 200; no page is told a loss; all three
            // are live. And it SAYS WHICH of the two this run saw. A first answer of 200 says "the host did not
            // present the retired token" ONLY BECAUSE THE PROBE HELD (that token, at a door of the same kind:
            // 401). Where the probe did not hold, what the host met is NOT JUDGED and the step is red: it never
            // passes on the host's answers alone.
            // PLANT (a take of its own): the host does not ask the frames again after a refusal (src/host/deps.ts
            // `notGiven` without `env.refused`): where the file was refused once it then ENDS refused, and "the
            // last is 200" is red. In a run that was told at a join there is no refusal for that plant to act on.
            await step(`A SIGN-IN RENEWED IS NOT A LOSS: the wallet and the shop have each been logged out and entered again, and the node retired each one's token (probed: the shop's old token opens nothing, its new one does). A page of a THIRD app (${OTHER}) then opens. Whether the host was told at a join and asks with a living token, or its file is refused once and the frames state a token the node takes: the file's last answer is 200 and the page is live; NO page is told \`stale\` or that anything was lost`, async () => {
                // THE NODE'S OWN RULE FOR A TOKEN GIVEN UP, PROBED BY THIS SCRIPT ITSELF (beside what the host meets,
                // below): the shop's sign-in token from BEFORE its log-out, presented alone at a door that needs a
                // sign-in, an app's plugin file (the shop's: the kind of door the host knocks at, and one that is
                // there before the log-out). FOUR ANSWERS: that token before the log-out, 200 (it was a living
                // one); after the log-out and the new sign-in: no token, 401 (the door does need a sign-in); THAT
                // SAME TOKEN, 401 in the node's words; the new sign-in's token, 200.
                // AND ONE MORE, at the door the host's own check knocks at (the supervisor's host, `/common/whoami`,
                // which answers anybody): BEFORE the log-out the node says that token is the account's; after it
                // the node says THAT SAME TOKEN is NOBODY'S; beside it, so that "nobody" is not what every token
                // is told there, the new sign-in's token is the account's.
                // AND A THIRD DOOR, OF ANOTHER KIND: a query route, the wallet's schema (`tokens`, `/pql-schema`),
                // which the node gives an account and refuses whoever is not signed in (a schema is the same for
                // everyone, and asking for it changes nothing). After the log-out it is asked with no token, with
                // that same token, and with the new one.
                // WHAT IS HELD OF THE THREE TOGETHER: AT EVERY DOOR THE TOKEN GIVEN UP GETS EXACTLY WHAT NO TOKEN
                // GETS (the status and the node's words; at whoami, whose it is). And the third door is one that a
                // living token opens otherwise than no token: without that its two equal answers would say nothing.
                // WHERE THE TOKEN IS TAKEN: the legacy key store puts the SAME string into its own record, which
                // a frame states to the host, and into the session cookie of the app's host (Host plugin auth,
                // `set_active_query_token`); this script reads that cookie of this browser.
                // THE TOKEN'S VALUE IS NEVER SAID: it stays in two constants of this step; a check's words carry a
                // status and, of a refusal, the node's own words, with the token taken out should it ever be in them.
                const shopFile = `https://${SHOP}.${root}/client/client-plugin.wasm`;
                const shopToken = async () => (await context.cookies(`https://${SHOP}.${root}/`)).find((c) => c.name === "__Host-SESSION")?.value || undefined;
                const whoami = `https://supervisor.${root}/common/whoami`;
                const queryDoor = `https://tokens.${root}/pql-schema`;
                /** One GET of this script's own with `token` alone: the status and the body's words, the token taken out of them. (Of a file or a schema that came, the status alone.) */
                const alone = async (url, token) => {
                    const unsaid = (text) => (token ? text.split(token).join("(the token)") : text);
                    // (A request context of its own: no cookie of this browser goes with it, as none goes with the host's.)
                    const own = await apiRequest.newContext();
                    try {
                        const reply = await own.get(url, { headers: token ? { Authorization: `Bearer ${token}` } : {}, maxRedirects: 0 });
                        return { status: reply.status(), body: url !== whoami && reply.status() === 200 ? "" : unsaid(await reply.text()) };
                    } catch (e) {
                        // (The first line alone: what follows it in a failure of this kind lists the request.)
                        return { status: "not reached", body: unsaid(String(e?.message ?? e).split("\n")[0]).slice(0, 120) };
                    } finally {
                        await own.dispose();
                    }
                };
                /** A member of a JSON body; undefined where the body is not JSON or has none. */
                const member = (body, name) => {
                    try {
                        return JSON.parse(body)?.[name];
                    } catch {
                        return undefined;
                    }
                };
                /** A door (the shop's plugin file, or the wallet's query schema), asked with `token` alone: "200", or the status and the node's own words (its refusal is `{"error": <words>}`). */
                const knock = async (token, door = shopFile) => {
                    const { status, body } = await alone(door, token);
                    const words = member(body, "error");
                    return status === 200 ? "200" : `${status} "${(typeof words === "string" ? words : body).slice(0, 80)}"`;
                };
                /** WHOSE THE NODE SAYS `token` IS, the question the host itself asks of the supervisor's host: an account's name, "nobody", or the answer as it came. */
                const whose = async (token) => {
                    const { status, body } = await alone(whoami, token);
                    const account = member(body, "account");
                    return status === 200 && account === null ? "nobody" : status === 200 && typeof account === "string" ? account : `${status} "${body.slice(0, 80)}"`;
                };
                const old = await shopToken();
                const probe = { before: old ? await knock(old) : "not asked", whoseBefore: old ? await whose(old) : "not asked" };
                // The wallet was logged out and entered again above. Now the shop: so the token the host
                // holds (the one a frame stated; it has one for all its user's apps) is retired for certain.
                await page.bringToFront();
                await page.goto(`${SIGN_IN_PAGE}?step=account&intent=guest&app=${SHOP}&path=${encodeURIComponent("/")}`);
                // (The address only asks: the press logs out. sign-in/main.ts `intent=guest`.)
                await page.click("#leave-go", { timeout: 30000 });
                await loggedOutSettled();
                await shopTab.waitForFunction(() => window.plugin.state().user === "" && window.plugin.state().session !== 0, null, { timeout: 30000 });
                await enter(SHOP, HARNESS_PATH);
                for (const tab of [walletTab, shopTab])
                    await tab.waitForFunction((u) => window.plugin.state().user === u && window.plugin.state().status === "live", A, { timeout: 30000 });
                const fresh = await shopToken();
                const taken = !!old && !!fresh && old !== fresh;
                if (taken)
                    Object.assign(probe, {
                        none: await knock(),
                        old: await knock(old),
                        fresh: await knock(fresh),
                        whoseNone: await whose(),
                        whoseOld: await whose(old),
                        whoseFresh: await whose(fresh),
                        queryNone: await knock(undefined, queryDoor),
                        queryOld: await knock(old, queryDoor),
                        queryFresh: await knock(fresh, queryDoor),
                    });
                // (Each door: the shop's token before its log-out; then, after it and the new sign-in: no token, THAT SAME TOKEN, the new one.)
                const probed = taken
                    ? `to this script, a token alone, as [before the log-out | then: no token | THAT SAME TOKEN | the new one]: ${SHOP}'s plugin file [${probe.before} | ${probe.none} | ${probe.old} | ${probe.fresh}]; whose the node says it is [${probe.whoseBefore} | ${probe.whoseNone} | ${probe.whoseOld} | ${probe.whoseFresh}]; the wallet's query schema [not asked | ${probe.queryNone} | ${probe.queryOld} | ${probe.queryFresh}]`
                    : `THE WALK COULD NOT TAKE the shop's sign-in token from its host's session cookie (before the log-out: ${old ? "taken" : "none there"}; after the new sign-in: ${!fresh ? "none there" : fresh === old ? "the same one as before" : "taken"})`;
                const refusedInWords = (answer) => /^401 /.test(answer ?? "") && /sign-in required/.test(answer);
                // AT EVERY DOOR THE TOKEN GIVEN UP GETS EXACTLY WHAT NO TOKEN GETS.
                const asNoToken = probe.old === probe.none && probe.whoseOld === probe.whoseNone && probe.queryOld === probe.queryNone;
                const probeHeld =
                    taken && probe.before === "200" && probe.whoseBefore === A && refusedInWords(probe.none) && refusedInWords(probe.old) && probe.fresh === "200" && probe.whoseOld === "nobody" && probe.whoseFresh === A && asNoToken && probe.queryFresh !== probe.queryNone;
                await putOnChain(OTHER);
                await enter(OTHER, HARNESS_PATH);
                // What the node answers from here on (its own log, where this script is told the chain's directory).
                const nodeLog = process.env.CHAIN_DIR ? path.join(process.env.CHAIN_DIR, "node.log") : undefined;
                const logged = nodeLog ? fs.readFileSync(nodeLog, "utf8").length : 0;
                // (Every state a page is told is kept by the harness, in order: `window.states`.)
                const told = await Promise.all([walletTab, shopTab].map((tab) => tab.evaluate(() => window.states.length)));
                const inWords = () => window.states.map((s) => `${s.status}${s.reason ? ": " + s.reason : ""}`);
                otherTab = await context.newPage();
                watch(otherTab);
                await harness(OTHER, otherTab);
                await otherTab.waitForFunction((u) => window.plugin.state().user === u && window.plugin.state().status === "live", A, { timeout: 30000 });
                // (Time for anything that would still be said: the socket's pause after a failure is a second.)
                await otherTab.waitForTimeout(2500);
                const states = {
                    wallet: (await walletTab.evaluate(inWords)).slice(told[0]),
                    shop: (await shopTab.evaluate(inWords)).slice(told[1]),
                    [OTHER]: await otherTab.evaluate(inWords),
                };
                const answers = nodeLog
                    ? [...fs.readFileSync(nodeLog, "utf8").slice(logged).matchAll(new RegExp(`GET ${OTHER}\\.[^ ]*/client-plugin\\.wasm (\\d+) `, "g"))].map((m) => m[1])
                    : undefined;
                // (The probe's answers first: a failed step's words are cut short.)
                const said = `the node, ${probed}; ${Object.entries(states).map(([who, list]) => `${who}: [${list.join(" | ")}]`).join("; ")}; the node answered the host's requests for ${OTHER}'s plugin: ${answers ? answers.join(", ") : "not read (no CHAIN_DIR)"}`;
                // THE PROBE HELD: a token given up opens nothing at the node, and the same door opens to a living one.
                // (Without it nothing below is judged: see the top of this step.)
                // (Short words: a failed step's are cut, and the answers must be in them.)
                // (Wanted: the file [200 | 401 | 401 | 200], whose [the account | nobody | nobody | the account], the schema [- | x | x | not x].)
                expect(probeHeld, `A TOKEN GIVEN UP, NOT JUDGED: ${taken ? "the probe did not hold" : "not probed"}. ${said}`);
                for (const [who, list] of Object.entries(states))
                    expect(!list.some((s) => /stale|lost|not live|not-signed-in|signed-out/.test(s)), `the page of ${who} was told a loss. ${said}`);
                for (const tab of [walletTab, shopTab, otherTab]) expect((await tab.evaluate(() => window.plugin.state().status)) === "live", `a page is not live at the end. ${said}`);
                if (!answers) return `WHAT THE HOST MET: not read (no CHAIN_DIR: the node's log is not at hand). ${said}`;
                // WHAT THE HOST MET, in either order: 200 or 401 each time, and the last is 200.
                expect(answers.length > 0 && answers.every((status) => status === "200" || status === "401") && answers.at(-1) === "200", `the node's answers to the host's requests for ${OTHER}'s plugin are not each 200 or 401 with the last 200. ${said}`);
                // WHICH OF THE TWO THIS RUN SAW (the probe held: a retired token at such a door is 401).
                const met = answers.includes("401")
                    ? "THE HOST'S TOKEN WAS REFUSED AND RENEWED: it presented the retired token, the node refused it, and the file was served to the token the frames then stated"
                    : "THE HOST DID NOT PRESENT THE RETIRED TOKEN: it was told at a join, and the file was served at once";
                return `${met}. ${said}`;
            });

            // A HOST OUTSIDE THE NETWORK (gofractally/psibase#2456; ../../OUTSIDE-HOSTS.md): the test plugin's
            // `outside(host, method, path, content_type, body)` asks the host for one request; `outside_through(to,
            // host, path)` has the plugin of `to` ask. The outside host is a server this script starts: another
            // SITE than the network's (`outside.localhost`; run this against a network under another domain, such
            // as <name>.lvh.me), https with a certificate of the developer CA that signs names under .localhost
            // (OUTSIDE_CA, default ~/.psibase-dev-ca: each developer CA is constrained to its own domain). Without
            // that CA's key: one SKIP line.
            const ca = process.env.OUTSIDE_CA ?? path.join(os.homedir(), ".psibase-dev-ca");
            if (!fs.existsSync(path.join(ca, "ca.key"))) {
                console.log(`SKIP OUTSIDE: the steps of a request to a host outside the network were not run: no developer CA for .localhost in ${ca} (OUTSIDE_CA)`);
            } else {
                const https = await import("node:https");
                const dir = fs.mkdtempSync(path.join(os.tmpdir(), "client-host-outside-"));
                const cnf = path.join(dir, "leaf.cnf");
                fs.writeFileSync(cnf, "[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = outside.localhost\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:outside.localhost\n");
                execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", path.join(dir, "key.pem")]);
                const csr = execFileSync("openssl", ["req", "-new", "-key", path.join(dir, "key.pem"), "-config", cnf]);
                execFileSync("openssl", ["x509", "-req", "-CA", path.join(ca, "ca.pem"), "-CAkey", path.join(ca, "ca.key"), "-CAserial", path.join(dir, "ca.srl"), "-CAcreateserial", "-days", "2", "-extfile", cnf, "-extensions", "v3_leaf", "-out", path.join(dir, "cert.pem")], { input: csr, stdio: ["pipe", "pipe", "pipe"] });
                /** Every request the outside host got: its method, path, headers and body. */
                const got = [];
                const server = https.createServer({ key: fs.readFileSync(path.join(dir, "key.pem")), cert: fs.readFileSync(path.join(dir, "cert.pem")) }, (req, res) => {
                    const parts = [];
                    req.on("data", (d) => parts.push(d));
                    req.on("end", () => {
                        const body = Buffer.concat(parts);
                        got.push({ method: req.method, path: req.url, headers: req.headers, body: body.toString() });
                        const cors = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*", "Access-Control-Allow-Methods": "GET, POST" };
                        if (req.method === "OPTIONS") return void res.writeHead(204, cors).end();
                        if (req.url === "/redirect") return void res.writeHead(302, { ...cors, Location: "/proof" }).end();
                        if (req.url === "/big") return void res.writeHead(200, { ...cors, "Content-Type": "application/octet-stream" }).end(Buffer.alloc((1 << 20) + 1, 0x78));
                        if (req.url === "/closed") return void res.writeHead(200, { "Content-Type": "text/plain" }).end("not for other origins");
                        if (req.url === "/echo") return void res.writeHead(200, { ...cors, "Content-Type": req.headers["content-type"] ?? "", "Set-Cookie": "outside=1; Secure; SameSite=None" }).end(body);
                        res.writeHead(200, { ...cors, "Content-Type": "application/json" }).end(JSON.stringify({ proof: "of block 7" }));
                    });
                });
                await new Promise((listening) => server.listen(0, "127.0.0.1", listening));
                const OUT = `outside.localhost:${server.address().port}`;
                /** The `/host.html` frame of a tab: the context a developer's console and this test fill the list from. */
                const hostFrame = (tab) => tab.frames().find((f) => f.url().startsWith(`https://supervisor.${root}/host.html`));
                const allow = (tab, app, via, host, allowed = true) => hostFrame(tab).evaluate(([user, app, via, host, allowed]) => globalThis.outsideHosts.set(user, app, via, host, allowed), [A, app, via, host, allowed]);
                const listed = (tab) => hostFrame(tab).evaluate((user) => globalThis.outsideHosts.list(user), A).then((rows) => rows.map((r) => `${r.app} ${r.via} ${r.host}`));
                const outside = (tab, pathOf, method = "GET", contentType = "", body = "", host = OUT) =>
                    tab.evaluate(([host, method, path, content_type, body]) => window.plugin.call("outside", { host, method, path, content_type, body }), [host, method, pathOf, contentType, body]).then((value) => pair(value, "outside"));
                try {
                    await step(`OUTSIDE: a host that is not on the user's list is refused with a kind of its own that names the app and the host, and nothing reaches it`, async () => {
                        expect((await listed(shopTab)).length === 0, `the list is not empty: ${JSON.stringify(await listed(shopTab))}`);
                        const [made, why] = await outside(shopTab, "/proof");
                        expect(!made && why.startsWith(`not-allowed: ${SHOP} may not contact ${OUT}: it is not on your list of outside hosts.`), `the call ${made ? "was made" : "failed with"}: ${why}`);
                        expect(why.includes("It can send that host anything it knows about you here.") && why.includes("the Origin header"), `the refusal does not say what allowing means: ${why}`);
                        expect(got.length === 0, `the outside host was reached: ${JSON.stringify(got)}`);
                        return why;
                    });
                    await step("OUTSIDE: the list is not an app's to fill: its page cannot reach it, and the plugin has no call for it", async () => {
                        expect((await shopTab.evaluate(() => typeof globalThis.outsideHosts)) === "undefined", "the app's page has an object named outsideHosts");
                        // (The frame is of another origin: the page cannot read into it.)
                        const reached = await shopTab.evaluate(() => {
                            try {
                                return [...document.querySelectorAll("iframe")].some((f) => !!f.contentWindow?.outsideHosts);
                            } catch (e) {
                                return `refused: ${e.name}`;
                            }
                        });
                        expect(reached === "refused: SecurityError" || reached === false, `the page reached into the supervisor's frame: ${reached}`);
                        return `from the app's page: ${reached}`;
                    });
                    await step(`OUTSIDE: once the user's list has it (filled from the supervisor's own frame), the request is made: status, content type and bytes come back, and what the outside host got carries no cookie, no Authorization, no header of this network and no referrer`, async () => {
                        await allow(shopTab, SHOP, SHOP, OUT);
                        expect(JSON.stringify(await listed(shopTab)) === JSON.stringify([`${SHOP} ${SHOP} ${OUT}`]), `the list is ${JSON.stringify(await listed(shopTab))}`);
                        const [made, answer] = await outside(shopTab, "/proof?block=7");
                        expect(made && answer === `200 application/json {"proof":"of block 7"}`, `the call ${made ? "answered" : "failed with"}: ${answer}`);
                        const seen = got.filter((g) => g.method === "GET");
                        expect(seen.length === 1 && seen[0].path === "/proof?block=7", `the outside host got ${JSON.stringify(got.map((g) => `${g.method} ${g.path}`))}`);
                        const h = seen[0].headers;
                        for (const name of ["cookie", "authorization", "referer", "psibase-at-least-block", "x-psibase-local"]) expect(h[name] === undefined, `the request carried ${name}: ${h[name]}`);
                        expect(Object.keys(h).every((name) => !name.startsWith("psibase") && !name.startsWith("x-psibase")), `the request's headers: ${Object.keys(h).join(", ")}`);
                        expect(h.origin === `https://supervisor.${root}`, `the Origin was ${h.origin}`);
                        // A POST: its body and content type arrive; a cookie the outside host sets is not sent back.
                        const [posted, echoed] = await outside(shopTab, "/echo", "POST", "text/plain", "a proof to carry");
                        expect(posted && echoed === "200 text/plain a proof to carry", `the POST ${posted ? "answered" : "failed with"}: ${echoed}`);
                        await outside(shopTab, "/proof");
                        const last = got[got.length - 1];
                        expect(last.headers.cookie === undefined, `the cookie the outside host set came back: ${last.headers.cookie}`);
                        return `${answer}; Origin ${h.origin}; headers ${Object.keys(h).sort().join(", ")}`;
                    });
                    await step("OUTSIDE: a redirect is not followed, an answer over 1 MiB is refused, and a host that does not let this network read its answer is said as unreachable", async () => {
                        const before = got.length;
                        const [followed, redirect] = await outside(shopTab, "/redirect");
                        expect(!followed && redirect === `host: ${OUT} redirected: a redirect is not followed`, `the redirect: ${followed} ${redirect}`);
                        expect(got.slice(before).every((g) => g.path !== "/proof"), "the redirect was followed");
                        const [took, big] = await outside(shopTab, "/big");
                        expect(!took && big === `host: ${OUT} answered more than 1048576 bytes`, `the long answer: ${took} ${big.slice(0, 200)}`);
                        const [read, closed] = await outside(shopTab, "/closed");
                        expect(!read && closed === `host: ${OUT} could not be reached, or does not let this network read its answer`, `the answer with no allowance for this origin: ${read} ${closed}`);
                        return `${redirect} | ${big} | ${closed}`;
                    });
                    await step(`OUTSIDE: another app's list does not apply. ${OTHER}'s page, with the same plugin, is refused; ${OTHER}'s page through ${SHOP}'s plugin is refused in words that name both, until the user allows that pairing`, async () => {
                        expect(!!otherTab, `the page of ${OTHER} was not opened`);
                        const before = got.length;
                        const [own, whyOwn] = await outside(otherTab, "/proof");
                        expect(!own && whyOwn.startsWith(`not-allowed: ${OTHER} may not contact ${OUT}`), `${OTHER}'s own plugin: ${own} ${whyOwn}`);
                        const through = () => otherTab.evaluate(([to, host]) => window.plugin.call("outside_through", { to, host, path: "/proof?through" }), [SHOP, OUT]).then((value) => pair(value, "outside_through"));
                        const [passed, why] = await through();
                        expect(!passed && why.startsWith(`not-allowed: ${OTHER}, through ${SHOP}, may not contact ${OUT}`), `through the shop's plugin: ${passed} ${why}`);
                        expect(got.length === before, "the outside host was reached");
                        // Another port of the same host is another host.
                        const [port, whyPort] = await outside(shopTab, "/proof", "GET", "", "", "outside.localhost:1");
                        expect(!port && whyPort.startsWith(`not-allowed: ${SHOP} may not contact outside.localhost:1`), `another port: ${port} ${whyPort}`);
                        await allow(otherTab, OTHER, SHOP, OUT);
                        const [now, answer] = await through();
                        expect(now && answer.startsWith("200 application/json"), `the pairing, allowed: ${now} ${answer}`);
                        // ...and that allowed nothing for the other app's own plugin: it is refused as it was before, in the
                        // host's own words for a host that is not on the list (src/host/host.ts, `not-allowed`).
                        const [still, whyStill] = await outside(otherTab, "/proof");
                        expect(!still && whyStill.startsWith(`not-allowed: ${OTHER} may not contact ${OUT}: it is not on your list of outside hosts`),`${OTHER}'s own plugin, after the pairing was allowed, ${still ? "was served on the pairing's allowance" : `was refused, but with: ${whyStill}`}`);
                        return `${whyOwn.split(":").slice(0, 2).join(":")} | ${why.split(":").slice(0, 2).join(":")} | allowed: ${answer}`;
                    });
                    await step("OUTSIDE: the host's own page stays closed. A script in /host.html cannot connect to the outside host (its policy has no https:), and /outside.html reads the list itself: handed a host that is not on it, it sends nothing", async () => {
                        const before = got.length;
                        const direct = await hostFrame(shopTab).evaluate((url) => fetch(url).then(() => "reached", (e) => `refused: ${e.name}`), `https://${OUT}/proof?direct`);
                        expect(direct === "refused: TypeError", `a fetch from /host.html: ${direct}`);
                        const child = shopTab.frames().find((f) => f.url() === `https://supervisor.${root}/outside.html`);
                        expect(!!child, `no /outside.html frame under the shop's page: ${shopTab.frames().map((f) => f.url()).join(", ")}`);
                        // Asked as its parent asks it, for a pairing the user never allowed.
                        const said = await hostFrame(shopTab).evaluate(
                            ([user, chain, host]) =>
                                new Promise((resolve) => {
                                    const frame = [...document.querySelectorAll("iframe")].find((f) => f.src.endsWith("/outside.html"));
                                    const heard = (e) => {
                                        if (e.source !== frame.contentWindow || e.data?.n !== 987654) return;
                                        removeEventListener("message", heard);
                                        resolve(e.data.ok ? "made" : e.data.error);
                                    };
                                    addEventListener("message", heard);
                                    frame.contentWindow.postMessage({ psibaseOutside: 1, n: 987654, chain, user, app: "tokens", via: "tokens", request: { host, method: "GET", path: "/proof?unlisted", contentType: "", body: new Uint8Array() } }, location.origin);
                                }),
                            [A, chain, OUT],
                        );
                        expect(String(said).startsWith(`not-allowed: tokens may not contact ${OUT}`), `/outside.html, asked for a host that is not on the list: ${said}`);
                        expect(got.length === before, `the outside host was reached: ${JSON.stringify(got.slice(before).map((g) => g.path))}`);
                        return `from /host.html: ${direct}; /outside.html: ${String(said).split(":").slice(0, 2).join(":")}`;
                    });
                    await step("OUTSIDE: taken off the list, the host is refused again", async () => {
                        await allow(shopTab, SHOP, SHOP, OUT, false);
                        const [made, why] = await outside(shopTab, "/proof");
                        expect(!made && why.startsWith(`not-allowed: ${SHOP} may not contact ${OUT}`), `after its removal: ${made} ${why}`);
                        return JSON.stringify(await listed(shopTab));
                    });
                } finally {
                    server.closeAllConnections?.();
                    await new Promise((closed) => server.close(closed));
                    fs.rmSync(dir, { recursive: true, force: true });
                }
            }

            await step("STANDING: eraseHostKept() removes the wallet's row of a permission the user really gave (the plugins' tables go), and the payment is refused afterwards", async () => {
                await grant();
                const paid = await charge("before eraseHostKept");
                expect(paid.result.ok && paid.sent.length === 1, `with the permission given the payment ${paid.result.ok ? "pushed " + words(paid.sent) : "failed: " + said(paid.result)}`);
                await sup.evaluate(() => window.eraseHostKept());
                return refusedForNoStanding(await charge("after eraseHostKept"));
            });

            // A REQUEST ANOTHER APP'S PAGE MAKES OF THE WALLET: ONE FLOW, whether or not a page of the wallet is
            // open. The shop's page asks its plugin to buy (the test plugin's `shop_buy`: it opens a transaction and
            // asks the wallet's plugin `request_payment`); the wallet's plugin has no permission on record, writes
            // the request down under an id, asks for its view (`present`) and refuses `needs-user` with the id. In a
            // browser that view is never brought to the front from another app's page and nothing waits on a tab the
            // user is not looking at: the shop's page has the refusal with the id AT ONCE and sends the user to the
            // wallet's own page (`/approve.html?request=<id>&user=<account>`), which reads the request by its id.
            // An open page of the wallet is TOLD that a request waits (a hint: an event of the host's, not `present`).
            // (Before this rule, with the wallet's plugin loaded, the call was held for the decision in BOTH cases,
            // for up to 30 minutes, with nothing shown to the user: these steps then fail saying HELD.)
            const buy = (amount, memo) => answered(shopTab, "shop_buy", { token: 1, amount, to: "prod", memo, method: "ping", data: "00", standing: false, back: "" });
            const waiting = (tab, id) =>
                tab.evaluate((id) => window.plugin.call("request", { id }).then((r) => ({ state: r.state, asker: r.asker, sender: r.sender, user: r.user, what: r.what, amount: r.amount })), id);
            let firstRequest;
            await step("REQUEST: with a page of the wallet OPEN in another tab, the shop's purchase is answered at once: needs-user with the request's id (128 bits, hex), nothing pushed; the wallet's page is told the hint (route, id, who asked as the broker stamped it) as an event and is NOT told `present`; its request(id) says pending", async () => {
                const wallet = await walletTab.evaluate(() => window.live());
                expect(wallet.status === "live" && wallet.user === A, `the wallet's page is ${JSON.stringify(wallet)}`);
                await walletTab.evaluate((name) => {
                    window.hints = [];
                    window.presented = [];
                    window.plugin.on(name, (hint) => window.hints.push(hint));
                    window.plugin.onPresent((asked) => window.presented.push(asked));
                }, REQUEST_WAITING);
                const { result, sent, took } = await buy("0.2500", "with the wallet's page open");
                const id = idOf(result);
                expect(!result.ok && id !== undefined, `shop_buy ${result.ok ? `answered ${JSON.stringify(result.value)}` : `failed with: ${said(result)}`}`);
                expect(took < AT_ONCE_MS, `the refusal came after ${took} ms`);
                expect(sent.length === 0, `a transaction was pushed: ${words(sent)}`);
                firstRequest = id;
                // The hint has reached the wallet's page by the time its own next call is answered (one host, in order).
                const record = await waiting(walletTab, id);
                const [hints, presented] = await walletTab.evaluate(() => [window.hints, window.presented]);
                expect(JSON.stringify(hints) === JSON.stringify([{ route: "request", request: id, asker: SHOP, origin: SHOP }]), `the wallet's page was told ${JSON.stringify(hints)}`);
                expect(presented.length === 0, `the wallet's page was told to present: ${JSON.stringify(presented)}`);
                expect(record.state === "pending" && record.asker === SHOP && record.sender === SHOP && record.user === A && record.what === "payment" && record.amount === "0.2500", `request(id) says ${JSON.stringify(record)}`);
                return `answered in ${took} ms: ${said(result)}; the hint: ${JSON.stringify(hints[0])}`;
            });

            await step("REQUEST: with NO page of the wallet open (its plugin still runs in the host) the same: needs-user with another request's id at once, nothing pushed; a page of the wallet opened afterwards reads it by its id as pending, and was told nothing", async () => {
                // Every tab on a page of the wallet leaves it (this step's own tab is opened again below).
                const left = [];
                for (const tab of context.pages()) {
                    if (new URL(tab.url()).host !== `tokens.${root}`) continue;
                    left.push([tab, tab.url()]);
                    await tab.goto("about:blank");
                }
                expect(left.length >= 1 && !context.pages().some((tab) => tab.url().startsWith(`https://tokens.${root}`)), `the pages of the wallet that were open: ${JSON.stringify(left.map(([, url]) => url))}`);
                const { result, sent, took } = await buy("0.3500", "with no page of the wallet open").finally(async () => {
                    // (Each tab goes back to where it was, whatever came of the call: the steps after this one find them there.)
                    for (const [tab, url] of left) if (tab !== walletTab) await go(tab, url).catch(() => undefined);
                });
                const id = idOf(result);
                expect(!result.ok && id !== undefined, `shop_buy ${result.ok ? `answered ${JSON.stringify(result.value)}` : `failed with: ${said(result)}`}`);
                expect(took < AT_ONCE_MS, `the refusal came after ${took} ms`);
                expect(sent.length === 0, `a transaction was pushed: ${words(sent)}`);
                expect(id !== firstRequest, "another purchase was given the first one's id");
                await harness("tokens", walletTab);
                const wallet = await walletTab.evaluate(() => window.live());
                expect(wallet.status === "live" && wallet.user === A, `the wallet's page is ${JSON.stringify(wallet)}`);
                const record = await waiting(walletTab, id);
                expect(record.state === "pending" && record.asker === SHOP && record.user === A && record.amount === "0.3500", `request(id) says ${JSON.stringify(record)}`);
                // The first one waits as it did: nothing was decided, and nothing was delivered a second time.
                if (firstRequest) expect((await waiting(walletTab, firstRequest)).state === "pending", "the first request is no longer pending");
                return `${left.length} page(s) of the wallet left it; answered in ${took} ms: ${said(result)}`;
            });

            // EVIDENCE: a claim a verify service of the chain checks against a proof before any action runs,
            // carried by the app's OWN transaction (the test plugin's `prove(method, arguments, verify, claim,
            // proof)`: one action of its own service, and one piece of evidence unless `verify` is empty).
            // WHICH verify service the shop's plugin may name is the HOST's word, read from the chain
            // (src/host/verifiers.ts): its own account, here, since it has no package. What is held to is the
            // transaction that is PUSHED: the claims and the proofs, read from the bytes by this script.
            // THE CHAIN'S OWN ANSWER depends on what the shop's account runs. With VERIFY_WASM and VERIFY_SCHEMA
            // naming the test packages' verify service `VerifyMirror` (packages/psibase_tests: it accepts a proof
            // that is the claim's bytes in REVERSE order and aborts otherwise; any other action it takes and
            // does nothing), it is deployed here on the shop's account, WITH NO FLAG (the node reads none for a
            // transaction's claim and the host asks none for evidence: an app's own checker is code its account
            // holds), and then a transaction with a wrong proof is signed and sent by the host (the bytes are the
            // plugin's: no host reads them) and REFUSED BY THE CHAIN in the mirror's own words, FIRST: that
            // refusal is what says which code a claim's hash names (`ranTheMirror`); and one with evidence is
            // APPLIED through the browser host. WITHOUT THEM THE SHOP'S ACCOUNT HOLDS NO CODE, and then it is THE HOST that refuses, before
            // anything is signed: the plugin names the verify service by its account, and the host writes the
            // claim's verifier, the hash of the code that account holds NOW (gofractally/psibase#3275;
            // src/host/key-ids.ts `readCodeHash`). There is none to write: "evidence: <shop> holds no code", and NOTHING is pushed.
            // That mode shows that rule, whatever the proof is.
            const prove = (verify, claim, proof, method = "anything") =>
                pushedBy(() => shopTab.evaluate((args) => window.plugin.call("prove", args), { method, arguments: [], verify, claim, proof }));
            const verifyWasm = process.env.VERIFY_WASM;
            const accepting = !!verifyWasm && fs.existsSync(verifyWasm) && !!process.env.VERIFY_SCHEMA && fs.existsSync(process.env.VERIFY_SCHEMA);
            // What these steps do NOT hold without the verify service, said where it is read: the count of steps is the same either way.
            if (!accepting)
                console.log(
                    `     NOTE EVIDENCE: ${verifyWasm || process.env.VERIFY_SCHEMA ? "VERIFY_WASM or VERIFY_SCHEMA names no file" : "VERIFY_WASM and VERIFY_SCHEMA are not set"}: no verify service is deployed on ${SHOP}, so its account holds NO CODE. In this mode the EVIDENCE and ATTACHED steps show THE HOST REFUSING EVIDENCE FOR AN ACCOUNT WITHOUT CODE ("evidence: ${SHOP} holds no code"), with nothing pushed. NOT held in it: what a pushed transaction with evidence carries, that the chain applies a right proof, and that its verify service refuses a wrong one.`,
                );
            // Every evidence step needs the broker THIS tree builds: one from before evidence was wired has no
            // `host_lists_verifiers`, the host is never asked for an app's verify services, and every evidence is
            // refused before anything is pushed ("no verify service is known to be <app>'s"). That is the chain's
            // Supervisor package being older than the tree, not a refusal to hold a step to: it is said here.
            const brokerExports = await context.request
                .get(`https://supervisor.${root}/supervisor.wasm`)
                .then(async (r) => WebAssembly.Module.exports(await WebAssembly.compile(await r.body())).map((e) => e.name))
                .catch(() => undefined);
            if (brokerExports && !["host_lists_verifiers", "set_verifiers"].every((name) => brokerExports.includes(name)))
                console.log(
                    `     NOTE EVIDENCE: the supervisor.wasm this chain serves is OLDER than this tree's broker (rust/psibase_broker: it exports no host_lists_verifiers/set_verifiers), so it refuses every evidence: the EVIDENCE steps below will FAIL with "no verify service is known to be ${SHOP}'s" until the chain's Supervisor package carries the tree's supervisor.wasm.`,
                );
            const hexOf = (bytes) => Buffer.from(bytes).toString("hex");
            // WHAT A PUSHED CLAIM'S VERIFIER IS HELD TO (gofractally/psibase#3275). A claim names what checks it BY
            // THE HASH OF ITS CODE, all 32 bytes, never by an account.
            //   - THE SIGNER'S claim: a hash the node's list of key checkers answers NOW for one of the table's
            //     checker accounts (`keyCheckerOf`). THE LIST IS READ ANEW JUST BEFORE EACH COMPARISON, never once
            //     for the walk (the code an account holds can be replaced at any block), from this script's own
            //     process, as its other questions to the node are, and AS NOBODY: a request context of its own,
            //     with no cookie of this browser and no token.
            //   - an EVIDENCE claim: the hash under which THE NODE RAN THE MIRROR'S CODE in this run
            //     (`ranTheMirror`). Nobody is asked for it. The node's list is of the table's checker accounts
            //     alone, and the shop is none of them; and the hash is of the code AS IT IS STORED (the tool
            //     compresses a module when it uploads it), so the file this script deploys does not say it either.
            const asNobody = async (ask) => {
                const nobody = await apiRequest.newContext();
                try {
                    return await ask(nobody);
                } finally {
                    await nobody.dispose();
                }
            };
            /** The chain's checker accounts by their numbers, from the one table of them (verify-k1, verify-r1, verify-br1, verify-384). */
            const CHECKER_ACCOUNTS = new Map(checkerAccounts().map((name) => [accountNumber(name), name]));
            const AS_BYTES = "application/octet-stream";
            /**
             * THE SIGNER'S CLAIM (`claim.checker`, 32 bytes) against the list the node answers NOW: `GET
             * /common/checkers` of transact's host, asked for as bytes, read by common-lib's own reader of the packed
             * list (no parser of this script's). What makes an answer the list is the rule of
             * doc/src/specifications/app-architecture/client-plugins/hosts.md, "Which code checks a key": status 200
             * with the media type of bytes. Answers the NAME of the checker account of the table that holds the code
             * of that hash (a name to show: it is compared with nothing). Two hashes are the same where all 64
             * digits of both are.
             * FAILS THE STEP IN WORDS THAT SAY WHICH IT WAS: the list DID NOT COME (not reached, another status,
             * not bytes, bytes that are no packed list), or the claim carries A HASH NO CHECKER ACCOUNT HOLDS now.
             * (An account's record may hold, beside a key, the hash from before its checker account was given other
             * code. This walk makes its account and replaces no checker's code, so the list's hash it is.)
             */
            const keyCheckerOf = async (claim, which) => {
                const from = `https://transact.${root}${CHECKERS_PATH}`;
                let listed;
                try {
                    listed = await asNobody(async (nobody) => {
                        const reply = await nobody.get(from, { headers: { Accept: AS_BYTES } });
                        if (reply.status() !== 200) throw new Error(`status ${reply.status()}: ${(await reply.text()).slice(0, 200)}`);
                        const type = reply.headers()["content-type"] ?? "";
                        if (type.split(";")[0].trim().toLowerCase() !== AS_BYTES) throw new Error(`its answer is not bytes (${type.trim() ? type : "no content type"})`);
                        return readCheckers(new Uint8Array(await reply.body()));
                    });
                } catch (e) {
                    throw new Error(`${which}: THE LIST OF KEY CHECKERS DID NOT COME (GET ${from}): ${String(e?.message ?? e).slice(0, 240)}`);
                }
                const hash = hexOf(claim.checker);
                const holder = listed.find((checker) => CHECKER_ACCOUNTS.has(checker.account) && hexOf(checker.codeHash) === hash);
                const now = listed.map((checker) => `${CHECKER_ACCOUNTS.get(checker.account) ?? `account #${checker.account}`} ${hexOf(checker.codeHash)}`).join(", ") || "no entry";
                expect(holder, `${which} carries A HASH NO CHECKER ACCOUNT HOLDS now: ${hash}; the node's list: ${now}`);
                return CHECKER_ACCOUNTS.get(holder.account);
            };
            /**
             * AN EVIDENCE CLAIM'S HASH (`claim.checker`, 32 bytes), AND WHY IT IS BELIEVED: THE CHAIN'S WORD BY WHAT
             * IT DOES. The node finds the code that checks a claim BY that hash and runs it. In the step of the
             * WRONG proof (`wrongProofStep`; with code on the shop's account it runs BEFORE the steps that lean on
             * it) the node refused the push IN THE MIRROR'S OWN WORDS ("the proof is not the claim's bytes in
             * reverse order"): what it found under that push's hash and ran is the mirror's code. That step keeps
             * the hash in `mirrorRanAs`, and ONLY WHERE IT PASSED. A later push's evidence claim is held to the
             * SAME hash here, all of it; that the chain then applies it with the right proof is the step's own check.
             * FAILS THE STEP IN WORDS THAT SAY WHICH IT WAS: NOT JUDGED (the step of the wrong proof did not pass in
             * this run, so nothing says which code any hash names); 32 ZERO BYTES (they name no code); or OTHER
             * BYTES than the ones the mirror's code ran under. (No part of a hash is read as a number: an account's
             * number in its place is other bytes, and is refused as that.)
             * PLANTS, each red at its own words: `mirrorRanAs` never kept; `/[^0]/` held the other way round;
             * `mirrorRanAs` kept from the SIGNER's claim of that push.
             */
            let mirrorRanAs;
            const ranTheMirror = (claim, which) => {
                const hash = hexOf(claim.checker);
                expect(mirrorRanAs !== undefined, `${which}: NOT JUDGED: the step "${wrongProofStep.slice(0, 60)}…" did not pass in this run, so nothing says which code the hash ${hash} names`);
                expect(/[^0]/.test(hash), `${which} carries 32 ZERO BYTES: they name no code`);
                expect(hash === mirrorRanAs, `${which} carries ${hash}; the node ran the mirror's code under ${mirrorRanAs}`);
                return hash;
            };
            /** The host's own refusal of evidence whose verify service's account holds no code (src/host/consent.ts, EVIDENCE; key-ids.ts `readCodeHash`). */
            const NO_CODE = new RegExp(`evidence: ${SHOP} holds no code`);
            // A claim the mirror service accepts with this proof: the proof is the claim's bytes in reverse.
            const CLAIM_TEXT = "a deposit of 7";
            const CLAIM = hexOf(Buffer.from(CLAIM_TEXT));
            const PROOF = [...CLAIM_TEXT].reverse().join("");
            /** WITHOUT CODE on the shop's account: the shop's own call failed with the host's refusal, and nothing was pushed. */
            const refusedForNoCode = (result, sent) => {
                expect(!result.ok && sent.length === 0, `evidence for an account without code: the call ${result.ok ? "passed" : "failed"}, pushed ${sent.length} transaction(s)`);
                expect(NO_CODE.test(result.error), `refused, but not in the host's words for an account without code: ${said(result)}`);
                return `the host: ${said(result).slice(0, 120)}; nothing pushed`;
            };
            const rightProofStep = accepting
                ? "EVIDENCE (NOT RUN as a hold): the shop's own transaction carries a claim for its own account to check, with its proof: what is pushed has the signer's claim and signature FIRST, then exactly the plugin's claim and proof; the claim's hash is the one under which the node ran the mirror's code (the step of the WRONG proof), and THE CHAIN APPLIES IT"
                : "EVIDENCE (NOT RUN as a hold): the shop's account holds NO CODE, and the host writes an evidence claim's hash from the code its account holds: the shop's own transaction with a claim for its own account is REFUSED BY THE HOST in its own words, and NOTHING is pushed";
            const wrongProofStep = accepting
                ? "EVIDENCE: a WRONG proof is the plugin's bytes all the same: the host signs and sends it, and THE CHAIN's verify service refuses it in the mirror's own words: nothing is applied"
                : "EVIDENCE: with a WRONG proof it is the same refusal: the host reads no proof, and refuses evidence for an account without code before anything is signed; NOTHING is pushed";
            const rightProof = () => step(rightProofStep, async () => {
                const { result, sent } = await prove(SHOP, CLAIM, PROOF);
                if (!accepting) return refusedForNoCode(result, sent);
                expect(sent.length === 1, `pushed ${sent.length} transaction(s); the call ${result.ok ? "passed" : `failed: ${said(result)}`}`);
                const [p] = sent;
                expect(p.claims && p.proofs, "the pushed transaction's claims could not be read");
                expect(p.actions.length >= 1 && p.actions.at(-1).service === SHOP_N && p.actions.at(-1).sender === ME, `the pushed actions are ${words(sent)}`);
                expect(p.claims.length === 2 && p.proofs.length === 2, `pushed ${p.claims.length} claim(s) and ${p.proofs.length} proof(s)`);
                const checkedBy = await keyCheckerOf(p.claims[0], "the first claim (the signer's key)");
                const hash = ranTheMirror(p.claims[1], "the second claim (the evidence)");
                expect(hexOf(p.claims[1].data) === CLAIM, `the second claim's bytes are ${hexOf(p.claims[1].data)}`);
                expect(p.proofs[1].toString("utf8") === PROOF, `the second proof is ${hexOf(p.proofs[1]).slice(0, 80)}`);
                expect(result.ok && applied(p), `the chain refused it: ${result.ok ? JSON.stringify(p.error) : said(result)}`);
                return `claims: [the signer's key (${p.claims[0].data.length} bytes, checked by the code ${checkedBy} holds), ${SHOP} "${CLAIM_TEXT}" (checked by the code of the hash ${hash}: the mirror's, by its refusal of the wrong proof)]; proofs: [a signature of ${p.proofs[0].length} bytes, the plugin's "${PROOF}"]; APPLIED (the node answered ${p.status})`;
            });
            const wrongProof = () => step(wrongProofStep, async () => {
                // (The code, and nothing else: no flag is set for it. Deployed by the step that runs first where there is code to deploy.)
                if (accepting) P(["deploy", SHOP, verifyWasm, process.env.VERIFY_SCHEMA]);
                const wrong = `${PROOF.slice(0, -1)}!`;
                const { result, sent } = await prove(SHOP, CLAIM, wrong);
                if (!accepting) return refusedForNoCode(result, sent);
                expect(sent.length === 1, `pushed ${sent.length} transaction(s); the call ${result.ok ? "passed" : `failed: ${said(result)}`}`);
                const [p] = sent;
                expect(p.claims?.length === 2 && p.proofs?.length === 2 && p.proofs[1].toString("utf8") === wrong, `pushed ${p.claims?.length} claim(s), ${p.proofs?.length} proof(s)`);
                expect(!result.ok && !applied(p), `a wrong proof was ${result.ok ? "accepted" : "refused"}; applied: ${applied(p)}`);
                // The refusal is the chain's, not the host's: the host said nothing against it.
                expect(!/^host: |evidence: /.test(said(result)), `refused by the host, not the chain: ${said(result)}`);
                expect(/proof is not the claim's bytes in reverse order/.test(`${said(result)} ${JSON.stringify(p.error)}`), `refused, but not by the verify service: ${said(result)} | ${JSON.stringify(p.error).slice(0, 300)}`);
                // THE NODE RAN THE MIRROR'S CODE UNDER THIS HASH (`ranTheMirror`): kept here, after the last check of this step.
                mirrorRanAs = hexOf(p.claims[1].checker);
                return `the node: ${said(result).slice(0, 160)}; the evidence claim's hash: ${mirrorRanAs}`;
            });
            // WITH CODE ON THE SHOP'S ACCOUNT THE WRONG PROOF GOES FIRST: the step of the right proof, and ATTACHED
            // below, lean on it by name (`ranTheMirror`). Without code the two refusals come in the order of their words.
            for (const run of accepting ? [wrongProof, rightProof] : [rightProof, wrongProof]) await run();

            await step("EVIDENCE (NOT RUN as a hold): without evidence the same call is a plain transaction: one claim and one proof, the signer's", async () => {
                const { result, sent } = await prove("", "", "");
                expect(sent.length === 1 && sent[0].claims?.length === 1 && sent[0].proofs?.length === 1, `pushed ${sent.length}; claims ${sent[0]?.claims?.length}, proofs ${sent[0]?.proofs?.length}`);
                const checkedBy = await keyCheckerOf(sent[0].claims[0], "the claim (the signer's key)");
                if (accepting) expect(result.ok && applied(sent[0]), `the chain refused it: ${said(result)}`);
                return `the claim is checked by the code ${checkedBy} holds`;
            });

            await step("EVIDENCE: a verify service that is not the app's by the chain (the wallet's account), one of the chain's key verifiers, and a claim out of bounds are refused, and NOTHING is pushed", async () => {
                const refused = [];
                for (const [verify, claim, why] of [
                    ["tokens", "c0ffee", /tokens is not a verify service of/],
                    ["verify-k1", "c0ffee", /checks the signatures of accounts/],
                    [SHOP, "", /a claim is 1 to 64 bytes|claim/],
                    [SHOP, "00".repeat(65), /a claim is 1 to 64 bytes|claim/],
                ]) {
                    const { result, sent } = await prove(verify, claim, "a proof");
                    expect(!result.ok && sent.length === 0, `evidence for ${verify} with a claim of ${claim.length / 2} bytes: the call ${result.ok ? "passed" : "failed"}, pushed ${sent.length}`);
                    expect(why.test(result.error), `evidence for ${verify}: refused, but with: ${said(result)}`);
                    refused.push(said(result).slice(0, 90));
                }
                return refused.join(" | ");
            });
            // EVIDENCE ATTACHED BY ANOTHER APP'S PLUGIN (`SharedTransaction::evidence`, the host call `tx_prove`;
            // ../../EVIDENCE-QUESTIONS.md, D): the page of one app (the second test app) has its plugin open ITS OWN
            // transaction with its own action, and hands it to the plugin of another (the shop), which attaches a
            // claim of ITS OWN verify service and adds no action. The test plugin's `prove_with(with, method,
            // their_method, verify, claim, proof)` does that (`with` empty: the opener attaches it itself;
            // `their_method`: the other plugin also adds that action of its own). Held to what is PUSHED.
            const OTHER_N = accountNumber(OTHER);
            const proveWith = (args) => pushedBy(() => otherTab.evaluate((args) => window.plugin.call("prove_with", args), { method: "anything", their_method: "", claim: CLAIM, proof: PROOF, ...args }));
            const attachedStep = accepting
                ? `ATTACHED (NOT RUN as a hold): ${OTHER}'s page, ${OTHER}'s own action, and ${SHOP}'s plugin, handed the transaction, attaches ${SHOP}'s own verifier's claim: it is signed UNASKED and pushed with the signer's claim first, then the attached claim and proof; every action is ${OTHER}'s`
                : `ATTACHED: ${OTHER}'s page, ${OTHER}'s own action, and ${SHOP}'s plugin, handed the transaction, attaches a claim for ${SHOP}'s own account, which holds NO CODE: REFUSED BY THE HOST in its own words, and NOTHING is pushed`;
            await step(attachedStep, async () => {
                expect(!!otherTab, `the page of ${OTHER} was not opened`);
                const { result, sent } = await proveWith({ with: SHOP, verify: SHOP });
                expect(result.ok, `the call failed: ${said(result)}`);
                const [made, words_] = pair(result.value, "prove_with");
                if (!accepting) {
                    // (The opener's plugin answers what its submit was told: the host's refusal, as the shop's own call got it above.)
                    expect(!made && sent.length === 0, `evidence for an account without code: ${made ? "applied" : "not applied"}, pushed ${sent.length} transaction(s): ${words_}`);
                    expect(NO_CODE.test(words_), `refused, but not in the host's words for an account without code: ${words_}`);
                    return `the host: ${words_.slice(0, 120)}; nothing pushed`;
                }
                expect(sent.length === 1, `pushed ${sent.length} transaction(s); the plugin said: ${words_}`);
                const [p] = sent;
                expect(p.actions.filter((a) => !isRefill(a) && !isRefresh(a)).every((a) => a.service === OTHER_N && a.sender === ME), `the pushed actions are ${words(sent)}`);
                expect(p.claims?.length === 2 && p.proofs?.length === 2, `pushed ${p.claims?.length} claim(s) and ${p.proofs?.length} proof(s)`);
                const checkedBy = await keyCheckerOf(p.claims[0], "the first claim (the signer's key)");
                const hash = ranTheMirror(p.claims[1], "the second claim (the attached evidence)");
                expect(hexOf(p.claims[1].data) === CLAIM, `the second claim's bytes are ${hexOf(p.claims[1].data)}`);
                expect(p.proofs[1].toString("utf8") === PROOF, `the second proof is ${hexOf(p.proofs[1]).slice(0, 80)}`);
                // (Whether the chain applies it is the chain's: ${OTHER}'s account runs no service here. The host said nothing against it.)
                expect(!/^host: |evidence: |declined: /.test(words_), `refused by the host: ${words_}`);
                return `claims: [the signer's key (checked by the code ${checkedBy} holds), ${SHOP} "${CLAIM_TEXT}" (attached by ${SHOP}'s plugin, checked by the code of the hash ${hash}: the mirror's, by its refusal of the wrong proof)]; actions: ${words(sent)}; the node: ${words_.slice(0, 100)}`;
            });
            await step(`ATTACHED: refused, and NOTHING is pushed: ${OTHER}'s plugin attaching ${SHOP}'s verifier ITSELF; ${SHOP}'s plugin attaching a key verifier or another app's account; and the two that cannot share a transaction: attached evidence and the other plugin's own ACTION`, async () => {
                const refused = [];
                for (const [args, why] of [
                    [{ with: "", verify: SHOP }, new RegExp(`not attached: .*${SHOP} is not a verify service of ${OTHER}'s`)],
                    [{ with: SHOP, verify: "verify-k1" }, /not attached: .*checks the signatures of accounts/],
                    [{ with: SHOP, verify: "tokens" }, new RegExp(`not attached: .*tokens is not a verify service of ${SHOP}'s`)],
                    [{ with: SHOP, verify: OTHER }, new RegExp(`not attached: .*${OTHER} is not a verify service of ${SHOP}'s`)],
                    [{ with: SHOP, verify: SHOP, claim: "00".repeat(65) }, /not attached: .*a claim is 1 to 64 bytes/],
                    // The joiner attaches AND adds an action of its own service: the transaction would have to be confirmed.
                    [{ with: SHOP, verify: SHOP, their_method: "anything" }, /a transaction with evidence is one app's own/],
                ]) {
                    const { result, sent } = await proveWith(args);
                    expect(result.ok, `prove_with ${JSON.stringify(args)} failed as a call: ${said(result)}`);
                    const [made, words_] = pair(result.value, "prove_with");
                    expect(!made && sent.length === 0, `prove_with ${JSON.stringify(args)}: ${made ? "applied" : "not applied"}, pushed ${sent.length}: ${words_}`);
                    expect(why.test(words_), `prove_with ${JSON.stringify(args)}: refused, but with: ${words_}`);
                    refused.push(words_.slice(0, 80));
                }
                return refused.join(" | ");
            });
            // ------------------------------------------------------------------
            // APPROVE: the wallet's approval page, /approve.html, against the real wallet plugin and this host.
            //
            // WHOSE: these steps are the wallet's page's (packages/user/Tokens/ui: approve.html and src/approve/),
            // kept here because they need exactly this harness: the passkey, the shop on the chain, `pushedBy`.
            // They use this script's helpers and declare nothing outside their own block.
            //
            // WHAT THEY LEAN ON in that page: its address (/approve.html?request=<id>&user=<account>), the element
            // ids `wait` and `status`, the test ids approve-asker, approve-yes, approve-no, approve-also,
            // approve-standing and approve-caution, and its sentences as src/approve/ask.ts words them. A change of
            // words there is a change here.
            //
            // THE FLOW: the shop's plugin asks the wallet for a payment nothing covers (`request_payment`), the
            // asker's page sends the browser to the wallet's page with the id and the user, the user decides
            // there, the page goes back to the path the asker named, and the shop asks again.
            //
            // Skipped, with a NOTE, when this chain's wallet does not serve the page (an older Tokens package).
            const approvePage = await context.request
                .get(`https://tokens.${root}/approve.html`)
                .then(async (r) => ({ status: r.status(), served: r.status() === 200 && (await r.text()).includes('data-testid="approve-yes"') }), (e) => ({ status: String(e.message).slice(0, 80), served: false }));
            if (!approvePage.served)
                console.log(`     NOTE APPROVE: this chain's wallet did not serve its approval page to this browser (/approve.html answered ${approvePage.status}; a Tokens package from before the page has none): the APPROVE steps are SKIPPED`);
            else
            {
                const BACK = `${HARNESS_PATH}?from=approve`;
                const buy = (memo, more = {}) => ({ token: 1, amount: "0.2500", to: "prod", memo, method: "anything", data: "", standing: false, back: BACK, ...more });
                const within = (promise, ms, what) => Promise.race([promise, new Promise((_, no) => setTimeout(() => no(new Error(`${what}: no answer in ${ms / 1000} s`)), ms))]);
                const ask = (tab, args) => pushedBy(() => within(tab.evaluate((args) => window.plugin.call("shop_buy", args), args), 45000, "shop_buy"));
                const idOf = (result) => /needs-user: tokens ([0-9a-f]{32})/.exec(String(result.error))?.[1];
                const approveUrl = (id, user) => `https://tokens.${root}/approve.html?request=${id}${user ? `&user=${user}` : ""}`;
                const shown = async (tab) => (await tab.locator("main").innerText()).replace(/\s+/g, " ").trim();
                const settled = (tab) => tab.waitForFunction(() => document.getElementById("wait")?.hidden === true, null, { timeout: 45000 });
                /** What the wallet's OWN view is answered for an id: the record, or the failure's words. */
                const walletRequest = (id) =>
                    walletTab.evaluate(async (id) => {
                        const a = await window.plugin.attempt("request", { id });
                        return a.ok ? { ok: true, value: a.value } : { ok: false, source: a.error.source, message: a.error.message };
                    }, id);
                const psi = async () => (await walletTab.evaluate(() => window.plugin.call("balances", window.page1))).edges.find((e) => e.node.token.id === 1)?.node.amount;
                const open = async (id, user) => {
                    const tab = await context.newPage();
                    watch(tab);
                    await tab.goto(approveUrl(id, user));
                    await settled(tab);
                    return tab;
                };
                const backAtShop = (tab) => tab.waitForURL((u) => u.host === `${SHOP}.${root}` && u.pathname === HARNESS_PATH && u.search === "?from=approve", { timeout: 45000 });
                // ONE FLOW whether or not a page of the wallet is open (the REQUEST steps above hold the host's side of that).
                // These steps ask with NO page of the wallet open, as a person coming from a shop usually is: the wallet's
                // harness page is taken away before each NEW request. The last step asks with one open.
                const walletAway = () => walletTab.goto("about:blank");
                const walletHere = () => harness("tokens", walletTab);
                let id, tab, before;
                try {
                    await step("APPROVE: the shop asks the wallet for a payment nothing covers: it is told needs-user with the request's id, and nothing is pushed", async () => {
                        await walletHere();
                        await harness(SHOP, shopTab);
                        before = await psi();
                        await walletAway();
                        // (Which pages the browser had open when the shop asked: whether one of them is the wallet's decides what the host does.)
                        const tabs = context.pages().map((p) => { try { const u = new URL(p.url()); return u.host ? u.host.split(".")[0] + u.pathname : p.url(); } catch { return p.url(); } });
                        const began = Date.now();
                        const { result, sent } = await ask(shopTab, buy("approve one"));
                        id = idOf(result);
                        expect(!result.ok && id && sent.length === 0, `the call ${result.ok ? `passed: ${result.value}` : `failed with: ${said(result)}`} after ${((Date.now() - began) / 1000).toFixed(1)} s; pushed ${sent.length}; tabs open: ${tabs.join(", ")}`);
                        await walletHere();
                        const r = await walletRequest(id);
                        expect(r.ok && r.value.state === "pending" && r.value.asker === SHOP && r.value.user === A && r.value.back == null, `the wallet's view is answered ${JSON.stringify(r).slice(0, 300)}`);
                        return `${said(result).slice(0, 140)} (answered in ${((Date.now() - began) / 1000).toFixed(1)} s; tabs open when it asked: ${tabs.join(", ")})`;
                    });

                    await step("APPROVE: the wallet's page, reached by the asker's navigation with the id and the user, shows the RECORD: who asks, what moves and where to, what is left, that nothing was approved for it before; Approve is held for a moment when the page regains focus", async () => {
                        tab = await open(id, A);
                        const text = await shown(tab);
                        const asker = (await tab.getByTestId("approve-asker").innerText()).trim();
                        const label = (await tab.getByTestId("approve-yes").innerText()).trim();
                        expect(asker === `@${SHOP}`, `the asker shown is ${asker}`);
                        expect(text.includes("Move 0.2500 psi from your balance to @prod.") && text.includes("@prod will own it."), `the page says: ${text}`);
                        expect(text.includes("It says: “approve one”"), `the memo is not shown: ${text}`);
                        expect(new RegExp(`You have ${before.replace(".", "\\.")} psi\\. After this: [0-9.]+ psi\\.`).test(text), `what is left is not said from the balance ${before}: ${text}`);
                        expect(text.includes(`You have not approved anything for @${SHOP} on this device before.`), `the history line: ${text}`);
                        expect(label === `Approve 0.2500 psi for @${SHOP}`, `the button says ${label}`);
                        expect(/can be decided for 1[45] more minutes\./.test(text), `the time left: ${text}`);
                        expect(!(await tab.getByTestId("approve-also").isVisible()) && !(await tab.getByTestId("approve-caution").isVisible()), "a second button or the caution is shown");
                        // Approve is not live at the moment the page regains focus (a second press meant for the asking app's page
                        // must not land on it); it comes alive by itself. Decline is not held.
                        const held = await tab.evaluate(() => {
                            window.dispatchEvent(new Event("focus"));
                            return [document.querySelector('[data-testid="approve-yes"]').disabled, document.querySelector('[data-testid="approve-no"]').disabled];
                        });
                        expect(held[0] === true && held[1] === false, `at the moment the page regained focus Approve was ${held[0] ? "held" : "LIVE"} and Decline ${held[1] ? "HELD" : "live"}`);
                        await tab.waitForFunction(() => !document.querySelector('[data-testid="approve-yes"]').disabled, null, { timeout: 5000 });
                        return text.slice(0, 260);
                    });

                    await step("APPROVE: an id nothing is under, and the same id under ANOTHER account's hint, show nothing of the request", async () => {
                        const none = await open("0".repeat(32), A);
                        const unknown = await shown(none);
                        await none.close();
                        expect(unknown.includes("This request is not known here") && !unknown.includes(SHOP), `an unknown id shows: ${unknown}`);
                        const hinted = await open(id, "nobodyhere");
                        const other = await shown(hinted);
                        await hinted.close();
                        // THE PAGE'S OWN LINE for an account this device does not know (Tokens ui src/approve/ask.ts
                        // `notOpenAsScreen`): who the wallet is open as here, the name from the address NOT said, and the
                        // ordinary chooser to press.
                        expect(
                            other.includes(`The wallet is open as @${A} here.`) && other.includes("Choose the account") && !other.includes("nobodyhere") && !other.includes("0.2500") && !other.includes(`@${SHOP}`),
                            `under another account's hint the page shows: ${other}`,
                        );
                        return `${unknown.slice(0, 60)} | ${other.slice(0, 80)}`;
                    });

                    await step("APPROVE: the user approves on the wallet's page: the plugin holds it as approved with the path to go back to, NOTHING is pushed by the approval, and the page goes back to that path on the asker's own site", async () => {
                        const from = pushes.length;
                        await Promise.all([backAtShop(tab), tab.getByTestId("approve-yes").click()]);
                        const r = await walletRequest(id);
                        expect(r.ok && r.value.state === "approved" && r.value.back === BACK, `after the approval the wallet's view is answered ${JSON.stringify(r).slice(0, 400)}`);
                        expect(pushes.length === from, `approving pushed ${pushes.length - from} transaction(s)`);
                        return `back at ${tab.url()}`;
                    });

                    // STEP 7 OF THE FLOW (gofractally/psibase#2463): the shop's transaction is [the wallet's transfer, the shop's own
                    // action]. The wallet's plugin uses up the approval and adds its transfer WITH ITS WORD that the user allowed
                    // it; the shop's plugin adds its own action and submits; the host asks nobody and signs: ONE transaction of both
                    // apps' actions, applied. (An action another app's plugin adds WITHOUT that word is still refused in a browser:
                    // "BUY" above and the evidence steps hold that.)
                    await step("APPROVE: back at the shop the same call uses up the approval and ONE transaction is signed unasked and applied: the wallet's transfer, allowed by the wallet's own plugin, and the shop's own action; the balance moved once and the id is gone", async () => {
                        await tab.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
                        const { result, sent } = await ask(tab, buy("approve one"));
                        // WHAT THE HOST DID is the same either way: it signed and sent ONE transaction, unasked. Whether the CHAIN
                        // applies it depends on the shop's account running a service (VERIFY_WASM, above: it takes any action).
                        expect(sent.length === 1, `pushed ${sent.length}; the call ${result.ok ? `answered: ${result.value}` : `failed with: ${said(result)}`}: ${words(sent)}`);
                        expect(!idOf(result), `the approval was not used: the wallet asked again with ${said(result)}`);
                        const named = sent[0].actions.map((a) => told(a, A));
                        if (!accepting) {
                            expect(!result.ok && /unknown service account/.test(said(result)), `with no service on ${SHOP} the call ${result.ok ? `passed: ${result.value}` : `failed with: ${said(result)}`}`);
                            expect(named.some((n) => /^tokens\.transfer\(to another account, \d+ units, memo "approve one"\)$/.test(n)) && sent[0].actions.at(-1).service === SHOP_N, `the pushed transaction: ${named.join(", ")}`);
                            return `SIGNED UNASKED AND SENT, not applied: ${SHOP} runs no service on this chain (set VERIFY_WASM and VERIFY_SCHEMA): ${said(result).slice(0, 120)}`;
                        }
                        expect(result.ok && String(result.value).startsWith("paid"), `the call ${result.ok ? `answered: ${result.value}` : `failed with: ${said(result)}`}; pushed ${sent.length}: ${words(sent)}`);
                        expect(applied(sent[0]), `not applied: ${words(sent)}`);
                        // (Beside a fuel refill, which leads when the account's fuel is low: exactly these two, in this order.)
                        const own = sent[0].actions.filter((a) => !/own fuel|^vserver\./.test(told(a, A)));
                        expect(
                            own.length === 2 && /^tokens\.transfer\(to another account, \d+ units, memo "approve one"\)$/.test(told(own[0], A)) && own[1].service === SHOP_N && own[1].sender === ME,
                            `the transaction is not the wallet's transfer and the shop's action: ${named.join(", ")}`,
                        );
                        const gone = await walletRequest(id);
                        expect(!gone.ok && gone.source === "plugin" && gone.message.startsWith("no-request: "), `a used id answers ${JSON.stringify(gone).slice(0, 200)}`);
                        // THE BALANCE MOVED BY EXACTLY WHAT THIS ONE TRANSACTION TRANSFERS out of the user's own balance: the payment,
                        // and a fuel refill if one led it. (Nothing else was pushed since `before` was read: the steps between hold that.)
                        const units = (text) => Math.round(Number(text) * 10000);
                        const moved = sent[0].actions.filter((a) => SERVICES[a.service] === "tokens" && told(a, A).startsWith("tokens.transfer(")).reduce((sum, a) => sum + Number(transferArgs(a.data).amount), 0);
                        const paid = Number(transferArgs(own[0].data).amount);
                        const after = await psi();
                        expect(paid === 2500, `the payment is of ${paid} units, and 0.2500 psi was approved`);
                        expect(units(before) - units(after) === moved, `the balance went from ${before} to ${after} (${units(before) - units(after)} units), and the transaction transfers ${moved}`);
                        const was = before;
                        before = after;
                        return `${result.value}: ${named.join(" + ")}; the balance went from ${was} to ${after}: ${moved} units, of which the payment is ${paid}`;
                    });

                    await step("APPROVE: the same payment asked again is a NEW request (an approval is for one), and the page now says when this app was first approved here", async () => {
                        await walletAway();
                        const { result, sent } = await ask(tab, buy("approve one"));
                        const next = idOf(result);
                        expect(!result.ok && next && next !== id && sent.length === 0, `asked again: ${result.ok ? result.value : said(result)}; pushed ${sent.length}; ids ${id} / ${next}`);
                        id = next;
                        await tab.goto(approveUrl(id, A));
                        await settled(tab);
                        const text = await shown(tab);
                        expect(new RegExp(`You first approved @${SHOP} here on `).test(text) && !text.includes("You have not approved anything"), `the history line: ${text}`);
                        return text.slice(text.indexOf("You first approved"), text.indexOf("You first approved") + 70);
                    });

                    await step("APPROVE: the user declines: the page goes back, the shop hears \"declined\", nothing is pushed, and the id is used up", async () => {
                        const from = pushes.length;
                        // THE PERSON READS FOR MORE THAN TEN SECONDS BEFORE PRESSING. The page follows the supervisor's
                        // `go` back to the asker only when it answers something the page asked; a rule that knew
                        // only "a call was answered in the last ten seconds" left a slow reader on "You declined
                        // this" (and, since the page reads by live queries and no call is answered before the
                        // press, a fast one too): the press's own call, still open, is what the `go` answers.
                        await tab.waitForTimeout(11000);
                        await Promise.all([backAtShop(tab), tab.getByTestId("approve-no").click()]);
                        await walletHere();
                        const r = await walletRequest(id);
                        expect(r.ok && r.value.state === "declined", `after declining the wallet's view is answered ${JSON.stringify(r).slice(0, 300)}`);
                        await tab.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
                        const { result, sent } = await ask(tab, buy("approve one"));
                        expect(result.ok && result.value === "declined" && sent.length === 0 && pushes.length === from, `the shop was answered ${result.ok ? result.value : said(result)}; pushed ${pushes.length - from}`);
                        const gone = await walletRequest(id);
                        expect(!gone.ok && gone.message.startsWith("no-request: "), `a used id answers ${JSON.stringify(gone).slice(0, 200)}`);
                    });

                    await step("APPROVE: a request with a standing permission asked for says so, offers no second button, and approving it gives the ONE payment and no permission: the wallet lists none afterwards, and the like is asked about again", async () => {
                        await walletAway();
                        const { result } = await ask(tab, buy("approve standing", { standing: true }));
                        id = idOf(result);
                        expect(!result.ok && id, `the call: ${result.ok ? result.value : said(result)}`);
                        await tab.goto(approveUrl(id, A));
                        await settled(tab);
                        const says = (await tab.getByTestId("approve-standing").innerText()).trim();
                        expect(says.includes(`@${SHOP} also asked to make payments like this one without asking again. That is not given here`) && !(await tab.getByTestId("approve-also").isVisible()), `the page says: ${says}`);
                        // (As for the decline above: Approve pressed after more than ten seconds on the page still goes back.)
                        await tab.waitForTimeout(11000);
                        await Promise.all([backAtShop(tab), tab.getByTestId("approve-yes").click()]);
                        await walletHere();
                        const given = await walletTab.evaluate(() => window.plugin.call("payment_permissions", window.page1));
                        expect(given.edges.length === 0, `the wallet lists ${JSON.stringify(given.edges).slice(0, 300)}`);
                        await tab.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
                        // (As above: the approval is used up by the shop's call, and the one transaction of both apps' actions is applied.)
                        const paid = await ask(tab, buy("approve standing", { standing: true }));
                        expect(paid.sent.length === 1 && !idOf(paid.result) && (accepting ? paid.result.ok && applied(paid.sent[0]) : /unknown service account/.test(said(paid.result))), `the approved payment: ${paid.result.ok ? paid.result.value : said(paid.result)}; pushed ${paid.sent.length}: ${words(paid.sent)}`);
                        await walletAway();
                        const after = await ask(tab, buy("approve standing", { standing: true }));
                        expect(!after.result.ok && idOf(after.result) && after.sent.length === 0, `the like, asked afterwards, was ${after.result.ok ? `answered ${after.result.value}` : `refused with ${said(after.result)}`}; pushed ${after.sent.length}`);
                        return says;
                    });

                    // WITH A WALLET PAGE OPEN the flow is the same one (a request made for ANOTHER app's page is never presented
                    // and never held): the asking page gets the id at once; the wallet's open page is TOLD that a request waits,
                    // as an event of the host's (a hint a page may show), NOT as `present`, so no page moves by itself.
                    await step("APPROVE, with a page of the wallet open in another tab: the shop is told needs-user with the id at once all the same (one flow); the wallet's open page gets the host's hint and is NOT told to present", async () => {
                        await walletHere();
                        await walletTab.evaluate((name) => {
                            window.presented = [];
                            window.hints = [];
                            window.plugin.onPresent((asked) => window.presented.push(asked));
                            window.plugin.on(name, (hint) => window.hints.push(hint));
                        }, REQUEST_WAITING);
                        await harness(SHOP, shopTab);
                        const began = Date.now();
                        const { result, sent } = await ask(shopTab, buy("approve hint"));
                        const hinted = idOf(result);
                        expect(!result.ok && hinted && sent.length === 0, `the call ${result.ok ? `passed: ${result.value}` : `failed with: ${said(result)}`} after ${((Date.now() - began) / 1000).toFixed(1)} s; pushed ${sent.length}`);
                        // (The hint has reached the wallet's page by the time its own next call is answered: one host, in order.)
                        const r = await walletRequest(hinted);
                        const [told, presented] = await walletTab.evaluate(() => [window.hints, window.presented]);
                        expect(told.length === 1 && told[0].route === "request" && told[0].request === hinted && told[0].asker === SHOP && told[0].origin === SHOP, `the wallet's page was told ${JSON.stringify(told).slice(0, 300)}; the id is ${hinted}`);
                        expect(presented.length === 0, `the wallet's page was told to PRESENT: ${JSON.stringify(presented).slice(0, 200)}`);
                        expect(r.ok && r.value.state === "pending" && r.value.memo === "approve hint", `the request is ${JSON.stringify(r).slice(0, 300)}`);
                        // (Declined on the wallet's page, so that nothing is left waiting on this chain.)
                        await walletTab.evaluate((id) => window.plugin.call("decide", { id, allow: false }), hinted);
                        return `answered in ${((Date.now() - began) / 1000).toFixed(1)} s; the wallet's page was told ${JSON.stringify({ route: told[0].route, asker: told[0].asker, origin: told[0].origin })}`;
                    });
                } finally {
                    await tab?.close().catch(() => undefined);
                }
            }
        } finally {
            // (A step failed while the wallet was logged out: the steps after these need it entered.)
            if (walletLoggedOut) await enter("tokens", HARNESS_PATH).catch((e) => console.log(`     the wallet could not be entered again: ${String(e.message).slice(0, 200)}`));
            await Promise.all([sup, walletTab, shopTab, otherTab].map((p) => p?.close().catch(() => undefined)));
        }
    }
}

// ---------------------------------------------------------------------
// WHO IS SIGNED IN, for a page's own chrome: `session()`, `networkName()`,
// `account.links`, and the frame hearing of a change made in another tab.
const B = readableName("hob1");
console.log(`names: B = ${kindOf(B)}`);
const SIGN_IN = `https://supervisor.${root}/sign-in.html`;
const sessionOf = (p = page) => p.evaluate(() => window.plugin.session());
const notAnswered = () => log.filter((l) => /the session is not answered here/.test(l));
const onTokens = (p) => p.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/", { timeout: 60000 });
/** The page's state says `user`, and it is no longer starting. */
const enteredAs = (user, p = page) =>
    p.waitForFunction((u) => window.plugin.state().user === u && window.plugin.state().status !== "starting" && window.plugin.state().session !== 0, user, { timeout: 30000 });
const legacyAnswers = async (p) => {
    await p.goto(`https://tokens.${root}${LEGACY_HARNESS_PATH}`);
    await p.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
    return p.evaluate(async () => ({ user: (await window.accounts("api", "getCurrentUser")) ?? null, accounts: await window.accounts("api", "getConnectedAccounts") }));
};
const other = await context.newPage();
watch(other);
/** What the second tab and its frames ask for, apart from the first tab's. */
const otherRequests = [];
other.on("request", (r) => otherRequests.push(r.url()));
const otherLoadedLegacy = () => otherRequests.filter((u) => /\/assets\/(main|supervisor|legacy-start)-/.test(u) || (/\/plugin\.wasm|\/[a-z-]+\.wasm/.test(u) && !/client-plugin\.wasm|supervisor\.wasm/.test(u)));

await step("session(): who the app is entered as and the accounts connected to it, answered by the host-only frame with none of the legacy supervisor loaded; the same as the legacy calls answer", async () => {
    requests.length = 0;
    log.length = 0;
    await harness("tokens");
    await page.evaluate(() => window.live());
    const session = await sessionOf();
    expect(JSON.stringify(session) === JSON.stringify({ user: A, accounts: [A] }), `session() is ${JSON.stringify(session)}`);
    expect(legacyBundleRequests().length === 0 && legacyPluginRequests().length === 0, `the legacy path was loaded: ${[...legacyBundleRequests(), ...legacyPluginRequests()].slice(0, 3).join(" ")}`);
    expect(notAnswered().length === 0, notAnswered()[0]);
    const legacy = await legacyAnswers(other);
    expect(JSON.stringify(legacy) === JSON.stringify(session), `the legacy calls answer ${JSON.stringify(legacy)}`);
    return JSON.stringify(session);
});

await step("networkName(): the host's one stamped query of the branding service; asked again it is answered from the host's memory", async () => {
    requests.length = 0;
    const first = await page.evaluate(() => window.plugin.networkName());
    const again = await page.evaluate(() => window.plugin.networkName());
    expect(typeof first.name === "string" && first.name.length > 0 && Number.isInteger(first.block), `networkName() is ${JSON.stringify(first)}`);
    expect(JSON.stringify(again) === JSON.stringify(first), `asked again it is ${JSON.stringify(again)}`);
    const asked = requests.filter((u) => u === `https://branding.${root}/graphql`).length;
    // (The page's frame relays; the worker's own requests are not the page's to see. So: none by the page or its frame.)
    expect(asked === 0, `the page or its frame asked branding ${asked} time(s)`);
    expect(legacyBundleRequests().length === 0, "the legacy path was loaded for it");
    return `${JSON.stringify(first)}${first.block ? "" : " (this node does not stamp its answers: block 0)"}`;
});

await step("account.links: the addresses of the rounds, for this page's own app", async () => {
    const urls = await page.evaluate((b) => {
        const u = window.lib.account.links;
        return { switchTo: u.switchTo(b, "/"), connect: u.switchTo(undefined, "/"), logOut: u.signOut(), manage: u.manage("/"), profile: u.profile() };
    }, B);
    const want = {
        switchTo: `${SIGN_IN}?step=account&switch=${B}&app=tokens&path=%2F&asked=1`,
        connect: `${SIGN_IN}?step=account&app=tokens&path=%2F&asked=1`,
        logOut: `${SIGN_IN}?step=account&intent=guest&app=tokens&path=%2F&asked=1`,
        manage: `${SIGN_IN}?step=manage&app=tokens&path=%2F&asked=1`,
        profile: `https://profiles.${root}/`,
    };
    expect(JSON.stringify(urls) === JSON.stringify(want), `they are ${JSON.stringify(urls)}`);
});

// From here the page that is WATCHED is in the second tab, and the first tab is where the visitor
// acts (it has the passkey: the virtual authenticator is the first tab's).
await step("the watched page: a host-only page of tokens in the second tab", async () => {
    otherRequests.length = 0;
    log.length = 0;
    await harness("tokens", other);
    const state = await other.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
});

await step(`another account (${B}) is made and entered in ANOTHER tab: this tab's page is attached to the new user's host without a reload, onSession fires, session() says both accounts`, async () => {
    await other.evaluate(() => { window.marker = "not reloaded"; window.sessions.length = 0; window.changes = 0; });
    const before = await other.evaluate(() => window.plugin.state());
    // A passkey is only asked for in the tab that is in front.
    await page.bringToFront();
    // (A second account of the same visitor, made through the sign-up service as every account is: an account is no
    // longer made BY another. The accounts' "Create an account", then the service's pages, then the vault's.)
    await page.goto(`${SIGN_IN}?step=account&app=tokens&path=/`);
    await page.click('#acct-list button[data-signup="provider"]', { timeout: 60000 });
    await signedUp(B);
    // A SIGN-UP THAT BEGAN AT THE WALLET'S ACCOUNT STEP DOES NOT COME BACK TO THE WALLET AS THE NEW ACCOUNT
    // (gofractally/psibase#2532): the new account is signed in at Home, and the wallet is still entered as the
    // account it had. The visitor chooses the new one for the wallet, as any other of this device's.
    await page.goto(`${SIGN_IN}?step=account&app=tokens&path=/`);
    await page.click(`button:has-text("Continue as ${B}")`, { timeout: 60000 });
    await carryOn(visitor, B, { host: `tokens.${root}`, switching: true });
    await onTokens(page);
    await enteredAs(B, other);
    const state = await other.evaluate(() => window.plugin.state());
    expect(state.session !== before.session, "the page is still on the first user's host");
    const session = await sessionOf(other);
    expect(JSON.stringify(session) === JSON.stringify({ user: B, accounts: [A, B] }), `session() is ${JSON.stringify(session)}`);
    const told = await other.evaluate(() => ({ marker: window.marker, sessions: window.sessions.length }));
    expect(told.marker === "not reloaded", "the page was reloaded");
    expect(told.sessions >= 1, "onSession did not fire");
    // The new user's plugin answers this page.
    const got = await other.evaluate(() => window.plugin.call("balances", window.page1));
    expect(Array.isArray(got.edges), "the new host's plugin did not answer");
    return `state ${state.status} as ${state.user}; onSession fired ${told.sessions} time(s)`;
});

await step(`switched back to ${A} in the other tab, by account.links.switchTo: the page follows, and session() says so`, async () => {
    await other.evaluate(() => (window.sessions.length = 0));
    await page.goto(await other.evaluate((a) => window.lib.account.links.switchTo(a, "/"), A));
    // The address leads to the supervisor's switching page, which ASKS (gofractally/psibase#2390: an app is not
    // switched to another of its accounts on an address's word): the visitor presses "Switch to".
    await page.waitForURL((u) => u.pathname === "/switch.html", { timeout: 60000 });
    await page.waitForSelector("#ask-switch:not([disabled])", { timeout: 30000 });
    await page.click("#ask-switch");
    await onTokens(page);
    await enteredAs(A, other);
    const session = await sessionOf(other);
    expect(JSON.stringify(session) === JSON.stringify({ user: A, accounts: [A, B] }), `session() is ${JSON.stringify(session)}`);
    expect((await other.evaluate(() => window.marker)) === "not reloaded", "the page was reloaded");
    const got = await other.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.find((e) => e.node.token.id === 1), `${A}'s balances are not answered`);
});

await step(`${B} is disconnected from the app in the other tab (the user stays ${A}): the page is told session-changed, is NOT moved to another host, and session() has the shorter list`, async () => {
    await other.evaluate(() => { window.sessions.length = 0; window.changes = 0; });
    const before = await other.evaluate(() => window.plugin.state().session);
    await page.goto(`https://tokens.${root}${LEGACY_HARNESS_PATH}`);
    await page.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
    await page.evaluate((b) => window.login("api", "disconnect", [b]), B);
    await other.waitForFunction(() => window.changes > 0, null, { timeout: 20000 });
    const session = await sessionOf(other);
    expect(JSON.stringify(session) === JSON.stringify({ user: A, accounts: [A] }), `session() is ${JSON.stringify(session)}`);
    const now = await other.evaluate(() => ({ session: window.plugin.state().session, sessions: window.sessions.length, changes: window.changes }));
    expect(now.session === before && now.sessions === 0, `the page was moved to another host (session ${before} -> ${now.session}, onSession ${now.sessions})`);
    return `session-changed ${now.changes} time(s)`;
});

await step("logged out of the app in the other tab, by account.links.signOut: the page is nobody's, session() says nobody and keeps the connected account", async () => {
    await page.goto(await other.evaluate(() => window.lib.account.links.signOut()));
    // (The address only asks: the press logs out. sign-in/main.ts `intent=guest`.)
    await page.click("#leave-go", { timeout: 30000 });
    await loggedOutSettled();
    await other.waitForFunction(() => window.plugin.state().user === "" && window.plugin.state().session !== 0, null, { timeout: 30000 });
    const session = await sessionOf(other);
    expect(JSON.stringify(session) === JSON.stringify({ user: null, accounts: [A] }), `session() is ${JSON.stringify(session)}`);
    expect((await other.evaluate(() => window.marker)) === "not reloaded", "the page was reloaded");
    expect(notAnswered().length === 0, notAnswered()[0]);
    // Through all of it (two changes of user, a change of the list, a log-out) the watched page's frame loaded nothing of the legacy supervisor.
    expect(otherLoadedLegacy().length === 0, `the watched page's frame loaded the legacy path: ${otherLoadedLegacy().slice(0, 3).join(" ")}`);
});

await step("in the legacy supervisor's frame session() is `unavailable` and networkName() is refused as unavailable: such a page asks the legacy supervisor", async () => {
    await hostFrame("absent", async () => {
        await harness("tokens");
        await page.evaluate(() => window.live());
        const session = await sessionOf();
        expect(JSON.stringify(session) === JSON.stringify({ unavailable: true }), `session() is ${JSON.stringify(session)}`);
        const name = await page.evaluate(() => window.plugin.networkName().then((v) => JSON.stringify(v), (e) => `${e.source}/${e.code}`));
        expect(name === "host/unavailable", `networkName() gave ${name}`);
    });
});

console.log(failed ? `${failed} FAILED` : "all passed");
await browser.close();
process.exit(failed ? 1 : 0);
