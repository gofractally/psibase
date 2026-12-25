// WHAT A NODE WALK OF THE EXCHANGE DOES WITH ITS PAGE AND WITH THE WALLET (ex-walk.mjs, ex-walk-margin.mjs): the
// walk's two tokens, set up once a chain as the producer's account; the exchange added from Home's store; a token
// taken in the wallet; the wallet's own page for a request of the exchange, answered as a person answers it; and the
// exchange's page as one person has it, under Home's dock.
import fs from "node:fs";
import path from "node:path";
import { act as walletAct, heldFor } from "../../../Tokens/ui/e2e/groups.mjs";
import { OUT, ROOT, handOff, pushAsProducer, cli } from "./chain-lib.mjs";
import { T, askNode, check, choose, frameOf, homeScreen, homeState, inWindow, note, openApp, press, red, scrolled, storeList, type, until, words } from "./walk-lib.mjs";
import { namesOf } from "./pooled.mjs";
import { atoms, chainIdOf, noteOf, readHistory, walletMoves } from "./walk-rules.mjs";

// (A figure a page shows, as atoms of a token of so many places: walk-rules.mjs, `atoms`. Handed on to the walks.)
export { atoms };
export const SETUP = path.join(OUT, "walk", "setup.json");
const hand = handOff();
// THE TWO TOKENS DIFFER IN PLACES: aurum has 4, argent 8. (A price in atoms is 10,000 times the price a person reads.)
export const PB = 4, PQ = 8, SCALE = 10 ** (PQ - PB); // prettier-ignore
export const gold = (units) => atoms(units, PB), silver = (units) => atoms(units, PQ); // prettier-ignore
/** The places of each token the walk reads a figure of (a pool's shares have its base token's). */
export const PLACES = new Map();
export const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
export const sent = (token, from, to, amount) => ({ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from, to, amount: { value: String(amount) }, memo: "", data: "", flags: 0, terms: 0 } });

// ------------------------------------------------------------------ set-up, as the producer's account
export const retval = (said, service, method) => {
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
export const traced = async (actions) => {
    const r = await cli(["push", "--sign", hand.keys.active, "--sequenced", "--trace", "json", "-"], JSON.stringify(actions));
    if (r.code !== 0) throw new Error(`the chain refused ${actions.map((a) => `${a.service}.${a.method}`).join(", ")}: ${words(r.said).slice(-600)}`);
    return r.said;
};
/** WHICH CHAIN THIS IS, as the node says it to anybody (the id every transaction of the chain carries). */
const chainId = async () => {
    const said = [];
    for (const app of ["supervisor", "transact"]) {
        const reply = await askNode(app, "/common/chainid").catch((e) => ({ status: 0, text: String(e?.message ?? e) }));
        try {
            return chainIdOf(reply.status, reply.text);
        } catch (e) {
            said.push(`at ${app}: ${e.message}`);
        }
    }
    throw new Error(`THE NODE DOES NOT SAY WHICH CHAIN IT IS, so the walk's note cannot be held to it: ${said.join("; ")}`);
};
/**
 * The walk's two tokens: made once a chain (names are the issuer's, once), with more than 2^53 atoms to be had.
 * THE NOTE OF THEM IS OF ONE CHAIN, and carries its id (walk-rules.mjs, `noteOf`): with another's chain the note lies
 * in the walker's own folder and outlives the chain, and a note of another chain (its token numbers, its count of
 * runs, its first market) is refused, said, and not used.
 */
export const tokens = async () => {
    const kept = noteOf(fs.existsSync(SETUP) ? fs.readFileSync(SETUP, "utf8") : undefined, await chainId(), `${SETUP} (EX_WALK_OUT names the folder)`);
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
export const addInStore = async (p) => {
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
/** Home's own way to a new app: the store's list, Add beside Exchange, and its icon on the home screen. The exchange's frame under the dock. */
export const addFromStore = async (p) => {
    await addInStore(p);
    await homeScreen(p);
    const frame = await openApp(p, "ex");
    await frame.locator("#strip #pair").waitFor({ timeout: T });
    return frame;
};
/**
 * THE EXCHANGE ON A DEVICE THE PERSON HAS NOT USED IT ON: by its icon where the home screen has one, else from the
 * store's list, by "Open" beside it where the person's account has it already, or added there. Its frame under the dock.
 */
export const openOrAdd = async (p) => {
    const { page } = p;
    await homeScreen(p);
    await until("the home screen's icons", async () => (await page.locator("#track .slot").count()) > 0);
    let frame;
    if (await page.locator('#track .slot[data-key="ex"]').count()) frame = await openApp(p, "ex");
    else {
        await storeList(p);
        const open = page.locator('#store [data-store-app="ex"] a.app-open[data-open="ex"]'), add = page.locator('#store [data-add="ex"]'); // prettier-ignore
        await until("the store's row of Exchange", async () => (await open.isVisible().catch(() => false)) || (await add.isVisible().catch(() => false)));
        if (!(await open.isVisible().catch(() => false))) return addFromStore(p);
        await press(p, page, page, open, "the store's list: Open beside Exchange");
        // (That one press opens it: nothing more is pressed while Home brings it under the dock.)
        frame = await until("the exchange under the dock", async () => ((await homeState(page)).active === "ex" ? frameOf(page, "ex") : undefined));
    }
    await frame.locator("#strip #pair").waitFor({ timeout: T });
    return frame;
};
/** The figure a cell begins with, as it is written (an amount cell: the figure, then its token). */
export const figure = (cell) => (String(cell ?? "").match(/^[\d,]+(?:\.\d+)?/) ?? [""])[0];
/**
 * THE HISTORY'S LINES, ALL OF THEM, newest first: "More" is pressed until the list is whole. Of each line: its
 * number, its kind, and its cells as they are drawn (a cell the window hides reads empty): 0 the time, 1 the word
 * (and the order's number), 2 the market, 3 the amount, 4 the price, 5 the fee.
 */
export const historyLines = async (x) => {
    await x.atab("history");
    await until("the history's answer", async () => (await x.count("#acct #unread")) + (await x.count("#hlines tr[data-seq]")) + (await x.count("#acct .empty")) > 0);
    for (let pages = 0; pages < 40 && (await x.count("#morehistory")) > 0; pages += 1) {
        const before = await x.count("#hlines tr[data-seq]");
        await x.send("#morehistory", "History: More");
        await until("an older page of the history", async () => (await x.count("#hlines tr[data-seq]")) > before || (await x.count("#morehistory")) === 0);
    }
    return x.scope.locator("#hlines tr[data-seq]").evaluateAll((rows) =>
        rows.map((row) => ({ seq: row.dataset.seq, what: row.dataset.what, cells: [...row.querySelectorAll("td")].map((cell) => (cell.innerText ?? "").replace(/\s+/g, " ").trim()) })),
    );
};
/** SET-UP: the person takes a token the producer's account sent (it waits until they do): Activity, the token's screen, its one button. */
export const takeToken = async (p, token) => {
    const { page } = p;
    const frame = await openApp(p, "tokens");
    // (SET-UP, IN THE WALLET, WHICH IS NOT WHAT THIS WALK WALKS: the presses of this function and of `inWallet` are the
    // tool's own clicks, which scroll to the thing and wait for it by themselves, under none of the rules of a press.
    // The wallet's pages have their own walk, Tokens ui/e2e.)
    await frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).first().click();
    const row = frame.locator(`main [data-testid="waiting-for-you"] [data-testid="waiting"][data-token="${token}"]`);
    await row.first().waitFor({ timeout: T });
    // (The tool's own click, as above.)
    await row.first().locator('[data-testid="review-token"]').click();
    const first = heldFor(frame.locator("main"), "prod", { what: "waiting" });
    await first.first().waitFor({ timeout: T });
    const label = (await first.first().getByRole("button").allInnerTexts()).find((t) => /terms to claim/.test(t));
    check(label, `the wallet's row offers ${JSON.stringify(await first.first().getByRole("button").allInnerTexts())}`);
    // (The wallet's walk's own way through its sheet, Tokens ui/e2e/groups.mjs: the tool's own clicks, as above.)
    await walletAct(frame, first.first(), label.trim(), { submit: "Accept token and claim" });
    await frame.locator("[data-sonner-toast]").filter({ hasText: "It is in your balance" }).first().waitFor({ timeout: 90000 });
};
/** The wallet's own figure of a token, on its first screen, as atoms. */
export const inWallet = async (p, token) => {
    const frame = await openApp(p, "tokens");
    // (The tool's own click, as in `takeToken`: the wallet's own pages are not walked here.)
    await frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).first().click();
    const row = frame.locator(`main [data-testid="token-row"][data-token="${token}"]`);
    await row.waitFor({ timeout: T });
    return atoms(await row.locator('[data-testid="token-amount"]').innerText(), PLACES.get(token));
};

/** The wallet's own page for a request of an app: the frame Home shows over the app, or the tab itself at the wallet's address. */
export const walletAsk = (page) =>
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
export const NOT_KNOWN = "This request is not known here";
/** The window shows the wallet's frame at the top of what is in the window of it: Home's sheet has come down, and nothing of Home's lies over the wallet's page. */
const walletShown = async (page, frame) => {
    const box = await (await frame.frameElement()).boundingBox().catch(() => null);
    return !!box && (await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [box.x + box.width / 2, Math.max(box.y, 0) + 6]));
};
/**
 * THE WALLET'S ANSWERS ARE IN SIGHT WITH NOTHING SCROLLED: its Approve and its Decline (the wallet's own names for
 * the two: approve-yes, approve-no), each WHOLE INSIDE THE WALLET'S FRAME (inside the frame's own window, and the
 * button on top there at its middle and at the middle of each of its four edges) AND WHOLE INSIDE WHAT THE WINDOW
 * SHOWS OF THAT FRAME (inside the window, and at the same five points the window shows a frame: what Home's sheet cuts
 * off the wallet's frame is not in sight, nor what something of Home's lies over). Looked at as the page stands once
 * it takes a press and has come to rest; nothing is scrolled for it, and a page of the wallet's that stands scrolled
 * is not as it opened. ONE RED LINE where it is not so, with where each button stands. Answers where they stand,
 * for the step's own line.
 */
const ANSWERS = [["approve-yes", "Approve"], ["approve-no", "Decline"]]; // prettier-ignore
export const answersInSight = async (p, page, what) => {
    const frame = await until("the wallet's own page", async () => walletAsk(page));
    check(frame !== page.mainFrame(), `${what}: the wallet's page is the tab itself, not a frame under the dock`);
    const yes = frame.locator('[data-testid="approve-yes"]');
    await until("the wallet's page takes a press", async () => (await yes.isVisible().catch(() => false)) && !(await yes.isDisabled()) && (await walletShown(page, frame)));
    const edges = (r) => [[r.x + r.width / 2, r.y + r.height / 2], [r.x + r.width / 2, r.y + 1], [r.x + r.width / 2, r.y + r.height - 1], [r.x + 1, r.y + r.height / 2], [r.x + r.width - 1, r.y + r.height / 2]]; // prettier-ignore
    const look = async () => {
        // (in the wallet's own frame: its window, how far its page stands scrolled, and each button's box there)
        const inside = await frame.evaluate((ids) => {
            const five = (r) => [[r.x + r.width / 2, r.y + r.height / 2], [r.x + r.width / 2, r.y + 1], [r.x + r.width / 2, r.y + r.height - 1], [r.x + 1, r.y + r.height / 2], [r.x + r.width - 1, r.y + r.height / 2]]; // prettier-ignore
            return {
                high: innerHeight,
                scrolled: Math.round(Math.max(scrollY, document.scrollingElement?.scrollTop ?? 0)),
                buttons: ids.map((id) => {
                    const el = document.querySelector(`[data-testid="${id}"]`), r = el?.getBoundingClientRect(); // prettier-ignore
                    if (!el || !r || r.width === 0 || r.height === 0) return null;
                    const onTop = five(r).every(([x, y]) => { const at = document.elementFromPoint(x, y); return !!at && (at === el || el.contains(at)); }); // prettier-ignore
                    return { top: r.top, bottom: r.bottom, whole: r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight + 0.5 && r.right <= innerWidth + 0.5 && onTop };
                }),
            };
        }, ANSWERS.map(([id]) => id)); // prettier-ignore
        // (in the window: the frame's box, each button's box, and whether the window shows a frame at its five points)
        const framed = await (await frame.frameElement()).boundingBox();
        const shown = [];
        for (const [id] of ANSWERS) {
            const box = await frame.locator(`[data-testid="${id}"]`).first().boundingBox().catch(() => null);
            shown.push(box ? { top: box.y, bottom: box.y + box.height, whole: inWindow(box, page.viewportSize()) && (await page.evaluate((points) => points.every(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME"), edges(box))) } : null); // prettier-ignore
        }
        return { inside, framed, shown };
    };
    // (at rest: Home's sheet comes down and takes the page's own height in a moment; two looks a drawn frame apart that say the same)
    let seen = await look();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await look();
        const still = JSON.stringify(next) === JSON.stringify(seen);
        seen = next;
        if (still) break;
    }
    const y = (v) => Math.round(v), high = page.viewportSize().height, faults = []; // prettier-ignore
    if (seen.inside.scrolled !== 0) faults.push(`the wallet's page stands scrolled by ${seen.inside.scrolled} px`);
    ANSWERS.forEach(([, name], i) => {
        const own = seen.inside.buttons[i], ours = seen.shown[i]; // prettier-ignore
        if (!own || !ours) return void faults.push(`${name} is not drawn`);
        if (!own.whole) faults.push(`${name} is not whole inside the wallet's frame (y ${y(own.top)} to ${y(own.bottom)} of its ${y(seen.inside.high)})`);
        if (!ours.whole) faults.push(`${name} is not whole inside what the window shows of that frame (y ${y(ours.top)} to ${y(ours.bottom)} of the window's ${high})`);
    });
    const where = `${ANSWERS.map(([, name], i) => (seen.shown[i] ? `${name} at y ${y(seen.shown[i].top)} to ${y(seen.shown[i].bottom)}` : `no ${name}`)).join(", ")} of the window's ${high}; the wallet's frame at y ${y(seen.framed?.y ?? -1)} to ${y((seen.framed?.y ?? 0) + (seen.framed?.height ?? 0))}`; // prettier-ignore
    if (faults.length) red(p.tag, `THE WALLET'S ANSWERS ARE NOT IN SIGHT WITH NOTHING SCROLLED: ${what}: ${faults.join("; ")} (${where})`);
    return where;
};
/** The person answers the wallet's page with its one button of that name. Answers what the page said. */
export const answerWallet = async (p, page, button, what) => {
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
    // NOTHING IS SCROLLED FOR A BUTTON OF THE WALLET'S: its page keeps its answers in sight (`answersInSight` holds
    // that where a window is small). A button that is not in the window all the same is the press's to say, in
    // red, as of any press: it is waited for only until Home's sheet shows the wallet's page.
    await until("the wallet's button is on and nothing covers it", async () => {
        if (await b.isDisabled()) return false;
        if (scope === page) return true;
        const box = await b.boundingBox();
        if (!box) return false;
        if (!inWindow(box, page.viewportSize())) return walletShown(page, frame);
        return page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [box.x + box.width / 2, box.y + box.height / 2]);
    });
    await press(p, page, scope, b, what);
    return says;
};

// HOME OFFERS TO BLOCK AN APP THAT ASKS AGAIN AT ONCE (less than two seconds after its request before was answered:
// Home's own small bar, over the top of the app's page). Where it is met it is kept to be said, and the person says
// "Not now": a press of theirs.
export const offers = [];
export const notNow = async (p, page, after) => {
    const bar = page.locator("#block-offer");
    if (!(await bar.isVisible().catch(() => false))) return 0;
    offers.push(`${p.view} ${after}: "${words(await bar.innerText())}"`);
    await press(p, page, page, '[data-do="block-no"]:visible', "Home's bar: Not now");
    await bar.waitFor({ state: "hidden", timeout: T });
    return 1;
};

// ------------------------------------------------------------------ a press that sends, and the wallet's pages it brings
/**
 * After a press that sends: the page says `done`. Every page of the wallet's that comes first (Home shows it over
 * ours) is answered with its one button, once each. What each of them said, in turn. `sight`: the first of them is
 * first held to have its answers in sight with nothing scrolled (`answersInSight`; named so in its line), and where
 * they stood is in the answer's `sight`.
 */
export const sends = async (p, x, done, approve = /^Approve /, sight = null) => {
    const asked = [], answered = new Set(); // prettier-ignore
    const got = await until(`the page says "${done}"`, async () => {
        const frame = walletAsk(x.page);
        if (frame) {
            const says = words(await frame.locator("body").innerText().catch(() => ""));
            if (says.includes(NOT_KNOWN)) return { unknown: `(${frame.url().slice(0, 120)}) says "${says.slice(0, 300)}"` };
            const key = `${frame.url()} ${says.slice(0, 240)}`;
            if (!answered.has(key) && (await frame.getByRole("button", { name: approve }).first().isVisible().catch(() => false))) {
                answered.add(key);
                if (sight && asked.sight === undefined) asked.sight = await answersInSight(p, x.page, sight);
                asked.push(await answerWallet(p, x.page, approve, "the wallet's page: its button"));
            }
        }
        return (await x.text("#toast")).includes(done);
    }, 120000);
    check(!got.unknown, `UNDER THE DOCK THE WALLET DOES NOT KNOW THE REQUEST: its page ${got.unknown}`);
    asked.offered = await notNow(p, x.page, `after "${done}"`);
    return asked;
};
/** The amount the wallet's page says it moves to the exchange, as atoms (walk-rules.mjs, `walletMoves`: from the person's balance in). */
export const moved = (said, name, places) => walletMoves(said, "in", name, places);
/**
 * Every transfer to the exchange that a page of the wallet's names, in the order the page says them: the token's
 * name and the amount as the page writes it. (One question for the several transfers of one action lists each of
 * them in a payment's own sentence.)
 */
export const movedAll = (said) => [...(said ?? "").matchAll(/Move ([\d.,]+) prod\.(\w+) from your balance to your account at @ex/g)].map((m) => [m[2], m[1]]);
/** The wallet's line over the several transfers of one question. */
export const together = (n) => `${n} transfers, together: all of them or none.`;
/** What a page of the wallet's said of several transfers, for a line of the walk: from its first transfer on. */
export const sentences = (said) => `"${(said ?? "").slice(Math.max(0, (said ?? "").indexOf("Move")), Math.max(0, (said ?? "").indexOf("Move")) + 330)}"`;
export const sentence = (said) => `"${(said ?? "").slice(Math.max(0, (said ?? "").indexOf("Move")), Math.max(0, (said ?? "").indexOf("Move")) + 110)}"`;
export const tally = (p, pushes) => `passkey asked: ${p.prompts().join(", ") || "nothing"}; transactions: ${p.pushes.length - pushes}`;
/** Home names who asks through whom, over the wallet's own page, which is a frame of Home's. */
export const namedByHome = async (page) => {
    const frame = await until("the wallet's own page", async () => walletAsk(page));
    const home = words(await page.locator("body").innerText());
    check(home.includes('@ex ("Exchange") wants to act through @tokens ("Wallet")'), `Home says "${home.slice(0, 200)}"`);
    check(frame.parentFrame() === page.mainFrame(), "the wallet's page is not a frame of Home's");
};

// ------------------------------------------------------------------ the exchange's page, wherever it is shown
/**
 * The exchange as one person has it: `scope` is the frame under Home's dock, or the tab at the app's own address.
 * Narrow (700 px and less) a section is behind its tab, which is pressed first.
 */
export const ex = (p, page, scope) => {
    const narrow = page.viewportSize().width <= 700;
    const x = {
        p, page, scope, narrow,
        press: (selector, what) => press(p, page, x.scope, selector, what, { scroll: true }),
        // (Typed only into a field that took the press and has the keys: press.mjs, `type`.)
        type: (selector, text, what) => type(p, page, x.scope, selector, text, what, { scroll: true }),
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
        // (Chosen only from a list that took the press: press.mjs, `choose`.)
        choose: (selector, value, what) => choose(p, page, x.scope, selector, value, what, { scroll: true }),
        toast: (text, ms = T) => until(`the page says "${text}"`, async () => (await x.text("#toast")).includes(text), ms),
        /**
         * A press that sends. (What the page said of the press before it has gone first: its words are not this one's.)
         * THE CONTROL IS ON FIRST, as for a person: one that is off takes no press, and the form's button is off, saying
         * so, while the page is asking what the order typed does.
         */
        send: async (selector, what, { scroll = true } = {}) => {
            await until("the page's last word has gone", async () => (await x.count("#toast")) === 0, 15000);
            await until(`${what} is on`, async () => !(await x.scope.locator(selector).first().isDisabled()), 20000);
            // (`scroll` false: the button is pressed where it stands, and a press that would need a scroll is red)
            return press(p, page, x.scope, selector, what, { scroll });
        },
        /**
         * A THING OF THE PAGE IS IN SIGHT WITH NOTHING SCROLLED: whole inside the page's own window and on top there
         * at its middle and at the middle of each of its four edges, and, under the dock, whole inside what the window
         * shows of the app's frame (at the same five points the window shows a frame: nothing of Home's over it).
         * Looked at once it has come to rest; never pressed and never scrolled to. ONE RED LINE where it is not so.
         * Answers where it stands, for the step's own line.
         */
        seen: async (selector, what) => {
            const loc = x.scope.locator(selector).first();
            const edges = (r) => [[r.x + r.width / 2, r.y + r.height / 2], [r.x + r.width / 2, r.y + 1], [r.x + r.width / 2, r.y + r.height - 1], [r.x + 1, r.y + r.height / 2], [r.x + r.width - 1, r.y + r.height / 2]]; // prettier-ignore
            const look = async () => {
                const own = await loc.evaluate((el) => {
                    const r = el.getBoundingClientRect();
                    const five = [[r.x + r.width / 2, r.y + r.height / 2], [r.x + r.width / 2, r.y + 1], [r.x + r.width / 2, r.y + r.height - 1], [r.x + 1, r.y + r.height / 2], [r.x + r.width - 1, r.y + r.height / 2]]; // prettier-ignore
                    const onTop = r.width > 0 && r.height > 0 && five.every(([px, py]) => { const at = document.elementFromPoint(px, py); return !!at && (at === el || el.contains(at)); }); // prettier-ignore
                    return { top: r.top, bottom: r.bottom, high: innerHeight, whole: r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight + 0.5 && r.right <= innerWidth + 0.5, onTop };
                }).catch(() => null); // prettier-ignore
                const box = await loc.boundingBox().catch(() => null);
                const framed = !!box && (x.scope === page || (await page.evaluate((points) => points.every(([px, py]) => document.elementFromPoint(px, py)?.tagName === "IFRAME"), edges(box)))); // prettier-ignore
                return { own, ours: box ? { top: box.y, bottom: box.y + box.height, whole: inWindow(box, page.viewportSize()), framed } : null };
            };
            // (at rest: two looks a drawn frame apart that say the same)
            let at = await look();
            for (const end = Date.now() + 3000; Date.now() < end; ) {
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const next = await look();
                const still = JSON.stringify(next) === JSON.stringify(at);
                at = next;
                if (still) break;
            }
            const y = (v) => Math.round(v), high = page.viewportSize().height, faults = []; // prettier-ignore
            if (!at.own || !at.ours) faults.push("it is not drawn");
            else {
                if (!at.own.whole) faults.push(`it is not whole inside the page's own window (y ${y(at.own.top)} to ${y(at.own.bottom)} of its ${y(at.own.high)})`);
                else if (!at.own.onTop) faults.push("something else of the page is drawn over it");
                if (!at.ours.whole) faults.push(`it is not whole inside the window (y ${y(at.ours.top)} to ${y(at.ours.bottom)} of the window's ${high})`);
                else if (!at.ours.framed) faults.push("the window does not show the app's frame there");
            }
            if (faults.length) red(p.tag, `NOT IN SIGHT WITH NOTHING SCROLLED: ${what}: ${faults.join("; ")}`);
            return at.ours ? `y ${y(at.ours.top)} to ${y(at.ours.bottom)} of the window's ${high}` : "not drawn";
        },
        /**
         * The page scrolled back up to its strip, where the strip's top is above the frame's (a long page that was
         * scrolled to a button further down): a person who wants the market's name scrolls up to it. Kept, and said
         * at the end with what else was reached by scrolling.
         */
        up: async (what) => {
            const strip = x.scope.locator("#strip").first();
            if (!(await strip.evaluate((el) => el.getBoundingClientRect().top < 0).catch(() => false))) return;
            scrolled.add(`${p.view}: ${what}`);
            await strip.scrollIntoViewIfNeeded().catch(() => {});
        },
        /** The market shown is `id` (the picker, where it is another). */
        shown: async () => Number(((await x.scope.locator("#detailtext").textContent().catch(() => "")) ?? "").match(/^market (\d+) /)?.[1] ?? 0),
        market: async (id) => {
            if ((await x.shown()) !== id) {
                await x.section("chart");
                await x.up("the market's name");
                await x.press("#pick", "the market's name");
                await x.press(`#picker [data-mk="${id}"]`, `the picker: market ${id}`);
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
        /**
         * The Balances rows AS THEY ARE DRAWN NOW, looked at and nothing pressed: token id, Available, and every cell's
         * words (the fourth: In wallet, where the table has no Margin column). `margin`: the Margin column's figure
         * (null: the table has none); `wallet`: the figure under "In wallet", whichever column that is.
         */
        rows: () =>
            x.scope.locator("#acct tr[data-token]").evaluateAll((rows) =>
                rows.map((row) => {
                    const cells = [...row.querySelectorAll("td")].map((c) => c.textContent.trim());
                    return { token: Number(row.getAttribute("data-token")), available: row.querySelector("[data-available]")?.textContent ?? "", margin: row.querySelector("[data-margin]")?.textContent.trim() ?? null, wallet: cells.at(-2) ?? "", cells };
                }),
            ),
        /** The Balances tab's rows (the tab is pressed where another is shown). */
        balances: async () => {
            await x.atab("balances");
            return x.rows();
        },
        /** The History tab AS IT IS DRAWN NOW, looked at and nothing pressed: its lines, its resting orders, its mark (walk-rules.mjs, `readHistory`). */
        history: () => x.scope.locator("#acct").evaluate(readHistory),
        available: async (token) => {
            const row = (await x.balances()).find((r) => r.token === token);
            return row ? atoms(row.available, PLACES.get(token) ?? PB) : null;
        },
    };
    return x;
};
