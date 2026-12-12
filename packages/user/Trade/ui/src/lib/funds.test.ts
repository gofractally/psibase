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
        await plugin.call("join", { market: 1, shares: "0", deposit_base: "0", deposit_quote: "0", back: "" }).catch(() => undefined); // refused (zero): nothing happens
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
        const answer = await plugin.call("cancel_all", { market: 1 });
        expect(answer).toMatchObject({ cancelled: held, left: 0 });
        expect(store.orderIds.length).toBe(0);
        expect(s.transactions.length).toBe(before);
        expect(store.usable(QUOTE).fromOrders).toBe(0n);
        expect(await plugin.call("cancel_all", { market: 1 })).toMatchObject({ cancelled: 0, left: 0 });
    });

    it("a build from before: the cancels themselves, sixteen to a transaction, until none is left", async () => {
        const { plugin, s, store } = await filled(false);
        manyOrders(plugin, 20);
        const before = s.transactions.length;
        const held = store.orderIds.length;
        expect(held).toBeGreaterThan(16);
        const first = await plugin.call("cancel_all", { market: 1 });
        expect(first).toMatchObject({ cancelled: 16, left: held - 16 });
        const second = await plugin.call("cancel_all", { market: 1 });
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

describe("the account's orders of every market (Amendment 16, R1), and a build without it", () => {
    /** Alice's page on market 1, with an ask of hers in market 2 (GOLD / USD) that carol then buys from. */
    const elsewhere = async (mode: "sixteen" | "fifteen" | "before") => {
        const plugin = seeded(4);
        const s = plugin.service;
        s.collects = mode !== "before";
        s.sixteen = mode === "sixteen";
        s.deposit("alice", 3, 50_000_000n);
        // (An ask at a price of its own, between bob's two lowest: the second best seller of market 2.)
        const order = s.place("alice", 2, 1, 775, -5, 5_000_000n);
        plugin.signIn("alice");
        const store = new Store();
        store.frame = () => undefined;
        plugin.on("block", ({ delta }) => store.applyDelta(delta));
        store.setEntered(await plugin.call("enter", { market: 1 }));
        const asked = s.requests.personal;
        const mine = await plugin.call("mine", { market: 1 });
        store.setMine(mine);
        return { plugin, s, store, order, mine, asked };
    };

    it("a build with R1: one read holds them all; a fill in a market that is not open is usable at once", async () => {
        const { s, store, order, mine, asked } = await elsewhere("sixteen");
        expect(mine.all_orders && mine.collects && store.wholeOrders).toBe(true);
        expect(s.requests.personal - asked).toBe(1);
        expect(store.orders.get(order)?.market).toBe(2);
        expect(store.orderIds.includes(order)).toBe(false);
        expect(store.reserved(3)).toBe(5_000_000n);
        const before = store.usable(QUOTE).total;
        s.take("carol", 2, 0, 3_000_000n, null, false);
        const earned = BigInt(store.orders.get(order)!.claimable);
        expect(earned).toBeGreaterThan(0n);
        expect(store.usable(QUOTE).total).toBe(before + earned);
        expect(store.notes.some((n) => n.what === "filled" && n.order.id === order)).toBe(true);
        // And it can be spent as shown, from the market that is open: an order of all of it.
        const all = store.usable(QUOTE).total;
        s.place("alice", 1, 0, 520, -4, all);
        expect(store.usable(QUOTE).total).toBe(0n);
    });

    for (const mode of ["fifteen", "before"] as const) {
        it(`a build ${mode === "fifteen" ? "with Amendment 15 and without 16" : "from before Amendment 15"}: the open market's first; the others asked each in turn, then all are followed`, async () => {
            const { plugin, s, store, order, mine, asked } = await elsewhere(mode);
            expect(mine.all_orders).toBe(false);
            expect(mine.collects).toBe(mode === "fifteen");
            expect(store.wholeOrders).toBe(false);
            expect(store.orders.has(order)).toBe(false);
            // (The first read was refused once for the fields this build lacks, and asked again.)
            expect(s.requests.personal - asked).toBe(2);
            const before = s.requests.personal;
            const others = await plugin.call("other_orders", {});
            store.addOrders(others.orders, others.whole);
            // One personal request for each OTHER market: two here.
            expect(s.requests.personal - before).toBe(s.markets.length - 1);
            expect(others.whole && store.wholeOrders).toBe(true);
            expect(store.orders.get(order)?.market).toBe(2);
            const total = store.usable(QUOTE).total;
            s.take("carol", 2, 0, 3_000_000n, null, false);
            expect(store.usable(QUOTE).total).toBe(total + BigInt(store.orders.get(order)!.claimable));
            // Asked again, nothing more is read.
            expect((await plugin.call("other_orders", {})).whole).toBe(true);
            expect(s.requests.personal - before).toBe(s.markets.length - 1);
        });
    }

    it("too many markets to ask each: not asked, and the page knows its figures are of the open market", async () => {
        const { plugin, s, store } = await elsewhere("fifteen");
        for (let i = 0; i < 8; i++) s.create("bob", 1, 2, 1_000_000n, 100_000_000n);
        const before = s.requests.personal;
        const others = await plugin.call("other_orders", {});
        store.addOrders(others.orders, others.whole);
        expect(s.requests.personal).toBe(before);
        expect(others.whole || store.wholeOrders).toBe(false);
    });

    it("Cancel all orders of every market: the service's one action with market 0", async () => {
        const { plugin, s, store, order } = await elsewhere("sixteen");
        expect(store.orders.size).toBeGreaterThan(1);
        const answer = await plugin.call("cancel_all", { market: 0 });
        expect(answer.left).toBe(0);
        expect(store.orders.size).toBe(0);
        expect(s.orders.has(order)).toBe(false);
        expect([...s.orders.values()].some((o) => o.owner === "alice")).toBe(false);
    });

    it("the history over every market (R3), with each entry's block (R2); a build without says so", async () => {
        const { plugin } = await elsewhere("sixteen");
        const all = await plugin.call("activity", { after: "" });
        expect(all.unavailable).toBe(false);
        expect(all.rows[0]).toMatchObject({ market: 2, kind: 5 });
        expect(all.rows.every((a) => a.block > 0)).toBe(true);
        expect(new Set(all.rows.map((a) => a.market)).size).toBeGreaterThan(1);
        const old = await elsewhere("fifteen");
        expect((await old.plugin.call("activity", { after: "" })).unavailable).toBe(true);
        expect((await old.plugin.call("history", { market: 2, after: "" })).rows[0]).toMatchObject({ market: 2, kind: 5, block: 0 });
    });

    it("every market's best prices (R4): read once, then kept by the levels' events where they suffice", async () => {
        const { plugin, s, store } = await elsewhere("sixteen");
        expect(store.markets.get(2)).toMatchObject({ bid_known: false, ask_known: false });
        const got = await plugin.call("spreads", {});
        store.setMarkets(got.markets);
        expect(got.unavailable).toBe(false);
        const m2 = () => store.markets.get(2)!;
        // (Bob's ask at 774 is the best seller, alice's at 775 the next; bob's bids start at 770.)
        expect([m2().bid_m, m2().bid_known, m2().ask_m, m2().ask_known]).toEqual([770, true, 774, true]);
        // A better bid in a market that is not open: its row comes by the event.
        s.place("bob", 2, 0, 771, -5, 5_000_000n);
        expect(m2().bid_m).toBe(771);
        // The best seller's level goes: the next is not known to the page until it reads again.
        s.cancel("bob", [...s.orders.values()].find((o) => o.owner === "bob" && o.market === 2 && o.side === 1 && o.m === 774)!.id);
        expect([m2().ask_m, m2().ask_known]).toEqual([0, false]);
        store.setMarkets((await plugin.call("spreads", {})).markets);
        expect([m2().ask_m, m2().ask_known]).toEqual([775, true]);
        // An empty side is known to be empty (market 3 has no buyer).
        expect(store.markets.get(3)).toMatchObject({ bid_m: 0, bid_known: true, ask_known: true });
        // A build without the fields: said, and nothing is known.
        const old = await elsewhere("fifteen");
        expect(await old.plugin.call("spreads", {})).toMatchObject({ unavailable: true });
    });
});
