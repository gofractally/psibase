// relay-call.mjs: A CALL AND A DATA CHANNEL THROUGH A TURN RELAY, in a headless Chromium with a fake camera and
// microphone, through the Home dock, against the scratch chain.
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/relay-call.mjs
//
// THE RELAY IS ONE OF THIS MACHINE (coturn on 127.0.0.1:3578, relayed ports 49260-49299, run for these walks:
// ~/agents/app/forum-build/chat/relay/). No server outside this machine is named or contacted. Chromium is given
// --allow-loopback-in-peer-connection, without which it gathers nothing on the loopback.
//
// Two NEW accounts. EACH adds the relay as ITS OWN server in Home > Settings > Connections, through the screen,
// and turns "Relay only" on. Then: the data channel comes up relayed and carries a message with no transaction;
// a video call connects relay to relay, verified, and its screen says whose relay; the relay's own log and the
// candidates' ports say the bytes went through it; with relay only on and no relay the call is not attempted;
// with relay only off the same list gives a direct call.
//
// How the walk reads what the page does not show (the browser's own RTCPeerConnection objects, kept by a script of
// the walk's): as calls.mjs says at its top; the helpers below are that walk's.
//
// WHAT THIS DOES NOT SHOW: two networks or a NAT (both ends and the relay are one machine), a host's relay (not
// live), a credential refreshed during a call, TURN over TLS, another browser, a phone.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

import { launch, newDevice, signUp, signIn, openApp, appFrame, fund, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/relay-call";
fs.mkdirSync(SHOTS, { recursive: true });
const UPTO = Number(process.env.UPTO ?? 99);
/** FROM=5: the steps before part 5 are left out (after the set-up), to look at one part alone. */
const FROM = Number(process.env.FROM ?? 0);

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
    d.did = [];
    d.context.on("response", async (r) => {
        if (!new URL(r.url()).pathname.endsWith("/push_transaction")) return;
        const text = await r.text().catch(() => "");
        let reply = null;
        try {
            reply = JSON.parse(text);
        } catch {
            // (not JSON: said as it is)
        }
        const actions = (reply?.trace?.actionTraces?.[0]?.innerTraces ?? []).map((t) => t?.inner?.ActionTrace?.action).filter((a) => a && a.service !== "transact").map((a) => `${a.service}.${a.method}`);
        const own = actions.filter((a) => !/^(db|accounts|vserver|auth-sig|cpu-limit|events)\./.test(a));
        // (What each transaction did, for the lines that say what something cost.)
        d.did.push({ at: Date.now(), actions: [...new Set(own)].join(" ") || "?" });
        if (r.status() !== 200 || reply?.outcome !== "ok") {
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

// ------------------------------------------------------------------ the chain's blocks

const explorer = async (query) => (await (await fetch(`${originOf("explorer")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query })).json()).data;
// (What says a block holds no transaction: Home's peer.mjs measured it on this chain. A block's size less its
// header's is 105 or 106 bytes with none, and at least 168 with one.)
// (On the node of head, measured 2026-12-13 over 700 blocks of the scratch chain: 109 to 112 bytes with no transaction, 128
// for the newest block while it is the head, at least 323 with one. The node's own periodic block is 174.)
const EMPTY_BODY = 128;
const blocks = async (n) => (await explorer(`{ blocks(last: ${n}) { edges { node { size headerSize header { blockNum } } } } }`)).blocks.edges.map((e) => ({ num: e.node.header.blockNum, body: e.node.size - e.node.headerSize }));
/**
 * THE NODE'S OWN PERIODIC BLOCK is no transaction: every 256th block (the numbers that are 2 above a multiple of 256) has a
 * body of exactly 168 bytes whoever does or does not push anything (seen on this chain from block 1282 on, 33 of them in a
 * row before any of this was installed). A measured window that happens to span one made nothing.
 */
const NODE_BLOCK_BODY = 174;
const hasTransaction = (x) => x.body > EMPTY_BODY && !(x.num % 256 === 2 && x.body === NODE_BLOCK_BODY);
const quietChain = () => until("six empty blocks in a row", async () => ((await blocks(6)).every((x) => !hasTransaction(x)) ? true : undefined), 120000, 1000);

/**
 * WHAT SOMETHING COST: from a quiet chain, until `done()` is called (which waits three more seconds): the
 * transactions each device pushed, each account's fuel, and the blocks made meanwhile that hold a transaction.
 */
const meter = async (list) => {
    await quietChain();
    const head0 = (await blocks(1))[0].num;
    const before = await Promise.all(list.map(async (d) => ({ d, pushed: d.pushed.length, did: d.did.length, res: await resources(d) })));
    return async () => {
        await sleep(3000);
        const head1 = (await blocks(1))[0].num;
        const made = (await blocks(head1 - head0 + 2)).filter((x) => x.num > head0 && x.num <= head1);
        const busy = made.filter(hasTransaction);
        const rows = await Promise.all(
            before.map(async ({ d, pushed, did, res }) => {
                const now = await resources(d);
                return { account: d.account, label: d.label, transactions: d.pushed.length - pushed, did: d.did.slice(did).map((x) => x.actions), cost: res && now ? Number(res.balance) - Number(now.balance) : null };
            }),
        );
        return { rows, blocks: made.length, busy: busy.length };
    };
};
const costWords = (m) => `${m.rows.map((r) => `${r.label}: ${r.transactions} transaction(s)${r.did.length ? ` (${r.did.join("; ")})` : ""}, ${r.cost === null ? "fuel ?" : `${r.cost.toFixed(4)} PSI of fuel`}`).join("; ")}; ${m.blocks} blocks made meanwhile, ${m.busy} with a transaction`;
const free = (m) => m.busy === 0 && m.blocks >= 3 && m.rows.every((r) => r.transactions === 0 && (r.cost === null || r.cost === 0));

// ------------------------------------------------------------------ what the page says of its connections

/** What the app's own plugin answers to a query that takes nothing (`channels`, `status`), asked in the app's frame through the page library. */
const chatSays = (d, what) => F(d).evaluate(async (what) => (await import("/common/common-lib.js")).clientPlugin().call(what, {}), what);
/** How the channel of the conversation that is open travels, as the page's head says it: "direct", "relayed", or null. */
const travels = (d) => F(d).locator('[data-testid="route"]').first().getAttribute("data-route").catch(() => null);
/** Every message the open thread shows: its text, its tick where it is the user's own, its reactions. */
const marksOf = (d) =>
    F(d)
        .locator('[data-testid="message"]')
        .evaluateAll((all) => all.map((m) => [(m.querySelector("p.text")?.innerText ?? "").replace(/\s+/g, " ").trim(), m.getAttribute("data-state") ?? "", [...m.querySelectorAll('[data-testid="reaction"]')].map((r) => `${r.innerText.replace(/\s+/g, " ").trim()}${r.getAttribute("aria-pressed") === "true" ? " (mine)" : ""}`).join(", ")]));
const reactTo = async (d, text) => {
    const line = msg(d, text).first();
    await line.locator('[data-testid="message-more"]').click();
    await line.locator('[data-testid="message-actions"] button[aria-label^="React"]').first().click();
    await wait(d, "the reaction under it", () => line.locator('[data-testid="reaction"]').first().isVisible(), 20000);
};
const channelsOf = async (d) => (F(d) ? await chatSays(d, "channels").catch(() => []) : []);
/**
 * A verified channel to `account` that was verified after `since` (the plugin outlives a page, and until the new
 * page has said it is there the plugin still lists the connections of the page before).
 */
const verifiedTo = async (d, account, via, since = 0) => (await channelsOf(d)).find((c) => c.account === account && c.verified && (!via || c.via === via) && Number(c.verified_ms) >= since);
const closeChat = (d) => d.page.goto("about:blank", { waitUntil: "commit" });
/** Nothing of the plugin's waits for a transaction (an acknowledgement, a mark), and that stays so for two seconds. */
const settled = async (d) => {
    let since = 0;
    await until(`${d.label}'s plugin to have nothing waiting for a transaction`, async () => {
        const pending = (await chatSays(d, "status").catch(() => ({ pending: 1 }))).pending;
        if (pending) since = 0;
        else since ||= Date.now();
        return since && Date.now() - since >= 2000 ? true : undefined;
    }, 60000, 250);
};

// ------------------------------------------------------------------ the walk

// ------------------------------------------------------------------ the walk's own script, and what it reads

/** The walk's script for a device's Chat frames (nothing of the page's): see the top of this file. */
const watches = (d) =>
    d.context.addInitScript(() => {
        if (!location.host.startsWith("chat.")) return;
        if (typeof RTCPeerConnection === "function") {
            const Real = RTCPeerConnection;
            const made = (window.__walkPcs = []);
            window.RTCPeerConnection = class extends Real {
                constructor(...args) {
                    super(...args);
                    made.push(this);
                }
            };
        }
        const media = navigator.mediaDevices;
        if (media?.getUserMedia) {
            const real = media.getUserMedia.bind(media);
            media.getUserMedia = (constraints) => (sessionStorage.getItem("walk.deny") === "1" ? Promise.reject(new DOMException("Permission denied", "NotAllowedError")) : real(constraints));
        }
    });

/** THE NUMBERS of every connection of a call on the device that is not closed (the browser's `getStats`), in the order they were made. */
const statsOf = (d) =>
    F(d).evaluate(async () => {
        const out = [];
        for (const pc of window.__walkPcs ?? []) {
            if (pc.connectionState === "closed" || pc.getTransceivers().length === 0) continue;
            const all = [];
            (await pc.getStats()).forEach((s) => all.push(s));
            const one = (type, kind) => all.find((s) => s.type === type && s.kind === kind) ?? {};
            const transport = all.find((s) => s.type === "transport" && s.selectedCandidatePairId);
            const pair = all.find((s) => s.type === "candidate-pair" && (transport ? s.id === transport.selectedCandidatePairId : s.nominated && s.state === "succeeded"));
            const kind = (id) => all.find((s) => s.id === id)?.candidateType ?? "?";
            const [inA, inV, outA, outV] = [one("inbound-rtp", "audio"), one("inbound-rtp", "video"), one("outbound-rtp", "audio"), one("outbound-rtp", "video")];
            out.push({
                state: pc.connectionState,
                servers: (pc.getConfiguration().iceServers ?? []).length,
                pair: pair ? `${kind(pair.localCandidateId)}/${kind(pair.remoteCandidateId)}` : "?",
                inAudioPackets: inA.packetsReceived ?? 0,
                inAudioBytes: inA.bytesReceived ?? 0,
                inVideoFrames: inV.framesDecoded ?? 0,
                inVideoBytes: inV.bytesReceived ?? 0,
                outAudioPackets: outA.packetsSent ?? 0,
                outAudioBytes: outA.bytesSent ?? 0,
                outVideoFrames: outV.framesEncoded ?? 0,
                outVideoBytes: outV.bytesSent ?? 0,
            });
        }
        return out;
    });
const KEYS = ["inAudioPackets", "inAudioBytes", "inVideoFrames", "inVideoBytes", "outAudioPackets", "outAudioBytes", "outVideoFrames", "outVideoBytes"];
/** What moved on each connection of the device's call in `ms`. */
const moved = async (d, ms = 2500) => {
    const a = await statsOf(d);
    await sleep(ms);
    const b = await statsOf(d);
    return b.map((now, i) => ({ pair: now.pair, servers: now.servers, state: now.state, now, ...Object.fromEntries(KEYS.map((k) => [k, now[k] - (a[i]?.[k] ?? 0)])) }));
};
const words = (label, m) => `${label} in ${2.5} s: received audio +${m.inAudioPackets} packets (+${m.inAudioBytes} B, ${m.now.inAudioBytes} B in all), video +${m.inVideoFrames} frames decoded (+${m.inVideoBytes} B, ${m.now.inVideoBytes} B in all); sent audio +${m.outAudioPackets} packets, video +${m.outVideoFrames} frames`;

const wait = (d, what, fn, ms = 60000, every = 200) => until(`${d.label}: ${what}`, fn, ms, every);
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const has = async (d, id) => ((await F(d)?.locator(`[data-testid="${id}"]`).count().catch(() => 0)) ?? 0) > 0;
const attr = (d, id, name) => at(d, id).first().getAttribute(name, { timeout: 2000 }).catch(() => null);
const textOf = async (d, id) => flat(await at(d, id).first().innerText({ timeout: 2000 }).catch(() => ""));
const callState = (d) => attr(d, "call", "data-state");
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const texts = async (d) => (await F(d).locator('[data-testid="message"] p.text').allInnerTexts()).map(flat);
const sendText = async (d, text) => {
    const box = F(d).locator('[data-testid="composer-text"]');
    await box.click();
    await box.pressSequentially(text, { delay: 5 });
    await box.press("Enter");
};
const openConv = async (d, conv) => {
    if (await F(d).locator(`[data-testid="conversation"][data-conv="${conv}"]`).count()) return;
    if (!(await F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).count()) && (await has(d, "back"))) await at(d, "back").click();
    await wait(d, "the conversation's row", () => F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 30000);
    await F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
    await wait(d, "the conversation", () => F(d).locator(`[data-testid="conversation"][data-conv="${conv}"] [data-testid="composer-text"]`).isVisible(), 20000);
};
const newMessageTo = async (d, name) => {
    await F(d).locator('[data-testid="nav-new"]').click();
    await F(d).locator('[data-testid="people-filter"]').fill(name);
    const person = F(d).locator(`[data-testid="person"][data-person="${name}"]`);
    await wait(d, `${name} in the picker`, () => person.isVisible());
    await person.click();
    await wait(d, "the conversation", () => F(d).locator('[data-testid="composer-text"]').isVisible());
    return F(d).locator('[data-testid="conversation"]').getAttribute("data-conv");
};
const addContact = async (d, name) => {
    const c = await openApp(d, "contacts");
    await wait(d, "Contacts' Add", () => c.locator('[data-testid="add"]').isVisible());
    await c.locator('[data-testid="add"]').click();
    await c.locator('[data-testid="add-form"] #account').fill(name);
    await c.locator('[data-testid="add-form"] #nickname').fill("");
    await c.locator('[data-testid="add-form"] button[type="submit"]').click();
    await wait(d, `${name} in the list`, () => c.locator('[data-testid="contact-row"]', { hasText: name }).first().isVisible());
};
/** A conversation that arrives: as a row, or as a request that is accepted. */
const arrives = async (d, conv) => {
    const request = F(d).locator('[data-testid="request-row"]');
    const row = F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
    const how = await wait(d, "the request or the conversation", async () => ((await row.count()) ? "a conversation" : (await request.count()) ? "a request" : undefined), 60000);
    if (how === "a request") await request.first().locator("button", { hasText: /^Accept$/ }).click();
    await openConv(d, conv);
    return how;
};
/** The lines of calls the open conversation shows: [outcome, words]. */
const callLines = (d) => F(d).locator('[data-testid="call-line"]').evaluateAll((all) => all.map((l) => [l.getAttribute("data-outcome"), l.innerText.replace(/\s+/g, " ").trim(), (l.closest('[data-testid="system-line"]')?.innerText ?? "").replace(/\s+/g, " ").trim()]));
const lastLine = async (d, outcome, ms = 30000) => wait(d, `a call line "${outcome}"`, async () => ((await callLines(d)).at(-1)?.[0] === outcome ? (await callLines(d)).at(-1) : undefined), ms);
/** The call ended on the device, and why (the line that says so stays a few seconds). */
const ended = async (d, reason, ms = 20000) => {
    await wait(d, `the call to end with "${reason}"`, async () => (await F(d).locator(`[data-testid="call-ended"][data-reason="${reason}"]`).count()) > 0, ms, 100);
    return textOf(d, "call-ended");
};
/** Nothing of a call is left on the device's screen (an ended line goes by itself after six seconds). */
const clear = (d) => wait(d, "no call on the screen", async () => !(await has(d, "call")) && !(await has(d, "call-mini")) && !(await has(d, "call-incoming")) && !(await has(d, "call-ended")), 20000);
const rings = (d, ms = 30000) => wait(d, "the incoming-call sheet", () => at(d, "call-incoming").isVisible(), ms, 100);
const active = (d, parties = 2, ms = 40000) =>
    wait(d, `the call active and verified (${parties} in it)`, async () => (await callState(d)) === "active" && (await has(d, "call-verified")) && (await at(d, "call-tile").count()) === parties - 1 && (await F(d).locator('[data-testid="call-tile"][data-verified="1"]').count()) === parties - 1, ms, 100);
/** Every connection of the device's call receives sound (and, with `video`, pictures) and sends sound. */
const flows = async (d, legs, video) => {
    const m = await wait(d, `media on ${legs} connection(s)`, async () => {
        const got = await moved(d);
        return got.length === legs && got.every((x) => x.inAudioPackets > 0 && x.outAudioPackets > 0 && (!video || (x.inVideoFrames > 0 && x.outVideoFrames > 0))) ? got : undefined;
    }, 40000, 500);
    return m;
};
const noLive = async (d) => (await chatSays(d, "calls").catch(() => [])).filter((c) => c.state !== "ended").length === 0;


// ------------------------------------------------------------------ the relay of this machine, and Home's Connections

const RELAY_DIR = "/Users/dlarimer/agents/app/forum-build/chat/relay";
/** A credential of the relay of this machine (TURN REST: it holds an hour), from the relay's own tool. */
const RELAY = process.env.RELAY ? JSON.parse(process.env.RELAY) : JSON.parse(execFileSync(process.execPath, [path.join(RELAY_DIR, "cred.mjs"), "3600"], { encoding: "utf8" }));
const RELAY_PORTS = [49260, 49299];
const turnLog = () => fs.readFileSync(path.join(RELAY_DIR, "turn.log"), "utf8");

/** Home > Settings > Connections, in the dock's own page (the selectors of Home's walk, ui/e2e/connections.mjs). */
const openConnections = async (d) => {
    if (!(await d.page.$("#panel-me.open"))) await d.page.click("#me");
    await d.page.waitForSelector("#panel-me.open");
    if (!(await d.page.$("#relay-form"))) {
        if (!(await d.page.$("#me-connections"))) await d.page.evaluate(() => document.querySelector('#panel-me [data-do="me-settings"]').click());
        await d.page.waitForSelector("#me-connections");
        await d.page.evaluate(() => document.querySelector("#me-connections").click());
    }
    await d.page.waitForSelector("#relay-form");
};
const relayRows = (d) => d.page.$$eval(".relay-row", (all) => all.map((row) => ({ url: row.dataset.url, on: row.querySelector('[role="switch"]').getAttribute("aria-checked") === "true", says: row.querySelector("small").textContent })));
const pressIn = (d, what, url) => d.page.evaluate(([what, url]) => [...document.querySelectorAll(`#panel-me [data-do="${what}"]`)].find((b) => !url || b.dataset.url === url).click(), [what, url]);
const relayOnly = async (d) => (await d.page.getAttribute("#relay-only", "aria-checked")) === "true";
/** What the person set, as the screen says it; then the panel is put away and the dock has a moment to keep it. */
const connections = async (d, { add, on, only }) => {
    await openConnections(d);
    if (add) {
        await d.page.fill("#relay-url", RELAY.url);
        await d.page.fill("#relay-user", RELAY.username);
        await d.page.fill("#relay-pass", RELAY.credential);
        await d.page.press("#relay-pass", "Enter");
        await until("the relay's row", async () => (await relayRows(d)).some((r) => r.url === RELAY.url), 10000).catch(async (e) => {
            throw new Error(`${e.message}; Connections says: "${await d.page.textContent("#relay-error").catch(() => "?")}"; rows: ${JSON.stringify(await relayRows(d))}; typed: ${await d.page.inputValue("#relay-url").catch(() => "?")}`);
        });
        const wrong = await d.page.textContent("#relay-error");
        hold(!wrong, `Connections refused the server: ${wrong}`);
    }
    if (on !== undefined && (await relayRows(d)).find((r) => r.url === RELAY.url).on !== on) await pressIn(d, "relay-on", RELAY.url);
    if (only !== undefined && (await relayOnly(d)) !== only) await pressIn(d, "relay-only");
    await until("the screen to say what was set", async () => (on === undefined || (await relayRows(d)).find((r) => r.url === RELAY.url).on === on) && (only === undefined || (await relayOnly(d)) === only), 10000);
    const said = { rows: await relayRows(d), only: flat(await d.page.textContent("#relay-only")) };
    await d.page.keyboard.press("Escape");
    await sleep(3000);
    return said;
};
/** What the dock hands Chat's page now (the one function the page asks). */
const iceSaid = (d) => F(d).evaluate(async () => (await import("/common/common-lib.js")).dock.peer.iceServers());
/** The data channels of the device that stand (connections with no media line): the pair in use and this side's port. */
const channelStats = (d) =>
    F(d).evaluate(async () => {
        const out = [];
        for (const pc of window.__walkPcs ?? []) {
            if (pc.connectionState !== "connected" || pc.getTransceivers().length !== 0) continue;
            const all = [];
            (await pc.getStats()).forEach((s) => all.push(s));
            const transport = all.find((s) => s.type === "transport" && s.selectedCandidatePairId);
            const pair = all.find((s) => s.type === "candidate-pair" && transport && s.id === transport.selectedCandidatePairId);
            const local = pair && all.find((s) => s.id === pair.localCandidateId);
            const remote = pair && all.find((s) => s.id === pair.remoteCandidateId);
            out.push({ pair: pair ? `${local?.candidateType}/${remote?.candidateType}` : "?", port: local?.port ?? 0, url: local?.url ?? "", policy: pc.getConfiguration().iceTransportPolicy, sent: transport?.bytesSent ?? 0, received: transport?.bytesReceived ?? 0 });
        }
        return out;
    });
const inRange = (port) => port >= RELAY_PORTS[0] && port <= RELAY_PORTS[1];
const reopen = async (d, conv) => {
    await closeChat(d);
    await openChat(d);
    await openConv(d, conv);
};

const [alice, bob] = [process.argv[2] ?? testName("relayal"), process.argv[3] ?? testName("relaybo")];
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}   relay: ${RELAY.url} as ${RELAY.username} (relayed ports ${RELAY_PORTS.join("-")})   pictures: ${SHOTS}`);
const browser = await launch({ fakeMedia: true, args: ["--allow-loopback-in-peer-connection", ...(process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean)] });
const A = await device(browser, { label: "alice" });
const B = await device(browser, { label: "bob" });
for (const d of [A, B]) await watches(d);
const measured = {};

try {
    for (const [d, name] of [[A, alice], [B, bob]])
        await step(`0: ${name} signs up, opens Chat, and allows it the camera and microphone in Home's Settings (no app has them unasked; the grant holds from Chat's next opening)`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
            await d.page.locator("#me").click();
            await d.page.locator('[data-do="me-settings"]').click();
            const sw = d.page.locator('#panel-me [data-do="media"][data-app="chat"]');
            await until("Home's switch for Chat", () => sw.isVisible(), 15000);
            if ((await sw.getAttribute("aria-checked")) !== "true") await sw.click();
            await until("the switch on", async () => (await d.page.locator('#panel-me [data-do="media"][data-app="chat"]').getAttribute("aria-checked")) === "true", 15000);
            await d.page.keyboard.press("Escape");
            // (The setting is kept in the account's files: the dock saves it, which takes a moment.)
            await sleep(3000);
            await closeChat(d);
            await openChat(d);
            const now = await F(d).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
            if (!(now[0] === true && now[1] === true)) throw new Error(`the frame's policy after the grant: ${JSON.stringify(now)}`);
        });
    let conv;
    await step(`0: the two add each other in Contacts, ${alice} writes to ${bob}, and a verified channel is up: direct, host to host, as on any day`, async () => {
        await addContact(A, bob);
        await addContact(B, alice);
        for (const d of [A, B]) await openChat(d);
        conv = await newMessageTo(A, bob);
        await sendText(A, "hello bob");
        await arrives(B, conv);
        await wait(B, "the message", async () => (await texts(B)).includes("hello bob"), 30000);
        await until("the channel, verified on both", async () => (await verifiedTo(A, bob)) && (await verifiedTo(B, alice)), 60000, 200);
        const [a] = await wait(A, "the channel's pair", async () => ((await channelStats(A)).length ? channelStats(A) : undefined), 20000);
        hold(a.pair === "host/host" && (await travels(A)) === "direct", `before any setting the channel is ${a.pair}, the head says ${await travels(A)}`);
        return `conversation ${conv}; the channel's pair ${a.pair}`;
    });

    // ================================================================ R0: the person's own relay, relay only
    await step(`R0: EACH adds the relay of this machine as its own server in Home > Settings > Connections and turns "Relay only" on; the dock hands Chat that list`, async () => {
        const log0 = turnLog().length;
        const out = [];
        for (const d of [A, B]) {
            const said = await connections(d, { add: true, only: true });
            hold(said.rows.length === 1 && said.rows[0].on && said.only.startsWith("Relay only"), `${d.label}'s Connections: ${JSON.stringify(said)}`);
            await reopen(d, conv);
            const ice = await iceSaid(d);
            hold(ice.relayOnly === true && ice.turn.length === 1 && ice.turn[0].from === "own" && [ice.turn[0].urls].flat().includes(RELAY.url) && (ice.turn[0].refreshAt ?? 0) === 0 && ice.hostFailure == null, `the dock hands ${d.label}'s Chat: ${JSON.stringify({ ...ice, turn: ice.turn.map((t) => ({ ...t, credential: "…" })) })}`);
            out.push(`${d.label}: "${said.rows[0].says}" / "${said.only.slice(0, 90)}"`);
        }
        measured.log0 = log0;
        return `${out.join(" | ")}; handed to Chat: 1 relay, from "own", refreshAt 0 (never), relayOnly true, hostFailure null`;
    });

    // ================================================================ R3: the data channel, relayed
    await step(`R3: the data channel between the two comes up THROUGH THE RELAY (relay to relay), the head says "Relayed", and a message is shown with ZERO TRANSACTIONS`, async () => {
        const since = Date.now() - 60000;
        await until("the channel, verified on both", async () => (await verifiedTo(A, bob)) && (await verifiedTo(B, alice)), 90000, 200);
        const stats = {};
        for (const d of [A, B]) {
            const [s] = await wait(d, "a relayed channel", async () => ((await channelStats(d)).some((x) => x.pair.startsWith("relay")) ? (await channelStats(d)).filter((x) => x.pair.startsWith("relay")) : undefined), 60000, 300);
            hold(s.pair === "relay/relay" && s.policy === "relay" && inRange(s.port), `${d.label}'s channel: ${JSON.stringify(s)}`);
            hold((await channelStats(d)).every((x) => x.pair === "relay/relay"), `${d.label} has a channel that is not relayed: ${JSON.stringify(await channelStats(d))}`);
            await wait(d, `"Relayed" in the head`, async () => (await travels(d)) === "relayed", 20000);
            stats[d.label] = s;
        }
        const head = flat(await F(A).locator('[data-testid="route"]').first().innerText());
        for (const d of [A, B]) await settled(d);
        const done = await meter([A, B]);
        await sendText(A, "through the relay");
        await wait(B, "the message", async () => (await texts(B)).includes("through the relay"), 20000);
        await wait(A, "Read", async () => ["delivered", "read"].includes(await msg(A, "through the relay").first().getAttribute("data-state")), 20000);
        await sleep(3000);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        void since;
        return `pairs ${stats.alice.pair} and ${stats.bob.pair}, policy "${stats.alice.policy}", this side's relayed ports ${stats.alice.port} and ${stats.bob.port} (the relay's range ${RELAY_PORTS.join("-")}); the head says "${head}"; the message: ${costWords(m)}`;
    });

    // ================================================================ R1, R2, R6: a video call through the relay
    await step(`R1: a VIDEO CALL of two connects and is verified with BOTH ends' pair in use relay/relay; sound and pictures flow both ways`, async () => {
        await at(A, "call-video").click();
        await rings(B);
        await at(B, "call-accept").click();
        await active(A);
        await active(B);
        const [a] = await flows(A, 1, true);
        const [b] = await flows(B, 1, true);
        hold(a.pair === "relay/relay" && b.pair === "relay/relay", `the pairs in use: ${a.pair}, ${b.pair}`);
        hold(a.servers === 1 && b.servers === 1, `ICE servers given: ${a.servers}, ${b.servers}`);
        measured.call = { a, b };
        return `${words(alice, a)} | ${words(bob, b)} | pairs ${a.pair} and ${b.pair}`;
    });
    await step(`R2: the call's screen says the path on both ends: "Via your own relay server"`, async () => {
        const out = [];
        for (const d of [A, B]) {
            await wait(d, "the path", async () => (await attr(d, "call-route", "data-route")) === "relayed", 15000);
            const said = await textOf(d, "call-route");
            hold(said === "Via your own relay server", `${d.label}'s screen says "${said}"`);
            hold(!(await has(d, "call-no-relay")) && (await has(d, "call-verified")), `${d.label}: the no-relay line is shown, or "verified" is not`);
            out.push(`${d.label}: "${said}"`);
        }
        await shot(A, "r2-call-via-own-relay-alice");
        return out.join(", ");
    });
    await step(`R6: THE BYTES WENT THROUGH THE RELAY: each end's candidate in use is an address the relay allocated, and the relay's own log has the allocations and what it carried`, async () => {
        const legs = {};
        for (const d of [A, B])
            legs[d.label] = await F(d).evaluate(async () => {
                for (const pc of window.__walkPcs ?? []) {
                    if (pc.connectionState !== "connected" || pc.getTransceivers().length === 0) continue;
                    const all = [];
                    (await pc.getStats()).forEach((s) => all.push(s));
                    const transport = all.find((s) => s.type === "transport" && s.selectedCandidatePairId);
                    const pair = all.find((s) => s.id === transport.selectedCandidatePairId);
                    const local = all.find((s) => s.id === pair.localCandidateId);
                    const remote = all.find((s) => s.id === pair.remoteCandidateId);
                    return { type: local.candidateType, address: local.address ?? local.ip, port: local.port, url: local.url ?? "", relayProtocol: local.relayProtocol ?? "", remotePort: remote.port, sent: transport.bytesSent, received: transport.bytesReceived, policy: pc.getConfiguration().iceTransportPolicy };
                }
                return null;
            });
        for (const d of [A, B]) hold(legs[d.label]?.type === "relay" && inRange(legs[d.label].port) && inRange(legs[d.label].remotePort) && legs[d.label].policy === "relay", `${d.label}'s candidate in use: ${JSON.stringify(legs[d.label])}`);
        hold(legs.alice.remotePort === legs.bob.port && legs.bob.remotePort === legs.alice.port, `the two ends do not name each other's relayed address: ${JSON.stringify(legs)}`);
        await at(A, "call-end").click();
        await ended(A, "");
        await ended(B, "");
        const line = await lastLine(A, "answered");
        // (The relay writes what a session carried when its allocation goes: looked for up to 20 s.)
        const user = RELAY.username;
        const fresh = () => turnLog().slice(measured.log0);
        const count = (re) => (fresh().match(re) ?? []).length;
        await until("the relay's log to have this walk's allocations", () => count(new RegExp(`ALLOCATE processed, success`, "g")) >= 4, 20000, 500).catch(() => undefined);
        const allocations = fresh().split("\n").filter((l) => l.includes(`<${user}>`) && /ALLOCATE processed, success/.test(l)).length;
        const usage = fresh().split("\n").filter((l) => l.includes(user) && /usage:/.test(l)).map((l) => l.match(/rp=(\d+), rb=(\d+), sp=(\d+), sb=(\d+)/)).filter(Boolean);
        const bytes = usage.reduce((n, m) => n + Number(m[2]) + Number(m[4]), 0);
        hold(allocations >= 4, `the relay's log has ${allocations} allocations as ${user} since the walk began`);
        return `in use: ${alice} relay ${legs.alice.address}:${legs.alice.port} (${legs.alice.relayProtocol || "?"}; ${legs.alice.sent} B sent, ${legs.alice.received} B received on the transport), ${bob} relay ${legs.bob.address}:${legs.bob.port} (${legs.bob.sent} B sent, ${legs.bob.received} B received); each end's remote is the other's relayed port; the relay's log since the walk began: ${allocations} successful allocations as ${user}${usage.length ? `, ${usage.length} usage lines, ${bytes} bytes carried` : " (it has written no usage line yet)"}; the line: "${line[1]}"`;
    });

    // ================================================================ R4: relay only, and no relay
    await step(`R4: ${alice} switches her relay OFF with "Relay only" still on: a call is NOT ATTEMPTED blind, the screen says so plainly, ${bob} does not ring`, async () => {
        for (const d of [A, B]) await clear(d);
        const said = await connections(A, { on: false });
        hold(said.rows[0].on === false, `her server's switch: ${JSON.stringify(said.rows)}`);
        const ice = await iceSaid(A);
        hold(ice.relayOnly === true && ice.turn.length === 0, `the dock hands her Chat: ${JSON.stringify(ice)}`);
        const before = await F(A).evaluate(() => window.__walkPcs.length);
        await at(A, "call-video").click();
        await wait(A, "the screen", () => at(A, "media-refused").isVisible(), 15000);
        const kind = await attr(A, "media-refused", "data-kind");
        const words4 = await textOf(A, "media-refused");
        hold(kind === "no-relay" && words4.includes("Relay only is on in Settings and there is no relay server: this call cannot connect."), `kind "${kind}": ${words4}`);
        await shot(A, "r4-relay-only-no-relay-alice");
        await sleep(2500);
        hold(!(await has(A, "call")) && (await noLive(A)) && (await statsOf(A)).length === 0, "a call was started all the same");
        hold((await F(A).evaluate(() => window.__walkPcs.length)) === before, "a connection was made for the call");
        hold(!(await has(B, "call-incoming")) && (await noLive(B)), `${bob}'s device rang`);
        await at(A, "media-refused-ok").click();
        return `her server: "${said.rows[0].says}"; the screen: "${words4}"`;
    });

    // ================================================================ R5: the relay listed, not forced
    await step(`R5: "Relay only" OFF on both with the relay still listed and on: the call picks host/host on this machine and says "Direct"`, async () => {
        const a = await connections(A, { on: true, only: false });
        const b = await connections(B, { only: false });
        hold(a.rows[0].on && b.rows[0].on, "a relay is not listed and on");
        for (const d of [A, B]) {
            const ice = await iceSaid(d);
            hold(ice.relayOnly === false && ice.turn.length === 1, `the dock hands ${d.label}'s Chat: relayOnly ${ice.relayOnly}, ${ice.turn.length} relay(s)`);
        }
        await at(A, "call-video").click();
        await rings(B);
        await at(B, "call-accept").click();
        await active(A);
        await active(B);
        const [la] = await flows(A, 1, true);
        const [lb] = await flows(B, 1, true);
        hold(la.pair === "host/host" && lb.pair === "host/host" && la.servers === 1 && lb.servers === 1, `pairs ${la.pair}, ${lb.pair}; servers ${la.servers}, ${lb.servers}`);
        const said = [];
        for (const d of [A, B]) {
            await wait(d, "the path", async () => (await attr(d, "call-route", "data-route")) === "direct", 15000);
            said.push(await textOf(d, "call-route"));
        }
        hold(said.every((s) => s === "Direct"), `the screens say ${JSON.stringify(said)}`);
        await at(B, "call-end").click();
        await ended(A, "");
        return `with the relay among the servers (1 given to each connection) the pairs in use are ${la.pair} and ${lb.pair}; both screens say "${said[0]}"; ${words(alice, la)}`;
    });
    skip("a credential refreshed during a long call", "cannot be shown end to end: a person's own server never expires (refreshAt 0, as R0 read) and the host's relay is not live. The timer is unit-tested: ui/src/rtc/ice.test.ts (\"asks at the start, again before each expiry for as long as the call lasts, and stops with it\"; \"is asked again at the earliest `refreshAt` …\") and ui/src/rtc/media.test.ts (\"a refreshed list is put on every connection of the call\")");

    const errors = [A, B].flatMap((d) => errorsOf(d).map((e) => `${d.label}: ${e}`)).filter((e) => !/favicon|ERR_ABORTED/.test(e));
    if (errors.length) note(`errors the pages said (${errors.length}): ${[...new Set(errors)].slice(0, 12).join(" | ")}`);
    for (const d of [A, B]) if (d.notApplied.length) note(`${d.label}: transactions that were not applied: ${d.notApplied.join(" | ")}`);
} catch (e) {
    if (!/^stopped/.test(String(e.message))) say(false, "the walk", String(e.stack ?? e).slice(0, 800));
    else console.log(`     ${e.message}`);
} finally {
    // (The accounts are this run's own; their Connections are left as the last step set them.)
    for (const d of devices) await d.close().catch(() => undefined);
    await browser.close().catch(() => undefined);
}
console.log(failed ? `\n${failed} FAILED` : "\nALL PASSED");
process.exit(failed ? 1 : 0);
