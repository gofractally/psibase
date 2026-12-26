// THE LIVE HOOKS over a plugin played here. What the plugin answers is NOT made up: it is the bytes the real
// plugin answered each of the page's own query files with (../client-plugin/tests/page.rs writes
// queries/answers.fixture.json, and fails when the plugin answers otherwise), read here with the queries as the
// page's build prepares them. So: the request bytes the hooks send are the ones the plugin was asked with, and
// the shapes the page gets (hooks.ts) are made from the plugin's own bytes.
import { beforeEach, describe, expect, it, vi } from "vitest";

/** A played dock: whether it says the page is shown, and who is told when that changes. */
const dockSays = vi.hoisted(() => {
    const told = new Set<(visible: boolean) => void>();
    const dock = { visible: true, told, say: (now: boolean) => { dock.visible = now; for (const handler of [...told]) handler(now); } }; // prettier-ignore
    return dock;
});
vi.mock("@psibase/common-lib", () => ({
    clientPlugin: () => {
        throw new Error("the test hands in its plugin");
    },
    account: { signIn: vi.fn() },
    preferences: { current: { appearance: "dark" }, subscribe: () => () => undefined },
    dock: {
        visible: () => dockSays.visible,
        onVisibility: (handler: (visible: boolean) => void) => (dockSays.told.add(handler), () => void dockSays.told.delete(handler)),
    },
}));

import type * as H from "./hooks";
import { hooks } from "./hooks-live";
import { rowsOf } from "./lib/history";
import { readRows, unreadOf } from "./lib/rows";
import { type Plugin, pxRatio, shape, setPlugin } from "./plugin-live";
import fixture from "./queries/answers.fixture.json";

type Case = { variables: Record<string, unknown>; request: string; answer: string; data: Record<string, unknown> };
const cases = fixture as unknown as Record<string, Case> & { model: { last: { m: number; x: number }; pool: { base: string; quote: string }; order: string; spot: string } };
const bytes = (hex: string) => new Uint8Array((hex.match(/../g) ?? []).map((b) => parseInt(b, 16)));
const hex = (b: Uint8Array) => Array.from(b, (v) => v.toString(16).padStart(2, "0")).join("");

type State = { status: string; reason: string; user: string };
type Opened = { request: string; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; stopped: boolean };

const play = (user = "alice") => {
    let state: State = { status: "live", reason: "", user };
    const states = new Set<(s: State) => void>(), sessions = new Set<(s: State) => void>(); // prettier-ignore
    const opened: Opened[] = [];
    const calls: [string, unknown][] = [];
    const answers: { next: unknown } = { next: { state: "APPLIED", id: "7" } };
    const plugin = {
        live(prepared: Uint8Array, onItem: Opened["onItem"]) {
            const query = { request: hex(prepared), onItem, stopped: false };
            opened.push(query);
            return () => void (query.stopped = true);
        },
        call(method: string, args: unknown) {
            calls.push([method, args]);
            return answers.next instanceof Error ? Promise.reject(answers.next) : Promise.resolve(answers.next);
        },
        state: () => state,
        onState(handler: (s: State) => void) {
            states.add(handler);
            handler(state);
            return () => void states.delete(handler);
        },
        onSession(handler: (s: State) => void) {
            sessions.add(handler);
            return () => void sessions.delete(handler);
        },
    };
    setPlugin(plugin as unknown as Plugin);
    return {
        opened, calls, answers,
        /** The plugin's own answer to the query file `name`, handed to the newest open query (`followed`: the library's word that the node sends the plugin its events). */
        answer: (name: string, followed = true) => opened[opened.length - 1].onItem({ block: 9, pending: false, followed, answer: bytes(cases[name].answer) }),
        state: (next: Partial<State>) => { state = { ...state, ...next }; for (const h of states) h(state); },
        session: (next: Partial<State>) => { state = { ...state, ...next }; for (const h of sessions) h(state); },
    }; // prettier-ignore
};

/** One hook opened, answered with the plugin's bytes for its query file: what the page is handed. */
const answered = <T>(name: string, open: H.Live<T>): { value: T; request: string } => {
    const host = play();
    let value: T | undefined;
    const stop = open((v) => (value = v));
    expect(host.opened.length).toBe(1);
    host.answer(name);
    stop();
    expect(host.opened[0].stopped).toBe(true);
    if (value === undefined) throw new Error(`${name}: nothing was handed on`);
    return { value, request: host.opened[0].request };
};

const keys = (value: unknown, out: string[] = []): string[] => {
    if (Array.isArray(value)) value.forEach((v) => keys(v, out));
    else if (value && typeof value === "object") for (const [k, v] of Object.entries(value)) {
            out.push(k);
            keys(v, out);
        }
    return out;
};

beforeEach(() => setPlugin(undefined));

describe("each query of the contract is one prepared live query, and its answer is the contract's shape", () => {
    const big = (v: unknown) => BigInt(v as string | number);
    const opens: Record<string, () => H.Live<unknown>> = {
        markets: () => hooks.markets(100, null),
        market: () => hooks.market(1),
        "side-pools-of": () => hooks.side_pools_of(1, 100, null),
        book: () => hooks.book(1),
        trades: () => hooks.trades(1, 10, null),
        candles: () => hooks.candles(1, 60, 10, null),
        "pool-history": () => hooks.pool_history(1, 60, 10, null),
        stamp: () => hooks.stamp,
        orders: () => hooks.orders(null),
        stops: () => hooks.stops(1),
        "auto-permission": () => hooks.auto_permission,
        balances: () => hooks.balances(null),
        "wallet-tokens": () => hooks.wallet_tokens,
        history: () => hooks.history(null, null, null, 20, null),
        "history-state": () => hooks.history_state,
        "has-permission": () => hooks.has_permission(1),
        quote: () => hooks.quote({ market: 1, mode: "SPOT", side: "BUY", amount: 15000n, limit: { quote: 19n, base: 10n }, kind: "STANDARD", expires: null, auto: false }, null),
        "pool-entry": () => hooks.pool_entry(1, 100000n, 0n),
        "parse-price": () => hooks.parse_price(1, "SELL", "205.5"),
        "margin-market": () => hooks.margin_market(1),
        positions: () => hooks.positions(null),
        "margin-move": () => hooks.margin_move(1, 2, 1_000_000n, "MARGIN", "SPOT"),
        "order-most": () => hooks.order_most!(1, "SELL", { quote: 9n, base: 4n }, false),
    };

    it("answers every query file there is", () => {
        // (Beside the query files the fixture holds `model`, and the history's two other answers: none, and unread.)
        expect(Object.keys(opens).sort()).toEqual(Object.keys(cases).filter((name) => "request" in cases[name]).sort());
    });

    for (const [name, open] of Object.entries(opens)) {
        it(`${name}: asks what the plugin was asked, and hands on its answer in the contract's names`, () => {
            const { value, request } = answered(name, open());
            expect(request).toBe(cases[name].request);
            const names = keys(value);
            expect(names.filter((k) => /[A-Z]/.test(k))).toEqual([]);
            // (Every name the plugin answered is there, in the contract's spelling.)
            const said = keys(Object.values(cases[name].data)[0]).map((k) => k.replace(/[A-Z]/g, (c) => "_" + c.toLowerCase()));
            // (A printed price's `m`, `x` are the contract's exact fraction: no name of its own.)
            const plain = (list: string[]) => [...new Set(list)].filter((k) => k !== "m" && k !== "x").sort();
            // (The stamp's `live` is no field of the plugin's: it is the answer's own `followed`, below.)
            expect(plain(names.filter((k) => !(name === "stamp" && k === "live")))).toEqual(plain(said));
        });
    }

    it("a move's quote is asked with both of its places: the one the fixture was asked, and each other pair of places is another asking", () => {
        const asks = (from: H.MoveTo, to: H.MoveTo) => answered("margin-move", hooks.margin_move(1, 2, 1_000_000n, from, to)).request;
        expect(asks("MARGIN", "SPOT")).toBe(cases["margin-move"].request);
        expect(new Set([asks("MARGIN", "SPOT"), asks("MARGIN", "WALLET"), asks("SPOT", "MARGIN"), asks("WALLET", "MARGIN")]).size).toBe(4);
    });

    it("the most of an order: the plugin's figure in whole atoms, and where nothing can be had the exchange's own reason, handed on as it came; each side, price and kind of order is another asking; not said, the page is handed nought and no reason", () => {
        type Said = { most: string | number; refused: string | null };
        const at = { quote: 9n, base: 4n };
        const said = cases["order-most"].data.orderMost as Said;
        const most = answered("order-most", hooks.order_most!(1, "SELL", at, false));
        expect(most.value).toEqual({ most: BigInt(said.most), refused: null });
        expect([most.value.most > 0n, said.refused]).toEqual([true, null]);
        const asks = (side: H.Side, limit: H.Ratio, taking: boolean) => answered("order-most", hooks.order_most!(1, side, limit, taking)).request;
        expect(new Set([asks("SELL", at, false), asks("BUY", at, false), asks("SELL", { quote: 9n, base: 5n }, false), asks("SELL", at, true)]).size).toBe(4);
        // (nothing can be had: nought, with the reason as the exchange worded it)
        const none = cases["order-most-refused"].data.orderMost as Said;
        expect([typeof none.refused === "string" && none.refused !== "", answered("order-most-refused", hooks.order_most!(1, "SELL", at, false)).value]).toEqual([true, { most: 0n, refused: none.refused }]);
        // (the wallet could not say the account: the field failed, and no figure of an account that was read is shown)
        expect(answered("order-most-unread", hooks.order_most!(1, "SELL", at, false)).value).toEqual({ most: 0n, refused: null });
    });

    it("the stamp: the block the plugin says, and live as the answer's own `followed` says", () => {
        const host = play();
        const said: H.Stamp[] = [];
        const stop = hooks.stamp((v) => said.push(v));
        host.answer("stamp", true);
        host.answer("stamp", false);
        stop();
        const block = (cases.stamp.data as { stamp: { block: number } }).stamp.block;
        expect(said).toEqual([{ block, live: true }, { block, live: false }]);
    });

    it("the stamp honours the host's state: not live with the host's reason while the host says so, whatever the last answer said, and live again when the host says so", () => {
        const host = play();
        const said: H.Stamp[] = [];
        const stop = hooks.stamp((v) => said.push(v));
        const block = (cases.stamp.data as { stamp: { block: number } }).stamp.block;
        // (Before any answer the host's word alone is no stamp: there is no block to say.)
        host.state({ status: "not live", reason: "the node is at its limit" });
        host.state({ status: "live", reason: "" });
        expect(said).toEqual([]);
        host.answer("stamp", true);
        expect(said).toEqual([{ block, live: true }]);
        // THE HOST HOLDS THIS APP'S UPDATES: no answer comes, and the page is told by the host's state alone.
        const why = "updates are on hold until your next action here";
        host.state({ status: "not live", reason: why });
        expect(said.slice(1)).toEqual([{ block, live: false, reason: why }]);
        // (An answer the plugin calls followed does not make it live meanwhile: the host's word stands.)
        host.answer("stamp", true);
        expect(said.slice(2)).toEqual([{ block, live: false, reason: why }]);
        // LIVE AGAIN when the host says so, with nothing new from the plugin, and the reason gone.
        host.state({ status: "live", reason: "" });
        expect(said.slice(3)).toEqual([{ block, live: true }]);
        expect("reason" in said[3]).toBe(false);
        // (The connection dropped, "stale": the same, with that reason.)
        host.state({ status: "stale", reason: "the connection to the node dropped" });
        host.state({ status: "live", reason: "" });
        expect(said.slice(4)).toEqual([{ block, live: false, reason: "the connection to the node dropped" }, { block, live: true }]);
        // (Under a live host the plugin's own word still counts: an answer that is not followed is not live, and no reason is made up for it.)
        host.answer("stamp", false);
        expect(said.slice(6)).toEqual([{ block, live: false }]);
        expect("reason" in said[6]).toBe(false);
        // (A change of the state that changes none of this says nothing again; nor does anything once the hook is stopped.)
        host.state({ user: "bob" });
        expect(said.slice(7)).toEqual([]);
        stop();
        host.state({ status: "not live", reason: why });
        expect(said.slice(7)).toEqual([]);
    });

    it("a market: amounts are whole numbers (bigint), the last price is the exact fraction the plugin printed", () => {
        const market = answered("market", hooks.market(1)).value!;
        const { m, x } = cases.model.last;
        expect(x).toBeLessThan(0);
        expect(market.last).toEqual({ quote: BigInt(m), base: 1n << BigInt(-x) });
        expect(market.pool.base).toBe(big(cases.model.pool.base));
        expect(market.pool.quote).toBe(big(cases.model.pool.quote));
        expect(market.day!.close).toEqual(market.last);
        expect([typeof market.id, typeof market.base.id, typeof market.fee_ppm]).toEqual(["number", "number", "number"]);
        expect(answered("markets", hooks.markets(100, null)).value[0].last).toEqual(market.last);
    });

    it("a market's two short names are what its maker gave it, as the plugin says them: none is the empty text", () => {
        const host = play();
        const seen: string[][] = [];
        hooks.markets(100, null)((list) => seen.push([list[0].base_name, list[0].quote_name]));
        host.answer("markets-named");
        host.answer("markets");
        expect(seen).toEqual([["BTC", "USD2027"], ["", ""]]);
        // (one market asked alone is told with its own)
        const alone = answered("market", hooks.market(1)).value!;
        expect([alone.base_name, alone.quote_name]).toEqual(["", ""]);
    });

    it("the person's orders, balances and history: 64-bit keys and amounts are bigint, a state is its word", () => {
        const order = answered("orders", hooks.orders(null)).value[0];
        expect(order.id).toBe(big(cases.model.order));
        expect([typeof order.remaining, typeof order.claimable, typeof order.market, order.side, order.auto]).toEqual(["bigint", "bigint", "number", "SELL", "NONE"]);
        expect(order.claimable).toBeGreaterThan(0n);
        const base = readRows(answered("balances", hooks.balances(null)).value).find((b) => b.token.id === 1)!;
        expect(base.spot).toBe(big(cases.model.spot));
        expect(typeof base.in_orders).toBe("bigint");
        const entry = rowsOf(answered("history", hooks.history(null, null, null, 20, null)).value).find((e) => e.what === "DEPOSIT")!;
        expect([entry.amount, typeof entry.seq, entry.incoming, entry.final]).toEqual([123456n, "bigint", true, true]);
        const trade = answered("trades", hooks.trades(1, 10, null)).value[0];
        expect([typeof trade.seq, typeof trade.base, typeof trade.time]).toEqual(["bigint", "bigint", "number"]);
    });

    it("the tape after a forced cover: the row the plugin marks is a cover and no other is, with the plugin's side and amounts; the rows' numbers have gaps", () => {
        const said = cases["trades-cover"].data.trades as { seq: number; side: string; base: number; quote: number; cover: boolean }[];
        const tape = answered("trades-cover", hooks.trades(1, 50, null)).value;
        // (the premise: the play's tape has one cover among its trades, and it is not the oldest row)
        const at = said.findIndex((row) => row.cover);
        expect([said.filter((row) => row.cover).length, at > 0 && at < said.length - 1]).toEqual([1, true]);
        expect(tape.map((row) => row.cover)).toEqual(said.map((row) => row.cover));
        expect([tape[at].side, tape[at].base, tape[at].quote, tape[at].seq]).toEqual([said[at].side, big(said[at].base), big(said[at].quote), big(said[at].seq)]);
        expect(tape.some((row, i) => i > 0 && tape[i - 1].seq - row.seq !== 1n)).toBe(true);
    });

    it("a preview: where it rests is a grid price, the typed price an exact fraction", () => {
        const quote = answered("quote", opens.quote() as H.Live<H.Quote>).value;
        expect([typeof quote.rests, typeof quote.at_most, typeof quote.levels, quote.refused]).toEqual(["bigint", "bigint", "number", null]);
        // (The two figures the form says, whole numbers of atoms: a limit order's minimum and a market order's least.)
        const figures = cases.quote.data.quote as { minimum: number; leastTake: number };
        expect([quote.minimum, quote.least_take, figures.minimum > 0 && figures.leastTake > 0]).toEqual([big(figures.minimum), big(figures.leastTake), true]);
        expect(Object.keys(quote.rests_at!).sort()).toEqual(["m", "x"]);
        const parsed = answered("parse-price", hooks.parse_price(1, "SELL", "205.5")).value!;
        expect(parsed.limit.quote * 1000n).toBe(parsed.limit.base * 2055n);
    });
});

describe("a printed price", () => {
    it("is the exact fraction m * 2^x, whichever way the exponent goes", () => {
        expect(pxRatio({ m: 2 ** 31, x: -31 })).toEqual({ quote: 2147483648n, base: 2147483648n });
        expect(pxRatio({ m: 3 * 2 ** 30, x: 2 })).toEqual({ quote: 12884901888n, base: 1n });
        expect(shape({ prevClose: { m: 2 ** 31, x: -30 }, open: true, last: null })).toEqual({ prev_close: { quote: 2147483648n, base: 1073741824n }, open: true, last: null });
    });
});

describe("a live query", () => {
    it("is opened once, never asked again by a timer, and withdrawn when the view stops it", () => {
        vi.useFakeTimers();
        const host = play();
        const seen: H.Level[][] = [];
        const stop = hooks.book(1)((levels) => seen.push(levels));
        host.answer("book");
        host.answer("book");
        vi.advanceTimersByTime(3_600_000);
        expect([host.opened.length, seen.length, host.calls.length]).toEqual([1, 2, 0]);
        stop();
        expect(host.opened[0].stopped).toBe(true);
        vi.useRealTimers();
    });

    it("is asked anew when the account changes, and what was open is withdrawn", () => {
        const host = play();
        const stop = hooks.orders(null)(() => undefined);
        host.session({ user: "bob" });
        expect(host.opened.map((q) => q.stopped)).toEqual([true, false]);
        expect(host.opened[1].request).toBe(host.opened[0].request);
        stop();
        expect(host.opened[1].stopped).toBe(true);
    });

    it("waits for the plugin to be up, and shows nothing of a person where the plugin answers none", () => {
        const host = play();
        host.state({ status: "starting" });
        const seen: H.Order[][] = [];
        hooks.orders(null)((orders) => seen.push(orders));
        expect(host.opened.length).toBe(0);
        host.state({ status: "live" });
        expect(host.opened.length).toBe(1);
        // (Nobody is signed in: the field fails, and its answer has no rows to read.)
        host.opened[0].onItem({ block: 9, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(seen).toEqual([[]]);
        // A market that cannot be answered is not said to be "no market".
        const markets: (H.Market | null)[] = [];
        hooks.market(1)((m) => markets.push(m));
        host.opened[1].onItem({ block: 9, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(markets).toEqual([]);
    });

    it("a history that could not be read is handed on as unread, whatever failed it; one that has no rows is an empty list", () => {
        // (The bytes are the plugin's own: its answer where the token service refuses the read, and where she has no rows.)
        const told = fixture as unknown as { "history-unread": { answer: string; errors: { message: string }[] }; "history-none": { answer: string } };
        const host = play();
        const seen: (H.Entry[] | H.Unread)[] = [];
        hooks.history(null, null, null, 20, null)((answer) => seen.push(answer));
        const hand = (answer: Uint8Array) => host.opened[0].onItem({ block: 9, pending: false, followed: true, answer });
        hand(bytes(told["history-unread"].answer));
        expect(told["history-unread"].errors[0].message.length).toBeGreaterThan(0);
        expect(seen).toEqual([{ unread: told["history-unread"].errors[0].message }]);
        hand(bytes(told["history-none"].answer));
        expect(seen[1]).toEqual([]);
        // ANY failure of the read, and not these words: an answer that cannot be read at all is unread too.
        hand(new Uint8Array([2]));
        expect(Array.isArray(seen[2])).toBe(false);
        expect(Object.keys(seen[2])).toEqual(["unread"]);
        // (And rows are rows.)
        host.answer("history");
        expect(rowsOf(seen[3]).length).toBeGreaterThan(0);
    });

    it("the history's state is the plugin's own answer: behind, and the words of a read that failed", () => {
        // (The bytes are the plugin's own: its answers where the index had not said her trade, and where the read did not come.)
        const told = fixture as unknown as Record<"history-state-behind" | "history-state-failed", { answer: string; data: { historyState: { behind: boolean; failed: string | null } } }>;
        const host = play();
        const seen: H.HistoryState[] = [];
        hooks.history_state((answer) => seen.push(answer));
        const hand = (answer: Uint8Array) => host.opened[0].onItem({ block: 9, pending: false, followed: true, answer });
        hand(bytes(told["history-state-behind"].answer));
        hand(bytes(told["history-state-failed"].answer));
        const words = told["history-state-failed"].data.historyState.failed!;
        expect(words.length).toBeGreaterThan(0);
        expect(seen).toEqual([{ behind: true, failed: null }, { behind: false, failed: words }]);
    });

    it("the wallet's list: null where the wallet has not let this app read, and where no answer can be had; never an empty list of either", () => {
        // (The bytes are the plugin's own: its answer where the wallet has not let it read.)
        const told = fixture as unknown as { "wallet-tokens-unread": { answer: string; data: { walletTokens: null } } };
        const host = play();
        const seen: (H.Balance[] | null)[] = [];
        hooks.wallet_tokens((answer) => seen.push(answer));
        const hand = (answer: Uint8Array) => host.opened[0].onItem({ block: 9, pending: false, followed: true, answer });
        hand(bytes(told["wallet-tokens-unread"].answer));
        expect(seen).toEqual([null]);
        hand(new Uint8Array([2]));
        expect(seen).toEqual([null, null]);
        // (And a list is the list: what the wallet has of each, and what the exchange holds, whole numbers.)
        host.answer("wallet-tokens");
        expect(seen[2]!.map((b) => [b.token.id, typeof b.wallet, typeof b.spot])).toEqual([[1, "bigint", "bigint"], [2, "bigint", "bigint"], [3, "bigint", "bigint"]]); // prettier-ignore
        expect(seen[2]![0].spot).toBe(BigInt(cases.model.spot));
    });

    it("the two readings a press of the form's button waits for ALWAYS answer: where the plugin's answer cannot be had, the quote is a refusal that says so and the price is not one", () => {
        const host = play();
        const quotes: H.Quote[] = [], prices: (H.ParsedPrice | null)[] = []; // prettier-ignore
        hooks.quote({ market: 1, mode: "SPOT", side: "BUY", amount: 15000n, limit: { quote: 19n, base: 10n }, kind: "STANDARD", expires: null, auto: false }, null)((q) => quotes.push(q));
        hooks.parse_price(1, "SELL", "205.5")((p) => prices.push(p));
        // (An answer that cannot be read at all.)
        for (const query of host.opened) query.onItem({ block: 9, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(quotes.length).toBe(1);
        // (the refusal says that it was not read; what failed the read is beside it, for the page to keep behind Details, and is no part of the refusal)
        expect([quotes[0].refused, typeof quotes[0].unread, (quotes[0].unread ?? "").length > 0]).toEqual(["not read", "string", true]);
        expect({ ...quotes[0], unread: "" }).toEqual({ base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: 0n, minimum: 0n, least_take: 0n, reach: null, refused: "not read", unread: "", surcharge: 0n, refusal: null, margin: null });
        expect(prices).toEqual([null]);
        // (And the plugin's own answers are what they were.)
        host.opened[0].onItem({ block: 9, pending: false, followed: true, answer: bytes(cases.quote.answer) });
        host.opened[1].onItem({ block: 9, pending: false, followed: true, answer: bytes(cases["parse-price"].answer) });
        expect([quotes[1].refused, typeof quotes[1].rests, prices[1]!.limit.quote * 1000n === prices[1]!.limit.base * 2055n]).toEqual([null, "bigint", true]);
    });

    it("says who is signed in from the plugin's state", () => {
        const host = play("");
        const seen: (string | null)[] = [];
        hooks.session((s) => seen.push(s.user));
        host.state({ user: "alice" });
        expect(seen).toEqual([null, "alice"]);
    });

    it("says whether the page is shown to the person as the dock says it: now, and at every change, until it is stopped", () => {
        play();
        dockSays.say(false);
        const seen: boolean[] = [];
        const stop = hooks.shown((shown) => seen.push(shown));
        dockSays.say(true);
        dockSays.say(false);
        stop();
        dockSays.say(true);
        expect(seen).toEqual([false, true, false]);
    });
});

/**
 * THE MARGIN SIDE IS THE PLUGIN'S: each hook hands on what the plugin answered (the fixture's bytes, written by the
 * plugin's own test over a margin play), in the contract's names, amounts as whole numbers. `said`: the plugin's answer
 * as it read its own bytes, put into the contract's spelling by this test's own list of which fields are amounts.
 */
describe("the margin side, as the plugin says it", () => {
    const AMOUNTS = new Set([
        "borrowed", "minBorrow", "amount", "collateral", "interestDay", "cost", "base", "quote", "repays", "owesAfter", "most", "more", "mostBorrow", "least", "leastOrder", "uses", "borrows",
        "collateralAfter", "interestDayAfter", "cancelRepays", "claimRepays", "remaining", "claimable", "surcharge", "fee", "atMost", "rests", "returned", "minimum", "leastTake",
        "repaid", "interest", "seq", "order",
    ]); // prettier-ignore
    const said = (v: unknown, ids = false): unknown =>
        Array.isArray(v) ? v.map((x) => said(x, ids))
        : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k.replace(/[A-Z]/g, (c) => "_" + c.toLowerCase()), (AMOUNTS.has(k) || (ids && k === "id")) && (typeof x === "number" || typeof x === "string") ? BigInt(x) : said(x)]))
        : v; // prettier-ignore
    const data = (name: string) => cases[name].data as Record<string, never>;
    /** What a hook hands on when the plugin answers it with the bytes of `name`. */
    const heard = <T,>(name: string, open: H.Live<T>): T => {
        const host = play();
        let value: T | undefined;
        open((v) => (value = v));
        host.answer(name);
        return value as T;
    };

    it("the market's margin side: open, the collateral a loan must have, and of each token what is borrowed, the rate now and the least loan; where margin is not open it says so and has no sides", () => {
        const side = heard("margin-market", hooks.margin_market(1))!;
        expect(side).toEqual(said(data("margin-market").marginMarket));
        expect([side.open, side.open_margin_ppm, typeof side.base!.borrowed, typeof side.base!.rate_ppm, typeof side.quote!.min_borrow]).toEqual([true, 1_250_000, "bigint", "number", "bigint"]);
        expect(heard("margin-market-closed", hooks.margin_market(1))).toMatchObject({ open: false, base: null, quote: null });
    });

    it("the person's margin account: what it holds is the answer's own figure; what is owed, the collateral, a day's interest and the rate are read; the forced-cover price, the same a day on and the time interest alone brings it are the plugin's, and one it does not say is null, not a figure", () => {
        const [p] = readRows(heard("positions", hooks.positions(null)));
        expect(p).toEqual((said(data("positions").positions) as H.Position[])[0]);
        const owes = p.owes!;
        expect([typeof owes.amount, typeof owes.collateral, typeof owes.interest_day, owes.amount > owes.borrowed, owes.holds]).toEqual(["bigint", "bigint", "bigint", true, true]);
        // (the forced-cover price and the same a day on, each the two whole numbers the plugin said; no time is said here)
        const raw = (data("positions").positions as { owes: { at: { base: number; quote: number }; inADay: { base: number; quote: number } } }[])[0].owes;
        expect([owes.at, owes.in_a_day, owes.due_at]).toEqual([{ base: BigInt(raw.at.base), quote: BigInt(raw.at.quote) }, { base: BigInt(raw.inADay.base), quote: BigInt(raw.inADay.quote) }, null]);
        expect([raw.at.base > 0, raw.at.quote !== raw.inADay.quote]).toEqual([true, true]);
        // (the play to a forced cover: the account after the purchase, and after the exchange sold some of the collateral)
        const [bought] = readRows(heard("positions-cover-price", hooks.positions(1))), [covered] = readRows(heard("positions-covered", hooks.positions(1))); // prettier-ignore
        expect([bought, covered]).toEqual([(said(data("positions-cover-price").positions) as H.Position[])[0], (said(data("positions-covered").positions) as H.Position[])[0]]);
        const times = (name: string) => (data(name).positions as { owes: { dueAt: number } }[])[0].owes.dueAt;
        expect([bought.owes!.due_at, covered.owes!.due_at, typeof bought.owes!.due_at, bought.owes!.holds, covered.owes!.holds]).toEqual([times("positions-cover-price"), times("positions-covered"), "number", true, false]);
        expect([typeof covered.owes!.at!.quote, covered.owes!.at!.quote !== bought.owes!.at!.quote, covered.held.base < bought.held.base, covered.owes!.amount < bought.owes!.amount]).toEqual(["bigint", true, true, true]);
        // (the margin level is the plugin's own figure, millionths: over what a loan must have while it holds)
        expect([typeof owes.level, owes.level > 1_250_000]).toEqual(["number", true]);
        expect(p.held).toEqual({ base: 1n, quote: BigInt((data("positions").positions as { held: { quote: number } }[])[0].held.quote) });
        // (an account that holds and owes nothing; one that only holds)
        expect(heard("positions-nothing", hooks.positions(1))).toEqual([{ market: 1, held: { base: 0n, quote: 0n }, in_orders: { base: 0n, quote: 0n }, claimable: { base: 0n, quote: 0n }, owes: null }]);
        expect(readRows(heard("positions-holds", hooks.positions(1)))[0]).toMatchObject({ held: { base: 0n, quote: 20_000_000n }, owes: null });
    });

    it("a move's quote: what it repays, what is held and owed after, the most that can move; a refused one says its kind and figures", () => {
        for (const name of ["margin-move", "move-in-repays", "move-to-wallet", "move-in-use", "move-insufficient", "move-over-spot", "move-from-wallet"]) expect(heard(name, hooks.margin_move(1, 2, 1n, "MARGIN", "SPOT"))).toEqual(said(data(name).marginMove));
        const pays = heard("move-in-repays", hooks.margin_move(1, 1, 400_000n, "SPOT", "MARGIN"))!, held = heard("move-in-use", hooks.margin_move(1, 2, 1n, "MARGIN", "SPOT"))!; // prettier-ignore
        expect([pays.repays, pays.refused, typeof pays.owes_after]).toEqual([400_000n, null, "bigint"]);
        expect([held.refusal!.kind, held.refusal!.token, held.refusal!.most === held.most, typeof held.most]).toEqual(["COLLATERAL_IN_USE", 2, true, "bigint"]);
        expect(heard("move-insufficient", hooks.margin_move(1, 2, 1n, "MARGIN", "WALLET"))!.refusal!.kind).toBe("INSUFFICIENT");
        // (more of the token owed than the exchange balance holds: from that balance it is refused and repays nothing;
        // from the wallet the amount is taken to arrive, the loan is paid, and the most is the wallet's to say)
        const short = heard("move-over-spot", hooks.margin_move(1, 1, 1n, "SPOT", "MARGIN"))!, arrives = heard("move-from-wallet", hooks.margin_move(1, 1, 1n, "WALLET", "MARGIN"))!; // prettier-ignore
        expect([short.refusal!.kind, short.repays, typeof short.most, arrives.refused, arrives.most, arrives.repays > 0n, arrives.owes_after]).toEqual(["INSUFFICIENT", 0n, "bigint", null, null, true, 0n]);
    });

    it("an order says its account, and a margin order what a cancel and a claim would repay now; a spot order says neither", () => {
        const orders = heard("orders-margin", hooks.orders(null));
        expect(orders).toEqual(said(data("orders-margin").orders, true));
        expect(orders.map((o) => [o.mode, o.cancel_repays, o.claim_repays])).toEqual([["MARGIN", 500_000n, 0n], ["SPOT", null, null]]); // prettier-ignore
    });

    it("the quote of a margin order before the press: what it borrows (now, where it waits), uses and repays, what is owed after; a refused one says its kind with its figures", () => {
        const order: H.OrderInput = { market: 1, mode: "MARGIN", side: "SELL", amount: 1n, limit: { quote: 9n, base: 4n }, kind: "STANDARD", expires: null, auto: false };
        const quote = (name: string) => heard(name, hooks.quote(order, null));
        for (const name of ["quote-margin-rests", "quote-margin-takes", "quote-margin-repays", "quote-margin-clears", "quote-under-opening", "quote-off-grid", "quote-owes-other", "quote-too-small", "quote-not-open"]) expect(quote(name)).toEqual(said(data(name).quote));
        expect([quote("quote-margin-rests").margin!.borrows_now, quote("quote-margin-takes").margin!.borrows_now, quote("quote-margin-takes").margin!.borrows > 0n]).toEqual([true, false, true]);
        expect([quote("quote-margin-repays").margin!.repays, quote("quote-margin-clears").margin!.owes_token, quote("quote-margin-clears").margin!.owes_after]).toEqual([300_000n, null, 0n]);
        // (the level after it is the plugin's figure; after an order that leaves nothing owed there is none)
        expect([typeof quote("quote-margin-rests").margin!.level_after, quote("quote-margin-clears").margin!.level_after]).toEqual(["number", null]);
        const refused = (name: string) => { const q = quote(name); return [q.margin, q.refusal!.kind]; }; // prettier-ignore
        expect(["quote-under-opening", "quote-off-grid", "quote-owes-other", "quote-too-small", "quote-not-open"].map(refused)).toEqual([[null, "UNDER_OPENING"], [null, "OFF_GRID"], [null, "OWES_OTHER"], [null, "BORROW_TOO_SMALL"], [null, "NOT_OPEN"]]); // prettier-ignore
        const under = quote("quote-under-opening").refusal!, off = quote("quote-off-grid").refusal!; // prettier-ignore
        expect([typeof under.more, typeof under.most, typeof under.most_borrow, under.token, quote("quote-too-small").refusal!.least]).toEqual(["bigint", "bigint", "bigint", 2, 10_000n]);
        // (the nearest prices stay grid prices: the page writes them as it writes an order's)
        expect([off.below, off.above]).toEqual([{ m: 560, x: -8 }, { m: 576, x: -8 }]);
        // THE FORCED-COVER PRICE AFTER THE ORDER, and the same a day on, are the plugin's: two whole numbers each; none
        // where nothing would be owed. A trade back after a forced cover says what it pays over the fee, and what it
        // takes in all.
        for (const name of ["quote-cover-price", "quote-after-cover"]) expect(quote(name)).toEqual(said(data(name).quote));
        const loan = quote("quote-cover-price").margin!, wrote = (data("quote-cover-price").quote as { margin: { atAfter: { base: number; quote: number }; inADayAfter: { base: number; quote: number } } }).margin; // prettier-ignore
        expect([loan.at_after, loan.in_a_day_after]).toEqual([{ base: BigInt(wrote.atAfter.base), quote: BigInt(wrote.atAfter.quote) }, { base: BigInt(wrote.inADayAfter.base), quote: BigInt(wrote.inADayAfter.quote) }]);
        expect([wrote.atAfter.quote !== wrote.inADayAfter.quote, quote("quote-margin-clears").margin!.at_after, quote("quote-margin-clears").margin!.in_a_day_after]).toEqual([true, null, null]);
        const back = quote("quote-after-cover"), sent = data("quote-after-cover").quote as { surcharge: number; atMost: number }; // prettier-ignore
        expect([back.surcharge, back.at_most, back.surcharge > 0n, back.at_most > back.quote + back.surcharge]).toEqual([BigInt(sent.surcharge), BigInt(sent.atMost), true, true]);
    });

    it("the history's margin lines: the account, what was borrowed, repaid and of that interest in the loan's token, and where a move went", () => {
        const lines = heard("history-margin", hooks.history(null, null, null, 50, null)) as H.Entry[];
        expect(lines).toEqual(said(data("history-margin").history));
        expect(lines.map((e) => [e.what, e.mode, e.to, e.loan_token, e.borrowed, e.repaid, e.interest].join(" "))).toEqual((data("history-margin").history as Record<string, unknown>[]).map((e) => [e.what, e.mode, e.to, e.loanToken, e.borrowed, e.repaid, e.interest].join(" ")));
        // (Out of Margin to the wallet is two lines of one press: the move to the exchange balance and the withdrawal home.)
        expect(lines.map((e) => e.what)).toEqual(["MOVE", "WITHDRAW", "MOVE", "PAYOUT", "BORROW", "BORROW", "FILL", "MOVE"]);
        expect(lines.filter((e) => e.what === "MOVE").map((e) => [e.to, e.incoming])).toEqual([["SPOT", false], ["SPOT", false], ["MARGIN", true]]); // prettier-ignore
        expect([typeof lines[3].repaid, lines[3].amount, lines[3].loan_token, typeof lines[6].borrowed]).toEqual(["bigint", 0n, 1, "bigint"]);
    });

    it("WHAT A QUOTE'S FEE HOLDS, in every quote the plugin played: all the trade is charged, the surcharge a part of it (hooks.ts says so, and the forms' fee line and You pay stand on it); what the order takes is the trade, that fee and what waits, and nothing beside", () => {
        const order: H.OrderInput = { market: 1, mode: "SPOT", side: "BUY", amount: 1n, limit: { quote: 1n, base: 1n }, kind: "STANDARD", expires: null, auto: false };
        const played = Object.keys(cases).filter((name) => { const q = (cases[name].data as { quote?: { base: number; fee: number } } | undefined)?.quote; return !!q && q.base > 0 && q.fee > 0; }); // prettier-ignore
        const told = played.map((name) => ({ name, buy: (cases[name].variables as { side: string }).side === "BUY", q: heard(name, hooks.quote(order, 0n)) }));
        // (the trades of the plays: with a surcharge and without, purchases and sales, the trade back after the forced cover among them)
        const over = told.filter((t) => t.q.surcharge > 0n);
        expect([over.length >= 4, over.some((t) => t.buy), over.some((t) => !t.buy), over.some((t) => t.name === "quote-after-cover"), told.length > over.length]).toEqual([true, true, true, true, true]);
        // THE SURCHARGE IS INSIDE THE FEE: under it wherever there is one
        expect(over.map((t) => [t.name, t.q.fee > t.q.surcharge])).toEqual(over.map((t) => [t.name, true]));
        // WHAT THE ORDER TAKES is the trade and the fee (none of these waits): were the surcharge beside the fee, it would be more
        expect(told.map((t) => [t.name, t.q.rests, t.q.at_most])).toEqual(told.map((t) => [t.name, 0n, (t.buy ? t.q.quote : t.q.base) + t.q.fee]));
    });

    it("the history's forced cover: what was sold and paid back, the cover's price, and the charge with the token it is counted in", () => {
        const lines = heard("history-cover", hooks.history(null, null, null, 50, null)) as H.Entry[];
        expect(lines).toEqual(said(data("history-cover").history));
        const [cover, purchase] = lines, sent = (data("history-cover").history as Record<string, never>[])[0]; // prettier-ignore
        expect(lines.map((e) => e.what)).toEqual(["FORCED_COVER", "FILL", "MOVE"]);
        expect([cover.side, cover.mode, cover.incoming, cover.base, cover.quote, cover.repaid, cover.fee, cover.fee_token, cover.loan_token, cover.avg, cover.interest]).toEqual([
            "SELL", "MARGIN", false, BigInt(sent.base), BigInt(sent.quote), BigInt(sent.repaid), BigInt(sent.fee), sent.feeToken, sent.loanToken, { quote: BigInt(sent.quote), base: BigInt(sent.base) }, null,
        ]); // prettier-ignore
        // (the charge is counted in the token sold, which is not the loan's; a trade's line names no token of its fee)
        expect([typeof cover.fee_token, cover.fee_token !== cover.loan_token, typeof cover.fee, cover.fee! > 0n, purchase.fee_token]).toEqual(["number", true, "bigint", true, null]);
    });

    it("nobody signed in: no margin account, no balances, and no quote of a move", () => {
        const host = play("");
        const seen: unknown[] = [];
        hooks.positions(null)((v) => seen.push(v));
        hooks.margin_move(1, 2, 1n, "MARGIN", "SPOT")((v) => seen.push(v));
        hooks.balances(null)((v) => seen.push(v));
        for (const query of host.opened) query.onItem({ block: 9, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(seen).toEqual([[], null, []]);
    });

    it("a signed-in person's balances and margin accounts that could not be had are handed on as NOT READ, with the words of what failed and the answer's stamp, never as an empty list; the same open queries then hand on the plugin's rows", () => {
        const host = play();
        const seen: { b: (H.Balance[] | H.Unread)[]; all: (H.Position[] | H.Unread)[]; one: (H.Position[] | H.Unread)[] } = { b: [], all: [], one: [] };
        const stamps: (H.Stamp | undefined)[] = [];
        hooks.balances(null)((v, stamp) => void (seen.b.push(v), stamps.push(stamp)));
        hooks.positions(null)((v) => void seen.all.push(v));
        hooks.positions(1)((v) => void seen.one.push(v));
        // (An answer that cannot be read at all, said while the node does not send the plugin its events.)
        for (const query of host.opened) query.onItem({ block: 9, pending: false, followed: false, answer: new Uint8Array([2]) });
        for (const list of [seen.b, seen.all, seen.one]) expect([list.length, Array.isArray(list[0]), (unreadOf(list[0]) ?? "").length > 0]).toEqual([1, false, true]);
        expect(stamps).toEqual([{ block: 9, live: false }]);
        // THE ROWS COME to the queries that are open: nothing is asked anew
        host.opened[0].onItem({ block: 10, pending: false, followed: true, answer: bytes(cases.balances.answer) });
        host.opened[1].onItem({ block: 10, pending: false, followed: true, answer: bytes(cases.positions.answer) });
        host.opened[2].onItem({ block: 10, pending: false, followed: true, answer: bytes(cases["positions-holds"].answer) });
        expect([host.opened.length, readRows(seen.b[1]).length > 0, readRows(seen.all[1]).length, readRows(seen.one[1])[0].owes, stamps[1]]).toEqual([3, true, 1, null, { block: 10, live: true }]);
        expect([seen.b[1], seen.all[1], seen.one[1]].map((answer) => unreadOf(answer))).toEqual([null, null, null]);
    });

    it("the reading a press of Enter pool waits for ALWAYS answers: where the plugin's answer cannot be had, the entry is a refusal that says so, of nothing, with what failed the read beside it", () => {
        const host = play();
        const entries: H.PoolEntry[] = [];
        hooks.pool_entry(1, 1_000n, 0n)((e) => entries.push(e));
        host.opened[0].onItem({ block: 9, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(entries.length).toBe(1);
        expect([entries[0].refused, entries[0].shares, (entries[0].unread ?? "").length > 0]).toEqual(["not read", 0n, true]);
        // (and the plugin's own answer is the entry)
        host.answer("pool-entry");
        expect([entries[1].refused, entries[1].unread, entries[1].shares > 0n]).toEqual([null, undefined, true]);
    });
});

describe("an intent", () => {
    it("is one call of the plugin with 64-bit amounts as decimal text, and resolves to its receipt", async () => {
        const host = play();
        const receipt = await hooks.place_limit({ market: 1, mode: "SPOT", side: "SELL", amount: 18446744073709551615n, limit: { quote: 205n, base: 100n }, kind: "POST_ONLY", expires: null, auto: false });
        expect(receipt).toEqual({ state: "APPLIED", id: "7", refused: null });
        expect(host.calls).toEqual([
            ["place_limit", { order: { market: 1, mode: "SPOT", side: "SELL", amount: "18446744073709551615", limit: { quote: "205", base: "100" }, kind: "POST_ONLY", expires: null, auto: false } }],
        ]);
        await hooks.deposit(1, 5n, "SPOT", null, false);
        await hooks.cancel(9007199254740993n);
        expect(host.calls.slice(1)).toEqual([
            ["deposit", { token: 1, amount: "5", target: "SPOT", market: null, standing: false }],
            ["cancel", { order: "9007199254740993" }],
        ]);
        expect(host.opened.length).toBe(0);
    });

    it("the receipt hands on the block the plugin says the action was applied in, and names none where the plugin names none (absent, or null)", async () => {
        const host = play();
        host.answers.next = { state: "APPLIED", id: "8", refused: null, block: 4123 };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n, "MARGIN")).toStrictEqual({ state: "APPLIED", id: "8", refused: null, block: 4123 });
        host.answers.next = { state: "APPLIED", id: "9", refused: null, block: null };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n, "MARGIN")).toStrictEqual({ state: "APPLIED", id: "9", refused: null });
        host.answers.next = { state: "APPLIED", id: "10", refused: null };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n, "MARGIN")).toStrictEqual({ state: "APPLIED", id: "10", refused: null });
    });

    it("the receipt hands on what the plugin says became of the action: a collection only with its count, done, an answer that could not be read; and nothing of it where the plugin says nothing", async () => {
        const host = play();
        host.answers.next = { state: "COLLECTED", id: "11", refused: null, collected: 3, outcome: null };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n)).toStrictEqual({ state: "COLLECTED", id: "11", refused: null, collected: 3 });
        host.answers.next = { state: "APPLIED", id: "12", refused: null, outcome: "DONE" };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n)).toStrictEqual({ state: "APPLIED", id: "12", refused: null, outcome: "DONE" });
        host.answers.next = { state: "APPLIED", id: "13", refused: null, outcome: "UNREAD" };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n)).toStrictEqual({ state: "APPLIED", id: "13", refused: null, outcome: "UNREAD" });
        host.answers.next = { state: "APPLIED", id: "14", refused: null, collected: null, outcome: null };
        expect(await hooks.take(1, "SELL", 5n, { quote: 1n, base: 1n }, 0n)).toStrictEqual({ state: "APPLIED", id: "14", refused: null });
    });

    it("every answer of a live query is handed on with its stamp: the block the plugin stamped it with, and whether its source is live; the same account said again under another block is handed on again", () => {
        const host = play();
        const got: [number, H.Stamp | undefined][] = [];
        const stop = hooks.positions(1)((rows, stamp) => void got.push([readRows(rows).length, stamp]));
        const answer = bytes(cases.positions.answer);
        host.opened[0].onItem({ block: 41, pending: false, followed: true, answer });
        host.opened[0].onItem({ block: 42, pending: true, followed: true, answer });
        host.opened[0].onItem({ block: 43, pending: false, followed: false, answer });
        stop();
        expect(got).toEqual([[1, { block: 41, live: true }], [1, { block: 42, live: true }], [1, { block: 43, live: false }]]);
    });

    it("cancel_all's receipt hands on whether the plugin said orders are still open, and says nothing of it where the plugin did not", async () => {
        const host = play();
        host.answers.next = { state: "APPLIED", id: "8", refused: null, more: true };
        expect(await hooks.cancel_all(3)).toStrictEqual({ state: "APPLIED", id: "8", refused: null, more: true });
        expect(host.calls).toEqual([["cancel_all", { market: 3 }]]);
        host.answers.next = { state: "APPLIED", id: "9", refused: null, more: false };
        expect(await hooks.cancel_all(3)).toStrictEqual({ state: "APPLIED", id: "9", refused: null, more: false });
        // The plugin's "not said" (the read after the action could not be had), and a refusal.
        host.answers.next = { state: "APPLIED", id: "10", refused: null, more: null };
        expect(await hooks.cancel_all(3)).toStrictEqual({ state: "APPLIED", id: "10", refused: null });
        host.answers.next = { state: "REFUSED", id: null, refused: "nothing done", more: null };
        expect(await hooks.cancel_all(3)).toStrictEqual({ state: "REFUSED", id: null, refused: "nothing done" });
    });

    it("that could not be answered is a refusal with the reason, never a rejection", async () => {
        const host = play();
        host.answers.next = new Error("the plugin did not answer in time");
        expect(await hooks.withdraw(1, 5n)).toEqual({ state: "REFUSED", id: null, refused: "the plugin did not answer in time" });
    });

    // THE ONE QUESTION (`allow_auto`): the plugin has the host ask the person whether this app may send without asking.
    // Nothing is handed over with it, and it is a yes only where the plugin says yes: a no, and a call no answer could
    // be had of, are both "not allowed" (the page then keeps its button and says where the switch is changed).
    it("the one question is one call of the plugin with nothing handed over, and a yes only where the plugin says yes: a no and a call that failed are both a no", async () => {
        const host = play();
        const said: boolean[] = [];
        for (const next of [true, false, new Error("the plugin did not answer in time")]) {
            host.answers.next = next;
            said.push(await hooks.allow_auto());
        }
        expect(host.calls).toEqual([["allow_auto", {}], ["allow_auto", {}], ["allow_auto", {}]]);
        expect(said).toEqual([true, false, false]);
    });

    it("of stage 2 is refused in the service's words and asks the plugin nothing", async () => {
        const host = play();
        expect((await hooks.cancel_exit(1)).refused).toBe("margin not open");
        expect((await hooks.give_notice(1n)).state).toBe("REFUSED");
        expect(host.calls).toEqual([]);
        let features: H.Features | undefined;
        hooks.features((f) => (features = f));
        // (on a network the margin screens are on; what the plugin has no answer for is off, each by its own flag)
        expect(features).toEqual({ stage2: false, margin: true, margin_level: true, order_most: true, profit: true });
    });

    it("says the account it pays from: a market order of the margin account, and one of the exchange balance; a deposit straight into a market's margin account; each move by its own call", async () => {
        const host = play();
        const worst = { quote: 1n, base: 1000n };
        await hooks.take(1, "SELL", 600_000n, worst, 0n, "MARGIN");
        await hooks.take(1, "SELL", 600_000n, worst, 0n);
        await hooks.place_limit({ market: 1, mode: "MARGIN", side: "SELL", amount: 5n, limit: { quote: 9n, base: 4n }, kind: "STANDARD", expires: null, auto: false });
        await hooks.deposit(2, 7n, "MARGIN", 1, false);
        await hooks.to_margin(1, 2, 11n);
        await hooks.to_spot(1, 2, 12n);
        await hooks.withdraw_margin(1, 2, 13n);
        expect(host.calls).toEqual([
            ["take", { market: 1, side: "SELL", amount: "600000", worst_price: { quote: "1", base: "1000" }, at_least: "0", mode: "MARGIN" }],
            ["take", { market: 1, side: "SELL", amount: "600000", worst_price: { quote: "1", base: "1000" }, at_least: "0", mode: "SPOT" }],
            ["place_limit", { order: { market: 1, mode: "MARGIN", side: "SELL", amount: "5", limit: { quote: "9", base: "4" }, kind: "STANDARD", expires: null, auto: false } }],
            ["deposit", { token: 2, amount: "7", target: "MARGIN", market: 1, standing: false }],
            ["to_margin", { market: 1, token: 2, amount: "11" }],
            ["to_spot", { market: 1, token: 2, amount: "12" }],
            ["withdraw_margin", { market: 1, token: 2, amount: "13" }],
        ]);
    });

    it("a new market is sent with its two names as plain texts, and without them where none are given; a refusal's kind is handed on, and nothing of it where the plugin names none", async () => {
        const host = play();
        host.answers.next = { state: "REFUSED", id: null, refused: "bad name", kind: "BAD_NAME" };
        expect(await hooks.create_market(2, 11, 5_000_000n, 25_000_000n, 1000, { base: "USD", quote: "BTCMAINS" })).toStrictEqual({ state: "REFUSED", id: null, refused: "bad name", kind: "BAD_NAME" });
        host.answers.next = { state: "REFUSED", id: null, refused: "market exists", kind: "" };
        expect(await hooks.create_market(2, 11, 1n, 2n, 3000)).toStrictEqual({ state: "REFUSED", id: null, refused: "market exists" });
        expect(host.calls).toEqual([
            ["create_market", { base: 2, quote: 11, base_amount: "5000000", quote_amount: "25000000", fee_ppm: 1000, base_name: "USD", quote_name: "BTCMAINS" }],
            ["create_market", { base: 2, quote: 11, base_amount: "1", quote_amount: "2", fee_ppm: 3000 }],
        ]);
    });
});
