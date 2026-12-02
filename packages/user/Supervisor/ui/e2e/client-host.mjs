// The host of client plugins (src/host/), end to end in Chromium with a
// virtual passkey against a running node: a page calls its own app's
// `/client-plugin.wasm` through `supervisor.wasm` in the supervisor's frame.
//
// The pages are HARNESS PAGES: blank documents this script serves, by
// answering the browser's request, at a path of an app's origin. They load
// the node's `/common/common-lib.js` and use `clientPlugin()`, as any page
// does. So the chain needs: the Supervisor package built with host/ and
// `supervisor.wasm` in it, common-lib with client-plugin.ts, and
// `/client-plugin.wasm` on the sites of tokens2 and symbol.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node client-host.mjs [port] [name]
//
// Every step asserts what it says and prints PASS or FAIL.
import fs from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const port = process.argv[2] ?? "8573";
const A = process.argv[3] ?? `host${rand()}`;
const root = `psibase.localhost:${port}`;
const here = path.dirname(new URL(import.meta.url).pathname);
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
// A harness document does not come from the node, and Chrome will not let
// such a page embed a frame from a loopback address unless its
// local-network check is off. A page the node serves needs no such flag.
const browser = await chromium.launch({
    executablePath: exe,
    headless: true,
    args: ["--disable-features=LocalNetworkAccessChecks"],
});
const context = await browser.newContext({ viewport: { width: 1100, height: 800 } });
const page = await context.newPage();
const log = [];
const requests = [];
const watch = (p) => {
    p.on("console", (m) => log.push(`[${m.type()}] ${m.text().slice(0, 300)}`));
    p.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    p.on("request", (r) => requests.push(r.url()));
};
watch(page);
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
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

const HARNESS_PATH = "/__client-host-harness.html";
const HARNESS = `<!doctype html><meta charset="utf-8"><title>client host harness</title>
<body><script type="module">
import * as lib from "/common/common-lib.js";
const plugin = lib.clientPlugin();
window.states = [];
window.events = [];
plugin.onState((s) => window.states.push(s));
for (const name of ["synced", "stale", "balance_changed"])
    plugin.on(name, (args) => window.events.push({ name, args }));
window.plugin = plugin;
window.page1 = { page: { first: 20, after: null, last: null, before: null } };
window.live = () => new Promise((resolve) => {
    const stop = plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } });
});
window.ready = true;
</script>`;
await context.route(`**${HARNESS_PATH}`, (route) => route.fulfill({ status: 200, contentType: "text/html", body: HARNESS }));

let failed = 0;
const step = async (label, fn) => {
    try {
        const note = await fn();
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 500)}`);
        for (const l of log.slice(-12)) console.log("     " + l);
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const harness = async (app, p = page) => {
    await p.goto(`https://${app}.${root}${HARNESS_PATH}`);
    await p.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
};
const legacyPluginRequests = () => requests.filter((u) => /\/plugin\.wasm|\/[a-z-]+\.wasm/.test(u) && !/client-plugin\.wasm|supervisor\.wasm/.test(u));

await step(`${A}: an account made in the browser with a passkey`, async () => {
    await page.goto(`https://tokens2.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    await page.fill("#start-name", A);
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: 60000 });
    await page.click("#acct-providers button >> nth=0");
    const provider = await page.waitForSelector("#login", { timeout: 4000 }).catch(() => null);
    if (provider) {
        await page.fill("#login", A);
        await page.click("#approve");
    }
    await page.waitForURL((u) => u.host === `tokens2.${root}` && u.pathname === "/", { timeout: 60000 });
    await page.waitForTimeout(1500);
});

const frameList = (p = page) => p.evaluate(() => [...document.querySelectorAll("iframe")].map((f) => `${f.id} ${new URL(f.src).pathname}`));
// The legacy supervisor's own bundle (its startup, its plugin loader).
const legacyBundleRequests = () => requests.filter((u) => /\/assets\/(main|supervisor|legacy-start)-/.test(u));

await step("a page that only uses clientPlugin() gets the HOST-ONLY frame: live as the user with none of the legacy supervisor loaded (the token is read directly from the key store's record)", async () => {
    requests.length = 0;
    await harness("tokens2");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
    const frames = await frameList();
    expect(frames.length === 1 && frames[0] === "iframe-client-host /host.html", `the frames are ${JSON.stringify(frames)}`);
    expect(legacyBundleRequests().length === 0, `the legacy supervisor was loaded: ${legacyBundleRequests().join(" ")}`);
    expect(legacyPluginRequests().length === 0, `legacy plugin files were fetched: ${legacyPluginRequests().slice(0, 3).join(" ")}`);
    expect(!log.some((l) => /read the legacy way/.test(l)), `the direct reader had no answer: ${log.find((l) => /read the legacy way/.test(l))}`);
    return `${requests.length} requests by the page and its frame, 0 of the legacy supervisor's`;
});

await step("a page of tokens2 reaches its client plugin: the state is live, as the user", async () => {
    await harness("tokens2");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live", `the state is ${JSON.stringify(state)}`);
    expect(state.user === A && state.service === "tokens2", `it is ${state.user} at ${state.service}`);
    expect(state.session > 0, "no session number");
    return `session ${state.session}`;
});

await step("balances: 100.0000 PSI, read at a block, from the plugin", async () => {
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const psi = got.edges.find((e) => e.node.token.id === 1)?.node;
    expect(psi?.amount === "100.0000", `PSI is ${psi?.amount}`);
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

await step("send 1.5 PSI: the command resolves when applied; the balance changes by the block's event", async () => {
    await page.evaluate(() => (window.events.length = 0));
    const receipt = await page.evaluate(() =>
        window.plugin.call("send", { token: 1, to: "prod", amount: "1.5000", memo: "from the browser host", require_ack: false }),
    );
    expect(receipt && typeof receipt === "object", `the receipt is ${JSON.stringify(receipt)}`);
    await page.waitForFunction(
        () => window.events.some((e) => e.name === "balance_changed" && e.args.balance.token.id === 1 && e.args.balance.amount === "98.5000"),
        null,
        { timeout: 20000 },
    );
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    const psi = got.edges.find((e) => e.node.token.id === 1)?.node;
    expect(psi?.amount === "98.5000", `PSI is ${psi?.amount}`);
});

await step("that first transaction, and only it, loaded the legacy path into the host-only frame (the key store signs)", async () => {
    expect(legacyBundleRequests().some((u) => /legacy-start-/.test(u)), "the legacy supervisor was not loaded, yet a transaction was signed");
    const files = requests.filter((u) => new URL(u).host.startsWith("supervisor.") || /\.wasm/.test(u)).length;
    const before = requests.length;
    // One the chain refuses: it is signed and sent all the same, and nothing changes.
    const second = await page.evaluate(() => window.plugin.attempt("send", { token: 1, to: "prod", amount: "100000.0000", memo: "", require_ack: false }));
    expect(!second.ok, "a send of more than the balance was applied");
    const after = requests.slice(before).filter((u) => /\/assets\/|\.wasm/.test(u));
    expect(after.length === 0, `a later transaction fetched files again: ${after.slice(0, 3).join(" ")}`);
    return `${files} supervisor and plugin files so far; the next transaction fetched none`;
});

await step("a send the chain refuses rejects with the reason, and nothing changes", async () => {
    const r = await page.evaluate(async () => {
        const a = await window.plugin.attempt("send", { token: 1, to: "prod", amount: "100000.0000", memo: "", require_ack: false });
        return a.ok ? "ok" : `${a.error.source}: ${a.error.message}`;
    });
    expect(r !== "ok", "it was applied");
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.find((e) => e.node.token.id === 1)?.node.amount === "98.5000", "the balance moved");
    return r.slice(0, 120);
});

await step("loaded again, the page is live as the user and answered (the token is read from the key store each start: nothing of it is at rest)", async () => {
    requests.length = 0;
    await harness("tokens2");
    const state = await page.evaluate(() => window.live());
    expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
    await page.evaluate(() => window.plugin.call("balances", window.page1));
    const atRest = await page.frames().find((f) => f.url().startsWith(`https://supervisor.${root}`))?.evaluate(() =>
        Object.keys(window.localStorage).filter((k) => k.includes("client-host")),
    );
    expect(atRest && atRest.length === 0, `the supervisor's localStorage holds ${atRest}`);
    return `${requests.length} requests in all, ${legacyPluginRequests().length} of them legacy plugin files`;
});

await step("a second tab of the same user is served by the SAME host: one session, and an event of the plugin reaches both", async () => {
    const other = await context.newPage();
    watch(other);
    requests.length = 0;
    await harness("tokens2", other);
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

await step("clearHostState(), as sign-out will call it, while a tab's host holds the tables open: it resolves at once with the database gone, and the host goes on", async () => {
    // The function itself (src/host/storage-keys.ts, which imports nothing),
    // run in a page of the supervisor's origin in a second tab. A host that
    // did not close its connection when told would hold the deletion up.
    const source = fs.readFileSync(path.join(here, "../src/host/storage-keys.ts"), "utf8");
    const script = `${stripTypeScriptTypes(source)}\nwindow.clearHostState = clearHostState; window.ready = true;`;
    await context.route(`https://supervisor.${root}/__clear-host-state.html`, (route) =>
        route.fulfill({ status: 200, contentType: "text/html", body: '<!doctype html><script type="module" src="/__clear-host-state.js"></script>' }),
    );
    await context.route(`https://supervisor.${root}/__clear-host-state.js`, (route) =>
        route.fulfill({ status: 200, contentType: "text/javascript", body: script }),
    );
    // The plugin keeps a row on the device first, so there is something to remove.
    await page.evaluate(() => window.plugin.call("watch", { token: 1, on: true }));
    const other = await context.newPage();
    await other.goto(`https://supervisor.${root}/__clear-host-state.html`);
    await other.waitForFunction(() => window.ready === true, null, { timeout: 20000 });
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
    const took = await other.evaluate(async () => {
        const began = performance.now();
        await window.clearHostState();
        return Math.round(performance.now() - began);
    });
    const left = await other.evaluate(async () => (await indexedDB.databases()).map((d) => d.name));
    await other.close();
    expect(took < 1500, `it took ${took} ms: the deletion was held up`);
    expect(!left.includes("psibase-client-plugin-tables"), "the database is still there");
    // The plugin's persistent tables are written and read again afterwards.
    await page.evaluate(() => window.plugin.call("watch", { token: 1, on: true }));
    const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
    expect(got.edges.length > 0, "the plugin no longer answers");
    return `${rowsBefore} row(s) removed, database deleted, in ${took} ms`;
});

await step("a page of another app reaches that app's plugin, not tokens2's", async () => {
    await harness("symbol");
    const state = await page.evaluate(() => window.live());
    expect(state.service === "symbol", `it is at ${state.service}`);
    const r = await page.evaluate(async () => {
        const a = await window.plugin.attempt("balances", window.page1);
        return a.ok ? "ok" : `${a.error.source}/${a.error.code}`;
    });
    expect(r !== "ok", "symbol's page was answered tokens2's balances");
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
});

await step("a supervisor with no host-only frame (host.html is not there): the page uses the legacy frame and is answered", async () => {
    const url = `https://supervisor.${root}/host.html`;
    await context.route(url, (route) => route.fulfill({ status: 404, contentType: "text/plain", body: "not found" }));
    try {
        await harness("tokens2");
        const state = await page.evaluate(() => window.live());
        expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
        const frames = await frameList();
        expect(frames.length === 1 && frames[0] === "iframe-supervisor /", `the frames are ${JSON.stringify(frames)}`);
        const got = await page.evaluate(() => window.plugin.call("balances", window.page1));
        expect(got.edges.length > 0, "no balances");
    } finally {
        await context.unroute(url);
    }
});

await step("a host-only frame that speaks other messages: the same, at once", async () => {
    const url = `https://supervisor.${root}/host.html`;
    await context.route(url, (route) =>
        route.fulfill({ status: 200, contentType: "text/html", body: '<!doctype html><script>parent.postMessage({ type: "CLIENT_HOST_READY", protocol: 99 }, "*")</script>' }),
    );
    try {
        const began = Date.now();
        await harness("tokens2");
        const state = await page.evaluate(() => window.live());
        expect(state.status === "live" && state.user === A, `the state is ${JSON.stringify(state)}`);
        const frames = await frameList();
        expect(frames.length === 1 && frames[0] === "iframe-supervisor /", `the frames are ${JSON.stringify(frames)}`);
        return `live in ${Date.now() - began} ms`;
    } finally {
        await context.unroute(url);
    }
});

await step("the wallet's own page (the legacy path) still shows the balance", async () => {
    await page.goto(`https://tokens2.${root}/`);
    await page.waitForFunction(() => /98\.[05]/.test(document.body.innerText), null, { timeout: 60000 });
});

console.log(failed ? `${failed} FAILED` : "all passed");
await browser.close();
process.exit(failed ? 1 : 0);
