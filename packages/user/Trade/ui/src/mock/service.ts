// A TEST DOUBLE of the `trade` service: the text's section 3 with its two
// amendments, in the page's own language, answering section 4's queries
// in the GraphQL answer's shape and emitting section 5's events with W3's
// names. For developing and measuring the page with no chain. It is not
// in the production bundle (src/main.tsx loads it only in the `mock`
// mode) and it is not a reference: the service builders' text decides.
import { type Candle, INTERVALS, foldTrade } from "../lib/candles";
import { type Price, baseFor, ceilDiv, earnedOf, fee, priceKey, quoteCeil, quoteFloor, remainingOf } from "../lib/num";

export const MIN_ORDER = 10000n;
export const MIN_POOL = 1000000n;
export const MAX_LEGS = 32;
const U64 = (1n << 64n) - 1n;
const ACC_MAX = (1n << 128n) - 1n;
const SHARES_MAX = (1n << 127n) - 1n;

/** (Amendment 17, U1: 8 is a take that BOUGHT base, 9 one that SOLD; a build from before writes 8 for every take.) */
export const KIND = { deposit: 0, withdraw: 1, create: 2, join: 3, leave: 4, place: 5, cancel: 6, claim: 7, take: 8, takeSold: 9 } as const;

export type ServiceEvent =
    | { name: "marketCreated"; market: number; base: number; quote: number }
    | { name: "poolChanged"; market: number; poolBase: bigint; poolQuote: bigint; shares: bigint; feeBase: bigint; feeQuote: bigint }
    | { name: "levelChanged"; market: number; side: number; m: number; x: number; generation: number; remaining: bigint; shares: bigint; acc: bigint; open: boolean }
    | { name: "traded"; market: number; side: number; base: bigint; quote: bigint; fee: bigint; poolBase: bigint; legs: number }
    | { name: "balanceChanged"; account: string; token: number; amount: bigint }
    | { name: "orderChanged"; account: string; order: number; market: number; side: number; m: number; x: number; generation: number; shares: bigint; acc0: bigint; taken: bigint; open: boolean }
    | { name: "poolShareChanged"; account: string; market: number; shares: bigint }
    | { name: "activity"; account: string; market: number; kind: number; token: number; amount: bigint; base: bigint; quote: bigint; fee: bigint; order: number };

/** Who may read an event: everybody, or the one account. */
export const audience = (e: ServiceEvent): string | null => ("account" in e ? e.account : null);

type Gen = { g: number; r: bigint; s: bigint; acc: bigint; open: boolean };
type LevelState = { market: number; side: number; m: number; x: number; gens: Gen[] };
type OrderState = { id: number; owner: string; market: number; side: number; m: number; x: number; generation: number; s: bigint; acc0: bigint; taken: bigint; /** Amendment 15, P1: the page of its account it is in, 0 to 7. */ page: number };
export const PAGE_ORDERS = 32;
export const MAX_ORDERS = 256;
type MarketState = { id: number; base: number; quote: number; x: bigint; y: bigint; t: bigint; fx: bigint; fy: bigint; pool: Map<string, bigint>; levels: [Map<number, LevelState>, Map<number, LevelState>] };

/** Amendment 7, G1: a bid level can buy only if what its quote buys is worth at least one quote atom. */
const canBuy = (r: bigint, p: Price): boolean => quoteFloor(baseFor(r, p), p) >= 1n;

class Refused extends Error {}
const refuse = (text: string): never => {
    throw new Refused(text);
};

const page = <T>(rows: T[], first: number, after: string | null | undefined) => {
    const from = after ? Number(after) : 0;
    const slice = rows.slice(from, from + first);
    return { edges: slice.map((node, i) => ({ node, cursor: String(from + i + 1) })), pageInfo: { hasNextPage: from + first < rows.length, endCursor: String(from + slice.length) } };
};

export class MockService {
    block = 1;
    /** What the token service holds for each account, outside the exchange. */
    wallet = new Map<string, Map<number, bigint>>();
    balances = new Map<string, Map<number, bigint>>();
    markets: MarketState[] = [];
    orders = new Map<number, OrderState>();
    nextOrder = 1;
    trades = new Map<number, ServiceEvent[]>();
    history = new Map<string, ServiceEvent[]>();
    /** The events of the action being run. */
    private out: ServiceEvent[] = [];
    private touchedLevels = new Map<string, [LevelState, Gen]>();
    private touchedPools = new Set<number>();
    private before = new Map<string, bigint>();
    private listeners: ((block: number, events: ServiceEvent[], time: number) => void)[] = [];
    /** The block time of each stored `traded` and `activity` record: what the index service writes into its row (Amendment 12, D1). */
    private times = new WeakMap<ServiceEvent, number>();
    timeOf(e: ServiceEvent): number {
        return this.times.get(e) ?? 0;
    }
    /** The block of each stored record (Amendment 16, R2). */
    private blocks = new WeakMap<ServiceEvent, number>();
    blockOf(e: ServiceEvent): number {
        return this.blocks.get(e) ?? 0;
    }
    /**
     * False: a build from before Amendment 16: `orders(market: 0)` lists nothing, there is no `activity` over every
     * market, a market has no best prices, a trade and a history entry no block.
     */
    sixteen = true;
    /** False: a build from before Amendment 17: every take's entry is of kind 8, a sell's too. */
    seventeen = true;
    requests = { public: 0, personal: 0 };
    /** A block's time, in whole seconds: every event of an action is of that block (Amendment 11, note 2). */
    clock: () => number = () => Math.floor(Date.now() / 1000);
    /** Every trade with its block and its block's time, oldest first: what the index service keeps the candles from. */
    log: { market: number; block: number; time: number; base: bigint; quote: bigint }[] = [];
    /** How many blocks the index answers behind the chain (C3: one; 0 here unless a test sets it). */
    indexLag = 0;

    onBlock(listener: (block: number, events: ServiceEvent[], time: number) => void) {
        this.listeners.push(listener);
    }

    // ---- balances ----
    balance(account: string, token: number): bigint {
        return this.balances.get(account)?.get(token) ?? 0n;
    }
    private move(account: string, token: number, by: bigint) {
        const key = `${account}/${token}`;
        const now = this.balance(account, token);
        if (!this.before.has(key)) this.before.set(key, now);
        if (now + by < 0n) refuse("insufficient balance");
        if (now + by > U64) refuse("overflow");
        let row = this.balances.get(account);
        if (!row) this.balances.set(account, (row = new Map()));
        row.set(token, now + by);
    }
    fund(account: string, token: number, amount: bigint) {
        let row = this.wallet.get(account);
        if (!row) this.wallet.set(account, (row = new Map()));
        row.set(token, (row.get(token) ?? 0n) + amount);
    }

    private market(id: number): MarketState {
        return this.markets[id - 1] ?? refuse("no market");
    }
    private touchLevel(level: LevelState, gen: Gen) {
        this.touchedLevels.set(`${level.market}/${level.side}/${priceKey(level.m, level.x)}/${gen.g}`, [level, gen]);
    }
    private openGen(level: LevelState): Gen | undefined {
        const last = level.gens[level.gens.length - 1];
        return last?.open ? last : undefined;
    }
    /** The best level of a side that offers something: asks lowest, bids highest. */
    private best(m: MarketState, side: number, usable: (level: LevelState, gen: Gen) => boolean): [LevelState, Gen] | undefined {
        let found: [LevelState, Gen] | undefined;
        let foundKey = 0;
        for (const [key, level] of m.levels[side]) {
            const gen = this.openGen(level);
            if (!gen || !usable(level, gen)) continue;
            if (!found || (side === 1 ? key < foundKey : key > foundKey)) {
                found = [level, gen];
                foundKey = key;
            }
        }
        return found;
    }

    // ---- Amendment 15 with its note 1: the exchange collects by itself ----
    /** False: a build from before Amendment 15 (no collect, no `cancelAll`, no `page`; a claim that pays nothing is refused). */
    collects = true;
    /** M1: an account's turn, a page number. */
    private turn = new Map<string, number>();
    /** The orders this action's collect removed, with their market (M4). */
    private removedHere = new Map<number, number>();
    /** What this action's collect paid for each order it settled: the offered asset given back, and the proceeds (note 3, point 67). */
    private paidHere = new Map<number, { side: number; back: bigint; paid: bigint }>();
    private pageOf(account: string, page: number): OrderState[] {
        return [...this.orders.values()].filter((o) => o.owner === account && o.page === page).sort((a, b) => a.id - b.id);
    }
    /** P1: the lowest-numbered page of the account with room; -1: all eight are full. */
    private roomIn(account: string): number {
        for (let page = 0; page < MAX_ORDERS / PAGE_ORDERS; page++) if (this.pageOf(account, page).length < PAGE_ORDERS) return page;
        return -1;
    }
    /** P2: every order of the page settled as a claim settles one. */
    private settle(o: OrderState) {
        const m = this.markets[o.market - 1];
        const { gen, remaining, claimable } = this.figures(o);
        const [offered, other] = o.side === 0 ? [m.quote, m.base] : [m.base, m.quote];
        if (claimable === 0n && gen.open) return;
        this.move(o.owner, other, claimable);
        o.taken += claimable;
        this.paidHere.set(o.id, { side: o.side, back: gen.open ? 0n : remaining, paid: claimable });
        if (!gen.open) {
            this.move(o.owner, offered, remaining);
            this.removedHere.set(o.id, o.market);
            this.gone(o);
        } else {
            this.out.push({ name: "orderChanged", account: o.owner, order: o.id, market: o.market, side: o.side, m: o.m, x: o.x, generation: o.generation, shares: o.s, acc0: o.acc0, taken: o.taken, open: true });
        }
    }
    /** M1: collects the account's next page not yet collected in this action. False: none is left. */
    private collectNext(account: string, done: Set<number>): boolean {
        const pages = MAX_ORDERS / PAGE_ORDERS;
        const turn = this.turn.get(account) ?? 0;
        for (let step = 0; step < pages; step++) {
            const page = (turn + step) % pages;
            if (done.has(page)) continue;
            const orders = this.pageOf(account, page);
            if (orders.length === 0) continue;
            done.add(page);
            for (const o of orders) this.settle(o);
            this.turn.set(account, (page + 1) % pages);
            return true;
        }
        return false;
    }
    /** A build from before Amendment 13: the candles of 5 and 15 seconds are `bad interval`. */
    fourIntervals = false;
    /** How many pages each action collected, newest last (for the tests). */
    collected: number[] = [];

    /** Runs one action: all of it or nothing; its events go out as one block. */
    private run<T>(account: string, body: () => T, collecting = true): T {
        const snapshot = this.snapshot();
        const turns = new Map(this.turn);
        this.out = [];
        this.touchedLevels.clear();
        this.touchedPools.clear();
        this.before.clear();
        this.removedHere.clear();
        this.paidHere.clear();
        try {
            // M2: the minimum, one page, before anything else. P3 with M3: where the action would be short (or,
            // P4, would find no room for a new order), the next page, and the action again; refused only when
            // no page is left.
            const done = new Set<number>();
            const collect = this.collects && collecting;
            if (collect) this.collectNext(account, done);
            let result: T;
            for (;;) {
                const mid = this.snapshot();
                const said = this.out.length;
                try {
                    result = body();
                    break;
                } catch (e) {
                    if (!collect || !(e instanceof Refused) || (e.message !== "insufficient balance" && e.message !== "too many orders")) throw e;
                    this.restore(mid);
                    this.out.length = said;
                    this.touchedLevels.clear();
                    this.touchedPools.clear();
                    if (!this.collectNext(account, done)) throw e;
                }
            }
            this.collected.push(done.size);
            for (const id of this.touchedPools) {
                const m = this.markets[id - 1];
                this.out.push({ name: "poolChanged", market: id, poolBase: m.x, poolQuote: m.y, shares: m.t, feeBase: m.fx, feeQuote: m.fy });
            }
            for (const [level, gen] of this.touchedLevels.values()) {
                this.out.push({ name: "levelChanged", market: level.market, side: level.side, m: level.m, x: level.x, generation: gen.g, remaining: gen.r, shares: gen.s, acc: gen.acc, open: gen.open });
            }
            for (const [key, was] of this.before) {
                const [who, token] = key.split("/");
                const now = this.balance(who, Number(token));
                if (now !== was) this.out.push({ name: "balanceChanged", account: who, token: Number(token), amount: now });
            }
            const time = this.clock();
            for (const e of this.out) {
                if (e.name === "traded") {
                    this.trades.set(e.market, [e, ...(this.trades.get(e.market) ?? [])]);
                    this.log.push({ market: e.market, block: this.block + 1, time, base: e.base, quote: e.quote });
                    this.times.set(e, time);
                    this.blocks.set(e, this.block + 1);
                }
                if (e.name === "activity") {
                    this.history.set(e.account, [e, ...(this.history.get(e.account) ?? [])]);
                    this.times.set(e, time);
                    this.blocks.set(e, this.block + 1);
                }
            }
            this.block += 1;
            const events = this.out;
            this.out = [];
            for (const listener of this.listeners) listener(this.block, events, time);
            return result;
        } catch (e) {
            this.restore(snapshot);
            this.turn = turns;
            throw e instanceof Refused ? new Error(e.message) : e;
        }
    }
    /**
     * Several actions as ONE transaction: all of them or none. (Each action is still a block of its own here; none
     * of them is told to anybody unless all were applied.)
     */
    transaction(body: () => void) {
        const before = { state: this.snapshot(), block: this.block, log: [...this.log], trades: new Map(this.trades), history: new Map(this.history) };
        const told = this.listeners;
        const queue: [number, ServiceEvent[], number][] = [];
        this.listeners = [(block, events, time) => void queue.push([block, events, time])];
        try {
            body();
        } catch (e) {
            this.restore(before.state);
            this.block = before.block;
            this.log = before.log;
            this.trades = before.trades;
            this.history = before.history;
            throw e;
        } finally {
            this.listeners = told;
        }
        this.transactions.push(queue.length);
        for (const [block, events, time] of queue) for (const listener of told) listener(block, events, time);
    }
    /** How many actions each transaction made with `transaction` had. */
    transactions: number[] = [];
    private snapshot() {
        return {
            wallet: new Map([...this.wallet].map(([k, v]) => [k, new Map(v)] as const)),
            balances: new Map([...this.balances].map(([k, v]) => [k, new Map(v)] as const)),
            markets: this.markets.map((m) => ({
                ...m,
                pool: new Map(m.pool),
                levels: m.levels.map((side) => new Map([...side].map(([k, l]) => [k, { ...l, gens: l.gens.map((g) => ({ ...g })) }] as const))) as MarketState["levels"],
            })),
            orders: new Map([...this.orders].map(([k, o]) => [k, { ...o }] as const)),
            nextOrder: this.nextOrder,
        };
    }
    private restore(s: ReturnType<MockService["snapshot"]>) {
        this.wallet = s.wallet;
        this.balances = s.balances;
        this.markets = s.markets;
        this.orders = s.orders;
        this.nextOrder = s.nextOrder;
    }
    private activity(account: string, market: number, kind: number, f: Partial<{ token: number; amount: bigint; base: bigint; quote: bigint; fee: bigint; order: number }>) {
        this.out.push({ name: "activity", account, market, kind, token: f.token ?? 0, amount: f.amount ?? 0n, base: f.base ?? 0n, quote: f.quote ?? 0n, fee: f.fee ?? 0n, order: f.order ?? 0 });
    }

    // ---- actions ----
    deposit(sender: string, token: number, amount: bigint) {
        this.run(sender, () => {
            if (amount <= 0n) refuse("zero amount");
            const held = this.wallet.get(sender)?.get(token) ?? 0n;
            if (held < amount) refuse("insufficient balance");
            this.wallet.get(sender)!.set(token, held - amount);
            this.move(sender, token, amount);
            this.activity(sender, 0, KIND.deposit, { token, amount });
        });
    }
    withdraw(sender: string, token: number, amount: bigint) {
        this.run(sender, () => {
            if (amount <= 0n) refuse("zero amount");
            this.move(sender, token, -amount);
            this.fund(sender, token, amount);
            this.activity(sender, 0, KIND.withdraw, { token, amount });
        });
    }
    create(sender: string, base: number, quote: number, x0: bigint, y0: bigint): number {
        return this.run(sender, () => {
            if (base === quote) refuse("same token");
            if (x0 < MIN_POOL || y0 < MIN_POOL) refuse("pool too small");
            this.move(sender, base, -x0);
            this.move(sender, quote, -y0);
            const id = this.markets.length + 1;
            this.markets.push({ id, base, quote, x: x0, y: y0, t: x0, fx: 0n, fy: 0n, pool: new Map([[sender, x0]]), levels: [new Map(), new Map()] });
            this.out.push({ name: "marketCreated", market: id, base, quote });
            this.touchedPools.add(id);
            this.out.push({ name: "poolShareChanged", account: sender, market: id, shares: x0 });
            this.activity(sender, id, KIND.create, { base: x0, quote: y0 });
            return id;
        });
    }
    join(sender: string, market: number, shares: bigint) {
        this.run(sender, () => {
            const m = this.market(market);
            if (shares <= 0n) refuse("zero amount");
            const [dx, dy, dfx, dfy] = [m.x, m.y, m.fx, m.fy].map((v) => ceilDiv(v * shares, m.t));
            this.move(sender, m.base, -(dx + dfx));
            this.move(sender, m.quote, -(dy + dfy));
            m.x += dx;
            m.y += dy;
            m.fx += dfx;
            m.fy += dfy;
            m.t += shares;
            m.pool.set(sender, (m.pool.get(sender) ?? 0n) + shares);
            this.touchedPools.add(market);
            this.out.push({ name: "poolShareChanged", account: sender, market, shares: m.pool.get(sender)! });
            this.activity(sender, market, KIND.join, { base: dx + dfx, quote: dy + dfy });
        });
    }
    leave(sender: string, market: number, shares: bigint) {
        this.run(sender, () => {
            const m = this.market(market);
            if (shares <= 0n) refuse("zero amount");
            const held = m.pool.get(sender) ?? 0n;
            if (held < shares) refuse("insufficient shares");
            const [dx, dy, dfx, dfy] = [m.x, m.y, m.fx, m.fy].map((v) => (v * shares) / m.t);
            if (m.x - dx < MIN_POOL || m.y - dy < MIN_POOL) refuse("pool too small");
            m.x -= dx;
            m.y -= dy;
            m.fx -= dfx;
            m.fy -= dfy;
            m.t -= shares;
            m.pool.set(sender, held - shares);
            this.move(sender, m.base, dx + dfx);
            this.move(sender, m.quote, dy + dfy);
            this.touchedPools.add(market);
            this.out.push({ name: "poolShareChanged", account: sender, market, shares: held - shares });
            this.activity(sender, market, KIND.leave, { base: dx + dfx, quote: dy + dfy });
        });
    }

    /** Rule 6 with A2, A4, A7: the checks, then the join. The new order's id. */
    private rest(sender: string, m: MarketState, side: number, p: Price, amount: bigint): number {
        if (side !== 0 && side !== 1) refuse("bad side");
        if (!(p.m >= 512 && p.m <= 1023 && p.x >= -64 && p.x <= 64)) refuse("bad price");
        if (amount < MIN_ORDER) refuse("order too small");
        const offered = side === 0 ? m.quote : m.base;
        if (this.balance(sender, offered) < amount) refuse("insufficient balance");
        const key = priceKey(p.m, p.x);
        if (side === 0) {
            if (m.x - 1n >= MIN_POOL && quoteFloor(m.x - 1n, p) >= m.y + ceilDiv(m.y, m.x - 1n)) refuse("would cross");
            const ask = this.best(m, 1, (_, g) => g.r > 0n);
            if (ask && key >= priceKey(ask[0].m, ask[0].x)) refuse("would cross");
        } else {
            const dy = m.y / (m.x + 1n);
            if (m.y - dy >= MIN_POOL && quoteCeil(m.x + 1n, p) <= m.y - dy) refuse("would cross");
            const bid = this.best(m, 0, (_, g) => g.r > 0n);
            if (bid && key <= priceKey(bid[0].m, bid[0].x)) refuse("would cross");
        }
        let level = m.levels[side].get(key);
        if (!level) m.levels[side].set(key, (level = { market: m.id, side, m: p.m, x: p.x, gens: [] }));
        let gen = this.openGen(level);
        const s = !gen || gen.s === 0n ? amount : gen.s > gen.r * 65536n ? amount : (amount * gen.s) / gen.r;
        if (s === 0n) refuse("order too small");
        if ((gen && gen.s <= gen.r * 65536n ? gen.s : 0n) + s > SHARES_MAX) refuse("overflow");
        if (gen && gen.s > gen.r * 65536n) {
            // A4: a nearly empty generation is closed as it is, and not joined.
            gen.open = false;
            this.touchLevel(level, gen);
            gen = undefined;
        }
        if (!gen) level.gens.push((gen = { g: level.gens.length, r: 0n, s: 0n, acc: 0n, open: true }));
        gen.r += amount;
        gen.s += s;
        this.move(sender, offered, -amount);
        const id = this.nextOrder++;
        // P1, P4: into the lowest page with room; none: refused (after the pages were collected: see `run`).
        const page = this.roomIn(sender);
        if (page < 0) refuse("too many orders");
        this.orders.set(id, { id, owner: sender, market: m.id, side, m: p.m, x: p.x, generation: gen.g, s, acc0: gen.acc, taken: 0n, page });
        this.touchLevel(level, gen);
        this.out.push({ name: "orderChanged", account: sender, order: id, market: m.id, side, m: p.m, x: p.x, generation: gen.g, shares: s, acc0: gen.acc, taken: 0n, open: true });
        return id;
    }
    place(sender: string, market: number, side: number, m: number, x: number, amount: bigint): number {
        return this.run(sender, () => {
            const mk = this.market(market);
            const id = this.rest(sender, mk, side, { m, x }, amount);
            this.activity(sender, market, KIND.place, side === 0 ? { quote: amount, order: id } : { base: amount, order: id });
            return id;
        });
    }
    private figures(o: OrderState) {
        const level = this.markets[o.market - 1].levels[o.side].get(priceKey(o.m, o.x))!;
        const gen = level.gens[o.generation];
        const remaining = remainingOf(o.s, gen.r, gen.s);
        const claimable = earnedOf(o.s, gen.acc, o.acc0) - o.taken;
        return { level, gen, remaining, claimable: claimable > 0n ? claimable : 0n };
    }
    private gone(o: OrderState) {
        this.orders.delete(o.id);
        this.out.push({ name: "orderChanged", account: o.owner, order: o.id, market: o.market, side: o.side, m: o.m, x: o.x, generation: o.generation, shares: o.s, acc0: o.acc0, taken: o.taken, open: false });
    }
    /** What the collect of this very action paid for an order, as an entry's amounts (the offered asset back, the proceeds). */
    private paidFor(order: number, side: number, back = 0n, paid = 0n) {
        const before = this.paidHere.get(order);
        const [b, p] = [back + (before?.back ?? 0n), paid + (before?.paid ?? 0n)];
        return side === 0 ? { quote: b, base: p, order } : { base: b, quote: p, order };
    }
    /**
     * M4 with note 3, point 67: a cancel or claim of an order this very action's collect removed succeeds, and its
     * entry carries what THIS ACTION paid for that order (the collect did); it is no error.
     */
    private settledHere(sender: string, order: number, kind: number): boolean {
        const market = this.removedHere.get(order);
        if (market === undefined) return false;
        this.activity(sender, market, kind, this.paidFor(order, this.paidHere.get(order)?.side ?? 0));
        return true;
    }
    cancel(sender: string, order: number) {
        this.run(sender, () => {
            if (this.settledHere(sender, order, KIND.cancel)) return;
            const o = this.orders.get(order) ?? refuse("no order");
            // (P5: an id that is not in the sender's own pages is `no order`; a build from before says `not owner`.)
            if (o.owner !== sender) refuse(this.collects ? "no order" : "not owner");
            this.cancelOne(sender, o);
        });
    }
    /** P6: every order of the sender in a market (0: in all), page by page, in order of id, each as `cancel`. */
    cancelAll(sender: string, market: number) {
        if (!this.collects) throw new Error("no such action: cancelAll");
        this.run(
            sender,
            () => {
                if (market !== 0) this.market(market);
                const mine = [...this.orders.values()].filter((o) => o.owner === sender && (market === 0 || o.market === market)).sort((a, b) => a.page - b.page || a.id - b.id);
                if (mine.length === 0) refuse("nothing done");
                for (const o of mine) this.cancelOne(sender, o);
            },
            false,
        );
    }
    private cancelOne(sender: string, o: OrderState) {
        {
            const order = o.id;
            const m = this.markets[o.market - 1];
            const { level, gen, remaining, claimable } = this.figures(o);
            const [offered, other] = o.side === 0 ? [m.quote, m.base] : [m.base, m.quote];
            this.move(sender, offered, remaining);
            this.move(sender, other, claimable);
            o.taken += claimable;
            if (gen.open) {
                gen.r -= remaining;
                gen.s -= o.s;
                if (gen.s === 0n && gen.r > 0n) gen.open = false;
                this.touchLevel(level, gen);
            }
            this.gone(o);
            this.activity(sender, o.market, KIND.cancel, this.paidFor(order, o.side, remaining, claimable));
        }
    }
    claim(sender: string, order: number) {
        this.run(sender, () => {
            if (this.settledHere(sender, order, KIND.claim)) return;
            const o = this.orders.get(order) ?? refuse("no order");
            if (o.owner !== sender) refuse(this.collects ? "no order" : "not owner");
            const m = this.markets[o.market - 1];
            const { gen, remaining, claimable } = this.figures(o);
            // (P5: under Amendment 15 a claim succeeds whether or not anything was paid.)
            if (claimable === 0n && gen.open && !this.collects) refuse("nothing done");
            const [offered, other] = o.side === 0 ? [m.quote, m.base] : [m.base, m.quote];
            this.move(sender, other, claimable);
            o.taken += claimable;
            let back = 0n;
            if (!gen.open) {
                back = remaining;
                this.move(sender, offered, remaining);
                this.gone(o);
            } else {
                this.out.push({ name: "orderChanged", account: sender, order, market: o.market, side: o.side, m: o.m, x: o.x, generation: o.generation, shares: o.s, acc0: o.acc0, taken: o.taken, open: true });
            }
            this.activity(sender, o.market, KIND.claim, this.paidFor(order, o.side, back, claimable));
        });
    }

    /** The largest v in [0, most] for which `ok(v)` holds (ok is true up to some point and false after). */
    private largest(most: bigint, ok: (v: bigint) => boolean): bigint {
        if (most <= 0n) return 0n;
        if (ok(most)) return most;
        let [low, high] = [0n, most];
        while (high - low > 1n) {
            const mid = (low + high) / 2n;
            if (ok(mid)) low = mid;
            else high = mid;
        }
        return low;
    }
    take(sender: string, market: number, side: number, amount: bigint, limit: Price | null, rest: boolean) {
        return this.run(sender, () => {
            const m = this.market(market);
            if (side !== 0 && side !== 1) refuse("bad side");
            if (amount <= 0n) refuse("zero amount");
            if (limit && !(limit.m >= 512 && limit.m <= 1023 && limit.x >= -64 && limit.x <= 64)) refuse("bad price");
            const limitKey = limit ? priceKey(limit.m, limit.x) : 0;
            let [left, legs, base, quote, fees, poolBase] = [amount, 0, 0n, 0n, 0n, 0n];
            // Bid levels closed and passed over by a sell: they count toward MAX_LEGS (X2), not in `traded.legs`.
            let passed = 0;
            const add = (gen: Gen, numerator: bigint) => {
                const next = gen.acc + (numerator << 64n) / gen.s;
                if (next > ACC_MAX) refuse("overflow");
                gen.acc = next;
            };
            while (left > 0n && legs + passed < MAX_LEGS) {
                if (side === 0) {
                    const a = this.best(m, 1, (_, g) => g.r > 0n);
                    const aKey = a ? priceKey(a[0].m, a[0].x) : 0;
                    const cheaper = (p: Price) => quoteFloor(m.x, p) > m.y;
                    if (limit && !cheaper(limit) && (!a || aKey > limitKey)) break;
                    let leg = false;
                    if (!a || cheaper(a[0])) {
                        const bound: Price | null = a && (!limit || aKey <= limitKey) ? a[0] : limit;
                        const dx = this.largest(left < m.x - MIN_POOL ? left : m.x - MIN_POOL, (v) => v === 0n || !bound || quoteFloor(m.x - v, bound) >= m.y + ceilDiv(m.y * v, m.x - v));
                        if (dx > 0n) {
                            const dy = ceilDiv(m.y * dx, m.x - dx);
                            this.move(sender, m.quote, -(dy + fee(dy)));
                            this.move(sender, m.base, dx);
                            m.x -= dx;
                            m.y += dy;
                            m.fy += fee(dy);
                            [left, base, quote, fees, poolBase] = [left - dx, base + dx, quote + dy, fees + fee(dy), poolBase + dx];
                            this.touchedPools.add(market);
                            leg = true;
                        }
                    }
                    if (!leg) {
                        if (!a || (limit && aKey > limitKey)) break;
                        const [level, gen] = a;
                        const d = left < gen.r ? left : gen.r;
                        const q = quoteCeil(d, level);
                        this.move(sender, m.quote, -(q + fee(q)));
                        this.move(sender, m.base, d);
                        gen.r -= d;
                        add(gen, q);
                        m.fy += fee(q);
                        if (gen.r === 0n) gen.open = false;
                        this.touchLevel(level, gen);
                        this.touchedPools.add(market);
                        [left, base, quote, fees] = [left - d, base + d, quote + q, fees + fee(q)];
                    }
                    legs += 1;
                } else {
                    // Bid levels that cannot buy one atom are closed as the search meets them.
                    let b: [LevelState, Gen] | undefined;
                    for (;;) {
                        b = this.best(m, 0, (_, g) => g.r > 0n);
                        if (!b || canBuy(b[1].r, b[0])) break;
                        b[1].open = false;
                        this.touchLevel(b[0], b[1]);
                        passed += 1;
                        if (legs + passed >= MAX_LEGS) {
                            b = undefined;
                            break;
                        }
                    }
                    if (legs + passed >= MAX_LEGS) break;
                    const bKey = b ? priceKey(b[0].m, b[0].x) : 0;
                    const better = (p: Price) => quoteCeil(m.x, p) < m.y;
                    if (limit && !better(limit) && (!b || bKey < limitKey)) break;
                    let leg = false;
                    if (!b || better(b[0])) {
                        const bound: Price | null = b && (!limit || bKey >= limitKey) ? b[0] : limit;
                        const dx = this.largest(left, (v) => {
                            if (v === 0n) return true;
                            const dy = (m.y * v) / (m.x + v);
                            return m.y - dy >= MIN_POOL && (!bound || quoteCeil(m.x + v, bound) <= m.y - dy);
                        });
                        // Amendment 8, H2: a leg that would pay the taker no quote is not made.
                        if (dx > 0n && (m.y * dx) / (m.x + dx) > 0n) {
                            const dy = (m.y * dx) / (m.x + dx);
                            this.move(sender, m.base, -(dx + fee(dx)));
                            this.move(sender, m.quote, dy);
                            m.x += dx;
                            m.fx += fee(dx);
                            m.y -= dy;
                            [left, base, quote, fees, poolBase] = [left - dx, base + dx, quote + dy, fees + fee(dx), poolBase + dx];
                            this.touchedPools.add(market);
                            leg = true;
                        }
                    }
                    if (!leg) {
                        if (!b || (limit && bKey < limitKey)) break;
                        const [level, gen] = b;
                        const can = baseFor(gen.r, level);
                        const d = left < can ? left : can;
                        const q = quoteFloor(d, level);
                        if (q === 0n) break;
                        this.move(sender, m.base, -(d + fee(d)));
                        this.move(sender, m.quote, q);
                        gen.r -= q;
                        add(gen, d);
                        m.fx += fee(d);
                        if (!canBuy(gen.r, level)) gen.open = false;
                        this.touchLevel(level, gen);
                        this.touchedPools.add(market);
                        [left, base, quote, fees] = [left - d, base + d, quote + q, fees + fee(d)];
                    }
                    legs += 1;
                }
            }
            let order = 0;
            if (rest && limit && left > 0n && legs + passed < MAX_LEGS) {
                try {
                    order = side === 0 ? this.rest(sender, m, 0, limit, quoteCeil(left, limit)) : this.rest(sender, m, 1, limit, left);
                } catch (e) {
                    if (!(e instanceof Refused)) throw e;
                }
            }
            if (legs === 0 && order === 0) refuse("nothing done");
            if (legs > 0) this.out.push({ name: "traded", market, side, base, quote, fee: fees, poolBase, legs });
            this.activity(sender, market, side === 1 && this.seventeen ? KIND.takeSold : KIND.take, { base, quote, fee: fees, order });
            return { base, quote, fee: fees, order };
        });
    }

    // ---- queries (section 4, W2): the GraphQL answer's `data` ----
    readonly public = {
        markets: (first: number, after?: string | null) => (this.requests.public++, page(this.markets.map((m) => this.marketRow(m)), first, after)),
        market: (id: number) => (this.markets[id - 1] ? this.marketRow(this.markets[id - 1]) : null),
        levels: (market: number, side: number, first: number, after?: string | null) => {
            const m = this.markets[market - 1];
            const rows = m
                ? [...m.levels[side].values()]
                      .map((level) => [level, this.openGen(level)] as const)
                      .filter(([, gen]) => gen && gen.r > 0n)
                      .sort(([a], [b]) => (side === 1 ? 1 : -1) * (priceKey(a.m, a.x) - priceKey(b.m, b.x)))
                      .map(([level, gen]) => ({ m: level.m, x: level.x, generation: gen!.g, remaining: gen!.r.toString(), shares: gen!.s.toString(), acc: gen!.acc.toString() }))
                : [];
            return page(rows, first, after);
        },
        trades: (market: number, first: number, after?: string | null) =>
            page((this.trades.get(market) ?? []).map((e) => (e.name === "traded" ? { market: e.market, side: e.side, base: e.base.toString(), quote: e.quote.toString(), fee: e.fee.toString(), poolBase: e.poolBase.toString(), legs: e.legs, time: this.timeOf(e), block: this.sixteen ? this.blockOf(e) : 0 } : null)), first, after),
        /** Amendment 16, R4: the markets with `bestBid` and `bestAsk` (null for an empty side); a build from before refuses the fields. */
        marketsWithBest: (first: number, after?: string | null) => {
            this.requests.public++;
            if (!this.sixteen) throw new Error('Cannot query field "bestBid" on type "Market"');
            const best = (m: MarketState, side: number) => {
                const found = this.best(m, side, (_, g) => g.r > 0n);
                return found ? { m: found[0].m, x: found[0].x } : null;
            };
            return page(this.markets.map((m) => ({ ...this.marketRow(m), bestBid: best(m, 0), bestAsk: best(m, 1) })), first, after);
        },
    };
    /** How many trades of a market the index has not taken yet (they are in blocks it trails by). */
    notIndexed(market: number): number {
        return this.log.filter((t) => t.market === market && t.block > this.block - this.indexLag).length;
    }
    /**
     * Amendment 11, C1: `public { candles(market, interval, first, after) }`, newest first. An interval other than the
     * four is the query error `bad interval`; a market that does not exist is an empty page. Kept as the index service
     * keeps them: each trade folded in as it is taken, in emission order, by its block's time.
     */
    candles(market: number, interval: number, first: number, after?: string | null) {
        this.requests.public++;
        if (!(INTERVALS as readonly number[]).includes(interval) || (this.fourIntervals && interval < 60)) throw new Error("bad interval");
        const rows: Candle[] = [];
        for (const t of this.log) if (t.market === market && t.block <= this.block - this.indexLag) foldTrade(rows, interval, t.time, t.base, t.quote);
        const text = rows.reverse().map((c) => ({
            start: c.start,
            openQuote: `${c.openQuote}`,
            openBase: `${c.openBase}`,
            highQuote: `${c.highQuote}`,
            highBase: `${c.highBase}`,
            lowQuote: `${c.lowQuote}`,
            lowBase: `${c.lowBase}`,
            closeQuote: `${c.closeQuote}`,
            closeBase: `${c.closeBase}`,
            volumeBase: `${c.volumeBase}`,
            volumeQuote: `${c.volumeQuote}`,
            trades: c.trades,
        }));
        return page(text, Math.min(first, 100), after);
    }
    /**
     * A past to look at: `count` candles' worth of trades at `interval` seconds, ending now, with a gap of two hours
     * here and there (no trade, so no candle). Not actions: only the log the candles are kept from.
     */
    seedHistory(market: number, count: number, interval = 60) {
        const now = this.clock();
        const past: MockService["log"] = [];
        let time = now - (now % interval) - interval;
        let price = 100;
        for (let i = 0; i < count; i++) {
            const trades = 1 + ((i * 7) % 4);
            for (let k = 0; k < trades; k++) {
                price = Math.max(80, Math.min(125, price + Math.sin(i * 0.37 + k) * 0.22 + (((i * 31 + k * 17) % 11) - 5) * 0.03));
                const base = BigInt(20_000 + ((i * 13 + k * 29) % 40) * 9_000);
                past.push({ market, block: 0, time: time + interval - 1 - k * Math.max(1, Math.floor(interval / 5)), base, quote: BigInt(Math.round(Number(base) * price)) });
            }
            time -= i % 37 === 36 ? 7200 + interval : interval;
        }
        past.sort((a, b) => a.time - b.time);
        this.log = [...past, ...this.log];
    }
    private marketRow(m: MarketState) {
        return { id: m.id, base: m.base, quote: m.quote, poolBase: m.x.toString(), poolQuote: m.y.toString(), shares: m.t.toString(), feeBase: m.fx.toString(), feeQuote: m.fy.toString() };
    }
    /** `me(user)`: answered only to the user asked about (A11: for another it is an error). */
    me(caller: string, user: string) {
        if (caller !== user || user === "") throw new Error("a personal query is answered to its own user only");
        this.requests.personal++;
        const entry = (e: ServiceEvent) => (e.name === "activity" ? { market: e.market, kind: e.kind, token: e.token, amount: e.amount.toString(), base: e.base.toString(), quote: e.quote.toString(), fee: e.fee.toString(), order: e.order, time: this.timeOf(e), block: this.sixteen ? this.blockOf(e) : 0 } : null);
        return {
            balances: (first: number, after?: string | null) => page([...(this.balances.get(user) ?? [])].filter(([, amount]) => amount > 0n).sort(([a], [b]) => a - b).map(([token, amount]) => ({ token, amount: amount.toString() })), first, after),
            poolShares: (first: number, after?: string | null) => page(this.markets.filter((m) => (m.pool.get(user) ?? 0n) > 0n).map((m) => ({ market: m.id, shares: m.pool.get(user)!.toString() })), first, after),
            // (Amendment 16, R1: market 0 is every market, by page then by id.)
            orders: (market: number, first: number, after?: string | null) =>
                page([...this.orders.values()].filter((o) => o.owner === user && (o.market === market || (market === 0 && this.sixteen))).sort((a, b) => (market === 0 ? a.page - b.page || a.id - b.id : a.id - b.id)).map((o) => {
                    const { gen, remaining, claimable } = this.figures(o);
                    return { ...(this.collects ? { page: o.page } : {}), open: gen.open, id: o.id, market: o.market, side: o.side, m: o.m, x: o.x, generation: o.generation, shares: o.s.toString(), acc0: o.acc0.toString(), taken: o.taken.toString(), remaining: remaining.toString(), claimable: claimable.toString() };
                }), first, after),
            history: (market: number, first: number, after?: string | null) => page((this.history.get(user) ?? []).filter((e) => e.name === "activity" && e.market === market).map(entry), first, after),
            /** Amendment 16, R3: the entries of every market, newest first. */
            activity: (first: number, after?: string | null) => {
                if (!this.sixteen) throw new Error('Cannot query field "activity" on type "Me"');
                return page((this.history.get(user) ?? []).map(entry), first, after);
            },
        };
    }
}
