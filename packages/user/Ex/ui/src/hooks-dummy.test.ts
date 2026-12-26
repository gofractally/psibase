// The dummy hooks answer the page as the plugin will: these tests hold the
// answers the views are built on. Every one goes through the contract
// (src/hooks.ts) and nothing else.
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Balance, Entry, Live, Order, OrderInput, PoolPoint, Quote, Ratio, Stop } from "./hooks";
import { type Dummy, type DummyOptions, HELD_WORDS, TAPE_KEPT, UNREAD_WORDS, makeDummy, pace } from "./hooks-dummy";
import { HistoryPages, first, rowsOf } from "./lib/history";
import { enter } from "./lib/pool";
import { readRows } from "./lib/rows";
import { gridRatio, minimumBase, parsePrice, quoteCeil, restsAt } from "./lib/price";

let made: Dummy[] = [];
const dummy = (options: DummyOptions = {}) => {
    const d = makeDummy({ frozen: true, ...options });
    made.push(d);
    return d;
};
afterEach(() => {
    for (const d of made) d.stop();
    made = [];
});
const now = <T,>(live: Live<T>) => first(live);

describe("the mock-up's margin account", () => {
    it("a refusal offers no amount that would fail, as the plugin answers it: a most under the smallest order is not said and that smallest order is; a most whose loan is under the least loan is not said either, and then no smallest order; a loan under the least loan is refused as one", async () => {
        const order = (amount: bigint, at = "60000"): OrderInput => ({ market: 1, mode: "MARGIN", side: "BUY", amount, limit: price(at, "BUY"), kind: "STANDARD", expires: null, auto: false });
        // ("waiting": the account can borrow 60 USD more, less than the smallest order at that price)
        const waiting = await now(dummy({ margin: "waiting" }).quote(order(1_000_000n), null));
        expect([waiting.refusal!.kind, waiting.refusal!.most, waiting.refusal!.most_borrow, waiting.refusal!.least_order, waiting.minimum > 0n, waiting.refusal!.more! > 0n]).toEqual(["UNDER_OPENING", null, null, waiting.minimum, true, true]);
        // ("small": 20 USD where the least loan is 100 USD. A market purchase: nothing passes, and it is the loan that
        // refuses the smallest order, so no smallest order is said; one small enough for the collateral is too small a loan)
        const d = dummy({ margin: "small" }), small = await now(d.quote(order(1_000_000n, "70000"), 0n)); // prettier-ignore
        expect([small.refusal!.kind, small.refusal!.most, small.refusal!.most_borrow, small.refusal!.least_order, small.refusal!.more! > 0n]).toEqual(["UNDER_OPENING", null, null, null, true]);
        const least = (await now(d.margin_market(1)))!.quote!.min_borrow;
        const loan = await now(d.quote(order(100_000n, "70000"), 0n));
        // (a waiting order uses only what is free: there the smallest order is too large, and is said)
        const rests = await now(d.quote(order(1_000_000n), null));
        expect([rests.refusal!.kind, rests.refusal!.most, rests.refusal!.least_order, rests.minimum > 0n]).toEqual(["COLLATERAL_IN_USE", null, rests.minimum, true]);
        expect([loan.refusal!.kind, loan.refusal!.least, loan.refusal!.token, least]).toEqual(["BORROW_TOO_SMALL", least, 2, 1_000_000n]);
        // ("long": an amount passes: it is offered, with what it borrows, and no smallest order)
        const long = await now(dummy({ margin: "long" }).quote(order(2_000_000_000n), null));
        expect([long.refusal!.kind, long.refusal!.most! >= long.minimum, long.refusal!.most_borrow! > 0n, long.refusal!.least_order]).toEqual(["UNDER_OPENING", true, true, null]);
    });

    it("the sample's most of an order is an amount whose order would be accepted, with no reason; or nought, with the exchange's own reason: what it refuses the smallest order for where the account does not carry even that one, what it refuses the most's own order for where its loan is under the least loan; never that the amount is too small", async () => {
        const most = (d: Dummy, taking: boolean, at = "60000") => now(d.order_most!(1, "BUY", price(at, "BUY"), taking));
        const order = (amount: bigint, taking: boolean, at = "60000"): [OrderInput, bigint | null] => [{ market: 1, mode: "MARGIN", side: "BUY", amount, limit: price(at, "BUY"), kind: "STANDARD", expires: null, auto: false }, taking ? 0n : null];
        expect([await most(dummy({ margin: "waiting" }), false), await most(dummy({ margin: "small" }), false), await most(dummy({ margin: "small" }), true, "70000")]).toEqual([{ most: 0n, refused: "under the opening margin" }, { most: 0n, refused: "collateral in use" }, { most: 0n, refused: "borrow too small" }]);
        for (const taking of [false, true]) {
            const d = dummy({ margin: "long" }), max = await most(d, taking, taking ? "70000" : "60000");
            expect([taking, max.most > 0n, max.refused, (await now(d.quote(...order(max.most, taking, taking ? "70000" : "60000")))).refused]).toEqual([taking, true, null, null]);
        }
        // (nobody signed in: nought, and nothing is said of an account there is none of)
        expect(await most(dummy({ margin: "long", show: "signedout" }), false)).toEqual({ most: 0n, refused: null });
    });

    it("a move into margin and back to the exchange balance each leave the history line the plugin leaves, a MOVE that says where to; out to the wallet leaves two, the move to the exchange balance and the withdrawal", async () => {
        const d = dummy({ margin: "empty" });
        expect([(await d.to_margin(1, 2, 5_000n)).state, (await d.to_spot(1, 2, 3_000n)).state, (await d.withdraw_margin(1, 2, 1_000n)).state]).toEqual(["APPLIED", "APPLIED", "APPLIED"]);
        const rows = rowsOf(await now(d.history(null, ["MOVE", "WITHDRAW"], null, 4, null)));
        expect(rows.map((e) => [e.what, e.to, e.mode, e.market, e.token, e.amount, e.incoming])).toEqual([
            ["WITHDRAW", null, null, null, 2, 1_000n, false],
            ["MOVE", "SPOT", "MARGIN", 1, 2, 1_000n, false],
            ["MOVE", "SPOT", "MARGIN", 1, 2, 3_000n, false],
            ["MOVE", "MARGIN", "MARGIN", 1, 2, 5_000n, true],
        ]);
    });

    it("the order a node says its answers in (`answers: \"late\"`): at a press the account is said again as it stands, the receipt comes while it is still said so, and what the press changed is said after the receipt; where nothing is asked for, what the press changed is said before its receipt and nothing is said at the press. EVERY ANSWER IS STAMPED AND THE RECEIPT NAMES ITS BLOCK: no answer stamped before it says what the press changed, and the first stamped with it does; `receipt: \"noblock\"`: the receipt names none", async () => {
        const play = async (options: DummyOptions) => {
            const d = dummy({ margin: "long", ...options }), said: [bigint, number | undefined][] = []; // prettier-ignore
            const stop = d.positions(1)((list, stamp) => void said.push([readRows(list)[0].held.base, stamp?.block]));
            const sent = d.take(1, "SELL", 1_000_000n, price("1", "SELL"), 0n, "MARGIN");
            const atPress = said.length;
            const receipt = await sent;
            const atReceipt = said.length;
            await vi.waitFor(() => expect(said.at(-1)![0]).not.toBe(said[0][0]));
            stop();
            return { receipt, held: said[0][0], began: said[0][1]!, said, atPress, atReceipt };
        };
        const late = await play({ answers: "late" });
        // (at the press: the same account again, under the same block; the receipt names the next block; then the account after)
        expect([late.receipt.state, late.receipt.block, late.atPress, late.atReceipt]).toEqual(["APPLIED", late.began + 1, 2, 2]);
        expect(late.said.slice(0, 2)).toEqual([[late.held, late.began], [late.held, late.began]]);
        expect([late.said.length, late.said[2][0] < late.held, late.said[2][1]]).toEqual([3, true, late.receipt.block]);
        const plain = await play({});
        expect([plain.receipt.state, plain.receipt.block, plain.atPress, plain.atReceipt, plain.said.length]).toEqual(["APPLIED", plain.began + 1, 1, 2, 2]);
        expect([plain.said[1][0] < plain.held, plain.said[1][1]]).toEqual([true, plain.receipt.block]);
        // (the two say the same account in the end)
        expect(late.said[2][0]).toBe(plain.said[1][0]);
        // A HOST THAT NAMES NO BLOCK: the receipt has none; the answers are stamped all the same
        const none = await play({ receipt: "noblock" });
        expect([none.receipt.state, "block" in none.receipt, none.said[1][1]]).toEqual(["APPLIED", false, none.began + 1]);
        // (a refusal names none either)
        const refused = await dummy({ margin: "long" }).take(1, "SELL", 0n, price("1", "SELL"), 0n, "MARGIN");
        expect([refused.state, "block" in refused]).toEqual(["REFUSED", false]);
    });

    /** A sale out of the play's margin account, with what the account's query and one a trade does not move (`exit`) are answered from before the press on: the base token held and the block; how often. */
    const selling = (options: DummyOptions) => {
        const d = dummy({ margin: "long", ...options }), said: [bigint, number | undefined][] = [], unmoved = { said: 0 }; // prettier-ignore
        const stops = [d.positions(1)((list, stamp) => void said.push([readRows(list)[0].held.base, stamp?.block])), d.exit!(1)(() => void unmoved.said++)];
        return { d, said, unmoved, sell: (amount: bigint) => d.take(1, "SELL", amount, price("1", "SELL"), 0n, "MARGIN"), stop: () => stops.forEach((stop) => stop()), quiet: () => new Promise((done) => setTimeout(done, 60)) };
    };

    it("another's transaction before the press in its block (`answers: \"busy\"`): nothing is said at the press; under the block the receipt names the account is FIRST said as it stood before the press, the receipt comes while it is still said so, and what the press changed is said after it under the same block; a refused press leaves the block all the same, and its receipt names none", async () => {
        const at = selling({ answers: "busy" });
        const sent = at.sell(1_000_000n), atPress = at.said.length; // prettier-ignore
        const receipt = await sent, atReceipt = at.said.length; // prettier-ignore
        await vi.waitFor(() => expect(at.said.length).toBe(3));
        const [held, began] = at.said[0] as [bigint, number];
        expect([receipt.state, receipt.block, atPress, atReceipt]).toEqual(["APPLIED", began + 1, 1, 2]);
        expect([at.said[1], at.said[2][0] < held, at.said[2][1]]).toEqual([[held, began + 1], true, began + 1]);
        await at.quiet();
        expect(at.said.length).toBe(3);
        const left = at.said[2][0], refused = await at.sell(0n); // prettier-ignore
        await vi.waitFor(() => expect(at.said.length).toBe(5));
        expect([refused.state, "block" in refused, at.said.slice(3)]).toEqual(["REFUSED", false, [[left, began + 2], [left, began + 2]]]);
        at.stop();
    });

    it("the block that follows a press (`next`): after an applied press, once what it changed has been said, every open query is answered again as it stands under the next number, one a trade does not move too; after a refused press none is played; where none is asked for none comes; where the source is not live the block comes and nothing is said", async () => {
        // (the mock's own order: what the press changed before its receipt, then the block that follows)
        let at = selling({ next: 0 });
        let receipt = await at.sell(1_000_000n);
        await at.quiet();
        const [held, began] = at.said[0] as [bigint, number];
        expect([receipt.block, at.said.length, at.said[1][0] < held, at.said.slice(1).map((answer) => answer[1]), at.said[2][0], at.unmoved.said]).toEqual([began + 1, 3, true, [began + 1, began + 2], at.said[1][0], 2]);
        // (a refused press: the account again, under the block it stood at, and no block after it)
        await at.sell(0n);
        await at.quiet();
        expect([at.said.length, at.said[3], at.unmoved.said]).toEqual([4, [at.said[2][0], began + 2], 2]);
        at.stop();
        // (a node's orders: the block that follows comes after what the press changed)
        for (const answers of ["late", "busy"] as const) {
            at = selling({ next: 0, answers });
            receipt = await at.sell(1_000_000n);
            await at.quiet();
            const blocks = at.said.map((answer) => answer[1]), last = at.said.at(-1)!, changed = at.said.at(-2)!; // prettier-ignore
            expect([answers, receipt.block, blocks.slice(-3), changed[0] < held, last[0], at.said.slice(0, -2).every((answer) => answer[0] === held)]).toEqual([answers, began + 1, [answers === "late" ? began : began + 1, began + 1, began + 2], true, changed[0], true]);
            at.stop();
        }
        // NONE ASKED FOR: what the press changed, and nothing after it
        at = selling({});
        await at.sell(1_000_000n);
        await at.quiet();
        expect([at.said.length, at.said[1][1], at.unmoved.said]).toEqual([2, began + 1, 1]);
        at.stop();
        // NOT LIVE (`show: "busy"`): the person's own press is read, the block after it is not said; a query opened then says the chain has gone on
        const d = dummy({ show: "busy", next: 0 }), stamps: [number, boolean][] = []; // prettier-ignore
        const stop = d.stamp((stamp) => void stamps.push([stamp.block, stamp.live]));
        const bought = await d.take(1, "BUY", 100_000n, price("70000", "BUY"), 0n, "SPOT");
        await new Promise((done) => setTimeout(done, 60));
        const first = stamps[0][0];
        expect([bought.state, stamps, (await now(d.stamp)).block]).toEqual(["APPLIED", [[first, false], [first + 1, false]], first + 2]);
        stop();
    });

    it("a move of more than its account holds is refused with the most the move can move: the one figure its quote says as the most, as the plugin's does", async () => {
        const d = dummy({ margin: "long" });
        // (out of an account whose loan most of its funds carry: of the 0.1 held, a part can leave)
        const out = (await now(d.margin_move(1, 3, 10_000_000_000n, "MARGIN", "SPOT")))!;
        expect([out.refusal?.kind, out.most !== null && out.most > 0n && out.most < 10_000_000n, out.refusal?.most]).toEqual(["INSUFFICIENT", true, out.most]);
        // (into it from the exchange balance: all of that balance can come, and that is the most)
        const into = (await now(d.margin_move(1, 2, 10n ** 15n, "SPOT", "MARGIN")))!;
        expect([into.refusal?.kind, into.refusal?.most, into.most]).toEqual(["INSUFFICIENT", into.most, readRows(await now(d.balances([2])))[0].spot]);
        // (the same amount from the wallet: it is taken to arrive, as the plugin takes it; it pays the whole loan, and the
        // most is the wallet's to say)
        const owed = readRows(await now(d.positions(1)))[0].owes!;
        const arrives = (await now(d.margin_move(1, 2, 10n ** 15n, "WALLET", "MARGIN")))!;
        expect([owed.token, arrives.refused, arrives.refusal, arrives.most, arrives.repays, arrives.owes_after]).toEqual([2, null, null, null, owed.amount, 0n]);
        // (two places that are no move of a margin account)
        for (const [from, to] of [["WALLET", "SPOT"], ["SPOT", "WALLET"], ["MARGIN", "MARGIN"]] as const) expect((await now(d.margin_move(1, 2, 1n, from, to)))!.refused).toBe("bad target");
    });

    it("`margin: \"wide\"` is a short of dust with every amount of its row at its widest: 0.00004623 BTC owed, 4.4 USD and 0.00001234 BTC held, both tokens by labels of the person's own, the base token's longer than names are shown", async () => {
        const d = dummy({ margin: "wide" });
        const [wide] = readRows(await now(d.positions(1)));
        expect([wide.held.base, wide.held.quote, wide.owes?.token, wide.owes?.amount]).toEqual([1_234n, 44_000n, 3, 4_623n]);
        const m = (await now(d.markets(100, null))).find((x) => x.id === 1)!;
        expect([m.base.own_name, m.quote.own_name]).toEqual(["My bitcoin savings account", "My dollar savings"]);
        // (the short it is beside owes a tenth of a coin, and its tokens go by no label of the person's)
        const s = dummy({ margin: "short" }), [short] = readRows(await now(s.positions(1))), plain = (await now(s.markets(100, null))).find((x) => x.id === 1)!; // prettier-ignore
        expect([short.held.base, short.held.quote, short.owes?.token, short.owes?.amount, plain.base.own_name, plain.quote.own_name]).toEqual([0n, 96_000_000n, 3, 10_000_000n, null, null]);
    });

    it("`tokens: \"longest\"` gives both tokens of the margin market a label of the person's own, each longer than names are shown; `tokens: \"long\"` labels the quote token alone", async () => {
        const named = async (options: DummyOptions) => { const m = (await now(dummy(options).markets(100, null))).find((x) => x.id === 1)!; return [m.base.own_name, m.quote.own_name]; }; // prettier-ignore
        expect(await named({ margin: "long", tokens: "longest" })).toEqual(["My bitcoin savings account", "My dollar savings account"]);
        expect(await named({ margin: "long", tokens: "long" })).toEqual([null, "My dollar savings"]);
        expect(await named({ margin: "long" })).toEqual([null, null]);
    });
});
const spot = async (d: Dummy, token: number) => readRows(await now(d.balances([token])))[0] as Balance;
const BTC = 3, USD = 2; // prettier-ignore
const price = (text: string, side: "BUY" | "SELL") => parsePrice(text, 8, 4, side) as Ratio;
const limit = (side: "BUY" | "SELL", text: string, amount: bigint, more: Partial<OrderInput> = {}): OrderInput => ({ market: 1, mode: "SPOT", side, amount, limit: price(text, side), kind: "STANDARD", expires: null, auto: true, ...more });

describe("a limit order", () => {
    it("rests at the grid price back from any price typed, and its funds leave the exchange balance", async () => {
        const d = dummy(), before = await spot(d, USD), order = limit("BUY", "63900.1234", 1_000_000n); // prettier-ignore
        const q = await now(d.quote(order, null));
        const g = restsAt(order.limit, "BUY")!;
        expect(g).toEqual({ m: 817, x: -7 });
        expect(q).toMatchObject({ base: 0n, rests_at: g, rests: 1_000_000n, returned: 0n, refused: null });
        expect((await d.place_limit(order)).state).toBe("APPLIED");
        const mine = (await now(d.orders(1))).reduce((a, o) => (o.id > a.id ? o : a));
        expect(mine.price).toEqual(g);
        expect(mine).toMatchObject({ side: "BUY", remaining: quoteCeil(1_000_000n, g), claimable: 0n, expires: null, auto: "NONE" });
        const after = await spot(d, USD);
        expect(before.spot - after.spot).toBe(quoteCeil(1_000_000n, g));
        expect(after.in_orders - before.in_orders).toBe(quoteCeil(1_000_000n, g));
    });
    it("under the minimum of its price is refused, and the minimum is said", async () => {
        const d = dummy(), order = limit("BUY", "63900.1234", 100_000n), least = minimumBase({ m: 817, x: -7 }, 8); // prettier-ignore
        expect(least).toBe(122_400n);
        expect(await now(d.quote(order, null))).toMatchObject({ minimum: least, refused: "order too small" });
        const count = (await now(d.orders(null))).length;
        expect(await d.place_limit(order)).toMatchObject({ state: "REFUSED", refused: "order too small" });
        expect((await now(d.orders(null))).length).toBe(count);
        expect((await d.place_limit({ ...order, amount: least })).state).toBe("APPLIED");
    });
    it("post only is not placed where it would trade now", async () => {
        const d = dummy(), before = await spot(d, USD); // prettier-ignore
        expect(await d.place_limit(limit("BUY", "70000", 1_000_000n, { kind: "POST_ONLY" }))).toMatchObject({ state: "REFUSED", refused: "would cross" });
        expect((await spot(d, USD)).spot).toBe(before.spot);
        expect((await d.place_limit(limit("BUY", "60000", 1_000_000n, { kind: "POST_ONLY" }))).state).toBe("APPLIED");
    });
    it("cancelled, gives its funds back", async () => {
        const d = dummy(), before = await spot(d, USD); // prettier-ignore
        await d.place_limit(limit("BUY", "60000", 1_000_000n));
        const mine = (await now(d.orders(1))).at(-1) as Order;
        expect((await d.cancel(mine.id)).state).toBe("APPLIED");
        expect((await spot(d, USD)).spot).toBe(before.spot);
        expect(await d.cancel(mine.id)).toMatchObject({ state: "REFUSED", refused: "no order" });
    });
});

// THE HISTORY'S LINES are what the exchange keeps of a person: their trades as the taker, and the proceeds of their
// orders paid to them; with deposits and withdrawals. (The dummy's person has three orders in market 1: 9101 a buy
// nothing was filled of, 9102 a buy filled in part with its proceeds waiting, 9107 a sell nothing was filled of.)
describe("the history's lines", () => {
    const lines = async (d: Dummy) => rowsOf(await now(d.history(null, null, null, 100, null)));
    const order = async (d: Dummy, id: bigint) => (await now(d.orders(null))).find((o) => o.id === id);
    const ANY_BUY = { quote: 1_000_000_000n, base: 1n };
    /** A sell order of hers at the best ask's level, and the funds for a buy that reaches that level: the order's id. */
    const ownAsk = async (d: Dummy): Promise<bigint> => {
        expect((await d.deposit(USD, 820_000_000n, "SPOT", null, false)).state).toBe("APPLIED");
        const best = (await now(d.book(1))).filter((l) => l.side === "SELL")[0].price;
        expect((await d.place_limit({ ...limit("SELL", "70000", 1_000_000n), limit: gridRatio(best) })).state).toBe("APPLIED");
        return ((await now(d.orders(1))).at(-1) as Order).id;
    };
    it("an order that only rests, and a cancel that pays no proceeds, leave no line", async () => {
        const d = dummy(), before = (await lines(d)).map((e) => e.seq); // prettier-ignore
        await d.place_limit(limit("BUY", "60000", 1_000_000n));
        expect((await lines(d)).map((e) => e.seq)).toEqual(before);
        expect((await d.cancel(((await now(d.orders(1))).at(-1) as Order).id)).state).toBe("APPLIED");
        expect((await d.cancel(9101n)).state).toBe("APPLIED");
        expect((await lines(d)).map((e) => e.seq)).toEqual(before);
    });
    it("a trade as the taker is one line at the trade's average, with the order it left resting; a fill of the person's own resting order is no line: the order says what is ready to collect", async () => {
        const d = dummy(), mine = await ownAsk(d), before = await lines(d), had = (await order(d, mine))!; // prettier-ignore
        expect(had.claimable).toBe(0n);
        // A buy at the market that reaches the level of her own sell order.
        expect((await d.take(1, "BUY", 100_000_000n, ANY_BUY, 0n)).state).toBe("APPLIED");
        const [line, ...rest] = await lines(d);
        expect(rest.map((e) => e.seq)).toEqual(before.map((e) => e.seq));
        expect([line.what, line.side, line.market, line.order, line.incoming, line.token, line.amount]).toEqual(["FILL", "BUY", 1, null, true, BTC, line.base]);
        expect([line.base! > 0n, line.quote! > 0n, line.fee! > 0n, line.avg]).toEqual([true, true, true, { quote: line.quote, base: line.base }]);
        // (Her own sell order was filled by it: less of it rests, its proceeds wait, and it has no line.)
        const filled = (await order(d, mine))!;
        expect([filled.remaining < had.remaining, filled.claimable > 0n]).toEqual([true, true]);
        // A limit order that trades and rests: the line names the order it left.
        const bid = (await now(d.book(1))).filter((l) => l.side === "BUY")[0].price;
        const count = (await now(d.orders(1))).length;
        expect((await d.place_limit({ ...limit("SELL", "1", 170_000_000n), limit: gridRatio(bid) })).state).toBe("APPLIED");
        const mineNow = await now(d.orders(1)), rested = mineNow.at(-1) as Order; // prettier-ignore
        expect([mineNow.length, rested.side]).toEqual([count + 1, "SELL"]);
        const [sold] = await lines(d);
        expect([sold.what, sold.side, sold.order, sold.token, sold.amount, sold.quote! > 0n]).toEqual(["FILL", "SELL", rested.id, USD, sold.quote, true]);
    });
    it("a claim is the line of the proceeds paid; so is a cancel that pays proceeds, and never of what the cancel gives back", async () => {
        let d = dummy();
        const due = (await order(d, 9102n))!.claimable, had = (await spot(d, BTC)).spot, n = (await lines(d)).length; // prettier-ignore
        expect(due > 0n).toBe(true);
        expect((await d.claim(9102n)).state).toBe("APPLIED");
        let [line] = await lines(d);
        expect((await lines(d)).length).toBe(n + 1);
        expect([line.what, line.market, line.order, line.base, line.quote, line.token, line.amount, line.incoming, line.avg]).toEqual(["PAYOUT", 1, 9102n, due, null, BTC, due, true, null]);
        expect((await spot(d, BTC)).spot).toBe(had + due);
        // Collected: nothing waits in the order.
        expect((await order(d, 9102n))!.claimable).toBe(0n);
        // The cancel of it now pays nothing: no line.
        expect((await d.cancel(9102n)).state).toBe("APPLIED");
        expect((await lines(d)).length).toBe(n + 1);

        d = dummy();
        const left = (await order(d, 9102n))!.remaining, usd = (await spot(d, USD)).spot; // prettier-ignore
        expect((await d.cancel(9102n)).state).toBe("APPLIED");
        [line] = await lines(d);
        // (What comes back of the order, in USD, is in the balance and not in the line.)
        expect([line.what, line.order, line.base, line.quote]).toEqual(["PAYOUT", 9102n, due, null]);
        expect((await spot(d, USD)).spot).toBe(usd + left);
    });
    it("cancel all is ONE line: the proceeds of the orders it cancelled, summed by token, and no order; none where they paid nothing", async () => {
        let d = dummy();
        const mine = await ownAsk(d);
        expect((await d.take(1, "BUY", 100_000_000n, ANY_BUY, 0n)).state).toBe("APPLIED");
        const [bought, sold, n] = [(await order(d, 9102n))!.claimable, (await order(d, mine))!.claimable, (await lines(d)).length];
        expect([bought > 0n, sold > 0n]).toEqual([true, true]);
        expect((await d.cancel_all(1)).state).toBe("APPLIED");
        const [line] = await lines(d);
        expect((await lines(d)).length).toBe(n + 1);
        expect([line.what, line.market, line.order, line.base, line.quote]).toEqual(["PAYOUT", 1, null, bought, sold]);

        d = dummy();
        await d.claim(9102n);
        const before = (await lines(d)).length;
        expect((await d.cancel_all(1)).state).toBe("APPLIED");
        expect((await lines(d)).length).toBe(before);
    });
    it("while the index is behind, the person's own trade is not in the history and the history says so; read again, it is there", async () => {
        const d = dummy({ index: "behind" }), before = (await lines(d)).map((e) => e.seq); // prettier-ignore
        expect(await now(d.history_state)).toEqual({ behind: false, failed: null });
        expect((await d.take(1, "BUY", 100_000n, ANY_BUY, 0n)).state).toBe("APPLIED");
        expect([(await lines(d)).map((e) => e.seq), await now(d.history_state)]).toEqual([before, { behind: true, failed: null }]);
        d.refresh();
        const [line, ...rest] = await lines(d);
        expect([line.what, rest.map((e) => e.seq), await now(d.history_state)]).toEqual(["FILL", before, { behind: false, failed: null }]);
    });
    it("while the read of the person's lines does not come, what was held is the history and the history says the read failed; read again, the trade is there", async () => {
        const d = dummy({ index: "failed" }), before = (await lines(d)).map((e) => e.seq); // prettier-ignore
        expect((await d.take(1, "BUY", 100_000n, ANY_BUY, 0n)).state).toBe("APPLIED");
        expect([(await lines(d)).map((e) => e.seq), await now(d.history_state)]).toEqual([before, { behind: false, failed: UNREAD_WORDS }]);
        // (A deposit is the wallet's line, not the exchange's: it is said at once.)
        expect((await d.deposit(USD, 1_000_000n, "SPOT", null, false)).state).toBe("APPLIED");
        expect((await lines(d)).map((e) => e.what).slice(0, 1)).toEqual(["DEPOSIT"]);
        d.refresh();
        // (Each in its own place: the deposit was made after the trade.)
        expect([(await lines(d)).map((e) => e.what).slice(0, 2), await now(d.history_state)]).toEqual([["DEPOSIT", "FILL"], { behind: false, failed: null }]);
    });
});

describe("cancel all", () => {
    const ids = async (d: Dummy, market: number) => (await now(d.orders(market))).map((o) => o.id);
    /** The dummy's person has three orders in market 1 and one in market 2: `n` more in market 1. */
    const more = async (d: Dummy, n: number) => {
        for (let i = 0; i < n; i++) expect((await d.place_limit(limit("BUY", "60000", 1_000_000n))).state).toBe("APPLIED");
    };
    it("cancels the 32 lowest of the person's orders of the market, and its receipt says whether more of them are still open", async () => {
        const d = dummy();
        await more(d, 30);
        const before = await ids(d, 1), other = await ids(d, 2); // prettier-ignore
        expect([before.length, other.length]).toEqual([33, 1]);
        const first = await d.cancel_all(1);
        expect([first.state, first.more]).toEqual(["APPLIED", true]);
        // The one left is the newest; the order in the other market is not touched.
        expect([await ids(d, 1), await ids(d, 2)]).toEqual([before.slice(32), other]);
        const second = await d.cancel_all(1);
        expect([second.state, second.more]).toEqual(["APPLIED", false]);
        expect([await ids(d, 1), await ids(d, 2)]).toEqual([[], other]);
        // None left: the service's refusal, which says nothing of more.
        expect(await d.cancel_all(1)).toStrictEqual({ state: "REFUSED", id: null, refused: "nothing done" });
    });
    it("of exactly 32 leaves none and says so; no other intent's receipt says anything of it", async () => {
        const d = dummy();
        await more(d, 29);
        expect((await ids(d, 1)).length).toBe(32);
        expect(await d.cancel((await ids(d, 2))[0])).toStrictEqual({ state: "APPLIED", id: expect.any(String), refused: null, outcome: "DONE", block: expect.any(Number) });
        const all = await d.cancel_all(1);
        expect([all.state, all.more, await ids(d, 1)]).toEqual(["APPLIED", false, []]);
    });
    it("a receipt played as unanswered is applied and says nothing of what became of its action; the next one says done again", async () => {
        const d = dummy();
        const before = await ids(d, 1);
        d.unanswered();
        const receipt = await d.cancel(before[0]);
        expect([receipt.state, "outcome" in receipt]).toEqual(["APPLIED", false]);
        expect((await d.cancel(before[1])).outcome).toBe("DONE");
    });
});

describe("a market order", () => {
    // just over the pool's price (64,000) and under the best offer: only the pool trades, and only a little
    const tight = price("64010", "BUY");
    it("fills what fits inside its worst price and returns the rest", async () => {
        const d = dummy(), usd = await spot(d, USD), btc = await spot(d, BTC); // prettier-ignore
        const q = (await now(d.quote(limit("BUY", "64010", 30_000_000n), 0n))) as Quote;
        expect(q.refused).toBeNull();
        expect(q.base).toBeGreaterThan(0n);
        expect(q.base + q.returned).toBe(30_000_000n);
        expect(q.returned).toBeGreaterThan(25_000_000n);
        expect(q.rests).toBe(0n);
        expect((await d.take(1, "BUY", 30_000_000n, tight, 0n)).state).toBe("APPLIED");
        expect((await spot(d, BTC)).spot - btc.spot).toBe(q.base);
        expect(usd.spot - (await spot(d, USD)).spot).toBe(q.quote + q.fee);
        // the pool's price is now at the worst price, not past it
        const m = (await now(d.market(1)))!;
        expect(m.pool.quote * tight.base <= m.pool.base * tight.quote).toBe(true);
    });
    it("ticked all or nothing, is refused unless it fills whole, and nothing moves", async () => {
        const d = dummy(), usd = await spot(d, USD); // prettier-ignore
        expect(await now(d.quote(limit("BUY", "64010", 30_000_000n), 30_000_000n))).toMatchObject({ refused: "filled too little" });
        expect(await d.take(1, "BUY", 30_000_000n, tight, 30_000_000n)).toMatchObject({ state: "REFUSED", refused: "filled too little" });
        expect((await spot(d, USD)).spot).toBe(usd.spot);
    });
    it("that would hand over less than the exchange's least, the fee with it, is refused and nothing moves: 10,000 atoms of the token paid with", async () => {
        const d = dummy(), btc = await spot(d, BTC), usd = await spot(d, USD); // prettier-ignore
        const sell = (amount: bigint) => limit("SELL", "60000", amount), buy = (amount: bigint) => limit("BUY", "70000", amount); // prettier-ignore
        // A sale pays in BTC (8 places): each amount is refused exactly where the amount and its fee are under 10,000 atoms.
        const handed = new Set<bigint>();
        for (let amount = 9_950n; amount <= 10_000n; amount++) {
            const q = await now(d.quote(sell(amount), 0n));
            expect(q.base).toBe(amount);
            expect([amount, q.refused]).toEqual([amount, q.base + q.fee < 10_000n ? "order too small" : null]);
            handed.add(q.base + q.fee);
        }
        expect([handed.has(9_999n), handed.has(10_000n)]).toEqual([true, true]);
        expect(await d.take(1, "SELL", 9_950n, sell(1n).limit, 0n)).toMatchObject({ state: "REFUSED", refused: "order too small" });
        expect([(await spot(d, BTC)).spot, (await spot(d, USD)).spot]).toEqual([btc.spot, usd.spot]);
        // A purchase pays in USD (4 places): one whole dollar is 10,000 atoms, and what is bought for less is refused.
        const small = await now(d.quote(buy(1_000n), 0n)), enough = await now(d.quote(buy(2_000n), 0n)); // prettier-ignore
        expect([small.refused, small.quote + small.fee < 10_000n]).toEqual(["order too small", true]);
        expect([enough.refused, enough.quote + enough.fee >= 10_000n]).toEqual([null, true]);
        expect((await d.take(1, "BUY", 2_000n, buy(1n).limit, 0n)).state).toBe("APPLIED");
        expect(usd.spot - (await spot(d, USD)).spot).toBe(enough.quote + enough.fee);
    });
    it("is told the least it must hand over on its side, in the token it pays with: the exchange's figure, held to one whole token", async () => {
        const sell = (amount: bigint) => limit("SELL", "60000", amount), buy = limit("BUY", "70000", 50_000n); // prettier-ignore
        const least = async (d: Dummy, order: OrderInput) => (await now(d.quote(order, 0n))).least_take;
        // The figure the exchange begins with: 10,000 atoms of BTC for a sale; of USD (4 places) that is one whole dollar.
        expect([await least(dummy(), sell(50_000n)), await least(dummy(), buy)]).toEqual([10_000n, 10_000n]);
        // A larger figure: a sale is held to it in BTC (8 places); a purchase to one whole dollar and no more.
        const d = dummy({ minTake: 1_000_000n });
        expect([await least(d, sell(50_000n)), await least(d, buy)]).toEqual([1_000_000n, 10_000n]);
        // (The refusal goes by the figure that is said, and what is refused says it too.)
        const under = await now(d.quote(sell(990_000n), 0n)), enough = await now(d.quote(sell(1_000_000n), 0n)); // prettier-ignore
        expect([under.refused, under.least_take, enough.refused]).toEqual(["order too small", 1_000_000n, null]);
        // No figure at all is one atom.
        expect(await least(dummy({ minTake: 0n }), sell(50_000n))).toBe(1n);
    });
    it("says how far one order reaches now", async () => {
        const d = dummy(), q = await now(d.quote(limit("BUY", "70000", 1_000_000n), 0n)), asks = (await now(d.book(1))).filter((l) => l.side === "SELL"); // prettier-ignore
        expect(asks.length).toBeGreaterThanOrEqual(32);
        expect(q.reach).toEqual(asks[31].price);
    });
});

describe("a quote says what the order takes", () => {
    /** What an applied action took from the exchange balance of a token. */
    const fall = async (d: Dummy, token: number, send: () => Promise<{ state: string }>) => {
        const before = (await spot(d, token)).spot;
        expect((await send()).state).toBe("APPLIED");
        return before - (await spot(d, token)).spot;
    };
    it("`at_most` is what leaves the balance the order pays from, to the atom, as the plugin says it: of a purchase that waits; of one at the market, the trade and its fee and not the most it could have cost; of one that trades and waits; of a sale, in the base token", async () => {
        // (a purchase that waits: what waits)
        let d = dummy();
        const waits = limit("BUY", "63900.1234", 1_000_000n), q1 = await now(d.quote(waits, null)); // prettier-ignore
        expect([q1.base, q1.rests, q1.at_most > 0n, await fall(d, USD, () => d.place_limit(waits))]).toEqual([0n, 1_000_000n, true, q1.at_most]);
        // (at the market, inside a worst price it does not reach: the trade and the fee)
        d = dummy();
        const worst = price("70000", "BUY"), q2 = await now(d.quote(limit("BUY", "70000", 1_000_000n), 0n)); // prettier-ignore
        expect([q2.base, q2.at_most, q2.at_most < (1_000_000n * worst.quote) / worst.base, await fall(d, USD, () => d.take(1, "BUY", 1_000_000n, worst, 0n))]).toEqual([1_000_000n, q2.quote + q2.fee, true, q2.at_most]);
        // (a limit purchase that trades up to its price and leaves the rest waiting)
        d = dummy();
        const crosses = limit("BUY", "64010", 30_000_000n), q3 = await now(d.quote(crosses, null)); // prettier-ignore
        expect([q3.base > 0n, q3.rests > 0n, q3.at_most > q3.quote + q3.fee, await fall(d, USD, () => d.place_limit(crosses))]).toEqual([true, true, true, q3.at_most]);
        // (a sale at the market pays with the base token: what it sells and the fee)
        d = dummy();
        const floor = price("60000", "SELL"), q4 = await now(d.quote(limit("SELL", "60000", 1_000_000n), 0n)); // prettier-ignore
        expect([q4.base, q4.at_most, await fall(d, BTC, () => d.take(1, "SELL", 1_000_000n, floor, 0n))]).toEqual([1_000_000n, q4.base + q4.fee, q4.at_most]);
    });

    it("the mock-up's forced cover is on the market's tape as the plugin says one: one marked row, the exchange's sale, at the cover's own second, of what was sold after its charge for what that paid back; the trades around it, the last price, the day's figures and the candles are what they are without it", async () => {
        const d = dummy({ margin: "covered" }), plain = dummy({ margin: "long" }); // prettier-ignore
        const tape = await now(d.trades(1, 100, null)), covers = tape.filter((row) => row.cover); // prettier-ignore
        const line = rowsOf(await now(d.history(null, null, null, 50, null))).find((e) => e.what === "FORCED_COVER")!;
        expect([covers.length, covers[0].side, covers[0].time, covers[0].quote, covers[0].base]).toEqual([1, "SELL", line.time, line.quote, line.base! - line.fee!]);
        // (newest first, each row with a number of its own)
        expect(tape.every((row, i) => i === 0 || (tape[i - 1].seq > row.seq && tape[i - 1].time >= row.time))).toBe(true);
        expect(tape.filter((row) => !row.cover)).toEqual(await now(plain.trades(1, 100, null)));
        const market = (await now(d.market(1)))!, without = (await now(plain.market(1)))!; // prettier-ignore
        expect([market.last, market.prev_close, market.day]).toEqual([without.last, without.prev_close, without.day]);
        expect(await now(d.candles(1, 3600, 50, null))).toEqual(await now(plain.candles(1, 3600, 50, null)));
    });

    it("after the mock-up's forced cover a purchase in that market pays over the fee, as the plugin says a trade back: the surcharge is said apart and is INSIDE the fee, `at_most` holds both, and that is what the purchase takes and what its history line says it was charged; a sale there, a purchase in another market, and the same purchase where nothing was covered pay the fee alone", async () => {
        const worst = price("70000", "BUY"), buys = limit("BUY", "70000", 1_000_000n); // prettier-ignore
        const d = dummy({ margin: "covered" }), back = await now(d.quote(buys, 0n)), plain = await now(dummy({ margin: "long" }).quote(buys, 0n)); // prettier-ignore
        // (the same trade in both; only what is charged differs, by the surcharge)
        expect([plain.surcharge, back.surcharge > 0n, [back.base, back.quote], back.fee, back.at_most]).toEqual([0n, true, [plain.base, plain.quote], plain.fee + back.surcharge, back.quote + plain.fee + back.surcharge]);
        // (the same of an order of the margin account, and of a limit order that trades)
        const onLoan = await now(d.quote({ ...buys, mode: "MARGIN" }, 0n)), crossing = await now(d.quote(limit("BUY", "64010", 30_000_000n), null)); // prettier-ignore
        expect([onLoan.surcharge, crossing.surcharge > 0n, crossing.fee > crossing.surcharge]).toEqual([back.surcharge, true, true]);
        // (a sale there; a purchase in another market: the fee alone)
        const second = (await now(d.market(2)))!;
        const sale = await now(d.quote(limit("SELL", "60000", 1_000_000n), 0n)), other = await now(d.quote({ ...buys, market: 2, amount: 10n ** BigInt(second.base.precision) / 100n, limit: parsePrice("4000", second.base.precision, second.quote.precision, "BUY") as Ratio }, 0n)); // prettier-ignore
        expect([sale.fee > 0n, sale.surcharge, other.fee > 0n, other.surcharge]).toEqual([true, 0n, true, 0n]);
        // (the press: what it takes is the quote's figure, and its line of the history says all it was charged)
        expect(await fall(d, USD, () => d.take(1, "BUY", 1_000_000n, worst, 0n))).toBe(back.at_most);
        const line = ((await now(d.history(1, ["FILL"], null, 1, null))) as Entry[])[0];
        expect([line.side, line.base, line.fee]).toEqual(["BUY", back.base, back.fee]);
    });
});

describe("the dummy keeps what the node keeps", () => {
    it("its tape is as long as the index's ring (a hand copy: red when either changes)", async () => {
        const { readFileSync } = await import("node:fs");
        const ring = readFileSync(new URL("../../index-service/src/tape.rs", import.meta.url), "utf8");
        expect(Number(/^pub const TAPE: usize = (\d+);$/m.exec(ring)?.[1])).toBe(TAPE_KEPT);
    });
});

describe("expiration and stops are the client's", () => {
    it("with the permission the plugin cancels at the time, when the page wakes it", async () => {
        const d = dummy(), usd = await spot(d, USD), at = d.now() + 3600; // prettier-ignore
        await d.place_limit(limit("BUY", "60000", 1_000_000n, { expires: at }));
        const mine = (await now(d.orders(1))).at(-1) as Order;
        expect(mine).toMatchObject({ expires: at, auto: "ARMED" });
        expect(await d.tick()).toBe(false);
        d.advance(3599);
        await d.tick();
        expect((await now(d.orders(1))).some((o) => o.id === mine.id)).toBe(true);
        d.advance(1);
        expect(await d.tick()).toBe(true);
        expect((await now(d.orders(1))).some((o) => o.id === mine.id)).toBe(false);
        expect((await spot(d, USD)).spot).toBe(usd.spot);
    });
    it("an order placed without the permission, or whose permission was withdrawn, is due and nothing is sent", async () => {
        const d = dummy(), at = d.now() + 60; // prettier-ignore
        expect(await now(d.auto_permission)).toBe(true);
        await d.place_limit(limit("BUY", "60000", 1_000_000n, { expires: at, auto: false }));
        const id = ((await now(d.orders(1))).at(-1) as Order).id;
        expect((await now(d.orders(1))).at(-1)).toMatchObject({ auto: "ASK" });
        // placed with it, and withdrawn on the open order
        await d.place_limit(limit("BUY", "59000", 1_000_000n, { expires: at }));
        const second = ((await now(d.orders(1))).at(-1) as Order).id;
        expect((await now(d.orders(1))).at(-1)).toMatchObject({ auto: "ARMED" });
        expect((await d.set_expiry(second, at, false)).state).toBe("APPLIED");
        expect((await now(d.orders(1))).find((o) => o.id === second)).toMatchObject({ expires: at, auto: "ASK" });
        d.advance(61);
        await d.tick();
        expect((await now(d.orders(1))).find((o) => o.id === id)).toMatchObject({ auto: "DUE", open: true });
        expect((await now(d.orders(1))).find((o) => o.id === second)).toMatchObject({ auto: "DUE", open: true });
    });
    it("a time is set, changed and cleared on a resting order; a time already past is refused", async () => {
        const d = dummy(), id = 9101n; // prettier-ignore
        const mine = async () => (await now(d.orders(null))).find((o) => o.id === id) as Order;
        expect(await mine()).toMatchObject({ expires: null, auto: "NONE" });
        expect((await d.set_expiry(id, d.now() + 500, true)).state).toBe("APPLIED");
        expect(await mine()).toMatchObject({ expires: d.now() + 500, auto: "ARMED" });
        expect(await d.set_expiry(id, d.now() - 1, true)).toMatchObject({ state: "REFUSED", refused: "expired" });
        await d.set_expiry(id, null, true);
        expect(await mine()).toMatchObject({ expires: null, auto: "NONE" });
        d.advance(1000);
        await d.tick();
        expect((await mine()).open).toBe(true);
    });
    const stop = { market: 1, side: "SELL" as const, trigger: price("63950", "SELL"), amount: 1_000_000n, worst_price: price("63000", "SELL"), at_least: 0n, auto: true };
    const push = (d: Dummy) => d.take(1, "SELL", 60_000_000n, price("63000", "SELL"), 0n); // the person's own sale moves the pool's price under the trigger
    it("a stop fires once when the pool's price reaches its trigger", async () => {
        const d = dummy();
        await d.place_stop(stop);
        const armed = (await now(d.stops(1)))[0] as Stop;
        expect(armed).toMatchObject({ state: "ARMED", here: true, watching: true, tx: null });
        d.tick_once();
        expect((await now(d.stops(1)))[0].state).toBe("ARMED");
        const btc = await spot(d, BTC);
        await push(d);
        const m = (await now(d.market(1)))!;
        expect(m.pool.quote * stop.trigger.base <= m.pool.base * stop.trigger.quote).toBe(true);
        const fired = (await now(d.stops(1)))[0];
        expect(fired.state).toBe("DONE");
        expect(fired.tx).not.toBeNull();
        // the sale that moved the price and the stop's own one sale, each with the fee its own line says. Every part of a
        // sale (the pool, each level) pays its fee rounded up: the fee of the whole in one part, or a few atoms more
        const fees = rowsOf(await now(d.history(null, ["FILL"], null, 2, null))).reduce((t, e) => t + (e.fee ?? 0n), 0n);
        expect(btc.spot - (await spot(d, BTC)).spot).toBe(60_000_000n + 1_000_000n + fees);
        expect(fees >= 60_061n + 1_002n && fees <= 60_061n + 1_002n + 3n).toBe(true);
        const sold = (await spot(d, BTC)).spot;
        for (let i = 0; i < 10; i++) d.tick_once();
        expect((await spot(d, BTC)).spot).toBe(sold);
    });
    it("without the permission a stop only asks; cancelled, it is kept as cancelled", async () => {
        const d = dummy();
        await d.place_stop({ ...stop, auto: false });
        await push(d);
        const btc = await spot(d, BTC);
        for (let i = 0; i < 10; i++) d.tick_once();
        const s = (await now(d.stops(1)))[0];
        expect(s.state).toBe("ASK");
        expect((await spot(d, BTC)).spot).toBe(btc.spot);
        expect((await d.cancel_stop(s.id)).state).toBe("APPLIED");
        expect((await now(d.stops(1)))[0].state).toBe("CANCELLED");
        expect(await d.cancel_stop(s.id)).toMatchObject({ state: "REFUSED" });
    });

    // THE PERSON'S SWITCH DECIDES, NOT THE RECORD ("Background transactions" for this app on this device; `background`:
    // off as the dummy is made). Off: an order's time and a waiting stop of this device are told as asking, whatever
    // each record's own permission says, and nothing is sent. The records keep their permission: switched on, each is
    // told as its record has it.
    /** The person's switch, the state of the order `id`, and the newest stop's state with its transaction. */
    const told = async (d: Dummy, id: bigint) => [await now(d.auto_permission), (await now(d.orders(1))).find((o) => o.id === id)?.auto, (await now(d.stops(1)))[0].state, (await now(d.stops(1)))[0].tx];
    /** An order with a time a minute on and a stop, each placed with the permission: the order's id. */
    const both = async (d: Dummy) => {
        await d.place_limit(limit("BUY", "60000", 1_000_000n, { expires: d.now() + 60 }));
        await d.place_stop(stop);
        return ((await now(d.orders(1))).at(-1) as Order).id;
    };
    it("with the person's switch off an order's time and an armed stop are told as asking, and past the time and the price nothing is sent: each asks; switched on, each is told as its record has it", async () => {
        const d = dummy({ background: "off" }), id = await both(d); // prettier-ignore
        expect(await told(d, id)).toEqual([false, "ASK", "ASK", null]);
        d.advance(61);
        await d.tick();
        await push(d);
        expect(await told(d, id)).toEqual([false, "DUE", "ASK", null]);
        d.switched(true);
        expect((await told(d, id)).slice(0, 3)).toEqual([true, "DUE", "ARMED"]);
    });
    it("the one question, allowed, turns the switch on and what is already due goes in that call: the order past its time is cancelled and the stop past its price is sent; where the person says no nothing changes", async () => {
        const d = dummy({ background: "off" }), id = await both(d); // prettier-ignore
        d.advance(61);
        await d.tick();
        await push(d);
        expect(await d.allow_auto()).toBe(true);
        expect([await now(d.auto_permission), (await now(d.orders(1))).some((o) => o.id === id), (await now(d.stops(1)))[0].state]).toEqual([true, false, "DONE"]);
        const no = dummy({ background: "no" }), kept = await both(no); // prettier-ignore
        expect([await no.allow_auto(), ...(await told(no, kept))]).toEqual([false, false, "ASK", "ASK", null]);
    });
    it("with the switch off the press on a reached stop sends its order though its record is armed; a press taken as a collection only leaves it waiting as its record had it", async () => {
        const d = dummy({ background: "off" });
        await d.place_stop(stop);
        await push(d);
        const id = (await now(d.stops(1)))[0].id;
        d.collects(1);
        expect((await d.send_stop(id)).state).toBe("COLLECTED");
        // (told as asking while the switch is off; its record is armed still, which shows once the switch is on)
        d.switched(true);
        expect((await now(d.stops(1)))[0]).toMatchObject({ state: "ARMED", collected: 1 });
        d.switched(false);
        expect([(await d.send_stop(id)).state, (await now(d.stops(1)))[0].state]).toEqual(["APPLIED", "DONE"]);
    });

    // THE SWITCH TURNED AT THE HOST AND THE PLUGIN NOT TOLD (`switched_unseen`), as it is on a network: the played plugin
    // holds what the host last said, and learns the switch where the real one asks the host and nowhere else.
    it("turned off at the host with the plugin not told, an order's time and an armed stop go on saying they go by themselves; from the page's next call each is told as asking", async () => {
        const d = dummy(), id = await both(d); // prettier-ignore
        d.switched_unseen(false);
        expect(await told(d, id)).toEqual([true, "ARMED", "ARMED", null]);
        await d.tick();
        expect(await told(d, id)).toEqual([false, "ASK", "ASK", null]);
    });
    it("turned off at the host with the plugin not told and no call of the page since, a stop past its price is not sent: the host is asked at that moment, and the stop asks", async () => {
        const d = dummy();
        await d.place_stop(stop);
        d.switched_unseen(false);
        await push(d);
        expect([await now(d.auto_permission), (await now(d.stops(1)))[0].state, (await now(d.stops(1)))[0].tx]).toEqual([false, "ASK", null]);
    });
    /** The switch is off; a stop is placed and the pool goes past its price: it asks. Then the person turns the switch on at the host, and the plugin is not told. */
    const reachedThenOn = async () => {
        const d = dummy({ background: "off" });
        await d.place_stop(stop);
        await push(d);
        d.switched_unseen(true);
        return d;
    };
    it("turned on at the host with the plugin not told, a stop that is past its price is not sent at a press that moves no pool: the plugin does not look at its stops there, and asks the host nothing", async () => {
        const d = await reachedThenOn();
        await d.place_limit(limit("BUY", "59000", 1_000_000n));
        expect([await now(d.auto_permission), (await now(d.stops(1)))[0].state, (await now(d.stops(1)))[0].tx]).toEqual([false, "ASK", null]);
    });
    it("turned on at the host with the plugin not told, a stop that is past its price is sent at the pool's next change by somebody else's trade: the host is asked at that moment", async () => {
        const d = await reachedThenOn();
        d.tick_once(1, "SELL");
        expect([await now(d.auto_permission), (await now(d.stops(1)))[0].state]).toEqual([true, "DONE"]);
    });
    it("turned off at the host with the plugin not told, a stop placed, an order placed with a time and a time set are each told as asking at once: the plugin asks the host there", async () => {
        const stopped = dummy(), timed = dummy(), set = dummy(); // prettier-ignore
        stopped.switched_unseen(false);
        await stopped.place_stop(stop);
        timed.switched_unseen(false);
        await timed.place_limit(limit("BUY", "60000", 1_000_000n, { expires: timed.now() + 60 }));
        await set.place_limit(limit("BUY", "60000", 1_000_000n));
        const id = ((await now(set.orders(1))).at(-1) as Order).id;
        set.switched_unseen(false);
        await set.set_expiry(id, set.now() + 60, true);
        expect([(await now(stopped.stops(1)))[0].state, ((await now(timed.orders(1))).at(-1) as Order).auto, (await now(set.orders(1))).find((o) => o.id === id)?.auto]).toEqual(["ASK", "ASK", "ASK"]);
    });
    it("an order placed with no time asks the host nothing: turned off at the host with the plugin not told, the rows go on saying what they said", async () => {
        const d = dummy(), id = await both(d); // prettier-ignore
        d.switched_unseen(false);
        await d.place_limit(limit("BUY", "59000", 1_000_000n));
        expect(await told(d, id)).toEqual([true, "ARMED", "ARMED", null]);
    });
    it("a time taken off an order asks the host nothing: turned off at the host with the plugin not told, the rows go on saying what they said", async () => {
        const d = dummy(), id = await both(d); // prettier-ignore
        await d.place_limit(limit("BUY", "59000", 1_000_000n, { expires: d.now() + 60 }));
        const other = ((await now(d.orders(1))).at(-1) as Order).id;
        d.switched_unseen(false);
        await d.set_expiry(other, null, true);
        expect(await told(d, id)).toEqual([true, "ARMED", "ARMED", null]);
    });

    // ONE STOP THAT WAITS ON ANOTHER DEVICE OF THE PERSON'S (`elsewhere`), as the plugin has it: this device is told of
    // it and does nothing for it.
    it("a stop that waits on another device is told as that device's and as not watched here, whatever this device's switch says; past its price nothing of it is sent here, and it is not cancelled here", async () => {
        const d = dummy({ stops: true, elsewhere: true, background: "off" });
        const other = async () => (await now(d.stops(1))).find((s) => s.id === "s312") as Stop;
        // (this device's switch is off: its own stops are told as asking; this one is told as its record has it)
        expect(await other()).toMatchObject({ state: "ARMED", device: "other", here: false, watching: false });
        d.switched(true);
        await push(d);
        // (others sell on, until the pool's price is under its trigger; and once more past it)
        const at = (await other()).trigger;
        const reached = async () => { const m = (await now(d.market(1)))!; return m.pool.quote * at.base <= m.pool.base * at.quote; }; // prettier-ignore
        for (let i = 0; i < 40 && !(await reached()); i++) d.tick_once(1, "SELL");
        d.tick_once(1, "SELL");
        expect([await reached(), (await other()).state, (await other()).tx]).toEqual([true, "ARMED", null]);
        expect([(await d.cancel_stop("s312")).state, (await other()).state]).toEqual(["REFUSED", "ARMED"]);
    });
});

describe("the pool", () => {
    it("is entered with one token: what the preview says is what arrives, and the least-shares guard holds", async () => {
        const d = dummy(), m = (await now(d.market(1)))!, btc = await spot(d, BTC), shares = await spot(d, m.share_token); // prettier-ignore
        const e = await now(d.pool_entry(1, 10_000_000n, 0n));
        expect(e.refused).toBeNull();
        expect(e.sold.base).toBeGreaterThan(4_900_000n);
        expect(e.sold.base).toBeLessThan(5_100_000n);
        expect(e.shares).toBeGreaterThan(0n);
        expect(await d.enter_pool(1, 10_000_000n, 0n, e.shares + 1n)).toMatchObject({ state: "REFUSED", refused: "too few shares" });
        expect((await spot(d, BTC)).spot).toBe(btc.spot);
        expect((await d.enter_pool(1, 10_000_000n, 0n, e.shares)).state).toBe("APPLIED");
        expect((await spot(d, m.share_token)).spot - shares.spot).toBe(e.shares);
        expect(btc.spot - (await spot(d, BTC)).spot).toBe(10_000_000n - e.returned.base);
        const after = (await now(d.market(1)))!;
        expect(after.pool.shares - m.pool.shares).toBe(e.shares);
        // HER LINE, as the plugin gives it: what went into the pool for the shares, of each token (the half that was
        // converted is there as the other token), out of the exchange balance.
        expect(e.paid_in.base).toBeLessThan(5_100_000n);
        expect(e.paid_in.quote).toBeGreaterThan(0n);
        expect(rowsOf(await now(d.history(null, ["ENTER"], null, 1, null)))[0]).toMatchObject({ what: "ENTER", market: 1, token: BTC, amount: e.paid_in.base, incoming: false, base: e.paid_in.base, quote: e.paid_in.quote, order: null, fee: null, avg: null }); // prettier-ignore
    });
    it("keeps the conversion's fee BESIDE the reserves, as the service does (lib/pool `enter`)", async () => {
        const d = dummy(), m = (await now(d.market(1)))!, want = enter(m.pool, 10_000_000n, 0n, m.fee_ppm, m.pool.base * m.pool.quote); // prettier-ignore
        expect(want.entry.fee).toBeGreaterThan(0n);
        await d.enter_pool(1, 10_000_000n, 0n, 0n);
        const after = (await now(d.market(1)))!.pool;
        expect(after).toEqual(want.after);
        expect(after.fee_base - m.pool.fee_base).toBeGreaterThanOrEqual(want.entry.fee);
        expect(after.base - m.pool.base).toBe(want.entry.sold.base + want.entry.paid_in.base - (after.fee_base - m.pool.fee_base - want.entry.fee));
    });
    it("what an entry converted is a trade, and is on the tape as the service puts it there (rule 4): a sale where the base was in excess, a purchase where the quote was, with what was traded of each token; it is the newest row, the last price and the newest candle's close, and the open queries are told; an entry in the pool's proportion converts nothing and leaves no row", async () => {
        for (const [a, b, side] of [[10_000_000n, 0n, "SELL"], [0n, 10_000_000n, "BUY"]] as const) {
            const d = dummy(), m = (await now(d.market(1)))!, want = enter(m.pool, a, b, m.fee_ppm, m.pool.base * m.pool.quote).entry, before = await now(d.trades(1, 5, null)); // prettier-ignore
            let top = 0n, close: Ratio | null = null; // prettier-ignore
            const stops = [d.trades(1, 1, null)((rows) => (top = rows[0].seq)), d.candles(1, 60, 1, null)((rows) => (close = rows[0].close))];
            expect((await d.enter_pool(1, a, b, 0n)).state).toBe("APPLIED");
            const tape = await now(d.trades(1, 6, null)), row = tape[0], traded = { base: want.sold.base + want.bought.base, quote: want.sold.quote + want.bought.quote }; // prettier-ignore
            expect([side, traded.base > 0n, traded.quote > 0n]).toEqual([side, true, true]);
            expect([row.side, row.base, row.quote, row.cover, row.time, row.seq > before[0].seq]).toEqual([side, traded.base, traded.quote, false, d.now(), true]);
            expect(tape.slice(1).map((t) => t.seq)).toEqual(before.map((t) => t.seq));
            expect([top, close, (await now(d.market(1)))!.last]).toEqual([row.seq, traded, { quote: traded.quote, base: traded.base }]);
            for (const stop of stops) stop();
        }
        const d = dummy(), m = (await now(d.market(1)))!, p = m.pool, a = 1_000_000n, b = (a * (p.quote + p.fee_quote) + p.base + p.fee_base - 1n) / (p.base + p.fee_base), before = await now(d.trades(1, 5, null)); // prettier-ignore
        const none = enter(p, a, b, m.fee_ppm, p.base * p.quote).entry;
        expect([none.sold.base + none.bought.base, (await d.enter_pool(1, a, b, 0n)).state]).toEqual([0n, "APPLIED"]);
        expect((await now(d.trades(1, 5, null))).map((t) => t.seq)).toEqual(before.map((t) => t.seq));
    });
    it("is left at once in stage 1: the shares go and both tokens arrive", async () => {
        const d = dummy(), m = (await now(d.market(1)))!, btc = await spot(d, BTC), usd = await spot(d, USD), shares = await spot(d, m.share_token); // prettier-ignore
        expect(await d.exit_pool(1, shares.spot + 1n, 0n, 0n)).toMatchObject({ state: "REFUSED", refused: "insufficient shares" });
        expect(await d.exit_pool(1, 100_000_000n, m.pool.base, 0n)).toMatchObject({ state: "REFUSED", refused: "too little" });
        expect((await d.exit_pool(1, 100_000_000n, 0n, 0n)).state).toBe("APPLIED");
        expect(shares.spot - (await spot(d, m.share_token)).spot).toBe(100_000_000n);
        expect((await spot(d, BTC)).spot - btc.spot).toBeGreaterThanOrEqual((m.pool.base * 100_000_000n) / m.pool.shares);
        expect((await spot(d, USD)).spot - usd.spot).toBeGreaterThanOrEqual((m.pool.quote * 100_000_000n) / m.pool.shares);
        // HER LINE: what the shares were paid out of the pool, of each token, into the exchange balance.
        const got = { base: (await spot(d, BTC)).spot - btc.spot, quote: (await spot(d, USD)).spot - usd.spot };
        expect(rowsOf(await now(d.history(null, ["EXIT"], null, 1, null)))[0]).toMatchObject({ what: "EXIT", market: 1, token: BTC, amount: got.base, incoming: true, base: got.base, quote: got.quote, order: null }); // prettier-ignore
    });
    it("is priced from the product it keeps: a trade does not change it, an entry and an exit set it again", async () => {
        // (trades of one atom: the least a market order hands over is set to one atom)
        const d = dummy({ minTake: 1n });
        // 3 : 10 keeps 30 (no fee: the figures are the pool's alone)
        expect((await d.create_market(4, USD, 3n, 10n, 0)).state).toBe("APPLIED");
        const id = (await now(d.markets(100, null))).at(-1)!.id;
        const pool = async () => { const p = (await now(d.market(id)))!.pool; return [p.base, p.quote, p.shares]; }; // prettier-ignore
        const sell = { quote: 1n, base: 1_000_000_000n }, buy = { quote: 1_000_000_000n, base: 1n }; // prettier-ignore
        // one sold is paid 10 - ceil(30 / 4) = 2: the pool stands at 4 : 8, which is more than its product asks
        expect((await d.take(id, "SELL", 1n, sell, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([4n, 8n, 3n]);
        // one bought back costs ceil(30 / 3) - 8 = 2, from the product kept (from the reserves as they stand: ceil(8 / 3) = 3)
        expect((await d.take(id, "BUY", 1n, buy, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([3n, 10n, 3n]);
        // an entry sets it: 6 : 20 keeps 120, and one sold is paid 20 - ceil(120 / 7) = 2 (on the 30 of before: 15)
        expect((await d.enter_pool(id, 3n, 10n, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([6n, 20n, 6n]);
        expect((await d.take(id, "SELL", 1n, sell, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([7n, 18n, 6n]);
        // an exit sets it: half the shares take 3 and 9, 4 : 9 keeps 36, and one bought costs ceil(36 / 3) - 9 = 3 (on the 120 of before: 31)
        expect((await d.exit_pool(id, 3n, 0n, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([4n, 9n, 3n]);
        expect((await d.take(id, "BUY", 1n, buy, 0n)).state).toBe("APPLIED");
        expect(await pool()).toEqual([3n, 12n, 3n]);
    });
    it("a market is made by anybody: listed with an unnamed share token; a pool with none of a token and a twin are refused", async () => {
        const d = dummy(), count = (await now(d.markets(100, null))).length; // prettier-ignore
        expect(await d.create_market(4, USD, 0n, 10n, 3000)).toMatchObject({ state: "REFUSED", refused: "pool too small" });
        expect(await d.create_market(4, USD, 10n, 0n, 3000)).toMatchObject({ state: "REFUSED", refused: "pool too small" });
        // one atom of each is a pool: no whole token is asked for, and no number of atoms
        expect((await d.create_market(4, USD, 1n, 1n, 500)).state).toBe("APPLIED");
        expect((await now(d.markets(100, null))).at(-1)).toMatchObject({ fee_ppm: 500, pool: { base: 1n, quote: 1n, shares: 1n } });
        expect(await d.create_market(4, 4, 100_000_000n, 3_200_000n, 3000)).toMatchObject({ state: "REFUSED", refused: "same token" });
        expect((await d.create_market(4, USD, 100_000_000n, 3_200_000n, 3000)).state).toBe("APPLIED");
        const all = await now(d.markets(100, null)), m = all.at(-1)!; // prettier-ignore
        expect(all.length).toBe(count + 2);
        expect(m).toMatchObject({ fee_ppm: 3000, pool: { base: 100_000_000n, quote: 3_200_000n, shares: 100_000_000n } });
        // (the wallet knows a pool's shares by their issuer and their number, and by no name)
        expect((await spot(d, m.share_token)).token.name).toBe(`ex.#${m.share_token}`);
        expect((await spot(d, m.share_token)).spot).toBe(100_000_000n);
        expect(await d.create_market(USD, 4, 100_000_000n, 3_200_000n, 3000)).toMatchObject({ state: "REFUSED", refused: "market exists" });
    });
    it("a market keeps the short names its maker gave its two tokens, and one made with none has none; a name that is not one to eight capitals and digits is refused and nothing is made", async () => {
        const d = dummy(), before = await now(d.markets(100, null)); // prettier-ignore
        // (every sample market has its maker's two; the look-alike's maker called both USD)
        expect(before.map((m) => [m.base_name, m.quote_name])).toEqual([["BTC", "USD"], ["ETH", "USD"], ["PSI", "USD"], ["BTCUSD", "USD"], ["BTCS", "USD27"], ["USD", "USD"]]);
        for (const bad of ["", "btc", "BT C", "BTC-1", "ABCDEFGHI"]) {
            expect([bad, await d.create_market(4, 1, 100n, 100n, 700, { base: bad, quote: "PSI" })]).toEqual([bad, expect.objectContaining({ state: "REFUSED", refused: "bad name" })]);
            expect([bad, await d.create_market(4, 1, 100n, 100n, 700, { base: "ETH", quote: bad })]).toEqual([bad, expect.objectContaining({ state: "REFUSED", refused: "bad name" })]);
        }
        expect((await now(d.markets(100, null))).length).toBe(before.length);
        expect((await d.create_market(4, 1, 100n, 100n, 700, { base: "ETH2", quote: "ABCDEFGH" })).state).toBe("APPLIED");
        expect((await d.create_market(4, 1, 100n, 100n, 800)).state).toBe("APPLIED");
        expect((await now(d.markets(100, null))).slice(before.length).map((m) => [m.fee_ppm, m.base_name, m.quote_name])).toEqual([[700, "ETH2", "ABCDEFGH"], [800, "", ""]]);
    });
    it("on a network with no market the person has nothing at the exchange and the wallet lists their tokens; the first market is paid in from the wallet, and stands", async () => {
        const d = dummy({ markets: "none" });
        expect([await now(d.markets(100, null)), await now(d.balances(null)), await now(d.orders(null))]).toEqual([[], [], []]);
        const lines = async () => (await now(d.wallet_tokens))!.map((b) => [b.token.id, b.token.name, b.wallet, b.spot]);
        // (each by its handle, as the wallet writes it: the longest a handle can be among them)
        expect(await lines()).toEqual([[1, "psi", 500_000_000n, 0n], [2, "mybank.usd", 820_000_000n, 0n], [3, "bridge-a.btc-main", 25_000_000n, 0n], [9, "mybanc.usd", 640_000_000n, 0n], [10, "intercontinentalexchange+255.usd-savings-2027-a", 90_000_000n, 0n]]); // prettier-ignore
        // More than the wallet has: refused, and nothing has moved.
        expect(await d.create_market(1, USD, 500_000_001n, 2_500_000n, 1000)).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
        expect((await lines()).map((l) => l[2])).toEqual([500_000_000n, 820_000_000n, 25_000_000n, 640_000_000n, 90_000_000n]);
        expect((await d.create_market(1, USD, 10_000_000n, 2_500_000n, 1000)).state).toBe("APPLIED");
        const all = await now(d.markets(100, null));
        expect(all.map((m) => [m.base.id, m.quote.id, m.fee_ppm, m.pool.base, m.pool.quote])).toEqual([[1, USD, 1000, 10_000_000n, 2_500_000n]]);
        // What it took came out of the wallet; all of it is in the pool, and its shares are the person's.
        expect(readRows(await now(d.balances([1, USD]))).map((b) => [b.wallet, b.spot])).toEqual([[490_000_000n, 0n], [817_500_000n, 0n]]); // prettier-ignore
        expect((await spot(d, all[0].share_token)).spot).toBe(10_000_000n);
        // (Making a market is its pool's first entry: the line says what was paid into the pool, of each token.)
        const made = rowsOf(await now(d.history(null, null, null, 10, null)));
        expect(made.map((e) => [e.what, e.token, e.amount])).toEqual([["ENTER", 1, 10_000_000n], ["DEPOSIT", USD, 2_500_000n], ["DEPOSIT", 1, 10_000_000n]]); // prettier-ignore
        expect(made[0]).toMatchObject({ market: all[0].id, incoming: false, base: 10_000_000n, quote: 2_500_000n });
        // (The pair at that fee is there now.)
        expect(await d.create_market(USD, 1, 10_000_000n, 2_500_000n, 1000)).toMatchObject({ state: "REFUSED", refused: "market exists" });
    });
    it("a market of more than the exchange balance holds takes what that lacks from the wallet, and no more; a wallet not shown lists nothing", async () => {
        const d = dummy(), ETH = 4; // prettier-ignore
        // USD: 250,000,000 at the exchange and 820,000,000 in the wallet. ETH: 400,000,000 at the exchange, none in the wallet.
        expect(await d.create_market(ETH, USD, 400_000_001n, 300_000_000n, 3000)).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
        expect(await spot(d, USD)).toMatchObject({ wallet: 820_000_000n, spot: 250_000_000n });
        expect((await d.create_market(ETH, USD, 100_000_000n, 300_000_000n, 3000)).state).toBe("APPLIED");
        expect(await spot(d, USD)).toMatchObject({ wallet: 770_000_000n, spot: 0n });
        expect(await spot(d, ETH)).toMatchObject({ wallet: 0n, spot: 300_000_000n });

        const closed = dummy({ markets: "none", show: "nowallet" });
        expect(await now(closed.wallet_tokens)).toBeNull();
        await closed.request_read();
        expect((await now(closed.wallet_tokens))!.map((b) => b.token.id)).toEqual([1, 2, 3, 9, 10]);
    });
});

describe("live data, never asked for twice", () => {
    it("somebody else's trade is PUSHED to every open query it changes: book, trades, market, pool chart", async () => {
        const d = dummy(), seen = { book: 0, trades: 0, market: 0, pool: 0, orders: 0 }; // prettier-ignore
        const stops = [d.book(1)(() => seen.book++), d.trades(1, 10, null)(() => seen.trades++), d.market(1)(() => seen.market++), d.pool_history(1, 3600, 10, null)(() => seen.pool++), d.orders(null)(() => seen.orders++)];
        expect(seen).toEqual({ book: 1, trades: 1, market: 1, pool: 1, orders: 1 });
        const tape = (await now(d.trades(1, 1, null)))[0].seq;
        for (let i = 0; i < 30 && (await now(d.trades(1, 1, null)))[0].seq === tape; i++) d.tick_once();
        expect((await now(d.trades(1, 1, null)))[0].seq).not.toBe(tape);
        expect(seen.book).toBeGreaterThan(1);
        expect(seen.trades).toBeGreaterThan(1);
        expect(seen.market).toBeGreaterThan(1);
        expect(seen.pool).toBeGreaterThan(1);
        for (const stop of stops) stop();
    });
    it("somebody else's trade in the market and the way that are said (how a walk moves a price up, and back): six purchases there, then six sales, then a purchase, each the newest trade of that market and the way that was said, and no trade in another market", async () => {
        const d = dummy();
        const newest = async (market: number) => (await now(d.trades(market, 1, null)))[0];
        const other = (await newest(2)).seq, seen: unknown[] = []; // prettier-ignore
        // (a row of ways that trades whose way is drawn by lot would not take: such a trade leans back toward where the market began)
        const ways = [...Array<"BUY">(6).fill("BUY"), ...Array<"SELL">(6).fill("SELL"), "BUY" as const];
        for (const side of ways) {
            const was = (await newest(1)).seq;
            d.tick_once(1, side);
            const trade = await newest(1);
            seen.push([trade.seq !== was, trade.side]);
        }
        expect([seen, (await newest(2)).seq === other]).toEqual([ways.map((side) => [true, side]), true]);
    });
    it("not live: nothing is pushed for what others do; the person's own action, a newly opened query or Refresh reads it again", async () => {
        const d = dummy({ show: "busy" });
        expect(await now(d.stamp)).toMatchObject({ live: false });
        let pushed = 0, last = 0n; // prettier-ignore
        const stop = d.trades(1, 1, null)((t) => { pushed++; last = t[0].seq; }); // prettier-ignore
        const shown = last;
        for (let i = 0; i < 40; i++) d.tick_once();
        expect(pushed).toBe(1);
        // a navigation: a query newly opened reads what is
        const newest = (await now(d.trades(1, 1, null)))[0].seq;
        expect(newest).not.toBe(shown);
        expect(last).toBe(shown);
        d.refresh();
        expect(pushed).toBe(2);
        expect(last).toBe(newest);
        expect(await now(d.stamp)).toMatchObject({ live: false });
        for (let i = 0; i < 40; i++) d.tick_once();
        expect(pushed).toBe(2);
        // the person's own applied action reads the picture again too
        expect((await d.deposit(USD, 10_000n, "SPOT", null, false)).state).toBe("APPLIED");
        expect(pushed).toBe(3);
        stop();
    });
    it("held by the host: not live, with the host's words, and nothing pushed for what others do; the person's next action ends it, and then it is live", async () => {
        const d = dummy({ show: "held" });
        expect(await now(d.stamp)).toEqual({ block: expect.any(Number), live: false, reason: HELD_WORDS });
        let last = 0n;
        const stop = d.trades(1, 1, null)((t) => void (last = t[0].seq));
        const shown = last;
        for (let i = 0; i < 40; i++) d.tick_once();
        expect(last).toBe(shown);
        // THE PERSON'S NEXT ACTION HERE: what was held back is said, and the stamp is live, with no reason left on it.
        expect((await d.deposit(USD, 10_000n, "SPOT", null, false)).state).toBe("APPLIED");
        const newest = (await now(d.trades(1, 1, null)))[0].seq;
        expect([last === newest, newest === shown]).toEqual([true, false]);
        const after = await now(d.stamp);
        expect([after.live, "reason" in after]).toEqual([true, false]);
        // (And from then on what others do is pushed, as on any live view.)
        for (let i = 0; i < 40; i++) d.tick_once();
        expect(last).not.toBe(newest);
        stop();
    });
    it("markets come by id, a page at a time; the change shown is since 00:00 UTC (prev_close, day)", async () => {
        const d = dummy(), all = await now(d.markets(100, null)); // prettier-ignore
        expect(all.map((m) => m.id)).toEqual([1, 2, 3, 4, 5, 6]);
        expect((await now(d.markets(2, null))).map((m) => m.id)).toEqual([1, 2]);
        expect((await now(d.markets(2, "2"))).map((m) => m.id)).toEqual([3, 4]);
        expect((await now(d.markets(1000, null))).length).toBeLessThanOrEqual(100);
        const m = all[0], today = d.now() - (d.now() % 86400), days = await now(d.candles(1, 86400, 2, null)); // prettier-ignore
        expect(m.day).toEqual(days[0]);
        expect(m.day!.start).toBe(today);
        expect(m.prev_close).toEqual(days[1].close);
        expect((await now(d.side_pools_of(1, 100, null))).map((x) => x.id)).toEqual([4]);
    });
    it("pool history: worked-out fields, a point only where the pool changed, closed points fixed and the open one live", async () => {
        const d = dummy(), rows = (await now(d.pool_history(1, 3600, 500, null))) as PoolPoint[], m = (await now(d.market(1)))!; // prettier-ignore
        expect(rows.length).toBeGreaterThan(50);
        for (const r of rows) {
            expect(r.size_quote).toBe(2n * r.quote);
            expect(r.share_quote).toEqual({ quote: r.quote, base: r.shares });
            expect(r.share_base).toEqual({ quote: r.base, base: r.shares });
        }
        // newest first, and some intervals have no point
        expect(rows.every((r, i) => !i || r.start < rows[i - 1].start)).toBe(true);
        expect(rows.some((r, i) => i > 0 && rows[i - 1].start - r.start > 3600)).toBe(true);
        // the open point is the pool as it is now, fees beside the reserves included
        expect(rows[0]).toMatchObject({ base: m.pool.base + m.pool.fee_base, quote: m.pool.quote + m.pool.fee_quote, shares: m.pool.shares });
        expect((await now(d.pool_history(1, 3600, 5, rows[3].start))).map((r) => r.start)).toEqual(rows.slice(4, 9).map((r) => r.start));
        // a buy: its fee is quote, added to the open point; the closed ones stay as they were
        const fee = (await now(d.quote(limit("BUY", "64400", 5_000_000n), 0n))).fee;
        await d.take(1, "BUY", 5_000_000n, price("64400", "BUY"), 0n);
        const after = await now(d.pool_history(1, 3600, 500, null));
        expect(after[0].start).toBe(rows[0].start);
        expect(after[0].fee_quote - rows[0].fee_quote).toBe(fee);
        expect(after[0].fee_base).toBe(rows[0].fee_base);
        expect(after.slice(1)).toEqual(rows.slice(1));
    });
});

describe("the contract's shape", () => {
    it("a live query answers again at a change, and no more once stopped", async () => {
        const d = dummy(), seen: number[] = []; // prettier-ignore
        const stop = d.orders(null)((orders) => seen.push(orders.length));
        expect(seen).toEqual([4]);
        await d.place_limit(limit("BUY", "60000", 1_000_000n));
        expect(seen.at(-1)).toBe(5);
        stop();
        const calls = seen.length;
        await d.place_limit(limit("BUY", "60000", 1_000_000n));
        expect(seen.length).toBe(calls);
    });
    it("the exchange balance is what an order spends; the wallet is apart; a deposit moves between them", async () => {
        const d = dummy(), b = await spot(d, USD); // prettier-ignore
        expect(b).toMatchObject({ spot: 250_000_000n, wallet: 820_000_000n });
        expect((await d.deposit(USD, 10_000n, "SPOT", null, false)).state).toBe("APPLIED");
        expect(await spot(d, USD)).toMatchObject({ spot: 250_010_000n, wallet: 819_990_000n });
        expect((await d.withdraw(USD, 10_000n)).state).toBe("APPLIED");
        expect(await spot(d, USD)).toMatchObject({ spot: 250_000_000n, wallet: 820_000_000n });
        expect(await d.place_limit(limit("BUY", "60000", 100_000_000_000n))).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
    });
    it("history: final pages are asked for once through the page cache, and the tail is not kept", async () => {
        const d = dummy(), pages = new HistoryPages((m, before, last) => first(d.history(m, null, null, last, before)).then(rowsOf)); // prettier-ignore
        const tail = (await now(d.history(null, null, null, 25, null))) as Entry[];
        expect(tail.length).toBe(25);
        expect(d.asked.history).toEqual([]);
        const a = await pages.page(null, tail[24].seq, 25);
        expect(a.rows.length).toBe(25);
        expect(a.rows[0].seq < tail[24].seq).toBe(true);
        expect(a.final).toBe(true);
        expect((await pages.page(null, tail[24].seq, 25)).rows).toBe(a.rows);
        expect(d.asked.history.length).toBe(1);
        await pages.page(null, a.older!, 25);
        expect(d.asked.history.length).toBe(2);
    });
    it("`network`: the flags are a network's (the live hooks' own: hooks-live.test.ts holds those to the same), over the same figures; the first market's margin is open and no other's", async () => {
        const d = dummy({ margin: "long", network: true });
        expect(await now(d.features)).toEqual({ stage2: false, margin: true, margin_level: true, order_most: true, profit: true });
        expect([(await now(d.margin_market(1)))?.open, (await now(d.margin_market(2)))?.open, (await now(dummy({ network: true }).margin_market(1)))?.open]).toEqual([true, false, undefined]);
        // (without the option: the mock-up's own flags, stage 2 with them)
        expect((await now(dummy({ margin: "long" }).features)).stage2).toBe(true);
        // (the sample page of a margin state opens its form on Margin; a page that shows none does not say so, and a network's flags never do)
        expect([(await now(dummy({ margin: "long" }).features)).margin_first, (await now(dummy({}).features)).margin_first]).toEqual([true, undefined]);
    });
    it("`stops`: the Stop order type's own flag is on and nothing else of stage 2 is, and the sample stop is there with it and not without; with `network` it joins a network's flags", async () => {
        expect(await now(dummy({ stops: true }).features)).toEqual({ stage2: false, lending: false, stops: true });
        expect(await now(dummy({ network: true, stops: true }).features)).toEqual({ stage2: false, margin: true, margin_level: true, order_most: true, profit: true, stops: true });
        expect([(await now(dummy({ stops: true }).stops(null))).length, (await now(dummy({}).stops(null))).length]).toEqual([1, 0]);
    });
    it("with stage 2 off nothing of margin answers: queries are empty and intents say margin not open", async () => {
        const d = dummy();
        expect(await now(d.features)).toEqual({ stage2: false, lending: false, stops: false });
        expect([await now(d.margin_market(1)), await now(d.lending_market(1)), await now(d.positions(null)), await now(d.margin_move(1, USD, 1n, "MARGIN", "SPOT"))]).toEqual([null, null, [], null]);
        expect(await now(d.order_extras)).toEqual([]);
        for (const r of [await d.to_margin(1, USD, 1n), await d.to_spot(1, USD, 1n), await d.withdraw_margin(1, USD, 1n), await d.deposit(USD, 1n, "MARGIN", 1, false)]) expect(r).toMatchObject({ state: "REFUSED", refused: "margin not open" });
        expect(await now(d.quote(limit("BUY", "60000", 1_000_000n, { mode: "MARGIN" }), null))).toMatchObject({ refused: "margin not open" });
        expect(await now(d.quote(limit("BUY", "60000", 1_000_000n, { kind: "LEND" }), null))).toMatchObject({ refused: "bad kind" });
        expect((await now(d.orders(null))).every((o) => o.kind !== "LEND")).toBe(true);
    });
    it("with stage 2 on and no state of the margin account asked for, lending and stops are there and nothing of margin is: its queries are empty and every way into a margin account says margin not open", async () => {
        const d = dummy({ stage2: true });
        expect(await now(d.features)).toEqual({ stage2: true, lending: true, stops: true });
        expect([(await now(d.lending_market(1)))?.id, (await now(d.orders(null))).some((o) => o.kind === "LEND"), (await now(d.stops(null))).length]).toEqual([1, true, 1]);
        expect([await now(d.margin_market(1)), await now(d.positions(null)), await now(d.margin_move(1, USD, 1n, "MARGIN", "SPOT"))]).toEqual([null, [], null]);
        for (const r of [await d.to_margin(1, USD, 1n), await d.to_spot(1, USD, 1n), await d.withdraw_margin(1, USD, 1n), await d.deposit(USD, 1n, "MARGIN", 1, false)]) expect(r).toMatchObject({ state: "REFUSED", refused: "margin not open" });
        expect(await now(d.quote(limit("BUY", "60000", 1_000_000n, { mode: "MARGIN" }), null))).toMatchObject({ refused: "margin not open" });
    });
    it("a margin account takes a deposit and lets go only of what may move", async () => {
        // (0.1 BTC held against 4,000 USD owed: what is over 1.25 times the loan may leave, and no more)
        const d = dummy({ margin: "long" });
        const held = async () => readRows(await now(d.positions(1)))[0].held.base;
        const had = await held(), movable = (await now(d.margin_move(1, BTC, 1n, "MARGIN", "SPOT")))!.most!; // prettier-ignore
        expect(movable).toBeGreaterThan(0n);
        expect(movable).toBeLessThan(had);
        expect(await d.to_spot(1, BTC, movable + 1000n)).toMatchObject({ state: "REFUSED", refused: "would breach maintenance margin" });
        expect(await d.withdraw_margin(1, BTC, movable + 1000n)).toMatchObject({ state: "REFUSED", refused: "would breach maintenance margin" });
        expect((await d.to_spot(1, BTC, movable / 2n)).state).toBe("APPLIED");
        expect(await held()).toBe(had - movable / 2n);
        expect((await d.deposit(BTC, 1_000_000n, "MARGIN", 1, false)).state).toBe("APPLIED");
        expect(await held()).toBe(had - movable / 2n + 1_000_000n);
    });
});

describe("the sample market's pace", () => {
    it("is once a second where the address says nothing, the address's own number otherwise and never under 200 ms; off, it stands still", () => {
        expect([pace(null), pace(""), pace("off"), pace("500"), pace("3000"), pace("199"), pace("0"), pace("-40"), pace("soon")]).toEqual([1000, 1000, 0, 500, 3000, 200, 200, 200, 1000]);
    });
    it("at that pace others trade: after twenty seconds the markets stand as after twenty trades of others, and not as they began", async () => {
        vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
        try {
            const paced = dummy({ tick: pace(null) }), twin = dummy(), still = dummy(); // prettier-ignore
            const pools = async (d: Dummy) => (await now(d.markets(100, null))).map((m) => [m.id, m.pool.base, m.pool.quote]);
            await vi.advanceTimersByTimeAsync(20_000);
            for (let i = 0; i < 20; i++) twin.tick_once();
            expect(await pools(paced)).toEqual(await pools(twin));
            expect(await pools(twin)).not.toEqual(await pools(still));
        } finally {
            vi.useRealTimers();
        }
    });
});
