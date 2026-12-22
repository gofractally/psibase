// The Tokens wallet end to end, in Chromium with virtual passkeys, against
// a running node: two people sign up through the sign-in framework and go
// through the wallet. Every step asserts what it says and prints PASS or
// FAIL; console errors, page errors and HTTP >= 400 are listed at the end.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> PSIBASE_HOST=<host> \
//   node wallet.mjs <port> [nameA] [nameB]
//   HASHED_USER=1 RESOLVER=1 node wallet.mjs <port>   (the signed-in user's own name is hashed)
//   FIRST_FAIL=1 node wallet.mjs <port>               (the walk ends at its first FAIL, exit 1)
//
// (run where it lies in the tree: the way through a sign-up is
// Supervisor/ui/e2e/signup-steps.mjs's.)
//
// Environment:
//   PSIBASE   the psibase client, and
//   CHAIN_DIR the node's directory (its socket): BOTH ARE NEEDED; without
//             them the script says which is missing and does not start
//             (chain-cli.mjs has their defaults)
//   BOOT_KEY  the private key file of the producer's account, on a chain
//             booted with a key: it signs what is the producers' too. The
//             chain's block-signing key is found in CHAIN_DIR and signs
//             nothing here (chain-cli.mjs: what the command line sends is
//             signed, and BOOT_BLOCK_KEY)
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
import { hashedName, kindOf, numberText, readableName } from "./names.mjs";
import { act, heldBy, heldFor, noRows, openRow, rowButton, rowFigureIs, rows } from "./groups.mjs";
// (The way through a sign-up, as the Supervisor's browser scripts take it: every new account enters by an invite,
// gofractally/psibase#2532. That file starts no browser and needs nothing beside it.)
import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
// THE WALLET IS WHEREVER THE NETWORK SHOWS IT (gofractally/psibase#2892): its own address typed into a tab ends in
// Home, with the wallet in Home's frame. A person's `page` here is their tab ANSWERING AS THE WALLET'S DOCUMENT
// (in-home.mjs `asPage`), so a step reads and presses in the wallet wherever it is; `tab` is the tab itself, for what
// is the tab's own (its frames, its loads, Home's account menu), and `wallet` says where the wallet is.
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";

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
// THE CAST'S NAMES ARE OF A KNOWN KIND (names.mjs; gofractally/psibase#2608): the two people, the custodian and the
// issuers made below have names whose numbers read back as the names. ONE account, the hashed keeper of the
// group N near the end, has a hashed name on purpose. A name given on the command line is taken as it is and its
// kind is said.
// THE RUN WHOSE SIGNED-IN USER HAS A HASHED NAME: with HASHED_USER=1 the first person, A, whose wallet most steps
// walk, is given a hashed name on purpose (B and the custodian stay readable). Nothing else changes: every step
// that reads what is A's own (the balance, "Yours", what is held for A, A's sends and their history) is then the
// test that the wallet knows its user by number. Run it as the group N is run, with the resolver held to:
//   HASHED_USER=1 RESOLVER=1 node wallet.mjs <port>
const A = process.argv[3] ?? (process.env.HASHED_USER === "1" ? hashedName("tka") : readableName("tka"));
const B = process.argv[4] ?? readableName("tkb");
const HISTORY_N = Number(process.env.HISTORY_N ?? "24");
// The window the run is made in: a desk's, or with VIEW=phone a phone's.
// The wallet is one page that fits either; step 3h.1 tries both whichever
// this is.
const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
// (VIEW=<width>x<height>: a window of that size, e.g. 1280x800.)
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const VIEW = sized ? { width: Number(sized[1]), height: Number(sized[2]) } : process.env.VIEW === "phone" ? PHONE : DESK;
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
    const whole = await r.text();
    return { status: r.status(), body: whole.replace(/\s+/g, " ").slice(0, 200), whole };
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
    // Every icon the page asks for (an image of the Files app, through the wallet's own host).
    page.on("request", (r) => {
        if (new URL(r.url()).pathname.startsWith("/proxy/ipfs/ipfs/")) (p.iconsAsked ??= []).push(r.url());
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

/** This script's ears on a page of a person: what it says and asks, and what its sockets' upgrade requests carried. */
const listen = async (p, page) => {
    watchPage(p, page);
    const cdp = await p.context.newCDPSession(page);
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
    return cdp;
};

/** `tab` is this person's tab from here on. */
const seat = (p, tab) => {
    p.tab = tab;
    p.wallet = appIn(tab, "tokens", root);
    p.page = p.wallet.asPage();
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
    const p = { context, label, log: [], sockets: [], handshakes: [], opened: [], relayed: [], walletOverHttp: [], saidNobody: [], asked: [] };
    // Told by a page that is being logged out (`logOut`): what the wallet's service answered the page itself at
    // the moment it drew "Log in".
    await context.exposeBinding("__e2eSaidNobody", (_, answer) => p.saidNobody.push(String(answer)));
    await context.exposeBinding("__e2eNote", ({ page, frame }, note) => {
        const from = { main: frame === page.mainFrame(), host: new URL(frame.url()).host, t: Date.now() };
        if (note.ws) p.opened.push({ ...from, url: note.ws });
        // What a page ASKED of its app's client plugin, as the supervisor's host frame was sent it:
        // a call of a method, or a live query opened (`asked`: the message's action).
        // (`by`: the document the host frame is in, which is the page that asked, or the dock that carried it.
        // `channel`: the channel it came on, which under the dock says whose it is: `<app>:<number>:<name>` for a
        // page of that app the dock carries, `dock/<app>` for what the dock asks by itself. Home carry.ts.)
        else if (note.asked) {
            const by = new URL(frame.parentFrame()?.url() || page.url());
            p.asked.push({ ...from, asked: note.asked, method: note.method, by: by.pathname, byHost: by.host, channel: note.channel ?? "" });
        }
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
        // THE SUPERVISOR'S HOST FRAME (the one frame a page reaches its client plugin through):
        if (window.top !== window && window.location.pathname === "/host.html" && window.location.hostname.startsWith("supervisor.")) {
            // what the page asks of its plugin (a call's method; a live query opened or let go of),
            window.addEventListener("message", (e) => {
                const asked = e.data?.type === "CLIENT_PLUGIN_REQUEST" ? e.data.action : undefined;
                if (typeof asked === "string") window.__e2eNote?.({ asked, method: typeof e.data.method === "string" ? e.data.method : "", channel: typeof e.data.channel === "string" ? e.data.channel : "" });
            });
            // (Where the host lives is a step's to say, `hostInFrame`, by a document script of its own that is
            // there only for that step. NOTHING HERE READS STORAGE: see there.)
        }
    });
    const page = await context.newPage();
    seat(p, page);
    const cdp = await listen(p, page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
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
    // (The device: its passkeys are this page's. A sign-up ends in the vault's window, which is given its own.)
    p.device = { cdp, authenticatorId };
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

// THE WALK THAT ENDS AT ITS FIRST FAIL: with FIRST_FAIL=1 the first step that fails is the last one walked. What
// it printed stays (the FAIL line, the page's address, its text, the screenshot), the browser is closed and the
// exit is 1. A run that is red is then over at once: without it every later step that needed the failed one
// waits its 30 s out. A step of the name resolver's acceptance (group N) ends the walk only where it is part of
// the verdict, with RESOLVER=1. Unset, the walk goes through every step and says all that failed, as before.
const FIRST_FAIL = process.env.FIRST_FAIL === "1";
const endAtFirstFail = async (id) => {
    console.log(`\nFIRST_FAIL=1: the walk ends at its first FAIL, ${id}; ${results.filter((r) => r.ok).length} steps passed before it.`);
    await browser.close().catch(() => {});
    process.exit(1);
};

const results = [];
const step = async (id, label, p, fn, resolver = false) => {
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
            console.log(`     at ${p.tab.url()}${p.wallet.where() === "home" ? `, the wallet in Home at ${p.page.url()}` : ""}  (${file})`);
            const text = await p.page.locator("body").innerText({ timeout: 3000 }).catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 600));
            for (const l of [...new Set(p.log)].slice(-Number(process.env.LOG_LINES ?? 8))) console.log("     " + l);
        }
        // (`resolver`: a step of the name resolver's acceptance, which its caller says: `acceptance`.)
        if (FIRST_FAIL && (!resolver || process.env.RESOLVER === "1")) await endAtFirstFail(id);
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
/** One of a token's figures on its row of the list: "amount" (yours), "held-for-you", "held-by-you". */
const rowFigure = (page, id, which) => tokenRow(page, id).locator(`[data-testid="token-${which}"]`);
/**
 * That figure of a token is NOT on its row, which is there: the list has
 * a line only for what is not zero (gofractally/psibase#2848).
 */
const noFigure = async (page, id, which, timeout = T) => {
    await tokenRow(page, id).waitFor({ timeout });
    await rowFigure(page, id, which).waitFor({ state: "detached", timeout });
};
const card = (page, title) => main(page).locator(`[data-testid="${PARTS[title]}"]`);
/** That part is not on the screen (any more). */
const none = (page, title, timeout = T) => card(page, title).waitFor({ state: "detached", timeout });
/**
 * The home screen lists exactly this many tokens: `own` of this script's,
 * and the network's token on a chain that has one (a sign-up starts with
 * it). It says no number of them (a count at the top read as a balance:
 * gofractally/psibase#2848), so the rows are counted.
 */
const listsTokens = async (page, own, timeout = T) => {
    const n = own + (PSI ? 1 : 0);
    const rows = main(page).locator('[data-testid="token-row"]');
    const until = Date.now() + timeout;
    let seen = await rows.count();
    while (seen !== n && Date.now() < until) {
        await page.waitForTimeout(100);
        seen = await rows.count();
    }
    if (seen !== n) throw new Error(`${seen} tokens are listed, not ${n}`);
    const said = (await main(page).innerText()).match(/\b\d+ tokens?\b/);
    if (said) throw new Error(`the home screen counts the tokens: "${said[0]}"`);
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
/**
 * How many times the wallet's page was loaded as a document (reloads included), wherever it is: each document asked
 * of the wallet's host by the tab itself or by Home's frame of the wallet. (Not the question's sheet,
 * `/approve.html`, and not the node's own page on the way in, `/common/...`.)
 */
const countLoads = (p) => {
    p.loads = 0;
    // Not "framenavigated": that also fires for the router's own moves.
    p.tab.on("request", (r) => {
        if (!r.isNavigationRequest()) return;
        const to = new URL(r.url());
        if (to.host === `tokens.${root}` && to.pathname !== "/approve.html" && !to.pathname.startsWith("/common/")) p.loads++;
    });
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
    const onApp = () => !!p.wallet.where();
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

// WHAT THE WAY FROM HOME TO THE WALLET'S OWN ADDRESS COSTS A PERSON WHO HAS JUST SIGNED UP, by the kind of browser:
// the tab's visits to the sign-in page (each document the tab itself asks for at that page's address) and the uses of
// the passkey (as the device reports them), from the address typed until the wallet is shown. As counted on a network
// of this tree:
//   - a browser whose sites share what they store wherever they are framed: 2 visits, the passkey not used;
//   - one that keeps it apart under each site, as Safari does (VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 with
//     Vault/e2e/partitioned.mjs loaded first): 3 visits and the passkey used once. The account's key was made on the
//     vault's own page; the vault's frame under the sign-in page holds none, and the passkey puts it there.
// A visit more is a round the person waits through and a passkey more a prompt they answer: either fails the step.
// With one of the two switches alone the count is said and not checked: nothing was counted so.
const KEPT_APART = ["VAULT_PARTITIONED", "FRAMES_PARTITIONED"].filter((name) => process.env[name] === "1").length;
const WAY_TO_WALLET = KEPT_APART === 0 ? { visits: 2, passkeys: 0 } : KEPT_APART === 2 ? { visits: 3, passkeys: 1 } : undefined;

/** Signs `p` up as `name` and opens the wallet. Answers what the way from Home to the wallet took (`WAY_TO_WALLET`). */
const signUp = async (p, name) => {
    const page = p.page;
    await page.goto(`${APP}/`);
    // Signed out, the wallet's own page says "Log in to continue": that
    // press is the visit to the sign-in page. (An older wallet was sent
    // there at once: either way the welcome is waited for next.)
    const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
    // (Whichever comes first; the other's wait ends by itself and is nobody's failure.)
    await Promise.race([
        logIn.waitFor({ timeout: T }).then(() => logIn.click()).catch(() => undefined),
        page.waitForSelector("#view-welcome:not([hidden])", { timeout: T }).catch(() => undefined),
    ]);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    // "Create an account", under "New here?": the sign-up service's first page, its provider (one with a page of
    // its own is told the name as its login; the development provider has none), the invite's own page, where the
    // name is chosen, the vault's window, where the passkey is made, Home, and on to the wallet, which is entered
    // as whoever is signed in (signup-steps.mjs).
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const visitor = { context: p.context, page: p.tab, ...p.device, log: [], visited: [], hasPrf: true, handle: name };
    // (As far as Home, where a sign-up lands. signup-steps.mjs waits for a tab AT the host it is told, and the
    // wallet's own address is no longer where the tab ends on a network that shows the wallet in Home: the address
    // is typed below, and the wallet is waited for where it is shown.)
    await carryOn(visitor, name, { host: `home.${root}` });
    await visitor.invitePage?.close().catch(() => {});
    // THE PERSON'S TAB IS THE VAULT'S WINDOW FROM HERE: it went on to Home, and the passkey is on that window's
    // device.
    seat(p, visitor.page);
    p.device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    await listen(p, p.tab);
    // The way to the wallet is counted, from the address typed until the wallet is shown.
    const way = { visits: 0, passkeys: 0 };
    const visit = (r) => {
        if (!r.isNavigationRequest() || r.frame() !== p.tab.mainFrame()) return;
        const to = new URL(r.url());
        if (to.host === `supervisor.${root}` && to.pathname === "/sign-in.html") way.visits++;
    };
    const passkey = () => way.passkeys++;
    const DEVICE_SAYS = ["WebAuthn.credentialAdded", "WebAuthn.credentialAsserted"];
    p.tab.on("request", visit);
    for (const used of DEVICE_SAYS) p.device.cdp.on(used, passkey);
    await p.page.goto(`${APP}/`);
    // THE WALLET IS WAITED FOR WHERE IT IS SHOWN, BEFORE ANY LOCATOR IS MADE (in-home.mjs: a locator is bound where it
    // is made). On the way the tab stands on the sign-in page and on the vault's: a locator made then is the tab's,
    // and finds nothing once the wallet is in Home's frame.
    await p.wallet.shown({ ms: 60000 });
    p.tab.off("request", visit);
    for (const used of DEVICE_SAYS) p.device.cdp.off(used, passkey);
    await see(p.page, "Your tokens", 60000);
    const took = `from Home to the wallet: ${way.visits} visits to the sign-in page, the passkey used ${way.passkeys} times`;
    if (!WAY_TO_WALLET) return `${took} (not checked: with one of VAULT_PARTITIONED and FRAMES_PARTITIONED alone it was never counted)`;
    const wrong = [];
    if (way.visits !== WAY_TO_WALLET.visits) wrong.push(`${way.visits} visits to the sign-in page where this kind of browser makes ${WAY_TO_WALLET.visits}`);
    if (way.passkeys !== WAY_TO_WALLET.passkeys) wrong.push(`the passkey used ${way.passkeys} times where this kind of browser uses it ${WAY_TO_WALLET.passkeys} times`);
    if (wrong.length) throw new Error(`from Home to the wallet: ${wrong.join("; ")}`);
    return took;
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
const TOKENS = 0x1fa66af400000000n;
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
    const took = await signUp(a, A);
    return `${took}; ${await snap(a, "empty-wallet")}`;
});
await step("0b", `B signs up as ${B} and lands on the wallet`, b, async () => signUp(b, B));
// On a network that bills from its boot, somebody who signs up has what the invite carried (as
// tools/signup/open-signup.sh sets the sign-up service: 100.0000 of the network's token, and a buffer of fuel).
// THE SIGN-UP TAKES THE GIFT (gofractally/psibase#2532): the account's first transaction, signed in the vault's
// window, accepts the token and takes the 100.0000, so they are its own when it first sees the wallet and nothing
// waits. (Before, the 100.0000 waited, held by genesis, until the person accepted the token and claimed them on its
// screen: welcome.mjs, which this script no longer walks.) The fuel is held by vserver and needs no acceptance.
const PSI = cli.networkToken() || 0;
/** An amount of a token with 4 decimal places as the wallet writes it, to its smallest unit and back. */
const units4 = (text) => Number(text.replace(/[^\d]/g, ""));
const amount4 = (units) => {
    const text = String(units).padStart(5, "0");
    return `${text.slice(0, -4).replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${text.slice(-4)}`;
};
if (PSI) {
    await step("0c", "a new account has the invite's gift as its own: 100.0000 of the network's token, which the sign-up accepted and took; nothing waits for it", b, async (page) => {
        const row = tokenRow(page, PSI);
        // (Its label is whatever the plugin gives: not asserted here, so that the network's token may be renamed.)
        await row.locator('[data-testid="token-name"]').waitFor({ timeout: 60000 });
        const psiLabel = (await row.locator('[data-testid="token-name"]').innerText()).trim();
        if (!psiLabel || /^Token #/.test(psiLabel)) throw new Error(`the network's token is listed as "${psiLabel}"`);
        await row.locator('[data-testid="token-amount"]').getByText("100.0000", { exact: true }).waitFor({ timeout: T });
        if (await row.locator('[data-testid="token-waiting"]').count()) throw new Error(`the row says something waits: "${(await row.locator('[data-testid="token-waiting"]').innerText()).replace(/\s+/g, " ").trim()}"`);
        // The row's figures: yours 100.0000; held by you, nothing, so no line of it; and held for you whatever of
        // the fuel the billing service keeps in escrow (the invite's fuel is a credit with it, which the row does not
        // count: nothing was seen, and then the row has no line of that either).
        const held = row.locator('[data-testid="token-held-for-you"]');
        const heldForYou = (await held.count()) ? units4((await held.innerText()).trim()) : 0;
        if ((await held.count()) && heldForYou === 0) throw new Error("the row has a line for nothing held for the account");
        await noFigure(page, PSI, "held-by-you");
        if (await banner(page).count()) throw new Error(`something waits for a decision: "${(await banner(page).first().innerText()).replace(/\s+/g, " ").slice(0, 120)}"`);
        return `held for it (fuel in escrow) at sign-up: ${amount4(heldForYou)} ${psiLabel}; ${await snap(b, "new-account")}`;
    });
    await step("0d", "A has the same, and both are given fuel for this script's transactions", null, async () => {
        const out = [];
        for (const p of [a, b]) {
            const row = tokenRow(p.page, PSI);
            await row.locator('[data-testid="token-amount"]').getByText("100.0000", { exact: true }).waitFor({ timeout: T });
            if (await row.locator('[data-testid="token-waiting"]').count()) throw new Error(`${p.label}'s row says something waits`);
            if (await banner(p.page).count()) throw new Error(`something waits for ${p.label}`);
            out.push(`${p.label}: 100.0000`);
        }
        // This script sends hundreds of transactions from each of the two:
        // they are given fuel from the treasury, so that what follows tests
        // the wallet and not what fuel costs. The gift itself is not touched.
        cli.fuel(A);
        cli.fuel(B);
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

// (The tab's own document, and the wallet's own where that is a frame of Home's.)
const pageOpened = (p) => p.opened.filter((o) => (o.main || o.host === `tokens.${root}`) && o.url.includes("x-events."));
await step("4a", "the wallet's page is live through the host: the page itself opens no socket to x-events, makes no supervisor of the older kind, and reads no wallet over HTTP", a, async (page) => {
    await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
    // (The wallet's client plugin holds the one subscription, in the
    // supervisor's host frame; what goes over it is the plugin's own
    // tests' to hold: Tokens/client-plugin/tests/wallet.rs.)
    if (pageOpened(a).length) throw new Error("the page itself opened " + pageOpened(a)[0].url);
    const wrong = a.opened.filter((o) => o.url.includes("x-events.")).find((o) => o.host !== `supervisor.${root}`);
    if (wrong) throw new Error(`a socket to ${wrong.url} was opened by ${wrong.host}`);
    const csp = problems.filter((l) => /Content Security Policy|CSP/i.test(l));
    if (csp.length) throw new Error("CSP violation: " + csp[0]);
    if (a.walletOverHttp.length) throw new Error("the wallet was read over HTTP by the page: " + a.walletOverHttp[0]);
    // The page declares that it uses only the host, and has one frame of the supervisor's: the host's.
    if ((await page.locator('meta[name="psibase-plugins"]').getAttribute("content")) !== "host-only") throw new Error("the page does not declare host-only");
    // (The wallet's own document: the tab's, or Home's frame of the wallet. In Home it holds none: Home carries
    // what the page asks to the one host frame, which is Home's.)
    const own = a.wallet.where() === "home" ? a.wallet.frame() : a.tab.mainFrame();
    const frames = a.tab.frames().filter((f) => f.parentFrame() === own && new URL(f.url() || "about:blank").host === `supervisor.${root}`).map((f) => new URL(f.url()).pathname);
    if (frames.some((path) => path !== "/host.html")) throw new Error(`the page holds supervisor frames other than the host's: ${frames.join(", ")}`);
    return `the wallet is ${a.wallet.where() === "home" ? "in Home's frame" : "the tab's own document"}; supervisor frames of the wallet's page: ${frames.join(", ") || "none"}`;
});

// WHAT THE WALLET SHOWS IS ASKED AS LIVE QUERIES (gofractally/psibase#2583): the page says what it shows,
// the plugin answers and answers again. These are the plugin's reads a page of the wallet made with a CALL
// before (and then made again after each of the plugin's events): none of them is called any more.
const READ_BY_CALL = new Set([
    "balances", "waiting", "held_for_me", "figures", "groups", "history", "address_history", "issued_tokens",
    "acceptance_state", "token", "find_token", "token_stats", "custody", "address_at", "permissions", "readers",
    "liveness", "summary", "request",
]);
/**
 * The reads `p`'s pages made with a call, and how many live queries they opened. THE WALLET'S PAGE at its own
 * address, which is the one document every place of the wallet is drawn in, AND the approval page
 * (`/approve.html`, a document of its own that another app's request brings up, at the wallet's host or in the
 * dock's panel, where the dock carries what it asks: `/@tokens/`): it reads the request, its token and the balance
 * as live queries too (`request(id)`, `tokens`, `balancesOf`) and calls none of `request`, `token`, `balances`.
 */
const askedOf = (p) => {
    // (Asked by a document at the wallet's host; or, where Home carries what the wallet's pages ask, on a channel
    // Home opened for a page of the wallet's. What Home asks by itself, `dock/<app>`, is Home's.)
    const wallets = p.asked.filter((x) => x.byHost === `tokens.${root}` || (x.byHost === `home.${root}` && x.channel.startsWith("tokens:")));
    return {
        calls: wallets.filter((x) => x.asked === "call" && READ_BY_CALL.has(x.method)).map((x) => `${x.method} (by ${x.by})`),
        live: wallets.filter((x) => x.asked === "live").length,
    };
};
await step("4L.1", "what the wallet shows is asked as live queries: the page opened them, and read none of its lists with a call", a, async (page) => {
    await main(page).locator('[data-testid="your-tokens"]').first().waitFor({ timeout: T });
    const { calls, live } = askedOf(a);
    if (!live) throw new Error("the page opened no live query");
    if (calls.length) throw new Error(`the page read with a call: ${[...new Set(calls)].join(", ")}`);
    return `${live} live queries opened so far; 0 reads by a call`;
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
    // (The list of what the account issues, once it is there: the tokens already listed are not the new one.)
    await main(page).locator('[data-testid="owned-token"]').first().or(main(page).getByText("You issue no tokens")).first().waitFor({ timeout: T });
    const known = new Set(await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token"))));
    // What its issuer calls it: the token is then shown as "<issuer>.<name>".
    // (Small letters, as a name is stored; nothing is put in capitals.)
    const name = `t${String.fromCharCode(97 + called.size)}`;
    // (Typed with a capital: the field shows it as it will be stored. The
    // page says nothing of what is a name: the plugin refuses one that is not.)
    await page.fill("#create-name", name.charAt(0).toUpperCase() + name.slice(1));
    if ((await page.inputValue("#create-name")) !== name) throw new Error(`the name field shows ${await page.inputValue("#create-name")}, not ${name}`);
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
    await listsTokens(page, 1);
    await see(page, "Nothing is waiting for you");
    if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
    return await snap(a, "home-minted");
});

await step("4d", "a token without an icon: the page asks for no image, of the Files host or of its own, and the lettered disc is drawn", a, async (page) => {
    // (The disc carries the first letter of the name its issuer gave it, as it is stored: "t…". Nothing is upper-cased.)
    const fallback = main(page).locator("span[aria-hidden]", { hasText: /^t$/ }).first();
    await fallback.waitFor({ timeout: T });
    const imgs = await main(page).locator('img[data-testid="token-icon-image"], img[src*="/icon/"], img[src*="/ipfs/"]').count();
    if (imgs) throw new Error("an <img> for a token that has no icon");
    return "the page asks for no icon and draws the lettered disc";
});

// The image is stored by the wallet's plugin in A's own files (the Files app), which asks A once to let the wallet
// keep files there. FILES ASKS IT ITSELF, in its own sheet (`/approve.html` at Files' host), which Home shows over the
// wallet while the wallet's call waits: answered there, the call goes on by itself. The wallet's page is sent nowhere
// for it and has no button for it (gofractally/psibase#2892).
await step("4d.1", "A gives the token an icon on Issue: the plugin stores the image in A's files (Files asks A once to allow it, in its own sheet over the wallet; the wallet's page goes nowhere and is not loaded again) and the page then shows the image, which is the Files app's file by its content id, asked through the wallet's own host; nothing is asked of /icon/", a, async (page) => {
    // A 1x1 PNG.
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==", "base64");
    const asked = [];
    const watch = (request) => {
        const to = new URL(request.url());
        if (to.pathname.startsWith("/icon/")) asked.push(request.url());
    };
    page.on("request", watch);
    // What was answered for an image of the Files app, wherever it was asked
    // (through the wallet's own host, or at the Files host, which the node
    // refuses a page of another app): for the step's words if no image is drawn.
    const answered = [];
    const anImage = (address) => {
        const to = new URL(address);
        return (to.host === `ipfs.${root}` && to.pathname.startsWith("/ipfs/")) || (to.host === `tokens.${root}` && to.pathname.startsWith("/proxy/ipfs/ipfs/"));
    };
    const heard = (response) => {
        if (anImage(response.url())) answered.push(`${response.status()} ${response.headers()["content-type"] ?? "no type"} ${response.url()}`);
    };
    const lost = (request) => {
        if (anImage(request.url())) answered.push(`failed (${request.failure()?.errorText}) ${request.url()}`);
    };
    page.on("response", heard);
    page.on("requestfailed", lost);
    const card = () => main(page).locator(`[data-testid="owned-token"][data-token="${token}"]`);
    const upload = async () => {
        await nav(page, "Issue");
        await card().locator(`#icon-${token}`).setInputFiles({ name: "icon.png", mimeType: "image/png", buffer: png });
        await card().getByRole("button", { name: "Upload", exact: true }).click();
    };
    const loads = a.loads;
    await upload();
    const need = card().locator('[data-testid="icon-needs-you"]');
    const done = page.locator("[data-sonner-toast]").filter({ hasText: "Icon set" }).first();
    // Files' sheet: a frame of the tab at Files' own host, which is not the tab's document.
    const sheet = () => a.tab.frames().find((f) => f !== a.tab.mainFrame() && !f.isDetached() && f.url().startsWith(`https://ipfs.${root}/approve.html`));
    let allowed = "Files had already let the wallet keep files";
    let saidYes = false;
    const end = Date.now() + 90000;
    while (!(await done.isVisible().catch(() => false))) {
        // (The call came back with Files' sentence and nothing stored: nobody was asked where they could answer.)
        if (await need.isVisible().catch(() => false)) throw new Error(`the wallet's call came back unanswered${saidYes ? " after Files was answered yes" : ""}: "${(await need.innerText()).replace(/\s+/g, " ").trim().slice(0, 240)}"; the tab is at ${a.tab.url()}`);
        const yes = sheet()?.getByTestId("approve-yes");
        if (!saidYes && (await yes?.isVisible().catch(() => false))) {
            const says = (await sheet().locator("body").innerText()).replace(/\s+/g, " ").trim();
            if (new URL(a.tab.url()).host !== `home.${root}`) throw new Error(`Files' sheet is shown in a tab that is not Home's: ${a.tab.url()}`);
            await snap(a, "files-asks");
            await yes.click();
            saidYes = true;
            allowed = `Files asked in its own sheet over the wallet: "${says.slice(0, 200)}"`;
        }
        if (Date.now() > end) throw new Error(`${saidYes ? "Files was answered yes and no icon was set" : "neither an icon nor Files' question"} in 90 s; the tab is at ${a.tab.url()}`);
        await page.waitForTimeout(200);
    }
    if (saidYes && sheet() && (await sheet().locator("body").isVisible().catch(() => false))) {
        // (Answered: Home takes the sheet down by itself.)
        const until = Date.now() + T;
        while (sheet() && Date.now() < until) await page.waitForTimeout(200);
        if (sheet()) throw new Error("Files' sheet is still over the wallet after it was answered and the icon set");
    }
    if (a.loads !== loads) throw new Error(`the wallet's page was loaded again ${a.loads - loads} time(s) while the icon was set`);
    // The image: the Files app's file by its content id (`b`, then base32),
    // asked through the wallet's own host (`/proxy/ipfs/`: a page of one app
    // is refused at another app's host, a picture included).
    const image = card().locator('img[data-testid="token-icon-image"]').first();
    await image.waitFor({ timeout: 60000 }).catch(() => {
        throw new Error(`no image is drawn for the token on Issue; the Files host answered: ${answered.join("; ") || "nothing was asked of it"}`);
    });
    const src = await image.getAttribute("src");
    if (!new RegExp(`^https://tokens\\.${root.replace(/[.]/g, "\\.")}/proxy/ipfs/ipfs/b[a-z2-7]{58}$`).test(src ?? "")) throw new Error(`the icon's address is ${src}`);
    await page.waitForFunction((el) => el.complete && el.naturalWidth > 0, await image.elementHandle(), { timeout: 60000 }).catch(() => {
        throw new Error(`the image at ${src} did not load; answered: ${answered.join("; ") || "nothing"}`);
    });
    // (Answered 200 at that address. A file asked by its bare content id has no name to take a type from: the
    // answer is `application/octet-stream`, which a browser draws in an <img> all the same.)
    if (!answered.some((line) => line.startsWith("200 ") && line.endsWith(src))) throw new Error(`the image was not answered at its address: ${answered.join("; ")}`);
    // The same image on the token's row of the list.
    await nav(page, "Wallet");
    const onRow = await tokenRow(page, token).locator('img[data-testid="token-icon-image"]').getAttribute("src");
    if (onRow !== src) throw new Error(`the list shows ${onRow}, the issuer's page ${src}`);
    page.off("request", watch);
    page.off("response", heard);
    page.off("requestfailed", lost);
    if (asked.length) throw new Error("the page asked the wallet's own site for an icon: " + asked.join(", "));
    return `${allowed}; ${src}; ${await snap(a, "token-icon")}`;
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

await step("3b.0", 'Send\'s "To" is nobody\'s sign-in to a browser (no name, an example as its placeholder, what is said above it), and leaving Send leaves the field: nothing is focused and the field is out of the page', a, async (page) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    const to = page.locator("#send-to");
    await to.waitFor({ timeout: T });
    const said = await to.evaluate((el) => ({
        name: el.getAttribute("name"),
        type: el.getAttribute("type"),
        placeholder: el.getAttribute("placeholder"),
        label: el.getAttribute("aria-label"),
        autocomplete: el.getAttribute("autocomplete"),
        autocorrect: el.getAttribute("autocorrect"),
        autocapitalize: el.getAttribute("autocapitalize"),
        spellcheck: el.getAttribute("spellcheck"),
        other: el.getAttribute("data-form-type"),
        // (What is said of the field, and whether it is above it.)
        hint: document.getElementById("send-to-says")?.textContent ?? "",
        hintAbove: (document.getElementById("send-to-says")?.getBoundingClientRect().bottom ?? Infinity) <= el.getBoundingClientRect().top,
    }));
    const READ = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;
    for (const what of ["name", "placeholder", "label"]) if (said[what] && READ.test(said[what])) throw new Error(`the field's ${what} is "${said[what]}"`);
    if (said.name !== null) throw new Error(`the field has a name: "${said.name}"`);
    if (said.autocomplete !== "off" || said.autocorrect !== "off" || said.autocapitalize !== "none" || said.spellcheck !== "false" || said.other !== "other") throw new Error(`the field says ${JSON.stringify(said)}`);
    if (!said.hint || !said.hintAbove) throw new Error(`what is said of the field is not above it: ${JSON.stringify(said)}`);
    await to.click();
    await to.pressSequentially("al");
    if (!(await page.evaluate(() => document.activeElement?.id === "send-to"))) throw new Error("the field was not focused by a press on it");
    // THE VIEW CHANGES (the tab bar's Wallet): the field is left and gone.
    await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').waitFor({ timeout: T });
    const after = await page.evaluate(() => ({ focused: document.activeElement?.tagName ?? "", id: document.activeElement?.id ?? "", there: !!document.getElementById("send-to") }));
    if (after.there) throw new Error("the field is still in the page after the view changed");
    if (/^(INPUT|TEXTAREA|SELECT)$/.test(after.focused)) throw new Error(`a field is still focused after the view changed: ${after.focused}#${after.id}`);
    return `the field says ${JSON.stringify(said)}; after the view changed: ${JSON.stringify(after)}`;
});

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

// THE ONE POSITIVE READ OF "Held by you" ON A ROW OF THE LIST. Steps below hold that a row has NO such line
// (`noFigure`: the list has a line only for what is not zero, gofractally/psibase#2848), and a check that a line is
// absent passes just as well when the line's test id is renamed. This step fails then. ("Held for you" is read on a
// row by 3b.2 and five steps after it; "Yours" by every balance on the list.)
await step("3b.1a", "A's home screen: the token's row has a line \"Held by you\" of 25.5000, what A sent and B has not accepted, beside A's own balance, and no line of what is nothing", a, async (page) => {
    await nav(page, "Wallet");
    await rowFigure(page, token, "held-by-you").getByText("25.5000", { exact: true }).waitFor({ timeout: T });
    await rowFigure(page, token, "amount").getByText(amount(bal.a), { exact: true }).waitFor({ timeout: T });
    // Under its label, in the row's own words.
    const said = (await tokenRow(page, token).innerText()).replace(/\s+/g, " ").trim();
    if (!said.includes("Held by you 25.5000")) throw new Error(`the row says "${said}"`);
    await noFigure(page, token, "held-for-you");
    // (Back on the token's screen, where 3b.4 watches the payment leave.)
    await openToken(page, token);
    await heldBy(main(page), B, { what: "waiting" }).first().waitFor({ timeout: T });
    return said;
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
    console.log(`     B's socket: ${eventsSocket(b) ? describeFrames(eventsSocket(b)).slice(-300) : "none seen (the host's)"}`);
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
    // The token's terms address on its issuer's host (TERMS-PAGE.md): the token by its own name (this script named
    // it when it created it), else by its number.
    const termsId = Number(await panel.getAttribute("data-token"));
    const termsOf = called.has(termsId) ? called.get(termsId).slice(A.length + 1) : termsId;
    if (href !== `https://${A}.${root}/token/${termsOf}/terms`) throw new Error(`the link to the token's terms is ${href}`);
    if ((await link.getAttribute("target")) !== "_blank") throw new Error("the issuer's site would replace the wallet");
    if (await panel.locator("iframe, embed, object").count()) throw new Error("the panel embeds the issuer's page");
    await panel.getByRole("button", { name: "Accept this token", exact: true }).waitFor({ timeout: T });
    // THE TOKEN HAS AN ICON (A set it), AND B HAS NOT ACCEPTED THE TOKEN: nothing of the image is asked for. The
    // token's screen and its row of the list draw the lettered disc, and B's page has asked for no icon at all
    // since it opened (anybody can send anybody a token; its icon is a file its issuer chose).
    if (await page.locator('img[data-testid="token-icon-image"]').count()) throw new Error("an icon's image is drawn for a token B has not accepted");
    if ((b.iconsAsked ?? []).length) throw new Error(`B's page asked for the icon of a token B has not accepted: ${b.iconsAsked.join(", ")}`);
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
    // ACCEPTED: now the token's icon is asked for and drawn, in a box of fixed size, decoded off the page's own work.
    const image = main(page).locator('img[data-testid="token-icon-image"]').first();
    await image.waitFor({ timeout: T }).catch(() => {
        throw new Error("the icon of a token B has accepted is not drawn");
    });
    const drawn = await image.evaluate((el) => ({ width: el.getAttribute("width"), height: el.getAttribute("height"), decoding: el.getAttribute("decoding") }));
    if (drawn.width !== "36" || drawn.height !== "36" || drawn.decoding !== "async") throw new Error(`the icon's image is drawn as ${JSON.stringify(drawn)}`);
    if (!(b.iconsAsked ?? []).length) throw new Error("the icon of the accepted token was not asked for");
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
        // (step 0d), its fuel, and the fuel this script added. AND WHAT
        // THE BILLING SERVICE DID WITH B'S FUEL: a movement of the fuel
        // is listed as any other (nothing is left out of a page), so each
        // time the service took B's fuel into its credit is one more
        // entry, and on a network that bills there is at least one.
        const fuelUse = await list.locator("li", { hasText: "took your fuel into your credit" }).count();
        if (PSI && fuelUse < 1) throw new Error("no entry says that the billing service took B's fuel: is it left out?");
        const expected = HISTORY_N + 3 + (PSI ? 4 : 0) + fuelUse;
        if (after !== expected) throw new Error(`${after} entries after Load more, expected ${expected} (${fuelUse} of the fuel's own)`);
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
    // (None of it is B's own yet: the row has no line for B's balance.)
    if (await row.locator('[data-testid="token-amount"]').count()) throw new Error(`the other token went straight into B's balance: ${(await row.locator('[data-testid="token-amount"]').innerText()).trim()}`);
    await listsTokens(page, 2);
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
    await listsTokens(page, 1);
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
    // The row's figures: nothing is held for B, and B holds nothing for others, so it has a line of neither.
    await noFigure(page, token, "held-for-you");
    await noFigure(page, token, "held-by-you");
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

await step("3h.1", "one page for a desk and for a phone: wide, the four places are at the top of the side list and the token list stays beside whatever is open, with the open token marked; narrow, they are along the bottom and each screen has the window to itself; changing the width reloads nothing", b, async (page) => {
    const loads = b.loads;
    const bar = page.locator('[data-testid="tabbar"]');
    const beside = page.locator('main aside[data-testid="your-tokens"]');
    const fits = async (what) => {
        const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
        if (over > 0) throw new Error(`${what}: the page is ${over}px wider than the window`);
    };
    const wide = async () => {
        await page.setViewportSize(DESK);
        await page.locator('aside [data-testid="tabbar"]').waitFor({ timeout: T });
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
        if (await main(page).locator('[data-testid="page"]').getByRole("link", { name: "Wallet", exact: true }).count()) throw new Error("wide: a token's screen has a link back to a list that is beside it");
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
        // The list beside it shows the token's figures: B's own balance, and
        // no line for what is nothing (nothing is held for B or by B: 3h).
        await beside.locator(`[data-testid="token-row"][data-token="${token}"] [data-testid="token-amount"]`).waitFor({ timeout: T });
        for (const which of ["held-for-you", "held-by-you"])
            if (await beside.locator(`[data-testid="token-row"][data-token="${token}"] [data-testid="token-${which}"]`).count()) throw new Error(`wide: the list has a line of zeros (${which})`);
        // Under the list, the way to the tokens the account issues.
        await beside.locator('[data-testid="issued-tokens"]').getByRole("link", { name: "Create a token" }).waitFor({ timeout: T });
    };
    const narrow = async () => {
        await page.setViewportSize(PHONE);
        await page.locator('aside [data-testid="tabbar"]').waitFor({ state: "detached", timeout: T });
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
// (A tag is a number of 64 bits, which an action's JSON carries as its
// decimal digits in a text; "0": none.)
const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });
const escrow = (trustee, beneficiary, kind) => ({ trustee, beneficiary, kind, tag: "0" });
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
const custodian = readableName("tkc");
console.log(`names: ${kindOf(A)}; ${kindOf(B)}; ${kindOf(custodian)}`);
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
        const entry = card(page, "History").locator("li", { hasText: `Taken into your balance from ${custodian}` }).first();
        await entry.waitFor({ timeout: T });
        const text = (await entry.innerText()).replace(/\s+/g, " ");
        if (!text.includes("+")) throw new Error("the withdrawal is not shown as coming in: " + text);
        return text;
    });
    // Two holdings between the same two accounts, of one type, are told
    // apart by a tag: B takes the one B presses, and the other stays.
    // (A number that is no name's code: the page shows it by its digits,
    // and the row carries it as `data-tag`; the row without one has "0".)
    const TAG = 161;
    await liveStep("3f.4b", "the custodian holds 3 for B without a tag and 1 with one; B withdraws the tagged one, and exactly that one goes", b, async (page, { reloaded } = {}) => {
        if (!reloaded) {
            move(own(custodian), escrow(custodian, B, SAVINGS), 30000);
            move(own(custodian), { ...escrow(custodian, B, SAVINGS), tag: String(TAG) }, 10000);
        }
        await rowFigureIs(held(page, { tag: "0" }), "3.0000");
        const tagged = held(page, { tag: String(TAG) });
        await rowFigureIs(tagged, "1.0000");
        if ((await held(page).count()) !== 2) throw new Error(`${await held(page).count()} holdings are shown for B, not 2`);
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const file = await snap(b, "held-two-of-a-kind");
        await rowButton(tagged, "Withdraw").click();
        await toast(page, "It is in your balance");
        bal.b += 10000;
        await balanceIs(page, amount(bal.b));
        await tagged.waitFor({ state: "detached", timeout: T });
        await rowFigureIs(held(page, { tag: "0" }), "3.0000");
        // And the other, which has no tag.
        await rowButton(held(page, { tag: "0" }), "Withdraw").click();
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
        // Memo and data are in no row of an address: the transfer that
        // opened the escrow carries them in its entry of the history log,
        // which the service gives B, the bytes as they were sent, in B's
        // history of the token (the service takes no filter: every
        // entry of the page is looked at here).
        const kept = await askService(`{ history(user: "${B}", tokenId: ${token}) { edges { node { transfer { to data } } } } }`, await b.context.cookies(`${APP}/`));
        // (A transfer's data in an answer written as text: the list of its bytes' numbers.)
        const carried = JSON.stringify(ORDER_PJSON.match(/../g).map((pair) => parseInt(pair, 16)));
        let stored = [];
        try {
            stored = JSON.parse(kept.whole).data.history.edges.map((edge) => JSON.stringify(edge.node.transfer?.data));
        } catch {}
        if (!stored.includes(carried)) throw new Error("the history of the escrow does not have the data its opening transfer carried: " + kept.whole.replace(/\s+/g, " ").slice(0, 400));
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

    // A token its issuer has not named is called `<issuer>.#<number>`,
    // everywhere; and a token is taken by its issuer's name of it
    // wherever its number is.
    const issuer = readableName("tki");
    let sym = 0;
    let NAME = "";
    await step("3s.1", `an issuer, ${issuer}, makes a token, does not name it, and sends B 4.00`, b, async () => {
        cliAccount(issuer);
        const as = (service, method, data) => ({ sender: issuer, service, method, data });
        sym = pushed([as("tokens", "create", { precision: 2, max_issued: { value: 1000000 } })], "tokens", "create");
        if (!sym) throw new Error("the new token's number was not returned");
        NAME = `${issuer}.#${sym}`;
        cli.push([
            as("tokens", "mint", { token_id: sym, amount: { value: 50000 }, memo: "" }),
            as("tokens", "transfer", { token_id: sym, from: own(issuer), to: own(B), amount: { value: 400 }, memo: "not named", data: "", flags: 0, terms: 0 }),
        ]);
        return `token #${sym} is ${NAME}`;
    });
    await liveStep("3s.2", "what waits for B is named by the token's label, on the banner and on the list; B accepts and it is listed by that label", b, async (page, { reloaded } = {}) => {
        await banner(page).getByText(`${issuer} sent you 4.00 ${NAME}`).waitFor({ timeout: T });
        const row = tokenRow(page, sym);
        await rowFigure(page, sym, "held-for-you").getByText("4.00", { exact: true }).waitFor({ timeout: T });
        if ((await row.locator('[data-testid="token-name"]').innerText()).trim() !== NAME) throw new Error("the token is not called by its label on the list");
        if (!reloaded && b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        const file = await snap(b, "label-waits");
        await row.click();
        // A token B has not accepted: the panel names its issuer, and the
        // payment's button accepts the token with it.
        if ((await acceptPanel(page, sym).locator('[data-testid="token-issuer"]').innerText()).trim() !== issuer) throw new Error("the panel does not name the token's issuer");
        // (The button names the token by its label.)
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
    await step("3s.3", "the token's screen, Activity and the Send form call it by its label", b, async (page) => {
        if ((await main(page).locator('[data-testid="token-title"]').innerText()).trim() !== NAME) throw new Error("the token's screen does not name it by its label");
        const file = await snap(b, "label-token");
        await nav(page, "Activity");
        await card(page, "History").locator("li", { hasText: "not named" }).first().getByText(NAME).waitFor({ timeout: T });
        await nav(page, "Send");
        await chooseToken(page, page.locator("#send-token"), sym, NAME);
        if (!(await page.locator("#send-token").innerText()).includes(NAME)) throw new Error("the Send form does not name it by its label");
        if (b.loads) throw new Error(`the page was loaded again ${b.loads} time(s)`);
        await nav(page, "Wallet");
        return file;
    });
    await step("3s.4", "Request takes a token's name with its issuer where it takes a token's number, and says which token it found", a, async (page) => {
        await nav(page, "Request");
        await see(page, "Make a link that opens the payer's wallet");
        const entry = main(page).getByLabel("Token name or number");
        // Beside an open token (a wide window) the form starts with that
        // token chosen; a token is named by hand under "Another token".
        if (!(await entry.count())) {
            await page.locator("#request-token").click();
            await page.getByRole("option", { name: "Another token, or let them choose" }).click();
        }
        // By its issuer's name of it: A's own token, as this script named it.
        await entry.fill(tn(token));
        const found = main(page).locator('[data-testid="request-token-found"]');
        await found.getByText(tn(token), { exact: true }).waitFor({ timeout: T });
        const byName = new URL(await page.locator("#request-link").inputValue()).searchParams.get("token");
        if (byName !== String(token)) throw new Error(`the link names the token ${byName}`);
        const file = await snap(a, "request-by-name");
        // A number, with or without the sign, finds a token A holds none
        // of and has never been told about, and it is shown by its label.
        for (const typed of [`#${sym}`, String(sym)]) {
            await entry.fill(typed);
            await found.getByText(NAME, { exact: true }).waitFor({ timeout: T });
        }
        await entry.fill(`${issuer}.nosuch`);
        await see(page, "There is no such token.");
        await entry.fill("x 1");
        await see(page, "Enter a token's number, or what it is called, like psi or alice.gold.");
        if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
        return file;
    });
    // (Two steps where there was one, each asserting what its half did: the address by name is refused by the
    // wallet's site before the page is ever loaded, and the payment link is not about that.)
    await step("3s.5", "an address that names a token by what it is called goes on to the token's number: /token?token=<issuer>.<name> (a path names a token by its number: the site answers a dotted name in a path as a file's)", b, async (page) => {
        // The label is in the QUERY: opened as a document (a link from
        // anywhere), the site serves the page and the page goes on.
        // (The site's own answer to that address, asked as a document: read from the answer itself, since the
        // wallet's page hands the tab to Home as soon as it runs. An answer that sends the tab on, a visit the node
        // lets in first, is not it.)
        const address = `${APP}/token?token=${encodeURIComponent(tn(token))}`;
        const answered = b.tab.waitForResponse((r) => r.url() === address && r.request().isNavigationRequest() && (r.status() < 300 || r.status() >= 400), { timeout: 60000 });
        await page.goto(address);
        const opened = await answered;
        if (opened.status() !== 200) throw new Error(`/token?token=${tn(token)} was answered ${opened.status()}`);
        await page.waitForURL(`${APP}/token/${token}`, { timeout: 60000 });
        await main(page).locator('[data-testid="token-title"]', { hasText: tn(token) }).waitFor({ timeout: T });
        b.loads = 0;
    });
    await step("3s.5b", "a payment link written by hand names the token by its number", b, async (page) => {
        await page.goto(`${APP}/send?to=${issuer}&token=${sym}&amount=1.5&memo=back`);
        await see(page, "This is a payment request", 60000);
        await page.waitForFunction((name) => document.querySelector("#send-token")?.textContent?.includes(name), NAME, { timeout: T });
        const got = {
            to: await page.locator("#send-to").inputValue(),
            amount: await page.locator("#send-amount").inputValue(),
        };
        if (got.to !== issuer || got.amount !== "1.5") throw new Error("the form holds " + JSON.stringify(got));
        const file = await snap(b, "send-by-link");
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
/**
 * `p` presses a plain link of the wallet's page to another site of the network, and the address it names is asked for
 * as a document: by the tab itself (a wallet that is the tab's own document), or by Home for it. The page itself
 * moves nobody: in Home it is a frame, and the link is the person's own press, which the library hands to Home.
 *
 * HOME SHOWS ONE OF ITS APPS AT ONCE, and for a site that is not one of them (an account's own site, as the payee's
 * is here) asks once more, in its own words: "You were sent a link to <host>." and "Open it" (Home main.ts
 * `openFor`). That second press is made here and said in what is returned. A tab opened for it is closed.
 */
const followed = async (p, link, address) => {
    const had = new Set(p.context.pages());
    let got = false;
    const asked = p.context.waitForEvent("request", { predicate: (r) => r.isNavigationRequest() && r.url() === address, timeout: 60000 }).then(
        () => (got = true),
        () => {
            throw new Error(`the link was pressed and ${address} was not asked for in 60 s; the tab is at ${p.tab.url()}`);
        },
    );
    // (Not unhandled while the loop below is still looking.)
    asked.catch(() => {});
    await link.click();
    // (Home's one link to an account's own address: it opens that exact address in a tab of its own.)
    const openIt = p.tab.getByRole("link", { name: "Open it", exact: true });
    let again = "";
    const end = Date.now() + 60000;
    while (!got && Date.now() < end) {
        if (!again && (await openIt.isVisible().catch(() => false))) {
            const says = (await p.tab.locator("body").innerText()).replace(/\s+/g, " ").trim();
            const host = new URL(address).hostname;
            if (!says.includes(`You were sent a link to ${host}`)) throw new Error(`Home offers "Open it" and does not say it is for ${host}: "${says.slice(0, 200)}"`);
            await snap(p, "home-asks-before-a-site");
            await openIt.click();
            again = `, after Home's own "You were sent a link to ${host}." and "Open it"`;
        }
        await p.tab.waitForTimeout(200);
    }
    await asked;
    await p.tab.waitForTimeout(500);
    const opened = p.context.pages().filter((x) => !had.has(x));
    const where = opened.length ? "a tab of its own" : new URL(p.tab.url()).host === `home.${root}` ? "Home, in the same tab" : "the tab itself";
    for (const tab of opened) await tab.close().catch(() => {});
    return `${where}${again}`;
};
await step("3i.2", "B pays an invoice in the wallet: the page says Paid, stays, and has one link back to the payee's site that says what B did, which B presses; the payment is in B's history. Decline is that link too, and sends nothing", b, async (page) => {
    const back = `https://${A}.${root}/thanks?order=17`;
    await page.goto(`${APP}/invoice?to=${A}&token=${token}&amount=1.25&memo=order+17&return=${encodeURIComponent(back)}`);
    await main(page).locator('[data-testid="invoice-return"]').getByText(`you can go back to ${A}.${root}`).waitFor({ timeout: 60000 });
    await main(page).getByRole("button", { name: /^Pay 1\.2500/ }).click();
    // THE PAGE MOVES NOBODY: it says Paid and stays, with the one link, a plain anchor that names no window.
    const link = main(page).locator('[data-testid="invoice-back"]');
    await link.waitFor({ timeout: 60000 });
    bal.b -= 12500;
    const plain = async (anchor, address) => {
        const is = await anchor.evaluate((el) => ({ tag: el.tagName, href: el.getAttribute("href"), target: el.getAttribute("target") }));
        if (is.tag !== "A" || is.href !== address || is.target) throw new Error(`the way back is ${JSON.stringify(is)}, not a plain link to ${address}`);
    };
    await plain(link, `${back}&status=paid`);
    await main(page).locator('[data-testid="invoice-paid"]').getByText("Paid.").waitFor({ timeout: T });
    await page.waitForTimeout(1500);
    if (!(await link.isVisible())) throw new Error(`the page left by itself after Paid; the tab is at ${b.tab.url()}`);
    const file = await snap(b, "invoice-paid");
    const paid = await followed(b, link, `${back}&status=paid`);
    // The tab may be on its way out of the wallet (a wallet that is the tab's own document goes to the payee's
    // site, which for an account without one leads on to the sign-in page, and that page moves on once more by
    // itself as it loads). So the wallet is opened until the tab shows the wallet.
    const backToWallet = async (address) => {
        for (let tries = 1; ; tries++) {
            await page.goto(address);
            if (b.wallet.where()) return;
            if (tries === 4) throw new Error(`the tab is at ${b.tab.url()} after opening ${address} four times`);
            await page.waitForTimeout(500);
        }
    };
    // Back in the wallet: the balance is less by it and the history has it,
    // with what it was for.
    await backToWallet(`${APP}/token/${token}`);
    await balanceIs(page, amount(bal.b), 60000);
    await card(page, "History").locator("li", { hasText: "order 17" }).first().waitFor({ timeout: T });
    // Declining is the same link, saying so, and sends nothing.
    await page.goto(`${APP}/invoice?to=${A}&token=${token}&amount=2&memo=no+thanks&return=${encodeURIComponent(back)}`);
    const no = main(page).locator('[data-testid="invoice-decline"]');
    await no.waitFor({ timeout: 60000 });
    await plain(no, `${back}&status=declined`);
    const declined = await followed(b, no, `${back}&status=declined`);
    await backToWallet(`${APP}/token/${token}`);
    await balanceIs(page, amount(bal.b), 60000);
    b.loads = 0;
    return `Paid, then the link: ${back}&status=paid asked for in ${paid}; Decline: ${back}&status=declined in ${declined}; ${file}`;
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
        // Opened by its address: the page says that a link filled it.
        await part(page, "by-link").getByText("The link you opened filled in this form. Check who will hold it and how much before you deposit.").waitFor({ timeout: T });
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
        // The token's figure on the LIST is on the Wallet screen: in a
        // narrow window a token's screen has the window to itself and the
        // list is not on it (step 3h.1), so the walk goes there first, as
        // every other check of that figure does.
        await nav(page, "Wallet");
        await noFigure(page, token, "held-for-you");
        b.loads = 0;
        return file;
    });
}

// N. AN ACCOUNT WHOSE NAME IS HASHED IS SHOWN BY ITS SPELLING (gofractally/psibase#2608).
// THE ACCEPTANCE TEST OF THE NAME RESOLVER. The number of such an account reads back as `#` and thirteen letters,
// and only the Accounts service knows its spelling: whatever a page shows of it has to be the spelling, wherever
// the text came from (a row's account, a sentence the wallet's plugin wrote, the history). UNTIL A RESOLVER DOES
// THAT FOR EVERY PLACE, STEPS OF THIS GROUP ARE RED: they are printed as every other step is, counted apart in the
// last lines, and fail the run only with RESOLVER=1. They are not to be taken out to make a run pass.
const keeper = hashedName("tkh");
console.log(`names: ${kindOf(keeper)}: the hashed keeper of group N`);
const acceptance = async (id, label, p, fn) => {
    const ok = await step(id, label, p, fn, true);
    results[results.length - 1].resolver = true;
    return ok;
};
{
    const asKeeper = (method, data) => cli.push([{ sender: keeper, service: "tokens", method, data }]);
    const kept = (page) => heldFor(main(page), keeper, { what: "holding" });
    const paid = await acceptance("N.1", `a keeper whose name is hashed, ${keeper}, accepts the token and is sent 3 by A, who types its spelling: the wallet takes the name, and A's history says who it went to by that spelling`, a, async (page) => {
        cliAccount(keeper);
        asKeeper("accept", { token_id: token });
        asKeeper("setState", { token_id: token, state: 1 });
        // (A's balance of the token is read on the token's own screen, before and after: the home screen may show another token's.)
        await openToken(page, token);
        const figure = async () => Number((await main(page).locator('[data-testid="token-balance"]').innerText()).replace(/,/g, ""));
        const before = await figure();
        await send(a, keeper, "3", "to a hashed name");
        bal.a -= 30000;
        await openToken(page, token);
        await balanceIs(page, (before - 3).toLocaleString("en-US", { minimumFractionDigits: 4, maximumFractionDigits: 4 }));
        await nav(page, "Activity");
        // (The entry of this payment, found by its memo once the list is there.)
        const entry = card(page, "History").locator("li").filter({ hasText: "to a hashed name" }).first();
        await entry.waitFor({ timeout: T });
        const text = (await entry.innerText()).replace(/\s+/g, " ");
        if (text.includes(numberText(keeper))) throw new Error(`A's Activity names the account by its number: "${text}"`);
        if (!text.includes(keeper)) throw new Error(`A's Activity does not name ${keeper}: "${text}"`);
        await nav(page, "Wallet");
    });
    if (paid) {
        // (The sentence is the wallet page's, worded from the entry's accounts and the user the plugin's answer names:
        // lib/activity. With HASHED_USER=1 A's own name is hashed, and the entry is A's by the account's NUMBER.)
        await acceptance("N.3", `A's history words that payment as A's own, "Sent to ${keeper}": the user's own sentence (with HASHED_USER=1 the user's name is hashed too), naming the hashed keeper by its spelling`, a, async (page) => {
            await nav(page, "Activity");
            const entry = card(page, "History").locator("li").filter({ hasText: "to a hashed name" }).first();
            await entry.waitFor({ timeout: T });
            const text = (await entry.innerText()).replace(/\s+/g, " ");
            if (!text.includes(`Sent to ${keeper}`)) throw new Error(`A's own payment is not worded as A's ("Sent to ${keeper}"): "${text}"`);
            if (numberText(A) !== A && text.includes(numberText(A))) throw new Error(`A's Activity names A by its number: "${text}"`);
            await nav(page, "Wallet");
        });
        await acceptance("N.2", "the hashed keeper holds 2 for B that B may not take: B's row names the keeper by its spelling, and so does the sentence that says who moves it", b, async (page) => {
            asKeeper("setOffer", { token_id: token, kind: LOCKED, terms: TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS });
            asKeeper("transfer", { token_id: token, from: own(keeper), to: escrow(keeper, B, LOCKED), amount: { value: 20000 }, memo: "kept", data: "", flags: 0, terms: 0 });
            try {
                await nav(page, "Wallet");
                await rowFigure(page, token, "held-for-you").getByText("2.0000", { exact: true }).waitFor({ timeout: T });
                await tokenRow(page, token).click();
                const shown = (await main(page).innerText()).replace(/\s+/g, " ");
                if (shown.includes(numberText(keeper))) throw new Error(`the token's screen names the keeper by its number, ${numberText(keeper)}: "${shown.slice(shown.indexOf("HELD FOR YOU"), shown.indexOf("HELD FOR YOU") + 220)}"`);
                await kept(page).locator('[data-testid="row-party"]').getByText(keeper, { exact: true }).waitFor({ timeout: T });
                await kept(page).locator('[data-testid="row-note"]').getByText(`only @${keeper} moves it`).waitFor({ timeout: T });
                return await snap(b, "hashed-keeper");
            } finally {
                // Whatever was shown, the 2 go back to the keeper: the steps after this group count on B being held nothing.
                try {
                    asKeeper("transfer", { token_id: token, from: escrow(keeper, B, LOCKED), to: own(keeper), amount: { value: 20000 }, memo: "back", data: "", flags: 0, terms: 0 });
                    await nav(page, "Wallet");
                    await noFigure(page, token, "held-for-you");
                } catch (e) {
                    console.log(`     (the keeper's 2 could not be taken back: ${e.message.split("\n")[0]})`);
                }
            }
        });
    } else {
        results.push({ id: "N.3", label: "A's history words the payment as A's own: not walked, the keeper was not paid (N.1)", ok: false, out: "not walked", resolver: true });
        console.log("FAIL N.3 not walked: the keeper was not paid (N.1)");
        results.push({ id: "N.2", label: "the hashed keeper holds 2 for B: not walked, the keeper was not paid (N.1)", ok: false, out: "not walked", resolver: true });
        console.log("FAIL N.2 not walked: the keeper was not paid (N.1)");
        if (FIRST_FAIL && process.env.RESOLVER === "1") await endAtFirstFail("N.2");
    }
}

// What the wallet draws only for somebody who is signed in: a token's row, an amount, a token's groups.
const WALLET_OF_SOMEBODY = '[data-testid="token-row"], [data-testid="token-amount"], [data-testid="token-balance"], [data-testid="balance-groups"], [data-testid="your-tokens"]';
/**
 * What a person can read in a tab: the text of its document and of every frame in it (the wallet is the tab's own
 * document on one network and a frame of Home's on another), and how many parts of a signed-in wallet are drawn
 * anywhere in it.
 */
const readTab = async (tab) => {
    let text = "";
    let drawn = 0;
    for (const frame of tab.frames()) {
        if (frame.isDetached()) continue;
        text += " " + (await frame.locator("body").innerText({ timeout: 2000 }).catch(() => ""));
        drawn += await frame.locator(WALLET_OF_SOMEBODY).filter({ visible: true }).count().catch(() => 0);
    }
    return { text, drawn };
};
/**
 * What the tab shows of `who`, as a person reads it: "" when it shows nobody signed in and nothing of theirs. Nobody
 * signed in is one of three pages: the wallet with "Log in" on it; the supervisor's sign-in page (where a chain sends
 * a visitor without a session, and where Home takes one; it lists the accounts this browser knows, so the name alone
 * is no finding THERE); or Home of nobody, its "Welcome" with "Sign in" and no account (where Home's own "Sign out"
 * leaves the tab). `secrets`: figures and memos of `who` that no signed-out page shows.
 */
const stillShown = async (tab, who, secrets) => {
    const at = new URL(tab.url());
    const { text, drawn } = await readTab(tab);
    if (drawn) return `${drawn} part(s) of a signed-in wallet (${text.replace(/\s+/g, " ").slice(0, 120)})`;
    // (As rendered: the wallet's headings are drawn in capitals, so the comparison ignores case.)
    const heading = /your tokens|waiting for you/i.exec(text);
    if (heading) return `the heading "${heading[0]}"`;
    const secret = secrets.find((x) => text.includes(x));
    if (secret) return `"${secret}"`;
    if (at.host === `supervisor.${root}` && at.pathname === "/sign-in.html") return "";
    if (at.host === `home.${root}`) {
        // HOME OF NOBODY: no frame of the wallet, no account's name, and Home's own way in.
        if (tab.frames().some((f) => !f.isDetached() && f.url().startsWith(`${APP}/`))) return "Home with a frame of the wallet in it";
        if (text.includes(who)) return `the account's name, ${who}, in Home`;
        if (!(await tab.locator("#welcome").getByRole("button", { name: "Sign in", exact: true }).isVisible().catch(() => false))) return 'Home without its "Welcome" and "Sign in" (Home of nobody has them)';
        return "";
    }
    if (at.host !== `tokens.${root}`) return `a page of ${at.host}${at.pathname}, which is neither the wallet, nor Home, nor the sign-in page`;
    if (text.includes(who)) return `the account's name, ${who}`;
    if (!(await tab.getByRole("button", { name: "Log in", exact: true }).first().isVisible())) return 'no "Log in" (the wallet of nobody has one)';
    return "";
};
/** Waits until the tab shows nobody signed in and nothing of `who`'s; says what it still shows if it does not get there. */
const showsSignedOut = async (tab, who, secrets, wait = T) => {
    const until = Date.now() + wait;
    let shown;
    do {
        // (A page that is on its way somewhere cannot be read: looked at again.)
        shown = await stillShown(tab, who, secrets).catch((e) => `a page that could not be read (${e.message.split("\n")[0].slice(0, 80)})`);
        if (!shown) return;
        await tab.waitForTimeout(250);
    } while (Date.now() < until);
    const at = new URL(tab.url());
    throw new Error(`the page (${at.host}${at.pathname}) is not signed out: it shows ${shown}`);
};

await step("3g.1", "a visitor who is not signed in is given no private data", null, async () => {
    const context = await browser.newContext({ viewport: VIEW, colorScheme: "dark" });
    const page = await context.newPage();
    await appIn(page, "tokens", root).asPage().goto(`${APP}/history`);
    // (Not "networkidle": the host's frame keeps a worker that Playwright
    // never reports as finished. Nobody signed in is the wallet saying "Log in", or the sign-in page, where the
    // node, the wallet's hand-over to Home, and Home each send a visitor: `stillShown`.)
    await showsSignedOut(page, B, ["lunch on friday", amount(bal.b)]);
    await page.waitForTimeout(1500);
    const { text } = await readTab(page);
    for (const secret of [B, A, "lunch on friday", amount(bal.b)])
        if (text.includes(secret)) throw new Error(`a signed-out page shows "${secret}"`);
    await page.screenshot({ path: `${shots}/${String(++shotNo).padStart(2, "0")}-V-signed-out.png`, fullPage: true });
    const w = await askService(`{ mine(user: "${B}") { edges { node { tokenId amount } } } }`);
    const h = await askService(`{ history(user: "${B}") { edges { node { transfer { amount memo } } } } }`);
    for (const r of [w, h]) if (/"amount"|lunch/.test(r.body)) throw new Error("a private query was answered: " + r.body);
    // And it is refused for what it asks, not for how it is written: by
    // the node, which asks a visitor with no session to sign in before
    // the service is reached, or by the service.
    if (!/sign-in required|permission denied/.test(w.body)) throw new Error("the wallet query was not refused as private: " + w.body.slice(0, 200));
    const where = new URL(page.url());
    await context.close();
    return `page is ${where.host}${where.pathname}; wallet query -> ${w.status} ${w.body.slice(0, 90)}; history query -> ${h.status}`;
});

/**
 * `p` signs out where a person does: in Home's account menu ("Sign out") where the wallet is shown in Home, which is
 * where the account is shown and left (the wallet draws no header of its own there); in the wallet's own account
 * menu ("Log out") where the wallet is the tab's own document. And is signed out:
 *   (0) the page that was pressed in does not say nobody is signed in ("Log in") while the browser's session is
 *       still answered: asked by that page itself, of its own host, at the moment it draws "Log in";
 *   (a) the page shows nobody signed in and nothing of theirs;
 *   (b) the wallet query, sent with every cookie the browser has left for the wallet's host, is refused;
 *   (c) the wallet loaded again still shows nobody signed in.
 */
const logOut = async (p, who) => {
    const page = p.page;
    // What is theirs on the page now, which must be gone: the figures as they are drawn.
    await main(page).locator('[data-testid="token-amount"]').first().waitFor({ timeout: T });
    const figures = [...new Set((await page.locator('[data-testid="token-amount"]').allInnerTexts()).map((x) => x.trim()).filter((x) => /[1-9]/.test(x)))];
    if (!figures.length) throw new Error(`before logging out the wallet shows no amount of ${who}'s`);
    const secrets = [...figures, "lunch on friday", "after sign-out"];
    const mine = `{ mine(user: "${who}") { edges { node { tokenId amount } } } }`;
    p.saidNobody.length = 0;
    await page.evaluate((query) => {
        const look = () => {
            if (![...document.querySelectorAll("button")].some((b) => b.textContent.trim() === "Log in")) return;
            seen.disconnect();
            fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, credentials: "include", cache: "no-store" }).then(
                async (r) => window.__e2eSaidNobody(`${r.status} ${(await r.text()).replace(/\s+/g, " ").slice(0, 200)}`),
                (e) => window.__e2eSaidNobody(`not answered: ${e}`),
            );
        };
        const seen = new MutationObserver(look);
        seen.observe(document.body, { childList: true, subtree: true });
    }, mine);
    const inHome = p.wallet.where() === "home";
    if (inHome) {
        await p.tab.getByRole("button", { name: new RegExp(`^Your account: ${who}`) }).click();
        await p.tab.getByRole("button", { name: /^(Sign out|Log out)$/ }).first().click();
    } else {
        await page.getByRole("button", { name: "Account menu" }).click();
        await page.getByRole("menuitem", { name: "Log out", exact: true }).click();
    }
    await showsSignedOut(p.tab, who, secrets);
    const early = p.saidNobody.find((answer) => /"amount"/.test(answer));
    if (early) throw new Error(`the page said nobody is signed in ("Log in") while the session was still good: its own wallet query was answered ${early}`);
    const first = new URL(p.tab.url());
    const r = await askService(mine, await p.context.cookies(`${APP}/`));
    if (/"amount"/.test(r.body)) throw new Error(`the page shows nobody signed in, but the wallet query with the cookies the browser has left is still answered: ${r.body}`);
    if (!/sign-in required|permission denied/.test(r.body)) throw new Error("the wallet query was not refused as private: " + r.body.slice(0, 200));
    await page.goto(`${APP}/`);
    await showsSignedOut(p.tab, who, secrets);
    // (Not for a moment only: a page that enters by itself does so within this.)
    await page.waitForTimeout(2500);
    await showsSignedOut(p.tab, who, secrets, 0);
    const again = new URL(p.tab.url());
    return `signed out in ${inHome ? "Home's account menu" : "the wallet's own account menu"}; page is ${first.host}${first.pathname}; wallet query with what cookies are left -> ${r.status} ${r.body.slice(0, 80)}; the wallet's address opened again: ${again.host}${again.pathname}`;
};

// A COLD TAB: the wallet's document is loaded afresh and nothing is sent from it before the press. (The supervisor's
// frame under such a page has loaded none of what its sign-out needs; under a page that has just sent a transaction
// it has, which is step 3g.4's case.)
await step("3g.2", "B loads the wallet afresh and, having done nothing else there, signs out from the account menu (Home's, where the wallet is shown in Home): the tab shows nobody signed in and nothing of B's, the wallet query with the cookies the browser has left is refused, and the wallet's address opened again still shows nobody", b, async (page) => {
    await page.goto(`${APP}/`);
    await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
    await snap(b, "before-log-out");
    return `${await logOut(b, B)}; ${await snap(b, "signed-out")}`;
});

const signedOutAt = Date.now();
await step("3g.3", "after B signed out, A's page still follows the chain with no reload, and B's tab opens no socket to x-events and shows nothing of B's", a, async (page) => {
    // B accepts this token automatically, so this changes B's balance: an event of B's.
    await send(a, B, "1", "after sign-out");
    bal.a -= 10000;
    await see(page, amount(bal.a));
    if (a.loads) throw new Error(`A's page was loaded again ${a.loads} time(s)`);
    await b.page.waitForTimeout(3000);
    // (What a page is SENT is the host's frame's now, not the page's: the
    // wallet's client plugin holds the subscription. What can be seen of
    // B's tab: it opened no socket since, and it shows nothing of B's.)
    const opened = b.opened.filter((o) => o.t > signedOutAt && o.url.includes("x-events."));
    if (opened.length) throw new Error(`${opened.length} socket(s) to x-events were opened in B's tab after B signed out`);
    // (As a person reads B's tab: nobody signed in, no part of a wallet, none of B's figures or memos.)
    await showsSignedOut(b.tab, B, [amount(bal.b), "after sign-out", "lunch on friday"], 0);
    return "A's page followed the transfer with no reload; B's tab opened no socket and shows nothing of B's";
});

await step("4L.2", "over the whole run, with everything each of the two was shown of what the other did (a payment that arrived, what waits, the newest entry of Activity) and of what they did themselves, neither page read a list, a history or a token with a call: every such answer came by a live query", null, async () => {
    const told = [];
    for (const p of [a, b]) {
        const { calls, live } = askedOf(p);
        if (!live) throw new Error(`${p.label}'s pages opened no live query`);
        if (calls.length) throw new Error(`${p.label}'s pages read with a call ${calls.length} time(s): ${[...new Set(calls)].join(", ")}`);
        told.push(`${p.label}: ${live} live queries, ${p.asked.filter((x) => x.asked === "call").length} calls (commands, forms, the issuer's lists), none of them a read of the wallet's`);
    }
    return told.join("; ");
});

/** The supervisor's host frame of a tab: its own document's (the wallet's page at its own address, or Home, which carries what the wallet's page asks). */
const hostFrameOf = (tab) => tab.frames().find((f) => f.parentFrame() === tab.mainFrame() && f.url().startsWith(`https://supervisor.${root}/host.html`));
/**
 * Says where the host of `p`'s pages lives from the next load on: in the frame itself (`true`), as in a browser with
 * no SharedWorker (Supervisor host/frame.ts), or where it does by itself. What a host in the frame asks of the node
 * is the page's own request, which the walk can answer in the node's place. THE FRAME IS GIVEN A BROWSER WITH NO
 * SharedWorker, which is the case itself, by a document script of the tab that is there only while a step asks for
 * it: added and taken away over the tab's own session with the browser.
 *
 * NO STORAGE IS READ FOR IT. Until gofractally/psibase#2933 this was a switch in the frame's localStorage, read in
 * every host frame as its document was made. A document script that reads localStorage there, then, is given an
 * EMPTY store in a new tab about one time in three (headless Chromium), and the document keeps that store: the frame
 * says nobody is signed in and its requests go out with no token. (Nor the frame's own `?host=frame`, written into
 * its address as it starts: under Home that crashes the tab in Chromium as Home is loaded again, before anything of
 * the host has run.)
 */
const NO_SHARED_WORKER = `if (window.top !== window && window.location.pathname === "/host.html" && window.location.hostname.startsWith("supervisor.")) Object.defineProperty(window, "SharedWorker", { value: undefined, configurable: true, writable: true });`;
const hostInFrame = async (p, on) => {
    if (on && !hostFrameOf(p.tab)) throw new Error("the page has no host frame of the supervisor's");
    if (!p.hostSwitch) {
        // (A session of its own with the tab. Its `Page` is switched on first: a document script added over a
        // session that has not done so is kept and never run.)
        p.hostSwitch = { cdp: await p.context.newCDPSession(p.tab), script: undefined };
        await p.hostSwitch.cdp.send("Page.enable");
    }
    const { cdp } = p.hostSwitch;
    if (on && !p.hostSwitch.script) p.hostSwitch.script = (await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: NO_SHARED_WORKER })).identifier;
    if (!on && p.hostSwitch.script) {
        await cdp.send("Page.removeScriptToEvaluateOnNewDocument", { identifier: p.hostSwitch.script });
        p.hostSwitch.script = undefined;
    }
};
await step("4L.3", "the wallet's client plugin cannot be had (the node does not give its file): the page says that the wallet could not be loaded, why, and offers Try again; it is not blank and not an endless skeleton. Once the node gives the file, Try again shows the wallet, live, with no reload", a, async (page) => {
    let refuse = true;
    const asked = [];
    const answer = async (route) => {
        asked.push(refuse ? 503 : 200);
        return refuse ? route.fulfill({ status: 503, contentType: "text/plain", body: "not now" }) : route.continue();
    };
    const file = `https://tokens.${root}/client/client-plugin.wasm`;
    await a.context.route(file, answer);
    await hostInFrame(a, true);
    try {
        await page.reload();
        a.loads = 0;
        const failed = main(page).locator('[data-testid="wallet-failed"]');
        await failed.waitFor({ timeout: 60000 });
        if (!asked.length) throw new Error("the plugin's file was not asked for where the walk could answer");
        const said = (await failed.innerText()).replace(/\s+/g, " ");
        if (!said.includes("Your wallet could not be loaded.")) throw new Error(`the page says: ${said}`);
        if (!/client plugin|503/.test(said)) throw new Error(`the page does not say why: ${said}`);
        // (A page of the wallet is drawn only once there is a wallet: the place they are all drawn in.)
        if (await main(page).locator('[data-testid="page"]').count()) throw new Error("a wallet is shown beside the failure");
        const shot = await snap(a, "wallet-failed");
        // The node gives the file again: the person presses, and the wallet is there.
        refuse = false;
        await failed.getByRole("button", { name: "Try again" }).click();
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: 60000 });
        await main(page).locator('[data-testid="page"]').waitFor({ timeout: T });
        await failed.waitFor({ state: "detached", timeout: T });
        if (a.loads) throw new Error(`the page was loaded again ${a.loads} time(s)`);
        return `"${said.slice(0, 160)}"; then the wallet, live, after Try again (the file was asked for ${asked.length} time(s)); ${shot}`;
    } finally {
        await a.context.unroute(file, answer).catch(() => undefined);
        await hostInFrame(a, false).catch(() => undefined);
        // (Back to the host every other step has: the page is loaded again.)
        await page.reload();
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: 60000 }).catch(() => undefined);
        a.loads = 0;
    }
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
await step("4.1", "loading the wallet again asks for no legacy plugin file and no list of plugin versions: the page uses only the host", a, async (page) => {
    const wasm = [];
    const versions = [];
    const seen = (r) => {
        const url = r.url();
        if (r.method() === "GET" && /\/plugin\.wasm(\?|$)/.test(url)) wasm.push(url);
        if (r.method() === "POST" && url.includes("//sites.") && url.includes("/plugin-hashes")) versions.push(url);
    };
    page.on("request", seen);
    try {
        await page.reload();
        await page.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
        await main(page).locator('[data-testid="balance-groups"], [data-testid="your-tokens"]').first().waitFor({ timeout: T });
        await page.waitForTimeout(3000);
    } finally {
        page.off("request", seen);
    }
    if (wasm.length) throw new Error(`${wasm.length} legacy plugin file(s) were asked for: ${wasm[0]}`);
    if (versions.length) throw new Error(`sites was asked ${versions.length} time(s) for plugin versions`);
    return "0 legacy plugin files, 0 questions to sites";
});

// A WARM TAB: the same press in a page that has just sent a transaction (3g.2 is the cold one).
await step("3g.4", "A, who has just sent from this page, signs out from the account menu (Home's, where the wallet is shown in Home): the tab shows nobody signed in and nothing of A's, the wallet query with the cookies the browser has left is refused, and the wallet's address opened again still shows nobody", a, async (page) => {
    await send(a, B, "1", "before A leaves");
    await nav(page, "Wallet");
    return `${await logOut(a, A)}; ${await snap(a, "signed-out")}`;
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

// The name resolver's acceptance steps (group N) are counted apart: red until the resolver exists, and part of the
// run's verdict only with RESOLVER=1.
const strict = process.env.RESOLVER === "1";
const acceptanceSteps = results.filter((r) => r.resolver);
const acceptanceRed = acceptanceSteps.filter((r) => !r.ok);
const counted_ = strict ? results : results.filter((r) => !r.resolver);
const failed = counted_.filter((r) => !r.ok);
console.log(`\n${counted_.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
if (!strict)
    console.log(`name resolver's acceptance (group N, not in the count above): ${acceptanceSteps.length - acceptanceRed.length} of ${acceptanceSteps.length} hold${acceptanceRed.length ? "; RED: " + acceptanceRed.map((r) => r.id).join(", ") + " (expected until every place shows a hashed account by its spelling)" : ""}`);
console.log(`accounts: ${A}, ${B}; token #${token}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
