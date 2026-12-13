// stage-c.mjs: Chat's stage C in a headless Chromium, through the Home dock, against the scratch chain
// (~/agents/app/forum-build/chat/notes/README.md): DIRECT CHANNELS between devices (a WebRTC data channel that the
// dock's introducer introduces, verified by the plugin's hello and proof), what goes over them with no transaction
// (messages, delivered and read marks, typing, a large picture), the mailbox when the other side is away, two
// devices of one account that become equal, two accounts that are not contacts, and the one fallback: a
// connection introduced by the chain's signal.
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/stage-c.mjs
//
// Four NEW accounts each run, five browser contexts. Everything is pressed and typed in the app's frame and read
// from what the frame shows; the chain is asked directly where a step says so. PASS / FAIL lines; exit 1 on FAIL.
//
// HOW THE WALK LEARNS WHAT THE PAGE DOES NOT SHOW. The page has nothing for a walk in it (no switch, no object on
// its window): it is the build people get. What the plugin says of its connections (`channels`, `status`) the
// walk asks the plugin itself, in the app's frame, through the page library the page was loaded with
// (`/common/common-lib.js`, whose `clientPlugin()` is the frame's one connection to its own app's plugin: the
// same queries the page makes). How a channel travels is the attribute `data-route` of the head's "Direct".
// A DOCK THAT HAS NO INTRODUCER (C7) is played from outside the page: a script the walk puts into the frame
// before the page's own takes the word `peer` out of what the dock's hello says it carries, and the page does
// what it does in any dock without one. A LARGE DESCRIPTION (C5) likewise: a script of the walk's makes the
// browser's own `localDescription` longer by lines no browser reads.
// "ZERO TRANSACTIONS" is said from a quiet chain: every block made meanwhile holds none, no device pushed one,
// and nobody's fuel moved. Pictures: ~/agents/app/forum-build/chat/logs/stage-c/.
//
// ONE MACHINE: every device here is a context of one browser, so the candidates are this machine's own addresses
// and nothing is said of two networks, a NAT, STUN or TURN.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { execFileSync } from "node:child_process";

import { launch, newDevice, signUp, signIn, openApp, appFrame, fund, testName, until, sleep, originOf } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/chat/logs/stage-c";
fs.mkdirSync(SHOTS, { recursive: true });
const UPTO = Number(process.env.UPTO ?? 99);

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

/** A small valid PNG (RGB, random dots, so that it is a few hundred bytes whatever the compression). */
const tinyPng = (width, height) => {
    const raw = Buffer.alloc((width * 3 + 1) * height);
    for (let y = 0; y < height; y++) for (let x = 0; x < width * 3; x++) raw[y * (width * 3 + 1) + 1 + x] = Math.floor(Math.random() * 256);
    const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
        const head = Buffer.alloc(4);
        head.writeUInt32BE(data.length);
        const sum = Buffer.alloc(4);
        sum.writeUInt32BE(zlib.crc32(body) >>> 0);
        return Buffer.concat([head, body, sum]);
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(width, 0);
    header.writeUInt32BE(height, 4);
    header.set([8, 2, 0, 0, 0], 8);
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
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
/**
 * The walk's own script for a device's Chat frames (nothing of the page's): while the frame's `sessionStorage`
 * says `walk.pad`, a description the browser made reads ~6 KB longer (lines of an attribute no browser knows,
 * which every one skips), so that its sealed introduction is more than the introducer passes in one blob.
 */
const padsDescriptions = (d) =>
    d.context.addInitScript(() => {
        if (!location.host.startsWith("chat.") || typeof RTCPeerConnection !== "function") return;
        const real = Object.getOwnPropertyDescriptor(RTCPeerConnection.prototype, "localDescription");
        Object.defineProperty(RTCPeerConnection.prototype, "localDescription", {
            configurable: true,
            get() {
                const made = real.get.call(this);
                if (!made || sessionStorage.getItem("walk.pad") !== "1") return made;
                let pad = "";
                for (let n = 0; n < 75; ++n) pad += `a=x-walk-pad:${String(n).padStart(3, "0")} ${(BigInt(n + 1) * 0x9e3779b97f4a7c15n).toString(36).padEnd(60, "k")}\r\n`;
                return { type: made.type, sdp: made.sdp + pad };
            },
        });
    });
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
const closeChat = (d) => d.page.goto("about:blank");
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

const [alice, bob, carol, dave] = [process.argv[2] ?? testName("chatal"), process.argv[3] ?? testName("chatbo"), process.argv[4] ?? testName("chatca"), process.argv[5] ?? testName("chatda")];
console.log(`accounts: ${alice}, ${bob}, ${carol}, ${dave}   chain: ${originOf("home")}   pictures: ${SHOTS}`);
const browser = await launch({ args: (process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean) });
const A = await device(browser, { label: "alice" });
const B = await device(browser, { label: "bob" });
const measured = {};

const wait = (d, what, fn, ms = 60000, every = 200) => until(what, fn, ms, every);
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
const texts = async (d) => (await F(d).locator('[data-testid="message"] p.text').allInnerTexts()).map(flat);
const type = async (d, text) => {
    const box = F(d).locator('[data-testid="composer-text"]');
    await box.click();
    await box.pressSequentially(text, { delay: 5 });
};
const sendText = async (d, text) => {
    await type(d, text);
    await F(d).locator('[data-testid="composer-text"]').press("Enter");
    return Date.now();
};
const openConv = async (d, conv) => {
    if (await F(d).locator(`[data-testid="conversation"][data-conv="${conv}"]`).count()) return;
    await wait(d, "the conversation's row", () => F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 30000);
    await F(d).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).click();
    await wait(d, "the conversation", () => F(d).locator(`[data-testid="conversation"][data-conv="${conv}"] [data-testid="composer-text"]`).isVisible(), 20000);
};
const routeOf = async (d) => ((await F(d).locator('[data-testid="route"]').count()) ? flat(await F(d).locator('[data-testid="route"]').first().innerText()) : "");
const newMessageTo = async (d, name) => {
    await F(d).locator('[data-testid="nav-new"]').click();
    await F(d).locator('[data-testid="people-filter"]').fill(name);
    const person = F(d).locator(`[data-testid="person"][data-person="${name}"]`);
    await wait(d, `${name} in the picker`, () => person.isVisible());
    await person.click();
    await wait(d, "the conversation", () => F(d).locator('[data-testid="composer-text"]').isVisible());
    return F(d).locator('[data-testid="conversation"]').getAttribute("data-conv");
};
/** Shown on `d` how long after `at`: looked at every 20 ms. */
const shownAfter = async (d, text, at, ms = 20000) => {
    await until(`"${text}" on ${d.label}`, async () => ((await msg(d, text).count()) > 0 ? true : undefined), ms, 20);
    return Date.now() - at;
};
const addContact = async (d, name) => {
    const c = await openApp(d, "contacts");
    await wait(d, "Contacts' Add", () => c.locator('[data-testid="add"]').isVisible());
    await c.locator('[data-testid="add"]').click();
    await c.locator('[data-testid="add-form"] #account').fill(name);
    await c.locator('[data-testid="add-form"] #nickname').fill("");
    await c.locator('[data-testid="add-form"] button[type="submit"]').click();
    await wait(d, "the contact in the list", () => c.locator('[data-testid="contact-row"]').first().isVisible());
};

try {
    // ================================================================ the accounts
    for (const [d, name] of [[A, alice], [B, bob]])
        await step(`0: ${name} signs up and opens Chat (its keys in Chat come from its key roots; nothing is made or published for Chat)`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
            hold(keysOf(name)?.version >= 1, "the chain has no key roots of the account");
        });
    await step(`0: ${alice} and ${bob} add each other in the Contacts app`, async () => {
        await addContact(A, bob);
        await addContact(B, alice);
    });
    let conv;
    await step(`0: ${alice} writes "hello bob" while ${bob}'s Chat is not open: by the mailbox; ${bob} opens Chat, has it, and it is Read`, async () => {
        await closeChat(B);
        await openChat(A);
        conv = await newMessageTo(A, bob);
        await sendText(A, "hello bob");
        await wait(A, "Sent", async () => ["sent", "delivered", "read"].includes(await stateOf(A, "hello bob")), 30000);
        await openChat(B);
        // (Chat does not read Contacts unasked, so a first message is a request even from a contact: he accepts it.)
        const request = F(B).locator('[data-testid="request-row"]');
        const row = F(B).locator(`[data-testid="conv-row"][data-conv="${conv}"]`);
        const how = await wait(B, "the request or the conversation", async () => ((await request.count()) ? "a request, which he accepts" : (await row.count()) ? "a conversation" : undefined), 60000);
        if (how.startsWith("a request")) await request.first().locator("button", { hasText: /^Accept$/ }).click();
        await openConv(B, conv);
        await wait(B, "the message", async () => (await texts(B)).includes("hello bob"), 30000);
        await wait(A, "Read", async () => (await stateOf(A, "hello bob")) === "read", 60000);
        return `conversation ${conv}; on ${bob}'s page it came as ${how}`;
    });
    if (UPTO < 1) throw new Error("stopped (UPTO)");

    // ================================================================ 1: the channel
    await step(`C1: both pages closed and opened again: a verified channel comes up between ${alice} and ${bob} with ZERO TRANSACTIONS`, async () => {
        await settled(A);
        await settled(B);
        await closeChat(A);
        await closeChat(B);
        const inbox0 = [inboxOf(A).length, inboxOf(B).length];
        const done = await meter([A, B]);
        const start = Date.now();
        await openChat(A);
        const t0 = Date.now();
        await B.page.goto(`${originOf("home")}/@chat/`);
        const atB = await until("the channel, verified, on bob's device", () => verifiedTo(B, alice, "", start), 60000, 50);
        measured.openToVerified = Date.now() - t0;
        const atA = await until("the channel, verified, on alice's device", () => verifiedTo(A, bob, "", start), 20000, 50);
        hold(atA.via === "provider" && atB.via === "provider" && atA.cid === atB.cid && !atA.own, `the channels: ${JSON.stringify([atA, atB])}`);
        const status = await chatSays(A, "status");
        hold(status.introducer === "provider", `introducer: ${status.introducer}`);
        // (The channel is up sooner than three blocks are made now that the first open reads no file: the meter watches at least three.)
        await sleep(Math.max(0, 4000 - (Date.now() - start)));
        measured.connect = await done();
        measured.introBytes = { [A.label]: { out: atA.intro_out, in: atA.intro_in }, [B.label]: { out: atB.intro_out, in: atB.intro_in } };
        const inbox1 = [inboxOf(A).length, inboxOf(B).length];
        hold(free(measured.connect), `it cost something: ${costWords(measured.connect)}`);
        hold(JSON.stringify(inbox0) === JSON.stringify(inbox1) && inbox1.every((n) => n === 0), `mail rows on the chain: before ${inbox0}, after ${inbox1}`);
        return `${measured.openToVerified} ms from the address of ${bob}'s page being asked for to the channel being verified there (the page, the plugin's wasm and the supervisor load in that time); introductions through the introducer, bytes: ${JSON.stringify(measured.introBytes)}; ${costWords(measured.connect)}; no mail row on the chain`;
    });
    await step(`C1: the conversation's head says Direct on both devices, and each shows the other as online`, async () => {
        await openConv(A, conv);
        await openConv(B, conv);
        await wait(A, "Direct", async () => (await routeOf(A)) === "Direct", 15000);
        await wait(B, "Direct", async () => (await routeOf(B)) === "Direct", 15000);
        measured.route = [await travels(A), await travels(B)];
        hold(measured.route.every((r) => r === "direct" || r === "relayed"), `the heads do not say how the channel travels: ${JSON.stringify(measured.route)}`);
        await shot(A, "c1-alice-direct");
        return `the connection's own statistics say: ${JSON.stringify(measured.route)}`;
    });
    if (UPTO < 2) throw new Error("stopped (UPTO)");

    // ================================================================ 2: a message, delivered, read
    await step(`C2: ${alice}'s message is on ${bob}'s page in well under a second, and is Delivered and Read on hers, with ZERO TRANSACTIONS on either side`, async () => {
        const inbox0 = [inboxOf(A).length, inboxOf(B).length];
        const done = await meter([A, B]);
        const at = await sendText(A, "direct one");
        measured.directShown = await shownAfter(B, "direct one", at);
        await wait(A, "Read", async () => (await stateOf(A, "direct one")) === "read", 15000, 20);
        measured.directRead = Date.now() - at;
        const at2 = await sendText(B, "direct two");
        measured.directShown2 = await shownAfter(A, "direct two", at2);
        await wait(B, "Read", async () => (await stateOf(B, "direct two")) === "read", 15000, 20);
        measured.direct = await done();
        hold(measured.directShown < 1000 && measured.directShown2 < 1000, `shown after ${measured.directShown} and ${measured.directShown2} ms`);
        hold(free(measured.direct), `it cost something: ${costWords(measured.direct)}`);
        const inbox1 = [inboxOf(A).length, inboxOf(B).length];
        hold(JSON.stringify(inbox0) === JSON.stringify(inbox1), `mail rows on the chain: before ${inbox0}, after ${inbox1}`);
        return `Enter -> shown on the other page: ${measured.directShown} ms and ${measured.directShown2} ms (the reply); Enter -> Read on the sender's bubble: ${measured.directRead} ms; two messages, their delivered and read marks: ${costWords(measured.direct)}`;
    });
    await step(`C2: ${bob} leaves the conversation for the list; ${alice}'s next message is Delivered, not Read, until he opens it: both marks over the channel, ZERO TRANSACTIONS`, async () => {
        const done = await meter([A, B]);
        const again = Date.now();
        await B.page.goto(`${originOf("home")}/@chat/`);
        await wait(B, "the list", () => F(B)?.locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 60000);
        await until("the channel again", () => verifiedTo(A, bob, "", again), 30000, 100);
        await wait(A, "Direct", async () => (await routeOf(A)) === "Direct", 15000);
        const at = await sendText(A, "direct three");
        await wait(A, "Delivered", async () => (await stateOf(A, "direct three")) === "delivered", 15000, 20);
        measured.directDelivered = Date.now() - at;
        await sleep(1500);
        hold((await stateOf(A, "direct three")) === "delivered", "it is Read though nobody opened it");
        await openConv(B, conv);
        await wait(A, "Read", async () => (await stateOf(A, "direct three")) === "read", 15000, 20);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        return `Enter -> Delivered: ${measured.directDelivered} ms; ${costWords(m)}`;
    });
    if (UPTO < 3) throw new Error("stopped (UPTO)");

    // ================================================================ 3: typing
    await step(`C3: ${alice} types: ${bob}'s page says so; she stops: it goes`, async () => {
        const at = Date.now();
        await type(A, "thinking");
        await wait(B, "the typing line", () => F(B).locator('[data-testid="typing"]').isVisible(), 5000, 20);
        measured.typing = Date.now() - at;
        const said = flat(await F(B).locator('[data-testid="typing"]').innerText());
        await F(A).locator('[data-testid="composer-text"]').fill("");
        await wait(B, "the typing line to go", async () => (await F(B).locator('[data-testid="typing"]').count()) === 0, 10000, 50);
        return `${bob}'s page said "${said}" ${measured.typing} ms after the first key`;
    });
    if (UPTO < 4) throw new Error("stopped (UPTO)");

    // ================================================================ 4: away
    await step(`C4: ${bob}'s page is closed; ${alice}'s next message goes by the mailbox: one transaction, Sent, a row on the chain`, async () => {
        const done = await meter([A, B]);
        await closeChat(B);
        const at = await sendText(A, "while you were away");
        await wait(A, "Sent", async () => (await stateOf(A, "while you were away")) === "sent", 40000, 50);
        measured.awaySent = Date.now() - at;
        await wait(A, "the head to say Direct no more", async () => (await routeOf(A)) === "", 20000);
        measured.away = await done();
        const rows = inboxOf(B);
        hold(rows.length === 1 && rows[0].from === alice, `the inbox of ${bob}: ${JSON.stringify(rows)}`);
        const mine = measured.away.rows.find((r) => r.label === "alice");
        hold(mine.transactions === 1, `${alice} pushed ${mine.transactions} transactions`);
        return `Enter -> Sent: ${measured.awaySent} ms; ${costWords(measured.away)}; the chain holds mail ${rows[0].id}, ${rows[0].size} bytes`;
    });
    let png;
    await step(`C4: a picture of 100 KB is more than the mailbox takes: it waits on ${alice}'s device, with no transaction`, async () => {
        png = tinyPng(190, 180);
        const pushed = A.pushed.length;
        await F(A).locator('[data-testid="file-input"]').setInputFiles({ name: "large.png", mimeType: "image/png", buffer: png });
        await wait(A, "the file in the composer", () => F(A).locator('[data-testid="picked"]').isVisible(), 10000);
        const picked = flat(await F(A).locator('[data-testid="picked"]').innerText());
        await F(A).locator('[data-testid="send"]').click();
        const bubble = F(A).locator('[data-testid="message"]:has([data-testid="attachment-picture"])').last();
        await wait(A, "her own thumbnail", () => bubble.isVisible(), 30000);
        await wait(A, "Waiting", async () => (await bubble.getAttribute("data-state")) === "waiting", 20000);
        await sleep(3000);
        hold((await bubble.getAttribute("data-state")) === "waiting" && A.pushed.length === pushed && inboxOf(B).length === 1, `state ${await bubble.getAttribute("data-state")}, ${A.pushed.length - pushed} transaction(s), ${inboxOf(B).length} row(s)`);
        return `the PNG is ${png.length} bytes; the composer said "${picked}"; the bubble says: ${flat(await bubble.innerText()).slice(0, 120)}`;
    });
    await step(`C4: ${bob} comes back: the mailbox's message is there and Delivered, and the picture goes over the channel and is drawn on his page`, async () => {
        const pushed = [A.pushed.length, B.pushed.length];
        const t0 = Date.now();
        await openChat(B);
        await until("the channel again", () => verifiedTo(B, alice, "", t0), 60000, 50);
        measured.backToVerified = Date.now() - t0;
        await openConv(B, conv);
        await wait(B, "the mailbox's message", async () => (await texts(B)).includes("while you were away"), 30000);
        await wait(A, "Delivered or Read", async () => ["delivered", "read"].includes(await stateOf(A, "while you were away")), 60000);
        const bubble = F(A).locator('[data-testid="message"]:has([data-testid="attachment-picture"])').last();
        await wait(A, "the picture to be delivered", async () => ["delivered", "read"].includes(await bubble.getAttribute("data-state")), 60000);
        measured.pictureOver = Date.now() - t0;
        const theirs = F(B).locator('[data-testid="message"] [data-testid="attachment-picture"]');
        await wait(B, "the thumbnail", () => theirs.last().isVisible(), 30000);
        const drawn = await wait(B, "the picture to decode", async () => {
            const d = await theirs.last().evaluate((img) => ({ src: img.src.slice(0, 5), width: img.naturalWidth, height: img.naturalHeight, complete: img.complete }));
            return d.complete && d.width > 0 ? d : undefined;
        }, 20000);
        hold(drawn.src === "blob:" && drawn.width === 190 && drawn.height === 180, JSON.stringify(drawn));
        await until("the inbox to be empty", () => (inboxOf(B).length === 0 ? true : undefined), 60000, 1000);
        await sleep(4000);
        measured.back = [A.pushed.length - pushed[0], B.pushed.length - pushed[1]];
        await shot(B, "c4-bob-picture");
        return `${measured.backToVerified} ms from opening to a verified channel; ${measured.pictureOver} ms until the picture was Delivered; ${bob}'s img ${drawn.width}x${drawn.height}; transactions for the mailbox's message being taken: ${alice} ${measured.back[0]}, ${bob} ${measured.back[1]} (the picture itself: none, it is ${png.length} bytes and no transaction takes that)`;
    });
    if (UPTO < 5) throw new Error("stopped (UPTO)");

    // ================================================================ 5: a second device
    const DRAFT = "a draft from the first device";
    const A2 = await device(browser, { label: "alice2" });
    await step(`C5: before her second device exists, ${bob} reacts to a message of hers and she to one of his (over the channel, ZERO TRANSACTIONS)`, async () => {
        await openConv(A, conv);
        await openConv(B, conv);
        const done = await meter([A, B]);
        await reactTo(B, "direct one");
        await wait(A, "his reaction on her page", () => msg(A, "direct one").first().locator('[data-testid="reaction"]').first().isVisible(), 20000);
        const his = (await F(A).locator('[data-testid="message"]:not([data-state]) p.text').allInnerTexts()).map(flat).filter((t) => t);
        hold(his.length > 0, "there is no message of his in the thread");
        measured.reacted = his[his.length - 1];
        await reactTo(A, measured.reacted);
        await wait(B, "her reaction on his page", () => msg(B, measured.reacted).first().locator('[data-testid="reaction"]').first().isVisible(), 20000);
        await sleep(4000);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        return `she reacted to "${measured.reacted}"; ${costWords(m)}`;
    });
    await step(`C5: ${alice} types a draft on her first device, then signs in on a SECOND device (a new context, the passkey carried) and opens Chat there`, async () => {
        await type(A, DRAFT);
        await sleep(1200);
        await signIn(A2, alice);
        const t0 = Date.now();
        await openChat(A2);
        const own = await until("a verified channel between her two devices", async () => (await channelsOf(A2)).find((c) => c.own && c.verified), 90000, 100);
        measured.ownVerified = Date.now() - t0;
        hold(own.account === alice, JSON.stringify(own));
        return `${measured.ownVerified} ms from opening Chat on the new device to a verified channel to the first (the first open there: the vault gives the store key and the account's key in Chat is checked against its roots); ${JSON.stringify({ intro_out: own.intro_out, intro_in: own.intro_in })} bytes of introductions`;
    });
    await step(`C5: the new device has her conversation with ${bob}: the messages of both directions in the first device's order, nothing unread, the picture, and the draft`, async () => {
        const t0 = Date.now();
        await wait(A2, "the conversation's row", () => F(A2).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 60000);
        const want = (await texts(A)).filter((t) => t);
        // (Before it is opened there: what was read on the first device is not unread here.)
        const badge = F(A2).locator(`[data-testid="conv-row"][data-conv="${conv}"] [data-testid="unread"]`);
        await wait(A2, "the row to have its last message and nothing unread", async () => (await F(A2).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).innerText()).includes("to both") || ((await badge.count()) === 0 && (await F(A2).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).innerText()).includes("away")), 30000).catch(() => undefined);
        const unread = await badge.count();
        const row = flat(await F(A2).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).innerText());
        await openConv(A2, conv);
        const got = await wait(A2, "every message", async () => {
            const have = await texts(A2);
            return want.every((t) => have.includes(t)) ? have : undefined;
        }, 60000);
        measured.ownConverged = Date.now() - t0;
        for (const t of ["hello bob", "direct one", "direct two", "direct three", "while you were away"]) hold(got.includes(t), `"${t}" is not there: ${got.join(" | ")}`);
        const mine = await F(A2).locator('[data-testid="message"]', { hasText: "direct one" }).first().getAttribute("data-mine").catch(() => null);
        const sameOrder = JSON.stringify(got) === JSON.stringify(want);
        await wait(A2, "the draft", async () => (await F(A2).locator('[data-testid="composer-text"]').inputValue()) === DRAFT, 20000);
        const pictures = await F(A2).locator('[data-testid="message"] [data-testid="attachment-picture"]').count();
        measured.own = { sameOrder, pictures, unread, pushed: A2.pushed.length };
        hold(unread === 0, `the conversation is unread on the new device though it was read on the first; its row said: ${row}`);
        hold(sameOrder, `the new device's thread is in another order than the first's: ${got.join(" | ")}  /  ${want.join(" | ")}`);
        await shot(A2, "c5-alice2-thread");
        return `${measured.ownConverged} ms after the channel; thread on the new device: ${got.join(" | ")}; the same order as on the first: ${sameOrder}; pictures drawn: ${pictures}; the draft is in the composer; whose "direct one" is: ${mine ?? "(not said by the page)"}; the new device pushed ${A2.pushed.length} transaction(s) since it signed in`;
    });
    await step(`C5: the new device shows the SAME TICKS under her messages and the SAME REACTIONS as the first (learned there before it existed)`, async () => {
        const same = await wait(A2, "the same ticks and reactions on both of her devices", async () => {
            const [first, second] = [await marksOf(A), await marksOf(A2)];
            measured.marks = { first, second };
            return JSON.stringify(first) === JSON.stringify(second) ? second : undefined;
        }, 30000).catch(() => null);
        hold(same, `first device: ${JSON.stringify(measured.marks?.first)}  second: ${JSON.stringify(measured.marks?.second)}`);
        const ticks = same.filter((m) => m[1]);
        hold(ticks.some((m) => m[1] === "read") && ticks.every((m) => ["read", "delivered", "sent"].includes(m[1])), `the ticks: ${JSON.stringify(ticks)}`);
        hold(same.find((m) => m[0] === "direct one")?.[2] && same.find((m) => m[0] === measured.reacted)?.[2].includes("(mine)"), `the reactions: ${JSON.stringify(same.filter((m) => m[2]))}`);
        await shot(A2, "c5-alice2-marks");
        return `${ticks.length} of her messages with the same tick on both (${[...new Set(ticks.map((m) => m[1]))].join(", ")}); reactions on both: ${same.filter((m) => m[2]).map((m) => `"${m[0]}": ${m[2]}`).join("; ")}`;
    });
    await step(`C5: what she sends from the second device is on the first and on ${bob}'s; what ${bob} sends is on both of hers`, async () => {
        await F(A2).locator('[data-testid="composer-text"]').fill("");
        await sleep(800);
        await wait(A, "the emptied draft on the first device", async () => (await F(A).locator('[data-testid="composer-text"]').inputValue()) === "", 15000);
        const at = await sendText(A2, "from the second device");
        const onFirst = await shownAfter(A, "from the second device", at);
        const onBob = await shownAfter(B, "from the second device", at, 60000);
        const at2 = await sendText(B, "to both of you");
        const first = await shownAfter(A, "to both of you", at2, 60000);
        const second = await shownAfter(A2, "to both of you", at2, 60000);
        measured.ownLive = { onFirst, onBob, first, second };
        const viaBob = (await channelsOf(B)).filter((c) => c.account === alice && c.verified).length;
        return `from the second device: on the first after ${onFirst} ms, on ${bob}'s after ${onBob} ms; ${bob}'s: on the first after ${first} ms, on the second after ${second} ms; ${bob}'s device has ${viaBob} verified channel(s) to ${alice}'s devices`;
    });
    await step(`C5: a message read on one device is read on the other: ${bob} writes while only her second device shows the conversation`, async () => {
        const again = Date.now();
        await A.page.goto(`${originOf("home")}/@chat/`);
        await wait(A, "the list on the first device", () => F(A)?.locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 60000);
        await until("her two devices connected again", async () => (await channelsOf(A)).find((c) => c.own && c.verified && Number(c.verified_ms) >= again), 60000, 100);
        await until("and the first to her correspondent's", () => verifiedTo(B, alice, "", again), 60000, 100);
        await sendText(B, "read on one, read on both");
        await wait(A2, "the message on the second device", async () => (await texts(A2)).includes("read on one, read on both"), 60000);
        const unread = F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"] [data-testid="unread"]`);
        await wait(A, "the first device's row to have nothing unread", async () => (await F(A).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).innerText()).includes("read on one") && (await unread.count()) === 0, 30000);
        return "the first device's list has the message and counts nothing unread";
    });
    await step(`C5: the other way: with her FIRST device's Chat closed, a message of the second is read by ${bob} and she takes her reaction back there; the first device, opened again, shows the same`, async () => {
        await closeChat(A);
        await openConv(B, conv);
        await sendText(A2, "while the first is closed");
        await wait(A2, "Read on the second device", async () => (await stateOf(A2, "while the first is closed")) === "read", 60000);
        const mine = msg(A2, measured.reacted).first().locator('[data-testid="reaction"][aria-pressed="true"]');
        await wait(A2, "her reaction on the second device", () => mine.first().isVisible(), 20000);
        await mine.first().click();
        await wait(A2, "the reaction to go on the second device", async () => (await mine.count()) === 0, 20000);
        await reactTo(A2, "to both of you");
        await sleep(1500);
        await A.page.goto(`${originOf("home")}/@chat/`);
        await wait(A, "the list on the first device", () => F(A)?.locator(`[data-testid="conv-row"][data-conv="${conv}"]`).isVisible(), 60000);
        await openConv(A, conv);
        const same = await wait(A, "the same ticks and reactions on both of her devices", async () => {
            const [first, second] = [await marksOf(A), await marksOf(A2)];
            measured.marks = { first, second };
            return first.some((m) => m[0] === "while the first is closed") && JSON.stringify(first) === JSON.stringify(second) ? first : undefined;
        }, 60000).catch(() => null);
        hold(same, `first device: ${JSON.stringify(measured.marks?.first)}  second: ${JSON.stringify(measured.marks?.second)}`);
        hold(same.find((m) => m[0] === "while the first is closed")?.[1] === "read", `its tick on the first device: ${JSON.stringify(same.find((m) => m[0] === "while the first is closed"))}`);
        hold(!same.find((m) => m[0] === measured.reacted)?.[2].includes("(mine)") && same.find((m) => m[0] === "to both of you")?.[2].includes("(mine)"), `the reactions on the first device: ${JSON.stringify(same.filter((m) => m[2]))}`);
        return `on the first device "while the first is closed" is Read, her reaction to "${measured.reacted}" is gone and the one to "to both of you" is there; the two threads are line for line the same (${same.length} messages, order, ticks, reactions)`;
    });
    await step(`C5: descriptions made ~6 KB longer (more than the introducer's 4096 bytes a blob): the introduction goes in parts and the channel between ${alice} and ${bob} comes up all the same, ZERO TRANSACTIONS`, async () => {
        await A2.page.goto("about:blank");
        for (const d of [A, B]) {
            await padsDescriptions(d);
            await F(d).evaluate(() => sessionStorage.setItem("walk.pad", "1"));
            await settled(d);
        }
        await closeChat(A);
        await closeChat(B);
        const done = await meter([A, B]);
        const start = Date.now();
        await openChat(A);
        await B.page.goto(`${originOf("home")}/@chat/`);
        const atB = await until("the channel, verified, on bob's device", () => verifiedTo(B, alice, "", start), 60000, 50);
        const atA = await until("the channel, verified, on alice's device", () => verifiedTo(A, bob, "", start), 20000, 50);
        measured.largeBytes = { [A.label]: { out: atA.intro_out, in: atA.intro_in }, [B.label]: { out: atB.intro_out, in: atB.intro_in } };
        hold(atA.via === "provider" && atA.cid === atB.cid, `the channels: ${JSON.stringify([atA, atB])}`);
        hold(atA.intro_out > 4096 && atB.intro_out > 4096, `the introductions were not larger than one blob: ${JSON.stringify(measured.largeBytes)}`);
        await openConv(A, conv);
        await openConv(B, conv);
        const at = await sendText(A, "over a channel introduced in parts");
        const shown = await shownAfter(B, "over a channel introduced in parts", at);
        await wait(A, "Read", async () => (await stateOf(A, "over a channel introduced in parts")) === "read", 15000, 20);
        await sleep(3000);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        for (const d of [A, B]) await F(d).evaluate(() => sessionStorage.removeItem("walk.pad"));
        return `introductions through the introducer, bytes: ${JSON.stringify(measured.largeBytes)} (each side's offer or answer in parts of at most 4096); a message shown after ${shown} ms; ${costWords(m)}`;
    });
    if (UPTO < 6) throw new Error("stopped (UPTO)");

    // ================================================================ 6: two accounts that are not contacts
    const C = await device(browser, { label: "carol" });
    const D = await device(browser, { label: "dave" });
    for (const [d, name] of [[C, carol], [D, dave]])
        await step(`C6: ${name} signs up and opens Chat`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await until("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 30000);
        });
    let conv2;
    await step(`C6: ${carol} writes to ${dave}, who is no contact of hers nor she of his: a request, by the mailbox; no channel is made for a request`, async () => {
        conv2 = await newMessageTo(C, dave);
        await sendText(C, "hi dave");
        await wait(C, "Sent", async () => ["sent", "delivered", "read"].includes(await stateOf(C, "hi dave")), 30000);
        const request = F(D).locator('[data-testid="request-row"]');
        await wait(D, "the request", () => request.first().isVisible(), 60000);
        await sleep(3000);
        hold((await channelsOf(D)).length === 0, `${dave}'s device has a connection before he accepted: ${JSON.stringify(await channelsOf(D))}`);
        hold((await routeOf(C)) === "", "her page says Direct");
    });
    await step(`C6: ${dave} accepts and opens the conversation: a verified channel comes up, both heads say Direct, and a message costs nothing`, async () => {
        const t0 = Date.now();
        await F(D).locator('[data-testid="request-row"] button', { hasText: /^Accept$/ }).first().click();
        await openConv(D, conv2);
        const atD = await until("the channel on dave's device", () => verifiedTo(D, carol, "", t0), 60000, 50);
        measured.strangerVerified = Date.now() - t0;
        await wait(C, "Direct", async () => (await routeOf(C)) === "Direct", 20000);
        await wait(D, "Direct", async () => (await routeOf(D)) === "Direct", 20000);
        const done = await meter([C, D]);
        const at = await sendText(D, "hello carol, directly");
        const shown = await shownAfter(C, "hello carol, directly", at);
        await wait(D, "Read", async () => (await stateOf(D, "hello carol, directly")) === "read", 15000, 20);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        return `${measured.strangerVerified} ms from Accept to a verified channel (introductions: ${atD.intro_out} bytes out, ${atD.intro_in} in); shown after ${shown} ms; ${costWords(m)}`;
    });
    if (UPTO < 7) throw new Error("stopped (UPTO)");

    // ================================================================ 7: the fallback, the chain's signal
    await step(`C7: in a dock that says it has no introducer (the walk takes the word out of the dock's hello on its way to the two pages; the page has no switch), nothing connects by itself and nothing is spent`, async () => {
        for (const d of [C, D]) {
            await d.context.addInitScript(() => {
                if (!location.host.startsWith("chat.")) return;
                // (Before the page's own listener: what the dock says it carries, less `peer`.)
                window.addEventListener("message", (event) => {
                    const said = event.data;
                    if (said && typeof said === "object" && Array.isArray(said.carries)) said.carries = said.carries.filter((what) => what !== "peer");
                });
            });
            await openChat(d);
        }
        for (const d of [C, D]) await until("the plugin to say the chain introduces", async () => ((await chatSays(d, "status")).introducer === "chain" ? true : undefined), 30000);
        const done = await meter([C, D]);
        await openConv(C, conv2);
        await openConv(D, conv2);
        await sleep(5000);
        const m = await done();
        hold((await channelsOf(C)).length === 0 && (await channelsOf(D)).length === 0, `connections: ${JSON.stringify([await channelsOf(C), await channelsOf(D)])}`);
        hold(free(m), `it cost something: ${costWords(m)}`);
        return costWords(m);
    });
    await step(`C7: ${carol} sends a message: it goes by the mailbox with her hello beside it in the same transaction, and the two devices connect by the chain's signal`, async () => {
        const done = await meter([C, D]);
        const t0 = await sendText(C, "by the chain's signal");
        await shownAfter(D, "by the chain's signal", t0, 60000);
        const atC = await until("a verified channel introduced by the chain", () => verifiedTo(C, dave, "chain", t0), 90000, 100);
        measured.chainVerified = Date.now() - t0;
        const atD = await until("the same on dave's device", () => verifiedTo(D, carol, "chain", t0), 20000, 100);
        await wait(C, "Direct", async () => (await routeOf(C)) === "Direct", 20000);
        await sleep(6000);
        measured.chain = await done();
        measured.chainBytes = { carol: { out: atC.intro_out, in: atC.intro_in }, dave: { out: atD.intro_out, in: atD.intro_in } };
        return `${measured.chainVerified} ms from Enter to a verified channel; ${costWords(measured.chain)} (her message and its marks by the mailbox are in that); introductions, bytes: ${JSON.stringify(measured.chainBytes)}`;
    });
    await step(`C7: over the channel the chain introduced, a message costs nothing`, async () => {
        const done = await meter([C, D]);
        const at = await sendText(D, "and now directly");
        const shown = await shownAfter(C, "and now directly", at);
        await wait(D, "Read", async () => (await stateOf(D, "and now directly")) === "read", 15000, 20);
        const m = await done();
        hold(free(m), `it cost something: ${costWords(m)}`);
        return `shown after ${shown} ms; ${costWords(m)}`;
    });

    // ================================================================ what the consoles said, and the measures
    const all = devices.flatMap((d) => errorsOf(d).map((l) => `${d.label}: ${l}`));
    say(all.length === 0, "the whole walk: no console error, uncaught error or failed request on any device", all.slice(0, 8).join(" | "));
    const unapplied = devices.flatMap((d) => d.notApplied.map((l) => `${d.label}: ${l}`));
    say(unapplied.length === 0, "the whole walk: every transaction a device pushed was applied (none refused by the node)", unapplied.slice(0, 4).join(" | "));
} catch (e) {
    if (!/stopped \(/.test(e.message)) say(false, "the walk ended early", e.message.split("\n")[0].slice(0, 500));
} finally {
    console.log("");
    const cost = (what, m) => console.log(`MEASURED ${what}: ${m ? costWords(m) : "not measured"}`);
    console.log(`MEASURED page asked for -> channel verified: ${measured.openToVerified ?? "?"} ms (both accounts' pages opened again); coming back: ${measured.backToVerified ?? "?"} ms; a new device of the same account: ${measured.ownVerified ?? "?"} ms; after Accept between two who are not contacts: ${measured.strangerVerified ?? "?"} ms; by the chain's signal, from Enter: ${measured.chainVerified ?? "?"} ms`);
    console.log(`MEASURED bytes of introductions through the introducer for one connection (sealed envelopes: the hellos, one offer, one answer): ${JSON.stringify(measured.introBytes ?? null)}; by the chain's signal: ${JSON.stringify(measured.chainBytes ?? null)}`);
    console.log(`MEASURED how the channel travels (the connection's statistics): ${JSON.stringify(measured.route ?? null)}`);
    cost("connect, through the introducer", measured.connect);
    cost("two direct messages with their delivered and read marks", measured.direct);
    cost("a message to somebody away (the mailbox)", measured.away);
    cost("connect by the chain's signal (with the message that asked for it, by the mailbox)", measured.chain);
    console.log(`MEASURED Enter -> shown on the other page: ${measured.directShown ?? "?"} ms, ${measured.directShown2 ?? "?"} ms; Enter -> Delivered: ${measured.directDelivered ?? "?"} ms; Enter -> Read: ${measured.directRead ?? "?"} ms; first key -> "is typing" there: ${measured.typing ?? "?"} ms; Enter -> Sent by the mailbox when the other side just left: ${measured.awaySent ?? "?"} ms`);
    console.log(`MEASURED the second device: ${JSON.stringify({ converged_ms: measured.ownConverged, ...measured.own, live: measured.ownLive })}`);
    for (const d of devices) {
        const lines = d.log.filter((l) => /\bchat: |not said by the node's reply/.test(l));
        const counted = new Map();
        for (const l of lines) counted.set(l, (counted.get(l) ?? 0) + 1);
        for (const [l, n] of counted) note(`${d.label}'s console, ${n}x: ${l.slice(0, 300)}`);
        for (const l of d.notApplied) note(`${d.label}: a pushed transaction the node did not apply: ${l}`);
    }
    for (const d of devices) d.closed = true;
    await browser.close();
}
console.log(failed ? `\nFAILED: ${failed}` : "\nALL PASS");
process.exit(failed ? 1 : 0);
