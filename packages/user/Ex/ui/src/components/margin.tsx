// MARGIN: the order form of a market's margin account, the Positions tab, and their sheets (close, move, stop and
// take profit), shown where `features.margin` is on and the market's margin is open.
//
// EVERY FIGURE DRAWN HERE IS THE PLUGIN'S (hooks.ts PART 3: `Position`, `Owes`, `MarginQuote`, `MoveQuote`, `Refusal`):
// what is owed and its interest, the collateral, the forced-cover price, what an order or a move would do, why one
// would be refused. NOTHING OF IT IS WORKED OUT HERE, and a figure the plugin does not know (null) is never a zero.
// TWO PLACES OF THE FORM HAVE LINES THAT ALWAYS STAND, each one line of text of one height, a line with nothing to
// say saying a dim dash:
//  - THE HEAD: Borrowed, the balance (both tokens of the market, a line each; a token the account has none of says
//    0), Margin level and Liq. price. A loan opened or paid back, and a token that arrives in the account or leaves
//    it, change what the lines say and move nothing under the head. (In a short phone window the head is 44 px: with a
//    loan its line of the margin level and the liq. price, and its own press that opens the rest (`HeadPress`); with
//    nothing owed the balance alone, which is all such a head has to say, and nothing to press (`balanceLines`).)
//  - THE LINES OF WHAT THE ORDER DOES (`#mlines`): their places are those of the kind of order (Limit or Market), not
//    of its figures. Figures that come, change or go move nothing: the button stands where it stood.
// Elsewhere (a position's row, the sheets) a figure the plugin does not say is not drawn.
// WHAT THE FORM SAYS OF THE ORDER IS OF ONE READING OF THE PLUGIN'S, the one in hand (`reading`): the lines, the worst
// price, the button, and what a press sends. While the market moves and the next reading is asked for, the one in
// hand stands; of an order typed anew the button is off until its reading has come.
// Each figure is as of the newest event heard (a press lands a block later, the interest of the seconds between
// charged first): what an order, a cancel or a move would leave owed or repay is written with "≈".
// Borrowing is never a button: a buy borrows the quote token it lacks, a sell the base token; a trade the other way
// repays first. No leverage picker, no Borrow, no Lend.
//
// A TOKEN IS SHOWN ONE WAY, the page's (components/token.tsx): `Tok` wherever one is drawn, by the short name it has
// in this market, and `Pair` for the market; in a sentence (the button's reason, a notice) the same short name in
// words (`tokenLabel`). Nothing here names a token another way, and no handle is written here: the strip writes it.
//
// WHAT A MARGIN TRADER KNOWS AND WATCHES (the owner, 2026-12-20), and where it stands: what I owe (Borrowed), what I
// have as collateral (Collateral), what I am paying now (the loan's rate of interest beside it, an APR), where
// some of the collateral would be sold for the loan (Liq. price; in a position's row also where a day's interest moves it to), and that under 1.25x
// nothing leaves the account but a market sell (the buttons that are off, with their reason).
// A LOAN'S COST IS SAID AS A RATE, never as money a day (the owner, 2026-12-21): "interest 3.68% APR", the plugin's
// `rate_ppm`, and every rate of the page by that one word.
// THE ONE DIFFERENCE FROM OTHER EXCHANGES, shown by figures alone: a limit order's loan is taken WHEN IT IS POSTED
// ("Borrows now"), and interest runs while it waits.
//
// WHAT THE PLUGIN HAS NO ANSWER FOR is drawn only where its flag is on (hooks.ts `Features`; the mock-up): the Stop
// tab and stops of a position. (The margin level as a figure, Max and a position's profit or loss have flags too:
// the plugin answers them, and they are on on a network.)
import { Fragment, type ReactNode, createContext, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import type { Balance, Level, MarginMarket, Market, MarketId, Mode, MoveTo, Order, OrderInput, OrderKind, Owes, Pair as Two, Position, Price, Profit, Quantity, Ratio, Receipt, Side, Stop, StopKind, Time, TokenId, TokenInfo } from "../hooks";
import { unreadSaid } from "../lib/failure";
import { about, amount as exact, atMost, clean, fieldText, parseAmount, pct, share, shortStamp, stamp, totalOf, totalText, typedStamp, units } from "../lib/num";
import { baseFloor, quoteFloor } from "../lib/price";
import { readRows, unreadOf } from "../lib/rows";
import { useKept, useLive, useNarrow, useShort } from "../lib/use";
import { type Asked, CHECKING, NOT_AVAILABLE, type Pending, type Refused, WHILE_THIS_DEVICE, expiryWords, namedIn, noBalances, prices, refusalSays, stopWords, tokenLabel, usePage, words } from "../view";
import { Allow, Answer, type Answered, Mark, calmly, useUnread } from "./answer";
import { Figure } from "./figure";
import { EXPIRIES, FeeLines, FoldPress, FoldSet, PriceLabel, dateTyped, expiryTime, outsideSays, useFoldInRow, useGridPrice, useHeldLines, useKeptBox, useMarketTotal, useShown } from "./form";
import { Of, Pair, Tok } from "./token";

import "../margin.css";

/** The sheets of the margin account of one market. */
/** The two places outside a margin account that funds come from and go to: the person's wallet, and the exchange balance (Spot). */
export type Outside = "WALLET" | "SPOT";
/** `move`: the Transfer dialog of a margin account, into the account (`in`) or out of it; `place`, `token`: the other place and the token it opens with (absent: the dialog's own choice). */
export type MarginSheet = { kind: "close"; market: MarketId } | { kind: "stops"; market: MarketId } | { kind: "move"; market: MarketId; dir: "in" | "out"; place?: Outside; token?: TokenId };

type OrderType = "limit" | "market" | "stop";
const MAX_ORDERS = 256;
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const key = (v: unknown) => JSON.stringify(v, (_k, x) => (typeof x === "bigint" ? x.toString() + "n" : x));
const NOTHING: Two = { base: 0n, quote: 0n };

// ------------------------------------------------------------ words, figures
/** A margin level for reading, never rounded up: 1.249 is not 1.25. */
/** A margin level for reading (millionths: 1,600,000 is 1.60x). The plugin's largest figure stands for itself and anything over. */
const LEVEL_MOST = 4_294_967_295;
const times = (ppm: number) => (ppm >= LEVEL_MOST ? "over 4,294x" : (Math.floor(ppm / 1e4 + 1e-6) / 100).toFixed(2) + "x");
const STOP_SET: Record<StopKind, string> = { STOP: "Stop loss set", TAKE_PROFIT: "Take profit set" };
/** A stop loss is on the losing side of the price, a take profit on the winning side. */
const stopKind = (side: Side, trigger: number, mark: number): StopKind => ((side === "SELL") === trigger < mark ? "STOP" : "TAKE_PROFIT");
const tokenOf = (m: Market, id: TokenId | null): TokenInfo => (id === m.base.id ? m.base : m.quote);
/**
 * An amount of one of the market's two tokens, for reading: four digits that say something, to the nearest. FOR WHAT
 * IS OWED, BORROWED, REPAID OR INTEREST, and for nothing a person holds (`holds`).
 */
const read = (q: Quantity, t: TokenInfo, min = 0) => about(units(q, t.precision), t.precision, min);
/**
 * An amount of THE COLLATERAL of a loan of `owed` in `m` (the market's other token), for reading: what the exchange's
 * own refusal at a press is said with where it names such an amount (`view.ts`, `said`).
 */
const collateralSays = (m: Market, owed: TokenId, markets: Market[]) => (v: Quantity) => {
    const t = owed === m.base.id ? m.quote : m.base;
    return `${read(v, t)} ${tokenLabel(t, markets, m)}`;
};
/**
 * WHAT A PERSON HOLDS IS WRITTEN AS BALANCES WRITES IT, TO THE LAST UNIT (the owner, 2026-12-23): the margin balance
 * in the form's head, a position's collateral, a long's size (which is that collateral). The same figure then reads
 * the same in every place it stands, and a person who types what he reads types no more than he has.
 */
const holds = (q: Quantity, t: TokenInfo) => exact(q, t.precision);
/** THE MOST OF AN ORDER, as "Max" writes it (the form's own, and what a refusal offers): `read`'s digits, cut and never rounded up, so that the figure typed as it reads is not refused for being more than the most. */
const upTo = (q: Quantity, t: TokenInfo) => atMost(q, t.precision);

/**
 * HOW THE LOAN STANDS, as the plugin says it: "under" where the collateral does not carry it (`holds` false), "near"
 * where the plugin says the price is near the forced-cover price, else "ok"; "none": nothing is owed.
 */
type Standing = "none" | "ok" | "under" | "near";
const standingOf = (o: Pick<Owes, "holds" | "near"> | null | undefined): Standing => (!o ? "none" : o.near ? "near" : o.holds ? "ok" : "under");
/**
 * THE MARGIN LEVEL as a small bar. WHAT IT DRAWS: empty at 1.00x and full at 2.00x and over (`LEVEL_FROM`,
 * `LEVEL_FULL`); the coloured part is how far the level is above 1.00x; the line stands at what the market needs for a
 * loan to be opened or collateral to be taken out (`needed`: the plugin's figure of the market, 1.25x; 0: not said).
 * The left end is where a cover is forced: the service's cover test is the level's own with 1.00 in the 1.25's place.
 * EACH PART SAYS WHAT IT IS when a pointer rests on it, with the person's own figure (`levelWords`: the fill and the
 * figure, the line, the two ends). `bar` false: the figure alone. `after`: the level an order or a move would leave.
 * Drawn only where the level is a figure.
 */
const LEVEL_FROM = 1_000_000, LEVEL_FULL = 2_000_000; // prettier-ignore
const levelAt = (ppm: number) => Math.max(0, Math.min(100, (ppm - LEVEL_FROM) / ((LEVEL_FULL - LEVEL_FROM) / 100)));
/** What each part of the bar is: two parts, a figure and its words, and how a tip joins them. The tips and the guide's labels are these, and no others. */
type Said2 = readonly [string, string, string?];
const levelWords = (ppm: number, needed: number, after = false): Record<"fill" | "line" | "from" | "full", Said2> => ({
    fill: [after ? "Level after" : "Your level now", times(ppm)],
    line: [times(needed), "needed to borrow or withdraw"],
    from: [times(LEVEL_FROM), "forced cover"],
    full: [times(LEVEL_FULL), "or more", " "],
});
const tip = ([first, second, joined = ": "]: Said2) => first + joined + second;
export function LevelBar({ ppm, needed, standing: st, id, bar, after }: { ppm: number; needed: number; standing: Standing; id?: string; bar?: boolean; after?: boolean }) {
    const says = levelWords(ppm, needed, after);
    return (
        <span className={"lvl " + st} id={id} data-standing={st}>
            {bar !== false && (
                <span className="lb" aria-hidden="true">
                    <i style={{ width: levelAt(ppm) + "%" }} title={tip(says.fill)} />
                    <u style={{ left: levelAt(needed) + "%" }} title={needed > 0 ? tip(says.line) : undefined} />
                    <span data-end="from" title={tip(says.from)} /><span data-end="full" title={tip(says.full)} />
                </span>
            )}
            <b title={tip(says.fill)}>{times(ppm)}</b>
        </span>
    ); // prettier-ignore
}
/**
 * THE MARGIN LEVEL ROW IS A BUTTON (a small sign beside its name says so): pressed, or Enter or Space on it, it opens
 * the guide to its own bar, which is the one way to read the bar where nothing hovers (a finger). One guide at a time:
 * it is the page's top sheet while it is open, and closed it leaves the keys where they were, on its row. `opens`:
 * open as the page is drawn (the mock's `?guide=level`).
 */
function LevelRow({ className, ppm, needed, st, at, px, opens, children }: { className: string; ppm: number; needed: number; st: Standing; at: Two | null; px: ReturnType<typeof prices>; opens?: boolean; children: ReactNode }) {
    const [open, setOpen] = useState(!!opens), row = useRef<HTMLButtonElement>(null), was = useRef(open); // prettier-ignore
    // (once the sheet is gone, and not before: a row behind an open sheet takes no keys)
    useEffect(() => {
        if (was.current && !open) row.current?.focus();
        was.current = open;
    }, [open]);
    return (
        <>
            <button type="button" ref={row} className={"lvrow " + className} data-level aria-haspopup="dialog" aria-expanded={open} title="How to read this" onClick={() => setOpen(true)}>{children}</button>
            {open && <LevelGuide ppm={ppm} needed={needed} st={st} at={at} px={px} close={() => setOpen(false)} />}
        </>
    ); // prettier-ignore
}
/** The sign of a row that can be pressed for its guide: drawn, not written (the row's words are its name and its figure). */
const GuideSign = () => <i className="q" aria-hidden="true" />;
/**
 * HOW TO READ THE BAR: the same bar, larger, each part labelled where it stands (the forced cover at the left end, the
 * line within the bar, the full bar at the right end), with the person's own figures: the level now, the market's
 * figure, and the forced-cover price as the page says it (`at`; null: no price brings a cover, and none is said).
 * It closes by its own close, by Escape and by a press outside it. Nothing is asked for it: every figure is the row's.
 */
function LevelGuide({ ppm, needed, st, at, px, close }: { ppm: number; needed: number; st: Standing; at: Two | null; px: ReturnType<typeof prices>; close: () => void }) {
    const ref = useRef<HTMLDialogElement>(null);
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
    }, []);
    const says = levelWords(ppm, needed), line = levelAt(needed); // prettier-ignore
    return (
        <dialog id="lguide" ref={ref} aria-labelledby="lg-title" onClose={close} onCancel={close} onClick={(e) => { if (e.target === e.currentTarget) close(); }}>
            <div className="lgin">
                <header><h3 id="lg-title">How to read this</h3><button type="button" className="lgx" id="lg-close" aria-label="Close" onClick={close}>×</button></header>
                <div className={"lgbar lvl " + st} data-standing={st}>
                    {needed > 0 && <span className="lgline" data-part="line" style={{ left: line + "%", transform: `translateX(-${line}%)` }}><b>{says.line[0]}</b> {says.line[1]}</span>}
                    <span className="lb" aria-hidden="true"><i style={{ width: levelAt(ppm) + "%" }} /><u style={{ left: line + "%" }} /></span>
                    <span className="lgends"><span data-part="from"><b>{says.from[0]}</b> {says.from[1]}</span><span data-part="full"><b>{says.full[0]}</b> {says.full[1]}</span></span>
                </div>
                <ul className="lgkey">
                    <li data-part="fill"><i className={"sw " + (st === "ok" ? "ok" : "warn")} /><span>{says.fill[0]}: <b>{says.fill[1]}</b></span></li>
                    <li data-part="under"><i className="sw warn" /><span>Under the line: nothing can be taken out and no new loan is given. Only an order that pays the loan down is taken.</span></li>
                </ul>
                <p data-part="cover">Forced cover is checked at a slowed average price: in a fast move it can come a little before or after the bar shows.{at && <> Liq. price <b>≈ {px.text(px.ratio(at))}</b></>}</p>
                <p data-part="counts">The level counts what buying the whole loan back would cost (the fee, the forced-cover charge, a safety margin and the price that purchase would move), so it is lower than collateral divided by the loan.</p>
            </div>
        </dialog>
    ); // prettier-ignore
}
/**
 * WHY AN ORDER THAT WAITS CAN READ LESS SAFE THAN ONE THAT TRADES: what a pointer resting on the form's "Margin level
 * after" is told where part of the order rests (the exchange counts the margin account alone: a loan is made when the
 * order is posted, and what the order holds until it trades is out of the account).
 */
const WAITS_TIP = "While the order waits, what is set aside for it does not count as collateral.";
/** WHAT THE PROFIT FIGURE COUNTS: what a pointer resting on it is told, and its guide's first line. */
const PROFIT_COUNTS = "Interest so far counted in, the closing fee left out";
/**
 * WHAT THE LOAN HAS WON OR LOST, the plugin's figure (`Owes.profit`: quote atoms, a loss where it says so, and the
 * share in millionths; null: nothing of the loan has traded yet, and a dash stands). The page writes it and works
 * nothing out: a shape and a sign beside the colour, the amount, and the share to the nearest hundredth of a percent
 * (`share`, lib/num.ts: a share that rounds to nothing has no sign and is dim, in no colour of a gain or a loss). IT
 * IS A BUTTON, as the margin level's
 * row is (a small sign beside its name says so): a pointer resting on it is told what the figure counts, and pressed,
 * or Enter or Space on it, it opens its guide. Closed, the guide leaves the keys where they were, on the figure.
 */
function ProfitFigure({ pl, owes, m, px, price }: { pl: Profit | null; owes: Owes; m: Market; px: ReturnType<typeof prices>; price: number }) {
    const [open, setOpen] = useState(false), at = useRef<HTMLButtonElement>(null), was = useRef(open); // prettier-ignore
    useEffect(() => {
        if (was.current && !open) at.current?.focus();
        was.current = open;
    }, [open]);
    const sign = pl?.loss ? "−" : "+", of = pl && share(pl.ppm, pl.loss); // prettier-ignore
    return (
        <>
            <button type="button" ref={at} className="ppl" data-profit aria-haspopup="dialog" aria-expanded={open} title={PROFIT_COUNTS} onClick={() => setOpen(true)}>
                <small>Profit / loss<GuideSign /></small>
                <b data-pl className={!pl ? "" : pl.loss ? "down" : "up"}>{!pl || !of ? "—" : <>{pl.loss ? "▼ " : "▲ "}{sign}{about(units(pl.amount, m.quote.precision), m.quote.precision, 2)} <Tok t={m.quote} m={m} /> <i className={of.nothing ? "dim" : undefined}>{of.says}</i></>}</b>
            </button>
            {open && <ProfitGuide pl={pl} owes={owes} m={m} px={px} price={price} close={() => setOpen(false)} />}
        </>
    ); // prettier-ignore
}
/**
 * HOW TO READ THE PROFIT FIGURE: the price it is taken at (the pool's, now) and the interest so far, the plugin's
 * figures; then, in words, what is counted and what is not, that it is of the loan alone, and that what still waits
 * in an order is left out. Where the plugin says no figure: that nothing of the loan has traded yet. It closes by its
 * own close, by Escape and by a press outside it. Nothing is asked for it: every figure is the row's.
 */
function ProfitGuide({ pl, owes, m, px, price, close }: { pl: Profit | null; owes: Owes; m: Market; px: ReturnType<typeof prices>; price: number; close: () => void }) {
    const ref = useRef<HTMLDialogElement>(null), t = tokenOf(m, owes.token); // prettier-ignore
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
    }, []);
    return (
        <dialog id="pguide" ref={ref} aria-labelledby="pg-title" onClose={close} onCancel={close} onClick={(e) => { if (e.target === e.currentTarget) close(); }}>
            <div className="lgin">
                <header><h3 id="pg-title">Profit / loss</h3><button type="button" className="lgx" id="pg-close" aria-label="Close" onClick={close}>×</button></header>
                {pl
                    ? <dl className="pgrows"><dt>Price now</dt><dd data-part="price">{px.text(price)}</dd><dt>Interest so far</dt><dd data-part="interest">{read(pl.interest, t)} <Tok t={t} m={m} /></dd></dl>
                    : <p data-part="none">Nothing of the loan has traded yet.</p>}
                <p data-part="counts">{PROFIT_COUNTS}.</p>
                <p data-part="of">It is what the loan has won or lost at the price now. What you traded with your own funds is not in it, and what still waits in an order is left out.</p>
            </div>
        </dialog>
    ); // prettier-ignore
}
/** How the account stands, where it is not well: marked calmly, with a shape beside the colour. */
const StandingTag = ({ st, needed }: { st: Standing; needed: number }) =>
    st === "near" ? <span className="tag warn" data-near>▲ Near liq. price</span> : st === "under" ? <span className="tag wait" data-under>Under {times(needed)}</span> : null;
/** A RATE OF INTEREST, a year: the page's one word for it. The figure is the plugin's (millionths a year), written and not worked out. */
export const Rate = ({ ppm }: { ppm: number }) => <>{pct(ppm)} APR</>;
/**
 * NOTHING TO SAY WHERE A FIGURE WOULD STAND (nothing owed, nothing held, a figure the plugin does not say, nobody
 * signed in): a dim dash, as the page's tables have it. It carries none of the marks a loan's figures are read by.
 */
const NoFigure = ({ id }: { id?: string }) => <span className="dim" id={id}>—</span>;
/** THE COLLATERAL: what the margin account of a market holds, of each of its two tokens (the wallet's figures). */
function Held({ held, market: m }: { held: Two; market: Market }) {
    const has = ([[held.base, m.base], [held.quote, m.quote]] as [Quantity, TokenInfo][]).filter(([v]) => v > 0n); // prettier-ignore
    return has.length ? <>{has.map(([v, t], i) => <Fragment key={t.id}>{i > 0 && " · "}<Of>{holds(v, t)} <Tok t={t} m={m} /></Of></Fragment>)}</> : <NoFigure />; // prettier-ignore
}
/**
 * THE BALANCE IN THE FORM'S HEAD: BOTH TOKENS OF THE MARKET, ALWAYS, a line each, the base token first; the balance's
 * name (`label`) stands beside the first. A token the account has none of says 0, dim. `known` false (nobody signed
 * in; an account that could not be read, or that has not been said yet): no figure is drawn, and each line says a
 * dash before its token. So a token that arrives or leaves changes a figure and never the number of lines.
 * `only` (A SHORT PHONE WINDOW'S HEAD WITH NOTHING OWED, which is the balance and nothing else: `balanceLines`):
 * written the same way, of THE TOKENS THE ACCOUNT HOLDS and no other, the base token first; an account that holds
 * nothing says 0 of both, dim; one that is not known says one dim dash and names no token.
 */
function Balance({ label, held, market: m, known, only }: { label: string; held: Two; market: Market; known: boolean; only?: boolean }) {
    const both = [[held.base, m.base], [held.quote, m.quote]] as [Quantity, TokenInfo][], has = both.filter(([v]) => v > 0n); // prettier-ignore
    if (only && !known) return <div><span id="l-mcoll">{label}</span><NoFigure /></div>; // prettier-ignore
    return <>{(only && has.length ? has : both).map(([v, t], i) => <div key={t.id}><span id={i ? undefined : "l-mcoll"}>{i ? "" : label}</span><span className={known && v > 0n ? "of" : "of dim"}>{known ? holds(v, t) : "—"} <Tok t={t} m={m} /></span></div>)}</>; // prettier-ignore
}
/**
 * A LOAN AND WHAT IT COSTS NOW, ON ONE LINE: what is owed and, where the rate is given (`ppm`: the plugin's
 * `rate_ppm`; null or left out: not said here), the rate it runs at: "4,000 USD @ 2.17% APR". The "@" is read; what
 * is told to one who hears the page is that it is the interest. No money a day is drawn. `stack`: the loan is a line
 * of its own in its place, and the rate goes under it only where the two do not fit beside each other. (In the
 * form's head it is never stacked: there the token's name gives way, margin.css.) `whole`: THE LOAN AN ORDER TAKES, an
 * exact amount of that order as what it pays is: written to the token's last unit, as "You pay" beside it is (one sum,
 * one writing: 639.8438, not 639.8 over a line that says 639.8438). A loan that stands, and every figure with "≈",
 * keeps `read`'s four digits.
 */
function Loan({ owed, token, m, ppm, stack, id, mark, near, whole }: { owed: Quantity; token: TokenInfo; m: Market; ppm?: number | null; stack?: boolean; id?: string; mark?: Record<string, string>; near?: boolean; whole?: boolean }) {
    return (
        <b id={id} className={"loan" + (stack ? " stack" : "")} {...mark}>
            <span data-owed>{near ? "≈ " : ""}{whole ? exact(owed, token.precision) : read(owed, token)} <Tok t={token} m={m} /></span>
            {ppm != null && owed > 0n && <>{" "}<span className="cost" data-apr role="img" title="Interest rate" aria-label={`interest ${pct(ppm)} APR`}>@ <Rate ppm={ppm} /></span></>}
        </b>
    ); // prettier-ignore
}
/**
 * THE LIQ. PRICE (the forced-cover price), as the plugin says it. `later`, where its place has a line of its own for
 * it: under it, small, the plugin's price a day on, WITH WHAT MOVES IT SAID (a day's interest). A place that would
 * have the two side by side, two prices with no word between them, says the price alone (the form's head). Null:
 * nothing is drawn by the caller.
 */
function Liq({ at, later = null, px, warn, id, mark }: { at: Two; later?: Two | null; px: ReturnType<typeof prices>; warn?: boolean; id?: string; mark?: Record<string, string> }) {
    return (
        <span className="liq">
            <b id={id} className={warn ? "warnink" : ""} {...mark}>≈ {px.text(px.ratio(at))}</b>
            {later && <small data-drift>≈ {px.text(px.ratio(later))} after a day's interest</small>}
        </span>
    ); // prettier-ignore
}

/**
 * ON A PHONE "MARGIN LEVEL" AND "LIQ. PRICE" SHARE ONE LINE OF THE HEAD WHERE THE TWO FIT IT (`data-pairs="one"` on the
 * head; margin.css): two pairs, each its name and then its figure, the first from the head's left edge, the second
 * ending at its right edge. Neither names a token, so the line fits whatever the market's tokens are called, and the
 * order's own lines under the head have a line more of the window. WHERE THE TWO DO NOT FIT ONE LINE (a very long
 * price; a level near its liq. price, which says so in words) they are two lines, as in a wider window: nothing is
 * cut and no type is made smaller. A wider window's head is as it was: five lines.
 * MEASURED BY THE HEAD ITSELF before anything is painted: what the pieces of the two pairs take (none of them gives
 * way on a phone, so they take the same on one line and on two: the measure cannot answer itself) with the gap
 * between the pairs, against the head's own width. After every drawing of the form and when the window changes its
 * size; no timer. THE FORM ASKS FOR THIS BEFORE IT HOLDS ITS LINES (form.tsx `useHeldLines`), so that the lines are
 * held to the room the head leaves them as it then stands.
 * THE HEAD THAT IS THE BALANCE ALONE (`data-only`: a short phone window, nothing owed) is measured here too, the same
 * way and at the same moments: how its name and its one or two amounts stand in the head's 44 px is `balanceLines`,
 * said to the style sheet as `data-lines`. Its pieces are measured as they stand with nothing giving way (the form
 * said before is taken off first), so this measure cannot answer itself either.
 */
function useHeadFit(narrow: boolean) {
    const head = useRef<HTMLDivElement>(null), on = useRef(narrow); // prettier-ignore
    const measure = useRef(() => {
        const el = head.current;
        if (!el) return;
        // (the head that is the balance alone. The room is the balance's own box, which ends where the chevron's room begins; the gap between two amounts is the style sheet's.)
        el.removeAttribute("data-lines");
        const wide = (piece: Element | null | undefined) => piece?.getBoundingClientRect().width ?? 0;
        const balance = el.matches("[data-only]") ? el.querySelector(":scope > .mbal") : null, lines = balance ? [...balance.children] : []; // prettier-ignore
        if (balance && wide(balance) > 0) el.setAttribute("data-lines", balanceLines(wide(balance), wide(lines[0]?.firstElementChild), lines.map((line) => wide(line.lastElementChild)), parseFloat(getComputedStyle(balance).columnGap) || 0)); // prettier-ignore
        const pairs = on.current ? [...el.querySelectorAll(":scope > .mpair")] : [];
        if (pairs.length !== 2) return void el.removeAttribute("data-pairs");
        const style = getComputedStyle(el), between = parseFloat(style.columnGap) || 0, press = [...el.children].some((piece) => piece.classList.contains("hfold")); // prettier-ignore
        // (where the head has its own press, a short phone window, its chevron stands at the shared line's right end: what the chevron takes there, as the head's style says it, and a gap of the line)
        const room = el.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0) - (press ? (parseFloat(style.getPropertyValue("--chev")) || 0) + between : 0);
        const take = pairs.reduce((sum, pair) => sum + [...pair.children].reduce((all, piece) => all + piece.getBoundingClientRect().width, 0), 0);
        if (room > 0 && take + between <= room) el.setAttribute("data-pairs", "one");
        else el.removeAttribute("data-pairs");
    }).current;
    useLayoutEffect(() => {
        on.current = narrow;
        measure();
    });
    useLayoutEffect(() => {
        window.addEventListener("resize", measure);
        return () => window.removeEventListener("resize", measure);
    }, [measure]);
    return head;
}
/**
 * HOW THE BALANCE STANDS IN A HEAD THAT IS THE BALANCE ALONE (a short phone window, nothing owed), within that head's
 * two lines' height. A rule of widths and of nothing else. `room`: what a line of the head has. `name`: what the
 * balance's name takes, with the gap after it. `amounts`: what each amount takes with its token, one or two of them
 * (an account that is not known: its dash). `gap`: what stands between two amounts on one line.
 *  - "one": everything on one line, wherever one line holds it.
 *  - "under" (two amounts): the name and the first amount on the first line, the second amount under the first.
 *  - "over": the name on the first line, and under it the amount, or the two side by side.
 * NOTHING IS CUT WHERE TWO LINES HOLD EVERYTHING. Only where they do not (two amounts too wide for one line, the first
 * of them too wide to stand beside the name) it is "under" and THE NAME GIVES WAY beside the first amount: the style
 * sheet shortens it there, after it a token's long name, and never a figure.
 */
export function balanceLines(room: number, name: number, amounts: number[], gap: number): "one" | "under" | "over" {
    const [first = 0, second] = amounts;
    if (second === undefined) return name + first <= room ? "one" : "over";
    if (name + first + gap + second <= room) return "one";
    if (name + first <= room) return "under";
    return first + gap + second <= room ? "over" : "under";
}

/**
 * IN A SHORT PHONE WINDOW THE HEAD OPENS CLOSED (lib/use.ts `useShort`: what "short" is, and why): its line of the
 * margin level and the liq. price alone, the head 44 px high, so that an order's lines have the window. THIS IS ITS
 * PRESS, at that line's right end, drawn as the Advanced fold's chevron and built as that fold is: it says whether
 * the head is open and names the lines it opens (`aria-expanded`, `aria-controls`), and the focus stays on it. A
 * PRESS ANYWHERE ON THE CLOSED HEAD IS ITS PRESS (its box is the head's own 44 px, and nothing outside the head;
 * margin.css), but for the margin level's own row, which keeps its press and its guide and lies over this one.
 * Pressed, it opens what is borrowed, with its rate, and the balance's two lines, in place under that line; pressed
 * again it closes them. The person's choice for this visit: kept nowhere.
 * ONLY A HEAD WITH A LOAN HAS IT. With nothing owed the lines it would open say nothing (three dashes), so such a
 * head is the balance alone (`Balance`, `balanceLines`): no press, no chevron, nothing that takes the focus. The
 * chevron's room, the head's last 44 px, stays empty: the balance has the room that the two lines of a loan's head have.
 */
function HeadPress({ open, set }: { open: boolean; set: (open: boolean) => void }) {
    return <button type="button" className="hfold" id="mfold" aria-expanded={open} aria-controls="mloan mcoll" aria-label="Borrowed and collateral" onClick={() => set(!open)} />;
}

/** What the margin account of a market is, from the queries the page holds open: the plugin's own answers. */
function useAccount(id: MarketId | null) {
    const page = usePage(), { hooks } = page, who = page.user ?? "", m = id === null ? undefined : page.markets.find((x) => x.id === id); // prettier-ignore
    // (`id` null: no margin account is meant, and nothing is asked)
    const answer = useLive(`mg-pos:${who}:${id}`, page.user && id !== null ? () => hooks.positions(id) : null);
    const mm = useLive(`mg-mkt:${id}`, id !== null ? () => hooks.margin_market(id) : null) ?? null;
    const position = readRows(answer).find((p) => p.market === id);
    // (`unread`: the account could not be read, which is not an account with nothing in it: `NO_BALANCES`; `answered`: it was said, read or not)
    return { m, mm, position, held: position?.held ?? NOTHING, owes: position?.owes ?? null, needed: mm?.open_margin_ppm ?? 0, unread: unreadOf(answer), answered: answer !== undefined };
}
/** A refusal's amounts and tokens in this market's words (`view.ts`, `refusalSays`). `counted`: the token an order's or a move's amount is of. */
function useRefusal(m: Market | undefined, counted: TokenInfo | undefined) {
    const page = usePage();
    return (refused: string | null, refusal: Parameters<typeof refusalSays>[1]): Refused | null =>
        !m || !counted ? null
        : refusalSays(refused, refusal, (v, token, whole) => { const t = token === null ? counted : tokenOf(m, token); return `${whole ? exact(v, t.precision) : read(v, t)} ${tokenLabel(t, page.markets, m)}`; }, (token) => tokenLabel(tokenOf(m, token), page.markets, m)); // prettier-ignore
}

// ------------------------------------------------------------------ the form
/**
 * THE MARGIN FORM'S LINES THAT LEAVE LAST where its list is held, in the order they are kept (form.tsx `useHeldLines`,
 * lib/held.ts): FIRST THE LIQ. PRICE after the order; THEN THE FEE, which with a surcharge is a unit of two lines, the
 * fee and right under it "of which surcharge": the two stay or leave together; THEN WHAT IS PAID OR GOT; then the
 * other lines in their own order. A unit that does not fit whole in what is left is passed over for the next that
 * fits. So, with no surcharge, room for one line shows the liq. price, for two the liq. price and the fee, for three
 * the liq. price, what is paid and the fee; with a surcharge, room for two shows the liq. price and what is paid, for
 * three the liq. price, the fee and its surcharge, for four all four. Shown in the list's own order.
 * AFTER THEM, WHERE THE ORDER RESTS: on the list only while a figure off the grid is typed (form.tsx `useGridPrice`),
 * and then the line that says why what is paid or got is not the amount at the figure in the field.
 */
const KEEPS = [["r-liq"], ["r-fee", "r-surcharge"], ["r-est"], ["r-rests"]];

export function MarginForm(props: {
    market: Market; book: Level[]; position: Position | undefined; margin: MarginMarket | null; orders: Order[];
    /** False while the plugin has not said the person's account of this market (not yet; or nobody is signed in, and there is none to say): no figure of it is drawn until it has (left out: it has). */
    answered?: boolean;
    setMode: (m: Mode) => void;
    /** A price picked in the book. */
    picked: { price: Price; n: number } | null;
    onPending: (p: Pending | null, key: number) => void;
    onPlaced: (rested: boolean) => void;
    open: (sheet: MarginSheet) => void;
}) {
    const { market, book } = props;
    const page = usePage(), { hooks, settings, features } = page, px = prices(market); // prettier-ignore
    // (in a sentence: the two tokens' short names in this market, in words)
    const base = tokenLabel(market.base, page.markets, market), quote = tokenLabel(market.quote, page.markets, market); // prettier-ignore
    const stops = !!features.margin_stops;
    const [side, setSide] = useState<Side>(asked.get("side") === "sell" ? "SELL" : "BUY");
    const [type, setType] = useState<OrderType>(() => (["limit", "market", ...(stops ? (["stop"] as const) : [])] as OrderType[]).find((t) => t === asked.get("type")) ?? "limit");
    const [price, setPrice] = useState(() => clean(asked.get("price") ?? "", px.typed));
    const [amountText, setAmount] = useState(() => clean(asked.get("amount") ?? "", px.bp));
    const [total, setTotal] = useState("");
    const [worst, setWorst] = useState("");
    const [worstTyped, setWorstTyped] = useState(false);
    const [whole, setWhole] = useState(false);
    const [kind, setKind] = useState<OrderKind>("STANDARD");
    const [info, setInfo] = useState(false);
    /** The Advanced fold is open: the person's choice for this visit to the market (kept nowhere). The page's own fold (form.tsx). */
    const [adv, setAdv] = useState(false);
    /** (An amount the address gave has its total once the price is known.) */
    const given = useRef(amountText !== "");
    /** Which of the amount and the total the person gave last: the other is worked out from it. */
    const last = useRef<"amount" | "total" | null>(amountText !== "" ? "amount" : null);
    const [expires, setExpires] = useState(settings.default_expiry === null ? "none" : String(settings.default_expiry));
    const [expAt, setExpAt] = useState("");
    const [msg, setMsg] = useState<Answered>("");
    const [busy, setBusy] = useState(false);
    const nextKey = useRef(1);
    // (what is in view ends at the kept box, and what a press or a choice opens is brought there: form.tsx)
    const kept = useKeptBox();
    // (on a phone the head's last two lines share one where they fit it: asked for before the lines are held, which are held to the room the head leaves)
    const narrow = useNarrow(), head = useHeadFit(narrow); // prettier-ignore
    // (in a short phone window the head opens closed, to its line of the margin level and the liq. price: `HeadPress`. The person's choice for this visit, kept nowhere.)
    // (with nothing owed there it is the balance alone and does not open; a head that was open is closed with it, so that a loan opened later finds the head as high as it left it)
    const folds = useShort(), only = folds && !props.position?.owes; // prettier-ignore
    const [headOpen, setHeadOpen] = useState(false);
    if (only && headOpen) setHeadOpen(false);
    // (and Advanced is a press at the end of the row of kinds there, where the row holds it: form.tsx)
    const [kinds, foldInRow] = useFoldInRow(narrow, type !== "stop");
    // (the lines give way before the form leaves the window, and the ones that say what the order costs leave last)
    const lines = useHeldLines(KEEPS);
    // (on a phone the amount and the total stand side by side, each box its figure alone, the token on the label's line: form.tsx, ex.css `.half`)
    const halves = narrow && type !== "stop";
    useShown(type === "stop" ? "f-worst" : "adv", type === "stop" ? "stop" : "fold");
    useShown("advbox", adv && type !== "stop" ? type : "");
    useShown("f-expat", adv && type === "limit" && expires === "custom" ? "date" : "");
    const buy = side === "BUY", tol = settings.tolerance / 1e6; // prettier-ignore

    // ---- the account, as the plugin says it
    const P = px.pool || px.last, needed = props.margin?.open_margin_ppm ?? 0; // prettier-ignore
    const held = props.position?.held ?? NOTHING, owes = props.position?.owes ?? null, st = standingOf(owes); // prettier-ignore
    const waiting = props.position?.in_orders ?? NOTHING;
    const nothing = !owes && held.base + held.quote + waiting.base + waiting.quote === 0n;
    // THE ACCOUNT COULD NOT BE READ (`NO_BALANCES`, view.ts): it is not an account with nothing in it. No figure of it
    // is drawn, nothing is offered that an empty account is offered, and the button is off and says so.
    const lost = noBalances(page.unread.positions);
    const refusal = useRefusal(market, market.base);

    const bestOf = (s: Side) => book.find((l) => l.side === s)?.price ?? null;
    const bestNumber = (s: Side) => { const p = bestOf(s); return p ? px.num(p) : 0; }; // prettier-ignore
    const priceField = (v: number) => (v ? String(+v.toFixed(Math.max(px.decimals, 2))) : "");
    // (a total is written with the places it needs, never 0 of what is not nought, never rounded up: `lib/num.ts`, as the spot form's)
    const totalPlaces = Math.max(px.decimals, 2);
    const totalField = (amount: number, at: number) => totalOf(amount, at, px.qp, totalPlaces);
    /** The amount at a grid price the form keeps: at THAT price exactly, cut at the token's unit; never the amount at the rounded figure the field writes the price with (as the spot form's). */
    const totalAt = (amountTyped: string, at: Price) => totalText(quoteFloor(parseAmount(amountTyped, px.bp), at), px.qp, totalPlaces);
    // THE PRICE THE ORDER RESTS AT (form.tsx `useGridPrice`): what the plugin reads of the figure typed, or the grid
    // price the form keeps beside the field's text (`atGrid`); and what the field does when it is left. A price the
    // address gave is a figure nobody is typing: the field takes its grid price as soon as the plugin has read it.
    // (a limit order's figure outside the grid has no price there: the button says where it is, form.tsx; null: inside)
    const outside = type === "limit" ? outsideSays(price, px.bp, px.qp) : null;
    const grid = useGridPrice({
        hooks, market: market.id, side, name: "mg-pp", asks: type !== "market", limit: type === "limit", outside: outside !== null, price, setPrice, left: price !== "",
        write: (at) => priceField(px.num(at)),
        follow: (at) => { if (Number(amountText)) setTotal(totalAt(amountText, at)); },
    }); // prettier-ignore
    const atGrid = grid.exact;
    /** The person has typed a price (or the address gave one): it is theirs, and is not replaced. */
    const typed = useRef(price !== "");

    const known = book.length > 0;
    const shown1 = useRef(market.id);
    useEffect(() => {
        if (shown1.current === market.id) return;
        shown1.current = market.id;
        typed.current = false;
        setAmount(""); setTotal(""); setMsg(""); setWorstTyped(false); setAdv(false); // prettier-ignore
    }, [market.id]);
    useEffect(() => {
        if (typed.current || type === "stop") return;
        // (a price of the book is a grid price, kept as it is; with no order to begin from, the last trade's price, which the field then takes to the grid)
        const p = bestOf(buy ? "BUY" : "SELL");
        if (p) grid.take(p);
        else grid.given(priceField(px.last));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [market.id, known, buy, type === "stop"]);
    // (a price pressed in the book is the order's price for either side: the form keeps it, form.tsx)
    useEffect(() => {
        if (!props.picked) return;
        if (type === "market") setType("limit");
        typed.current = true;
        grid.take(props.picked.price);
        if (Number(amountText)) setTotal(totalAt(amountText, props.picked.price));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [props.picked?.n]);

    // ---- what was typed, as the plugin reads it
    const amount = parseAmount(amountText, px.bp);
    // (a limit order's reading is of the order AT THE GRID PRICE it rests at, from the first key; of a price the form keeps it is the form's own: form.tsx `useGridPrice`)
    const parsedAsked = grid.parsedAsked;
    const trigger = type === "stop" ? Number(price) || 0 : 0;
    // a market order's worst price: from what is offered now; a stop's: from its trigger. Unless the person typed one.
    const autoWorst = useMemo(() => {
        const ref = type === "stop" ? trigger : bestNumber(buy ? "SELL" : "BUY") || px.last;
        return priceField(ref * (buy ? 1 + tol : 1 - tol));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [book, buy, px.last, tol, type, trigger]);
    // WHAT IS ASKED NOW: the worst price follows the market at once (unless the person typed one), and with it the order
    // whose reading is asked for. What is SHOWN, and sent, is the reading in hand (`reading`, below).
    const worstAsked = (worstTyped ? worst : "") || autoWorst;
    const worstParsedAsked = useLive(`mg-pw:${market.id}:${side}:${worstAsked}`, type !== "limit" && worstAsked ? () => hooks.parse_price(market.id, side, worstAsked) : null);

    const limitAsked: Ratio | null = type === "limit" ? (parsedAsked?.limit ?? null) : (worstParsedAsked?.limit ?? null);
    const expiry = () => expiryTime(expires, expAt, hooks.now());
    // (what a limit order's time does, said before the press BY THE PERSON'S SWITCH, as the Spot form says it: components/form.tsx)
    const timeSays = type === "limit" && expires !== "none" && expiry() !== null ? expiryWords(page.sends === true ? "ARMED" : "ASK", stamp(expiry() ?? 0)) : null;
    const orderAsked: OrderInput | null = limitAsked && type !== "stop" ? { market: market.id, mode: "MARGIN", side, amount, limit: limitAsked, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true } : null;
    const atLeast = type === "market" ? (whole ? amount : 0n) : null;
    const quoteAsked = useLive(`mg-q:${key(orderAsked)}:${atLeast}`, orderAsked ? () => hooks.quote(orderAsked, atLeast) : null);
    /**
     * THE READING IN HAND: the newest order of which the plugin has said everything (the price as it reads it; and
     * of a price that is one, what the order would do). EVERYTHING THE FORM SAYS OF THE ORDER IS OF THIS ONE READING, AND
     * A PRESS SENDS ITS ORDER: the lines, the button and its reason, the worst price in the fold. The market moves, and
     * a market order's worst price with it: the reading of the new price is asked for, and UNTIL IT HAS COME THE ONE IN
     * HAND STANDS (its figures, its worst price, the button as it was). No line goes empty in between, and nothing is
     * asked between a press and the sending.
     * `typed`: what the person gave (the side, the kind of order, the amount, the price or a worst price of their own).
     * A reading of what they gave BEFORE is not of the order as typed: its figures stand until the new ones come (no
     * line goes empty), and the button is off and says the page is asking (`CHECKING`). It is dropped where the kind
     * of order is another (the market, the side, Limit / Market / Stop, an amount or none): the lines then say a dash.
     */
    const typedNow = `${page.user}:${market.id}:${side}:${type}:${kind}:${amount}:${whole}:${type === "limit" ? "" : worstTyped ? `=${worst}` : "auto"}:${type === "market" ? "" : price}`;
    const came = (text: string, read: unknown) => !text || read !== undefined;
    const priceCame = type === "limit" ? parsedAsked : worstParsedAsked;
    const complete = type === "stop" ? came(price, parsedAsked) && came(worstAsked, worstParsedAsked) : came(type === "limit" ? price : worstAsked, priceCame) && (!priceCame || quoteAsked !== undefined);
    const readingAsked = useMemo(
        () => (complete ? { typed: typedNow, worst: worstAsked, parsed: parsedAsked, worstParsed: worstParsedAsked, order: orderAsked, atLeast, q: quoteAsked } : undefined),
        // (the order and its least are of what was typed and of the price as read: named by those)
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [complete, typedNow, worstAsked, parsedAsked, worstParsedAsked, quoteAsked],
    );
    const reading = useKept(`${page.user}:${market.id}:${side}:${type}:${amount === 0n}`, readingAsked);
    /** The page knows what the order AS TYPED does (of a worst price that may be a moment old). */
    const settled = reading !== undefined && reading.typed === typedNow;
    const parsed = reading?.parsed, worstParsed = reading?.worstParsed, q = reading?.q; // prettier-ignore
    // (the worst price shown is the one of the reading in hand: the one a press sends)
    const worstShown = worstTyped ? worst : (reading?.worst ?? autoWorst), worstText = worstAsked; // prettier-ignore
    /** What the order would do to the account: the plugin's answer of an order it would accept. */
    const does = q && amount > 0n ? q.margin : null;

    // ---- the fields
    const refPrice = () => (type === "market" ? bestNumber(buy ? "SELL" : "BUY") || px.last : atGrid ? px.num(atGrid) : Number(price) || 0);
    /** A limit order's Total of an amount: at the grid price the form keeps, exactly; else the amount at the figure in the field. */
    const totalNow = (amountTyped: string) => (atGrid ? totalAt(amountTyped, atGrid) : totalField(Number(amountTyped) || 0, refPrice()));
    const typePrice = (text: string) => {
        const v = clean(text, px.typed);
        typed.current = true;
        setMsg("");
        // (a key that leaves the figure as it was changes nothing: not what the form keeps for it, and not the Total)
        if (v === price) return;
        // ANY CHANGE OF THE TEXT BY THE PERSON (a key, a paste, a cut, a drop) makes the figure theirs: the form keeps no price for it.
        grid.typed();
        setPrice(v);
        const a = Number(amountText) || 0;
        if (a && type !== "stop") setTotal(totalField(a, Number(v) || 0));
    };
    /** A price a refusal offers goes into the field: a grid price, kept as one pressed in the book is. */
    const offerPrice = (at: Price) => {
        typed.current = true;
        grid.take(at);
        setMsg("");
        if (Number(amountText) && type !== "stop") setTotal(totalAt(amountText, at));
    };
    // (a market order's total is its quote's, `useMarketTotal`: the page works none out at the best offer's price)
    const typeAmount = (text: string) => {
        const v = clean(text, px.bp);
        last.current = "amount";
        setAmount(v); setMsg(""); // prettier-ignore
        if (type !== "market") setTotal(totalNow(v));
        else if (!(Number(v) > 0)) setTotal("");
    };
    const typeTotal = (text: string) => {
        const v = clean(text, px.qp), p = refPrice(), traded = type === "market" && q && q.base > 0n && q.quote > 0n ? q : null; // prettier-ignore
        last.current = "total";
        setTotal(v); setMsg(""); // prettier-ignore
        // (a market order: at the average price of the quote in hand, where there is one; the quote of that amount then says it better)
        const a = traded ? (parseAmount(v, px.qp) * traded.base) / traded.quote : p ? parseAmount(String(((Number(v) || 0) / p).toFixed(Math.min(px.bp, 8))), px.bp) : 0n;
        setAmount(traded ? (a > 0n ? fieldText(a, px.bp) : "") : p ? fieldText(a, px.bp) : "");
    };
    /** An amount of the base token into the field (a refusal's most, Max). */
    const fillAmount = (v: Quantity) => {
        const text = v > 0n ? fieldText(v, px.bp) : "";
        last.current = "amount";
        setAmount(text); setMsg(""); // prettier-ignore
        if (type !== "market" || !text) setTotal(totalNow(text));
    };
    const typeWas = useRef(type);
    useEffect(() => {
        if (typeWas.current === type) return;
        typeWas.current = type;
        const a = Number(amountText) || 0;
        if (!a || type === "stop") return;
        last.current = "amount";
        if (type === "limit") setTotal(totalNow(amountText));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [type]);
    // (the quote in hand changes only to one of the order as typed: `reading`)
    useMarketTotal(type === "market", q, { last, amount, total, bp: px.bp, qp: px.qp, write: (atoms) => totalText(atoms, px.qp, totalPlaces), setAmount, setTotal });

    /**
     * THE MOST OF AN ORDER IS WORKED OUT WHEN IT IS ASKED FOR: at a press of Max or of a part of it (25%, 50%, 75%),
     * and the figure goes into Amount. NOTHING STANDS OPEN FOR IT: while the form merely stands in view no question
     * for the most is open. A press opens one (`hooks.order_most`: this market and side, the price as the form has
     * it, a market order's its worst), takes its FIRST answer and closes it at once. Something can be had: Amount
     * gets that part of the most, cut and never rounded up. Nothing can: Amount is not written, and the form says
     * the exchange's own reason where a refusal stands (`msg`), in the page's words for it. A NEWER PRESS OVERTAKES
     * AN OLDER ONE, whose answer is dropped; so does a change of the market, the side, the kind of order or the price
     * typed, the form leaving view and the window being left: the question is closed and its answer dropped.
     * WHILE THE ANSWER IS AWAITED the pressed part says so (`aria-busy`), nothing moves and nothing else is held up.
     * (The sample answers at once, before the question's stop is in hand: `done` then closes it as soon as it is.)
     * THE STOP TAB (the mock-up's) asks nothing: its most is the position, or what the account holds to sell.
     */
    const short = owes?.token === market.base.id;
    const stopMost: Quantity = type === "stop" ? (buy ? (short ? (owes?.amount ?? 0n) : 0n) : (held.base * 1_000_000n) / BigInt(1_000_000 + 2 * market.fee_ppm)) : 0n;
    const mostOpen = useRef<{ stop: (() => void) | null; done: boolean } | null>(null);
    /** The part whose press awaits the most (25, 50, 75, 100); null: none does. */
    const [awaited, setAwaited] = useState<number | null>(null);
    const dropMost = useRef(() => {
        const was = mostOpen.current;
        mostOpen.current = null;
        if (was && !was.done) {
            was.done = true;
            was.stop?.();
        }
        setAwaited(null);
    }).current;
    const askMost = (of: number) => {
        dropMost();
        if (!hooks.order_most || !limitAsked) return;
        const mine: { stop: (() => void) | null; done: boolean } = { stop: null, done: false };
        mostOpen.current = mine;
        setAwaited(of);
        const stop = hooks.order_most(market.id, side, limitAsked, type === "market")((answer) => {
            if (mine.done) return;
            mine.done = true;
            if (mostOpen.current === mine) mostOpen.current = null;
            mine.stop?.();
            setAwaited(null);
            if (answer.most > 0n) fillAmount((answer.most * BigInt(of)) / 100n);
            else setMsg(refusal(answer.refused ?? "nothing done", null)?.says ?? words("nothing done"));
        });
        if (mine.done) stop();
        else mine.stop = stop;
    };
    const fill = (of: number) => {
        if (!page.user) return;
        if (type === "stop") fillAmount((stopMost * BigInt(of)) / 100n);
        else askMost(of);
    };
    // (another market, side, kind of order or price typed: what was asked is no longer what the form has)
    useEffect(() => dropMost, [dropMost, market.id, side, type, price, worstTyped ? worst : ""]); // eslint-disable-line react-hooks/exhaustive-deps
    // (the form no longer in view: another section of a phone's page, the form scrolled out of the window; the window left)
    useEffect(() => {
        const form = lines.current?.parentElement, left = () => void (document.visibilityState === "hidden" && dropMost()); // prettier-ignore
        const seen = typeof IntersectionObserver === "undefined" || !form ? null : new IntersectionObserver((now) => void (now.some((entry) => !entry.isIntersecting) && dropMost()));
        if (form) seen?.observe(form);
        document.addEventListener("visibilitychange", left);
        window.addEventListener("pagehide", dropMost);
        return () => {
            seen?.disconnect();
            document.removeEventListener("visibilitychange", left);
            window.removeEventListener("pagehide", dropMost);
        };
    }, [dropMost, lines]);
    useEffect(() => {
        if (!given.current || !known || type === "stop" || !refPrice()) return;
        given.current = false;
        if (type !== "market") setTotal(totalNow(amountText));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [known, price]);
    // (`?amount=max`: the address presses Max once the account and the book are known and the press can be answered)
    const wantMax = useRef(asked.get("amount") === "max");
    const canAsk = !!page.user && !lost && (type === "stop" ? stopMost > 0n : !!hooks.order_most && !!limitAsked);
    useEffect(() => {
        if (!wantMax.current || !known || nothing || !canAsk) return;
        wantMax.current = false;
        fill(100);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [known, nothing, canAsk]);

    /** (Back from the Stop tab the price is the market's again, not the trigger typed there.) */
    const leaveStop = (to: "limit" | "market") => {
        if (type === "stop") typed.current = false;
        setType(to);
        setMsg("");
        setWorstTyped(false);
    };

    // ---- the button, and why not
    const paid = buy ? market.quote : market.base;
    const priceText = type === "market" ? worstText : price, noPrice = type === "market" ? "Enter a worst price" : "Enter a price"; // prettier-ignore
    // (the price of the reading in hand, as the plugin reads it)
    const readPrice = type === "market" ? worstParsed : parsed;
    /**
     * WHY THE ORDER AS TYPED WOULD NOT GO NOW (null: it would go): the plugin's refusal, worded by its kind (`view.ts`),
     * with the presses it offers; and whether what that comes of is a control INSIDE THE ADVANCED FOLD: an order that
     * only waits, at a price that would trade now; a market order's worst price and its All or nothing.
     */
    const whyNot = (reads: NonNullable<typeof q>): [Refused | null, boolean] => {
        const plain = (says: string): Refused => ({ says, most: null, borrows: null, below: null, above: null, none_passes: false });
        // (a reading that could not be had says nothing of the order: the page's words for what failed the read, as the spot form says them)
        if (reads.unread !== undefined) return [plain(unreadSaid(reads.unread).text), false];
        if (type === "limit" && amount > 0n && reads.minimum > 0n && amount < reads.minimum) return [plain(`Minimum ${px.base(reads.minimum)} ${base} at this price`), false];
        if (type === "market" && reads.refused === "order too small") return [plain(`Minimum ${buy ? px.quote(reads.least_take) + " " + quote : px.base(reads.least_take) + " " + base}`), false];
        if (!reads.refused) return [null, false];
        return [refusal(reads.refused, reads.refusal), type === "market" ? reads.refused === "filled too little" || reads.refused === "nothing done" : reads.refused === "would cross"];
    };
    // (undefined: the page does not know what the order as typed does: no reading of it has come. A market order's price is its worst price, which is inside the fold; a stop has no fold.)
    const asksPrice: [Refused, boolean] = [{ says: noPrice, most: null, borrows: null, below: null, above: null, none_passes: false }, type === "market"];
    // (no price read: of a limit order's figure outside the grid the words that say where it is, `outside`)
    const noRead: [Refused, boolean] = outside !== null ? [{ ...asksPrice[0], says: outside }, false] : asksPrice;
    /** Of the reading in hand, whatever was typed since. */
    const inHand: [Refused | null, boolean] | undefined =
        !reading || readPrice === undefined ? undefined : readPrice === null ? noRead : type === "stop" ? [worstParsed === null ? { ...asksPrice[0], says: "Enter a worst price" } : null, false] : !q ? undefined : whyNot(q); // prettier-ignore
    const says = settled ? inHand : undefined;
    const scope = `${page.user}:${market.id}:${side}:${type}:${kind}:${amount === 0n}`;
    // THE VERDICT IS THE READING'S. While the market moves it is the one in hand (never none in between: the button is
    // not put off and on); of an order typed anew there is none until its reading has come, and the button says so.
    const [verdict, verdictFolded] = says ?? [undefined, undefined];
    // A READING THAT COULD NOT BE HAD: the button says so (`whyNot`), and what failed the read stands under the button
    // behind "Details" for as long as the button says it (the spot form's rule, `form.tsx`; kept between two keys as the
    // button's words are).
    const unread = useUnread(scope, q);
    const unreadDetails = useMemo(() => (unread?.raw ? { ...unread, text: "" } : null), [unread]);
    const empty = amount === 0n || !priceText;
    const full = type === "limit" && props.orders.length >= MAX_ORDERS;
    const stopIs = type === "stop" && trigger > 0 ? stopKind(side, trigger, P) : null;
    let goText = (buy ? "Buy " : "Sell ") + base, goClass = buy ? "" : "s", action: "trade" | "signin" | "add" | "none" = "trade"; // prettier-ignore
    if (!page.user) [goText, goClass, action] = ["Sign in", "n", "signin"];
    else if (lost) [goText, goClass, action] = [lost.text, "n", "none"];
    // (funds in a margin account are collateral only where a loan stands: an account with nothing in it is given funds)
    else if (nothing) [goText, goClass, action] = ["Add funds", "n", "add"];
    else if (type === "stop") [goText, goClass] = [stopIs === "STOP" ? "Set stop loss" : stopIs === "TAKE_PROFIT" ? "Set take profit" : "Set stop", "n"];
    else if (full) goText = "Order limit reached";
    /**
     * THE BUTTON IS OFF WHILE THE ORDER AS TYPED WOULD NOT GO, AND THE REASON IS ITS OWN WORDS (the page's rule,
     * form.tsx): no amount, "Enter an amount"; no price, "Enter a price"; otherwise what the plugin says. AND IT IS
     * OFF UNTIL THE PAGE KNOWS WHAT THE ORDER AS TYPED DOES ("Checking the order": the reading of what was just typed
     * has not come). So the button is on only over lines that say what a press sends, and nothing waits for the press.
     */
    const trade = action === "trade";
    const why: Refused | null = !trade || full || empty ? null : (verdict ?? null);
    const [off, offFolded]: [string | null, boolean] =
        !trade ? [null, false] : full ? ["Order limit reached", false] : amount === 0n ? ["Enter an amount", false] : !priceText ? [asksPrice[0].says, asksPrice[1]] : verdict === undefined ? [CHECKING, false] : [why?.says ?? null, !!why && !!verdictFolded]; // prettier-ignore
    if (off) [goText, goClass] = [off, goClass + " why"];
    // WHAT THE REFUSAL OFFERS (the most that passes, the nearest prices) is the refusal's of the reading in hand: while
    // the page asks about what was typed since, it stands as it stood (the row over the button neither goes nor comes
    // between two keys, and the button under it does not move).
    const offered: Refused | null = !trade || full || empty || off === null ? null : off === CHECKING ? (inHand?.[0] ?? null) : why;
    // WHAT FILLS AN AMOUNT (Max and the parts of it) IS OFF WHERE THE PAGE KNOWS THE PRESS WOULD FILL NOTHING: nobody is
    // signed in, the account could not be read, there is no price yet to ask the most at (the button says which); on
    // the Stop tab there is no position and nothing to sell; or the plugin's refusal of the order as typed says that
    // no amount passes at this price.
    const canFill = canAsk && !offered?.none_passes;
    /** What stands in the room under the button of it: a refusal that offers an amount or a price. */
    const offers = offered && (offered.most !== null || offered.below || offered.above) ? offered : null;

    /**
     * THE ADVANCED FOLD, as the page's order form has it (form.tsx): a limit order's kind (no Lend here) and its
     * time, a market order's worst price and All or nothing. Closed at every load and market; closed, its line says
     * what is set inside it; it opens by itself when the button goes off for a reason whose cause is inside it. A
     * stop has no fold.
     */
    const setInside: string[] =
        type === "limit" ? [kind === "POST_ONLY" ? "Post only" : "", expires === "none" ? "" : expires === "custom" ? `expires ${shortStamp(expiry() ?? 0)}` : `expires in ${(EXPIRIES.find(([v]) => v === expires)?.[1] ?? "").toLowerCase()}`]
        : type === "market" ? [worstTyped && worst && worst !== autoWorst ? `worst price ${px.text(Number(worst))}` : "", whole ? "all or nothing" : ""]
        : []; // prettier-ignore
    const setSays = adv ? [] : setInside.filter((x) => x);
    useEffect(() => {
        if (offFolded) setAdv(true);
    }, [offFolded]);

    /**
     * WHAT A PRESS SENDS IS WHAT THE FORM SAYS AT THE PRESS: the order of the reading in hand, whose figures the lines
     * show and whose worst price the fold shows. Nothing is asked anew between the press and the sending. (The button
     * is on only where there is such a reading, of the order as typed, that would go: the lines before the sending
     * say why not where a press comes without one, and send nothing.)
     */
    // (the loan the order would leave, else the one there is, else the one its side takes: a purchase borrows the quote token)
    const needs = collateralSays(market, does?.owes_token ?? owes?.token ?? (buy ? market.quote.id : market.base.id), page.markets);
    const place = async (): Promise<Answered | null> => {
        if (!reading || !settled) return CHECKING;
        const priced = readPrice;
        if (!priced) return noPrice;
        if (type === "stop") {
            const worstPrice = reading.worstParsed;
            if (!worstPrice) return "Enter a worst price";
            const is = stopKind(side, trigger, P);
            const refused = await page.act(hooks.place_stop({ market: market.id, side, trigger: priced.limit, amount, worst_price: worstPrice.limit, at_least: 0n, auto: true, mode: "MARGIN", kind: is }), STOP_SET[is], needs);
            if (refused) return refused;
            setAmount(""); setTotal(""); props.onPlaced(true); // prettier-ignore
            return null;
        }
        const sent = reading.order, reads = reading.q; // prettier-ignore
        if (!sent || !reads) return CHECKING;
        const [no] = whyNot(reads);
        if (no) return no.says;
        const rests = reads.rests > 0n && reads.rests_at ? { price: reads.rests_at, base: reads.rests } : null;
        const pendingKey = nextKey.current++;
        if (rests) props.onPending({ key: pendingKey, market: market.id, side, ...rests }, pendingKey);
        const done = reads.base > 0n ? `${buy ? "Bought" : "Sold"} ${px.base(reads.base)} ${base}` : "Order placed";
        // (Market: what fits is filled and the rest returned; nothing of it waits.)
        // (COLLECTED, NOT DONE is said as an order that was not placed; the form keeps what was typed: the same press sends it again.
        // A receipt that does not say what became of the order: "Order submitted", and the form is cleared as after any order sent.)
        const refused = await page.act(type === "market" ? hooks.take(market.id, side, sent.amount, sent.limit, reading.atLeast ?? 0n, "MARGIN") : hooks.place_limit({ ...sent, expires: expiry() }), done, needs, "ORDER");
        if (rests) props.onPending(null, pendingKey);
        if (refused) return refused;
        setAmount(""); setTotal(""); setWorstTyped(false); // prettier-ignore
        props.onPlaced(!!rests);
        return null;
    };
    const submit = async () => {
        if (action === "signin") return hooks.sign_in();
        if (action === "add") return props.open({ kind: "move", market: market.id, dir: "in", token: market.quote.id });
        // (The button is off while it has a reason, and the reason is its words: no press comes here with one.)
        if (off !== null) return;
        setMsg("");
        setBusy(true);
        const refused = await place();
        setBusy(false);
        if (refused) setMsg(refused);
    };

    // ---- the lines under the fields
    const rate = (buy ? props.margin?.quote : props.margin?.base)?.rate_ppm ?? null;
    const owedToken = owes ? tokenOf(market, owes.token) : null;
    const after = does && does.owes_token !== null ? tokenOf(market, does.owes_token) : null;
    // (the loan the order repays, and the one it takes: the one place of the two; both at once, seldom, and the second is a line more)
    const repaid = !!does && does.repays > 0n, borrowed = !!does && does.borrows > 0n; // prettier-ignore
    // (a limit order: something of it trades now; something of it waits, or it is not known yet that nothing does)
    const fills = type === "limit" && amount > 0n && !!q && q.base > 0n, rests = type === "limit" && !!parsed && (!q || q.rests > 0n || amount === 0n); // prettier-ignore
    // "FILLS TO" SAYS THE PRICE THE ORDER IS AT, the grid price of the reading in hand, never a figure typed that is
    // no grid price (the page's rule, form.tsx): the order takes the market that far and no further.
    const fillsSays = !parsed ? "—" : parsed.off ? px.rests(parsed.shown) : px.grid(parsed.rests_at);
    // "RESTS AT" IS SAID ONLY WHILE A FIGURE THAT IS NOT A GRID PRICE IS TYPED (the page's rule, form.tsx): with a grid
    // price in the field the line would say the field's own figure a second time. Its place is then kept EMPTY AT THE
    // FOOT of the lines (`.blank`), so that the button stands where it stood when the field takes its grid price.
    const restsSaid = type === "limit" && !atGrid && !!price && (parsedAsked === undefined || !!parsedAsked?.off);
    const restsDrawn = restsSaid && (!fills || rests), restsSays = parsed?.off && rests ? px.rests(parsed.shown) : null; // prettier-ignore
    const spare = type === "limit" && !fills && !restsDrawn;
    const coin = (v: Quantity, t: TokenInfo) => <>{read(v, t)} <Tok t={t} m={market} /></>; // prettier-ignore
    // (what the part of a sale that waits would bring at its price, ROUNDED DOWN: never more than the person receives)
    const restsQuote = q?.rests_at && q.rests > 0n ? quoteFloor(q.rests, q.rests_at) : 0n;
    // YOU PAY IS THE QUOTE'S: what the order takes, as the plugin says it (the trade, the fee, what the pool's protection
    // charges, what rests): no sum of the page's. (You get, of a sale: what it trades for, and what the rest would.)
    const sum = q ? (buy ? q.at_most : q.quote + restsQuote) : 0n;
    // (what the trade is charged, in the token handed over: a purchase the quote token, a sale the base)
    const charged = (atoms: Quantity) => (buy ? <>{px.quote(atoms, px.qp)} <Tok t={market.quote} m={market} /></> : <>{px.base(atoms, px.bp)} <Tok t={market.base} m={market} /></>); // prettier-ignore
    // (under the button: what a press was answered with; not what the button says itself by now, of which only the
    // "Details" of a reading that could not be had stand there)
    // (an account that could not be read: under the button, behind "Details", what failed the read)
    const lostDetails = useMemo(() => (lost?.raw ? { ...lost, text: "" } : null), [lost?.raw]); // eslint-disable-line react-hooks/exhaustive-deps
    const answered: Answered = lost ? (lostDetails ?? "") : msg === off || msg === "" ? (unread && unreadDetails && (off === unread.text || off === CHECKING) ? unreadDetails : "") : msg;
    const level = (ppm: number | null | undefined, holds: boolean, id: string) =>
        features.margin_level && ppm != null ? <LevelBar ppm={ppm} needed={needed} standing={holds ? "ok" : "under"} id={id} after /> : !holds ? <StandingTag st="under" needed={needed} /> : null;
    // (the Stop tab's most, by its field: cut, never rounded up, with its token; a dash where there is none)
    const mostSays = <b id="mmax">{canFill ? <>{upTo(stopMost, market.base)} <Tok t={market.base} m={market} /></> : "—"}</b>;
    // ---- the head's lines (their order is the form's, below: a short phone window has the level and the liq. price first)
    const headLoan = <div key="loan" id="mloan" hidden={folds && !headOpen}><span>Borrowed</span>{owes && owedToken ? <Loan id="mowed" owed={owes.amount} token={owedToken} m={market} ppm={owes.rate_ppm} /> : <NoFigure />}</div>; // prettier-ignore
    // (what the account holds is collateral where a loan stands; with nothing owed it is the account's balance)
    const headBalance = <div key="balance" className="mbal" id="mcoll" hidden={folds && !only && !headOpen}><Balance label={owes ? "Collateral" : "Margin balance"} held={held} market={market} known={!lost && props.answered !== false} only={only} /></div>; // prettier-ignore
    // (the level as a figure where the plugin says one; else that the collateral does not carry the loan, where it does not)
    // prettier-ignore
    const headLevel = owes && features.margin_level && owes.level != null
        ? <LevelRow key="level" className="mrow mpair" ppm={owes.level} needed={needed} st={st} at={owes.at} px={px} opens={asked.get("guide") === "level"}><span>Margin level<GuideSign /></span><span className="mlv"><StandingTag st={st} needed={needed} /><LevelBar ppm={owes.level} needed={needed} standing={st} id="mlevel" bar={st === "ok"} /></span></LevelRow>
        : <div key="level" className="mpair"><span>Margin level</span>{owes && st !== "ok" ? <span className="mlv" id="mlevel" data-standing={st}><StandingTag st={st} needed={needed} /></span> : <NoFigure />}</div>;
    const headLiq = <div key="liq" className="mpair"><span>Liq. price</span>{owes?.at ? <Liq at={owes.at} px={px} warn={st === "near"} id="mliqnow" /> : <NoFigure />}</div>; // prettier-ignore
    return (
        <section className="panel" id="form" data-mode="margin">
            <div className="seg modes" id="modes">
                <button aria-pressed={false} onClick={() => props.setMode("SPOT")}>Spot</button>
                <button aria-pressed={true}>Margin</button>
            </div>
            {/* THE HEAD ALWAYS HAS ITS LINES, in this order, each one line of text (margin.css): Borrowed, the balance's two
                (`#mcoll` holds both), Margin level, Liq. price. A loan opened or paid back, a token that arrives or leaves:
                none adds a line or takes one away, and nothing under the head moves. A line with nothing to say says a
                dim dash (`NoFigure`). ON A PHONE THE LAST TWO (`.mpair`) SHARE ONE LINE where the two fit it, each its
                name and then its figure (`useHeadFit`): they are two lines of the head all the same, side by side.
                IN A SHORT PHONE WINDOW THOSE TWO COME FIRST, WITH THE HEAD'S OWN PRESS (`HeadPress`), and the other
                three stand under them once that press has opened them: closed, the head is that line alone.
                WITH NOTHING OWED such a window's head IS THE BALANCE AND NOTHING ELSE (`data-only`): no line that
                would say a dash, no press. */}
            <div className="mhead" id="mhead" data-standing={st} data-fold={folds && !only ? (headOpen ? "open" : "closed") : undefined} data-only={only ? "balance" : undefined} ref={head}>
                {only ? [headBalance] : folds ? [headLevel, headLiq, <HeadPress key="press" open={headOpen} set={setHeadOpen} />, headLoan, headBalance] : [headLoan, headBalance, headLevel, headLiq]}
            </div>
            <div className="sides">
                <button className="b" aria-pressed={buy} onClick={() => { setSide("BUY"); setMsg(""); setWorstTyped(false); }}>Buy</button>
                <button className="s" aria-pressed={!buy} onClick={() => { setSide("SELL"); setMsg(""); setWorstTyped(false); }}>Sell</button>
            </div>
            <div className="types" ref={kinds}>
                <button aria-pressed={type === "limit"} onClick={() => leaveStop("limit")}>Limit</button>
                <button aria-pressed={type === "market"} onClick={() => leaveStop("market")}>Market</button>
                {/* (a margin order has no stop on a network yet: the Stop tab is the mock-up's) */}
                {stops && <button aria-pressed={type === "stop"} onClick={() => { setType("stop"); setMsg(""); setWorstTyped(false); typed.current = true; setPrice(""); }}>Stop</button>}
                {/* (TRANSFER stands with the kinds of order, drawn as they are, and is none of them: a press opens the account's
                    Transfer dialog over the form, which is as it was when the dialog closes. Signed out there is no account.) */}
                {page.user && <button id="mmove" aria-haspopup="dialog" onClick={() => props.open({ kind: "move", market: market.id, dir: "in" })}>Transfer</button>}
                {/* (ON A PHONE ADVANCED IS A PRESS AT THE END OF THIS ROW, where the row holds it: form.tsx `useFoldInRow`) */}
                {foldInRow && <FoldPress open={adv} says={["Advanced"]} set={setAdv} />}
            </div>
            {/* (ON A PHONE THE PRICE'S LABEL STANDS INSIDE ITS BOX, at the left: form.tsx `PriceLabel`) */}
            {type !== "market" && (
                <label className="fld" id="f-price">
                    {!narrow && <PriceLabel says={type === "stop" ? "When the price reaches" : "Price"} />}
                    <div className="inp">{narrow && <PriceLabel says={type === "stop" ? "When the price reaches" : "Price"} />}<Figure id="price" placeholder="0" value={price} set={typePrice} places={px.typed} {...grid.field} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            <label className={halves ? "fld half" : "fld"} id="f-amount">
                {/* (the Stop tab's most stands by the field it is typed in: the position, or what there is to sell. A limit
                    or a market order's most is said nowhere while the form stands: it is asked at a press of the row below) */}
                <span className="lrow"><span>Amount{halves && <em><Tok t={market.base} m={market} /></em>}</span>{type === "stop" && <span>{buy ? "Position" : "To sell"} {mostSays}</span>}</span>
                <div className="inp"><Figure id="amount" placeholder="0" value={amountText} set={typeAmount} places={px.bp} />{!halves && <em><Tok t={market.base} m={market} /></em>}</div>
            </label>
            {(features.order_most || type === "stop") && (
                <div className="pct">
                    {[25, 50, 75, 100].map((p) => <button key={p} data-pct={p} disabled={!canFill} aria-busy={awaited === p ? true : undefined} onClick={() => fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
                </div>
            )}
            {type !== "stop" && (
                <label className={halves ? "fld half" : "fld"} id="f-total">
                    <span>Total{halves && <em><Tok t={market.quote} m={market} /></em>}</span>
                    <div className="inp"><Figure id="total" placeholder="0" value={total} set={typeTotal} places={px.qp} />{!halves && <em><Tok t={market.quote} m={market} /></em>}</div>
                </label>
            )}
            {/* THE ADVANCED FOLD (the page's own: form.tsx, ex.css): what an order seldom needs. A stop has none: its worst price is part of it. */}
            {type === "stop" && (
                <label className="fld" id="f-worst">
                    <span>Worst price</span>
                    <div className="inp"><Figure id="worst" placeholder="0" value={worstShown} set={(v) => { setWorst(v); setWorstTyped(true); setMsg(""); }} places={px.typed} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            {type !== "stop" && (
                <>
                    {foldInRow ? <FoldSet says={setSays} /> : <FoldPress open={adv} says={["Advanced", ...setSays]} set={setAdv} />}
                    <div id="advbox" hidden={!adv}>
                        {adv && type === "limit" && (
                            <>
                                <div className="fld" id="f-kind">
                                    <span>Order</span>
                                    <div className="kind">
                                        <select id="kind" aria-label="Order" value={kind} onChange={(e) => { setKind(e.target.value as OrderKind); setMsg(""); }}>
                                            <option value="STANDARD">Standard</option>
                                            <option value="POST_ONLY">Post only</option>
                                        </select>
                                        <button className="info" id="kindinfo" aria-label="About these" aria-expanded={info} onClick={() => setInfo(!info)} onBlur={() => setInfo(false)}>i</button>
                                        {info && (
                                            <div id="kindpop" role="note">
                                                <div><b>Standard</b><span>Trades what it can now; the rest waits.</span></div>
                                                <div><b>Post only</b><span>Only waits. Not placed if it would trade now.</span></div>
                                            </div>
                                        )}
                                    </div>
                                </div>
                                <div className="fld" id="f-exp">
                                    <span>Expires</span>
                                    <div className="kind">
                                        <select id="expires" aria-label="Expires" value={expires} onChange={(e) => { setExpires(e.target.value); if (e.target.value === "custom" && !expAt) setExpAt(typedStamp(hooks.now() + 86400)); }}>
                                            {EXPIRIES.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
                                        </select>
                                    </div>
                                    {expires === "custom" && (
                                        <div className="inp" id="f-expat" style={{ marginTop: 8 }}>
                                            <input id="expat" inputMode="numeric" autoComplete="off" placeholder="YYYY-MM-DD HH:MM" aria-label="Expires at" value={expAt} onChange={(e) => setExpAt(dateTyped(e.target.value))} onBlur={() => setExpAt(typedStamp(expiry() ?? hooks.now() + 86400))} />
                                        </div>
                                    )}
                                </div>
                            </>
                        )}
                        {adv && type === "market" && (
                            <>
                                <label className="fld" id="f-worst">
                                    <span>Worst price</span>
                                    <div className="inp"><Figure id="worst" placeholder="0" value={worstShown} set={(v) => { setWorst(v); setWorstTyped(true); setMsg(""); }} places={px.typed} /><em><Tok t={market.quote} m={market} /></em></div>
                                </label>
                                <label className="check" id="f-whole">
                                    <input id="whole" type="checkbox" checked={whole} onChange={(e) => { setWhole(e.target.checked); setMsg(""); }} />
                                    <span>All or nothing</span>
                                </label>
                            </>
                        )}
                    </div>
                </>
            )}
            <div className="sum" id="mlines" ref={lines}>
                {timeSays && <div className="note" id="exp-does">{timeSays.says}{timeSays.whileOpen && <> {timeSays.whileOpen}</>}</div>}
                {/* THE ONE QUESTION, beside an order's time that will ask (the switch is off): as in the Spot form */}
                {timeSays && page.sends === false && <div className="note" id="exp-allow"><Allow /></div>}
                {type === "stop" && parsed && <div className="note" id="stop-does">{stopWords(!buy, "ARMED", true, px.text(px.ratio(parsed.limit)))?.says} {WHILE_THIS_DEVICE}</div>}
                {type !== "stop" && (
                    <>
                        {/* THE LINES HAVE THEIR PLACES, AND THE PLACES ARE THOSE OF THE KIND OF ORDER (Limit or Market), NOT OF ITS
                            FIGURES: the loan the order takes or repays, what is owed after, the margin level after, the Liq. price
                            after; of a limit order where it fills to or where it rests, of a market order its average price; what
                            is paid or got; the fee: SEVEN PLACES OF EITHER KIND. A place with nothing to say says a dim dash
                            (`NoFigure`), and each is one line of text of one height (margin.css). So figures that come, change or
                            go move nothing under the lines: the button stands where it stood. WHAT IS SELDOM THERE has no place
                            (`data-extra`: a loan taken by an order that also repays one; a limit order that fills in part and
                            rests; an order the market fills only in part; a surcharge within the fee): it is a line more INSIDE
                            the same room, which then scrolls (`useHeldLines`). */}
                        {repaid && owedToken && <div id="r-repay"><span>Repays</span><b id="repays">≈ {coin(does.repays, owedToken)} <span className="tail">of your loan</span></b></div>}
                        {/* (a limit order's loan is taken when it is posted, not when it fills: "now"; the rate is said where it is paid, ONCE:
                            at the loan that stands, in the head, and here only of a token the head says no rate of) */}
                        {(borrowed || !repaid) && <div id="r-borrow" data-extra={repaid ? "" : undefined}><span id="l-borrow">{borrowed && does.borrows_now ? "Borrows now" : "Borrows"}</span>{borrowed ? <Loan id="borrows" whole owed={does.borrows} token={paid} m={market} ppm={owes?.token === paid.id ? null : rate} /> : <NoFigure />}</div>}
                        <div id="r-owed"><span>Owed after</span>{does && after && does.owes_after > 0n ? <Loan id="owedafter" near owed={does.owes_after} token={after} m={market} /> : <NoFigure />}</div>
                        <div id="r-after" title={does && q && q.rests > 0n ? WAITS_TIP : undefined}><span>Margin level after</span>{(does && (features.margin_level ? does.level_after != null : !does.holds_after) ? level(does.level_after, does.holds_after, "mafter") : null) ?? <NoFigure />}</div>
                        <div id="r-liq"><span>Liq. price</span>{does?.at_after ? <b id="mliq">≈ {px.text(px.ratio(does.at_after))}</b> : <NoFigure />}</div>
                        {/* (a limit order: where it fills to, or where it rests: the one place of the two; an order that does both, seldom, and where it rests is a line more) */}
                        {fills && <div id="r-fills"><span>Fills to</span><b id="fills">{fillsSays}</b></div>}
                        {restsDrawn && <div id="r-rests" data-extra={fills ? "" : undefined}><span>Rests at</span>{restsSays !== null ? <b id="rests" className="rest">{restsSays}</b> : <NoFigure />}</div>}
                        {/* (an order the market fills only in part, the rest neither waiting nor borrowed: how much of it trades and how much comes back, the quote's own two figures) */}
                        {q && q.base > 0n && q.returned > 0n && (
                            <>
                                <div id="r-part" data-extra=""><span id="l-part">{buy ? "Buys" : "Sells"}</span><b id="part">{px.base(q.base)} <Tok t={market.base} m={market} /></b></div>
                                <div id="r-returned" data-extra=""><span id="l-returned">Returned</span><b id="returned">{px.base(q.returned)} <Tok t={market.base} m={market} /></b></div>
                            </>
                        )}
                        {type === "market" && <div id="r-avg"><span>Avg. price</span>{q && q.base > 0n ? <b id="avg">{px.text(px.ratio(q))}</b> : <NoFigure id="avg" />}</div>}
                        <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span>{amount && q && sum > 0n ? <b id="est">{type === "market" ? "≈ " : ""}{px.quote(sum, px.qp)} <Tok t={market.quote} m={market} /></b> : <NoFigure id="est" />}</div>
                        <FeeLines q={amount ? q : null} rate={market.fee_ppm} write={charged} dash none={<NoFigure />} />
                        {/* (a limit order with a grid price in its field, of which nothing trades now: the place of where it goes, kept empty) */}
                        {spare && <div className="blank" aria-hidden="true" />}
                    </>
                )}
            </div>
            <div className="gobox" id="gobox" ref={kept}>
                {/* NOTHING STANDS BETWEEN THE LINES AND THE BUTTON: the button's place is not of what the plugin says of
                    the order, which the market can change at any instant (an order at the edge of what the account
                    carries is refused at one price and goes at the next). */}
                {/* (the button is of one height whatever it says: words that are no short label, as the reason it is off,
                    take two lines at the most, margin.css `#go .says`; all of them are its tip) */}
                <button id="go" className={goClass} disabled={busy || off !== null || action === "none"} title={off ?? undefined} onClick={() => void submit()}>{off === null && trade && type !== "stop" ? <>{buy ? "Buy " : "Sell "}<Tok t={market.base} m={market} /></> : <span className="says">{goText}</span>}</button>
                {/* THE ROOM UNDER THE BUTTON, always there and of one height (margin.css `#under`): what a refusal offers
                    (the most that passes fills the amount; the nearest prices fill the price) stands in it, on one line;
                    or, where nothing is offered, what the page said of the last press. An offer is of what is typed NOW:
                    while one stands it is shown, and the last press's words keep their room and come back when it goes. */}
                <div id="under">
                    {offers && (
                        <div className="offers" id="offers">
                            {offers.most !== null && <button className="mini" id="o-most" onClick={() => fillAmount(offers.most ?? 0n)}>Max {upTo(offers.most, market.base)} <Tok t={market.base} m={market} /></button>}
                            {offers.most !== null && offers.borrows !== null && offers.borrows > 0n && <span id="o-borrows">borrows {coin(offers.borrows, paid)}</span>}
                            {offers.below && <button className="mini" id="o-below" onClick={() => offerPrice(offers.below!)}>{px.grid(offers.below)}</button>}
                            {offers.above && <button className="mini" id="o-above" onClick={() => offerPrice(offers.above!)}>{px.grid(offers.above)}</button>}
                        </div>
                    )}
                    <div id="msg" role="status" className={calmly(answered) ? "calm" : undefined}><Answer answer={answered} /></div>
                </div>
            </div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------- positions
const BoxIcon = () => <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2"><rect x="8" y="12" width="32" height="26" rx="3" /><path d="M8 20h32M19 27h10" /></svg>; // prettier-ignore

/**
 * THE OPEN POSITIONS: the markets in which the person owes. A margin account that holds collateral and owes nothing is
 * no position: its collateral is shown where the page shows collateral (the margin form's head, the Balances tab).
 * The Positions pane lists these, and the tab's count is of these: one list, asked here by both.
 */
export const openPositions = (positions: Position[]) => positions.filter((p) => p.owes);
/** A row for each market in which the person owes: what the position is, how it stands, and what can be done about it. */
export function MarginPositions(props: { positions: Position[]; orders: Order[]; stops: Stop[]; open: (sheet: MarginSheet) => void }) {
    const page = usePage();
    const owing = openPositions(props.positions);
    // (accounts that could not be read are not "no open position": the pane's mark, and its one button)
    if (page.unread.positions !== null) return <div className="empty"><BoxIcon /><Mark id="unread-positions" text={NOT_AVAILABLE} again={() => page.hooks.refresh()} /></div>;
    if (!owing.length) return <div className="empty" id="nopos"><BoxIcon />No open position</div>;
    return <div id="positions">{owing.map((p) => <PositionRow key={p.market} {...props} position={p} />)}</div>; // prettier-ignore
}
const armed = (stops: Stop[], market: MarketId) => stops.filter((s) => s.market === market && s.mode === "MARGIN" && (s.state === "ARMED" || s.state === "ASK"));

function PositionRow({ position, orders, stops, open }: { position: Position; orders: Order[]; stops: Stop[]; open: (sheet: MarginSheet) => void }) {
    const page = usePage(), { features } = page, id = position.market, m = page.markets.find((x) => x.id === id), owes = position.owes; // prettier-ignore
    const mm = useLive(`mg-mkt:${id}`, () => page.hooks.margin_market(id)) ?? null;
    const worked = useWorked(id);
    if (!m || !owes) return null;
    const px = prices(m), P = px.pool || px.last, needed = mm?.open_margin_ppm ?? 0; // prettier-ignore
    const waiting = orders.filter((o) => o.market === id && o.mode === "MARGIN");
    // (which way, and how much: what is owed says. A long owes the quote token and holds the base; a short owes the base.)
    const long = owes.token === m.quote.id, size = long ? owes.collateral : owes.amount, st = standingOf(owes), t = tokenOf(m, owes.token); // prettier-ignore
    const set = armed(stops, id), sl = set.find((s) => s.kind !== "TAKE_PROFIT"), tp = set.find((s) => s.kind === "TAKE_PROFIT"); // prettier-ignore
    const pl = features.profit ? owes.profit : undefined;
    return (
        <article className="pos" data-pos={id} data-standing={st} data-side={long ? "LONG" : "SHORT"} aria-busy={worked || undefined}>
            <header>
                <b className="pm"><Pair m={m} /></b>
                <span className={"tag " + (long ? "b" : "s")} data-dir>{long ? "Long" : "Short"}</span>
                {/* (a long's size is the collateral it holds, written as what is held is; a short's is what it owes) */}
                <span className="psize" data-size>{long ? holds(size, m.base) : read(size, m.base)} <Tok t={m.base} m={m} /></span>
                {waiting.length > 0 && <span className="tag wait" data-waiting>{waiting.length === 1 ? "1 waiting order" : waiting.length + " waiting orders"}</span>}
                <span className="sp" />
                {pl !== undefined && <ProfitFigure pl={pl} owes={owes} m={m} px={px} price={P} />}
            </header>
            {features.margin_level && owes.level != null
                ? <LevelRow className="plevel" ppm={owes.level} needed={needed} st={st} at={owes.at} px={px}><span>Margin level<GuideSign /></span><LevelBar ppm={owes.level} needed={needed} standing={st} /><StandingTag st={st} needed={needed} /></LevelRow>
                : st !== "ok" && <div className="plevel"><span>Margin level</span><StandingTag st={st} needed={needed} /></div>}
            <div className="pgrid">
                {owes.entry && <div className="stat"><small>Entry price</small><b data-entry>{px.text(px.ratio(owes.entry))}</b></div>}
                <div className="stat"><small>Price</small><b>{px.text(P)}</b></div>
                {/* (with the price a day on under it the cell is two columns wide: its words keep to one line) */}
                {owes.at && <div className={owes.in_a_day ? "stat wide" : "stat"}><small>Liq. price</small><Liq at={owes.at} later={owes.in_a_day} px={px} warn={st === "near"} mark={{ "data-liq": "" }} /></div>}
                {/* (two tokens may be held: the cell is two columns wide, beside what is borrowed, and each amount keeps to one line) */}
                <div className="stat wide"><small>Collateral</small><b data-coll><Held held={position.held} market={m} /></b></div>
                <div className="stat wide"><small>Borrowed</small><Loan owed={owes.amount} token={t} m={m} ppm={owes.rate_ppm} stack mark={{ "data-borrowed": "" }} /></div>
                {features.margin_stops && <div className="stat"><small>Stop loss</small><b data-sl>{sl ? px.text(px.ratio(sl.trigger)) : "—"}</b></div>}
                {features.margin_stops && <div className="stat"><small>Take profit</small><b data-tp>{tp ? px.text(px.ratio(tp.trigger)) : "—"}</b></div>}
            </div>
            {/* a waiting order of the account: what its cancel would pay back of the loan */}
            {waiting.map((o) => {
                const sell = o.side === "SELL";
                // (what its cancel would pay back is the plugin's to say: where it says none of it (null), nothing is said of a repayment, and no nought)
                const back = o.cancel_repays;
                if (back === null || back <= 0n) return null;
                return (
                    <div className="pwait" key={String(o.id)} data-wait={String(o.id)}>
                        <span className="pwo"><span className={"tag " + (sell ? "s" : "b")}>{sell ? "Sell" : "Buy"}</span> <Of>{px.base(sell ? o.remaining : baseFloor(o.remaining, o.price))} <Tok t={m.base} m={m} /></Of> at {px.grid(o.price)}</span>
                        <span className="stat"><small>Cancel repays</small><b data-back>≈ {read(back, t)} <Tok t={t} m={m} /></b></span>
                    </div>
                ); // prettier-ignore
            })}
            <div className="pacts">
                <button className="close" data-close={id} onClick={() => open({ kind: "close", market: id })}>Close</button>
                <button className="ghost" data-add={id} onClick={() => open({ kind: "move", market: id, dir: "in" })}>Add collateral</button>
                <button className="ghost" data-out={id} disabled={!owes.holds} aria-describedby={owes.holds ? undefined : "pwhy" + id} onClick={() => open({ kind: "move", market: id, dir: "out" })}>Withdraw</button>
                {features.margin_stops && <button className="ghost" data-stops={id} onClick={() => open({ kind: "stops", market: id })}>Stop / take profit</button>}
                {!owes.holds && <span className="pwhy" id={"pwhy" + id}>Withdraw: {times(needed)} needed</span>}
            </div>
            {/* (a close of this position is still being worked: the bar along the row's bottom edge, under its buttons; nothing in the row is turned off) */}
            {worked && <i className="pwork" aria-hidden="true" />}
        </article>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- the sheets
export function MarginSheets({ sheet, close, balances }: { sheet: MarginSheet | null; close: () => void; balances: Balance[] }) {
    if (!sheet) return null;
    const k = JSON.stringify(sheet);
    if (sheet.kind === "close") return <CloseSheet key={k} market={sheet.market} close={close} />;
    if (sheet.kind === "stops") return <StopsSheet key={k} market={sheet.market} close={close} />;
    return <TransferSheet key={k} anchor="MARGIN" market={sheet.market} out={sheet.dir === "out"} other={sheet.place} token={sheet.token} close={close} balances={balances} />;
}

/**
 * An ask made from INSIDE a sheet other than by its own button (the Transfer dialog's "Show"): what it answers is said
 * in the sheet's line, where the person is.
 */
const SheetTell = createContext<(answer: Promise<Answered | null>) => void>(() => undefined);

/**
 * The frame of a sheet, as the page's own (dialogs.tsx): while the sheet knows what it would send would be refused
 * its button is off and the reason stands in the sheet's message line (`why`); what a press was answered with stands
 * there before it, until something in the sheet is changed.
 */
function Frame(props: { title: ReactNode; ok: string; /** What is said of a press that was applied (a function: worked out at the receipt, of the receipt; null: nothing is said yet). */ done: string | ((applied: Receipt) => string | null); why?: Answered | null; disabled?: boolean; /** The field the sheet opens with the focus in (its id); absent: where the browser puts it. */ first?: string; /** An amount of the collateral of the loan the sheet is about, for reading (`Page.act`). */ collateral?: (atoms: Quantity) => string; /** What kind of thing the sheet asks of the exchange (`Page.act`). */ asked?: Asked; close: () => void; send: () => Promise<Receipt> | null; children: ReactNode }) {
    const page = usePage();
    const ref = useRef<HTMLDialogElement>(null);
    const [msg, setMsg] = useState<Answered>("");
    const [busy, setBusy] = useState(false);
    const begins = useRef(props.first);
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
        // A SHEET THAT NAMES THE FIELD IT BEGINS AT (the Transfer dialog: its amount) OPENS WITH THE FOCUS THERE, whatever
        // opened it and whatever control stands before the field: what is typed next is the amount.
        const field = begins.current ? d?.querySelector<HTMLElement>("#" + begins.current) : null;
        if (field) return field.focus();
        // ELSE IT OPENS WITH THE FOCUS ON WHAT IS CHOSEN. The browser gives the focus to the sheet's first control;
        // where that is one of a row of choices and not the chosen one (Close: 25%, with All chosen), the focus goes to
        // the chosen one. An engine that draws a ring around what has the focus then draws it around what is chosen.
        const at = document.activeElement;
        if (d && at instanceof HTMLElement && d.contains(at) && at.getAttribute("aria-pressed") === "false") at.parentElement?.querySelector<HTMLElement>(':scope > [aria-pressed="true"]')?.focus();
    }, []);
    const why = props.why ?? null, unread = why !== null && typeof why !== "string"; // prettier-ignore
    /** What a press was answered with, where it is what the line says (a reading that could not be had stands before it). */
    const answer = msg && !unread ? msg : null;
    // (... and takes its place: a press answered while the reading cannot be had was answered with no more than that,
    // and what it was answered with does not come back as the line when the reading is had again)
    useEffect(() => {
        if (unread && msg) setMsg("");
    }, [unread, msg]);
    const go = async () => {
        if (why !== null) return;
        const intent = props.send();
        if (intent === null) return;
        setBusy(true);
        const refused = await page.act(intent, props.done, props.collateral, props.asked);
        setBusy(false);
        if (refused) return setMsg(refused);
        props.close();
    };
    const tell = (answer: Promise<Answered | null>) => void answer.then((refused) => setMsg(refused ?? ""));
    return (
        <SheetTell.Provider value={tell}>
        <dialog id="dlg" className="mdlg" ref={ref} onClose={props.close} onCancel={props.close}>
            <form method="dialog" onSubmit={(e) => { e.preventDefault(); void go(); }} onChange={() => setMsg("")}>
                <h3>{props.title}</h3>
                <div className="body">{props.children}</div>
                <div id="dmsg" role="status" className={answer ? (calmly(answer) ? "calm" : undefined) : why !== null ? "why" : undefined}>{answer ? <Answer answer={answer} /> : why !== null && <Answer answer={why} />}</div>
                <div className="foot">
                    <button type="button" className="ghost" value="no" onClick={props.close}>Cancel</button>
                    <button type="submit" className="primary" id="ok" disabled={busy || props.disabled || why !== null}>{props.ok}</button>
                </div>
            </form>
        </dialog>
        </SheetTell.Provider>
    ); // prettier-ignore
}
const Seg = <T extends string | number>({ id, items, value, set }: { id: string; items: [T, ReactNode][]; value: T; set: (v: T) => void }) => (
    <div className="seg modes" id={id}>
        {items.map(([v, text]) => <button type="button" key={v} data-v={v} aria-pressed={v === value} onClick={() => set(v)}>{text}</button>)}
    </div>
); // prettier-ignore

/**
 * A SHEET OF A POSITION WHOSE ACCOUNT COULD NOT BE READ (`NO_BALANCES`, view.ts): its frame stands, with that as the
 * reason and its button off, and no figure is drawn. It is never gone without a word, and never a sheet of noughts.
 * When the account is read again the sheet is the position's own.
 */
const LostSheet = ({ title, ok, why, close }: { title: ReactNode; ok: string; why: string; close: () => void }) => (
    <Frame title={title} ok={ok} done="" why={noBalances(why)} close={close} send={() => null}>{null}</Frame>
);

/** What an order is given to land in, seconds: its amount is fixed at the press, and the wallet may ask the person first. */
const LANDS = 600;
/**
 * WHAT A SHORT'S CLOSE BUYS OVER WHAT THE READING SAYS IS OWED. What is owed is as of the reading (`as_of`), and
 * interest runs on until the order lands; a loan is paid whole only by at least what is owed THEN. So the whole is
 * bought with the interest that can be charged before it lands: by the plugin's own figure of a day's interest, for
 * the reading's age (in whole spans of `LANDS`, so that the order stands still between a reading and a press) and
 * one span more, and one atom. What that is over what is owed stays in the account, the person's own.
 */
const interestUntilLanded = (owes: Owes, now: Time): Quantity => {
    const span = (Math.ceil(Math.max(0, now - owes.as_of) / LANDS) + 1) * LANDS;
    return (owes.interest_day * BigInt(span) + 86_399n) / 86_400n + 1n;
};
/**
 * A CLOSE SAYS ONE WORD, AND SAYS IT OF THE ACCOUNT AFTER THE CLOSE, never of what an order was expected to do and
 * never of the answer the page happens to hold at the receipt.
 * WHAT THE PAGE HEARS. The receipt names the block the order was applied in. Every answer of the account is stamped
 * with a block, and the plugin says the answer again as it stands at a press, at every block, and AFTER EACH
 * TRANSACTION OF A BLOCK (a node says a block's events a transaction at a time): under one block's number the account
 * may be said more than once, and only the last of them is the block whole. No answer says of itself that it is.
 * THE RULE, over the answers stamped with the receipt's block or a later one, in the order they come (`closeWord`):
 *  - nothing owed: "Position closed", at once;
 *  - a loan stands, under exactly the receipt's block: NOTHING IS SETTLED (the close's own transaction may not be in
 *    that answer yet: another's trade stood before it in the block). The next answer is looked at;
 *  - a loan stands, under a later block: that answer holds all of the receipt's block (blocks come in order, and a
 *    block with nothing in it is said too): what the order did;
 *  - it has no row of the account: what the order did.
 * An answer stamped before the receipt's block shows nothing of the close, whatever it says. The word is said with
 * the receipt where the answers have settled it by then (every answer since the press is kept until the receipt names
 * its block); where they have not, NOTHING IS SAID AT THE RECEIPT, the position's row is marked as being worked
 * (`useWorked`), and the word is said when an answer settles it (the sheet is gone by then, and this still hears
 * until that one). What a later answer says is the Positions pane's to show.
 * THE RECEIPT NAMES NO BLOCK (a host that says none): nothing is claimed of the position from a guess. What the order
 * did is said at the receipt, and never "Position closed" for that press.
 * NO LATER ANSWER IS TO COME (the plugin's word of its source, with every answer, is "not live"; or the account could
 * not be read): nothing is waited for, and a wait ends: what the order did, never "Position closed" of a loan that
 * stands.
 * KNOWN LIMIT: a close that leaves a loan which something else pays whole in the very next block is said as
 * "Position closed" (the first answer of that block is held to be the account as the close left it).
 */
type Told = { /** The block the answer is stamped with. */ block: number; /** Nothing is owed in it (null: it has no row of the account). */ clear: boolean | null };
const closeWord = (told: Told, block: number, did: string): string | null =>
    told.block < block ? null
    : told.clear ? "Position closed"
    : told.clear === null || told.block > block ? did
    : null; // prettier-ignore
/**
 * THE CLOSES STILL BEING WORKED, by market: a close whose receipt has come and whose word has not. The position's row
 * says so (a bar along its bottom edge, under the buttons that were pressed, and `aria-busy`) until the word is said;
 * nothing is turned off by it, and no sentence is added.
 * (Counted: a second close of the same position may be on its way while the first one's word is waited for.)
 */
const closing = new Map<MarketId, number>(), watching = new Set<() => void>(); // prettier-ignore
const work = (id: MarketId, by: 1 | -1) => {
    const n = (closing.get(id) ?? 0) + by;
    if (n > 0) closing.set(id, n);
    else closing.delete(id);
    for (const told of [...watching]) told();
};
const watch = (told: () => void) => (watching.add(told), () => void watching.delete(told));
const useWorked = (id: MarketId): boolean => useSyncExternalStore(watch, () => closing.has(id));
function useClosed(id: MarketId) {
    const page = usePage();
    // `since`: the answers since the press, in the order they came (one said again as it was is kept once); null: no
    // press is on its way. `waits`: the receipt's block and what the order did, while the word is waited for.
    // `live`: the newest answer's word.
    const heard = useRef<{ since: Told[] | null; waits: { block: number; did: string } | null; live: boolean }>({ since: null, waits: null, live: true });
    /** The word is waited for from here on (`next`), or no more (null): the row's mark goes with it. */
    const wait = (next: { block: number; did: string } | null) => {
        const h = heard.current;
        if (!h.waits !== !next) work(id, next ? 1 : -1);
        h.waits = next;
    };
    useEffect(() => {
        const h = heard.current;
        if (!page.user) return;
        let gone = false, stop: (() => void) | null = null; // prettier-ignore
        stop = page.hooks.positions(id)((answer, stamp) => {
            // (an answer that says no block cannot be held against the receipt's)
            if (!stamp) return;
            // AN ACCOUNT THAT COULD NOT BE READ says nothing of the position, and is no answer of its block: as of a
            // source that is not live, nothing is waited for, and what the order did is said.
            const list = unreadOf(answer) === null ? readRows(answer) : null;
            h.live = stamp.live && list !== null;
            const account = list?.find((p) => p.market === id), told: Told | null = list ? { block: stamp.block, clear: account ? !account.owes : null } : null; // prettier-ignore
            if (!h.waits) {
                const last = h.since?.at(-1);
                if (told && h.since && !(last && last.block === told.block && last.clear === told.clear)) h.since.push(told);
                return;
            }
            const word = told && closeWord(told, h.waits.block, h.waits.did);
            // (nothing settled, and a later answer is to come: the wait goes on)
            if (word === null && h.live) return;
            page.toast(word ?? h.waits.did);
            wait(null);
            if (gone) stop?.();
        });
        return () => {
            gone = true;
            if (!h.waits) stop?.();
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [id, page.user]);
    return {
        /** At the press: the answers from here on are kept for the receipt. */
        pressed: () => {
            wait(null);
            heard.current.since = [];
        },
        /**
         * At the receipt, which names `block` (null: none). The word to say now: the one the answers since the press
         * have settled (`closeWord`); `did`, what the order did, where no block is named or nothing is waited for;
         * NULL where the word is waited for: the answer that settles it says it, and the row is marked until then.
         */
        said: (did: string, block: number | null): string | null => {
            const h = heard.current, since = h.since ?? []; // prettier-ignore
            h.since = null;
            if (block === null) return did;
            for (const told of since) {
                const word = closeWord(told, block, did);
                if (word !== null) return word;
            }
            if (!h.live) return did;
            wait({ block, did });
            return null;
        },
    };
}

/** CLOSE: the position is sold (a long) or bought back (a short) at market; what of it repays the loan, and what is left after, as the plugin quotes the order. */
function CloseSheet({ market: id, close }: { market: MarketId; close: () => void }) {
    const page = usePage(), { hooks, settings, features } = page, { m, held, owes, needed, unread: lost } = useAccount(id); // prettier-ignore
    const book = useLive(`mg-cbook:${id}`, () => hooks.book(id)) ?? [];
    const [of, setOf] = useState(100);
    const closed = useClosed(id);
    const px = m ? prices(m) : null;
    const long = !!m && owes?.token === m.quote.id, side: Side = long ? "SELL" : "BUY"; // prettier-ignore
    // THE ORDER'S SIZE.
    // A LONG sells what the account holds of the base token. The sale's fee is handed over with it, out of the same
    // account, and is the market's part of what is handed over (the service's rule): what is sold is the rest. A part
    // is that part of what is held, the fee in it.
    // A SHORT buys back what it owes: a part, that part of the reading; the whole, what is owed when the order lands.
    const sized = (now: Time): Quantity =>
        !m || !owes ? 0n
        : long ? (held.base * BigInt(of) * BigInt(1_000_000 - m.fee_ppm)) / 100_000_000n
        : of === 100 ? owes.amount + interestUntilLanded(owes, now)
        : (owes.amount * BigInt(of) + 99n) / 100n; // prettier-ignore
    const first = sized(hooks.now());
    const best = book.find((l) => l.side === (long ? "BUY" : "SELL"))?.price, ref = px ? (best ? px.num(best) : px.last) : 0; // prettier-ignore
    const worstText = px && ref ? String(+(ref * (long ? 1 - settings.tolerance / 1e6 : 1 + settings.tolerance / 1e6)).toFixed(Math.max(px.decimals, 2))) : "";
    const worst = useLive(`mg-cw:${id}:${side}:${worstText}`, worstText ? () => hooks.parse_price(id, side, worstText) : null);
    const orderOf = (amount: Quantity): OrderInput | null => (worst && amount > 0n ? { market: id, mode: "MARGIN", side, amount, limit: worst.limit, kind: "STANDARD", expires: null, auto: false } : null);
    // THE PLUGIN'S QUOTE IS THE JUDGE of a sale: where it says the order would take more than the account holds (a fee
    // rounded up at more than one price, a charge over the fee), the order is of that much less, and quoted again.
    const asked = orderOf(first);
    const q1 = useLive(`mg-cq:${key(asked)}`, asked ? () => hooks.quote(asked, 0n) : null);
    const over = long && q1 && q1.at_most > held.base ? q1.at_most - held.base : 0n;
    const order = over > 0n ? orderOf(first - over) : asked;
    const q2 = useLive(`mg-cq:${key(order)}`, over > 0n && order ? () => hooks.quote(order, 0n) : null);
    const q = over > 0n ? q2 : q1;
    // (a reading that could not be had, as a failure is said, with what failed it behind Details: the page's sheets' rule)
    const unread = useUnread(`mg-cq:${id}:${side}`, q);
    const refusal = useRefusal(m, m?.base);
    const [, again] = useState(0);
    if (m && lost !== null) return <LostSheet title={<>Close <Pair m={m} /></>} ok="Close position" why={lost} close={close} />;
    if (!m || !px || !owes) return null;
    const b = <Tok t={m.base} m={m} />, qn = <Tok t={m.quote} m={m} />, t = tokenOf(m, owes.token); // prettier-ignore
    const does = q && q.base > 0n ? q.margin : null;
    const clear = !!does && does.owes_after === 0n;
    const why = unread ?? (q && (q.refused || q.base === 0n) ? (refusal(q.refused ?? "nothing done", q.refusal)?.says ?? words("nothing done")) : null);
    /** What the order did, as the forms say it; of a part, that the position is less. */
    const did = of === 100 && q ? `${long ? "Sold" : "Bought"} ${px.base(q.base)} ${tokenLabel(m.base, page.markets, m)}` : "Position reduced";
    const send = () => {
        if (!order) return null;
        // (the sheet stood open while the reading aged a span: the order is sized anew, and the sheet's figures with it, before anything is sent)
        if (sized(hooks.now()) !== first) return again((n) => n + 1), null;
        closed.pressed();
        return hooks.take(id, side, order.amount, order.limit, 0n, "MARGIN");
    };
    return (
        <Frame title={<>Close <Pair m={m} /> {long ? "long" : "short"}</>} ok={of === 100 ? "Close position" : `Close ${of}%`} done={(applied) => closed.said(did, applied.block ?? null)} why={why} disabled={!does} collateral={collateralSays(m, owes.token, page.markets)} asked="ORDER" close={close} send={send}>
            <Seg id="c-part" items={[[25, "25%"], [50, "50%"], [75, "75%"], [100, "All"]]} value={of} set={setOf} />
            <div className="sum">
                <div><span>{long ? "Sells" : "Buys"}</span><b id="c-amount">{q && q.base > 0n ? px.base(q.base) : px.base(order?.amount ?? first)} {b}</b></div>
                <div><span>{long ? "For" : "Pays"}</span><b id="c-for">{q && q.base > 0n ? <>≈ {px.quote(long ? q.quote : q.at_most, 2)} {qn}</> : "—"}</b></div>
                <div><span>Avg. price</span><b id="c-avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>
                <FeeLines q={q} rate={m.fee_ppm} write={(atoms) => <>{long ? px.base(atoms) : px.quote(atoms)} {long ? b : qn}</>} at="c-" dash />
                <div><span>Repays</span><b id="c-repays">{does ? <>≈ {read(does.repays, t, long ? 2 : 0)} <Tok t={t} m={m} /></> : "—"}</b></div>
                {/* (what is left in the account once the loan is paid: the quote token, and what of the base token the order leaves there) */}
                {does && (clear
                    ? <div><span>Comes back</span><b id="c-back"><Of>≈ {read(does.held_after.quote, m.quote, 2)} {qn}</Of>{does.held_after.base > 0n && <> · <Of>{px.base(does.held_after.base)} {b}</Of></>}</b></div>
                    : <div><span>Owed after</span><b id="c-owed">≈ {read(does.owes_after, t)} <Tok t={t} m={m} /></b></div>)}
                {does && !clear && features.margin_level && does.level_after != null && <div><span>Margin level after</span><LevelBar ppm={does.level_after} needed={needed} standing={does.holds_after ? "ok" : "under"} id="c-after" after /></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

/** A press that turns From and To round. */
const SwapIcon = () => (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M5 13V3M2.5 5.5 5 3l2.5 2.5M11 3v10M8.5 10.5 11 13l2.5-2.5" />
    </svg>
);
/** "Show" in a sheet: the wallet is asked to let this app read what it holds, and what it answers is said in the sheet. */
function Show() {
    const page = usePage(), tell = useContext(SheetTell); // prettier-ignore
    return <button type="button" className="mini" id="mv-read" onClick={() => tell(page.read())}>Show</button>;
}
/**
 * TRANSFER: THE ONE DIALOG BY WHICH FUNDS GO FROM ONE PLACE TO ANOTHER, whatever opens it: the wallet, the exchange
 * balance (Spot), and the margin account of a market, each pair either way. Balances' Deposit and Withdraw and the spot
 * form's Deposit open it (wallet to Spot; Spot, or the margin account, to the wallet), as do the margin form's button
 * and its head, a position's two buttons and Balances' Transfer (the margin account and the wallet or Spot). The two
 * places and the token are set by what opened it.
 * "From", "To" and "Amount" stand on one grid, the labels one column and the boxes one width; a press between From
 * and To turns the two round. ONE OF THE TWO PLACES STANDS PLAIN (`anchor`: the margin account, opened from a margin
 * entry; the wallet, opened by Deposit or Withdraw) AND THE OTHER IS A CHOICE OF AT MOST TWO: of a margin account,
 * Wallet | Spot; of the wallet, Spot | the open market's margin account where that market's margin is open and the
 * token is one of its two (`market`), and Spot alone, plain, where it is not. Never a choice of three.
 * THE TOKEN IS THE AMOUNT'S UNIT, and nothing in the dialog names it again: between the wallet and Spot, the token it
 * was opened for; with a margin account as a place, chosen at the amount from the market's two.
 * Under the amount, what the From place has of it ("Available": of the wallet or Spot, the balance; of the margin
 * account, the most that can leave now; each to its last digit, for a figure rounded for reading could say more than
 * is there), and Max, which fills the amount with it. WHAT THE WALLET HAS IS THE WALLET'S TO SAY: where it has not let this app
 * read, "Show" stands for the figure (the wallet's one question) and a transfer goes for the wallet to answer. "SHOW"
 * STANDS ONLY THERE: a wallet that was read and has no line of the token has none of it, and the figure is 0.
 * What a transfer of a margin account repays, what is owed after it, the most that can leave and why it would be
 * refused are the plugin's (`margin_move`). THE BUTTON IS OFF WHILE THE DIALOG KNOWS THE TRANSFER WOULD BE REFUSED,
 * with the reason in its message line: more than the wallet or Spot has; what the plugin says; out of an account
 * whose loan its funds do not carry, that (the reason a position's own button is off with); and, where the From place
 * holds nothing that could go, that ("Nothing in wallet", "Nothing in Spot", "Nothing in Margin": `none`), typed or
 * not. ELSE, WITH NOTHING ENTERED, IT IS OFF AND NO WORDS ARE SAID: an empty field asks for itself, and the line is
 * for what would be refused.
 * THE TURN IS ALWAYS THERE AND ALWAYS TURNS THE TWO ROUND: where the place funds would then leave holds none, or may
 * give none, Available says so and the button is off with its reason in the line, where it is read on any device
 * (nothing of it waits under a pointer). The dialog opens with the focus in the amount, whatever opened it.
 * BALANCES THAT COULD NOT BE READ (`NO_BALANCES`, view.ts): a dash for the figure and the button off with that reason.
 * A transfer from the wallet to Spot rests on the wallet's own figure alone: where the balances could not be read the
 * wallet's own list is asked for it, and where that says it the transfer is as on any day.
 * THE WORD: nothing here says "collateral". Funds in a margin account are collateral only where a loan stands, and
 * the dialog is the same with a loan and without one.
 */
export function TransferSheet({ anchor, market: id, out, other: other0, token: token0, within, open, close, balances }: {
    /** The place that stands plain. */
    anchor: "MARGIN" | "WALLET";
    /** The market whose margin account is a place (null: none is, and the places are the wallet and Spot). */
    market: MarketId | null;
    /** Funds leave the plain place (else they come to it). */
    out: boolean;
    /** The other place and the token it opens with (absent: the dialog's own choice). */
    other?: MoveTo; token?: TokenId;
    /** Between the wallet and Spot: the market it was opened from, whose name for the token is used (absent: as a list of balances names it, `namedIn`), and the market shown. */
    within?: MarketId; open?: Market;
    close: () => void; balances: Balance[];
}) {
    const page = usePage(), { hooks, features } = page, { m, held, owes, needed, unread, answered } = useAccount(id); // prettier-ignore
    const [leaves, setLeaves] = useState(out);
    const [placed, setPlace] = useState<MoveTo | null>(other0 ?? null);
    const [chosen, setToken] = useState<TokenId | null>(token0 ?? null);
    const [text, setText] = useState("");
    /** A margin account is one of the two places. */
    const margin = !!m && (anchor === "MARGIN" || placed === "MARGIN");
    // (the account, or the balances, could not be read: no figure of either, the reason in the line, the button off)
    const lost = noBalances(page.unread.balances ?? (margin ? unread : null));
    // (with a margin account, nothing chosen: out of the account, the token it holds; into it, the quote token)
    const token = !margin || !m ? (chosen ?? 0) : chosen !== null && (chosen === m.base.id || chosen === m.quote.id) ? chosen : anchor === "MARGIN" && leaves && held.base > 0n ? m.base.id : m.quote.id;
    const read0 = balances.find((x) => x.token.id === token);
    // (of a margin account, no place chosen: the exchange balance; into the account, the wallet where the exchange balance has none of the token)
    const other: MoveTo = anchor === "WALLET" ? (margin ? "MARGIN" : "SPOT") : (placed ?? (!leaves && !lost && (read0?.spot ?? 0n) === 0n ? "WALLET" : "SPOT"));
    const from: MoveTo = leaves ? anchor : other, to: MoveTo = leaves ? other : anchor; // prettier-ignore
    // FROM THE WALLET TO SPOT THE TRANSFER RESTS ON WHAT THE WALLET HAS, not on what the exchange holds. Where the
    // balances could not be read the wallet's own list is asked for its figure; where that cannot be had either it is
    // not known: "—", and the button off with that reason (`asking`: the wallet's own list has not answered yet).
    const deposit = from === "WALLET" && to === "SPOT";
    const own = useLive(`fund-own:${page.user}`, lost && deposit ? () => hooks.wallet_tokens : null);
    // WHAT THE WALLET HAS OF A TOKEN THE BALANCES HAVE NO LINE OF. The balances handed down are of the tokens the person
    // holds and the open market's; a token with no line among them is asked for by its number, and its own line says
    // what the wallet has: a figure (0: the wallet was read and has none of it), or null: the wallet has not let this
    // app read. "No line" is never taken for "not read". (`named` undefined: asked, not answered yet.)
    const named = useLive(`mv-line:${page.user}:${token}`, !lost && !read0 && from === "WALLET" && page.user ? () => hooks.balances([token]) : null);
    const line = read0 ?? readRows(named).find((b) => b.token.id === token);
    const row = lost ? (deposit ? own?.find((b) => b.token.id === token) : undefined) : line;
    // (the wallet's own list, read, with no line of the token: the wallet has none of it)
    const wallet = row ? row.wallet : lost && deposit && own ? 0n : null, spot = row?.spot ?? 0n; // prettier-ignore
    const unknown = lost && (!deposit || own === null) ? lost : noBalances(unreadOf(named));
    const asking = (!!lost && deposit && own === undefined) || (!lost && !read0 && from === "WALLET" && !!page.user && named === undefined);
    // (between the wallet and Spot, the token the dialog was opened for is its token for as long as it is open, whatever is read of it since)
    const opened = useRef<TokenInfo | undefined>(undefined);
    const t = margin && m ? tokenOf(m, token) : (row?.token ?? (opened.current?.id === token ? opened.current : undefined) ?? [m?.base, m?.quote, open?.base, open?.quote].find((x) => x?.id === token));
    const v = t ? parseAmount(text, t.precision) : 0n;
    const quote = useLive(`mg-mv:${page.user}:${id}:${token}:${v}:${from}:${to}`, margin && m && page.user ? () => hooks.margin_move(m.id, token, v, from, to) : null);
    const refusal = useRefusal(m, t);
    if (!t || (anchor === "MARGIN" && !m)) return null;
    if (!margin) opened.current = t;
    // (from the wallet into a margin account the move's quote says what the deposit does to the account, the amount taken
    // to arrive; what the wallet has is the wallet's to say, and whether it is enough is judged here, where it is known)
    const available: Quantity | null = unknown || asking ? null : from === "WALLET" ? wallet : from === "SPOT" ? spot : (quote?.most ?? null);
    const no = margin && quote ? refusal(quote.refused, quote.refusal) : null;
    const under = owes && !owes.holds ? `Margin level under ${times(needed)}` : null;
    // NOTHING TO TRANSFER: what the From place is known to hold of what could go from it (null: not known). Of a margin
    // account, of either of its market's two tokens; between the wallet and Spot, of the dialog's token. (Spot has a
    // line of every token it holds: no line, none. The wallet says a token it was asked for: the dialog's own.)
    const has = (x: TokenId): Quantity | null => {
        if (unknown || asking) return null;
        if (from === "MARGIN") return m && answered ? (x === m.base.id ? held.base : held.quote) : null;
        if (x === token) return from === "WALLET" ? wallet : spot;
        const r = balances.find((b) => b.token.id === x);
        return from === "WALLET" ? (r?.wallet ?? null) : (r?.spot ?? 0n);
    };
    const none = (margin && m ? [m.base.id, m.quote.id] : [token]).every((x) => has(x) === 0n) ? `Nothing in ${from === "WALLET" ? "wallet" : from === "SPOT" ? "Spot" : "Margin"}` : null;
    const why =
        unknown ??
        (from === "MARGIN" && under ? under
        : none ? none
        : v === 0n ? null
        : from === "WALLET" && wallet !== null && v > wallet ? "Not enough in wallet"
        : margin ? (no?.says ?? null)
        : from === "WALLET" ? null
        : v > spot ? "Not enough balance" : null); // prettier-ignore
    const does = margin && quote && !quote.refused && v > 0n ? quote : null, owed = m && owes ? tokenOf(m, owes.token) : null; // prettier-ignore
    const send = () =>
        v === 0n ? null
        : from === "WALLET" ? hooks.deposit(token, v, to === "MARGIN" ? "MARGIN" : "SPOT", to === "MARGIN" && m ? m.id : null, false)
        : from === "SPOT" ? (to === "MARGIN" && m ? hooks.to_margin(m.id, token, v) : hooks.withdraw(token, v))
        : !m ? null
        : to === "WALLET" ? hooks.withdraw_margin(m.id, token, v) : hooks.to_spot(m.id, token, v); // prettier-ignore
    const says = (p: MoveTo) => (p === "WALLET" ? "Wallet" : p === "SPOT" ? "Spot" : <>Margin {m && <Pair m={m} />}</>);
    const choices: MoveTo[] = anchor === "MARGIN" ? ["WALLET", "SPOT"] : m ? ["SPOT", "MARGIN"] : ["SPOT"];
    const chooses = choices.length > 1
        ? <Seg id="mv-place" items={choices.map((p): [MoveTo, ReactNode] => [p, says(p)])} value={other} set={(p) => { setPlace(p); setText(""); }} />
        : <span className="place" id="mv-spot">{says(other)}</span>; // prettier-ignore
    const stands = <span className="place" id={anchor === "MARGIN" ? "mv-margin" : "mv-wallet"}>{says(anchor)}</span>; // prettier-ignore
    // (opened from a row of Balances, the token is named as the row names it: `namedIn`)
    const unit = <Tok t={t} m={within === undefined ? namedIn(t, open, page.markets) : page.markets.find((x) => x.id === within)} />;
    return (
        <Frame title="Transfer" ok="Transfer" done="Transferred" why={why} disabled={v === 0n || asking || (margin && !quote)} first="mv-amt" collateral={m && owes ? collateralSays(m, owes.token, page.markets) : undefined} asked="TRANSFER" close={close} send={send}>
            <div className="tgrid" id="mv" data-from={from} data-to={to}>
                <span className="lbl" id="mv-l-from">From</span>
                <div id="mv-from">{leaves ? stands : chooses}</div>
                <button type="button" className="swap" id="mv-swap" aria-label="Swap From and To" title="Swap From and To" onClick={() => { setLeaves(!leaves); setText(""); }}><SwapIcon /></button>
                <span className="lbl" id="mv-l-to">To</span>
                <div id="mv-to">{leaves ? chooses : stands}</div>
                <label className="lbl" htmlFor="mv-amt">Amount</label>
                <div className="tamt">
                    <div className="inp"><Figure id="mv-amt" placeholder="0" value={text} set={setText} places={t.precision} />{!margin && <em id="mv-unit">{unit}</em>}</div>
                    {margin && m && <Seg id="mv-token" items={[[m.quote.id, <Tok key="q" t={m.quote} m={m} />], [m.base.id, <Tok key="b" t={m.base} m={m} />]]} value={token} set={(x) => { setToken(x); setText(""); }} />}
                </div>
                {from === "WALLET" && wallet === null && !unknown && !asking
                    ? <div className="avail" id="mv-r-avail"><span>Available</span><Show /></div>
                    : (available !== null || unknown || asking) && <div className="avail" id="mv-r-avail"><span>Available</span><b id="mv-avail">{available === null ? "—" : exact(available, t.precision)}</b><button type="button" className="mini" id="mv-max" disabled={!available} onClick={() => setText(fieldText(available ?? 0n, t.precision))}>Max</button></div>}
            </div>
            {margin && m && (
                <div className="sum">
                    {does && does.repays > 0n && <div><span>Repays</span><b id="mv-repays">≈ {read(does.repays, t)} <Tok t={t} m={m} /> of your loan</b></div>}
                    {does && owed && does.owes_after > 0n && does.repays > 0n && <div><span>Owed after</span><b id="mv-owed">≈ {read(does.owes_after, owed)} <Tok t={owed} m={m} /></b></div>}
                    {features.margin_level && owes && (does ? does.level_after : owes.level) != null && <div><span>{does ? "Margin level after" : "Margin level"}</span><LevelBar ppm={(does ? does.level_after : owes.level) ?? 0} needed={needed} standing={(does ? does.holds_after : owes.holds) ? "ok" : "under"} id="mv-after" after={!!does} /></div>}
                </div>
            )}
        </Frame>
    ); // prettier-ignore
}

/** STOP LOSS and TAKE PROFIT of a position (`features.margin_stops`: the mock-up's): each a price at which the app sends the closing order, fill or return. */
function StopsSheet({ market: id, close }: { market: MarketId; close: () => void }) {
    const page = usePage(), { hooks, settings } = page, { m, held, owes, unread: lost } = useAccount(id); // prettier-ignore
    const stops = useLive(`mg-stops:${page.user}:${id}`, () => hooks.stops(id)) ?? [];
    const px = m ? prices(m) : null, P = px ? px.pool || px.last : 0; // prettier-ignore
    const long = !!m && owes?.token === m.quote.id, side: Side = long ? "SELL" : "BUY"; // prettier-ignore
    const set = armed(stops, id), had = { STOP: set.find((s) => s.kind !== "TAKE_PROFIT"), TAKE_PROFIT: set.find((s) => s.kind === "TAKE_PROFIT") }; // prettier-ignore
    const field = (s: Stop | undefined) => (s && px ? String(+px.ratio(s.trigger).toFixed(Math.max(px.decimals, 2))) : "");
    // (null: not touched; what is set already stands in the field)
    const [typed, setTyped] = useState<{ STOP: string | null; TAKE_PROFIT: string | null }>({ STOP: null, TAKE_PROFIT: null });
    const text = { STOP: typed.STOP ?? field(had.STOP), TAKE_PROFIT: typed.TAKE_PROFIT ?? field(had.TAKE_PROFIT) };
    const slRead = useLive(`mg-sl:${id}:${side}:${text.STOP}`, text.STOP ? () => hooks.parse_price(id, side, text.STOP) : null);
    const tpRead = useLive(`mg-tp:${id}:${side}:${text.TAKE_PROFIT}`, text.TAKE_PROFIT ? () => hooks.parse_price(id, side, text.TAKE_PROFIT) : null);
    if (m && lost !== null) return <LostSheet title={<>Stop / take profit · <Pair m={m} /></>} ok="Set" why={lost} close={close} />;
    if (!m || !px || !owes) return null;
    const b = <Tok t={m.base} m={m} />, q = <Tok t={m.quote} m={m} />; // prettier-ignore
    // the closing order: a long sells what the account holds of the base token (its fee with it), a short buys back what it owes
    const amount = long ? (held.base * 1_000_000n) / BigInt(1_000_000 + 2 * m.fee_ppm) : owes.amount;
    const kinds: StopKind[] = ["STOP", "TAKE_PROFIT"], reads = { STOP: slRead, TAKE_PROFIT: tpRead }; // prettier-ignore
    const changed = kinds.filter((k) => typed[k] !== null && typed[k] !== field(had[k]));
    // a stop loss is on the losing side of the price, a take profit on the winning side: else it would be sent at once
    const wrong = kinds.find((k) => text[k] && Number(text[k]) > 0 && stopKind(side, Number(text[k]), P) !== k);
    const why = wrong ? `${wrong === "STOP" ? "Stop loss" : "Take profit"}: ${(wrong === "STOP") === long ? "under" : "over"} ${px.text(P)}` : null;
    // (a price typed that is none: the button is off, and nothing is said of it)
    const none = kinds.some((k) => text[k] && reads[k] === null);
    const send = () => {
        if (!changed.length || kinds.some((k) => text[k] && !reads[k])) return null;
        return (async (): Promise<Receipt> => {
            let last: Receipt = { state: "APPLIED", id: null, refused: null };
            for (const k of changed) {
                const old = had[k], price = reads[k]; // prettier-ignore
                if (old) last = await hooks.cancel_stop(old.id);
                if (last.state !== "APPLIED") return last;
                if (!text[k] || !price) continue;
                const at = price.limit, by = BigInt(side === "BUY" ? 1_000_000 + settings.tolerance : 1_000_000 - settings.tolerance); // prettier-ignore
                last = await hooks.place_stop({ market: id, side, trigger: at, amount, worst_price: { quote: at.quote * by, base: at.base * 1_000_000n }, at_least: 0n, auto: true, mode: "MARGIN", kind: k });
                if (last.state !== "APPLIED") return last;
            }
            return last;
        })();
    };
    const at = (k: StopKind) => (
        <label className="fld" key={k}>
            <span>{k === "STOP" ? "Stop loss" : "Take profit"}</span>
            <div className="inp"><Figure id={k === "STOP" ? "st-sl" : "st-tp"} placeholder="—" value={text[k]} set={(v) => setTyped({ ...typed, [k]: v })} places={px.typed} /><em>{q}</em></div>
        </label>
    ); // prettier-ignore
    return (
        <Frame title={<>Stop / take profit · <Pair m={m} /></>} ok="Set" done="Set" why={why} disabled={!changed.length || none} close={close} send={send}>
            {at("STOP")}
            {at("TAKE_PROFIT")}
            <div className="sum">
                <div><span>{long ? "Sells" : "Buys"}</span><b id="st-amount">{px.base(amount)} {b}</b></div>
                <div><span>Price</span><b>{px.text(P)}</b></div>
                <div className="note" id="st-while">{long ? "sells" : "buys"} when the price is reached, {WHILE_THIS_DEVICE}</div>
            </div>
        </Frame>
    ); // prettier-ignore
}

/**
 * OPEN ORDERS: under a waiting order of the Margin account, what its cancel would pay back of the loan (`repays`: the
 * plugin's `cancel_repays`). Nothing where it would pay back none.
 */
export function OrderLoanRow({ order, repays, span }: { order: Order; repays: Repays | null; span: number }) {
    if (!repays) return null;
    return (
        <tr className="oloan" data-loan={String(order.id)}>
            <td colSpan={span}>
                <div className="oline">
                    <span />
                    <span data-repays={String(order.id)}>Cancel repays <b>{repays.drawn}</b></span>
                </div>
            </td>
        </tr>
    ); // prettier-ignore
}
/**
 * OPEN ORDERS: what cancelling (`of` "claim": collecting) a waiting order of the Margin account pays back of the
 * loan NOW, as the plugin says it, in the token owed. Null: nothing (not of the Margin account, or nothing is owed).
 * `drawn`: for the order's row; `words`: for the notice of the cancel, the token by the same short name.
 */
export type Repays = { words: string; drawn: ReactNode };
export function cancelRepays(order: Order, market: Market, positions: Position[], markets: Market[], of: "cancel" | "claim" = "cancel"): Repays | null {
    const owes = positions.find((p) => p.market === market.id)?.owes, back = of === "cancel" ? order.cancel_repays : order.claim_repays; // prettier-ignore
    if (order.mode !== "MARGIN" || !owes || back === null || back <= 0n) return null;
    const t = tokenOf(market, owes.token), amount = "≈ " + read(back, t); // prettier-ignore
    return { words: `${amount} ${tokenLabel(t, markets, market)}`, drawn: <Of>{amount} <Tok t={t} m={market} /></Of> };
}
/** For the Balances tab: what the open market's margin account holds of a token (the wallet's figure), or nothing where it is not one of its two. */
export function marginOf(market: Market, positions: Position[], token: TokenInfo): bigint | null {
    const held = positions.find((p) => p.market === market.id)?.held ?? NOTHING;
    return token.id === market.base.id ? held.base : token.id === market.quote.id ? held.quote : null;
}
