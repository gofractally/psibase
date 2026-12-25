// AN ADMIN WHOSE WAY IN IS A SECRET KEY, in a browser, on this tree's BUILT
// admin UI (gofractally/psibase#3019): the passkey's set-up screen with the
// one link under its button, "Other options" (a key the page makes, a key of
// one's own), the key's sign-in screen, and what a password manager reads of
// each field.
//
// THIS DOES NOT TEST THE NODE: IT USES THE STAND-IN, NOT A NODE. Nothing
// listens anywhere. The page's own files are served from the built
// directory, `/admin-login/*` and `/vault` are answered by the stand-in
// (admin-login-standin.mjs, beside this file; Playwright's `route`), every
// other path of the admin host gets a small fixed answer, and every other
// host is refused (503). Every request the browser makes is written down
// with its host, address, headers and body: that is how "nothing was sent"
// and "nothing of the key was sent" are held.
//
// WHAT IS WALKED (each step says the fault it is there to catch):
//   1. First set-up is the passkey's screen. The key is not offered on it:
//      the one way to it is the link "Other options" under the button.
//   2. "Make a new secret key for me": a wrong one-time password is refused
//      on that screen in the node's words and no key is shown; the right
//      one shows a key, hidden until "Show"; "Finish set-up" waits for the
//      box "I have kept this key"; then the admin pages.
//   3. "Sign out": the key's sign-in screen, not the passkey's. A key with
//      one character changed is refused on the page and nothing is sent; a
//      well-formed key that is not the admin's is refused in the node's
//      words; the kept key signs in. The vault locked while the pages are
//      open: the same screen with the one sentence, and the key unlocks it.
//   4. A second node, "Use a secret key I already have": free text and hex
//      are refused on the page before anything is sent; a well-formed key
//      sets the node up in one press, and signs in afterwards.
//   5. Nothing of a key is kept: a key's field is empty as soon as its
//      form was sent, also when the screen stays up after a refusal; after
//      each screen closes no storage,
//      cookie, address, request or field holds it; and while a screen of
//      the set-up or of the sign-in is up, no host but the page's own is
//      asked anything.
//   6. What a password manager goes by, read from the document: each key
//      field's type, autocomplete and name, and the field before it that
//      says whose password it is.
//
// A KEY IS HANDLED AS A PERSON HANDLES IT. The made key is read from its
// field after "Show" (and from the clipboard after "Copy"). A key goes into
// a field by a click on the field and the keyboard's text input, which is
// what a paste is to the page. Nothing here sets the page's state, calls a
// function of the page's, or runs script in the page to put a key anywhere.
// No key is printed: a failure names what was found and where.
//
//   PSIBASE_HOST=<host> ADMIN_UI_DIST=<dist> node admin-key.mjs [port]
//
// `ADMIN_UI_DIST`: this tree's built admin UI (it has index.html); without
// it, a directory given in the port's place, or ../dist. `port`: the port
// in the page's address (8443 if none is given; nothing listens on it).
// `playwright-core` is found in a `node_modules` above this file, or at
// PLAYWRIGHT_CORE (run from a copy beside one, as the other suites are);
// the browser at CHROME.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { adminLoginStandIn } from "./admin-login-standin.mjs";

const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");

// ---- A secret key's text (Bitcoin's wallet import format, as src/lib/admin-key.ts writes and reads it), and what is searched for.
const ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest();
const base58 = (bytes) => {
    let number = BigInt(`0x${Buffer.from(bytes).toString("hex")}`);
    let text = "";
    for (; number > 0n; number /= 58n) text = ALPHABET[Number(number % 58n)] + text;
    for (const byte of bytes) {
        if (byte !== 0) break;
        text = `1${text}`;
    }
    return text;
};
const unbase58 = (text) => {
    let number = 0n;
    for (const character of text) {
        const digit = ALPHABET.indexOf(character);
        if (digit < 0) throw new Error("the text has a character that no secret key has");
        number = number * 58n + BigInt(digit);
    }
    const hex = number === 0n ? "" : number.toString(16);
    let zeros = 0;
    while (text[zeros] === "1") zeros += 1;
    return Buffer.concat([Buffer.alloc(zeros), Buffer.from(hex.length % 2 ? `0${hex}` : hex, "hex")]);
};
/** The text of 32 bytes, in the spelling the page writes: 52 characters that start with K or L. */
const keyText = (key) => {
    const body = Buffer.concat([Buffer.from([0x80]), key, Buffer.from([0x01])]);
    return base58(Buffer.concat([body, sha256(sha256(body)).subarray(0, 4)]));
};
/** The 32 bytes of a key's text in that spelling, its check bytes held to; throws for a text that is none. */
const keyBytes = (text) => {
    const raw = unbase58(text);
    if (raw.length !== 38 || raw[0] !== 0x80 || raw[33] !== 0x01) throw new Error("the text is not a secret key in the spelling the page writes");
    if (!sha256(sha256(raw.subarray(0, 34))).subarray(0, 4).equals(raw.subarray(34))) throw new Error("the text's check bytes are wrong");
    return Buffer.from(raw.subarray(1, 33));
};
/**
 * 32 bytes that are a key: not zero, and below the order of secp256k1, which
 * the page asks of a key (the first bit is cleared, the last one set).
 * `plainHex`: drawn again until their hex has no "0", the one hex digit a
 * key's text cannot have, so that what the page says of that hex is that it
 * is too long and not that it has a wrong character.
 */
const newKey = ({ plainHex = false } = {}) => {
    for (;;) {
        const key = crypto.randomBytes(32);
        key[0] &= 0x7f;
        key[31] |= 0x01;
        if (!plainHex || !key.toString("hex").includes("0")) return key;
    }
};
/** A key's text with one character changed, in the middle, for another that a key's text can have. */
const damaged = (text) => {
    const at = Math.floor(text.length / 2);
    return text.slice(0, at) + ALPHABET[(ALPHABET.indexOf(text[at]) + 1) % ALPHABET.length] + text.slice(at + 1);
};
/**
 * What must be nowhere once a key's screen is gone: `[what, text, anyCase]`.
 * Of a well-formed key: its text, its 32 bytes, and the two secrets that
 * are made from them and never leave the page bare (the vault's unlock
 * secret, which goes sealed in a box; the sign-in key's own number), each
 * in hex, base64url and standard base64. Of any other text: the text.
 */
const secretsOf = (text) => {
    let key;
    try {
        key = keyBytes(text);
    } catch {
        return [["a text that was typed where a key goes", text, false]];
    }
    const made = (info) => Buffer.from(crypto.hkdfSync("sha256", key, Buffer.alloc(0), info, 32));
    const parts = [
        ["the key's 32 bytes", key],
        ["the unlock secret that is made from the key", made(Buffer.from("psibase node vault unlock v1"))],
        ["the sign-in key's number", made(Buffer.concat([Buffer.from("psibase node admin key sign-in v1"), Buffer.from([0])]))],
    ];
    return [
        ["the key's text", text, false],
        ...parts.flatMap(([what, bytes]) => [
            [`${what} in hex`, bytes.toString("hex"), true],
            [`${what} in base64url`, bytes.toString("base64url"), false],
            [`${what} in base64`, bytes.toString("base64").replace(/=+$/, ""), false],
        ]),
    ];
};
/** Which of `secrets` are in which of `places` (`[where, text]`): hex in either case, the rest as written. */
const foundIn = (places, secrets) => {
    const found = [];
    for (const [where, text] of places) {
        if (typeof text !== "string" || !text) continue;
        const lower = text.toLowerCase();
        for (const [what, secret, anyCase] of secrets) if (anyCase ? lower.includes(secret) : text.includes(secret)) found.push(`${what}, in ${where}`);
    }
    return found;
};

// ---- Where the page is, and the browser.
const here = path.dirname(fileURLToPath(import.meta.url));
const given = process.argv[2];
const port = /^\d+$/.test(given ?? "") ? given : "8443";
const DIST = path.resolve(process.env.ADMIN_UI_DIST ?? (given && !/^\d+$/.test(given) ? given : path.join(here, "..", "dist")));
if (!fs.existsSync(path.join(DIST, "index.html"))) {
    console.error(`${DIST} has no index.html: build the admin UI first, or name its directory in ADMIN_UI_DIST`);
    process.exit(2);
}
const rootHost = process.env.PSIBASE_HOST ?? "psibase.localhost";
const host = `x-admin.${rootHost}:${port}`;
const ORIGIN = `https://${host}`;
const PASSWORD = "one-time-password-for-the-test";
const T = 20000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };

const ENROLL_BEGIN = "/admin-login/key/enroll/begin";
const ENROLL_FINISH = "/admin-login/key/enroll/finish";
const SIGN_IN_BEGIN = "/admin-login/key/begin";
const SIGN_IN_FINISH = "/admin-login/key/finish";
/** The answers that let a visitor in: a set-up's and a sign-in's. */
const LETS_IN = new Set([ENROLL_FINISH, SIGN_IN_FINISH]);
const PASSKEY_ROUTES = new Set(["/admin-login/enroll/begin", "/admin-login/enroll/finish", "/admin-login/begin", "/admin-login/finish"]);
const B64URL = /^[A-Za-z0-9_-]+$/;
/** A key's text as the page writes it. */
const KEY_TEXT = /^[KL][1-9A-HJ-NP-Za-km-z]{51}$/;

// The page's words (src/lib/admin-login.ts, src/lib/admin-key.ts, src/admin-login/key-screens.tsx).
const KEY_WRONG = "This is not the secret key of this node's admin.";
const LOCKED_KEY = "This node is locked. Sign in with the secret key to unlock it.";
const COPIED = "Copied. Put it in your password manager now.";
const NOT_COPIED = "This browser did not let the page copy the key. Show it, and copy it by hand.";
const MISTAKE = /^This secret key has a mistake in it/;
const NOT_A_KEY_CHARACTER = /^This is not a secret key: it has a character that no secret key has/;
const NOT_A_KEY_LENGTH = /^This is not a secret key: it is too short or too long/;

const browser = await chromium.launch({ executablePath: exe, headless: true });
let passed = 0;
const failed = [];
const skipped = [];
const step = async (name, run) => {
    try {
        await run();
        passed += 1;
        console.log(`ok   ${name}`);
    } catch (e) {
        failed.push(name);
        console.log(`FAIL ${name}\n     ${String(e.message).split("\n").join("\n     ")}`);
    }
};
const skip = (name, why) => {
    skipped.push(name);
    console.log(`skip ${name}: ${why}`);
};
const expect = (ok, message) => {
    if (!ok) throw new Error(message);
};
const same = (got, want, what) => expect(JSON.stringify(got) === JSON.stringify(want), `${what}: ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);
const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const parsed = (text) => {
    try {
        return JSON.parse(text);
    } catch {
        return undefined;
    }
};

/**
 * A visitor: a browser profile with one page and one passkey device, and
 * the stand-in that is its node. `p.asked`: every request the browser made,
 * in order, with its address, headers and body; of those the stand-in
 * answered, also the status, the body as JSON (`body`) and the answer
 * (`answer`). `p.letIn`: for each answer that let the visitor in, how many
 * requests had been made by then.
 */
const visitor = async (node) => {
    const context = await browser.newContext();
    await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: ORIGIN });
    const p = { context, node, asked: [], letIn: [], errors: [] };
    await context.route(
        () => true,
        async (route) => {
            const request = route.request();
            const url = new URL(request.url());
            const headers = await request.allHeaders();
            const entry = { method: request.method(), host: url.host, path: url.pathname, address: request.url(), headers, post: request.postData() ?? "" };
            p.asked.push(entry);
            // No host but the page's own is there.
            if (url.host !== host) return route.fulfill({ status: 503, body: "not this host", headers: { "Content-Type": "text/plain" } });
            if (entry.method === "GET") {
                const file = path.join(DIST, url.pathname === "/" ? "index.html" : path.normalize(url.pathname));
                if (file.startsWith(DIST) && fs.existsSync(file) && fs.statSync(file).isFile()) return route.fulfill({ status: 200, body: fs.readFileSync(file), headers: { "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream", "Cache-Control": "no-store" } });
            }
            const answer = node.handle(entry.method, url.pathname, headers, entry.post);
            if (answer) {
                entry.status = answer.status;
                entry.body = parsed(entry.post);
                entry.answer = parsed(answer.body);
                if (answer.status === 200 && LETS_IN.has(url.pathname)) p.letIn.push(p.asked.length);
                return route.fulfill({
                    status: answer.status,
                    body: answer.body,
                    headers: { ...(answer.contentType ? { "Content-Type": answer.contentType } : {}), "Cache-Control": "no-store", ...(answer.cookie !== undefined ? { "Set-Cookie": answer.cookie } : {}) },
                });
            }
            // The admin pages' own routes, once they are shown: enough for the shell to draw.
            const fixed = { "/native/admin/status": "[]", "/config": "{}", "/native/admin/keys": "[]", "/admin_accounts": "[]" }[url.pathname];
            return route.fulfill({ status: fixed ? 200 : 404, body: fixed ?? '{"error":"not here"}', headers: { "Content-Type": "application/json" } });
        },
    );
    await context.routeWebSocket(
        () => true,
        (ws) => {
            const url = new URL(ws.url());
            p.asked.push({ method: "WEBSOCKET", host: url.host, path: url.pathname, address: ws.url(), headers: {}, post: "" });
            ws.close({ code: 1008, reason: "" });
        },
    );
    p.page = await context.newPage();
    p.page.setDefaultTimeout(T);
    p.page.on("console", (message) => message.type() === "error" && p.errors.push(message.text().replace(/\s+/g, " ").slice(0, 200)));
    // A passkey device, so that the first screen is the one a browser with passkeys shows; it is never to be used.
    p.cdp = await context.newCDPSession(p.page);
    await p.cdp.send("WebAuthn.enable");
    p.authenticatorId = (
        await p.cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true },
        })
    ).authenticatorId;
    return p;
};

const sel = (id) => `[data-testid="${id}"]`;
const waitFor = (p, id) => p.page.waitForSelector(sel(id), { timeout: T });
/** The element `id` once its attribute `name` is `value`. */
const waitForAttribute = (p, id, name, value) => p.page.waitForSelector(`${sel(id)}[${name}="${value}"]`, { timeout: T });
const count = (p, id) => p.page.locator(sel(id)).count();
/** The admin pages: the gate's own mark around them, and their sidebar drawn. */
const adminPages = async (p) => {
    await p.page.waitForSelector(sel("admin-pages"), { state: "attached", timeout: T });
    await p.page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
    await waitFor(p, "admin-sign-out");
};
const errorText = async (p) => (await p.page.locator(sel("admin-login-error")).innerText({ timeout: T })).trim();
/** The screen's refusal once it matches `pattern` (a refusal of an earlier try is another sentence). */
const refusedWith = async (p, pattern) => {
    await p.page.waitForFunction(([selector, source]) => new RegExp(source).test(document.querySelector(selector)?.textContent?.trim() ?? ""), [sel("admin-login-error"), pattern.source], { timeout: T });
    return errorText(p);
};
const sentTo = (p, pathname) => p.asked.filter((r) => r.host === host && r.path === pathname);
/** How many requests went to the routes of an admin who is a key. */
const keyAsked = (p) => p.asked.filter((r) => r.path.startsWith("/admin-login/key/")).length;
/** How many requests carried a body (the page sends something only by POST). */
const posted = (p) => p.asked.filter((r) => r.method !== "GET" && r.method !== "WEBSOCKET").length;
/** The last request to `pathname`, once there are more than `before` of them and the stand-in has answered it. */
const answered = async (p, pathname, before) => {
    const until = Date.now() + T;
    while (sentTo(p, pathname).length <= before || sentTo(p, pathname).at(-1).status === undefined) {
        if (Date.now() > until) throw new Error(`no answered request to ${pathname} (${sentTo(p, pathname).length} so far)`);
        await pause(50);
    }
    return sentTo(p, pathname).at(-1);
};
const cookie = async (p) => (await p.context.cookies(ORIGIN)).find((c) => c.name === "__Host-ADMIN");

/**
 * A text put into the field `id` as a person puts it there: a click on the
 * field, what it held selected and deleted, and the text given to it as the
 * keyboard gives a paste (one input, no key presses). The field is read
 * back, as a person looks at what they pasted.
 */
const paste = async (p, id, text) => {
    const field = p.page.locator(sel(id));
    await field.click();
    await field.selectText();
    await p.page.keyboard.press("Backspace");
    expect((await field.inputValue()) === "", `the field ${id} was not emptied before the paste`);
    await p.page.keyboard.insertText(text);
    expect((await field.inputValue()) === text, `the field ${id} does not hold what was pasted into it`);
};

/** The field `id` holds nothing: a key that was typed is taken out of its field when the form is sent, whatever comes of it. */
const fieldEmptied = async (p, id, when) => {
    await p.page.waitForFunction((selector) => document.querySelector(selector)?.value === "", sel(id), { timeout: T }).catch(() => undefined);
    expect((await p.page.locator(sel(id)).inputValue()) === "", `the field ${id} still holds what was typed, ${when}`);
};

/**
 * What a password manager goes by, of the field `id`: its type, its
 * autocomplete and its name, and whether a field that says whose password
 * it is (autocomplete "username") comes before it in its form.
 */
const fieldFacts = (p, id) =>
    p.page.locator(sel(id)).evaluate((field) => {
        const fields = field.form ? Array.from(field.form.elements) : [];
        const who = fields.findIndex((other) => other.getAttribute("autocomplete") === "username");
        return { type: field.type, autocomplete: field.getAttribute("autocomplete"), name: field.name, usernameBefore: who >= 0 && who < fields.indexOf(field) };
    });
const CURRENT_PASSWORD = { type: "password", autocomplete: "current-password", name: "password", usernameBefore: true };
const NEW_PASSWORD = { type: "password", autocomplete: "new-password", name: "password", usernameBefore: true };

/**
 * NOTHING OF A KEY IS KEPT. `texts`: every text that was typed or shown as
 * a key so far. Searched: the page's two storages, its cookies (and the
 * browser's own list of them, which has those a page cannot read), its
 * address and history state, and the address, the headers and the body of
 * every request the browser made. `screenGone`: the screen that held the
 * key is closed, so the document and every field in it are searched too.
 */
const nothingKept = async (p, texts, { screenGone }) => {
    const places = Object.entries(
        await p.page.evaluate(
            (withDocument) => ({
                localStorage: JSON.stringify(Object.entries(window.localStorage)),
                sessionStorage: JSON.stringify(Object.entries(window.sessionStorage)),
                "document.cookie": document.cookie,
                "the page's address": window.location.href,
                "the page's history state": JSON.stringify(window.history.state) ?? "",
                ...(withDocument
                    ? {
                          "the document": document.documentElement.outerHTML,
                          "a field of the document": Array.from(document.querySelectorAll("input, textarea"))
                              .map((field) => field.value)
                              .join("\n"),
                      }
                    : {}),
            }),
            screenGone,
        ),
    );
    places.push(["the browser's cookies", (await p.context.cookies()).map((c) => `${c.name}=${c.value}`).join("; ")]);
    p.asked.forEach((r, i) => {
        const which = `request ${i + 1} (${r.method} ${r.host}${r.path})`;
        places.push([`the address of ${which}`, r.address], [`the body of ${which}`, r.post], [`the headers of ${which}`, Object.entries(r.headers).map(([name, value]) => `${name}: ${value}`).join("\n")]);
    });
    same(foundIn(places, texts.flatMap(secretsOf)), [], "what was found of a key");
};
/** The requests `p.asked[from, to)` that went to another host than the page's own. */
const otherHosts = (p, from, to) => [...new Set(p.asked.slice(from, to).filter((r) => r.host !== host).map((r) => `${r.method} ${r.host}${r.path}`))];
/** From request `from` to the last answer that let the visitor in, the screens of the set-up or the sign-in were up: no host but the page's own was asked. */
const onlyOwnHost = (p, from, what) => {
    const to = p.letIn.at(-1);
    expect(to !== undefined && to > from, `${what}: the node let nobody in`);
    same(otherHosts(p, from, to), [], `${what}: requests to other hosts while the screens were up`);
};
/** No passkey was made on the visitor's device, and the passkey's routes were asked nothing. */
const noPasskey = async (p, who) => {
    same((await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.length, 0, `passkeys made on ${who}'s device`);
    same(p.asked.filter((r) => r.host === host && PASSKEY_ROUTES.has(r.path)).map((r) => `${r.method} ${r.path}`), [], `requests of ${who}'s to the passkey's routes`);
};

console.log(`the secret key's screens at ${ORIGIN}, against a STAND-IN for the node's /admin-login routes (this does not test the node)\n`);

// ---- A node armed with the one-time password, and its first visitor.
const node = adminLoginStandIn({ host, rootHost, password: PASSWORD });
const v = await visitor(node);
/** The key the page made, as this script read it from the screen: the only copy there is. */
let KEPT;
/** Every text that was typed or shown as a key, for the search of what is kept. */
const texts = [];
/** How many requests had been made when the screen that is up now was up and quiet. */
let mark = 0;

await step("first set-up: the passkey's screen, and the key is not offered on it; the one way to it is the link under the button (fault: the key offered beside the passkey, or first)", async () => {
    await v.page.goto(`${ORIGIN}/`);
    await waitFor(v, "admin-login-enroll");
    same(await v.page.locator('[data-testid^="admin-key-"]').count(), 0, "parts of the key's screens on the passkey's screen");
    same(await v.page.locator("input").evaluateAll((all) => all.map((field) => field.id)), ["admin-login-password"], "the fields of the screen");
    same(await v.page.locator('input[type="password"]').count(), 0, "password fields on the screen");
    same(await v.page.locator("button, a, [role=button], [role=link]").evaluateAll((all) => all.map((control) => control.textContent.trim())), ["Enrol a passkey", "Other options"], "the controls of the screen, in the order they are drawn");
    const button = await v.page.getByRole("button", { name: "Enrol a passkey" }).boundingBox();
    const link = await v.page.locator(sel("admin-login-other-options")).boundingBox();
    expect(button && link && link.y >= button.y + button.height, `the link is not under the button: the button is at ${JSON.stringify(button)}, the link at ${JSON.stringify(link)}`);
    const words = (await v.page.locator(sel("admin-login-enroll")).innerText()).replace(/\s+/g, " ").trim();
    expect(!/secret key/i.test(words), `the passkey's screen speaks of a secret key: "${words}"`);
    const state = sentTo(v, "/admin-login/state").at(-1);
    same([state.answer.enrolled, state.answer.armed, state.answer.keyAdmin], [false, true, false], "the state the screen was drawn for");
    await pause(1000);
    same(keyAsked(v), 0, "requests to the key's routes before anybody asked for the key");
});

await step("\"Other options\", \"Make a new secret key for me\", a wrong one-time password: refused on that screen in the node's words, and no key is shown (fault: a key shown for a password the node did not take)", async () => {
    await v.page.click(sel("admin-login-other-options"));
    await waitFor(v, "admin-key-options");
    same(await count(v, "admin-login-enroll"), 0, "the passkey's screen beside it");
    await v.page.click(sel("admin-key-choose-make"));
    await waitForAttribute(v, "admin-key-choose-make", "aria-checked", "true");
    same(await count(v, "admin-key-own"), 0, "a field for a key of one's own while a new one is asked for");
    // (The one-time password is a one-time code to a browser, and not a password: a manager must not keep it in the key's place.)
    same(await v.page.locator("#admin-key-password").evaluate((input) => [input.type, input.getAttribute("autocomplete")]), ["text", "one-time-code"], "the one-time password's type and autocomplete");
    expect(await v.page.locator(sel("admin-key-continue")).isDisabled(), "\"Continue\" is active with no password typed");
    const before = sentTo(v, ENROLL_BEGIN).length;
    await v.page.fill("#admin-key-password", "not-the-password-at-all");
    await v.page.click(sel("admin-key-continue"));
    const begin = await answered(v, ENROLL_BEGIN, before);
    same(begin.status, 403, "the node's answer");
    same(begin.body, { password: "not-the-password-at-all" }, "what was sent");
    expect(typeof begin.answer?.error === "string" && begin.answer.error.length > 0, "the node said nothing");
    same(await errorText(v), begin.answer.error, "what the screen says");
    await waitFor(v, "admin-key-options");
    same(await count(v, "admin-key-shown"), 0, "the screen that shows a key");
    same(await count(v, "admin-key-made"), 0, "a made key");
    same(sentTo(v, ENROLL_FINISH).length, 0, "set-ups sent");
    same(node.state.wrong, 1, "the wrong tries the node counted");
});

await step("the right one-time password: a key is shown, hidden until \"Show\"; the password is not spent and nothing is set up by that (fault: the password spent before the person has the key)", async () => {
    const before = sentTo(v, ENROLL_BEGIN).length;
    await v.page.fill("#admin-key-password", PASSWORD);
    await v.page.click(sel("admin-key-continue"));
    const begin = await answered(v, ENROLL_BEGIN, before);
    same(begin.status, 200, `the node's answer (${JSON.stringify(begin.answer)})`);
    same(Object.keys(begin.answer).sort(), ["challenge", "rpId", "vault"], "what the node's begin gives");
    await waitFor(v, "admin-key-shown");
    same(await count(v, "admin-key-options"), 0, "the screen before it");
    const field = v.page.locator(sel("admin-key-made"));
    same(await field.getAttribute("type"), "password", "the field's type before \"Show\"");
    expect(await field.evaluate((input) => input.readOnly), "the made key can be typed over");
    same((await v.page.locator(sel("admin-key-show")).innerText()).trim(), "Show", "the button's word while the key is hidden");
    same(await v.page.locator(sel("admin-key-kept")).getAttribute("aria-checked"), "false", "the box \"I have kept this key\"");
    expect(await v.page.locator(sel("admin-key-finish")).isDisabled(), "\"Finish set-up\" is active before the box is ticked");
    same(sentTo(v, ENROLL_FINISH).length, 0, "set-ups sent by showing a key");
    expect(node.armed() && !node.state.passkey, "showing a key spent the one-time password, or set an admin up");
});

await step("the key is read as a person reads it: \"Show\" and the field, \"Copy\" and the clipboard; \"Hide\" hides it again", async () => {
    const field = v.page.locator(sel("admin-key-made"));
    await v.page.click(sel("admin-key-show"));
    await waitForAttribute(v, "admin-key-made", "type", "text");
    same((await v.page.locator(sel("admin-key-show")).innerText()).trim(), "Hide", "the button's word while the key is shown");
    const read = await field.inputValue();
    expect(KEY_TEXT.test(read), `what the field holds is not a secret key's text (${read.length} characters)`);
    // (Its check bytes are right, or this throws.)
    keyBytes(read);
    KEPT = read;
    texts.push(KEPT);
    await v.page.click(sel("admin-key-show"));
    await waitForAttribute(v, "admin-key-made", "type", "password");
    same((await v.page.locator(sel("admin-key-show")).innerText()).trim(), "Show", "the button's word after \"Hide\"");
    await v.page.click(sel("admin-key-copy"));
    const note = (await v.page.locator(sel("admin-login-note")).innerText({ timeout: T })).trim();
    if (note === COPIED) {
        // (Read as the browser gives the clipboard to a page; `null`: this browser does not give it to this script.)
        const clipboard = await v.page.evaluate(() => navigator.clipboard.readText().catch(() => null));
        if (clipboard === null) skip("what \"Copy\" put on the clipboard", "this browser did not let the clipboard be read; the key was read from the field");
        else expect(clipboard === KEPT, "the clipboard does not hold the key that was shown");
    } else {
        same(note, NOT_COPIED, "what the screen says of the copy");
        skip("\"Copy\" and the clipboard", "this browser did not let the page copy; the key was read from the field");
    }
    same(await field.getAttribute("type"), "password", "the field's type after \"Copy\"");
    same(sentTo(v, ENROLL_FINISH).length, 0, "set-ups sent by reading the key");
});

await step("the made key's field, as a password manager reads it: a new password, hidden, with whose it is before it", async () => {
    same(await fieldFacts(v, "admin-key-made"), NEW_PASSWORD, "the field after \"Hide\"");
});

await step("\"Finish set-up\" waits for the box \"I have kept this key\"; then what the page sends, and the admin pages (fault: a set-up before the person said they have the key)", async () => {
    const finish = v.page.locator(sel("admin-key-finish"));
    expect(await finish.isDisabled(), "\"Finish set-up\" is active before the box is ticked");
    await v.page.click(sel("admin-key-kept"));
    await waitForAttribute(v, "admin-key-kept", "aria-checked", "true");
    await v.page.waitForSelector(`${sel("admin-key-finish")}:not([disabled])`, { timeout: T });
    const begins = sentTo(v, ENROLL_BEGIN).length;
    await finish.click();
    const begin = await answered(v, ENROLL_BEGIN, begins);
    const done = await answered(v, ENROLL_FINISH, 0);
    same(begin.body, { password: PASSWORD }, "key/enroll/begin");
    same(done.status, 200, `key/enroll/finish was answered (${JSON.stringify(done.answer)})`);
    same(Object.keys(done.body).sort(), ["box", "challenge", "publicKey", "signature"], "the fields of key/enroll/finish");
    for (const name of Object.keys(done.body)) expect(typeof done.body[name] === "string" && B64URL.test(done.body[name]), `${name} is not base64url without padding`);
    same(done.body.challenge, begin.answer.challenge, "the challenge sent back");
    same(["publicKey", "signature", "box"].map((name) => Buffer.from(done.body[name], "base64url").length), [91, 64, 125], "the sizes of the public key, the proof and the box");
    await adminPages(v);
    same(await v.page.locator('[data-testid^="admin-key-"], [data-testid^="admin-login-"]').count(), 0, "a screen of the set-up or the sign-in beside the admin pages");
    same(node.state.passkey?.key, true, "the node's admin is a key");
    same(node.state.vaultAnswers, ["made"], "what the node's vault said");
    expect(!node.armed(), "the one-time password was not spent by the set-up");
    const state = sentTo(v, "/admin-login/state").at(-1);
    same([state.answer.enrolled, state.answer.keyAdmin, state.answer.signedIn], [true, true, true], "the state the admin pages were shown for");
    const session = await cookie(v);
    expect(session && session.httpOnly && session.secure && session.sameSite === "Strict", `the session's cookie is ${JSON.stringify(session && { ...session, value: "…" })}`);
});

await step("the set-up is done: nothing of the key is kept, and no host but the page's own was asked while its screens were up (fault: the key in a storage, a cookie, the address or a request)", async () => {
    await nothingKept(v, texts, { screenGone: true });
    onlyOwnHost(v, 0, "the set-up");
});

await step("\"Sign out\": the key's sign-in screen, and not the passkey's (fault: a key admin asked for a passkey that does not exist)", async () => {
    await v.page.click(sel("admin-sign-out"));
    await waitFor(v, "admin-key-sign-in");
    const out = sentTo(v, "/admin-login/out").at(-1);
    same([out.method, out.status], ["POST", 204], "the sign-out");
    same(await count(v, "admin-login-sign-in"), 0, "the passkey's sign-in screen");
    same(await v.page.getByRole("button", { name: "Sign in with your passkey" }).count(), 0, "\"Sign in with your passkey\"");
    same(await count(v, "admin-pages"), 0, "the admin pages behind the screen");
    same(await v.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"]').count(), 0, "the admin pages' sidebar behind the screen");
    expect(!(await cookie(v))?.value, "the session's cookie is still there");
    expect((await v.page.locator(sel("admin-key-sign-in-key")).inputValue()) === "", "the field of a new sign-in screen is not empty");
    // (What the pages asked before they were dropped has been written down by now.)
    await pause(1500);
    mark = v.asked.length;
});

await step("the sign-in's field, as a password manager reads it: the site's password, with whose it is before it", async () => {
    same(await fieldFacts(v, "admin-key-sign-in-key"), CURRENT_PASSWORD, "the field");
});

await step("a key with one character changed: refused on the page, and nothing is sent to the key's routes (fault: a mistyped key spent on a request, or told to the node)", async () => {
    const before = keyAsked(v);
    const posts = posted(v);
    const mistyped = damaged(KEPT);
    texts.push(mistyped);
    await paste(v, "admin-key-sign-in-key", mistyped);
    await v.page.click(sel("admin-key-sign-in-send"));
    await refusedWith(v, MISTAKE);
    await fieldEmptied(v, "admin-key-sign-in-key", "after a text that is no key was refused");
    await pause(1000);
    same(keyAsked(v) - before, 0, "requests to /admin-login/key/ for a text that is no key");
    same(posted(v) - posts, 0, "requests that sent anything");
    await waitFor(v, "admin-key-sign-in");
    expect(!(await cookie(v))?.value, "a session for a text that is no key");
});

await step("a well-formed key that is not the admin's: refused by the node, in the words \"This is not the secret key of this node's admin.\" (fault: the vault's sentence about a passkey, or a session all the same)", async () => {
    const begins = sentTo(v, SIGN_IN_BEGIN).length;
    const finishes = sentTo(v, SIGN_IN_FINISH).length;
    const stranger = keyText(newKey());
    texts.push(stranger);
    await paste(v, "admin-key-sign-in-key", stranger);
    await v.page.click(sel("admin-key-sign-in-send"));
    const begin = await answered(v, SIGN_IN_BEGIN, begins);
    const finish = await answered(v, SIGN_IN_FINISH, finishes);
    same(begin.body, {}, "key/begin");
    same(Object.keys(begin.answer).sort(), ["challenge", "rpId", "vault"], "what the node's begin gives: nothing that is made from the admin's key");
    same(finish.status, 403, `the node's answer (${JSON.stringify(finish.answer)})`);
    await refusedWith(v, /^This is not the secret key of this node's admin\.$/);
    same(await errorText(v), KEY_WRONG, "what the screen says");
    await fieldEmptied(v, "admin-key-sign-in-key", "after the node refused a key that is not the admin's");
    same(node.state.vaultAsked ?? 0, 0, "times the node's vault was asked by a key that is not the admin's");
    await waitFor(v, "admin-key-sign-in");
    same(await count(v, "admin-pages"), 0, "the admin pages");
    expect(!(await cookie(v))?.value, "a session for a key that is not the admin's");
    await nothingKept(v, texts, { screenGone: false });
    same(otherHosts(v, mark), [], "requests to other hosts while the sign-in screen was up");
});

await step("the kept key, pasted into the field: signed in, and the admin pages (fault: the key that was shown is not the one that was set up)", async () => {
    const begins = sentTo(v, SIGN_IN_BEGIN).length;
    const finishes = sentTo(v, SIGN_IN_FINISH).length;
    await paste(v, "admin-key-sign-in-key", KEPT);
    await v.page.click(sel("admin-key-sign-in-send"));
    const begin = await answered(v, SIGN_IN_BEGIN, begins);
    const finish = await answered(v, SIGN_IN_FINISH, finishes);
    same(finish.status, 200, `key/finish was answered (${JSON.stringify(finish.answer)})`);
    same(Object.keys(finish.body).sort(), ["box", "challenge", "signature"], "the fields of key/finish: nothing that names the admin");
    for (const name of Object.keys(finish.body)) expect(typeof finish.body[name] === "string" && B64URL.test(finish.body[name]), `${name} is not base64url without padding`);
    same(finish.body.challenge, begin.answer.challenge, "the challenge sent back");
    same(["signature", "box"].map((name) => Buffer.from(finish.body[name], "base64url").length), [64, 125], "the sizes of the proof and the box");
    await adminPages(v);
    same(await v.page.locator('[data-testid^="admin-key-"], [data-testid^="admin-login-"]').count(), 0, "a screen of the sign-in beside the admin pages");
    same(node.state.vaultAnswers.at(-1), "unlocked", "what the node's vault said");
    same(node.state.vaultAsked, 1, "times the node's vault was asked");
    expect(!!(await cookie(v))?.value, "no session cookie after the sign-in");
    await nothingKept(v, texts, { screenGone: true });
    onlyOwnHost(v, mark, "the sign-in");
});

await step("the node's vault is locked while the pages are open: the key's sign-in screen with the one sentence, and the key unlocks it (fault: the passkey's screen, or its sentence, on a node whose admin is a key)", async () => {
    node.lockVault();
    await waitFor(v, "admin-key-sign-in");
    same(await count(v, "admin-login-sign-in"), 0, "the passkey's sign-in screen");
    same(await count(v, "admin-pages"), 0, "the admin pages behind the screen");
    same((await v.page.locator(sel("admin-login-vault")).innerText({ timeout: T })).trim(), LOCKED_KEY, "the sentence");
    await pause(1500);
    mark = v.asked.length;
    const finishes = sentTo(v, SIGN_IN_FINISH).length;
    await paste(v, "admin-key-sign-in-key", KEPT);
    await v.page.click(sel("admin-key-sign-in-send"));
    const finish = await answered(v, SIGN_IN_FINISH, finishes);
    same(finish.status, 200, `key/finish was answered (${JSON.stringify(finish.answer)})`);
    await adminPages(v);
    same(node.state.vaultAnswers.at(-1), "unlocked", "what the node's vault said");
    await nothingKept(v, texts, { screenGone: true });
    onlyOwnHost(v, mark, "the unlock");
});

await step("no passkey was asked for on the way: none was made, and the passkey's routes were asked nothing", async () => {
    await noPasskey(v, "the first visitor");
});
await v.context.close();

// ---- A second node, and a key of one's own.
const second = adminLoginStandIn({ host, rootHost, password: PASSWORD });
const w = await visitor(second);
/** A key the person already has, and the same 32 bytes as they would have them in hex. */
const ownBytes = newKey({ plainHex: true });
const OWN = keyText(ownBytes);
const OWN_HEX = ownBytes.toString("hex");
const FREE_TEXT = "the key I wrote down on a card";
const own = [OWN, OWN_HEX, FREE_TEXT];

await step("\"Use a secret key I already have\": free text and hex are refused on the page before anything is sent (fault: a guess of what was meant, or a text that is no key sent with the one-time password)", async () => {
    await w.page.goto(`${ORIGIN}/`);
    await waitFor(w, "admin-login-enroll");
    await w.page.click(sel("admin-login-other-options"));
    await waitFor(w, "admin-key-options");
    await w.page.fill("#admin-key-password", PASSWORD);
    await w.page.click(sel("admin-key-choose-own"));
    await waitForAttribute(w, "admin-key-choose-own", "aria-checked", "true");
    await waitFor(w, "admin-key-own");
    const posts = posted(w);
    for (const [what, text, pattern] of [
        ["free text", FREE_TEXT, NOT_A_KEY_CHARACTER],
        ["a key's 32 bytes in hex", OWN_HEX, NOT_A_KEY_LENGTH],
    ]) {
        await paste(w, "admin-key-own", text);
        await w.page.click(sel("admin-key-continue"));
        const words = await refusedWith(w, pattern);
        expect(/^This is not a secret key/.test(words), `${what}: the screen says "${words}"`);
        await fieldEmptied(w, "admin-key-own", `after ${what} was refused`);
        await pause(1000);
        same(keyAsked(w), 0, `requests to /admin-login/key/ for ${what}`);
        same(posted(w) - posts, 0, `requests that sent anything for ${what}`);
        await waitFor(w, "admin-key-options");
        same(await count(w, "admin-key-shown"), 0, `a made key for ${what}`);
    }
    expect(second.armed() && second.state.wrong === 0 && !second.state.passkey, "a text that is no key reached the node: the one-time password was tried, spent, or an admin set up");
});

await step("the field of a key of one's own, as a password manager reads it: the site's password, with whose it is before it", async () => {
    same(await fieldFacts(w, "admin-key-own"), CURRENT_PASSWORD, "the field");
});

await step("a well-formed key of one's own: the node is set up in one press, and no key is made or shown (fault: a second screen, or a second press, between the key and the set-up)", async () => {
    await paste(w, "admin-key-own", OWN);
    await w.page.click(sel("admin-key-continue"));
    const begin = await answered(w, ENROLL_BEGIN, 0);
    const done = await answered(w, ENROLL_FINISH, 0);
    same([begin.status, done.status], [200, 200], `the node's answers (${JSON.stringify(done.answer)})`);
    same(Object.keys(done.body).sort(), ["box", "challenge", "publicKey", "signature"], "the fields of key/enroll/finish");
    await adminPages(w);
    same(await w.page.locator('[data-testid^="admin-key-"], [data-testid^="admin-login-"]').count(), 0, "a screen of the set-up beside the admin pages");
    same([sentTo(w, ENROLL_BEGIN).length, sentTo(w, ENROLL_FINISH).length], [1, 1], "times the one-time password was sent, and set-ups sent");
    same(second.state.passkey?.key, true, "the node's admin is a key");
    same(second.state.vaultAnswers, ["made"], "what the node's vault said");
    expect(!second.armed(), "the one-time password was not spent by the set-up");
    await nothingKept(w, own, { screenGone: true });
    onlyOwnHost(w, 0, "the set-up with a key of one's own");
});

await step("the key that was typed is the node's admin: signed out, it signs in (fault: another key set up than the one the person gave)", async () => {
    await w.page.click(sel("admin-sign-out"));
    await waitFor(w, "admin-key-sign-in");
    await pause(1500);
    mark = w.asked.length;
    const finishes = sentTo(w, SIGN_IN_FINISH).length;
    await paste(w, "admin-key-sign-in-key", OWN);
    await w.page.click(sel("admin-key-sign-in-send"));
    const finish = await answered(w, SIGN_IN_FINISH, finishes);
    same(finish.status, 200, `key/finish was answered (${JSON.stringify(finish.answer)})`);
    await adminPages(w);
    same(second.state.vaultAnswers.at(-1), "unlocked", "what the node's vault said");
    await nothingKept(w, own, { screenGone: true });
    onlyOwnHost(w, mark, "the sign-in with a key of one's own");
});

await step("no passkey was asked for on the way: none was made, and the passkey's routes were asked nothing", async () => {
    await noPasskey(w, "the second visitor");
});
await w.context.close();

await browser.close();
if (failed.length) for (const [who, p] of [["the first visitor", v], ["the second visitor", w]]) if (p.errors.length) console.log(`\nwhat the page of ${who} wrote to the console as errors:\n  ${[...new Set(p.errors)].slice(0, 20).join("\n  ")}`);
console.log(`\n${passed} passed, ${failed.length} failed${skipped.length ? `, ${skipped.length} not run (${skipped.join("; ")})` : ""}`);
if (failed.length) console.log(failed.map((name) => `  FAILED: ${name}`).join("\n"));
process.exit(failed.length ? 1 : 0);
