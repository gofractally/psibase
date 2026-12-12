// THE ONE BALANCE and what makes it spendable (Amendment 15; the owner:
// "keep it simple, passive"): nothing is claimed by a person. Under a
// build that collects by itself the plugin sends nothing extra; under a
// build from before, the plugin puts claims in front, out of sight.
import { describe, expect, it } from "vitest";

import { type MockPlugin, seeded } from "../mock/plugin";
import { claimsFor, orderWords, pays, usable } from "./funds";
import type { Order } from "./plugin";
import { Store } from "./store";

const BASE = 1;
const QUOTE = 2;

/** Alice's page over the mock; her ask (and bob's) filled by carol, so that her order has proceeds in the quote token. */
const filled = async (collects: boolean) => {
    const plugin = seeded(4);
    const s = plugin.service;
    s.collects = collects;
    plugin.signIn("alice");
    const store = new Store();
    store.frame = () => undefined;
    const totals: bigint[] = [];
    plugin.on("block", ({ delta }) => {
        store.applyDelta(delta);
        totals.push(store.usable(QUOTE).total);
    });
    let resets = 0;
    const load = async () => {
        store.setEntered(await plugin.call("enter", { market: 1 }));
        store.setMine(await plugin.call("mine", { market: 1 }));
    };
    plugin.on("reset", () => {
        resets += 1;
        void load();
    });
    await load();
    // Somebody else buys through the asks: alice's ask at 802 is filled.
    s.take("carol", 1, 0, 3_000_000n, null, false);
    const ask = [...store.orders.values()].find((o) => o.side === 1)!;
    return { plugin, s, store, totals, ask, resets: () => resets, load };
};

describe("the one balance", () => {
    it("is the stored balance plus what the orders have earned; an ended order's remainder comes back too", () => {
        const markets = new Map([[1, { base: BASE, quote: QUOTE }]]);
        const order = (part: Partial<Order>): Order => ({ id: 1, market: 1, side: 1, m: 800, x: -3, generation: 0, taken: "0", remaining: "0", claimable: "0", closed: false, gone: false, ...part });
        const orders = [order({ id: 1, claimable: "500", remaining: "70" }), order({ id: 2, side: 0, claimable: "9", remaining: "300" }), order({ id: 3, claimable: "20", remaining: "40", closed: true })];
        const balances = new Map([[QUOTE, "1000"]]);
        // Quote: 1000 stored + 500 and 20 earned by the asks (the bid's 300 is still offered, not usable).
        expect(usable(QUOTE, balances, orders, markets)).toEqual({ stored: 1000n, fromOrders: 520n, total: 1520n });
        // Base: nothing stored + 9 earned by the bid + 40 that comes back from the ended ask.
        expect(usable(BASE, balances, orders, markets)).toEqual({ stored: 0n, fromOrders: 49n, total: 49n });
        expect(pays(orders[2], markets.get(1)!)).toEqual([
            [QUOTE, 20n],
            [BASE, 40n],
        ]);
        expect(orderWords(order({ remaining: "5" })).status).toBe("open");
        expect(orderWords(order({ remaining: "5", claimable: "1" }))).toEqual({ filled: 1n, left: 5n, status: "partly filled" });
        expect(orderWords(order({ taken: "4", claimable: "1" }))).toEqual({ filled: 5n, left: 0n, status: "filled" });
        expect(orderWords(order({ remaining: "5", closed: true })).status).toBe("ended");
        // The twin of the plugin's rule: the largest first, enough to cover, none if covered.
        expect(claimsFor([[QUOTE, 1000n]], balances, orders, markets)).toEqual([]);
        expect(claimsFor([[QUOTE, 1001n]], balances, orders, markets)).toEqual([1]);
        expect(claimsFor([[QUOTE, 1501n]], balances, orders, markets)).toEqual([1, 3]);
        expect(claimsFor([[QUOTE, null]], balances, orders, markets)).toEqual([1, 3]);
        expect(claimsFor([[BASE, 1n]], balances, orders, markets)).toEqual([3]);
        expect(claimsFor([[BASE, 41n]], balances, orders, markets)).toEqual([3, 2]);
    });

    it("shows a fill as usable at once, and does not move when an action only collects (Amendment 15, P8)", async () => {
        const { plugin, s, store, totals, ask } = await filled(true);
        const before = store.usable(QUOTE);
        expect(before.fromOrders).toBeGreaterThan(0n);
        expect(before.fromOrders).toBe(BigInt(store.orders.get(ask.id)!.claimable));
        // An action of alice's that needs no funds of the quote token: the service collects her page first.
        totals.length = 0;
        await plugin.call("join", { market: 1, shares: "0" }).catch(() => undefined); // refused (zero): nothing happens
        s.deposit("alice", BASE, 1n);
        const after = store.usable(QUOTE);
        expect(after.stored).toBe(before.stored + before.fromOrders);
        expect(after.fromOrders).toBe(0n);
        expect(after.total).toBe(before.total);
        // And at no moment in between was another figure shown.
        expect(totals.length).toBeGreaterThan(0);
        expect(new Set(totals)).toEqual(new Set([before.total]));
    });

    it("a build that collects by itself: the proceeds are spent with NOTHING sent in front, and the plugin never claims", async () => {
        const { plugin, s, store } = await filled(true);
        const spendable = store.usable(QUOTE);
        const sent = s.transactions.length;
        // A buy order of everything usable: more than is stored.
        await plugin.call("place", { market: 1, side: 0, m: 790, x: -3, amount: `${spendable.total}` });
        expect(plugin.sent.claims).toEqual([]);
        expect(s.transactions.slice(sent)).toEqual([1]);
        expect(store.usable(QUOTE).total).toBe(0n);
        expect(store.balances.get(QUOTE) ?? "0").toBe("0");
    });

    it("a build from before: the claims go in front, in the same transaction, out of sight", async () => {
        const { plugin, s, store, ask } = await filled(false);
        const spendable = store.usable(QUOTE);
        expect(spendable.fromOrders).toBeGreaterThan(0n);
        const sent = s.transactions.length;
        await plugin.call("place", { market: 1, side: 0, m: 790, x: -3, amount: `${spendable.total}` });
        expect(plugin.sent.claims).toEqual([ask.id]);
        expect(s.transactions.slice(sent)).toEqual([2]);
        expect(store.usable(QUOTE).total).toBe(0n);
        // Covered by what is stored: nothing in front.
        s.deposit("alice", QUOTE, 50_000n);
        await plugin.call("withdraw", { token: QUOTE, amount: "50000" });
        expect(plugin.sent.claims).toEqual([]);
    });

    it("a build from before, a view a moment old (the same account claimed on another device): read again, sent once more", async () => {
        const { plugin, s, store, ask, resets } = await filled(false);
        const spendable = store.usable(QUOTE);
        // The other device's claim; this plugin has not heard of it yet.
        plugin.deaf = true;
        s.claim("alice", ask.id);
        await plugin.call("place", { market: 1, side: 0, m: 790, x: -3, amount: `${spendable.total}` });
        expect(plugin.sent.rereads).toBe(1);
        expect(plugin.sent.claims).toEqual([]);
        expect(resets()).toBe(1);
        expect(s.balance("alice", QUOTE)).toBe(0n);
        // If the funds then do not cover, the service says so in its words (the page: "Not enough in your trading balance").
        plugin.deaf = true;
        s.take("carol", 1, 0, 2_000_000n, null, false);
        await expect(plugin.call("withdraw", { token: QUOTE, amount: "999999999999999" })).rejects.toThrow("insufficient balance");
    });

    it("Max withdraws the one balance and leaves nothing behind", async () => {
        for (const collects of [true, false]) {
            const { plugin, s, store } = await filled(collects);
            const all = store.usable(QUOTE).total;
            expect(all).toBeGreaterThan(BigInt(store.balances.get(QUOTE) ?? "0"));
            await plugin.call("withdraw", { token: QUOTE, amount: `${all}` });
            expect(s.balance("alice", QUOTE)).toBe(0n);
            expect(store.usable(QUOTE).total).toBe(0n);
        }
    });
});

const manyOrders = (plugin: MockPlugin, count: number) => {
    // (Bids far under the market, each at a price of its own.)
    for (let i = 0; i < count; i++) plugin.service.place("alice", 1, 0, 520 + i, -4, 20_000n);
};

describe("Cancel all orders", () => {
    it("a build with `cancelAll`: one action, every order of the market, what they held back in the balance", async () => {
        const { plugin, s, store } = await filled(true);
        manyOrders(plugin, 20);
        const held = store.orderIds.length;
        expect(held).toBeGreaterThanOrEqual(20);
        const before = s.transactions.length;
        const answer = await plugin.call("cancel_all", {});
        expect(answer).toMatchObject({ cancelled: held, left: 0 });
        expect(store.orderIds.length).toBe(0);
        expect(s.transactions.length).toBe(before);
        expect(store.usable(QUOTE).fromOrders).toBe(0n);
        expect(await plugin.call("cancel_all", {})).toMatchObject({ cancelled: 0, left: 0 });
    });

    it("a build from before: the cancels themselves, sixteen to a transaction, until none is left", async () => {
        const { plugin, s, store } = await filled(false);
        manyOrders(plugin, 20);
        const before = s.transactions.length;
        const held = store.orderIds.length;
        expect(held).toBeGreaterThan(16);
        const first = await plugin.call("cancel_all", {});
        expect(first).toMatchObject({ cancelled: 16, left: held - 16 });
        const second = await plugin.call("cancel_all", {});
        expect(second).toMatchObject({ cancelled: held - 16, left: 0 });
        expect(s.transactions.slice(before)).toEqual([16, held - 16]);
        expect(store.orderIds.length).toBe(0);
    });
});

describe("the mock follows Amendment 15", () => {
    it("an order has its page; the 257th order is refused in the standard's words", async () => {
        const { plugin, s } = await filled(true);
        const me = s.me("alice", "alice");
        expect(me.orders(1, 5).edges.every((e) => (e.node as { page?: number }).page === 0)).toBe(true);
        const has = () => [...s.orders.values()].filter((o) => o.owner === "alice").length;
        // (The first of these collects her page, which takes her filled order away: so until there are 256.)
        manyOrders(plugin, 250);
        for (let i = 0; has() < 256; i++) s.place("alice", 1, 0, 520 + i, -6, 20_000n);
        expect(has()).toBe(256);
        expect(() => s.place("alice", 1, 0, 600, -5, 20_000n)).toThrow("too many orders");
        expect([...s.orders.values()].filter((o) => o.owner === "alice" && o.page === 7).length).toBe(32);
    });
    it("a claim never answers `nothing done`, and the page never sends one", async () => {
        const { s, store } = await filled(true);
        const bid = [...store.orders.values()].find((o) => o.side === 0)!;
        expect(() => s.claim("alice", bid.id)).not.toThrow();
        s.collects = false;
        expect(() => s.claim("alice", bid.id)).toThrow("nothing done");
    });
});
