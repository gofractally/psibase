// THE EXCHANGE ON A NODE, WALKED AS A PERSON WOULD: one engine a run (ENGINE=chromium|webkit), two people.
//
//   ONE   1280 x 800, light   the exchange under Home's dock: added from Home, opened, used
//   TWO   390 x 844, dark     the exchange at its own address, where the wallet is another address to go to
//
// and each of them looks once at the other place (TWO under Home's dock, ONE at the app's address). At the end
// ONE signs out in Home, a third person signs up in that same browser, and ONE signs in again: who is shown whose
// figures, under the dock and at the app's own address. Last, TWO has the exchange ALONE in the browser (no page of
// Home's) and places an order there.
//
// WHERE THE BROWSER KEEPS WHAT THE SUPERVISOR'S FRAME STORES APART UNDER EACH ADDRESS (measured in a step; so it
// is in Playwright's WebKit) the wallet at its own address does not know what was asked at the exchange's: said
// in red, and TWO deposits under Home's dock and goes on there, 390 wide and dark.
//
// A RUN ENDS "failed" WITH EVERY STEP TAKEN while a red line stands (what is another package's, or is not mended).
//
// THE CHAIN is the keeper's (chain.mjs: production mode, every visitor signs in, sign-up open). SET UP, as the
// producer's account from the command line and said as set-up: two listable tokens, some of each sent to both
// people (who take them in the wallet, as a person does), and, once a chain, the first market of the two tokens.
// The page cannot do that first one itself (it deposits only a token some market lists): a finding, in the notes.
//
// THE FIGURES ARE THE MODEL'S. Everything the two do in their own market (made by ONE on the page, at a fee no
// other market of the pair has) is written down as a vector of the model's (model/src/vector.rs) and run through
// `ex-vec write`: the balances the pages show, and the tape, are compared with what the model says, to the atom.
// Nothing here computes a trade.
//
//   EX_VEC=<ex-vec built from this tree>   ENGINE=chromium|webkit   node ex-walk.mjs
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { act as walletAct, heldFor } from "../../../Tokens/ui/e2e/groups.mjs";
import { HOST, PORT, ROOT, RUN, handOff, keeper, originOf, pushAsProducer, cli } from "./chain-lib.mjs";
import {
    ENGINE, HOME, T, askNode, check, closeBrowser, counts, frameOf, freeName, homeState, hostOf, inView, note, notes, person, press, red, reds, shot, signIn, signOut,
    signUp, step, type, until, words, scrolled,
} from "./walk-lib.mjs"; // prettier-ignore

const EX_VEC = process.env.EX_VEC;
if (!EX_VEC || !fs.existsSync(EX_VEC)) throw new Error("EX_VEC: the model's tool, built from this tree (cargo build -p ex-model --bin ex-vec)");
const SETUP = path.join(RUN, "walk", "setup.json");
const hand = handOff();
const PAIR = "prod.aurum/prod.argent"; // (a token's name is its issuer's: the token service's way of saying it)
const P = 4; // (both tokens: four decimals, so that a figure on a page is the atoms)
const atoms = (text) => {
    const [whole, part = ""] = String(text).replace(/[,\s]/g, "").split(".");
    return BigInt(whole || "0") * 10n ** BigInt(P) + BigInt((part + "0000").slice(0, P));
};
const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
const spot = (who) => ({ trustee: "ex", beneficiary: who, kind: 16, tag: "0" });
const sent = (token, from, to, amount) => ({ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from, to, amount: { value: String(amount) }, memo: "", data: "", flags: 0, terms: 0 } });

// ------------------------------------------------------------------ set-up, as the producer's account
const retval = (said, service, method) => {
    const trace = JSON.parse(said.slice(said.indexOf("{"), said.lastIndexOf("}") + 1));
    let found;
    const walk = (n) => {
        if (Array.isArray(n)) return n.forEach(walk);
        if (!n || typeof n !== "object") return;
        if (n.action?.service === service && n.action?.method === method && n.retval !== undefined && n.retval !== null) found = n.retval;
        Object.values(n).forEach(walk);
    };
    walk(trace);
    return found;
};
const traced = async (actions) => {
    const r = await cli(["push", "--sign", hand.keys.active, "--sequenced", "--trace", "json", "-"], JSON.stringify(actions));
    if (r.code !== 0) throw new Error(`the chain refused ${actions.map((a) => `${a.service}.${a.method}`).join(", ")}: ${words(r.said).slice(-600)}`);
    return r.said;
};
/** The walk's two tokens: made once a chain (names are the issuer's, once), with more than 2^53 atoms to be had. */
const tokens = async () => {
    const kept = fs.existsSync(SETUP) ? JSON.parse(fs.readFileSync(SETUP, "utf8")) : { runs: 0 };
    for (const [key, name] of [["base", "aurum"], ["quote", "argent"]]) {
        if (kept[key]) continue;
        const said = await traced([{ sender: "prod", service: "tokens", method: "createNamed", data: { precision: P, max_issued: { value: "9000000000000000000" }, settings: 7, may_proxy: 0, name } }]);
        kept[key] = Number(retval(said, "tokens", "createNamed"));
        check(kept[key] > 0, `createNamed answered no token id: ${said.slice(0, 300)}`);
        await pushAsProducer([{ sender: "prod", service: "tokens", method: "mint", data: { token_id: kept[key], amount: { value: "1000000000000000000" }, memo: "" } }]);
        fs.writeFileSync(SETUP, JSON.stringify(kept));
    } // prettier-ignore
    return kept;
};
/** The first market of the two tokens, once a chain: the producer's account opens its rows, pays in, and makes it. */
const firstMarket = async (kept) => {
    if (kept.market) return kept;
    const { base, quote } = kept;
    await pushAsProducer([
        { sender: "prod", service: "ex", method: "open", data: { token: base } },
        { sender: "prod", service: "ex", method: "open", data: { token: quote } },
        sent(base, own("prod"), spot("prod"), 50000000),
        sent(quote, own("prod"), spot("prod"), 100000000),
    ]);
    const said = await traced([{ sender: "prod", service: "ex", method: "createMarket", data: { base, quote, baseAmount: "10000000", quoteAmount: "20000000", feePpm: 1000 } }]);
    kept.market = Number(retval(said, "ex", "createMarket"));
    check(kept.market > 0, `createMarket answered no market: ${said.slice(0, 300)}`);
    fs.writeFileSync(SETUP, JSON.stringify(kept));
    return kept;
};

// ------------------------------------------------------------------ the wallet, as a person uses it
const openFromMenu = async (p, app) => {
    const { page } = p;
    if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's menu");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await press(p, page, page, `#panel-net.open [data-open="${app}"]:visible`, `the network's menu: ${app}`);
    return until(`${app} under the dock`, async () => ((await homeState(page)).active === app ? frameOf(page, app) : undefined));
};
/** Home's own way to a new app: the network's menu, Home, the store's Add on Exchange, the app's tile. The exchange's frame under the dock. */
const addFromStore = async (p) => {
    const { page } = p;
    await press(p, page, page, "#net", "Home's bar: the network's menu");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', "the network's menu: Home");
    // (Narrow, the menu is as wide as the window: it is over the store until it has gone.)
    await page.locator("#panel-net").waitFor({ state: "hidden", timeout: T });
    const add = page.locator('#store [data-add="ex"]');
    await add.waitFor({ state: "visible", timeout: T });
    await add.scrollIntoViewIfNeeded();
    await press(p, page, page, add, "the store: Add on Exchange");
    const tile = page.locator('#desktop [data-open="ex"]:visible').first();
    await tile.waitFor({ state: "visible", timeout: T });
    await tile.scrollIntoViewIfNeeded();
    await press(p, page, page, tile, "the apps: Exchange");
    const frame = await until("the exchange under the dock", async () => ((await homeState(page)).active === "ex" ? frameOf(page, "ex") : undefined));
    await frame.locator("#strip #pair").waitFor({ timeout: T });
    return frame;
};
/** SET-UP: the person takes a token the producer's account sent (it waits until they do): Activity, the token's screen, its one button. */
const takeToken = async (p, token) => {
    const { page } = p;
    const frame = await openFromMenu(p, "tokens");
    await frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).first().click();
    const row = frame.locator(`main [data-testid="waiting-for-you"] [data-testid="waiting"][data-token="${token}"]`);
    await row.first().waitFor({ timeout: T });
    await row.first().locator('[data-testid="review-token"]').click();
    const first = heldFor(frame.locator("main"), "prod", { what: "waiting" });
    await first.first().waitFor({ timeout: T });
    const label = (await first.first().getByRole("button").allInnerTexts()).find((t) => /terms to claim/.test(t));
    check(label, `the wallet's row offers ${JSON.stringify(await first.first().getByRole("button").allInnerTexts())}`);
    await walletAct(frame, first.first(), label.trim(), { submit: "Accept token and claim" });
    await frame.locator("[data-sonner-toast]").filter({ hasText: "It is in your balance" }).first().waitFor({ timeout: 90000 });
};
/** The wallet's own figure of a token, on its first screen, as atoms. */
const inWallet = async (p, token) => {
    const frame = await openFromMenu(p, "tokens");
    await frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).first().click();
    const row = frame.locator(`main [data-testid="token-row"][data-token="${token}"]`);
    await row.waitFor({ timeout: T });
    return atoms(await row.locator('[data-testid="token-amount"]').innerText());
};

/** The wallet's own page for a request of an app: the frame Home shows over the app, or the tab itself at the wallet's address. */
const walletAsk = (page) =>
    page.frames().find((f) => {
        try {
            const u = new URL(f.url());
            return u.host === `tokens.${ROOT}` && u.pathname === "/approve.html";
        } catch {
            return false;
        }
    });
/** The person answers the wallet's page with its one button of that name. Answers what the page said. */
const answerWallet = async (p, page, button, what) => {
    const frame = await until("the wallet's own page", async () => walletAsk(page));
    const scope = frame === page.mainFrame() ? page : frame;
    const b = frame.getByRole("button", { name: button }).first();
    await b.waitFor({ state: "visible", timeout: T });
    const says = words(await frame.locator("body").innerText());
    // (Home covers the wallet's page for a moment after it shows, and the wallet's button is off for as long: a
    // person sees it greyed and waits. Waited for here as what it is: the button on, and the page what the window shows.)
    await until("the wallet's button is on and nothing covers it", async () => {
        if (await b.isDisabled()) return false;
        if (scope === page) return true;
        const box = await b.boundingBox();
        return !!box && (await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [box.x + box.width / 2, box.y + box.height / 2]));
    });
    await press(p, page, scope, b, what);
    return says;
};

/**
 * From "Open wallet" to the wallet's own address. Where the browser keeps the vault's storage apart under each
 * address (WebKit), the vault first asks, on a page of its own, whether the wallet's address may use the account:
 * its one button is pressed, once, and what it asked is said. Answers that question, or "".
 */
const arriveAtWallet = async (p, page) => {
    let asked = "";
    await until("the wallet's own address", async () => {
        if (hostOf(page) === `tokens.${ROOT}`) return true;
        const act = page.locator("#act:not([hidden])");
        // (The vault's button is off for a moment after its page shows, as the wallet's is: a person sees it greyed and waits.)
        if (!asked && hostOf(page) === `vault.${ROOT}` && new URL(page.url()).pathname === "/grant.html" && (await act.isVisible().catch(() => false)) && !(await act.isDisabled().catch(() => true))) {
            asked = words(await page.locator("#title").innerText().catch(() => "")) || "(no words)";
            await press(p, page, page, act, `the vault's page, "${asked}": its button`);
        }
        return false;
    });
    return asked;
};
/**
 * At the wallet's own address: its button of that name is there (`known`), or the wallet's word that it does not
 * know the request. That word is taken for the wallet's answer ONLY where this browser was measured to keep what the
 * supervisor's frame stores apart under each address (`p.apart`): the wallet keeps the request there.
 */
const walletKnows = (p, page, button) =>
    until("the wallet's page: its button, or its word that it does not know the request", async () => {
        const frame = walletAsk(page);
        if (!frame) return undefined;
        if (await frame.getByRole("button", { name: button }).first().isVisible().catch(() => false)) return { known: true };
        if (!p.apart) return undefined;
        const says = words(await frame.locator("body").innerText().catch(() => ""));
        return says.includes("This request is not known here") ? { known: false, says } : undefined;
    });
/** At the wallet's own address the answer is followed by the wallet's word of what was done and ONE way back (pressed), or by the way back itself. */
const backFromWallet = async (p, page) => {
    const back = page.locator("a, button").filter({ hasText: /^Back to @ex$/ }).first();
    // (The wallet says what was done and offers the way back, or goes back by itself: whichever it does is said.)
    const how = await until("the wallet's way back, or the exchange again", async () => (hostOf(page) === `ex.${ROOT}` ? "itself" : (await back.isVisible().catch(() => false)) ? "button" : undefined));
    let says = "the wallet went back by itself, with no press";
    if (how === "button") {
        says = words(await page.locator("body").innerText());
        await press(p, page, page, back, "the wallet's page: Back to @ex");
    }
    await until("back at the exchange", async () => hostOf(page) === `ex.${ROOT}` && (await page.locator("#strip #pair").count()) > 0);
    return says;
};

// ------------------------------------------------------------------ the exchange's page, wherever it is shown
/**
 * The exchange as one person has it: `scope` is the frame under Home's dock, or the tab at the app's own address.
 * Narrow (700 px and less) a section is behind its tab, which is pressed first.
 */
const ex = (p, page, scope) => {
    const narrow = page.viewportSize().width <= 700;
    const x = {
        p, page, scope, narrow,
        press: (selector, what) => press(p, page, x.scope, selector, what, { scroll: true }),
        type: async (selector, text, what) => {
            await press(p, page, x.scope, selector, what, { scroll: true });
            await x.scope.locator(selector).first().fill("");
            await page.keyboard.type(text, { delay: 10 });
        },
        text: async (selector) => ((await x.scope.locator(selector).count()) ? words(await x.scope.locator(selector).first().innerText().catch(() => "")) : ""),
        value: (selector) => x.scope.locator(selector).first().inputValue(),
        count: (selector) => x.scope.locator(selector).count(),
        section: async (name) => {
            if (narrow && (await x.scope.locator("#app").getAttribute("data-ntab")) !== name) await x.press(`#ntabs [data-ntab="${name}"]`, `the page's tab: ${name}`);
        },
        atab: async (name) => {
            await x.section("account");
            if ((await x.scope.locator(`#atabs [data-atab="${name}"]`).getAttribute("aria-pressed")) !== "true") await x.press(`#atabs [data-atab="${name}"]`, `the account's tab: ${name}`);
        },
        choose: async (selector, value, what) => {
            await x.press(selector, what);
            await x.scope.locator(selector).first().selectOption(value);
        },
        toast: (text, ms = T) => until(`the page says "${text}"`, async () => (await x.text("#toast")).includes(text), ms),
        /** A press that sends. (What the page said of the press before it has gone first: its words are not this one's.) */
        send: async (selector, what) => {
            await until("the page's last word has gone", async () => (await x.count("#toast")) === 0, 15000);
            await x.press(selector, what);
        },
        /** The market shown is `id` (the picker, where it is another). */
        shown: async () => Number(((await x.scope.locator("#detailtext").textContent().catch(() => "")) ?? "").match(/^market (\d+) /)?.[1] ?? 0),
        market: async (id) => {
            if ((await x.shown()) !== id) {
                await x.section("chart");
                await x.press("#pick", "the market's name");
                await x.press(`#picker [data-mk="${id}"]`, `the picker: market ${id}`);
            }
            await until(`market ${id} shown`, async () => (await x.shown()) === id);
        },
        /** The order form: a side, limit or market, and its fields typed. */
        order: async ({ side, kind, price, amount, worst }) => {
            await x.section("order");
            if ((await x.scope.locator(`.sides .${side === "SELL" ? "s" : "b"}`).getAttribute("aria-pressed")) !== "true") await x.press(`.sides .${side === "SELL" ? "s" : "b"}`, `the form: ${side === "SELL" ? "Sell" : "Buy"}`);
            const nth = kind === "market" ? 2 : 1;
            if ((await x.scope.locator(`.types button:nth-child(${nth})`).getAttribute("aria-pressed")) !== "true") await x.press(`.types button:nth-child(${nth})`, `the form: ${kind === "market" ? "Market" : "Limit"}`);
            if (price !== undefined) await x.type("#price", price, "the form: the price");
            await x.type("#amount", amount, "the form: the amount");
            if (worst !== undefined) await x.type("#worst", worst, "the form: the worst price");
        },
        /** The Balances tab's rows: token id -> { available, wallet } in atoms (wallet null where the page says "—" or does not show the column). */
        balances: async () => {
            await x.atab("balances");
            return x.scope.locator("#acct tr[data-token]").evaluateAll((rows) =>
                rows.map((row) => ({ token: Number(row.getAttribute("data-token")), available: row.querySelector("[data-available]")?.textContent ?? "", cells: [...row.querySelectorAll("td")].map((c) => c.textContent.trim()) })),
            );
        },
        available: async (token) => {
            const row = (await x.balances()).find((r) => r.token === token);
            return row ? atoms(row.available) : null;
        },
    };
    return x;
};

/**
 * THE APP AT ITS OWN ADDRESS. A page load there without a session of that host is sent by the node to the network's
 * sign-in page, which says which address will see which account and has ONE button for the person signed in on
 * this device. Answers what that page said ("" where the address knew the person already).
 */
const atOwnAddress = async (p, page, name) => {
    await page.goto(`${originOf("ex")}/`);
    let said = "";
    await until("the exchange at its own address", async () => {
        if (hostOf(page) === `ex.${ROOT}`) return (await page.locator("#app").count()) > 0;
        const go = page.getByRole("button", { name: `Continue as ${name}`, exact: true });
        if (!said && hostOf(page) === `supervisor.${ROOT}` && (await go.isVisible().catch(() => false))) {
            said = words(await page.locator("body").innerText()).slice(0, 140);
            await press(p, page, page, go, `the sign-in page: Continue as ${name}`);
        }
        return false;
    });
    return said;
};

// ------------------------------------------------------------------ the model's word
/** The steps the two took, run through the model: its answers a step, and the rows at the end. */
const model = (accounts, funds, steps) => {
    const file = path.join(RUN, "walk", `model-${ENGINE}.vec.json`);
    const vector = {
        v: 1, name: `walk-${ENGINE}`, rules: [], note: "the node walk's own market, as the pages were pressed", config: { max_levels: 32 },
        tokens: [{ id: 1, precision: P, listable: true }, { id: 2, precision: P, listable: true }],
        accounts, funds, steps: steps.map((s, at) => ({ time: 1000 + at, ...s, expect: {} })), final: {},
    }; // prettier-ignore
    fs.writeFileSync(file, JSON.stringify(vector));
    const said = execFileSync(EX_VEC, ["write", file], { encoding: "utf8" });
    check(!/FAIL/.test(said), `the model refused the walk's vector: ${said}`);
    return JSON.parse(fs.readFileSync(file, "utf8"));
};
const rowOf = (vector, account, token) => BigInt(vector.final.rows.find((r) => r.address === `ex.${account}.16.0` && r.token === token)?.amount ?? "0");

// ------------------------------------------------------------------ the walk
const from = Date.now();
let one, two;
const stopHere = (name) => process.env.STOP === name;
try {
    let kept = await tokens();
    const { base: GOLD, quote: SILVER } = kept;
    kept.runs += 1;
    fs.writeFileSync(SETUP, JSON.stringify(kept));
    const FEE = 2000 + 100 * kept.runs; // (the person's own market: a fee no other market of the pair has)
    console.log(`the walk: ${ENGINE}; tokens ${GOLD} (aurum) and ${SILVER} (argent); run ${kept.runs}, the people's market at ${FEE / 1e4}%`);

    one = await person("one", { width: 1280, height: 800, scheme: "light" });
    two = await person("two", { width: 390, height: 844, scheme: "dark" });
    const A = freeName("one"), B = freeName("two"); // prettier-ignore
    for (const [p, name] of [[one, A], [two, B]]) {
        await step(p, `a new account from the network's front page: ${name}`, async () => {
            p.markPrompts();
            await signUp(p, name);
            p.name = name;
            return `passkey asked: ${p.prompts().join(", ") || "nothing"}; Home shows ${new URL(p.page.url()).pathname}`;
        });
    } // prettier-ignore

    // SET-UP: the tokens, sent by the producer's account. ONE gets more than 2^53 atoms of the first.
    const BIG = 10n ** 16n + 5000000n; // 1,000,000,000,500 aurum
    await step(one, "set-up: the producer's account sends both people both tokens (command line)", async () => {
        await pushAsProducer([sent(GOLD, own("prod"), own(A), BIG), sent(SILVER, own("prod"), own(A), 50000000), sent(GOLD, own("prod"), own(B), 10000000), sent(SILVER, own("prod"), own(B), 50000000)]);
    });
    for (const [p, want] of [[one, [BIG, 50000000n]], [two, [10000000n, 50000000n]]]) {
        await step(p, "set-up: the person takes both tokens in the wallet (they wait there until taken)", async () => {
            for (const token of [GOLD, SILVER]) await takeToken(p, token);
            const have = await until("the wallet has what was sent", async () => {
                const now = [await inWallet(p, GOLD), await inWallet(p, SILVER)];
                return now.join() === want.join() ? now : undefined;
            });
            return `the wallet: ${have[0]} and ${have[1]} atoms`;
        });
    } // prettier-ignore
    if (stopHere("tokens")) throw Object.assign(new Error("stopped where asked"), { stopped: true });

    // ---------------------------------------------------------------- B1: added from Home, opened, the dock's bar
    let exOne;
    await step(one, "B1 Home: the apps, the store, Add on Exchange, and it opens under the dock", async () => {
        const { page } = one;
        one.markPrompts();
        const pushes = one.pushes.length;
        await press(one, page, page, "#net", "Home's bar: the network's menu");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await press(one, page, page, '#panel-net.open [data-do="desktop"]:visible', "the network's menu: the apps");
        await page.waitForSelector("#desktop", { timeout: T });
        const add = page.locator('#store [data-add="ex"]');
        await add.waitFor({ state: "visible", timeout: T });
        // (The store is a list: a person scrolls it to the app. Said, and no fault.)
        const box = await add.boundingBox();
        if (box && box.y + box.height > page.viewportSize().height) {
            note(one.tag, `the store lists Exchange below the window (y ${Math.round(box.y)} of ${page.viewportSize().height}): scrolled to, as a list is`);
            await add.scrollIntoViewIfNeeded();
        }
        const listed = words(await page.locator('#store [data-store-app="ex"]').innerText().catch(() => ""));
        await press(one, page, page, add, "the store: Add on Exchange");
        const tile = page.locator('#desktop [data-open="ex"]:visible').first();
        await tile.waitFor({ state: "visible", timeout: T });
        if (!(await tile.evaluate((el) => { const r = el.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; }))) await tile.scrollIntoViewIfNeeded(); // prettier-ignore
        await press(one, page, page, tile, "the apps: Exchange");
        const frame = await until("the exchange under the dock", async () => ((await homeState(page)).active === "ex" ? frameOf(page, "ex") : undefined));
        await frame.locator("#app").waitFor({ timeout: T });
        exOne = ex(one, page, frame);
        return `the store says "${listed.slice(0, 80)}"; passkey asked: ${one.prompts().join(", ") || "nothing"}; transactions: ${one.pushes.length - pushes}`;
    });
    await step(one, "B1 the dock's bar over the exchange: the network, the app's name, the account; the page under it, not behind it", async () => {
        const { page } = one;
        const bar = await page.evaluate(() => {
            const frame = [...document.querySelectorAll("iframe")].find((f) => f.getBoundingClientRect().height > 100 && getComputedStyle(f).visibility !== "hidden" && f.src.includes("//ex."));
            const header = document.querySelector("header, #bar, #dock") ?? document.body.firstElementChild;
            const r = frame?.getBoundingClientRect(), h = header?.getBoundingClientRect(); // prettier-ignore
            return { title: document.title, app: window.__home?.active, titles: window.__home?.titles, frame: r ? { top: r.top, bottom: r.bottom, width: r.width } : null, bar: h ? { bottom: h.bottom, text: header.innerText.replace(/\s+/g, " ").trim() } : null, h: innerHeight, w: innerWidth };
        });
        check(bar.app === "ex" && bar.frame, `Home shows ${JSON.stringify(bar)}`);
        check(/Exchange/.test(bar.bar?.text ?? ""), `the dock's bar says "${bar.bar?.text}"`);
        check(bar.frame.top >= bar.bar.bottom - 1, `the page starts at ${bar.frame.top}, the bar ends at ${bar.bar.bottom}`);
        check(Math.abs(bar.frame.width - bar.w) < 2 && bar.frame.bottom <= bar.h + 1, `the frame is ${JSON.stringify(bar.frame)} in a window of ${bar.w}x${bar.h}`);
        // (The page has no header of its own: nothing of it repeats the bar.)
        const own = await exOne.scope.evaluate(() => ({ header: !!document.querySelector("header"), scroll: document.documentElement.scrollWidth - innerWidth, scheme: document.documentElement.dataset.scheme ?? "auto", bg: getComputedStyle(document.body).backgroundColor }));
        check(!own.header && own.scroll <= 0, `the page under the dock: ${JSON.stringify(own)}`);
        await shot(one, page, "b1-under-the-dock");
        return `bar "${bar.bar.text.slice(0, 80)}", title "${bar.title}"; the page: scheme ${own.scheme}, background ${own.bg}`;
    });

    // A NETWORK WITH NO MARKET (a chain's first run only): the page says so; made by the producer's account, it is shown with no press.
    if (!kept.market) {
        await step(one, "B1 no market on the network yet: the page says so, with its one button", async () => {
            await exOne.scope.locator("#nomarkets").waitFor({ timeout: T });
            await inView(one.page, exOne.scope.locator("#firstmarket"), "New market");
            return `"${await exOne.text("#nomarkets")}"`;
        });
        await step(one, "set-up: the first market of the two tokens, by the producer's account (command line); the page shows it with no press", async () => {
            kept = await firstMarket(kept);
            await exOne.scope.locator("#strip #pair").waitFor({ timeout: T });
            return `market ${kept.market}: "${await exOne.text("#pair")}", ${await exOne.text("#live")}`;
        });
    } else note(one.tag, `the network has a market already (run ${kept.runs} on this chain): the page for a network with none was not seen in this run`);
    const M1 = kept.market;
    await step(one, "B2 the page draws the market: its name, its price, its fee, Live", async () => {
        await until(`the market's name, ${PAIR}`, async () => (await exOne.text("#pair")) === PAIR);
        for (const [selector, what] of [["#strip #pair", "the market's name"], ["#last", "the price"], ["#feestat", "the fee"], ["#live", "Live"], ["#go", "the form's button"]]) await inView(one.page, exOne.scope.locator(selector), what); // prettier-ignore
        check((await exOne.text("#live")) === "Live", `the page says "${await exOne.text("#live")}"`);
        await shot(one, one.page, "b2-market");
        return `"${await exOne.text("#strip")}"`;
    });
    if (stopHere("open")) throw Object.assign(new Error("stopped where asked"), { stopped: true });
    // ---------------------------------------------------------------- the model's record of what the two do
    const accounts = ["one", "two"];
    const funds = [];
    const steps = [];
    let SHARE = 0, M2 = 0; // prettier-ignore
    const did = (sender, action, args) => void steps.push({ sender, action, args });
    // (A withdrawal is the wallet's transfer and no step of the model's: what was taken out is taken off the model's figure.)
    const out = new Map();
    /** The pages against the model, now: each person's Available of both tokens and of the pool's shares, to the atom. */
    const figures = async (views, label) => {
        const vector = model(accounts, funds, steps);
        const said = [];
        for (const [who, x] of views) {
            for (const [mine, theirs] of [[GOLD, 1], [SILVER, 2], [SHARE, 3]]) {
                if (!mine) continue;
                const want = rowOf(vector, who, theirs) - (out.get(`${who} ${theirs}`) ?? 0n);
                const have = await until(`${who}'s ${mine} is the model's ${want}`, async () => ((await x.available(mine)) ?? 0n) === want || undefined, 30000).catch(async () => (await x.available(mine)) ?? 0n);
                if (have !== true) throw new Error(`${label}: ${who}'s page says ${have} atoms of token ${mine}; the model says ${want}`);
                said.push(`${who} ${["aurum", "argent", "shares"][theirs - 1]} ${want}`);
            }
        }
        return { vector, said: said.join(", ") };
    };
    /** After a press that sends: the page says `done`; where the wallet's page comes first (Home shows it over ours), its one button. */
    const sends = async (p, x, done, approve = /^Approve /) => {
        let asked = "";
        await until(`the page says "${done}"`, async () => {
            if (!asked && walletAsk(x.page)) asked = await answerWallet(p, x.page, approve, "the wallet's page: its button");
            return (await x.text("#toast")).includes(done);
        });
        return asked;
    };
    const tally = (p, pushes) => `passkey asked: ${p.prompts().join(", ") || "nothing"}; transactions: ${p.pushes.length - pushes}`;

    // ---------------------------------------------------------------- B3 under Home's dock: the wallet's page shows over ours
    await step(one, "B3 Balances, Deposit, the sheet's Show: the wallet's own page over ours, named by Home; allowed, the sheet is as it was and says what is in the wallet", async () => {
        const { page } = one;
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.atab("balances");
        await exOne.press("#firstdeposit", "Balances: Deposit");
        await exOne.scope.locator("#dlg").waitFor({ timeout: T });
        check((await exOne.text("#dlg h3")) === "Deposit prod.argent", `the sheet is "${await exOne.text("#dlg h3")}"`);
        await exOne.press("#d-read", "the sheet: Show");
        const frame = await until("the wallet's own page", async () => walletAsk(page));
        const home = words(await page.locator("body").innerText());
        check(home.includes('@ex ("Exchange") wants to act through @tokens ("Wallet")'), `Home says "${home.slice(0, 200)}"`);
        check(frame.parentFrame() === page.mainFrame(), "the wallet's page is not a frame of Home's");
        await shot(one, page, "b3-wallet-over-ours");
        const says = await answerWallet(one, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
        // (What the page says on the way is kept: where the figure does not come, the failure says what came instead.)
        const seen = [];
        await until("the sheet says what is in the wallet", async () => {
            const now = `${(await exOne.count("#d-read")) ? "Show" : await exOne.text("#d-max")} | ${await exOne.text("#dmsg")} | ${await exOne.text("#toast")}`;
            if (seen.at(-1) !== now) seen.push(now);
            return (await exOne.text("#d-max")).includes("5,000");
        }).catch((e) => {
            throw new Error(`${e.message}; the sheet's wallet line | its word | the page's word, in turn: ${JSON.stringify(seen)}`);
        });
        check((await exOne.text("#dlg h3")) === "Deposit prod.argent", "the sheet is not as it was");
        return `the wallet: "${says.slice(0, 120)}…"; the sheet: "${await exOne.text("#dlg .sum")}"; ${tally(one, pushes)}`;
    });
    if (stopHere("read")) throw Object.assign(new Error("stopped where asked"), { stopped: true });
    await step(one, "B3 a deposit of 2,000 argent: ONE press of Deposit, the wallet's page over ours, Approve, and it is in", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.type("#d-amt", "2000", "the sheet: the amount");
        await exOne.send("#ok", "the sheet: Deposit");
        const asked = await sends(one, exOne, "Deposited");
        check(/Move 2000\.0000 prod\.argent from your balance to your account at @ex/.test(asked), `the wallet's page said "${asked.slice(0, 300)}"`);
        await until("2,000 argent available", async () => (await exOne.available(SILVER)) === 20000000n);
        check((await exOne.count("#dlg")) === 0, "the sheet is still open");
        funds.push({ account: "one", token: 2, spot: "20000000" });
        return `the wallet: "${asked.slice(asked.indexOf("Move"), asked.indexOf("Move") + 150)}"; ${tally(one, pushes)}`;
    });
    // C: A 64-BIT AMOUNT BEYOND 2^53, as decimal text from the page through the supervisor's check of the plugin's arguments, the wallet, and back.
    const DEEP = 10n ** 16n + 1n; // 1,000,000,000,000.0001 aurum
    await step(one, "C a deposit of 1,000,000,000,000.0001 aurum (more than 2^53 atoms): the page's decimal text is taken, to the atom", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        const before = (await exOne.balances()).find((r) => r.token === GOLD);
        check(before && atoms(before.cells[3]) === BIG, `the page says ${before?.cells[3]} aurum in the wallet; the wallet has ${BIG} atoms`);
        await exOne.press(`#acct tr[data-token="${GOLD}"] [data-fund="deposit"]`, "Balances: Deposit on aurum");
        await exOne.type("#d-amt", "1000000000000.0001", "the sheet: the amount");
        await exOne.send("#ok", "the sheet: Deposit");
        const asked = await sends(one, exOne, "Deposited");
        check(asked.includes("Move 1000000000000.0001 prod.aurum"), `the wallet's page said "${asked.slice(0, 300)}"`);
        await until("it is available, to the atom", async () => (await exOne.available(GOLD)) === DEEP);
        const row = (await exOne.balances()).find((r) => r.token === GOLD);
        funds.push({ account: "one", token: 1, spot: String(DEEP) });
        return `Available "${row.cells[1]}", In wallet "${row.cells[3]}" (the wallet had ${BIG} atoms); ${tally(one, pushes)}`;
    });
    await step(one, "C the wallet's own figure afterwards is what the page says is in the wallet", async () => {
        const wallet = [await inWallet(one, GOLD), await inWallet(one, SILVER)];
        check(wallet.join() === [BIG - DEEP, 30000000n].join(), `the wallet says ${wallet.join(", ")} atoms`);
        exOne.scope = await openFromMenu(one, "ex");
        const rows = await exOne.balances();
        const shown = [GOLD, SILVER].map((t) => rows.find((r) => r.token === t)?.cells[3]);
        check(atoms(shown[0]) === wallet[0] && atoms(shown[1]) === wallet[1], `the page says "${shown.join('", "')}" in the wallet; the wallet has ${wallet.join(", ")} atoms`);
        return `in the wallet: ${shown.join(" aurum, ")} argent`;
    });

    // ---------------------------------------------------------------- B2: a market made on the page, its fee set there
    const feeText = (FEE / 1e4).toFixed(2);
    await step(one, `B2 a new market from the picker: both tokens, 100 aurum and 200 argent, fee ${feeText}%`, async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.section("chart");
        await exOne.press("#pick", "the market's name");
        await exOne.press("#newmk", "the picker: New market");
        await exOne.scope.locator("#dlg").waitFor({ timeout: T });
        await exOne.choose("#m-base", String(GOLD), "the sheet: Token");
        await exOne.choose("#m-quote", String(SILVER), "the sheet: Priced in");
        await exOne.type("#m-b", "100", "the sheet: the token's amount");
        await exOne.type("#m-q", "200", "the sheet: the priced-in amount");
        await exOne.type("#m-fee", feeText, "the sheet: the fee");
        await shot(one, one.page, "b2-new-market");
        await exOne.send("#ok", "the sheet: Create");
        await sends(one, exOne, "Market created");
        did("one", "createMarket", { base: 1, quote: 2, baseAmount: "1000000", quoteAmount: "2000000", feePpm: FEE });
        M2 = await until("the new market is shown", async () => ((await exOne.text("#feestat")) === `${feeText}%` ? exOne.shown() : 0));
        check(M2 > M1, `the market shown is ${M2}`);
        SHARE = Number((await exOne.scope.locator("#detailtext").textContent()).match(/shares of token (\d+)/)?.[1] ?? 0);
        check(SHARE > SILVER, `the market's share token is ${SHARE}`);
        const { said } = await figures([["one", exOne]], "after the market is made");
        return `market ${M2}, shares are token ${SHARE}, "${await exOne.text("#strip")}"; the model: ${said}; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- B4: a limit order by ONE
    await step(one, "B4 ONE offers 10 aurum at 2.5: the order rests", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.market(M2);
        await exOne.order({ side: "SELL", kind: "limit", price: "2.5", amount: "10" });
        await until("it rests at 2.5", async () => Number((await exOne.text("#rests")).replace(/,/g, "")) === 2.5);
        await exOne.send("#go", "the form's button");
        await exOne.toast("Order placed");
        did("one", "placeLimit", { order: { market: 1, mode: 0, side: 1, amount: "100000", limit: { quote: "5", base: "2" }, kind: 0 } });
        await exOne.atab("orders");
        await until("one open order", async () => (await exOne.count("#acct tr[data-mark]")) === 1);
        const row = await exOne.text("#acct tr[data-mark]");
        const { said } = await figures([["one", exOne]], "after the order is placed");
        return `"${row}"; the model: ${said}; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- TWO, at the exchange's own address (390 wide, dark)
    let exTwo;
    // WITH HOME NOT OPEN IN THE BROWSER (the tab that showed Home goes to the app's address, as a link or a bookmark
    // would take it). Not fatal: the walk says it and goes on with Home open in another tab.
    await step(two, "B1 the exchange at its own address, Home open in no tab: the page draws", async () => {
        const { page } = two;
        const entered = await atOwnAddress(two, page, B);
        const drawn = await until("the page draws", async () => (await page.locator("#strip #pair, #nomarkets").count()) > 0, 20000).catch(() => false);
        const body = words(await page.locator("body").innerText());
        await shot(two, page, "b1-own-address-home-not-open");
        await page.goto(`${HOME}/`);
        await page.waitForFunction((name) => window.__home?.account === name, B, { timeout: T });
        check(drawn, `on the way in: "${entered || "nothing asked"}"; then, 20 s after the page was served, it shows "${body}" (nothing): the wallet's and Profiles' pages draw in the same place`);
        return `on the way in: "${entered || "nothing asked"}"`;
    }, { fatal: false });
    await step(two, "B1 the exchange at its own address in a second tab (Home open in the first): the page draws, dark, in the window's width, signed in as the person", async () => {
        const page = (two.tab = await two.context.newPage());
        two.markPrompts();
        const entered = await atOwnAddress(two, page, B);
        await page.locator("#strip #pair").waitFor({ timeout: T });
        exTwo = ex(two, page, page);
        const drawn = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth - innerWidth, bg: getComputedStyle(document.body).backgroundColor, header: !!document.querySelector("header") }));
        const lum = drawn.bg.match(/\d+/g).slice(0, 3).reduce((t, v) => t + Number(v), 0);
        check(drawn.scroll <= 0, `the page is ${drawn.scroll} px wider than the window`);
        check(lum < 200, `the device is dark and the page's background is ${drawn.bg}`);
        await exTwo.market(M2);
        await exTwo.section("order");
        await until("the form knows the person", async () => (await exTwo.text("#go")) !== "Sign in", 30000);
        await shot(two, page, "b1-own-address");
        return `on the way in: "${entered || "nothing asked"}" (passkey asked: ${two.prompts().join(", ") || "nothing"}); "${await exTwo.text("#pair")}", the form's button says "${await exTwo.text("#go")}", background ${drawn.bg}`;
    });
    // C: WHERE THIS BROWSER KEEPS WHAT THE SUPERVISOR'S FRAME STORES. The wallet keeps a request there, and the hop to
    // the wallet's own address rests on its page finding it: measured, with a mark of the walk's own left under Home's
    // page and looked for under the exchange's (both removed after).
    await step(two, "C what the supervisor's frame stores under Home's page, looked for by its frame under the exchange's own address", async () => {
        const host = (page) => page.frames().find((f) => {
            try {
                const u = new URL(f.url());
                return u.host === `supervisor.${ROOT}` && u.pathname === "/host.html";
            } catch {
                return false;
            }
        }); // prettier-ignore
        const MARK = "ex-walk-mark";
        const under = await until("the supervisor's frame under Home's page", async () => host(two.page));
        const own = await until("the supervisor's frame under the exchange's page", async () => host(two.tab));
        await under.evaluate((name) => new Promise((resolve, reject) => {
            localStorage.setItem(name, "1");
            const open = indexedDB.open(name, 1);
            open.onupgradeneeded = () => open.result.createObjectStore("mark");
            open.onsuccess = () => (open.result.close(), resolve());
            open.onerror = () => reject(open.error);
        }), MARK); // prettier-ignore
        const look = (frame) => frame.evaluate(async (name) => ({ local: localStorage.getItem(name) === "1", indexed: (await indexedDB.databases()).some((d) => d.name === name) }), MARK);
        const [there, here] = [await look(under), await look(own)];
        for (const frame of [under, own]) {
            await frame.evaluate((name) => new Promise((resolve) => {
                localStorage.removeItem(name);
                const gone = indexedDB.deleteDatabase(name);
                gone.onsuccess = gone.onerror = gone.onblocked = () => resolve();
            }), MARK); // prettier-ignore
        }
        check(there.local && there.indexed, `the mark is not where it was left: ${JSON.stringify(there)}`);
        two.apart = !here.indexed;
        const word = (one) => (one ? "one for both pages" : "APART");
        return `localStorage: ${word(here.local)}; IndexedDB: ${word(here.indexed)} (home.${ROOT} and ex.${ROOT}: one registrable domain)`;
    }, { fatal: false }); // prettier-ignore
    await step(two, "B3 at the app's own address, Balances, Show wallet: the wallet's sentence at the foot of the page with ONE button, Open wallet; the wallet's page; back at the exchange with the wallet's figures", async () => {
        const page = two.tab;
        two.markPrompts();
        await exTwo.atab("balances");
        await exTwo.press("#readwallet", "Balances: Show wallet");
        const open = page.locator("#toast button");
        await open.waitFor({ state: "visible", timeout: T });
        const said = await exTwo.text("#toast");
        check((await page.locator("#toast button").count()) === 1 && said.endsWith("Open wallet"), `the page says "${said}"`);
        await shot(two, page, "b3-own-show-wallet");
        await press(two, page, page, open, "the foot of the page: Open wallet");
        const vault = await arriveAtWallet(two, page);
        const there = await walletKnows(two, page, /^Let @ex read these$/);
        if (!there.known) {
            // THE WALLET AT ITS OWN ADDRESS DOES NOT KNOW WHAT WAS ASKED AT THE EXCHANGE'S. Its page has no way back to
            // the exchange: the person goes to the exchange's address again, where "Show wallet" is as it was.
            await shot(two, page, "b3-own-wallet-not-known");
            red(two.tag, `AT THE WALLET'S OWN ADDRESS THE WALLET DOES NOT KNOW THE READ ASKED AT THE EXCHANGE'S OWN ADDRESS: "${there.says.slice(0, 230)}"`);
            await atOwnAddress(two, page, B);
            await exTwo.atab("balances");
            await until("the balances", async () => (await exTwo.count("#firstdeposit")) + (await exTwo.count("#acct tr[data-token]")) > 0);
            const offered = await until('"Show wallet", or the wallet\'s figures', async () => ((await exTwo.count("#readwallet")) ? "is offered as before" : (await exTwo.count("#acct tr[data-token]")) ? "IS NOT OFFERED, with rows shown" : undefined), 20000).catch(() => "is not offered, and no row is shown");
            return `the page said "${said}"; ${vault ? `ON THE WAY THE VAULT ASKED "${vault}" (one more press); ` : ""}THE WALLET DID NOT KNOW THE REQUEST; at the exchange's address again "Show wallet" ${offered}; passkey asked: ${two.prompts().join(", ") || "nothing"}`;
        }
        const says = await answerWallet(two, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
        const after = await backFromWallet(two, page);
        await exTwo.atab("balances");
        // BACK, THE PAGE IS LOADED ANEW and asks the wallet again by itself, once (the dock's rule for an app at its own
        // address): the figures show with no second press. "Show wallet" still offered is a press that was not taken.
        await until("the balances", async () => (await exTwo.count("#firstdeposit")) + (await exTwo.count("#acct tr[data-token]")) > 0);
        const again = await until("the wallet's figures", async () => ((await exTwo.count("#acct tr[data-token]")) && !(await exTwo.count("#readwallet")) ? "shown" : undefined), 20000).catch(() => "offered again");
        if (again === "offered again") {
            red(two.tag, 'BACK FROM THE WALLET\'S PAGE WITH THE READ ALLOWED, THE PAGE STILL OFFERS "Show wallet": pressed a second time to go on');
            await exTwo.press("#readwallet", "Balances: Show wallet, again");
        }
        await until("the page says what is in the wallet", async () => (await exTwo.count("#readwallet")) === 0);
        return `the page said "${said}"; ${vault ? `ON THE WAY THE VAULT ASKED "${vault}" (one more press); ` : ""}the wallet: "${says.slice(0, 100)}…", then "${after.slice(0, 60)}…"; back at ${page.url().slice(0, 60)}; passkey asked: ${two.prompts().join(", ") || "nothing"}`;
    });
    await step(two, "B3 at the app's own address, a deposit of 1,000 argent: the sheet says the wallet's sentence with Open wallet; Approve at the wallet; back, the sheet is as it was; Deposit again, and it is in", async () => {
        const page = two.tab;
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.atab("balances");
        if (await exTwo.count(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`)) await exTwo.press(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`, "Balances: Deposit on argent");
        else await exTwo.press("#firstdeposit", "Balances: Deposit");
        await page.locator("#dlg").waitFor({ timeout: T });
        const wallet = await exTwo.text("#dlg .sum");
        await exTwo.type("#d-amt", "1000", "the sheet: the amount");
        await exTwo.send("#ok", "the sheet: Deposit");
        await until("the sheet says the wallet's sentence with Open wallet", async () => (await exTwo.count("#dask")) > 0).catch(async (e) => {
            const state = await page.evaluate(() => ({ sheet: !!document.querySelector("#dlg"), open: document.querySelector("#dlg")?.open, said: document.querySelector("#dmsg")?.textContent, button: document.querySelector("#ok")?.disabled ? "sending" : "at rest", toast: document.querySelector("#toast")?.textContent ?? null, amount: document.querySelector("#d-amt")?.value }));
            throw new Error(`${e.message}; the sheet: ${JSON.stringify(state)}`);
        });
        const sentence = await exTwo.text("#dmsg");
        await shot(two, page, "b3-own-needs-user");
        await exTwo.press("#dask", "the sheet: Open wallet");
        const vault = await arriveAtWallet(two, page);
        const there = await walletKnows(two, page, /^Approve /);
        if (!there.known) {
            // THE SAME AT THE WALLET FOR A PAYMENT: no deposit can be made from the app's own address in this browser.
            // The person goes to the exchange's address again: the sheet is as it was, and is put away.
            await shot(two, page, "b3-own-deposit-not-known");
            red(two.tag, `AT THE WALLET'S OWN ADDRESS THE WALLET DOES NOT KNOW THE DEPOSIT ASKED AT THE EXCHANGE'S OWN ADDRESS ("${there.says.slice(0, 90)}…"): NO DEPOSIT FROM THE APP'S OWN ADDRESS IN THIS BROWSER`);
            await atOwnAddress(two, page, B);
            await until("the sheet is open again", async () => (await exTwo.count("#dlg")) > 0, 20000).catch(() => {});
            const kept = (await exTwo.count("#dlg")) ? `the sheet "${await exTwo.text("#dlg h3")}" with "${await exTwo.value("#d-amt")}"` : "no sheet";
            check(kept === 'the sheet "Deposit prod.argent" with "1000"', `THE DEPOSIT'S DRAFT IS NOT KEPT across the visit to the wallet: the page came back with ${kept}`);
            await exTwo.press("#dlg button.ghost", "the sheet: Cancel");
            await until("the sheet has gone", async () => (await exTwo.count("#dlg")) === 0);
            two.noHop = true;
            return `the sheet: "${wallet}", then "${sentence}"; ${vault ? `ON THE WAY THE VAULT ASKED "${vault}" (one more press); ` : ""}THE WALLET DID NOT KNOW THE REQUEST; at the exchange's address again: ${kept}, put away with Cancel; ${tally(two, pushes)}`;
        }
        const says = await answerWallet(two, page, /^Approve /, "the wallet's page: Approve");
        const after = await backFromWallet(two, page);
        // WHAT THE FORM HOLDS AFTER THE VISIT: the sheet, with the amount.
        await until("the sheet is open again", async () => (await exTwo.count("#dlg")) > 0, 20000).catch(() => {});
        const kept = (await exTwo.count("#dlg")) ? `the sheet "${await exTwo.text("#dlg h3")}" with "${await exTwo.value("#d-amt")}"` : "no sheet";
        check(kept === 'the sheet "Deposit prod.argent" with "1000"', `THE DEPOSIT'S DRAFT IS NOT KEPT across the visit to the wallet: the page came back with ${kept}`);
        await shot(two, page, "b3-own-back");
        await exTwo.send("#ok", "the sheet: Deposit, again");
        await exTwo.toast("Deposited");
        await until("1,000 argent available", async () => (await exTwo.available(SILVER)) === 10000000n);
        funds.push({ account: "two", token: 2, spot: "10000000" });
        return `the sheet: "${wallet}", then "${sentence}"; ${vault ? `ON THE WAY THE VAULT ASKED "${vault}" (one more press); ` : ""}the wallet: "${says.slice(Math.max(0, says.indexOf("Move")), Math.max(0, says.indexOf("Move")) + 110)}"; then "${after.slice(0, 70)}…"; back with ${kept}; ${tally(two, pushes)}`;
    });
    // WHERE THE WALLET'S OWN ADDRESS DID NOT KNOW THE DEPOSIT: the person makes it under Home's dock, where the wallet's
    // page shows over ours (the way ONE went), AND GOES ON UNDER THE DOCK, 390 wide and dark: no deposit can be made
    // from the app's own address in this browser. (What the page there does with a person's own action when it is
    // alone in the browser is the walk's last step for TWO.)
    if (two.noHop) {
        await step(two, "B3 TWO's deposit of 1,000 argent under Home's dock instead, 390 wide: added from Home, the wallet's page over ours, Approve, and it is in; the page at the app's own address, its Balances shown now, says the same", async () => {
            const { page } = two;
            two.markPrompts();
            const pushes = two.pushes.length;
            await page.bringToFront();
            const under = ex(two, page, await addFromStore(two));
            two.added = true;
            await under.atab("balances");
            if (await under.count(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`)) await under.press(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`, "Balances: Deposit on argent");
            else await under.press("#firstdeposit", "Balances: Deposit");
            await under.scope.locator("#dlg").waitFor({ timeout: T });
            check((await under.text("#dlg h3")) === "Deposit prod.argent", `the sheet is "${await under.text("#dlg h3")}"`);
            await under.type("#d-amt", "1000", "the sheet: the amount");
            await under.send("#ok", "the sheet: Deposit");
            const asked = await sends(two, under, "Deposited");
            check(/Move 1000\.0000 prod\.argent from your balance to your account at @ex/.test(asked), `the wallet's page said "${asked.slice(0, 300)}"`);
            await until("1,000 argent available under the dock", async () => (await under.available(SILVER)) === 10000000n);
            await shot(two, page, "b3-two-deposit-under-the-dock");
            await two.tab.bringToFront();
            await until("1,000 argent available at the app's own address", async () => (await exTwo.available(SILVER)) === 10000000n);
            funds.push({ account: "two", token: 2, spot: "10000000" });
            await page.bringToFront();
            exTwo = under;
            return `the wallet: "${asked.slice(asked.indexOf("Move"), asked.indexOf("Move") + 110)}"; Available at the app's own address after: 1,000; TWO GOES ON UNDER THE DOCK; ${tally(two, pushes)}`;
        });
    }

    // ---------------------------------------------------------------- B4: the take by TWO, and both against the model
    let tape;
    await step(two, "B4 TWO buys 30 aurum at the market, no worse than 3: through the pool and ONE's order", async () => {
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.market(M2);
        await exTwo.order({ side: "BUY", kind: "market", amount: "30", worst: "3" });
        await until("the form says what it would average", async () => /\d/.test(await exTwo.text("#avg")));
        const preview = `${await exTwo.text("#r-avg")}; ${await exTwo.text("#r-est")}; ${await exTwo.text("#r-returned")}`;
        await shot(two, exTwo.page, "b4-take");
        await exTwo.send("#go", "the form's button");
        await exTwo.toast("Bought");
        const toast = await exTwo.text("#toast");
        did("two", "take", { market: 1, mode: 0, side: 0, amount: "300000", worstPrice: { quote: "3", base: "1" }, atLeast: "0" });
        const { vector, said } = await figures([["two", exTwo], ["one", exOne]], "after the take").catch(async (e) => {
            // (Where the figures stand still a person loads the page again: what it says then goes with the failure.)
            if (exTwo.scope !== two.tab) throw e;
            const stood = [await exTwo.available(GOLD), await exTwo.available(SILVER)];
            await two.tab.reload();
            const again = await until("the balances, loaded again", async () => {
                const now = [await exTwo.available(GOLD), await exTwo.available(SILVER)];
                return now.every((v) => v !== null) && now.join() !== stood.join() ? now : undefined;
            }, 20000).catch(() => stood);
            throw new Error(`${e.message}; the page stood at ${stood.join(" and ")} atoms of aurum and argent; LOADED AGAIN it says ${again.join(" and ")}`);
        });
        tape = vector.steps[steps.length - 1].expect;
        check(tape.refused === null, `the model refuses the take: ${tape.refused}`);
        return `the form: ${preview}; the page: "${toast}"; the model: ${JSON.stringify(tape.result)}; ${said}; ${tally(two, pushes)}`;
    });
    if (stopHere("take")) throw Object.assign(new Error("stopped where asked"), { stopped: true });
    await step(two, "B4 the tape shows the trade at the price reached, on both pages", async () => {
        const traded = tape.events.filter((e) => e.name === "traded");
        check(traded.length >= 1, `the model's take has ${traded.length} trades`);
        const said = [];
        for (const x of [exTwo, exOne]) {
            await x.market(M2);
            await x.section("trades");
            const rows = await until("the tape has the trade", async () => {
                const got = await x.scope.locator("#traderows .tr").evaluateAll((all) => all.map((r) => [...r.querySelectorAll("span")].map((c) => c.textContent.trim())));
                return got.length >= traded.length ? got : undefined;
            });
            // (Newest first on the page; the model's events in the order they happened.)
            for (const [at, e] of [...traded].reverse().entries()) {
                const [, side, base, quote] = e.fields;
                const price = Number(quote) / Number(base), shown = Number(rows[at][0].replace(/[^0-9.]/g, "")), places = (rows[at][0].split(".")[1] ?? "").length; // prettier-ignore
                check(Math.abs(shown - price) <= 0.5 / 10 ** places + 1e-9, `${x.p.label}'s tape says ${rows[at][0]}; the model's trade is ${quote} for ${base}: ${price}`);
                check(atoms(rows[at][1]) === BigInt(base), `${x.p.label}'s tape says ${rows[at][1]} aurum; the model's trade is ${base} atoms`);
                check(rows[at][0].startsWith(side === 0 ? "▲" : "▼"), `${x.p.label}'s tape marks a ${side === 0 ? "buy" : "sale"} "${rows[at][0]}"`);
            }
            said.push(`${x.p.label}: ${rows.slice(0, traded.length).map((r) => r.slice(0, 2).join(" × ")).join("; ")}`);
            check(Number((await x.text("#last")).replace(/,/g, "")) > 2, `${x.p.label}'s page says the price is ${await x.text("#last")}`);
        }
        return `${said.join(" | ")}; the model: ${traded.map((e) => `${e.fields[3]}/${e.fields[2]}`).join(", ")}`;
    });
    await step(one, "B4 ONE's order was bought: Collect, and the argent is ONE's", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.atab("orders");
        const collect = exOne.narrow ? "#acct [data-collect-n]" : "#acct [data-collect]";
        await exOne.scope.locator(collect).first().waitFor({ timeout: T });
        const row = await exOne.text("#acct tr[data-mark]");
        await exOne.send(collect, "Open orders: Collect");
        await exOne.toast("Collected");
        did("one", "claim", { order: "1" });
        const { vector, said } = await figures([["one", exOne], ["two", exTwo]], "after the collect");
        check(vector.steps[steps.length - 1].expect.refused === null, `the model refuses the collect: ${vector.steps[steps.length - 1].expect.refused}`);
        return `the row said "${row}"; the model: ${said}; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- B5: cancelled by a press, and by the page at its time
    await step(one, "B5 a bid of 5 aurum at 1.5, cancelled by its row's Cancel", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.market(M2);
        await exOne.order({ side: "BUY", kind: "limit", price: "1.5", amount: "5" });
        await exOne.send("#go", "the form's button");
        await exOne.toast("Order placed");
        did("one", "placeLimit", { order: { market: 1, mode: 0, side: 0, amount: "50000", limit: { quote: "3", base: "2" }, kind: 0 } });
        await exOne.atab("orders");
        const cancel = exOne.scope.locator("#acct tr[data-mark] [data-cancel]");
        await until("the bid's row", async () => (await cancel.count()) >= 1);
        const id = await cancel.last().getAttribute("data-cancel");
        const rows = await exOne.count("#acct tr[data-mark]");
        const held = await figures([["one", exOne]], "while the bid rests");
        await exOne.atab("orders");
        await exOne.send(`#acct [data-cancel="${id}"]`, "Open orders: Cancel");
        await exOne.toast("Order cancelled");
        const order = held.vector.steps[steps.length - 1].expect.result.order;
        did("one", "cancel", { order });
        await until("the row is gone", async () => (await exOne.count("#acct tr[data-mark]")) === rows - 1);
        const { said } = await figures([["one", exOne]], "after the cancel");
        return `order ${id} on the page, ${order} in the model; resting: ${held.said}; cancelled: ${said}; ${tally(one, pushes)}`;
    });
    let timed;
    await step(one, "B5 a bid with a time a minute away: placed, and its row says the app cancels it then", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.order({ side: "BUY", kind: "limit", price: "1.25", amount: "4" });
        await exOne.choose("#expires", "custom", "the form: Expires");
        const now = new Date();
        const typed = `${now.getUTCFullYear()}${String(now.getUTCMonth() + 1).padStart(2, "0")}${String(now.getUTCDate()).padStart(2, "0")}${String(now.getUTCHours()).padStart(2, "0")}${String(now.getUTCMinutes()).padStart(2, "0")}`;
        await exOne.type("#expat", typed, "the form: the date");
        await exOne.send("#go", "the form's button");
        await exOne.toast("Order placed");
        const placed = Date.now();
        did("one", "placeLimit", { order: { market: 1, mode: 0, side: 0, amount: "40000", limit: { quote: "5", base: "4" }, kind: 0 } });
        await exOne.atab("orders");
        const row = exOne.scope.locator("#acct tr[data-mark]").last();
        await until("the row says when", async () => /cancels at/.test(await row.innerText()));
        timed = { placed, id: await row.getAttribute("data-mark"), pushes: one.pushes.length, prompts: one.prompts().length, order: model(accounts, funds, steps).steps[steps.length - 1].expect.result.order };
        return `"${words(await row.innerText())}"; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- B6: the pool (TWO enters while ONE's order waits for its time)
    let shares = 0n;
    await step(two, "B6 TWO enters the pool with 100 argent: shares appear", async () => {
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.market(M2);
        await exTwo.atab("pool");
        await exTwo.press('[data-pool="join"]', "the pool: Enter pool");
        await exTwo.scope.locator("#dlg").waitFor({ timeout: T });
        await exTwo.type("#p-quote", "100", "the sheet: argent");
        await until("the sheet says the shares", async () => /\d/.test(await exTwo.text("#p-shares")));
        const preview = `${await exTwo.text("#p-shares")}, at least ${await exTwo.text("#p-least")}`;
        await shot(two, exTwo.page, "b6-enter");
        await exTwo.send("#ok", "the sheet: its button");
        await exTwo.toast("Entered pool");
        did("two", "enterPool", { market: 1, base: "0", quote: "1000000", atLeast: "0" });
        const { vector, said } = await figures([["two", exTwo]], "after entering the pool");
        shares = BigInt(vector.steps[steps.length - 1].expect.result.shares);
        check(shares > 0n && rowOf(vector, "two", 3) === shares, `the model gives ${shares} shares`);
        await exTwo.atab("pool");
        await until("the pool tab says the shares", async () => atoms((await exTwo.text("#myshares")).split("·")[0]) === shares);
        return `the sheet: ${preview}; the model: ${shares} shares; ${said}; "${await exTwo.text("#myshares")}"; ${tally(two, pushes)}`;
    });
    await step(one, "B5 at its time the page cancels ONE's bid, with no press, while the page is open", async () => {
        await exOne.atab("orders");
        await until("the timed order is gone", async () => (await exOne.count(`#acct tr[data-mark="${timed.id}"]`)) === 0, 180000);
        const after = ((Date.now() - timed.placed) / 1000).toFixed(0);
        did("one", "cancel", { order: timed.order });
        const { said } = await figures([["one", exOne]], "after the page's cancel");
        check(one.pushes.length - timed.pushes === 1, `${one.pushes.length - timed.pushes} transactions left the page since the order was placed`);
        return `gone ${after} s after it was placed (a minute is the least); one transaction, no press; passkey asked since: ${one.prompts().slice(timed.prompts).join(", ") || "nothing"}; the model: ${said}`;
    });
    await step(one, "B6 ONE sells 1 aurum at the market: the take goes through the pool TWO is in", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.order({ side: "SELL", kind: "market", amount: "1", worst: "1" });
        await until("the form says what it would average", async () => /\d/.test(await exOne.text("#avg")));
        await exOne.send("#go", "the form's button");
        await exOne.toast("Sold");
        did("one", "take", { market: 1, mode: 0, side: 1, amount: "10000", worstPrice: { quote: "1", base: "1" }, atLeast: "0" });
        const { vector, said } = await figures([["one", exOne], ["two", exTwo]], "after the sale");
        const answer = vector.steps[steps.length - 1].expect;
        check(answer.refused === null && answer.result.levels === 0, `the model's sale: ${JSON.stringify(answer.result ?? answer.refused)}`);
        return `the model: ${JSON.stringify(answer.result)}; ${said}; ${tally(one, pushes)}`;
    });
    await step(two, "B6 TWO leaves the pool with all the shares", async () => {
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.atab("pool");
        await exTwo.press('[data-pool="leave"]', "the pool: Exit pool");
        await exTwo.scope.locator("#dlg").waitFor({ timeout: T });
        await exTwo.press("#x-max", "the sheet: all the shares");
        check(atoms(await exTwo.value("#x-amt")) === shares, `the sheet's shares are "${await exTwo.value("#x-amt")}"; TWO has ${shares} atoms`);
        const out = await exTwo.text("#x-out");
        await exTwo.send("#ok", "the sheet: its button");
        await exTwo.toast("Exited pool");
        did("two", "exitPool", { market: 1, shares: String(shares), atLeast: { base: "0", quote: "0" } });
        const { vector, said } = await figures([["two", exTwo], ["one", exOne]], "after leaving the pool");
        check(vector.steps[steps.length - 1].expect.refused === null && rowOf(vector, "two", 3) === 0n, "the model keeps shares for TWO");
        return `the sheet said "${out}"; the model: ${said}; ${tally(two, pushes)}`;
    });

    // ---------------------------------------------------------------- B7: the history, which the token service does not let be read
    for (const [p, x] of [[one, exOne], [two, exTwo]]) {
        await step(p, "B7 History: not read is not none (Not available, with Refresh); what the node said is behind Details", async () => {
            await x.atab("history");
            await until("the history's answer", async () => (await x.count("#acct #unread")) + (await x.count("#acct tr[data-seq]")) + (await x.count("#acct .empty")) > 0);
            const panel = await x.text("#acct");
            if (await x.count("#acct tr[data-seq]")) return `the history is read: ${await x.count("#acct tr[data-seq]")} lines ("${panel.slice(0, 160)}")`;
            check((await x.text("#acct #unread .badge")) === "Not available" && (await x.count("#acct #reread")) === 1, `the panel says "${panel}"`);
            check(!/No history/.test(panel), `the panel says "${panel}"`);
            await inView(x.page, x.scope.locator("#acct #unread"), "Not available");
            await x.press("#details summary", "Details");
            const why = ((await x.scope.locator("#detailtext").textContent()) ?? "").split("\n").find((line) => line.startsWith("history could not be read")) ?? "";
            check(why.length > "history could not be read: ".length, `Details says "${why}"`);
            check(!panel.includes(why.slice(27, 60)), "the node's words are on the panel");
            await shot(p, x.page, "b7-history");
            await x.press("#details summary", "Details, closed again");
            return `the panel: "${panel}"; Details: "${why}"`;
        });
    }

    // ---------------------------------------------------------------- B8: back to the wallet
    await step(one, "B8 ONE withdraws 50 argent: the wallet's page over ours says what moves, its button; Available is down, and what the page says is in the wallet", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        const before = await exOne.available(SILVER);
        await exOne.press(`#acct tr[data-token="${SILVER}"] [data-fund="withdraw"]`, "Balances: Withdraw on argent");
        await exOne.scope.locator("#dlg").waitFor({ timeout: T });
        await exOne.type("#d-amt", "50", "the sheet: the amount");
        await exOne.send("#ok", "the sheet: Withdraw");
        const asked = await sends(one, exOne, "Withdrawn");
        await until("50 argent fewer", async () => (await exOne.available(SILVER)) === before - 500000n);
        out.set("one 2", 500000n);
        const shown = (await exOne.balances()).find((r) => r.token === SILVER)?.cells[3];
        const wallet = await inWallet(one, SILVER);
        exOne.scope = await openFromMenu(one, "ex");
        const again = (await exOne.balances()).find((r) => r.token === SILVER)?.cells[3];
        if (shown === "—" || atoms(shown) !== wallet) red(one.tag, `AFTER THE WITHDRAWAL the page said "${shown}" argent in the wallet; the wallet has ${wallet} atoms (opened again, the page says "${again}")`);
        return `the wallet's page: ${asked ? `"${asked.slice(0, 130)}"` : "NOT SHOWN"}; In wallet on the page right after: "${shown}", the wallet's own figure ${wallet} atoms, the page opened again: "${again}"; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- each at the other place
    await step(two, "B1 TWO under Home's dock, 390 wide: added from Home, opened; the same figures", async () => {
        const { page } = two;
        // (Where the person went on under the dock, the page at the app's own address is not the one that was acted
        // on: it is loaded again, and its figures are read as they are when the two are compared.)
        const at = two.added ? ex(two, two.tab, two.tab) : exTwo;
        if (two.added) {
            await two.tab.reload();
            await two.tab.locator("#strip #pair").waitFor({ timeout: T });
        }
        const own = two.added ? null : [await at.available(GOLD), await at.available(SILVER)];
        await page.bringToFront();
        // (Added already where the person's deposit had to be made under the dock: opened from the network's menu then.)
        const frame = two.added ? await openFromMenu(two, "ex") : await addFromStore(two);
        const under = ex(two, page, frame);
        const bar = await page.evaluate(() => {
            const frame = [...document.querySelectorAll("iframe")].find((f) => f.getBoundingClientRect().height > 100 && getComputedStyle(f).visibility !== "hidden" && f.src.includes("//ex."));
            const header = document.querySelector("header, #bar, #dock") ?? document.body.firstElementChild;
            const r = frame.getBoundingClientRect(), h = header.getBoundingClientRect(); // prettier-ignore
            return { top: r.top, width: r.width, bottom: h.bottom, text: header.innerText.replace(/\s+/g, " ").trim(), w: innerWidth };
        });
        check(bar.top >= bar.bottom - 1 && Math.abs(bar.width - bar.w) < 2, `the dock and the page: ${JSON.stringify(bar)}`);
        const drawn = await frame.evaluate(() => ({ scroll: document.documentElement.scrollWidth - innerWidth, bg: getComputedStyle(document.body).backgroundColor }));
        check(drawn.scroll <= 0, `the page is ${drawn.scroll} px wider than its frame`);
        const there = await until("the same figures under the dock", async () => {
            const now = [await under.available(GOLD), await under.available(SILVER)];
            const theirs = own ?? [await at.available(GOLD), await at.available(SILVER)];
            return now.every((v) => v !== null) && now.join() === theirs.join() ? now : undefined;
        });
        await shot(two, page, "b1-two-under-the-dock");
        exTwo = under;
        return `bar "${bar.text.slice(0, 60)}"; background ${drawn.bg}; Available ${there.join(" and ")} atoms, as at the app's address`;
    });
    await step(one, "B1 ONE at the exchange's own address, 1280 wide: the page draws, with the same figures", async () => {
        const own = [await exOne.available(GOLD), await exOne.available(SILVER)];
        const tab = await one.context.newPage();
        one.markPrompts();
        const entered = await atOwnAddress(one, tab, A);
        await tab.locator("#strip #pair").waitFor({ timeout: T });
        const at = ex(one, tab, tab);
        const there = await until("the same figures at the app's address", async () => {
            const now = [await at.available(GOLD), await at.available(SILVER)];
            return now.join() === own.join() ? now : undefined;
        });
        const drawn = await tab.evaluate(() => ({ scroll: document.documentElement.scrollWidth - innerWidth, bg: getComputedStyle(document.body).backgroundColor }));
        check(drawn.scroll <= 0, `the page is ${drawn.scroll} px wider than the window`);
        await shot(one, tab, "b1-one-own-address");
        one.own = at;
        return `on the way in: "${entered || "nothing asked"}" (passkey asked: ${one.prompts().join(", ") || "nothing"}); Available ${there.join(" and ")} atoms; background ${drawn.bg}`;
    });

    // ---------------------------------------------------------------- B9: signed out; another person in the same browser; back
    const zero = (text) => text === "—" || text === "" || atoms(text.split(" ")[0]) === 0n;
    let before = [];
    await step(one, "B9 ONE signs out in Home: the exchange at its own address, left open and then loaded again, shows no figure of anybody", async () => {
        const at = one.own;
        before = [await at.available(GOLD), await at.available(SILVER)];
        const shown = async () => {
            await at.section("order");
            const now = { go: await at.text("#go"), avail: await at.text("#avail") };
            await at.section("account");
            now.rows = await at.count("#acct tr");
            return now;
        };
        await one.page.bringToFront();
        await signOut(one);
        await at.page.bringToFront();
        await at.section("order");
        await until("the open page knows nobody", async () => (await at.text("#go")) === "Sign in", 15000).catch(() => {});
        const open = await shown();
        if (open.go !== "Sign in" || open.rows) red(one.tag, `SIGNED OUT IN HOME, THE PAGE LEFT OPEN at the app's own address still shows: button "${open.go}", Available "${open.avail}", ${open.rows} rows of the account`);
        // Loaded again: the node sends the page load to the network's sign-in page, or the page is drawn for nobody.
        await at.page.goto(`${originOf("ex")}/`);
        const where = await until("the page, or the sign-in page", async () => {
            if (hostOf(at.page) === `supervisor.${ROOT}`) return "the sign-in page";
            return hostOf(at.page) === `ex.${ROOT}` && (await at.page.locator("#go").count()) ? "the exchange" : undefined;
        });
        let again;
        if (where === "the exchange") {
            await at.section("order");
            await until("the page loaded again knows nobody", async () => (await at.text("#go")) === "Sign in", 15000).catch(() => {});
            const now = await shown();
            if (now.go !== "Sign in" || !zero(now.avail) || now.rows) red(one.tag, `SIGNED OUT IN HOME, THE EXCHANGE LOADED AGAIN at its own address is drawn for the person who left: button "${now.go}", Available "${now.avail}", ${now.rows} rows of the account`);
            again = `the exchange: button "${now.go}", Available "${now.avail}", ${now.rows} rows`;
        } else {
            const body = words(await at.page.locator("body").innerText());
            check(!body.includes("prod.aurum") && !/\d{3},\d{3}/.test(body), `the sign-in page says "${body.slice(0, 200)}"`);
            again = `the sign-in page ("${body.slice(0, 60)}…")`;
        }
        await shot(one, at.page, "b9-signed-out");
        return `left open: button "${open.go}", Available "${open.avail}", ${open.rows} rows; loaded again: ${again}`;
    });
    const C = freeName("thr");
    await step(one, "B9 another person signs up in the browser ONE signed out of: the exchange under Home's dock shows them nothing of ONE's, and neither does it at its own address", async () => {
        one.markPrompts();
        await one.page.bringToFront();
        await signUp(one, C);
        const { page } = one;
        const frame = await addFromStore(one);
        const x = ex(one, page, frame);
        await x.section("order");
        await until("the form's button", async () => (await x.text("#go")) !== "");
        const under = { go: await x.text("#go"), avail: await x.text("#avail") };
        await x.atab("balances");
        await until("the balances under the dock", async () => (await x.count("#firstdeposit")) + (await x.count("#acct tr[data-token]")) > 0);
        const rows = (await x.balances()).filter((r) => !zero(r.available));
        await x.atab("orders");
        const orders = await x.count("#acct tr");
        check(rows.length === 0 && orders === 0 && zero(under.avail), `UNDER THE DOCK THE NEW PERSON IS SHOWN: Available "${under.avail}", balances ${JSON.stringify(rows)}, ${orders} rows of orders (ONE had ${before.join(" and ")} atoms)`);
        await shot(one, page, "b9-another-person-under-the-dock");
        // At the app's own address, where ONE was entered before they signed out in Home.
        const tab = await one.context.newPage();
        let asked = "";
        const entered = await atOwnAddress(one, tab, C).catch(async () => {
            asked = words(await tab.locator("body").innerText().catch(() => "")).slice(0, 200);
            return null;
        });
        let there = `not entered: the page at ${tab.url().slice(0, 60)} says "${asked}"`;
        if (entered === null) red(one.tag, `SIGNED IN AT HOME AS ${C}, THE EXCHANGE'S OWN ADDRESS did not open as them: ${there}`);
        else {
            const at = ex(one, tab, tab);
            await tab.locator("#strip #pair").waitFor({ timeout: T });
            await at.section("order");
            await until("the form's button", async () => (await at.text("#go")) !== "");
            const form = { go: await at.text("#go"), avail: await at.text("#avail") };
            await at.atab("balances");
            await until("the balances at the app's address", async () => (await at.count("#firstdeposit")) + (await at.count("#acct tr[data-token]")) > 0, 20000).catch(() => {});
            const theirs = (await at.balances()).filter((r) => !zero(r.available));
            if (theirs.length || !zero(form.avail)) red(one.tag, `ANOTHER PERSON'S FIGURES: signed in at Home as ${C}, the exchange at its own address shows Available "${form.avail}" and ${theirs.map((r) => `${r.available} of token ${r.token}`).join(", ") || "no balance"} (${A}, who signed out, had ${before.join(" and ")} atoms); on the way in: "${entered || "nothing asked"}"`);
            there = `on the way in: "${entered.slice(0, 80) || "nothing asked"}"; button "${form.go}", Available "${form.avail}", ${theirs.length} balances that are not nothing`;
            await shot(one, tab, "b9-another-person-own-address");
        }
        await tab.close();
        return `${C} under the dock: button "${under.go}", Available "${under.avail}", no balance, no order; at the app's own address: ${there}; passkey asked: ${one.prompts().join(", ") || "nothing"}`;
    });
    await step(one, "B9 the other person signs out and ONE signs in again with the passkey: the same figures as before, and TWO's page has TWO's own", async () => {
        await one.page.bringToFront();
        await signOut(one);
        one.markPrompts();
        await signIn(one, A);
        const frame = await openFromMenu(one, "ex");
        await frame.locator("#strip #pair").waitFor({ timeout: T });
        exOne = ex(one, one.page, frame);
        const { said } = await figures([["one", exOne], ["two", exTwo]], "after signing in again");
        const mine = [await exOne.available(GOLD), await exOne.available(SILVER)], theirs = [await exTwo.available(GOLD), await exTwo.available(SILVER)]; // prettier-ignore
        check(mine.join() === before.join(), `ONE had ${before.join(" and ")} atoms before signing out and is shown ${mine.join(" and ")}`);
        check(mine.join() !== theirs.join(), "the two pages show the same figures");
        return `passkey asked: ${one.prompts().join(", ") || "nothing"}; the model: ${said}`;
    });

    // ---------------------------------------------------------------- the exchange alone in the browser
    // NO PAGE OF HOME'S OPEN (a bookmark, a link): the page at the app's own address is the network's only page in
    // the browser, loaded anew. The person's own order must move Available there as it does beside Home. Not fatal:
    // what is met is said, with what the page says when it is loaded again.
    await step(two, "B1 the exchange alone in the browser (no page of Home's open), at its own address: the person's own order moves Available with no other press", async () => {
        const page = two.tab;
        await two.page.goto("about:blank");
        await page.goto("about:blank");
        await page.bringToFront();
        await atOwnAddress(two, page, B);
        await page.locator("#strip #pair").waitFor({ timeout: T });
        const alone = ex(two, page, page);
        two.markPrompts();
        const pushes = two.pushes.length;
        await alone.market(M2);
        const had = (await until("the balances", async () => {
            const now = await alone.available(SILVER);
            return now === null ? undefined : { now };
        })).now; // prettier-ignore
        await alone.order({ side: "BUY", kind: "limit", price: "1.4", amount: "10" });
        await until("the form's button is the order's", async () => /^Buy/.test(await alone.text("#go")));
        // (THE FORM HAS THE PRICE WHEN IT SAYS WHERE THE ORDER RESTS. Pressed before that, on a page just loaded, the
        // button answered "Enter a price" with the price typed and sent nothing: met twice, said in the notes. A
        // person reads the line first; so does the walk.)
        await until("the form says where the order rests", async () => (await alone.count("#rests")) > 0);
        await alone.send("#go", "the form's button");
        await alone.toast("Order placed");
        const moved = await until("Available has moved", async () => ((await alone.available(SILVER)) !== had ? true : undefined), 30000).catch(() => false);
        let again = had;
        if (!moved) {
            await page.reload();
            again = await until("the balances, loaded again", async () => {
                const now = await alone.available(SILVER);
                return now !== null && now !== had ? now : undefined;
            }, 20000).catch(() => had); // prettier-ignore
            red(two.tag, `ALONE IN THE BROWSER, THE PAGE AT THE APP'S OWN ADDRESS DID NOT FOLLOW THE PERSON'S OWN ORDER: Available stood at ${had} atoms of argent for 30 s after "Order placed"; LOADED AGAIN it says ${again}`);
        }
        return `Available ${had} atoms of argent before the order; ${moved ? `${await alone.available(SILVER)} after, with no other press` : `STOOD STILL; loaded again ${again}`}; ${tally(two, pushes)}`;
    }, { fatal: false }); // prettier-ignore

    // ---------------------------------------------------------------- C: what the pages said while all this ran
    await step(one, "C nothing was refused by the content policy of the exchange's page (what another app's page had refused is said), and nothing asked a name that is not the chain's", async () => {
        const refused = [...one.all, ...two.all].filter((line) => /Content Security Policy|Refused to (load|frame|connect|execute|apply)/i.test(line));
        // (The supervisor's frame under a page shows nothing; WebKit under Playwright says that frame's own policy refused
        // a stylesheet there. Not a page's policy and nothing a person sees: said, with how often, and not a failure.)
        const frames = refused.filter((line) => /< supervisor\/host\.html\] Refused to apply a stylesheet/.test(line));
        const policy = refused.filter((line) => !frames.includes(line));
        if (frames.length) note(`[${ENGINE}]`, `in the supervisor's own frame under a page (supervisor/host.html) the browser refused a stylesheet by that frame's policy, ${frames.length} times: "${frames[0].slice(0, 200)}"`);
        // (A line names the tab's page and, after "<", the frame that wrote it: the exchange's own document is `ex/`,
        // at the top of its own tab or as Home's frame.)
        const ours = policy.filter((line) => /\[console\.\w+ at ex\/[^<\]]*\]|< ex\/[^\]]*\]/.test(line));
        const others = policy.filter((line) => !ours.includes(line));
        if (others.length) note(`[${ENGINE}]`, `ANOTHER APP'S PAGE (not the exchange's) had something refused by its own content policy, ${others.length} times: ${[...new Set(others)].slice(0, 3).join(" | ").slice(0, 600)}`);
        check(ours.length === 0, `the browser refused, on the exchange's page: ${[...new Set(ours)].slice(0, 4).join(" | ")}`);
        const served = await askNode("ex", "/");
        return `no refusal by the exchange's page's policy in ${one.all.length + two.all.length} lines the pages wrote${others.length ? ` (${others.length} by other pages' own)` : ""}; the exchange's page answers ${served.status} from the node to nobody`;
    });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    for (const p of [one, two]) {
        if (!p) continue;
        if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    }
    await closeBrowser();
    const refused = (await keeper({ cmd: "refused" }).catch(() => ({ refused: [] }))).refused ?? [];
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    for (const n of notes) console.log(`note ${n}`);
    if (scrolled.size) console.log(`note reached by scrolling the page, as a long page is: ${[...scrolled].join("; ")}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`ex walk ${ENGINE}: ${counts.ok} passed, ${counts.fail + (reds.length ? 1 : 0)} failed (${reds.length} red), ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
void [HOST, PORT, type];
