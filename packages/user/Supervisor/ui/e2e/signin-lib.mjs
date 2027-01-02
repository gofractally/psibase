// What the sign-in suites share: a visitor with a device of virtual
// passkeys, the steps a visitor takes through sign-up and log-in, and what
// the chain and the browser say afterwards. Lifted from sign-in-flow.mjs.
//
// A script that uses this is run from a directory that holds it, the script,
// signup-steps.mjs, person-by-key.mjs, open-lines.mjs, request-record.mjs and secret-on-page.mjs:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node <script>.mjs <port>
//
// A WALK'S NEW PERSON (`signUp`, `newAccount`) IS MADE BY THE CHAIN'S OPERATOR AND TAKEN IN BY A KEY FILE
// (person-by-key.mjs): the build's tool makes the account over the node's own socket, and the person takes it in on
// the sign-in page. So a walk that makes a person is also handed PSIBASE (the build's psibase) and CHAIN_DIR (the
// node's folder, with its socket), and BOOT_KEY on a chain booted with a key. A WALK THAT IS HANDED ONLY AN ADDRESS
// HAS NO DOOR: at its first new person it writes one line, closes its browser and ends with the status 2. A walk
// that makes no person is never asked for the door.
//
// WHAT EVERY WALK ON THIS PRINTS OF ITS REQUESTS (request-record.mjs, which says what a line holds): where a step
// fails, and at the walk's end (`done`), for every window a line of counts, the requests that were asked and not
// answered, the workers' own scripts (whose end no walk is told: they are counted apart), and the last that failed.
//
// WRONG_AT_STEP=<n>: THE WRONG-EXPECTATION LINE. The walk's n-th step is run as it is, and where it held the walk
// then expects that it did not: the step fails there, and the walk ends as a failure ends it. It shows what a
// failure records (the list above, the frames, the picture, the text) on a walk that is otherwise green.
//
// THE BROWSER LIBRARY: PLAYWRIGHT_CORE names a directory that holds node_modules/playwright-core, as signed-log.mjs
// takes it. Where it is not set the library is looked for from where THIS FILE stands (a directory that holds this
// file and node_modules/playwright-core, or one above it), as an import by name finds it.
//
// A NODE WHOSE CERTIFICATE IS OF A CA THAT IS IN NO KEYCHAIN: PSIBASE_CA names that CA's DIRECTORY (the one that
// holds ca.pem), as signed-log.mjs takes it, and production-signed-log.mjs can then run a script that uses this as
// its WALK. Without PSIBASE_CA the browser is started as before and trusts what the machine trusts.
import { openLines } from "./open-lines.mjs";
import { noDoor, operatorDoor, personByKey } from "./person-by-key.mjs";
import { OWN_PATH, requestRecord } from "./request-record.mjs";
import { secretLines, secretPages, someHoldsKey } from "./secret-on-page.mjs";
import { HOW, NAME_FORM, S, T, carryOn as carry, equip, noHandle, openVault, promptedAt, visible } from "./signup-steps.mjs";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";

// WHAT THIS PROCESS WRITES HOLDS NO KEY A WALK HAS READ (secret-on-page.mjs `secretLines`). Both of the process's
// streams are put behind the one place here, before anything else of this file runs, for every walk on this library.
// WITH NO KEY SAID (`secretRead`) EVERY WRITE IS HANDED ON AS IT CAME: a walk that reads no key prints as it did.
const lines = secretLines();
lines.guard(process);
/**
 * The walk has read `secret` (a signing key, as text). Said AS SOON AS IT IS READ, before anything else is done with
 * it: from here no line this process writes holds it, or a piece of it of 16 characters or more (a step's failure
 * with the end of a window's log, an error of the browser library that repeats what was to be typed, an error nobody
 * caught), and fixed words stand where it stood. A text too short to be found is refused.
 */
export const secretRead = (secret) => lines.say(secret);
/**
 * Whether `p`'s log holds `secret`, or a piece of it of 16 characters or more: the lines a failed step prints the end
 * of (signup-steps.mjs `equip`: of each page of the visitor's that the walk listens to, the first 300 characters of
 * every console line and page error, and of every answer with a status of 400 or more the first 150 characters of
 * its address), since the log was last emptied.
 */
export const logHoldsSecret = (p, secret) => someHoldsKey(p.log, secret);

const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : import.meta.url)("playwright-core");

// (The kinds of an account's name: the tree's own file, which asks the tree's account coder. Run from a flat copy,
// names.mjs is beside this AS A LINK to the tree's packages/user/Tokens/ui/e2e/names.mjs, not a copy.)
// THE FILE BESIDE THIS ONE IS TAKEN ONLY WHERE THE TREE'S IS NOT THERE (the import's own code for a module that is
// not found): any other failure of the first import is thrown as it came.
// (A file that names.mjs imports itself, where not found, gives that same code: the one beside is tried then too.)
const { hashedName: drawHashed, kindOf, numberText, readableName: drawReadable } = await import("../../../Tokens/ui/e2e/names.mjs").catch((e) => {
    if (e?.code !== "ERR_MODULE_NOT_FOUND") throw e;
    return import("./names.mjs");
});

// (The way through a sign-up and a sign-in is signup-steps.mjs's, for a script with a browser of its own too.)
export { HOW, NAME_FORM, S, T, equip, openVault, promptedAt, visible };
/** Six letters at random: for what is not an account's name (a provider's handle, a name too short, an address's mark). */
export const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");

// --------------------------------------------------------- the accounts' names
//
// WHAT THE NODE SAYS OF AN ACCOUNT IS HELD BY THE ACCOUNT'S NUMBER (gofractally/psibase#3248). The node knows an
// account by its number and writes the text of that: the name itself where the number keeps it readable, `#` and
// thirteen characters where the name is stored hashed (Tokens ui/e2e/names.mjs; of names drawn at random about one
// in four is such a name). A walk holds the node's word against the name it drew or was given, so the two are
// brought together BY THE NUMBER, here, where the node's word is read: a walk tells this library its accounts
// (`accounts`; a name drawn by `readableName` or `hashedName` below is told by that, and so is any name on its way
// into a sign-up or a sign-in, `carryOn`), and what the node says of an account (a session's subject: `sessionSub`;
// a record's partner: `record`) comes back as the name the walk has for the account of that number (`spelled`), or
// as the node wrote it where the walk has none. So `sessionSub(p) === A` holds for a name of either kind, and never
// for another account. AND EVERY WALK SAYS THE KIND OF ITS NAMES: in one line where it tells them (`accounts`), or a
// line for each where a name first comes into a sign-up or a sign-in untold (`met`).
const told = new Map();
/** The text of `name`'s number; nothing for what is not an account's name. */
const numbered = (name) => {
    try {
        return numberText(name);
    } catch {
        return undefined;
    }
};
/** `name` is one of the walk's accounts. Gives the name. */
export const named = (name) => {
    const text = numbered(name);
    if (text) told.set(text, name);
    return name;
};
/** A name on its way into a sign-up or a sign-in: where the walk has not told it, it is told here and its kind said. Gives the name. */
const met = (name) => {
    const text = numbered(name);
    if (text && !told.has(text)) console.log(`name: ${kindOf(named(name))}`);
    return name;
};
/** `prefix` and six letters, of the kind whose number reads back as the name; told to this library. */
export const readableName = (prefix) => named(drawReadable(prefix));
/** `prefix` and six letters, of the kind that is stored HASHED, on purpose; told to this library. */
export const hashedName = (prefix) => named(drawHashed(prefix));
/** An account as the NODE writes it (the text of its number), as the walk names the account of that number; as it is where the walk names none. */
export const spelled = (said) => (typeof said === "string" ? (told.get(said) ?? said) : said);
/**
 * A walk's accounts, by what the walk calls each (`{ A, B }`): told to this library, and THE KIND OF EACH NAME SAID
 * in one line of the walk's output, whether the walk drew the name or was given it.
 */
export const accounts = (names) => {
    for (const name of Object.values(names)) named(name);
    console.log(`names: ${Object.entries(names).map(([as, name]) => `${as} = ${kindOf(name)}`).join("; ")}`);
};
export { kindOf, numberText };
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
export const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
/** The step after which the walk expects, wrongly, that it did not hold (WRONG_AT_STEP); undefined: none. */
const wrongAt = process.env.WRONG_AT_STEP === undefined ? undefined : Number(process.env.WRONG_AT_STEP);
if (wrongAt !== undefined && !(Number.isInteger(wrongAt) && wrongAt >= 1)) {
    console.error(`signin-lib.mjs: WRONG_AT_STEP is ${JSON.stringify(process.env.WRONG_AT_STEP)}: it is the number of the step at which the walk's wrong expectation is made, 1 or more. Nothing was started.`);
    process.exit(2);
}
// The app the visitor is on their way to, and the network's wallet. (Each
// asks which account it is to see; only the dock is entered unasked.)
export const app = process.env.APP ?? "profiles";
export const wallet = process.env.WALLET ?? "tokens";
// The network's host name: each test network has its own (PSIBASE_HOST).
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
export const root = `${host}:${port}`;
export const SIGN_IN = `${S}://supervisor.${root}/sign-in.html`;
export const shots = process.env.SHOTS ?? "/tmp/sign-in-flow-shots";
fs.mkdirSync(shots, { recursive: true });
export const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
// PSIBASE_CA, as signed-log.mjs does it: the node's own certificate is asked of the node and CHECKED AGAINST THAT CA
// here (Node's TLS: a certificate the CA did not sign ends the run before a browser is started); the browser is then
// told that certificate's public key, and that every name under the network's is this machine and no other name is
// anywhere.
const pinned = async () => {
    const dir = process.env.PSIBASE_CA;
    if (!dir) return [];
    const ca = path.join(dir, "ca.pem");
    if (!fs.existsSync(ca) || !fs.statSync(ca).isFile()) throw new Error(`PSIBASE_CA is ${dir}, and there is no certificate at ${ca}: PSIBASE_CA names the DIRECTORY of the certificate authority (the one that holds ca.pem), not a file`);
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `supervisor.${host}`, ca: fs.readFileSync(ca) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA ${ca} for supervisor.${host}: ${e.message}`)));
    });
    return [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`];
};
const pins = await pinned().catch((e) => {
    console.error(`signin-lib.mjs: ${String(e?.message ?? e).split("\n")[0].slice(0, 300)}. Nothing was started.`);
    process.exit(2);
});
// (With a pinned certificate the browser is started as signed-log.mjs starts it; without one, as before.)
export const browser = await chromium.launch({ executablePath: exe, headless: true, ...(pins.length ? { args: ["--disable-features=LocalNetworkAccessChecks", ...pins] } : {}) });

// ------------------------------------------- what the windows asked for and were not answered
//
// THE RECORD (request-record.mjs). Playwright tells it of every request of a window: that it was made, its status
// line, its end, its failure. A session of the walk's own to each tab tells it what the browser's network record has
// of the same requests (`browserSays`). A tab's first requests can be over before that session is there: they are
// listed without the browser's part, and their lines say so. And each tab tells it of the workers it starts
// (`workersSaid`): the request for a worker's own script is never said to have ended, and is not a stall.
//
// THE WALK'S OWN REQUEST (the record says when one is due, and how many there may be): a GET for OWN_PATH to the host
// of a request that has had no status for twenty seconds, ON A CONNECTION OF ITS OWN: Node's https with no agent, so
// none of the browser's connections and none kept from before. Only over https and only to the chain under test (the
// record's `ours`), with no cookie and nothing of a page's. It waits OWN_WAIT_MS for a status line at most, and
// holds no process open.
const OWN_WAIT_MS = 10000;
const ownAsk = (to) =>
    new Promise((resolve) => {
        const name = to.slice(0, to.lastIndexOf(":"));
        const ca = process.env.PSIBASE_CA ? fs.readFileSync(path.join(process.env.PSIBASE_CA, "ca.pem")) : undefined;
        // (Where the browser was told that every name of the network is this machine, the walk's own request goes there too.)
        const request = https.request({ host: pins.length ? "127.0.0.1" : name, port: Number(port), servername: name, path: OWN_PATH, method: "GET", headers: { Host: to, Connection: "close" }, agent: false, timeout: OWN_WAIT_MS, ...(ca ? { ca } : {}) }, (answer) => {
            answer.resume();
            resolve({ status: answer.statusCode });
        });
        request.on("socket", (socket) => socket.unref());
        request.on("timeout", () => request.destroy(Object.assign(new Error("no answer"), { code: `no status line in ${OWN_WAIT_MS} ms` })));
        request.on("error", (e) => resolve({ error: String(e.code ?? e.message) }));
        request.end();
    });
const asks = requestRecord({ ...(S === "https" ? { ask: ownAsk } : {}), ours: (to) => to === root || to.endsWith(`.${root}`) });
/** The record is a look: nothing it is told ends a walk. */
const fed =
    (tell) =>
    (...said) => {
        try {
            tell(...said);
        } catch {
            // (Said of a tab that is gone, or in a shape the record does not take.)
        }
    };
/**
 * Whether the frame that made the request `r` is still there, to be asked when a line of the request is printed:
 * "attached", "moved" (attached, at another address than it asked from) or "gone". A document's own request moves
 * its frame by being answered: that is not said of it. Nothing where the request has no frame. (A WORKER'S REQUEST
 * HAS ONE, as the browser library gives it: a frame its worker was started under. So a worker's own script is not
 * known by having no frame: the tab says which workers it started, `workersSaid`.)
 */
const askerOf = (r) => {
    let frame;
    try {
        frame = r.frame();
    } catch {
        return undefined;
    }
    const from = frame.url();
    const moves = r.isNavigationRequest();
    return () => (frame.isDetached() ? "gone" : moves || frame.url() === from ? "attached" : "moved");
};
/** What the record takes of the browser's account of a response. Of its headers: the Content-Length, as a number, and no other. */
const headOf = (response) => {
    const length = Object.entries(response.headers ?? {}).find(([name]) => name.toLowerCase() === "content-length")?.[1];
    const ms = (value) => (typeof value === "number" && value >= 0 ? Math.round(value) : undefined);
    return { status: response.status, protocol: response.protocol, connectionId: response.connectionId, connectionReused: response.connectionReused, length: /^\d+$/.test(String(length ?? "")) ? Number(length) : undefined, began: response.timing?.requestTime, sent: ms(response.timing?.sendEnd), headers: ms(response.timing?.receiveHeadersEnd) };
};
/**
 * `tab` tells the window's record `seen` of every worker it starts, by the address of the worker's own script: the
 * request for that script is one whose end the walk is never told (request-record.mjs, its head).
 */
const workersSaid = (tab, seen) => void tab.on("worker", fed((worker) => seen.worker(worker.url())));
/** A session of the walk's own to `tab`, over which the browser tells the window's record `seen` of the tab's requests. Where the tab is gone before the session is made, the record goes without. */
const browserSays = async (context, tab, seen) => {
    try {
        const session = await context.newCDPSession(tab);
        session.on("Network.requestWillBeSent", fed((e) => seen.sent(e.requestId, { method: e.request.method, url: e.request.url, stamp: e.timestamp })));
        // (Of this event the request's id is taken, and nothing else: it carries the request's headers.)
        session.on("Network.requestWillBeSentExtraInfo", fed((e) => seen.left(e.requestId)));
        session.on("Network.responseReceived", fed((e) => seen.head(e.requestId, headOf(e.response))));
        session.on("Network.dataReceived", fed((e) => seen.data(e.requestId, { decoded: e.dataLength, encoded: e.encodedDataLength })));
        session.on("Network.loadingFinished", fed((e) => seen.ended(e.requestId)));
        session.on("Network.loadingFailed", fed((e) => seen.ended(e.requestId)));
        await session.send("Network.enable");
    } catch {
        // (The tab went as it came.)
    }
};

/** How long a frame's own fetch has to be answered (request-record.mjs, "THE FRAME'S OWN FETCH"). One constant. */
const AGAIN_MS = 10000;
/**
 * THE FRAME'S OWN FETCH, as the record's `askedAgain` asks for it: the frame that asked for `request` (the browser
 * library's object for it) GETs `url` itself, from inside the frame and past the browser's cache, and has AGAIN_MS to
 * be answered; with it, the addresses of the workers the browser library lists for that frame's page. (What the frame
 * is given to run touches nothing of the page's: it fetches, reads the status line, and lets the body go.)
 */
const frameFetches = async (request, url) => {
    const frame = request.frame();
    if (frame.isDetached()) return { gone: true };
    let late;
    const got = await Promise.race([
        frame.evaluate(
            async ({ url, limit }) => {
                const began = performance.now();
                const ms = () => Math.round(performance.now() - began);
                const end = new AbortController();
                const timer = setTimeout(() => end.abort(), limit);
                try {
                    return { status: (await fetch(url, { cache: "no-store", signal: end.signal })).status, ms: ms() };
                } catch (e) {
                    return end.signal.aborted ? { none: true, ms: ms() } : { error: String(e?.message ?? e), ms: ms() };
                } finally {
                    clearTimeout(timer);
                    end.abort();
                }
            },
            { url, limit: AGAIN_MS },
        ),
        // (A frame that does not run what it is given: said as that, a little after the fetch's own limit.)
        new Promise((resolve) => {
            late = setTimeout(() => resolve({ error: "the frame did not run what the walk gave it", ms: AGAIN_MS + 5000 }), AGAIN_MS + 5000);
        }),
    ]).finally(() => clearTimeout(late));
    return { ...got, workers: frame.page().workers().map((worker) => worker.url()) };
};
/**
 * What `p`'s window says of its unanswered requests of kind script once the frames that asked for them have fetched
 * them themselves: lines (request-record.mjs `askedAgain`), none where it has no such request. FOR A STEP'S OWN LINE,
 * where the step found nothing to go on with. NOTHING IT MEETS FAILS A WALK: what is thrown is a line.
 */
export const scriptsAskedAgain = (p) =>
    Promise.resolve()
        .then(() => p.unanswered.askedAgain(frameFetches))
        .catch((e) => [`could not ask: ${String(e?.message ?? e).slice(0, 120)}`]);

export const people = [];
/** One visitor: a browser profile, one page, and the passkeys of one device. */
export const person = async (label, hasPrf, { userAgent } = {}) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, ...(userAgent ? { userAgent } : {}) });
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate")
                    console.log(
                        `PASSKEY_PROMPT ${m} allow=${o.publicKey.allowCredentials?.length ?? 0} at=${location.host}`,
                    );
                return orig(o);
            };
        }
    });
    const page = await context.newPage();
    const log = [];
    const visited = [];
    // What has been asked and not answered: when a page stops responding, this is what it waits for. (The window's
    // record, request-record.mjs: `held()` gives a step its window's own unanswered requests.)
    const unanswered = asks.window(windowOf({ label }));
    // (Each address without the handle of what a passkey unlocked: signup-steps.mjs `noHandle`.)
    context.on("request", fed((r) => unanswered.asked(r, { method: r.method(), kind: r.resourceType(), url: noHandle(r.url()), asker: askerOf(r) })));
    context.on("response", fed((answer) => unanswered.status(answer.request(), answer.status())));
    context.on("requestfinished", fed((r) => unanswered.finished(r)));
    context.on("requestfailed", fed((r) => unanswered.failed(r, r.failure()?.errorText ?? "no reason given")));
    context.on("page", (tab) => {
        workersSaid(tab, unanswered);
        void browserSays(context, tab, unanswered);
    });
    workersSaid(page, unanswered);
    await browserSays(context, page, unanswered);
    const { cdp, authenticatorId } = await equip({ context, log, visited }, page, hasPrf);
    const one = { context, page, log, visited, unanswered, cdp, label, authenticatorId, hasPrf };
    people.push(one);
    return one;
};

let n = 0;
export const results = [];
// A WINDOW WITH A SECRET ON ITS PAGE (secret-on-page.mjs): a signing key shown, or typed into a field. A walk says so
// before the key can be there (`secretOn`), and takes that back (`noSecretOn`) only once it has read that the page
// holds the key no more. Of such a window NO PICTURE IS TAKEN (`snap`, by whoever asks; `pictureOf`, for a picture a
// walk takes by itself) AND A FAILED STEP DOES NOT READ ITS TEXT (`step`): a step that fails in between never takes
// the mark off, so its failure records the window's address, its frames and the end of its log, and nothing of what
// the page shows. (And those lines, as every line of this process, hold no key the walk has said it read:
// `secretRead`, at the top of this file.)
// THE END OF ITS LOG ONLY ONCE THE WALK HAS SAID A KEY. Between the mark and the key's reading the page may have
// written to its console a key the walk has not read yet, and nothing could keep that out of a line: until a key was
// said, fixed words stand where the end of a marked window's log would be. The marks are told of the keys said.
const secrets = secretPages(lines.said);
/** A secret can be on `p`'s page from here. */
export const secretOn = (p) => secrets.on(p);
/** It is there no more: the walk has read that it is not. */
export const noSecretOn = (p) => secrets.off(p);
/**
 * A picture of the visitor's page: its file, or words that say why there is none (a secret is on the page, above).
 * `fullPage: false` for a page with a menu open: Chromium takes a full page's
 * picture by resizing the window for a moment (1 px wide, seen in the vault's window a sign-up ends in), and a
 * sidebar that has a narrow form (shared-ui `useIsMobile`) changes to it and back, which takes its open menu away.
 */
export const snap = (p, name, { fullPage = true } = {}) =>
    secrets.picture(p, async () => {
        const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
        await p.page.screenshot({ path: file, fullPage }).catch(() => {});
        return file;
    });
/**
 * A PICTURE A WALK TAKES BY ITSELF (of a window of `p`'s, into a file of the walk's own naming) ASKS THE SAME MARKS:
 * what `take` gives, or the words that say why there is none. `take` IS NOT CALLED while a secret is on `p`'s page.
 * A walk that makes a person on this library (`signUp`, `newAccount`) takes every picture of its own through this:
 * the step that makes the person types a key, and can end with its mark on (person-by-key.mjs).
 */
export const pictureOf = (p, take) => secrets.picture(p, take);
// THE WINDOW A STEP STANDS IN. A step is started with one visitor and may go on in another's window (a second
// browser of the same person, a visitor made inside the step): it says so as it goes (`goesOnIn`), and WHAT A FAILURE
// RECORDS (the address, the frames, the picture, the text, the end of the log) IS OF THAT WINDOW, not of the one the
// step was started with: a record of a window nothing was waited for in says nothing of the failure.
let hand;
/** The step goes on in `p`'s window from here. Gives `p`. */
export const goesOnIn = (p) => (hand = p);
/** What a window is called in a failure's lines. */
const windowOf = (p) => (p.label ? `${p.label}'s window` : "the step's window");
export const step = async (p, label, fn) => {
    p.log.length = 0;
    p.visited.length = 0;
    hand = p;
    try {
        const out = await fn(p.page);
        // THE WRONG-EXPECTATION LINE (WRONG_AT_STEP, at the top of this file): the step held, and the walk expects here that it did not.
        if (results.length + 1 === wrongAt) throw new Error(`THE WRONG-EXPECTATION LINE (WRONG_AT_STEP=${wrongAt}): the step held, and the walk expects here that it did not; what follows is what a failure records`);
        results.push(true);
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        // (The window the step stood in when it failed.)
        const w = hand;
        // First, before anything that waits on a page: what EVERY window had asked for and not been answered, each
        // line with its window and whether the step stood there (a request another window waits for is not what this
        // step waited for); with every window's counts and its last failed requests (request-record.mjs).
        for (const line of asks.said({ stood: w.unanswered })) console.log(`     ${line}`);
        // (Every address below without the handle of what a passkey unlocked: signup-steps.mjs `noHandle`.)
        for (const one of people) if (one !== w) console.log(`     ${windowOf(one)}, not recorded below, is at ${noHandle(one.page.url()).slice(0, 140)}`);
        console.log(`     what follows is of ${windowOf(w)}, where the step stood`);
        for (const f of w.page.frames()) console.log("     frame " + noHandle(f.url()).slice(0, 110));
        console.log("     at " + noHandle(w.page.url()) + "  (" + (await snap(w, "fail")) + ")");
        // (Not read where a secret is on that window's page, as no picture of it was taken: `secretOn`, above.)
        const text = await secrets.text(w, () => w.page.locator("body").innerText().catch(() => ""));
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        // (Of a window a secret is on, only once the walk has said a key, which the lines then do not hold: `secrets`, above.)
        for (const l of secrets.log(w, () => w.log.slice(-25))) console.log("     " + l);
        console.log(`\n${results.length} passed, 1 failed${open.summary() ? `, ${open.summary()}` : ""}`);
        await browser.close();
        process.exit(1);
    }
};
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
// A CHECK THAT IS OPEN (open-lines.mjs): red for a filed fault of a page. A walk names its open checks once,
// before its first step (`openOn`: the id of each, its issue, the words it fails with), and holds each with `held`
// where it would `check`. Failing as listed, the check is printed as OPEN and THE STEP GOES ON; holding, or failing
// otherwise, it fails the step as any check does. The walk's end counts them, and a listed check that was never
// reached fails the walk there (`done`).
let open = openLines();
let listedOpen = [];
/** The walk's open checks: `listed` as open-lines.mjs `openLines` takes them. */
export const openOn = (listed) => {
    open = openLines(listed);
    listedOpen = Object.keys(listed);
};
/**
 * ONE listed check is taken off this run's list: the run did not come to it (it was stopped before, or the press the
 * check is of could not be made), which the walk says in a line of its own. What was judged of the others stands.
 */
export const openOff = (id) => {
    listedOpen = listedOpen.filter((listed) => listed !== id);
};
/** `check`, for a check that may be on the walk's list of open ones (`id`). */
export const held = (id, ok, what) => {
    const judged = open.judge(id, ok ? [] : [what]);
    if (judged.open) return void console.log(`${open.mark(id)} ${id}: ${what}`);
    if (judged.fails.length) throw new Error(judged.fails.join(" "));
};

// ------------------------------------------------------------ the chain

export const chainId = async (p) =>
    (await (await p.context.request.get(`${S}://supervisor.${root}/common/chainid`)).json()).toLowerCase();
export const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    // (Its partner is an account as the node writes it: given as the walk names that account, `spelled`.)
    const account = (await r.json()).data?.account;
    return account ? { ...account, partner: spelled(account.partner) } : account;
};

// ----------------------------------------------------------- the device

/** The passkeys on the visitor's device, with the account each says it is for. */
export const passkeys = async (p) =>
    (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.map(
        (c) => ({ ...c, says: Buffer.from(c.userHandle ?? "", "base64").toString() }),
    );
export const prompts = (p) => ({
    create: p.log.filter((l) => l.includes("PASSKEY_PROMPT create")).length,
    get: p.log.filter((l) => l.includes("PASSKEY_PROMPT get")).length,
    // How many of the "get" prompts named the passkey wanted.
    narrowed: p.log.filter((l) => /PASSKEY_PROMPT get allow=[1-9]/.test(l)).length,
});
/** What the browser remembers on the supervisor's origin. */
export const remembered = (p) =>
    p.page.evaluate(() => ({
        accounts: JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null"),
        session: !!localStorage.getItem("psibase.guest-session.v1"),
        passkey: localStorage.getItem("psibase.has-passkey.v1"),
    }));
/** Whose session the browser holds for `host`: the account as the walk names it (`spelled`; the node writes the text of the account's number). */
export const sessionSub = async (p, host = app) => {
    const c = (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c || !c.value) return undefined;
    return spelled(JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub);
};

// ------------------------------------------------------------- the page

export const welcome = (page) => page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
export const buttonSays = (page, text) =>
    page.waitForFunction(
        (want) => document.getElementById("btn-create-label")?.textContent?.trim() === want,
        text,
        { timeout: T },
    );
export const notice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** Going to the app without being signed in: wherever the sign-in page puts them. */
export const toFirstScreenOrStep = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#signin", { timeout: T });
};
/** The first screen for someone on their way to the app. */
export const toFirstScreen = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
};
/** signup-steps.mjs `carryOn`, on the way to the app unless the script says where. (The name is told to this library, and its kind said, where the walk has not: `met`.) */
export const carryOn = (p, name, options = {}) => carry(p, met(name), { host: `${app}.${root}`, ...options });
/** "New here?": the first screen's button for the sign-in provider. */
export const PROVIDER = "#start-new:not([hidden]) #start-providers button >> nth=0";
/** The chain's operator, from what the walk was handed (person-by-key.mjs `operatorDoor`); none for a walk that was handed only an address. */
const door = operatorDoor({ host });
/**
 * A NEW PERSON OF THE WALK, from the sign-in page's first screen (person-by-key.mjs): the operator makes the account
 * with a key file, the person takes it in on the sign-in page in two rounds, and is carried on to the app (`host`:
 * another place they are on their way to). From then on the account signs with the person's passkey; ITS OWNER KEY
 * STAYS THE KEY FILE'S, whose place is `p.ownerKeyFile` (never printed). Gives what was done, each thing once, as
 * `carryOn` does (`did.pressed` too). (The name is told to this library, and its kind said, where the walk has not.)
 * `by: "secret-key"` with `typeSecret`: for a visitor with no passkey, who types their secret key in its place.
 * A WALK WITH NO DOOR ENDS HERE: the one line, its browser closed, the status 2.
 */
export const signUp = async (p, name, options = {}) => {
    if (!door) await noDoor({ close: () => browser.close() });
    const to = options.host ?? `${app}.${root}`;
    const made = await personByKey(p, met(name), {
        operator: door,
        host: to,
        // (The account's keys page: the sign-in page's manage step, by its address, as this library's walks go there.)
        toKeys: (page, who) => page.goto(`${SIGN_IN}?step=manage&app=${to.split(".")[0]}&path=/&account=${who}`),
        secrets: { read: secretRead, on: () => secretOn(p), off: () => noSecretOn(p) },
        asks: () => prompts(p),
        ...(options.by ? { by: options.by, typeSecret: options.typeSecret } : {}),
        ...(options.limit ? { limit: options.limit } : {}),
    });
    p.ownerKeyFile = made.ownerKeyFile;
    return made.did;
};
/** From the first screen through the provider to the screen that asks for the username. */
export const toNameScreen = async (p, handle) => {
    await p.page.click(PROVIDER);
    // The sign-up service's own page (gofractally/psibase#2390): the ways it offers, its provider; then the invite
    // it made, on the invite's own page, which asks for the name (gofractally/psibase#2532).
    await p.page.waitForSelector(HOW, { timeout: T });
    await p.page.click(HOW);
    // (A provider with a page of its own, #login and #approve, is told the handle. The development provider has no
    // page, and every sign-up through it is an identity of its own.)
    await p.page.waitForSelector(`#login, ${NAME_FORM} #handle`, { timeout: T });
    if (await visible(p.page, "#login")) {
        await p.page.fill("#login", handle);
        await p.page.click("#approve");
    }
    await p.page.waitForSelector(`${NAME_FORM} #handle:not([disabled])`, { timeout: T });
};
export const nameHint = async (page) => ((await page.locator("#handle-says").innerText().catch(() => "")) ?? "").trim();
export const acctNotice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** What a sign-up keeps for itself while it has no passkey (signup.ts): for this tab, on the supervisor's origin. */
export const signUpKept = (p) => p.page.evaluate(() => sessionStorage.getItem("psibase.sign-up.v1"));
export const signOutEverywhere = async (p) => {
    await p.page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await p.page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await p.page.click("#btn-forget");
    await welcome(p.page);
};
/**
 * For a walk's end, after its last step: an open check the walk never reached is said, and is a failure (its list is
 * not what the walk showed). Gives how many those are, and what the last line says of the checks that are open.
 */
export const openEnd = () => {
    const unjudged = open.unjudged(listedOpen);
    for (const id of unjudged) console.log(`FAIL the list of open checks names ${id} (issue ${open.issue(id)}), which the walk did not reach`);
    return { failed: unjudged.length, summary: open.summary() ? `, ${open.summary()}` : "" };
};
/** Ends a suite: the count, and the browser closed. */
export const done = async (note = "") => {
    const end = openEnd();
    // (What a failure prints of the windows' requests, at a walk's end too: one take's can then be held beside another's.)
    console.log("\nrequests, at the walk's end:");
    for (const line of asks.said()) console.log(`     ${line}`);
    console.log(`\n${results.length} passed, ${end.failed} failed${end.summary}`);
    if (note) console.log(note);
    await browser.close();
    if (end.failed) process.exit(1);
};

/** A new visitor, made a person of the walk as `name` on the way to the app (`signUp`), and returned. */
export const newAccount = async (label, name, hasPrf = true) => {
    const p = await person(label, hasPrf);
    await toFirstScreen(p.page);
    await signUp(p, name);
    return p;
};

// THE PLACES OF THE VAULT'S KEY STORE. The vault keeps its records in a database of its origin, "psibase-vault". A
// browser that keeps a framed origin's storage apart under each site (Safari) gives the vault's frame under a page
// of another origin a store of its own, which the vault's own pages do not see. The walks' Safari storage mode
// (Vault e2e/partitioned.mjs, in Chromium) plays that by the database's NAME: "psibase-vault@<the top page's
// origin>" for the vault's frames under a page of that origin, "psibase-vault" for the vault's own pages. A tab at
// the vault's own address sees them all there, so a walk can say IN WHICH PLACE a key is kept.
/** The place of the vault's own pages (and, as any browser, of its frames too). */
export const VAULT_OWN = "psibase-vault";
/** The place of the vault's frames under a page of `host` (the sign-in pages' host: "supervisor"), in the Safari storage mode. */
export const vaultPlaceUnder = (host) => `${VAULT_OWN}@${S}://${host}.${root}`;
/**
 * The vault origin's records of the key store: the names of the public keys it keeps keys for, each with its
 * `place`. Those of the vault's own pages; `everyPlace`: those of every place of the vault's.
 */
export const vaultKeys = async (p, { everyPlace = false } = {}) => {
    const tab = await p.context.newPage();
    await tab.goto(`${S}://vault.${root}/frame.html`);
    const ids = await tab.evaluate(async (own) => {
        const kept = [];
        // (Only databases that are there: opening one that is not would make an empty one in the vault's place.)
        for (const { name } of await indexedDB.databases()) {
            if (name !== own && !String(name).startsWith(`${own}@`)) continue;
            const db = await new Promise((ok, no) => {
                const r = indexedDB.open(name);
                r.onsuccess = () => ok(r.result);
                r.onerror = () => no(r.error);
            });
            try {
                if (!db.objectStoreNames.contains("vaults")) continue;
                const rows = await new Promise((ok, no) => {
                    const q = db.transaction("vaults").objectStore("vaults").getAll();
                    q.onsuccess = () => ok(q.result);
                    q.onerror = () => no(q.error);
                });
                for (const x of rows) if (String(x.id).startsWith("key:")) kept.push({ place: name, id: x.id.slice(4), account: x.account });
            } finally {
                db.close();
            }
        }
        return kept;
    }, VAULT_OWN);
    await tab.close();
    return everyPlace ? ids : ids.filter((k) => k.place === VAULT_OWN);
};
