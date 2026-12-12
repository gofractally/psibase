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
import { priceKey } from "./num";
import type { Activity, Delta, Entered, Level, Market, Mine, Order, TokenInfo, Trade } from "./plugin";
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
};

const MOST_DIRTY = 256;
export const MOST_TRADES = 200;
const clean = (): Dirty => ({ levels: [[], []], levelsMoved: [false, false], orders: [], ordersMoved: false, trades: false, candles: false, pool: false, funds: false, markets: false, activity: false });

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
    orders = new Map<number, Order>();
    /** Ascending. */
    orderIds: number[] = [];
    moreOrders = false;
    /** The user's newest history rows that came by events, newest first. */
    activity: Activity[] = [];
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

    onFlush(listener: (dirty: Dirty) => void): () => void {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    market(): Market | undefined {
        return this.markets.get(this.marketId);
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
        // (A trade the plugin joined from its events of the last blocks: it arrived about now.)
        const now = this.clock();
        for (const t of this.trades) if (t.block > 0 && t.at === undefined) t.at = now;
        this.entered += 1;
        this.series = null;
        this.everything();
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
        this.activity = [];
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
        this.ownLoaded = false;
        this.everything();
    }

    addOrders(orders: Order[]) {
        for (const o of orders) {
            const id = (o.id = idOf(o.id));
            if (!this.orders.has(id)) this.orderIds.splice(afterIndex(this.orderIds, id), 0, id);
            this.orders.set(id, o);
        }
        this.dirty.ordersMoved = true;
        this.schedule();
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
                if (trades[i].market !== this.marketId) continue;
                trades[i].at = now;
                this.trades.unshift(trades[i]);
                // Amendment 11, C3: into the newest candle of the interval shown. Nothing is asked and nothing drawn here.
                if (this.series !== null) {
                    this.series.fold(trades[i], Math.floor(now / 1000));
                    d.candles = true;
                }
            }
            if (this.trades.length > MOST_TRADES) this.trades.length = MOST_TRADES;
            d.trades = true;
        }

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
            const orders = delta.orders;
            for (let i = 0; i < orders.length; i++) {
                const o = orders[i];
                if (o.market !== this.marketId) continue;
                const id = (o.id = idOf(o.id));
                const held = this.orders.has(id);
                if (o.gone) {
                    if (held) {
                        this.orders.delete(id);
                        this.orderIds.splice(afterIndex(this.orderIds, id), 1);
                        d.ordersMoved = true;
                    }
                } else if (held) {
                    this.orders.set(id, o);
                    if (!d.ordersMoved) {
                        if (d.orders.length < MOST_DIRTY) d.orders.push(id);
                        else d.ordersMoved = true;
                    }
                } else {
                    this.orders.set(id, o);
                    const ids = this.orderIds;
                    if (ids.length === 0 || ids[ids.length - 1] < id) ids.push(id);
                    else ids.splice(afterIndex(ids, id), 0, id);
                    d.ordersMoved = true;
                }
            }
            this.applied.rows += orders.length;
            if (delta.activity.length !== 0) {
                for (let i = 0; i < delta.activity.length; i++) this.activity.unshift(delta.activity[i]);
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
