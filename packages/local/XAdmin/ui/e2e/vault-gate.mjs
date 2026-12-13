// NO SCREEN BUT THE SIGN-IN'S UNTIL THE NODE'S VAULT IS UNLOCKED, in a
// browser, on this tree's BUILT admin UI (dist/), with a passkey device
// that has the PRF extension.
//
// THIS DOES NOT TEST THE NODE. Nothing listens anywhere: the page's own
// files are served from dist/, `/admin-login/*` and `/vault` are answered
// by the stand-in (admin-login-standin.mjs), every other path of the admin
// host gets a small fixed answer, and EVERY OTHER HOST IS REFUSED (503), as
// a node whose vault is not unlocked refuses them. Every request the
// browser makes is written down, with its host.
//
// The owner's rule (2026-12-13): "there should be no screen other than the
// login screen until unlocked.. no partial renders". Each step says the
// fault it is there to catch.
//
//   node vault-gate.mjs [dist]     (playwright-core from PLAYWRIGHT_CORE or a node_modules above; CHROME)
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { adminLoginStandIn } from "./admin-login-standin.mjs";

const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");

const here = path.dirname(fileURLToPath(import.meta.url));
const DIST = path.resolve(process.argv[2] ?? path.join(here, "..", "dist"));
if (!fs.existsSync(path.join(DIST, "index.html"))) {
    console.error(`${DIST} has no index.html: build the admin UI first`);
    process.exit(2);
}
const rootHost = "psibase.localhost";
const host = `x-admin.${rootHost}:8443`;
const ORIGIN = `https://${host}`;
const PASSWORD = "one-time-password-for-the-test";
const T = 20000;
/** Longer than the page's watch of the vault (5 s) and its one-at-a-time gap. */
const POLL = 9000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };

const WAITING = "This passkey is waiting for another admin to approve it before it can unlock this node.";
const NO_PRF = "This passkey cannot unlock the node's keys. Use another passkey.";
const LOCKED = "This node is locked. Sign in with the passkey to unlock it.";
const DEVELOPMENT = "Development vault secret in use.";

const browser = await chromium.launch({ executablePath: exe, headless: true });
let passed = 0;
const failed = [];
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
const expect = (ok, message) => {
    if (!ok) throw new Error(message);
};
const same = (got, want, what) => expect(JSON.stringify(got) === JSON.stringify(want), `${what}: ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

/** A visitor: a profile, a page, a passkey device (`prf`: whether it has the PRF extension), and what the page asked. */
const visitor = async (node, { prf = true } = {}) => {
    const context = await browser.newContext();
    /** Every request: `{ method, host, path }`. `hold`: answers to these paths wait until it is released. */
    const p = { context, node, asked: [], hold: new Map() };
    await context.route(
        () => true,
        async (route) => {
            const request = route.request();
            const url = new URL(request.url());
            p.asked.push({ method: request.method(), host: url.host, path: url.pathname });
            // Every other host: refused, as a locked node refuses them.
            if (url.host !== host) return route.fulfill({ status: 503, body: "the node is locked", headers: { "Content-Type": "text/plain" } });
            if (request.method() === "GET") {
                const file = path.join(DIST, url.pathname === "/" ? "index.html" : path.normalize(url.pathname));
                if (file.startsWith(DIST) && fs.existsSync(file) && fs.statSync(file).isFile()) return route.fulfill({ status: 200, body: fs.readFileSync(file), headers: { "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream", "Cache-Control": "no-store" } });
            }
            if (p.hold.has(url.pathname)) await p.hold.get(url.pathname).released;
            const headers = await request.allHeaders();
            const answer = node.handle(request.method(), url.pathname, headers, request.postData() ?? "");
            if (answer)
                return route.fulfill({
                    status: answer.status,
                    body: answer.body,
                    headers: { ...(answer.contentType ? { "Content-Type": answer.contentType } : {}), "Cache-Control": "no-store", ...(answer.cookie !== undefined ? { "Set-Cookie": answer.cookie } : {}) },
                });
            // The admin pages' own routes, once they are shown: enough for the shell to draw.
            const fixed = { "/native/admin/status": "[]", "/config": "{}", "/native/admin/keys": "[]", "/admin_accounts": "[]" }[url.pathname];
            return route.fulfill({ status: fixed ? 200 : 404, body: fixed ?? '{"error":"not here"}', headers: { "Content-Type": "application/json" } });
        },
    );
    await context.routeWebSocket(
        () => true,
        (ws) => {
            const url = new URL(ws.url());
            p.asked.push({ method: "WEBSOCKET", host: url.host, path: url.pathname });
            ws.close({ code: 1008, reason: "" });
        },
    );
    p.page = await context.newPage();
    p.page.setDefaultTimeout(T);
    p.cdp = await context.newCDPSession(p.page);
    await p.cdp.send("WebAuthn.enable");
    await p.cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: prf },
    });
    return p;
};

const SHELL = '[data-sidebar="sidebar"], [data-slot="sidebar"], [data-testid="node-heading"], [data-testid="admin-sign-out"], [data-testid="admin-menu-sign-out"], [data-testid="vault-banner"], nav, [role="tablist"], h2';
const shown = async (p) => (await p.page.locator("[data-testid]").evaluateAll((all) => all.map((e) => e.getAttribute("data-testid")))).filter((id) => id.startsWith("admin-login-"));
const shell = (p) => p.page.locator(SHELL).count();
const waitFor = (p, id) => p.page.waitForSelector(`[data-testid="${id}"]`, { timeout: T });
const adminPages = (p) => p.page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
const sentence = async (p) => (await p.page.locator('[data-testid="admin-login-vault"]').innerText({ timeout: T })).trim();
/** What the sign-in itself asks, on the admin host; everything the page's own files are. */
const SIGN_IN = new Set(["/admin-login/state", "/vault", "/admin-login/begin", "/admin-login/finish", "/admin-login/enroll/begin", "/admin-login/enroll/finish"]);
const beyondSignIn = (p) =>
    p.asked
        .filter((r) => r.host !== host || !(SIGN_IN.has(r.path) || (r.method === "GET" && (r.path === "/" || r.path === "/favicon.svg" || r.path.startsWith("/assets/")))))
        .map((r) => `${r.method} ${r.host}${r.path}`);
/** Only the sign-in screen: it is there, nothing of the shell is, and nothing but the sign-in's requests was made. */
const onlySignIn = async (p, what) => {
    same(await shown(p), ["admin-login-sign-in", ...(await p.page.locator('[data-testid="admin-login-vault"]').count() ? ["admin-login-vault"] : [])].sort(), `${what}: the screens`);
    same(await shell(p), 0, `${what}: elements of the admin pages' shell in the document`);
    same([...new Set(beyondSignIn(p))], [], `${what}: requests that are not the sign-in's`);
};
const signInButton = (p) => p.page.getByRole("button", { name: "Sign in with your passkey" });

const node = adminLoginStandIn({ host, rootHost, password: PASSWORD });
const v = await visitor(node);

await step("armed, enrolled, and the passkey's first sign-in makes the vault: only then the admin pages", async () => {
    await v.page.goto(`${ORIGIN}/`);
    await waitFor(v, "admin-login-enroll");
    same(await shell(v), 0, "the shell behind the enrolment screen");
    same([...new Set(beyondSignIn(v))], [], "requests before anybody is signed in");
    await v.page.fill("#admin-login-password", PASSWORD);
    await v.page.getByRole("button", { name: "Enrol a passkey" }).click();
    await adminPages(v);
    same(node.state.vaultAnswers, ["made"], "what the vault was asked");
    same(await shown(v), [], "a sign-in screen beside the admin pages");
});

await step("the vault is locked while the pages are open: they are dropped for the sign-in screen (fault: the vault is read once, at the door)", async () => {
    node.lockVault();
    await waitFor(v, "admin-login-sign-in");
    same(await shell(v), 0, "what is left of the admin pages");
    same(await sentence(v), LOCKED, "the sentence");
    // And nothing of the pages asks on: their polls ended with them.
    await pause(1500);
    v.asked.length = 0;
    await pause(POLL);
    same([...new Set(beyondSignIn(v))], [], "requests after the pages were dropped");
});

await step("locked, the page loaded again: the sign-in screen, none of the shell, and no request but the sign-in's (faults: the shell drawn before the vault's state is known; a page that fetches when it is mounted)", async () => {
    v.asked.length = 0;
    await v.page.reload();
    await waitFor(v, "admin-login-sign-in");
    await pause(2500);
    await onlySignIn(v, "locked, loaded again");
    same(await sentence(v), LOCKED, "the sentence");
    same([...new Set(v.asked.filter((r) => !r.path.startsWith("/assets/")).map((r) => `${r.method} ${r.host}${r.path}`))].sort(), [`GET ${host}/`, `GET ${host}/admin-login/state`, `GET ${host}/favicon.svg`, `GET ${host}/vault`].sort(), "every request of the load");
});

await step("while the node has not answered (who the visitor is; then the vault's state): nothing of the admin pages (fault: the pages drawn on the last known, or an assumed, answer)", async () => {
    for (const held of ["/admin-login/state", "/vault"]) {
        let release;
        v.hold.set(held, { released: new Promise((done) => (release = done)) });
        v.asked.length = 0;
        await v.page.reload();
        await v.page.waitForFunction(() => document.readyState === "complete");
        await pause(2000);
        expect(v.asked.some((r) => r.path === held), `${held} was not asked`);
        same(await shell(v), 0, `the shell while ${held} is not answered`);
        same([...new Set(beyondSignIn(v))], [], `requests while ${held} is not answered`);
        v.hold.delete(held);
        release();
        await waitFor(v, "admin-login-sign-in");
    }
});

await step("a link into the admin pages while locked: the sign-in screen; the place it points to is opened after the unlock (fault: the address is lost, or the page it names is mounted, behind the screen)", async () => {
    v.asked.length = 0;
    await v.page.goto(`${ORIGIN}/#/peers`);
    await v.page.reload();
    await waitFor(v, "admin-login-sign-in");
    await pause(1500);
    await onlySignIn(v, "a deep link while locked");
    same(await v.page.evaluate(() => location.hash), "#/peers", "the address while the screen is up");
    await signInButton(v).click();
    await adminPages(v);
    same(node.state.vaultAnswers.at(-1), "unlocked", "what the vault said");
    await v.page.waitForFunction(() => location.hash === "#/peers");
    await v.page.waitForSelector('text="Peers"', { timeout: T });
    // The page that was linked to is the one that asks now.
    expect(v.asked.some((r) => r.host === `x-peers.${rootHost}:8443`), "the peers page did not open (it asks x-peers)");
});

await step("a passkey the vault only records (waiting): signed in, and still on the sign-in screen with the one sentence; so it reaches nothing, approving itself included (fault: a session, not an unlocked vault, opens the pages)", async () => {
    node.lockVault();
    await waitFor(v, "admin-login-sign-in");
    node.state.vaultWaiting = true;
    await pause(1500);
    v.asked.length = 0;
    await signInButton(v).click();
    await v.page.waitForFunction((words) => document.querySelector('[data-testid="admin-login-vault"]')?.textContent?.trim() === words, WAITING);
    same(node.state.vaultAnswers.at(-1), "waiting", "what the vault said");
    await pause(2500);
    await onlySignIn(v, "waiting");
    // The node does take this visitor for an admin: it is the page that shows nothing.
    same(JSON.parse(node.handle("GET", "/admin-login/state", { cookie: (await v.context.cookies(ORIGIN)).map((c) => `${c.name}=${c.value}`).join("; ") }, "").body).signedIn, true, "the session");
    node.state.vaultWaiting = false;
});

await step("the node's development secret unlocked the vault: the admin pages, which say so", async () => {
    node.state.vaultDevelopment = true;
    await v.page.goto(`${ORIGIN}/`);
    await v.page.reload();
    await adminPages(v);
    same((await v.page.locator('[data-testid="vault-banner"]').innerText()).includes(DEVELOPMENT), true, "the banner's words");
    node.state.vaultDevelopment = false;
    await waitFor(v, "admin-login-sign-in");
});

await step("a passkey that gives no secret: enrolled, signed in, and on the sign-in screen with the one sentence (fault: the passkey's word at its making is taken for an answer)", async () => {
    const second = adminLoginStandIn({ host, rootHost, password: PASSWORD });
    const w = await visitor(second, { prf: false });
    await w.page.goto(`${ORIGIN}/`);
    await waitFor(w, "admin-login-enroll");
    await w.page.fill("#admin-login-password", PASSWORD);
    await w.page.getByRole("button", { name: "Enrol a passkey" }).click();
    await waitFor(w, "admin-login-sign-in");
    same(await sentence(w), NO_PRF, "the sentence");
    same(second.state.vaultAnswers, ["no-prf"], "what the vault was asked");
    await pause(2500);
    await onlySignIn(w, "no secret");
    await w.context.close();
});

await step("a node that has no vault at all (no such route): the sign-in's own rule, as before", async () => {
    const third = adminLoginStandIn({ host, rootHost, password: PASSWORD });
    third.state.vaultAbsent = true;
    const w = await visitor(third, { prf: false });
    await w.page.goto(`${ORIGIN}/`);
    await waitFor(w, "admin-login-enroll");
    await w.page.fill("#admin-login-password", PASSWORD);
    await w.page.getByRole("button", { name: "Enrol a passkey" }).click();
    await adminPages(w);
    await w.context.close();
});

await browser.close();
console.log(`\n${passed} passed, ${failed.length} failed`);
if (failed.length) {
    console.log(failed.map((name) => `  FAILED: ${name}`).join("\n"));
    process.exit(1);
}
