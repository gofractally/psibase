// What the page holds, and the ONE handler that changes it after the
// first read: `applyDelta`, given each `block` event of the plugin.
//
// THE MAIN THREAD'S WORK FOR AN EVENT (the owner asked for it to be small):
// - a changed row is put over the row held under the same key (a Map
//   set); nothing is fetched and no list is built again;
// - a level that appears or leaves is one binary search and one splice
//   in the side's sorted keys; an order likewise;
// - nothing is drawn here. The keys that changed are noted, and ONE
//   animation frame later the lists patch only those of them that are on
//   screen (lib/vlist.ts). Every event of a block, and every block of a
//   frame, is one render;
// - an order's `remaining` and `claimable` arrive worked out (the plugin
//   does it, off this thread where the browser has shared workers, for
//   the orders of the level that changed only), so there is no
//   arithmetic here at all: amounts stay text until a row is on screen.
import type { Series } from "./candles";
import { type Usable, usable } from "./funds";
import { priceKey } from "./num";
import type { Activity, Candles, Delta, Entered, Level, Market, Mine, Order, TokenInfo, Trade } from "./plugin";
import { idOf } from "./plugin";

export type LevelRow = { key: number; m: number; x: number; generation: number; remaining: string };

export class BookSide {
    /** Price keys in display order, best first: bids descending, asks ascending. */
    keys: number[] = [];
    rows = new Map<number, LevelRow>();
    more = false;
    constructor(readonly bid: boolean) {}
    /** Where `key` is in `keys`, or (as ~index) where it would go. */
    find(key: number): number {
        const keys = this.keys;
        let low = 0;
        let high = keys.length - 1;
        while (low <= high) {
            const mid = (low + high) >> 1;
            const at = keys[mid];
            if (at === key) return mid;
            if (this.bid ? at > key : at < key) low = mid + 1;
            else high = mid - 1;
        }
        return ~low;
    }
}

/** What changed since the last frame: what a view patches. */
export type Dirty = {
    /** Rows whose text changed, by key; a list longer than this is "everything on screen". */
    levels: [number[], number[]];
    /** A row came or went: positions moved. */
    levelsMoved: [boolean, boolean];
    orders: number[];
    ordersMoved: boolean;
    trades: boolean;
    /** The candles of the series that is watched changed (a trade was folded, or an answer came). */
    candles: boolean;
    pool: boolean;
    funds: boolean;
    markets: boolean;
    activity: boolean;
    /** A block's notice came (its number, and its time where the host says it): the liveness line. */
    head: boolean;
    /** Something of the account's own happened that a person is told in a line (`Store.notes`). */
    notes: boolean;
};

/**
 * What a person is told in a passing line (a toast): an order of theirs was filled by somebody else's trade, an
 * order was cancelled, a deposit arrived, a withdrawal left. Made from the events as they are applied.
 */
export type Note =
    | { what: "filled"; order: Order; gained: bigint; done: boolean }
    | { what: "cancelled"; entry: Activity }
    | { what: "deposit"; entry: Activity }
    | { what: "withdrawal"; entry: Activity };

const MOST_DIRTY = 256;
export const MOST_TRADES = 200;
const clean = (): Dirty => ({ levels: [[], []], levelsMoved: [false, false], orders: [], ordersMoved: false, trades: false, candles: false, pool: false, funds: false, markets: false, activity: false, head: false, notes: false });
const MOST_NOTES = 20;

const afterIndex = (ids: number[], id: number): number => {
    let low = 0;
    let high = ids.length;
    while (low < high) {
        const mid = (low + high) >> 1;
        if (ids[mid] < id) low = mid + 1;
        else high = mid;
    }
    return low;
};

export class Store {
    /** The page's store, for the measurements (src/mock/perf.ts). */
    static last: Store | undefined;
    constructor() {
        Store.last = this;
        // (For the walks and the measurements of the page as it is served: what it holds, read only.)
        (globalThis as { __tradeStore?: Store }).__tradeStore = this;
    }
    block = 0;
    marketId = 0;
    user = "";
    markets = new Map<number, Market>();
    tokens = new Map<number, TokenInfo>();
    sides: [BookSide, BookSide] = [new BookSide(true), new BookSide(false)];
    /** Newest first. */
    trades: Trade[] = [];
    balances = new Map<number, string>();
    shares = new Map<number, string>();
    /** The account's orders: of EVERY market where the plugin holds them (`wholeOrders`), else of the open market. */
    orders = new Map<number, Order>();
    /** The ids of the orders in the OPEN market, ascending: what the market's own list shows. */
    orderIds: number[] = [];
    moreOrders = false;
    /**
     * The orders of every market are held, so the one balance and "in open orders" are whole. False: of the open
     * market only (a build that lists orders a market at a time, before the others were asked, or with too many
     * markets to ask each): a figure over all markets is then a floor, and the page says "in this market".
     */
    wholeOrders = false;
    /** What the service's build is known to do, from its answers: for the footer. */
    build = { known: false, collects: false, allMarkets: false };
    /** Lines for the person (toasts), oldest first; a view takes them out as it shows them. */
    notes: Note[] = [];
    /** The user's newest history rows that came by events, newest first. */
    activity: Activity[] = [];
    /** How many entries ever came by events: a view that read the history at one count shows the entries since as the first `activityCount - then` of `activity`. */
    activityCount = 0;
    /** This service has sent a take of kind 9 (Amendment 17, U1): its kind 8 is then a buy for sure (lib/history.ts). */
    sendsNine = false;
    /** How long the reads of the page's load took, in ms (the first of each since the page opened): for the measurements. */
    timing: { enter?: number; mine?: number; others?: number; shown?: number } = {};
    ownLoaded = false;
    /** The candles the price chart shows (one market, one interval), or none: each `traded` event is folded into them. */
    series: Series | null = null;
    /** One more at every `setEntered`: what was read for the market before is to be read again. */
    entered = 0;

    dirty: Dirty = clean();
    /** Counts for the report: events applied and rows written. */
    applied = { deltas: 0, rows: 0 };
    private listeners = new Set<(dirty: Dirty) => void>();
    private scheduled = false;
    /** How a frame is asked for; a test or a measurement sets its own. */
    frame: (run: () => void) => void = (run) => requestAnimationFrame(run);
    /** This device's clock, in ms: when a trade's event arrived (read once for a message that has trades). */
    clock: () => number = () => Date.now();

    // ---- THE BLOCK'S TIME (Amendment 12, D3; SPEC-PROBLEMS P18) ----
    // The host says a block's time on the block's own notice, which FOLLOWS the block's events (the node sends
    // a transaction's events when it is applied and the block's notice when the block is the head: under a
    // block later). So, once a host has said one block's time (`timed`):
    // - a `traded` event is put in the trades list at once, and HELD OUT of the candles (`waiting`) until its
    //   block's notice: then it takes the block's time, in the list and in the fold. The fold is then the
    //   service's own rule on the service's own clock, and nothing is asked again after a boundary;
    // - a trade whose block's notice never came (a later block's did) is folded as before `timed`: by this
    //   device's clock, set right by what the last notice showed it to be off (`skew`), and counted in
    //   `series.folded`, which is what the check after a boundary asks for.
    // A host that says no time: as it was (this device's clock, the check after each boundary).
    /** A block's time was said by the host at least once. */
    timed = false;
    /** The newest block whose time was said, and that time (seconds). */
    timeBlock = 0;
    time = 0;
    /** When that notice arrived, by this device's clock (ms): the age of what is shown is counted from it. */
    timeAt = 0;
    /** Block time minus this device's clock (ms), at the last notice. */
    skew = 0;
    /** Trades held out of the candles until their block's time is said; oldest first. */
    waiting: Trade[] = [];

    onFlush(listener: (dirty: Dirty) => void): () => void {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    market(): Market | undefined {
        return this.markets.get(this.marketId);
    }

    /**
     * THE ONE BALANCE of a token (lib/funds.ts): what the service holds plus what the account's orders have earned
     * and not been paid, and what comes back from an order whose level ended. Worked out when a view asks (a row on
     * screen), never per event. An action's events are applied together (`applyDelta` is one message), so it does
     * not move when the service only settled orders: the stored balance rises by what the orders no longer owe.
     */
    usable(token: number): Usable {
        return usable(token, this.balances, this.orders.values(), this.markets);
    }

    /** What the account's open orders still offer of `token` (it is not part of the balance): "in open orders". */
    reserved(token: number): bigint {
        let sum = 0n;
        for (const o of this.orders.values()) {
            const m = this.markets.get(o.market);
            if (!m || o.gone || o.closed) continue;
            if ((o.side === 0 ? m.quote : m.base) === token) sum += BigInt(o.remaining);
        }
        return sum;
    }

    /** Every order held, newest first. */
    allOrders(): Order[] {
        return [...this.orders.values()].sort((a, b) => b.id - a.id);
    }

    // ---- the first reads ----

    setEntered(e: Entered) {
        this.block = e.block;
        this.marketId = e.market;
        this.markets = new Map(e.markets.map((m) => [m.id, m]));
        for (const t of e.tokens) this.tokens.set(t.id, t);
        this.sides = [new BookSide(true), new BookSide(false)];
        this.sides[0].more = e.more_bids;
        this.sides[1].more = e.more_asks;
        for (const level of e.bids) this.addLevel(this.sides[0], level);
        for (const level of e.asks) this.addLevel(this.sides[1], level);
        this.trades = e.trades.slice(0, MOST_TRADES);
        // (A trade the plugin joined from its events of the last blocks: it arrived about now. Its block's
        // notice has passed or is not known to come: it is not waited for.)
        const now = this.clock();
        for (const t of this.trades) if (t.block > 0 && !t.time && t.at === undefined) t.at = now;
        this.waiting = [];
        this.entered += 1;
        this.series = null;
        // (The orders held stay; the open market's list is of the market now open.)
        this.orderIds = [...this.orders.values()].filter((o) => o.market === e.market).map((o) => o.id).sort((a, b) => a - b);
        this.everything();
    }

    /** The markets read again with their best prices (the Markets view was opened). */
    setMarkets(markets: Market[]) {
        for (const m of markets) this.markets.set(m.id, m);
        this.dirty.markets = this.dirty.pool = true;
        this.schedule();
    }

    setMine(mine: Mine) {
        this.user = mine.user;
        for (const t of mine.tokens) this.tokens.set(t.id, t);
        this.balances = new Map(mine.balances.map((b) => [b.token, b.amount]));
        this.shares = new Map(mine.shares.map((s) => [s.market, s.shares]));
        this.orders = new Map();
        this.orderIds = [];
        this.addOrders(mine.orders);
        this.moreOrders = mine.more_orders;
        this.wholeOrders = mine.all_orders;
        this.build = { known: true, collects: mine.collects, allMarkets: mine.all_orders };
        this.activity = [];
        this.notes = [];
        this.ownLoaded = true;
        this.everything();
    }

    clearMine() {
        this.user = "";
        this.balances = new Map();
        this.shares = new Map();
        this.orders = new Map();
        this.orderIds = [];
        this.activity = [];
        this.notes = [];
        this.wholeOrders = false;
        this.ownLoaded = false;
        this.everything();
    }

    /** Orders read by a query (the first read, more of the open market's, or the other markets'). `whole`: every market's are held now. */
    addOrders(orders: Order[], whole?: boolean) {
        for (const o of orders) {
            const id = (o.id = idOf(o.id));
            if (o.market === this.marketId && !this.orders.has(id)) this.orderIds.splice(afterIndex(this.orderIds, id), 0, id);
            this.orders.set(id, o);
        }
        if (whole !== undefined) this.wholeOrders = whole;
        this.dirty.ordersMoved = this.dirty.funds = true;
        this.schedule();
    }

    private note(note: Note) {
        if (this.notes.length >= MOST_NOTES) this.notes.shift();
        this.notes.push(note);
        this.dirty.notes = true;
    }

    addLevels(side: number, levels: Level[], more: boolean) {
        const s = this.sides[side & 1];
        for (const level of levels) this.addLevel(s, level);
        s.more = more;
        this.dirty.levelsMoved[side & 1] = true;
        this.schedule();
    }

    private addLevel(side: BookSide, level: Level) {
        const key = priceKey(level.m, level.x);
        const at = side.find(key);
        if (at < 0) side.keys.splice(~at, 0, key);
        side.rows.set(key, { key, m: level.m, x: level.x, generation: level.generation, remaining: level.remaining });
    }

    /** The watched series changed by an answer (not by an event): its chart is told in the next frame. */
    candlesChanged() {
        this.dirty.candles = true;
        this.schedule();
    }

    private everything() {
        const d = this.dirty;
        d.levelsMoved = [true, true];
        d.ordersMoved = d.trades = d.candles = d.pool = d.funds = d.markets = d.activity = true;
        this.schedule();
    }

    /** A trade into the candles watched: at its block's time (`exact`), or at this device's clock set right by `skew`. */
    private foldTrade(t: Trade, exact: boolean) {
        if (this.series === null) return;
        this.series.fold(t, exact ? t.time : Math.floor(((t.at ?? this.clock()) + this.skew) / 1000), exact);
        this.dirty.candles = true;
    }

    /** The host said the time of `block` (whole seconds). */
    private blockTime(block: number, time: number) {
        const d = this.dirty;
        this.timed = true;
        if (block >= this.timeBlock) {
            this.timeBlock = block;
            this.time = time;
            this.timeAt = this.clock();
            this.skew = time * 1000 - this.timeAt;
        }
        d.head = true;
        const waiting = this.waiting;
        let done = 0;
        while (done < waiting.length && waiting[done].block <= block) {
            const t = waiting[done++];
            t.waiting = false;
            // Its own block's notice: the block's time. A LATER block's (its own never came): as without a time.
            if (t.block === block) t.time = time;
            this.foldTrade(t, t.block === block);
            d.trades = true;
        }
        if (done > 0) waiting.splice(0, done);
    }

    /**
     * An answer of the newest candles of the series watched (the first page, or the two asked again after a
     * boundary): with the `pending` newest trades the index had not taken (SPEC-PROBLEMS P19, 6). A trade that
     * still waits for its block's time is NOT folded here: if it is one of the pending it is folded when its
     * time comes; if the answer already counts it, it is not waited for any more.
     */
    takeNewestCandles(got: Candles, keepOlder: boolean) {
        const s = this.series;
        if (s === null) return;
        const pending = this.trades.slice(0, got.pending);
        for (let i = got.pending; i < this.trades.length; i++) {
            const t = this.trades[i];
            if (t.waiting) {
                t.waiting = false;
                this.waiting.splice(this.waiting.indexOf(t), 1);
            }
        }
        s.takeNewest(got.rows, keepOlder ? got.next : null, pending, (this.clock() + this.skew) / 1000, this.skew);
        this.candlesChanged();
    }

    // ---- THE HANDLER: one `block` event of the plugin ----

    applyDelta(delta: Delta) {
        const d = this.dirty;
        this.applied.deltas += 1;
        if (delta.block > this.block) this.block = delta.block;

        const markets = delta.markets;
        for (let i = 0; i < markets.length; i++) {
            const m = markets[i];
            if (!this.markets.has(m.id)) d.markets = true;
            this.markets.set(m.id, m);
            if (m.id === this.marketId) d.pool = true;
            else d.markets = true;
        }

        const levels = delta.levels;
        for (let i = 0; i < levels.length; i++) {
            const level = levels[i];
            if (level.market !== this.marketId) continue;
            const s = level.side & 1;
            const side = this.sides[s];
            const key = (level.x + 64) * 1024 + level.m;
            const held = side.rows.get(key);
            if (level.gone) {
                if (held !== undefined) {
                    side.rows.delete(key);
                    side.keys.splice(side.find(key), 1);
                    d.levelsMoved[s] = true;
                }
            } else if (held !== undefined) {
                held.remaining = level.remaining;
                held.generation = level.generation;
                if (!d.levelsMoved[s]) {
                    if (d.levels[s].length < MOST_DIRTY) d.levels[s].push(key);
                    else d.levelsMoved[s] = true;
                }
            } else {
                side.rows.set(key, { key, m: level.m, x: level.x, generation: level.generation, remaining: level.remaining });
                side.keys.splice(~side.find(key), 0, key);
                d.levelsMoved[s] = true;
            }
        }
        this.applied.rows += levels.length;

        const trades = delta.trades;
        if (trades.length !== 0) {
            // Newest first; a message's trades are in the order they happened.
            const now = this.clock();
            for (let i = 0; i < trades.length; i++) {
                const t = trades[i];
                if (t.market !== this.marketId) continue;
                t.at = now;
                t.time = t.time || 0;
                this.trades.unshift(t);
                // Amendment 11, C3: into the candle of the interval shown. Nothing is asked and nothing drawn here.
                // (A host that says block times: held until this block's notice, which follows. See `timed`.)
                if (t.time) this.foldTrade(t, true);
                else if (this.timed && t.block > this.timeBlock) {
                    t.waiting = true;
                    this.waiting.push(t);
                } else this.foldTrade(t, false);
            }
            if (this.trades.length > MOST_TRADES) {
                for (let i = MOST_TRADES; i < this.trades.length; i++) if (this.trades[i].waiting) this.waiting.splice(this.waiting.indexOf(this.trades[i]), 1);
                this.trades.length = MOST_TRADES;
            }
            d.trades = true;
        }
        // (After the trades: a message that carried its own block's time settles them at once.)
        if (delta.time) this.blockTime(delta.block, delta.time);

        if (this.ownLoaded) {
            const balances = delta.balances;
            for (let i = 0; i < balances.length; i++) {
                if (balances[i].amount === "0") this.balances.delete(balances[i].token);
                else this.balances.set(balances[i].token, balances[i].amount);
                d.funds = true;
            }
            const shares = delta.shares;
            for (let i = 0; i < shares.length; i++) {
                if (shares[i].shares === "0") this.shares.delete(shares[i].market);
                else this.shares.set(shares[i].market, shares[i].shares);
                d.funds = true;
            }
            // The account's orders, EACH BY ITS ID: nothing rests on the order they come in (the orders a service
            // settled by itself come in the order their pages were collected, not lowest first: note 3 to
            // Amendment 15, point 68). An order of a market that is not open is held too (the plugin sends it
            // only where it holds every market's): it counts for the one balance and is listed in the account's view.
            const orders = delta.orders;
            for (let i = 0; i < orders.length; i++) {
                const o = orders[i];
                const id = (o.id = idOf(o.id));
                const before = this.orders.get(id);
                const here = o.market === this.marketId;
                if (o.gone) {
                    if (before !== undefined) {
                        this.orders.delete(id);
                        if (here) this.orderIds.splice(afterIndex(this.orderIds, id), 1);
                        d.ordersMoved = true;
                    }
                } else if (before !== undefined) {
                    this.orders.set(id, o);
                    // Filled by somebody else's trade: what it has earned in all grew (its own settling moves
                    // `taken` up and `claimable` down by the same, and is no news).
                    if (o.claimable !== before.claimable || o.taken !== before.taken) {
                        const gained = BigInt(o.claimable) + BigInt(o.taken) - BigInt(before.claimable) - BigInt(before.taken);
                        if (gained > 0n) this.note({ what: "filled", order: o, gained, done: o.remaining === "0" || o.closed });
                    }
                    if (!d.ordersMoved) {
                        if (d.orders.length < MOST_DIRTY) d.orders.push(id);
                        else d.ordersMoved = true;
                    }
                } else {
                    this.orders.set(id, o);
                    if (here) {
                        const ids = this.orderIds;
                        if (ids.length === 0 || ids[ids.length - 1] < id) ids.push(id);
                        else ids.splice(afterIndex(ids, id), 0, id);
                    }
                    d.ordersMoved = true;
                }
            }
            this.applied.rows += orders.length;
            if (delta.activity.length !== 0) {
                for (let i = 0; i < delta.activity.length; i++) {
                    const a = delta.activity[i];
                    if (!a.block) a.block = delta.block;
                    this.activity.unshift(a);
                    this.activityCount += 1;
                    if (a.kind === 9) this.sendsNine = true;
                    if (a.kind === 6) this.note({ what: "cancelled", entry: a });
                    else if (a.kind === 0) this.note({ what: "deposit", entry: a });
                    else if (a.kind === 1) this.note({ what: "withdrawal", entry: a });
                }
                if (this.activity.length > 50) this.activity.length = 50;
                d.activity = true;
            }
        }
        this.schedule();
    }

    private schedule() {
        if (this.scheduled) return;
        this.scheduled = true;
        this.frame(() => this.flush());
    }

    /** One frame: every view is told what changed since the last, once. */
    flush() {
        this.scheduled = false;
        const dirty = this.dirty;
        this.dirty = clean();
        for (const listener of this.listeners) listener(dirty);
    }
}
