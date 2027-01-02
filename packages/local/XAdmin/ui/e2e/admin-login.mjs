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
// THE ADMIN PAGES THEMSELVES, signed in by passkey (the admin token): each
// page and panel is opened, and every request it makes, to the admin host and
// to the node's other hosts, has to be answered, none of them 401 or 403, and
// the panel has to show its data (a frame's requests are not the pages': what
// was refused to one is listed at the end). `ADMIN_PACKAGE=<a node-local .psi>` also
// installs that package through the Packages page (the node's other hosts are
// written to, and a file is put on the service's own host). Against the
// stand-in these steps show only that the pages still work: the node takes
// the test's requests for an admin's whatever they carry. Against the node
// itself (below) they are a remote visitor's, the log's WebSocket among them,
// and after "Sign out" the tokens the pages held are presented again and have
// to be refused.
//
// The steps: no passkey and enrolment not armed; armed (a wrong password, a
// passkey prompt that fails, then enrolled); signed in; "Sign out" in the
// menu of the pages that have no sidebar; signed out; signed in with the
// passkey; a visitor the node takes for an admin by other means (loopback, an
// appointed account), who is shown the passkey's screens all the same wherever
// there is a passkey or one can be enrolled, and the admin pages only on a
// node that has neither; a browser that cannot enrol; a node without the
// routes.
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
// a node without the routes) are left out and said to be.
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");

import { adminLoginStandIn } from "./admin-login-standin.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the node under test (there is no default)");
    process.exit(2);
}
const REAL = process.env.ADMIN_LOGIN_REAL === "1";
// WITH NO NODE ON THE PORT (the stand-in only): `ADMIN_NODE_SOCKET=<a node's unix socket>` and
// `ADMIN_UI_DIST=<this tree's built admin UI>`. A node that has a listener on a port takes nobody
// for an admin without a passkey, so the stand-in's sign-in would let a visitor into pages whose
// every request the node refuses. Instead nothing listens on the port: the admin UI's files are
// served from the directory, `/admin-login/*` is the stand-in's as always, and every other request
// (and the admin host's WebSockets) is answered as a node answers it: 401 where the stand-in says
// the visitor is no admin, and otherwise by the node behind the socket, to which a request over
// its socket is an admin's. So the stand-in's state decides who is let in, as a node's does; a
// test changes it mid-run (the node "started again", a session ended) and takes the node "down".
const SOCKET = REAL ? undefined : process.env.ADMIN_NODE_SOCKET;
const DIST = SOCKET ? path.resolve(process.env.ADMIN_UI_DIST ?? "") : undefined;
if (SOCKET && !(process.env.ADMIN_UI_DIST && fs.existsSync(path.join(DIST, "index.html")))) {
    console.error("ADMIN_NODE_SOCKET needs ADMIN_UI_DIST: the directory of this tree's built admin UI (it has index.html)");
    process.exit(2);
}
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

// ---- The node behind its socket (ADMIN_NODE_SOCKET), for a request the stand-in lets through.
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };
/** The request, made over the node's socket: plain http, the service named by the host without the port. */
const overSocket = (method, url, headers, body) =>
    new Promise((resolve, reject) => {
        const sent = Object.fromEntries(Object.entries(headers).filter(([name]) => !name.startsWith(":") && !["host", "content-length", "accept-encoding", "connection"].includes(name)));
        // (Where the request came from, as it reads over the socket: the same host, plain http, no port.)
        if (sent.origin) sent.origin = `http://${new URL(sent.origin).hostname}`;
        const request = http.request({ socketPath: SOCKET, method, path: url.pathname + url.search, headers: { ...sent, host: url.hostname, ...(body ? { "content-length": body.length } : {}) } }, (response) => {
            const chunks = [];
            response.on("data", (chunk) => chunks.push(chunk));
            response.on("end", () => resolve({ status: response.statusCode, headers: response.headers, body: Buffer.concat(chunks) }));
        });
        request.on("error", reject);
        request.end(body ?? undefined);
    });
/** A WebSocket of the node's, over its socket: `onMessage(data)` for each message, `onClose()`; gives `send` and `close`. */
const socketOverSocket = (url, { onMessage, onClose }) => {
    const socket = net.connect(SOCKET);
    let buffered = Buffer.alloc(0);
    let open = false;
    let parts = [];
    socket.on("connect", () =>
        socket.write(`GET ${url.pathname + url.search} HTTP/1.1\r\nHost: ${url.hostname}\r\nOrigin: http://${url.hostname}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: ${crypto.randomBytes(16).toString("base64")}\r\nSec-WebSocket-Version: 13\r\n\r\n`),
    );
    socket.on("data", (data) => {
        buffered = Buffer.concat([buffered, data]);
        if (!open) {
            const end = buffered.indexOf("\r\n\r\n");
            if (end < 0) return;
            if (!/^HTTP\/1\.1 101/.test(buffered.subarray(0, end).toString())) return socket.destroy();
            open = true;
            buffered = buffered.subarray(end + 4);
        }
        for (;;) {
            if (buffered.length < 2) return;
            let length = buffered[1] & 127;
            let at = 2;
            if (length === 126) {
                if (buffered.length < 4) return;
                length = buffered.readUInt16BE(2);
                at = 4;
            } else if (length === 127) {
                if (buffered.length < 10) return;
                length = Number(buffered.readBigUInt64BE(2));
                at = 10;
            }
            if (buffered.length < at + length) return;
            const opcode = buffered[0] & 15;
            const final = buffered[0] & 128;
            const payload = buffered.subarray(at, at + length);
            buffered = buffered.subarray(at + length);
            if (opcode === 8) return socket.end();
            if (opcode > 2) continue;
            if (opcode) parts = [{ text: opcode === 1 }];
            parts.push(payload);
            if (final) {
                const whole = Buffer.concat(parts.slice(1));
                onMessage(parts[0].text ? whole.toString("utf8") : whole);
                parts = [];
            }
        }
    });
    socket.on("close", onClose);
    socket.on("error", () => undefined);
    return {
        send: (message) => {
            const payload = Buffer.from(message);
            const mask = crypto.randomBytes(4);
            const head = payload.length < 126 ? Buffer.from([0x80 | (typeof message === "string" ? 1 : 2), 0x80 | payload.length]) : Buffer.from([0x80 | (typeof message === "string" ? 1 : 2), 0x80 | 126, payload.length >> 8, payload.length & 255]);
            if (!socket.destroyed) socket.write(Buffer.concat([head, mask, payload.map((b, i) => b ^ mask[i % 4])]));
        },
        close: () => socket.destroy(),
    };
};
/** The node is "down": every request to it and every WebSocket of it fails, as when nothing listens. */
const world = { down: false };

/**
 * A visitor: a browser profile with one page and one passkey device. `node`:
 * the stand-in that answers `/admin-login/*` for it (none: the node itself
 * answers). `p.sent`: every request to those routes, with what was answered;
 * `p.native`: every request to the admin pages' own routes.
 */
const visitor = async (node, { init, absent, local } = {}) => {
    const context = await browser.newContext(REAL && !local ? { extraHTTPHeaders: { "X-Forwarded-For": "203.0.113.9" } } : {});
    if (init) await context.addInitScript(init);
    /** `upgrades`: WebSockets the page tried, by path; `cookies`: the admin host's cookies as the page last sent them. */
    const p = { context, node, sent: [], native: [], sockets: [], upgrades: [], cookies: "" };
    if (SOCKET) {
        const ours = (url) => url.host === host || url.host.endsWith(`.${rootHost}:${port}`) || url.host === `${rootHost}:${port}`;
        // (Routes made later are asked first: the stand-in's own, below, come before this one.)
        await context.route(ours, async (route) => {
            const request = route.request();
            const url = new URL(request.url());
            const headers = await request.allHeaders();
            const cors =
                url.host === host
                    ? {}
                    : { "Access-Control-Allow-Origin": ORIGIN, "Access-Control-Allow-Credentials": "true", "Access-Control-Allow-Headers": "Content-Type, Authorization, Accept", "Access-Control-Allow-Methods": "GET, POST, PUT, DELETE, OPTIONS", "Access-Control-Expose-Headers": "*" };
            if (url.host === host && request.method() === "GET") {
                const file = path.join(DIST, url.pathname === "/" ? "index.html" : path.normalize(url.pathname));
                if (file.startsWith(DIST) && fs.existsSync(file) && fs.statSync(file).isFile()) return route.fulfill({ status: 200, body: fs.readFileSync(file), headers: { "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream", "Cache-Control": "no-store" } });
            }
            if (world.down) return route.abort("connectionrefused");
            if (request.method() === "OPTIONS") return route.fulfill({ status: 204, body: "", headers: cors });
            // Who is an admin is the stand-in's to say, of every request, as it is a node's.
            const admin = url.pathname.startsWith("/native/admin/") || url.pathname === "/admin_login" || url.pathname === "/config" || (url.host !== host && url.host.startsWith("x-"));
            if (node && admin && !node.admits(headers)) return route.fulfill({ status: 401, body: "Not authorized", headers: { "Content-Type": "text/plain", ...cors } });
            try {
                const answer = await overSocket(request.method(), url, headers, request.postDataBuffer());
                const kept = Object.fromEntries(Object.entries(answer.headers).filter(([name]) => !["connection", "transfer-encoding", "content-length", "keep-alive"].includes(name) && !name.startsWith("access-control-")));
                // (The node behind its socket does not know the port the page is on: where it names its own hosts in a content policy, the port is added.)
                if (kept["content-security-policy"]) kept["content-security-policy"] = String(kept["content-security-policy"]).replaceAll(new RegExp(`((?:\\*\\.)?${rootHost.replaceAll(".", "\\.")})(?![:\\w.-])`, "g"), `$1:${port}`);
                return route.fulfill({ status: answer.status, body: answer.body, headers: { ...kept, ...cors } });
            } catch (e) {
                return route.fulfill({ status: 502, body: `the node behind ${SOCKET} did not answer: ${e.message}`, headers: { "Content-Type": "text/plain", ...cors } });
            }
        });
        await context.routeWebSocket(
            (url) => ours(url),
            (ws) => {
                const url = new URL(ws.url());
                p.upgrades.push(url.pathname);
                // (A refused upgrade is a WebSocket that closes without a message.)
                if (world.down || (node && !node.admits({ cookie: p.cookies, origin: ORIGIN }))) return void ws.close({ code: 1006, reason: "" });
                // (A WebSocket answered here is not one the browser reports to the test: it is noted here, as `visitor` notes the others.)
                const entry = { url: ws.url(), received: 0, closed: false, error: undefined };
                p.sockets.push(entry);
                const behind = socketOverSocket(url, {
                    onMessage: (data) => {
                        entry.received += 1;
                        ws.send(data);
                    },
                    onClose: () => {
                        entry.closed = true;
                        ws.close();
                    },
                });
                ws.onMessage((message) => behind.send(message));
                ws.onClose(() => {
                    entry.closed = true;
                    behind.close();
                });
            },
        );
    }
    if (absent) await context.route((url) => url.host === host && url.pathname.startsWith("/admin-login/"), (route) => route.fulfill({ status: 404, contentType: "text/plain", body: "Not found" }));
    else if (node)
        await context.route(
            (url) => url.host === host && url.pathname.startsWith("/admin-login/"),
            async (route) => {
                if (world.down) return route.abort("connectionrefused");
                const request = route.request();
                p.cookies = (await request.allHeaders()).cookie ?? "";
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
    // Every answer to the page and to the frames in it, every request that got none, and every WebSocket.
    p.replies = [];
    p.lost = [];
    /** What the page and its frames wrote to the console as errors. */
    p.errors = [];
    p.page.on("console", (message) => message.type() === "error" && p.errors.push(message.text().replace(/\s+/g, " ").slice(0, 200)));
    const from = (request) => {
        try {
            return request.frame() === p.page.mainFrame() ? "the page" : `a frame of ${new URL(request.frame().url()).host}`;
        } catch {
            return "a worker";
        }
    };
    p.page.on("response", (response) => {
        const request = response.request();
        const url = new URL(request.url());
        p.replies.push({ method: request.method(), host: url.host, path: url.pathname, status: response.status(), authorization: request.headers().authorization, from: from(request) });
    });
    p.page.on("requestfailed", (request) => {
        const why = request.failure()?.errorText ?? "";
        // (A request the page itself gave up, by leaving or by a newer one of the same, is not one the node refused.)
        // (Nor is a picture the page names and the network does not have.)
        if (!why.includes("ERR_ABORTED") && ["fetch", "xhr", "websocket"].includes(request.resourceType())) p.lost.push(`${request.method()} ${request.url()} (${why}), from ${from(request)}`);
    });
    p.page.on("websocket", (socket) => {
        const entry = { url: socket.url(), received: 0, closed: false, error: undefined };
        p.sockets.push(entry);
        socket.on("framereceived", () => (entry.received += 1));
        socket.on("close", () => (entry.closed = true));
        socket.on("socketerror", (error) => (entry.error = String(error)));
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

// ---- The admin pages, panel by panel.
const sibling = (label) => `${label}.${rootHost}:${port}`;
/** What a panel says when it could not get what it shows. */
/** Requests of frames in the admin pages that were answered 401 or 403. */
const refusedInFrames = new Set();
const SAYS_FAILED = /Error loading|Unable to load config|Something went wrong|No connection to|is not available:|Failed to fetch|Not authorized|Error fetching/;
/**
 * Opens a panel (`go`), lets its requests settle, and holds it to this: no request of the page or of a frame in it was
 * answered 401 or 403; none of the page's own to the admin host or to a node service (`x-…`) was answered with an error
 * or lost; each of `asks` (`[host, path]`) was asked and answered; and the panel says nothing of a failure.
 */
const panel = async (p, { go, asks = [], shows }) => {
    const mark = p.replies.length;
    const lost = p.lost.length;
    await go();
    const until = Date.now() + T;
    const since = () => p.replies.slice(mark);
    const answeredOk = ([h, path]) => since().some((r) => r.host === h && r.path === path && r.status < 300);
    while (Date.now() < until && !asks.every(answeredOk)) await p.page.waitForTimeout(100);
    await p.page.waitForTimeout(2000);
    const line = (r) => `${r.method} https://${r.host}${r.path} > ${r.status}${r.authorization ? ` (sent with ${r.authorization.slice(0, 12)}…)` : ""}, from ${r.from}`;
    const refused = since().filter((r) => r.status === 401 || r.status === 403);
    // (What a frame in the page asked is not the admin pages' request: the supervisor's frame asks the chain as the
    // visitor's chain account, and an admin need not have one. Such refusals are listed at the end, not failed on.)
    for (const r of refused.filter((x) => x.from !== "the page")) refusedInFrames.add(`${r.method} https://${r.host}${r.path} > ${r.status}, from ${r.from}`);
    const own = refused.filter((r) => r.from === "the page");
    expect(own.length === 0, `refused:\n${own.map(line).join("\n")}`);
    const failing = since().filter((r) => r.from === "the page" && r.status >= 400 && (r.host === host || r.host.startsWith("x-")));
    expect(failing.length === 0, `answered with an error:\n${failing.map(line).join("\n")}`);
    expect(p.lost.length === lost, `requests that got no answer:\n${p.lost.slice(lost).join("\n")}`);
    for (const ask of asks) expect(answeredOk(ask), `https://${ask[0]}${ask[1]} was not asked and answered; of that host:\n${since().filter((r) => r.host === ask[0]).map(line).join("\n")}`);
    const text = (await p.page.locator("body").innerText()).replace(/\s+/g, " ");
    const failure = text.match(SAYS_FAILED);
    expect(!failure, `the panel says "${failure?.[0]}": "${text.slice(Math.max(0, (failure?.index ?? 0) - 80), (failure?.index ?? 0) + 160)}"`);
    if (shows) await shows(text);
};
const at = (p, hash, heading) => async () => {
    // (Loaded anew where the page is at that address already, so that what the panel asks is asked now.)
    if (p.page.url() === `${ORIGIN}/${hash}`) await p.page.reload();
    else await p.page.goto(`${ORIGIN}/${hash}`);
    await p.page.waitForSelector(heading, { timeout: T });
};
const tab = (p, name) => async () => {
    await p.page.getByRole("tab", { name, exact: true }).click();
    await p.page.waitForSelector('[role="tabpanel"][data-state="active"]', { timeout: T });
};
/** The token of each kind that the page last sent: `padm.…` to a node service, the chain token to a chain service. */
const tokensSent = (p) => {
    const bearer = (r) => r.authorization?.replace(/^Bearer /, "");
    return {
        node: bearer(p.replies.findLast((r) => r.host.startsWith("x-") && r.host !== host && bearer(r)?.startsWith("padm.")) ?? {}),
        chain: bearer(p.replies.findLast((r) => r.host === sibling("transact") && r.authorization) ?? {}),
    };
};
/**
 * Presents the tokens again: x-peers is sent the admin token and transact the chain token, as the admin pages send them.
 * `page`: what a `fetch` from the page got (a refusal that comes without the headers that let a page read it is
 * "unreadable" there). `node`, `chain`: the node's answers to the same two requests made by the test itself, as the same
 * remote visitor from the admin host's origin, which is where the status of an unreadable one is seen.
 */
const presented = async (p, tokens) => {
    const peers = `https://${sibling("x-peers")}/graphql`;
    const stats = `https://${sibling("transact")}/stats`;
    const query = "query { peers { edges { node { id } } } }";
    const page = await p.page.evaluate(
        async ({ peers, stats, query, tokens }) => {
            const said = (asked) => asked.then((reply) => reply.status, () => "unreadable");
            return [
                await said(fetch(peers, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${tokens.node}` }, body: query })),
                await said(fetch(stats, { headers: { Accept: "application/json", Authorization: `Bearer ${tokens.chain}` } })),
            ];
        },
        { peers, stats, query, tokens },
    );
    const from = { Origin: ORIGIN, "X-Forwarded-For": "203.0.113.9" };
    const node = await p.context.request.post(peers, { headers: { ...from, "Content-Type": "application/graphql", Authorization: `Bearer ${tokens.node}` }, data: query });
    const chain = await p.context.request.get(stats, { headers: { ...from, Accept: "application/json", Authorization: `Bearer ${tokens.chain}` } });
    return { page, node: node.status(), chain: chain.status() };
};
/** A WebSocket to the log, opened from the page: "open", or how it ended without opening. */
const logSocket = (p) =>
    p.page.evaluate(
        (address) =>
            new Promise((done) => {
                const socket = new WebSocket(address);
                socket.addEventListener("open", () => (socket.close(), done("open")));
                socket.addEventListener("close", (event) => done(`closed (${event.code})`));
                setTimeout(() => done("no answer"), 10000);
            }),
        `wss://${host}/native/admin/log`,
    );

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
    // (A one-time code to the browser, masked: a password field is offered to the password manager to keep.)
    same(await v.page.locator("#admin-login-password").evaluate((input) => [input.type, input.autocomplete, getComputedStyle(input).webkitTextSecurity]), ["text", "one-time-code", "disc"], "the field's type, autocomplete and masking");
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

// ---- The admin pages, signed in by passkey: every panel, and what each asks of the node's hosts.
await step("an admin with no chain account: the page settles, with the host for the network's name, and asks the chain nothing twice", async () => {
    // (The visitor has the node's passkey and no account on the chain. What the pages ask the chain as an account,
    // through the supervisor's frame, the chain refuses: that has to end, once, in what the page shows without it.)
    const mark = v.replies.length;
    v.errors.length = 0;
    await open(v);
    await adminPages(v);
    await v.page.waitForTimeout(10000);
    const busy = await v.page.evaluate(() => ({
        strip: document.querySelectorAll("psibase-progress").length,
        busy: document.querySelectorAll('[aria-busy="true"]').length,
        spinners: document.querySelectorAll(".animate-spin").length,
        skeletons: [...document.querySelectorAll('[data-slot="skeleton"]')].map((e) => e.parentElement?.outerHTML.slice(0, 160)),
    }));
    same(busy, { strip: 0, busy: 0, spinners: 0, skeletons: [] }, "what is still loading 10 s after the page was opened (strip: common-lib's \"Loading…\", shown while a call to the supervisor is unanswered)");
    const since = v.replies.slice(mark);
    const refused = new Map();
    for (const r of since.filter((x) => x.status === 401 && x.host !== host && !x.host.startsWith("x-"))) refused.set(`${r.method} https://${r.host}${r.path}`, (refused.get(`${r.method} https://${r.host}${r.path}`) ?? 0) + 1);
    for (const [request, times] of refused) expect(times === 1, `${request} was answered 401 ${times} times`);
    const name = (await v.page.locator('[data-sidebar="header"], [data-slot="sidebar-header"]').first().innerText()).replace(/\s+/g, " ").trim();
    expect(name.length > 0, "the sidebar shows no name for the network");
    if (refused.size) expect(name.includes(rootHost), `the chain refused the network's name, and the sidebar shows "${name}", not the host`);
    const repeated = [...new Set(v.errors)].filter((text) => v.errors.filter((e) => e === text).length > 1);
    expect(repeated.length === 0, `errors written to the console more than once:\n${repeated.map((text) => `${v.errors.filter((e) => e === text).length} x ${text}`).join("\n")}`);
    console.log(`     (the chain refused: ${[...refused.keys()].join(", ") || "nothing"}; the sidebar's name: "${name}"; console errors: ${v.errors.length})`);
});
await step("the dashboard: memory from the admin host, transaction counts from the chain's transact", async () => {
    await panel(v, {
        go: at(v, "#/dashboard", 'h2:has-text("Dashboard")'),
        asks: [[host, "/native/admin/status"], [host, "/native/admin/perf"], [sibling("transact"), "/stats"]],
        shows: async () => {
            for (const label of ["Succeeded", "Failed", "Expired", "Unprocessed"]) {
                const stat = (await v.page.locator(`div:has(> div:text-is("${label}"))`).first().innerText()).replace(/\s+/g, " ");
                expect(/\d+ transactions/.test(stat), `"${label}" shows "${stat}"`);
            }
        },
    });
    const sent = v.replies.findLast((r) => r.host === sibling("transact") && r.path === "/stats");
    expect(sent.authorization?.startsWith("Bearer ") && !sent.authorization.startsWith("Bearer padm."), `transact was sent ${sent.authorization?.slice(0, 12)}`);
});

await step("setup: the node's configuration, its loggers, its specs (the chain's) and its admins", async () => {
    await panel(v, { go: at(v, "#/configuration", 'h2:has-text("Setup")'), asks: [[host, "/config"]], shows: async () => expect(await v.page.locator("#block-producer").isVisible(), "no block producer field") });
    await panel(v, { go: tab(v, "Logs"), shows: async (text) => expect(text.includes("Loggers"), `no loggers: "${text.slice(0, 200)}"`) });
    // (Who bills is the chain's to say: the tab asks `transact` which account does, and that account what a node
    // needs. A chain of this tree names none: the tab asks nothing more, and says so where the figures would be.)
    await panel(v, {
        go: tab(v, "Node Specs"),
        asks: [[sibling("transact"), "/graphql"]],
        shows: async () => {
            const specs = (await v.page.locator('[role="tabpanel"][data-state="active"]').innerText()).replace(/\s+/g, " ").trim();
            expect(specs.includes("This network has no billing service, so it states no specs for a node."), `the Node Specs tab does not say that the network has no billing service: "${specs.slice(0, 300)}"`);
        },
    });
    await panel(v, {
        go: tab(v, "Node admins"),
        asks: [[host, "/admin_accounts"]],
        shows: async (text) => expect(text.includes("No node admins") || (await v.page.locator('[role="tabpanel"][data-state="active"] table').count()) > 0, `neither a list of admins nor "No node admins": "${text.slice(0, 300)}"`),
    });
});

await step("peers: the connections and the allowed peers, from x-peers with the admin token", async () => {
    await panel(v, { go: at(v, "#/peers", 'h2:has-text("Peers")'), asks: [[sibling("x-peers"), "/graphql"]], shows: async (text) => expect(text.includes("No connections") || (await v.page.locator('[role="tabpanel"][data-state="active"] table').count()) > 0, `neither connections nor "No connections": "${text.slice(0, 300)}"`) });
    await panel(v, { go: tab(v, "Settings"), shows: async (text) => expect(text.includes("No allowed peers") || (await v.page.locator('[role="tabpanel"][data-state="active"] table').count()) > 0, `neither allowed peers nor "No allowed peers": "${text.slice(0, 300)}"`) });
    const sent = v.replies.filter((r) => r.host === sibling("x-peers") && r.path === "/graphql");
    for (const r of sent) expect(r.authorization?.startsWith("Bearer padm."), `x-peers was sent ${r.authorization?.slice(0, 12)}`);
    // What every request to another host carried: the admin token to the node's services and to nothing else; nothing to the admin host.
    for (const r of v.replies.filter((x) => x.from === "the page" && x.authorization)) {
        expect(r.host !== host, `${r.method} ${r.path} on the admin host was sent an Authorization header`);
        expect(r.authorization.startsWith("Bearer padm.") === r.host.startsWith("x-"), `https://${r.host}${r.path} was sent ${r.authorization.slice(0, 12)}…`);
    }
});

await step("usage: the report and the quotas, from x-usage", async () => {
    await panel(v, {
        go: at(v, "#/usage", 'h2:has-text("Usage")'),
        asks: [[sibling("x-usage"), "/report"], [sibling("x-usage"), "/quotas"]],
        shows: async (text) => expect(text.includes("Totals") && (await v.page.locator("table").count()) > 0, "no totals"),
    });
});

await step("packages: what is installed on the node, from x-packages" + (process.env.ADMIN_PACKAGE ? "; a package is installed through the page" : ""), async () => {
    await panel(v, {
        go: at(v, "#/packages", 'h2:has-text("Packages")'),
        asks: [[host, "/packages/index.json"], [sibling("x-packages"), "/graphql"]],
        shows: async (text) => expect(/Installed: \d/.test(text), `no installed package is listed: "${text.slice(-400)}"`),
    });
    const file = process.env.ADMIN_PACKAGE;
    if (!file) return;
    // The package's services, from its name (XUsage.psi > x-usage): one service, as the packages this is run with have.
    const service = path.basename(file, ".psi").replace(/^X/, "x-").toLowerCase();
    const mark = v.replies.length;
    await panel(v, {
        go: async () => {
            await v.page.setInputFiles("#package-file-input", file);
            await v.page.click('button:has-text("Install Package")');
            await v.page.waitForSelector('text=/Installation (successful|partially failed|failed)/', { timeout: 60000 });
        },
        asks: [[sibling("x-packages"), "/preinstall"], [sibling("x-packages"), "/postinstall"], [host, `/services/${service}`]],
        shows: async (text) => expect(text.includes("Installation successful"), `the page says: "${text.match(/Installation (partially )?failed.{0,300}/)?.[0]}"`),
    });
    const wrote = v.replies.slice(mark).filter((r) => r.method !== "GET" && r.from === "the page").map((r) => `${r.method} ${r.host.split(".")[0]}${r.path.replace(/[0-9A-F]{64}/, "<sha256>")} ${r.status}`);
    console.log(`     (installing ${path.basename(file)} wrote: ${wrote.join(", ")})`);
    expect(wrote.some((w) => w.startsWith("PUT x-packages/manifest/")), "no manifest was written");
});

await step("keys and devices; and the pages that set a node up, on a node that has a chain", async () => {
    await panel(v, { go: at(v, "#/keys-and-devices", "main, [data-slot='sidebar-inset']"), asks: [[host, "/native/admin/keys/devices"]] });
    await panel(v, { go: at(v, "#/setup", 'text="Join an existing network by URL."'), asks: [[host, "/native/admin/status"]] });
    await panel(v, { go: at(v, "#/setup/join", 'h1:has-text("Join a network")') });
    await panel(v, { go: at(v, "#/setup/create", "h1"), asks: [[host, "/packages/index.json"]] });
});

await step("logs: the log's WebSocket connects under the session, and lines arrive" + (REAL ? "; without the session it is refused" : ""), async () => {
    v.sockets.length = 0;
    await panel(v, { go: at(v, "#/logs", 'h2:has-text("Logs")') });
    const socket = v.sockets.find((x) => new URL(x.url).pathname === "/native/admin/log");
    expect(socket, `no WebSocket to the log was opened (${v.sockets.map((x) => x.url).join(", ")})`);
    // (A request is logged: one is made, and its line awaited.)
    const until = Date.now() + T;
    while (socket.received === 0 && Date.now() < until) {
        await v.page.evaluate(() => fetch("/native/admin/status").then((r) => r.text()));
        await v.page.waitForTimeout(500);
    }
    expect(socket.received > 0 && !socket.closed, `the log's socket: ${socket.received} line(s), ${socket.closed ? "closed" : "open"}${socket.error ? `, ${socket.error}` : ""}`);
    expect((await v.page.locator("table tbody tr").count()) > 0, "no log line is shown");
    same(await logSocket(v), "open", "a second socket, opened by the test from the page");
    if (!REAL) return;
    // The same upgrade from a remote visitor who has no session: were it let in, the one above would prove nothing.
    const nobody = await visitor(undefined);
    await open(nobody);
    same((await shown(nobody)).screen, "sign-in", "what a remote visitor with no session is shown");
    const refused = await logSocket(nobody);
    expect(refused !== "open", "the log's WebSocket opened for a remote visitor with no session");
    await nobody.context.close();
});

if (!REAL) skip("the tokens after sign-out", "the stand-in ends only its own token; the node's other hosts take this test's requests for an admin's whatever they carry");
else
    await step("the tokens are in memory only, and after \"Sign out\" the node refuses both", async () => {
        await open(v);
        await adminPages(v);
        await panel(v, { go: at(v, "#/peers", 'h2:has-text("Peers")'), asks: [[sibling("x-peers"), "/graphql"]] });
        await panel(v, { go: at(v, "#/dashboard", 'h2:has-text("Dashboard")'), asks: [[sibling("transact"), "/stats"]] });
        const tokens = tokensSent(v);
        expect(tokens.node?.startsWith("padm.") && tokens.chain, `the tokens the page sent: ${JSON.stringify({ node: tokens.node?.slice(0, 8), chain: tokens.chain?.slice(0, 8) })}`);
        const stored = await v.page.evaluate(async () => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie, (await indexedDB.databases()).map((d) => d.name)]));
        expect(!stored.includes(tokens.node.slice(5)) && !stored.includes(tokens.chain), "a token is in the page's storage");
        // Presented by the test while the session lasts: accepted (so that the refusal below is the sign-out's).
        same(await presented(v, tokens), { page: [200, 200], node: 200, chain: 200 }, "the tokens, presented again while signed in");
        await v.page.click('[data-testid="admin-sign-out"]');
        await waitFor(v, "admin-login-sign-in");
        const after = await presented(v, tokens);
        same([after.node, after.chain], [401, 401], "the node's answers to the tokens after signing out");
        expect(after.page.every((status) => status === 401 || status === "unreadable"), `what the page got for them after signing out: ${JSON.stringify(after.page)}`);
    });

// ---- A visitor the node takes for an admin by other means (loopback, an appointed account), not signed in by passkey.
await step("an admin by other means, with a passkey enrolled: the sign-in screen and nothing else", async () => {
    // (Signed out already, where the step before did it.)
    if (await v.page.locator('[data-testid="admin-sign-out"]').count()) await v.page.click('[data-testid="admin-sign-out"]');
    await waitFor(v, "admin-login-sign-in");
    // (Against the node itself: a visitor it takes for an admin without the cookie, which over loopback is one that sends no forwarding header.)
    const a = REAL ? await visitor(undefined, { local: true }) : v;
    if (!REAL) node.state.authorizedOtherwise = true;
    a.native.length = 0;
    await open(a);
    const s = await shown(a);
    same(s.screen, "sign-in", "what is shown");
    const state = last(a, "/admin-login/state");
    // (The node itself no longer takes a loopback visitor for an admin once a passkey is in use: only the unix socket is one.)
    same([state.answer.enrolled, state.answer.signedIn, state.answer.authorized], [true, false, !REAL], "the state");
    expect(await a.page.locator('button:has-text("Sign in with your passkey")').isVisible(), "no \"Sign in with your passkey\"");
    same(await a.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"], [data-testid="admin-sign-out"], [data-testid="admin-sign-in"], [data-testid="admin-enroll"]').count(), 0, "anything of the admin pages beside the screen");
    await a.page.waitForTimeout(1000);
    same(a.native, [], "requests to the admin pages' routes before the passkey sign-in");
    if (REAL) return void (await a.context.close());
    // The passkey: the admin pages, with "Sign out"; signed out, the screen again and not the pages.
    const finishes = sentTo(a, "/admin-login/finish").length;
    await a.page.click('button:has-text("Sign in with your passkey")');
    same((await answered(a, "/admin-login/finish", finishes)).status, 200, "the sign-in");
    await adminPages(a);
    await waitFor(a, "admin-sign-out");
    await a.page.click('[data-testid="admin-sign-out"]');
    await waitFor(a, "admin-login-sign-in");
    node.state.authorizedOtherwise = false;
});

if (REAL) {
    skip("an admin by other means, no passkey yet", "the node under test has a passkey by now");
    skip("a browser that cannot enrol", "the node under test has a passkey by now");
    skip("a node without the routes", "this node has them");
} else {
    await step("an admin by other means, no passkey yet: armed, the enrolment screen and nothing else; not armed, the admin pages", async () => {
        const fresh = adminLoginStandIn({ host, rootHost, password: PASSWORD });
        fresh.state.authorizedOtherwise = true;
        const p = await visitor(fresh);
        await open(p);
        same((await shown(p)).screen, "enroll", "what is shown where enrolment is armed");
        same(await p.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"], [data-testid="admin-enroll"]').count(), 0, "anything of the admin pages beside the screen");
        same(await p.page.locator('button:has-text("Back to the admin pages")').count(), 0, "a way round the screen");
        await p.page.waitForTimeout(1000);
        same(p.native, [], "requests to the admin pages' routes before a passkey is enrolled");
        await p.page.fill("#admin-login-password", PASSWORD);
        await p.page.click('button:has-text("Enrol a passkey")');
        same((await answered(p, "/admin-login/enroll/finish", 0)).status, 200, "the enrolment");
        await adminPages(p);
        await waitFor(p, "admin-sign-out");
        // Not armed, not enrolled (a node run without a passkey): the admin pages, with nothing of the passkey offered.
        const bare = adminLoginStandIn({ host, rootHost });
        bare.state.authorizedOtherwise = true;
        const q = await visitor(bare);
        await open(q);
        await adminPages(q);
        await q.page.waitForTimeout(500);
        same(await q.page.locator('[data-testid="admin-sign-out"], [data-testid="admin-sign-in"], [data-testid="admin-enroll"]').count(), 0, "controls with no passkey and enrolment not armed");
        // Such an admin's pages ask for no admin token, and send the node's services what they sent before there was one: the chain token.
        const mark = q.replies.length;
        await panel(q, { go: at(q, "#/peers", 'h2:has-text("Peers")'), asks: [[sibling("x-peers"), "/graphql"]] });
        const since = q.replies.slice(mark);
        same(q.sent.filter((x) => x.path === "/admin-login/token").length, 0, "admin tokens asked for by an admin by other means");
        for (const r of since.filter((x) => x.host === sibling("x-peers") && x.path === "/graphql")) expect(r.authorization && !r.authorization.startsWith("Bearer padm."), `x-peers was sent ${r.authorization?.slice(0, 12)}`);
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

// ---- A TAB LEFT OPEN while the node's answer to "who is this" changes under it (gofractally/psibase#2395).
// The admin pages ask the node every few seconds. When it stops taking the visitor for an admin, every one of
// those requests is answered 401; the page has to go back to asking who the visitor is, and show the screen for
// that, with nothing of the admin pages behind it and nothing asked of the admin routes while it is up.
if (!SOCKET) skip("a tab left open: the node started again, a session ended, the node down", "needs ADMIN_NODE_SOCKET and ADMIN_UI_DIST: without them a node on the port answers the admin routes, and this test cannot change what it says");
else {
    const NEXT = "another-one-time-password";
    const tabNode = adminLoginStandIn({ host, rootHost, password: PASSWORD });
    const t = await visitor(tabNode);
    /** Requests of the page to an admin route (not the sign-in's own), from `mark` on. */
    const adminRequests = (mark) => t.replies.slice(mark).filter((r) => r.from === "the page" && (r.path.startsWith("/native/admin/") || r.path === "/admin_login" || r.path === "/admin-login/token" || (r.host !== host && r.host.startsWith("x-"))));
    const SAYS_ERROR = /Node connection error|Failed to fetch|connection error|Something went wrong|Storage pressure information/i;
    /** The screen `id` and nothing else: no admin page, no error box; and from then on nothing asked of the admin routes, no WebSocket held. */
    const onlyTheScreen = async (id, what) => {
        await waitFor(t, `admin-login-${id}`);
        const s = await shown(t);
        same(s.screen, id, `${what}: the screen`);
        same(await t.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"], [data-testid="admin-sign-out"], [role="alert"]:has-text("Node connection error")').count(), 0, `${what}: anything of the admin pages behind the screen`);
        expect(!SAYS_ERROR.test(s.text), `${what}: the screen says "${s.text.match(SAYS_ERROR)?.[0]}": "${s.text}"`);
        // One more poll's time (the pages ask every 10 seconds): nothing more is asked of the admin routes, and no WebSocket is tried.
        await t.page.waitForTimeout(500);
        const mark = t.replies.length;
        const upgrades = t.upgrades.length;
        const lost = t.lost.length;
        await t.page.waitForTimeout(11500);
        same(adminRequests(mark).map((r) => `${r.method} ${r.host}${r.path} > ${r.status}`), [], `${what}: requests to the admin routes while the screen is up`);
        same(t.upgrades.slice(upgrades), [], `${what}: WebSockets tried while the screen is up`);
        same(t.lost.slice(lost), [], `${what}: requests that got no answer while the screen is up`);
        same((await shown(t)).screen, id, `${what}: the screen, a poll later`);
        return s;
    };
    /** The admin pages, with their data, in the page that was open all along (not loaded again). */
    const pagesAgain = async (what) => {
        await adminPages(t);
        await waitFor(t, "admin-sign-out");
        same(await t.page.evaluate(() => window.__leftOpen), true, `${what}: the page is the one that was open (it was not loaded again)`);
        const mark = t.replies.length;
        const until = Date.now() + T;
        while (Date.now() < until && !t.replies.slice(mark).some((r) => r.path === "/native/admin/status" && r.status === 200)) await t.page.waitForTimeout(100);
        expect(t.replies.slice(mark).some((r) => r.path === "/native/admin/status" && r.status === 200), `${what}: the pages did not ask the node again`);
        await t.page.waitForTimeout(1500);
        const text = (await t.page.locator("body").innerText()).replace(/\s+/g, " ");
        expect(!/Node connection error|Failed to fetch/.test(text), `${what}: the pages say "${text.match(/Node connection error|Failed to fetch[^.]*/)?.[0]}"`);
    };

    await step("a tab left open, set up: enrolled, signed in, on the dashboard", async () => {
        await open(t);
        await t.page.fill("#admin-login-password", PASSWORD);
        await t.page.click('button:has-text("Enrol a passkey")');
        same((await answered(t, "/admin-login/enroll/finish", 0)).status, 200, "the enrolment");
        await adminPages(t);
        await t.page.goto(`${ORIGIN}/#/dashboard`);
        await waitFor(t, "admin-sign-out");
        await t.page.evaluate(() => (window.__leftOpen = true));
        await t.page.waitForTimeout(1500);
        expect(adminRequests(0).some((r) => r.path === "/native/admin/status" && r.status === 200), "the dashboard asked the node nothing");
    });

    await step("the node is started again with no passkey, armed: within one poll the one-time password's screen and nothing else; enrolled anew, the pages go on", async () => {
        const mark = t.replies.length;
        tabNode.restart({ password: NEXT });
        // Within one poll of the pages (10 seconds), by the first request the node refuses.
        await t.page.waitForSelector('[data-testid="admin-login-enroll"]', { timeout: 13000 });
        const refused = adminRequests(mark).filter((r) => r.status === 401);
        expect(refused.length >= 1, "no request was refused before the screen came");
        const s = await onlyTheScreen("enroll", "the node started again");
        same(s.title, `Set up the admin passkey for ${rootHost}`, "its heading");
        const state = last(t, "/admin-login/state");
        same([state.answer.enrolled, state.answer.armed, state.answer.signedIn], [false, true, false], "the state the screen was drawn for");
        // The tokens the page held are not presented again: a new passkey, and new ones are asked for.
        const tokens = sentTo(t, "/admin-login/token").length;
        // (The passkey of the node as it was is of no use to the node as it is: the device makes another.)
        await t.page.fill("#admin-login-password", NEXT);
        await t.page.click('button:has-text("Enrol a passkey")');
        const finishes = sentTo(t, "/admin-login/enroll/finish");
        await answered(t, "/admin-login/enroll/finish", finishes.length - 1 < 0 ? 0 : finishes.length - 1);
        same(last(t, "/admin-login/enroll/finish").status, 200, "the enrolment");
        await pagesAgain("enrolled anew");
        await t.page.goto(`${ORIGIN}/#/peers`);
        await t.page.waitForSelector('h2:has-text("Peers")', { timeout: T });
        const until = Date.now() + T;
        while (Date.now() < until && sentTo(t, "/admin-login/token").length === tokens) await t.page.waitForTimeout(100);
        expect(sentTo(t, "/admin-login/token").length > tokens, "no new admin token was asked for after signing in again");
        await t.page.goto(`${ORIGIN}/#/dashboard`);
        await waitFor(t, "admin-sign-out");
    });

    await step("the session ends (expired, or signed out in another tab): within one poll the passkey's sign-in and nothing else; signed in, the pages go on", async () => {
        tabNode.revoke();
        await t.page.waitForSelector('[data-testid="admin-login-sign-in"]', { timeout: 13000 });
        await onlyTheScreen("sign-in", "the session ended");
        expect(await t.page.locator('button:has-text("Sign in with your passkey")').isVisible(), "no \"Sign in with your passkey\"");
        const finishes = sentTo(t, "/admin-login/finish").length;
        await t.page.click('button:has-text("Sign in with your passkey")');
        same((await answered(t, "/admin-login/finish", finishes)).status, 200, "the sign-in");
        await pagesAgain("signed in again");
    });

    await step("the health page's stream is let go with the session, and opened again after the sign-in", async () => {
        await t.page.goto(`${ORIGIN}/#/health`);
        await t.page.waitForSelector('[data-testid="health-page"], [data-testid="health-absent"]', { timeout: T });
        if (await t.page.locator('[data-testid="health-absent"]').count()) return void console.log("     (the node behind the socket does not record health: the stream was not tried)");
        const before = t.upgrades.filter((u) => u === "/native/admin/health/stream").length;
        expect(before >= 1, "the health page opened no stream");
        await t.page.waitForSelector('[data-testid="health-footer"]:has-text("Latest record")', { timeout: T });
        // A node's own figures: no "Sample data".
        same(await t.page.locator('[data-testid="health-sample"]').count(), 0, "\"Sample data\" over a node's own figures");
        tabNode.revoke();
        await t.page.waitForSelector('[data-testid="admin-login-sign-in"]', { timeout: 40000 });
        await onlyTheScreen("sign-in", "the session ended on the health page");
        const open = t.sockets.filter((x) => x.url.endsWith("/native/admin/health/stream") && !x.closed).length;
        same(open, 0, "health streams still open behind the screen");
        const finishes = sentTo(t, "/admin-login/finish").length;
        await t.page.click('button:has-text("Sign in with your passkey")');
        same((await answered(t, "/admin-login/finish", finishes)).status, 200, "the sign-in");
        await t.page.waitForSelector('[data-testid="health-footer"]:has-text("Latest record")', { timeout: T });
        expect(t.upgrades.filter((u) => u === "/native/admin/health/stream").length > before, "the stream was not opened again");
        same(await t.page.evaluate(() => window.__leftOpen), true, "the page is the one that was open");
        await t.page.goto(`${ORIGIN}/#/dashboard`);
        await waitFor(t, "admin-sign-out");
    });

    await step("the node is down: a connection error, worded as one; the node back, the pages go on by themselves", async () => {
        world.down = true;
        await t.page.waitForSelector('[data-testid="admin-login-unreachable"]', { timeout: 15000 });
        const text = (await t.page.locator('[data-testid="admin-login-unreachable"]').innerText()).replace(/\s+/g, " ");
        expect(/The node is not answering/.test(text) && /again/.test(text), `the screen says "${text}"`);
        same(await t.page.locator('[data-testid="admin-login-sign-in"], [data-testid="admin-login-enroll"], [data-sidebar="sidebar"], [data-slot="sidebar"]').count(), 0, "a sign-in screen or the admin pages for a node that is down");
        // It asks the node who the visitor is, and nothing else, until the node answers.
        await t.page.waitForTimeout(1000);
        const mark = t.lost.length;
        await t.page.waitForTimeout(8000);
        const asked = t.lost.slice(mark);
        expect(asked.length >= 1 && asked.every((line) => line.includes("/admin-login/state")), `asked while the node was down:\n${asked.join("\n")}`);
        world.down = false;
        await pagesAgain("the node back, the session still good");
    });

    await step("the node is down and comes back without the session: the sign-in, not the pages and not an error", async () => {
        world.down = true;
        await t.page.waitForSelector('[data-testid="admin-login-unreachable"]', { timeout: 15000 });
        tabNode.revoke();
        world.down = false;
        await t.page.waitForSelector('[data-testid="admin-login-sign-in"]', { timeout: 15000 });
        await onlyTheScreen("sign-in", "the node back without the session");
    });
    await t.context.close();
}

await browser.close();
console.log(`\n${passed} passed, ${failed.length} failed${skipped.length ? `, ${skipped.length} not run (${skipped.join("; ")})` : ""}`);
if (failed.length) console.log(`failed: ${failed.join("; ")}`);
if (refusedInFrames.size) console.log(`(refused to a frame in the admin pages, which is not the admin pages' own request:\n  ${[...refusedInFrames].join("\n  ")})`);
if (sentAway) console.log(`(${sentAway} time(s) the admin pages tried to leave for the chain's sign-in page, and were kept: see the note in \`visitor\`)`);
process.exit(failed.length ? 1 : 0);
