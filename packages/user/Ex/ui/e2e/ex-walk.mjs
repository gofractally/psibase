// THE EXCHANGE ON A NODE, WALKED AS A PERSON WOULD: one engine a run (ENGINE=chromium|webkit), two people.
//
//   ONE   1280 x 800, light   the exchange under Home's dock: added from Home, opened, used
//   TWO   390 x 844, dark     the same, narrow and dark
//
// IN HOME AN APP IS REACHED AS A PERSON REACHES IT (walk-lib.mjs, "Home's home screen"): by its icon on the home
// screen, or, once it is open, by its row in the network's menu; the store's list, where the exchange is added, is
// behind the App Store's icon.
//
// THE EXCHANGE IS USED IN HOME ONLY. Its own address opened in a tab (by each of the two while signed in at Home,
// and by a third person signed in at Home in ONE's browser) must end in Home with the exchange open at the same
// place: nothing is drawn, framed or asked at the exchange's own address, and the presses the way takes are
// counted. BY NOBODY, after ONE has signed out, it ends at the network's sign-in page, which names the exchange and
// the place asked for as where to come back to (the owner's rule of 19 Dec 2026 for a place that needs an account).
//
// A RUN ENDS "failed" WITH EVERY STEP TAKEN while a red line stands. A red that is not the exchange's to mend is
// marked OUTSIDE EX and counted apart; it fails the run all the same.
//
// THE CHAIN is the keeper's (chain.mjs: production mode, every visitor signs in, sign-up open). SET UP, as the
// producer's account from the command line and said as set-up: two listable tokens of DIFFERENT PLACES (aurum 4,
// argent 8), some of each sent to both people, who take them in the wallet as a person does. NO MARKET IS MADE BY
// THE COMMAND LINE: on a chain with none, ONE makes the first from the page, paid in from the wallet (1,000,000
// aurum against 10 argent: one argent is 100,000 aurum).
//
// THE FIGURES ARE THE MODEL'S. Everything the two do (the first market where this run made it, and their own
// market, made by ONE at a fee no other market of the pair has) is written down as a vector of the model's
// (model/src/vector.rs) and run through `ex-vec write`: the balances the pages show, where an order rests, and the
// tape are compared with what the model says, to the atom. Nothing here computes a trade.
//
//   EX_VEC=<ex-vec built from this tree>   ENGINE=chromium|webkit   node ex-walk.mjs
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { act as walletAct, heldFor } from "../../../Tokens/ui/e2e/groups.mjs";
import { HOST, OUT, PORT, ROOT, handOff, keeper, originOf, pushAsProducer, cli } from "./chain-lib.mjs";
import {
    ENGINE, HOME, T, ZONE, askNode, check, closeBrowser, counts, frameOf, freeName, homeScreen, homeState, hostOf, inView, note, notes, openApp, person, press, red, reds,
    shot, signIn, signOut, signUp, step, storeList, type, until, words, scrolled,
} from "./walk-lib.mjs"; // prettier-ignore
import { namesOf, pooled } from "./pooled.mjs";

const EX_VEC = process.env.EX_VEC;
if (!EX_VEC || !fs.existsSync(EX_VEC)) throw new Error("EX_VEC: the model's tool, built from this tree (cargo build -p ex-model --bin ex-vec)");
const SETUP = path.join(OUT, "walk", "setup.json");
const hand = handOff();
// (The walk's own files: in the keeper's run folder, which has the place, or with another's chain in the walker's
// own folder. After the hand-off was read: nothing is made where no chain is up.)
fs.mkdirSync(path.join(OUT, "walk"), { recursive: true });
const PAIR = "prod.aurum/prod.argent"; // (a token's name is its issuer's: the token service's way of saying it)
// THE TWO TOKENS DIFFER IN PLACES: aurum has 4, argent 8. (A price in atoms is 10,000 times the price a person reads.)
const PB = 4, PQ = 8, SCALE = 10 ** (PQ - PB); // prettier-ignore
/** A figure a page shows, as atoms of a token of so many places. */
const atoms = (text, places) => {
    const [whole, part = ""] = String(text).replace(/[,\s]/g, "").split(".");
    return BigInt(whole || "0") * 10n ** BigInt(places) + BigInt((part + "0".repeat(places)).slice(0, places) || "0");
};
const gold = (units) => atoms(units, PB), silver = (units) => atoms(units, PQ); // prettier-ignore
/** The places of each token the walk reads a figure of (a pool's shares have its base token's). */
const PLACES = new Map();
const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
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
    for (const [key, name, precision] of [["base", "aurum", PB], ["quote", "argent", PQ]]) {
        if (kept[key]) continue;
        const said = await traced([{ sender: "prod", service: "tokens", method: "createNamed", data: { precision, max_issued: { value: "9000000000000000000" }, settings: 7, may_proxy: 0, name } }]);
        kept[key] = Number(retval(said, "tokens", "createNamed"));
        check(kept[key] > 0, `createNamed answered no token id: ${said.slice(0, 300)}`);
        await pushAsProducer([{ sender: "prod", service: "tokens", method: "mint", data: { token_id: kept[key], amount: { value: "1000000000000000000" }, memo: "" } }]);
        fs.writeFileSync(SETUP, JSON.stringify(kept));
    } // prettier-ignore
    return kept;
};

// ------------------------------------------------------------------ the wallet, as a person uses it
/**
 * THE EXCHANGE ADDED IN THE STORE'S LIST (behind the App Store's icon on Home's home screen): "Add" beside it, one
 * press, after which its row says "Open". The row's words, as they stood before the press.
 */
const addInStore = async (p) => {
    const { page } = p;
    await storeList(p);
    const add = page.locator('#store [data-add="ex"]');
    await add.waitFor({ state: "visible", timeout: T });
    // (The store is a list: a person scrolls it to the app. Said, and no fault.)
    const box = await add.boundingBox();
    if (box && box.y + box.height > page.viewportSize().height) {
        note(p.tag, `the store lists Exchange below the window (y ${Math.round(box.y)} of ${page.viewportSize().height}): scrolled to, as a list is`);
        await add.scrollIntoViewIfNeeded();
    }
    const listed = words(await page.locator('#store [data-store-app="ex"]').innerText().catch(() => ""));
    await press(p, page, page, add, "the store's list: Add beside Exchange");
    await page.locator('#store [data-store-app="ex"] a.app-open[data-open="ex"]').waitFor({ state: "visible", timeout: T });
    return listed;
};
/**
 * THE EXCHANGE OPENS AT ITS LANDING PAGE. Where the walk needs a market's page it goes in as a person does: by the
 * landing page's one button (Start trading). A market's page that is shown already stays; a network with no market
 * is left where it is ("none": the landing page says so itself, with New market).
 */
const intoTrading = async (p, page, frame) => {
    const at = await until("the exchange: its landing page, or a market", async () => ((await frame.locator("#strip #pair").count()) ? "market" : (await frame.locator("#nomarkets").count()) ? "none" : (await frame.locator("#trade").count()) ? "landing" : undefined));
    if (at === "landing") await press(p, page, frame, "#trade", "the landing page's one button: Start trading");
    if (at !== "none") await frame.locator("#strip #pair").waitFor({ timeout: T });
    return at;
};
/** Home's own way to a new app: the store's list, Add beside Exchange, and its icon on the home screen. The exchange's frame under the dock, at a market. */
const addFromStore = async (p) => {
    await addInStore(p);
    await homeScreen(p);
    const frame = await openApp(p, "ex");
    await intoTrading(p, p.page, frame);
    return frame;
};
/** SET-UP: the person takes a token the producer's account sent (it waits until they do): Activity, the token's screen, its one button. */
const takeToken = async (p, token) => {
    const { page } = p;
    const frame = await openApp(p, "tokens");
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
    const frame = await openApp(p, "tokens");
    await frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).first().click();
    const row = frame.locator(`main [data-testid="token-row"][data-token="${token}"]`);
    await row.waitFor({ timeout: T });
    return atoms(await row.locator('[data-testid="token-amount"]').innerText(), PLACES.get(token));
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
// UNDER THE DOCK THE WALLET MUST KNOW WHAT AN APP ASKED OF IT. Its word that it does not (met at the wallet's own
// address in a browser that keeps the supervisor's storage apart under each address, before the exchange was used
// in Home only) is said whole wherever it is met, and ends the step.
const NOT_KNOWN = "This request is not known here";
/** The person answers the wallet's page with its one button of that name. Answers what the page said. */
const answerWallet = async (p, page, button, what) => {
    const frame = await until("the wallet's own page", async () => walletAsk(page));
    const scope = frame === page.mainFrame() ? page : frame;
    const b = frame.getByRole("button", { name: button }).first();
    const there = await until("the wallet's page: its button", async () => {
        if (await b.isVisible().catch(() => false)) return { known: true };
        const says = words(await frame.locator("body").innerText().catch(() => ""));
        return says.includes(NOT_KNOWN) ? { known: false, says } : undefined;
    });
    check(there.known, `UNDER THE DOCK THE WALLET DOES NOT KNOW THE REQUEST: its page (${frame.url().slice(0, 120)}) says "${(there.says ?? "").slice(0, 300)}"`);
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

// HOME OFFERS TO BLOCK AN APP THAT ASKS AGAIN AT ONCE (less than two seconds after its request before was answered:
// Home's own small bar, over the top of the app's page). Where it is met it is kept to be said, and the person says
// "Not now": a press of theirs.
const offers = [];
const notNow = async (p, page, after) => {
    const bar = page.locator("#block-offer");
    if (!(await bar.isVisible().catch(() => false))) return 0;
    offers.push(`${p.view} ${after}: "${words(await bar.innerText())}"`);
    await press(p, page, page, '[data-do="block-no"]:visible', "Home's bar: Not now");
    await bar.waitFor({ state: "hidden", timeout: T });
    return 1;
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
        /** The market's name as the strip writes it once: its two tokens' handles, whole. */
        pair: async () => (await x.scope.locator("#pair .hd").allTextContents()).join("/"),
        /** What the page calls the market's two tokens: the names the strip writes over their handles (the market's own, where it has them), else the handles. */
        names: () => x.scope.locator("#pair .tok").evaluateAll(namesOf),
        /** The token a row of the New market sheet holds (the wallet's number of it). */
        chosen: async (selector) => (await x.scope.locator(selector).first().getAttribute("data-v")) ?? "",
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
        /**
         * The market shown is `id`. Where it is another: the menu under the market's name is the person's favourites,
         * and every market is in the list of all markets, which the menu leads to; its card there opens it.
         */
        shown: async () => Number(((await x.scope.locator("#detailtext").textContent().catch(() => "")) ?? "").match(/^market (\d+) /)?.[1] ?? 0),
        market: async (id) => {
            if ((await x.shown()) !== id) {
                await x.section("chart");
                await x.press("#pick", "the market's name");
                await x.press("#allmk", "the menu: All markets");
                await x.press(`#allmarkets .card[data-mk="${id}"] .open`, `the list of all markets: market ${id}'s card`);
            }
            await until(`market ${id} shown`, async () => (await x.shown()) === id);
        },
        /** The form's Advanced fold, opened where it is closed: an order's kind and its time, a market order's worst price and All or nothing are inside it. */
        advanced: async () => {
            if ((await x.scope.locator("#adv").getAttribute("aria-expanded")) !== "true") await x.press("#adv", "the form: Advanced");
        },
        /** The order form: a side, limit or market, and its fields typed. */
        order: async ({ side, kind, price, amount, worst }) => {
            await x.section("order");
            if ((await x.scope.locator(`.sides .${side === "SELL" ? "s" : "b"}`).getAttribute("aria-pressed")) !== "true") await x.press(`.sides .${side === "SELL" ? "s" : "b"}`, `the form: ${side === "SELL" ? "Sell" : "Buy"}`);
            const nth = kind === "market" ? 2 : 1;
            if ((await x.scope.locator(`.types button:nth-child(${nth})`).getAttribute("aria-pressed")) !== "true") await x.press(`.types button:nth-child(${nth})`, `the form: ${kind === "market" ? "Market" : "Limit"}`);
            if (price !== undefined) await x.type("#price", price, "the form: the price");
            await x.type("#amount", amount, "the form: the amount");
            if (worst !== undefined) {
                await x.advanced();
                await x.type("#worst", worst, "the form: the worst price");
            }
        },
        /** The Balances rows AS THEY ARE DRAWN NOW, looked at and nothing pressed: token id, Available, and every cell's words (the fourth: In wallet). */
        rows: () =>
            x.scope.locator("#acct tr[data-token]").evaluateAll((rows) =>
                rows.map((row) => ({ token: Number(row.getAttribute("data-token")), available: row.querySelector("[data-available]")?.textContent ?? "", cells: [...row.querySelectorAll("td")].map((c) => c.textContent.trim()) })),
            ),
        /** The Balances tab's rows (the tab is pressed where another is shown). */
        balances: async () => {
            await x.atab("balances");
            return x.rows();
        },
        available: async (token) => {
            const row = (await x.balances()).find((r) => r.token === token);
            return row ? atoms(row.available, PLACES.get(token) ?? PB) : null;
        },
    };
    return x;
};

/**
 * THE EXCHANGE'S OWN ADDRESS, OPENED IN A TAB. The exchange is used in Home only: the tab is to end in Home with
 * the exchange open at the same place. Watched on the way: every address the tab was at; what the exchange's own
 * document showed while the tab was at its address (nothing may be drawn, no frame made, nothing asked of the node
 * but the page's own files); and every press the way asked of the person. `name`: who is signed in at Home (null:
 * nobody). Answers where the tab ended ("Home", or "the network's sign-in page" where nobody is signed in and the
 * node sent the tab there), with `way`, `presses`, `drawn`, `frames`, `asks`.
 */
const ownAddress = async (p, tab, place, name) => {
    const way = [], urls = [], frames = [], drawn = [], asks = [], presses = [], entering = []; // prettier-ignore
    const at = (url) => {
        try {
            const u = new URL(url);
            return `${u.host.split(".")[0]}${u.pathname}`;
        } catch {
            return "";
        }
    };
    // THE NETWORK'S ENTERING PAGE (`/common/enter`, the node's own, the same at every app's address): where a page
    // load comes with no session of that host the node sends the tab there first. It is not the exchange's page:
    // what it shows and frames is kept apart, and said.
    const gate = () => {
        try {
            const u = new URL(tab.url());
            return u.host === `ex.${ROOT}` && u.pathname.startsWith("/common/");
        } catch {
            return false;
        }
    };
    const there = () => hostOf(tab) === `ex.${ROOT}` && !gate();
    const navigated = (frame) => {
        if (frame !== tab.mainFrame()) return void (there() ? frames.push(at(frame.url())) : gate() && entering.push(`frames ${at(frame.url())}`));
        const now = at(frame.url());
        if (now && way.at(-1) !== now) way.push(now);
        urls.push(frame.url());
    };
    const asked = (request) => {
        try {
            if (there() && request.frame() === tab.mainFrame() && ["fetch", "xhr", "websocket", "eventsource"].includes(request.resourceType())) asks.push(`${request.method()} ${at(request.url())}`);
        } catch {
            /* a request of no frame */
        }
    };
    let rest = { text: "", since: Date.now() };
    tab.on("framenavigated", navigated);
    tab.on("request", asked);
    // (The page hands the tab on as soon as it runs: the load that was asked for may be overtaken by the next.)
    await tab.goto(`${originOf("ex")}${place}`).catch(() => {});
    const ended = await until("the tab comes to rest, in Home or at the network's sign-in page", async () => {
        const host = hostOf(tab);
        if (host === `ex.${ROOT}`) {
            // AT THE EXCHANGE'S OWN ADDRESS: what the document there shows, each time it is looked at.
            const entered = gate();
            const seen = await tab.evaluate(() => ({ text: (document.body?.innerText ?? "").trim(), frames: document.querySelectorAll("iframe").length })).catch(() => null);
            if (entered !== gate() || !seen) return undefined;
            const text = seen.text.replace(/\s+/g, " ");
            if (!entered) {
                if (text || seen.frames) drawn.push(`"${text.slice(0, 80)}"${seen.frames ? ` and ${seen.frames} frame(s)` : ""}`);
                return undefined;
            }
            if (text) entering.push(`says "${text.slice(0, 160)}"`);
            // (With somebody signed in on this device the entering page may have ONE button for them: pressed, and counted.)
            const go = name ? tab.getByRole("button", { name: `Continue as ${name}`, exact: true }) : null;
            if (go && !presses.length && (await go.isVisible().catch(() => false))) presses.push(await press(p, tab, tab, go, `the network's entering page: Continue as ${name}`));
            // IT STAYS THERE, with words: a sign-in at the app's own address. (The same words for four seconds.)
            if (text !== rest.text) rest = { text, since: Date.now() };
            return text && !presses.length && Date.now() - rest.since > 4000 ? "the network's entering page, at the exchange's own address" : undefined;
        }
        if (host === `home.${ROOT}`) return (await tab.evaluate(() => !!window.__home).catch(() => false)) ? "Home" : undefined;
        if (host !== `supervisor.${ROOT}`) return undefined;
        // THE NETWORK'S SIGN-IN PAGE (the node sends a page load without a session of that host there). With
        // somebody signed in on this device it has ONE button for them: pressed, and counted.
        const go = name ? tab.getByRole("button", { name: `Continue as ${name}`, exact: true }) : null;
        if (go) {
            if (!presses.length && (await go.isVisible().catch(() => false))) presses.push(await press(p, tab, tab, go, `the network's sign-in page: Continue as ${name}`));
            return undefined;
        }
        return words(await tab.locator("body").innerText().catch(() => "")) ? "the network's sign-in page" : undefined;
    }).finally(() => {
        tab.off("framenavigated", navigated);
        tab.off("request", asked);
    });
    return { ended, way, urls, presses, drawn, frames, asks, entering: [...new Set(entering)] };
};
/** The network's entering page on the way, in words (it is the node's, and outside the exchange). */
const enteredBy = (went) => (went.entering.length ? `; FIRST THE NETWORK'S ENTERING PAGE at the exchange's address (the node's /common/enter, not the exchange's page: ${went.entering.join(", ")})` : "");
/**
 * THE SAME PLACE: the exchange under the dock in the tab shows the market and the tabs its own address named. Where it
 * does not, said in red with both addresses (it is Home's where the address Home was handed carried the place), and
 * the walk goes on. Answers what is shown.
 */
const samePlace = async (p, went, tab, frame, x, market, narrow) => {
    const shows = async () => ({ market: await x.shown(), ntab: await frame.locator("#app").getAttribute("data-ntab"), balances: (await frame.locator('#atabs [data-atab="balances"]').getAttribute("aria-pressed").catch(() => null)) === "true" });
    const same = (now) => now.market === market && now.balances && (!narrow || now.ntab === "account");
    const now = await until("the place the address named", async () => (same(await shows()) ? shows() : undefined), 20000).catch(shows);
    if (!same(now)) {
        const carried = went.urls.some((url) => url.includes("//home.") && url.includes(`market=${market}`));
        red(p.tag, `${carried ? "OUTSIDE EX: " : ""}THE EXCHANGE'S OWN ADDRESS WAS HANDED TO HOME, BUT NOT AT THE SAME PLACE: market ${market} and the account's balances were named; the tab is at ${tab.url().slice(0, 140)}, the exchange's frame at ${frame.url().slice(0, 140)}, and it shows ${JSON.stringify(now)} (${carried ? "Home was handed the place and did not open the app at it" : "the address handed to Home did not carry the place"})`);
    }
    return `market ${now.market}${now.balances ? ", the account's balances" : ""}`;
};
/** What was met at the exchange's own address on the way, in words: nothing, when the rule holds. */
const metThere = (went) => (went.drawn.length + went.frames.length + went.asks.length ? `drawn ${JSON.stringify([...new Set(went.drawn)])}, frames ${JSON.stringify(went.frames)}, asked ${JSON.stringify(went.asks)}` : "");

// ------------------------------------------------------------------ the model's word
/** The steps the two took, run through the model: its answers a step, and the rows at the end. */
const model = (accounts, funds, steps) => {
    const file = path.join(OUT, "walk", `model-${ENGINE}.vec.json`);
    const vector = {
        v: 1, name: `walk-${ENGINE}`, rules: [], note: "the node walk's markets, as the pages were pressed", config: { max_levels: 32 },
        tokens: [{ id: 1, precision: PB, listable: true }, { id: 2, precision: PQ, listable: true }],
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
    const kept = await tokens();
    const { base: GOLD, quote: SILVER } = kept;
    PLACES.set(GOLD, PB).set(SILVER, PQ);
    kept.runs += 1;
    fs.writeFileSync(SETUP, JSON.stringify(kept));
    const FEE = 2000 + 100 * kept.runs; // (the people's own market: a fee no other market of the pair has)
    console.log(`the walk: ${ENGINE}; tokens ${GOLD} (aurum, ${PB} places) and ${SILVER} (argent, ${PQ} places); run ${kept.runs}, the people's market at ${FEE / 1e4}%; the device's zone is ${ZONE}`);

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
    const DEEP = 10n ** 16n + 1n; // 1,000,000,000,000.0001 aurum: the deposit of step C
    const FIRST = { gold: gold("1000000"), silver: silver("10") }; // the network's first market: one argent is 100,000 aurum
    const BIG = DEEP + FIRST.gold + gold("100") + gold("499.9999"); // what ONE is sent: all that is paid in from the wallet, and 499.9999 over
    const SOME = { gold: gold("1000"), silver: silver("5000") };
    // (What each wallet holds as the walk goes: taken off here as it is paid in, and compared with the wallet's own figure.)
    const purse = { one: { gold: BIG, silver: SOME.silver }, two: { ...SOME } };
    await step(one, "set-up: the producer's account sends both people both tokens (command line)", async () => {
        await pushAsProducer([sent(GOLD, own("prod"), own(A), BIG), sent(SILVER, own("prod"), own(A), SOME.silver), sent(GOLD, own("prod"), own(B), SOME.gold), sent(SILVER, own("prod"), own(B), SOME.silver)]);
    });
    for (const [p, want] of [[one, [BIG, SOME.silver]], [two, [SOME.gold, SOME.silver]]]) {
        await step(p, "set-up: the person takes both tokens in the wallet (they wait there until taken)", async () => {
            for (const token of [GOLD, SILVER]) await takeToken(p, token);
            const have = await until("the wallet has what was sent", async () => {
                const now = [await inWallet(p, GOLD), await inWallet(p, SILVER)];
                return now.join() === want.join() ? now : undefined;
            });
            return `the wallet: ${have[0]} atoms of aurum (${PB} places) and ${have[1]} of argent (${PQ} places)`;
        });
    } // prettier-ignore
    if (stopHere("tokens")) throw Object.assign(new Error("stopped where asked"), { stopped: true });

    // ---------------------------------------------------------------- B1: added from Home, opened, the dock's bar
    let exOne;
    await step(one, "B1 Home: the store's list behind the App Store's icon, Add beside Exchange, and its icon on the home screen opens it under the dock", async () => {
        const { page } = one;
        one.markPrompts();
        const pushes = one.pushes.length;
        const listed = await addInStore(one);
        await homeScreen(one);
        const icon = page.locator('#track .slot[data-key="ex"] .name').first();
        await icon.waitFor({ state: "visible", timeout: T });
        const named = words(await icon.textContent().catch(() => ""));
        check(named === "Exchange", `the home screen's icon of the exchange is named "${named}"`);
        const frame = await openApp(one, "ex");
        await frame.locator("#app").waitFor({ timeout: T });
        exOne = ex(one, page, frame);
        return `the store says "${listed.slice(0, 80)}"; the icon on the home screen: "${named}"; passkey asked: ${one.prompts().join(", ") || "nothing"}; transactions: ${one.pushes.length - pushes}`;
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

    // ---------------------------------------------------------------- the model's record of what the two do
    const accounts = ["one", "two"];
    const funds = [];
    const steps = [];
    /** Paid in from the wallet (a deposit, or what a new market lacked at the exchange): the model has it as funds at the exchange. */
    const paidIn = (who, token, amount) => void funds.push({ account: who, token, spot: String(amount) });
    const did = (sender, action, args) => void steps.push({ sender, action, args });
    /** What the model answers to a step that is not taken yet (where an order would rest). */
    const would = (sender, action, args) => model(accounts, funds, [...steps, { sender, action, args }]).steps.at(-1).expect;
    // (A withdrawal is the wallet's transfer and no step of the model's: what was taken out is taken off the model's figure.)
    const out = new Map();
    /** The pools' share tokens the walk reads: [the chain's token, the model's, what it is]. */
    const pools = [];
    let M1 = 0, M2 = 0, MM = 0; // the market shown first; the people's own, on the chain and in the model
    /** The pages against the model, now: each person's Available of both tokens and of the pools' shares, to the atom. */
    const figures = async (views, label) => {
        const vector = model(accounts, funds, steps);
        const said = [];
        for (const [who, x] of views) {
            for (const [mine, theirs, name] of [[GOLD, 1, "aurum"], [SILVER, 2, "argent"], ...pools]) {
                const want = rowOf(vector, who, theirs) - (out.get(`${who} ${theirs}`) ?? 0n);
                const have = await until(`${who}'s ${mine} is the model's ${want}`, async () => ((await x.available(mine)) ?? 0n) === want || undefined, 30000).catch(async () => (await x.available(mine)) ?? 0n);
                if (have !== true) throw new Error(`${label}: ${who}'s page says ${have} atoms of token ${mine} (${name}); the model says ${want}`);
                said.push(`${who} ${name} ${want}`);
            }
        }
        return { vector, said: said.join(", ") };
    };
    /**
     * After a press that sends: the page says `done`. Every page of the wallet's that comes first (Home shows it over
     * ours) is answered with its one button, once each. What each of them said, in turn.
     */
    const sends = async (p, x, done, approve = /^Approve /) => {
        const asked = [], answered = new Set(); // prettier-ignore
        const got = await until(`the page says "${done}"`, async () => {
            const frame = walletAsk(x.page);
            if (frame) {
                const says = words(await frame.locator("body").innerText().catch(() => ""));
                if (says.includes(NOT_KNOWN)) return { unknown: `(${frame.url().slice(0, 120)}) says "${says.slice(0, 300)}"` };
                const key = `${frame.url()} ${says.slice(0, 240)}`;
                if (!answered.has(key) && (await frame.getByRole("button", { name: approve }).first().isVisible().catch(() => false))) {
                    answered.add(key);
                    asked.push(await answerWallet(p, x.page, approve, "the wallet's page: its button"));
                }
            }
            return (await x.text("#toast")).includes(done);
        }, 120000);
        check(!got.unknown, `UNDER THE DOCK THE WALLET DOES NOT KNOW THE REQUEST: its page ${got.unknown}`);
        asked.offered = await notNow(p, x.page, `after "${done}"`);
        return asked;
    };
    /** The amount the wallet's page says it moves to the exchange, as atoms. */
    const moved = (said, name, places) => {
        const m = new RegExp(`Move ([\\d.,]+) prod\\.${name} from your balance to your account at @ex`).exec(said ?? "");
        return m ? atoms(m[1], places) : null;
    };
    const sentence = (said) => `"${(said ?? "").slice(Math.max(0, (said ?? "").indexOf("Move")), Math.max(0, (said ?? "").indexOf("Move")) + 110)}"`;
    const tally = (p, pushes) => `passkey asked: ${p.prompts().join(", ") || "nothing"}; transactions: ${p.pushes.length - pushes}`;
    /** Home names who asks through whom, over the wallet's own page, which is a frame of Home's. */
    const namedByHome = async (page) => {
        const frame = await until("the wallet's own page", async () => walletAsk(page));
        const home = words(await page.locator("body").innerText());
        check(home.includes('@ex ("Exchange") wants to act through @tokens ("Wallet")'), `Home says "${home.slice(0, 200)}"`);
        check(frame.parentFrame() === page.mainFrame(), "the wallet's page is not a frame of Home's");
    };
    /** The sheet's two tokens are the walk's: chosen where the sheet chose others. Presses made. */
    const twoTokens = async (x) => {
        let presses = 0;
        for (const [selector, token, what] of [["#m-base", GOLD, "Token"], ["#m-quote", SILVER, "Priced in"]]) {
            if ((await x.chosen(selector)) === String(token)) continue;
            // (the row's token is pressed, and its list stands under it: the token is pressed there)
            await x.press(selector, `the sheet: ${what}`);
            await x.press(`${selector}-list [data-v="${token}"]`, `the sheet: ${what}, the token in its list`);
            presses += 2;
        }
        await until("the two tokens are chosen", async () => (await x.chosen("#m-base")) === String(GOLD) && (await x.chosen("#m-quote")) === String(SILVER));
        return presses;
    };
    /**
     * THE SHEET'S TWO TOKENS ARE STILL THE ONES IT STOOD WITH, once its fields are typed. Met on a node, in WebKit,
     * 2026-12-21: the sheet, opened before the wallet's list had come, showed the two tokens the exchange holds for
     * the person (aurum, argent); while the amounts were being typed the list came with a third token in it, and
     * "Priced in" went to that one under the 200 typed: Create was then off, "Not enough psi". The sheet's rule
     * since: two tokens it has shown stay until the person changes one, and the list, when it comes, adds to what
     * can be chosen. (Whether the list comes before the sheet is looked at or after, the walk cannot see: the page's
     * own test holds the list back, `src/app.test.tsx`.)
     */
    const tokensStood = async (x, when) => {
        const now = [await x.chosen("#m-base"), await x.chosen("#m-quote")];
        check(now.join() === [GOLD, SILVER].join(), `THE NEW MARKET SHEET CHANGED A TOKEN UNDER WHAT WAS TYPED: it stood with prod.aurum (token ${GOLD}) priced in prod.argent (token ${SILVER}); ${when} it shows "${await x.text("#m-base .hd")}" (token ${now[0]}) priced in "${await x.text("#m-quote .hd")}" (token ${now[1]}), and its line says "${await x.text("#dlg #dmsg")}"`);
    };
    const shareOf = async (x) => Number(((await x.scope.locator("#detailtext").textContent()) ?? "").match(/shares of token (\d+)/)?.[1] ?? 0);
    /**
     * WHAT THE PAGE SAYS IS IN THE WALLET ("In wallet", the Balances rows that are drawn) IS THE WALLET'S OWN, WITH NO
     * PRESS: the rows are looked at until they say `want` ([token, places, atoms] each), and nothing is pressed
     * meanwhile. The wallet says its figure when it has heard the block, so it is waited for; red where it does not
     * come (the figure of before stood until the person's next action: met on a node, 2026-12-18).
     */
    const walletFigure = async (p, x, want, after) => {
        const since = Date.now();
        const is = (rows) => want.every(([token, places, atomsWanted]) => rows.some((r) => r.token === token && atoms(r.cells[3], places) === atomsWanted));
        const rows = await until("the page's figure of the wallet", async () => {
            const now = await x.rows();
            return is(now) ? now : undefined;
        }, 30000).catch(() => x.rows());
        const waited = Date.now() - since;
        const shown = want.map(([token]) => rows.find((r) => r.token === token)?.cells[3] ?? "(no row)");
        if (!is(rows)) red(p.tag, `THE PAGE'S FIGURE OF THE WALLET IS NOT THE WALLET'S ${after}: the page says "${shown.join('", "')}" in the wallet, ${Math.round(waited / 1000)} s later and nothing pressed; the wallet has ${want.map((w) => w[2]).join(" and ")} atoms`);
        return `In wallet "${shown.join('", "')}"${is(rows) ? `, the wallet's own, ${waited} ms after, nothing pressed` : " (NOT the wallet's)"}`;
    };

    // ---------------------------------------------------------------- B2: the network's first market, made on the page
    const bare = await intoTrading(one, one.page, exOne.scope);
    if (bare === "none") {
        await step(one, "B2 no market on the network yet: the page says so, with its one button; ONE makes the first from the page, of two tokens the wallet lists, paid in from the wallet with the market (1,000,000 aurum and 10 argent)", async () => {
            const { page } = one;
            one.markPrompts();
            const pushes = one.pushes.length;
            await inView(page, exOne.scope.locator("#firstmarket"), "New market");
            const says = await exOne.text("#nomarkets");
            await exOne.press("#firstmarket", "the page's one button: New market");
            await exOne.scope.locator("#dlg").waitFor({ timeout: T });
            // NOTHING AT THE EXCHANGE, AND THE WALLET NOT SHOWN: the press that opened the sheet is the person's ask, and
            // the wallet is asked AT ONCE, with no second press. (No wallet's page by itself: this step ends here, red.)
            await namedByHome(page);
            check((await exOne.text("#dlg h3")) === "New market" && (await exOne.count("#m-b")) === 0, `the sheet is "${await exOne.text("#dlg h3")}" with the button "${await exOne.text("#ok")}"`);
            const read = await answerWallet(one, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
            await until("the sheet holds two of the wallet's tokens", async () => (await exOne.text("#ok")) === "Create" && !!(await exOne.chosen("#m-base")) && !!(await exOne.chosen("#m-quote")));
            check((await exOne.text("#dlg h3")) === "New market", "the sheet is not as it was");
            let presses = 2 + (await twoTokens(exOne)); // New market, the wallet's Let @ex read these
            // (the two tokens as the sheet writes them, whole)
            const listed = [await exOne.text("#m-base .hd"), await exOne.text("#m-quote .hd")];
            // WHAT THERE IS OF EACH is the wallet's own figure.
            const has = [await exOne.text("#m-bmax"), await exOne.text("#m-qmax")];
            check(atoms(has[0].split(" ")[0], PB) === purse.one.gold && atoms(has[1].split(" ")[0], PQ) === purse.one.silver, `the sheet says ${has.join(" and ")}; the wallet has ${purse.one.gold} and ${purse.one.silver} atoms`);
            await exOne.type("#m-b", "1000000", "the sheet: the token's amount");
            await exOne.type("#m-q", "10", "the sheet: the priced-in amount");
            const fee = Math.round(Number(await exOne.value("#m-fee")) * 1e4);
            check(fee > 0 && fee <= 100000, `the sheet's fee is "${await exOne.value("#m-fee")}"`);
            await shot(one, page, "b2-first-market");
            await exOne.send("#ok", "the sheet: Create");
            const asked = await sends(one, exOne, "Market created");
            presses += 1 + asked.length + asked.offered;
            check(asked.length === 2 && moved(asked[0], "aurum", PB) === FIRST.gold && moved(asked[1], "argent", PQ) === FIRST.silver, `the wallet's pages said: ${asked.map(sentence).join(" then ") || "nothing"}`);
            purse.one.gold -= FIRST.gold;
            purse.one.silver -= FIRST.silver;
            paidIn("one", 1, FIRST.gold);
            paidIn("one", 2, FIRST.silver);
            did("one", "createMarket", { base: 1, quote: 2, baseAmount: String(FIRST.gold), quoteAmount: String(FIRST.silver), feePpm: fee });
            // THE MARKET STANDS, and is the one shown, with no other press.
            await exOne.scope.locator("#strip #pair").waitFor({ timeout: T });
            await until(`the market's name, ${PAIR}`, async () => (await exOne.pair()) === PAIR);
            M1 = await until("the market shown", async () => exOne.shown());
            const share = await shareOf(exOne);
            check(share > SILVER, `the market's share token is ${share}`);
            PLACES.set(share, PB);
            pools.push([share, 3, "shares of the first market"]);
            const { vector, said } = await figures([["one", exOne]], "after the first market is made");
            check(vector.steps[steps.length - 1].expect.refused === null, `the model refuses the first market: ${vector.steps[steps.length - 1].expect.refused}`);
            check(one.pushes.length - pushes === 1, `${one.pushes.length - pushes} transactions left the page for the one market`);
            // WHAT IS LEFT IN THE WALLET, of both tokens, on the page with no other press.
            const left = await walletFigure(one, exOne, [[GOLD, PB, purse.one.gold], [SILVER, PQ, purse.one.silver]], "AFTER THE FIRST MARKET, PAID IN FROM IT");
            kept.market = M1;
            fs.writeFileSync(SETUP, JSON.stringify(kept));
            one.read = true;
            return `${left}; the page said "${says}"; the sheet's tokens, the wallet's: ${listed.join(", ")}; ${presses} PRESSES (New market, the wallet's Let @ex read these, ${presses - asked.offered > 5 ? "the tokens chosen, " : ""}Create, the wallet's Approve twice${asked.offered ? `, and Not now to Home's bar, which offered to block the app for asking twice at once: "${offers.at(-1)}"` : ""}); the wallet: "${read.slice(0, 90)}…", then ${asked.map(sentence).join(" and ")}; fee ${fee / 1e4}%; market ${M1}, its shares token ${share}; the model: ${said}; ${tally(one, pushes)}`;
        });
    } else note(one.tag, `the network has a market already (run ${kept.runs} on this chain): the page for a network with none, and the first market made from it, were not walked in this run`);
    await step(one, "B2 the page draws the market: its name, its price, its fee, Live", async () => {
        await until(`the market's name, ${PAIR}`, async () => (await exOne.pair()) === PAIR);
        for (const [selector, what] of [["#strip #pair", "the market's name"], ["#last", "the price"], ["#feestat", "the fee"], ["#live", "Live"], ["#go", "the form's button"]]) await inView(one.page, exOne.scope.locator(selector), what); // prettier-ignore
        check((await exOne.text("#live")) === "Live", `the page says "${await exOne.text("#live")}"`);
        M1 ||= await exOne.shown();
        // THE FIRST MARKET'S PRICE (nobody trades in it: 10 argent against 1,000,000 aurum) is written with digits that
        // say it: five places would make "0.00001" of it and of every price near it.
        let price = "";
        if (M1 === kept.market) {
            price = await exOne.text("#last");
            check(Math.abs(Number(price) - 0.00001) < 2e-8 && price.replace(/^0\.0*/, "").length >= 4, `the page says the price is "${price}"; the pool is 10 argent against 1,000,000 aurum, 0.00001, to be read with four digits that say something`);
        }
        await shot(one, one.page, "b2-market");
        return `"${await exOne.text("#strip")}"${price ? `; the first market's price as written: ${price}` : ""}`;
    });
    if (stopHere("open")) throw Object.assign(new Error("stopped where asked"), { stopped: true });

    // ---------------------------------------------------------------- B3 under Home's dock: the wallet's page shows over ours
    await step(one, "B3 Balances, Deposit: the sheet says what is in the wallet; where the wallet was not shown yet, the sheet's Show brings the wallet's own page over ours, named by Home, and allowed, the sheet is as it was", async () => {
        const { page } = one;
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.atab("balances");
        await until("the balances", async () => (await exOne.count("#firstdeposit")) + (await exOne.count("#acct tr[data-token]")) > 0);
        if (await exOne.count(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`)) await exOne.press(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`, "Balances: Deposit on argent");
        else await exOne.press("#firstdeposit", "Balances: Deposit");
        await exOne.scope.locator("#dlg").waitFor({ timeout: T });
        check((await exOne.text("#dlg h3")) === "Deposit prod.argent", `the sheet is "${await exOne.text("#dlg h3")}"`);
        let says = "";
        if (one.read) check((await exOne.count("#d-read")) === 0, 'THE WALLET WAS SHOWN when the first market was made, and the sheet offers "Show" again');
        else {
            await exOne.press("#d-read", "the sheet: Show");
            await namedByHome(page);
            await shot(one, page, "b3-wallet-over-ours");
            says = await answerWallet(one, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
            one.read = true;
        }
        // (What the page says on the way is kept: where the figure does not come, the failure says what came instead.)
        const seen = [];
        await until("the sheet says what is in the wallet", async () => {
            const now = `${(await exOne.count("#d-read")) ? "Show" : await exOne.text("#d-max")} | ${await exOne.text("#dmsg")} | ${await exOne.text("#toast")}`;
            if (seen.at(-1) !== now) seen.push(now);
            return (await exOne.count("#d-max")) > 0 && atoms((await exOne.text("#d-max")).split(" ")[0], PQ) === purse.one.silver;
        }).catch((e) => {
            throw new Error(`${e.message}; the wallet has ${purse.one.silver} atoms of argent; the sheet's wallet line | its word | the page's word, in turn: ${JSON.stringify(seen)}`);
        });
        check((await exOne.text("#dlg h3")) === "Deposit prod.argent", "the sheet is not as it was");
        return `${says ? `the wallet: "${says.slice(0, 120)}…"` : "the wallet was shown when the first market was made: no press here"}; the sheet: "${await exOne.text("#dlg .sum")}"; ${tally(one, pushes)}`;
    });
    if (stopHere("read")) throw Object.assign(new Error("stopped where asked"), { stopped: true });

    // ---------------------------------------------------------------- E: a press that did not do its work, said by its kind
    // THE WALLET'S QUESTION ENDS WITH NO APPROVAL, twice, each time in its own way: closed by Home's own "×" over it
    // (nothing is decided), then answered with the wallet's own "Decline". The sheet says each in the page's own few
    // words for that kind of ending (`src/lib/failure.ts`), stays open with what was typed, and its button asks again.
    // THE TEXT AS IT CAME (written for a log: it names its kind, the wallet, a request and the amount) stands nowhere
    // a person sees until "Details" beside those words is pressed. (What came back on a node when the question was
    // closed was printed whole, 2026-12-20.)
    // HOW A QUESTION ENDED WITH NO ANSWER is not read by the page yet (`src/plugin-live.ts`, `intent`: the common
    // library says it from a later head on): until it is, the one plain line. With it, a question closed says "Not approved".
    const UNANSWERED = "The wallet's question was not answered";
    /** What the wallet's page over ours says, once it is drawn: its "Decline" is there to press. */
    const walletSays = async (page) => {
        const frame = await until("the wallet's own page", async () => walletAsk(page));
        await frame.getByRole("button", { name: "Decline", exact: true }).first().waitFor({ state: "visible", timeout: T });
        return words(await frame.locator("body").innerText());
    };
    /** The sheet's line says `text`, the page's words for how the press ended. Red with what it says instead. */
    const sheetSays = (x, text) =>
        until(`the sheet says "${text}"`, async () => (await x.text("#dlg #dmsg .said")) === text, 30000).catch(async () => {
            throw new Error(`THE SHEET DOES NOT SAY "${text}": ${(await x.count("#dlg")) ? `its line says "${await x.text("#dlg #dmsg")}"` : "it is closed"}, and the foot of the page "${await x.text("#toast")}"`);
        });
    /** What a person sees now: the words of the exchange's page and of Home's own (what is folded away is not among them). */
    const seen = async (x) => `${words(await x.scope.locator("body").innerText())} | ${words(await x.page.locator("body").innerText())}`;
    await step(one, 'E a deposit that is not approved: the wallet\'s question closed by Home\'s "×", then answered "Decline"; the sheet says each in the page\'s own words, the text as it came is behind Details, and the sheet asks again with what was typed', async () => {
        const { page } = one;
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.type("#d-amt", "2000", "the sheet: the amount");
        // ---- CLOSED, nothing decided: Home's own "×" over the wallet's page.
        await exOne.send("#ok", "the sheet: Deposit");
        const first = await walletSays(page);
        const close = (await page.locator("#ask-x").getAttribute("aria-label")) ?? "";
        await press(one, page, page, "#ask-x", "Home's window over the wallet's page: its ×");
        await until("the wallet's page has gone", async () => !walletAsk(page));
        await sheetSays(exOne, UNANSWERED);
        // NOTHING OF THE TEXT AS IT CAME where a person sees it: looked at now, and compared once Details have said it.
        const before = await seen(exOne);
        await exOne.press("#dlg #dmsg .det", "the sheet's line: Details");
        const came = await until("the text as it came, under Details", async () => (await exOne.text("#dlg #dmsg .raw")) || undefined, 10000).catch(() => "");
        check(came.startsWith("needs-user: "), `DETAILS PRESSED DO NOT SHOW THE TEXT AS IT CAME, which names its kind (needs-user): they show "${came}"`);
        const stood = came.split(": ").filter((part) => part.length > 3 && before.includes(part));
        check(stood.length === 0, `THE TEXT AS IT CAME STOOD ON THE PAGE BEFORE DETAILS WERE PRESSED: ${JSON.stringify(stood)} of "${came}"`);
        await shot(one, page, "e-not-answered");
        // ---- ASKED AGAIN, with what was typed: answered with the wallet's own "Decline".
        await exOne.send("#ok", "the sheet: Deposit, again");
        const second = await answerWallet(one, page, /^Decline$/, "the wallet's page: Decline");
        check(moved(second, "argent", PQ) === silver("2000"), `ASKED AGAIN, WHAT WAS TYPED (2,000 argent) DID NOT STAND: the wallet's page said ${sentence(second)}`);
        await until("the wallet's page has gone", async () => !walletAsk(page));
        await sheetSays(exOne, "Declined");
        const offered = await notNow(one, page, 'after "Declined"');
        const details = await exOne.count("#dlg #dmsg .det");
        await shot(one, page, "e-declined");
        return `the wallet: ${sentence(first)}; closed by Home's × ("${close}"): the sheet says "${UNANSWERED}", and behind Details "${came}"; asked again, the wallet: ${sentence(second)}; declined: the sheet says "Declined"${details ? ", with Details beside it" : ", with no Details (there is no more to it)"}${offered ? "; Home's bar offered to block the app for asking again at once: Not now" : ""}; ${tally(one, pushes)}`;
    });
    if (stopHere("said")) throw Object.assign(new Error("stopped where asked"), { stopped: true });
    await step(one, "B3 a deposit of 2,000 argent: ONE press of Deposit, the wallet's page over ours, Approve, and it is in", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.type("#d-amt", "2000", "the sheet: the amount");
        await exOne.send("#ok", "the sheet: Deposit");
        const asked = await sends(one, exOne, "Deposited");
        check(asked.length === 1 && moved(asked[0], "argent", PQ) === silver("2000"), `the wallet's page said ${asked.map(sentence).join(" then ") || "nothing"}`);
        paidIn("one", 2, silver("2000"));
        purse.one.silver -= silver("2000");
        await until("2,000 argent available", async () => (await exOne.available(SILVER)) === silver("2000"));
        check((await exOne.count("#dlg")) === 0, "the sheet is still open");
        return `the wallet: ${sentence(asked[0])}; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- B2: the people's own market, made on the page, its fee set there
    const feeText = (FEE / 1e4).toFixed(2);
    await step(one, `B2 a new market from the picker: 100 aurum and 200 argent, fee ${feeText}%; the argent is at the exchange, and the aurum, which is not, is asked of the wallet with the market`, async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.section("chart");
        await exOne.press("#pick", "the market's name");
        await exOne.press("#newmk", "the picker: New market");
        await exOne.scope.locator("#dlg").waitFor({ timeout: T });
        await until("the sheet's tokens", async () => (await exOne.text("#ok")) === "Create" && !!(await exOne.chosen("#m-base")) && !!(await exOne.chosen("#m-quote")));
        let presses = 2 + (await twoTokens(exOne)); // the market's name, New market
        // WHAT THERE IS OF EACH: the wallet's and the exchange's together.
        const has = [await exOne.text("#m-bmax"), await exOne.text("#m-qmax")];
        check(atoms(has[0].split(" ")[0], PB) === purse.one.gold && atoms(has[1].split(" ")[0], PQ) === purse.one.silver + silver("2000"), `the sheet says ${has.join(" and ")}; the wallet has ${purse.one.gold} and ${purse.one.silver} atoms, the exchange 2,000 argent more`);
        // (The first market's pool prices these two tokens: with the first amount typed the sheet proposes the second
        // at that price. Typed over, both stand: the market starts at a price of its maker's own. NOT RUN on a node
        // since the sheet changed.)
        await exOne.type("#m-b", "100", "the sheet: the token's amount");
        await exOne.type("#m-q", "200", "the sheet: the priced-in amount");
        await exOne.type("#m-fee", feeText, "the sheet: the fee");
        await tokensStood(exOne, "with 100, 200 and the fee typed");
        await shot(one, one.page, "b2-new-market");
        await exOne.send("#ok", "the sheet: Create");
        const asked = await sends(one, exOne, "Market created");
        presses += 1 + asked.length + asked.offered; // Create, the wallet's Approve
        // ONLY WHAT THE EXCHANGE BALANCE LACKS is asked of the wallet: the aurum, all of it. The argent is there.
        check(asked.length === 1 && moved(asked[0], "aurum", PB) === gold("100"), `the wallet's pages said: ${asked.map(sentence).join(" then ") || "nothing"}`);
        purse.one.gold -= gold("100");
        paidIn("one", 1, gold("100"));
        MM = pools.length + 1;
        did("one", "createMarket", { base: 1, quote: 2, baseAmount: String(gold("100")), quoteAmount: String(silver("200")), feePpm: FEE });
        M2 = await until("the new market is shown", async () => ((await exOne.text("#feestat")) === `${feeText}%` ? exOne.shown() : 0));
        check(M2 > M1, `the market shown is ${M2}`);
        const share = await shareOf(exOne);
        check(share > SILVER && !PLACES.has(share), `the market's share token is ${share}`);
        PLACES.set(share, PB);
        pools.push([share, MM + 2, "shares"]);
        const { vector, said } = await figures([["one", exOne]], "after the market is made");
        check(vector.steps[steps.length - 1].expect.refused === null, `the model refuses the market: ${vector.steps[steps.length - 1].expect.refused}`);
        check(one.pushes.length - pushes === 1, `${one.pushes.length - pushes} transactions left the page for the one market`);
        return `${presses} PRESSES (the market's name, New market, ${presses - asked.offered > 4 ? "the tokens chosen, " : ""}Create, the wallet's Approve once${asked.offered ? ", and Not now to Home's bar" : ""}; the amounts and the fee typed); the wallet: ${sentence(asked[0])}; market ${M2} (the model's ${MM}), shares are token ${share}, "${await exOne.text("#strip")}"; the model: ${said}; ${tally(one, pushes)}`;
    });
    // WHAT WAS MET ON A NODE: after a market paid in from the wallet the page kept the wallet's figure of before, until
    // the person's next action. The figure is the wallet's own live answer now: looked at here, and nothing pressed.
    await step(one, "B2 what the page says is in the wallet after the market that took 100 aurum from it: the wallet's own, with no press", async () => walletFigure(one, exOne, [[GOLD, PB, purse.one.gold], [SILVER, PQ, purse.one.silver]], "AFTER A MARKET PAID IN FROM IT"));
    if (stopHere("figure")) throw Object.assign(new Error("stopped where asked"), { stopped: true });

    // C: A 64-BIT AMOUNT BEYOND 2^53, as decimal text from the page through the supervisor's check of the plugin's arguments, the wallet, and back.
    await step(one, "C a deposit of 1,000,000,000,000.0001 aurum (more than 2^53 atoms): the page's decimal text is taken, to the atom", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.press(`#acct tr[data-token="${GOLD}"] [data-fund="deposit"]`, "Balances: Deposit on aurum");
        await exOne.type("#d-amt", "1000000000000.0001", "the sheet: the amount");
        await exOne.send("#ok", "the sheet: Deposit");
        const asked = await sends(one, exOne, "Deposited");
        check(asked.length === 1 && moved(asked[0], "aurum", PB) === DEEP, `the wallet's page said ${asked.map(sentence).join(" then ") || "nothing"}`);
        paidIn("one", 1, DEEP);
        purse.one.gold -= DEEP;
        const { said } = await figures([["one", exOne]], "after the deposit");
        // AT ONCE, with no other press: what the page says is in the wallet is what the wallet has left.
        const row = await until("the page's figure of the wallet", async () => (await exOne.balances()).find((r) => r.token === GOLD && atoms(r.cells[3], PB) === purse.one.gold), 30000).catch(async () => (await exOne.balances()).find((r) => r.token === GOLD));
        check(atoms(row.cells[3], PB) === purse.one.gold, `the page says ${row.cells[3]} aurum in the wallet after the deposit; the wallet has ${purse.one.gold} atoms`);
        return `Available "${row.cells[1]}", In wallet "${row.cells[3]}"; the model: ${said}; ${tally(one, pushes)}`;
    });
    await step(one, "C the wallet's own figure afterwards is what the page says is in the wallet, and what was sent less what was paid in", async () => {
        const wallet = [await inWallet(one, GOLD), await inWallet(one, SILVER)];
        check(wallet.join() === [purse.one.gold, purse.one.silver].join(), `the wallet says ${wallet.join(", ")} atoms; what was sent less what was paid in is ${purse.one.gold} and ${purse.one.silver}`);
        exOne.scope = await openApp(one, "ex");
        const rows = await exOne.balances();
        const shown = [GOLD, SILVER].map((t) => rows.find((r) => r.token === t)?.cells[3]);
        check(atoms(shown[0], PB) === wallet[0] && atoms(shown[1], PQ) === wallet[1], `the page says "${shown.join('", "')}" in the wallet; the wallet has ${wallet.join(", ")} atoms`);
        return `in the wallet: ${shown.join(" aurum, ")} argent`;
    });

    // ---------------------------------------------------------------- B4: a limit order by ONE
    await step(one, "B4 ONE offers 10 aurum at 2.5: the form says where it rests, which is the model's grid price, and the order rests", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.market(M2);
        await exOne.order({ side: "SELL", kind: "limit", price: "2.5", amount: "10" });
        // (2.5 argent an aurum is 25,000 atoms an atom, which is no grid price: the order rests at the next one above.)
        const order = { order: { market: MM, mode: 0, side: 1, amount: String(gold("10")), limit: { quote: "25000", base: "1" }, kind: 0 } };
        const g = would("one", "placeLimit", order).result.restsAt, grid = (g.m * 2 ** g.x) / SCALE; // prettier-ignore
        await until(`it rests at ${grid}`, async () => Math.abs(Number((await exOne.text("#rests")).replace(/,/g, "")) - grid) < 1e-8);
        const rests = await exOne.text("#rests");
        await exOne.send("#go", "the form's button");
        await exOne.toast("Order placed");
        did("one", "placeLimit", order);
        await exOne.atab("orders");
        await until("one open order", async () => (await exOne.count("#acct tr[data-mark]")) === 1);
        const row = await exOne.text("#acct tr[data-mark]");
        const { said } = await figures([["one", exOne]], "after the order is placed");
        return `typed 2.5, "Rests at ${rests}" (the model: ${g.m} × 2^${g.x} atoms an atom, ${grid}); "${row}"; the model: ${said}; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- TWO, under Home's dock, 390 wide and dark
    let exTwo;
    await step(two, "B1 TWO, 390 wide and dark: Home's store, Add on Exchange, and it opens under the dock in the window's width, dark, signed in as the person", async () => {
        const { page } = two;
        two.markPrompts();
        const pushes = two.pushes.length;
        const frame = await addFromStore(two);
        exTwo = ex(two, page, frame);
        const bar = await page.evaluate(() => {
            const frame = [...document.querySelectorAll("iframe")].find((f) => f.getBoundingClientRect().height > 100 && getComputedStyle(f).visibility !== "hidden" && f.src.includes("//ex."));
            const header = document.querySelector("header, #bar, #dock") ?? document.body.firstElementChild;
            const r = frame.getBoundingClientRect(), h = header.getBoundingClientRect(); // prettier-ignore
            return { top: r.top, width: r.width, bottom: h.bottom, text: header.innerText.replace(/\s+/g, " ").trim(), w: innerWidth };
        });
        check(bar.top >= bar.bottom - 1 && Math.abs(bar.width - bar.w) < 2, `the dock and the page: ${JSON.stringify(bar)}`);
        const drawn = await frame.evaluate(() => ({ scroll: document.documentElement.scrollWidth - innerWidth, bg: getComputedStyle(document.body).backgroundColor, header: !!document.querySelector("header") }));
        const lum = drawn.bg.match(/\d+/g).slice(0, 3).reduce((t, v) => t + Number(v), 0);
        check(drawn.scroll <= 0 && !drawn.header, `the page under the dock: ${JSON.stringify(drawn)}`);
        check(lum < 200, `the device is dark and the page's background is ${drawn.bg}`);
        await exTwo.market(M2);
        await exTwo.section("order");
        await until("the form knows the person", async () => !["", "Sign in"].includes(await exTwo.text("#go")), 30000);
        await shot(two, page, "b1-two-under-the-dock");
        return `bar "${bar.text.slice(0, 60)}"; "${await exTwo.pair()}", the form's button says "${await exTwo.text("#go")}", background ${drawn.bg}; ${tally(two, pushes)}`;
    });
    await step(two, "B1 TWO opens the exchange's own address in a second tab, signed in at Home: the tab is handed to Home with the exchange open at the same place; nothing is drawn, framed or asked at the exchange's own address", async () => {
        const tab = await two.context.newPage();
        two.markPrompts();
        const went = await ownAddress(two, tab, `/?market=${M2}&tab=account&atab=balances`, B);
        check(went.ended === "Home", `the tab ended at ${went.ended} (${tab.url().slice(0, 100)}); the way: ${went.way.join(" → ")}`);
        const frame = await until("the exchange under the dock in the tab", async () => ((await homeState(tab)).active === "ex" ? frameOf(tab, "ex") : undefined));
        check((await homeState(tab)).account === B, `Home in the tab is ${(await homeState(tab)).account}`);
        const at = ex(two, tab, frame);
        // THE SAME PLACE: the market, the page's tab and the account's tab that the address named.
        const shows = await samePlace(two, went, tab, frame, at, M2, true);
        check(!metThere(went), `AT THE EXCHANGE'S OWN ADDRESS: ${metThere(went)}`);
        await shot(two, tab, "b1-two-own-address-in-home");
        const where = tab.url().slice(0, 110);
        await tab.close();
        await two.page.bringToFront();
        return `the way: ${went.way.join(" → ")}${enteredBy(went)}; PRESSES on the way: ${went.presses.length}${went.presses.length ? ` ("${went.presses.join('", "')}")` : ""}; ended at ${where}, showing ${shows}; passkey asked: ${two.prompts().join(", ") || "nothing"}`;
    });
    await step(two, "B3 TWO, under the dock: Balances, Show wallet: the wallet's own page over ours, named by Home; allowed, Show wallet has gone with no other press", async () => {
        const { page } = two;
        two.markPrompts();
        await exTwo.atab("balances");
        await until("Show wallet", async () => (await exTwo.count("#readwallet")) > 0);
        await exTwo.press("#readwallet", "Balances: Show wallet");
        await namedByHome(page);
        await shot(two, page, "b3-two-wallet-over-ours");
        const says = await answerWallet(two, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
        await until('"Show wallet" has gone', async () => (await exTwo.count("#readwallet")) === 0);
        return `the wallet: "${says.slice(0, 120)}…"; passkey asked: ${two.prompts().join(", ") || "nothing"}`;
    });
    await step(two, "B3 TWO's deposit of 1,000 argent under the dock, 390 wide: the sheet says what is in the wallet; ONE press of Deposit, the wallet's page over ours, Approve, and it is in", async () => {
        const { page } = two;
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.atab("balances");
        await until("the balances", async () => (await exTwo.count("#firstdeposit")) + (await exTwo.count("#acct tr[data-token]")) > 0);
        if (await exTwo.count(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`)) await exTwo.press(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`, "Balances: Deposit on argent");
        else await exTwo.press("#firstdeposit", "Balances: Deposit");
        await exTwo.scope.locator("#dlg").waitFor({ timeout: T });
        check((await exTwo.text("#dlg h3")) === "Deposit prod.argent", `the sheet is "${await exTwo.text("#dlg h3")}"`);
        await until("the sheet says what is in the wallet", async () => (await exTwo.count("#d-max")) > 0 && atoms((await exTwo.text("#d-max")).split(" ")[0], PQ) === purse.two.silver);
        const wallet = await exTwo.text("#dlg .sum");
        await exTwo.type("#d-amt", "1000", "the sheet: the amount");
        await exTwo.send("#ok", "the sheet: Deposit");
        const asked = await sends(two, exTwo, "Deposited");
        check(asked.length === 1 && moved(asked[0], "argent", PQ) === silver("1000"), `the wallet's page said ${asked.map(sentence).join(" then ") || "nothing"}`);
        paidIn("two", 2, silver("1000"));
        purse.two.silver -= silver("1000");
        await until("1,000 argent available under the dock", async () => (await exTwo.available(SILVER)) === silver("1000"));
        check((await exTwo.count("#dlg")) === 0, "the sheet is still open");
        await shot(two, page, "b3-two-deposit-under-the-dock");
        return `the sheet: "${wallet}"; the wallet: ${sentence(asked[0])}; ${tally(two, pushes)}`;
    });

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
        did("two", "take", { market: MM, mode: 0, side: 0, amount: String(gold("30")), worstPrice: { quote: "30000", base: "1" }, atLeast: "0" });
        const { vector, said } = await figures([["two", exTwo], ["one", exOne]], "after the take");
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
            // (Newest first on the page; the model's events in the order they happened. The model's price is atoms an atom.)
            for (const [at, e] of [...traded].reverse().entries()) {
                const [, side, base, quote] = e.fields;
                const price = Number(quote) / Number(base) / SCALE, shown = Number(rows[at][0].replace(/[^0-9.]/g, "")), places = (rows[at][0].split(".")[1] ?? "").length; // prettier-ignore
                check(Math.abs(shown - price) <= 0.5 / 10 ** places + 1e-9, `${x.p.label}'s tape says ${rows[at][0]}; the model's trade is ${quote} atoms of argent for ${base} of aurum: ${price}`);
                check(atoms(rows[at][1], PB) === BigInt(base), `${x.p.label}'s tape says ${rows[at][1]} aurum; the model's trade is ${base} atoms`);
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
        did("one", "placeLimit", { order: { market: MM, mode: 0, side: 0, amount: String(gold("5")), limit: { quote: "15000", base: "1" }, kind: 0 } });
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
    const zoned = new Set();
    await step(one, "B5 a bid with a time a minute away, typed as the device has it: the form and the row say when in the device's own time, and that the app cancels it then", async () => {
        one.markPrompts();
        const pushes = one.pushes.length;
        await exOne.order({ side: "BUY", kind: "limit", price: "1.25", amount: "4" });
        await exOne.advanced();
        await exOne.choose("#expires", "custom", "the form: Expires");
        // THE DEVICE'S TIME, not UTC's: the digits a person there would type. The device's zone is what the PAGE has
        // (the walk asks the browser for `ZONE`; where the app's frame under the dock is not given it, the frame has
        // the machine's own, and that is the zone the person of that page lives in).
        const zone = await exOne.scope.evaluate(() => Intl.DateTimeFormat().resolvedOptions().timeZone);
        if (zone !== ZONE && !zoned.has(zone)) note(one.tag, `the exchange's page under the dock has the zone ${zone}; the walk asked the browser for ${ZONE} (not applied in the app's frame): the time is typed and read as ${zone} has it`);
        zoned.add(zone);
        const minute = Math.floor(Date.now() / 60000) * 60000;
        const parts = (options, ms) => Object.fromEntries(new Intl.DateTimeFormat("en-US", { timeZone: zone, ...options }).formatToParts(new Date(ms)).map((part) => [part.type, part.value]));
        const local = parts({ year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, minute);
        const utc = new Date(minute).toISOString();
        check(`${local.year}-${local.month}-${local.day} ${local.hour}` !== utc.slice(0, 13).replace("T", " "), `the walk's zone has UTC's hour: ${zone}`);
        await exOne.type("#expat", `${local.year}${local.month}${local.day}${local.hour}${local.minute}`, "the form: the date, as the device has it");
        // The minute typed, or one of the two after it (a minute is the least): each as the device writes it.
        const written = (options) => [0, 60000, 120000].map((more) => words(new Intl.DateTimeFormat("en-US", { timeZone: zone, ...options }).format(new Date(minute + more))));
        const hours = written({ hour: "numeric", minute: "2-digit" }), days = written({ month: "short", day: "numeric" }); // prettier-ignore
        const does = await until("the form says what the app will do, and when", async () => words((await exOne.text("#exp-does")).replace(/ | /g, " ")) || undefined);
        check(hours.some((h, at) => does.includes(h) && does.includes(days[at])) && !/UTC|GMT/.test(does), `the form says "${does}"; in ${zone} the minute typed is ${days[0]}, ${hours[0]} (UTC has ${utc.slice(0, 16)})`);
        await exOne.send("#go", "the form's button");
        await exOne.toast("Order placed");
        const placed = Date.now();
        did("one", "placeLimit", { order: { market: MM, mode: 0, side: 0, amount: String(gold("4")), limit: { quote: "12500", base: "1" }, kind: 0 } });
        await exOne.atab("orders");
        const row = exOne.scope.locator("#acct tr[data-mark]").last();
        await until("the row says when", async () => /cancels at/.test(await row.innerText()));
        const says = words((await row.innerText()).replace(/ | /g, " "));
        check(hours.some((h, at) => says.includes(`cancels at ${days[at]}, ${h}`)) && !/UTC|GMT/.test(says), `the row says "${says}"; in ${zone} the minute typed is ${days[0]}, ${hours[0]}`);
        timed = { placed, id: await row.getAttribute("data-mark"), pushes: one.pushes.length, prompts: one.prompts().length, order: model(accounts, funds, steps).steps[steps.length - 1].expect.result.order };
        return `the form: "${does}"; the row: "${says}" (the page's zone: ${zone}; UTC had ${utc.slice(11, 16)}); ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- B6: the pool (TWO enters while ONE's order waits for its time)
    let shares = 0n;
    // (What TWO pooled, in atoms of aurum and of argent: going in, the model's word of the entry; coming out, what came back.)
    const poolSeen = { in: null, out: null };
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
        did("two", "enterPool", { market: MM, base: "0", quote: String(silver("100")), atLeast: "0" });
        const { vector, said } = await figures([["two", exTwo]], "after entering the pool");
        shares = BigInt(vector.steps[steps.length - 1].expect.result.shares);
        const paidIn = vector.steps[steps.length - 1].expect.result.paidIn;
        poolSeen.in = [BigInt(paidIn.base), BigInt(paidIn.quote)];
        check(shares > 0n && rowOf(vector, "two", MM + 2) === shares, `the model gives ${shares} shares`);
        await exTwo.atab("pool");
        await until("the pool tab says the shares", async () => atoms((await exTwo.text("#myshares")).split("·")[0], PB) === shares);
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
        did("one", "take", { market: MM, mode: 0, side: 1, amount: String(gold("1")), worstPrice: { quote: "10000", base: "1" }, atLeast: "0" });
        const { vector, said } = await figures([["one", exOne], ["two", exTwo]], "after the sale");
        const answer = vector.steps[steps.length - 1].expect;
        check(answer.refused === null && answer.result.levels === 0, `the model's sale: ${JSON.stringify(answer.result ?? answer.refused)}`);
        return `the model: ${JSON.stringify(answer.result)}; ${said}; ${tally(one, pushes)}`;
    });
    await step(two, "B6 TWO leaves the pool with all the shares", async () => {
        two.markPrompts();
        const pushes = two.pushes.length;
        const had = [await exTwo.available(GOLD), await exTwo.available(SILVER)];
        await exTwo.atab("pool");
        await exTwo.press('[data-pool="leave"]', "the pool: Exit pool");
        await exTwo.scope.locator("#dlg").waitFor({ timeout: T });
        await exTwo.press("#x-max", "the sheet: all the shares");
        check(atoms(await exTwo.value("#x-amt"), PB) === shares, `the sheet's shares are "${await exTwo.value("#x-amt")}"; TWO has ${shares} atoms`);
        const out = await exTwo.text("#x-out");
        await exTwo.send("#ok", "the sheet: its button");
        await exTwo.toast("Exited pool");
        did("two", "exitPool", { market: MM, shares: String(shares), atLeast: { base: "0", quote: "0" } });
        const { vector, said } = await figures([["two", exTwo], ["one", exOne]], "after leaving the pool");
        const got = vector.steps[steps.length - 1].expect;
        check(got.refused === null && rowOf(vector, "two", MM + 2) === 0n, "the model keeps shares for TWO");
        // (What the sheet said comes back: each amount in its own token's places, each token called what the page
        // calls it in this market: its short name there where the market has one, its handle where it has none.)
        const called = await exTwo.names();
        const back = pooled(out, called);
        const came = [(await exTwo.available(GOLD)) - had[0], (await exTwo.available(SILVER)) - had[1]];
        if (!back || atoms(back[0], PB) !== came[0] || atoms(back[1], PQ) !== came[1]) red(two.tag, `LEAVING THE POOL, THE SHEET SAID "${out}" WOULD COME BACK (the page calls the two tokens "${called.join('" and "')}"); what came (the model's, to the atom) is ${came[0]} atoms of aurum and ${came[1]} of argent`);
        poolSeen.out = came;
        return `the sheet said "${out}"; what came back: ${came[0]} atoms of aurum and ${came[1]} of argent, the model's; the model: ${said}; ${tally(two, pushes)}`;
    });

    // ---------------------------------------------------------------- B4: a press that is made at once is taken
    await step(two, "B4 TWO types a bid of 10 aurum at 1.4 and presses the button at once, with no wait for the form to say where it rests: the press is taken, the order typed is the one placed, and Available moves with no other press", async () => {
        two.markPrompts();
        const pushes = two.pushes.length;
        await exTwo.market(M2);
        const before = await exTwo.available(SILVER);
        await until("the page's last word has gone", async () => (await exTwo.count("#toast")) === 0, 15000);
        await exTwo.order({ side: "BUY", kind: "limit", price: "1.4", amount: "10" });
        // (NO WAIT, for "Rests at" or for anything else: the key that ends the amount, then the press.)
        const rested = await exTwo.count("#rests");
        const label = await exTwo.press("#go", "the form's button, at once");
        await until('the page says "Order placed", or the form says why not', async () => (await exTwo.text("#toast")).includes("Order placed") || (await exTwo.text("#msg")) !== "");
        const word = `${await exTwo.text("#toast")}${await exTwo.text("#msg")}`;
        check(word.includes("Order placed"), `THE PRESS AT ONCE WAS NOT TAKEN AS THE ORDER TYPED: the button said "${label}", the page says "${word}"`);
        did("two", "placeLimit", { order: { market: MM, mode: 0, side: 0, amount: String(gold("10")), limit: { quote: "14000", base: "1" }, kind: 0 } });
        const { vector, said } = await figures([["two", exTwo]], "after the bid pressed at once");
        const answer = vector.steps[steps.length - 1].expect;
        const after = await exTwo.available(SILVER);
        check(answer.refused === null && two.pushes.length - pushes === 1 && after < before, `the model: ${JSON.stringify(answer.result ?? answer.refused)}; ${two.pushes.length - pushes} transactions; Available ${before} then ${after}`);
        await exTwo.atab("orders");
        await until("the bid's row", async () => (await exTwo.count("#acct tr[data-mark]")) >= 1);
        return `"Rests at" was ${rested ? "on the form already" : "not on the form yet"} when the button ("${label}") was pressed; Available ${before} then ${after} atoms of argent; the model: ${said}; "${await exTwo.text("#acct tr[data-mark]")}"; ${tally(two, pushes)}`;
    });
    // ---------------------------------------------------------------- B7: the history, which the token service does not let be read
    for (const [p, x] of [[one, exOne], [two, exTwo]]) {
        await step(p, "B7 History: not read is not none (Not available, with Refresh); what the node said is behind Details", async () => {
            await x.atab("history");
            // (Read, it shows the person's resting orders and their lines; with neither, that there is none yet.)
            await until("the history's answer", async () => (await x.count("#acct #unread")) + (await x.count("#acct tr[data-seq]")) + (await x.count("#acct tr[data-resting]")) + (await x.count("#acct .empty")) > 0);
            const panel = await x.text("#acct");
            if ((await x.count("#acct tr[data-seq]")) + (await x.count("#acct tr[data-resting]"))) return `the history is read: ${await x.count("#acct tr[data-resting]")} resting orders, ${await x.count("#acct tr[data-seq]")} lines ("${panel.slice(0, 160)}")`;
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

    // ---------------------------------------------------------------- B7: a pool entered or left is a line of the person's own history
    // WHAT WAS POOLED, OF BOTH TOKENS, to the atom: TWO's entry is what the model says went into the pool for the
    // shares (the argent given, less what was not used, part of it turned into aurum on the way), TWO's exit is what
    // came back, and ONE's is the people's market as it was made (a market made is its maker's entry).
    for (const [p, x, lines] of [
        [two, exTwo, () => [["ENTER", "Enter pool", poolSeen.in], ["EXIT", "Exit pool", poolSeen.out]]],
        [one, exOne, () => [["ENTER", "Enter pool", [gold("100"), silver("200")]]]],
    ]) {
        await step(p, `B7 History: ${p === two ? "the pool TWO entered and the pool TWO left are two lines, each" : "the market ONE made is a line of ONE's,"} with what was pooled of both tokens`, async () => {
            await x.atab("history");
            const said = [];
            for (const [what, word, want] of lines()) {
                check(want, `the walk did not note what was pooled for ${word}`);
                const row = x.scope.locator(`#hlines tr[data-what="${what}"]`).first();
                await row.waitFor({ timeout: T });
                const cells = (await row.locator("td").allInnerTexts()).map(words);
                // (The two amounts are read with the cell's spaces left out: where the line wraps between a figure and
                // its token, WebKit's text of the cell has no space there. Met on a node, 1280 wide, 2026-12-21. Each
                // token is called what the page calls it in this market: pooled.mjs.)
                const called = await x.names();
                const both = cells.map((cell) => pooled(cell, called)).find(Boolean);
                check(cells[1] === word && both && atoms(both[0], PB) === want[0] && atoms(both[1], PQ) === want[1], `the history's newest ${word} line says "${cells.join('" | "')}" (the page calls the two tokens "${called.join('" and "')}"); what was pooled is ${want[0]} atoms of aurum and ${want[1]} of argent`);
                said.push(`${word} ${both[0]} ${called[0]} + ${both[1]} ${called[1]}`);
            }
            return said.join("; ");
        }, { fatal: false });
    } // prettier-ignore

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
        await until("50 argent fewer", async () => (await exOne.available(SILVER)) === before - silver("50"));
        out.set("one 2", silver("50"));
        purse.one.silver += silver("50");
        const shown = (await exOne.balances()).find((r) => r.token === SILVER)?.cells[3];
        const wallet = await inWallet(one, SILVER);
        exOne.scope = await openApp(one, "ex");
        const again = (await exOne.balances()).find((r) => r.token === SILVER)?.cells[3];
        check(wallet === purse.one.silver, `the wallet has ${wallet} atoms of argent; with the 50 back it should hold ${purse.one.silver}`);
        if (shown === "—" || atoms(shown, PQ) !== wallet) red(one.tag, `AFTER THE WITHDRAWAL the page said "${shown}" argent in the wallet; the wallet has ${wallet} atoms (opened again, the page says "${again}")`);
        return `the wallet's page: ${asked.length ? `"${asked[0].slice(0, 130)}"` : "NOT SHOWN"}; In wallet on the page right after: "${shown}", the wallet's own figure ${wallet} atoms, the page opened again: "${again}"; ${tally(one, pushes)}`;
    });

    // ---------------------------------------------------------------- the exchange's own address, signed in
    const place = () => `/?market=${M2}&atab=balances`;
    /** What a page of the exchange's shows of a person: the form's button and Available, the balances that are not nothing, the open orders. */
    const zero = (text, places) => text === "—" || text === "" || atoms(text.split(" ")[0], places) === 0n;
    const look = async (x) => {
        await x.section("order");
        await until("the form's button", async () => (await x.text("#go")) !== "");
        const form = { go: await x.text("#go"), avail: await x.text("#avail") };
        await x.atab("balances");
        await until("the balances", async () => (await x.count("#firstdeposit")) + (await x.count("#acct tr[data-token]")) > 0, 20000).catch(() => {});
        const rows = (await x.balances()).filter((r) => !zero(r.available, PLACES.get(r.token) ?? PB));
        await x.atab("orders");
        return { ...form, rows, orders: await x.count("#acct tr[data-mark]") };
    };
    await step(one, "B1 ONE opens the exchange's own address in a new tab, signed in at Home: the tab is handed to Home with the exchange open at the same place and ONE's figures; nothing is drawn, framed or asked at the exchange's own address", async () => {
        const mine = [await exOne.available(GOLD), await exOne.available(SILVER)];
        const tab = await one.context.newPage();
        one.markPrompts();
        const went = await ownAddress(one, tab, place(), A);
        check(went.ended === "Home", `the tab ended at ${went.ended} (${tab.url().slice(0, 100)}); the way: ${went.way.join(" → ")}`);
        const frame = await until("the exchange under the dock in the tab", async () => ((await homeState(tab)).active === "ex" ? frameOf(tab, "ex") : undefined));
        check((await homeState(tab)).account === A, `Home in the tab is ${(await homeState(tab)).account}`);
        const at = ex(one, tab, frame);
        const shows = await samePlace(one, went, tab, frame, at, M2, false);
        const there = await until("ONE's figures", async () => {
            const now = [await at.available(GOLD), await at.available(SILVER)];
            return now.join() === mine.join() ? now : undefined;
        });
        check(!metThere(went), `AT THE EXCHANGE'S OWN ADDRESS: ${metThere(went)}`);
        await shot(one, tab, "b1-one-own-address-in-home");
        const where = tab.url().slice(0, 110);
        await tab.close();
        await one.page.bringToFront();
        return `the way: ${went.way.join(" → ")}${enteredBy(went)}; PRESSES on the way: ${went.presses.length}${went.presses.length ? ` ("${went.presses.join('", "')}")` : ""}; ended at ${where}, showing ${shows}; Available ${there.join(" and ")} atoms, ONE's; passkey asked: ${one.prompts().join(", ") || "nothing"}`;
    });

    // ---------------------------------------------------------------- B9: signed out; another person in the same browser; back
    let before = [];
    await step(one, "B9 ONE signs out in Home; the exchange's own address in a tab then ends at the network's sign-in page, which names the exchange and the place asked for as where to come back to (or in Home, as nobody), and nothing of ONE's is shown anywhere on the way", async () => {
        before = [await exOne.available(GOLD), await exOne.available(SILVER)];
        await one.page.bringToFront();
        await signOut(one);
        const tab = await one.context.newPage();
        const went = await ownAddress(one, tab, place(), null);
        const where = tab.url().slice(0, 110);
        // WHEREVER THE TAB ENDED, no figure of the person who left is on it, and no page of the exchange's is drawn for them.
        const frame = frameOf(tab, "ex");
        let shown = "no page of the exchange's";
        if (frame) {
            const at = ex(one, tab, frame);
            // NOBODY SIGNED IN IS SHOWN NO MARKET'S PAGE: at a market's address the landing page stands, with Sign in as
            // its one button, and nothing of a market or of an account is drawn.
            await until("the page under the dock", async () => (await at.count("#signin, #go")) > 0, 20000).catch(() => {});
            const drawn = { signin: await at.text("#signin"), strip: await at.count("#strip"), form: await at.count("#go"), cards: await at.count("#app .card"), rows: await at.count("#acct tr[data-token], #acct tr[data-mark]") };
            shown = `the exchange under the dock, for nobody: the button "${drawn.signin}", ${drawn.strip} market's strip, ${drawn.form} order form, ${drawn.cards} cards, ${drawn.rows} rows of the account`;
            // WHO THE PERSON IS, the page is told by the supervisor (it asks its plugin, as always, and knows nobody else's
            // word). Where Home in this very tab knows nobody and the page is drawn for the person who left all the
            // same, the supervisor still names them: said in red as what it is, with both, and the walk goes on.
            if (!(drawn.signin === "Sign in" && drawn.strip + drawn.form + drawn.cards + drawn.rows === 0)) {
                const home = await homeState(tab);
                const bar = words(await tab.locator("body").innerText().catch(() => "")).slice(0, 90);
                red(one.tag, `${home.account === null ? "OUTSIDE EX: " : ""}SIGNED OUT IN HOME, THE EXCHANGE UNDER THE DOCK IS DRAWN FOR THE PERSON WHO LEFT: ${shown}. Home in that tab knows ${home.account ?? "nobody"} (its bar: "${bar}")${home.account === null ? "; the supervisor in the same tab still names the account that signed out to the exchange's plugin" : ""}`);
            }
        }
        const body = words(await tab.locator("body").innerText().catch(() => ""));
        check(!body.includes("prod.aurum") && !/\d{3},\d{3}/.test(body), `SIGNED OUT, THE TAB SHOWS FIGURES: "${body.slice(0, 200)}"`);
        check(!metThere(went), `AT THE EXCHANGE'S OWN ADDRESS: ${metThere(went)}`);
        const st = went.ended === "Home" ? await homeState(tab) : {};
        // THE RULE (the owner's, 19 Dec 2026): somebody who is not signed in, at a place that needs an account, is taken
        // to the network's sign-in page, with that place as where they come back to. So the tab ends THERE, naming the
        // exchange and the place that was asked for; or in Home, as nobody. Where it ends anywhere else, or in Home as
        // somebody, the exchange's page had no part in it (it draws nothing and hands the tab on when it is served; a
        // load the node did not serve never reached it): OUTSIDE EX.
        let back = "";
        if (went.ended === "the network's sign-in page") {
            const at = new URL(tab.url());
            back = `${at.searchParams.get("app") ?? ""}${at.searchParams.get("path") ?? ""}`;
            if (back !== `ex${place()}`) red(one.tag, `OUTSIDE EX: SIGNED OUT IN HOME, THE NETWORK'S SIGN-IN PAGE DOES NOT NAME THE PLACE ASKED FOR AS WHERE TO COME BACK TO: it names "${back}", and the exchange's own address was asked for ${place()} (${where}; the way: ${went.way.join(" → ")})`);
        } else if (went.ended !== "Home") red(one.tag, `OUTSIDE EX: SIGNED OUT IN HOME, THE EXCHANGE'S OWN ADDRESS ENDED NEITHER AT THE NETWORK'S SIGN-IN PAGE NOR IN HOME but at ${went.ended} (${where}; the way: ${went.way.join(" → ")})`);
        else if (st.account !== null) red(one.tag, `OUTSIDE EX: SIGNED OUT IN HOME, HOME IN A NEW TAB IS STILL ${st.account}`);
        // (Said, and no red of this step: the exchange's own host answering the browser of somebody who signed out.)
        if (went.way.some((at) => at.startsWith("ex/") && !at.startsWith("ex/common/"))) note(one.tag, `after Home's sign-out the node still SERVED the exchange's page at its own address to that browser (a session of that host outlives the sign-out: outside Ex); the page drew nothing and handed the tab to Home, which knew nobody`);
        await shot(one, tab, "b9-signed-out");
        await tab.close();
        await one.page.bringToFront();
        return `the way: ${went.way.join(" → ")}${enteredBy(went)}; ended: ${went.ended}${went.ended === "Home" ? `, as ${st.account ?? "nobody"}` : `, to come back to "${back}"`}, at ${where}; ${shown}; presses on the way: ${went.presses.length}`;
    }, { fatal: false });
    const C = freeName("thr");
    await step(one, "B9 another person signs up in the browser ONE signed out of: under Home's dock the exchange shows them nothing of ONE's, and its own address in a tab is handed to Home as them, with their figures and never ONE's", async () => {
        one.markPrompts();
        await one.page.bringToFront();
        await signUp(one, C);
        const { page } = one;
        const under = await look(ex(one, page, await addFromStore(one)));
        check(under.rows.length === 0 && under.orders === 0 && zero(under.avail, PQ), `UNDER THE DOCK THE NEW PERSON IS SHOWN: Available "${under.avail}", balances ${JSON.stringify(under.rows)}, ${under.orders} open orders (ONE had ${before.join(" and ")} atoms)`);
        await shot(one, page, "b9-another-person-under-the-dock");
        const tab = await one.context.newPage();
        const went = await ownAddress(one, tab, place(), C);
        check(went.ended === "Home", `SIGNED IN AT HOME AS ${C}, THE EXCHANGE'S OWN ADDRESS ended at ${went.ended} (${tab.url().slice(0, 100)}); the way: ${went.way.join(" → ")}`);
        const frame = await until("the exchange under the dock in the tab", async () => ((await homeState(tab)).active === "ex" ? frameOf(tab, "ex") : undefined));
        check((await homeState(tab)).account === C, `SIGNED IN AT HOME AS ${C}, HOME IN THE TAB IS ${(await homeState(tab)).account}`);
        const theirs = await look(ex(one, tab, frame));
        check(theirs.rows.length === 0 && theirs.orders === 0 && zero(theirs.avail, PQ), `ANOTHER PERSON'S FIGURES: signed in at Home as ${C}, the exchange opened from its own address shows Available "${theirs.avail}", ${theirs.rows.map((r) => `${r.available} of token ${r.token}`).join(", ") || "no balance"}, ${theirs.orders} open orders (${A}, who signed out, had ${before.join(" and ")} atoms)`);
        check(!metThere(went), `AT THE EXCHANGE'S OWN ADDRESS: ${metThere(went)}`);
        await shot(one, tab, "b9-another-person-own-address-in-home");
        const where = tab.url().slice(0, 110);
        await tab.close();
        await page.bringToFront();
        return `${C} under the dock: button "${under.go}", Available "${under.avail}", no balance, no order; from the exchange's own address: the way ${went.way.join(" → ")}${enteredBy(went)}, PRESSES on the way: ${went.presses.length}${went.presses.length ? ` ("${went.presses.join('", "')}")` : ""}, ended at ${where} as ${C}, button "${theirs.go}", Available "${theirs.avail}", no balance, no order; passkey asked: ${one.prompts().join(", ") || "nothing"}`;
    }, { fatal: false });
    await step(one, "B9 the other person signs out and ONE signs in again with the passkey: the same figures as before, and TWO's page has TWO's own", async () => {
        await one.page.bringToFront();
        await signOut(one);
        one.markPrompts();
        await signIn(one, A);
        const frame = await openApp(one, "ex");
        await intoTrading(one, one.page, frame);
        exOne = ex(one, one.page, frame);
        const { said } = await figures([["one", exOne], ["two", exTwo]], "after signing in again");
        const mine = [await exOne.available(GOLD), await exOne.available(SILVER)], theirs = [await exTwo.available(GOLD), await exTwo.available(SILVER)]; // prettier-ignore
        check(mine.join() === before.join(), `ONE had ${before.join(" and ")} atoms before signing out and is shown ${mine.join(" and ")}`);
        check(mine.join() !== theirs.join(), "the two pages show the same figures");
        return `passkey asked: ${one.prompts().join(", ") || "nothing"}; the model: ${said}`;
    }, { fatal: false });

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
    if (offers.length) console.log(`note Home offered to block the exchange for asking again at once, ${offers.length} time${offers.length > 1 ? "s" : ""}, answered Not now: ${offers.join("; ")}`);
    if (scrolled.size) console.log(`note reached by scrolling the page, as a long page is: ${[...scrolled].join("; ")}`);
    for (const r of reds) console.log(`red  ${r}`);
    const outside = reds.filter((r) => r.includes("OUTSIDE EX:")).length;
    console.log(`ex walk ${ENGINE}: ${counts.ok} passed, ${counts.fail + (reds.length ? 1 : 0)} failed (${reds.length} red${outside ? `, ${outside} of them outside Ex` : ""}), ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
void [HOST, PORT, HOME, type];
