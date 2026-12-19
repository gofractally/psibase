// SAMPLE DATA. This module stands where the psi client plugin will: the page
// reads through the functions under "What the page reads" and acts through the
// ones under "What the page asks for". Nothing here reaches a chain; every
// figure is made up, from a fixed seed, and a reload starts over.
//
// Amounts are whole numbers of a token's smallest unit. A bond is one psi at
// its maturity and is counted as psi is: 4 places.

import { PERIOD, TERMS, bondName, closingAt, monthFraction, nextClosing, termDays } from "./moon.js";

export const UNIT = 10000;
/** psi, and btc: the bridge's token, issued by the account btc. */
export const TOKENS = {
    psi: { name: "psi", issuer: "psi", unit: UNIT, places: 4 },
    btc: { name: "btc", issuer: "btc", unit: 100000000, places: 8 },
};
/** Bonds sold at each full moon for each term (sample figure). */
export const FOR_SALE = 1000000 * UNIT;
export const DAY = 86400;
/** The budget, in psi a day (the owner's figures): the producers, the bitcoin miners and the btc pool each get this much. */
export const RATE = 70000 * UNIT;
/** And the faucet for new users, paid for wasm mining, gets this much a day. */
export const FAUCET = 7000 * UNIT;
/**
 * What the budget pays. The first three are its lines: an address
 * {trustee, beneficiary, escrow} and a rate. The last is the psi sold for
 * btc in the day's pool, which the budget shows beside them.
 */
const LINES = [
    { key: "producers", name: "Producers", account: "producers", address: ["producers", "producers", 0], rate: RATE },
    { key: "minebtc", name: "Bitcoin miners", account: "minebtc", address: ["minebtc", "minebtc", 0], rate: RATE },
    { key: "minewasm", name: "New users' faucet", account: "minewasm", address: ["minewasm", "minewasm", 0], rate: FAUCET },
    { key: "btcpool", name: "Sold for btc", account: null, address: null, rate: RATE },
];
const YEAR_DAYS = 365.2425;
/** Sample yields a year the made-up history moves around, by term. */
const BASE_YIELD = { 1: 0.04, 3: 0.046, 6: 0.052, 12: 0.06, 24: 0.068, 60: 0.076, 120: 0.082 };
/** Sample supply: 1,000,000,000 issued at the boot, some paid in as fuel, some retired. */
const BOOT = 1000000000 * UNIT;
const FUEL = 42000000 * UNIT;
const RETIRED = 13000000 * UNIT;
/** Sample: the liquidity other accounts hold in the psi/btc market (the root of btc times psi). */
const OTHERS = 80000;

// A small seeded generator, so that the sample is the same on every load.
const seeded = (seed) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const rand = seeded(2026);

/** The yield a year of a bond bought at `price` psi. */
export const yieldOf = (price, term) => (price > 0 ? Math.pow(1 / price, YEAR_DAYS / termDays(term)) - 1 : null);
const priceOf = (yearly, term) => Math.pow(1 + yearly, -termDays(term) / YEAR_DAYS);

const realNow = () => Date.now() / 1000;
const NEXT_AT_LOAD = nextClosing(realNow());
/** The made-up history starts 24 closings before the next one. */
const FIRST = NEXT_AT_LOAD - 24;
const dayOf = (t) => Math.floor(t / DAY);

const state = {
    offset: 0, // the mock's clock runs this many seconds ahead of the real one
    account: null, // who is signed in, as the page was told (setAccount); null: nobody
    accepted: false, // has the account accepted psi (the foot of the terms page)
    held: { psi: 25000 * UNIT, btc: 5000000 }, // the account's own: 25,000 psi and 0.05 btc
    closings: [], // every term's every closing, oldest first
    outstanding: new Map(), // closing number of the maturity -> bonds not yet redeemed, all holders
    holdings: new Map(), // closing number of the maturity -> the account's bonds
    reserves: 0, // psi paid in auctions and not yet paid out again
    issued: { budget: 0, redeem: 0, market: 0 }, // psi newly issued: for the budget, to redeem bonds, and beside btc in the market
    redeemed: 0, // bonds redeemed so far, all holders
    open: null, // the closing that is collecting payments: { index, markets: Map(term -> pool) }
    level: 1.18, // the made-up history's general level of yields, which drifts
    spot: 0.0000094, // the price of one psi in btc on the exchange (sample), which drifts by the day
    budget: { last: 0, paid: { producers: 0, minebtc: 0, minewasm: 0, btcpool: 0 }, fromReserves: 0, minted: 0, pokes: [] },
    moons: new Map(), // closing number -> what went out and came in during the month that ends at it
    btc: { days: [], today: null, received: 0 }, // the daily btc pool: every day closed, and today's
    market: { shares: 0, matched: 0 }, // the psi/btc market on ex: psi's own liquidity in it, and the psi it issued beside the btc
    mining: { days: [], factor: 1 }, // the proofs of work of each day closed, and how today is going
};

const add = (map, key, amount) => map.set(key, (map.get(key) || 0) + amount);
const now = () => realNow() + state.offset;
const moonRow = (index) => {
    if (!state.moons.has(index)) state.moons.set(index, { index, budget: 0, fromReserves: 0, minted: 0, proceeds: 0, redeemed: 0, mintedRedeem: 0, matched: 0 });
    return state.moons.get(index);
};

/** Pays `amount` of redemptions: from reserves, and newly issued for the rest. */
const payOut = (amount, index) => {
    const fromReserves = Math.min(state.reserves, amount);
    state.reserves -= fromReserves;
    state.issued.redeem += amount - fromReserves;
    state.redeemed += amount;
    const row = moonRow(index);
    row.redeemed += amount;
    row.mintedRedeem += amount - fromReserves;
};

/**
 * The budget: pays every part what has built up to `at`, out of the reserves
 * first and newly issued for the rest. `index` is the moon it is counted in.
 */
const pay = (at, index, keep) => {
    const seconds = at - state.budget.last;
    if (seconds <= 0) return null;
    const each = LINES.map((l) => Math.floor((l.rate * seconds) / DAY));
    const total = each.reduce((a, b) => a + b, 0);
    const fromReserves = Math.min(state.reserves, total);
    const minted = total - fromReserves;
    state.reserves -= fromReserves;
    state.issued.budget += minted;
    LINES.forEach((l, i) => (state.budget.paid[l.key] += each[i]));
    state.budget.fromReserves += fromReserves;
    state.budget.minted += minted;
    state.budget.last = at;
    const row = moonRow(index);
    row.budget += total;
    row.fromReserves += fromReserves;
    row.minted += minted;
    const record = { at, seconds, total, fromReserves, minted };
    if (keep) {
        state.budget.pokes.push(record);
        if (state.budget.pokes.length > 12) state.budget.pokes.shift();
    }
    return record;
};

/** What the others have pooled by the end of a month, made up around the base yields. */
const expectedFinal = (term) => {
    const price = priceOf(BASE_YIELD[term] * state.level * (0.94 + rand() * 0.12), term);
    return { pooled: Math.round((FOR_SALE / UNIT) * price * UNIT), bidders: 30 + Math.floor(rand() * 170) };
};

/**
 * Closes one term's pool: its bonds are divided by what each paid. A pool
 * never holds more than one psi a bond (payments stop there), and what it
 * holds goes to the reserves.
 */
const settle = (index, term, pooled, bidders) => {
    const sold = pooled > 0 ? FOR_SALE : 0;
    const price = sold ? pooled / sold : 0;
    const matures = index + term;
    state.closings.push({ index, term, closed: closingAt(index), matures: closingAt(matures), maturesIndex: matures, token: bondName(closingAt(matures)), sold, pooled, price, yearly: sold ? yieldOf(price, term) : null, bidders });
    state.reserves += pooled;
    moonRow(index).proceeds += pooled;
    if (sold) add(state.outstanding, matures, sold);
    return { price };
};

/** At a closing, most holders of the bonds that mature then redeem them (sample: 85%). */
const othersRedeem = (index) => {
    const due = (state.outstanding.get(index) || 0) - (state.holdings.get(index) || 0);
    if (due <= 0) return;
    const paid = Math.round(due * 0.85);
    state.outstanding.set(index, state.outstanding.get(index) - paid);
    payOut(paid, index);
};

const drift = () => (state.level += (1 - state.level) * 0.12 + (rand() - 0.5) * 0.07);

const openPools = (index, progress) => {
    const markets = new Map();
    for (const term of TERMS) {
        const final = expectedFinal(term);
        // Sample: most of a pool is there early, and the last of it comes in near the closing.
        const share = 0.98 + 0.02 * progress;
        markets.set(term, { term, final, others: Math.round(final.pooled * share), bidders: Math.max(1, Math.round(final.bidders * share)), mine: 0 });
    }
    state.open = { index, markets };
};

// ---- the days: the btc pool and the miners' proofs
/** What a day's btc pool ends at: about the exchange's price for the 70,000 psi it sells. */
const sampleBtcDay = () => {
    state.spot *= 1 + (rand() - 0.495) * 0.03;
    return { btc: Math.round((RATE / UNIT) * state.spot * (0.93 + rand() * 0.14) * TOKENS.btc.unit), bidders: 20 + Math.floor(rand() * 60) };
};
const btcPrice = (btc) => btc / TOKENS.btc.unit / (RATE / UNIT);
/** One day's pool as it closed: `others` btc from everyone else, `mine` from the account. */
const btcRow = (day, final, others, mine) => {
    const pooled = others + mine;
    return { day, closed: (day + 1) * DAY, sold: RATE, btc: pooled, price: btcPrice(pooled), spot: state.spot, matched: 0, bidders: final.bidders + (mine > 0 ? 1 : 0), mine, minePsi: mine > 0 ? Math.floor((mine / pooled) * RATE) : 0 };
};
/** The psi that stands beside `btc` at the market's price `spot`: as much as leaves that price where it is. */
const beside = (btc, spot) => Math.round((btc / TOKENS.btc.unit / spot) * UNIT);
/**
 * A day's btc goes into the psi/btc market on ex, with newly issued psi beside
 * it at the market's own price, so the price does not move. psi is issued the
 * market's shares for both. `index` is the moon it is counted in.
 */
const pair = (row, index) => {
    row.matched = beside(row.btc, row.spot);
    state.issued.market += row.matched;
    state.market.matched += row.matched;
    state.market.shares += Math.sqrt((row.btc / TOKENS.btc.unit) * (row.matched / UNIT));
    moonRow(index).matched += row.matched;
};
const openBtcDay = (day, fraction) => {
    const final = sampleBtcDay();
    // Sample: a pool fills through its day.
    state.btc.today = { day, final, others: Math.round(final.btc * (0.1 + 0.9 * fraction)), bidders: Math.max(1, Math.round(final.bidders * (0.2 + 0.8 * fraction))), mine: 0 };
    state.mining.factor = 0.94 + rand() * 0.12;
};
/** The day ends: its btc pool's psi is divided, and the miners' day is counted. */
const endDay = () => {
    const d = state.btc.today;
    const row = btcRow(d.day, d.final, Math.max(d.others, d.final.btc), d.mine);
    pair(row, state.open.index);
    state.btc.days.push(row);
    state.btc.received += row.btc;
    state.held.psi += row.minePsi;
    state.mining.days.push({ day: d.day, proofs: Math.round(1440 * state.mining.factor), accounts: 14 + Math.floor(rand() * 30) });
    openBtcDay(d.day + 1, 0);
    return row;
};

// ---- the made-up past: 24 closings, with the account taking part in a few
const MINE = [
    { ago: 13, term: 12, paid: 3000 * UNIT }, // matured at the last full moon: redeemable now
    { ago: 5, term: 24, paid: 4000 * UNIT },
    { ago: 2, term: 3, paid: 1500 * UNIT },
    { ago: 1, term: 1, paid: 2500 * UNIT }, // matures at the coming full moon
];
// The budget starts at the first closing.
state.budget.last = closingAt(FIRST);
for (let index = FIRST; index < NEXT_AT_LOAD; index++) {
    drift();
    if (index > FIRST) pay(closingAt(index), index, false);
    for (const term of TERMS) {
        const final = expectedFinal(term);
        const { price } = settle(index, term, final.pooled, final.bidders);
        const mine = MINE.find((m) => NEXT_AT_LOAD - m.ago === index && m.term === term);
        if (mine) add(state.holdings, index + term, Math.floor(mine.paid / price));
    }
    othersRedeem(index);
}
openPools(NEXT_AT_LOAD, monthFraction(realNow()));
// This month so far: the producers poked every few hours, the last time 2 hours 14 minutes ago.
{
    const last = Math.floor(realNow()) - 8040;
    for (let t = closingAt(NEXT_AT_LOAD - 1) + Math.floor((2 + rand() * 9) * 3600); t < last; t += Math.floor((2 + rand() * 9) * 3600)) pay(t, NEXT_AT_LOAD, true);
    pay(last, NEXT_AT_LOAD, true);
}
// Every day since the first closing: a btc pool. The last fortnight: the miners' days.
{
    const today = dayOf(realNow());
    for (let day = dayOf(closingAt(FIRST)); day < today; day++) {
        const final = sampleBtcDay();
        const row = btcRow(day, final, final.btc, 0);
        pair(row, nextClosing((day + 1) * DAY));
        state.btc.days.push(row);
        state.btc.received += row.btc;
        if (day >= today - 14) state.mining.days.push({ day, proofs: Math.round(1440 * (0.93 + rand() * 0.14)), accounts: 14 + Math.floor(rand() * 30) });
    }
    openBtcDay(today, (realNow() - today * DAY) / DAY);
}

// ---- telling the page that something changed
const listeners = new Set();
export const subscribe = (fn) => (listeners.add(fn), () => listeners.delete(fn));
const changed = () => listeners.forEach((fn) => fn());
const refuse = (words) => ({ ok: false, words });
const done = (words) => (changed(), { ok: true, words });
const psiWords = (atoms) => (atoms / UNIT).toLocaleString("en-US", { maximumFractionDigits: 4 });

// =================================================================== What the page reads

export const clock = () => {
    const t = now();
    return { now: t, moon: state.open.index - FIRST + 1, closes: closingAt(state.open.index), opened: closingAt(state.open.index - 1), fraction: monthFraction(t), period: PERIOD, ahead: state.offset };
};

/** Who is signed in and what they hold. psi is held only once it is accepted. */
export const user = () => ({ account: state.account, accepted: state.accepted, psi: state.accepted ? state.held.psi : null, btc: state.held.btc });

/** Who is signed in, as the network's page library says. The sample holdings are shown as theirs. */
export const setAccount = (name) => {
    if (name === state.account) return;
    state.account = name;
    changed();
};

/** What this term closed at the full moon before: { price, yearly } or null. */
const lastClosing = (term) => {
    const c = state.closings.findLast((x) => x.term === term && x.sold > 0);
    return c ? { price: c.price, yearly: c.yearly } : null;
};

const marketView = (m) => {
    const pooled = m.others + m.mine;
    const price = pooled > 0 ? pooled / FOR_SALE : null;
    const matures = closingAt(state.open.index + m.term);
    // A pool takes no more than one psi a bond: `room` is what it can still take.
    const room = Math.max(0, FOR_SALE - pooled);
    return {
        term: m.term,
        matures,
        token: bondName(matures),
        forSale: FOR_SALE,
        pooled,
        room,
        full: room === 0,
        bidders: m.bidders + (m.mine > 0 ? 1 : 0),
        price,
        yearly: price === null ? null : yieldOf(price, m.term),
        last: lastClosing(m.term),
        mine: m.mine,
        // What the account would be issued if the pool closed as it stands.
        mineBonds: m.mine > 0 ? Math.floor((m.mine / pooled) * FOR_SALE) : 0,
    };
};
/** The seven pools that are collecting psi for the coming full moon. */
export const markets = () => TERMS.map((term) => marketView(state.open.markets.get(term)));

/** What a payment of `amount` more would come to if the pool closed right after it. */
export const quote = (term, amount) => {
    const m = state.open.markets.get(term);
    return marketView({ ...m, mine: m.mine + Math.max(0, amount) });
};

/** The account's bonds, soonest maturity first. */
export const holdings = () => {
    const t = now();
    return [...state.holdings.entries()]
        .filter(([, amount]) => amount > 0)
        .sort((a, b) => a[0] - b[0])
        .map(([index, amount]) => ({ token: bondName(closingAt(index)), matures: closingAt(index), maturesIndex: index, amount, redeemable: closingAt(index) <= t }));
};

/** Every closing of one term, oldest first. */
export const closings = (term) => state.closings.filter((c) => c.term === term).map((c) => ({ ...c, moon: c.index - FIRST + 1 }));
/** The seven terms' results at one closing (default: the last), for the curve. */
export const curve = (back = 0) => {
    const index = state.open.index - 1 - back;
    return state.closings.filter((c) => c.index === index).map((c) => ({ ...c, moon: c.index - FIRST + 1 }));
};

// ---- the daily btc pool
const btcView = (d) => {
    const pooled = d.others + d.mine;
    const last = state.btc.days[state.btc.days.length - 1];
    return {
        day: d.day,
        closes: (d.day + 1) * DAY,
        sold: RATE,
        pooled,
        bidders: d.bidders + (d.mine > 0 ? 1 : 0),
        price: pooled > 0 ? btcPrice(pooled) : null, // btc for one psi, if the day ended now
        spot: state.spot, // the exchange's price of one psi, in btc (sample)
        mine: d.mine,
        minePsi: d.mine > 0 ? Math.floor((d.mine / pooled) * RATE) : 0,
        // The psi that would be issued beside the pool's btc, into the market, if the day ended now.
        beside: beside(pooled, state.spot),
        last: last ? { price: last.price, btc: last.btc, matched: last.matched } : null,
        received: state.btc.received,
    };
};
/** Today's btc pool: 70,000 psi for whoever pays btc into it before the day ends (UTC). */
export const btcPool = () => btcView(state.btc.today);
/** What a payment of `amount` more btc would come to if the day ended right after it. */
export const btcQuote = (amount) => btcView({ ...state.btc.today, mine: state.btc.today.mine + Math.max(0, amount) });
/** The last `count` days' pools, oldest first. */
export const btcDays = (count) => state.btc.days.slice(-count);

// ---- the psi/btc market
/**
 * The psi/btc market on the exchange, and psi's own part of it. Every day's
 * btc went into it with newly issued psi beside it; what psi's shares stand
 * for moves with the market's price, as any liquidity does.
 */
export const market = () => {
    const root = Math.sqrt(state.spot);
    const all = state.market.shares + OTHERS;
    const stand = (liquidity) => ({ btc: Math.round(liquidity * root * TOKENS.btc.unit), psi: Math.round((liquidity / root) * UNIT) });
    return {
        account: "ex",
        pair: "psi / btc",
        price: state.spot, // btc for one psi
        all: stand(all), // everything in the market
        share: state.market.shares / all, // psi's part of the market's shares
        mine: stand(state.market.shares), // what psi's shares stand for at today's price
        put: { btc: state.btc.received, psi: state.market.matched, days: state.btc.days.length }, // what psi has put in, over all days
    };
};

// ---- the miners
/** How the bitcoin miners' day is going, and the last days. The work asked of a proof is set every hour. */
export const mining = () => {
    const t = now();
    const day = dayOf(t);
    const proofs = Math.round(((t - day * DAY) / 60) * state.mining.factor);
    const hour = Math.floor(t / 3600);
    const got = 50 + ((hour * 7919) % 23); // sample: the proofs of the hour before
    return {
        account: "minebtc",
        pot: RATE,
        closes: (day + 1) * DAY,
        proofs,
        each: proofs > 0 ? Math.floor(RATE / proofs) : null,
        hour: { got, wanted: 60, change: got / 60 - 1, at: hour * 3600, next: (hour + 1) * 3600 },
        days: state.mining.days
            .slice(-7)
            .reverse()
            .map((d) => ({ ...d, closed: (d.day + 1) * DAY, each: Math.floor(RATE / d.proofs) })),
    };
};

// ---- the faucet
/** The faucet's psi is divided every seven minutes; a share is asked every 15 seconds. */
const WINDOW = 420;
const SHARE_EVERY = 15;
/** How the faucet's window is going (wasm mining, for new users), and the windows before. */
export const faucet = () => {
    const t = now();
    const index = Math.floor(t / WINDOW);
    const sample = (i) => 22 + ((i * 7919) % 13); // sample: the shares of a window, about 28
    const pot = Math.floor((FAUCET * WINDOW) / DAY);
    const shares = Math.floor(((t - index * WINDOW) / WINDOW) * sample(index));
    return {
        account: "minewasm",
        window: WINDOW,
        pot,
        every: SHARE_EVERY,
        wanted: WINDOW / SHARE_EVERY,
        closes: (index + 1) * WINDOW,
        shares,
        each: shares > 0 ? Math.floor(pot / shares) : null,
        last: [1, 2, 3, 4, 5, 6].map((k) => ({ closed: (index - k + 1) * WINDOW, shares: sample(index - k), each: Math.floor(pot / sample(index - k)) })),
    };
};

// ---- the budget
export const budget = () => {
    const t = now();
    const waiting = Math.max(0, Math.floor(t) - state.budget.last);
    const lines = LINES.map((l) => ({ ...l, built: Math.floor((l.rate * waiting) / DAY), paid: state.budget.paid[l.key] }));
    const built = lines.reduce((sum, l) => sum + l.built, 0);
    const fromReserves = Math.min(state.reserves, built);
    return {
        rate: LINES.reduce((sum, l) => sum + l.rate, 0),
        lines,
        last: state.budget.last,
        waiting,
        built,
        // What a poke now would pay, and out of what.
        next: { fromReserves, minted: built - fromReserves },
        paid: lines.reduce((sum, l) => sum + l.paid, 0),
        fromReserves: state.budget.fromReserves,
        minted: state.budget.minted,
        since: closingAt(FIRST),
        pokes: [...state.budget.pokes].reverse(),
        moons: [...state.moons.values()].sort((a, b) => a.index - b.index).map((m) => ({ ...m, moon: m.index - FIRST + 1, closes: closingAt(m.index), open: m.index === state.open.index })),
    };
};

export const reserves = () => {
    const t = now();
    const schedule = [];
    let owed = 0;
    let overdue = 0;
    for (const [index, amount] of [...state.outstanding.entries()].sort((a, b) => a[0] - b[0])) {
        if (amount <= 0) continue;
        owed += amount;
        if (closingAt(index) <= t) overdue += amount;
        else schedule.push({ index, moon: index - FIRST + 1, matures: closingAt(index), token: bondName(closingAt(index)), owed: amount });
    }
    return { held: state.reserves, owed, overdue, issued: state.issued.redeem, redeemed: state.redeemed, schedule };
};

/**
 * Every psi issued or promised, by where it is. The reserves are psi's own
 * and are in no part: what is locked in bonds is what the bonds will pay.
 */
export const supply = () => {
    let pools = 0;
    for (const m of state.open.markets.values()) pools += m.others + m.mine;
    let owed = 0;
    for (const amount of state.outstanding.values()) owed += Math.max(0, amount);
    const since = state.issued.budget + state.issued.redeem + state.issued.market;
    const issued = BOOT + since;
    const inMarket = market().mine.psi;
    const parts = [
        { key: "liquid", name: "Liquid", short: "Liquid", note: "held by accounts, free to send", value: issued - RETIRED - FUEL - state.reserves - pools - inMarket },
        { key: "bonds", name: "Locked in bonds", short: "In bonds", note: "what the bonds not yet redeemed will pay, and the psi in this moon's pools", value: owed + pools },
        { key: "fuel", name: "Locked in fuel", short: "In fuel", note: "paid in as fuel, held by the billing service", value: FUEL },
        { key: "market", name: "In the psi/btc market", short: "In market", note: "the psi that psi's own shares of the market stand for today", value: inMarket },
        { key: "retired", name: "Retired", short: "Retired", note: "destroyed for good", value: RETIRED },
    ];
    return { whole: parts.reduce((sum, p) => sum + p.value, 0), issued, boot: BOOT, since, sinceBudget: state.issued.budget, sinceRedeem: state.issued.redeem, sinceMarket: state.issued.market, existing: issued - RETIRED, reserves: state.reserves, owed, pools, parts };
};

/** The psi token as its terms page states it. PROPOSED text: on a chain today
 *  the issuer has no contract and all psi was minted at the boot. */
export const terms = () => ({
    token: { name: "psi", number: 1, issuer: "psi", precision: 4 },
    rights: [
        { held: true, words: "The issuer's contract issues new psi, for three things only: to redeem a matured bond, one psi for one bond, and to pay the budget at its stated rates, each only where its reserves do not cover it; and to stand beside the btc it puts into the psi/btc market, as much as leaves that market's price where it was." },
        { held: false, words: "The issuer gave up taking funds: it can never take this token from any address." },
        { held: false, words: "The issuer gave up freezing: it can never freeze an address of this token." },
        { held: false, words: "The issuer gave up cancelling: it can never cancel this token." },
        { held: false, words: "The issuer has no say over who may hold it, for good: anyone may accept this token." },
        { held: false, words: "The issuer cannot see what you hold." },
    ],
    text: [
        "Its issuer, for good, is the account psi. Every full moon psi sells bonds that mature 1, 3, 6, 12, 24, 60 and 120 moons later: each term's fixed number of bonds is divided among those who paid psi into its pool, by what each paid. A bond is a token of its own, named for the day it matures, and can be sent like any other.",
        "The psi paid for bonds is kept by psi as reserves. From the day a bond matures, whoever holds it can send it to psi and is paid one psi for it.",
        "psi pays a budget: 70,000 psi a day to the producers of the network, 70,000 psi a day to the miners of bitcoin who prove their work here, 7,000 psi a day as a faucet for new users who mine with the network's own wasm algorithm, divided every seven minutes, and 70,000 psi a day sold for btc in a pool that closes every day. Redemptions and the budget are paid out of the reserves and, where the reserves do not cover them, in newly issued psi.",
        "The btc paid into a day's pool goes into the psi/btc market on the exchange, and psi issues as much new psi beside it as the market's price asks, so that the price does not move. psi keeps the market's shares for both. There is no most that can ever exist: new psi is issued for these purposes and for no other.",
        "The issuer cannot take psi from any address, freeze an address, or cancel the token, and cannot see what you hold. The settings listed above say the same, and they are what the network enforces: this text describes them and adds no promise of its own.",
    ],
    bondText: [
        "A bond is psi's promise of one psi on or after the day in the bond's name, to whoever holds the bond then. It pays nothing before that day and nothing more after it; it does not expire.",
        "Bonds are sold only at the full moon's closing, and only for what was paid into a pool before it. A payment into a pool cannot be taken back: it buys bonds at that closing, at whatever price the pool comes to.",
        "A pool takes no more than one psi for each bond it sells. At that it is full, and a bond costs one psi.",
        "Paying into a pool accepts the bond that pool sells, under these terms.",
    ],
});

// =================================================================== What the page asks for

/** Accepts psi: the one button at the foot of the terms page. */
export const accept = () => {
    if (!state.account) return refuse("Sign in first.");
    if (state.accepted) return refuse("psi is accepted already.");
    state.accepted = true;
    return done("You accepted psi.");
};

/** Pays `amount` of psi into the pool of the term of `term` moons. It cannot be taken back. */
export const bid = (term, amount) => {
    if (!state.account) return refuse("Sign in first.");
    if (!state.accepted) return refuse("Accept psi first, at the foot of its terms.");
    if (!Number.isInteger(amount) || amount <= 0) return refuse("Give an amount of psi.");
    if (amount > state.held.psi) return refuse("That is more psi than you hold.");
    const m = state.open.markets.get(term);
    if (m.others + m.mine + amount > FOR_SALE) return refuse("This pool has no room for that much: it takes no more than one psi a bond.");
    state.held.psi -= amount;
    m.mine += amount;
    return done("Paid into the pool. It stays there until the closing.");
};

/** Pays `amount` of btc into today's pool. It cannot be taken back. */
export const bidBtc = (amount) => {
    if (!state.account) return refuse("Sign in first.");
    if (!state.accepted) return refuse("Accept psi first, at the foot of its terms: the pool pays in psi.");
    if (!Number.isInteger(amount) || amount <= 0) return refuse("Give an amount of btc.");
    if (amount > state.held.btc) return refuse("That is more btc than you hold.");
    state.held.btc -= amount;
    state.btc.today.mine += amount;
    return done("Paid into today's pool. It stays there until the day ends.");
};

/** Sends matured bonds to psi and is paid one psi for each. */
export const redeem = (maturesIndex) => {
    const amount = state.holdings.get(maturesIndex) || 0;
    if (!amount) return refuse("You hold none of this bond.");
    if (closingAt(maturesIndex) > now()) return refuse("This bond has not matured yet.");
    state.holdings.delete(maturesIndex);
    state.outstanding.set(maturesIndex, (state.outstanding.get(maturesIndex) || 0) - amount);
    payOut(amount, state.open.index);
    state.held.psi += amount;
    return done("Redeemed.");
};

// =================================================================== Mock controls (not part of the app)

const closeMoon = () => {
    const { index, markets } = state.open;
    pay(closingAt(index), index, true);
    for (const m of markets.values()) {
        // The others' last payments come in; a pool stops at one psi a bond.
        const others = Math.min(Math.max(m.others, m.final.pooled), FOR_SALE - m.mine);
        const pooled = others + m.mine;
        settle(index, m.term, pooled, m.final.bidders + (m.mine > 0 ? 1 : 0));
        if (m.mine > 0) add(state.holdings, index + m.term, Math.floor((m.mine / pooled) * FOR_SALE));
    }
    othersRedeem(index);
    drift();
    openPools(index + 1, 0.001);
};
/** Moves the mock's clock to `target`, with all that happens on the way; then the producers poke. */
const advance = (target) => {
    const passed = { days: 0, moons: 0, psi: 0 };
    for (;;) {
        const day = (state.btc.today.day + 1) * DAY;
        const moon = closingAt(state.open.index);
        if (Math.min(day, moon) > target) break;
        if (day <= moon) ((passed.psi += endDay().minePsi), passed.days++);
        else (closeMoon(), passed.moons++);
    }
    pay(target, state.open.index, true);
    state.offset = target - realNow();
    return passed;
};
/**
 * The producers claim: their contract pokes the budget, and every part is paid
 * what has built up since the last poke. Nobody else has to be asked.
 */
export const producersClaim = () => {
    const paid = pay(Math.floor(now()), state.open.index, true);
    if (!paid || paid.total === 0) return refuse("Nothing has built up since the producers' last poke.");
    return done(`The producers poked the budget. ${psiWords(paid.total)} psi was paid: ${psiWords(paid.fromReserves)} out of the reserves, ${psiWords(paid.minted)} newly issued.`);
};
const dayWords = (passed) => (passed.psi > 0 ? ` The btc pool paid you ${psiWords(passed.psi)} psi.` : "");

/** Moves the mock's clock to just after the coming full moon and closes its pools. */
export const skipToFullMoon = () => {
    const passed = advance(closingAt(state.open.index) + 3600);
    return done(`The full moon has passed: the auctions closed, and ${passed.days} days' btc pools on the way.${dayWords(passed)}`);
};

/** Moves the mock's clock to just after the end of the day (UTC): the btc pool closes and the miners' day is divided. */
export const skipToDayEnd = () => {
    const passed = advance((state.btc.today.day + 1) * DAY + 60);
    return done(`The day has ended: its btc pool closed and the miners' day was divided.${passed.moons ? " A full moon passed too: the auctions closed." : ""}${dayWords(passed)}`);
};

/** Puts psi into the reserves from nowhere, to show reserves that are more than is owed. */
export const addToReserves = (amount) => {
    state.reserves += amount;
    changed();
};
