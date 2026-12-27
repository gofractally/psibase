// A SIGN-IN THAT ENDED WHILE ITS PAGE WAS OPEN (gofractally/psibase#2817), WALKED ON A NODE: what the node says of
// the token from then on, and what the person at the page is told and shown.
//
// HOW THE SIGN-IN ENDS HERE: THE ACCOUNT'S KEYS CHANGE ON ANOTHER DEVICE. A second browser, signed in with the same
// passkey, presses "Sign out other devices" (as manage-keys.mjs does it): the account's signing key is replaced, and
// every token made before that names nobody (the token carries the number of the account's authority as it was:
// packages/system/Transact RTransact.hpp; AuthSig.cpp). The first browser is not told, and nothing in it changes.
// NOT WALKED, AND WHY:
//   - a token that RUNS OUT: the node gives a session thirty days, and nothing a person can press shortens one;
//   - a token GIVEN UP IN THE SAME BROWSER (a sign-out in another tab): that also changes what the browser keeps, so
//     the supervisor's frame leaves the account by its own reading of the store, and the node's refusal is not the
//     road that is walked.
//
// THE FIRST BROWSER'S PAGE IS LIVE WHEN THE SIGN-IN ENDS: Home at the wallet's address (a place that needs an
// account), the supervisor's frame up and its socket to the node open. It is not loaded anew before the walk has told
// what the live page does. (What a FRESH load of such an address shows afterwards is manage-keys.mjs's to tell.)
//
// TWO WITNESSES, AND WHICH IS WHICH:
//   (a) THE NODE'S OWN ANSWER, BY THE WALK'S INSTRUMENT. Not a person's view. A window of the walk's own, of no
//       person (no cookie, no passkey), at the supervisor's origin, asks the node two things with a token the FIRST
//       BROWSER'S OWN REQUEST carried: `/common/whoami` with the token alone (the status, who the node names, and the
//       `WWW-Authenticate` header, as sent), and a socket to the events service that says the token and nothing else
//       (the close's code and reason, as sent). Both before the keys change (the token is a session) and after.
//       The message is packed by the tree's own records (src/live/psio.ts) with the build's psio; nothing is packed
//       by hand. THE TOKEN IS NEVER PRINTED AND IS KEPT IN NO FILE: a line says where it was read and how long it is.
//       WHAT THE PLAIN REQUEST IS ANSWERED, as this walk first found it on a node: with a token that has ended,
//       `/common/whoami` is answered 200, NAMING NOBODY, with the challenge `Bearer error="invalid_token"`. The name
//       and the challenge are held; the status is told and held by nothing.
//       NOT WALKED: the 401 the events service gives a refused QUERY, as the status of that query's result under
//       its number (packages/local/XEvents XEvents.hpp). The instrument says the token alone and asks nothing with
//       it, so no query is refused here and no 401 is seen.
//   (b) WHAT THE PERSON'S PAGE IS TOLD AND SHOWS. The supervisor's frame under Home tells Home its state in words
//       (a `state`, posted to Home's window). The walk listens beside Home (a listener of its own for the same
//       messages; it sends nothing). A sign-in the node no longer takes has words of its own (host/failure.ts
//       `SIGN_IN_REFUSED`, host/remote.ts `SIGNED_OUT`); any other close of the frame's socket is told as
//       `lost: the connection dropped (<code> ...)`. So the words say which road the frame took. And what a person
//       sees: the words of Home's bar where the account's button is, what the wallet's place under the bar shows, and
//       where the tab is (every move of it, by the first name of the host and the path; never a query).
//
// WHAT IT HOLDS (each a line of its own, hold-lines.mjs: with PLANTS=1 each is also held against its wrong
// expectation) AND WHAT IT ONLY TELLS:
//   1  the account signs up in a first browser and stands in Home at the wallet's address, the frame live as the
//      account. HELD, before the keys change, by the instrument: the node names the account for the token, sends no
//      challenge, and does not close the socket that said it (one bounded look, SOCKET_LOOK_MS).
//   2  in the second browser "Sign out other devices" changes the keys. HELD: the chain has another signing key.
//   3  THE FIRST BROWSER, NOTHING PRESSED: ONE look of QUIET_LOOK_MS. A WAIT FOR SOMETHING THAT, BY READING, DOES NOT
//      COME (the node closes no socket by its own clock, and a filter the socket has goes on: XEvents.hpp). TOLD.
//   4  the instrument again, with the same token. HELD: the socket is closed with 4401 `invalid_token`; the plain
//      request's answer carries `WWW-Authenticate: Bearer error="invalid_token"`; the node no longer names the
//      account. TOLD: the status of that answer.
//   5  the person's next act ON THE LIVE PAGE (Home's account button), then a look of WORD_WAIT_MS at most for the
//      frame's first word of the sign-in and of AFTER_WORD_MS at most for what follows it. HELD: the frame's words
//      to Home name the ended sign-in, and not `lost`. TOLD: every word the frame said, what Home says, the bar's
//      words, what the wallet's place shows, every move of the tab. AND THE RULE, held as the walk's one OPEN line
//      (below).
//   6  the person signs in again BY THE CONTROL THEY CAN SEE: the bar's "Sign up / Sign in" (where the tab was not
//      taken to the sign-in page already), then what that page offers. HELD: Home is the account's with ANOTHER
//      token (the two are compared here and neither is printed), and the node names the account for the new one.
//      TOLD: what the sign-in page showed, what was done there, where the tab is afterwards.
//
// THE RULE, AND THE WALK'S ONE OPEN LINE (open-lines.mjs, by signin-lib.mjs `openOn` / `held`;
// gofractally/psibase#3411): somebody signed out at a place that needs an account is TAKEN TO THE SIGN-IN PAGE and
// brought back; it is not an error. Held in step 5, once the frame has said the sign-in ended and Home has said whose
// it is now: the tab rests at the sign-in page (or at the vault's page that page sends it on to). Today's page does
// not do it: the line fails with the words listed, is printed as OPEN, and the walk goes on to step 6, where the
// person finds the way themselves. The day the page is mended the line holds, and the walk is red until the mark is
// taken off (open-lines.mjs). Its two wrong lists are hold lines of their own (`heldOpen`).
//
// THE CHAIN is the keeper's (production-signed-log.mjs beside this file, which starts this as its WALK and hands it
// the port; a node with no test flag, sign-up open). PSIO_JS names the folder of the build's psio (`dist/index.js` in
// it); not given, it is `build/psio-js` of the build whose command-line client the keeper names (PSIBASE).
//
//   WALK=<this file> PSIBASE_CA=<the run CA's folder> node production-signed-log.mjs <build folder> <https port>
//   [PLANTS=1: the wrong-expectation lines]
import fs from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { holdLines } from "./hold-lines.mjs";
import { openLines } from "./open-lines.mjs";
import { S, SIGN_IN, T, accounts, app, browser, buttonSays, carryOn, check, done, goesOnIn, held, openOn, person, readableName, root, signUp, spelled, step, visible, wallet, welcome } from "./signin-lib.mjs";

/** Step 1: how long the first browser is given to stand in Home at the wallet's address as the account (a new account's first entry to Home is a round of its own). */
const ARRIVE_MS = 90000;
/** Step 3's one look: how long the first browser is watched with nothing pressed. */
const QUIET_LOOK_MS = 15000;
/** Step 5: how long after the act the frame's first word of the sign-in is looked for. */
const WORD_WAIT_MS = 30000;
/** Step 5: how long after that word Home is given to say whose it is now, or the tab to leave. */
const AFTER_WORD_MS = 30000;
/** Step 5: one more look after that, so that what follows is told too. */
const SETTLE_MS = 8000;
/** The instrument: how long its own socket is watched for a close after it said the token. */
const SOCKET_LOOK_MS = 8000;
/** How many hold lines a whole walk makes: 3 in step 1, 1 in step 2, 4 in step 4, 1 and the open line's two wrong lists in step 5, 2 in step 6. */
const HOLDS_WHOLE = 13;

const here = path.dirname(fileURLToPath(import.meta.url));
const HOME = `${S}://home.${root}`;
const SUPERVISOR = `${S}://supervisor.${root}`;
const EVENTS = `${S === "https" ? "wss" : "ws"}://x-events.${root}/subscribe`;
const CHALLENGE = 'Bearer error="invalid_token"';
/** The words of Home's bar where nobody is signed in (Home ui arrive.ts `SIGN_CALL`). */
const SIGN_CALL = "Sign up / Sign in";

// THE RECORDS OF THE EVENTS SOCKET, AS THE TREE DECLARES THEM (src/live/psio.ts `declare`), with the build's psio.
const psioDir = process.env.PSIO_JS ?? (process.env.PSIBASE ? path.resolve(process.env.PSIBASE, "../../../build/psio-js") : undefined);
if (!psioDir || !fs.existsSync(path.join(psioDir, "dist/index.js"))) {
    console.error(`token-ended.mjs: the build's psio is not at ${psioDir ?? "(PSIO_JS and PSIBASE are both unset)"}/dist/index.js: the walk packs its one message with it. Nothing was started.`);
    process.exit(2);
}
const records = `${stripTypeScriptTypes(fs.readFileSync(path.join(here, "../src/live/psio.ts"), "utf8"))}\nexport { declare };`;
const { declare } = await import(`data:text/javascript;base64,${Buffer.from(records).toString("base64")}`);
const codec = declare(await import(pathToFileURL(path.join(psioDir, "dist/index.js")).href));

const lines = holdLines({ whole: HOLDS_WHOLE });
const { hold } = lines;
/** What was found, said before anything is held of it: a line that then fails has it above. */
const told = (line) => console.log(`     TOLD: ${line}`);

const C = readableName("te1");
accounts({ C });

/** THE RULE's line (the header): open for gofractally/psibase#3411, failing with these words. */
const TAKEN = "taken-to-sign-in";
const OPEN = { [TAKEN]: { issue: "3411", says: [/the tab was not taken to the sign-in page/] } };
openOn(OPEN);
/**
 * `held` (signin-lib.mjs) for the open line, AND ITS TWO WRONG LISTS, each a hold line judged by a list of its own
 * (open-lines.mjs `openLines`), which leaves the run's list as it is: the same failure against a list that names
 * other words (`otherWords`) does not come back open ("NOT AS LISTED"), and the line as if it held, against the
 * walk's own list, does not either ("NO LONGER OPEN"). As manage-keys.mjs `heldOpen` has them.
 */
const heldOpen = (id, ok, what, otherWords) => {
    held(id, ok, what);
    hold(`the open line ${id}, failing as it does, against a list that says ${otherWords.map(String).join(", ")}: whether it comes back open`, !!openLines({ [id]: { ...OPEN[id], says: otherWords } }).judge(id, ok ? [] : [what]).open, false, true);
    hold(`the open line ${id}, were it to hold, against the walk's own list: whether it comes back open`, !!openLines(OPEN).judge(id, []).open, false, true);
};

const text = async (tab) => (await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
/** An address as a line says it: the first name of its host and its path. NEVER A QUERY, and never a fragment. */
const placeOfUrl = (url) => {
    try {
        const at = new URL(url);
        return `${at.host.split(".")[0]}${at.pathname}`;
    } catch {
        return "(no address)";
    }
};
const placeOf = (tab) => placeOfUrl(tab.url());
const SIGN_IN_PLACE = placeOfUrl(SIGN_IN);
const atHome = (tab) => {
    try {
        const at = new URL(tab.url());
        return at.host === `home.${root}` && !at.pathname.startsWith("/common/");
    } catch {
        return false;
    }
};
/** Every move of `p`'s tab since its step began (signup-steps.mjs `visited`), each as a place; one that follows itself is said once. */
const moves = (p) => p.visited.map(placeOfUrl).filter((place, i, all) => place !== all[i - 1]);
/**
 * What Home says of itself (Home ui main.ts `window.__home`): the account signed in ("nobody"; "not known yet" until
 * the node has answered), who this device's supervisor says the dock is, and the app in front.
 */
const homeSays = async (tab) => {
    if (!atHome(tab)) return { account: "(the tab is not at Home)", device: "not said", front: "none" };
    const said = await tab
        .evaluate(() => ({ known: window.__home?.account !== undefined, account: window.__home?.account ?? null, device: window.__home?.device ?? null, front: window.__home?.active ?? null }))
        .catch(() => undefined);
    if (!said) return { account: "(Home's page did not answer)", device: "not said", front: "none" };
    return { account: !said.known ? "not known yet" : said.account ? spelled(said.account) : "nobody", device: said.device === null ? "not said" : said.device === "" ? "nobody" : spelled(said.device), front: said.front ?? "none" };
};
/** The words of Home's bar where the account's button is, as a person reads them. */
const barSays = async (tab) => (atHome(tab) ? (await tab.locator("#me").innerText({ timeout: 2000 }).catch(() => "(no such button)")).replace(/\s+/g, " ").trim() || "(no words)" : "(the tab is not at Home)");
/** What the place of `name`'s page under Home's bar shows: the text of its frame, cut short; undefined: the tab has no frame of that app. */
const shownIn = async (tab, name) => {
    const frame = tab.frames().find((f) => {
        try {
            return f !== tab.mainFrame() && new URL(f.url()).host === `${name}.${root}`;
        } catch {
            return false;
        }
    });
    if (!frame) return undefined;
    return (await frame.locator("body").innerText({ timeout: 2000 }).catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 200) || "(no words)";
};
/** The frames under the tab's page, each as a place, each once. */
const framesUnder = (tab) => [...new Set(tab.frames().filter((f) => f !== tab.mainFrame()).map((f) => placeOfUrl(f.url())))];
/** What a person at `tab` sees and where they are, in one line. */
const seenAt = async (tab) => {
    const home = await homeSays(tab);
    const place = await shownIn(tab, wallet);
    return `the tab is at ${placeOf(tab)}; Home says it is ${home.account === "nobody" ? "nobody's" : `${home.account}'s`} (this device's supervisor: ${home.device}; in front: ${home.front}); the bar's account control says "${await barSays(tab)}"; the wallet's place ${place === undefined ? "has no frame of the wallet" : `shows "${place}"`}; frames under the page: ${framesUnder(tab).join(", ") || "none"}`;
};

// ------------------------------------------------------------------ (a) the instrument
/** What a token says of itself: whose it is, as the walk names the account. */
const subOf = (token) => {
    try {
        return spelled(JSON.parse(Buffer.from(String(token).split(".")[1], "base64url").toString("utf8")).sub);
    } catch {
        return undefined;
    }
};
/** The tokens the first browser's own requests carried, newest last: whose each says it is, and where it was read. NEVER PRINTED. */
const carried = [];
const watchTokens = (p) =>
    void p.context.on("request", (r) => {
        try {
            const at = new URL(r.url());
            if (at.host !== root && !at.host.endsWith(`.${root}`)) return;
            const where = `${at.host.split(".")[0]}${at.pathname}`;
            const bearer = /^Bearer (\S+)$/.exec(r.headers().authorization ?? "")?.[1];
            if (bearer) carried.push({ value: bearer, sub: subOf(bearer), from: `the Authorization header of its request to ${where}`, at: Date.now() });
            if (r.method() === "POST" && at.pathname === "/common/set-host-cookie") {
                const value = JSON.parse(r.postData() ?? "null")?.value;
                if (typeof value === "string" && value) carried.push({ value, sub: subOf(value), from: `the body of its request to ${where}`, at: Date.now() });
            }
            if (carried.length > 400) carried.splice(0, carried.length - 400);
        } catch {
            // (A request that is not of this shape carries nothing the walk reads.)
        }
    });
/** `name`'s newest token that a request of `p`'s browser carried since `since`; where none was seen, the session cookie the browser keeps for Home's host, and the line says so. */
const tokenOf = async (p, name, since = 0) => {
    const own = carried.filter((t) => t.sub === name && t.at >= since).at(-1);
    if (own) return own;
    const cookie = (await p.context.cookies(`${HOME}/`)).find((c) => c.name === "__Host-SESSION");
    return cookie?.value && subOf(cookie.value) === name ? { value: cookie.value, sub: name, from: "the cookie the browser keeps for Home's host (the walk saw NO REQUEST of this browser that carried one)", at: Date.now() } : undefined;
};
/** The walk's own window: of no person. Made at the first asking. */
let tool;
/** THE NODE'S OWN ANSWER for `token`: the plain request, and the socket that says the token alone. */
const nodeSays = async (token) => {
    if (!tool) {
        tool = await (await browser.newContext()).newPage();
        const answer = await tool.goto(`${SUPERVISOR}/common/chainid`);
        check(answer?.status() === 200, `the walk's own window was answered ${answer?.status()} at supervisor/common/chainid`);
    }
    const bytes = Array.from(codec.pack({ token }));
    const said = await tool.evaluate(
        async ({ token, bytes, events, look }) => {
            const who = await fetch("/common/whoami", { headers: { Authorization: `Bearer ${token}` }, credentials: "omit", cache: "no-store" }).then(
                async (r) => ({ status: r.status, challenge: r.headers.get("www-authenticate"), body: (await r.text()).slice(0, 200) }),
                (e) => ({ error: String(e) }),
            );
            const socket = await new Promise((resolve) => {
                const got = { opened: false, sent: 0, messages: [], closed: null };
                let ws;
                try {
                    ws = new WebSocket(events);
                } catch (e) {
                    return resolve({ ...got, error: String(e) });
                }
                ws.binaryType = "arraybuffer";
                const over = setTimeout(() => {
                    resolve({ ...got, messages: [...got.messages] });
                    ws.close();
                }, look);
                ws.onopen = () => {
                    got.opened = true;
                    ws.send(new Uint8Array(bytes));
                    got.sent = bytes.length;
                };
                ws.onmessage = (m) => got.messages.push(m.data instanceof ArrayBuffer ? Array.from(new Uint8Array(m.data)) : "text");
                ws.onclose = (e) => {
                    clearTimeout(over);
                    resolve({ ...got, closed: { code: e.code, reason: e.reason } });
                };
            });
            return { who, socket };
        },
        { token, bytes, events: EVENTS, look: SOCKET_LOOK_MS },
    );
    let named;
    try {
        named = JSON.parse(said.who.body ?? "null")?.account;
    } catch {
        named = undefined;
    }
    const messages = (said.socket.messages ?? []).map((m) => {
        try {
            return codec.unpack(Uint8Array.from(m).buffer).type;
        } catch {
            return "a message that is not the socket's record";
        }
    });
    return {
        status: said.who.status ?? `no answer (${said.who.error})`,
        challenge: said.who.challenge ?? null,
        names: typeof named === "string" && named ? spelled(named) : "nobody",
        opened: said.socket.opened,
        sent: said.socket.sent,
        messages,
        close: said.socket.closed ? said.socket.closed.code : "not closed",
        reason: said.socket.closed ? said.socket.closed.reason : null,
    };
};
const socketLine = (n) => `its own socket ${n.opened ? `opened, SENT the token alone (${n.sent} bytes packed)` : "DID NOT OPEN"}, was told ${n.messages.length ? n.messages.join(", ") : "nothing"}, and ${n.close === "not closed" ? `was not closed in ${SOCKET_LOOK_MS / 1000} s` : `was closed with ${n.close} "${n.reason}"`}`;
const nodeLine = (n) => `the node answered the plain request ${n.status}, naming ${n.names}, with WWW-Authenticate ${JSON.stringify(n.challenge)}; ${socketLine(n)}`;

// ------------------------------------------------------------------ (b) what the frame tells Home
/** Every `state` the supervisor's frame told Home's window, as the walk gathered them, in order. */
const heard = [];
const gathered = new Set();
/** Beside Home, in its window: the same messages Home takes, kept for the walk. It sends nothing. */
const listenBesideHome = (p) =>
    p.context.addInitScript(() => {
        if (window.top !== window || !location.host.startsWith("home.")) return;
        const told = (window.__tokenEndedWalk = []);
        window.addEventListener("message", (event) => {
            const state = event.data?.payload?.kind === "state" ? event.data.payload.state : undefined;
            if (!state || typeof state !== "object") return;
            told.push({ at: Date.now(), from: event.origin, channel: String(event.data.channel ?? ""), service: String(state.service ?? ""), status: String(state.status ?? ""), reason: String(state.reason ?? "").slice(0, 200), user: String(state.user ?? "") });
            if (told.length > 2000) told.shift();
        });
    });
const gather = async (tab) => {
    const said = atHome(tab) ? await tab.evaluate(() => window.__tokenEndedWalk ?? []).catch(() => []) : [];
    for (const one of said) {
        const key = JSON.stringify(one);
        if (one.from !== SUPERVISOR || gathered.has(key)) continue;
        gathered.add(key);
        heard.push(one);
    }
};
/** The road a state's words name: the ended sign-in's own, `lost`, another word, or none (a state with no reason). */
const roadOf = (state) => {
    if (/^(not-signed-in: the network no longer takes this sign-in|signed-out: the network no longer takes this sign-in; sign in again)/.test(state.reason)) return "the ended sign-in";
    if (/^lost\b/.test(state.reason)) return "lost";
    return state.reason ? state.reason.split(":")[0].slice(0, 40) : undefined;
};
/** The states told since `mark`, each once in the order first said: the app, the status, the reason, as whom. */
const wordsSince = (mark) => {
    const said = [];
    for (const s of heard.filter((one) => one.at >= mark)) {
        const line = `${s.service || s.channel}: ${s.status}${s.reason ? ` "${s.reason}"` : ""} as ${s.user ? spelled(s.user) : "nobody"} (+${s.at - mark} ms)`;
        if (!said.some((before) => before.replace(/ \(\+\d+ ms\)$/, "") === line.replace(/ \(\+\d+ ms\)$/, ""))) said.push(line);
    }
    return said;
};
/** Looks at what the frame tells Home in `p`'s tab until `over` says so, `ms` at most. Gives whether it did. */
const look = async (p, ms, over = () => false) => {
    for (const end = Date.now() + ms; ; ) {
        await gather(p.page);
        if (await over()) return true;
        if (Date.now() >= end) return false;
        await p.page.waitForTimeout(250);
    }
};

// ------------------------------------------------------------------ the second browser's part (manage-keys.mjs)
const manage = async (page, name) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
};
/** Answers the vault's page when it asks for the passkey's password, until `over` says the step is done. */
const withPassword = async (p, password, over) => {
    for (const end = Date.now() + 90000; ; ) {
        if (Date.now() > end) throw new Error(`not done in 90 s; the page says: ${(await text(p.page)).slice(0, 300)}`);
        if (await over()) return;
        if (await visible(p.page, "#fb-ask:not([hidden]) #fb-input")) {
            await p.page.fill("#fb-input", password);
            await p.page.click('#fb-form button[type="submit"]');
        } else if (await visible(p.page, "#view-password:not([hidden]) #pw-input")) {
            await p.page.fill("#pw-input", password);
            await p.page.click('#pw-form button[type="submit"]');
        }
        await p.page.waitForTimeout(300);
    }
};
const signingKey = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: `{ account(name: "${name}") { active { key seq } } }` });
    return (await r.json()).data.account.active;
};

// ------------------------------------------------------------------ the walk
// (The first browser. Its passkey works with a password, which is the part that travels to the second: manage-keys.mjs.)
const c = await person("C", false);
watchTokens(c);
await listenBesideHome(c);
let d;
/** The token the first browser held before the keys changed. Never printed. */
let ended;
let keyBefore;
/** Where the first browser stood when its sign-in ended: Home at the wallet's address. */
let stood;

await step(c, `${C} signs up in a first browser and stands in Home at the wallet's address, the supervisor's frame under Home live as ${C}; BY THE INSTRUMENT, before anything changes: the node names ${C} for the token this browser's own request carried, sends no challenge, and leaves the socket that said it open`, async () => {
    await c.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(c.page);
    await signUp(c, C, { host: `${wallet}.${root}` });
    check(c.password, "the passkey's password was not shown");
    keyBefore = await signingKey(c, C);
    const mark = Date.now();
    await c.page.goto(`${HOME}/@${wallet}/`);
    const live = () => heard.some((s) => s.at >= mark && s.status === "live" && spelled(s.user) === C);
    check(
        await look(c, ARRIVE_MS, async () => live() && (await homeSays(c.page)).account === C && (await shownIn(c.page, wallet)) !== undefined),
        `the first browser does not stand in Home at the wallet's address as ${C} with the frame live ${ARRIVE_MS / 1000} s later: ${await seenAt(c.page)}; the tab moved by ${moves(c).join(" > ") || "nothing"}; the frame said ${wordsSince(mark).join("; ") || "nothing"}`,
    );
    stood = placeOf(c.page);
    ended = await tokenOf(c, C);
    check(ended, `no token of ${C} was read in the first browser: no request of it carried one, and it keeps no session cookie for Home's host`);
    const node = await nodeSays(ended.value);
    told(`the token (${ended.value.length} characters, not printed) was read from ${ended.from}; ${nodeLine(node)}`);
    hold(`BEFORE the keys change, the plain request with the token: whom the node names`, node.names, C, "nobody");
    hold(`BEFORE the keys change, the plain request with the token: the challenge on its answer`, node.challenge, null, CHALLENGE);
    hold(`BEFORE the keys change, the socket that said the token alone: its close`, node.close, "not closed", 4401);
    return `${await seenAt(c.page)}; the frame said ${wordsSince(mark).join("; ")}; signing key #${keyBefore.seq} on the chain`;
});

await step(c, `in a SECOND browser, signed in to with the same passkey, "Sign out other devices" changes ${C}'s keys; the first browser is not touched`, async () => {
    d = goesOnIn(await person("D", false));
    for (const credential of (await c.cdp.send("WebAuthn.getCredentials", { authenticatorId: c.authenticatorId })).credentials) await d.cdp.send("WebAuthn.addCredential", { authenticatorId: d.authenticatorId, credential });
    await d.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(d.page);
    await d.page.fill("#start-name", C);
    await buttonSays(d.page, "Log in");
    await d.page.click("#btn-create");
    await carryOn(d, C, { host: `${wallet}.${root}`, password: c.password });
    await manage(d.page, C);
    await d.page.locator('#view-manage button:has-text("Sign out other devices")').first().click({ timeout: T });
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await signingKey(d, C);
    hold(`whether the chain has the signing key ${C} had before "Sign out other devices"`, now.key === keyBefore.key, false, true);
    return `signing key #${now.seq} on the chain, another than #${keyBefore.seq}`;
});

await step(c, `THE FIRST BROWSER, NOTHING PRESSED: one look of ${QUIET_LOOK_MS / 1000} s at Home and at what the frame tells it (a wait for something that, by reading, does not come: the node closes no socket by its own clock)`, async () => {
    const mark = Date.now();
    await look(c, QUIET_LOOK_MS);
    const said = wordsSince(mark);
    return `TOLD: in ${QUIET_LOOK_MS / 1000} s the frame told Home ${said.length ? said.join("; ") : "nothing"}; ${await seenAt(c.page)}; the tab moved by ${moves(c).join(" > ") || "nothing"}`;
});

await step(c, `BY THE INSTRUMENT, the same token after the keys changed: the node closes the socket that says it with 4401 "invalid_token", marks the plain request's answer with the challenge, and no longer names ${C} for it`, async () => {
    const node = await nodeSays(ended.value);
    told(nodeLine(node));
    hold(`AFTER the keys changed, the socket that said the token alone: the code of its close`, node.close, 4401, "not closed");
    hold(`AFTER the keys changed, the socket that said the token alone: the reason of its close`, node.reason, "invalid_token", "");
    hold(`AFTER the keys changed, the plain request with the token: the challenge on its answer`, node.challenge, CHALLENGE, null);
    hold(`AFTER the keys changed, the plain request with the token: whether the node still names ${C}`, node.names === C, false, true);
    return `${socketLine(node)}; TOLD: the plain request was answered ${node.status}, naming ${node.names}, with WWW-Authenticate ${JSON.stringify(node.challenge)}`;
});

await step(c, `THE PERSON'S NEXT ACT ON THE LIVE PAGE, in the first browser: Home's account button. The frame's words to Home name the ended sign-in, and not a lost connection`, async () => {
    const mark = Date.now();
    const roads = () => [...new Set(heard.filter((s) => s.at >= mark).map(roadOf).filter(Boolean))].sort();
    const acts = [];
    const after = async (what) => {
        const from = Date.now();
        const spoke = await look(c, WORD_WAIT_MS, async () => roads().length > 0);
        acts.push(`${what}: ${spoke ? `the frame spoke of the sign-in ${Date.now() - from} ms later` : `in ${WORD_WAIT_MS / 1000} s the frame said nothing of the sign-in`}`);
        return spoke;
    };
    const before = await barSays(c.page);
    const pressed = await c.page.click("#me", { timeout: 5000 }).then(
        () => true,
        () => false,
    );
    if (!(await after(pressed ? `Home's account button (it said "${before}") pressed` : `Home's account button (it said "${before}") could not be pressed`))) {
        told(`NOTHING OF THE SIGN-IN CAME ON THE LIVE PAGE: ${await seenAt(c.page)}; the frame said ${wordsSince(mark).join("; ") || "nothing"}`);
        await c.page.goto(`${HOME}/@${wallet}/`).catch(() => undefined);
        await after(`THE WALLET'S ADDRESS IN HOME TYPED AGAIN (a page loaded anew: from here it is no longer the live page)`);
    }
    // (What follows the first word: Home says whose it is now, or the tab leaves; then what comes after that.)
    const from = Date.now();
    const turned = await look(c, AFTER_WORD_MS, async () => !atHome(c.page) || (await homeSays(c.page)).account === "nobody");
    const how = !turned ? `Home did not say it is nobody's and the tab did not leave Home in ${AFTER_WORD_MS / 1000} s` : atHome(c.page) ? `Home said it is nobody's ${Date.now() - from} ms after that` : `the tab left Home ${Date.now() - from} ms after that`;
    await look(c, SETTLE_MS);
    told(`${acts.join(". ")}. ${how}. The frame's words, in order: ${wordsSince(mark).join("; ") || "none"}. NOW: ${await seenAt(c.page)}. The tab moved by ${moves(c).join(" > ") || "nothing"}. The tab's page shows: "${(await text(c.page)).trim().slice(0, 240)}"`);
    hold(`the roads the frame's words named to Home after the sign-in had ended`, roads(), ["the ended sign-in"], ["lost"]);
    // THE RULE (the header): the walk's one open line.
    const rests = placeOf(c.page);
    const taken = rests === SIGN_IN_PLACE || rests.startsWith("vault/");
    heldOpen(TAKEN, taken, `THE RULE (signed out at a place that needs an account: taken to the sign-in page and brought back, not an error): the tab was not taken to the sign-in page from ${stood}; it rests at ${rests}, where the bar's account control says "${await barSays(c.page)}"`, [/the tab was taken to another network's page/]);
    return `the frame named ${roads().join(", ")}; the tab rests at ${rests}`;
});

await step(c, `${C} signs in again in the first browser by the control a person can see (the bar's "${SIGN_CALL}", where the tab is not at the sign-in page already), then what the sign-in page offers: Home is ${C}'s with ANOTHER token than the one that ended, and the node names ${C} for the new one`, async () => {
    const mark = Date.now();
    const did = [];
    const once = (what) => void (did.includes(what) || did.push(what));
    if (atHome(c.page)) {
        const bar = await barSays(c.page);
        check(bar === SIGN_CALL, `Home's bar does not offer the way back: its account control says "${bar}", where a signed-out person has "${SIGN_CALL}"; ${await seenAt(c.page)}`);
        await c.page.click("#me");
        once(`the bar's "${SIGN_CALL}" pressed at ${placeOf(c.page)}`);
    }
    /** What the sign-in page showed when the tab came to it, before anything was done there. */
    let offered;
    for (const end = Date.now() + 150000; ; ) {
        const tab = c.page;
        await gather(tab);
        if (atHome(tab) && (await homeSays(tab)).account === C && heard.some((s) => s.at >= mark && s.status === "live" && spelled(s.user) === C)) break;
        if (Date.now() > end) throw new Error(`not in Home as ${C} with the frame live 150 s later; done on the way: ${did.join(", ") || "nothing"}; the sign-in page showed "${offered ?? "(the tab did not come to it)"}"; ${await seenAt(tab)}; the tab moved by ${moves(c).join(" > ") || "nothing"}; its page shows: ${(await text(tab)).slice(0, 300)}`);
        const signIn = placeOf(tab) === SIGN_IN_PLACE;
        if (signIn && offered === undefined) {
            const says = (await text(tab)).trim();
            if (says) offered = says.slice(0, 240);
        }
        if (await visible(tab, "#fb-ask:not([hidden]) #fb-input")) {
            await tab.fill("#fb-input", c.password);
            await tab.click('#fb-form button[type="submit"]');
            once("the passkey's password, on the vault's page");
        } else if (await visible(tab, "#view-password:not([hidden]) #pw-input")) {
            await tab.fill("#pw-input", c.password);
            await tab.click('#pw-form button[type="submit"]');
            once("the passkey's password, on the sign-in page");
        } else if (await visible(tab, "#view-done:not([hidden]) #done-go:not([hidden])")) {
            const says = (await text(tab)).slice(0, 160);
            await tab.click("#done-go");
            once(`the end screen's way back (it said: "${says}")`);
        } else if (signIn && !did.some((what) => what.startsWith("the account's own row")) && (await visible(tab, `text=Continue as ${C}`))) {
            await tab.click(`text=Continue as ${C}`);
            once(`the account's own row, "Continue as ${C}"`);
        } else if (signIn && !did.some((what) => what.startsWith("the name")) && (await visible(tab, "#view-welcome:not([hidden]) #start-name"))) {
            await tab.fill("#start-name", C);
            await tab.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            const says = (await tab.locator("#btn-create").innerText()).trim();
            await tab.click("#btn-create");
            once(`the name typed on the first screen, and its button "${says}"`);
        }
        await tab.waitForTimeout(300);
    }
    const now = await tokenOf(c, C, mark);
    check(now, `no token of ${C} was read in the first browser after the sign-in`);
    const node = await nodeSays(now.value);
    told(`the sign-in page showed "${offered ?? "(no words were read there: the moves say whether the tab passed it)"}"; on the way: ${did.join(", ") || "nothing was asked"}; the tab moved by ${moves(c).join(" > ") || "nothing"}; the new token (${now.value.length} characters, not printed) was read from ${now.from}; ${nodeLine(node)}`);
    hold(`whether the token the first browser holds after signing in again is the one that had ended`, now.value === ended.value, false, true);
    hold(`the NEW token, asked of the node by the plain request: whom the node names`, node.names, C, "nobody");
    return `${await seenAt(c.page)}; ${placeOf(c.page) === stood ? `BROUGHT BACK to the place the sign-in ended at (${stood})` : `NOT at the place the sign-in ended at (${stood})`}; the frame's words since the press, in order: ${wordsSince(mark).join("; ")}`;
});

const count = lines.holdsEnd();
const wrong = lines.wrongEnd();
await done(`${count.line}${wrong.lines}`);
if (!count.well || !wrong.well) process.exit(1);
