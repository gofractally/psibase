// calls.mjs: Chat's CALLS in a headless Chromium with a FAKE camera and microphone
// (--use-fake-device-for-media-stream --use-fake-ui-for-media-stream), through the Home dock, against the scratch
// chain (~/agents/app/forum-build/chat/notes/README.md).
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/calls.mjs
//
// Three NEW accounts each run (alice, bob, carol) and a second device of bob's. Everything is pressed in the
// app's frame and read from what the frame shows; PASS / FAIL lines; exit 1 on FAIL.
//
// HOW THE WALK LEARNS WHAT THE PAGE DOES NOT SHOW. The page has nothing for a walk in it: it is the build people
// get. THE NUMBERS OF A CONNECTION (`getStats`) are read from the browser's own RTCPeerConnection objects, which a
// script of the walk's keeps a list of: before the page's own script runs, the walk puts a subclass in the place
// of `RTCPeerConnection` in Chat's frames that does nothing but remember each connection made. THE BROWSER'S "NO"
// to the microphone (step P2) is played the same way: while the frame's `sessionStorage` says `walk.deny`, the
// walk's script answers `getUserMedia` with NotAllowedError, as a browser does when the person or the site's
// setting refuses. "THE FRAME MAY NOT USE THEM" (step P1) is the real thing: the walk turns Chat off under "May
// use the camera and microphone" in Home's Settings, and on again afterwards.
// "ZERO TRANSACTIONS" is said from a quiet chain, as stage-c.mjs says it: every block made meanwhile holds none,
// no device pushed one, and nobody's fuel moved. Pictures: ~/agents/app/forum-build/chat/logs/calls/.
//
// ONE MACHINE, FAKE DEVICES: every device is a context of one browser, the camera is Chromium's moving test
// pattern and the microphone its beep. Nothing here says anything of a real camera or microphone, of echo, of two
// networks, a NAT, STUN or TURN, of another browser, of a phone, or of how a call sounds and looks.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

import { launch, newDevice, signUp, signIn, openApp, appFrame, fund, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/calls";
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
/**
 * THE DOCK'S SETTINGS CAME UP AT AN APP'S ASKING (`dock.settings()`): its switches take no press for a moment (the
 * app chose when they came up). The walk waits as a person does: until they stop looking held.
 */
const switchesReady = (d) => until(`${d.label}: the dock's switches to take a press`, () => d.page.evaluate(() => !document.getElementById("panel-me").classList.contains("hold")), 8000, 50);
const noLive = async (d) => (await chatSays(d, "calls").catch(() => [])).filter((c) => c.state !== "ended").length === 0;
/** Home's own switch "May use the camera and microphone" for Chat, in the dock's Settings. */
const mediaSwitch = async (d, on) => {
    await d.page.locator("#me").click();
    await d.page.locator('[data-do="me-settings"]').click();
    const sw = d.page.locator('[data-do="media"][data-app="chat"]');
    await until("Home's switch for Chat", () => sw.isVisible(), 15000);
    if ((await sw.getAttribute("aria-checked")) !== String(on)) await sw.click();
    await until(`the switch to say ${on}`, async () => (await d.page.locator('[data-do="media"][data-app="chat"]').getAttribute("aria-checked")) === String(on), 15000);
    const said = flat(await d.page.locator('[data-do="media"][data-app="chat"]').innerText());
    await d.page.keyboard.press("Escape");
    // (The setting is kept in the account's files: the dock saves it, which takes a moment.)
    await sleep(3000);
    return said;
};

const [alice, bob, carol] = [process.argv[2] ?? testName("callal"), process.argv[3] ?? testName("callbo"), process.argv[4] ?? testName("callca")];
console.log(`accounts: ${alice}, ${bob}, ${carol}   chain: ${originOf("home")}   pictures: ${SHOTS}`);
const browser = await launch({ fakeMedia: true, args: (process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean) });
const A = await device(browser, { label: "alice" });
const B = await device(browser, { label: "bob" });
const C = await device(browser, { label: "carol" });
const B2 = await device(browser, { label: "bob2" });
for (const d of [A, B, C, B2]) await watches(d);
const measured = {};

try {
    for (const [d, name] of [[A, alice], [B, bob], [C, carol]])
        await step(`0: ${name} signs up and opens Chat`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
        });
    await step(`0: the three add each other in the Contacts app`, async () => {
        for (const [d, others] of [[A, [bob, carol]], [B, [alice, carol]], [C, [alice, bob]]]) for (const other of others) await addContact(d, other);
    });
    let conv, convAC;
    await step(`0: ${alice} writes to ${bob}, ${carol} writes to ${alice}; both conversations stand, and a verified channel is up between ${alice} and ${bob}`, async () => {
        for (const d of [A, B, C]) await openChat(d);
        conv = await newMessageTo(A, bob);
        await sendText(A, "hello bob");
        await arrives(B, conv);
        await wait(B, "the message", async () => (await texts(B)).includes("hello bob"), 30000);
        convAC = await newMessageTo(C, alice);
        await sendText(C, "hello alice");
        await arrives(A, convAC);
        await wait(A, "the message", async () => (await texts(A)).includes("hello alice"), 30000);
        await openConv(A, conv);
        await until("the channel, verified on both", async () => (await verifiedTo(A, bob)) && (await verifiedTo(B, alice)), 60000, 200);
        return `conversations ${conv} and ${convAC}`;
    });
    // ================================================================ G: nothing is allowed until the person allows it
    // (No app has the camera and microphone, or is reached while closed, by its name: Home's lists are empty until
    // the person turns Chat on in the dock's Settings. Chat says so plainly and asks the dock to show them.)
    await step(`G1: before anything is allowed, ${alice} presses Video call: a screen says that no app may use the microphone and camera until she allows it, and where; NO CALL IS STARTED; "Open Settings" has the DOCK show its own Settings, where she turns Chat on; from Chat's next opening the frame may ask`, async () => {
        const before = await F(A).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
        hold(before[0] === false && before[1] === false, `the frame's policy before any grant: ${JSON.stringify(before)}`);
        await at(A, "call-video").click();
        await wait(A, "the screen", () => at(A, "media-refused").isVisible(), 15000);
        const said = await textOf(A, "media-refused");
        hold((await attr(A, "media-refused", "data-kind")) === "blocked", `the screen's kind: ${await attr(A, "media-refused", "data-kind")}`);
        hold(said.includes("Chat may not use the microphone and the camera here") && said.includes("No app may use them until you allow it") && said.includes("May use the camera and microphone") && said.includes("No call was started") && said.includes("Open Settings"), `it says: ${said}`);
        await shot(A, "g1-blocked-alice");
        await sleep(2000);
        hold(!(await has(A, "call")) && (await noLive(A)) && !(await has(B, "call-incoming")), "a call was started all the same");
        await at(A, "media-refused-settings").click();
        const sw = A.page.locator('#panel-me [data-do="media"][data-app="chat"]');
        await until("the dock's Settings, with Chat under the camera and microphone", () => sw.isVisible(), 15000);
        const off = flat(await sw.innerText());
        hold((await sw.getAttribute("aria-checked")) === "false", `Chat's switch before she pressed: ${await sw.getAttribute("aria-checked")}`);
        await shot(A, "g1-settings-alice");
        await switchesReady(A);
        await sw.click();
        await until("the switch on", async () => (await A.page.locator('#panel-me [data-do="media"][data-app="chat"]').getAttribute("aria-checked")) === "true", 15000);
        const on = flat(await A.page.locator('#panel-me [data-do="media"][data-app="chat"]').innerText());
        await A.page.keyboard.press("Escape");
        // (Nothing changed for the frame that is open: the grant holds from the next time Chat is opened.)
        const still = await F(A).evaluate(() => document.featurePolicy?.allowsFeature("microphone"));
        hold(still === false, `the open frame's policy changed at once: ${still}`);
        await sleep(3000);
        await closeChat(A);
        await openChat(A);
        await openConv(A, conv);
        const after = await F(A).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
        hold(after[0] === true && after[1] === true, `the frame's policy after the grant and a new opening: ${JSON.stringify(after)}`);
        return `policy before ${JSON.stringify(before)}; the screen: "${said}"; the dock's row: "${off}" -> "${on}"; policy after ${JSON.stringify(after)}`;
    });
    await step(`G2: ${alice}'s list says "Chat does not ring while it is closed", and where to allow it; "Open Settings" has the dock show its Settings; she turns Chat on under "May reach you when closed" (messages only): the notice now says only that a call does not ring; she turns "May ring you" on and the notice goes by itself`, async () => {
        if (!(await has(A, "reach-notice")) && (await has(A, "back"))) await at(A, "back").click();
        await wait(A, "the notice", () => at(A, "reach-notice").isVisible(), 15000);
        const said = await textOf(A, "reach-notice");
        hold(said.includes("Chat does not ring while it is closed") && said.includes("May ring you") && said.includes("May reach you when closed") && said.includes("Open Settings"), `it says: ${said}`);
        const asks = () => F(A).evaluate(async () => { const { dock } = await import("/common/common-lib.js"); return [await dock.peer.reachesClosed(), await dock.ring.allowed()]; });
        hold(JSON.stringify(await asks()) === "[false,false]", `unasked, the dock says Chat is reached or may ring: ${JSON.stringify(await asks())}`);
        await shot(A, "g2-reach-alice");
        await at(A, "reach-settings").click();
        const reach = A.page.locator('#panel-me [data-do="reach"][data-app="chat"]');
        await until("the dock's Settings, with Chat under May reach you when closed", () => reach.isVisible(), 15000);
        hold((await reach.getAttribute("aria-checked")) === "false" && (await A.page.locator('#panel-me [data-do="ring"][data-app="chat"]').getAttribute("aria-checked")) === "false", "a switch of Chat's was on before she pressed");
        await switchesReady(A);
        await reach.click();
        await until("the switch on", async () => (await A.page.locator('#panel-me [data-do="reach"][data-app="chat"]').getAttribute("aria-checked")) === "true", 15000);
        await A.page.keyboard.press("Escape");
        await wait(A, "the shorter notice", async () => (await attr(A, "reach-notice", "data-reached")) === "1", 15000);
        const shorter = await textOf(A, "reach-notice");
        hold(shorter.includes("Messages reach you while Chat is closed, but a call does not ring."), `it says: ${shorter}`);
        hold(JSON.stringify(await asks()) === "[true,false]", `the dock says: ${JSON.stringify(await asks())}`);
        await at(A, "reach-settings").click();
        const ring = A.page.locator('#panel-me [data-do="ring"][data-app="chat"]');
        await until("the dock's Settings", () => ring.isVisible(), 15000);
        await switchesReady(A);
        await ring.click();
        await until("the switch on", async () => (await A.page.locator('#panel-me [data-do="ring"][data-app="chat"]').getAttribute("aria-checked")) === "true", 15000);
        await A.page.keyboard.press("Escape");
        await wait(A, "the notice to go", async () => !(await has(A, "reach-notice")), 15000);
        hold(JSON.stringify(await asks()) === "[true,true]", `the dock says: ${JSON.stringify(await asks())}`);
        await openConv(A, conv);
        return `the notice: "${said}"; with reach only: "${shorter}"`;
    });
    await step(`G3: ${bob} and ${carol} allow the camera and microphone in Home's Settings themselves and open Chat again; the channel between ${alice} and ${bob} is verified again`, async () => {
        const said = [];
        for (const [d, c] of [[B, conv], [C, convAC]]) {
            said.push(await mediaSwitch(d, true));
            await closeChat(d);
            await openChat(d);
            await openConv(d, c);
            const now = await F(d).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
            hold(now[0] === true && now[1] === true, `${d.label}'s frame policy: ${JSON.stringify(now)}`);
        }
        await until("the channel, verified on both", async () => (await verifiedTo(A, bob)) && (await verifiedTo(B, alice)), 60000, 200);
        return said.join(" / ");
    });
    if (UPTO < 1) throw new Error("stopped (UPTO)");

    // ================================================================ 1: a video call of two
    if (FROM <= 1) {
    await step(`K1: ${alice} presses Video call: it rings on ${bob}'s device (a sheet with who calls and the answers) and she sees "Calling…"`, async () => {
        for (const d of [A, B]) await settled(d);
        measured.meter1 = await meter([A, B]);
        measured.t1 = Date.now();
        await at(A, "call-video").click();
        await wait(A, "the call's screen", async () => (await callState(A)) === "ringing-out", 20000, 50);
        await rings(B);
        measured.rang = Date.now() - measured.t1;
        const sheet = await textOf(B, "call-incoming");
        hold(sheet.includes(`@${alice}`) && sheet.includes("Incoming video call") && sheet.includes("Decline") && sheet.includes("Audio only") && sheet.includes("Accept"), `the sheet says: ${sheet}`);
        hold((await textOf(A, "call-said")) === "Calling…", `she sees "${await textOf(A, "call-said")}"`);
        hold(!(await has(A, "call-verified")) && !(await has(B, "call-verified")), `"verified" is said before there is a connection`);
        // (Nothing is sent before the answer: she has no connection that carries anything.)
        const early = await statsOf(A);
        hold(early.every((s) => s.outAudioPackets === 0 && s.outVideoFrames === 0), `media was sent while it rang: ${JSON.stringify(early)}`);
        await shot(B, "k1-incoming-bob");
        await shot(A, "k1-calling-alice");
        // NOTHING OF THE CALL IS IN THE DOCK'S BAR: the dock's own document says nothing of it.
        const dock = flat(await B.page.locator("body").innerText());
        hold(!/Incoming|Decline|Accept/.test(dock), `the dock's own page says: ${dock.slice(0, 200)}`);
        return `rang ${measured.rang} ms after the press; the sheet: "${sheet}"`;
    });
    await step(`K1: ${bob} accepts: both screens say "verified" and count the time; sound and pictures FLOW BOTH WAYS; the pair in use is host/host, with no ICE server`, async () => {
        await at(B, "call-accept").click();
        await active(A);
        await active(B);
        measured.up = Date.now();
        const [a] = await flows(A, 1, true);
        const [b] = await flows(B, 1, true);
        hold(a.pair === "host/host" && b.pair === "host/host", `the candidate pairs: ${a.pair}, ${b.pair}`);
        hold(a.servers === 0 && b.servers === 0, `ICE servers were given: ${a.servers}, ${b.servers}`);
        for (const d of [A, B]) {
            hold((await attr(d, "call-route", "data-route")) === "direct" && (await textOf(d, "call-route")) === "Direct", `${d.label}'s route: ${await textOf(d, "call-route")}`);
            hold((await attr(d, "call-tile", "data-picture")) === "1", `${d.label} shows no picture of the other`);
            hold(await at(d, "call-self").isVisible(), `${d.label} does not show its own camera`);
            hold(/^\d+:\d\d$/.test(await textOf(d, "call-said")), `${d.label}'s time: ${await textOf(d, "call-said")}`);
            // (THE PLAIN LINE ABOUT NO RELAY IS NOT SHOWN where the list is simply empty by design.)
            hold(!(await has(d, "call-no-relay")), `${d.label} says there is no relay, where none was asked for`);
            // The sound is played (an element apart from the screen), and the picture has a size.
            const plays = await F(d).evaluate(() => ({ sound: [...document.querySelectorAll('[data-testid="call-sound"]')].map((a) => !a.paused && a.srcObject?.getAudioTracks().length), picture: [...document.querySelectorAll('[data-testid="call-remote"]')].map((v) => [v.videoWidth, v.videoHeight]) }));
            hold(plays.sound.length === 1 && plays.sound[0] === 1 && plays.picture[0]?.[0] > 0, `${d.label} plays: ${JSON.stringify(plays)}`);
            measured[`plays${d.label}`] = plays;
        }
        // What is pressed: the round controls are 56 px, their words under them.
        const controls = await at(A, "call").locator(".call-control").evaluateAll((all) => all.map((c) => [c.querySelector(".call-word").innerText, Math.round(c.querySelector(".call-round").getBoundingClientRect().width), Math.round(c.getBoundingClientRect().height)]));
        hold(controls.every((c) => c[1] >= 44 && c[2] >= 44), `a control is under 44 px: ${JSON.stringify(controls)}`);
        hold(!(await has(A, "call-flip")), "Flip is offered with one camera");
        measured.outputs = (await has(A, "call-output")) ? "a button for where the sound goes (this Chromium has setSinkId and more than one output)" : (await has(A, "call-no-output")) ? `the line "${await textOf(A, "call-no-output")}"` : "no button (one output only)";
        await shot(A, "k1-call-wide-light-alice");
        await B.page.setViewportSize({ width: 390, height: 844 });
        await B.page.emulateMedia({ colorScheme: "dark" });
        await sleep(600);
        hold(await at(B, "call").isVisible(), "the call's screen is not shown on the narrow frame");
        const box = await at(B, "call").boundingBox();
        hold(box.width >= 388 && box.height >= 700, `on a phone the call's screen is ${box.width}x${box.height}`);
        await shot(B, "k1-call-narrow-dark-bob");
        await B.page.setViewportSize({ width: 1280, height: 800 });
        await B.page.emulateMedia({ colorScheme: "light" });
        return `${words(alice, a)} | ${words(bob, b)} | pair ${a.pair}, ICE servers ${a.servers}; picture on ${bob}'s screen ${measured.playsbob.picture[0].join("x")}; controls ${JSON.stringify(controls)}; sound output: ${measured.outputs}`;
    });
    await step(`K1: ${alice} MUTES: her connection sends no more sound and ${bob}'s screen says she is muted; unmuted, it flows again`, async () => {
        await at(A, "call-mute").click();
        await wait(B, "muted on bob's tile", async () => (await F(B).locator('[data-testid="call-tile"] [aria-label="muted"]').count()) > 0, 10000);
        await sleep(600);
        const [quiet] = await moved(A);
        const [heard] = await moved(B);
        hold(quiet.outAudioPackets === 0, `muted, she sent ${quiet.outAudioPackets} audio packets in 2.5 s`);
        hold(quiet.outVideoFrames > 0, "her pictures stopped with her sound");
        await at(A, "call-mute").click();
        const [again] = await wait(A, "sound again", async () => ((await moved(A, 1500))[0].outAudioPackets > 0 ? moved(A) : undefined), 15000);
        return `muted: she sent +${quiet.outAudioPackets} audio packets and +${quiet.outVideoFrames} video frames in 2.5 s, he received +${heard.inAudioPackets} audio packets; unmuted: +${again.outAudioPackets} audio packets`;
    });
    await step(`K1: ${alice} turns her CAMERA OFF: no more frames are sent, ${bob}'s screen shows her face in place of the picture; on again, they flow`, async () => {
        await at(A, "call-camera").click();
        await wait(B, "her face on his screen", async () => (await attr(B, "call-tile", "data-picture")) === "0", 10000);
        await sleep(600);
        const [off] = await moved(A);
        const [seen] = await moved(B);
        hold(off.outVideoFrames === 0, `camera off, she sent ${off.outVideoFrames} frames in 2.5 s`);
        hold(off.outAudioPackets > 0, "her sound stopped with her camera");
        hold(!(await has(A, "call-self")), "her own picture is still shown");
        await at(A, "call-camera").click();
        await wait(B, "her picture again", async () => (await attr(B, "call-tile", "data-picture")) === "1", 15000);
        const [on] = await wait(A, "frames again", async () => ((await moved(A, 1500))[0].outVideoFrames > 0 ? moved(A) : undefined), 15000);
        return `camera off: she sent +${off.outVideoFrames} frames, he decoded +${seen.inVideoFrames}; on again: +${on.outVideoFrames} frames sent in 2.5 s`;
    });
    await step(`K1: looking at another conversation the call is a BAR that leads back; the sound goes on`, async () => {
        await openConv(A, convAC);
        await wait(A, "the bar", () => at(A, "call-mini").isVisible(), 10000);
        hold(!(await has(A, "call")), "the call's screen is still shown");
        const bar = await textOf(A, "call-mini");
        hold(bar.includes(`@${bob}`) && /\d+:\d\d/.test(bar), `the bar says: ${bar}`);
        const [m] = await moved(A);
        hold(m.inAudioPackets > 0 && m.outAudioPackets > 0, "the sound stopped when the call was put away");
        const plays = await F(A).evaluate(() => [...document.querySelectorAll('[data-testid="call-sound"]')].map((a) => !a.paused));
        hold(plays.length === 1 && plays[0], `the sound's element: ${JSON.stringify(plays)}`);
        await shot(A, "k1-bar-alice");
        await at(A, "call-show").click();
        await wait(A, "the call's screen again", () => at(A, "call").isVisible(), 10000);
        await openConv(A, conv).catch(() => undefined);
        return `the bar: "${bar}"; meanwhile +${m.inAudioPackets} audio packets received`;
    });
    await step(`K1: ${alice} hangs up: the call ends on both, the camera and microphone are released, and BOTH conversations have the line "Video call, <how long>" with its time`, async () => {
        if (await has(A, "call-show")) await at(A, "call-show").click();
        const talked = Math.round((Date.now() - measured.up) / 1000);
        await at(A, "call-end").click();
        const saidA = await ended(A, "");
        const saidB = await ended(B, "");
        await openConv(A, conv);
        await openConv(B, conv);
        const lineA = await lastLine(A, "answered");
        const lineB = await lastLine(B, "answered");
        for (const [d, line] of [[A, lineA], [B, lineB]]) {
            hold(/^Video call, (\d+ min )?\d+ s$/.test(line[1]), `${d.label}'s line: ${line[1]}`);
            hold(/\d\d:\d\d$/.test(line[2]), `${d.label}'s line has no time: ${line[2]}`);
            const secs = line[1].match(/(?:(\d+) min )?(\d+) s/);
            const was = Number(secs[1] ?? 0) * 60 + Number(secs[2]);
            hold(Math.abs(was - talked) <= 6, `${d.label}'s line says ${was} s; the walk counted ${talked} s`);
            hold((await statsOf(d)).length === 0, `${d.label} still has a connection of the call`);
            hold(await noLive(d), `${d.label}'s plugin still has a call`);
        }
        const m = await measured.meter1();
        measured.cost1 = costWords(m);
        hold(free(m), `THE CALL COST SOMETHING: ${costWords(m)}`);
        return `"${saidA}" / "${saidB}"; lines: ${alice} "${lineA[2]}", ${bob} "${lineB[2]}" (the walk counted ${talked} s); THE WHOLE CALL, from the press to the lines: ${measured.cost1}`;
    });
    }
    if (UPTO < 2) throw new Error("stopped (UPTO)");

    // ================================================================ 2: a voice call, made a video call
    if (FROM <= 2) {
    await step(`K2: ${bob} presses Voice call, ${alice} accepts: sound both ways and NO picture; then ${bob} turns his camera on and his picture arrives (no new connection); ${alice} hangs up: "Call, <how long>"`, async () => {
        for (const d of [A, B]) await clear(d);
        await at(B, "call-audio").click();
        await rings(A);
        const sheet = await textOf(A, "call-incoming");
        hold(sheet.includes("Incoming call") && !sheet.includes("Audio only"), `the sheet: ${sheet}`);
        await at(A, "call-accept").click();
        await active(A);
        await active(B);
        const [a] = await flows(A, 1, false);
        const [b] = await flows(B, 1, false);
        hold(a.now.inVideoFrames === 0 && b.now.inVideoFrames === 0 && a.now.outVideoFrames === 0 && b.now.outVideoFrames === 0, `a voice call carried pictures: ${JSON.stringify([a.now, b.now])}`);
        hold((await attr(A, "call-tile", "data-picture")) === "0" && !(await has(B, "call-self")), "a voice call shows a picture");
        const made = (await F(B).evaluate(() => window.__walkPcs.length));
        await at(B, "call-camera").click();
        await wait(A, "his picture", async () => (await attr(A, "call-tile", "data-picture")) === "1", 15000);
        const [up] = await wait(A, "his frames", async () => ((await moved(A, 1500))[0].inVideoFrames > 0 ? moved(A) : undefined), 15000);
        hold((await F(B).evaluate(() => window.__walkPcs.length)) === made, "a new connection was made for the picture");
        hold(await at(B, "call-self").isVisible(), "he does not see his own camera");
        hold(up.outVideoFrames === 0, "her camera went on with his");
        await at(A, "call-end").click();
        await ended(A, "");
        await ended(B, "");
        const line = await lastLine(B, "answered");
        hold(/^Call, /.test(line[1]), `the line: ${line[1]}`);
        return `voice: ${words(alice, a)}; after his camera went on she decoded +${up.inVideoFrames} frames in 2.5 s and sent +${up.outVideoFrames}; line "${line[1]}"`;
    });
    }
    if (UPTO < 3) throw new Error("stopped (UPTO)");

    // ================================================================ 3: two devices of the callee
    if (FROM <= 3) {
    await step(`K3: ${bob} signs in on a SECOND device and opens Chat there`, async () => {
        await signIn(B2, bob);
        await openChat(B2);
        // (THE ACCOUNT allowed the camera and microphone, on its first device; the setting is in its files. A new
        // device has only the defaults until that file is read, and the dock makes no app frame before it was:
        // the very first frame of Chat here may ask.)
        const first = await F(B2).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
        hold(first[0] === true && first[1] === true, `the second device's FIRST frame of Chat may not ask for the microphone and camera although the account allowed it (the dock makes no app frame before the account's settings were read): ${JSON.stringify(first)}`);
        measured.b2policy = "allowed at the first opening";
        await until("a verified channel between his two devices", async () => (await channelsOf(B2)).find((c) => c.own && c.verified), 90000, 100);
        await wait(B2, "the conversation's row", () => F(B2).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 60000);
        await openConv(B2, conv);
        // (What became of the calls made before it existed is on it too: the account's state.)
        const lines = await wait(B2, "the earlier calls' lines", async () => ((await callLines(B2)).length >= 2 ? callLines(B2) : undefined), 60000).catch(() => []);
        measured.b2lines = lines.map((l) => l[1]);
        return `the new device shows the earlier calls: ${JSON.stringify(measured.b2lines)}; the camera and microphone on the new device: ${measured.b2policy}`;
    });
    await step(`K3: ${alice} calls: it RINGS ON BOTH of ${bob}'s devices; he accepts on the second; the first stops ringing and says "Answered on another device"; the call is between her and the second`, async () => {
        for (const d of [A, B, B2]) await clear(d);
        const toB2 = !!(await verifiedTo(A, bob).catch(() => null));
        await at(A, "call-video").click();
        await rings(B);
        await rings(B2);
        await shot(B, "k3-rings-bob");
        await at(B2, "call-accept").click();
        const said = await ended(B, "answered-elsewhere");
        hold(said === "Answered on another device", `the first device says: ${said}`);
        hold(!(await has(B, "call-incoming")), "the first device still rings");
        await active(A);
        await active(B2);
        const [a] = await flows(A, 1, true);
        const [b2] = await flows(B2, 1, true);
        hold((await statsOf(B)).length === 0, "the device that did not answer has a connection of the call");
        return `"${said}"; ${words(alice, a)} | ${words("bob2", b2)}${toB2 ? "" : " (she had no verified channel to his account when she called)"}`;
    });
    await step(`K3: ${alice} hangs up; the line is on BOTH of ${bob}'s devices`, async () => {
        await at(A, "call-end").click();
        await ended(B2, "");
        const l2 = await lastLine(B2, "answered");
        await openConv(B, conv);
        const n = (await callLines(B2)).length;
        const l1 = await wait(B, "the line on the device that did not answer", async () => ((await callLines(B)).length === n && (await callLines(B)).at(-1)[0] === "answered" ? (await callLines(B)).at(-1) : undefined), 60000);
        hold(l1[1] === l2[1], `the two devices say "${l1[1]}" and "${l2[1]}"`);
        return `both: "${l1[1]}"`;
    });
    await step(`K3: ${bob} calls from his first device: HIS OWN SECOND DEVICE DOES NOT RING; ${alice} DECLINES: he sees "Declined", and both have the line`, async () => {
        for (const d of [A, B, B2]) await clear(d);
        await at(B, "call-audio").click();
        await rings(A);
        await sleep(3000);
        hold(!(await has(B2, "call-incoming")) && !(await has(B2, "call")), "his own other device shows the call");
        await at(A, "call-decline").click();
        const said = await ended(B, "declined");
        hold(said === "Declined", `he sees: ${said}`);
        const lb = await lastLine(B, "declined");
        const la = await lastLine(A, "declined");
        hold(await noLive(A) && (await statsOf(A)).length === 0 && (await statsOf(B)).length === 0, "something of the declined call is left");
        return `he sees "${said}"; lines: ${bob} "${lb[1]}", ${alice} "${la[1]}"`;
    });
    await step(`K3: ${alice} calls and ${bob} declines on ONE device: the OTHER stops ringing ("Declined on another device"), she sees "Declined"`, async () => {
        for (const d of [A, B, B2]) await clear(d);
        await at(A, "call-audio").click();
        await rings(B);
        await rings(B2);
        await at(B, "call-decline").click();
        const other = await ended(B2, "declined-elsewhere");
        const hers = await ended(A, "declined");
        hold(other === "Declined on another device" && hers === "Declined", `"${other}" / "${hers}"`);
        return `the other device: "${other}"; she: "${hers}"`;
    });
    }
    if (UPTO < 4) throw new Error("stopped (UPTO)");

    // ================================================================ 4: busy, and no answer
    if (FROM <= 4) {
    await step(`K4: while ${alice} and ${bob} talk, ${carol} calls ${alice}: ${carol} sees "Busy", ${alice}'s call goes on and nothing rings over it`, async () => {
        for (const d of [A, B, B2, C]) await clear(d);
        await closeChat(B2);
        await at(A, "call-audio").click();
        await rings(B);
        await at(B, "call-accept").click();
        await active(A);
        await active(B);
        await openConv(C, convAC);
        await at(C, "call-audio").click();
        const said = await ended(C, "busy", 30000);
        hold(said.startsWith("Busy"), `she sees: ${said}`);
        hold(!(await has(A, "call-incoming")), "a second call rings over the first");
        const [a] = await flows(A, 1, false);
        const line = await lastLine(C, "busy");
        await at(A, "call-end").click();
        await ended(B, "");
        await openConv(A, convAC);
        const missed = await lastLine(A, "missed", 30000).catch(() => null);
        await openConv(A, conv);
        return `${carol} sees "${said}" and the line "${line[1]}"; ${alice}'s call went on (+${a.inAudioPackets} audio packets in 2.5 s)${missed ? `; ${alice} has the line "${missed[1]}" in her conversation with ${carol}` : `; ${alice} has no line of it`}`;
    });
    await step(`K4: ${alice} calls and NOBODY ANSWERS: after 45 s she sees "No answer" and ${bob}'s device stops ringing by itself; lines "No answer to your call" and "Missed call"`, async () => {
        for (const d of [A, B, C]) await clear(d);
        const t0 = Date.now();
        await at(A, "call-audio").click();
        await rings(B);
        const hers = await ended(A, "no-answer", 60000);
        const took = Date.now() - t0;
        const his = await ended(B, "missed", 15000);
        hold(took >= 44000 && took <= 52000, `it rang for ${took} ms`);
        hold(hers === "No answer" && his === `Missed call from @${alice}`, `"${hers}" / "${his}"`);
        const la = await lastLine(A, "no-answer");
        const lb = await lastLine(B, "missed");
        hold(la[1] === "No answer to your call" && lb[1] === "Missed call", `lines "${la[1]}" / "${lb[1]}"`);
        hold((await statsOf(A)).length === 0 && (await noLive(A)) && (await noLive(B)), "something of the call is left");
        return `it rang ${(took / 1000).toFixed(1)} s; she: "${hers}", he: "${his}"; lines "${la[2]}" / "${lb[2]}"`;
    });
    }
    if (UPTO < 5) throw new Error("stopped (UPTO)");

    // ================================================================ 5: the microphone and the camera cannot be had
    if (FROM <= 5) {
    await step(`P1: ${carol} turns Chat OFF under "May use the camera and microphone" in Home's Settings: a call button shows a screen that says so and how to allow it, and NO CALL IS STARTED`, async () => {
        const off = await mediaSwitch(C, false);
        await closeChat(C);
        await openChat(C);
        await openConv(C, convAC);
        const allowed = await F(C).evaluate(() => [document.featurePolicy?.allowsFeature("microphone"), document.featurePolicy?.allowsFeature("camera")]);
        await at(C, "call-video").click();
        await wait(C, "the screen", () => at(C, "media-refused").isVisible(), 15000);
        const kind = await attr(C, "media-refused", "data-kind");
        const said = await textOf(C, "media-refused");
        hold(kind === "blocked", `the screen is of kind "${kind}" (the frame's policy: ${JSON.stringify(allowed)}): ${said}`);
        hold(said.includes("Chat may not use the microphone and the camera here") && said.includes("May use the camera and microphone") && said.includes("No call was started"), `it says: ${said}`);
        await shot(C, "p1-blocked-carol");
        await sleep(2500);
        hold(!(await has(C, "call")) && (await noLive(C)) && (await statsOf(C)).length === 0, "a call was started all the same");
        hold(!(await has(A, "call-incoming")) && (await noLive(A)), `${alice}'s device rang`);
        await at(C, "media-refused-ok").click();
        const on = await mediaSwitch(C, true);
        await closeChat(C);
        await openChat(C);
        await openConv(C, convAC);
        return `Home's switch: "${off}"; the frame's policy for microphone, camera: ${JSON.stringify(allowed)}; the screen: "${said}"; switched on again: "${on}"`;
    });
    await step(`P2: the browser says no to the microphone (the walk answers getUserMedia as a browser that was refused does): the screen says so and how to allow it, and NO CALL IS STARTED`, async () => {
        await F(C).evaluate(() => sessionStorage.setItem("walk.deny", "1"));
        await at(C, "call-audio").click();
        await wait(C, "the screen", () => at(C, "media-refused").isVisible(), 15000);
        const kind = await attr(C, "media-refused", "data-kind");
        const said = await textOf(C, "media-refused");
        hold(kind === "denied" && said.includes("The browser did not let Chat use the microphone") && said.includes("site settings") && said.includes("No call was started"), `kind "${kind}": ${said}`);
        await shot(C, "p2-denied-carol");
        await sleep(2500);
        hold(!(await has(C, "call")) && (await noLive(C)) && !(await has(A, "call-incoming")) && (await noLive(A)), "a call was started all the same");
        await at(C, "media-refused-ok").click();
        await F(C).evaluate(() => sessionStorage.removeItem("walk.deny"));
        return `the screen: "${said}"`;
    });
    }
    if (UPTO < 6) throw new Error("stopped (UPTO)");

    // ================================================================ 6: a group of three
    let group;
    await step(`G: ${alice} makes a group with ${bob} and ${carol}; all three have it open`, async () => {
        for (const d of [A, B, C]) await clear(d);
        await openChat(A, "/new-group");
        await wait(A, "the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill("Call of three");
        for (const [i, name] of [bob, carol].entries()) {
            if (!(await at(A, "people-filter").isVisible().catch(() => false))) await at(A, "group-add").click();
            await wait(A, "the search", () => at(A, "people-filter").isVisible(), 15000);
            await at(A, "people-filter").fill(name);
            const person = F(A).locator(`[data-testid="person"][data-person="${name}"]`);
            await wait(A, `${name} in the results`, () => person.isVisible(), 20000);
            await person.click();
            await wait(A, `${i + 2} members in the form`, async () => (await at(A, "group-member").count()) === i + 2);
        }
        await at(A, "group-create").click();
        await wait(A, "the sheet", () => at(A, "info").isVisible(), 60000);
        group = new URL(await F(A).evaluate(() => location.href)).pathname.split("/")[2];
        await openChat(A, `/c/${group}`);
        await wait(A, "the group", () => F(A).locator(`[data-testid="conversation"][data-conv="${group}"]`).isVisible(), 30000);
        for (const d of [B, C]) {
            if (await has(d, "back")) await at(d, "back").click().catch(() => undefined);
            await arrives(d, group);
        }
        return `group ${group}`;
    });
    await step(`G: ${alice} starts a group call; ${bob} and ${carol} accept: EVERY PAIR has a verified connection and sound and pictures flow on all of them`, async () => {
        for (const d of [A, B, C]) await settled(d);
        measured.meterG = await meter([A, B, C]);
        await at(A, "call-video").click();
        await rings(B);
        await rings(C);
        const sheet = await textOf(B, "call-incoming");
        hold(sheet.includes("Call of three") && sheet.includes(`@${alice}`), `the sheet: ${sheet}`);
        await at(B, "call-accept").click();
        await at(C, "call-accept").click();
        for (const d of [A, B, C]) await active(d, 3, 60000);
        const out = [];
        for (const d of [A, B, C]) {
            const legs = await flows(d, 2, true);
            hold(legs.every((l) => l.pair === "host/host"), `${d.label}'s pairs: ${legs.map((l) => l.pair)}`);
            hold((await attr(d, "call", "data-parties")) === "3", `${d.label}'s screen counts ${await attr(d, "call", "data-parties")}`);
            out.push(`${d.label}: ${legs.map((l) => `+${l.inAudioPackets} audio packets, +${l.inVideoFrames} frames in`).join(" and ")}`);
        }
        await shot(A, "g-call-of-three-alice");
        return out.join(" | ");
    });
    await step(`G: ${carol} LEAVES: ${alice} and ${bob} go on with each other; ${carol}'s group says a call is on, and "Join" brings her back in`, async () => {
        await at(C, "call-end").click();
        for (const d of [A, B]) {
            await wait(d, "one other in the call", async () => (await at(d, "call-tile").count()) === 1 && (await statsOf(d)).length === 1, 20000);
            await flows(d, 1, true);
        }
        hold((await statsOf(C)).length === 0, `${carol} still has a connection`);
        await wait(C, `"A call is on in this group"`, () => at(C, "call-on").isVisible(), 20000);
        await at(C, "call-join").click();
        for (const d of [A, B, C]) await active(d, 3, 60000);
        const legs = await flows(C, 2, false);
        return `after she left the two still had sound and pictures both ways; back in, ${carol} has ${legs.length} connections with sound (+${legs.map((l) => l.inAudioPackets).join(", +")} packets in 2.5 s)`;
    });
    await step(`G: ${carol} and ${bob} leave, and the call is over for ${alice} who is left alone; the group has the call's line, and THE WHOLE GROUP CALL made no transaction`, async () => {
        // (When the others have left, the call is over for the one who is left: nobody is called by being alone.)
        for (const d of [C, B]) {
            await at(d, "call-end").click({ timeout: 8000 });
            await sleep(500);
        }
        await wait(A, "the call to be over for the one left alone", async () => (await noLive(A)) && !(await has(A, "call")), 20000);
        for (const d of [A, B, C]) await wait(d, "no call", async () => (await noLive(d)) && (await statsOf(d)).length === 0, 20000);
        const line = await lastLine(A, "answered", 30000);
        const m = await measured.meterG();
        measured.costG = costWords(m);
        hold(free(m), `THE GROUP CALL COST SOMETHING: ${costWords(m)}`);
        return `line "${line[1]}"; ${measured.costG}`;
    });
    // ================================================================ W: Chat closed, the dock open: THE DOCK RINGS
    // (The owner: "home should be able to ring for the chat app... if the user grants chat permission to ring".
    // The grant is the person's, in the dock's Settings; the bar and the sound are the dock's own.)
    const atDesktop = async (d, name) => {
        await d.page.goto(`${originOf("home")}/`);
        await until(`${name}'s dock at its desktop`, async () => (await d.page.evaluate(() => window.__home?.account ?? null)) === name && !(await d.page.evaluate(() => window.__home.active)), 30000);
        await sleep(2500);
    };
    const ringBar = C.page.locator("#ring");
    // (For the walk's own account of a failure: what the dock handed each page of hers, by kind and size.)
    await C.context.addInitScript(() => {
        window.__w = [];
        window.addEventListener("message", (event) => {
            const said = event.data;
            if (said && said.dock === 1 && typeof said.type === "string" && /^(peer-|ring|shown|hello)/.test(said.type)) window.__w.push(`${said.type}${said.op ? `.${said.op}` : ""}${said.value !== undefined ? `=${JSON.stringify(said.value)}` : ""}${said.data ? `:${said.data.length ?? said.data.byteLength}` : ""}${said.type === "hello" || said.type === "shown" ? `:${said.shown}` : ""}@${Math.round(performance.now())}`);
        });
    });
    const barReady = () => until("the dock's bar to take a press", () => C.page.evaluate(() => !document.getElementById("ring").classList.contains("hold")), 8000, 50);
    const herCall = async (video = false) => {
        await openConv(A, convAC);
        await clear(A);
        C.log.push(`[walk] ---- ${alice} presses call at ${new Date().toISOString()}`);
        await at(A, video ? "call-video" : "call-audio").click();
        await wait(A, "her call's screen", async () => (await callState(A)) === "ringing-out", 20000, 50);
    };
    const dockRings = async (video = false) => {
        await until(`the dock's own bar at ${carol}`, () => ringBar.isVisible(), 30000, 100).catch(async (e) => {
            const f = F(C);
            const inChat = f && !f.isDetached() ? await f.evaluate(async () => { const { dock, clientPlugin } = await import("/common/common-lib.js"); return { visible: dock.visible(), allowed: await dock.ring.allowed(), reached: await dock.peer.reachesClosed(), calls: await clientPlugin().call("calls", {}).then((all) => all.map((c) => `${c.state}/${c.outgoing ? "out" : "in"}/${c.from}/${c.reason}/${c.call}`), (x) => String(x)) }; }).catch((x) => String(x)) : "no frame of Chat";
            throw new Error(`${e.message}; in ${carol}'s Chat: ${JSON.stringify(inChat)}; her dock: front ${await C.page.evaluate(() => window.__home.active ?? null)}, frames ${JSON.stringify(await C.page.evaluate(() => window.__home.frames))}, held ${JSON.stringify(await C.page.evaluate(() => window.__home.peer?.held ?? "?"))}; what the dock told her Chat: ${JSON.stringify(f && !f.isDetached() ? await f.evaluate(() => window.__w).catch((x) => String(x)) : null)}; her console (${C.log.length} lines) is in ${(fs.writeFileSync(path.join(SHOTS, "w-carol-console.log"), C.log.join("\n")), path.join(SHOTS, "w-carol-console.log"))}`);
        });
        const said = flat(await ringBar.innerText());
        hold(said.startsWith("@chat") && said.includes(video ? `@${alice} is calling, with video. Accept answers without your camera` : `@${alice} is calling.`) && said.includes("Accept") && said.includes("Decline") && said.includes("Stop @chat ringing"), `the bar says: ${said}`);
        // (Nothing was brought to the front by the ring itself, and nothing of Chat's is what rings.)
        hold(!(await C.page.evaluate(() => window.__home.active)), `an app was brought to the front by the ring: ${await C.page.evaluate(() => window.__home.active)}`);
        return said;
    };
    if (FROM <= 9)
    await step(`W1: ${carol}'s dock is open at its desktop, Chat CLOSED, and she has NOT let Chat ring her: ${alice} calls, NOTHING rings or shows at ${carol}, and ${alice}'s call ends by itself with "No answer"`, async () => {
        await atDesktop(C, carol);
        await herCall();
        const t0 = Date.now();
        let showed = "";
        while (Date.now() - t0 < 12000) {
            if (await ringBar.isVisible().catch(() => false)) showed = "the dock's bar";
            if (F(C) && !F(C).isDetached()) showed = showed || "a frame of Chat";
            await sleep(300);
        }
        hold(!showed, `something showed at ${carol}: ${showed}`);
        await wait(A, "her call to end by itself", async () => await noLive(A), 70000, 200);
        const took = Math.round((Date.now() - t0) / 1000);
        const line = (await callLines(A)).at(-1);
        hold(/No answer/.test(line?.[1] ?? ""), `her call's line: ${JSON.stringify(line)}`);
        return `in 12 s at ${carol}: no bar, no frame of Chat; ${alice}'s call ended by itself after ${took} s: "${line[1]}"`;
    });
    await step(`W2: ${carol} lets Chat ring her (Chat's own notice says it cannot, "Open Settings" shows the dock's Settings, "May ring you" turns on and with it "May reach you when closed") and goes back to the desktop; ${alice} calls: THE DOCK RINGS in a bar of its own, naming the app and who it says is calling; ${carol} DECLINES there and ${alice} sees "Declined"`, async () => {
        await openChat(C);
        await wait(C, "the notice", () => at(C, "reach-notice").isVisible(), 20000);
        const notice = await textOf(C, "reach-notice");
        hold(notice.includes("Chat does not ring while it is closed") && notice.includes("May ring you"), `the notice says: ${notice}`);
        await at(C, "reach-settings").click();
        const sw = C.page.locator('#panel-me [data-do="ring"][data-app="chat"]');
        await until("the dock's Settings, with Chat under May ring you", () => sw.isVisible(), 15000);
        hold((await sw.getAttribute("aria-checked")) === "false", `Chat's ring switch before she pressed: ${await sw.getAttribute("aria-checked")}`);
        // (CHAT CHOSE WHEN THESE SETTINGS CAME UP: a press that lands at once, as one already on its way to Chat's
        // own button would, gives nothing.)
        hold(await C.page.evaluate(() => document.getElementById("panel-me").classList.contains("hold")), "the switches were not held when the Settings came up at Chat's asking");
        await sw.click();
        await sleep(300);
        hold((await C.page.locator('#panel-me [data-do="ring"][data-app="chat"]').getAttribute("aria-checked")) === "false", "A PRESS THAT LANDED AS THE SETTINGS CAME UP GAVE CHAT THE GRANT");
        await switchesReady(C);
        await C.page.locator('#panel-me [data-do="ring"][data-app="chat"]').click();
        await until("ring on, and reach with it", async () => (await C.page.locator('#panel-me [data-do="ring"][data-app="chat"]').getAttribute("aria-checked")) === "true" && (await C.page.locator('#panel-me [data-do="reach"][data-app="chat"]').getAttribute("aria-checked")) === "true", 15000);
        const row = flat(await C.page.locator('#panel-me [data-do="ring"][data-app="chat"]').innerText());
        await shot(C, "w2-settings-carol");
        await C.page.keyboard.press("Escape");
        await wait(C, "the notice to go", async () => !(await has(C, "reach-notice")), 15000);
        await sleep(4000);
        await atDesktop(C, carol);
        await herCall();
        const t0 = Date.now();
        const said = await dockRings();
        const rang = Date.now() - t0;
        const sound = await ringBar.getAttribute("data-sound");
        const title = await C.page.title();
        hold(title === `@chat: @${alice} is calling`, `the tab's title while it rings: ${title}`);
        await shot(C, "w2-ring-carol");
        // (CHAT CHOSE WHEN THE BAR CAME UP: a press that lands at once does nothing; a moment later it does.)
        if (await C.page.evaluate(() => document.getElementById("ring").classList.contains("hold"))) {
            await C.page.locator('#ring [data-do="ring-accept"]').click();
            await sleep(200);
            hold((await ringBar.isVisible()) && !(await C.page.evaluate(() => window.__home.active)), "A PRESS THAT LANDED AS THE BAR CAME UP ACCEPTED THE CALL");
        }
        await barReady();
        await C.page.locator('#ring [data-do="ring-decline"]').click();
        await until("the bar to go", async () => !(await ringBar.isVisible()), 10000);
        const hers = await ended(A, "declined", 30000);
        hold((await C.page.title()) !== title, "the tab's title still says somebody is calling");
        return `the dock's row: "${row}"; rang ${rang} ms after her press; the bar: "${said}"; sound started by the dock: ${sound} (this page had a press of hers); the tab's title: "${title}"; she declined in the bar: ${alice} sees "${hers}"`;
    });
    await step(`W3: ${alice} calls again, WITH VIDEO; the bar says so and that Accept answers without her camera; ${carol} presses ACCEPT in the dock's bar: Chat comes to the front INTO THE CALL, verified, with sound both ways and NOTHING OF HER CAMERA sent`, async () => {
        await clear(A);
        await atDesktop(C, carol);
        await herCall(true);
        await dockRings(true);
        await barReady();
        await C.page.locator('#ring [data-do="ring-accept"]').click({ timeout: 8000 }).catch(async (e) => {
            const f = F(C);
            throw new Error(`${e.message.split("\n")[0]}; the dock heard: ${JSON.stringify(await C.page.evaluate(() => window.__w))}; her Chat heard: ${JSON.stringify(f && !f.isDetached() ? await f.evaluate(() => window.__w).catch((x) => String(x)) : null)}`);
        });
        await until("Chat in front", async () => (await C.page.evaluate(() => window.__home.active)) === "chat", 15000);
        hold(!(await ringBar.isVisible()), "the bar stayed after Accept");
        await active(A);
        await active(C);
        await flows(A, 1, false);
        await flows(C, 1, false);
        // (ONE PRESS IN THE DOCK DID NOT SEND HER CAMERA: the call had video, and nothing of hers goes out but sound.)
        const hers = await moved(C);
        hold(hers.every((leg) => leg.outVideoFrames === 0 && leg.now.outVideoFrames === 0), `${carol}'s camera went out after the dock's Accept: ${JSON.stringify(hers.map((leg) => leg.now.outVideoFrames))}`);
        await shot(C, "w3-accepted-carol");
        await at(A, "call-end").click();
        for (const d of [A, C]) await wait(d, "no call", async () => (await noLive(d)) && (await statsOf(d)).length === 0, 20000);
        return `accepted in the dock's bar: the call was active and verified on both, sound flowed both ways, and no picture of hers went out`;
    });
    await step(`W4: ${alice} calls once more; ${carol} presses "Stop @chat ringing": the ring stops, the bar says what was done and where to undo it, and Chat's switch under "May ring you" is off`, async () => {
        await clear(A);
        await atDesktop(C, carol);
        await herCall();
        await dockRings();
        await barReady();
        await C.page.locator('#ring [data-do="ring-off"]').click();
        await until("the bar to say what was done", async () => flat(await ringBar.innerText()).includes("may no longer ring you"), 10000);
        const said = flat(await ringBar.innerText());
        hold(said.startsWith("@chat") && said.includes("may still reach you while it is closed") && said.includes("May ring you") && said.includes("May reach you when closed") && said.includes("Settings") && !said.includes("Accept"), `the bar says: ${said}`);
        await C.page.locator('#ring [data-do="ring-settings"]').click();
        const sw = C.page.locator('#panel-me [data-do="ring"][data-app="chat"]');
        await until("the dock's Settings", () => sw.isVisible(), 15000);
        hold((await sw.getAttribute("aria-checked")) === "false", `Chat's ring switch after the press: ${await sw.getAttribute("aria-checked")}`);
        hold(!(await ringBar.isVisible()), "the bar stayed");
        await C.page.keyboard.press("Escape");
        if (await has(A, "call-end")) await at(A, "call-end").click();
        await wait(A, "her call to be over", async () => await noLive(A), 30000);
        return `the bar: "${said}"`;
    });

    skip("a group of more than four is told that calls are limited to 4", "not walked (it needs two more accounts): the plugin's tests refuse a fifth, the page's test reads the words");
    skip("a connection whose fingerprint is not the signed one is refused", "not walked (one browser cannot be made to connect with a certificate other than its own): the plugin's test `a_connection_with_somebody_in_the_middle_is_refused_at_both_ends_and_nothing_is_verified` and the page's media test");

    const errors = [A, B, C, B2].flatMap((d) => errorsOf(d).map((e) => `${d.label}: ${e}`)).filter((e) => !/favicon|ERR_ABORTED/.test(e));
    if (errors.length) note(`errors the pages said (${errors.length}): ${[...new Set(errors)].slice(0, 12).join(" | ")}`);
    for (const d of [A, B, C, B2]) if (d.notApplied.length) note(`${d.label}: transactions that were not applied: ${d.notApplied.join(" | ")}`);
    for (const name of [alice, bob, carol]) saidAsked(name);
} catch (e) {
    if (!/^stopped/.test(String(e.message))) say(false, "the walk", String(e.stack ?? e).slice(0, 800));
    else console.log(`     ${e.message}`);
} finally {
    for (const d of devices) await d.close().catch(() => undefined);
    await browser.close().catch(() => undefined);
}
console.log(failed ? `\n${failed} FAILED` : "\nALL PASSED");
process.exit(failed ? 1 : 0);
