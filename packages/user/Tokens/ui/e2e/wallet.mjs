// The Tokens wallet end to end, in Chromium with virtual passkeys, against
// a running node: two people sign up through the sign-in framework and go
// through the wallet. Every step asserts what it says and prints PASS or
// FAIL; console errors, page errors and HTTP >= 400 are listed at the end.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node wallet.mjs [port] [nameA] [nameB]
//
// Environment:
//   PSIBASE   the psibase client, and
//   CHAIN_DIR the node's directory (its socket): BOTH ARE NEEDED; without
//             them the script says which is missing and does not start
//             (chain-cli.mjs has their defaults)
//   SHOTS     where screenshots go (default /tmp/tokens-shots)
//   HISTORY_N how many extra transfers are made so that History has a
//             second page (default 24; 0 skips the pagination check)
//   CHROME    the browser to run (default: Chrome for Testing 1255)
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome =
    process.env.PLAYWRIGHT_CORE ??
    path.join(os.homedir(), "psibase-page-load/tools/page-load");
import { requireCli } from "./chain-cli.mjs";
import { act, heldBy, heldFor, noRows, openRow, rowButton, rowFigureIs, rows } from "./groups.mjs";
import { WAITING_LINE, claimWelcome, welcomeWaits } from "./welcome.mjs";

const { chromium, request } = createRequire(path.join(pwHome, "package.json"))(
    "playwright-core",
);

const rand = () =>
    Array.from({ length: 6 }, () =>
        String.fromCharCode(97 + Math.floor(Math.random() * 26)),
    ).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `tka${rand()}`;
const B = process.argv[4] ?? `tkb${rand()}`;
const HISTORY_N = Number(process.env.HISTORY_N ?? "24");
// The window the run is made in: a desk's, or with VIEW=phone a phone's.
// The wallet is one page that fits either; step 3h.1 tries both whichever
// this is.
const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
const VIEW = process.env.VIEW === "phone" ? PHONE : DESK;
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
// The command line, for what no page does: the set-up (the network's
// token, fuel for the two accounts) and the custodian's steps. Without it
// the script does not start (PSIBASE, CHAIN_DIR: chain-cli.mjs).
const cli = requireCli(port);
const APP = `https://tokens.${root}`;
const shots = process.env.SHOTS ?? "/tmp/tokens-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });
// Requests made from here and not from a page. Node does not know the
// developer CA the browser trusts, so the certificate is not checked.
const api = await request.newContext({ ignoreHTTPSErrors: true });
/** A GraphQL query to the wallet's service, with the given cookies only. */
const askService = async (query, cookies = []) => {
    const r = await api.post(`${APP}/graphql`, {
        headers: {
            "Content-Type": "application/graphql",
            ...(cookies.length ? { Cookie: cookies.map((c) => `${c.name}=${c.value}`).join("; ") } : {}),
        },
        data: query,
        maxRedirects: 0,
    });
    return { status: r.status(), body: (await r.text()).replace(/\s+/g, " ").slice(0, 200) };
};

// ---------------------------------------------------------------------
// People

/** Problems seen on any page: [who, text]. */
const problems = [];
const noteProblem = (who, text) => problems.push(`[${who}] ${text}`);

const watchPage = (p, page) => {
    page.on("console", (m) => {
        const text = m.text();
        p.log.push(`console.${m.type()} ${text.slice(0, 300)}`);
        if (m.type() === "error") noteProblem(p.label, `console.error ${text.slice(0, 300)}`);
    });
    page.on("pageerror", (e) => noteProblem(p.label, `pageerror ${e.message.slice(0, 300)}`));
    // The wallet query goes over the supervisor's socket, never by HTTP.
    page.on("request", (r) => {
        if (r.method() !== "POST" || !r.url().includes("/graphql")) return;
        const body = r.postData() ?? "";
        if (/\b(mine|heldByMe)\s*\(/.test(body)) p.walletOverHttp.push(`${r.url()} ${body.slice(0, 80)}`);
    });
    page.on("response", (r) => {
        if (r.status() >= 400)
            noteProblem(p.label, `http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    page.on("websocket", (ws) => {
        const sock = { url: ws.url(), frames: [], closed: false };
        p.sockets.push(sock);
        ws.on("framesent", (f) => sock.frames.push({ dir: "out", data: f.payload, t: Date.now() }));
        ws.on("framereceived", (f) => sock.frames.push({ dir: "in", data: f.payload, t: Date.now() }));
        ws.on("close", () => (sock.closed = true));
    });
};

const person = async (label) => {
    const context = await browser.newContext({
        viewport: VIEW,
        colorScheme: "dark",
    });
    // Told by every document of every frame (the script below): each
    // WebSocket it constructs, and each message of the supervisor's event
    // relay it is sent. `main` says whether it was the page itself or a
    // frame inside it (the supervisor).
    const p = { context, label, log: [], sockets: [], handshakes: [], opened: [], relayed: [], walletOverHttp: [] };
    await context.exposeBinding("__e2eNote", ({ page, frame }, note) => {
        const from = { main: frame === page.mainFrame(), host: new URL(frame.url()).host, t: Date.now() };
        if (note.ws) p.opened.push({ ...from, url: note.ws });
        else p.relayed.push({ ...from, ...note });
    });
    await context.addInitScript(() => {
        window.WebSocket = new Proxy(window.WebSocket, {
            construct(target, args) {
                window.__e2eNote?.({ ws: String(args[0]) });
                return new target(...args);
            },
        });
        window.addEventListener("message", (e) => {
            if (e.data?.type !== "OWN_EVENTS_MESSAGE") return;
            const { kind, block, status, bodies } = e.data.payload;
            window.__e2eNote?.({ kind, block, status, bodies: bodies?.length, origin: e.origin });
        });
    });
    const page = await context.newPage();
    p.page = page;
    watchPage(p, page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: {
            protocol: "ctap2",
            ctap2Version: "ctap2_1",
            transport: "internal",
            hasResidentKey: true,
            hasUserVerification: true,
            isUserVerified: true,
            hasPrf: true,
            hasLargeBlob: true,
            automaticPresenceSimulation: true,
        },
    });
    // What the socket's upgrade request carried, as the browser sent it.
    await cdp.send("Network.enable");
    const pending = new Map();
    cdp.on("Network.webSocketCreated", (e) => pending.set(e.requestId, { url: e.url }));
    cdp.on("Network.webSocketWillSendHandshakeRequest", (e) => {
        const h = pending.get(e.requestId) ?? {};
        h.requestHeaders = e.request.headers;
        pending.set(e.requestId, h);
    });
    cdp.on("Network.webSocketHandshakeResponseReceived", (e) => {
        const h = pending.get(e.requestId) ?? {};
        h.status = e.response.status;
        // The headers as sent on the wire, which include the cookies.
        h.sent = e.response.requestHeaders ?? h.requestHeaders;
        p.handshakes.push(h);
    });
    p.cdp = cdp;
    return p;
};

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (p, name) => {
    await p.page.waitForTimeout(500);
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true });
    return file;
};

const results = [];
const step = async (id, label, p, fn) => {
    try {
        const out = await fn(p?.page);
        results.push({ id, label, ok: true, out });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = e.message.split("\n")[0];
        results.push({ id, label, ok: false, out: msg });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.page.url()}  (${file})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 600));
            for (const l of [...new Set(p.log)].slice(-Number(process.env.LOG_LINES ?? 8))) console.log("     " + l);
        }
        return false;
    }
};

const T = 30000;
const main = (page) => page.locator("main");
const see = (page, text, timeout = T) =>
    main(page).getByText(text, { exact: false }).first().waitFor({ timeout });
/**
 * Goes to a place of the wallet without loading the document again: one
 * of the four along the bottom, or one of the three actions of the home
 * screen (Send, Receive, Request).
 */
const TABS = { Wallet: "Wallet", Activity: "Activity", Issue: "Issue", Settings: "Settings" };
const nav = async (page, label) => {
    const bar = page.locator('[data-testid="tabbar"]');
    if (TABS[label]) return bar.getByRole("link", { name: TABS[label], exact: true }).click();
    await bar.getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: label, exact: true }).click();
};
const toast = (page, text, timeout = T) =>
    page.locator("[data-sonner-toast]").filter({ hasText: text }).first().waitFor({ timeout });
/**
 * A part of a screen, by what it is. ("Waiting for you" and "Awaiting
 * acceptance" are parts of ACTIVITY, where what waits of every token is
 * pinned above the list. On a token's own screen what waits and what is
 * held are rows of its three groups: see below.)
 */
const PARTS = {
    "Waiting for you": "waiting-for-you",
    "Awaiting acceptance": "awaiting-acceptance",
    "Your tokens": "your-tokens",
    History: "history",
};
// A TOKEN'S SCREEN: its balances in three groups (groups.mjs).
/** The payments that wait for the user: rows under HELD FOR YOU. */
const waitingRows = (page) => rows(main(page), "held-for-you", { what: "waiting" });
/** The payments the user sent that wait: rows under HELD BY YOU FOR OTHERS. */
const sentRows = (page) => rows(main(page), "held-by-you", { what: "waiting" });
/** What somebody keeps for the user (not fuel, not a payment that waits): rows under HELD FOR YOU. */
const holdingRows = (page) => rows(main(page), "held-for-you", { what: "holding" });
/** One of a token's three figures on its row of the list: "held-for-you", "held-by-you". */
const rowFigure = (page, id, which) => tokenRow(page, id).locator(`[data-testid="token-${which}"]`);
const card = (page, title) => main(page).locator(`[data-testid="${PARTS[title]}"]`);
/** That part is not on the screen (any more). */
const none = (page, title, timeout = T) => card(page, title).waitFor({ state: "detached", timeout });
/**
 * "N tokens" as the home screen counts them: `own` of this script's, and
 * the network's token on a chain that has one (a sign-up starts with it).
 */
const tokensText = (own) => {
    const n = own + (PSI ? 1 : 0);
    return n === 1 ? "1 token" : `${n} tokens`;
};
/** The banner of the home screen: the newest transfer that needs a decision. */
const banner = (page) => main(page).locator('[data-testid="banner"]');
/** A token's row on the home screen. */
const tokenRow = (page, id) => main(page).locator(`[data-testid="token-row"][data-token="${id}"]`);
/** Opens a token's own screen from the home screen. */
const openToken = async (page, id) => {
    await nav(page, "Wallet");
    await tokenRow(page, id).click();
    await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: T });
};
/** The balance on a token's own screen is this. */
const balanceIs = (page, text, timeout = T) =>
    main(page).locator('[data-testid="token-balance"]').getByText(text, { exact: true }).waitFor({ timeout });
/** Opens what is behind the info button of a token's screen. */
const openDetails = async (page) => {
    if (!(await main(page).locator('[data-testid="token-details"]').count()))
        await main(page).getByRole("button", { name: "Details and settings" }).click();
    await page.locator("#token-auto-accept").waitFor({ timeout: T });
};
/** Chooses a token in one of the wallet's selects, by the name it has there. */
const chooseToken = async (page, trigger, tokenId, name = `${tn(tokenId)}`) => {
    await trigger.click();
    await page.getByRole("option", { name: new RegExp(`${name}\\b`) }).click();
};
/** How many times a page was loaded as a document (reloads included). */
const countLoads = (p) => {
    p.loads = 0;
    // Not "framenavigated": that also fires for the router's own moves.
    p.page.on("load", () => p.loads++);
};

/**
 * Answers what the sign-in framework puts in the way of a call that needs
 * the user's permission (choosing the account for the permissions app,
 * then trusting this app), until the wallet is back. Returns what it saw.
 */
const throughPrompts = async (p) => {
    const page = p.page;
    const seen = [];
    const end = Date.now() + 60000;
    const onApp = () => new URL(page.url()).host === `tokens.${root}`;
    while (!onApp() || !seen.length) {
        if (Date.now() > end) throw new Error("the permission prompt did not lead back to the wallet; saw: " + seen.join(", "));
        if (onApp()) {
            await page.waitForTimeout(250);
            continue;
        }
        // The prompt is a frame inside the supervisor's page.
        answer: for (const frame of page.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) {
                    const text = `"${(await button.innerText()).trim()}" on ${new URL(frame.url()).host.split(".")[0]}`;
                    if (!seen.includes(text)) await snap(p, "prompt-" + new Set(seen).size);
                    seen.push(text);
                    await button.click().catch(() => {});
                    break answer;
                }
            }
        }
        await page.waitForTimeout(400);
    }
    await page.waitForLoadState("networkidle").catch(() => {});
    return [...new Set(seen)];
};

/**
 * A step that must be seen live (no reload, no click). If it fails, the
 * page is loaded again and the same check is made, so that what follows
 * can go on; that second check is reported as its own step.
 */
const liveStep = async (id, label, p, fn) => {
    if (await step(id, label, p, fn)) return true;
    return step(`${id}-reloaded`, `the same after loading the page again (NOT live)`, p, async (page) => {
        try {
            await page.reload();
            await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
            return await fn(page, { reloaded: true });
        } finally {
            p.loads = 0;
        }
    });
};

const signUp = async (p, name) => {
    const page = p.page;
    await page.goto(`${APP}/`);
    // Signed out, the wallet's own page says "Log in to continue": that
    // press is the visit to the sign-in page. (An older wallet was sent
    // there at once: either way the welcome is waited for next.)
    const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
    await Promise.race([
        logIn.waitFor({ timeout: T }).then(() => logIn.click()),
        page.waitForSelector("#view-welcome:not([hidden])", { timeout: T }),
    ]);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    // A first account starts with the provider's button under "New
    // here?"; the username it proposes is the login typed on its page.
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    // What follows depends on the provider: one that checks identity asks
    // for a login and then for the name; the development provider does
    // neither. Whatever is shown is answered until the wallet is reached.
    const onApp = () => new URL(page.url()).host === `tokens.${root}`;
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 90000;
    let approved = false;
    let created = false;
    let how = false;
    let named = false;
    let kept = false;
    while (!onApp()) {
        if (Date.now() > end) throw new Error("sign-up did not reach the wallet");
        if (!approved && (await visible("#login"))) {
            await page.fill("#login", name);
            await page.click("#approve");
            approved = true;
        } else if (!created && (await visible("#acct-create:not([disabled])"))) {
            await page.click("#acct-create");
            created = true;
        } else if (!how && new URL(page.url()).host.startsWith("x-signup.") && (await visible("#providers button"))) {
            // The sign-up service's own first page: the ways it offers
            // (gofractally/psibase#2390). The first is taken.
            await page.click("#providers button >> nth=0");
            how = true;
        } else if (!named && new URL(page.url()).host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create"))) {
            // Its second: the username, and the button that goes on to
            // the passkey.
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
            // A passkey that gives no secret: its password, shown once.
            await page.click("#fb-kept");
            kept = true;
        }
        await page.waitForTimeout(250);
    }
    await see(page, "Your tokens", 60000);
};

const eventsSocket = (p) => [...p.sockets].reverse().find((s) => s.url.includes("x-events."));
// What the supervisor sends is binary: the packed (pssz) EventSocketRequest
// of services/local/XEvents.hpp, a record of four optional members (token,
// unsubscribe, subscribe, query). The two it sends here, as they lie:
//   the token alone   [u32 4][u32 4][01][the token]
//   the query alone   [u32 16][u32 16, 17, 18, 19][00 00 00][the query]
// and the query, with no method, content type, mask or kinds:
//   [u32 28][u32 sub][u64 service][u32 x4: where target, method, content
//   type and body are, from the sub][target][00][00][01][body]
const TOKEN_ALONE = Buffer.from("040000000400000001", "hex");
const QUERY_ALONE = Buffer.from("1000000010000000110000001200000013000000000000", "hex");
/** The account number of tokens (name.py: account_to_number). */
const TOKENS = 0x0da407fa8a2d3400n;
const isBinary = (f) => typeof f.data !== "string";
/** The token of a message that is the token alone; `null` if it is not one. */
const readToken = (f) => {
    const b = isBinary(f) ? Buffer.from(f.data) : Buffer.alloc(0);
    return b.subarray(0, TOKEN_ALONE.length).equals(TOKEN_ALONE) ? b.subarray(TOKEN_ALONE.length).toString() : null;
};
/** The query of a message that is one query and nothing else; `null` if it is not one. */
const readQuery = (f) => {
    const b = isBinary(f) ? Buffer.from(f.data) : Buffer.alloc(0);
    const at = QUERY_ALONE.length;
    if (!b.subarray(0, at).equals(QUERY_ALONE) || b.length < at + 32 || b.readUInt32LE(at) !== 28) return null;
    const base = at + 4;
    const [target, method, contentType, body] = [12, 16, 20, 24].map((slot) => base + b.readUInt32LE(base + slot));
    if (target !== base + 28 || method < target || contentType !== method + 1 || body !== contentType + 1 || body >= b.length) return null;
    // No method, no content type; a body.
    if (b[method] !== 0 || b[contentType] !== 0 || b[body] !== 1) return null;
    return {
        sub: b.readUInt32LE(base),
        service: b.readBigUInt64LE(base + 4),
        target: b.subarray(target, method).toString(),
        body: b.subarray(body + 1).toString(),
    };
};
const describeFrames = (sock) =>
    sock.frames
        .map((f) => {
            if (!isBinary(f)) return `${f.dir} TEXT (${f.data.length} chars)`;
            const b = Buffer.from(f.data);
            if (f.dir === "out") {
                // The token is never printed.
                const token = readToken(f);
                if (token !== null) return `out token … (${token.length} bytes)`;
                const q = readQuery(f);
                if (q) return `out query sub=${q.sub} service=0x${q.service.toString(16)} ${q.target} ${JSON.stringify(q.body.slice(0, 50))}`;
                return `out ${b.length} bytes ${b.subarray(0, 24).toString("hex")}`;
            }
            // The packed EventSocketMessage (psibase/UiEvent.hpp): which, then
            // the record, which starts with the size of its fixed part:
            // subscribed/reset [u8 4][u32 block]; events [u32 12][u32 block]
            // [u32 sub][u32 12][the list: where each body is, the bodies];
            // result [u32 14][u32 sub][u32 block][u16 status][u32 14][the
            // body]; gap [u8 8][u32 sub][u32 oldest]
            const kind = ["subscribed", "events", "reset", "result", "gap"][b[0]] ?? `kind ${b[0]}`;
            const u32 = (at) => (b.length >= at + 4 ? b.readUInt32LE(at) : -1);
            if (b[0] === 1) return `in events block=${u32(5)} sub=${u32(9)} n=${b.length > 17 ? u32(17) / 4 : 0}`;
            if (b[0] === 3) return `in result sub=${u32(5)} block=${u32(9)} status=${b.length >= 15 ? b.readUInt16LE(13) : -1} (${b.length - 19} bytes)`;
            if (b[0] === 4) return `in gap sub=${u32(2)} oldest=${u32(6)}`;
            return `in ${kind} block=${u32(2)}`;
        })
        .join("; ");

// ---------------------------------------------------------------------

const a = await person("A");
const b = await person("B");
let token = 0;

await step("0a", `A signs up as ${A} and lands on the wallet`, a, async () => {
    await signUp(a, A);
    return await snap(a, "empty-wallet");
});
await step("0b", `B signs up as ${B} and lands on the wallet`, b, async () => {
    await signUp(b, B);
});
// On a network that bills from its boot, somebody who signs up is SENT
// 100.0000 of the network's token and given a buffer of fuel. The sign-up
// accepts nothing for them (gofractally/psibase#2404): the 100.0000 wait,
// held by genesis, their own balance is 0.0000, and they have not accepted
// the token. The fuel is held by vserver and needs no acceptance.
const PSI = cli.networkToken() || 0;
/** An amount of a token with 4 decimal places as the wallet writes it, to its smallest unit and back. */
const units4 = (text) => Number(text.replace(/[^\d]/g, ""));
const amount4 = (units) => {
    const text = String(units).padStart(5, "0");
    return `${text.slice(0, -4).replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${text.slice(-4)}`;
};
if (PSI) {
    await step("0c", "a new account has 0.0000 of the network's token of its own and has NOT accepted it: 100.0000 waits from genesis, and the wallet says that accepting PSI's terms claims it; fuel is held for it", b, async (page) => {
        // The first screen: PSI's row says both figures.
        const row = tokenRow(page, PSI);
        await row.locator('[data-testid="token-name"]', { hasText: "PSI" }).waitFor({ timeout: 60000 });
        await row.locator('[data-testid="token-amount"]').getByText("0.0000", { exact: true }).waitFor({ timeout: T });
        const says = (await row.locator('[data-testid="token-waiting"]').innerText()).replace(/\s+/g, " ").trim();
        if (says !== WAITING_LINE) throw new Error(`the row says "${says}", not "${WAITING_LINE}"`);
        // The row's three figures: yours 0.0000; held for you, the welcome
        // and the fuel together; held by you, nothing.
        const heldForYou = units4((await row.locator('[data-testid="token-held-for-you"]').innerText()).trim());
        if (!(heldForYou > 1000000)) throw new Error(`the row does not show the welcome and the fuel as held for it: ${(await row.innerText()).replace(/\s+/g, " ")}`);
        await row.locator('[data-testid="token-held-by-you"]').getByText("0.0000", { exact: true }).waitFor({ timeout: T });
        const held = [null, amount4(heldForYou - 1000000)];
        // The newest thing that needs a decision is a banner, with its memo.
        await banner(page).getByText("genesis sent you 100.0000 PSI").waitFor({ timeout: T });
        await banner(page).getByText("Welcome").waitFor({ timeout: T });
        const file = await snap(b, "new-account");
        // PSI's own screen: 0.0000, not accepted (the accept step, naming
        // genesis and linking to its terms page), and the payment that
        // waits, to be taken only with the acceptance.
        await tokenRow(page, PSI).click();
        await welcomeWaits(page, { root, psi: PSI });
        // Nothing to send: the Send page says so, and where the rest is.
        await nav(page, "Send");
        await see(page, "You have no tokens to send yet.");
        const hint = (await main(page).locator('[data-testid="send-waiting-to-claim"]').innerText()).replace(/\s+/g, " ").trim();
        if (hint !== `PSI: ${WAITING_LINE}.`) throw new Error(`the Send page says "${hint}"`);
        await nav(page, "Wallet");
        return `fuel at sign-up: ${held[1]} PSI; ${file}; ${await snap(b, "new-account-psi")}`;
    });
    await step("0d", "A and B each accept PSI and claim the welcome payment on PSI's screen (one press: the acceptance and the claim), and choose to take PSI in automatically from now on: each has 100.0000 and nothing waits", null, async () => {
        const out = [];
        for (const p of [a, b]) {
            await tokenRow(p.page, PSI).click();
            out.push(`${p.label}: ${await claimWelcome(p.page, { root, psi: PSI })}`);
            await nav(p.page, "Wallet");
            const row = tokenRow(p.page, PSI);
            await row.locator('[data-testid="token-amount"]').getByText("100.0000", { exact: true }).waitFor({ timeout: T });
            if (await row.locator('[data-testid="token-waiting"]').count()) throw new Error(`${p.label}'s row still says something waits`);
            if (await banner(p.page).count()) throw new Error(`something still waits for ${p.label}`);
        }
        // This script sends hundreds of transactions from each of the two:
        // they are given fuel from the treasury, so that what follows tests
        // the wallet and not what fuel costs. The gift itself is not touched.
        cli.fuel(A);
        cli.fuel(B);
        // And the symbol service, which this script acts as from the
        // command line: a service's own transactions are paid for too.
        cli.fuel("symbol");
        return out.join("; ");
    });
}
if (results.some((r) => !r.ok)) {
    console.log("Nobody can go on without a wallet: stopping.");
    // What the node was asked on the socket and what it answered.
    for (const p of [a, b]) {
        const sock = eventsSocket(p);
        console.log(`     [${p.label}] socket: ${sock ? describeFrames(sock).slice(0, 900) : "none was opened"}`);
        const answer = sock?.frames.find((f) => f.dir === "in" && Buffer.from(f.data)[0] === 3);
        if (answer) console.log(`     [${p.label}] answer: ${Buffer.from(answer.data).subarray(19).toString("utf8").slice(0, 600)}`);
        console.log(`     [${p.label}] relayed: ${JSON.stringify(p.relayed.slice(0, 6))}`);
    }
    for (const l of [...new Set(problems)].slice(0, 20)) console.log("     " + l);
    await browser.close();
    process.exit(1);
}
countLoads(a);
countLoads(b);

const pageOpened = (p) => p.opened.filter((o) => o.main && o.url.includes("x-events."));
await step("4a", "the supervisor's frame, not the page, opens the socket to x-events, signs it in and sends one query, to tokens only; the wallet is not read over HTTP", a, async (page) => {
    await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
    if (pageOpened(a).length) throw new Error("the page itself opened " + pageOpened(a)[0].url);
    const by = a.opened.filter((o) => o.url.includes("x-events."));
    if (!by.length) throw new Error("no socket to x-events was opened");
    const wrong = by.find((o) => o.host !== `supervisor.${root}` || o.url !== `wss://x-events.${root}/subscribe`);
    if (wrong) throw new Error(`a socket to ${wrong.url} was opened by ${wrong.host}`);
    const csp = problems.filter((l) => /Content Security Policy|CSP/i.test(l));
    if (csp.length) throw new Error("CSP violation: " + csp[0]);
    const sock = eventsSocket(a);
    if (!sock) throw new Error("the browser reports no socket to x-events");
    // Nothing on the socket is text, in either direction.
    const text = sock.frames.find((f) => !isBinary(f));
    if (text) throw new Error(`a text frame was ${text.dir === "out" ? "sent" : "received"}: ` + describeFrames(sock));
    const out = sock.frames.filter((f) => f.dir === "out");
    if (out.length !== 2 || !readToken(out[0]))
        throw new Error("the first message is not the token alone: " + describeFrames(sock));
    const q = readQuery(out[1]);
    if (!q || q.service !== TOKENS || q.target !== "/graphql")
        throw new Error("the second message is not one query to tokens: " + describeFrames(sock));
    // The wallet: the first page of each of A's two lists, in one query.
    for (const list of ["mine", "heldByMe"])
        if (!q.body.includes(`${list}(user: "${A}", first: 100)`)) throw new Error(`the query does not ask for A's ${list}: ` + q.body.slice(0, 160));
    if (q.body.includes(readToken(out[0]))) throw new Error("the query carries the token");
    // The node's answer (a packed QueryResult: [u32 14], the size of its
    // fixed part, then sub, block, status and where the body is, 14 bytes
    // from the sub), then the page is told it, with the same block.
    const answer = sock.frames.filter((f) => f.dir === "in").map((f) => Buffer.from(f.data)).find((d) => d[0] === 3);
    if (!answer) throw new Error("the socket was sent no result: " + describeFrames(sock));
    if (answer.readUInt32LE(1) !== 14 || answer.readUInt32LE(5) !== q.sub || answer.readUInt16LE(13) !== 200 || answer.readUInt32LE(15) !== 14)
        throw new Error("the result is not a 200 for the query's number: " + describeFrames(sock));
    const told = a.relayed.filter((r) => r.main);
    const first = told[0];
    if (first?.kind !== "result" || first.status !== 200 || first.block !== answer.readUInt32LE(9))
        throw new Error("the page was not told the result first: " + JSON.stringify(told.slice(0, 3)));
    if (a.walletOverHttp.length) throw new Error("the wallet was also read over HTTP: " + a.walletOverHttp[0]);
    const stranger = a.relayed.find((r) => !r.main || r.origin !== `https://supervisor.${root}`);
    if (stranger) throw new Error("a relayed message reached " + JSON.stringify(stranger));
    const hs = a.handshakes.find((h) => h.url?.includes("x-events."));
    const sent = hs?.sent ?? {};
    const has = (name) => Object.keys(sent).some((k) => k.toLowerCase() === name);
    console.log(`     socket ${sock.url} status ${hs?.status}, opened by ${by.map((o) => o.host).join(", ")}`);
    console.log(`     upgrade request: Cookie ${has("cookie") ? "present" : "(none)"}; Authorization ${has("authorization") ? "present" : "(none)"}`);
    console.log(`     frames: ${describeFrames(sock)}`);
    return `${by.length} socket(s), all from supervisor.${root}; the page opened none`;
});

/**
 * A creates a token on the issuer's page and gives its number. Whoever
 * creates a token is its issuer at once, for good: there is no ownership
 * to accept, and the page must not offer any.
 */
// WHAT A TOKEN IS CALLED: its issuer's name of it (`<issuer>.<name>`), as
// given when this script created it; a token it did not create and knows
// nothing of is "Token #n".
const called = new Map();
const tn = (id) => called.get(Number(id)) ?? `Token #${id}`;
const createToken = async (page, precision, max) => {
    await nav(page, "Issue");
    await see(page, "Create a token");
    const known = new Set(await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token"))));
    // What its issuer calls it: the token is then shown as "<issuer>.<name>".
    const name = `T${String.fromCharCode(65 + called.size)}`;
    await page.fill("#create-name", name.toLowerCase());
    await main(page).locator('[data-testid="create-name-hint"]').getByText(`Your token will be shown as ${A}.${name}.`).waitFor({ timeout: T });
    await page.fill("#create-precision", precision);
    await page.fill("#create-max", max);
    await page.getByRole("button", { name: "Create token" }).click();
    await toast(page, "Token created");
    let id = 0;
    const end = Date.now() + T;
    while (!id) {
        if (Date.now() > end) throw new Error("the new token is not listed");
        const all = await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token")));
        id = Number(all.find((t) => !known.has(t)) ?? 0);
        if (!id) await page.waitForTimeout(250);
    }
    called.set(id, `${A}.${name}`);
    if (await main(page).getByRole("button", { name: "Accept ownership" }).count()) throw new Error("the page offers to accept an ownership: a token's issuer is the account that created it");
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).waitFor({ timeout: T });
    return id;
};
const mint = async (page, id, amount) => {
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill(amount);
    await dialog.getByRole("button", { name: "Mint", exact: true }).click();
    await toast(page, "Minted into your balance");
};

await step("3a.1", "A creates a token with 4 decimal places and is its issuer at once: the token names A as its issuer, and says A cannot see others' balances of it", a, async (page) => {
    await nav(page, "Issue");
    await see(page, "Create a token");
    await snap(a, "issue-empty");
    token = await createToken(page, "4", "1000000");
    const mine = main(page).locator(`[data-testid="owned-token"][data-token="${token}"]`);
    // Created without letting its issuer see all (the switch was left off).
    await mine.locator('[data-testid="not-seen"]').waitFor({ timeout: T });
    await mine.getByText("The issuer cannot see your balance and transfers of this token").first().waitFor({ timeout: T });
    a.loads = 0;
    return `${tn(token)}, issued by ${A}; ${await snap(a, "issue-owned")}`;
});

await step("3a.3", "A mints 1000 and the home screen lists the token with 1,000.0000, without a reload", a, async (page) => {
    await main(page).locator(`[data-testid="owned-token"][data-token="${token}"]`).getByRole("button", { name: "Mint" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill("1000");
    await snap(a, "mint-dialog");
    await dialog.getByRole("button", { name: "Mint", exact: true }).click();
    await toast(page, "Minted into your balance");
    await nav(page, "Wallet");
    await tokenRow(page, token).getByText("1,000.0000", { exact: true }).waitFor({ timeout: T });
    await see(page, tokensText(1));
    await see(page, "Nothing is waiting for you");
    if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
    return await snap(a, "home-minted");
});

await step("4d", "a token without an icon: /icon/<id> is not an image and the fallback is drawn", a, async (page) => {
    const r = await page.evaluate(async (id) => {
        const res = await fetch(`/icon/${id}`);
        return { status: res.status, type: res.headers.get("content-type") ?? "" };
    }, token);
    const fallback = main(page).locator("span[aria-hidden]", { hasText: new RegExp(`^${token}$`) }).first();
    await fallback.waitFor({ timeout: T });
    const imgs = await main(page).locator('img[src^="/icon/"]').count();
    if (imgs) throw new Error("an <img> for a token that has no icon");
    if (r.type.startsWith("image/")) throw new Error(`/icon/${token} is served as ${r.type}`);
    return `GET /icon/${token} -> ${r.status} ${r.type}; the page asks for no icon and draws the numbered disc`;
});

/** Sends from the Send form; afterwards the page is on that token's screen. */
const send = async (p, to, amount, memo, { link } = {}) => {
    const page = p.page;
    if (!link) {
        await nav(page, "Send");
        await see(page, "They may need to accept it");
        // With one token held it is already chosen.
        if (!(await page.locator("#send-token").innerText()).includes(`${tn(token)}`))
            await chooseToken(page, page.locator("#send-token"), token);
        await page.fill("#send-to", to);
        await page.fill("#send-amount", amount);
        await page.fill("#send-memo", memo);
    }
    const pressed = Date.now();
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: T });
    // From the press to the token's screen with its balance: the push waits for its block (gofractally/psibase#2419).
    return Date.now() - pressed;
};

// What the two hold of the first token, in its smallest unit, kept as
// the steps go; and the same as the wallet writes it.
const bal = { a: 10000000, b: 0 };
const amount = (units) => {
    const text = String(units).padStart(5, "0");
    return `${text.slice(0, -4).replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${text.slice(-4)}`;
};

await step("3b.1", "A sends 25.5 to B with a memo; A is taken to the token, where it shows as sent and waiting, with its memo", a, async (page) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    // The form opens on the first token A holds, which on a network with
    // a token of its own is that one.
    if (!(await page.locator("#send-token").innerText()).includes(`${tn(token)}`))
        await chooseToken(page, page.locator("#send-token"), token);
    await page.fill("#send-to", B);
    await page.fill("#send-amount", "25.5");
    await page.fill("#send-memo", "lunch on friday");
    await snap(a, "send-form");
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    bal.a -= 255000;
    // Under HELD BY YOU FOR OTHERS: B, what A said it is for and that it
    // waits, the amount, and the way to take it back.
    const sent = heldBy(main(page), B, { what: "waiting" });
    await sent.locator('[data-testid="row-party"]').getByText(B, { exact: true }).waitFor({ timeout: T });
    await sent.locator('[data-testid="row-name"]').getByText("lunch on friday · waiting", { exact: true }).waitFor({ timeout: T });
    await rowFigureIs(sent, "25.5000");
    await rowButton(sent, "Take back").waitFor({ timeout: T });
    // What the sender said it is for is there whole, with the row's terms.
    await openRow(sent);
    await sent.locator('[data-testid="waiting-memo"]').getByText("lunch on friday").waitFor({ timeout: T });
    await balanceIs(page, amount(bal.a));
    return await snap(a, "token-awaiting");
});

await liveStep("3b.2", "B, with the wallet open and no reload, is told on the home screen: a banner with who, how much and the memo, and the token on the list with what waits", b, async (page, { reloaded } = {}) => {
    await banner(page).getByText(`${A} sent you 25.5000 ${tn(token)}`).waitFor({ timeout: T });
    await banner(page).getByText("lunch on friday").waitFor({ timeout: T });
    await banner(page).getByText("Tap to accept or decline").waitFor({ timeout: T });
    // B holds none of it yet: the token is on the list all the same.
    await rowFigure(page, token, "held-for-you").getByText("25.5000", { exact: true }).waitFor({ timeout: T });
    await tokenRow(page, token).locator('[data-testid="token-waiting"]').getByText(`25.5000 waiting from @${A}: accept ${tn(token)}'s terms to claim it`).waitFor({ timeout: T });
    await see(page, "1 transfer waiting for you");
    if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    console.log(`     B's socket: ${describeFrames(eventsSocket(b)).slice(-300)}`);
    return await snap(b, "home-banner");
});

await step("3d.1", "B's Activity shows what is waiting pinned above the list", b, async (page) => {
    await nav(page, "Activity");
    await card(page, "History").waitFor({ timeout: T });
    const waiting = card(page, "Waiting for you");
    await waiting.getByText("25.5000").waitFor({ timeout: T });
    await card(page, "History").getByText("lunch on friday").waitFor({ timeout: T });
    const [top, list] = await Promise.all([waiting.boundingBox(), card(page, "History").boundingBox()]);
    if (!(top.y < list.y)) throw new Error("the waiting transfers are not above the history");
    const file = await snap(b, "activity-pinned");
    await nav(page, "Wallet");
    return file;
});

/**
 * The question asked right after a token is accepted for the first time:
 * in the page, where the transfer stood, and not in a corner of it.
 */
const offer = (page, id = token) => main(page).locator(`[data-testid="always-accept-offer"][data-token="${id}"]`);
/** The step before a token can be held: who issues it, the issuer's rights, the way to accept it. */
const acceptPanel = (page, id) => main(page).locator(`[data-testid="accept-token"][data-token="${id}"]`);
/** One right of the issuer on that panel: held or given up, and in these words. */
const right = async (panel, key, held, text) => {
    const line = panel.locator(`[data-testid="issuer-right-${key}"]`);
    await line.getByText(text).waitFor({ timeout: T });
    if ((await line.getAttribute("data-held")) !== String(held)) throw new Error(`the issuer's right "${key}" is marked ${held ? "given up" : "held"}, and should be ${held ? "held" : "given up"}`);
};
const cornerOffers = (page) => page.locator("[data-sonner-toast]").filter({ hasText: "Always accept" }).count();
await step("3b.2", "B taps the banner, which opens the token: B has not accepted it, and before anything can be claimed the page names the issuer, says each right the issuer holds, and links to the issuer's own site", b, async (page) => {
    await banner(page).click();
    const panel = acceptPanel(page, token);
    await panel.waitFor({ timeout: T });
    if ((await panel.getAttribute("data-refused")) !== "false") throw new Error("the panel says the issuer rejected B");
    if ((await panel.locator('[data-testid="token-issuer"]').innerText()).trim() !== A) throw new Error("the panel does not name A as the issuer");
    // The four rights, each said as held or given up: A gave none up, and
    // did not create the token to see its holders.
    await right(panel, "take", true, "The issuer can take funds from any address of this token");
    await right(panel, "freeze", true, "The issuer can freeze any address of this token");
    // A token made with nothing its issuer's contract may run: open to
    // all for good, and said so; the issuer can still cancel it.
    await right(panel, "holders", false, "The issuer has no say over who may hold it, for good");
    await right(panel, "proxies", false, "The network's own rules run this token, for good");
    await right(panel, "cancel", true, "The issuer can cancel this token; balances are then gone.");
    await right(panel, "sees", false, "The issuer cannot see your balance and transfers of this token");
    // The link to the token's terms on its issuer's site: a link, on this
    // network and this port, that opens elsewhere. Nothing of that site is
    // in the page.
    const link = panel.locator('[data-testid="issuer-terms-link"]');
    const href = await link.getAttribute("href");
    // The token's terms address on its issuer's host (TERMS-PAGE.md): the token has no symbol, so by its number.
    const termsOf = Number(await panel.getAttribute("data-token"));
    if (href !== `https://${A}.${root}/token/${termsOf}/terms`) throw new Error(`the link to the token's terms is ${href}`);
    if ((await link.getAttribute("target")) !== "_blank") throw new Error("the issuer's site would replace the wallet");
    if (await panel.locator("iframe, embed, object").count()) throw new Error("the panel embeds the issuer's page");
    await panel.getByRole("button", { name: "Accept this token", exact: true }).waitFor({ timeout: T });
    return `${href}; ${await snap(b, "accept-token")}`;
});
await step("3b.3", "B takes the payment there, which accepts the token and claims it in one go; the balance shows 25.5000, no reload; the panel is gone; B is asked whether to always accept this token, or just this once", b, async (page) => {
    // Under HELD FOR YOU, with A as its trustee.
    const waiting = heldFor(main(page), A, { what: "waiting" });
    await rowFigureIs(waiting, "25.5000");
    // Taking a first payment accepts the token: the row's button says so,
    // and there is no plain Claim.
    const accept = `Accept ${tn(token)}'s terms to claim`;
    await rowButton(waiting, accept).waitFor({ timeout: T });
    if (await rowButton(waiting, "Claim").count()) throw new Error("a payment of a token B has not accepted is offered with a plain Claim");
    await snap(b, "token-waiting");
    // Its form says that this accepts the token, and whose terms those are.
    await act(page, waiting, accept, { submit: "Accept token and claim", says: [`You have not accepted ${tn(token)}`, `its issuer, @${A}`] });
    await toast(page, "It is in your balance");
    await acceptPanel(page, token).waitFor({ state: "detached", timeout: T });
    bal.b += 255000;
    await balanceIs(page, amount(bal.b));
    await noRows(waitingRows(page));
    await offer(page).getByText(`Accepted. Always accept ${tn(token)} from now on?`).waitFor({ timeout: T });
    // Both answers are there, in plain words.
    await offer(page).getByRole("button", { name: `Always accept ${tn(token)}` }).waitFor({ timeout: T });
    await offer(page).getByRole("button", { name: "Just this once" }).waitFor({ timeout: T });
    if (await cornerOffers(page)) throw new Error("the question is asked in a corner of the page");
    if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    return await snap(b, "token-accepted");
});

await liveStep("3b.4", "what A sent no longer shows as waiting on A's open page, no reload", a, async (page, { reloaded } = {}) => {
    await noRows(sentRows(page));
    await balanceIs(page, amount(bal.a));
    if (!reloaded && a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
    return await snap(a, "token-after-accept");
});

await step("3c.1", "B answers always accept, for THIS token; the switch under the token's details follows the event; there is no switch for all tokens", b, async (page) => {
    await offer(page).getByRole("button", { name: `Always accept ${tn(token)}` }).click();
    await toast(page, `${tn(token)} is accepted automatically from now on`);
    await offer(page).waitFor({ state: "detached", timeout: T });
    await openDetails(page);
    await see(page, "Take payments of this token in automatically");
    await page.locator('#token-auto-accept[aria-checked="true"]').waitFor({ timeout: T });
    await page.locator('#token-reject[aria-checked="false"]').waitFor({ timeout: T });
    const file = await snap(b, "token-details");
    await nav(page, "Settings");
    await main(page).locator('[data-testid="automatic-tokens"]').getByRole("link", { name: `${tn(token)}`, exact: true }).waitFor({ timeout: T });
    if (await page.locator("#auto-accept").count()) throw new Error("Settings has a switch for accepting everything");
    const switches = await main(page).getByRole("switch").count();
    if (switches) throw new Error(`Settings shows ${switches} switch(es)`);
    await nav(page, "Wallet");
    if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    return file;
});

await step("3c.2a", "A sends 10 again", a, async (page) => {
    const sent = await send(a, B, "10", "second one");
    bal.a -= 100000;
    const before = Date.now();
    await balanceIs(page, amount(bal.a));
    return `from the press to "Sent" and the token's screen ${sent} ms; the new balance was shown ${Date.now() - before} ms after that`;
});
await liveStep("3c.2", "it lands directly in B's balance, live, on the home screen; nothing waits and nothing asks", b, async (page, { reloaded } = {}) => {
    if (!reloaded) bal.b += 100000;
    await tokenRow(page, token).getByText(amount(bal.b), { exact: true }).waitFor({ timeout: T });
    if (await banner(page).count()) throw new Error("it waited instead of arriving");
    if (await card(a.page, "Awaiting acceptance").count()) throw new Error("A shows it as waiting");
    if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    return await snap(b, "home-direct");
});

await step("3d.2", "B's Activity lists the transfers with their memos, newest first, under the day", b, async (page) => {
    await nav(page, "Activity");
    const list = card(page, "History");
    await list.getByText("second one").waitFor({ timeout: T });
    await list.getByText("lunch on friday").first().waitFor({ timeout: T });
    await list.getByText("Today", { exact: true }).waitFor({ timeout: T });
    const rows = await list.locator("li").allInnerTexts();
    if (rows.length < 3) throw new Error(`only ${rows.length} entries`);
    if (!rows[0].includes("second one")) throw new Error("the newest entry is not first: " + rows[0].replace(/\s+/g, " "));
    if (rows.some((r) => r.includes("Time not known"))) throw new Error("an entry has no time");
    return `${rows.length} entries; first: ${rows[0].replace(/\s+/g, " ")}; ${await snap(b, "activity")}`;
});

if (HISTORY_N > 0) {
    await step("3d.3", `A makes ${HISTORY_N} more transfers to B`, a, async () => {
        for (let i = 1; i <= HISTORY_N; i++) await send(a, B, "0.01", `n${i}`);
        bal.a -= HISTORY_N * 100;
        bal.b += HISTORY_N * 100;
    });
    await liveStep("3d.4", "B's Activity, open all the while, has the newest of them without a reload", b, async (page, { reloaded } = {}) => {
        if (reloaded) await nav(page, "Activity");
        await card(page, "History").getByText(`n${HISTORY_N}`, { exact: true }).waitFor({ timeout: T });
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    });
    await step("3d.5", "Activity read afresh shows one page of 25 and Load more brings the older entries; the token's own screen lists the same", b, async (page) => {
        // A list that was open while the entries came in already holds
        // them all; one read afresh shows a page at a time.
        await page.reload();
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
        b.loads = 0;
        await nav(page, "Activity");
        const list = card(page, "History");
        const more = main(page).getByRole("button", { name: "Load more" });
        await more.waitFor({ timeout: T });
        const before = await list.locator("li").count();
        if (before !== 25) throw new Error(`the first page has ${before} entries, not 25`);
        if (await list.getByText("lunch on friday").count()) throw new Error("the oldest entry is on the first page");
        await more.click();
        await list.getByText("lunch on friday").first().waitFor({ timeout: T });
        const after = await list.locator("li").count();
        // 2 for the first transfer (sent, accepted), 1 for the second, and the
        // rest. On a network that bills, four before them: the welcome
        // payment a new account is sent (which waits) and B's claim of it
        // (step 0d), its fuel, and the fuel this script added. (What the
        // fuel paid for is not listed. NOT RUN since the welcome payment
        // waits: on the run before, this count was already off.)
        const expected = HISTORY_N + 3 + (PSI ? 4 : 0);
        if (after !== expected) throw new Error(`${after} entries after Load more, expected ${expected}`);
        if (await more.count()) throw new Error("Load more is still offered at the end");
        const texts = await list.locator('li [data-testid="memo"]').allInnerTexts();
        if (new Set(texts.filter((t) => /^n\d+$/.test(t))).size !== HISTORY_N) throw new Error("an entry is missing or shown twice");
        const file = await snap(b, "activity-paged");
        // The token's screen has this token's history, by the same pages.
        await openToken(page, token);
        const own = card(page, "History");
        await own.locator("li").nth(24).waitFor({ timeout: T });
        if ((await own.locator("li").count()) !== 25) throw new Error("the token's history does not start with a page of 25");
        await nav(page, "Wallet");
        return `${before} entries, then ${after}; ${file}`;
    });
}

// A sender may ask for an acknowledgement: then it waits even for an
// account that accepts the token automatically.
await step("3c.4a", "A sends 1 and asks B to accept it first", a, async (page) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    if (!(await page.locator("#send-token").innerText()).includes(`${tn(token)}`))
        await chooseToken(page, page.locator("#send-token"), token);
    await page.fill("#send-to", B);
    await page.fill("#send-amount", "1");
    await page.fill("#send-memo", "sign for this");
    const sw = page.locator("#send-require-ack");
    if ((await sw.getAttribute("aria-checked")) !== "false") throw new Error("waiting for acceptance is on before it was asked for");
    await sw.click();
    await snap(a, "send-require-ack");
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    bal.a -= 10000;
    await heldBy(main(page), B, { what: "waiting" }).first().waitFor({ timeout: T });
    await balanceIs(page, amount(bal.a));
    a.loads = 0;
});
await nav(b.page, "Wallet");
await liveStep("3c.4", "it waits for B though B accepts this token automatically; accepting it is not agreeing again; B accepts", b, async (page, { reloaded } = {}) => {
    await banner(page).getByText(`${A} sent you 1.0000 ${tn(token)}`).waitFor({ timeout: T });
    await rowFigure(page, token, "held-for-you").getByText("1.0000", { exact: true }).waitFor({ timeout: T });
    // (Accepted: no line says its terms are still to be accepted.)
    if (await tokenRow(page, token).locator('[data-testid="token-waiting"]').count()) throw new Error("the row says B has still to accept the token's terms");
    if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    await banner(page).click();
    const waiting = heldFor(main(page), A, { what: "waiting" });
    await rowFigureIs(waiting, "1.0000");
    await waiting.locator('[data-testid="row-name"]').getByText("sign for this · waiting", { exact: true }).waitFor({ timeout: T });
    if (await waiting.getByRole("button", { name: /terms to claim/ }).count()) throw new Error("B is asked to accept the terms of a token B has accepted");
    if (await main(page).locator('[data-testid="waiting-to-claim"]').count()) throw new Error("the screen says the token's terms are still to be accepted");
    if (await acceptPanel(page, token).count()) throw new Error("B is shown the step of accepting a token B has accepted");
    const file = await snap(b, "waits-for-ack");
    await act(page, waiting, "Claim", { submit: "Claim" });
    await toast(page, "It is in your balance");
    bal.b += 10000;
    await balanceIs(page, amount(bal.b));
    await noRows(waitingRows(page));
    // Nothing is asked this time: there is nothing left to choose.
    if ((await offer(page).count()) || (await cornerOffers(page))) throw new Error("B is asked to always accept a token B already always accepts");
    await nav(page, "Wallet");
    return file;
});

// Accepting one token automatically says nothing about another.
let other = 0;
const sendOther = async (page, memo) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    await chooseToken(page, page.locator("#send-token"), other);
    await page.fill("#send-to", B);
    await page.fill("#send-amount", "3");
    await page.fill("#send-memo", memo);
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
};
await step("3c.3a", "A creates and mints a second token and sends B 3 of it", a, async (page) => {
    other = await createToken(page, "0", "1000");
    await mint(page, other, "100");
    await sendOther(page, "another token");
    await toast(page, "Sent");
    await heldBy(main(page), B, { what: "waiting" }).first().waitFor({ timeout: T });
    a.loads = 0;
    return `${tn(other)}`;
});
await liveStep("3c.3", "the transfer of the DIFFERENT token waits for B, live: it is on B's list with nothing in its balance; B has not accepted that token, so B has no setting for it yet; B accepts the token by itself (no payment), then refuses it, which leaves what waits alone, and declines it; then it is off the list", b, async (page, { reloaded } = {}) => {
    const row = tokenRow(page, other);
    await rowFigure(page, other, "held-for-you").getByText("3", { exact: true }).waitFor({ timeout: T });
    if ((await row.locator('[data-testid="token-amount"]').innerText()).trim() !== "0") throw new Error("the other token went straight into B's balance");
    await see(page, tokensText(2));
    if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
    const file = await snap(b, "other-token-waits");
    await row.click();
    await rowFigureIs(heldFor(main(page), A, { what: "waiting" }), "3");
    await openDetails(page);
    await page.locator('#token-auto-accept[aria-checked="false"]').waitFor({ timeout: T });
    await page.locator('#token-reject[aria-checked="false"]').waitFor({ timeout: T });
    // Not accepted: neither choice can be made yet, and the page says why.
    await main(page).locator('[data-testid="settings-need-acceptance"]').waitFor({ timeout: T });
    if (!(await page.locator("#token-reject").isDisabled()) || !(await page.locator("#token-auto-accept").isDisabled())) throw new Error("a token B has not accepted has its two switches enabled");
    // B accepts the token itself, from the panel: nothing is claimed.
    await acceptPanel(page, other).getByRole("button", { name: "Accept this token", exact: true }).click();
    await toast(page, `You accepted ${tn(other)}`);
    await acceptPanel(page, other).waitFor({ state: "detached", timeout: T });
    await main(page).locator('[data-testid="settings-need-acceptance"]').waitFor({ state: "detached", timeout: T });
    // Accepted now: the payment still waits, and its button is a plain Claim.
    await rowFigureIs(heldFor(main(page), A, { what: "waiting" }), "3");
    await rowButton(heldFor(main(page), A, { what: "waiting" }), "Claim").waitFor({ timeout: T });
    await balanceIs(page, "0");
    await page.locator("#token-reject").click();
    await page.locator('#token-reject[aria-checked="true"]').waitFor({ timeout: T });
    await see(page, `Nobody can send you ${tn(other)}.`);
    await snap(b, "token-refused");
    // What already waits is not touched by refusing the token.
    await act(page, heldFor(main(page), A, { what: "waiting" }), "Send back", { submit: "Send back", says: [`It goes back into @${A}'s balance`] });
    await toast(page, "Sent back");
    await noRows(waitingRows(page));
    await nav(page, "Settings");
    await main(page).locator('[data-testid="rejected-tokens"]').getByRole("link", { name: `${tn(other)}`, exact: true }).waitFor({ timeout: T });
    await nav(page, "Wallet");
    // A token B refuses, has none of, and of which nothing waits is not one of B's tokens.
    await see(page, tokensText(1));
    if (await tokenRow(page, other).count()) throw new Error("a token B refuses is listed among B's tokens");
    return file;
});
await liveStep("3c.3b", "what B declined is back in A's balance, live", a, async (page, { reloaded } = {}) => {
    await noRows(sentRows(page));
    await balanceIs(page, "100");
    if (!reloaded && a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
});
await step("3c.3c", "A cannot send B the token B refuses: it fails, and nothing waits", a, async (page) => {
    await sendOther(page, "once more");
    const failed = page.locator("[data-sonner-toast]").filter({ hasText: "Could not send" }).first();
    await failed.waitFor({ timeout: T });
    const said = (await failed.innerText()).replace(/\s+/g, " ");
    await openToken(page, other);
    await page.waitForTimeout(1500);
    if (await sentRows(page).count()) throw new Error("it waits for B all the same");
    await balanceIs(page, "100");
    return said;
});

let link = "";
await step("3e.1", "B builds a request link on Request", b, async (page) => {
    await nav(page, "Request");
    await see(page, "Make a link that opens the payer's wallet");
    await chooseToken(page, page.locator("#request-token"), token);
    await page.fill("#request-amount", "3.25");
    await page.fill("#request-memo", "for the tickets");
    link = await page.locator("#request-link").inputValue();
    const u = new URL(link);
    if (u.origin !== APP || u.pathname !== "/send") throw new Error("not a link to this wallet's send page: " + link);
    const file = await snap(b, "request");
    // Receive is the account's name, to give to a sender.
    await nav(page, "Receive");
    if ((await main(page).locator('[data-testid="my-account"]').innerText()).trim() !== B) throw new Error("Receive does not show the account's name");
    return `${link}; ${file}`;
});

await step("3e.2", "A opens the link, the Send form is filled in, and A sends it", a, async (page) => {
    await page.goto(link);
    await see(page, "This is a payment request", 60000);
    const got = {
        to: await page.locator("#send-to").inputValue(),
        amount: await page.locator("#send-amount").inputValue(),
        memo: await page.locator("#send-memo").inputValue(),
        token: (await page.locator("#send-token").innerText()).replace(/\s+/g, " "),
    };
    if (got.to !== B || got.amount !== "3.2500" || got.memo !== "for the tickets" || !got.token.includes(`${tn(token)}`))
        throw new Error("the form holds " + JSON.stringify(got));
    const file = await snap(a, "send-from-link");
    await send(a, B, "", "", { link: true });
    bal.a -= 32500;
    await balanceIs(page, amount(bal.a));
    a.loads = 0;
    return file;
});

await nav(b.page, "Wallet");
await liveStep("3e.3", "what A paid from the link arrives in B's balance, live", b, async (page, { reloaded } = {}) => {
    if (!reloaded) bal.b += 32500;
    await tokenRow(page, token).getByText(amount(bal.b), { exact: true }).waitFor({ timeout: T });
    if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
});

await step("3f.1", "the wallet has four places and none of them is for holding tokens for others; a token's screen has its three groups (yours, held for you, held by you for others), and a group that holds nothing is one line, not an empty table", b, async (page) => {
    for (const p of [a, b]) {
        const links = p.page.locator('[data-testid="tabbar"]').getByRole("link");
        const names = (await links.allInnerTexts()).map((t) => t.trim());
        if (names.join(", ") !== "Wallet, Activity, Issue, Settings") throw new Error(`${p.label}: the tabs are ${names.join(", ")}`);
    }
    await nav(page, "Wallet");
    // (The network's token, where there is one, says what fuel is held.)
    // The row's three figures: nothing is held for B, and B holds nothing for others.
    await rowFigure(page, token, "held-for-you").getByText("0.0000", { exact: true }).waitFor({ timeout: T });
    await rowFigure(page, token, "held-by-you").getByText("0.0000", { exact: true }).waitFor({ timeout: T });
    await openToken(page, token);
    // The token's screen has its three groups, each saying the user's
    // part in it; the two that hold nothing are one line each, no table.
    const groupsOf = main(page).locator('[data-testid="group"]');
    const headings = (await groupsOf.locator('[data-testid="group-heading"]').allInnerTexts()).map((t) => t.trim().toUpperCase());
    if (headings.join(" | ") !== "YOURS | HELD FOR YOU | HELD BY YOU FOR OTHERS") throw new Error(`the token's groups are ${headings.join(" | ")}`);
    const roles = (await groupsOf.locator('[data-testid="group-role"]').allInnerTexts()).map((t) => t.trim());
    if (roles.join(" | ") !== "(yours, kept by someone else) | (theirs, kept by you)") throw new Error(`the groups say the user's part as ${roles.join(" | ")}`);
    await main(page).locator('[data-testid="none-held-for-me"]').getByText("Nothing is held for you", { exact: true }).waitFor({ timeout: T });
    await main(page).locator('[data-testid="none-held-for-others"]').getByText("You hold nothing for others", { exact: true }).waitFor({ timeout: T });
    if (await main(page).locator('[data-testid="address-row"], [data-testid="group-columns"]').count()) throw new Error("a group that holds nothing is drawn as a table");
    await nav(page, "Wallet");
});

await step("3h.1", "one page for a desk and for a phone: wide, the four places are along the top and the token list stays beside whatever is open, with the open token marked; narrow, they are along the bottom and each screen has the window to itself; changing the width reloads nothing", b, async (page) => {
    const loads = b.loads;
    const bar = page.locator('[data-testid="tabbar"]');
    const beside = page.locator('main aside[data-testid="your-tokens"]');
    const fits = async (what) => {
        const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
        if (over > 0) throw new Error(`${what}: the page is ${over}px wider than the window`);
    };
    const wide = async () => {
        await page.setViewportSize(DESK);
        await page.locator('header [data-testid="tabbar"]').waitFor({ timeout: T });
        if ((await bar.count()) !== 1) throw new Error("wide: the places are shown twice");
        // The list is beside every place.
        for (const place of ["Activity", "Issue", "Settings", "Wallet"]) {
            await nav(page, place);
            await beside.locator(`[data-testid="token-row"][data-token="${token}"]`).waitFor({ timeout: T });
            await fits(`wide, ${place}`);
        }
        // On Wallet a token is open beside the list: the first, marked.
        await beside.locator('[data-testid="token-row"]').first().and(page.locator('[aria-current="true"]')).waitFor({ timeout: T });
        await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: T });
        // Choosing a row opens that token beside the list, and marks it only.
        await tokenRow(page, token).click();
        await page.waitForURL(`${APP}/token/${token}`, { timeout: T });
        await beside.locator(`[data-testid="token-row"][data-token="${token}"][aria-current="true"]`).waitFor({ timeout: T });
        if ((await beside.locator('[aria-current="true"]').count()) !== 1) throw new Error("wide: more than one token is marked as open");
        if (await main(page).getByRole("link", { name: "Wallet", exact: true }).count()) throw new Error("wide: a token's screen has a link back to a list that is beside it");
        // Under the token's head, its figures: how what B is sent arrives
        // (B accepts this token automatically), and nothing said to be
        // waiting or held while nothing is.
        // Under YOURS: how what B is sent arrives (B accepts this token
        // automatically); the other two groups say they hold nothing.
        const figures = main(page).locator('[data-testid="own-balance"]');
        await figures.locator('[data-testid="mark"]').getByText("What others send lands").waitFor({ timeout: T });
        await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
        await main(page).locator('[data-testid="none-held-for-others"]').waitFor({ timeout: T });
        // Its "Change" opens where that is changed.
        await figures.getByRole("button", { name: "Change" }).click();
        await page.locator('#token-auto-accept[aria-checked="true"]').waitFor({ timeout: T });
        // The list beside it shows the token's three figures.
        for (const which of ["amount", "held-for-you", "held-by-you"]) await beside.locator(`[data-testid="token-row"][data-token="${token}"] [data-testid="token-${which}"]`).waitFor({ timeout: T });
        // Under the list, the way to the tokens the account issues.
        await beside.locator('[data-testid="issued-tokens"]').getByRole("link", { name: "Create a token" }).waitFor({ timeout: T });
    };
    const narrow = async () => {
        await page.setViewportSize(PHONE);
        await page.locator('header [data-testid="tabbar"]').waitFor({ state: "detached", timeout: T });
        await bar.waitFor({ timeout: T });
        if ((await bar.count()) !== 1) throw new Error("narrow: the places are shown twice");
        if (await page.locator("aside").count()) throw new Error("narrow: the list is beside the screen");
        if (await page.locator('[data-testid="issued-tokens"]').count()) throw new Error("narrow: parts of the wide layout are on the page");
        // A token's screen has the window to itself, with a way back.
        await openToken(page, token);
        if (await main(page).locator('[data-testid="token-row"]').count()) throw new Error("narrow: the list is on a token's screen");
        await fits("narrow, a token");
        await main(page).getByRole("link", { name: "Wallet", exact: true }).click();
        await card(page, "Your tokens").locator(`[data-testid="token-row"][data-token="${token}"]`).waitFor({ timeout: T });
        await fits("narrow, the list");
    };
    await wide();
    const file = await snap(b, "desk");
    await narrow();
    const phone = await snap(b, "phone");
    await page.setViewportSize(VIEW);
    await nav(page, "Wallet");
    if (b.loads !== loads) throw new Error(`the page was loaded again ${b.loads - loads} time(s)`);
    return `${file}, ${phone}`;
});

// An account's own balance, and what one account holds for another, as
// the service's actions name them.
const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
const escrow = (trustee, beneficiary, kind) => ({ trustee, beneficiary, kind, tag: "" });
const SAVINGS = 16;
const LOCKED = 17;
// An escrow's terms (tokens_core::terms): who may take funds out, whether
// somebody other than its two accounts may deposit, whether it stays when
// empty, and whether it leaves only whole.
const TRUSTEE_WITHDRAWS = 1, BENEFICIARY_WITHDRAWS = 2, ANYONE_DEPOSITS = 4, KEEP_ZERO = 32, ALL_OR_NOTHING = 64;
const ORDER_PJSON = "c0006f72646572276974656d73b501020303006e6f74659074776f206f66206561636879f88e0005060511040300";

// A trustee is a service. Here it is an account nobody signs for, which
// the command-line client acts as: it is sent tokens by A and holds some
// of them for B, in one escrow B may take from and in one B may not.
const custodian = `tkc${rand()}`;
const pushed = (actions, service, method) => cli.pushed(actions, service, method);
const cliAccount = (name) => cli.account(name);
{
    const asCustodian = (method, data) => cli.push([{ sender: custodian, service: "tokens", method, data }]);
    // Every movement the custodian makes carries an order as `data`: the
    // canonical pjson of {"order":7,"items":[1,2,3],"note":"two of each"}
    // (the token service's chain test holds these bytes to what psio's
    // encoder writes). No page sends data, so this is where a transfer
    // with some goes through the node, the event and the live view.
    const move = (from, to, units, memo = "") =>
        asCustodian("transfer", { token_id: token, from, to, amount: { value: units }, memo, data: ORDER_PJSON, flags: 0, terms: 0 });
    /** What the custodian holds for B on the token's screen: rows under HELD FOR YOU (`tag`: which of several). */
    const held = (page, more = {}) => heldFor(main(page), custodian, { what: "holding", ...more });
    await step("3f.2", `a custodian, ${custodian}, accepts the token (it holds none for anybody before that), says deposits land, and is sent 11 by A, which lands`, a, async (page) => {
        cliAccount(custodian);
        // Accepting the token is an act of its own, and comes first: an
        // account that has not accepted it has no setting for it.
        asCustodian("accept", { token_id: token });
        asCustodian("setState", { token_id: token, state: 1 });
        // What it will hold for B below: 5, then 3 and 1, then 2.
        await send(a, custodian, "11", "deposit");
        bal.a -= 110000;
        await balanceIs(page, amount(bal.a));
        if (await sentRows(page).count()) throw new Error("it waits though the custodian accepts the token");
    });
    await liveStep("3f.3", "the custodian holds 5 for B: B's open home screen shows it on the token's row, and B's balance does not move; the token's screen says who holds it and offers Withdraw", b, async (page, { reloaded } = {}) => {
        if (!reloaded) move(own(custodian), escrow(custodian, B, SAVINGS), 50000, "savings");
        else await nav(page, "Wallet");
        const row = tokenRow(page, token);
        await rowFigure(page, token, "held-for-you").getByText("5.0000", { exact: true }).waitFor({ timeout: T });
        await row.locator('[data-testid="token-amount"]').getByText(amount(bal.b), { exact: true }).waitFor({ timeout: T });
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const file = await snap(b, "home-held");
        await row.click();
        // Under HELD FOR YOU: the custodian is its trustee; B may take it back.
        await held(page).locator('[data-testid="row-party"]').getByText(custodian, { exact: true }).waitFor({ timeout: T });
        await rowFigureIs(held(page), "5.0000");
        await rowButton(held(page), "Withdraw").waitFor({ timeout: T });
        await card(page, "History").getByText(`${custodian} now holds 5.0000 for you`).waitFor({ timeout: T });
        await snap(b, "token-held");
        return file;
    });
    await step("3f.4", "B withdraws it: it is in B's balance, nothing is held any more, and the history says where it came from", b, async (page) => {
        // (All of it, at once: the row's own button asks nothing.)
        await rowButton(held(page), "Withdraw").click();
        await toast(page, "It is in your balance");
        bal.b += 50000;
        await balanceIs(page, amount(bal.b));
        await noRows(holdingRows(page));
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const entry = card(page, "History").locator("li", { hasText: `From what ${custodian} held for you` }).first();
        await entry.waitFor({ timeout: T });
        const text = (await entry.innerText()).replace(/\s+/g, " ");
        if (!text.includes("+")) throw new Error("the withdrawal is not shown as coming in: " + text);
        return text;
    });
    // Two holdings between the same two accounts, of one type, are told
    // apart by a tag: B takes the one B presses, and the other stays.
    const TAG = "000000000000000000000000000000a1";
    await liveStep("3f.4b", "the custodian holds 3 for B without a tag and 1 with one; B withdraws the tagged one, and exactly that one goes", b, async (page, { reloaded } = {}) => {
        if (!reloaded) {
            move(own(custodian), escrow(custodian, B, SAVINGS), 30000);
            move(own(custodian), { ...escrow(custodian, B, SAVINGS), tag: TAG }, 10000);
        }
        await rowFigureIs(held(page, { tag: "" }), "3.0000");
        const tagged = held(page, { tag: TAG });
        await rowFigureIs(tagged, "1.0000");
        if ((await held(page).count()) !== 2) throw new Error(`${await held(page).count()} holdings are shown for B, not 2`);
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const file = await snap(b, "held-two-of-a-kind");
        await rowButton(tagged, "Withdraw").click();
        await toast(page, "It is in your balance");
        bal.b += 10000;
        await balanceIs(page, amount(bal.b));
        await tagged.waitFor({ state: "detached", timeout: T });
        await rowFigureIs(held(page, { tag: "" }), "3.0000");
        // And the other, which has no tag.
        await rowButton(held(page, { tag: "" }), "Withdraw").click();
        bal.b += 30000;
        await balanceIs(page, amount(bal.b));
        await noRows(holdingRows(page));
        return file;
    });
    await liveStep("3f.5", "the custodian holds 2 more that B may not take (as fuel is): it is shown with no button", b, async (page, { reloaded } = {}) => {
        if (!reloaded) {
            asCustodian("setOffer", { token_id: token, kind: LOCKED, terms: TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS });
            move(own(custodian), escrow(custodian, B, LOCKED), 20000, "locked");
        }
        await rowFigureIs(held(page), "2.0000");
        // Where an action would stand, the words for who may move it.
        await held(page).locator('[data-testid="row-note"]').getByText(`only @${custodian} moves it`).waitFor({ timeout: T });
        if (await held(page).getByRole("button", { name: /Withdraw|Take back|Claim/ }).count()) throw new Error("there is a button for what B may not take");
        // Memo and data are in no row: the transfer that opened the escrow
        // carries them in its history event, which the service gives B, the
        // bytes as they were sent, by the escrow's address.
        const kept = await askService(`{ history(user: "${B}", tokenId: ${token}, trustee: "${custodian}", kind: ${LOCKED}, tag: "") { edges { node { toKind data } } } }`, await b.context.cookies(`${APP}/`));
        if (!kept.body.toLowerCase().includes(`"data":"${ORDER_PJSON}"`)) throw new Error("the history of the escrow does not have the data its opening transfer carried: " + kept.body.slice(0, 300));
        await balanceIs(page, amount(bal.b));
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        return await snap(b, "held-locked");
    });
    await liveStep("3f.6", "the custodian pays 1.5 of it out to B, in part, and takes the rest back: B's balance rises by 1.5 and nothing is held", b, async (page, { reloaded } = {}) => {
        if (!reloaded) {
            move(escrow(custodian, B, LOCKED), own(B), 15000, "payout");
            bal.b += 15000;
            move(escrow(custodian, B, LOCKED), own(custodian), 5000);
        }
        await balanceIs(page, amount(bal.b));
        await noRows(holdingRows(page));
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        // The record says where it went, not who moved it.
        await card(page, "History").getByText(`0.5000 that ${custodian} held for you went to ${custodian}'s own balance`).waitFor({ timeout: T });
        await nav(page, "Wallet");
    });

    // A token with a symbol is called by it, everywhere, and a symbol is
    // taken wherever a token's number is. The symbol service gives an
    // issuer a symbol (what it otherwise sells), and the issuer puts it
    // on a token it made.
    const issuer = `tki${rand()}`;
    const symbol = `q${rand()}`;
    const NAME = symbol.toUpperCase();
    let sym = 0;
    await step("3s.1", `an issuer, ${issuer}, makes a token, puts the symbol ${symbol} on it and sends B 4.00`, b, async () => {
        cliAccount(issuer);
        const as = (service, method, data) => ({ sender: issuer, service, method, data });
        sym = pushed([as("tokens", "create", { precision: 2, max_issued: { value: 1000000 } })], "tokens", "create");
        if (!sym) throw new Error("the new token's number was not returned");
        const nft = pushed(
            [
                { sender: "symbol", service: "symbol", method: "admin_create", data: { symbol, recipient: issuer } },
                as("symbol", "getSymbol", { symbol }),
            ],
            "symbol",
            "getSymbol",
        )?.ownerNft;
        if (!nft) throw new Error("the symbol's NFT was not returned");
        // The issuer accepts the symbol's NFT, then offers it to the
        // symbol service, which holds it while the symbol is in use.
        cli.push([
            as("nft", "debit", { nftId: nft, memo: "" }),
            as("nft", "credit", { nft_id: nft, debitor: "symbol", memo: "symbol for a token" }),
            as("symbol", "assign", { token_id: sym, symbol }),
        ]);
        cli.push([
            as("tokens", "mint", { token_id: sym, amount: { value: 50000 }, memo: "" }),
            as("tokens", "transfer", { token_id: sym, from: own(issuer), to: own(B), amount: { value: 400 }, memo: "with a symbol", data: "", flags: 0, terms: 0 }),
        ]);
        return `${tn(sym)} is ${NAME}`;
    });
    await liveStep("3s.2", "what waits for B is named by the symbol, on the banner and on the list, with its letter on the mark; B accepts and it is listed by its symbol", b, async (page, { reloaded } = {}) => {
        await banner(page).getByText(`${issuer} sent you 4.00 ${NAME}`).waitFor({ timeout: T });
        const row = tokenRow(page, sym);
        await rowFigure(page, sym, "held-for-you").getByText("4.00", { exact: true }).waitFor({ timeout: T });
        if ((await row.locator('[data-testid="token-name"]').innerText()).trim() !== NAME) throw new Error("the token is not called by its symbol on the list");
        if ((await row.locator("span[aria-hidden]").first().innerText()).trim() !== NAME[0]) throw new Error("the mark does not carry the symbol's letter");
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const file = await snap(b, "symbol-waits");
        await row.click();
        // A token B has not accepted: the panel names its issuer, and the
        // payment's button accepts the token with it.
        if ((await acceptPanel(page, sym).locator('[data-testid="token-issuer"]').innerText()).trim() !== issuer) throw new Error("the panel does not name the token's issuer");
        // (The button names the token by its symbol.)
        await act(page, heldFor(main(page), issuer, { what: "waiting" }), `Accept ${NAME}'s terms to claim`, { submit: "Accept token and claim", says: [`You have not accepted ${NAME}`] });
        await toast(page, "It is in your balance");
        await balanceIs(page, "4.00");
        // The question names it the same way; this time B says no, and
        // the next transfer of it will wait again.
        const asked = offer(page, sym);
        await asked.getByText(`Accepted. Always accept ${NAME} from now on?`).waitFor({ timeout: T });
        await asked.getByRole("button", { name: "Just this once" }).click();
        await asked.waitFor({ state: "detached", timeout: T });
        return file;
    });
    await step("3s.3", "the token's screen, Activity and the Send form call it by its symbol", b, async (page) => {
        if ((await main(page).locator('[data-testid="token-title"]').innerText()).trim() !== NAME) throw new Error("the token's screen does not name it by its symbol");
        const file = await snap(b, "symbol-token");
        await nav(page, "Activity");
        await card(page, "History").locator("li", { hasText: "with a symbol" }).first().getByText(NAME).waitFor({ timeout: T });
        await nav(page, "Send");
        await chooseToken(page, page.locator("#send-token"), sym, NAME);
        if (!(await page.locator("#send-token").innerText()).includes(NAME)) throw new Error("the Send form does not name it by its symbol");
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        await nav(page, "Wallet");
        return file;
    });
    await step("3s.4", "Request takes a symbol where it takes a token's number, and says which token it found", a, async (page) => {
        // A holds none of it and has never been told about it.
        await nav(page, "Request");
        await see(page, "Make a link that opens the payer's wallet");
        const entry = main(page).getByLabel("Token symbol or number");
        // Beside an open token (a wide window) the form starts with that
        // token chosen; a token A does not hold is named by hand.
        if (!(await entry.count())) {
            await page.locator("#request-token").click();
            await page.getByRole("option", { name: "Another token, or let them choose" }).click();
        }
        await entry.fill(symbol);
        const found = main(page).locator('[data-testid="request-token-found"]');
        await found.getByText(`${NAME}, token #${sym}`).waitFor({ timeout: T });
        const byName = new URL(await page.locator("#request-link").inputValue()).searchParams.get("token");
        if (byName !== String(sym)) throw new Error(`the link names the token ${byName}`);
        const file = await snap(a, "request-by-symbol");
        // Its number, with or without the sign, finds the same token.
        await entry.fill(`#${sym}`);
        await found.getByText(`${NAME}, token #${sym}`).waitFor({ timeout: T });
        await entry.fill("zzzzzzz");
        await see(page, "There is no such token.");
        await entry.fill("x1");
        await see(page, "Enter a token's symbol or its number.");
        if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
        return file;
    });
    await step("3s.5", "an address with the symbol in it finds the token: /token/<symbol>, and a payment link written by hand", b, async (page) => {
        await page.goto(`${APP}/token/${symbol}`);
        await page.waitForURL(`${APP}/token/${sym}`, { timeout: 60000 });
        await main(page).locator('[data-testid="token-title"]', { hasText: NAME }).waitFor({ timeout: T });
        await page.goto(`${APP}/send?to=${issuer}&token=${NAME}&amount=1.5&memo=back`);
        await see(page, "This is a payment request", 60000);
        await page.waitForFunction((name) => document.querySelector("#send-token")?.textContent?.includes(name), NAME, { timeout: T });
        const got = {
            to: await page.locator("#send-to").inputValue(),
            amount: await page.locator("#send-amount").inputValue(),
        };
        if (got.to !== issuer || got.amount !== "1.5") throw new Error("the form holds " + JSON.stringify(got));
        const file = await snap(b, "send-by-symbol");
        await main(page).getByRole("button", { name: "Send", exact: true }).click();
        await toast(page, "Sent");
        // The issuer has said nothing about its own token: it waits.
        const waiting = heldBy(main(page), issuer, { what: "waiting" });
        await waiting.first().waitFor({ timeout: T });
        await act(page, waiting, "Take back", { submit: "Take back" });
        await toast(page, "It is back in your balance");
        await noRows(sentRows(page));
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
        b.loads = 0;
        return file;
    });

    // A token's owner puts a symbol they hold on their own token, on
    // Issue, through the symbol service's own plugin. The symbol service
    // gives A one (what it otherwise sells).
    const mine = `r${rand()}`;
    const MINE = mine.toUpperCase();
    const symbolRow = (page) => main(page).locator(`[data-testid="owned-token"][data-token="${token}"] [data-testid="token-symbol"]`);
    /**
     * Presses a button of the token's Symbol row until its toast shows.
     * Another app's plugin acting for the user is the user's to allow, so
     * the first time the page is sent to be asked, comes back, and the
     * button is pressed again. Returns what was asked.
     */
    const press = async (p, button, done) => {
        const page = p.page;
        const asked = [];
        for (let round = 0; round < 5; round++) {
            await nav(page, "Wallet");
            await nav(page, "Issue");
            await symbolRow(page).getByRole("button", { name: button, exact: true }).click();
            const shown = page.locator("[data-sonner-toast]").filter({ hasText: done }).first();
            // Whichever happens: the toast, or the page leaving to ask. A
            // wait that fails says nothing (the toast's does when the
            // page leaves), so only the clock ends this without either.
            const never = new Promise(() => {});
            const outcome = await Promise.race([
                shown.waitFor({ timeout: 45000 }).then(() => "done", () => never),
                page.waitForURL((u) => u.host !== `tokens.${root}`, { timeout: 45000 }).then(() => "asked", () => never),
                new Promise((resolve) => setTimeout(() => resolve("nothing"), 46000)),
            ]);
            if (outcome === "done") return asked;
            if (outcome === "nothing") throw new Error(`"${button}" neither finished nor asked for permission`);
            asked.push(...(await throughPrompts(p)));
            await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: 60000 });
        }
        throw new Error("still being asked after five rounds: " + asked.join(", "));
    };
    await nav(b.page, "Wallet");
    await step("3s.6", `A is given the symbol ${mine} and puts it on A's own token on Issue; B, who holds the token, sees it called ${MINE} without a reload`, a, async (page) => {
        cli.push([{ sender: "symbol", service: "symbol", method: "admin_create", data: { symbol: mine, recipient: A } }]);
        const asked = await press(a, "Put on this token", "The token has its symbol");
        await symbolRow(page).getByText(MINE, { exact: true }).waitFor({ timeout: T });
        await symbolRow(page).getByRole("button", { name: "Take it off" }).waitFor({ timeout: T });
        const file = await snap(a, "symbol-put-on");
        await tokenRow(b.page, token).locator('[data-testid="token-name"]', { hasText: MINE }).waitFor({ timeout: T });
        if (b.loads) throw new Error(`B's page was loaded again ${b.loads} time(s)`);
        await snap(b, "symbol-seen-live");
        a.loads = 0;
        return `${asked.length ? "A was asked: " + asked.join(", ") : "A was not asked for permission"}; ${file}`;
    });
    await step("3s.7", "A takes the symbol off: for B the token is called by its number again, live, and A holds the symbol to put on another", a, async (page) => {
        const asked = await press(a, "Take it off", "The symbol is off the token");
        await symbolRow(page).getByRole("button", { name: "Put on this token", exact: true }).waitFor({ timeout: T });
        await tokenRow(b.page, token).locator('[data-testid="token-name"]', { hasText: `${tn(token)}` }).waitFor({ timeout: T });
        if (b.loads) throw new Error(`B's page was loaded again ${b.loads} time(s)`);
        a.loads = 0;
        return asked.length ? "A was asked: " + asked.join(", ") : "A was not asked for permission";
    });

    // Buying a symbol where the token is. A symbol is paid for in the
    // token the symbol service names (the token service has no token of
    // the network's: each service says which it takes). The boot names
    // the network's token, PSI, of which A has had 100.0000 since claiming
    // the welcome payment (step 0d). Seven-letter symbols are put on sale here at 2.5000; on a chain
    // an earlier run left them on sale on, the price is whatever it has
    // come to since (it moves with demand), so the price is read from what
    // the wallet says.
    {
        const number = (value) => Number(typeof value === "object" && value !== null ? value.value : value);
        const saleToken = number(pushed([{ sender: "symbol", service: "symbol", method: "getSaleToken", data: {} }], "symbol", "getSaleToken") ?? 0);
        if (!saleToken) throw new Error("the symbol service has not been told which token it sells for: the boot names the network's");
        let price = 25000;
        try {
            cli.push([{ sender: "symbol", service: "symbol", method: "sellLength", data: { length: 7, initial_price: { value: price }, target: 24, floor_price: { value: price } } }]);
        } catch {
            price = undefined;
        }
        // What A has of it, read from A's list: fuel is bought from it as A's
        // runs low, so it is not a round number by now.
        const psi = async (page) => {
            const text = (await tokenRow(page, saleToken).innerText()).replace(/,/g, "");
            const found = text.match(/(\d+\.\d{4})/);
            if (!found) throw new Error(`A's row of the token symbols are sold for says: ${text.replace(/\s+/g, " ")}`);
            return Math.round(Number(found[1]) * 10000);
        };
        let has = 0;
        const bought = `s${rand()}`;
        const BOUGHT = bought.toUpperCase();
        const buyRow = (page) => main(page).locator(`[data-testid="owned-token"][data-token="${other}"] [data-testid="buy-symbol"]`);
        const says = (page) => buyRow(page).locator('[data-testid="symbol-quote"]');
        await step("3s.8", "on Issue, A types a name for A's second token: the wallet says whether it is free and what it costs, in the token the symbol service sells for, and what cannot be bought", a, async (page) => {
            await nav(page, "Wallet");
            await nav(page, "Issue");
            const entry = buyRow(page).getByLabel("A new symbol");
            const button = buyRow(page).getByRole("button", { name: "Buy and put on this token" });
            await entry.fill("ab");
            await says(page).getByText("A symbol is 3 to 7 letters.").waitFor({ timeout: T });
            if (!(await button.isDisabled())) throw new Error("two letters can be bought");
            // Three letters: where the boot opened the sale they are quoted
            // like any other length (or taken); on a chain where that
            // length is not on sale the wallet says so.
            await entry.fill("abc");
            await says(page).getByText(/^(Symbols of 3 letters are not sold\.|ABC is taken\.|ABC is free\. It costs [\d,]+\.\d{4} PSI\.)$/).waitFor({ timeout: T });
            // One that exists (the issuer's, from above).
            await entry.fill(symbol);
            await says(page).getByText(`${NAME} is taken.`).waitFor({ timeout: T });
            if (!(await button.isDisabled())) throw new Error("a symbol that is taken can be bought");
            await entry.fill(bought);
            // In the network's token, called by its symbol.
            const quoted = says(page).getByText(new RegExp(`^${BOUGHT} is free\\. It costs [\\d,]+\\.\\d{4} PSI\\.$`));
            await quoted.waitFor({ timeout: T });
            const costs = Number((await quoted.innerText()).match(/It costs ([\d,.]+) /)[1].replace(/[,.]/g, ""));
            if (price !== undefined && costs !== price) throw new Error(`put on sale at ${amount(price)}, and the wallet says ${amount(costs)}`);
            price = costs;
            if (await button.isDisabled()) throw new Error("a free symbol A can pay for cannot be bought");
            if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
            return await snap(a, "symbol-quote");
        });
        await step("3s.9", `A buys it: the price leaves A's balance of the token symbols are sold for, and the token is called ${BOUGHT} at once, on Issue and on A's list`, a, async (page) => {
            const asked = [];
            await nav(page, "Wallet");
            has = await psi(page);
            for (let round = 0; ; round++) {
                if (round === 4) throw new Error("still being asked after four rounds: " + asked.join(", "));
                await nav(page, "Wallet");
                await nav(page, "Issue");
                await buyRow(page).getByLabel("A new symbol").fill(bought);
                await says(page).getByText(`${BOUGHT} is free.`).waitFor({ timeout: T });
                await buyRow(page).getByRole("button", { name: "Buy and put on this token" }).click();
                const shown = page.locator("[data-sonner-toast]").filter({ hasText: `${BOUGHT} is on the token` }).first();
                const never = new Promise(() => {});
                const outcome = await Promise.race([
                    shown.waitFor({ timeout: 45000 }).then(() => "done", () => never),
                    page.waitForURL((u) => u.host !== `tokens.${root}`, { timeout: 45000 }).then(() => "asked", () => never),
                    new Promise((resolve) => setTimeout(() => resolve("nothing"), 46000)),
                ]);
                if (outcome === "done") break;
                if (outcome === "nothing") throw new Error("buying neither finished nor asked for permission");
                asked.push(...(await throughPrompts(a)));
                await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: 60000 });
            }
            const owned = main(page).locator(`[data-testid="owned-token"][data-token="${other}"]`);
            await owned.locator('[data-testid="token-symbol"]').getByText(BOUGHT, { exact: true }).waitFor({ timeout: T });
            await owned.locator('[data-testid="token-symbol"]').getByRole("button", { name: "Take it off" }).waitFor({ timeout: T });
            const file = await snap(a, "symbol-bought");
            await nav(page, "Wallet");
            await tokenRow(page, other).locator('[data-testid="token-name"]', { hasText: BOUGHT }).waitFor({ timeout: T });
            // Paid in full: the price is gone from the balance and nothing
            // is left held at the symbol service. (More than the price may
            // be gone: fuel is bought from the same balance as it runs low.)
            const end = Date.now() + T;
            let left = await psi(page);
            while (left > has - price) {
                if (Date.now() > end) throw new Error(`A had ${amount(has)} of the token symbols are sold for and has ${amount(left)}: the price, ${amount(price)}, did not leave`);
                await page.waitForTimeout(300);
                left = await psi(page);
            }
            if (has - left - price > 200000) throw new Error(`A had ${amount(has)} and has ${amount(left)}: far more than the price, ${amount(price)}, left`);
            // (Fuel, on a network that bills, is held by its resource service.)
            const row = (await tokenRow(page, saleToken).innerText()).replace(/\s+/g, " ");
            if (/held/.test(row) && !(saleToken === PSI && /held by vserver/.test(row))) throw new Error(`something of A's is still held by the symbol service: ${row}`);
            a.loads = 0;
            return `${asked.length ? "A was asked: " + asked.join(", ") : "A was not asked for permission"}; ${file}`;
        });
    }
}

// Another app asks to be paid (here A's account stands for the app): it
// sends the visitor to the wallet's /invoice page.
await step("3i.1", "an invoice: the wallet shows who is to be paid, how much and what for; an amount B does not have cannot be paid; an address to go back to that is not the payee's site is not followed", b, async (page) => {
    const invoice = (query) => `${APP}/invoice?to=${A}&token=${token}&${query}`;
    await page.goto(invoice(`amount=1.25&memo=order+17&return=${encodeURIComponent("https://example.com/thanks")}`));
    await see(page, "Payment request", 60000);
    await main(page).locator('[data-testid="invoice-amount"]').getByText("1.2500").waitFor({ timeout: T });
    await main(page).locator('[data-testid="invoice"]').getByText(A, { exact: true }).waitFor({ timeout: T });
    await main(page).locator('[data-testid="invoice-memo"]').getByText("order 17").waitFor({ timeout: T });
    await main(page).locator('[data-testid="invoice-return"]').getByText("you will stay in your wallet").waitFor({ timeout: T });
    const file = await snap(b, "invoice");
    // More than B has.
    await page.goto(invoice("amount=99999999&memo=x"));
    await main(page).locator('[data-testid="invoice-problem"]').getByText("which is less than it asks").waitFor({ timeout: 60000 });
    if (!(await main(page).getByRole("button", { name: /^Pay / }).isDisabled())) throw new Error("more than B has can be paid");
    // Not an invoice at all.
    await page.goto(`${APP}/invoice?token=${token}&amount=1`);
    await main(page).locator('[data-testid="invoice-problem"]').getByText("It does not say who is to be paid.").waitFor({ timeout: 60000 });
    if (await main(page).getByRole("button", { name: /^Pay / }).count()) throw new Error("a request with nobody to pay can be paid");
    return file;
});
await step("3i.2", "B pays an invoice in the wallet and is sent back to the payee's site with what B did; the payment is in B's history", b, async (page) => {
    const back = `https://${A}.${root}/thanks?order=17`;
    await page.goto(`${APP}/invoice?to=${A}&token=${token}&amount=1.25&memo=order+17&return=${encodeURIComponent(back)}`);
    await main(page).locator('[data-testid="invoice-return"]').getByText(`you go back to ${A}.${root}`).waitFor({ timeout: 60000 });
    const left = page.waitForRequest((r) => r.url().startsWith(`${back}&status=paid`), { timeout: 60000 });
    await main(page).getByRole("button", { name: /^Pay 1\.2500/ }).click();
    const went = (await left).url();
    bal.b -= 12500;
    // The tab is on its way out of the wallet: to the payee's site, which
    // for an account without one leads on to the sign-in page, and that page
    // moves on once more by itself as it loads. A visit to the wallet begun
    // in the middle of that is sometimes interrupted by it, or is answered
    // by it instead. So the wallet is opened until the tab is in the wallet.
    const backToWallet = async (address) => {
        for (let tries = 1; ; tries++) {
            const went = await page.goto(address).then(
                () => new URL(page.url()).host === new URL(APP).host,
                (e) => {
                    if (!/interrupted by another navigation/.test(e.message)) throw e;
                    return false;
                },
            );
            if (went) return;
            if (tries === 4) throw new Error(`the tab is at ${page.url()} after opening ${address} four times`);
            await page.waitForTimeout(500);
        }
    };
    // Back in the wallet: the balance is less by it and the history has it,
    // with what it was for.
    await backToWallet(`${APP}/token/${token}`);
    await balanceIs(page, amount(bal.b), 60000);
    await card(page, "History").locator("li", { hasText: "order 17" }).first().waitFor({ timeout: T });
    // Declining goes back too, saying so, and sends nothing.
    await page.goto(`${APP}/invoice?to=${A}&token=${token}&amount=2&memo=no+thanks&return=${encodeURIComponent(back)}`);
    const declined = page.waitForRequest((r) => r.url().startsWith(`${back}&status=declined`), { timeout: 60000 });
    await main(page).getByRole("button", { name: "Decline" }).click();
    await declined;
    await backToWallet(`${APP}/token/${token}`);
    await balanceIs(page, amount(bal.b), 60000);
    b.loads = 0;
    return `sent back to ${went}`;
});

// What the plugin gives other apps (its `helpers`), asked here from the
// wallet's own page through the supervisor, as any app's page would.
await step("3j.1", "the plugin's helpers: B's balances with what is needed to show them, and an amount as a decimal and back", b, async (page) => {
    await page.goto(`${APP}/`);
    await see(page, "Your tokens", 60000);
    const got = await page.evaluate(async (tokenId) => {
        const lib = await import("/common/common-lib.js");
        const supervisor = lib.getSupervisor();
        const call = (method, params) =>
            supervisor.functionCall({ service: "tokens", plugin: "plugin", intf: "helpers", method, params });
        return {
            balances: await call("getUserBalances", []),
            units: String(await call("decimalToU64", [tokenId, "1.5"])),
            decimal: await call("u64ToDecimal", [tokenId, 15000]),
            tooFine: await call("decimalToU64", [tokenId, "1.23456"]).then(() => "accepted", (e) => String(e?.message ?? e)),
        };
    }, token);
    const mine = got.balances.find((line) => line.tokenId === token);
    if (!mine) throw new Error("the token is not among B's balances: " + JSON.stringify(got.balances));
    if (mine.balance !== amount(bal.b).replace(/,/g, "") || mine.precision !== 4) throw new Error("B's balance of it is given as " + JSON.stringify(mine));
    if (got.balances.some((line) => /^0(\.0+)?$/.test(line.balance))) throw new Error("a token B holds none of is listed: " + JSON.stringify(got.balances));
    if (got.units !== "15000" || got.decimal !== "1.5000") throw new Error(`1.5 is ${got.units} units, and 15000 units are ${got.decimal}`);
    if (got.tooFine === "accepted") throw new Error("an amount with more decimal places than the token has was converted");
    return `${got.balances.length} balance(s); 1.5 <-> 15000; too many places: "${got.tooFine.slice(0, 80)}"`;
});

// A deposit for somebody else: into what a custodian holds for another
// account, where the custodian takes deposits from third parties (the
// custodian of the steps above offers its locked holding so). It is how
// one account buys another fuel.
{
    await step("3j.2", `the plugin's deposit-for: B puts 0.25 into what ${custodian} holds for A; it leaves B's balance and is A's there; into a holding that takes no third-party deposits it is refused`, b, async (page) => {
        const heldForA = () => Number(pushed([{ sender: custodian, service: "tokens", method: "getEscrow", data: { token_id: token, address: escrow(custodian, A, LOCKED) } }], "tokens", "getEscrow")?.amount?.value ?? -1);
        const before = heldForA();
        const call = (kind) =>
            page.evaluate(
                async ([tokenId, custodian, beneficiary, kind]) => {
                    const lib = await import("/common/common-lib.js");
                    return lib
                        .getSupervisor()
                        .functionCall({ service: "tokens", plugin: "plugin", intf: "transfer", method: "depositFor", params: [tokenId, custodian, beneficiary, kind, "0.25", "a gift"] })
                        .then(() => "", (e) => String(e?.message ?? e));
                },
                [token, custodian, A, kind],
            );
        const refused = await call(SAVINGS);
        if (!refused) throw new Error("a deposit for somebody else into a holding that takes none was made");
        if (heldForA() !== before) throw new Error("the refused deposit moved something");
        const failed = await call(LOCKED);
        if (failed) throw new Error(`the deposit was refused: ${failed}`);
        bal.b -= 2500;
        await page.goto(`${APP}/token/${token}`);
        await balanceIs(page, amount(bal.b), 60000);
        const after = heldForA();
        if (after !== before + 2500) throw new Error(`${custodian} held ${before} for ${A} and holds ${after}`);
        // It is A's now, not B's to take back: nothing is shown as held for B.
        await noRows(holdingRows(page));
        b.loads = 0;
        return `${custodian} holds ${after} units for ${A}; refused where not offered: "${refused.slice(0, 70)}"`;
    });

    // The wallet's own pages for what a custodian holds for the user:
    // /deposit and /withdraw. A custodian's app sends its user to them, and
    // so does the list of what is held. The address names the holding and
    // may suggest an amount; what the page says about the holding is the
    // chain's, and nothing moves before the wallet's own button.
    const HELD = 18;
    const WHOLE = 19;
    const asCustodian = (method, data) => cli.push([{ sender: custodian, service: "tokens", method, data }]);
    const heldForB = (kind) =>
        Number(pushed([{ sender: custodian, service: "tokens", method: "getEscrow", data: { token_id: token, address: escrow(custodian, B, kind) } }], "tokens", "getEscrow")?.amount?.value ?? -1);
    const part = (page, name) => main(page).locator(`[data-testid="custody-${name}"]`);
    const custodyPage = (way, query) => `${APP}/${way}?custodian=${custodian}&token=${token}&${query}`;
    const button = (page, name) => main(page).getByRole("button", { name });
    await step("3k.1", "the deposit page refuses, before any button, what cannot be: a holding that is the token rule's own (a transfer that waits), a custodian that has not opened one to deposits, B's own account, and an address that names nobody; the withdraw page offers nothing where nothing is held", b, async (page) => {
        await page.goto(custodyPage("deposit", "kind=1&amount=1"));
        await part(page, "problem").getByText("not a custodian's").waitFor({ timeout: 60000 });
        if (await button(page, /^Deposit/).count()) throw new Error("the deposit page offers to deposit into a transfer that waits");
        await page.goto(custodyPage("deposit", `kind=${HELD}&amount=1`));
        await part(page, "problem").getByText(`${custodian} has not opened this holding to deposits`).waitFor({ timeout: 60000 });
        if (await button(page, /^Deposit/).count()) throw new Error("a deposit is offered where the custodian takes none");
        const file = await snap(b, "deposit-refused");
        await page.goto(`${APP}/deposit?custodian=${B}&token=${token}&kind=${HELD}`);
        await part(page, "problem").getByText("your own account").waitFor({ timeout: 60000 });
        if (await button(page, /^Deposit/).count()) throw new Error("a deposit with oneself is offered");
        await page.goto(`${APP}/deposit?token=${token}&kind=${HELD}`);
        await part(page, "problem").getByText("It does not say who holds it.").waitFor({ timeout: 60000 });
        // And nothing to take back where nothing is held.
        await page.goto(custodyPage("withdraw", `kind=${HELD}`));
        await part(page, "problem").getByText(`${custodian} holds no`).waitFor({ timeout: 60000 });
        if (await button(page, /^Withdraw/).count()) throw new Error("a withdrawal is offered where nothing is held");
        await snap(b, "withdraw-nothing-held");
        if (heldForB(HELD) > 0) throw new Error("something was moved by a page that refused");
        return file;
    });
    const back = `https://${custodian}.${root}/market?pair=7`;
    await step("3k.2", `${custodian} opens a holding to deposits, as an exchange does: the page says, from the chain, who will hold it and that B can take it back in part; the amount the address suggested is B's to change; no text of the address is shown; more than B has cannot be deposited; nothing has moved`, b, async (page) => {
        asCustodian("setOffer", { token_id: token, kind: HELD, terms: TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | KEEP_ZERO });
        await page.goto(custodyPage("deposit", `kind=${HELD}&amount=2&memo=TEXTFROMTHEADDRESS&return=${encodeURIComponent(back)}`));
        await part(page, "custodian").getByText(custodian, { exact: true }).waitFor({ timeout: 60000 });
        // Who that is: the page says what to do about a name anybody could have made; it has no profile, so nothing is said of what it calls itself.
        await part(page, "caution").getByText("Read the name before you deposit").waitFor({ timeout: T });
        if ((await part(page, "caution").locator("b").innerText()) !== custodian) throw new Error("the caution does not name the account");
        if (await part(page, "calls-itself").count()) throw new Error("the page says what an account without a profile calls itself");
        if (await part(page, "also-holds").count()) throw new Error("the page says the custodian holds something else for B");
        await part(page, "terms").getByText("in part or in full").waitFor({ timeout: T });
        await part(page, "held").getByText("0.0000").waitFor({ timeout: T });
        await part(page, "balance").getByText(amount(bal.b)).waitFor({ timeout: T });
        await part(page, "return").getByText(`${custodian}.${root}`).waitFor({ timeout: T });
        const field = main(page).locator("#custody-amount");
        if ((await field.inputValue()) !== "2") throw new Error(`the amount field holds "${await field.inputValue()}", not what the address suggested`);
        if ((await page.locator("body").innerText()).includes("TEXTFROMTHEADDRESS")) throw new Error("text from the address is on the page");
        await field.fill("99999999");
        await part(page, "amount-error").getByText("You have").waitFor({ timeout: T });
        if (!(await button(page, /^Deposit/).isDisabled())) throw new Error("more than B has can be deposited");
        await field.fill("2.5");
        // The custodian's own name is on the button.
        const label = (await button(page, /^Deposit 2\.5000/).innerText()).replace(/\s+/g, " ").trim();
        if (!label.endsWith(`with ${custodian}`)) throw new Error(`the button says "${label}"`);
        if (heldForB(HELD) > 0) throw new Error("something moved before B pressed the button");
        return await snap(b, "deposit");
    });
    await step("3k.2b", "what was sent to B and waits to be accepted is not B's to deposit yet: the page says how much waits and leads to where B accepts it; accepted, it is in the balance the page shows when B comes back", b, async (page) => {
        // The custodian sends B 0.1 and asks that B accept it by hand.
        asCustodian("transfer", { token_id: token, from: own(custodian), to: own(B), amount: { value: 1000 }, memo: "to accept", data: "", flags: 2, terms: 0 });
        const note = part(page, "waiting");
        await note.getByText("0.1000").waitFor({ timeout: T });
        await part(page, "balance").getByText(amount(bal.b)).waitFor({ timeout: T });
        const file = await snap(b, "deposit-something-waits");
        b.loads = 0;
        await note.getByRole("link").click();
        const waits = heldFor(main(page), custodian, { what: "waiting" });
        await rowFigureIs(waits, "0.1000");
        await act(page, waits, "Claim", { submit: "Claim" });
        await toast(page, "It is in your balance");
        bal.b += 1000;
        await balanceIs(page, amount(bal.b));
        // Back to the deposit page, as the browser's own way back does it.
        await page.goBack();
        await part(page, "balance").getByText(amount(bal.b)).waitFor({ timeout: T });
        await part(page, "waiting").waitFor({ state: "detached", timeout: T });
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        await main(page).locator("#custody-amount").fill("2.5");
        await button(page, /^Deposit 2\.5000/).waitFor({ timeout: T });
        return file;
    });
    await step("3k.3", "B deposits 2.5: the page then says what the custodian holds, from the chain, and offers the way back to the custodian's own site with what B did; it has left B's balance; the token's screen shows it held, with the ways to add to it and to take part of it", b, async (page) => {
        await button(page, /^Deposit 2\.5000/).click();
        await toast(page, "Deposited", 60000);
        await part(page, "done").getByText("Deposited 2.5000").waitFor({ timeout: T });
        await part(page, "held").getByText("2.5000").waitFor({ timeout: T });
        const href = await part(page, "back").getAttribute("href");
        if (href !== `${back}&status=deposited`) throw new Error("the way back is " + href);
        if (heldForB(HELD) !== 25000) throw new Error(`the chain says ${heldForB(HELD)} units are held, not 25000`);
        bal.b -= 25000;
        const file = await snap(b, "deposit-done");
        await main(page).getByRole("link", { name: "See it in your wallet" }).click();
        await balanceIs(page, amount(bal.b), 60000);
        const row = heldFor(main(page), custodian, { what: "holding", kind: HELD });
        await rowFigureIs(row, "2.5000");
        await rowButton(row, "Deposit more").waitFor({ timeout: T });
        await rowButton(row, "Withdraw part").waitFor({ timeout: T });
        b.loads = 0;
        return file;
    });
    await step("3k.3b", "Deposit more, on the token's screen, opens the deposit page: that the custodian holds something for B does not take the caution away (a custodian can put funds there itself); the name the custodian gives itself is shown as its own claim, under its account's name, never in its place", b, async (page) => {
        cli.push([{ sender: custodian, service: "profiles", method: "setProfile", data: { display_name: "Grand Exchange", bio: "" } }]);
        await rowButton(heldFor(main(page), custodian, { what: "holding", kind: HELD }), "Deposit more").click();
        await part(page, "held").getByText("2.5000").waitFor({ timeout: 60000 });
        await part(page, "custodian").getByText(custodian, { exact: true }).waitFor({ timeout: T });
        await part(page, "calls-itself").getByText("calls itself “Grand Exchange”").waitFor({ timeout: T });
        await part(page, "caution").getByText("Read the name before you deposit").waitFor({ timeout: T });
        if ((await part(page, "custodian").innerText()).includes("Grand")) throw new Error("the claimed name stands where the account's name belongs");
        const file = await snap(b, "deposit-more-known");
        // Back to the token's screen for the next step.
        await page.goBack();
        await rowButton(heldFor(main(page), custodian, { what: "holding", kind: HELD }), "Withdraw part").waitFor({ timeout: T });
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        return file;
    });
    await step("3k.4", "Withdraw part, on the token's screen, opens the withdraw page for that holding without loading the wallet again: more than is held cannot be taken; B takes 1 back and the rest stays held; with no address to go back to, the way back is the custodian's own site by its name", b, async (page) => {
        await rowButton(heldFor(main(page), custodian, { what: "holding", kind: HELD }), "Withdraw part").click();
        await part(page, "held").getByText("2.5000").waitFor({ timeout: 60000 });
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        await snap(b, "withdraw");
        const field = main(page).locator("#custody-amount");
        await field.fill("9");
        await part(page, "amount-error").getByText(`${custodian} holds 2.5000 for you`).waitFor({ timeout: T });
        if (!(await button(page, /^Withdraw/).isDisabled())) throw new Error("more than is held can be withdrawn");
        await field.fill("1");
        await button(page, /^Withdraw 1\.0000/).click();
        await toast(page, "It is in your balance", 60000);
        await part(page, "done").getByText("1.0000").waitFor({ timeout: T });
        await part(page, "held").getByText("1.5000").waitFor({ timeout: T });
        bal.b += 10000;
        const href = await part(page, "back").getAttribute("href");
        const to = href ? new URL(href) : undefined;
        if (!to || to.host !== `${custodian}.${root}` || to.pathname !== "/" || to.search) throw new Error("the way back is " + href);
        if (heldForB(HELD) !== 15000) throw new Error(`the chain says ${heldForB(HELD)} units are held, not 15000`);
        return await snap(b, "withdraw-done");
    });
    await step("3k.5", "a holding that leaves only all at once is taken back whole, whatever amount the address suggested, and an address to go elsewhere afterwards is not followed; then the rest of the first holding, by the button on the token's screen: nothing is held any more", b, async (page) => {
        // Opened by the custodian under its offer of all or nothing: B may take it, whole.
        asCustodian("setOffer", { token_id: token, kind: WHOLE, terms: TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | ALL_OR_NOTHING });
        asCustodian("transfer", { token_id: token, from: own(custodian), to: escrow(custodian, B, WHOLE), amount: { value: 3000 }, memo: "", data: "", flags: 0, terms: 0 });
        await page.goto(custodyPage("withdraw", `kind=${WHOLE}&amount=0.1&return=${encodeURIComponent("https://example.com/next")}`));
        await part(page, "whole").getByText("leaves only all at once").waitFor({ timeout: 60000 });
        await part(page, "return").getByText("is not followed").waitFor({ timeout: T });
        const field = main(page).locator("#custody-amount");
        if (!(await field.isDisabled()) || (await field.inputValue()) !== "0.3000")
            throw new Error(`the amount is "${await field.inputValue()}" and ${(await field.isDisabled()) ? "fixed" : "can be changed"}`);
        const file = await snap(b, "withdraw-whole");
        await button(page, /^Withdraw 0\.3000/).click();
        await toast(page, "It is in your balance", 60000);
        bal.b += 3000;
        const href = await part(page, "back").getAttribute("href");
        if (!href || new URL(href).host !== `${custodian}.${root}`) throw new Error("the way back is " + href);
        // A holding that exists takes its beneficiary's own deposit, whatever
        // its terms say of taking out: the page offers it.
        asCustodian("transfer", { token_id: token, from: own(custodian), to: escrow(custodian, B, WHOLE), amount: { value: 1000 }, memo: "", data: "", flags: 0, terms: 0 });
        await page.goto(custodyPage("deposit", `kind=${WHOLE}`));
        await part(page, "held").getByText("0.1000").waitFor({ timeout: 60000 });
        // What it holds for B in its other holding is said beside its name.
        await part(page, "also-holds").getByText("It also holds 1.5000").waitFor({ timeout: T });
        if (await part(page, "problem").count()) throw new Error("the deposit page refuses a holding that exists: " + (await part(page, "problem").innerText()));
        // What is left of both, by the buttons on the token's screen.
        await page.goto(`${APP}/token/${token}`);
        await balanceIs(page, amount(bal.b), 60000);
        // (The one that leaves only whole has no "Withdraw part".)
        const whole = heldFor(main(page), custodian, { what: "holding", kind: WHOLE });
        await rowFigureIs(whole, "0.1000");
        if (await rowButton(whole, "Withdraw part").count()) throw new Error("a holding that leaves only whole offers to take a part");
        await rowButton(whole, "Withdraw").click();
        bal.b += 1000;
        await balanceIs(page, amount(bal.b), 60000);
        const rest = heldFor(main(page), custodian, { what: "holding", kind: HELD });
        await rowFigureIs(rest, "1.5000");
        await rowButton(rest, "Withdraw").click();
        bal.b += 15000;
        await balanceIs(page, amount(bal.b), 60000);
        // Nothing is held any more. (The first holding was opened to be
        // kept when empty: its row stays, at 0.0000, with nothing to take.)
        await noRows(heldFor(main(page), custodian, { what: "holding", kind: WHOLE }));
        await rowFigureIs(rest, "0.0000");
        if (await rest.getByRole("button", { name: /Withdraw/ }).count()) throw new Error("an empty holding offers a withdrawal");
        await rowFigure(page, token, "held-for-you").getByText("0.0000", { exact: true }).waitFor({ timeout: T });
        b.loads = 0;
        return file;
    });
}

await step("3g.1", "a visitor who is not signed in is given no private data", null, async () => {
    const context = await browser.newContext({ viewport: VIEW, colorScheme: "dark" });
    const page = await context.newPage();
    await page.goto(`${APP}/history`);
    await page.waitForLoadState("networkidle");
    await page.waitForTimeout(1500);
    const text = await page.locator("body").innerText();
    for (const secret of [B, A, "lunch on friday", amount(bal.b)])
        if (text.includes(secret)) throw new Error(`a signed-out page shows "${secret}"`);
    await page.screenshot({ path: `${shots}/${String(++shotNo).padStart(2, "0")}-V-signed-out.png`, fullPage: true });
    const w = await askService(`{ mine(user: "${B}") { edges { node { tokenId amount } } } }`);
    const h = await askService(`{ history(user: "${B}") { edges { node { amount memo } } } }`);
    for (const r of [w, h]) if (/"amount"|lunch/.test(r.body)) throw new Error("a private query was answered: " + r.body);
    // And it is refused for what it asks, not for how it is written: by
    // the node, which asks a visitor with no session to sign in before
    // the service is reached, or by the service.
    if (!/sign-in required|permission denied/.test(w.body)) throw new Error("the wallet query was not refused as private: " + w.body.slice(0, 200));
    const where = new URL(page.url());
    await context.close();
    return `page is ${where.host}${where.pathname}; wallet query -> ${w.status} ${w.body.slice(0, 90)}; history query -> ${h.status}`;
});

await step("3g.2", "B signs out from the account menu; nothing of B's is left on the page", b, async (page) => {
    await page.getByRole("button", { name: "Account menu" }).click();
    await snap(b, "account-menu");
    await page.getByRole("menuitem", { name: /log ?out|sign ?out/i }).first().click();
    await page.waitForLoadState("networkidle").catch(() => {});
    await page.waitForTimeout(2500);
    const text = await page.locator("body").innerText();
    for (const secret of ["lunch on friday", "Your tokens", "Waiting for you"])
        if (text.includes(secret)) throw new Error(`after signing out the page shows "${secret}"`);
    const r = await askService(`{ mine(user: "${B}") { edges { node { tokenId amount } } } }`, await b.context.cookies(`${APP}/`));
    if (/"amount"/.test(r.body)) throw new Error("the wallet query is still answered: " + r.body);
    if (!/permission denied/.test(r.body)) throw new Error("the wallet query was not refused as private: " + r.body.slice(0, 200));
    const where = new URL(page.url());
    return `page is ${where.host}${where.pathname}; wallet query with what cookies are left -> ${r.status} ${r.body.slice(0, 80)}; ${await snap(b, "signed-out")}`;
});

const signedOutAt = Date.now();
await step("3g.3", "after B signed out, B's page is sent no more events while A's still is", a, async (page) => {
    const before = a.relayed.filter((r) => r.kind === "events" && r.bodies).length;
    // B accepts this token automatically, so this changes B's balance: an event of B's.
    await send(a, B, "1", "after sign-out");
    bal.a -= 10000;
    await see(page, amount(bal.a));
    if (a.loads) throw new Error(`A's page was loaded again ${a.loads} time(s)`);
    await b.page.waitForTimeout(3000);
    const got = a.relayed.filter((r) => r.kind === "events" && r.bodies).length - before;
    if (!got) throw new Error("A's page was sent no events for the transfer either: the check shows nothing");
    const late = b.relayed.filter((r) => r.t > signedOutAt && r.kind !== "closed");
    if (late.length) throw new Error(`B's page was sent ${late.length} message(s) after signing out, first: ${JSON.stringify(late[0])}`);
    // Nor was anything sent to a socket of B's, whoever in B's tab held it.
    const mine = b.sockets.filter((s) => s.url.includes("x-events."));
    const wire = mine.flatMap((s) => s.frames).filter((f) => f.dir === "in" && f.t > signedOutAt);
    if (wire.length) throw new Error(`a socket in B's tab was sent ${wire.length} message(s) after B signed out`);
    const opened = b.opened.filter((o) => o.t > signedOutAt && o.url.includes("x-events."));
    if (opened.length) throw new Error(`${opened.length} socket(s) to x-events were opened in B's tab after B signed out`);
    return `A's page was sent ${got} block(s) with events; B's page none, and B's ${mine.length} socket(s) received nothing and none was opened since`;
});

await step("4e", "over the whole run no page opened a WebSocket to x-events itself; the supervisor's frame opened each one", null, async () => {
    for (const p of [a, b]) {
        if (pageOpened(p).length) throw new Error(`${p.label}'s page opened ${pageOpened(p)[0].url}`);
        const wrong = p.opened.find((o) => o.url.includes("x-events.") && o.host !== `supervisor.${root}`);
        if (wrong) throw new Error(`${p.label}: ${wrong.host} opened ${wrong.url}`);
        const seen = p.sockets.filter((s) => s.url.includes("x-events.")).length;
        const noted = p.opened.filter((o) => o.url.includes("x-events.")).length;
        if (seen !== noted) throw new Error(`${p.label}: the browser saw ${seen} socket(s) to x-events but ${noted} were constructed where the test could see`);
        const stranger = p.relayed.find((r) => !r.main || r.origin !== `https://supervisor.${root}`);
        if (stranger) throw new Error(`${p.label}: a relayed message reached ${JSON.stringify(stranger)}`);
    }
    return `A: ${a.opened.length} socket(s), B: ${b.opened.length}, all constructed in supervisor.${root}`;
});

// ---------------------------------------------------------------------

// The supervisor keeps plugin files on the device and asks `sites` once
// which of them are still current (Supervisor plugin/file-cache.ts).
await step("4.1", "loading the wallet again asks for no plugin file, and asks sites once which are current", a, async (page) => {
    const wasm = [];
    const versions = [];
    const asked = [];
    const seen = (r) => {
        const url = r.url();
        asked.push([Date.now(), `${r.method()} ${url.slice(0, 120)}`]);
        if (r.method() === "GET" && /\.wasm(\?|$)/.test(url)) wasm.push(url);
        if (r.method() === "POST" && url.includes("//sites.") && url.includes("/plugin-hashes"))
            versions.push(url);
    };
    const answers = [];
    const answered = async (r) => {
        const url = r.url();
        if (url.includes("//sites.") && r.request().method() === "POST")
            answers.push(`${r.status()} auth=${((await r.request().allHeaders()).authorization ?? "none").slice(0, 30)} ${(await r.text().catch(() => "")).slice(0, 200)}`);
        if (/accounts\.[^/]+\/plugin\.wasm/.test(url))
            answers.push(`wasm ${r.status()} auth=${((await r.request().allHeaders()).authorization ?? "none").slice(0, 30)} etag=${r.headers()["etag"]} expose=${r.headers()["access-control-expose-headers"]}`);
    };
    page.on("response", answered);
    page.on("request", seen);
    try {
        await page.reload();
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
        // The page has fallen quiet when it has asked for nothing for two
        // seconds. (Not Playwright's "networkidle": the wallet reads its
        // balances through its client plugin on every load now, whose host
        // runs in a worker of the supervisor's frame, and Playwright never
        // reports that worker's script as finished, so the page is never
        // "idle" to it though it asks for nothing.)
        await main(page).locator('[data-testid="balance-groups"], [data-testid="your-tokens"]').first().waitFor({ timeout: T });
        const end = Date.now() + T;
        while (asked.length === 0 || asked[asked.length - 1][0] > Date.now() - 2000) {
            if (Date.now() > end) {
                const late = asked.filter(([at]) => at > Date.now() - 10000).map(([, what]) => what);
                throw new Error(`the page never fell quiet: in its last 10 s it asked ${late.length} times: ${[...new Set(late)].slice(0, 12).join(" | ")}`);
            }
            await page.waitForTimeout(250);
        }
    } finally {
        page.off("request", seen);
    }
    page.off("response", answered);
    const kept = await page.frames().find((f) => f.url().includes("//supervisor."))?.evaluate(async () => {
        const c = await caches.open("psibase-plugin-files-v1");
        return (await c.keys()).length;
    }).catch((e) => String(e));
    if (wasm.length) throw new Error(`${wasm.length} plugin files were asked for (sites asked ${versions.length}; kept ${kept}; ${answers.join(" | ")}): ${wasm.slice(0, 2).join(", ")}`);
    if (versions.length !== 1) throw new Error(`sites was asked ${versions.length} times`);
    return "0 plugin files, 1 question";
});

console.log("\n== Sockets ==");
for (const p of [a, b]) {
    for (const h of p.handshakes.filter((h) => h.url?.includes("x-events."))) {
        const sent = h.sent ?? {};
        const names = Object.keys(sent).join(", ");
        console.log(`[${p.label}] ${h.url} -> ${h.status}; request headers: ${names}`);
    }
    for (const s of p.sockets.filter((s) => s.url.includes("x-events.")))
        console.log(`[${p.label}] frames: ${describeFrames(s).slice(0, 700)}`);
}
console.log("\n== Problems seen on the pages (console errors, page errors, HTTP >= 400) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${A}, ${B}; token #${token}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
