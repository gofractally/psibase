#!/usr/bin/env node
// What the two wallets ask the node for AFTER they have loaded: while nobody
// touches them, and for one transfer. The old wallet is the Homepage app's
// /tokens page (the `tokens` service has no page of its own); the new one is
// tokens2. Also checks, by querying as the account, what seed-wallet.mjs left.
//
//   node wallet-activity.mjs --seed /tmp/page-load-seed-8563/seed.json [--commit X]
//        [--idle 120] [--wallets old,tokens2] [--verify-only]
//
// It signs in as the seeded account by importing its key file on the sign-in
// page (a virtual passkey is made for the device, as for any imported key),
// then, for each wallet:
//   verify   counts balances, waiting transfers and history entries by query;
//   idle     opens the wallet, waits until it has been quiet for 3 s, and
//            counts HTTP requests and WebSocket frames for --idle seconds;
//   send     sends 1 token to the first counterparty through the page's form,
//            and counts separately what filling in the form caused and what
//            the submission caused (from the click that sends until the page
//            has been quiet for 3 s);
//   tokens2 only: with the History page open in one tab and untouched, a
//            transfer is sent from a second tab of the same account, and what
//            the History tab then asked for is counted.
// Requests are counted from the DevTools protocol of the tab, which sees the
// supervisor's frame too (it is same-site with the page); CORS preflights are
// counted, answers from the browser's cache are not.
// Writes results/<date>-<host>-<commit>-wallet-activity.{md,json}.
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name, fallback) => {
    const i = args.indexOf("--" + name);
    return i < 0 ? fallback : args[i + 1];
};
const flag = (name) => args.includes("--" + name);
const SEED = JSON.parse(fs.readFileSync(opt("seed", "/tmp/page-load-seed-8563/seed.json"), "utf8"));
const target = new URL(opt("target", SEED.target));
const ROOT = target.host;
const HOME_APP = opt("home-app", "network");
const IDLE = Number(opt("idle", 120));
const COMMIT = opt("commit", "unknown");
const OUT = opt("out", path.join(HERE, "results"));
const SHOTS = opt("shots", "/tmp/page-load-activity-shots");
const ONLY = opt("wallets", "old,tokens2").split(",");
const USER = SEED.user;
const OTHER = SEED.counterparties.automatic[0];
fs.mkdirSync(SHOTS, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;
const host = (app) => `${app}.${ROOT}`;

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };
const browser = await chromium.launch({ channel: "chromium", headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
let authenticator = null; // the credentials, carried to each new tab
const shot = (page, name) => page.screenshot({ path: `${SHOTS}/${name}.png`, fullPage: true }).catch(() => {});
const bodyText = async (page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");

// ---------------------------------------------------------------- a watched tab
const describe = (x) => {
    const u = new URL(x.url);
    const svc = u.host.replace(`.${ROOT}`, "");
    if (x.type === "Preflight" || x.method === "OPTIONS") return `preflight ${svc}${u.pathname}`;
    const q = x.post && u.pathname.includes("graphql") ? " " + x.post.replace(/\s+/g, " ").replace(/^\{"query":"(\\n)?\s*/, "").replace(/^(query\s*)?\{\s*/, "").split(/[\s({]/)[0] : "";
    return `${x.method} ${svc}${u.pathname.replace(/\/[0-9a-f]{16,}.*/, "/…")}${q}`;
};
const newTab = async () => {
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    if (authenticator) for (const credential of authenticator) await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    const reqs = [];
    const byId = new Map();
    const frames = [];
    const sockets = new Map();
    let inFlight = 0,
        lastActivity = Date.now();
    await cdp.send("Network.enable");
    cdp.on("Network.requestWillBeSent", (ev) => {
        if (/^(data|blob|about|chrome)/.test(ev.request.url)) return;
        const e = { url: ev.request.url, method: ev.request.method, type: ev.type, t: Date.now(), post: ev.request.postData?.slice(0, 300), from: ev.documentURL ? new URL(ev.documentURL).host.split(".")[0] : "" };
        if (!byId.has(ev.requestId)) inFlight++;
        byId.set(ev.requestId, e);
        reqs.push(e);
        lastActivity = Date.now();
    });
    cdp.on("Network.requestServedFromCache", (ev) => byId.get(ev.requestId) && (byId.get(ev.requestId).cached = true));
    const done = (ev) => {
        const e = byId.get(ev.requestId);
        if (!e || e.end) return;
        e.end = Date.now();
        e.bytes = ev.encodedDataLength ?? 0;
        inFlight--;
        lastActivity = Date.now();
        if (e.method === "POST") cdp.send("Network.getResponseBody", { requestId: ev.requestId }).then((r) => (e.body = r.base64Encoded ? Math.floor((r.body.length * 3) / 4) : Buffer.byteLength(r.body))).catch(() => {});
    };
    cdp.on("Network.loadingFinished", done);
    cdp.on("Network.loadingFailed", done);
    cdp.on("Network.webSocketCreated", (ev) => sockets.set(ev.requestId, ev.url));
    const frame = (dir) => (ev) => {
        frames.push({ t: Date.now(), dir, socket: (sockets.get(ev.requestId) ?? "?").replace(`.${ROOT}`, ""), bytes: ev.response.opcode === 2 ? Math.floor((ev.response.payloadData.length * 3) / 4) : ev.response.payloadData.length, kind: ev.response.opcode === 2 ? ["subscribed", "events", "reset"][Buffer.from(ev.response.payloadData, "base64")[0]] ?? "binary" : "text" });
        lastActivity = Date.now();
    };
    cdp.on("Network.webSocketFrameSent", frame("out"));
    cdp.on("Network.webSocketFrameReceived", frame("in"));
    const tab = {
        page,
        cdp,
        authenticatorId,
        /** Waits until nothing has started, finished or been framed for `ms`. */
        quiet: async (ms = 3000, cap = 60000) => {
            const from = Date.now();
            while (Date.now() - from < cap) {
                if (inFlight <= 0 && Date.now() - lastActivity >= ms) return true;
                await sleep(50);
            }
            return false;
        },
        mark: () => ({ r: reqs.length, f: frames.length, t: Date.now() }),
        /** What happened since a mark: requests by what they were, and frames. */
        since: (m) => {
            const rs = reqs.slice(m.r).filter((x) => !x.cached);
            const fs_ = frames.slice(m.f);
            const by = {};
            for (const x of rs) by[describe(x)] = (by[describe(x)] || 0) + 1;
            const fby = {};
            for (const f of fs_) fby[`${f.socket} ${f.dir} ${f.kind}`] = (fby[`${f.socket} ${f.dir} ${f.kind}`] || 0) + 1;
            return {
                seconds: +((Date.now() - m.t) / 1000).toFixed(1),
                http: rs.length,
                preflights: rs.filter((x) => x.type === "Preflight" || x.method === "OPTIONS").length,
                httpKB: +(rs.reduce((a, x) => a + (x.bytes || 0), 0) / 1024).toFixed(1),
                answerBytes: rs.reduce((a, x) => a + (x.body || 0), 0),
                byRequest: Object.fromEntries(Object.entries(by).sort((a, b) => b[1] - a[1])),
                largestAnswers: rs.filter((x) => x.body).sort((a, b) => b.body - a.body).slice(0, 3).map((x) => `${describe(x)}: ${x.body} B`),
                wsFramesIn: fs_.filter((f) => f.dir === "in").length,
                wsFramesOut: fs_.filter((f) => f.dir === "out").length,
                wsBytesIn: fs_.filter((f) => f.dir === "in").reduce((a, f) => a + f.bytes, 0),
                byFrame: fby,
                socketsOpen: [...new Set(sockets.values())].map((u) => u.replace(`.${ROOT}`, "")),
            };
        },
    };
    return tab;
};

// ---------------------------------------------------------------- sign in by key file
const signIn = async (apps) => {
    const tab = await newTab();
    const { page } = tab;
    await page.goto(`https://${host(HOME_APP)}/`);
    await page.waitForSelector("#start-name", { state: "visible", timeout: T });
    await page.fill("#start-name", USER);
    await page.click("#btn-create");
    await page.waitForSelector('#below button:has-text("Sign in with a key file")', { timeout: T });
    await page.click('#below button:has-text("Sign in with a key file")');
    await page.waitForSelector("#import-key", { timeout: 90000 });
    if (!(await page.inputValue("#import-name"))) await page.fill("#import-name", USER);
    await page.fill("#import-key", fs.readFileSync(SEED.keyFile, "utf8"));
    await page.click("#import-go");
    await page.waitForURL((u) => u.host === host(HOME_APP), { timeout: 120000 });
    await page.waitForLoadState("networkidle").catch(() => {});
    for (const app of apps) {
        await page.goto(`https://supervisor.${ROOT}/sign-in.html?app=${app}&path=/`);
        await page.waitForSelector(`text=Continue as ${USER}`, { timeout: T });
        await page.click(`text=Continue as ${USER}`);
        await page.waitForURL((u) => u.host === host(app), { timeout: T });
        await page.waitForLoadState("networkidle").catch(() => {});
    }
    authenticator = (await tab.cdp.send("WebAuthn.getCredentials", { authenticatorId: tab.authenticatorId })).credentials;
    return tab;
};

/** A GraphQL query from a page of the app's own origin (its session cookie goes with it). */
const ask = (page, query) =>
    page.evaluate(async (query) => {
        const r = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
        const text = await r.text();
        try {
            return { bytes: text.length, ...JSON.parse(text) };
        } catch {
            return { bytes: text.length, errors: [{ message: `${r.status}: ${text.slice(0, 200)}` }] };
        }
    }, query);

// ---------------------------------------------------------------- verify the data set
const verify = {
    tokens2: async (page) => {
        await page.goto(`https://${host("tokens2")}/`);
        // The account's lists as the token service answers them: a page of
        // each (at most 100 rows), and whether there is more behind it.
        // No list has a count; one that says there is more is reported
        // with a "+".
        const list = (name, fields) => `${name}(user: "${USER}", first: 100) { edges { node { ${fields} } } pageInfo { hasNextPage } }`;
        // Two lists (gofractally/psibase#2404): `mine`, the rows the account
        // is the beneficiary of (its own balances: itself the trustee, kind
        // 0; what waits for it: kind 1), and `heldByMe`, the rows it is the
        // trustee of for somebody else (what it sent that waits: kind 1).
        const w = await ask(page, `{ ${list("mine", "tokenId trustee beneficiary kind amount terms token { precision }")} ${list("heldByMe", "tokenId trustee beneficiary kind amount")} }`);
        if (w.errors) return { error: w.errors[0].message };
        const rows = (name) => w.data[name].edges.map((edge) => edge.node);
        const count = (name, rowsOfIt) => `${rowsOfIt.length}${w.data[name].pageInfo.hasNextPage ? "+" : ""}`;
        const balances = rows("mine").filter((r) => r.kind === 0 && r.trustee === USER);
        const WAITS = 1; // the kind of a transfer that waits
        const out = {
            balances: count("mine", balances),
            precisions: balances.map((r) => r.token.precision).sort((a, b) => a - b),
            waitingForAccount: count("mine", rows("mine").filter((r) => r.kind === WAITS)),
            awaitingOthers: count("heldByMe", rows("heldByMe").filter((r) => r.kind === WAITS)),
            // Per token: the tokens the account accepts without being asked (bit 4 of its own balance's terms, and not 16, which rejects).
            autoAccept: balances.filter((r) => (r.terms & 20) === 4).map((r) => `#${r.tokenId}`).join(", ") || "none",
            history: { entries: 0, byKind: {}, counterparties: new Set(), tokens: new Set(), firstPageBytes: 0 },
        };
        let before = "";
        for (let pageNo = 0; pageNo < 200; pageNo++) {
            // One entry is one movement: from the address `a` holds for `b` (kind `fromKind`) to the one `c` holds for `d` (`toKind`).
            const h = await ask(page, `{ history(user: "${USER}", last: 100${before ? `, before: "${before}"` : ""}) { edges { cursor node { tokenId a b c d fromKind toKind amount } } pageInfo { hasPreviousPage } } }`);
            if (h.errors) return { ...out, error: h.errors[0].message };
            const edges = h.data.history.edges;
            for (const { node } of edges) {
                out.history.entries++;
                // Kinds: 0 a balance, 1 a transfer that waits, 2 unissued (a mint leaves it), 3 retired (a burn arrives there), 16 up a trustee's.
                const left = node.a === USER || node.b === USER;
                const came = node.c === USER || node.d === USER;
                const dir = left && came ? "between the account's addresses" : left ? "left the account's" : came ? "came to the account's" : "other";
                const k = `kind ${node.fromKind} to kind ${node.toKind}, ${dir}`;
                out.history.byKind[k] = (out.history.byKind[k] || 0) + 1;
                for (const who of [node.a, node.b, node.c, node.d]) if (who && who !== USER) out.history.counterparties.add(who);
                out.history.tokens.add(node.tokenId);
            }
            if (!h.data.history.pageInfo.hasPreviousPage || !edges.length) break;
            // newest first is asked with `last`; the oldest edge of the page is where the next one ends
            before = edges.map((e) => e.cursor).sort((a, b) => Number(a) - Number(b))[0];
        }
        const first = await ask(page, `query { history(user: "${USER}", last: 25) { edges { cursor node { block { blockTime } tokenId a b c d fromKind toKind fromTag toTag amount flags memo by } } pageInfo { hasPreviousPage } } headBlock }`);
        out.history.firstPageBytes = first.bytes;
        out.history.counterparties = out.history.counterparties.size;
        out.history.tokens = out.history.tokens.size;
        return out;
    },
    old: async (page) => {
        // The `tokens` service answers on its own subdomain (it has no page there, but the query endpoint is the same).
        await page.goto(`https://${host("tokens")}/`);
        const b = await ask(page, `{ userBalances(user: "${USER}") { nodes { tokenId balance precision } } userPending(user: "${USER}") { nodes { sharedBal { creditor debitor balance } } } userSettings(user: "${USER}") { settings { autoDebit } } }`);
        if (b.errors) return { error: b.errors[0].message };
        const out = { balances: b.data.userBalances.nodes.length, precisions: b.data.userBalances.nodes.map((t) => t.precision).sort((x, y) => x - y), waitingForAccount: b.data.userPending.nodes.filter((p) => p.sharedBal.debitor === USER).length, awaitingOthers: b.data.userPending.nodes.filter((p) => p.sharedBal.creditor === USER).length, autoAccept: b.data.userSettings.settings.autoDebit, history: { entries: 0, byKind: {}, counterparties: new Set(), tokens: 0, perToken: {}, asThePageAsks: {} } };
        for (const t of b.data.userBalances.nodes) {
            // what the page asks (no paging arguments), and everything there is
            const page1 = await ask(page, `{ balChanges(tokenId: ${t.tokenId}, account: "${USER}") { nodes { tokenId account counterParty action amount memo } } }`);
            out.history.asThePageAsks[t.tokenId] = page1.errors ? page1.errors[0].message : `${page1.data.balChanges.nodes.length} rows, ${page1.bytes} B`;
            let after = "",
                n = 0;
            for (let pageNo = 0; pageNo < 100; pageNo++) {
                const h = await ask(page, `{ balChanges(tokenId: ${t.tokenId}, account: "${USER}", first: 100${after ? `, after: "${after}"` : ""}) { edges { cursor node { counterParty action } } pageInfo { hasNextPage endCursor } } }`);
                if (h.errors) { out.history.pagingError = h.errors[0].message; break; }
                for (const { node } of h.data.balChanges.edges) {
                    n++;
                    out.history.byKind[node.action] = (out.history.byKind[node.action] || 0) + 1;
                    if (node.counterParty !== USER) out.history.counterparties.add(node.counterParty);
                }
                if (!h.data.balChanges.pageInfo.hasNextPage) break;
                after = h.data.balChanges.pageInfo.endCursor;
            }
            out.history.perToken[t.tokenId] = n;
            out.history.entries += n;
            if (n) out.history.tokens++;
        }
        out.history.counterparties = out.history.counterparties.size;
        return out;
    },
};

// ---------------------------------------------------------------- the two wallets
const WALLET = {
    old: {
        title: "old wallet (network.<root>/tokens)",
        url: `https://${host(HOME_APP)}/tokens`,
        ready: (page) => page.waitForFunction(() => /Counterparty|No activity yet/.test(document.body.textContent) && !/Loading wallet/.test(document.body.textContent), null, { timeout: T }),
        // fills in the send form for 1 token to `to`; returns the click that sends
        fill: async (page, to) => {
            await page.getByRole("combobox").filter({ hasText: /Account|Select account/ }).first().click();
            await page.getByPlaceholder("Search account...").fill(to);
            await sleep(1500);
            await page.getByRole("option").filter({ hasText: to }).first().click({ timeout: 5000 }).catch(async () => page.keyboard.press("Enter"));
            await page.getByPlaceholder(/^e\.g\./).first().fill("1");
            await page.getByRole("button", { name: "Send", exact: true }).click();
            await page.getByRole("alertdialog").waitFor({ timeout: 15000 });
            return () => page.getByRole("alertdialog").getByRole("button", { name: /Confirm transfer/ }).click();
        },
        sent: (page) => page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T }),
    },
    tokens2: {
        title: "tokens2 wallet (tokens2.<root>/)",
        url: `https://${host("tokens2")}/`,
        ready: (page) => page.waitForFunction(() => /Your tokens[\s\S]*?Token #\d+/.test(document.querySelector("main")?.textContent ?? ""), null, { timeout: T }),
        fill: async (page, to) => {
            await page.locator('[data-sidebar="sidebar"]').getByRole("link", { name: "Send", exact: true }).click();
            await page.locator("#send-to").waitFor({ timeout: T });
            if (!/Token #/.test(await page.locator("#send-token").innerText())) {
                await page.locator("#send-token").click();
                await page.getByRole("option", { name: /Token #/ }).first().click();
            }
            await page.fill("#send-to", to);
            await page.fill("#send-amount", "1");
            await page.fill("#send-memo", "page-load activity");
            return () => page.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        },
        sent: (page) => page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T }),
    },
};

const meta = { target: target.origin, commit: COMMIT, date: new Date().toISOString(), account: USER, sentTo: OTHER, idleSeconds: IDLE, machine: `${os.cpus()[0]?.model}, ${os.cpus().length} cores`, loadAverage1m: +os.loadavg()[0].toFixed(2), browser: "Chromium " + browser.version() };
const result = { meta, seed: SEED.services, verified: {}, wallets: {} };
const first = await signIn(["tokens", "tokens2"]);
console.error(`signed in as ${USER} by key file`);
for (const [name, fn] of Object.entries(verify)) {
    result.verified[name] = await fn(first.page).catch((e) => ({ error: e.message.split("\n")[0] }));
    console.error(`verified ${name}: ${JSON.stringify(result.verified[name])}`);
}
await first.page.close();

if (!flag("verify-only"))
    for (const name of ONLY) {
        const W = WALLET[name];
        const tab = await newTab();
        const { page } = tab;
        const out = (result.wallets[name] = { title: W.title });
        try {
            await page.goto(W.url);
            await W.ready(page);
            out.quietBeforeIdle = await tab.quiet(3000, 30000); // false: the page never stops asking (it polls)
            let m = tab.mark();
            await sleep(IDLE * 1000);
            out.idle = tab.since(m);
            out.idle.httpPerMinute = +((out.idle.http * 60) / out.idle.seconds).toFixed(1);
            out.idle.wsFramesPerMinute = +(((out.idle.wsFramesIn + out.idle.wsFramesOut) * 60) / out.idle.seconds).toFixed(1);
            console.error(`${name} idle ${out.idle.seconds}s: ${out.idle.http} HTTP (${out.idle.httpPerMinute}/min), ws in ${out.idle.wsFramesIn} out ${out.idle.wsFramesOut}; ${JSON.stringify(out.idle.byRequest).slice(0, 600)}`);

            m = tab.mark();
            const submit = await W.fill(page, OTHER);
            await sleep(1500);
            out.fillingTheForm = tab.since(m);
            await shot(page, `${name}-form`);
            m = tab.mark();
            await submit();
            await W.sent(page);
            out.sentAfterMs = Date.now() - m.t;
            const settled = await tab.quiet(3000, 20000);
            out.send = tab.since(m);
            out.send.settled = settled;
            await shot(page, `${name}-sent`);
            console.error(`${name} send: toast after ${out.sentAfterMs} ms; ${out.send.http} HTTP in ${out.send.seconds}s (settled ${settled}), ws in ${out.send.wsFramesIn} out ${out.send.wsFramesOut}; ${JSON.stringify(out.send.byRequest).slice(0, 900)}; frames ${JSON.stringify(out.send.byFrame)}`);
            console.error(`${name} filling the form: ${out.fillingTheForm.http} HTTP; ${JSON.stringify(out.fillingTheForm.byRequest).slice(0, 500)}`);

            if (name === "tokens2") {
                // History open and untouched in this tab; the transfer is made from a second tab.
                await page.locator('[data-sidebar="sidebar"]').getByRole("link", { name: "History", exact: true }).click();
                await page.locator("main ul.divide-y > li").first().waitFor({ timeout: T });
                await tab.quiet(3000, 30000);
                const rows0 = await page.locator("main ul.divide-y > li").count();
                const sender = await newTab();
                await sender.page.goto(W.url);
                await W.ready(sender.page);
                const go = await W.fill(sender.page, OTHER);
                await tab.quiet(3000, 30000);
                m = tab.mark();
                await go();
                await W.sent(sender.page);
                await page.waitForFunction(([sel, n]) => document.querySelectorAll(sel).length > n, ["main ul.divide-y > li", rows0], { timeout: 30000 }).catch(() => {});
                out.historyRowAfterMs = Date.now() - m.t;
                await tab.quiet(3000, 20000);
                out.arrivalOnOpenHistory = { rowsBefore: rows0, rowsAfter: await page.locator("main ul.divide-y > li").count(), ...tab.since(m) };
                console.error(`tokens2 open History, a transfer made in another tab: rows ${rows0} -> ${out.arrivalOnOpenHistory.rowsAfter} after ${out.historyRowAfterMs} ms; ${out.arrivalOnOpenHistory.http} HTTP ${JSON.stringify(out.arrivalOnOpenHistory.byRequest)}; frames ${JSON.stringify(out.arrivalOnOpenHistory.byFrame)}`);
                await sender.page.close();
            }
        } catch (e) {
            out.error = e.message.split("\n")[0];
            await shot(page, `${name}-error`);
            console.error(`${name}: FAILED ${out.error}; page says: ${(await bodyText(page)).slice(0, 400)}`);
        }
        await page.close();
    }
await browser.close();

// ---------------------------------------------------------------- report
const list = (o) => Object.entries(o ?? {}).map(([k, v]) => `${v}× ${k}`).join("; ") || "none";
let md = `# Wallet activity after load: ${meta.target}\n\n- commit \`${COMMIT}\`; ${meta.date}; ${meta.machine}; 1-minute load average ${meta.loadAverage1m}; ${meta.browser}, headless\n- account \`${USER}\` (signed in by importing its key file); transfers go to \`${OTHER}\`\n\n## The data set, as queried\n\n| | tokens held | precisions | waiting for the account | awaiting others | history entries | by kind | counterparties | auto-accept |\n|---|---|---|---|---|---|---|---|---|\n`;
for (const [name, v] of Object.entries(result.verified))
    md += v.error && !v.history ? `| ${name} | could not be queried: ${v.error} | | | | | | | |\n` : `| ${name} | ${v.balances} | ${v.precisions.join(", ")} | ${v.waitingForAccount} | ${v.awaitingOthers} | ${v.history.entries}${v.error ? ` (stopped: ${v.error})` : ""}${v.history.pagingError ? ` (paging: ${v.history.pagingError})` : ""} | ${list(v.history.byKind)} | ${v.history.counterparties} | ${v.autoAccept} |\n`;
if (result.verified.old?.history?.asThePageAsks) md += `\nOld wallet, the activity query as the page sends it (no paging), per token: ${Object.entries(result.verified.old.history.asThePageAsks).map(([k, v]) => `#${k}: ${v}`).join("; ")}. All entries per token: ${JSON.stringify(result.verified.old.history.perToken)}.\n`;
if (result.verified.tokens2?.history) md += `\ntokens2, the first history page as the plugin asks it (last: 25): ${result.verified.tokens2.history.firstPageBytes} B.\n`;
if (Object.keys(result.wallets).length) {
    md += `\n## Idle (${IDLE} s, nobody touching the page)\n\n| Wallet | HTTP requests | per minute | of them preflights | WebSocket frames in / out | per minute | what |\n|---|---|---|---|---|---|---|\n`;
    for (const w of Object.values(result.wallets)) if (w.idle) md += `| ${w.title} | ${w.idle.http} | ${w.idle.httpPerMinute} | ${w.idle.preflights} | ${w.idle.wsFramesIn} / ${w.idle.wsFramesOut} | ${w.idle.wsFramesPerMinute} | ${list(w.idle.byRequest)}; frames: ${list(w.idle.byFrame)}; sockets: ${w.idle.socketsOpen.join(", ") || "none"} |\n`;
    md += `\n## One transfer of 1 token\n\n"submit" is from the click that sends until the page had been quiet for 3 s (or 20 s had passed: "not settled" means the page was still asking, i.e. it polls).\n\n| Wallet | step | seconds | HTTP requests | of them preflights | WebSocket frames in / out | what |\n|---|---|---|---|---|---|---|\n`;
    for (const w of Object.values(result.wallets)) {
        if (w.error) md += `| ${w.title} | FAILED | | | | | ${w.error} |\n`;
        if (w.fillingTheForm) md += `| ${w.title} | filling the form | ${w.fillingTheForm.seconds} | ${w.fillingTheForm.http} | ${w.fillingTheForm.preflights} | ${w.fillingTheForm.wsFramesIn} / ${w.fillingTheForm.wsFramesOut} | ${list(w.fillingTheForm.byRequest)} |\n`;
        if (w.send) md += `| ${w.title} | submit (toast after ${w.sentAfterMs} ms${w.send.settled ? "" : "; not settled"}) | ${w.send.seconds} | ${w.send.http} | ${w.send.preflights} | ${w.send.wsFramesIn} / ${w.send.wsFramesOut} | ${list(w.send.byRequest)}; frames: ${list(w.send.byFrame)}; largest answers: ${w.send.largestAnswers.join(", ")} |\n`;
        if (w.arrivalOnOpenHistory) md += `| ${w.title} | History open and untouched; a transfer made in a second tab of the same account (rows ${w.arrivalOnOpenHistory.rowsBefore} → ${w.arrivalOnOpenHistory.rowsAfter}, new row after ${w.historyRowAfterMs} ms) | ${w.arrivalOnOpenHistory.seconds} | ${w.arrivalOnOpenHistory.http} | ${w.arrivalOnOpenHistory.preflights} | ${w.arrivalOnOpenHistory.wsFramesIn} / ${w.arrivalOnOpenHistory.wsFramesOut} | ${list(w.arrivalOnOpenHistory.byRequest)}; frames: ${list(w.arrivalOnOpenHistory.byFrame)}; largest answers: ${w.arrivalOnOpenHistory.largestAnswers.join(", ")} |\n`;
    }
}
fs.mkdirSync(OUT, { recursive: true });
const stamp = `${meta.date.slice(0, 10)}-${target.hostname.replace(/[^a-z0-9]+/gi, "-")}-${COMMIT}-wallet-activity${opt("tag", "") ? "-" + opt("tag") : ""}`;
fs.writeFileSync(path.join(OUT, stamp + ".json"), JSON.stringify(result, null, 1));
fs.writeFileSync(path.join(OUT, stamp + ".md"), md);
console.log(md);
console.error(`written: ${path.join(OUT, stamp)}.{md,json}`);
