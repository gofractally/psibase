// A TEST DOUBLE of the client plugin, over the mock service: the same
// methods and the same `block` events as the real plugin
// (../../client-plugin), with the same fold in the page's language. For
// developing and measuring the page with no chain; not in the production
// bundle.
import type { ClientPluginState } from "@psibase/common-lib";

import { MOST_CLAIMS, type Need, claimsFor, staleRefusal } from "../lib/funds";
import { ceilDiv, earnedOf, priceKey, remainingOf } from "../lib/num";
import type { Delta, Entered, Events, Level, Methods, Mine, Order, TokenInfo, TradePlugin } from "../lib/plugin";
import { MockService, type ServiceEvent, audience } from "./service";

type Gen = { r: bigint; s: bigint; acc: bigint; open: boolean };
type Held = { id: number; market: number; side: number; m: number; x: number; generation: number; s: bigint; acc0: bigint; taken: bigint; remaining: bigint; earned: bigint; saidClosed?: boolean };

const genKey = (market: number, side: number, m: number, x: number, generation: number) => `${market}/${side}/${priceKey(m, x)}/${generation}`;
const emptyDelta = (block: number): Delta => ({ block, time: 0, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] });
/** A side's best price as far as known (the twin of `fold::Best`): null: not known; m 0: the side is empty. */
type Best = { m: number; x: number } | null;
const EMPTY: Best = { m: 0, x: 0 };
/** For a build that lists orders one market at a time: the most markets each of which is asked. */
export const MOST_MARKETS_ASKED = 8;

const SIGNED_OUT = "signed-out: the network no longer takes this sign-in; sign in again";
const unknownToken = (id: number): TokenInfo => ({ id, precision: 0, label: `Token ${id}`, known: false });

export const TOKENS: TokenInfo[] = [
    { id: 1, precision: 4, label: "PSI", known: true },
    { id: 2, precision: 4, label: "USD", known: true },
    { id: 3, precision: 6, label: "GOLD", known: true },
];

export class MockPlugin implements TradePlugin {
    user = "";
    private market = 0;
    private ownLoaded = false;
    private book: [Map<number, { generation: number; gen: Gen }>, Map<number, { generation: number; gen: Gen }>] = [new Map(), new Map()];
    private orders = new Map<number, Held>();
    private byGen = new Map<string, number[]>();
    private gens = new Map<string, Gen>();
    private handlers: { [K in keyof Events]: Set<(args: Events[K]) => void> } = { block: new Set(), reset: new Set() };
    private stateHandlers = new Set<(s: ClientPluginState) => void>();
    private sessionHandlers = new Set<(s: ClientPluginState) => void>();
    private session = 1;
    /** What a refusal of the wallet looks like once, for the deposit ticket's test. */
    walletAsksOnce = false;
    walletGranted = false;
    /** As against a build of the service from before Amendment 11: no `candles` query. */
    noCandles = false;
    /**
     * As on a network that lets nobody in unidentified (the identity gate): the wallet's plugin reads the token
     * service's host, which is not public, and for a visitor that read is answered "sign-in required"; the client
     * host then takes the session for ended, tells every page so and fails every later call.
     */
    gate = false;
    /** As the plugin was before the visitor's fault was mended: the wallet is asked a token's name for a visitor too. */
    asksWalletForVisitor = false;
    /** How many times the wallet's plugin was asked anything, and how many of them for a visitor. */
    walletReads = { all: 0, visitor: 0 };
    private over = false;
    /** The stored balances, as the plugin holds them (from `mine` and `balanceChanged`). */
    private balances = new Map<number, string>();
    /** The events are not heard for now: what the plugin holds is a moment old (the same account acts on another device). */
    deaf = false;
    /** False: as under a service that settles what an action needs by itself: nothing is put in front. */
    front = true;
    /** For the tests: the claims put in front of the last spending action, and how often the orders were read again after a stale refusal. */
    sent = { claims: [] as number[], rereads: 0, funded: [] as [number, string][] };
    /** As against a build from before Amendment 12: a listed trade and a history entry have no `time`. */
    noTime = false;
    /** As a host that says a block's time on the block's notice, after the block's events (false: a host that says none). */
    blockTimes = true;
    /** The orders of every market are held and followed (Amendment 16, R1, or read market by market). */
    private allOrders = false;
    /** Each market's best prices as far as known (read by `spreads`, then kept by `levelChanged` where that suffices). */
    private best = new Map<number, [Best, Best]>();
    private marketsMore = false;

    constructor(readonly service: MockService) {
        service.onBlock((block, events, time) => {
            this.message(block, events);
            // The block's own notice, which follows its events: the block's time.
            if (this.blockTimes) this.emit("block", { delta: { ...emptyDelta(block), time } });
        });
    }

    // ---- the fold: the twin of client-plugin/src/fold.rs ----
    private message(block: number, all: ServiceEvent[]) {
        if (this.deaf) return;
        const delta = emptyDelta(block);
        const touchedGens: string[] = [];
        const touchedOrders = new Set<number>();
        const gone: Order[] = [];
        // (What the node would send this connection: public events and the user's own.)
        const events = all.filter((e) => audience(e) === null || audience(e) === this.user);
        for (const e of events) {
            switch (e.name) {
                case "marketCreated":
                    if (this.best.size > 0 && !this.best.has(e.market)) this.best.set(e.market, [EMPTY, EMPTY]);
                    if (!delta.markets.some((row) => row.id === e.market)) delta.markets.push(this.marketRow({ id: e.market, base: e.base, quote: e.quote, poolBase: "0", poolQuote: "0", shares: "0", feeBase: "0", feeQuote: "0" }));
                    break;
                case "poolChanged": {
                    const m = this.service.markets[e.market - 1];
                    delta.markets = delta.markets.filter((row) => row.id !== e.market);
                    delta.markets.push(this.marketRow({ id: e.market, base: m.base, quote: m.quote, poolBase: `${e.poolBase}`, poolQuote: `${e.poolQuote}`, shares: `${e.shares}`, feeBase: `${e.feeBase}`, feeQuote: `${e.feeQuote}` }));
                    break;
                }
                case "levelChanged": {
                    const key = genKey(e.market, e.side, e.m, e.x, e.generation);
                    const gen = { r: e.remaining, s: e.shares, acc: e.acc, open: e.open };
                    this.gens.set(key, gen);
                    touchedGens.push(key);
                    if (this.bestChanged(e)) {
                        const row = delta.markets.find((r) => r.id === e.market) ?? this.marketRow(this.service.public.market(e.market)!);
                        delta.markets = delta.markets.filter((r) => r.id !== e.market);
                        delta.markets.push(this.marketRow({ id: row.id, base: row.base, quote: row.quote, poolBase: row.pool_base, poolQuote: row.pool_quote, shares: row.shares, feeBase: row.fee_base, feeQuote: row.fee_quote }));
                    }
                    if (e.market !== this.market) break;
                    const side = this.book[e.side];
                    const price = priceKey(e.m, e.x);
                    const held = side.get(price);
                    const row: Level = { market: e.market, side: e.side, m: e.m, x: e.x, generation: e.generation, remaining: `${e.remaining}`, gone: false };
                    if (e.open && e.remaining > 0n) {
                        if (!held || held.generation <= e.generation) {
                            side.set(price, { generation: e.generation, gen });
                            delta.levels.push(row);
                        }
                    } else if (held && held.generation === e.generation) {
                        side.delete(price);
                        delta.levels.push({ ...row, gone: true });
                    }
                    break;
                }
                case "traded":
                    if (e.market === this.market) delta.trades.push({ market: e.market, side: e.side, base: `${e.base}`, quote: `${e.quote}`, fee: `${e.fee}`, pool_base: `${e.poolBase}`, legs: e.legs, block, time: 0 });
                    break;
                case "balanceChanged":
                    if (this.ownLoaded) this.balances.set(e.token, `${e.amount}`);
                    if (this.ownLoaded) delta.balances.push({ token: e.token, amount: `${e.amount}` });
                    break;
                case "poolShareChanged":
                    if (this.ownLoaded) delta.shares.push({ market: e.market, shares: `${e.shares}` });
                    break;
                case "orderChanged": {
                    if (!this.ownLoaded || (e.market !== this.market && !this.allOrders)) break;
                    const before = this.orders.get(e.order);
                    if (!e.open) {
                        if (before) this.drop(before);
                        gone.push({ id: e.order, market: e.market, side: e.side, m: e.m, x: e.x, generation: e.generation, taken: `${e.taken}`, remaining: "0", claimable: "0", closed: true, gone: true });
                        break;
                    }
                    this.hold({ id: e.order, market: e.market, side: e.side, m: e.m, x: e.x, generation: e.generation, s: e.shares, acc0: e.acc0, taken: e.taken, remaining: before?.remaining ?? 0n, earned: before && before.earned > e.taken ? before.earned : e.taken, saidClosed: before?.saidClosed });
                    touchedOrders.add(e.order);
                    break;
                }
                case "activity":
                    if (this.ownLoaded) delta.activity.push({ market: e.market, kind: e.kind, token: e.token, amount: `${e.amount}`, base: `${e.base}`, quote: `${e.quote}`, fee: `${e.fee}`, order: e.order, time: 0, block });
                    break;
            }
        }
        // The events were applied as a set; now the orders of what they touched, each once.
        for (const key of touchedGens) for (const id of this.byGen.get(key) ?? []) touchedOrders.add(id);
        for (const id of touchedOrders) {
            const held = this.orders.get(id);
            if (!held) continue;
            this.derive(held);
            delta.orders.push(this.row(held));
        }
        delta.orders.push(...gone);
        for (const key of touchedGens) if (!this.byGen.has(key)) this.gens.delete(key);
        if (delta.markets.length + delta.levels.length + delta.trades.length + delta.balances.length + delta.shares.length + delta.orders.length + delta.activity.length > 0) this.emit("block", { delta });
    }
    /** A market's row as a view is told it: with its best prices as far as known (the twin of `State::with_best`). */
    private marketRow(m: { id: number; base: number; quote: number; poolBase: string; poolQuote: string; shares: string; feeBase: string; feeQuote: string }) {
        const [bid, ask] = this.best.get(m.id) ?? [null, null];
        return { id: m.id, base: m.base, quote: m.quote, pool_base: m.poolBase, pool_quote: m.poolQuote, shares: m.shares, fee_base: m.feeBase, fee_quote: m.feeQuote, bid_m: bid?.m ?? 0, bid_x: bid?.x ?? 0, bid_known: !!bid, ask_m: ask?.m ?? 0, ask_x: ask?.x ?? 0, ask_known: !!ask };
    }
    private marketRows() {
        return this.service.public.markets(50).edges.map((e) => this.marketRow(e.node));
    }
    /** A `levelChanged` of any market against what is known of its best prices (the twin of `State::best_changed`). True: the side's best changed. */
    private bestChanged(e: { market: number; side: number; m: number; x: number; remaining: bigint; open: boolean }): boolean {
        const best = this.best.get(e.market);
        if (!best) return false;
        const was = best[e.side];
        if (was === null) return false;
        const offers = e.open && e.remaining > 0n;
        const price = priceKey(e.m, e.x);
        let next: Best = was;
        if (was.m === 0) next = offers ? { m: e.m, x: e.x } : was;
        else if (offers) next = (e.side === 0 ? price > priceKey(was.m, was.x) : price < priceKey(was.m, was.x)) ? { m: e.m, x: e.x } : was;
        else if (priceKey(was.m, was.x) === price) next = null;
        best[e.side] = next;
        return next !== was;
    }
    private genOf(h: Held): Gen | undefined {
        const said = this.gens.get(genKey(h.market, h.side, h.m, h.x, h.generation));
        if (said) return said;
        if (h.market !== this.market) return undefined;
        const row = this.book[h.side].get(priceKey(h.m, h.x));
        return row && row.generation === h.generation ? row.gen : undefined;
    }
    private derive(h: Held) {
        const gen = this.genOf(h);
        if (!gen) return;
        h.remaining = remainingOf(h.s, gen.r, gen.s);
        const earned = earnedOf(h.s, gen.acc, h.acc0);
        h.earned = earned > h.taken ? earned : h.taken;
    }
    private hold(h: Held) {
        const key = genKey(h.market, h.side, h.m, h.x, h.generation);
        this.orders.set(h.id, h);
        const ids = this.byGen.get(key) ?? [];
        if (!ids.includes(h.id)) ids.push(h.id);
        this.byGen.set(key, ids);
        const gen = this.genOf(h);
        if (gen) this.gens.set(key, gen);
    }
    private drop(h: Held) {
        const key = genKey(h.market, h.side, h.m, h.x, h.generation);
        this.orders.delete(h.id);
        const ids = (this.byGen.get(key) ?? []).filter((id) => id !== h.id);
        if (ids.length) this.byGen.set(key, ids);
        else {
            this.byGen.delete(key);
            this.gens.delete(key);
        }
    }
    private row(h: Held): Order {
        const said = this.gens.get(genKey(h.market, h.side, h.m, h.x, h.generation));
        const inBook = h.market === this.market ? this.book[h.side].get(priceKey(h.m, h.x)) : undefined;
        const closed = !!h.saidClosed || (said ? !said.open : !!inBook && inBook.generation > h.generation);
        return { id: h.id, market: h.market, side: h.side, m: h.m, x: h.x, generation: h.generation, taken: `${h.taken}`, remaining: `${h.remaining}`, claimable: `${h.earned - h.taken}`, closed, gone: false };
    }

    // ---- the plugin's surface ----
    private emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of this.handlers[event]) handler(args);
    }
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void {
        this.handlers[event].add(handler);
        return () => this.handlers[event].delete(handler);
    }
    state(): ClientPluginState {
        if (this.over) return { status: "stale", reason: SIGNED_OUT, user: "", service: "trade", session: 0 } as unknown as ClientPluginState;
        return { status: "live", reason: "", user: this.user, service: "trade", session: this.session } as unknown as ClientPluginState;
    }
    /** One read through the wallet's plugin (a token's name, a balance, a permission). */
    private wallet() {
        this.walletReads.all += 1;
        if (this.user !== "") return;
        this.walletReads.visitor += 1;
        if (!this.gate) return;
        // The node's "sign-in required" to nobody: the host's session is over.
        this.over = true;
        for (const handler of this.stateHandlers) handler(this.state());
        throw new Error(SIGNED_OUT);
    }
    /** How the tokens are written: the wallet's word; for a visitor it is not asked (the twin of the plugin's `learn`). */
    private learn(ids: number[]): TokenInfo[] {
        return ids.map((id) => {
            if (this.user === "" && !this.asksWalletForVisitor) return unknownToken(id);
            try {
                this.wallet();
            } catch {
                return unknownToken(id);
            }
            return TOKENS.find((t) => t.id === id) ?? unknownToken(id);
        });
    }
    onState(handler: (state: ClientPluginState) => void): () => void {
        this.stateHandlers.add(handler);
        handler(this.state());
        return () => this.stateHandlers.delete(handler);
    }
    onSession(handler: (state: ClientPluginState) => void): () => void {
        this.sessionHandlers.add(handler);
        return () => this.sessionHandlers.delete(handler);
    }
    proceed(): void {}
    /** Another account, or nobody: a new session, as the supervisor would start one. */
    signIn(user: string) {
        this.user = user;
        this.over = false;
        this.session += 1;
        this.ownLoaded = false;
        this.allOrders = false;
        this.orders.clear();
        this.byGen.clear();
        for (const handler of this.stateHandlers) handler(this.state());
        for (const handler of this.sessionHandlers) handler(this.state());
    }

    private holdNode(node: { id: number; market: number; side: number; m: number; x: number; generation: number; shares: string; acc0: string; taken: string; remaining: string; claimable: string; open: boolean }) {
        this.hold({ id: node.id, market: node.market, side: node.side, m: node.m, x: node.x, generation: node.generation, s: BigInt(node.shares), acc0: BigInt(node.acc0), taken: BigInt(node.taken), remaining: BigInt(node.remaining), earned: BigInt(node.claimable) + BigInt(node.taken), saidClosed: !node.open });
    }
    private readMine(market: number): Mine {
        const s = this.service;
        const user = this.user;
        const me = s.me(user, user);
        this.orders.clear();
        this.byGen.clear();
        this.ownLoaded = true;
        // (Amendment 16, R1: a build that has it lists the orders of every market under market 0; one that has not
        // refused the first text, which asked `activity` too, and is asked the open market's.)
        const all = s.sixteen && s.collects;
        // (The real plugin's first text is refused by such a build, once, and asked again without what it lacks.)
        if (!all) s.requests.personal++;
        let orders = me.orders(all ? 0 : market, 100);
        let more = orders.pageInfo.hasNextPage;
        for (const { node } of orders.edges) this.holdNode(node);
        // (An order's `page` is answered by a build with Amendment 15: it settles what an action needs by itself, and nothing is put in front.)
        this.front = !s.collects;
        while (all && more) {
            orders = s.me(user, user).orders(0, 100, orders.pageInfo.endCursor);
            more = orders.pageInfo.hasNextPage;
            for (const { node } of orders.edges) this.holdNode(node);
        }
        this.allOrders = all;
        const balances = me.balances(100).edges.map((e) => e.node);
        this.balances = new Map(balances.map((b) => [b.token, b.amount]));
        const tokens = new Set(TOKENS.slice(0, 2).map((t) => t.id));
        for (const b of balances) tokens.add(b.token);
        for (const h of this.orders.values()) for (const t of [s.markets[h.market - 1].base, s.markets[h.market - 1].quote]) tokens.add(t);
        return {
            block: s.block,
            user,
            market,
            balances,
            shares: me.poolShares(100).edges.map((e) => e.node),
            orders: [...this.orders.values()].map((h) => this.row(h)),
            more_orders: !all && more,
            tokens: this.learn([...tokens]),
            all_orders: all,
            collects: s.collects,
        };
    }
    /**
     * A transaction made from what is held of the account's orders (the twin of the plugin's `submit_from_orders`):
     * refused as stale, the orders are read again and it is made and sent ONCE more; the page is told to read again.
     */
    private fromOrders(used: boolean, send: () => void) {
        try {
            send();
        } catch (e) {
            if (!used || !staleRefusal(e instanceof Error ? e.message : String(e))) throw e;
            this.sent.rereads += 1;
            this.deaf = false;
            this.readMine(this.market);
            try {
                send();
            } finally {
                this.emit("reset", {});
            }
        }
    }
    /** An action that spends tokens, with the claims in front that make the one balance spendable: one transaction. */
    private spend(needs: Need[], action: () => void) {
        const s = this.service;
        const claims = () => (this.front ? claimsFor(needs, this.balances, [...this.orders.values()].map((h) => this.row(h)), new Map(s.markets.map((m) => [m.id, m]))) : []);
        const used = claims().length > 0;
        this.fromOrders(used, () => {
            const front = claims();
            this.sent.claims = front;
            s.transaction(() => {
                for (const id of front) s.claim(this.user, id);
                action();
            });
        });
    }
    /**
     * An action with the deposits it needs in front, ONE transaction (the twin of the plugin's `funded`): the
     * wallet's plugin is asked for each transfer first (it may ask the person: `needs-user`, and nothing is sent);
     * a transfer the wallet cannot make fails the whole in the wallet's words.
     */
    private funded(deposits: [number, bigint][], action: () => void) {
        const s = this.service;
        for (const [token, amount] of deposits) {
            this.wallet();
            if (this.walletAsksOnce) {
                this.walletAsksOnce = false;
                // (As the client library hands it to a page: the wallet's own sentence, and where it asks.)
                throw Object.assign(new Error("needs-user: tokens mock-1: Your wallet asks you to allow the transfers to Trade."), { source: "plugin", needs: { app: "tokens", hop: "mock-1" } });
            }
            const held = s.wallet.get(this.user)?.get(token) ?? 0n;
            const t = TOKENS.find((k) => k.id === token) ?? unknownToken(token);
            if (held < amount) throw new Error(`plugin: your wallet does not hold that much ${t.label}`);
        }
        this.sent.funded = deposits.map(([token, amount]) => [token, `${amount}`]);
        s.transaction(() => {
            for (const [token, amount] of deposits) s.deposit(this.user, token, amount);
            action();
        });
    }
    private levelsOf(market: number, side: number, after?: string) {
        const answer = this.service.public.levels(market, side, 50, after);
        this.service.requests.public++;
        const rows: Level[] = answer.edges.map(({ node }) => {
            this.book[side].set(priceKey(node.m, node.x), { generation: node.generation, gen: { r: BigInt(node.remaining), s: BigInt(node.shares), acc: BigInt(node.acc), open: true } });
            return { market, side, m: node.m, x: node.x, generation: node.generation, remaining: node.remaining, gone: false };
        });
        this.cursors[side] = answer.pageInfo.endCursor;
        return { rows, more: answer.pageInfo.hasNextPage };
    }
    private cursors = ["", ""];

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        // (An answer comes a moment later, as from a worker.)
        await Promise.resolve();
        if (this.over) throw new Error(SIGNED_OUT);
        const s = this.service;
        const a = args as never as Record<string, never>;
        const signed = () => {
            if (!this.user) throw new Error("sign in first");
            return this.user;
        };
        const done = (): Methods[K]["result"] => ({ block: s.block }) as Methods[K]["result"];
        const answer = (value: unknown) => value as Methods[K]["result"];
        switch (method) {
            case "enter": {
                const markets = s.public.markets(50).edges.map((e) => e.node);
                const id = (a.market as number) || markets[0]?.id || 0;
                const list = markets.map((m) => this.marketRow(m));
                if (!id) return answer({ block: s.block, markets: [], more_markets: false, market: 0, tokens: [], bids: [], more_bids: false, asks: [], more_asks: false, trades: [] } satisfies Entered);
                if (!s.public.market(id)) throw new Error("there is no such market");
                this.market = id;
                this.book = [new Map(), new Map()];
                const bids = this.levelsOf(id, 0);
                const asks = this.levelsOf(id, 1);
                const trades = s.public.trades(id, 30).edges.map(({ node }) => ({ market: id, side: node!.side, base: node!.base, quote: node!.quote, fee: node!.fee, pool_base: node!.poolBase, legs: node!.legs, block: node!.block, time: this.noTime ? 0 : node!.time }));
                const m = s.markets[id - 1];
                return answer({ block: s.block, markets: list, more_markets: false, market: id, tokens: this.learn([m.base, m.quote]), bids: bids.rows, more_bids: bids.more, asks: asks.rows, more_asks: asks.more, trades } satisfies Entered);
            }
            case "candles": {
                // (As the real plugin: a service with no `candles` query is said so, not thrown.)
                if (this.noCandles) return answer({ block: s.block, rows: [], next: "", pending: 0, unavailable: true });
                const page = s.candles(a.market as number, a.interval as number, a.first as number, (a.after as string) || null);
                const rows = page.edges.map(({ node: c }) => ({ start: c.start, open_quote: c.openQuote, open_base: c.openBase, high_quote: c.highQuote, high_base: c.highBase, low_quote: c.lowQuote, low_base: c.lowBase, close_quote: c.closeQuote, close_base: c.closeBase, volume_base: c.volumeBase, volume_quote: c.volumeQuote, trades: c.trades }));
                return answer({ block: s.block, rows, next: page.pageInfo.hasNextPage ? page.pageInfo.endCursor : "", pending: (a.after as string) ? 0 : s.notIndexed(a.market as number), unavailable: false });
            }
            case "more_levels": {
                const side = (a.side as number) & 1;
                const page = this.levelsOf(this.market, side, this.cursors[side]);
                return answer({ levels: page.rows, more: page.more });
            }
            case "token":
                return answer(this.learn([a.id as number])[0]);
            case "mine":
                signed();
                return answer(this.readMine(a.market as number));
            case "more_orders":
                return answer({ orders: [], more: false, whole: this.allOrders });
            case "other_orders": {
                const user = signed();
                if (!this.ownLoaded || this.allOrders) return answer({ orders: [], more: false, whole: this.allOrders });
                const others = s.markets.map((m) => m.id).filter((id) => id !== this.market);
                if (others.length > MOST_MARKETS_ASKED) return answer({ orders: [], more: false, whole: false });
                const ids: number[] = [];
                let whole = true;
                for (const market of others) {
                    const page = s.me(user, user).orders(market, 100);
                    whole &&= !page.pageInfo.hasNextPage;
                    for (const { node } of page.edges) {
                        ids.push(node.id);
                        this.holdNode(node);
                    }
                }
                this.allOrders = whole;
                const rows = ids.map((id) => this.row(this.orders.get(id)!));
                this.learn(rows.flatMap((o) => [s.markets[o.market - 1].base, s.markets[o.market - 1].quote]));
                return answer({ orders: rows, more: false, whole });
            }
            case "spreads": {
                // (Amendment 16, R4. A build without it: said as that, and the markets as they are held.)
                let page;
                try {
                    page = s.public.marketsWithBest(50);
                } catch {
                    return answer({ block: s.block, markets: this.marketRows(), more_markets: false, unavailable: true });
                }
                for (const { node } of page.edges) this.best.set(node.id, [node.bestBid ?? EMPTY, node.bestAsk ?? EMPTY]);
                return answer({ block: s.block, markets: page.edges.map((e) => this.marketRow(e.node)), more_markets: page.pageInfo.hasNextPage, unavailable: false });
            }
            case "history": {
                const user = signed();
                const page = s.me(user, user).history(a.market as number, 20, (a.after as string) || null);
                return answer({ rows: page.edges.map((e) => ({ ...e.node!, time: this.noTime ? 0 : e.node!.time })), next: page.pageInfo.hasNextPage ? page.pageInfo.endCursor : "", unavailable: false });
            }
            case "activity": {
                const user = signed();
                let page;
                try {
                    page = s.me(user, user).activity(20, (a.after as string) || null);
                } catch {
                    return answer({ rows: [], next: "", unavailable: true });
                }
                return answer({ rows: page.edges.map((e) => ({ ...e.node!, time: this.noTime ? 0 : e.node!.time })), next: page.pageInfo.hasNextPage ? page.pageInfo.endCursor : "", unavailable: false });
            }
            case "wallet":
                signed();
                this.wallet();
                return answer({ token: a.token, state: this.walletGranted ? "granted" : "ask", balance: `${this.walletGranted ? (s.wallet.get(signed())?.get(a.token) ?? 0n) : 0n}`, waiting: [] });
            case "grant_wallet":
                this.walletGranted = true;
                return answer(true);
            case "collect":
                return done();
            case "deposit":
                if (this.walletAsksOnce) {
                    this.walletAsksOnce = false;
                    throw Object.assign(new Error("needs-user: tokens mock-1: approve this transfer in your wallet"), { source: "plugin" });
                }
                s.deposit(signed(), a.token, BigInt(a.amount));
                return done();
            case "withdraw":
                this.spend([[a.token, BigInt(a.amount)]], () => s.withdraw(signed(), a.token, BigInt(a.amount)));
                return done();
            case "holdings": {
                const user = signed();
                this.wallet();
                if (!this.walletGranted) return answer({ state: "ask", rows: [], more: false });
                const rows = [...(s.wallet.get(user) ?? [])].filter(([, amount]) => amount > 0n).sort(([x], [y]) => x - y).map(([token, amount]) => {
                    const t = TOKENS.find((k) => k.id === token) ?? unknownToken(token);
                    return { token, precision: t.precision, label: t.label, issuer_name: token === 3 ? "bob.GOLD" : "", wallet: `${amount}` };
                });
                return answer({ state: "granted", rows, more: false });
            }
            case "create": {
                const user = signed();
                const deposits: [number, bigint][] = ([[a.base, BigInt(a.deposit_base)], [a.quote, BigInt(a.deposit_quote)]] as [number, bigint][]).filter(([, amount]) => amount > 0n);
                if (deposits.length === 0) {
                    s.create(user, a.base, a.quote, BigInt(a.x0), BigInt(a.y0));
                    return done();
                }
                this.funded(deposits, () => s.create(user, a.base, a.quote, BigInt(a.x0), BigInt(a.y0)));
                return done();
            }
            case "join": {
                const m = s.markets[(a.market as number) - 1];
                const shares = BigInt(a.shares);
                const deposits: [number, bigint][] = m ? ([[m.base, BigInt(a.deposit_base)], [m.quote, BigInt(a.deposit_quote)]] as [number, bigint][]).filter(([, amount]) => amount > 0n) : [];
                if (deposits.length > 0) {
                    this.funded(deposits, () => s.join(signed(), a.market, shares));
                    return done();
                }
                const part = (v: bigint) => (m && m.t > 0n ? ceilDiv(v * shares, m.t) : 0n);
                this.spend(m ? [[m.base, part(m.x) + part(m.fx)], [m.quote, part(m.y) + part(m.fy)]] : [], () => s.join(signed(), a.market, shares));
                return done();
            }
            case "leave":
                s.leave(signed(), a.market, BigInt(a.shares));
                return done();
            case "place": {
                const m = s.markets[(a.market as number) - 1];
                this.spend(m ? [[(a.side as number) === 0 ? m.quote : m.base, BigInt(a.amount)]] : [], () => s.place(signed(), a.market, a.side, a.m, a.x, BigInt(a.amount)));
                return done();
            }
            case "cancel_all": {
                signed();
                const market = a.market as number;
                const held = () => [...this.orders.values()].filter((h) => market === 0 || h.market === market).map((h) => h.id).sort((x, y) => x - y);
                const before = held().length;
                const ids = () => held().slice(0, MOST_CLAIMS);
                if (before === 0) return answer({ block: s.block, cancelled: 0, left: 0 });
                if (!this.front) {
                    // Amendment 15, P6: the service's own action (0: every market).
                    s.cancelAll(this.user, market);
                    return answer({ block: s.block, cancelled: before, left: 0 });
                }
                const sent = ids().length;
                this.fromOrders(true, () => s.transaction(() => ids().forEach((id) => s.cancel(this.user, id))));
                return answer({ block: s.block, cancelled: sent, left: before - sent });
            }
            case "cancel":
                s.cancel(signed(), a.order);
                return done();
            case "claim":
                s.claim(signed(), a.order);
                return done();
            case "take": {
                const m = s.markets[(a.market as number) - 1];
                const amount = BigInt(a.amount);
                const need: Need[] = !m ? [] : (a.side as number) === 1 ? [[m.base, amount + amount / 1000n + 1n]] : [[m.quote, null]];
                this.spend(need, () => s.take(signed(), a.market, a.side, amount, a.limit_m ? { m: a.limit_m, x: a.limit_x } : null, a.rest));
                return done();
            }
        }
        throw new Error(`no such method: ${method}`);
    }
}

/** A chain to look at: one market, a ladder on each side, makers and a taker. */
export const seeded = (levels = 12, history = 0): MockPlugin => {
    const s = new MockService();
    for (const who of ["alice", "bob", "carol"]) {
        s.fund(who, 1, 10n ** 12n);
        s.fund(who, 2, 10n ** 14n);
        s.deposit(who, 1, 5n * 10n ** 11n);
        s.deposit(who, 2, 5n * 10n ** 13n);
    }
    s.create("bob", 1, 2, 1_000_000_000n, 100_000_000_000n);
    for (let i = 1; i <= levels; i++) {
        s.place("bob", 1, 1, 800 + i, -3, BigInt(200_000 + 37_000 * i));
        s.place("bob", 1, 0, 800 - i, -3, BigInt(20_000_000 + 3_100_000 * i));
    }
    s.place("alice", 1, 1, 802, -3, 250_000n);
    s.place("alice", 1, 0, 798, -3, 30_000_000n);
    s.take("carol", 1, 0, 700_000n, null, false);
    s.take("carol", 1, 1, 150_000n, null, false);
    if (history > 0) s.seedHistory(1, history);
    // Two more markets (the Markets view; an account's orders of every market): GOLD (token 3, six decimal places)
    // against USD and against PSI. Bob makes them and their books; carol trades once in each.
    for (const who of ["alice", "bob", "carol"]) s.fund(who, 3, 10n ** 12n);
    s.deposit("bob", 3, 5n * 10n ** 11n);
    s.deposit("carol", 3, 10n ** 10n);
    s.create("bob", 3, 2, 310_000_000n, 7_478_750_000n);
    s.create("bob", 3, 1, 120_000_000n, 28_932_000n);
    for (let i = 1; i <= 4; i++) {
        s.place("bob", 2, 1, 772 + 2 * i, -5, BigInt(2_000_000 + 500_000 * i));
        s.place("bob", 2, 0, 772 - 2 * i, -5, BigInt(40_000_000 + 9_000_000 * i));
    }
    s.place("bob", 3, 1, 1000, -12, 3_000_000n);
    s.take("carol", 2, 0, 1_500_000n, null, false);
    s.take("carol", 3, 1, 400_000n, null, false);
    return new MockPlugin(s);
};

/** Somebody else trading, a little at a time: what keeps the mock's page moving. */
export const bot = (plugin: MockPlugin, everyMs = 700): (() => void) => {
    let n = 0;
    const timer = setInterval(() => {
        n += 1;
        const s = plugin.service;
        try {
            if (n % 5 === 0) s.place("bob", 1, n % 2, n % 2 ? 803 + (n % 7) : 797 - (n % 7), -3, BigInt(150_000 * (n % 2 ? 1 : 100)));
            else s.take("carol", 1, n % 2, BigInt(20_000 + 9_000 * (n % 6)), null, false);
        } catch {
            // A refusal (it would cross, nothing to take): the next turn tries something else.
        }
    }, everyMs);
    return () => clearInterval(timer);
};
