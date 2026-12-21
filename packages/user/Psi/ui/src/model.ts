// What the page holds, and the few rules it has of its own. Pure: no
// document, no plugin, no clock but the one it is told.
//
// THE PAGE KEEPS NO FIGURE OF ITS OWN. Every amount, price and time it shows
// is the plugin's answer. What is here is what only a view can know: what
// time it is by its own clock, so which question it means now (`askAgain`,
// `dueAgain`), which of a row's two presses the clock allows (`bidState`),
// and what a person is typing, so which payment it asks the plugin about
// (`quoteOf`).
import type { BtcQuoteData } from "./generated/btcQuote.pql";
import type { DaysData } from "./generated/days.pql";
import type { DueData } from "./generated/due.pql";
import type { MaturingData } from "./generated/maturing.pql";
import type { MineData } from "./generated/mine.pql";
import type { PoolsData } from "./generated/pools.pql";
import type { PublicData } from "./generated/public.pql";
import type { QuoteData } from "./generated/quote.pql";
import type { SupplyData } from "./generated/supply.pql";
import { lengthOf } from "./format";
import { type Answer, WAITING } from "./live";

export type Config = NonNullable<PublicData["config"]>;
export type Totals = PublicData["totals"];
export type Open = NonNullable<PublicData["open"]>;
export type Pool = Open["pools"][number];
export type Today = NonNullable<Open["today"]>;
export type Line = PublicData["lines"][number];
export type Mine = NonNullable<MineData["me"]>;
export type Bid = Mine["bids"][number];
export type BtcBid = Mine["btcBids"][number];
export type HeldBond = NonNullable<Mine["bonds"]>[number];
export type Day = NonNullable<DaysData["days"]>[number];
export type PastPool = NonNullable<PoolsData["pools"]>[number];
export type Supply = NonNullable<SupplyData["supply"]>;
export type Maturing = NonNullable<MaturingData["maturing"]>;
export type Due = Maturing["closings"][number];

export type Model = {
    /** The page's clock, in seconds since 1970. */
    now: number;
    /** The time the public query is open for; 0: it was not opened yet. */
    askedAt: number;
    /** The time the lines' dues are asked for; 0: not yet. */
    dueAt: number;
    /** Who is signed in at this app; "": nobody. */
    user: string;
    pub: Answer<PublicData>;
    due: Answer<DueData>;
    mine: Answer<MineData>;
    days: Answer<DaysData>;
    pools: Answer<PoolsData>;
    /** What the amount being typed would buy in the bond pool whose panel is open; waiting while none is, or no amount. */
    quote: Answer<QuoteData>;
    /** The same of the btc pool. */
    btcQuote: Answer<BtcQuoteData>;
    /** Where every psi is; waiting while the Supply section is not shown. */
    supply: Answer<SupplyData>;
    /** What falls due and when; waiting while the Supply section is not shown. */
    falling: Answer<MaturingData>;
};

export const start = (now: number): Model => ({ now, askedAt: 0, dueAt: 0, user: "", pub: WAITING, due: WAITING, mine: WAITING, days: WAITING, pools: WAITING, quote: WAITING, btcQuote: WAITING, supply: WAITING, falling: WAITING });

/** How often what the lines are due is asked about anew, in seconds, while the chain's events arrive. */
export const DUE_EVERY = 15;

/**
 * The time to ask the public query about, when the one it is open for no
 * longer says what is open: the first time, when the closing it named is
 * over, when the day it named is over. Undefined: what is open still stands
 * (or its answer is on its way). The plugin reads nothing because time
 * passes; the page says the time it means.
 */
export const askAgain = (m: Model): number | undefined => {
    if (m.askedAt === 0) return m.now;
    const open = m.pub.data?.open;
    if (!open) return undefined;
    const closes = Number(open.closesAt);
    const ends = open.today ? Number(open.today.endsAt) : undefined;
    // (Asked about a time past it already: the answer is on its way.)
    const closed = m.now > closes && m.askedAt <= closes;
    const dayOver = ends !== undefined && m.now >= ends && m.askedAt < ends;
    return closed || dayOver ? m.now : undefined;
};

/**
 * The time to ask what the lines are due at: the first time, and every
 * DUE_EVERY seconds while the chain's events arrive (the plugin then answers
 * from what it holds). While they do not, a question opened anew would be a
 * read of the node because time passed: the figure stays as of when it was
 * asked.
 */
export const dueAgain = (m: Model): number | undefined => {
    if (m.dueAt === 0) return m.now;
    const lines = m.pub.data?.lines ?? [];
    return m.due.followed && lines.length > 0 && m.now >= m.dueAt + DUE_EVERY ? m.now : undefined;
};

/**
 * The payment the page asks the plugin about: the amount typed into the
 * panel that is open, of the pool it is for, at the time the public query is
 * open for (so both are of the same closing and the same day). Undefined:
 * no panel is open on an amount.
 */
export type Asked = { pool: number | "btc"; amount: bigint; at: number };
export const quoteOf = (m: Model, paying: number | "btc" | null, typed: bigint | null): Asked | undefined => (paying === null || typed === null || m.askedAt === 0 ? undefined : { pool: paying, amount: typed, at: m.askedAt });
/** The same payment into the same pool, whatever time it is asked about. */
export const samePayment = (a: Asked | undefined, b: Asked | undefined): boolean => a !== undefined && b !== undefined && a.pool === b.pool && a.amount === b.amount;
export const sameAsked = (a: Asked | undefined, b: Asked | undefined): boolean => (a === undefined || b === undefined ? a === b : samePayment(a, b) && a.at === b.at);

/** The days the btc chart shows: the 30 that end with the day that is open. */
export const daysShown = (open: Open): { from: number; to: number } => ({ from: Math.max(0, open.day - 29), to: open.day });

/** The closings History shows: the 12 before the one that is open; undefined: there was none yet. */
export const closingsShown = (open: Open): { from: number; to: number } | undefined => (open.closing > 0 ? { from: Math.max(0, open.closing - 12), to: open.closing - 1 } : undefined);

/**
 * One term's price at each of the closings `from` to `to`, in psi (`one` of
 * the smallest unit is a psi): null where its pool took no payment. A line of
 * History's chart, as the plugin's prices stand.
 */
export const priceLine = (pools: PastPool[], term: number, range: { from: number; to: number }, one: number): (number | null)[] => {
    const out: (number | null)[] = [];
    for (let closing = range.from; closing <= range.to; closing++) {
        const pool = pools.find((p) => p.closing === closing && p.term === term);
        out.push(pool ? Number(pool.price) / one : null);
    }
    return out;
};

/** The term History's chart is about: the one picked, and until one is, the shortest that sold at one of these closings. */
export const termShown = (pools: PastPool[], terms: number[], picked: number | null): number => (picked !== null && terms.includes(picked) ? picked : (terms.find((t) => pools.some((p) => p.term === t)) ?? terms[0]));

/** What a payment into a pool can be taken as, by the clock: nothing yet, its bonds, or psi. */
export type BidState = "open" | "closed" | "matured";
export const bidState = (bid: Pick<Bid, "closesAt" | "maturesAt">, now: number): BidState => (now <= Number(bid.closesAt) ? "open" : now >= Number(bid.maturesAt) ? "matured" : "closed");

/** The mean length of the moon's month, in seconds: what a moon is on a network that keeps the real calendar. */
export const MOON = 2551443;
/**
 * WHAT IS SAID OF A CALENDAR THAT IS NOT THE MOON'S (a chain started with one of its own, which cannot wait a month:
 * a closing every few minutes): the short sentence beside the badge "Test calendar", and what its "i" adds. Nothing
 * on a network that closes at each full moon.
 */
export const testCalendar = (config: Pick<Config, "period" | "day">): { words: string; more: string } | undefined =>
    config.period === MOON
        ? undefined
        : {
              words: `a closing every ${lengthOf(config.period)}, not at the full moon`,
              more: `A real network closes its bond pools at each full moon. This one was started with a calendar of its own, for testing.${config.day === 86400 ? "" : ` A day here is ${lengthOf(config.day)}.`}`,
          };
/** A full moon: 2026-12-24 01:28 UTC, the closing the real calendar counts from. */
export const FULL_MOON = 1798075680;
/**
 * THE MOON AS IT IS IN THE SKY at `now`: 0 at a full moon, 0.5 at a new one,
 * up to 1 at the next full one. Of the clock alone, so it says the same
 * however often the page is opened, and moves as the real moon does. On a
 * network that keeps the real calendar a closing is at 0: the moon is full.
 * (Not of the network's own period: where a "moon" is ten minutes, as on a
 * test network, a picture drawn from it would run through every phase in
 * those ten minutes.)
 */
export const moonPhase = (now: number): number => {
    const turns = (now - FULL_MOON) / MOON;
    return turns - Math.floor(turns);
};

/** The reserves as a share of what is owed on bonds, in tenths of a percent; undefined: nothing is owed. */
export const cover = (totals: Totals): number | undefined => (totals.owed > 0n ? Number((totals.reserves * 1000n) / totals.owed) : undefined);

/**
 * The parts of the ring, in the order they are drawn and listed: the plugin's
 * three figures that make its `whole`. `key` is the part's class in psi.css.
 */
export const supplyParts = (s: Supply): { key: "liquid" | "bonds" | "retired"; name: string; value: bigint }[] => [
    { key: "liquid", name: "Liquid", value: s.liquid },
    { key: "bonds", name: "In bonds", value: s.bonds },
    { key: "retired", name: "Retired", value: s.retired },
];

/**
 * The closings the chart of what falls due spans, one column each: from the
 * first after the time asked about to the last at which bonds mature, with
 * the plugin's figure where some do. None: no bond is still to mature.
 */
export const dueSpan = (f: Maturing): { closing: number; due: Due | undefined }[] => {
    const last = f.closings[f.closings.length - 1];
    if (!last) return [];
    const by = new Map(f.closings.map((due) => [due.maturity, due]));
    const out = [];
    for (let closing = Math.min(f.from, f.closings[0].maturity); closing <= last.maturity; closing++) out.push({ closing, due: by.get(closing) });
    return out;
};

/** How many of the closings at which bonds fall due the table lists before it is asked for all. */
export const DUE_SHOWN = 12;

/** What a person asks of psi here: one method of the plugin each. */
export type Ask =
    | { do: "bid"; term: number; amount: bigint }
    | { do: "bid_btc"; amount: bigint }
    | { do: "claim"; closing: number; term: number }
    | { do: "redeem"; closing: number; term: number }
    | { do: "redeem_bonds"; maturity: number; amount: bigint }
    | { do: "claim_day"; day: number }
    | { do: "pay_line"; id: number }
    | { do: "take_out"; token: number; amount: bigint }
    | { do: "accept" };

/** What the page says once the chain has taken it. */
export const DONE: Record<Ask["do"], string> = {
    bid: "Paid in.",
    bid_btc: "Paid in.",
    claim: "The bonds are yours, as tokens held at psi.",
    // (What psi pays goes to the person's own balance where their Wallet lets it, or where they said yes when the
    // Wallet asked; otherwise it is held at psi. The plugin's answer does not say which: the sentence is true of both.)
    redeem: "Redeemed. The psi is in your balance, or held at psi if you said no.",
    redeem_bonds: "Redeemed. The psi is in your balance, or held at psi if you said no.",
    claim_day: "The day's psi is yours: in your balance, or held at psi if you said no.",
    pay_line: "The line was paid what it was due.",
    take_out: "Moved to your balance.",
    accept: "psi is accepted.",
};

export const NOT_FOLLOWED = "Not updating by itself right now. It refreshes when you open this page or do something.";
export const NOT_STARTED = "psi has not been started on this network.";
export const SIGN_IN = "Sign in to pay in and to see what is yours.";
/** The plugin's word for a field that is said to a signed-in person only. */
export const NOT_SIGNED_IN = "not-signed-in";
export const SIGN_IN_SUPPLY = "Sign in to see where every psi is.";
export const SIGN_IN_ACCEPT = "Sign in to accept psi.";
