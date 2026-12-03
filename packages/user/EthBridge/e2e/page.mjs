// The ETH bridge's page in Chromium against a running node: a view on
// `clientPlugin()` served by the browser host (the supervisor's host-only
// frame), with a virtual passkey.
//
// The chain is the one `rust/clpsi/tests/bridge_test.py --keep` leaves (the
// bridge set up, a deposit, withdrawals, a finalized batch), with the
// Supervisor of this tree, common-lib, the bridge's page and
// `/client-plugin.wasm` on it (see `upload.sh` beside this file).
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node page.mjs <port> <psibase tool> <chain dir> [name]
//
// The Ethereum wallet extension is PLAYED by this script (`window.ethereum`
// records what it is asked to send): no Ethereum node, nothing is sent.
// Every step asserts what it says and prints PASS or FAIL.
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const [port, psibase, chain] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "") || !psibase || !chain) {
    console.error("usage: node page.mjs <port> <psibase tool> <chain dir> [name]");
    process.exit(2);
}
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[5] ?? `eth${rand()}`;
const root = `psibase.localhost:${port}`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1100, height: 900 } });
// The wallet extension, played: account 0x22…, chain 1337; it records what it is asked to send.
await context.addInitScript(() => {
    window.sentToEthereum = [];
    window.ethereum = {
        request: async ({ method, params }) => {
            if (method === "eth_chainId") return "0x539";
            if (method === "eth_accounts" || method === "eth_requestAccounts") return ["0x" + "22".repeat(20)];
            if (method === "eth_getBalance") return "0x" + (5n * 10n ** 18n).toString(16);
            if (method === "eth_sendTransaction") {
                window.sentToEthereum.push(params[0]);
                return "0x" + "33".repeat(32);
            }
            throw new Error("unexpected wallet call " + method);
        },
    };
});
const page = await context.newPage();
const log = [];
const requests = [];
page.on("console", (m) => log.push(`[${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("request", (r) => requests.push(r.url()));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});

let failed = 0;
const step = async (label, fn) => {
    try {
        const note = await fn();
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 500)}`);
        for (const l of log.slice(-10)) console.log("     " + l);
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const text = (selector) => page.evaluate((s) => document.querySelector(s)?.textContent ?? "", selector);
const until = (selector, wanted, timeout = 30000) =>
    page.waitForFunction(([s, w]) => (document.querySelector(s)?.textContent ?? "").includes(w), [selector, wanted], { timeout });
const push = (signer, actions) =>
    execFileSync(psibase, ["push", "--sign", `${chain}-work/keys/${signer}.pem`, "-", "-a", "http://psibase.localhost/", "--proxy", `unix:${chain}/socket`], { input: JSON.stringify(actions) });

/**
 * Goes to `url` and answers whatever the sign-in page asks until the
 * browser is on `url`'s host: creating the account `name` if it does not
 * exist on this device, choosing it if it does. (As
 * Supervisor/ui/e2e/live-apps.mjs does.)
 */
const enter = async (url, name, host = new URL(url).host) => {
    await page.goto(url);
    const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
    const end = Date.now() + 120000;
    const did = new Set();
    const once = async (what, run) => {
        if (did.has(what)) return false;
        did.add(what);
        await run();
        return true;
    };
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${[...did].join(", ")}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible("#signin"))) {
            await page.waitForTimeout(500);
            if (new URL(page.url()).host === host) return;
        }
        if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        } else if (await visible("#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("login", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        } else if (await visible("#acct-create:not([disabled])")) {
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};

await step(`${A}: an account made in the browser with a passkey, entering the bridge's page`, async () => {
    await enter(`https://ethbridge.${root}/`, A);
});

await step("the page is a view: the bridge's state from its client plugin, through the HOST-ONLY frame, with no fetch of its own and none of the legacy supervisor", async () => {
    requests.length = 0;
    await page.goto(`https://ethbridge.${root}/`);
    await until("#notice", "Ethereum chain 1337");
    const frames = await page.evaluate(() => [...document.querySelectorAll("iframe")].map((f) => `${f.id} ${new URL(f.src).pathname}`));
    expect(frames.length === 1 && frames[0] === "iframe-client-host /host.html", `the frames are ${JSON.stringify(frames)}`);
    const legacy = requests.filter((u) => /\/assets\/(main|supervisor|legacy-start)-/.test(u) || (/\/plugin\.wasm/.test(u) && !/client-plugin/.test(u)));
    expect(legacy.length === 0, `the legacy supervisor or a legacy plugin was loaded: ${legacy.slice(0, 3).join(" ")}`);
    const own = requests.filter((u) => new URL(u).host === `ethbridge.${root}`).map((u) => new URL(u).pathname);
    const asked = own.filter((p) => !["/", "/app.js", "/style.css", "/common/common-lib.js", "/favicon.ico"].includes(p));
    expect(asked.length === 0, `the page itself asked its service for ${asked.join(" ")}`);
    return `${await text("#notice")}`;
});

await step("who is signed in, the vault and the custody signers come from the plugin's summary", async () => {
    await until("#identity", "@" + A);
    const config = await text("#config");
    expect(/Vault0x[0-9a-f]{40}/.test(config) && config.includes("Custody threshold2 of 3") && config.includes("Signer 1 · @sigone"), `the configuration reads ${config.slice(0, 200)}`);
    await until("#psibase-balance", "0.00000000 ETH");
    return "held for the new account by the bridge: 0.00000000 ETH";
});

await step("PRIVATE: this account's lists are its own (none), alice's deposits and withdrawals are shown to nobody else, and a batch does not say whose a payment is", async () => {
    // The node test left alice a deposit, withdrawals and a finalized batch. This account has none.
    await until("#rows", "No records yet.");
    expect((await text("#title")) === "Your deposits", `the list is titled ${await text("#title")}`);
    expect(!(await text("#rows")).includes("Deposit 1"), "another account's deposit is listed");
    expect(/Read at block \d+/.test(await text("#read-at")), `the list names no block: ${await text("#read-at")}`);
    await page.evaluate(() => (document.querySelector("#rows").textContent = "…"));
    await page.click('[data-page="withdrawals"]');
    await until("#rows", "No records yet.");
    expect((await text("#title")) === "Your withdrawals" && !(await text("#rows")).includes("Withdrawal"), "another account's withdrawals are listed");
    await page.click('[data-page="batches"]');
    await until("#rows", "Batch 0: finalized");
    const rows = await text("#rows");
    expect(rows.includes('"payments"') && !rows.includes('"request"') && !rows.includes("alice"), `a batch's record says whose a payment is: ${rows.slice(0, 300)}`);
    return await text("#read-at");
});

await step("PRIVATE: asked directly from this origin with this account's session, the bridge's service answers nothing of alice's: no list, no row, no REST path", async () => {
    const got = await page.evaluate(async () => {
        const ask = async (query) => {
            const reply = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query }), credentials: "include" });
            const body = await reply.json().catch(() => ({}));
            return { refused: Array.isArray(body.errors) && body.errors.length > 0, data: JSON.stringify(body.data ?? null) };
        };
        const page = "first: 5) { edges { node { id owner } } }";
        const out = {};
        out.withdrawalsOf = await ask(`{ withdrawals(owner: "alice", ${page} }`);
        out.depositsOf = await ask(`{ deposits(owner: "alice", ${page} }`);
        out.withdrawalsAll = await ask(`{ withdrawals(${page} }`);
        out.depositsAll = await ask(`{ deposits(${page} }`);
        out.withdrawal = await ask(`{ withdrawal(id: "1") { id owner address amount } }`);
        out.deposit = await ask(`{ deposit(id: "1") { id owner amount } }`);
        out.held = await ask(`{ heldFor(owner: "alice") }`);
        out.requests = await ask(`{ batch(nonce: "0") { requests } }`);
        out.request = await ask(`{ batch(nonce: "0") { payments { request } } }`);
        // What anybody may know: that the vault's deposit 1 was proved here, and the batch as Ethereum sees it.
        out.public = await ask(`{ depositCredited(id: "1") batch(nonce: "0") { status total payments { address amount } } }`);
        out.rest = {};
        for (const path of ["/withdrawals", "/withdrawals?limit=100", "/deposits", "/deposit?id=1", "/batches", "/batches?limit=100"]) out.rest[path] = (await fetch(path, { credentials: "include" })).status;
        return out;
    });
    for (const name of ["withdrawalsOf", "depositsOf", "withdrawalsAll", "depositsAll", "withdrawal", "deposit", "held", "requests", "request"]) {
        expect(got[name].refused && !got[name].data.includes("alice"), `${name} was answered: ${got[name].data.slice(0, 200)}`);
    }
    expect(!got.public.refused && got.public.data.includes('"depositCredited":true') && got.public.data.includes('"payments":[{"address"'), `what is public was not answered: ${got.public.data.slice(0, 200)}`);
    for (const [path, status] of Object.entries(got.rest)) expect(status !== 200, `${path} answers ${status}`);
    return `nine queries refused; REST ${JSON.stringify(got.rest)}`;
});

await step("a deposit: the plugin says the transaction, the page hands it to the Ethereum wallet (played here), nothing else is sent", async () => {
    const summary = await page.evaluate(async () => (await import("/common/common-lib.js")).clientPlugin().call("deposit_request", { amount: "0.01" }));
    await page.fill('#deposit-form [name="amount"]', "0.01");
    await page.click("#deposit-form button");
    await until("#message", "Ethereum deposit sent");
    const sent = await page.evaluate(() => window.sentToEthereum);
    expect(sent.length === 1, `the wallet was asked ${sent.length} times`);
    expect(sent[0].to === summary.to && sent[0].data === summary.data && BigInt(sent[0].value) === 10n ** 16n, `it was asked to send ${JSON.stringify(sent[0])}`);
    expect(sent[0].data.startsWith("0x13765838") && sent[0].data.length === 74, `the data is ${sent[0].data}`);
    expect((await text("#message")).includes("held for you by the bridge"), "the message says where the credit will be");
    return `to ${sent[0].to}, ${BigInt(sent[0].value)} wei, deposit(uint64 ${BigInt("0x" + sent[0].data.slice(10))})`;
});

await step("a withdrawal with nothing held: not asked for, and the page says the two steps (a transaction of two apps cannot be approved in a browser yet)", async () => {
    await page.fill('#withdraw-form [name="address"]', "0x" + "44".repeat(20));
    await page.fill('#withdraw-form [name="amount"]', "0.001");
    await page.click("#withdraw-form button");
    await until("#wallet-step", "Not asked for");
    const said = await text("#wallet-step");
    expect(said.includes("deposit the rest with ethbridge in your wallet"), `it says ${said}`);
    const link = await page.evaluate(() => document.querySelector("#wallet-step a")?.href ?? "");
    expect(link.startsWith(`https://tokens2.${root}`), `the link goes to ${link}`);
    return said.slice(0, 140);
});

await step("a proof: the page says plainly that a browser's host refuses it today, the button asks anyway and shows the host's answer; nothing is fetched", async () => {
    const note = await text("#proof-note");
    expect(note.includes("From this page it is refused today") && note.includes("clpsi"), `the note reads ${note.slice(0, 200)}`);
    // The fixture's deposit proof, as a proof source answers it (the node test published it already: were it sent, the chain would say "already credited").
    const fixture = JSON.parse(fs.readFileSync(path.join(HERE, "../../../../demo/ethbridge/relay-fixture.json"), "utf8")).proofs.deposit;
    const steps = { pending: false, steps: [{ fact: fixture.fact, witness: fixture.witness, block: "11".repeat(32), batch: null, child: null }] };
    requests.length = 0;
    await page.setInputFiles('#proof-form [name="file"]', { name: "deposit-steps.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(steps)) });
    await page.click("#proof-form button");
    await until("#proof-progress", "Not published");
    const said = await text("#proof-progress");
    expect(!/already credited/.test(said), `the transaction reached the chain: ${said}`);
    expect(/evidence|no method|no such/i.test(said), `the refusal does not say it is the host's: ${said}`);
    const own = requests.filter((u) => new URL(u).host === `ethbridge.${root}`);
    expect(own.length === 0, `the page asked its service for ${own.join(" ")}`);
    return said.slice(0, 200);
});

await step("LIVE with no reload and no timer: somebody else's cancelled withdrawal changes what is locked, on this page (the total: not whose it was)", async () => {
    const locked = async () => (await text("#config")).match(/Locked for withdrawals([0-9.]+ ETH)/)?.[1];
    const before = await locked();
    // alice (the node test's user) cancels her queued withdrawal, with the psibase tool. Which request
    // that is, is hers to know and not this page's: the newest requests are tried (the bridge refuses a
    // cancel of one that is not hers or not queued).
    const next = await page.evaluate(async () => {
        const reply = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ state { config { nextRequest } } }" }) });
        return Number((await reply.json()).data.state.config.nextRequest);
    });
    let cancelled = 0;
    for (let id = next - 1; id >= Math.max(1, next - 10) && !cancelled; id--) {
        try {
            push("alice", [{ sender: "alice", service: "ethbridge", method: "cancel", data: { request: id } }]);
            cancelled = id;
        } catch {}
    }
    expect(cancelled > 0, "alice has no queued withdrawal to cancel (run bridge_test.py --keep first)");
    await page.waitForFunction((was) => (document.querySelector("#config")?.textContent ?? "").match(/Locked for withdrawals([0-9.]+ ETH)/)?.[1] !== was, before, { timeout: 30000 });
    return `locked ${before} -> ${await locked()}, by the bridge's public event`;
});

await browser.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
