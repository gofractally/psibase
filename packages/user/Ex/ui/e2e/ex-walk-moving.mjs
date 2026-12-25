// THE MARGIN FORM ON A CHAIN WHILE THE MARKET MOVES AND THE PLUGIN'S ANSWERS COME LATE (the walk's own chain,
// chain.mjs; the exchange's page as the installed package has it, under Home's dock).
//
// WHAT IS SET UP, by the command line as the producer's account (which made the walk's two tokens): margin open on
// the network; a market of the run's own, 1,000,000 aurum against 2,000,000 argent (one aurum is 2 argent); and A
// BOT: an order of the producer's account to sell 5 aurum, post only, taken away and placed again once a second at
// one of two prices in turn (2.048 and 2.0608). THE BEST ASKING PRICE MOVES ONCE A SECOND, and a market order's
// worst price with it. Nothing of the bot's trades: the market's pool sells cheaper.
// ONE PERSON, a new account from the front page, moves 100 argent from the wallet to the Margin account of that
// market with the Transfer dialog, and buys at the market on margin, each order on a loan and each sent by a press
// on the form's button.
// EX_FORM=spot: THE SAME WALK AT THE SPOT FORM. The person pays the 100 argent in from the wallet (Balances, Deposit:
// the Transfer dialog, Wallet to Spot) and buys at the market from that balance, 8 aurum an order: nothing is
// borrowed. What is read and held is the same; the list is the spot form's (what is available, the average price,
// how far one order reaches or the room of that line, what is paid, the fee).
//
// THE ANSWERS COME LATE: every message of the client plugin to the exchange's page is handed to the page EX_LATE
// (300) ms after it arrived. (The walk's own doing, in the page's window: nothing of the page or of the plugin is
// changed.) The page learns of a new best asking price, asks how the new worst price reads (300 ms), then what the
// order would do (300 ms more): FOR 600 MS AFTER EVERY MOVE IT SHOWS, THE PAGE HAS ASKED AND HAS NOT BEEN ANSWERED,
// by construction.
// THE PRESSES fall at chosen instants after the page shows a move: at once, and 150, 360 and 510 ms after it
// (inside that time), and 800 ms after it (outside it). When each press fell is not taken from those figures: it is
// read from the frames (the frame that first showed the move, and the press's own time). A press is the pointer's,
// AT THE PLACE WHERE THE BUTTON STOOD, on, under the order's figures: a hand already on its way does not follow a
// button that jumps.
//
// READ AT EVERY FRAME THE BROWSER DRAWS (frames.mjs), AND HELD:
//   - while the order stands typed, the list of what it does is as it stood: every place, and every figure it had;
//   - until the press the button stands at one place and is not put off;
//   - every press reaches the button, sends ONE transaction, and the page says "Bought" and the amount typed;
//   - the worst price sent is the one the fold showed at the press.
// EX_BEFORE=1: A PAGE BEFORE THE MEND IS LOOKED AT, NOT HELD: the same walk, and what was seen is said (in how many
// frames the list was not as it stood, where the button stood, what each press reached and whether it sent).
//
//   ENGINE=chromium|webkit  [EX_FORM=spot]  [EX_LATE=<ms>]  [EX_BEFORE=1]  node ex-walk-moving.mjs
import fs from "node:fs";
import path from "node:path";
import { OUT, handOff, keeper, pushAsProducer } from "./chain-lib.mjs";
import { ENGINE, T, check, closeBrowser, counts, freeName, notes, person, red, reds, scrolled, signUp, step, until } from "./walk-lib.mjs";
import { PB, PQ, PLACES, SCALE, SETUP, addFromStore, answerWallet, ex, gold, namedByHome, offers, own, retval, sends, sent, silver, takeToken, tokens, traced } from "./ex-page.mjs"; // prettier-ignore
import { notAsItStood, reader, said, taken } from "./frames.mjs";

handOff();
fs.mkdirSync(path.join(OUT, "walk"), { recursive: true });
const LATE = Number(process.env.EX_LATE ?? 300), BEFORE = !!process.env.EX_BEFORE, SPOT = process.env.EX_FORM === "spot"; // prettier-ignore
/** The line of the list that says the order's own figure in the form walked: what the order borrows (Margin), what it pays (Spot). */
const FIGURE = SPOT ? "r-est" : "r-borrow";
/** How long after the page shows a move each press is aimed, ms. */
const PRESSES = [0, Math.round(LATE / 2), Math.round(LATE * 1.2), Math.round(LATE * 1.7), 2 * LATE + 200];
/** The aurum an order buys. Margin: the first that is sent uses up the 100 argent and borrows; each later one is all on the loan. (An order that was not sent bought nothing: the next is the first again.) Spot: five such orders are paid from the 100 argent. */
const AMOUNT = (bought) => (SPOT ? "8" : bought === 0 ? "60" : "30");
const PACE = 1000;

// ------------------------------------------------------------------ the chain, asked as the admin
const chain = async (query) => {
    const answered = await keeper({ cmd: "ask", service: "ex", target: "/graphql", method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
    const answer = JSON.parse(answered.text);
    check(answer.data && !answer.errors, `the exchange answered ${answered.status} ${answered.text.slice(0, 300)} to ${query.slice(0, 120)}`);
    return answer.data;
};
const config = async () => (await chain("{ public { config { open built marginOpen } } }")).public.config;
/** What `ex` holds for an account: its exchange balance. */
const spot = (who) => ({ trustee: "ex", beneficiary: who, kind: 16, tag: "0" });
/** A price of the exchange's grid (m x 2^x argent atoms an aurum atom), as the ratio an action takes and as a person reads it. */
const grid = (m, x) => ({ ratio: { quote: String(m * 2 ** x), base: "1" }, says: ((m * 2 ** x) / SCALE).toFixed(4) });
const ASKS = [grid(640, 5), grid(644, 5)];

/**
 * IN EVERY DOCUMENT OF THE PERSON'S WINDOW, before its own scripts. In the exchange's: the client plugin's messages
 * to the page are held back for as long as `__late.ms` says (0: not at all), and handed on in the order they came.
 * In Home's: each `take` the exchange asks its plugin for, with its arguments as the page gave them (an order's
 * market, side, amount and worst price: nothing else is read).
 */
const late = () => {
    const app = location.hostname.split(".")[0];
    if (app === "ex") {
        const L = (window.__late = { ms: 0, held: 0 });
        const handed = new WeakSet();
        window.addEventListener(
            "message",
            (e) => {
                if (!L.ms || handed.has(e) || e.data?.type !== "CLIENT_PLUGIN_MESSAGE") return;
                e.stopImmediatePropagation();
                L.held += 1;
                setTimeout(() => {
                    L.held -= 1;
                    const on = new MessageEvent("message", { data: e.data, origin: e.origin, source: e.source });
                    handed.add(on);
                    window.dispatchEvent(on);
                }, L.ms);
            },
            true,
        );
    }
    if (app === "home") {
        window.__takes = [];
        window.addEventListener("message", (e) => e.data?.type === "CLIENT_PLUGIN_REQUEST" && e.data.action === "call" && e.data.method === "take" && window.__takes.push(String(e.data.args).slice(0, 600)), true);
    }
};
/** The worst price in a `take`'s arguments, argent an aurum (the one ratio among them). */
const worstOf = (args) => {
    let found = null;
    const look = (v) => {
        if (Array.isArray(v)) return v.forEach(look);
        if (!v || typeof v !== "object") return;
        if (v.quote !== undefined && v.base !== undefined) found = Number(v.quote) / Number(v.base) / SCALE;
        else Object.values(v).forEach(look);
    };
    try {
        look(JSON.parse(args));
    } catch {
        return null;
    }
    return found;
};

const from = Date.now();
const people = [];
const bot = { on: false, n: 0, moves: [], failed: null, loop: null };
/** A red line: said, counted, and the walk goes on. (A page before the mend is looked at: nothing of it is held.) */
const hold = (p, ok, what) => void (ok || BEFORE || red(p.tag, what));
try {
    const kept = await tokens();
    const { base: GOLD, quote: SILVER } = kept;
    PLACES.set(GOLD, PB).set(SILVER, PQ);
    kept.runs += 1;
    fs.writeFileSync(SETUP, JSON.stringify(kept));
    const FEE = 2000 + 100 * kept.runs; // (the run's own market: a fee no other market of the pair has)
    console.log(`the moving-market walk: ${ENGINE}; the ${SPOT ? "SPOT" : "margin"} form; tokens ${GOLD} (aurum) and ${SILVER} (argent); run ${kept.runs} on this chain, its market at ${(FEE / 1e4).toFixed(2)}%; every answer to the page ${LATE} ms late; ${BEFORE ? "A PAGE BEFORE THE MEND: looked at, not held" : "held"}`);
    const p = await person("buyer", { width: 1280, height: 800, scheme: "light" });
    people.push(p);
    await p.context.addInitScript(late);

    // ---------------------------------------------------------------- set-up, by the command line
    let M = 0;
    await step(p, "set-up: margin is open on the network (the exchange's own action setOpen, signed with the producer's account's key)", async () => {
        let cfg = await config();
        if (cfg.open === 3) return "it was open already on this chain: nothing sent";
        const open = () => pushAsProducer([{ sender: "ex", service: "ex", method: "setOpen", data: { bits: 3 } }]);
        const first = await open().then(() => null, (e) => String(e.message)); // prettier-ignore
        if (first !== null) {
            // (An account pays for its own action with its own fuel, and `ex` was given none when the chain was made.)
            check(/insufficient resource balance/.test(first), `the chain refused ex.setOpen: ${first.slice(-400)}`);
            await pushAsProducer([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: own("prod"), to: { trustee: "vserver", beneficiary: "ex", kind: 31, tag: "0" }, amount: { value: String(100n * 10000n) }, memo: "", data: "", flags: 0, terms: 0 } }]);
            await open();
        }
        cfg = await until("the exchange says margin is open", async () => ((await config()).open === 3 ? config() : undefined), 20000);
        check(cfg.marginOpen === true, `the exchange says ${JSON.stringify(cfg)}`);
        return `ex.setOpen(bits 3) was taken${first === null ? "" : ", after the producer's account sent ex 100 psi of fuel"}`;
    });
    await step(p, `set-up: the run's market, made by the producer's account: 1,000,000 aurum against 2,000,000 argent, fee ${(FEE / 1e4).toFixed(2)}%; and 100 aurum more in its exchange balance for the bot's order`, async () => {
        const paid = (token, amount) => [{ sender: "prod", service: "ex", method: "open", data: { token } }, sent(token, own("prod"), spot("prod"), amount)];
        const answered = await traced([...paid(GOLD, gold("1000100")), ...paid(SILVER, silver("2000000")), { sender: "prod", service: "ex", method: "createMarket", data: { base: GOLD, quote: SILVER, baseAmount: String(gold("1000000")), quoteAmount: String(silver("2000000")), feePpm: FEE, baseName: "AURUM", quoteName: "ARGENT" } }]);
        M = Number(retval(answered, "ex", "createMarket"));
        check(M > 0, `createMarket answered no market: ${answered.slice(0, 300)}`);
        return `market ${M}`;
    });

    // ---------------------------------------------------------------- the bot: the best asking price, once a second
    // ONE TRANSACTION A SECOND, each one whole in itself: every order of the producer's account in the run's market is
    // cancelled and one is placed at the next of the two prices. A transaction is sent every second whether or not
    // the one before it has been answered (the command line waits for the block that takes it): what a transaction
    // leaves does not depend on which were taken before it. (Each order is one atom larger than the last: no two
    // transactions are the same bytes.)
    const cancelAll = () => ({ sender: "prod", service: "ex", method: "cancelAll", data: { market: M } });
    const run = async () => {
        const flying = new Set();
        while (bot.on) {
            const began = Date.now(), price = ASKS[bot.n % ASKS.length], amount = gold("5") + BigInt(bot.n), first = bot.n === 0; // prettier-ignore
            bot.n += 1;
            // (the first has nothing to cancel, which the exchange refuses to do: it is the order alone, and is waited for)
            const push = pushAsProducer([...(first ? [] : [cancelAll()]), { sender: "prod", service: "ex", method: "placeLimit", data: { order: { market: M, mode: 0, side: 1, amount: String(amount), limit: price.ratio, kind: 1 } } }]).then(
                () => void bot.moves.push({ at: Date.now(), took: Date.now() - began, price: price.says }),
                (e) => {
                    bot.failed ??= String(e?.message ?? e).slice(0, 400);
                    bot.on = false;
                },
            );
            flying.add(push);
            void push.finally(() => flying.delete(push));
            if (first) await push;
            // (the bot's pace: what the walk is about, not what it rests on)
            await new Promise((next) => setTimeout(next, PACE));
        }
        await Promise.all(flying);
    };

    // ---------------------------------------------------------------- the person
    const name = freeName("buy");
    await step(p, `a new account from the network's front page: ${name}`, async () => {
        await signUp(p, name);
        p.name = name;
    });
    await step(p, "set-up: the producer's account sends the person 1,000 argent (command line), and the person takes it in the wallet", async () => {
        await pushAsProducer([sent(SILVER, own("prod"), own(p.name), silver("1000"))]);
        await takeToken(p, SILVER);
    });
    let x;
    await step(p, `set-up: the person adds the exchange in Home's store, opens the run's market under the dock${SPOT ? "" : " and goes to Margin"}`, async () => {
        x = ex(p, p.page, await addFromStore(p));
        await x.market(M);
        await x.section("order");
        if (!SPOT) {
            await x.press("#form #modes button:nth-child(2)", "the form: Margin");
            await until("the margin form", async () => (await x.scope.locator("#form").getAttribute("data-mode")) === "margin");
        }
        check(SPOT === ((await x.scope.locator("#form").getAttribute("data-mode")) !== "margin"), `the form shown is not the ${SPOT ? "spot" : "margin"} form`);
        await until("the form knows the person", async () => !["", "Sign in"].includes(await x.text("#go")), 30000);
        return `market ${M}; the button says "${await x.text("#go")}"`;
    });
    await step(p, `set-up: the person moves 100 argent from the wallet to ${SPOT ? "the exchange (Balances, Deposit)" : "Margin"} with the Transfer dialog`, async () => {
        if (SPOT) {
            await x.atab("balances");
            await until("the balances", async () => (await x.count("#firstdeposit")) + (await x.count("#acct tr[data-token]")) > 0);
            if (await x.count(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`)) await x.press(`#acct tr[data-token="${SILVER}"] [data-fund="deposit"]`, "Balances: Deposit on argent");
            else await x.press("#firstdeposit", "Balances: Deposit");
        } else await x.press("#form #mmove", "the form: Transfer");
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        await until("the dialog's places", async () => !!(await x.scope.locator("#dlg #mv").getAttribute("data-from")));
        const places = [await x.scope.locator("#dlg #mv").getAttribute("data-from"), await x.scope.locator("#dlg #mv").getAttribute("data-to")].join(" to ");
        check(places === (SPOT ? "WALLET to SPOT" : "WALLET to MARGIN"), `the dialog is from ${places}`);
        // (Margin: the dialog has the market's two tokens to choose from. Spot: it is of the token it was opened for, the one the market shown is priced in, named as the market names it.)
        if (SPOT) check((await x.text("#mv-unit")) === (await x.names())[1], `the dialog is of "${await x.text("#mv-unit")}", not of the token the market is priced in ("${(await x.names())[1]}")`);
        else if ((await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v")) !== String(SILVER)) await x.press(`#mv-token [data-v="${SILVER}"]`, "the dialog: argent");
        await until("the dialog's line of the wallet", async () => (await x.count("#mv-read")) + (await x.count("#mv-avail")) > 0);
        if (await x.count("#mv-read")) {
            await x.press("#mv-read", "the dialog: Show");
            await namedByHome(p.page);
            await answerWallet(p, p.page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
            await until("the dialog says what is in the wallet", async () => (await x.count("#mv-avail")) > 0, 30000);
        }
        await x.type("#mv-amt", "100", "the dialog: the amount");
        await x.send("#dlg #ok", "the dialog: Transfer");
        const asked = await sends(p, x, "Transferred");
        await until("the dialog has gone", async () => (await x.count("#dlg")) === 0, 15000);
        if (SPOT) {
            await until("100 argent available at the exchange", async () => (await x.available(SILVER)) === silver("100"), 30000);
            return `the wallet asked ${asked.length} time${asked.length === 1 ? "" : "s"}; Balances: 100 argent available`;
        }
        await until("the form's head has the 100 argent", async () => /(^|\D)100(\D|$)/.test(await x.text("#mcoll")), 30000);
        return `the wallet asked ${asked.length} time${asked.length === 1 ? "" : "s"}; the head: "${await x.text("#mcoll")}"`;
    });

    // ---------------------------------------------------------------- the presses
    const rounds = [];
    await step(p, `the person buys at the market ${SPOT ? "at the spot form" : "on margin"}, ${PRESSES.length} orders, while the best asking price moves once a second and every answer to the page comes ${LATE} ms late`, async () => {
        await x.section("order");
        if ((await x.scope.locator(".types button:nth-child(2)").getAttribute("aria-pressed")) !== "true") await x.press(".types button:nth-child(2)", "the form: Market");
        await x.advanced();
        await x.scope.locator("#worst").waitFor({ timeout: T });
        await x.scope.evaluate(reader);
        await x.scope.evaluate((ms) => void (window.__late.ms = ms), LATE);
        bot.on = true;
        bot.loop = run();
        await until("the bot's first order is in the book the page shows", async () => bot.failed !== null || (await x.count("#asks > *")) > 0, 30000);
        check(bot.failed === null, `the bot's order was refused: ${bot.failed}`);
        const inside = 2 * LATE, drawn = []; // prettier-ignore
        let bought = 0;
        for (const after of PRESSES) {
            const amount = AMOUNT(bought);
            await until("the page's last word has gone", async () => (await x.count("#toast")) === 0, 15000);
            if ((await x.value("#amount")) !== amount) await x.type("#amount", amount, "the form: the amount");
            // THE BUTTON ON, UNDER THE ORDER'S FIGURES (the loan it takes among them; at the spot form what it pays): where it stands then is where the press goes.
            await x.scope.waitForFunction(([figure]) => { const go = document.querySelector("#go"), line = document.getElementById(figure); return !!go && !go.disabled && /^Buy /.test(go.textContent) && !!line && !/—\s*$/.test(line.textContent); }, [FIGURE], { polling: "raf", timeout: 30000 }); // prettier-ignore
            // (the button's word may have been read between two frames, and the reader reads at a frame: two frames are let go by before it is asked)
            await x.scope.evaluate(() => new Promise((next) => requestAnimationFrame(() => requestAnimationFrame(next))));
            const typing = (await taken(x.scope)).frames;
            drawn.push(...typing.map((f) => [f.t, f.ask]));
            const rest = typing.filter((f) => !f.off && /^Buy /.test(f.says ?? "") && f.lines.some(([id, text]) => id === FIGURE && !/—$/.test(text))).at(-1);
            check(rest, "no frame was read with the button on under the order's figures");
            const places = rest.lines.map(([id]) => id), figured = rest.lines.filter(([, text]) => !/—$/.test(text)).map(([id]) => id); // prettier-ignore
            const under = await (await x.scope.frameElement()).boundingBox();
            const at = { x: under.x + rest.left + rest.wide / 2, y: under.y + rest.top + rest.high / 2 };
            const pushes = p.pushes.length;
            await p.page.evaluate(() => void (window.__takes.length = 0));
            // THE NEXT MOVE THE PAGE SHOWS, and so long after it: the press.
            await x.scope.evaluate(([was, after]) => new Promise((done) => { const ask = () => (document.querySelector("#asks > :last-child")?.textContent ?? "").replace(/\s+/g, " ").trim(); const look = () => (ask() !== was ? setTimeout(done, after) : requestAnimationFrame(look)); look(); }), [rest.ask, after]); // prettier-ignore
            await p.page.mouse.click(at.x, at.y);
            await x.scope.waitForFunction(() => /^Bought /.test(document.querySelector("#toast")?.textContent ?? ""), null, { polling: "raf", timeout: 8000 }).catch(() => null);
            const now = await taken(x.scope), press = now.presses[0] ?? null, takes = await p.page.evaluate(() => window.__takes.splice(0)); // prettier-ignore
            drawn.push(...now.frames.map((f) => [f.t, f.ask]));
            // (when the page last showed a move before the press: the frame that first read another best asking price)
            let shown = null, was = rest.ask; // prettier-ignore
            for (const f of now.frames) {
                if (press && f.t > press.t) break;
                if (f.ask !== was) [shown, was] = [f.t, f.ask];
            }
            const delta = press && shown !== null ? Math.round(press.t - shown) : null;
            const typed = now.frames.filter((f) => f.amount === rest.amount), gone = notAsItStood(typed, places, figured), before = now.frames.filter((f) => press && f.t <= press.t); // prettier-ignore
            const tops = [...new Set(before.map((f) => f.top))], offs = before.filter((f) => f.off), toast = now.frames.map((f) => f.toast).filter(Boolean).at(-1) ?? null, sentWorst = takes.length === 1 ? worstOf(takes[0]) : null; // prettier-ignore
            const r = {
                after, amount, delta, inside: delta !== null && delta < inside, reached: press ? press.reached : "nothing (no press was seen in the page)", onButton: !!press?.onButton, off: press?.off ?? null,
                gone: gone.reduce((n, f) => n + f.n, 0), goneSays: gone[0] ? said(gone[0]) : "", read: typed.reduce((n, f) => n + f.n, 0), tops, rest: rest.top, offs: offs.reduce((n, f) => n + f.n, 0),
                pushed: p.pushes.length - pushes, toast, fold: press?.worst ?? null, ask: press?.ask ?? null, sentWorst, waiting: press?.late ?? null,
            }; // prettier-ignore
            rounds.push(r);
            if (r.pushed === 1) bought += 1;
            // (each press as it was, said at once: a walk that ends early has said what it saw)
            console.log(`     press ${rounds.length}: aimed ${after} ms after a move the page shows, fell ${delta === null ? "with no move shown before it" : `${delta} ms after one`}; ${amount} aurum; it reached ${r.reached}${r.off ? " (off)" : ""}; the list not as it stood in ${r.gone} of ${r.read} frames${r.gone ? ` ("${r.goneSays}")` : ""}; the button's top edge until the press: ${tops.join(" / ")}${r.offs ? `, off in ${r.offs} frames` : ""}; transactions: ${r.pushed}; the page said "${toast ?? ""}"; the fold showed ${r.fold}, sent ${sentWorst ?? "nothing"}`);
            const when = `the press ${delta === null ? "(no move was shown before it)" : `${delta} ms after the page showed a move`}`;
            hold(p, r.onButton && r.off === false, `${when.toUpperCase()} DID NOT REACH THE BUTTON, ON: it reached ${r.reached}${r.off ? ", which was off" : ""}; the button stood at ${rest.top} with the order's figures over it, and at the press at ${press?.top ?? "?"} saying "${press?.says ?? ""}" under "${press ? said(press) : ""}"`);
            hold(p, r.gone === 0, `WHILE ${amount} aurum STOOD TYPED THE LIST WAS NOT AS IT STOOD, in ${r.gone} of ${r.read} frames (${when}): it said "${r.goneSays}"; it had said "${said(rest)}"`);
            hold(p, tops.length === 1 && r.offs === 0, `UNTIL THE PRESS THE BUTTON DID NOT STAND ON AT ONE PLACE (${when}): its top edge was at ${tops.join(", ")}; off in ${r.offs} frames`);
            hold(p, r.pushed === 1 && (toast ?? "").startsWith(`Bought ${amount} `), `THE PRESS SENT ${r.pushed} TRANSACTIONS AND THE PAGE SAID "${toast ?? ""}" (${when}): one order of ${amount} aurum is what was pressed for`);
            hold(p, takes.length === 1 && sentWorst !== null && r.fold !== null && Math.abs(sentWorst / Number(r.fold.replaceAll(",", "")) - 1) < 1e-6, `THE WORST PRICE SENT IS NOT THE ONE THE FOLD SHOWED AT THE PRESS (${when}): the fold showed ${r.fold}; sent: ${sentWorst} (${takes.join(" | ").slice(0, 300)})`);
            // (an order that was not sent stays typed: cleared by the walk, for the next)
            if ((await x.value("#amount")) !== "" && r.pushed === 0) await x.scope.locator("#amount").fill("");
            else await until("the form is clear after the order", async () => (await x.value("#amount")) === "", 15000).catch(() => {});
        }
        bot.on = false;
        await bot.loop;
        await x.scope.evaluate(() => void (window.__late.ms = 0));
        await pushAsProducer([cancelAll()]).catch(() => {});
        check(bot.failed === null, `the bot's order was refused: ${bot.failed}`);
        // (the premises: the market moved at the bot's pace, and presses fell inside the time and outside it)
        const gaps = bot.moves.slice(1).map((m, i) => m.at - bot.moves[i].at).sort((a, b) => a - b), within = rounds.filter((r) => r.inside).length, outside = rounds.filter((r) => r.delta !== null && !r.inside).length; // prettier-ignore
        check(bot.moves.length >= PRESSES.length, `the bot moved the best asking price ${bot.moves.length} times only`);
        // (the moves AS THE PAGE SHOWED THEM: each frame that first read another best asking price than the one before it)
        const moves = drawn.filter(([, ask], i) => i > 0 && ask !== drawn[i - 1][1]).map(([t]) => t), paces = moves.slice(1).map((t, i) => Math.round(t - moves[i])).sort((a, b) => a - b), pace = paces[Math.floor(paces.length / 2)] ?? null; // prettier-ignore
        check(pace !== null && pace >= 600 && pace <= 1500, `the walk's premise: the best asking price the page shows moves about once a second: it moved ${moves.length} times, the middle gap ${pace} ms (the gaps: ${paces.join(", ")})`);
        check(within >= 3 && outside >= 1, `NOT COVERED: ${within} presses fell within ${inside} ms of a move the page showed and ${outside} after it (aimed: ${PRESSES.join(", ")} ms; fell: ${rounds.map((r) => r.delta).join(", ")} ms)`);
        const each = rounds.map((r) => `${r.delta} ms after a move (${r.inside ? "INSIDE" : "outside"} the ${inside} ms; ${r.waiting} answer${r.waiting === 1 ? "" : "s"} held back at that instant): ${r.amount} aurum; the press reached ${r.reached}${r.off ? " (off)" : ""}; list not as it stood in ${r.gone} of ${r.read} frames${r.gone ? ` ("${r.goneSays}")` : ""}; the button's top edge until the press: ${r.tops.join(" / ")}${r.offs ? `, off in ${r.offs} frames` : ""}; transactions: ${r.pushed}; the page: "${r.toast ?? ""}"; the fold showed ${r.fold} (best asking price in the book: "${r.ask}"), sent ${r.sentWorst ?? "nothing"}`); // prettier-ignore
        return `the page showed the best asking price move ${moves.length} times (between ${ASKS.map((a) => a.says).join(" and ")}; the middle gap ${pace} ms, the shortest ${paces[0]} ms, the longest ${paces.at(-1)} ms; the bot's ${bot.moves.length} transactions were answered ${gaps[Math.floor(gaps.length / 2)] ?? "?"} ms apart in the middle, each ${Math.round(bot.moves.reduce((n, m) => n + m.took, 0) / Math.max(1, bot.moves.length))} ms after it was sent on average); ${each.map((line, i) => `PRESS ${i + 1}, ${line}`).join(" ## ")}`;
    });
    if (BEFORE) {
        const sentOf = (list) => `${list.filter((r) => r.pushed === 1).length} of ${list.length}`;
        console.log(`seen A PAGE BEFORE THE MEND, ${ENGINE}: presses that sent an order: ${sentOf(rounds.filter((r) => r.inside))} of those within ${2 * LATE} ms of a move, ${sentOf(rounds.filter((r) => !r.inside))} of the others; the list was not as it stood in ${rounds.reduce((n, r) => n + r.gone, 0)} of ${rounds.reduce((n, r) => n + r.read, 0)} frames read with an order typed; the button's top edge: ${[...new Set(rounds.flatMap((r) => r.tops))].join(", ")}`);
    }
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    bot.on = false;
    await bot.loop?.catch(() => {});
    for (const p of people) if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    await closeBrowser();
    const refused = (await keeper({ cmd: "refused" }).catch(() => ({ refused: [] }))).refused ?? [];
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    for (const n of notes) console.log(`note ${n}`);
    if (offers.length) console.log(`note Home offered to block the exchange for asking again at once, ${offers.length} time${offers.length > 1 ? "s" : ""}, answered Not now: ${offers.join("; ")}`);
    if (scrolled.size) console.log(`note reached by scrolling the page, as a long page is: ${[...scrolled].join("; ")}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`ex ${SPOT ? "spot" : "margin"} moving walk ${ENGINE}${BEFORE ? " (a page before the mend: looked at, not held)" : ""}: ${counts.ok} passed, ${counts.fail + (reds.length ? 1 : 0)} failed (${reds.length} red), ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
