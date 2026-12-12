// TRADE AS AN APP OF THE STORE, WALKED FROM THE NETWORK'S HOMEPAGE. A new person opens the homepage (the dock),
// signs up, finds Trade in the App Store part, reads its listing page, adds it, opens it IN THE DOCK and trades:
// deposit (the wallet's approval raised inside the dock), an order, somebody else's trade against it shown with no
// reload, claim, withdraw; another app and back; light, dark and phone width.
//
// The chain: app-chain.sh (`psibase install Trade` and nothing after it). Run from a directory that holds
// node_modules/playwright-core and copies of packages/user/{Trade/e2e,Home/ui/e2e,Tokens/ui/e2e} at these paths:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> PSIBASE=<psibase> CHAIN_DIR=<dir> SHOTS=<dir> node app-walk.mjs <port>
//
// EVERY STEP IS RUN, also after one failed (only the sign-up and the chain's set-up end the walk): the result is a
// list of what a person can and cannot do. A step that fails says WHOSE it is: [package] the package or the
// listing; [page] Trade's page or client plugin; [dock] Home, the store or the wallet.
import { T, browser, carryOn, check, counts, originOf, person, rand, root, shots, step } from "../../Home/ui/e2e/lib.mjs";
import { requireCli } from "../../Tokens/ui/e2e/chain-cli.mjs";
import { claimWelcome } from "../../Tokens/ui/e2e/welcome.mjs";

const port = process.argv[2];
const HOME = originOf("home");
const cli = requireCli(port);
for (const method of ["push", "pushed"]) {
    const run = cli[method];
    cli[method] = (...args) => {
        try {
            return run(...args);
        } catch (e) {
            throw new Error(`${method} refused: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").slice(-500)}`);
        }
    };
}
const name = "trd" + rand();
const MAKER = "mkr" + rand();
const own = (a) => ({ trustee: a, beneficiary: a, kind: 0, tag: "" });
const aside = (a) => ({ trustee: a, beneficiary: "trade", kind: 16, tag: "" });
const tokens = (sender, method, data) => ({ sender, service: "tokens", method, data });
const transfer = (sender, token, from, to, units) => tokens(sender, "transfer", { token_id: token, from, to, amount: { value: units }, memo: "", data: "", flags: 0, terms: 0 });
const trade = (sender, method, data) => ({ sender, service: "trade", method, data });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const p = await person({ width: 1360, height: 950 });
const { page } = p;
const tops = [];
page.on("framenavigated", (f) => {
    if (f === page.mainFrame()) tops.push(f.url());
});
/** For each host, the `Psibase-Site-Version` of the last document it answered ("" where it sent none: not Files). */
const siteVersion = new Map();
page.on("response", (r) => {
    if (r.request().resourceType() === "document" && r.status() === 200) siteVersion.set(new URL(r.url()).host, r.headers()["psibase-site-version"] ?? "");
});
const shot = (label) => page.screenshot({ path: `${shots}/${label}.png` });
const flat = (s) => (s ?? "").replace(/\s+/g, " ").trim();
const atHome = () => new URL(page.url()).host === `home.${root}`;
/** The dock's frame of `app` (not an approval page put on top). */
const frameOf = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf(app)}/`) && !f.url().includes("/approve.html"));
/** The wallet's approval page, raised by the dock on top of the app. */
const approval = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}` && new URL(f.url()).pathname === "/approve.html");
const textOf = async (frame) => flat(await frame.locator("body").innerText().catch(() => ""));

/**
 * Brings `app`'s page up in the dock after a press that opens it: the dock's own question is answered once (an app
 * never opened as this account), then `up` must hold in the app's frame.
 */
const comeUp = async (app, up, ms = T) => {
    const end = Date.now() + ms;
    let asked = "";
    for (;;) {
        const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
        if (atHome() && (await connect.isVisible().catch(() => false))) {
            asked = ` (the dock asked first: "${flat(await page.locator("#note").innerText()).slice(0, 70)}")`;
            await connect.click();
            await carryOn(p, name, async () => atHome(), 60000);
        } else {
            const f = frameOf(app);
            if (f && atHome() && (await f.evaluate(up).catch(() => false)) && !(await page.locator("#note:not([hidden])").isVisible().catch(() => false))) return asked;
        }
        if (Date.now() > end) {
            const f = frameOf(app);
            throw new Error(`${app} did not come up in its frame; the tab is at ${page.url()}; ${f ? `the frame (${f.url()}) shows: ${JSON.stringify((await textOf(f)).slice(0, 200))}` : "the dock made no frame of it"}; the dock's note: ${JSON.stringify(flat(await page.locator("#note").innerText().catch(() => "")).slice(0, 160))}`);
        }
        await sleep(200);
    }
};
/** The dock's landing page, with the store's answer in it. */
const landing = async () => {
    await page.goto(`${HOME}/`);
    await page.locator("#desktop:not([hidden])").waitFor({ timeout: T });
    await page.locator("#tiles [data-open], #store [data-open], #store [data-add], #store-said:not([hidden]), #none:not([hidden])").first().waitFor({ timeout: 30000 }).catch(() => {});
    await sleep(1200);
};
const tradeUp = () => !!document.querySelector("#pool-price, #ticket, #tab-funds, .trade-row");
/** A bar of the page's own across the top of the frame: a visible <header> or banner. */
const ownBars = (frame) =>
    frame.evaluate(() =>
        [...document.querySelectorAll("header, [role=banner]")]
            .filter((n) => {
                const r = n.getBoundingClientRect();
                return r.width > 200 && r.height > 20 && r.top < 80 && getComputedStyle(n).visibility !== "hidden";
            })
            .map((n) => (n.innerText ?? "").replace(/\s+/g, " ").trim().slice(0, 80)),
    );
/** The luminance (0 dark .. 1 light) of the ground a page draws. */
const ground = (frame) =>
    frame.evaluate(() => {
        const made = document.createElement("canvas").getContext("2d");
        const lum = (color) => {
            made.clearRect(0, 0, 1, 1);
            made.fillStyle = "#000";
            made.fillStyle = color;
            made.fillRect(0, 0, 1, 1);
            const [r, g, b, a] = made.getImageData(0, 0, 1, 1).data;
            return a === 0 ? null : (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
        };
        for (const node of [document.querySelector("#root > *"), document.querySelector("main"), document.body, document.documentElement]) {
            if (!node) continue;
            const l = lum(getComputedStyle(node).backgroundColor);
            if (l !== null) return l;
        }
        return 1;
    });

// The Trade page inside the dock's frame.
const F = () => {
    const f = frameOf("trade");
    if (!f) throw new Error(`the dock holds no frame of Trade (the tab is at ${page.url()})`);
    return f;
};
const said = async (scope, pattern, ms = 60000) => {
    await F()
        .waitForFunction(([s, r]) => [...document.querySelectorAll(`${s} .trade-ok, ${s} .trade-problem, ${s} .trade-need`)].some((el) => new RegExp(r).test(el.textContent)), [scope, pattern.source], { timeout: ms })
        .catch(async () => {
            throw new Error(`"${pattern.source}" was not said in ${scope}; it shows: ${flat(await F().locator(scope).innerText().catch(() => "")).slice(-300)}`);
        });
};
const orders = () => F().locator("#orders .trade-row:visible").allInnerTexts().then((rows) => rows.map((r) => r.replace(/\n/g, " | ")));
const here = (token) => F().locator(`#funds .trade-row[data-token="${token}"] [data-here]`).innerText({ timeout: T });
/** Waits for a change to SHOW in the frame with no reload. A walk from the homepage never reloads for the person. */
const shown = async (what, fn, arg, ms = 20000) => {
    const mark = await F().evaluate(() => (window.__walk ??= Math.random()));
    await F().waitForFunction(fn, arg, { timeout: ms }).catch(() => {
        throw new Error(`${what}: not shown within ${ms / 1000} s with no reload`);
    });
    check((await F().evaluate(() => window.__walk)) === mark, `${what}: the page was loaded again meanwhile`);
    return `${what}: with no reload`;
};

let PSI = 0;
let T2 = 0;
let MARKET = 0;
const X = -9;
const soft = (label, fn) => step(p, label, fn, false);

await step(p, "[chain] a maker with a token, a pool of it against the network's token, a ladder on each side", async () => {
    PSI = cli.networkToken();
    check(PSI > 0, "the chain has no network token");
    cli.account(MAKER);
    T2 = Number(cli.pushed([tokens(MAKER, "create", { precision: 4, max_issued: { value: 10 ** 15 } })], "tokens", "create"));
    check(T2 > 0, "no token was made");
    cli.push([tokens(MAKER, "mint", { token_id: T2, amount: { value: 10 ** 11 }, memo: "" }), transfer("prod", PSI, own("prod"), own(MAKER), 400_000_000)]);
    cli.push([transfer(MAKER, T2, own(MAKER), aside(MAKER), 300_000_000), trade(MAKER, "deposit", { token: T2, amount: 300_000_000 }), transfer(MAKER, PSI, own(MAKER), aside(MAKER), 300_000_000), trade(MAKER, "deposit", { token: PSI, amount: 300_000_000 })]);
    MARKET = Number(cli.pushed([trade(MAKER, "create", { base: T2, quote: PSI, x0: 20_000_000, y0: 20_000_000 })], "trade", "create"));
    check(MARKET > 0, `the market is ${MARKET}`);
    cli.push([517, 519, 522].map((m) => trade(MAKER, "place", { market: MARKET, side: 1, m, x: X, amount: 500_000 })));
    cli.push([1010, 1006].map((m) => trade(MAKER, "place", { market: MARKET, side: 0, m, x: X - 1, amount: 500_000 })));
    return `market ${MARKET}: token #${T2} against #${PSI}`;
});

await step(p, `[dock] a new person opens the homepage, signs up as ${name}, and is at the dock as that account`, async () => {
    await page.goto(`${HOME}/`);
    await page.locator('#welcome button[data-do="sign-in"]').click({ timeout: T });
    await page.waitForURL((u) => u.host !== `home.${root}`, { timeout: T });
    const did = await carryOn(p, name, async () => atHome() && (await page.evaluate(() => window.__home?.account)) === name, 150000);
    await page.locator("#desktop:not([hidden])").waitFor({ timeout: T });
    const me = flat(await page.locator("#me").innerText());
    check(me.includes(name), `the dock's header says ${JSON.stringify(me)}`);
    await shot("01-home-signed-in");
    return `${did.join(", ")}; the header says "${me}"`;
});

await soft("[package] Trade is in the App Store part of the homepage, by its listing's name, line and icon", async () => {
    await landing();
    let row = page.locator('#desktop [data-add="trade"]:visible, #desktop [data-open="trade"]:visible').first();
    let how = "on the front page";
    if (!(await row.isVisible().catch(() => false))) {
        await page.fill("#find", "Trade");
        await sleep(1800);
        how = 'found by typing "Trade" in the search field';
        row = page.locator('#desktop [data-add="trade"]:visible, #desktop [data-open="trade"]:visible').first();
    }
    check(await row.isVisible().catch(() => false), `the homepage has no row for Trade, also by search; it shows: ${flat(await page.locator("#desktop").innerText()).slice(0, 300)}`);
    const card = page.locator('#desktop :is(li, .store-row, .card, div):has(> [data-add="trade"]), #desktop :is(li, .store-row, .card, div):has(> [data-open="trade"])').last();
    const words = flat(await card.innerText().catch(() => ""));
    check(/Trade/.test(words), `its row says ${JSON.stringify(words)}`);
    check(/Spot trading with a built-in market maker/.test(words), `its row does not carry the listing's line: ${JSON.stringify(words)}`);
    const icon = card.locator("img").first();
    check(await icon.count(), "its row has no picture");
    await page.waitForFunction((img) => img.complete, await icon.elementHandle(), { timeout: 15000 }).catch(() => {});
    const drawn = await icon.evaluate((img) => ({ ok: img.complete && img.naturalWidth > 0, src: img.getAttribute("src") }));
    check(drawn.ok, `the icon did not load (${drawn.src})`);
    await shot("02-home-store-row");
    return `${how}: "${words.slice(0, 110)}"; icon ${drawn.src}`;
});

await soft("[package] its listing page in the store: the name, the line, the description with headings and lists, the icon", async () => {
    const about = page.locator('#desktop a.store-about[data-path="/app/trade"]:visible').first();
    if (await about.isVisible().catch(() => false)) await about.click();
    else await page.goto(`${HOME}/@appstore/app/trade`);
    const asked = await comeUp("appstore", () => !!document.querySelector('[data-testid="app-page"], [data-testid="not-in-store"]'));
    const f = frameOf("appstore");
    check(!(await f.locator('[data-testid="not-in-store"]').count()), "the store says Trade is not in the store");
    const words = flat(await f.locator('[data-testid="app-page"]').innerText());
    check(/\bTrade\b/.test(words) && /Spot trading with a built-in market maker that anyone can join\./.test(words), `the page says: ${words.slice(0, 300)}`);
    const text = f.locator('[data-testid="about"]');
    await text.waitFor({ timeout: 20000 });
    check((await text.locator("h2, h3").count()) >= 2 && (await text.locator("li").count()) >= 5, "the description has no headings or lists");
    check(/built-in market maker/.test(flat(await text.innerText())) && /in proportion/.test(flat(await text.innerText())), "the description is not Trade's");
    const icon = f.locator('[data-testid="app-page"] img').first();
    check(await icon.count(), "the page shows no icon");
    const drawn = await icon.evaluate((img) => new Promise((ok) => (img.complete ? ok(img.naturalWidth) : ((img.onload = () => ok(img.naturalWidth)), (img.onerror = () => ok(0)), setTimeout(() => ok(0), 10000)))));
    check(drawn > 0, "the icon did not load on the listing page");
    await shot("03-store-listing");
    await page.emulateMedia({ colorScheme: "dark" });
    await sleep(700);
    await shot("03-store-listing-dark");
    await page.emulateMedia({ colorScheme: "light" });
    return `"${words.slice(0, 140)}…"${asked}`;
});

await soft("[package] Add, on the listing page: the app is in the account's dock", async () => {
    const f = frameOf("appstore");
    check(f, "the store's page is not open");
    await f.locator('[data-testid="add-app"]').click({ timeout: 20000 });
    await f.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await landing();
    const row = page.locator('#desktop a.app-row[data-open="trade"]:visible, #dock [data-open="trade"]:visible').first();
    check(await row.isVisible().catch(() => false), `after Add the homepage has no row for Trade under the account's apps: ${flat(await page.locator("#desktop").innerText()).slice(0, 300)}`);
    await shot("04-home-your-apps");
    return `its row under the account's apps says "${flat(await row.innerText()).slice(0, 80)}"`;
});

await soft("[package] Open, from the homepage: Trade's page is in the dock's frame, served from Files, as the account", async () => {
    const from = tops.length;
    await landing();
    const row = page.locator('#desktop a.app-row[data-open="trade"]:visible, #desktop a.app-open[data-open="trade"]:visible').first();
    if (await row.isVisible().catch(() => false)) await row.click();
    else await page.goto(`${HOME}/@trade/`);
    const asked = await comeUp("trade", tradeUp);
    const refused = p.log.find((l) => /frame-ancestors|Refused to (frame|display)|X-Frame-Options/i.test(l));
    check(!refused, `the browser refused the frame: ${refused}`);
    const away = tops.slice(from).filter((u) => ![`home.${root}`, `supervisor.${root}`].includes(new URL(u).host));
    check(away.length === 0, `the tab left the dock for ${away[0]}`);
    const version = siteVersion.get(`trade.${root}`);
    check(version, "the page's document carries no Psibase-Site-Version: it is not served from Files");
    const plugin = await p.context.request.get(`${originOf("trade")}/client/client-plugin.wasm`);
    check(plugin.status() === 200 && plugin.headers()["psibase-site-version"] === version, `/client/client-plugin.wasm: ${plugin.status()}, of folder ${plugin.headers()["psibase-site-version"]}; the page's is ${version}`);
    // THE ACCOUNT IS CARRIED: the page has the ticket, which it draws only for an account (a visitor has none), and
    // every later step acts as that account. (Trade's host is public and holds no session of its own in the dock:
    // its `/common/whoami` says nobody. The page takes the account from the dock's supervisor.)
    await F().waitForSelector("#ticket", { timeout: 30000 }).catch(async () => {
        throw new Error(`the page shows no ticket: it does not know the account; it says: ${(await textOf(F())).slice(0, 200)}`);
    });
    check(!(await F().locator("#sign-in").isVisible().catch(() => false)), "the page asks to sign in under a signed-in dock");
    await shot("05-trade-in-dock");
    return `at ${page.url()}${asked}; Files folder ${version.slice(0, 16)}…; the page has the account's ticket`;
});

await soft("[page] in the dock: no bar of its own, and the account is shown with the @ mark", async () => {
    const bars = await ownBars(F());
    const text = await textOf(F());
    const head = flat(await page.locator("#me").innerText());
    const problems = [];
    if (bars.length) problems.push(`the page draws a bar of its own: ${JSON.stringify(bars[0])}`);
    if (!text.includes(`@${name}`) && !head.includes(`@${name}`)) problems.push(`"@${name}" is shown nowhere (the dock's header says ${JSON.stringify(head)}; the page says of the account: ${JSON.stringify((text.match(new RegExp(`.{0,30}${name}.{0,20}`)) ?? ["nothing"])[0])})`);
    check(problems.length === 0, problems.join("; "));
    return `no bar; "@${name}" in ${text.includes(`@${name}`) ? "the page" : "the dock's header"}`;
});

await soft("[page] the market is shown without an address naming it: the book, the pool's price", async () => {
    if (!(await F().locator("#asks .trade-row").count())) {
        // (A page that lists markets first: the first one is opened as a person would.)
        const first = F().locator(`[data-market="${MARKET}"], a[href*="market=${MARKET}"]`).first();
        if (await first.count()) await first.click();
    }
    await F().waitForSelector("#asks .trade-row", { timeout: 30000 }).catch(async () => {
        throw new Error(`no book is shown; the page says: ${(await textOf(F())).slice(0, 300)}`);
    });
    const asks = await F().locator("#asks .trade-row:visible").count();
    const bids = await F().locator("#bids .trade-row:visible").count();
    check(asks === 3 && bids === 2, `the book shows ${asks} asks and ${bids} bids, not the maker's 3 and 2`);
    return `3 asks, 2 bids; pool price ${await F().locator("#pool-price").first().innerText()}; the dock's address is ${page.url()}`;
});

await soft("[dock] funds for the new account: the welcome payment claimed in the Wallet, and more of the network's token sent to it", async () => {
    const got = await claimWelcome(page, { root, psi: PSI });
    cli.fuel(name);
    cli.push([transfer("prod", PSI, own("prod"), own(name), 9_000_000)]);
    await page.goto(`${HOME}/@trade/`);
    await comeUp("trade", tradeUp);
    return `${got} (on the Wallet's own page, then back to ${page.url()})`;
});

await soft("[page] deposit: the wallet's approval is raised INSIDE THE DOCK, approved there, and the balance here shows it; the tab went nowhere", async () => {
    const from = tops.length;
    const f = F();
    await f.click("#tab-funds");
    await f.selectOption("#funds-token", String(PSI));
    await f.fill("#funds-amount", "600");
    await f.click("#funds-deposit");
    let how = "the wallet did not ask";
    const end = Date.now() + 90000;
    let pressedNeed = false;
    let approvedInDock = false;
    let wentAway = false;
    for (;;) {
        if (Date.now() > end) throw new Error(`the deposit did not finish; the tab is at ${page.url()}; the page says: ${atHome() ? flat(await F().locator("#funds").innerText().catch(() => "")).slice(-240) : flat(await page.locator("body").innerText().catch(() => "")).slice(0, 240)}`);
        const a = approval();
        if (atHome() && a && !approvedInDock && (await a.getByTestId("approve-yes").isVisible().catch(() => false))) {
            await page.waitForFunction(() => !document.getElementById("ask")?.classList.contains("hold"), null, { timeout: 15000 }).catch(() => {});
            await a.getByTestId("approve-yes").click();
            approvedInDock = true;
            how = "the wallet's approval page came up on top of Trade inside the dock; approved there";
        } else if (!atHome()) {
            // The earlier way: the page sends the whole tab to the wallet. Followed, so that the rest can be walked.
            wentAway = true;
            if (new URL(page.url()).host === `tokens.${root}` && (await page.locator("#approve:not([disabled])").isVisible().catch(() => false))) await page.click("#approve").catch(() => {});
            else if (new URL(page.url()).host === `tokens.${root}` && (await page.getByTestId("approve-yes").isVisible().catch(() => false))) await page.getByTestId("approve-yes").click().catch(() => {});
            else if (new URL(page.url()).host === `trade.${root}`) {
                await page.goto(`${HOME}/@trade/`);
                await comeUp("trade", tradeUp);
                await F().click("#tab-funds");
            } else await carryOn(p, name, async () => [`tokens.${root}`, `trade.${root}`, `home.${root}`].includes(new URL(page.url()).host), 30000).catch(() => {});
        } else if (frameOf("trade")) {
            const g = F();
            if (await g.locator("#funds .trade-ok").filter({ hasText: /Deposited/ }).count().catch(() => 0)) break;
            const need = g.locator("#funds .trade-need button").first();
            if (!pressedNeed && (await need.isVisible().catch(() => false))) {
                how = `the page said "${flat(await g.locator("#funds .trade-need p").first().innerText().catch(() => ""))}"`;
                await need.click();
                pressedNeed = true;
            } else if ((wentAway || approvedInDock) && (await g.locator("#funds-deposit:not([disabled])").isVisible().catch(() => false)) && !(await g.locator("#funds .trade-ok, #funds .trade-need").count())) {
                // Back from the approval: the deposit is sent again where the page waits for the press.
                if (!(await g.inputValue("#funds-amount").catch(() => ""))) {
                    await g.selectOption("#funds-token", String(PSI));
                    await g.fill("#funds-amount", "600");
                }
                await g.click("#funds-deposit").catch(() => {});
                await sleep(1500);
            }
            const problem = g.locator("#funds .trade-problem").first();
            if (await problem.isVisible().catch(() => false)) throw new Error(`the page says: ${flat(await problem.innerText())}`);
        }
        await sleep(300);
    }
    const balance = await here(PSI);
    check(balance === "600", `the balance here reads ${balance}`);
    await shot("06-deposited");
    const away = tops.slice(from).filter((u) => new URL(u).host !== `home.${root}`);
    check(!wentAway && away.length === 0, `the deposit was made (balance here ${balance}), but NOT inside the dock: the tab left it for ${away[0] ?? "another page"} (${how})`);
    return `${how}; balance here: ${balance}`;
});

await soft("[page] place: a buy order at 0.99 is in the book and in the account's orders, with no reload", async () => {
    const f = F();
    await f.click("#tab-orders");
    await f.click("#mode-price");
    await f.fill("#ticket-price", "0.9903");
    await f.fill("#ticket-amount", "20");
    await f.click("#ticket-send");
    await said("#ticket", /in the book/);
    const how = await shown("the order in the list and its level in the book", () => document.querySelectorAll("#orders .trade-row").length >= 1 && [...document.querySelectorAll("#bids .trade-row")].some((r) => r.textContent.startsWith("0.99")));
    const rows = await orders();
    check(rows.length === 1 && /^Buy \| 0\.99\d* \| 20 /.test(rows[0]), `the orders read ${JSON.stringify(rows)}`);
    await shot("07-order-placed");
    return `${rows[0]}; ${how}`;
});

await soft("[page] A SECOND ACCOUNT takes against it: the order's left and to-claim change with no reload", async () => {
    const was = (await orders())[0];
    check(was, "the account has no order to trade against");
    cli.push([trade(MAKER, "take", { market: MARKET, side: 1, amount: 1_500_000, limit: null, rest: false })]);
    const how = await shown("the order's left and to-claim", (before) => document.querySelector("#orders .trade-row")?.innerText.replace(/\n/g, " | ") !== before, was);
    const now = (await orders())[0];
    check(!/ \| 0 [^|]+ \| Claim/.test(now), `nothing is to claim: ${now}`);
    await shot("08-order-filled");
    return `${was}  ->  ${now}; ${how}`;
});

await soft("[page] claim", async () => {
    const before = (await orders())[0];
    check(before, "the account has no order");
    await F().locator("#orders .trade-row:visible").first().locator('button[data-what="claim"]').click({ timeout: 15000 });
    await said("#yours", /Claimed/);
    const how = await shown("the claim", (was) => (document.querySelector("#orders .trade-row")?.innerText.replace(/\n/g, " | ") ?? "") !== was, before);
    await shot("09-claimed");
    return `${before}  ->  ${JSON.stringify(await orders())}; ${how}`;
});

await soft("[page] withdraw: the balance here goes down by what was withdrawn", async () => {
    const f = F();
    await f.click("#tab-funds");
    await f.selectOption("#funds-token", String(PSI));
    const before = await here(PSI);
    await f.fill("#funds-amount", "25");
    await f.click("#funds-withdraw");
    await said("#funds", /Withdrawn/);
    const how = await shown("the balance after the withdrawal", ([token, was]) => document.querySelector(`#funds .trade-row[data-token="${token}"] [data-here]`)?.innerText !== was, [PSI, before]);
    const after = await here(PSI);
    check(Math.abs(Number(before.replace(/,/g, "")) - Number(after.replace(/,/g, "")) - 25) < 1e-6, `the balance went from ${before} to ${after}`);
    await shot("10-withdrawn");
    return `balance here ${before} -> ${after}; ${how}`;
});

await soft("[page] the trades and the history lists (the index service, trade+2) have rows", async () => {
    const f = F();
    await f.click("#tab-history");
    await f.waitForSelector("#activity .trade-row", { timeout: 30000 }).catch(() => {
        throw new Error("the history list is empty: the index service wrote nothing, or the query service cannot read it");
    });
    const lines = (await f.locator("#activity .trade-row").allInnerTexts()).map((l) => l.replace(/\n/g, " "));
    const trades = await f.locator("#trades .trade-row").count();
    await shot("11-history");
    return `${lines.length} lines of history (${lines.slice(0, 3).join(" / ")}); ${trades} trades listed`;
});

await soft("[page] another app and back: Trade's page is the same page, with what was typed still in it", async () => {
    const f = F();
    await f.click("#tab-orders");
    await f.click("#mode-price");
    await f.fill("#ticket-amount", "7");
    const mark = await f.evaluate(() => (window.__kept = String(Math.random())));
    // (The bar's first button drops the network's panel down: the account's apps, by name.)
    const other = async (app) => {
        await page.click("#net");
        await page.locator(`#panel-net [data-open="${app}"]`).first().click({ timeout: 15000 });
    };
    await other("tokens");
    await comeUp("tokens", () => document.body.innerText.trim().length > 0);
    await sleep(1500);
    await shot("12-other-app");
    await other("trade");
    await comeUp("trade", tradeUp);
    const g = F();
    check((await g.evaluate(() => window.__kept)) === mark, "Trade's page was loaded again when it came back to the front");
    check((await g.inputValue("#ticket-amount")) === "7", `the amount typed reads ${JSON.stringify(await g.inputValue("#ticket-amount"))}`);
    check(await g.locator("#asks .trade-row").count(), "the book is gone");
    return "the same page (not loaded again), the amount typed still 7, the book shown";
});

await soft("[page] light and dark: the page's ground follows the person's appearance", async () => {
    await page.emulateMedia({ colorScheme: "dark" });
    await sleep(900);
    const dark = await ground(F());
    await shot("13-dark");
    await page.emulateMedia({ colorScheme: "light" });
    await sleep(900);
    const light = await ground(F());
    await shot("13-light");
    check(dark < 0.4 && light > 0.6, `the ground is ${dark.toFixed(2)} in dark and ${light.toFixed(2)} in light`);
    return `ground ${dark.toFixed(2)} in dark, ${light.toFixed(2)} in light`;
});

await soft("[page] phone width (390): the page fits its frame, nothing is cut off to the side", async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    await sleep(1500);
    await comeUp("trade", tradeUp);
    const fit = await F().evaluate(() => ({ inner: window.innerWidth, wide: document.documentElement.scrollWidth, bars: [...document.querySelectorAll("header, [role=banner]")].filter((n) => n.getBoundingClientRect().height > 20 && getComputedStyle(n).visibility !== "hidden").length }));
    await shot("14-phone");
    await page.emulateMedia({ colorScheme: "dark" });
    await sleep(700);
    await shot("14-phone-dark");
    await page.emulateMedia({ colorScheme: "light" });
    check(fit.wide <= fit.inner + 1, `the page is ${fit.wide} wide in a frame of ${fit.inner}`);
    check(await F().locator("#asks .trade-row").count(), "the book is not shown at phone width");
    return `frame ${fit.inner} wide, page ${fit.wide}`;
});

const { passed, failed } = counts();
console.log(`\n${passed} passed, ${failed} failed`);
await browser.close();
process.exit(failed ? 1 : 0);
