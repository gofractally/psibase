// THE DUMMY HOOKS: a market simulation in memory, deterministic from its
// seed, so that every view has data: books, the pool's curve, trades,
// candles, pool size and fees over time, balances, orders, history. Ported
// from the confirmed mock (mocks/trade/trade.html), with the amounts as
// whole atoms, the arithmetic of src/lib, and the answers in the shapes of
// build/plugin.schema. No node, no plugin, nothing signed: an intent ends
// here and is applied a moment later, as an applied transaction's rows
// would arrive. The refusal texts are those of build/actions.md.
//
// STAGE 2 (build2/plugin-2.schema; the refusal texts are build2/actions-2.md's)
// has a switch per part and market, as the chain has (`Open`): `open` and
// `openIn` say which parts are open, `set_open` changes it while a page
// looks. With every part closed (the default) every stage 2 intent is
// refused in the service's words and every stage 2 query answers nothing:
// the page is stage 1's. A part that is NOT BUILT HERE YET cannot be opened
// (`BUILT`). The arithmetic is the service's in outline, not to the atom:
// what the views need (who pays, what may move, what is refused), in whole
// atoms. `stage2` alone: the Stop order type, and every built part open.
import type {
    Balance, Candle, Debt, Depth, Entry, ExHooks, Exit, Features, LendOrder, LendPreview, Level, Live, MarginQuote, Market, MarketId, MarketMargin,
    MovePreview, Open, Order, OrderId, OrderInput, Pair, ParsedPrice, PayBackQuote, Permission, PlanInput, Pocket, Pool, PoolEntry, PoolPoint, Position, PositionSide, Ppm, Price, Quantity,
    Quote, RatePoint, Ratio, Receipt, Scheme, Session, Settings, Side, Stamp, Stop, Time, TokenId, TokenInfo, Trade, What,
    Unread,
} from "./hooks"; // prettier-ignore
import { fixed, priceDecimals } from "./lib/num";
import { depthPoints, enter, fee as feeOf, poolEntry } from "./lib/pool";
import { baseFloor, compare, gridRatio, minimumBase, parsePrice, quoteCeil, quoteFloor, rank, reach, restsAt, samePrice, step, stopReached, tooSmall } from "./lib/price";
import { type TakenOf, take } from "./lib/take";

export type Show = "" | "empty" | "signedout" | "busy" | "position" | "risk" | "expiring" | "unread" | "nowallet";
/** What the node says where the history cannot be read (`show=unread`): shown behind Details, read by nothing. */
export const UNREAD_WORDS = "the node refused the query (500)";
export type OpenPart = keyof Open;
/** The parts of stage 2 this simulation has: one that is not here cannot be opened (the chain's `not built`). */
export const BUILT: OpenPart[] = ["margin", "exit_queue", "borrow", "lend"];
export type DummyOptions = {
    show?: Show;
    /** "none": a network on which no market has been made yet (the person has tokens in the wallet, nothing at the exchange). */
    markets?: "none";
    /** The Stop order type; and, alone, every built part of stage 2 open in every market. */
    stage2?: boolean;
    /** The parts of stage 2 that are open in every market; `openIn`: in one market, in place of `open`. */
    open?: OpenPart[];
    openIn?: Record<number, OpenPart[]>;
    scheme?: Scheme;
    /** Milliseconds between an intent and its being applied; 0: the next microtask. */
    delay?: number;
    /** Milliseconds between trades by others; 0: the market stands still. */
    tick?: number;
    /** The clock stands still at the start (tests). */
    frozen?: boolean;
};
export type Dummy = ExHooks & {
    /** How often a page of history older than the newest was asked for (tests and the walk). */
    asked: { history: string[] };
    /** One trade by somebody else, now. */
    tick_once(): void;
    /** The clock is moved on by so many seconds (tests). Nothing acts in that time: no clock step is made. */
    advance(seconds: number): void;
    /** The same time passes in a busy market: somebody acts in every market at least every ten minutes, so every clock step is made (tests and the walk). */
    elapse(seconds: number): void;
    stop(): void;
    /**
     * A market's parts are opened or closed, as the chain's switch is (tests and the walk). Kept to the order the parts
     * land in: borrowing needs margin and the exit queue, lending needs borrowing; a part not built here stays closed.
     */
    set_open(market: MarketId, parts: OpenPart[]): void;
    /** Somebody pays into the person's Margin account from outside this app: it is there, and not yet counted. */
    outside_deposit(market: MarketId, token: TokenId, amount: Quantity): void;
    /** Somebody else asks to leave a pool with so many shares: they wait in the same queue (tests and the walk). */
    others_exit(market: MarketId, shares: Quantity): void;
    /** Somebody else borrows so much of a token from a market's pool (tests and the walk). */
    others_borrow(market: MarketId, token: TokenId, amount: Quantity): void;
};

type Part = "MARKETS" | "BOOK" | "TRADES" | "CANDLES" | "POOL" | "RATE" | "BALANCES" | "ORDERS" | "POSITIONS" | "STOPS" | "EXITS" | "HISTORY" | "STAMP" | "SESSION" | "OPEN";

export const NOW = 1_797_517_800; // a fixed start (seconds), so every run is the same
export const INTERVALS = [60, 300, 900, 3600, 14400, 86400];
const MAX_ORDERS = 256;
const MAX_LEVELS = 32;
const HOURS = 5800;
const PPM = 1_000_000n;
/** A market's stage 2 parameters: the service's defaults (build2/STAGES-2.md D1, D2, D4, D9, D10, D21), the same for every market here. */
const PARAMS = {
    creation_margin_ppm: 1_250_000, maintenance_margin_ppm: 1_055_000, speed_ppm: 50_000, util_target_ppm: 105_573, debt_limit_ppm: 500_000, rate_period: 3600,
    rate_floor_ppm: 5_000, rate_ceiling_ppm: 5_000_000, penalty_ppm: 1_000, notice_secs: 86_400, exit_rate_ppm: 50_000, exit_day: 86_400,
}; // prettier-ignore
const RATE_RULE = { gain: 125_000, max_step: 50_000, floor: PARAMS.rate_floor_ppm, ceiling: PARAMS.rate_ceiling_ppm };
const UTILISATION_TARGET = PARAMS.util_target_ppm;
const MIN_DEBT_PPM = 100n, MIN_LEND_PPM = 1_000n; // prettier-ignore
const CLOSED: Open = { margin: false, borrow: false, lend: false, exit_queue: false };
/** After a quiet gap the exit queue is paid for at most this many seconds of it (actions-2.md P: `exit_gap_cap`). */
const EXIT_GAP_CAP = 600;
const YEAR = 31_536_000n;
/** Lending (STAGES-2.md D3, D23): the lend levels a side that count toward the earning threshold; the pool's part of the interest. */
const EDGE_WALK_MAX = 32;
const EQUITY_CUT_PPM = 250_000n;
/** A position this far along the way to its line is "at risk" (the mock: within a twentieth of it). */
const AT_RISK_PPM = 950_000;

const B = (v: number): bigint => BigInt(Math.max(0, Math.round(v)));
const N = (v: bigint): number => Number(v);
const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);

type Lv = Level & { lendable: Quantity };
type Ord = Omit<Order, "auto"> & { /** This order's own permission for its one later cancel: given when it was placed or its time set, withdrawn by the person. */ autoOn: boolean; due: boolean };
/** The person's Margin account in one market: what it holds and owes of the market's two tokens, and what was paid in from outside and is not counted yet. */
type Acct = { held: Pair; owed: Pair; uncounted: Pair };
/** The person's request to leave a pool: shares asked and still waiting, what was paid out and what waits to be claimed. */
type ExitRow = { asked: bigint; waiting: bigint; paid: Pair; claimable: Pair };
/**
 * A pool's exit queue (actions-2.md rule 18, in outline: one generation, pro rata by the shares waiting). `others`: the
 * shares everybody else has waiting. `paid_at`, `carry`: the time of the last slice and the fraction of a share it left.
 */
type Queue = { mine: ExitRow | null; others: bigint; paid_at: Time; carry: bigint };
type Ent = Omit<Entry, "final">;
type Spec = { base: TokenId; quote: TokenId; price: number; vol: number; size: number };
/** A market as the service keeps it: reserves X, Y; the fee pot FX, FY beside them; shares T. */
type M = {
    id: MarketId; base: TokenId; quote: TokenId; fee: Ppm; share: TokenId; X: bigint; Y: bigint; FX: bigint; FY: bigint; T: bigint;
    spec: Spec; bids: Lv[]; asks: Lv[]; trades: Trade[]; candles: Map<number, Candle[]>; points: Map<number, PoolPoint[]>;
    /** Fees taken since the pool's open points were last made. */ taken: Pair;
    queue: Queue;
    /** Stage 2, borrowing: what everybody else owes the pool of each token, and when interest was last charged. */ lent: Pair; accrued_at: Time;
}; // prettier-ignore

/** The trades of a market the node keeps: its ring (`ex_index::tape::TAPE`; actions.md list (16)). */
export const TAPE_KEPT = 194;

export function makeDummy(options: DummyOptions = {}): Dummy {
    const show = options.show ?? "";
    const stage2 = !!options.stage2;
    const delay = options.delay ?? 0;
    const T0 = Date.now();
    let skew = 0;
    const now = (): Time => skew + (options.frozen ? NOW : NOW + Math.floor((Date.now() - T0) / 1000));

    let seed = 42;
    const rnd = () => {
        seed |= 0;
        seed = (seed + 0x6d2b79f5) | 0;
        let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };

    // ------------------------------------------------------------ tokens
    const tokens: TokenInfo[] = [
        { id: 1, name: "PSI", precision: 4, listable: true },
        { id: 2, name: "USD", precision: 4, listable: true },
        { id: 3, name: "BTC", precision: 8, listable: true },
        { id: 4, name: "ETH", precision: 8, listable: true },
        // a pool's shares are a token of their own, unnamed (builder default B7): the page names it by its market
        { id: 5, name: null, precision: 8, listable: true },
        { id: 6, name: null, precision: 8, listable: true },
        { id: 7, name: null, precision: 4, listable: true },
        { id: 8, name: null, precision: 8, listable: true },
    ];
    const tok = (id: TokenId) => tokens.find((t) => t.id === id)!;
    const unit = (id: TokenId) => 10 ** tok(id).precision;
    const SPEC: Record<number, Spec> = {
        1: { base: 3, quote: 2, price: 64000, vol: 0.0016, size: 0.6 },
        2: { base: 4, quote: 2, price: 3200, vol: 0.0022, size: 9 },
        3: { base: 1, quote: 2, price: 0.25, vol: 0.003, size: 60000 },
        4: { base: 5, quote: 2, price: 128000, vol: 0.0012, size: 0.25 }, // a market whose base is the BTC/USD pool's share token
    };
    type Pr = { base: TokenId; quote: TokenId };
    const scale = (s: Pr) => unit(s.quote) / unit(s.base);
    /** A price in units, as an exact enough fraction of atoms. */
    const ratioOf = (price: number, s: Pr): Ratio => ({ quote: B(price * scale(s) * 2 ** 30) || 1n, base: 1n << 30n });
    const priceOf = (p: Price, s: Pr) => (p.m * 2 ** p.x) / scale(s);
    const gridOf = (price: number, s: Pr, side: Side = "BUY"): Price => restsAt(ratioOf(price, s), side) ?? { m: 512, x: 0 };

    // ------------------------------------------------------- generators
    function levels(id: MarketId, side: Side, n: number): Lv[] {
        const s = SPEC[id], d = side === "SELL" ? 1 : -1, out: Lv[] = []; // prettier-ignore
        let p = step(gridOf(s.price, s), side === "SELL" ? 1 : 0);
        if (side === "BUY" && priceOf(p, s) >= s.price) p = step(p, -1);
        for (let i = 0; i < n; i++) {
            const base = s.size * (0.25 + rnd() * 0.9) * (1 + Math.min(i, 16) * 0.12), px = priceOf(p, s); // prettier-ignore
            const atoms = side === "SELL" ? base * unit(s.base) : base * px * unit(s.quote);
            out.push({ side, price: p, remaining: B(atoms), lendable: B(atoms * (0.5 + rnd() * 0.4)) });
            p = step(p, d * (i < 14 ? 1 : i < 30 ? 3 : 8)); // further from the price, orders sit further apart
        }
        return out;
    }
    function makeCandles(id: MarketId, interval: number, n: number): Candle[] {
        const s = SPEC[id];
        if (!s || !n) return [];
        const ub = B(unit(s.base)), uq = unit(s.quote), rows: Candle[] = []; // prettier-ignore
        const save = seed;
        seed = id * 1000 + interval;
        const k = s.vol * Math.sqrt(interval / 60), t = now(), last = t - (t % interval); // prettier-ignore
        let c = s.price;
        const pr = (v: number): Ratio => ({ base: ub, quote: B(v * uq) });
        for (let i = 0; i < n; i++) {
            // built newest first, walking back in time
            const o = c / (1 + (rnd() - 0.5) * 2 * k), hi = Math.max(o, c) * (1 + rnd() * k * 0.6), lo = Math.min(o, c) * (1 - rnd() * k * 0.6); // prettier-ignore
            const vb = s.size * (0.3 + rnd() * 2.2) * Math.sqrt(interval / 60);
            // a time with no trade has no candle
            if (!(i > 3 && rnd() < 0.04)) rows.push({ start: last - i * interval, open: pr(o), high: pr(hi), low: pr(lo), close: pr(c), base: B(vb * unit(s.base)), quote: B(vb * c * uq) });
            c = o;
        }
        seed = save;
        return rows;
    }
    function makeTrades(id: MarketId, n: number): Trade[] {
        const s = SPEC[id], out: Trade[] = []; // prettier-ignore
        let p = s.price, t = NOW - 3; // prettier-ignore
        for (let i = 0; i < n; i++) {
            const side: Side = rnd() < 0.5 ? "BUY" : "SELL", base = s.size * (0.02 + rnd() * 0.5); // prettier-ignore
            out.push({ seq: (BigInt(48213 - i * 2) << 32n) | 1n, side, base: B(base * unit(s.base)), quote: B(base * p * unit(s.quote)), time: t });
            p *= 1 + (rnd() - 0.5) * s.vol;
            t -= 2 + Math.floor(rnd() * 40);
            rnd(); // (the mock drew the pool's part here: kept, so the rows that follow are the mock's)
        }
        return out;
    }

    // -------------------------------------------------------- the state
    const markets = new Map<MarketId, M>();
    const newMarket = (id: MarketId, s: Spec, fee: Ppm, X: bigint, Y: bigint, share: TokenId): M => ({
        id, base: s.base, quote: s.quote, fee, share, X, Y, FX: 0n, FY: 0n, T: X, spec: s, bids: [], asks: [], trades: [], candles: new Map(), points: new Map(),
        taken: { base: 0n, quote: 0n }, queue: { mine: null, others: 0n, paid_at: 0, carry: 0n }, lent: { base: 0n, quote: 0n }, accrued_at: 0,
    }); // prettier-ignore
    for (const id of [1, 2, 3, 4]) {
        const s = SPEC[id], pb = s.size * 70; // prettier-ignore
        const m = newMarket(id, s, [0, 1000, 1500, 3000][id] || 1000, B(pb * unit(s.base)), B(pb * s.price * unit(s.quote)), 4 + id);
        m.bids = levels(id, "BUY", 48);
        m.asks = levels(id, "SELL", 48);
        m.trades = makeTrades(id, 30);
        markets.set(id, m);
    }
    // (A network with no market yet: none of these is on it. One made there is.)
    const none = options.markets === "none";
    const absent = new Set<MarketId>(none ? markets.keys() : []);
    const listedMarkets = () => [...markets.values()].filter((m) => !absent.has(m.id));
    const M_ = (id: MarketId) => markets.get(id)!;
    const poolOf = (token: TokenId) => [...markets.values()].find((m) => m.share === token);

    let user: string | null = show === "signedout" ? null : "alice42";
    const spot = new Map<TokenId, bigint>([[2, 250_000_000n], [3, 75_000_000n], [4, 400_000_000n], [1, 120_000_000n], [5, 1_200_000_000n]]); // prettier-ignore
    const wallet = new Map<TokenId, bigint>([[1, 500_000_000n], [2, 820_000_000n], [3, 25_000_000n]]); // prettier-ignore
    // ---- stage 2: which parts are open in which market, and the person's Margin account in each
    const opens = new Map<MarketId, Open>();
    /** The landing order (actions-2.md rule 20): borrowing needs margin and the exit queue, lending needs borrowing; nothing that is not built. */
    const openSet = (parts: OpenPart[]): Open => {
        const has = (p: OpenPart) => parts.includes(p) && BUILT.includes(p);
        const o = { margin: has("margin"), exit_queue: has("exit_queue"), borrow: false, lend: false };
        o.borrow = has("borrow") && o.margin && o.exit_queue;
        o.lend = has("lend") && o.borrow;
        return o;
    };
    for (const id of markets.keys()) opens.set(id, openSet(options.openIn?.[id] ?? options.open ?? (stage2 ? BUILT : [])));
    const openOf = (id: MarketId): Open => opens.get(id) ?? CLOSED;
    const accts = new Map<MarketId, Acct>();
    const acct = (id: MarketId): Acct => {
        let a = accts.get(id);
        if (!a) accts.set(id, (a = { held: { base: 0n, quote: 0n }, owed: { base: 0n, quote: 0n }, uncounted: { base: 0n, quote: 0n } }));
        return a;
    };
    /** Which of a market's two tokens this is; null: neither. */
    const leg = (m: M, token: TokenId): "base" | "quote" | null => (token === m.base ? "base" : token === m.quote ? "quote" : null);
    // (where a pool's exit queue is open at the start, others are leaving it already: a hundredth of its shares wait)
    for (const m of markets.values()) if (openOf(m.id).exit_queue) Object.assign(m.queue, { others: m.T / 100n, paid_at: now() });
    // (the sample person has 8,000 USD in the Margin account of BTC/USD, where margin is open)
    if (show !== "signedout" && show !== "empty" && openOf(1).margin) acct(1).held.quote = 80_000_000n;
    // (`position`, `risk`: where borrowing is open the sample person is long BTC there: holds 0.5 BTC, owes 20,833 USD, or 29,200)
    if ((show === "position" || show === "risk") && openOf(1).borrow) Object.assign(acct(1), { held: { base: 50_000_000n, quote: 0n }, owed: { base: 0n, quote: show === "risk" ? 292_000_000n : 208_330_000n } });
    let orders: Ord[] = [];
    let stops: Stop[] = [];
    const entries: Ent[] = []; // newest first
    let block = 48213;
    let nextOrder = 9500n;
    let nextSeq = 1000n;
    let nextTx = 1;
    const live = show !== "busy"; // (whether the node follows the subscription: the node's to say)
    const asked = { history: [] as string[] };
    let reads = show !== "nowallet";
    /** Nothing at the exchange, no order, no history. */
    const bare = show === "empty" || none;

    const get = (map: Map<TokenId, bigint>, id: TokenId) => map.get(id) ?? 0n;
    const add = (map: Map<TokenId, bigint>, id: TokenId, v: bigint) => {
        const next = get(map, id) + v;
        if (next > 0n) map.set(id, next);
        else map.delete(id);
    };
    const offers = (o: { market: MarketId; side: Side }) => (o.side === "SELL" ? M_(o.market).base : M_(o.market).quote);
    const receives = (o: { market: MarketId; side: Side }) => (o.side === "SELL" ? M_(o.market).quote : M_(o.market).base);

    function makeOrder(id: bigint, mk: MarketId, side: Side, away: number, base: number, filled: number, lend: boolean, expires: Time | null): Ord {
        const s = SPEC[mk], sell = side === "SELL"; // prettier-ignore
        const p = step(gridOf(s.price, s), sell ? away + 1 : -away), px = priceOf(p, s), left = base * (1 - filled); // prettier-ignore
        return {
            id, market: mk, side, kind: lend && openOf(mk).lend && show !== "position" && show !== "risk" ? "LEND" : "STANDARD", price: p, remaining: sell ? B(left * unit(s.base)) : B(left * px * unit(s.quote)),
            claimable: sell ? B(base * filled * px * unit(s.quote)) : B(base * filled * unit(s.base)), expires: lend && openOf(mk).lend && show !== "position" && show !== "risk" ? null : expires, open: true, autoOn: true, due: false,
        }; // prettier-ignore
    }
    function addToLevel(mk: MarketId, side: Side, price: Price, amount: bigint, lendable: boolean) {
        const m = M_(mk), list = side === "SELL" ? m.asks : m.bids; // prettier-ignore
        let l = list.find((l) => samePrice(l.price, price));
        if (!l) {
            l = { side, price, remaining: 0n, lendable: 0n };
            list.push(l);
            list.sort((a, b) => (side === "SELL" ? rank(a.price) - rank(b.price) : rank(b.price) - rank(a.price)));
        }
        l.remaining += amount;
        if (lendable) l.lendable = l.lendable + amount > 0n ? l.lendable + amount : 0n;
        if (l.remaining <= 0n) list.splice(list.indexOf(l), 1);
    }
    const poolOf_ = (m: M): Pool => ({ base: m.X, quote: m.Y, fee_base: m.FX, fee_quote: m.FY, shares: m.T });
    const poolPrice = (m: M) => (m.X > 0n ? N(m.Y) / N(m.X) / scale(m) : m.spec.price);
    /** What `shares` of a pool are: their part of the reserves and of the fee pot, rounded down. */
    const worth = (m: M, shares: bigint): Pair => (m.T > 0n ? { base: ((m.X + m.FX) * shares) / m.T, quote: ((m.Y + m.FY) * shares) / m.T } : { base: 0n, quote: 0n });

    // ---- stage 2: the exit queue
    type Slice = { at: Time; carry: bigint; n: bigint; mine: bigint; pay: Pair; got: Pair };
    /**
     * THE SLICE of a clock step (rule 18s), worked out and not yet applied: the queue is paid `exit_rate_ppm` of ALL the
     * pool's shares a day for the time since the last step, and for at most ten minutes of it (a quiet gap is not made
     * up). Pro rata to the shares waiting. Null: no step (the queue is closed or empty, or this second had its step).
     */
    function sliceOf(m: M): Slice | null {
        const q = m.queue, own = q.mine?.waiting ?? 0n, w = own + q.others, at = now(); // prettier-ignore
        if (!openOf(m.id).exit_queue || w <= 0n || at <= q.paid_at) return null;
        const whole = BigInt(PARAMS.exit_day) * PPM;
        const num = BigInt(PARAMS.exit_rate_ppm) * m.T * BigInt(Math.min(at - q.paid_at, EXIT_GAP_CAP)) + q.carry;
        let n = num / whole, carry = num % whole; // prettier-ignore
        if (n >= w) [n, carry] = [w, 0n];
        // (the pool keeps a share: the queue does not empty it)
        if (n >= m.T) n = m.T - 1n;
        const pay = n > 0n ? worth(m, n) : { base: 0n, quote: 0n };
        const mine = n > 0n ? (n * own) / w : 0n;
        return { at, carry, n, mine, pay, got: n > 0n ? { base: (pay.base * mine) / n, quote: (pay.quote * mine) / n } : { base: 0n, quote: 0n } };
    }
    /** The slice is applied: figures only. Both reserves fall by the same part, so the pool's price does not move; what was paid waits to be claimed. */
    function slice(m: M, s: Slice | null = sliceOf(m)): boolean {
        if (!s) return false;
        const q = m.queue;
        Object.assign(q, { paid_at: s.at, carry: s.carry });
        if (s.n <= 0n) return false;
        const fx = (m.FX * s.n) / m.T, fy = (m.FY * s.n) / m.T; // prettier-ignore
        m.X -= s.pay.base - fx;
        m.Y -= s.pay.quote - fy;
        m.FX -= fx;
        m.FY -= fy;
        m.T -= s.n;
        if (q.mine) {
            q.mine.waiting -= s.mine;
            q.mine.claimable = { base: q.mine.claimable.base + s.got.base, quote: q.mine.claimable.quote + s.got.quote };
        }
        q.others -= s.n - s.mine;
        return true;
    }
    /** A clock step of every market. (The service steps the market an action names; here an applied action steps them all.) */
    const clockAll = (): boolean => [...markets.values()].map((m) => [slice(m), accrue(m), coverMine(m)].some(Boolean)).some(Boolean);
    const SLICED: Part[] = ["MARKETS", "POOL", "BALANCES", "EXITS", "POSITIONS", "RATE"];
    /** Shares join a market's queue: an empty queue starts its clock then. */
    function joinQueue(m: M): Queue {
        slice(m);
        const q = m.queue;
        if ((q.mine?.waiting ?? 0n) + q.others <= 0n) Object.assign(q, { paid_at: now(), carry: 0n });
        return q;
    }
    /** What waits to be claimed is paid to Spot; a request of which nothing waits any more is gone. */
    function payExit(m: M, row: ExitRow) {
        const c = row.claimable;
        add(spot, m.base, c.base);
        add(spot, m.quote, c.quote);
        row.paid = { base: row.paid.base + c.base, quote: row.paid.quote + c.quote };
        row.claimable = { base: 0n, quote: 0n };
        if (c.base > 0n || c.quote > 0n) log("EXIT", { market: m.id, token: m.share, amount: 0n, incoming: true, base: c.base, quote: c.quote });
        if (row.waiting <= 0n) m.queue.mine = null;
    }
    function exitOf(m: M): Exit | null {
        const q = m.queue, row = q.mine; // prettier-ignore
        if (!row || !openOf(m.id).exit_queue) return null;
        // an estimate: the whole queue as it stands, at the rate as it stands
        const rate = BigInt(PARAMS.exit_rate_ppm) * m.T, secs = rate > 0n ? ((row.waiting + q.others) * BigInt(PARAMS.exit_day) * PPM + rate - 1n) / rate : 0n; // prettier-ignore
        return { market: m.id, asked: row.asked, waiting: row.waiting, paid: { ...row.paid }, claimable: { ...row.claimable }, done_by: row.waiting > 0n ? q.paid_at + N(secs) : null };
    }

    // ------------------------------------------------- history (entries)
    /** ONE LINE AN ACTION (list 16). A trade's line carries the deal's average price; an order's own price is a detail of it. */
    function log(what: What, row: Partial<Ent> & { token: TokenId; amount: Quantity; incoming: boolean }, at?: Time) {
        const avg = what === "FILL" && row.base && row.quote ? { quote: row.quote, base: row.base } : null;
        entries.unshift({ seq: nextSeq++, time: at ?? now(), what, market: null, side: null, price: null, order: null, base: null, quote: null, fee: null, avg, legs: 1, memo: what.toLowerCase(), ...row });
    }
    if (user && !bare) {
        // older rows first (keys rise with time): a long tail of fills, then the mock's rows
        const save = seed;
        seed = 9001;
        for (let i = 70; i > 0; i--) {
            const mk = 1 + (i % 3), s = SPEC[mk], side: Side = rnd() < 0.5 ? "BUY" : "SELL", base = s.size * (0.02 + rnd() * 0.2), px = s.price * (1 + (rnd() - 0.5) * 0.05); // prettier-ignore
            const b = B(base * unit(s.base)), q = B(base * px * unit(s.quote)); // prettier-ignore
            log("FILL", { market: mk, side, token: s.base, amount: b, incoming: side === "BUY", base: b, quote: q, fee: (side === "SELL" ? b : q) / 1000n }, NOW - 90000 - i * 5400);
        }
        seed = save;
        log("DEPOSIT", { token: 3, amount: 100_000_000n, incoming: true }, NOW - 86460);
        log("DEPOSIT", { token: 2, amount: 300_000_000n, incoming: true }, NOW - 86400);
        log("ENTER", { market: 1, token: 5, amount: 1_200_000n, incoming: true, base: 1_200_000n, quote: 768_000_000n }, NOW - 40000);
        log("FILL", { market: 2, side: "SELL", token: 4, amount: 50_000_000n, incoming: false, base: 50_000_000n, quote: 15_990_000n, fee: 50_000n }, NOW - 9100);
        log("PLACE", { market: 1, side: "BUY", order: 9102n, token: 2, amount: 76_500_000n, incoming: false, quote: 76_500_000n }, NOW - 5400);
        log("FILL", { market: 1, side: "BUY", token: 3, amount: 10_000_000n, incoming: true, base: 10_000_000n, quote: 63_984_400n, fee: 63_985n }, NOW - 2600);
        log("PLACE", { market: 1, side: "SELL", order: 9107n, token: 3, amount: 8_000_000n, incoming: false, base: 8_000_000n }, NOW - 420);
    }
    /** A record is final when its time is not after that of the last final block: here, two seconds back. */
    const finalTime = () => now() - 2;

    // ------------------------------------------------------ the person's
    if (user && !bare) {
        orders = [
            makeOrder(9101n, 1, "BUY", 2, 0.05, 0, true, null),
            makeOrder(9102n, 1, "BUY", 15, 0.12, 0.35, true, NOW + 4 * 86400 + 3600),
            makeOrder(9107n, 1, "SELL", 3, 0.08, 0, false, NOW + 6 * 86400),
            makeOrder(9110n, 2, "SELL", 2, 1.5, 0, false, null),
        ];
        if (show === "expiring") {
            orders[2].expires = NOW + 2;
            // (this one the person asked to be asked about: its permission is withdrawn)
            Object.assign(orders[0], { expires: NOW + 3, autoOn: false });
        }
        if (show === "busy") for (let i = orders.length; i < MAX_ORDERS; i++) orders.push(makeOrder(9200n + BigInt(i), 1, i % 2 ? "SELL" : "BUY", 6 + ((i >> 1) % 60), 0.002 + (i % 7) * 0.001, 0, false, NOW + (2 + (i % 5)) * 86400));
        if (stage2) stops = [{ id: "s311", market: 1, side: "SELL", trigger: ratioOf(61000, SPEC[1]), amount: 10_000_000n, worst_price: ratioOf(60500, SPEC[1]), at_least: 0n, state: "ARMED", made: NOW - 7200, device: "this", here: true, watching: true, tx: null, refused: null }];
        // the person's own orders are part of the book's levels
        for (const o of orders) addToLevel(o.market, o.side, o.price, o.remaining, o.kind === "LEND");
        // (the line of an order placed carries the price it rests at, as its detail)
        for (const e of entries) if (e.what === "PLACE" && e.price === null) e.price = orders.find((o) => o.id === e.order)?.price ?? null;
    }
    if (bare) spot.clear();

    // ------------------------------------------ stage 2: rates and margin
    const simCache = new Map<string, { u: number[]; r: number[]; start: number }>();
    /** The rate's history, made BY THE RULE: an hourly utilisation that swings about its target, and a rate stepped from it once an hour. */
    function sim(id: MarketId, token: TokenId) {
        const k = id + ":" + token, have = simCache.get(k); // prettier-ignore
        if (have) return have;
        const d0 = UTILISATION_TARGET / 1e6, g = RATE_RULE.gain / 1e6, cap = RATE_RULE.max_step / 1e6, save = seed; // prettier-ignore
        seed = id * 131 + token * 17;
        const u: number[] = [], r: number[] = [], end = NOW - (NOW % 3600), ph = rnd() * 6; // prettier-ignore
        let d = d0, rate = 50000; // prettier-ignore
        for (let h = 0; h < HOURS; h++) {
            d += 0.2 * (d0 * (1 + 0.2 * Math.sin(h / 13 + ph) + 0.1 * Math.sin(h / 4 + ph)) - d) + d0 * 0.02 * (rnd() - 0.5);
            d = Math.max(0.01, d);
            if (h) rate = Math.min(RATE_RULE.ceiling, Math.max(RATE_RULE.floor, rate * (1 + Math.min(cap, Math.max(-cap, (g * (d - d0)) / d0)))));
            u.push(d);
            r.push(rate);
        }
        seed = save;
        const made = { u, r, start: end - (HOURS - 1) * 3600 };
        simCache.set(k, made);
        return made;
    }
    type RateRow = { time: Time; rate: Ppm; utilisation: Ppm };
    function rates(id: MarketId, token: TokenId, iv: number, n: number): RateRow[] {
        const S = sim(id, token), t = now(), last = t - (t % iv), rows: RateRow[] = []; // prettier-ignore
        for (let i = 0; i < n; i++) {
            const time = last - i * iv, f = Math.min(HOURS - 1, (time - S.start) / 3600), h = Math.floor(f); // prettier-ignore
            if (h < 0) break;
            const d = h + 1 < HOURS ? S.u[h] + (S.u[h + 1] - S.u[h]) * (f - h) : S.u[h];
            rows.push({ time, rate: Math.round(S.r[h]), utilisation: Math.round(d * 1e6) });
        }
        return rows;
    }
    /** The Margin account receives: what is owed of that token is paid back first (actions-2.md M2). */
    const marginGets = (m: M, token: TokenId, amount: bigint) => {
        const k = leg(m, token), a = acct(m.id); // prettier-ignore
        if (!k) return;
        const back = min(a.owed[k], amount);
        a.owed[k] -= back;
        a.held[k] += amount - back;
    };
    /** A base amount in quote at the reference price: here the pool's own price (the service's is its slow average). */
    const inQuote = (m: M, p: Pair): bigint => p.quote + (m.X > 0n ? (p.base * m.Y) / m.X : 0n);

    // ---- stage 2: borrowing (2c, 2d), in outline
    const NOTHING: Pair = { base: 0n, quote: 0n };
    /** Where borrowing is open others owe the pool already: about the rule's target of each reserve. */
    function seedDebt(m: M) {
        if (!openOf(m.id).borrow || m.accrued_at) return;
        const u = (token: TokenId) => BigInt(rates(m.id, token, 3600, 1)[0]?.utilisation ?? 0);
        Object.assign(m, { lent: { base: (m.X * u(m.base)) / PPM, quote: (m.Y * u(m.quote)) / PPM }, accrued_at: now() });
    }
    for (const m of markets.values()) seedDebt(m);
    const rateNow = (m: M, k: "base" | "quote"): Ppm => (openOf(m.id).borrow ? (rates(m.id, k === "base" ? m.base : m.quote, 3600, 1)[0]?.rate ?? 0) : 0);
    /** The line's factor (M3): the maintenance margin, the fee and the penalty together, ppm. */
    const lineFactor = (m: M) => BigInt(PARAMS.maintenance_margin_ppm + m.fee + PARAMS.penalty_ppm);
    type Figures = { side: PositionSide; ratio: Ppm | null; to: Ppm | null; line: Ratio | null; risk: boolean; inside: boolean; created: boolean; room: bigint };
    /**
     * A Margin account's figures at a pool's price (here the reference price). An account owes one token and its
     * collateral is the other (M2: it never holds what it owes): LONG owes quote and holds base, SHORT the reverse.
     * `inside`: the line (M3), collateral * PPM >= debt * FF at that price. `created`: the creation test (M4 a), the same
     * with the creation margin. `room`: how far inside the line, in quote atoms times the pool's base atoms times PPM.
     */
    function figures(m: M, pool: Pair, held: Pair, owed: Pair): Figures {
        const c = held.quote * pool.base + held.base * pool.quote, d = owed.quote * pool.base + owed.base * pool.quote, ff = lineFactor(m); // prettier-ignore
        if (d <= 0n) return { side: "NONE", ratio: null, to: null, line: null, risk: false, inside: true, created: true, room: c * PPM };
        const ratio = c > 0n ? Number((d * PPM) / c) : 99 * 1_000_000, to = c > 0n ? Number((d * ff) / c) : 99 * 1_000_000; // prettier-ignore
        // the price at which collateral * PPM = debt * FF
        const up = owed.quote * ff - held.quote * PPM, down = held.base * PPM - owed.base * ff; // prettier-ignore
        const line = up > 0n && down > 0n ? { quote: up, base: down } : up < 0n && down < 0n ? { quote: -up, base: -down } : null;
        return { side: owed.quote > 0n ? "LONG" : "SHORT", ratio, to, line, risk: to >= AT_RISK_PPM, inside: c * PPM >= d * ff, created: c * PPM >= d * BigInt(PARAMS.creation_margin_ppm), room: c * PPM - d * ff };
    }
    const poolNow = (m: M): Pair => ({ base: m.X, quote: m.Y });
    /** The most of a token that may leave the Margin account: all of it when nothing is owed, else what keeps it inside the line. */
    function freeOf(m: M, held: Pair, owed: Pair, k: "base" | "quote"): bigint {
        const f = figures(m, poolNow(m), held, owed), worth = (k === "base" ? m.Y : m.X) * PPM; // prettier-ignore
        if (f.side === "NONE") return held[k];
        return f.room <= 0n || worth <= 0n ? 0n : min(held[k], f.room / worth);
    }
    /** The position card of one market; null: no Margin account there (or margin is not open). */
    function positionOf(id: MarketId): Position | null {
        const m = markets.get(id), a = accts.get(id); // prettier-ignore
        if (!user || !m || !a || !openOf(id).margin) return null;
        const f = figures(m, poolNow(m), a.held, a.owed);
        return {
            market: id, side: f.side, holding: { ...a.held }, borrowed: { ...a.owed }, collateral_value: inQuote(m, a.held), borrowed_value: inQuote(m, a.owed),
            ratio_ppm: f.ratio, limit_ppm: Number((PPM * PPM) / BigInt(PARAMS.creation_margin_ppm)), to_limit_ppm: f.to, line: f.line, at_risk: f.risk, entry: null,
            rate_ppm: f.side === "NONE" ? null : rateNow(m, f.side === "LONG" ? "quote" : "base"),
            free: { base: freeOf(m, a.held, a.owed, "base"), quote: freeOf(m, a.held, a.owed, "quote") }, uncounted: { ...a.uncounted },
        }; // prettier-ignore
    }
    type After = { held: Pair; owed: Pair; borrow: bigint; repay: bigint; refused: string | null };
    /**
     * What a Margin order's legs do to the account (9m, steps 3 to 5): what it cannot pay is BORROWED, what it receives
     * pays back first; then the test, with the pool as the order leaves it: the creation test when more is owed than
     * before (M4), the line otherwise (M3).
     */
    function marginAfter(m: M, buy: boolean, q: Quote, pool: Pair): After {
        const a = accts.get(m.id), held = { ...(a?.held ?? NOTHING) }, owed = { ...(a?.owed ?? NOTHING) }; // prettier-ignore
        const p = buy ? "quote" : "base", g = buy ? "base" : "quote", pay = (buy ? q.quote : q.base) + q.fee, got = buy ? q.base : q.quote; // prettier-ignore
        const borrow = pay > held[p] ? pay - held[p] : 0n;
        held[p] -= pay - borrow;
        owed[p] += borrow;
        const repay = min(owed[g], got);
        owed[g] -= repay;
        held[g] += got - repay;
        const f = figures(m, pool, held, owed), reserve = pool[p]; // prettier-ignore
        let refused: string | null = null;
        if (borrow > 0n) {
            if (!openOf(m.id).borrow) refused = "borrowing not open";
            else if (orders.some((o) => o.market === m.id && isLend(o))) refused = "lender cannot borrow";
            else if (!f.created) refused = "over the margin limit";
            else if ((m.lent[p] + owed[p]) * PPM > BigInt(PARAMS.debt_limit_ppm) * reserve) refused = "over the debt limit";
            else if (owed[p] * PPM < reserve * MIN_DEBT_PPM) refused = "debt too small";
        } else if (!f.inside) refused = "over the margin limit";
        return { held, owed, borrow, repay, refused };
    }
    /** The account after a move of `amount` of one of its tokens in or out (in: what is owed of it is paid back first). */
    function movedAcct(m: M, k: "base" | "quote", amount: bigint, into: boolean): { held: Pair; owed: Pair } {
        const a = accts.get(m.id), held = { ...(a?.held ?? NOTHING) }, owed = { ...(a?.owed ?? NOTHING) }; // prettier-ignore
        if (into) {
            const back = min(owed[k], amount);
            owed[k] -= back;
            held[k] += amount - back;
        } else held[k] -= amount;
        return { held, owed };
    }
    /** Interest is charged at a clock step: what is owed grows at the token's rate for the time gone. */
    function accrue(m: M): boolean {
        const at = now(), dt = BigInt(Math.max(0, at - m.accrued_at)), a = accts.get(m.id); // prettier-ignore
        if (!openOf(m.id).borrow || dt <= 0n) return false;
        m.accrued_at = at;
        let any = false;
        for (const k of ["base", "quote"] as const) {
            const rate = BigInt(rateNow(m, k)), more = (v: bigint) => (v * rate * dt + YEAR * PPM - 1n) / (YEAR * PPM), debt = owedAll(m, k); // prettier-ignore
            m.lent[k] += more(m.lent[k]);
            if (a && a.owed[k] > 0n) { a.owed[k] += more(a.owed[k]); any = true; } // prettier-ignore
            any = payLenders(m, k, owedAll(m, k) - debt, debt) || any;
        }
        return any;
    }
    /**
     * A position outside its line is COVERED at a clock step (rule 14, in outline): collateral is sold for all that is
     * owed at the pool's price, with the fee and the penalty on top. One line of the history, at its price.
     */
    function coverMine(m: M): boolean {
        const a = accts.get(m.id);
        if (!a || !openOf(m.id).borrow || figures(m, poolNow(m), a.held, a.owed).inside) return false;
        const long = a.owed.quote > 0n, t = long ? "quote" : "base", c = long ? "base" : "quote", owes = a.owed[t]; // prettier-ignore
        const plain = long ? (owes * m.X + m.Y - 1n) / m.Y : (owes * m.Y + m.X - 1n) / m.X;
        const cost = min(a.held[c], (plain * (PPM + BigInt(PARAMS.penalty_ppm + m.fee)) + PPM - 1n) / PPM);
        a.held[c] -= cost;
        a.owed[t] = 0n;
        const deal = { base: long ? cost : owes, quote: long ? owes : cost };
        // (as a pay back's line: what was paid back, and the sale that paid it)
        log("COVER", { market: m.id, side: long ? "SELL" : "BUY", token: long ? m.quote : m.base, amount: owes, incoming: false, ...deal, avg: { ...deal } });
        return true;
    }
    type PayBack = { q: PayBackQuote; t: TakenOf<Lv> | null; after: { held: Pair; owed: Pair } | null; side: Side };
    /**
     * PAY BACK (rule 15): collateral is sold now, inside the worst price, for `amount` of what is owed (null: all of it).
     * No margin test: it only lowers what is owed. What the sale raises beyond it stays in the account.
     */
    function payBackPlan(market: MarketId, amount: Quantity | null, worst: Ratio): PayBack {
        const m = markets.get(market), a = accts.get(market); // prettier-ignore
        const q: PayBackQuote = { base: 0n, quote: 0n, fee: 0n, avg: null, repay: 0n, ratio_after_ppm: null, line_after: null, refused: null };
        const no = (refused: string): PayBack => ({ q: { ...q, refused }, t: null, after: null, side: "SELL" });
        if (!m) return no("no market");
        if (!openOf(market).margin) return no("margin not open");
        if (worst.quote <= 0n || worst.base <= 0n) return no("bad price");
        const long = !!a && a.owed.quote > 0n, owes = a ? (long ? a.owed.quote : a.owed.base) : 0n; // prettier-ignore
        if (!a || owes <= 0n) return no("nothing owed");
        const want = amount === null || amount <= 0n ? owes : min(amount, owes), side: Side = long ? "SELL" : "BUY", pool = poolNow(m), book = long ? m.bids : m.asks; // prettier-ignore
        // LONG: base is sold for `want` of quote: the least base whose sale raises it (all that is held, if that is not enough)
        const sell = (b: bigint) => take(pool, book, "SELL", b, worst, MAX_LEVELS, m.fee);
        let t: TakenOf<Lv>;
        if (long) {
            let lo = 0n, hi = (a.held.base * PPM) / (PPM + BigInt(m.fee)); // prettier-ignore
            if (sell(hi).quote >= want) {
                while (lo < hi) { const mid = (lo + hi) / 2n; if (sell(mid).quote >= want) hi = mid; else lo = mid + 1n; } // prettier-ignore
            }
            t = sell(hi);
        } else t = take(pool, book, "BUY", want, worst, MAX_LEVELS, m.fee);
        if (t.base <= 0n) return no("nothing done");
        const paid = (long ? t.base : t.quote) + t.fee, raised = long ? t.quote : t.base; // prettier-ignore
        if (paid > (long ? a.held.base : a.held.quote)) return no("insufficient funds");
        const repay = min(raised, owes), held = { ...a.held }, owed = { ...a.owed }; // prettier-ignore
        const c = long ? "base" : "quote", d = long ? "quote" : "base"; // prettier-ignore
        held[c] -= paid;
        owed[d] -= repay;
        held[d] += raised - repay;
        const f = figures(m, t.pool, held, owed);
        return { q: { base: t.base, quote: t.quote, fee: t.fee, avg: { quote: t.quote, base: t.base }, repay, ratio_after_ppm: f.ratio, line_after: f.line, refused: null }, t, after: { held, owed }, side };
    }
    /**
     * A MOVE between pockets (actions-2.md rule 12), checked in the service's order. Returns the refusal, or null and
     * (with `apply`) does it. SPOT to MARGIN, MARGIN to SPOT, MARGIN to WALLET; the wallet into Margin is a deposit.
     */
    function move(market: MarketId, token: TokenId, amount: Quantity, from: Pocket, to: Pocket, apply: boolean): string | null {
        const m = markets.get(market);
        if (!m) return "no market";
        if (!openOf(market).margin) return "margin not open";
        const k = leg(m, token);
        if (!k) return "not this market's token";
        const pair = `${from}>${to}`;
        if (pair !== "SPOT>MARGIN" && pair !== "MARGIN>SPOT" && pair !== "MARGIN>WALLET" && pair !== "WALLET>MARGIN") return "bad params";
        if (amount <= 0n) return "zero amount";
        const source = from === "SPOT" ? get(spot, token) : from === "WALLET" ? get(wallet, token) : (accts.get(market)?.held[k] ?? 0n);
        if (source < amount) return "insufficient funds";
        // out of Margin: after it the account owes nothing or is inside its line
        if (from === "MARGIN") {
            const after = movedAcct(m, k, amount, false);
            if (!figures(m, poolNow(m), after.held, after.owed).inside) return "over the margin limit";
        }
        if (!apply) return null;
        if (from === "MARGIN") acct(market).held[k] -= amount;
        else add(from === "SPOT" ? spot : wallet, token, -amount);
        if (to === "MARGIN") marginGets(m, token, amount);
        else add(to === "SPOT" ? spot : wallet, token, amount);
        const what: What = from === "WALLET" ? "DEPOSIT" : to === "WALLET" ? "WITHDRAW" : "MOVE";
        log(what, { market, token, amount, incoming: to !== "WALLET", memo: what === "MOVE" ? "Margin transfer" : what.toLowerCase() });
        return null;
    }
    /** The most a move could take now: all of the pocket it leaves (out of Margin: what is free). */
    const movable = (market: MarketId, token: TokenId, from: Pocket): Quantity => {
        const m = markets.get(market), k = m ? leg(m, token) : null; // prettier-ignore
        if (!user || !m || !k) return 0n;
        return from === "SPOT" ? get(spot, token) : from === "WALLET" ? get(wallet, token) : (positionOf(market)?.free[k] ?? 0n);
    };

    // ---- stage 2: lending (2e), in outline
    /** A lend order's own figures, and what the person planned for the end of its notice (the plan is the client's: the service knows only `notice_ends`). */
    type Lend = { interest: bigint; carry: bigint; paid: bigint; notice_ends: Time | null; plan: PlanInput | null; due: boolean };
    const lends = new Map<OrderId, Lend>();
    const lendOf = (o: Ord): Lend => {
        let l = lends.get(o.id);
        if (!l) lends.set(o.id, (l = { interest: 0n, carry: 0n, paid: 0n, notice_ends: null, plan: null, due: false }));
        return l;
    };
    const isLend = (o: Ord): boolean => o.kind === "LEND" && openOf(o.market).lend;
    const noticeOver = (o: Ord): boolean => { const n = lends.get(o.id)?.notice_ends ?? null; return n !== null && n <= now(); }; // prettier-ignore
    /** All that is owed the pool of one of a market's tokens: everybody else's and the person's. */
    const owedAll = (m: M, k: "base" | "quote"): bigint => (openOf(m.id).borrow ? m.lent[k] + (accts.get(m.id)?.owed[k] ?? 0n) : 0n);
    /** The price at which the pool alone, trading along its curve from its own price, has given `r` of the token a side lends (sellers lend base, buyers quote). Null: it never does. */
    const poolReach = (m: M, sell: boolean, r: bigint): Ratio | null => {
        if (r <= 0n) return { quote: m.Y, base: m.X };
        const rest = (sell ? m.X : m.Y) - r;
        if (rest <= 0n) return null;
        return sell ? { quote: m.X * m.Y, base: rest * rest } : { quote: rest * rest, base: m.X * m.Y };
    };
    /** `a` is not further from the market than `b`, on that side. */
    const within = (sell: boolean, a: Ratio, b: Ratio): boolean => (sell ? compare(a, b) <= 0 : compare(a, b) >= 0);
    /**
     * THE EARNING THRESHOLD of one side (STAGES-2.md: the price at which committed depth equals total debt). Counted from
     * the market outward: the lendable part of the levels, and what the pool would trade along its curve. Lend orders not
     * further than it earn. Null: nothing is borrowed of what that side lends. The nearest 32 lend levels count (D3).
     */
    function threshold(m: M, side: Side): Ratio | null {
        const sell = side === "SELL", need = owedAll(m, sell ? "base" : "quote"); // prettier-ignore
        if (!openOf(m.id).lend || need <= 0n) return null;
        let left = need, n = 0; // prettier-ignore
        for (const l of sell ? m.asks : m.bids) {
            if (l.lendable <= 0n) continue;
            if (++n > EDGE_WALK_MAX) break;
            const at = gridRatio(l.price), alone = poolReach(m, sell, left); // prettier-ignore
            // (the pool's curve reaches what is left before this level does)
            if (alone && compare(alone, at) !== 0 && within(sell, alone, at)) return alone;
            left -= min(left, l.lendable);
            const here = poolReach(m, sell, left);
            if (here && within(sell, here, at)) return at;
        }
        return poolReach(m, sell, left);
    }
    const earns = (o: Ord): boolean => {
        if (!isLend(o) || noticeOver(o)) return false;
        const t = threshold(M_(o.market), o.side);
        return !!t && within(o.side === "SELL", gridRatio(o.price), t);
    };
    /**
     * FREE TO LEAVE (L2, in outline): an order that backs nothing: nothing is borrowed of what it lends, it is beyond the
     * earning threshold, or its notice is over. (The service's test is the weakest position's line with the order taken out.)
     */
    const freeNow = (o: Ord): boolean => !earns(o);
    /** Lenders' interest (D23, in outline): of what a clock step charged on a token's debt a quarter is the pool's; of the rest an earning lend order gets the part of the debt it stands for. */
    function payLenders(m: M, k: "base" | "quote", charged: bigint, debt: bigint): boolean {
        if (!openOf(m.id).lend || charged <= 0n || debt <= 0n) return false;
        let any = false;
        for (const o of orders) {
            if (o.market !== m.id || (o.side === "SELL") !== (k === "base") || !earns(o)) continue;
            // (in millionths of a unit: what a step leaves over is carried to the next)
            const l = lendOf(o), part = (charged * (PPM - EQUITY_CUT_PPM) * min(o.remaining, debt)) / debt + l.carry; // prettier-ignore
            l.carry = part % PPM;
            if (part < PPM) continue;
            l.interest += part / PPM;
            any = true;
        }
        return any;
    }
    /** A lend order's interest is paid with its proceeds (7L): in the token it offers, one line of the history. */
    function payInterest(o: Ord) {
        const l = lends.get(o.id);
        if (!l || l.interest <= 0n) return;
        add(spot, offers(o), l.interest);
        log("INTEREST", { market: o.market, side: o.side, order: o.id, token: offers(o), amount: l.interest, incoming: true });
        l.paid += l.interest;
        l.interest = 0n;
    }
    const lendRow = (o: Ord): LendOrder => {
        const l = lends.get(o.id), noticed = !!l && l.notice_ends !== null; // prettier-ignore
        return {
            ...publicOrder(o), lendable: isLend(o), earning: earns(o), interest: l?.interest ?? 0n, interest_paid: l?.paid ?? 0n,
            notice_ends: l?.notice_ends ?? null, plan: noticed ? (l.plan?.kind ?? null) : null, plan_limit: noticed ? (l.plan?.limit ?? null) : null, plan_amount: noticed ? (l.plan?.amount ?? null) : null,
            plan_auto: !noticed || !l.plan ? "NONE" : l.due ? "DUE" : l.plan.kind === "LEAVE" && l.plan.auto ? "ARMED" : "ASK", free: freeNow(o),
        }; // prettier-ignore
    };
    type LendPlan = { pv: LendPreview; g: Price | null; offered: bigint };
    /**
     * A lend order at (side, limit, amount of base), new or an edit of `order`: whether it would earn there; rule 6L's
     * checks; and for an edit whether it is free (rule 17): toward the market (not further from the pool's price, and
     * not smaller) always, otherwise as the order is.
     */
    function lendPlan(market: MarketId, side: Side, limit: Ratio, amount: Quantity, order: OrderId | null): LendPlan {
        const m = markets.get(market), o = order === null ? null : (orders.find((x) => x.id === order) ?? null); // prettier-ignore
        const pv: LendPreview = { earning: false, threshold: null, free: true, notice_ends: null, refused: null };
        const no = (refused: string): LendPlan => ({ pv: { ...pv, refused }, g: null, offered: 0n });
        if (!m) return no("no market");
        if (!openOf(market).lend) return no("lending not open");
        if (order !== null && (!o || o.market !== market || o.side !== side)) return no("no order");
        if (o && !isLend(o)) return no("not lendable");
        const g = limit.quote > 0n && limit.base > 0n ? restsAt(limit, side) : null;
        if (!g) return no("bad price");
        const buy = side === "BUY", at = gridRatio(g), offered = buy ? quoteCeil(amount, g) : amount, a = accts.get(market); // prettier-ignore
        const P: Ratio = { quote: m.Y, base: m.X }, top = (buy ? m.asks : m.bids)[0], best = top ? gridRatio(top.price) : null; // prettier-ignore
        pv.threshold = threshold(m, side);
        pv.earning = !!pv.threshold && within(!buy, at, pv.threshold);
        if (o) {
            const toward = within(!buy, at, gridRatio(o.price)) && amount >= (buy ? baseFloor(o.remaining, g) : o.remaining);
            pv.free = toward || freeNow(o);
            if (!pv.free) pv.notice_ends = lends.get(o.id)?.notice_ends ?? now() + PARAMS.notice_secs;
        }
        const crosses = buy ? (!!best && compare(best, at) <= 0) || compare(P, at) < 0 : (!!best && compare(best, at) >= 0) || compare(P, at) > 0;
        const refused =
            amount <= 0n ? "zero amount"
            : tooSmall(amount, g, tok(m.base).precision) ? "order too small"
            : user && a && (a.owed.base > 0n || a.owed.quote > 0n) ? "borrower cannot lend"
            : offered * PPM < (buy ? m.Y : m.X) * MIN_LEND_PPM ? "lend too small"
            : crosses ? "would cross"
            : user && get(spot, buy ? m.quote : m.base) + (o ? o.remaining : 0n) < offered ? "insufficient funds"
            : null; // prettier-ignore
        return { pv: { ...pv, refused }, g, offered };
    }
    /** Rule 17: a cancel and a placing in one action. What the order earned and collected is paid; it is a new order (a new id), with no notice. One line of the history. */
    function moveLend(o: Ord, g: Price, offered: bigint) {
        collect(o);
        addToLevel(o.market, o.side, o.price, -o.remaining, true);
        add(spot, offers(o), o.remaining - offered);
        const paid = lends.get(o.id)?.paid ?? 0n;
        lends.delete(o.id);
        Object.assign(o, { id: nextOrder++, price: g, remaining: offered, claimable: 0n });
        lends.set(o.id, { interest: 0n, carry: 0n, paid, notice_ends: null, plan: null, due: false });
        addToLevel(o.market, o.side, g, offered, true);
        log("PLACE", { market: o.market, side: o.side, price: g, order: o.id, token: offers(o), amount: offered, incoming: false, base: o.side === "SELL" ? offered : null, quote: o.side === "SELL" ? null : offered });
    }
    /**
     * A NOTICE'S END is acted on by the client, as an expiry is (plugin-2.schema, NOTICE PLANS): a plan to LEAVE with its
     * permission sends the cancel; anything else is DUE and the view asks. Called from `tick`, the page's one wake-up.
     */
    function noticeDue(): boolean {
        let any = false, sent = false; // prettier-ignore
        for (const o of [...orders]) {
            const l = lends.get(o.id);
            if (!l || l.notice_ends === null || l.notice_ends > now() || l.due) continue;
            if (l.plan?.kind === "LEAVE" && l.plan.auto) { removeOrder(o); sent = true; } // prettier-ignore
            else l.due = true;
            any = true;
        }
        if (sent) block++;
        if (any) changed("BOOK", "BALANCES", "ORDERS", "HISTORY", "STAMP", "MARKETS");
        return any;
    }
    /** The depth chart's picture out to `span` each side of the pool's price: stage 1's series, and the lendable part of the orders. */
    function depthOf(market: MarketId, span: Ppm): Depth {
        const m = markets.get(market);
        if (!m || !openOf(market).lend || m.X <= 0n) return { bids: [], asks: [], threshold_bid: null, threshold_ask: null, mine: [] };
        const P: Ratio = { quote: m.Y, base: m.X }, points = depthPoints({ base: m.X, quote: m.Y }, m.bids, m.asks, span); // prettier-ignore
        const side = (sell: boolean) => {
            const levels = sell ? m.asks : m.bids, own = points.filter((q) => (compare(gridRatio(q.price), P) > 0) === sell); // prettier-ignore
            let i = 0, lendable = 0n; // prettier-ignore
            return (sell ? own : own.reverse()).map((q) => {
                const price = gridRatio(q.price);
                for (; i < levels.length && within(sell, gridRatio(levels[i].price), price); i++) lendable += sell ? levels[i].lendable : baseFloor(levels[i].lendable, levels[i].price);
                return { price, pool: q.pool, orders: q.orders, lendable };
            });
        };
        const s = BigInt(span), inSpan = (p: Price) => compare(gridRatio(p), { quote: P.quote * (PPM + s), base: P.base * PPM }) <= 0 && (s >= PPM || compare(gridRatio(p), { quote: P.quote * (PPM - s), base: P.base * PPM }) >= 0); // prettier-ignore
        return { bids: side(false), asks: side(true), threshold_bid: threshold(m, "BUY"), threshold_ask: threshold(m, "SELL"), mine: user ? orders.filter((o) => o.market === market && isLend(o) && inSpan(o.price)).map((o) => o.price) : [] };
    }

    // -------------------------------------------------------- live queries
    const subs = new Set<{ parts: Part[]; run: () => void }>();
    const open = <T,>(parts: Part[], compute: () => T): Live<T> => (handler) => {
        const sub = { parts, run: () => handler(compute()) };
        subs.add(sub);
        sub.run();
        return () => void subs.delete(sub);
    }; // prettier-ignore
    /** THE PUSH: every open query one of these parts feeds is answered again. Nothing asks; this is the only way an answer changes. */
    function changed(...parts: Part[]) {
        for (const sub of [...subs]) if (subs.has(sub) && sub.parts.some((p) => parts.includes(p))) sub.run();
    }
    /**
     * What somebody ELSE did. Live: pushed, as the service's events are. NOT LIVE (live.md R-F): held back; the picture is
     * read again only on the person's own applied action, a navigation (a query newly opened reads what is) or Refresh.
     */
    const held = new Set<Part>();
    function others(...parts: Part[]) {
        if (live) return changed(...parts);
        for (const p of parts) held.add(p);
    }
    const again = (): Part[] => { const parts = [...held]; held.clear(); return parts; }; // prettier-ignore
    const timers = new Set<ReturnType<typeof setTimeout>>();
    const later = (ms: number, run: () => void) => {
        if (ms <= 0) return void queueMicrotask(run);
        const t = setTimeout(() => { timers.delete(t); run(); }, ms); // prettier-ignore
        timers.add(t);
    };
    /** An intent: applied a moment later. `apply` returns the service's words of refusal, or nothing. */
    const send = (wait: number, apply: () => string | void, ...parts: Part[]): Promise<Receipt> =>
        new Promise((done) =>
            later(wait, () => {
                const refused = user ? apply() || null : "not signed in";
                if (!refused) block++;
                // (stage 2: an applied action is a clock step, and the exit queue is paid its slice)
                const sliced = !refused && clockAll();
                changed(...parts, "STAMP", "HISTORY", ...(sliced ? SLICED : []), ...(refused ? [] : again()));
                // (the person's own trade moves the pool as anybody's does: a stop is checked at every change of it)
                if (!refused) checkStops();
                done(refused ? { state: "REFUSED", id: null, refused } : { state: "APPLIED", id: "tx" + nextTx++, refused: null });
            }),
        );

    // ----------------------------------------------------- candles, pool
    function series(m: M, iv: number): Candle[] {
        let rows = m.candles.get(iv);
        if (!rows) m.candles.set(iv, (rows = makeCandles(m.id, iv, m.id <= 4 ? 120 : 0)));
        return rows;
    }
    /** A trade goes into the newest candle of each interval, as the plugin's picture folds a trade it is told of. */
    function fold(m: M, t: Trade) {
        for (const iv of INTERVALS) {
            const rows = series(m, iv), start = t.time - (t.time % iv), p: Ratio = { base: t.base, quote: t.quote }; // prettier-ignore
            let c = rows[0];
            if (!c || c.start !== start) rows.unshift((c = { start, open: p, high: p, low: p, close: p, base: 0n, quote: 0n }));
            if (compare(p, c.high) > 0) c.high = p;
            if (compare(p, c.low) < 0) c.low = p;
            c.close = p;
            c.base += t.base;
            c.quote += t.quote;
        }
    }
    /** The pool over time: its reserves follow the candles' closing prices; the newest point is the pool as it is now. */
    const point = (start: Time, base: bigint, quote: bigint, shares: bigint, fee_base: bigint, fee_quote: bigint): PoolPoint => ({
        start, base, quote, shares, fee_base, fee_quote, size_quote: 2n * quote, share_quote: { quote, base: shares }, share_base: { quote: base, base: shares },
    }); // prettier-ignore
    /**
     * The pool over time, newest first. Closed intervals are made once and never change; an interval in which the pool
     * did not change HAS NO POINT (here: about one in six of the made ones). The open interval's point is the pool as
     * it is now, with the fees of the trades of the interval so far.
     */
    function poolRows(m: M, iv: number): PoolPoint[] {
        const cs = series(m, iv), fr = m.fee / 1e6, sc = scale(m); // prettier-ignore
        let rows = m.points.get(iv);
        if (!rows) {
            rows = [];
            let L = Math.sqrt((N(m.X) / unit(m.base)) * (N(m.Y) / unit(m.quote))), sh = N(m.T); // prettier-ignore
            cs.forEach((c, i) => {
                const P = N(c.close.quote) / N(c.close.base) / sc, fees = N(c.quote) * fr; // prettier-ignore
                // (buys pay their fee in quote, sells in base: about half the volume each way)
                if (i === 0 || i % 6 !== 4) rows!.push(point(c.start, B((L / Math.sqrt(P)) * unit(m.base)), B(L * Math.sqrt(P) * unit(m.quote)), B(sh), B((fees / 2 / unit(m.quote) / P) * unit(m.base)), B(fees / 2)));
                else return; // the pool did not change in this one
                L -= fees / unit(m.quote) / (2 * Math.sqrt(P)); // back in time: before this interval's fees
                if (i === Math.floor(cs.length * 0.45)) { L *= 0.88; sh *= 0.88; } // and before somebody entered the pool
            });
            m.points.set(iv, rows);
        }
        const t = now(), start = t - (t % iv), had = rows[0]?.start === start ? rows[0] : null; // prettier-ignore
        const open = point(start, m.X + m.FX, m.Y + m.FY, m.T, (had?.fee_base ?? 0n) + m.taken.base, (had?.fee_quote ?? 0n) + m.taken.quote);
        m.taken = { base: 0n, quote: 0n };
        // (no trade and no entry since the last point: the pool did not change, and there is no new point)
        const same = !had && rows[0] && rows[0].base === open.base && rows[0].quote === open.quote && rows[0].shares === open.shares;
        if (had) rows[0] = open;
        else if (!same) rows.unshift(open);
        return rows;
    }
    const sidePoolOf = (m: M): MarketId | null => poolOf(m.base)?.id ?? poolOf(m.quote)?.id ?? null;
    function view(m: M): Market {
        const days = series(m, 86400), t = m.trades[0], today = now() - (now() % 86400); // prettier-ignore
        const last: Ratio | null = t ? { quote: t.quote, base: t.base } : null;
        // today's candle (from 00:00 UTC), and the last price before it
        const day = days[0]?.start === today ? days[0] : null, before = day ? days[1] : days[0]; // prettier-ignore
        return {
            id: m.id, base: tok(m.base), quote: tok(m.quote), fee_ppm: m.fee, share_token: m.share, side_pool_of: sidePoolOf(m),
            pool: { base: m.X, quote: m.Y, fee_base: m.FX, fee_quote: m.FY, shares: m.T }, best_bid: m.bids[0]?.price ?? null, best_ask: m.asks[0]?.price ?? null,
            last, prev_close: before?.close ?? null, day: day ? { ...day } : null,
        }; // prettier-ignore
    }

    // ------------------------------------------------------ what an order does
    type Plan = { q: Quote; t: TakenOf<Lv> | null; g: Price | null; after?: After | null };
    /**
     * `atLeast` null: a limit order. IN MARGIN NOTHING WAITS (actions-2.md 9m, STAGES-2.md D17): the limit is the worst
     * price of a take, what does not trade now is returned, and the Margin account of the market pays and receives.
     */
    function plan(order: OrderInput, least: Quantity | null): Plan {
        const m = markets.get(order.market);
        const q: Quote = { base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: order.amount, minimum: 0n, reach: null, refused: null };
        if (!m) return { q: { ...q, refused: "no market" }, t: null, g: null };
        const bp = tok(m.base).precision, buy = order.side === "BUY", book = buy ? m.asks : m.bids, mg = order.mode === "MARGIN"; // prettier-ignore
        const atLeast = mg ? (least ?? 0n) : least;
        const pool = { base: m.X, quote: m.Y };
        q.reach = reach(book, MAX_LEVELS);
        let t: TakenOf<Lv> | null = null;
        const refuse = (text: string) => void (q.refused ??= text);
        if (mg && !openOf(m.id).margin) refuse("margin not open");
        // (an order that waits, or has a time, is not for the Margin account)
        if (mg && (order.kind !== "STANDARD" || order.expires !== null)) refuse("margin cannot rest");
        if (order.kind === "LEND" && !openOf(m.id).lend) refuse("bad kind");
        if (order.amount <= 0n) refuse("zero amount");
        const g = order.limit.quote > 0n && order.limit.base > 0n ? restsAt(order.limit, order.side) : null;
        if (!g) return { q: { ...q, refused: q.refused ?? "bad price" }, t: null, g };
        q.minimum = minimumBase(g, bp);
        const most = buy ? (order.amount * order.limit.quote + order.limit.base - 1n) / order.limit.base : order.amount;
        q.at_most = most + feeOf(most, m.fee);
        if (atLeast !== null) {
            // a market order: trades inside its worst price; nothing rests
            t = take(pool, book, order.side, order.amount, order.limit, MAX_LEVELS, m.fee);
            Object.assign(q, { base: t.base, quote: t.quote, fee: t.fee, levels: t.levels, returned: t.left });
            if (order.amount > 0n && t.base < atLeast) refuse("filled too little");
            else if (order.amount > 0n && t.base === 0n) refuse("nothing done");
        } else {
            if (order.expires !== null && order.expires <= now()) refuse("expired");
            if (order.amount > 0n && tooSmall(order.amount, g, bp)) refuse("order too small");
            // rule 6L: a lend order is spot only, it only waits, and all of it is lendable
            if (order.kind === "LEND" && openOf(m.id).lend) {
                const a = accts.get(m.id), offered = buy ? quoteCeil(order.amount, g) : order.amount; // prettier-ignore
                if (user && a && (a.owed.base > 0n || a.owed.quote > 0n)) refuse("borrower cannot lend");
                else if (order.amount > 0n && offered * PPM < (buy ? m.Y : m.X) * MIN_LEND_PPM) refuse("lend too small");
            }
            const at = gridRatio(g), P = { quote: pool.quote, base: pool.base }; // prettier-ignore
            if (order.kind === "POST_ONLY" || order.kind === "LEND") {
                const top = book[0] ? gridRatio(book[0].price) : null;
                const crosses = buy ? (!!top && compare(top, at) <= 0) || compare(P, at) < 0 : (!!top && compare(top, at) >= 0) || compare(P, at) > 0;
                if (crosses) refuse("would cross");
                else Object.assign(q, { rests_at: g, rests: order.amount, returned: 0n });
            } else {
                t = take(pool, book, order.side, order.amount, order.limit, MAX_LEVELS, m.fee);
                const rest = t.left, waits = rest > 0n && t.ended !== "levels" && !tooSmall(rest, g, bp); // prettier-ignore
                Object.assign(q, { base: t.base, quote: t.quote, fee: t.fee, levels: t.levels, rests_at: waits ? g : null, rests: waits ? rest : 0n, returned: waits ? 0n : rest });
                if (order.amount > 0n && t.base === 0n && !waits) refuse("nothing done");
            }
        }
        const offered = q.rests > 0n && q.rests_at ? (buy ? quoteCeil(q.rests, q.rests_at) : q.rests) : 0n;
        if (!mg && user && get(spot, buy ? m.quote : m.base) < (buy ? q.quote : q.base) + q.fee + offered) refuse("insufficient funds");
        if (atLeast === null && orders.length >= MAX_ORDERS && q.rests > 0n) refuse("too many orders");
        // The Margin account pays what the legs take, fee included: what it does not hold is borrowed, and the account is tested.
        const after = mg && user && q.base > 0n ? marginAfter(m, buy, q, t?.pool ?? pool) : null;
        if (after?.refused) refuse(after.refused);
        return { q, t, g, after };
    }
    /** A Margin order before it is sent: `plan`'s answer in the fields the form draws (plugin-2.schema, operation 19). */
    function marginPlan(order: OrderInput, atLeast: Quantity | null): MarginQuote {
        const { q, t, after } = plan({ ...order, mode: "MARGIN" }, atLeast);
        const m = markets.get(order.market), a = accts.get(order.market); // prettier-ignore
        // the account after the order (as it is, when nothing would trade)
        const f = m && user && (after || a) ? figures(m, t?.pool ?? poolNow(m), (after ?? a)!.held, (after ?? a)!.owed) : null;
        return {
            base: q.base, quote: q.quote, fee: q.fee, avg: q.base > 0n ? { quote: q.quote, base: q.base } : null, at_most: q.at_most, borrow: m && openOf(m.id).borrow ? (after?.borrow ?? 0n) : 0n, repay: after?.repay ?? 0n,
            ratio_after_ppm: f?.ratio ?? null, line_after: f?.line ?? null, covers: 0, stopped: t?.ended === "levels" ? 1 : 0, returned: q.returned, refused: q.refused,
        }; // prettier-ignore
    }
    /** What a trade does to the picture: the pool, the book, the tape, the candles; and the person's own orders at the levels it took from. */
    function applyTake(m: M, side: Side, t: TakenOf<Lv>) {
        const buy = side === "BUY", before = buy ? m.asks : m.bids; // prettier-ignore
        for (const o of orders) {
            if (o.market !== m.id || o.side === side) continue;
            const was = before.find((l) => samePrice(l.price, o.price));
            const is = t.book.find((l) => samePrice(l.price, o.price));
            if (!was || (is && is.remaining >= was.remaining)) continue;
            // the level is pooled: each of its orders is filled in proportion; the proceeds wait to be collected
            const filled = (o.remaining * (was.remaining - (is?.remaining ?? 0n))) / was.remaining;
            if (filled <= 0n) continue;
            o.remaining -= filled;
            o.claimable += o.side === "SELL" ? quoteFloor(filled, o.price) : baseFloor(filled, o.price);
            if (o.remaining <= 0n) o.open = false;
        }
        m.X = t.pool.base;
        m.Y = t.pool.quote;
        if (buy) { m.FY += t.fee; m.taken.quote += t.fee; } // prettier-ignore
        else { m.FX += t.fee; m.taken.base += t.fee; } // prettier-ignore
        for (const l of t.book) l.lendable = min(l.lendable, l.remaining);
        if (buy) m.asks = t.book;
        else m.bids = t.book;
        if (t.base > 0n) {
            const trade: Trade = { seq: (BigInt(block + 1) << 32n) | BigInt(m.trades.length & 0xffff), side, base: t.base, quote: t.quote, time: now() };
            m.trades.unshift(trade);
            if (m.trades.length > TAPE_KEPT) m.trades.length = TAPE_KEPT;
            fold(m, trade);
        }
    }
    const ALL: Part[] = ["MARKETS", "BOOK", "TRADES", "CANDLES", "POOL", "BALANCES", "ORDERS", "POSITIONS"];

    function place(order: OrderInput, atLeast: Quantity | null): string | void {
        const { q, t, g, after } = plan(order, atLeast);
        if (q.refused) return q.refused;
        const m = M_(order.market), buy = order.side === "BUY"; // prettier-ignore
        const traded = !!t && t.base > 0n;
        if (t && traded) {
            // (the Margin account of the market pays and receives, borrowing and paying back as worked out; else Spot)
            if (order.mode === "MARGIN" && after) Object.assign(acct(m.id), { held: after.held, owed: after.owed });
            else {
                add(spot, buy ? m.quote : m.base, -((buy ? q.quote : q.base) + q.fee));
                add(spot, buy ? m.base : m.quote, buy ? q.base : q.quote);
            }
            applyTake(m, order.side, t);
        }
        let rest: Ord | null = null;
        if (q.rests > 0n && g) {
            const offered = buy ? quoteCeil(q.rests, g) : q.rests;
            add(spot, buy ? m.quote : m.base, -offered);
            const o: Ord = { id: nextOrder++, market: m.id, side: order.side, kind: order.kind, price: g, remaining: offered, claimable: 0n, expires: order.expires, open: true, autoOn: order.auto, due: false };
            orders.push(o);
            addToLevel(m.id, order.side, g, offered, order.kind === "LEND");
            rest = o;
            if (!traded) log("PLACE", { market: m.id, side: order.side, price: g, order: o.id, token: buy ? m.quote : m.base, amount: offered, incoming: false, base: buy ? null : offered, quote: buy ? offered : null });
        }
        // The trade and the rest placed are ONE action: one line, at the deal's average; where the rest rests is its detail.
        if (traded) log("FILL", { market: m.id, side: order.side, token: buy ? m.base : m.quote, amount: buy ? q.base : q.quote, incoming: true, base: q.base, quote: q.quote, fee: q.fee, order: rest?.id ?? null, price: rest ? g : null, legs: q.levels + 2 + (rest ? 1 : 0) });
    }
    function collect(o: Ord) {
        payInterest(o);
        if (o.claimable <= 0n) return;
        add(spot, receives(o), o.claimable);
        log("CLAIM", { market: o.market, side: o.side, price: o.price, order: o.id, token: receives(o), amount: o.claimable, incoming: true });
        o.claimable = 0n;
    }
    /** The order is cancelled: its proceeds and what was left of it are the person's again. */
    function removeOrder(o: Ord) {
        const token = offers(o), back = o.remaining; // prettier-ignore
        orders = orders.filter((x) => x !== o);
        collect(o);
        lends.delete(o.id);
        if (back > 0n) {
            addToLevel(o.market, o.side, o.price, -back, o.kind === "LEND");
            add(spot, token, back);
            log("CANCEL", { market: o.market, side: o.side, price: o.price, order: o.id, token, amount: back, incoming: true, base: o.side === "SELL" ? back : null, quote: o.side === "SELL" ? null : back });
        }
    }
    /**
     * EXPIRATION IS THE CLIENT'S (plugin.schema, change 3): at the time the person chose the plugin sends the cancel, if it
     * holds the permission; without it the order is DUE and the view asks.
     * Called from `tick`, the page's one wake-up; nothing here runs on a timer of its own.
     */
    function expireDue(): boolean {
        let any = false, sent = false; // prettier-ignore
        for (const o of [...orders]) {
            if (o.expires === null || o.expires > now()) continue;
            // (an order that is lent leaves by notice: at its time the person is asked)
            if (!o.autoOn || !freeNow(o)) { if (!o.due) { o.due = true; any = true; } continue; } // prettier-ignore
            removeOrder(o);
            any = sent = true;
        }
        if (sent) block++;
        if (any) changed("BOOK", "BALANCES", "ORDERS", "HISTORY", "STAMP", "MARKETS");
        return any;
    }
    /** A STOP IS THE CLIENT'S TOO: checked when the pool changes; with the permission the one take is sent, without it the view asks. */
    function checkStops() {
        let any = false;
        for (const s of stops) {
            const m = markets.get(s.market);
            if (!m || s.state !== "ARMED" || !live || !stopReached({ base: m.X, quote: m.Y }, s.side, s.trigger)) continue;
            const refused = place({ market: s.market, mode: "SPOT", side: s.side, amount: s.amount, limit: s.worst_price, kind: "STANDARD", expires: null, auto: false }, s.at_least) || null;
            Object.assign(s, { state: refused ? "FAILED" : "DONE", tx: refused ? null : "tx" + nextTx++, refused });
            any = true;
        }
        if (any) { block++; changed(...ALL, "STOPS", "HISTORY", "STAMP"); } // prettier-ignore
    }

    /** Somebody else trades: the market moves a little, toward where it started more often than away. */
    function tick_once() {
        const ids = [...markets.keys()].filter((id) => M_(id).X > 0n);
        const m = M_(ids[Math.floor(rnd() * ids.length)]), P = poolPrice(m); // prettier-ignore
        const side: Side = rnd() < (P > m.spec.price ? 0.35 : 0.65) ? "BUY" : "SELL";
        const want = B(m.spec.size * (0.02 + rnd() * 0.3) * unit(m.base));
        const t = take({ base: m.X, quote: m.Y }, side === "BUY" ? m.asks : m.bids, side, want, ratioOf(P * (side === "BUY" ? 1.0015 : 0.9985), m), MAX_LEVELS, m.fee);
        if (t.base <= 0n) return;
        applyTake(m, side, t);
        slice(m);
        block++;
        others(...ALL, "HISTORY", "STAMP", "EXITS");
        checkStops();
    }
    let ticking: ReturnType<typeof setInterval> | null = null;
    if (options.tick) ticking = setInterval(tick_once, options.tick); // prettier-ignore

    const balanceRows = (asked: TokenId[] | null): Balance[] => {
        if (!user) return [];
        const inOrders = (id: TokenId) => orders.reduce((s, o) => s + (offers(o) === id ? o.remaining : 0n), 0n);
        const claimable = (id: TokenId) => orders.reduce((s, o) => s + (receives(o) === id ? o.claimable : 0n), 0n);
        // in the order the person got them (the mock's order): what is at the exchange first
        // stage 2: what the Margin accounts of every market hold and owe of the token
        const inMargin = (id: TokenId, what: "held" | "owed") => [...accts].reduce((s, [mk, a]) => { const k = leg(M_(mk), id); return s + (k && openOf(mk).margin ? a[what][k] : 0n); }, 0n); // prettier-ignore
        // and what pool exits have paid and the person has not claimed
        const toClaim = (id: TokenId) => [...markets.values()].reduce((s, m) => { const k = leg(m, id), x = k && exitOf(m); return s + (k && x ? x.claimable[k] : 0n); }, 0n); // prettier-ignore
        const order = [...spot.keys(), ...wallet.keys()];
        // (Not asked by name: the markets' tokens and any held at the exchange. What only the wallet has is the wallet's list.)
        const traded = (id: TokenId) => listedMarkets().some((m) => m.base === id || m.quote === id);
        const ids = asked ?? tokens.map((t) => t.id).filter((id) => get(spot, id) > 0n || inMargin(id, "held") > 0n || (get(wallet, id) > 0n && traded(id)) || inOrders(id) > 0n || claimable(id) > 0n).sort((a, b) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99));
        return ids.filter((id) => tokens.some((t) => t.id === id)).map((id) => ({
            token: tok(id), wallet: reads ? get(wallet, id) : null, spot: get(spot, id), in_orders: inOrders(id), claimable: claimable(id),
            margin: inMargin(id, "held"), borrowed: inMargin(id, "owed"), interest: orders.reduce((s, o) => s + (offers(o) === id ? (lends.get(o.id)?.interest ?? 0n) : 0n), 0n), exit_claimable: toClaim(id),
        })); // prettier-ignore
    };
    const publicOrder = (o: Ord): Order => ({ id: o.id, market: o.market, side: o.side, kind: o.kind, price: o.price, remaining: o.remaining, claimable: o.claimable, open: o.open, expires: o.expires, auto: o.expires === null ? "NONE" : o.due ? "DUE" : o.autoOn ? "ARMED" : "ASK" });
    /** A page of markets by id: at most 100, after the cursor (the id of the last of the page before). */
    const page = (all: M[], first: number, after: string | null): M[] => all.sort((a, b) => a.id - b.id).filter((m) => after === null || m.id > Number(after)).slice(0, Math.max(0, Math.min(first, 100)));
    const MOVED: Part[] = ["BALANCES", "POSITIONS"];
    /** What a picture of lending follows: the orders, the book and the pool, what is borrowed, what is open. */
    const LENT: Part[] = ["ORDERS", "BOOK", "POOL", "POSITIONS", "RATE", "OPEN", "SESSION"];
    /** The market's stage 2 side: what is open, its parameters, each token's borrowing, the reference price and its band. */
    function marginOf(id: MarketId): MarketMargin | null {
        const m = markets.get(id);
        if (!m) return null;
        const o = openOf(id), t = now(), speed = BigInt(PARAMS.speed_ppm); // prettier-ignore
        const debt = (k: "base" | "quote", reserve: bigint): Debt => {
            // all that is owed the pool of this token: everybody else's and the person's
            const borrowed = o.borrow ? m.lent[k] + (accts.get(id)?.owed[k] ?? 0n) : 0n, used = reserve > 0n ? Number((borrowed * PPM) / reserve) : 0; // prettier-ignore
            return {
                token: tok(k === "base" ? m.base : m.quote), borrowed, pool: reserve, utilisation_ppm: used, target_ppm: PARAMS.util_target_ppm, limit: (reserve * BigInt(PARAMS.debt_limit_ppm)) / PPM,
                rate_ppm: rateNow(m, k), next_step: t - (t % PARAMS.rate_period) + PARAMS.rate_period, climbing: used > PARAMS.util_target_ppm, earning_threshold: threshold(m, k === "base" ? "SELL" : "BUY"), earning_to: earningTo(m, k === "base" ? "SELL" : "BUY"),
                minimum_borrow: (reserve * MIN_DEBT_PPM + PPM - 1n) / PPM, minimum_lend: (reserve * MIN_LEND_PPM + PPM - 1n) / PPM,
            }; // prettier-ignore
        };
        return {
            id, open: { ...o }, params: { ...PARAMS, all: `min_debt_ppm ${MIN_DEBT_PPM}, min_lend_ppm ${MIN_LEND_PPM}` }, debt: [debt("base", m.X), debt("quote", m.Y)],
            // the pool does not trade further than `speed_ppm` either side of the reference price
            clock: { reference: { quote: m.Y, base: m.X }, band_low: o.margin ? { quote: m.Y * (PPM - speed), base: m.X * PPM } : null, band_high: o.margin ? { quote: m.Y * (PPM + speed), base: m.X * PPM } : null, time: t },
            leaving: o.exit_queue ? (m.queue.mine?.waiting ?? 0n) + m.queue.others : 0n, leaving_per_day: (m.T * BigInt(PARAMS.exit_rate_ppm)) / PPM,
        }; // prettier-ignore
    }

    /** The furthest lend level of a side that earns now. */
    function earningTo(m: M, side: Side): Price | null {
        const t = threshold(m, side), sell = side === "SELL"; // prettier-ignore
        let far: Price | null = null;
        for (const l of sell ? m.asks : m.bids) if (t && l.lendable > 0n && within(sell, gridRatio(l.price), t)) far = l.price;
        return far;
    }

    const deposit = (token: TokenId, amount: Quantity, target: "SPOT" | "MARGIN", market: MarketId | null) => send(delay, () => {
        // into the Margin account of a market: one transaction, checked as a move is
        if (target === "MARGIN") return move(market ?? 0, token, amount, "WALLET", "MARGIN", true) ?? undefined;
        if (amount <= 0n) return "zero amount";
        if (!tokens.some((t) => t.id === token)) return "no token";
        if (get(wallet, token) < amount) return "insufficient funds";
        add(wallet, token, -amount);
        add(spot, token, amount);
        log("DEPOSIT", { token, amount, incoming: true });
    }, ...MOVED); // prettier-ignore

    const hooks: Dummy = {
        asked,
        tick_once,
        advance(seconds) {
            skew += seconds;
        },
        elapse(seconds) {
            let any = false;
            for (let left = seconds; left > 0; left -= EXIT_GAP_CAP) {
                skew += Math.min(left, EXIT_GAP_CAP);
                any = clockAll() || any;
            }
            if (!any) return;
            block++;
            others(...SLICED, "STAMP");
        },
        stop() {
            if (ticking) clearInterval(ticking);
            for (const t of timers) clearTimeout(t);
            subs.clear();
        },

        // ---------------------------------------------- plugin.schema: queries
        markets: (first, after) => open<Market[]>(["MARKETS", "POOL", "BOOK", "TRADES"], () => page(listedMarkets(), first, after).map(view)),
        market: (id) => open<Market | null>(["MARKETS", "POOL", "BOOK", "TRADES"], () => (markets.has(id) ? view(M_(id)) : null)),
        side_pools_of: (market, first, after) => open<Market[]>(["MARKETS", "POOL"], () => (markets.has(market) ? page([...markets.values()].filter((m) => m.base === M_(market).share || m.quote === M_(market).share), first, after).map(view) : [])),
        book: (market) => open<Level[]>(["BOOK"], () => {
            const m = markets.get(market);
            return m ? [...m.bids.slice(0, 100), ...m.asks.slice(0, 100)].map((l) => ({ side: l.side, price: l.price, remaining: l.remaining })) : [];
        }), // prettier-ignore
        trades: (market, last, before) => open<Trade[]>(["TRADES"], () => (markets.get(market)?.trades ?? []).filter((t) => before === null || t.seq < before).slice(0, Math.min(last, 100))),
        candles: (market, interval, last, before) => open<Candle[]>(["CANDLES"], () => (markets.has(market) && INTERVALS.includes(interval) ? series(M_(market), interval).filter((c) => before === null || c.start < before).slice(0, Math.min(last, 500)).map((c) => ({ ...c })) : [])),
        pool_history: (market, interval, last, before) => open<PoolPoint[]>(["POOL", "TRADES"], () => (markets.has(market) && INTERVALS.includes(interval) ? poolRows(M_(market), interval).filter((r) => before === null || r.start < before).slice(0, Math.min(last, 500)).map((r) => ({ ...r })) : [])),
        rate_history: (market, token, interval, last, before) => open<RatePoint[]>(["RATE"], () => {
            const m = markets.get(market);
            if (!m || !openOf(market).borrow || (token !== m.base && token !== m.quote)) return [];
            const lendable = token === m.base ? m.X : m.Y;
            return rates(market, token, interval, Math.min(last, 500) + 1).filter((r) => before === null || r.time < before).slice(0, Math.min(last, 500)).map((r) => ({ start: r.time, token, rate_ppm: r.rate, borrowed: (lendable * BigInt(r.utilisation)) / 1_000_000n, lendable }));
        }), // prettier-ignore
        stamp: open<Stamp>(["STAMP"], () => ({ block, live })),
        orders: (market) => open<Order[]>(["ORDERS", "SESSION"], () => (user ? orders.filter((o) => market === null || o.market === market).map(publicOrder) : [])),
        stops: (market) => open<Stop[]>(["STOPS", "SESSION", "STAMP"], () => (user ? stops.filter((s) => market === null || s.market === market).map((s) => ({ ...s, watching: live && (s.state === "ARMED" || s.state === "ASK") })) : [])),
        auto_permission: open<boolean>([], () => true),
        balances: (asked) => open<Balance[]>(["BALANCES", "ORDERS", "SESSION"], () => balanceRows(asked)),
        // (The wallet's own list: a line a token it has for the person, one that holds nothing included, by the token's number.)
        wallet_tokens: open<Balance[] | null>(["BALANCES", "ORDERS", "SESSION"], () => (user && reads ? balanceRows([...wallet.keys()].sort((a, b) => a - b)) : null)),
        history(market, what, order, last, before) {
            if (before !== null) asked.history.push(`${market}:${before}:${last}`);
            if (show === "unread") return open<Entry[] | Unread>(["SESSION"], () => ({ unread: UNREAD_WORDS }));
            return open<Entry[]>(["HISTORY", "SESSION"], () =>
                user ? entries.filter((e) => (market === null || e.market === market) && (!what || what.includes(e.what)) && (order === null || e.order === order) && (before === null || e.seq < before)).slice(0, Math.min(last, 100)).map((e) => ({ ...e, final: e.time <= finalTime() })) : [],
            ); // prettier-ignore
        },
        has_permission: () => open<Permission>(["SESSION"], () => ({ read: !!user, deposit: false })),
        quote: (order, atLeast) => open<Quote>(["POOL", "BOOK", "BALANCES", "ORDERS"], () => plan(order, atLeast).q),
        pool_entry: (market, base, quote) => open<PoolEntry>(["POOL", "BALANCES"], () => {
            const m = markets.get(market), e = poolEntry(m ? poolOf_(m) : { base: 0n, quote: 0n, fee_base: 0n, fee_quote: 0n, shares: 0n }, base, quote, m?.fee ?? 0); // prettier-ignore
            const refused = !m ? "no market" : base <= 0n && quote <= 0n ? "zero amount" : user && (get(spot, m.base) < base || get(spot, m.quote) < quote) ? "insufficient funds" : e.shares <= 0n ? "too few shares" : null;
            return { ...e, refused };
        }), // prettier-ignore
        parse_price: (market, side, text) => open<ParsedPrice | null>(["MARKETS"], () => {
            const m = markets.get(market);
            if (!m) return null;
            const b = tok(m.base), q = tok(m.quote), limit = parsePrice(text, b.precision, q.precision, side), g = limit && restsAt(limit, side); // prettier-ignore
            if (!limit || !g) return null;
            const v = priceOf(g, m), d = priceDecimals(v); // prettier-ignore
            return { limit, rests_at: g, shown: v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: Math.max(d, q.precision) }) || fixed(v, d) };
        }), // prettier-ignore

        // ---------------------------------------------- plugin.schema: intents
        // (`show=nowallet`: the wallet has not let this app read yet. No wallet to ask here: what is asked is taken as allowed.)
        request_read: () => send(0, () => void (reads = true), "SESSION", "BALANCES"),
        deposit,
        withdraw: (token, amount) => send(delay, () => {
            if (amount <= 0n) return "zero amount";
            if (get(spot, token) < amount) return "insufficient funds";
            add(spot, token, -amount);
            add(wallet, token, amount);
            log("WITHDRAW", { token, amount, incoming: false });
        }, "BALANCES"), // prettier-ignore
        create_market: (base, quote, baseAmount, quoteAmount, fee) => send(delay, () => {
            if (base === quote) return "same token";
            if (!tokens.some((t) => t.id === base) || !tokens.some((t) => t.id === quote)) return "no token";
            if (fee > 100_000) return "bad fee";
            if (listedMarkets().some((m) => m.fee === fee && ((m.base === base && m.quote === quote) || (m.base === quote && m.quote === base)))) return "market exists";
            if (baseAmount < B(Math.max(2048, unit(base))) || quoteAmount < 2048n) return "pool too small";
            // What the exchange balance lacks is paid in from the wallet first (the person's own transfers; no wallet to ask here).
            const lacks = (id: TokenId, amount: bigint) => (amount > get(spot, id) ? amount - get(spot, id) : 0n);
            const paid: [TokenId, bigint][] = [[base, lacks(base, baseAmount)], [quote, lacks(quote, quoteAmount)]];
            if (paid.some(([id, amount]) => get(wallet, id) < amount)) return "insufficient funds";
            for (const [id, amount] of paid) {
                if (amount <= 0n) continue;
                add(wallet, id, -amount);
                add(spot, id, amount);
                log("DEPOSIT", { token: id, amount, incoming: true });
            }
            const id = Math.max(...markets.keys()) + 1, share = Math.max(...tokens.map((t) => t.id)) + 1; // prettier-ignore
            tokens.push({ id: share, name: null, precision: tok(base).precision, listable: true });
            const spec: Spec = { base, quote, price: N(quoteAmount) / unit(quote) / (N(baseAmount) / unit(base)), vol: 0.002, size: N(baseAmount) / unit(base) / 400 };
            SPEC[id] = spec;
            markets.set(id, newMarket(id, spec, fee, baseAmount, quoteAmount, share));
            add(spot, base, -baseAmount);
            add(spot, quote, -quoteAmount);
            add(spot, share, baseAmount);
            log("ENTER", { market: id, token: share, amount: baseAmount, incoming: true, base: baseAmount, quote: quoteAmount });
        }, ...ALL), // prettier-ignore
        place_limit: (order) => send(delay ? 900 : 0, () => place(order, null), ...ALL),
        take: (market, side, amount, worst, atLeast, mode) => send(delay, () => place({ market, mode: mode ?? "SPOT", side, amount, limit: worst, kind: "STANDARD", expires: null, auto: false }, atLeast), ...ALL),
        cancel: (id) => send(delay ? 600 : 0, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            // (7L: a lend order that backs what is borrowed leaves by notice)
            if (!freeNow(o)) return "notice needed";
            removeOrder(o);
        }, "MARKETS", "BOOK", "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        cancel_all: (market) => send(delay ? 600 : 0, () => {
            if (!markets.has(market)) return "no market";
            const mineHere = orders.filter((o) => o.market === market && freeNow(o)).slice(0, 32);
            if (!mineHere.length) return "nothing done";
            for (const o of mineHere) removeOrder(o);
        }, "MARKETS", "BOOK", "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        claim: (id) => send(delay, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            if (o.claimable + (lends.get(o.id)?.interest ?? 0n) <= 0n) return "nothing done";
            collect(o);
            if (o.remaining <= 0n) orders = orders.filter((x) => x !== o);
        }, "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        set_expiry: (id, time, auto) => send(0, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            if (time !== null && time <= now()) return "expired";
            Object.assign(o, { expires: time, autoOn: auto, due: false });
        }, "ORDERS"), // prettier-ignore
        place_stop: (stop) => send(0, () => {
            if (!markets.has(stop.market)) return "no market";
            if (stop.trigger.quote <= 0n || stop.trigger.base <= 0n || stop.worst_price.quote <= 0n || stop.worst_price.base <= 0n) return "bad price";
            if (stop.amount <= 0n) return "zero amount";
            stops = [{ id: "s" + nextOrder++, market: stop.market, side: stop.side, trigger: stop.trigger, amount: stop.amount, worst_price: stop.worst_price, at_least: stop.at_least, state: stop.auto ? "ARMED" : "ASK", made: now(), device: "this", here: true, watching: live, tx: null, refused: null }, ...stops];
        }, "STOPS"), // prettier-ignore
        cancel_stop: (id) => send(0, () => {
            const s = stops.find((s) => s.id === id);
            if (!s || (s.state !== "ARMED" && s.state !== "ASK")) return "no order";
            s.state = "CANCELLED";
        }, "STOPS"), // prettier-ignore
        tick: () => Promise.resolve([expireDue(), noticeDue()].some(Boolean)),
        enter_pool: (market, base, quote, atLeast) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (base <= 0n && quote <= 0n) return "zero amount";
            if (get(spot, m.base) < base || get(spot, m.quote) < quote) return "insufficient funds";
            // (the conversion's fee, and the entrant's part of the fees already kept, go BESIDE the reserves: the fee pot)
            const { entry: e, after } = enter(poolOf_(m), base, quote, m.fee);
            if (e.shares <= 0n || e.shares < atLeast) return "too few shares";
            add(spot, m.base, -(base - e.returned.base));
            add(spot, m.quote, -(quote - e.returned.quote));
            add(spot, m.share, e.shares);
            Object.assign(m, { X: after.base, Y: after.quote, FX: after.fee_base, FY: after.fee_quote, T: after.shares });
            if (e.sold.base > 0n) m.taken.base += e.fee;
            else m.taken.quote += e.fee;
            log("ENTER", { market, token: m.share, amount: e.shares, incoming: true, base: base - e.returned.base, quote: quote - e.returned.quote, fee: e.fee });
        }, "MARKETS", "POOL", "BALANCES"), // prettier-ignore
        exit_pool: (market, shares, atLeastBase, atLeastQuote) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (shares <= 0n || get(spot, m.share) < shares) return "insufficient shares";
            // stage 2: once the exit queue is open the shares join it and are paid over time (rule 18); "at least" is not read
            if (openOf(market).exit_queue) {
                const q = joinQueue(m);
                q.mine ??= { asked: 0n, waiting: 0n, paid: { base: 0n, quote: 0n }, claimable: { base: 0n, quote: 0n } };
                q.mine.asked += shares;
                q.mine.waiting += shares;
                add(spot, m.share, -shares);
                log("EXIT", { market, token: m.share, amount: shares, incoming: false });
                return;
            }
            const w = worth(m, shares);
            if (m.T - shares <= 0n) return "pool too small";
            if (w.base < atLeastBase || w.quote < atLeastQuote) return "too little";
            add(spot, m.share, -shares);
            const fx = (m.FX * shares) / m.T, fy = (m.FY * shares) / m.T; // prettier-ignore
            m.X -= w.base - fx;
            m.Y -= w.quote - fy;
            m.FX -= fx;
            m.FY -= fy;
            m.T -= shares;
            add(spot, m.base, w.base);
            add(spot, m.quote, w.quote);
            log("EXIT", { market, token: m.share, amount: shares, incoming: false, base: w.base, quote: w.quote });
        }, "MARKETS", "POOL", "BALANCES", "EXITS"), // prettier-ignore
        forget_history: () => Promise.resolve(true),
        // (stage 1's three names for the moves: the same moves)
        to_margin: (market, token, amount) => hooks.transfer(market, token, amount, "SPOT", "MARGIN"),
        to_spot: (market, token, amount) => hooks.transfer(market, token, amount, "MARGIN", "SPOT"),
        withdraw_margin: (market, token, amount) => hooks.transfer(market, token, amount, "MARGIN", "WALLET"),

        // ------------------------------------------------------- the page's own
        session: open<Session>(["SESSION"], () => ({ user })),
        settings: open<Settings>([], () => ({ scheme: options.scheme ?? "auto", default_expiry: null, tolerance: 5000 })),
        features: open<Features>([], () => ({ stage2 })),
        now,
        sign_in() {
            // Home signs somebody in; here, the sample person.
            if (user) return;
            user = "alice42";
            changed("SESSION", "BALANCES", "ORDERS", "HISTORY", "POSITIONS", "STOPS", "EXITS");
        },
        refresh() {
            // (whether the picture is live is the node's to say; a press reads it again, once)
            changed("STAMP", ...ALL, ...again());
        },

        // ------------------------------------------- stage 2 (plugin-2.schema)
        set_open(market, parts) {
            if (!markets.has(market)) return;
            opens.set(market, openSet(parts));
            seedDebt(M_(market));
            changed("OPEN", "MARKETS", "BALANCES", "ORDERS", "POSITIONS", "EXITS", "RATE", "BOOK");
        },
        outside_deposit(market, token, amount) {
            const m = markets.get(market), k = m ? leg(m, token) : null; // prettier-ignore
            if (!k || amount <= 0n) return;
            acct(market).uncounted[k] += amount;
            others("POSITIONS");
        },
        others_exit(market, shares) {
            const m = markets.get(market);
            if (!m || shares <= 0n || !openOf(market).exit_queue) return;
            joinQueue(m).others += shares;
            others("EXITS", "MARKETS", "POOL");
        },
        others_borrow(market, token, amount) {
            const m = markets.get(market), k = m ? leg(m, token) : null; // prettier-ignore
            if (!m || !k || amount <= 0n || !openOf(market).borrow) return;
            m.lent[k] += amount;
            others("MARKETS", "RATE", "POSITIONS");
        },
        market_margin: (id) => open<MarketMargin | null>(["OPEN", "MARKETS", "POOL", "RATE", "EXITS"], () => marginOf(id)),
        position: (market) => open<Position | null>(["OPEN", "POSITIONS", "BALANCES", "POOL", "SESSION"], () => positionOf(market)),
        positions: open<Position[]>(["OPEN", "POSITIONS", "BALANCES", "POOL", "SESSION"], () => [...accts.keys()].map(positionOf).filter((p): p is Position => !!p && p.borrowed_value > 0n).slice(0, 100)),
        margin_quote: (order, atLeast) => open<MarginQuote>(["OPEN", "POOL", "BOOK", "BALANCES", "POSITIONS"], () => marginPlan(order, atLeast)),
        move_preview: (market, token, from, to, amount) => open<MovePreview>(["OPEN", "BALANCES", "POSITIONS", "POOL", "SESSION"], () => {
            // (before an amount is typed: only what would refuse ANY amount is said; how much there is, is `max`)
            const no = from === "WALLET" ? "bad params" : move(market, token, amount ?? 1n, from, to, false);
            const m = markets.get(market), k = m ? leg(m, token) : null, to_ = to === "MARGIN"; // prettier-ignore
            // the account after the move, when it can be made
            const after = m && k && user && amount !== null && no === null && (to_ || from === "MARGIN") ? movedAcct(m, k, amount, to_) : null;
            const f = m && after ? figures(m, poolNow(m), after.held, after.owed) : null;
            const max = no === null || no === "insufficient funds" || no === "zero amount" || no === "over the margin limit" ? movable(market, token, from) : 0n;
            return { max, ratio_after_ppm: f?.ratio ?? null, line_after: f?.line ?? null, refused: amount === null && (no === "insufficient funds" || no === "over the margin limit") ? null : no };
        }), // prettier-ignore
        transfer: (market, token, amount, from, to) => send(delay, () => (from === "WALLET" ? "bad params" : move(market, token, amount, from, to, true)) ?? undefined, ...MOVED),
        refresh_margin: (market) => send(delay, () => {
            const m = markets.get(market), a = accts.get(market); // prettier-ignore
            if (!m) return "no market";
            if (!openOf(market).margin) return "margin not open";
            if (!a) return;
            // what was paid in from outside is counted: it is held now (what is owed of it paid back first)
            marginGets(m, m.base, a.uncounted.base);
            marginGets(m, m.quote, a.uncounted.quote);
            a.uncounted = { base: 0n, quote: 0n };
        }, ...MOVED), // prettier-ignore
        // ---- the exit queue (rule 18): a request waits and is paid over time; what was paid is claimed
        exit: (market) => open<Exit | null>(["EXITS", "OPEN", "SESSION"], () => { const m = markets.get(market); return m ? exitOf(m) : null; }), // prettier-ignore
        exits: open<Exit[]>(["EXITS", "OPEN", "SESSION"], () => [...markets.values()].map(exitOf).filter((x): x is Exit => !!x)),
        claim_exit: (market) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (!openOf(market).exit_queue) return "not open";
            const row = m.queue.mine;
            if (!row) return "no exit";
            // (the clock step comes first: what this very action's slice pays is claimed with it)
            const s = sliceOf(m);
            if (row.claimable.base + row.claimable.quote + (s ? s.got.base + s.got.quote : 0n) <= 0n) return "nothing to claim";
            slice(m, s);
            payExit(m, row);
        }, ...SLICED), // prettier-ignore
        cancel_exit: (market) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (!openOf(market).exit_queue) return "not open";
            const row = m.queue.mine;
            if (!row) return "no exit";
            slice(m);
            // what was paid is the person's; the shares still waiting go back to Spot
            const back = row.waiting;
            row.waiting = 0n;
            payExit(m, row);
            add(spot, m.share, back);
            if (back > 0n) log("EXIT", { market, token: m.share, amount: back, incoming: true });
        }, ...SLICED), // prettier-ignore
        // ---- borrowing: what is owed is paid back by selling collateral; a keeper's cover
        pay_back_quote: (market, amount, worst) => open<PayBackQuote>(["OPEN", "POOL", "BOOK", "BALANCES", "POSITIONS", "SESSION"], () => payBackPlan(market, amount, worst).q),
        pay_back: (market, amount, worst) => send(delay, () => {
            const { q, t, after, side } = payBackPlan(market, amount, worst), m = M_(market); // prettier-ignore
            if (q.refused || !t || !after) return q.refused ?? "nothing done";
            Object.assign(acct(market), after);
            applyTake(m, side, t);
            log("REPAY", { market, side, token: side === "SELL" ? m.quote : m.base, amount: q.repay, incoming: false, base: q.base, quote: q.quote, fee: q.fee, avg: q.avg });
        }, ...ALL), // prettier-ignore
        // (nobody else's position is in this picture, and the person's own is covered by the clock step that finds it outside)
        cover: (market) => send(delay, () => (!markets.has(market) ? "no market" : !openOf(market).borrow ? "not open" : "nothing to cover")),
        // ---- lending: lend orders, the earning threshold, notice
        depth: (market, span) => open<Depth>(LENT, () => depthOf(market, span)),
        lending: (market) => open<LendOrder[]>(LENT, () => (user ? orders.filter((o) => isLend(o) && (market === null || o.market === market)).slice(0, MAX_ORDERS).map(lendRow) : [])),
        lend_preview: (market, side, limit, amount, order) => open<LendPreview>(LENT, () => lendPlan(market, side, limit, amount, order).pv),
        move_lending_order: (id, limit, amount) => send(delay, () => {
            const o = orders.find((x) => x.id === id);
            if (!o) return "no order";
            const p = lendPlan(o.market, o.side, limit, amount, id);
            if (p.pv.refused || !p.g) return p.pv.refused ?? "bad price";
            if (!p.pv.free) return "notice needed";
            moveLend(o, p.g, p.offered);
        }, ...ALL), // prettier-ignore
        give_notice: (id, then) => send(delay, () => {
            const o = orders.find((x) => x.id === id);
            if (!o) return "no order";
            if (!isLend(o)) return "not lendable";
            if (lendOf(o).notice_ends !== null) return "notice given";
            if (freeNow(o)) return "not needed";
            Object.assign(lendOf(o), { notice_ends: now() + PARAMS.notice_secs, plan: { ...then }, due: false });
        }, "ORDERS"), // prettier-ignore
        set_notice_plan: (id, then) => send(0, () => {
            const o = orders.find((x) => x.id === id), l = o && lends.get(o.id); // prettier-ignore
            if (!o) return "no order";
            if (!l || l.notice_ends === null) return "no notice";
            Object.assign(l, { plan: then ? { ...then } : null, due: false });
        }, "ORDERS"), // prettier-ignore
    };
    return hooks;
}
