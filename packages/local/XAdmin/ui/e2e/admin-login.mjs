// THE NODE ADMIN'S SIGN-IN SCREENS, in a browser with a passkey device
// (gofractally/psibase#2395).
//
// THIS DOES NOT TEST THE NODE. The node's `/admin-login/*` routes did not
// exist when it was written: every request to them is answered here, by a
// stand-in written from their description (admin-login-standin.mjs, beside
// this file; Playwright's `route`). What is tested is the admin UI: which
// screen it shows for each state, what each screen says, that nothing of the
// admin pages is asked of the node before the visitor is let in, and what the
// page SENDS in each request (the fields, base64url without padding, the
// node's challenge echoed, what the passkey signed). Everything else (the
// UI's files, `/native/admin/*`) is the node's own answer.
//
// The steps: no passkey and enrolment not armed; armed (a wrong password, a
// passkey prompt that fails, then enrolled); signed in; "Sign out" in the
// menu of the pages that have no sidebar; signed out; signed in with the
// passkey; an admin by other means who is not signed in by passkey (with a
// passkey enrolled, and with none); a browser that cannot enrol; a node
// without the routes.
//
// ON A NODE THAT HAS A CHAIN the admin pages, as they were before this work,
// leave for the chain's sign-in page a moment after they load, unless the
// visitor is signed in as a chain account. This test stops that visit (see
// `visitor`) and says at its end how often it did.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> node admin-login.mjs <port>
//
// The node has to serve this tree's build of the admin UI at
// `https://x-admin.<host>:<port>/`, and has to take the test's own requests
// for an admin's (it does over loopback), since the admin pages behind the
// screens are the node's. `playwright-core` is found in a `node_modules`
// above this file (run from a copy beside one, as the other suites are).
//
// WHEN THE NODE HAS THE ROUTES: `ADMIN_LOGIN_REAL=1 ADMIN_ENROLL_PASSWORD=<the
// one-time password the node was started with>`, against a node with no
// passkey enrolled. Nothing is stood in for then; the requests are sent as a
// remote visitor's (`X-Forwarded-For: 203.0.113.9`), so that the passkey's
// cookie is their only authority; what the page sends is asserted as here,
// and the steps that need a state only the stand-in can be put in (not armed,
// a node without the routes) are left out and said to be. NOT RUN YET.
import os from "node:os";
import path from "node:path";

import { chromium } from "playwright-core";

import { adminLoginStandIn } from "./admin-login-standin.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the node under test (there is no default)");
    process.exit(2);
}
const REAL = process.env.ADMIN_LOGIN_REAL === "1";
const rootHost = process.env.PSIBASE_HOST ?? "psibase.localhost";
const host = `x-admin.${rootHost}:${port}`;
const ORIGIN = `https://${host}`;
const RP = `x-admin.${rootHost}`;
const PASSWORD = process.env.ADMIN_ENROLL_PASSWORD ?? "one-time-password-for-the-test";
const T = 20000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
if (REAL && !process.env.ADMIN_ENROLL_PASSWORD) {
    console.error("ADMIN_LOGIN_REAL=1 needs ADMIN_ENROLL_PASSWORD: the one-time password the node was started with");
    process.exit(2);
}

const browser = await chromium.launch({ executablePath: exe, headless: true });
const B64URL = /^[A-Za-z0-9_-]+$/;
/** What the stand-in answered each request. */
const answers = new Map();
let passed = 0;
/** How often the admin pages tried to leave for the chain's sign-in page (see `visitor`). */
let sentAway = 0;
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

/**
 * A visitor: a browser profile with one page and one passkey device. `node`:
 * the stand-in that answers `/admin-login/*` for it (none: the node itself
 * answers). `p.sent`: every request to those routes, with what was answered;
 * `p.native`: every request to the admin pages' own routes.
 */
const visitor = async (node, { init, absent, local } = {}) => {
    const context = await browser.newContext(REAL && !local ? { extraHTTPHeaders: { "X-Forwarded-For": "203.0.113.9" } } : {});
    if (init) await context.addInitScript(init);
    const p = { context, node, sent: [], native: [] };
    if (absent) await context.route((url) => url.host === host && url.pathname.startsWith("/admin-login/"), (route) => route.fulfill({ status: 404, contentType: "text/plain", body: "Not found" }));
    else if (node)
        await context.route(
            (url) => url.host === host && url.pathname.startsWith("/admin-login/"),
            async (route) => {
                const request = route.request();
                const answer = node.handle(request.method(), new URL(request.url()).pathname, await request.allHeaders(), request.postData() ?? "");
                answers.set(request, answer.body);
                return route.fulfill({
                    status: answer.status,
                    body: answer.body,
                    headers: {
                        ...(answer.contentType ? { "Content-Type": answer.contentType } : {}),
                        "Cache-Control": "no-store",
                        ...(answer.cookie !== undefined ? { "Set-Cookie": answer.cookie } : {}),
                    },
                });
            },
        );
    // ON A NODE WITH A CHAIN the admin pages, as they were before this work, send a visitor who is
    // not signed in as a chain account to the chain's sign-in page a moment after they load (their
    // menu asks the chain for its name through the supervisor, which answers "sign in"). That is
    // not what is tested here, and it would take the page away: the visit is stopped, and counted.
    await context.route(
        (url) => url.host === `supervisor.${rootHost}:${port}` && url.pathname === "/sign-in.html",
        (route) => {
            sentAway += 1;
            // (Answered with "no content": a navigation so answered leaves the page where it is.)
            return route.fulfill({ status: 204, body: "" });
        },
    );
    p.page = await context.newPage();
    p.page.setDefaultTimeout(T);
    p.page.on("request", (request) => {
        const url = new URL(request.url());
        if (url.host === host && url.pathname.startsWith("/native/")) p.native.push(url.pathname);
    });
    p.page.on("response", async (response) => {
        const request = response.request();
        const url = new URL(request.url());
        if (url.host !== host || !url.pathname.startsWith("/admin-login/")) return;
        const entry = { method: request.method(), path: url.pathname, status: response.status(), headers: await request.allHeaders(), post: request.postData() };
        p.sent.push(entry);
        entry.body = entry.post ? JSON.parse(entry.post) : undefined;
        // (What the stand-in answered is taken from the stand-in: the browser does not always give a test the body of an answer that set a cookie.)
        const parsed = (text) => {
            try {
                return JSON.parse(text);
            } catch {
                return null;
            }
        };
        entry.answer = answers.has(request) ? parsed(answers.get(request)) : await Promise.race([response.json().catch(() => null), new Promise((none) => setTimeout(() => none(null), 5000))]);
    });
    p.cdp = await context.newCDPSession(p.page);
    await p.cdp.send("WebAuthn.enable");
    p.authenticatorId = (
        await p.cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
        })
    ).authenticatorId;
    return p;
};
const open = async (p) => {
    await p.page.goto(`${ORIGIN}/`);
    await p.page.waitForSelector('[data-testid^="admin-login-"], [data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
};
/** The screen shown: its test id and its text; or "admin" for the admin pages. */
const shown = async (p) => {
    const screen = p.page.locator('[data-testid="admin-login-enroll"], [data-testid="admin-login-not-armed"], [data-testid="admin-login-sign-in"], [data-testid="admin-login-failed"]');
    if (await screen.count()) return { screen: (await screen.first().getAttribute("data-testid")).replace("admin-login-", ""), text: (await screen.first().innerText()).replace(/\s+/g, " ").trim(), title: await screen.first().locator("h1").innerText() };
    return { screen: "admin", text: (await p.page.locator("body").innerText()).replace(/\s+/g, " ").trim(), title: "" };
};
const waitFor = (p, id) => p.page.waitForSelector(`[data-testid="${id}"]`, { timeout: T });
/** The admin pages: their menu (which the UI draws once the node has said its status). */
const adminPages = (p) => p.page.waitForSelector('text="Node Admin"', { timeout: T });
const errorText = async (p) => (await p.page.locator('[data-testid="admin-login-error"]').innerText({ timeout: T })).trim();
const sentTo = (p, pathname) => p.sent.filter((s) => s.path === pathname);
const last = (p, pathname) => sentTo(p, pathname).at(-1);
/** A request the page made is settled when its answer is noted: the last to `pathname` after `count` of them. */
const answered = async (p, pathname, count) => {
    const until = Date.now() + T;
    while (sentTo(p, pathname).length <= count || last(p, pathname).answer === undefined) {
        if (Date.now() > until) throw new Error(`no answered request to ${pathname} (${sentTo(p, pathname).length} so far)`);
        await p.page.waitForTimeout(50);
    }
    return last(p, pathname);
};
const clientData = (text) => JSON.parse(Buffer.from(text, "base64url").toString("utf8"));
const credentials = async (p) => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials;
const cookie = async (p) => (await p.context.cookies(ORIGIN)).find((c) => c.name === "__Host-ADMIN");
/** Every POST of the page's is same-origin, with its cookies, JSON. */
const ownRequests = (p) => {
    for (const s of p.sent.filter((x) => x.method === "POST")) {
        expect(s.headers.origin === ORIGIN, `${s.path} was sent with Origin ${s.headers.origin}`);
        expect((s.headers["content-type"] ?? "").startsWith("application/json"), `${s.path} was sent as ${s.headers["content-type"]}`);
        // (The browser's own word for where a request came from; a request answered by the stand-in never reaches the part of the browser that adds it.)
        // (Sec-Fetch-Site is not among the headers the browser reports for these requests here; that the
        // node answered them is what shows it took them for the page's own: it refuses any other origin.)
    }
};

console.log(`the admin's sign-in screens at ${ORIGIN}, ${REAL ? "AGAINST THE NODE'S OWN ROUTES" : "against a STAND-IN for the node's /admin-login routes (this does not test the node)"}\n`);

// ---- No passkey, and enrolment is not armed: how one is enrolled, and nothing else.
if (REAL) skip("not armed", "a state of the node's that this test cannot put it in");
else
    await step("no passkey and not armed: the screen says how one is enrolled, and nothing else", async () => {
        const p = await visitor(adminLoginStandIn({ host, rootHost }));
        await open(p);
        const s = await shown(p);
        same(s.screen, "not-armed", "the screen");
        same(s.title, `${rootHost} has no admin passkey`, "its heading");
        expect(s.text.includes("PSIBASE_ADMIN_ENROLL_PASSWORD") && s.text.includes("at least 16 characters") && s.text.includes("then open this page"), `it does not say how a passkey is enrolled: "${s.text}"`);
        same(await p.page.locator("input, button, a").count(), 0, "controls on the screen");
        await p.page.waitForTimeout(1500);
        same(p.native, [], "requests to the admin pages' routes from a visitor who is not let in");
        same(p.sent.map((x) => `${x.method} ${x.path}`), ["GET /admin-login/state"], "requests to the sign-in's routes");
        await p.context.close();
    });

// ---- Armed: the one-time password, then a passkey; then signed in, out, and in again.
const node = REAL ? undefined : adminLoginStandIn({ host, rootHost, password: PASSWORD });
const v = await visitor(node);

await step("armed: the screen asks for the one-time password", async () => {
    await open(v);
    const s = await shown(v);
    same(s.screen, "enroll", "the screen");
    same(s.title, `Set up the admin passkey for ${rootHost}`, "its heading");
    expect(await v.page.locator("#admin-login-password").isVisible(), "no field for the password");
    same(await v.page.locator("#admin-login-password").getAttribute("type"), "password", "the field's type");
    expect(await v.page.locator('button:has-text("Enrol a passkey")').isDisabled(), "the button is active with no password typed");
    await v.page.waitForTimeout(1000);
    same(v.native, [], "requests to the admin pages' routes from a visitor who is not let in");
    const state = last(v, "/admin-login/state");
    same([state.answer.enrolled, state.answer.armed, state.answer.signedIn], [false, true, false], "the state the screen was drawn for");
});

await step("a wrong password: the node's own words, and no passkey is asked for", async () => {
    const before = sentTo(v, "/admin-login/enroll/begin").length;
    await v.page.fill("#admin-login-password", "not-the-password-at-all");
    await v.page.click('button:has-text("Enrol a passkey")');
    const begin = await answered(v, "/admin-login/enroll/begin", before);
    same(begin.status, 403, "the answer");
    same(begin.body, { password: "not-the-password-at-all" }, "what was sent");
    same(await errorText(v), begin.answer.error, "what the screen says");
    expect(begin.answer.error.length > 0, "the node said nothing");
    same((await credentials(v)).length, 0, "passkeys made");
    same(sentTo(v, "/admin-login/enroll/finish").length, 0, "enrolments sent");
    same((await shown(v)).screen, "enroll", "the screen");
});

await step("the passkey prompt fails: nothing is enrolled, and it can be tried again", async () => {
    // (A device that does not verify its user: the browser refuses, as it does when a person closes the prompt.)
    await v.cdp.send("WebAuthn.setUserVerified", { authenticatorId: v.authenticatorId, isUserVerified: false });
    const before = sentTo(v, "/admin-login/enroll/begin").length;
    await v.page.fill("#admin-login-password", PASSWORD);
    await v.page.click('button:has-text("Enrol a passkey")');
    const begin = await answered(v, "/admin-login/enroll/begin", before);
    same(begin.status, 200, "the answer to the right password");
    const note = (await v.page.locator('[data-testid="admin-login-note"]').innerText({ timeout: T })).trim();
    expect(/nothing was enrolled/.test(note) && /try again/.test(note), `the screen says "${note}"`);
    same(sentTo(v, "/admin-login/enroll/finish").length, 0, "enrolments sent");
    same(await v.page.locator("#admin-login-password").inputValue(), PASSWORD, "the password in the field, for the next try");
    expect(await v.page.locator('button:has-text("Enrol a passkey")').isEnabled(), "the button is not active again");
    await v.cdp.send("WebAuthn.setUserVerified", { authenticatorId: v.authenticatorId, isUserVerified: true });
});

await step("enrolled: what the page sends, and then the admin pages with \"Sign out\"", async () => {
    const begins = sentTo(v, "/admin-login/enroll/begin").length;
    await v.page.click('button:has-text("Enrol a passkey")');
    const begin = await answered(v, "/admin-login/enroll/begin", begins);
    const finish = await answered(v, "/admin-login/enroll/finish", 0);
    same(begin.body, { password: PASSWORD }, "enroll/begin");
    same(finish.status, 200, `enroll/finish was answered (${JSON.stringify(finish.answer)})`);
    same(Object.keys(finish.body).sort(), ["algorithm", "authenticatorData", "challenge", "clientDataJSON", "credentialId", "publicKey"], "the fields of enroll/finish");
    for (const name of ["challenge", "credentialId", "clientDataJSON", "authenticatorData", "publicKey"]) expect(B64URL.test(finish.body[name]), `${name} is not base64url without padding: ${finish.body[name]}`);
    same(finish.body.algorithm, -7, "the algorithm");
    same(finish.body.challenge, begin.answer.challenge, "the challenge sent back");
    const client = clientData(finish.body.clientDataJSON);
    same([client.type, client.challenge, client.origin], ["webauthn.create", begin.answer.challenge, ORIGIN], "what the browser says the passkey was made for");
    const made = await credentials(v);
    same(made.length, 1, "passkeys on the device");
    same(finish.body.credentialId, Buffer.from(made[0].credentialId, "base64").toString("base64url"), "the passkey's id");
    same(made[0].rpId, RP, "the passkey's relying party");
    // The public key: DER SubjectPublicKeyInfo of a P-256 key (26 bytes of header, then the point).
    const spki = Buffer.from(finish.body.publicKey, "base64url");
    expect(spki.length === 91 && spki.subarray(0, 4).toString("hex") === "30593013" && spki[26] === 0x04, `the public key is not a P-256 key's SubjectPublicKeyInfo (${spki.length} bytes)`);
    // The authenticator data: this relying party, the user verified, and the same key in it.
    const auth = Buffer.from(finish.body.authenticatorData, "base64url");
    expect(auth.length > 37 && (auth[32] & 0x45) === 0x45, `the authenticator data's flags are ${auth[32]?.toString(16)}`);
    ownRequests(v);
    await adminPages(v);
    await waitFor(v, "admin-sign-out");
    same(await v.page.locator('[data-testid="admin-sign-in"], [data-testid="admin-enroll"]').count(), 0, "other sign-in controls beside \"Sign out\"");
    const kept = await cookie(v);
    expect(kept && kept.httpOnly && kept.secure && kept.sameSite === "Strict" && kept.path === "/", `the session's cookie is ${JSON.stringify(kept)}`);
    const state = last(v, "/admin-login/state");
    same([state.answer.enrolled, state.answer.signedIn], [true, true], "the state the admin pages were shown for");
    expect(v.native.length > 0, "the admin pages asked the node nothing");
});

await step("signed in, the page loaded again: the admin pages, with no screen before them", async () => {
    await open(v);
    same((await shown(v)).screen, "admin", "what is shown");
    await adminPages(v);
    await waitFor(v, "admin-sign-out");
});

await step("the pages that set a node up (no sidebar): \"Sign out\" is in their menu", async () => {
    await v.page.goto(`${ORIGIN}/#/setup/join`);
    await v.page.waitForSelector('h1:has-text("Join a network")', { timeout: T });
    same(await v.page.locator('[data-testid="admin-sign-out"]').count(), 0, "the sidebar's control on a page with no sidebar");
    await v.page.click('button:has(span.sr-only:text-is("Power"))');
    await waitFor(v, "admin-menu-sign-out");
    same((await v.page.locator('[data-testid="admin-menu-sign-out"]').innerText()).trim(), "Sign out", "the menu's item");
    await v.page.keyboard.press("Escape");
    await open(v);
    await waitFor(v, "admin-sign-out");
});

await step("\"Sign out\": the sign-in screen, which says how a lost passkey is reset", async () => {
    await v.page.click('[data-testid="admin-sign-out"]');
    await waitFor(v, "admin-login-sign-in");
    const out = last(v, "/admin-login/out");
    same([out.method, out.status], ["POST", 204], "the sign-out");
    const s = await shown(v);
    same(s.title, `Node admin of ${rootHost}`, "the heading");
    expect(await v.page.locator('button:has-text("Sign in with your passkey")').isVisible(), "no \"Sign in with your passkey\"");
    expect(s.text.includes("A lost passkey is reset by starting the node with --admin-reset-passkey"), `it does not say how a lost passkey is reset: "${s.text}"`);
    same(await v.page.locator("input").count(), 0, "fields on the screen");
    expect(!(await cookie(v))?.value, "the session's cookie is still there");
    // Loaded again, signed out: the screen, and nothing asked of the admin pages' routes.
    v.native.length = 0;
    await open(v);
    same((await shown(v)).screen, "sign-in", "the screen after a reload");
    await v.page.waitForTimeout(1000);
    same(v.native, [], "requests to the admin pages' routes from a visitor who is not let in");
});

await step("the passkey prompt fails at sign-in: said, and it can be tried again", async () => {
    await v.cdp.send("WebAuthn.setUserVerified", { authenticatorId: v.authenticatorId, isUserVerified: false });
    await v.page.click('button:has-text("Sign in with your passkey")');
    const note = (await v.page.locator('[data-testid="admin-login-note"]').innerText({ timeout: T })).trim();
    expect(/try again/.test(note), `the screen says "${note}"`);
    same(sentTo(v, "/admin-login/finish").length, 0, "sign-ins sent");
    await v.cdp.send("WebAuthn.setUserVerified", { authenticatorId: v.authenticatorId, isUserVerified: true });
});

await step("\"Sign in with your passkey\": what the page sends, and then the admin pages", async () => {
    const begins = sentTo(v, "/admin-login/begin").length;
    await v.page.click('button:has-text("Sign in with your passkey")');
    const begin = await answered(v, "/admin-login/begin", begins);
    const finish = await answered(v, "/admin-login/finish", 0);
    same(begin.body, {}, "begin");
    same(finish.status, 200, `finish was answered (${JSON.stringify(finish.answer)})`);
    same(Object.keys(finish.body).sort(), ["authenticatorData", "challenge", "clientDataJSON", "credentialId", "signature"], "the fields of finish");
    for (const name of Object.keys(finish.body)) expect(B64URL.test(finish.body[name]), `${name} is not base64url without padding: ${finish.body[name]}`);
    same(finish.body.challenge, begin.answer.challenge, "the challenge sent back");
    same(begin.answer.credentialIds, [finish.body.credentialId], "the passkey that answered, of those the node named");
    const client = clientData(finish.body.clientDataJSON);
    same([client.type, client.challenge, client.origin], ["webauthn.get", begin.answer.challenge, ORIGIN], "what the browser says was signed");
    const auth = Buffer.from(finish.body.authenticatorData, "base64url");
    expect(auth.length === 37 && (auth[32] & 0x05) === 0x05, `the authenticator data is ${auth.length} bytes, flags ${auth[32]?.toString(16)}`);
    // The signature as the browser gives it: DER (a SEQUENCE of two INTEGERs).
    const signature = Buffer.from(finish.body.signature, "base64url");
    expect(signature[0] === 0x30 && signature[1] === signature.length - 2 && signature[2] === 0x02, `the signature is not DER: ${signature.toString("hex")}`);
    ownRequests(v);
    await adminPages(v);
    await waitFor(v, "admin-sign-out");
    expect(!!(await cookie(v))?.value, "no session cookie after the sign-in");
});

// ---- An admin by other means (loopback, an appointed account) who is not signed in by passkey.
await step("an admin by other means, with a passkey enrolled: the admin pages, and the passkey sign-in inside them", async () => {
    await v.page.click('[data-testid="admin-sign-out"]');
    await waitFor(v, "admin-login-sign-in");
    // (Against the node itself: a visitor it takes for an admin without the cookie, which over loopback is one that sends no forwarding header.)
    const a = REAL ? await visitor(undefined, { local: true }) : v;
    if (!REAL) node.state.authorizedOtherwise = true;
    await open(a);
    same((await shown(a)).screen, "admin", "what is shown");
    await adminPages(a);
    const state = last(a, "/admin-login/state");
    same([state.answer.enrolled, state.answer.signedIn, state.answer.authorized], [true, false, true], "the state");
    await waitFor(a, "admin-sign-in");
    same((await a.page.locator('[data-testid="admin-sign-in"]').innerText()).trim(), "Sign in with your passkey", "the control in the admin pages' menu");
    same(await a.page.locator('[data-testid="admin-sign-out"]').count(), 0, "\"Sign out\" for a visitor who is not signed in by passkey");
    if (REAL) return void (await a.context.close());
    // Pressed: the passkey, and then "Sign out" in its place; signed out again, the admin pages stay.
    const finishes = sentTo(a, "/admin-login/finish").length;
    await a.page.click('[data-testid="admin-sign-in"]');
    same((await answered(a, "/admin-login/finish", finishes)).status, 200, "the sign-in");
    await waitFor(a, "admin-sign-out");
    same(await a.page.locator('[data-testid="admin-sign-in"]').count(), 0, "\"Sign in with your passkey\" beside \"Sign out\"");
    await a.page.click('[data-testid="admin-sign-out"]');
    await waitFor(a, "admin-sign-in");
    same((await shown(a)).screen, "admin", "what is shown after signing out");
    node.state.authorizedOtherwise = false;
});

if (REAL) {
    skip("an admin by other means, no passkey yet", "the node under test has a passkey by now");
    skip("a browser that cannot enrol", "the node under test has a passkey by now");
    skip("a node without the routes", "this node has them");
} else {
    await step("an admin by other means, no passkey yet and enrolment armed: the admin pages offer to set one up", async () => {
        const fresh = adminLoginStandIn({ host, rootHost, password: PASSWORD });
        fresh.state.authorizedOtherwise = true;
        const p = await visitor(fresh);
        await open(p);
        same((await shown(p)).screen, "admin", "what is shown");
        await adminPages(p);
        await waitFor(p, "admin-enroll");
        same(await p.page.locator('[data-testid="admin-sign-out"], [data-testid="admin-sign-in"]').count(), 0, "sign-in and sign-out controls with no passkey enrolled");
        await p.page.click('[data-testid="admin-enroll"]');
        await waitFor(p, "admin-login-enroll");
        // Back, and nothing was changed.
        await p.page.click('button:has-text("Back to the admin pages")');
        await adminPages(p);
        await p.page.click('[data-testid="admin-enroll"]');
        await p.page.fill("#admin-login-password", PASSWORD);
        await p.page.click('button:has-text("Enrol a passkey")');
        same((await answered(p, "/admin-login/enroll/finish", 0)).status, 200, "the enrolment");
        await adminPages(p);
        await waitFor(p, "admin-sign-out");
        // And not armed, not enrolled: the admin pages with nothing offered.
        const bare = adminLoginStandIn({ host, rootHost });
        bare.state.authorizedOtherwise = true;
        const q = await visitor(bare);
        await open(q);
        await adminPages(q);
        await q.page.waitForTimeout(500);
        same(await q.page.locator('[data-testid="admin-sign-out"], [data-testid="admin-sign-in"], [data-testid="admin-enroll"]').count(), 0, "controls with no passkey and enrolment not armed");
        await p.context.close();
        await q.context.close();
    });

    await step("a browser without the accessors: the screen says this browser cannot enrol", async () => {
        const p = await visitor(adminLoginStandIn({ host, rootHost, password: PASSWORD }), { init: () => delete AuthenticatorAttestationResponse.prototype.getPublicKey });
        await open(p);
        const s = await shown(p);
        same(s.screen, "enroll", "the screen");
        expect((await errorText(p)).startsWith("This browser cannot enrol a passkey"), `it says "${await errorText(p)}"`);
        same(await p.page.locator("input, button").count(), 0, "controls on the screen");
        await p.context.close();
    });

    await step("a node without the routes (404): the admin pages, as before there was a sign-in", async () => {
        const p = await visitor(undefined, { absent: true });
        await open(p);
        same((await shown(p)).screen, "admin", "what is shown");
        await adminPages(p);
        await p.page.waitForTimeout(500);
        same(await p.page.locator('[data-testid="admin-sign-out"], [data-testid="admin-sign-in"], [data-testid="admin-enroll"]').count(), 0, "sign-in controls on a node without the routes");
        same(p.sent.map((x) => `${x.method} ${x.path} ${x.status}`), ["GET /admin-login/state 404"], "what was asked of the sign-in's routes");
        await p.context.close();
    });
}

await browser.close();
console.log(`\n${passed} passed, ${failed.length} failed${skipped.length ? `, ${skipped.length} not run (${skipped.join("; ")})` : ""}`);
if (failed.length) console.log(`failed: ${failed.join("; ")}`);
if (sentAway) console.log(`(${sentAway} time(s) the admin pages tried to leave for the chain's sign-in page, and were kept: see the note in \`visitor\`)`);
process.exit(failed.length ? 1 : 0);
