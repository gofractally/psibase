import { describe, expect, it } from "vitest";

import type { Delta, Entered, Level, Mine, Order } from "./plugin";
import { type Dirty, Store } from "./store";

const level = (side: number, m: number, remaining: string, gone = false): Level => ({ market: 1, side, m, x: -3, generation: 0, remaining, gone });
const order = (id: number | string, remaining: string, claimable: string, gone = false): Order => ({ id: id as number, market: 1, side: 1, m: 801, x: -3, generation: 0, taken: "0", remaining, claimable, closed: false, gone });
const delta = (part: Partial<Delta>): Delta => ({ block: 9, time: 0, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [], ...part });

const entered: Entered = {
    block: 5,
    markets: [{ id: 1, base: 1, quote: 2, pool_base: "1000", pool_quote: "2000", shares: "1000", fee_base: "0", fee_quote: "0", bid_m: 0, bid_x: 0, bid_known: false, ask_m: 0, ask_x: 0, ask_known: false }],
    more_markets: false,
    market: 1,
    tokens: [],
    bids: [level(0, 799, "10"), level(0, 798, "20")],
    more_bids: false,
    asks: [level(1, 801, "30"), level(1, 802, "40")],
    more_asks: false,
    trades: [],
};
const mine: Mine = { block: 5, user: "alice", market: 1, balances: [{ token: 1, amount: "7" }], shares: [], orders: [order(3, "30", "0"), order(8, "5", "1")], more_orders: false, tokens: [], all_orders: false, collects: false };

const loaded = () => {
    const store = new Store();
    const frames: (() => void)[] = [];
    store.frame = (run) => frames.push(run);
    const seen: Dirty[] = [];
    store.onFlush((d) => seen.push(d));
    store.setEntered(entered);
    store.setMine(mine);
    frames.splice(0).forEach((run) => run());
    seen.length = 0;
    return { store, frames, seen };
};

describe("the handler of the plugin's block event", () => {
    it("puts a changed row over the one held, and notes only its key", () => {
        const { store, frames, seen } = loaded();
        const held = store.sides[1].rows.get(61 * 1024 + 801)!;
        store.applyDelta(delta({ levels: [level(1, 801, "12")], orders: [order("3", "12", "18")] }));
        expect(store.sides[1].rows.get(61 * 1024 + 801)).toBe(held);
        expect(held.remaining).toBe("12");
        expect(store.orders.get(3)!.claimable).toBe("18");
        expect(store.block).toBe(9);
        // One frame for the block, whatever it carried.
        expect(frames.length).toBe(1);
        frames[0]();
        expect(seen.length).toBe(1);
        expect(seen[0].levels).toEqual([[], [61 * 1024 + 801]]);
        expect(seen[0].levelsMoved).toEqual([false, false]);
        expect(seen[0].orders).toEqual([3]);
        expect(seen[0].ordersMoved).toBe(false);
    });

    it("several blocks before a frame are one render", () => {
        const { store, frames, seen } = loaded();
        for (let i = 0; i < 5; i++) store.applyDelta(delta({ block: 10 + i, levels: [level(0, 799, String(i))] }));
        expect(frames.length).toBe(1);
        frames[0]();
        expect(seen.length).toBe(1);
        expect(store.sides[0].rows.get(61 * 1024 + 799)!.remaining).toBe("4");
    });

    it("keeps each side sorted best first as levels come and go", () => {
        const { store } = loaded();
        store.applyDelta(delta({ levels: [level(0, 800, "1"), level(0, 797, "1"), level(1, 803, "1"), level(1, 800, "1"), level(0, 798, "0", true), level(1, 999, "0", true)] }));
        expect(store.sides[0].keys.map((k) => k % 1024)).toEqual([800, 799, 797]);
        expect(store.sides[1].keys.map((k) => k % 1024)).toEqual([800, 801, 802, 803]);
        expect(store.dirty.levelsMoved).toEqual([true, true]);
    });

    it("an order comes, changes and goes; a zero balance leaves; trades are newest first", () => {
        const { store } = loaded();
        store.applyDelta(delta({ orders: [order(11, "9", "0"), order(5, "2", "0"), order(8, "0", "0", true)], balances: [{ token: 1, amount: "0" }, { token: 2, amount: "44" }] }));
        expect(store.orderIds).toEqual([3, 5, 11]);
        expect([...store.balances]).toEqual([[2, "44"]]);
        const trade = (base: string) => ({ market: 1, side: 0, base, quote: "1", fee: "0", pool_base: "0", legs: 1, block: 9, time: 0 });
        store.applyDelta(delta({ trades: [trade("1"), trade("2")] }));
        expect(store.trades.map((t) => t.base)).toEqual(["2", "1"]);
        // Another market's level is not this view's book. Another market's ORDER (the plugin sends it where it holds
        // every market's) is held: it counts for the one balance and is in the account's list, not in this market's.
        store.markets.set(2, { ...entered.markets[0], id: 2, base: 3, quote: 2 });
        store.applyDelta(delta({ levels: [{ ...level(0, 900, "1"), market: 2 }], orders: [{ ...order(50, "1", "6"), market: 2 }] }));
        expect(store.sides[0].keys.length).toBe(2);
        expect(store.orders.has(50)).toBe(true);
        expect(store.orderIds).toEqual([3, 5, 11]);
        expect(store.allOrders().map((o) => o.id)).toEqual([50, 11, 5, 3]);
        // (An ask of market 2 earns its quote token, 2: six atoms more to trade with, whichever market is open.)
        expect(store.usable(2).total).toBe(44n + 6n);
        expect(store.reserved(3)).toBe(1n);
        store.applyDelta(delta({ orders: [{ ...order(50, "0", "0", true), market: 2 }] }));
        expect(store.orders.has(50)).toBe(false);
        expect(store.orderIds).toEqual([3, 5, 11]);
    });

    it("the orders an action's settling touched are applied by id, whatever order they come in (note 3 to Amendment 15, point 68)", () => {
        // Pages collected from the turn on (5, 6, then 0): the orders of the later pages come first.
        const changed = [order(193, "7", "0"), order(194, "0", "0", true), order(225, "1", "0"), order(3, "30", "0"), order(8, "0", "0", true)];
        const held = [order(193, "7", "2"), order(194, "4", "1"), order(225, "1", "9")];
        const one = loaded().store;
        const other = loaded().store;
        for (const store of [one, other]) store.applyDelta(delta({ block: 8, orders: held.map((o) => ({ ...o })) }));
        one.applyDelta(delta({ orders: changed.map((o) => ({ ...o })) }));
        other.applyDelta(delta({ orders: [...changed].sort((a, b) => a.id - b.id).map((o) => ({ ...o })) }));
        expect(one.orderIds).toEqual([3, 193, 225]);
        expect(one.orderIds).toEqual(other.orderIds);
        expect([...one.orders.values()].sort((a, b) => a.id - b.id)).toEqual([...other.orders.values()].sort((a, b) => a.id - b.id));
    });

    it("an action that only settled orders does not move the one balance (Amendment 15, P8)", () => {
        const { store, frames, seen } = loaded();
        // Order 8 (an ask: it earns token 2) has 1 to be paid; the stored balance of token 2 is 0.
        expect([store.usable(2).stored, store.usable(2).fromOrders, store.usable(2).total]).toEqual([0n, 1n, 1n]);
        const totals: bigint[] = [];
        store.onFlush(() => totals.push(store.usable(2).total));
        // The service settles it in an action of the account's that spends nothing of token 2: ONE message carries
        // the order (nothing more to be paid) and the balance (what it was paid).
        store.applyDelta(delta({ orders: [{ ...order(8, "5", "0"), taken: "1" }], balances: [{ token: 2, amount: "1" }] }));
        expect([store.usable(2).stored, store.usable(2).fromOrders, store.usable(2).total]).toEqual([1n, 0n, 1n]);
        frames.splice(0).forEach((run) => run());
        // A view is told once, after both: it never sees the balance without the order or the order without the balance.
        expect(seen.length).toBe(1);
        expect(totals).toEqual([1n]);
        // And it is no news for the person: nothing was filled by this.
        expect(store.notes).toEqual([]);
    });

    it("what a person is told in passing: a fill by somebody else, a cancel, a deposit", () => {
        const { store } = loaded();
        // Somebody's trade fills order 3 in part: its proceeds grow by 12.
        store.applyDelta(delta({ orders: [order(3, "18", "12")] }));
        expect(store.notes.map((n) => [n.what, n.what === "filled" && `${n.gained}`, n.what === "filled" && n.done])).toEqual([["filled", "12", false]]);
        // Then all of it.
        store.applyDelta(delta({ orders: [order(3, "0", "30")] }));
        expect(store.notes.at(-1)).toMatchObject({ what: "filled", gained: 18n, done: true });
        // The account's own cancel and deposit come as their history entries, with the block they came in.
        const entry = (kind: number) => ({ market: kind === 6 ? 1 : 0, kind, token: 1, amount: "5", base: "0", quote: "0", fee: "0", order: kind === 6 ? 8 : 0, time: 0, block: 0 });
        store.applyDelta(delta({ block: 12, activity: [entry(6), entry(0), entry(5)] }));
        expect(store.notes.slice(2).map((n) => n.what)).toEqual(["cancelled", "deposit"]);
        expect(store.activity.map((a) => a.block)).toEqual([12, 12, 12]);
        expect(store.activityCount).toBe(3);
    });

    it("a visitor holds nothing of an account's", () => {
        const store = new Store();
        store.frame = () => undefined;
        store.setEntered(entered);
        store.applyDelta(delta({ orders: [order(1, "1", "1")], balances: [{ token: 1, amount: "5" }] }));
        expect(store.orders.size).toBe(0);
        expect(store.balances.size).toBe(0);
    });
});
