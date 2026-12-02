// The home page's feed of installed apps (gofractally/psibase#2311), end to
// end in Chromium with virtual passkeys against a running node.
//
// It drives the common-lib API from a HARNESS PAGE of the home page's
// origin (https://www.<root>) and, for the refusal, of the tokens2 origin
// and of the older homepage's: a small document the NODE serves at every
// app's origin to anybody, with no content policy and no script of its own
// (/common/chainid, a line of JSON), in which this script runs the
// harness's code as the document is made (an init script). Nothing is
// installed on the chain and no constant is overridden: the supervisor is
// the built one and sees a page whose origin is www.<root>; common-lib is
// the one the node serves (/common/common-lib.js).
//
// NO REQUEST OF THE BROWSER IS ROUTED THROUGH THIS SCRIPT. It used to
// answer the harness's document and common-lib's files itself. These pages
// have the legacy supervisor's frame, whose requests to the node are
// synchronous on the page's own thread; a request routed through a script
// waits in the browser until the script lets it go, and one of that kind
// made as its page is being left is never let go: the tab stops answering
// (found in host-only-menu.mjs, where it happened about once in ten runs;
// it was not seen here). A document the node serves also needs no browser
// flag for Chrome's local-network check.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node live-apps.mjs [port] [nameA] [nameB]
//
// A signs up at the home page and signs in to the token wallet; B signs up
// at the wallet, makes a token and sends A some. Every step asserts what it
// says and prints PASS or FAIL.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { findCli } from "../../../Tokens2/ui/e2e/chain-cli.mjs";

const pwHome =
    process.env.PLAYWRIGHT_CORE ??
    path.join(os.homedir(), "psibase-page-load/tools/page-load");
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
const A = process.argv[3] ?? `lva${rand()}`;
const B = process.argv[4] ?? `lvb${rand()}`;
const root = `psibase.localhost:${port}`;
const WALLET = `https://tokens2.${root}`;
const SUPERVISOR = `https://supervisor.${root}`;
const shots = process.env.SHOTS ?? "/tmp/live-apps-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });

const HOME = `https://www.${root}`;
// The older homepage app is served under the network's name.
const api = await request.newContext({ ignoreHTTPSErrors: true });
const moved = await api.get(`https://homepage.${root}/`, { maxRedirects: 0 });
const OLD_HOME = new URL(moved.headers()["location"] ?? `https://homepage.${root}/`).origin;

// Which document is the harness: one the node serves at every app's origin.
const HARNESS_PATH = "/common/chainid";
/** The harness's code, run in the page as its document is made. */
const HARNESS = (harnessPath) => {
    if (window.top !== window || window.location.pathname !== harnessPath) return;
    window.feeds = [];
    window.feedError = null;
    import("/common/common-lib.js").then(({ getSupervisor }) => {
        const sup = getSupervisor();
        window.sup = sup;
        window.startFeed = () => {
            window.stopFeed = sup.subscribeLiveApps(
                (feed) => window.feeds.push(feed),
                (message) => (window.feedError = message),
            );
        };
        window.call = (service, intf, method, params, plugin) =>
            sup.functionCall({ service, plugin, intf, method, params }, { enabled: false, returnPath: "/" });
        window.harnessReady = true;
    });
};

const person = async (label) => {
    const context = await browser.newContext({
        viewport: { width: 1100, height: 900 },
        colorScheme: "dark",
    });
    const p = { context, label, log: [], opened: [], posted: [], frames: [] };
    // Every WebSocket any frame constructs, and every message a top-level
    // page is sent by the supervisor.
    await context.exposeBinding("__e2eNote", ({ page, frame }, note) => {
        const from = { main: frame === page.mainFrame(), host: new URL(frame.url()).host };
        if (note.ws) p.opened.push({ ...from, url: note.ws });
        else if (from.main) p.posted.push({ ...note, host: from.host });
    });
    await context.addInitScript(() => {
        window.WebSocket = new Proxy(window.WebSocket, {
            construct(target, args) {
                window.__e2eNote?.({ ws: String(args[0]) });
                return new target(...args);
            },
        });
        window.addEventListener("message", (e) => {
            let text;
            try {
                text = JSON.stringify(e.data);
            } catch {
                text = String(e.data);
            }
            window.__e2eNote?.({ origin: e.origin, text });
        });
    });
    // The harness, on whichever origin its document is opened.
    await context.addInitScript(HARNESS, HARNESS_PATH);
    p.newPage = async () => {
        const page = await context.newPage();
        if (process.env.DEBUG) {
            page.on("console", (m) => console.log(`  [${label}] ${m.type()} ${m.text().slice(0, 400)}`));
            page.on("framenavigated", (f) => console.log(`  [${label}] nav ${f.url().slice(0, 160)}`));
            page.on("pageerror", (e) => console.log(`  [${label}] pageerror ${e.message}`));
        }
        page.on("console", (m) => p.log.push(`console.${m.type()} ${m.text().slice(0, 300)}`));
        page.on("pageerror", (e) => p.log.push(`pageerror ${e.message.slice(0, 300)}`));
        page.on("response", (r) => {
            if (r.status() >= 400) p.log.push(`http ${r.status()} ${r.url().slice(0, 200)}`);
        });
        // What the supervisor's socket sends and is sent.
        page.on("websocket", (ws) => {
            if (!ws.url().includes("x-events.")) return;
            ws.on("framesent", (f) => p.frames.push({ page, dir: "out", data: Buffer.from(f.payload) }));
            ws.on("framereceived", (f) => p.frames.push({ page, dir: "in", data: Buffer.from(f.payload) }));
        });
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
        return page;
    };
    p.page = await p.newPage();
    return p;
};

const results = [];
const step = async (id, label, p, fn) => {
    try {
        // A call the supervisor never answers must not hang the run.
        let timer;
        const out = await Promise.race([
            fn(p?.page),
            new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("no end after 150 s")), Number(process.env.STEP_MS ?? 150000)))),
        ]).finally(() => clearTimeout(timer));
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = String(e.message ?? e).split("\n")[0];
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.page.url()}  (${file})`);
            for (const l of [...new Set(p.log)].slice(-Number(process.env.LOG_LINES ?? 10))) console.log("     " + l);
        }
        return false;
    }
};
const check = (condition, message) => {
    if (!condition) throw new Error(message);
};

/**
 * Goes to `url` and answers whatever the sign-in page asks until the
 * browser is on `url`'s host: creating the account `name` if it does not
 * exist on this device, choosing it if it does.
 */
const enter = async (page, url, name, host = new URL(url).host) => {
    await page.goto(url);
    const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
    const end = Date.now() + 120000;
    const did = new Set();
    const once = async (what, run) => {
        if (did.has(what)) return false;
        did.add(what);
        await run();
        return true;
    };
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${[...did].join(", ")}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible("#signin"))) {
            await page.waitForTimeout(500);
            if (new URL(page.url()).host === host) return;
        }
        if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        } else if (await visible("#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("login", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        } else if (await visible("#acct-create:not([disabled])")) {
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};

/** Opens the harness on `origin` in a new page of `p` and waits for it. */
const harness = async (p, origin) => {
    const page = await p.newPage();
    await page.goto(origin + HARNESS_PATH);
    await page.waitForFunction(() => window.harnessReady === true, null, { timeout: 30000 });
    return page;
};
const lastFeed = (page) => page.evaluate(() => window.feeds.at(-1) ?? null);
const waitFeed = (page, test, arg, timeout = 90000) =>
    page.waitForFunction(test, arg, { timeout, polling: 200 });

// ---------------------------------------------------------------------

const a = await person("A");
const b = await person("B");

if (
    !(await step("0a", `A signs up as ${A} for the home page (${HOME}), through the sign-in page`, a, async (page) => {
        // Nothing is served at www yet, so the visitor is not sent to sign
        // in from there: the sign-in page is opened for it directly.
        const signIn = `${SUPERVISOR}/sign-in.html?app=www&path=${encodeURIComponent(HARNESS_PATH)}`;
        await enter(page, signIn, A, new URL(HOME).host);
    })) ||
    !(await step("0b", `A signs in to the token wallet on the same device`, a, async (page) => {
        await enter(page, `${WALLET}/`, A);
        await page.locator("main").getByText("Your tokens").first().waitFor({ timeout: 60000 });
    })) ||
    !(await step("0c", `B signs up as ${B} at the token wallet`, b, async (page) => {
        await enter(page, `${WALLET}/`, B);
        await page.locator("main").getByText("Your tokens").first().waitFor({ timeout: 60000 });
    }))
) {
    console.log("Nobody can go on: stopping.");
    await browser.close();
    process.exit(1);
}

// On a network that bills from its boot, somebody who signs up starts with
// 100.0000 of the network's token and a buffer of fuel. The two people of
// this script are given more fuel from the treasury, so that it tests the
// page and not what fuel costs (Tokens2/ui/e2e/chain-cli.mjs).
const cli = findCli(port);
if (cli?.networkToken()) {
    cli.fuel(A);
    cli.fuel(B);
}

let home;
await step("1", "the installed list starts as [tokens2]; asking for it opens no socket", a, async () => {
    const before = a.opened.length;
    home = await harness(a, HOME);
    a.page = home;
    const apps = await home.evaluate(() => window.sup.listApps());
    check(JSON.stringify(apps) === '["tokens2"]', `the list is ${JSON.stringify(apps)}`);
    await home.waitForTimeout(1500);
    const opened = a.opened.slice(before).filter((o) => o.url.includes("x-events."));
    check(opened.length === 0, `a socket was opened: ${JSON.stringify(opened)}`);
    return `list: ${JSON.stringify(apps)}`;
});

const socketsBefore = a.opened.length;
await step("2", "tokens2 goes installing -> ready with a card; the supervisor's frame opens the one socket", a, async () => {
    await home.evaluate(() => window.startFeed());
    await waitFeed(home, () => window.feeds.at(-1)?.apps?.[0]?.state === "ready" || window.feedError);
    const error = await home.evaluate(() => window.feedError);
    check(!error, `the feed ended: ${error}`);
    const seen = await home.evaluate(() => [...new Set(window.feeds.map((f) => f.apps[0]?.state))]);
    const feed = await lastFeed(home);
    check(seen[0] === "installing", `the first state was ${seen[0]}`);
    check(seen.includes("loading plugin") && seen.includes("querying"), `states seen: ${seen.join(" -> ")}`);
    check(feed.apps[0].card?.title === "Tokens", `card: ${JSON.stringify(feed.apps[0].card)}`);
    check(feed.connection === "open" && feed.signedIn === true, `connection ${feed.connection}`);
    check(feed.user === A, `the feed names ${feed.user}`);
    const opened = a.opened.slice(socketsBefore).filter((o) => o.url.includes("x-events."));
    check(opened.length === 1, `${opened.length} sockets were opened`);
    check(!opened[0].main && opened[0].host === `supervisor.${root}`, `opened by ${JSON.stringify(opened[0])}`);
    await home.screenshot({ path: `${shots}/harness.png` });
    return `states: ${seen.join(" -> ")}; card: ${JSON.stringify(feed.apps[0].card)}; counters: ${JSON.stringify(feed.counters)}`;
});

await step("3", "the page is told once per block, with the block's number and time", a, async () => {
    const from = await home.evaluate(() => window.feeds.length);
    await waitFeed(home, (n) => window.feeds.slice(n).filter((f) => f.block).length >= 4, from);
    const blocks = await home.evaluate((n) => window.feeds.slice(n).filter((f) => f.block).map((f) => [f.block, f.time]), from);
    const numbers = blocks.map(([n]) => n);
    check(new Set(numbers).size === numbers.length, `a block was told twice: ${numbers}`);
    check(numbers.every((n, i) => i === 0 || n === numbers[i - 1] + 1), `blocks out of order: ${numbers}`);
    const skew = Math.abs(blocks.at(-1)[1] - Date.now());
    check(skew < 60000, `the block's time is ${new Date(blocks.at(-1)[1]).toISOString()}`);
    return `blocks ${numbers.join(", ")}; the last at ${new Date(blocks.at(-1)[1]).toISOString()}`;
});

// (Where the network's name is pointed at the home page itself, the older
// homepage has no origin of its own to try from.)
for (const [id, what, origin] of [
    ["4a", "the token wallet's origin", WALLET],
    ["4b", `the older homepage's origin, ${OLD_HOME}`, OLD_HOME],
].filter(([, , origin]) => origin !== HOME))
  await step(id, `a page of another app (${what}) is refused everything`, a, async () => {
    const other = await harness(a, origin);
    const outcome = await other.evaluate(async () => {
        const tried = {};
        for (const [name, run] of [
            ["list", () => window.sup.listApps()],
            ["install", () => window.sup.installApp("tokens2")],
            ["remove", () => window.sup.removeApp("tokens2")],
        ])
            tried[name] = await run().then(
                (v) => `ALLOWED ${JSON.stringify(v)}`,
                (e) => e.message,
            );
        window.startFeed();
        await new Promise((r) => setTimeout(r, 3000));
        tried.feed = window.feedError ?? `ALLOWED ${window.feeds.length} messages`;
        return tried;
    });
    for (const [what, said] of Object.entries(outcome))
        check(said === "This app has not been granted the user's installed apps", `${what}: ${said}`);
    const opened = a.opened.filter((o) => o.url.includes("x-events.") && o.host !== `supervisor.${root}`);
    check(opened.length === 0, "a page opened a socket");
    await other.close();
    return JSON.stringify(outcome);
});

let token = 0;
let bob;
await step("5", `B makes a token and sends ${A} 25.5 of it with a memo`, b, async () => {
    bob = await harness(b, WALLET);
    b.page = bob;
    token = await bob.evaluate(async (to) => {
        const before = (await window.call("tokens2", "queries", "ownedTokens", [])).tokens.map((t) => t.token.id);
        await window.call("tokens2", "issuer", "create", [4, "1000000"]);
        let mine;
        for (let i = 0; i < 40 && !mine; ++i) {
            await new Promise((r) => setTimeout(r, 500));
            mine = (await window.call("tokens2", "queries", "ownedTokens", [])).tokens.find((t) => !before.includes(t.token.id));
        }
        if (!mine) throw new Error("the new token is not listed");
        const id = mine.token.id;
        if (mine.ownershipPending) await window.call("tokens2", "issuer", "acceptOwnership", [id]);
        await window.call("tokens2", "issuer", "mint", [id, "1000", ""]);
        await window.call("tokens2", "transfer", "send", [id, to, "25.5", "lunch", false]);
        return id;
    }, A);
    return `Token #${token}`;
});

await step("6", "A's home page is given the notice and the card says one transfer waits, without asking", a, async () => {
    const title = `${B} sent you 25.5000 Token #${token}`;
    await waitFeed(home, (t) => window.feeds.some((f) => f.notices.some((n) => n.title === t)), title);
    const { notice, feed } = await home.evaluate((t) => {
        const feed = window.feeds.find((f) => f.notices.some((n) => n.title === t));
        return { notice: feed.notices.find((n) => n.title === t), feed };
    }, title);
    check(notice.app === "tokens2" && notice.text === "lunch" && notice.link === "/", JSON.stringify(notice));
    check(notice.block === feed.block && notice.time === feed.time, `notice of block ${notice.block} told with block ${feed.block}`);
    const waiting = feed.apps[0].card.lines.find((l) => l.label === "Waiting for you");
    check(waiting?.value === "1", `card: ${JSON.stringify(feed.apps[0].card)}`);
    return `${JSON.stringify(notice)}; card: ${JSON.stringify(feed.apps[0].card)}`;
});

await step("7", "B takes it back: A's card no longer says anything waits, and A is given no notice (the ledger records where it went, not who moved it)", a, async () => {
    const from = await home.evaluate(() => window.feeds.length);
    // Which transfer it is: the tag it has in the list of what B sent
    // that still waits, asked for this one token.
    const tag = await bob.evaluate(async ([me, id]) => {
        const answer = JSON.parse(
            await window.call("tokens2", "authorized", "graphql", [
                `{ waitingFromMe(user: "${me}", tokenId: ${id}) { edges { node { tokenId trustee kind tag } } } }`,
            ]),
        );
        return answer.data.waitingFromMe.edges.map((edge) => edge.node).find((e) => e.tokenId === id && e.trustee === me && e.kind === 1)?.tag;
    }, [B, token]);
    check(/^[0-9a-f]{32}$/.test(tag ?? ""), `the waiting transfer's tag: ${tag}`);
    await bob.evaluate(([id, to, tag]) => window.call("tokens2", "transfer", "cancel", [id, to, tag, "25.5"]), [token, A, tag]);
    await waitFeed(home, (n) => window.feeds.length > n && !window.feeds.at(-1).apps[0].card.lines.some((l) => l.label === "Waiting for you"), from);
    const feeds = await home.evaluate((n) => window.feeds.slice(n), from);
    const feed = feeds.at(-1);
    check(feed.apps[0].state === "ready", `state ${feed.apps[0].state}`);
    const told = feeds.flatMap((f) => f.notices);
    check(told.length === 0, `A was told: ${JSON.stringify(told)}`);
    return JSON.stringify(feed.apps[0].card);
});

await step("8", "an installed app that cannot be shown (the user has no token for it here) is failed, and tokens2 is not disturbed; remove takes it away", a, async () => {
    const installed = await home.evaluate(() => window.sup.installApp("accounts"));
    check(JSON.stringify(installed) === '["tokens2","accounts"]', JSON.stringify(installed));
    await waitFeed(home, () => window.feeds.at(-1).apps.find((x) => x.app === "accounts")?.state === "failed");
    const feed = await lastFeed(home);
    const failed = feed.apps.find((x) => x.app === "accounts");
    check(feed.apps[0].state === "ready", `tokens2 is ${feed.apps[0].state}`);
    const after = await home.evaluate(() => window.sup.removeApp("accounts"));
    check(JSON.stringify(after) === '["tokens2"]', JSON.stringify(after));
    await waitFeed(home, () => window.feeds.at(-1).apps.length === 1);
    check(failed.error?.code === "sign-in-first" && typeof failed.error.text === "string", JSON.stringify(failed.error));
    return `accounts: ${failed.state}: ${JSON.stringify(failed.error)}`;
});

await step("8b", "retry starts one app again, on the same socket", a, async () => {
    const sockets = a.opened.length;
    const from = await home.evaluate(() => window.feeds.length);
    const apps = await home.evaluate(() => window.sup.retryApp("tokens2"));
    check(JSON.stringify(apps) === '["tokens2"]', JSON.stringify(apps));
    await waitFeed(home, (n) => window.feeds.length > n && window.feeds.at(-1).apps[0].state === "ready" && window.feeds.slice(n).some((f) => f.apps[0].state !== "ready"), from);
    const seen = await home.evaluate((n) => [...new Set(window.feeds.slice(n).map((f) => f.apps[0].state))], from);
    check(a.opened.length === sockets, "another socket was opened");
    check((await home.evaluate((n) => window.feeds.slice(n).every((f) => f.connection === "open"), from)) === true, "the connection changed");
    return `states: ${seen.join(" -> ")}`;
});

await step("9", "what was sent to the node never reached a page: no token, no query, no answer, no event", a, async () => {
    // The socket of the home page's supervisor (the wallet's own page has
    // another, for its own relay).
    const out = a.frames.filter((f) => f.page === home && f.dir === "out");
    const incoming = a.frames.filter((f) => f.page === home && f.dir === "in");
    check(out.length >= 2, `${out.length} frames were sent`);
    // Every run of printable characters of 16 or more that crossed the
    // socket (the tokens, the query, the answers' JSON) is looked for in
    // every message a page was sent.
    const runs = new Set();
    for (const f of a.frames)
        for (const m of f.data.toString("latin1").matchAll(/[\x20-\x7e]{16,}/g)) runs.add(m[0]);
    const messages = a.posted.filter((m) => m.text.includes("LIVE_APPS_MESSAGE"));
    check(messages.length > 5, `${messages.length} messages were seen`);
    check(messages.every((m) => m.origin === SUPERVISOR), "a message came from elsewhere");
    for (const m of a.posted) for (const run of runs) check(!m.text.includes(run), `a page was sent ${JSON.stringify(run.slice(0, 40))}…`);
    // The first frame signs the socket out and subscribes to blocks; each
    // query after it carries a token in the same frame.
    check(out[0].data.subarray(0, 4).toString("hex") === "0c000000", `first frame ${out[0].data.subarray(0, 16).toString("hex")}`);
    return `${out.length} frames out, ${incoming.length} in, ${runs.size} strings checked against ${a.posted.length} messages to pages`;
});

await step("10", "stopping the feed closes the socket; the list survives a reload", a, async () => {
    await home.evaluate(() => window.stopFeed());
    const n = await home.evaluate(() => window.feeds.length);
    await home.waitForTimeout(3000);
    check((await home.evaluate(() => window.feeds.length)) === n, "feed messages kept coming");
    await home.evaluate(() => window.sup.installApp("chainmail"));
    await home.reload();
    await home.waitForFunction(() => window.harnessReady === true);
    const apps = await home.evaluate(() => window.sup.listApps());
    check(JSON.stringify(apps) === '["tokens2","chainmail"]', JSON.stringify(apps));
    await home.evaluate(() => window.sup.removeApp("chainmail"));
    return JSON.stringify(apps);
});

/**
 * Answers the permission prompt (choosing the account, then trusting the
 * app) until the browser is back on `host`. Returns what it clicked.
 */
const throughPrompt = async (p, page, host) => {
    const seen = [];
    const end = Date.now() + 60000;
    const back = () => new URL(page.url()).host === host;
    while (!back() || !seen.length) {
        if (Date.now() > end) throw new Error("the prompt did not lead back; clicked: " + seen.join(", "));
        if (!back())
            answer: for (const frame of page.frames())
                for (const name of [/^Continue as /, /^Trust .* app$/, /^(Allow|Approve|Accept)/]) {
                    const button = frame.getByRole("button", { name }).first();
                    if (await button.isVisible().catch(() => false)) {
                        const label = `"${(await button.innerText()).trim()}"`;
                        if (!seen.includes(label)) {
                            // What each screen of the prompt says.
                            const text = (await frame.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
                            p.promptText = `${p.promptText ?? ""} || ${text.slice(0, 500)}`;
                            await page.screenshot({ path: `${shots}/prompt-${seen.length}.png`, fullPage: true });
                        }
                        seen.push(label);
                        await button.click().catch(() => {});
                        break answer;
                    }
                }
        await page.waitForTimeout(400);
    }
    await page.waitForFunction(() => window.harnessReady === true, null, { timeout: 30000 });
    return [...new Set(seen)];
};

let wallet;
await step("11", "the token wallet's page asks for access: the user is asked on the supervisor's prompt page, and only after a yes is it served", a, async () => {
    wallet = await harness(a, WALLET);
    const before = await wallet.evaluate(() => window.sup.listApps().then(() => "ALLOWED", (e) => e.message));
    check(before.includes("not been granted"), before);
    // The call sends the browser to the prompt; it does not return.
    await wallet.evaluate(() => void window.sup.requestLiveAppsAccess()).catch(() => {});
    await wallet.waitForURL((url) => url.host === `supervisor.${root}`, { timeout: 30000 });
    const promptUrl = wallet.url();
    const clicked = await throughPrompt(a, wallet, `tokens2.${root}`);
    check((a.promptText ?? "").includes("See your installed apps"), `the prompt said: ${a.promptText}`);
    await wallet.evaluate(() => window.sup.requestLiveAppsAccess());
    const apps = await wallet.evaluate(() => window.sup.listApps());
    check(JSON.stringify(apps) === '["tokens2"]', JSON.stringify(apps));
    await wallet.evaluate(() => window.startFeed());
    await waitFeed(wallet, () => window.feeds.at(-1)?.apps?.[0]?.state === "ready" || window.feedError);
    const feed = await lastFeed(wallet);
    check(feed?.apps[0].card?.title === "Tokens", `feed: ${JSON.stringify(feed)}; error ${await wallet.evaluate(() => window.feedError)}`);
    return `prompt at ${new URL(promptUrl).pathname}, clicked ${clicked.join(", ")}; prompt text: ${JSON.stringify(a.promptText)}`;
});

await step("12", "the home page sees who was granted and revokes it: the wallet's feed ends and it is refused again", a, async () => {
    const granted = await home.evaluate(() => window.sup.listLiveAppsAccess());
    check(JSON.stringify(granted) === '["www","tokens2"]', JSON.stringify(granted));
    const refused = await wallet.evaluate(() => window.sup.revokeLiveAppsAccess("www").then(() => "ALLOWED", (e) => e.message));
    check(refused === "Only the home page may see or revoke access", refused);
    const left = await home.evaluate(() => window.sup.revokeLiveAppsAccess("tokens2"));
    check(JSON.stringify(left) === '["www"]', JSON.stringify(left));
    const after = await wallet.evaluate(() => window.sup.listApps().then(() => "ALLOWED", (e) => e.message));
    check(after.includes("not been granted"), after);
    const again = await wallet.evaluate(() => window.sup.requestLiveAppsAccess().then(() => "ALLOWED", (e) => e.message));
    check(again === "Access was revoked and cannot be asked for again", again);
    return `granted: ${JSON.stringify(granted)} -> ${JSON.stringify(left)}; asking again: ${again}`;
});

await step("13", "the user signs out of the home page in ANOTHER tab: the open page loses the cards within a few blocks, with no plugin call of its own", a, async () => {
    await home.evaluate(() => window.startFeed());
    await waitFeed(home, () => window.feeds.at(-1)?.apps?.[0]?.state === "ready");
    // Let it sit idle: nothing happens to tokens2, so no plugin turn runs.
    await home.waitForTimeout(2500);
    const before = await lastFeed(home);
    check(before.user === A && before.apps[0].card, JSON.stringify(before));
    const calls = before.counters.plugins[0].calls;
    const other = await harness(a, HOME);
    const at = Date.now();
    await other.evaluate(() => window.call("host", "activeApp", "logout", [], "accounts"));
    await waitFeed(home, () => window.feeds.at(-1).signedIn === false, null, 20000);
    const took = Date.now() - at;
    const after = await lastFeed(home);
    check(after.apps.length === 0 && after.user === undefined && after.connection === "idle", JSON.stringify(after));
    // Between the last message as A and the first as nobody, nothing of A's was told.
    const tail = await home.evaluate(() => {
        const first = window.feeds.findIndex((f) => !f.signedIn);
        return { last: window.feeds[first - 1], count: window.feeds.length - first };
    });
    check(tail.last.counters.plugins[0].calls === calls, `a plugin was called: ${tail.last.counters.plugins[0].calls} calls, ${calls} before`);
    await other.close();
    return `signed out in another tab; the open page was told ${took} ms later (blocks are 1 s apart)`;
});

const failed = results.filter((r) => !r.ok);
console.log(failed.length ? `${failed.length} FAILED` : `all ${results.length} passed`);
await browser.close();
process.exit(failed.length ? 1 : 0);
