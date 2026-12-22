// THE APP STORE ON LIVE QUERIES (gofractally/psibase#2583), in a real browser on a running chain where apps are
// listed (a development chain's own boot lists them). What is asserted is WHAT THE PAGE SHOWS and WHAT IT ASKS OF
// ITS CLIENT PLUGIN:
//
//   a person's store, in Home's frame: its views are live queries, and it reads nothing with a call
//   the same person adds the app IN ANOTHER TAB: the open page of the app says "In your dock" and counts it, and
//     the open front page's card counts it, with nothing pressed and no load; removed there, both say so
//   a visitor's store (the store's own address typed: the tab ends at Home with the store in its frame,
//     gofractally/psibase#2892): the front page's queries and nothing else; nobody's session
//   the client plugin's file refused by the node: the page says why and offers "Try again", and one press shows
//     the store once the node gives the file
//   over the whole run: zero reads by a call
//
//   node live.mjs <port>
//   env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS,
//        VIEW (<width>x<height>, e.g. 1280x800 or 390x844: every window of the walk),
//        APP (a listed app that is on nobody's dock and not pre-added; default: the first card that says "Added by 0")
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs and in-home.mjs, and playwright-core. Every step prints "ok" or "FAIL"; the first
// failure ends the run.
//
// EACH STEP AND THE FAULT IT IS THERE FOR (each was planted and seen to fail its step: the page of before this
// change is the first two):
//   the page reading with calls (`plugin.call("apps")`, `("app")`, `("reviews")`)      -> "its views are live queries"
//   the plugin not following its service (no `Mine` event taken: live.rs `took`)        -> "adds the app in another tab"
//   the page waiting for the plugin's state before it asks anything (`if (!ready)`)     -> "the plugin's file refused"
import { appIn } from "./in-home.mjs";
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const alice = `la${rand()}`;
const STORE = originOf("appstore");
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const viewport = sized ? { width: Number(sized[1]), height: Number(sized[2]) } : { width: 1280, height: 800 };
const size = `${viewport.width}x${viewport.height}`;

/** The page's commands: the only calls it makes. Everything it shows is a live query's answer. */
const INTENTS = new Set(["add", "remove", "review", "remove_review"]);
/**
 * WHAT A PAGE OF THE STORE ASKS OF ITS CLIENT PLUGIN, as whoever carries it is sent it: the dock (the store in Home's
 * frame posts to Home) or the supervisor's host frame (the store at its own address). Each request says the page's
 * origin; the dock's own requests are another origin's.
 */
const record = async (p) => {
    p.asked = [];
    await p.context.exposeBinding("__e2eNote", (_source, note) => void (note?.asked && p.asked.push(note)));
    await p.context.addInitScript(() => {
        window.addEventListener("message", (e) => {
            if (e.data?.type !== "CLIENT_PLUGIN_REQUEST" || typeof e.data.action !== "string") return;
            window.__e2eNote?.({ asked: e.data.action, method: typeof e.data.method === "string" ? e.data.method : "", from: e.origin });
        });
    });
};
/**
 * THE HOST IN THE FRAME ITSELF, as in a browser with no SharedWorker (`host.html?host=frame`), FOR ONE STEP: what the
 * host asks of the node is then the page's own request, which the walk can answer in its place. The document script
 * is added for that step and taken away after it (`dispose`), and is told the mode as its ARGUMENT.
 *
 * IT READS NOTHING OF THE BROWSER'S STORES (gofractally/psibase#2933). The mode used to be an item of the supervisor
 * origin's localStorage, read by a script of every document as a host-only frame's document was made. In a NEW tab
 * headless Chromium answered that first read, about one time in three or four, with an EMPTY localStorage, and the
 * document kept it: the frame said nobody was signed in, and its requests went out with no token.
 */
const hostInTheFrame = (mode) => {
    if (mode === "in-frame" && window.top !== window && window.location.pathname === "/host.html" && window.location.hostname.startsWith("supervisor.")) window.history.replaceState(null, "", "/host.html?host=frame");
};
const withHostInFrame = async (context, during) => {
    const added = await context.addInitScript(hostInTheFrame, "in-frame");
    // (A Playwright that hands back nothing to take the script away by would leave the host in the frame for the
    // rest of the walk: said here.)
    if (typeof added?.dispose !== "function") throw new Error("this Playwright cannot take a document script away again (addInitScript handed back nothing to dispose of)");
    try {
        return await during();
    } finally {
        await added.dispose();
    }
};
const askedOf = (p) => {
    const mine = p.asked.filter((x) => x.from === STORE);
    const calls = mine.filter((x) => x.asked === "call");
    return { live: mine.filter((x) => x.asked === "live").length, calls: calls.map((x) => x.method), reads: calls.map((x) => x.method).filter((m) => !INTENTS.has(m)) };
};
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        try {
            last = await fn();
            if (last) return last;
        } catch (e) {
            last = e.message;
        }
        if (Date.now() > end) throw new Error(`waited for ${what} (last: ${JSON.stringify(last)?.slice(0, 200)})`);
        await new Promise((r) => setTimeout(r, 200));
    }
};
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const cardOf = (scope, app) => scope.locator(`[data-testid="app-card"][data-app="${app}"]`);
/** The store's frame in Home's page `page`, once it shows a page of the store at `path`. */
const storeIn = (page, path) =>
    until(`the store's page ${path} in Home's frame`, async () => {
        const frame = frameOf(page, "appstore");
        if (!frame || new URL(frame.url()).pathname !== path) return undefined;
        return (await frame.locator('[data-testid="app-card"], [data-testid="app-page"], [data-testid="not-in-store"]').count()) > 0 && frame;
    });
/** How many times the store's frame of a page was loaded (a step that says "with nothing pressed" holds this). */
const countLoads = (page, into) =>
    page.on("framenavigated", (frame) => {
        if (frame.parentFrame() === page.mainFrame() && frame.url().startsWith(STORE)) into.n++;
    });

const a = await person(viewport);
await record(a);

await step(a, `${alice} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, alice);
});

let APP = process.env.APP ?? "";
let store;
const loads = { n: 0 };
await step(a, `opens the App Store in Home (${size}): the categories, and a card for each listed app`, async () => {
    await a.page.goto(`${HOME}/@appstore/`);
    await carryOn(a, alice, async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === alice, 90000);
    store = await storeIn(a.page, "/");
    check((await words(store.locator('[data-testid="categories"]'))).startsWith("All Games Productivity Money"), "the categories are not in the row");
    const cards = await store.locator('[data-testid="app-card"]').evaluateAll((list) => list.map((card) => ({ app: card.dataset.app, text: card.textContent })));
    if (!APP) APP = cards.find((card) => /Added by 0/.test(card.text))?.app ?? "";
    check(APP, `no listed app is on nobody's dock: ${cards.map((card) => card.app).join(", ")}`);
    check((await words(cardOf(store, APP))).includes("Added by 0"), `${APP} is on somebody's dock already`);
    await a.page.screenshot({ path: `${shots}/live-1-front-${size}.png` });
    return `${cards.length} cards; the app of this walk: ${APP}`;
});

await step(a, "its views are live queries: the page opened them, and read nothing with a call", async () => {
    const { live, reads } = askedOf(a);
    check(live >= 3, `the front page opened ${live} live queries (the categories, the featured apps and the list are three)`);
    check(reads.length === 0, `the page read with a call: ${[...new Set(reads)].join(", ")}`);
    return `${live} live queries; 0 reads by a call`;
});

// ANOTHER TAB of the same browser, signed in as the same person (the dock's session is the browser's): Home there,
// with the store's page of the app. It has the passkeys of the first (a virtual passkey device is one page's).
const other = await a.context.newPage();
{
    const cdp = await a.context.newCDPSession(other);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    for (const credential of (await a.cdp.send("WebAuthn.getCredentials", { authenticatorId: a.authenticatorId })).credentials) await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
}
let otherStore;

await step(a, `opens the page of ${APP}: "Add app", added by 0`, async () => {
    await cardOf(store, APP).click();
    await store.waitForSelector('[data-testid="app-page"]', { timeout: T });
    await store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(store.locator('[data-testid="page-added"]'))).includes("Added by 0"), "the count is not 0");
    countLoads(a.page, loads);
    return words(store.locator('[data-testid="app-page"] h1'));
});

await step(a, `adds the app IN ANOTHER TAB: this page, open all the while, says "In your dock" and "Added by 1" with nothing pressed and no load`, async () => {
    await other.goto(`${HOME}/@appstore/app/${APP}`);
    otherStore = await storeIn(other, `/app/${APP}`);
    const loaded = loads.n;
    await otherStore.click('[data-testid="add-app"]');
    await otherStore.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    // The first tab: nothing is pressed there.
    await store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await until("the count", async () => (await words(store.locator('[data-testid="page-added"]'))).includes("Added by 1"));
    check(loads.n === loaded, "the page was loaded again");
    check(new URL(store.url()).pathname === `/app/${APP}`, "the page went elsewhere");
    await a.page.screenshot({ path: `${shots}/live-2-added-elsewhere-${size}.png` });
});

await step(a, "removed in the other tab: this page offers \"Add app\" again and counts 0, with nothing pressed", async () => {
    const loaded = loads.n;
    await otherStore.click('[data-testid="remove-app"]');
    await otherStore.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await until("the count", async () => (await words(store.locator('[data-testid="page-added"]'))).includes("Added by 0"));
    check(loads.n === loaded, "the page was loaded again");
});

await step(a, "the front page, open in this tab: the card's count follows an add made in the other tab, with nothing pressed", async () => {
    await store.click('[data-testid="back"]');
    await until("the card", async () => (await cardOf(store, APP).count()) === 1);
    check((await words(cardOf(store, APP))).includes("Added by 0"), "the card does not say 0");
    const loaded = loads.n;
    await otherStore.click('[data-testid="add-app"]');
    await otherStore.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await until("the card's count", async () => (await words(cardOf(store, APP))).includes("Added by 1"));
    check(loads.n === loaded, "the page was loaded again");
    // (Left as it was found: on nobody's dock.)
    await otherStore.click('[data-testid="remove-app"]');
    await otherStore.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await until("the card's count", async () => (await words(cardOf(store, APP))).includes("Added by 0"));
});

await step(a, "over the whole run the person's store read nothing with a call: what it showed, its own and what was done in the other tab, was a live query's answer", async () => {
    const { live, calls, reads } = askedOf(a);
    check(live > 0, "the page opened no live query");
    check(reads.length === 0, `the page read with a call ${reads.length} time(s): ${[...new Set(reads)].join(", ")}`);
    check(calls.filter((m) => m === "add").length === 2 && calls.filter((m) => m === "remove").length === 2, `the calls were ${calls.join(", ")}`);
    return `${live} live queries, ${calls.length} calls (all of them commands: ${calls.join(", ")}), 0 reads by a call`;
});
await other.close();

// A VISITOR: a browser new to the network, who types the store's own address. The tab ends at Home with the store
// in its frame (in-home.mjs: `vStore` is the store's document wherever it is, `vPage` the tab answering as it).
const v = await person(viewport);
await record(v);
const vStore = appIn(v.page, "appstore", root);
const vPage = vStore.asPage();
/** The supervisor's host frame that carries the visitor's store: the store's own (under the store's document, wherever that is), or Home's. */
const hostFrame = () => {
    const hosts = v.page.frames().filter((f) => f.url().startsWith(`${originOf("supervisor")}/host.html`));
    const of = vStore.frame();
    return (of && hosts.find((f) => f.parentFrame() === of)) ?? hosts.find((f) => f.parentFrame() === v.page.mainFrame());
};

await step(v, "a visitor's store, its own address typed: the front page from its three live queries, nothing read by a call, nothing opened that the page does not show, and nobody's session", async () => {
    check((await v.context.cookies()).length === 0, "the browser is not new: it has cookies");
    await vStore.open("/");
    if (vStore.where() === "home") check(v.page.url() === `${HOME}/@appstore/` && !(await v.page.evaluate(() => window.__home?.account).catch(() => "?")), `the tab is at ${v.page.url()}, or Home names an account for a visitor`);
    await cardOf(vPage, APP).waitFor({ timeout: T });
    check((await vPage.locator('[data-testid="header-sign-in"]').count()) === 1, "the page does not show that nobody is signed in");
    const { live, calls } = askedOf(v);
    check(live === 3, `the visitor's front page opened ${live} live queries (the categories, the featured apps and the list are three)`);
    check(calls.length === 0, `the visitor's page made calls: ${calls.join(", ")}`);
    const sessions = (await v.context.cookies()).filter((c) => /SESSION/i.test(c.name));
    check(sessions.length === 0, `the visitor has a session: ${sessions.map((c) => c.name)}`);
    await v.page.screenshot({ path: `${shots}/live-3-visitor-${size}.png` });
    return `${live} live queries, 0 calls`;
});

await step(v, "the client plugin cannot be had (the node does not give its file): the page says why and offers Try again, not \"Reading\" for ever; once the node gives the file, one press shows the store", async () => {
    let refuse = true;
    const asked = [];
    const answer = async (route) => {
        asked.push(refuse ? 503 : 200);
        return refuse ? route.fulfill({ status: 503, contentType: "text/plain", body: "not now" }) : route.continue();
    };
    const file = `${STORE}/client/client-plugin.wasm`;
    await v.context.route(file, answer);
    check(hostFrame(), "the page has no host frame of the supervisor's");
    try {
        // (The host in the frame for the load that is refused, and no longer: the script is gone when this is.)
        await withHostInFrame(v.context, () => vPage.reload());
        // (The frame's address, once the browser lists the frame: right after a load it may not yet.)
        const inFrame = () => new URL(hostFrame()?.url() || "https://none/").search === "?host=frame";
        for (let i = 0; i < 100 && !inFrame(); ++i) await v.page.waitForTimeout(100);
        check(inFrame(), `the supervisor's host frame is at ${hostFrame()?.url()}`);
        const failed = vPage.locator('[data-testid="front-error"]');
        await failed.waitFor({ timeout: T });
        check(asked.length > 0, "the plugin's file was not asked for where the walk could answer");
        const said = await words(failed);
        check(said.includes("The apps could not be read:") && /client plugin|503|could not/.test(said), `the page does not say why: ${said}`);
        check((await vPage.locator('[data-testid="app-card"]').count()) === 0, "cards are shown beside the failure");
        await v.page.screenshot({ path: `${shots}/live-4-plugin-refused-${size}.png` });
        let loaded = 0;
        // (A load of the tab, or of the store's document in Home's frame.)
        v.page.on("framenavigated", (f) => void ((f === v.page.mainFrame() || (f.parentFrame() === v.page.mainFrame() && f.url().startsWith(STORE))) && loaded++));
        refuse = false;
        await failed.getByRole("button", { name: "Try again" }).click();
        await cardOf(vPage, APP).waitFor({ timeout: T });
        check((await failed.count()) === 0, "the failure is still shown");
        check(loaded === 0, "the page was loaded again");
        return `"${said.slice(0, 140)}"; then the store, after one press (the file was asked for ${asked.length} time(s))`;
    } finally {
        await v.context.unroute(file, answer).catch(() => undefined);
    }
});

await step(v, "over the visitor's whole run its page read nothing with a call", async () => {
    const { live, calls } = askedOf(v);
    check(calls.length === 0, `the visitor's page made calls: ${calls.join(", ")}`);
    return `${live} live queries, 0 calls`;
});

await done();
