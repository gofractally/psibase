// sizes.mjs: WHAT A MESSAGE BY THE MAILBOX COSTS, BY ITS LENGTH. A measurement, not a test: it prints a table.
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/sizes.mjs
//   HIDE=off ... : both first turn "Hide message length" OFF in Chat's Settings (the default is on)
//
// Two new accounts in a headless Chromium through the Home dock, against the scratch chain. The recipient's Chat
// is CLOSED, so every message is one transaction (chat.send). For texts of 1 to 4000 characters of plain prose:
// the sender's fuel (from a quiet chain), the bytes posted, and the stored size of the mail: the length of the
// `body` argument of chat.send read from the pushed transaction's trace. Then a read receipt and a reaction.
// It fits a straight line (fuel against stored bytes) and, by arithmetic only, says what padding the plaintext
// to Mail's ladder would add. To be run again when padding is built. The helpers are those of calls.mjs.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

import { launch, newDevice, signUp, signIn, openApp, appFrame, fund, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/sizes";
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



// ------------------------------------------------------------------ what a transaction was, in bytes

/** Every transaction the device pushes from here on: the bytes posted, and each `chat.send` in it with its `body`'s length. */
const weighs = (d) => {
    d.sent = [];
    const posted = new Map();
    d.context.on("request", (r) => {
        if (r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) posted.set(r, r.postDataBuffer()?.length ?? 0);
    });
    d.context.on("response", async (r) => {
        if (!new URL(r.url()).pathname.endsWith("/push_transaction")) return;
        const reply = await r.json().catch(() => null);
        const actions = [];
        const walk = (x) => {
            if (!x || typeof x !== "object") return;
            if (typeof x.service === "string" && typeof x.method === "string" && typeof x.rawData === "string") actions.push(x);
            for (const v of Array.isArray(x) ? x : Object.values(x)) walk(v);
        };
        walk(reply?.trace);
        const own = actions.filter((a) => a.service === "chat");
        d.sent.push({ at: Date.now(), posted: posted.get(r.request()) ?? 0, outcome: reply?.outcome ?? `HTTP ${r.status()}`, actions: own.map((a) => ({ method: a.method, args: a.rawData.length / 2, ...(a.method === "send" ? sendArgs(a.rawData) : {}) })) });
    });
};
/**
 * The arguments of `chat.send(to, ttl, body)` as the transaction's trace carries them (pssz: a u32 that is the size
 * of the fixed part, then the fields, an offset counted from the first field for each list; a list has no count
 * of its own, it ends where the next thing begins). `body` is THE BYTES THE SERVICE STORES (its row's `size` is
 * `body.len()`): a frame that names the carrier ("chat", "mail") around chat-core's `Sealed`. Inside `Sealed`:
 * 97 fixed bytes (suite, from, version, nonce, signature, two offsets), 93 bytes for each key it is sealed to, and
 * the ciphertext, which is THE FRAME (schema version 4: a 4-byte count, the packed message, and zeros up to a
 * bucket's length where the sender hides the length) and the AEAD's 16-byte tag. `plain` here is the frame's length.
 */
const sendArgs = (hex) => {
    const b = Buffer.from(hex, "hex");
    if (process.env.RAW) console.log(`     chat.send arguments (${b.length} B): ${process.env.RAW === "all" ? hex : hex.slice(0, 160)}`);
    try {
        const u = (at) => b.readUInt32LE(at);
        const [toAt, bodyAt] = [4 + u(4), 4 + u(12)];
        const sealedAt = bodyAt + 4 + u(bodyAt + 4 + 13);
        const [slotsAt, textAt] = [sealedAt + 4 + u(sealedAt + 4 + 13), sealedAt + 4 + u(sealedAt + 4 + 29)];
        const out = { to: (bodyAt - toAt) / 8, ttl: u(8), body: b.length - bodyAt, slots: (textAt - slotsAt) / 93, plain: b.length - textAt - 16 };
        const carrier = b.subarray(bodyAt + 4 + 17, sealedAt).toString("latin1");
        return { ...out, whole: u(0) === 12 && toAt === 16 && Number.isInteger(out.to) && Number.isInteger(out.slots) && out.slots >= 1 && out.plain > 0 && carrier === "chatmail" };
    } catch {
        return { to: 0, ttl: 0, body: 0, slots: 0, plain: 0, whole: false };
    }
};

// ------------------------------------------------------------------ the texts, and the ladder

const PROSE =
    "The ferry leaves the north quay at seven and takes forty minutes to cross when the tide is with it. Bring the blue folder, the one with the survey of the lower field, and ask Marta whether the mill still wants oak or has gone over to ash. " +
    "We counted eleven herons on the weir yesterday, which is more than anybody remembers. The roof over the workshop was mended on Tuesday; the bill came to less than we feared, though the slates had to come from across the valley. " +
    "If the road is closed again take the track behind the quarry, it is rough but dry, and leave the gate as you found it. Supper is at eight. Nobody has seen the grey cat since the storm, but her bowl is empty every morning, so she is about. ";
/** `n` characters of plain ASCII prose, each text its own (it begins at another place of the passage). */
const prose = (n, turn) => {
    let s = "";
    for (let i = turn * 37; s.length < n; i++) s += PROSE[i % PROSE.length];
    return s.replace(/^ /, "A").replace(/ $/, ".");
};
const LENGTHS = (process.env.LENGTHS ?? "1,5,60,250,500,1000,2000,4000").split(",").map(Number);

/** Mail's ladder: a multiple of 256 bytes up to 4 KiB; above, a multiple of 1/16 of the power of two at or below the length. */
const bucket = (n) => {
    const step = n <= 4096 ? 256 : 2 ** Math.floor(Math.log2(n)) / 16;
    return Math.ceil(n / step) * step;
};
const fit = (points) => {
    const n = points.length;
    const [sx, sy] = [points.reduce((a, p) => a + p[0], 0), points.reduce((a, p) => a + p[1], 0)];
    const [sxx, sxy] = [points.reduce((a, p) => a + p[0] * p[0], 0), points.reduce((a, p) => a + p[0] * p[1], 0)];
    const slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    const fixed = (sy - slope * sx) / n;
    const worst = Math.max(...points.map((p) => Math.abs(p[1] - (fixed + slope * p[0]))));
    return { slope, fixed, worst };
};
const table = (head, rows) => {
    const all = [head, ...rows].map((r) => r.map(String));
    const wide = head.map((_, i) => Math.max(...all.map((r) => r[i].length)));
    return all.map((r) => r.map((c, i) => (i === 0 ? c.padEnd(wide[i]) : c.padStart(wide[i]))).join("  ")).join("\n");
};

const HIDE = (process.env.HIDE ?? "on") !== "off";
/** Chat's own Settings, through the screen: the switch "Hide message length" is put as `on`; what the screen then says. */
const hideLength = async (d, on) => {
    await F(d).locator('[data-testid="nav-settings"]').first().click();
    const toggle = F(d).locator('[data-testid="hide-length"]');
    await wait(d, "the switch", async () => (await toggle.isEnabled().catch(() => false)) || undefined, 20000);
    if (((await toggle.getAttribute("aria-checked")) === "true") !== on) await toggle.click();
    await wait(d, "the switch as set", async () => ((await toggle.getAttribute("aria-checked")) === String(on) && (await toggle.isEnabled())) || undefined, 30000);
    const said = { label: flat(await F(d).locator("#hide-length-label").innerText()), does: flat(await F(d).locator('[data-testid="hide-length-said"]').innerText()), note: flat(await F(d).locator('[data-testid="settings-note"]').innerText().catch(() => "")) };
    await F(d).locator('[data-testid="settings-back"]').click();
    return said;
};
const [alice, bob] = [process.argv[2] ?? testName("sizeal"), process.argv[3] ?? testName("sizebo")];
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}   Hide message length: ${HIDE ? "ON (the default)" : "OFF"}`);
const browser = await launch({ fakeMedia: true, args: (process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean) });
const A = await device(browser, { label: "alice" });
const B = await device(browser, { label: "bob" });
for (const d of [A, B]) weighs(d);
const rows = [];
let conv;

/** One thing done by `d` with the other's Chat closed: what it pushed and what it cost, from a quiet chain. */
const weigh = async (d, what, doIt, expect = 1) => {
    const from = d.sent.length;
    const done = await meter([d]);
    await doIt();
    await until(`${what}: ${expect} transaction(s) of ${d.label}'s`, () => (d.sent.length - from >= expect ? true : undefined), 60000, 200);
    await settled(d).catch(() => undefined);
    const m = await done();
    const txs = d.sent.slice(from);
    const sends = txs.flatMap((t) => t.actions.filter((a) => a.method === "send"));
    return { what, transactions: txs.length, fuel: m.rows[0].cost, did: txs.map((t) => t.actions.map((a) => `chat.${a.method}`).join("+") || "?").join(", "), posted: txs.reduce((n, t) => n + t.posted, 0), bodies: sends.map((s) => s.body), sends, outcomes: txs.map((t) => t.outcome) };
};

try {
    for (const [d, name] of [[A, alice], [B, bob]])
        await step(`0: ${name} signs up and opens Chat`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
        });
    await step(`0: the two add each other in Contacts${HIDE ? "" : `, each turns "Hide message length" OFF in Chat's Settings`}; ${bob}'s Chat is CLOSED from here on, so every message goes by the mailbox`, async () => {
        await addContact(A, bob);
        await addContact(B, alice);
        let said = null;
        for (const d of [B, A]) {
            await openChat(d);
            const done = await meter([d]);
            said = await hideLength(d, HIDE);
            const m = await done();
            hold(m.rows[0].transactions === 0, `the setting cost a transaction: ${costWords(m)}`);
            if (d === B) await closeChat(B);
        }
        conv = await newMessageTo(A, bob);
        return `the screen: "${said.label}": "${said.does}"${said.note ? `; and: "${said.note}"` : ""}; setting it was no transaction`;
    });
    await step(`1: the FIRST message (it carries what a first contact carries)`, async () => {
        const r = await weigh(A, "first message, 9 characters", async () => {
            await sendText(A, "hello bob");
            await wait(A, "the message", async () => (await texts(A)).includes("hello bob"), 20000);
        });
        await sleep(4000);
        rows.push({ ...r, chars: 9, first: true });
        return `${r.transactions} transaction(s) [${r.did}], ${r.fuel?.toFixed(4)} PSI, stored ${r.bodies.join(" + ")} B`;
    });
    for (const [i, n] of LENGTHS.entries())
        await step(`2: a text of ${n} character(s)`, async () => {
            const text = prose(n, i + 1);
            hold(text.length === n && /^[\x20-\x7e]+$/.test(text), "the text is not what was meant");
            const r = await weigh(A, `text of ${n}`, async () => {
                const box = F(A).locator('[data-testid="composer-text"]');
                await box.click();
                await box.fill(text);
                await box.press("Enter");
                await wait(A, "the message in the thread", async () => (await F(A).locator('[data-testid="message"]').count()) >= i + 2, 20000);
            });
            hold(r.transactions === 1 && r.bodies.length === 1 && r.sends[0].whole && r.outcomes[0] === "ok", `not one mail in one transaction: ${JSON.stringify({ ...r, sends: r.sends.length })}`);
            rows.push({ ...r, chars: n });
            return `1 transaction [${r.did}] of ${r.posted} B posted, ${r.fuel?.toFixed(4)} PSI, stored ${r.bodies[0]} B (to ${r.sends[0].to} account(s), kept ${r.sends[0].ttl} s)`;
        });
    let receipt, reaction;
    await step(`3: ${alice}'s Chat CLOSED; ${bob} opens and reads: what his device pushes (the read receipt, and what taking the mail costs)`, async () => {
        await closeChat(A);
        receipt = await weigh(B, "opening and reading", async () => {
            await openChat(B);
            await arrives(B, conv);
            await wait(B, "the last message", async () => (await F(B).locator('[data-testid="message"]').count()) >= LENGTHS.length + 1, 60000);
            await sleep(6000);
        });
        return `${receipt.transactions} transaction(s) [${receipt.did}] of ${receipt.posted} B posted, ${receipt.fuel?.toFixed(4)} PSI; mails stored: ${receipt.bodies.length ? receipt.bodies.map((b) => `${b} B`).join(", ") : "none"}`;
    });
    await step(`4: ${bob} REACTS to a message (${alice}'s Chat still closed: by the mailbox)`, async () => {
        const line = msg(B, "hello bob").first();
        reaction = await weigh(B, "a reaction", async () => {
            await line.locator('[data-testid="message-more"]').click();
            await line.locator('[data-testid="message-actions"] button[aria-label^="React"]').first().click();
            await wait(B, "his own reaction", () => line.locator('[data-testid="reaction"]').isVisible(), 20000);
        });
        return `${reaction.transactions} transaction(s) [${reaction.did}] of ${reaction.posted} B posted, ${reaction.fuel?.toFixed(4)} PSI; stored ${reaction.bodies.map((b) => `${b} B`).join(", ") || "nothing"}`;
    });

    // ---------------------------------------------------------------- the table, the line, the ladder
    const texts2 = rows.filter((r) => !r.first && r.bodies.length === 1 && r.fuel !== null);
    if (texts2.length >= 3) {
        const line = fit(texts2.map((r) => [r.bodies[0], r.fuel]));
        const per100 = line.slope * 100;
        const s0 = texts2[0].sends[0];
        console.log(`\nSTORED SIZE: the length of the \`body\` argument of chat.send, read from the pushed transaction's trace (the service's row holds exactly these bytes and its \`size\` is their count; the query service was not asked). "posted" is the whole signed transaction as posted. "inside" is the frame that is sealed (the ciphertext less its 16-byte tag): a 4-byte count, the packed message, and with the length hidden zeros up to its bucket.`);
        console.log(`a stored mail of two people = inside + ${s0.body - s0.plain} bytes (carrier frame, Sealed's 97 fixed bytes, ${s0.slots} slots of 93, the tag)${HIDE ? "" : `; inside = the text + ${[...new Set(texts2.map((r) => r.sends[0].plain - r.chars))].join(" or ")} bytes (the count, the message's ids, time and framing)`}`);
        console.log(`\nTHE LINE (fuel against stored bytes, ${texts2.length} texts): fuel = ${line.fixed.toFixed(4)} PSI + ${per100.toFixed(4)} PSI per 100 stored bytes (the worst a row is off the line: ${line.worst.toFixed(4)} PSI)`);
        const padded = (s) => {
            const to = bucket(s.plain);
            return { to, extra: to - s.plain, fuel: (to - s.plain) * line.slope };
        };
        console.log(
            "\n" +
                table(
                    ["what", "chars", "tx", "posted B", "stored B", "fuel PSI", "inside B", "its bucket", "+bytes", "+fuel PSI", "+%"],
                    [...rows, { ...receipt, chars: "" }, { ...reaction, chars: "" }].map((r) => {
                        const p = r.sends.length === 1 && r.sends[0].whole ? padded(r.sends[0]) : null;
                        return [r.what, r.chars, r.transactions, r.posted, r.bodies.join("+") || "-", r.fuel === null ? "?" : r.fuel.toFixed(4), ...(p ? [r.sends[0].plain, p.to, p.extra, p.fuel.toFixed(4), r.fuel ? `${((100 * p.fuel) / r.fuel).toFixed(0)}%` : ""] : ["", "", "", "", ""])];
                    }),
                ),
        );
        console.log(`\n"its bucket": the ladder's length for that frame (a multiple of 256 up to 4096; above, of 1/16 of the power of two at or below it); +bytes = bucket - inside; +fuel = +bytes x ${line.slope.toFixed(6)} PSI (the line's slope). ${HIDE ? "With the length HIDDEN every +bytes is 0: the frames ARE their buckets, measured." : "With the length SHOWN this is, by arithmetic, what hiding it would add."}`);
    }
    for (const d of [A, B]) if (d.notApplied.length) note(`${d.label}: transactions that were not applied: ${d.notApplied.join(" | ")}`);
} catch (e) {
    if (!/^stopped/.test(String(e.message))) say(false, "the run", String(e.stack ?? e).slice(0, 800));
    else console.log(`     ${e.message}`);
} finally {
    for (const d of devices) await d.close().catch(() => undefined);
    await browser.close().catch(() => undefined);
}
console.log(failed ? `\n${failed} FAILED` : "\nALL DONE");
process.exit(failed ? 1 : 0);
