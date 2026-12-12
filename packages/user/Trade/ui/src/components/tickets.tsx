// The tickets: one for every action of the service. A ticket says in a
// line what pressing will do, and after the press what happened, in the
// service's own outcome (a command resolves when its transaction was
// applied; what it changed arrives by events and is drawn by the lists).
import { useCallback, useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { MOST_CLAIMS, NEAR_CAP, ORDER_CAP } from "@/lib/funds";
import { type EstLevel, type Estimate, estimateTake, mostBuyable, mostSellable } from "@/lib/estimate";
import { amountTyped, amountWords, atomsOf, baseFor, gridPrice, priceNumber, priceWords, quoteCeil, quoteFloor } from "@/lib/num";
import { lineOf } from "@/lib/history";
import { type Activity, KIND_WORDS, type Order, type Wallet } from "@/lib/plugin";
import { needsUser, refusalWords } from "@/lib/words";

import { OrdersList, timeWords } from "./lists";

/** Where the wallet leads back to after its question: this page, the funds ticket, THE MARKET THAT WAS OPEN. */
export const backPath = (market: number): string => (market ? `/?funds=back&market=${market}` : "/?funds=back");

type Outcome = { ok?: string; problem?: string; need?: { app: string; sentence: string; hop: string } };

/** Runs one command at a time and keeps what became of it. */
export const useCommand = (trade: Trade) => {
    const [busy, setBusy] = useState(false);
    const [outcome, setOutcome] = useState<Outcome>({});
    const run = useCallback(
        async (command: () => Promise<{ block: number } | boolean>, done = "Done.") => {
            setBusy(true);
            setOutcome({});
            try {
                await command();
                setOutcome({ ok: done });
                return true;
            } catch (e) {
                const need = needsUser(e);
                setOutcome(need ? { need } : { problem: refusalWords(e) });
                return false;
            } finally {
                setBusy(false);
            }
        },
        [],
    );
    const said = (
        <>
            {outcome.ok && (
                <p className="trade-ok" role="status">
                    {outcome.ok}
                </p>
            )}
            {outcome.problem && (
                <p className="trade-problem" role="alert">
                    {outcome.problem}
                </p>
            )}
            {outcome.need && (
                <div className="trade-need" role="alert">
                    <p>{outcome.need.sentence}</p>
                    <p>Your wallet asks you first. You come back here afterwards; press the same button again.</p>
                    <button type="button" className="trade-button" onClick={() => trade.plugin.proceed(outcome.need!)}>
                        Go to your wallet
                    </button>
                </div>
            )}
        </>
    );
    return { busy, run, said, clear: () => setOutcome({}), say: (ok: string) => setOutcome({ ok }) };
};

const Field = ({ id, label, value, onChange, unit, placeholder }: { id: string; label: string; value: string; onChange: (v: string) => void; unit?: string; placeholder?: string }) => (
    <label className="trade-field" htmlFor={id}>
        <span>{label}</span>
        <span className="trade-input">
            <input id={id} inputMode="decimal" autoComplete="off" value={value} placeholder={placeholder ?? "0"} onChange={(e) => onChange(e.target.value)} />
            {unit && <em>{unit}</em>}
        </span>
    </label>
);

export const tokensOf = (trade: Trade, market?: number) => {
    const m = market ? trade.store.markets.get(market) : trade.store.market();
    const base = m ? trade.store.tokens.get(m.base) : undefined;
    const quote = m ? trade.store.tokens.get(m.quote) : undefined;
    return { m, pb: base?.precision ?? 0, pq: quote?.precision ?? 0, bl: base?.label ?? "base", ql: quote?.label ?? "quote" };
};

/** The levels of a side as the estimate reads them, best first. */
const levelsOf = (trade: Trade, side: 0 | 1): EstLevel[] => {
    const s = trade.store.sides[side];
    const out: EstLevel[] = [];
    for (const key of s.keys) {
        const row = s.rows.get(key);
        if (row) out.push({ m: row.m, x: row.x, remaining: BigInt(row.remaining) });
    }
    return out;
};

const TICKET_DRAFT = "trade:ticket-draft";
type TicketDraft = { market: number; side: 0 | 1; mode: "now" | "price"; amount: string; price: string; rest: boolean };
/** The ticket as it was left in this tab (kept across a reload; nothing of an account's is in it). */
const readTicket = (): TicketDraft | null => {
    try {
        const kept = JSON.parse(sessionStorage.getItem(TICKET_DRAFT) ?? "null");
        return kept && typeof kept.amount === "string" && typeof kept.price === "string" ? kept : null;
    } catch {
        return null;
    }
};
const keepTicket = (draft: TicketDraft | null) => {
    try {
        if (draft && (draft.amount || draft.price)) sessionStorage.setItem(TICKET_DRAFT, JSON.stringify(draft));
        else sessionStorage.removeItem(TICKET_DRAFT);
    } catch {
        // (Where a tab keeps nothing the ticket is simply empty after a reload.)
    }
};

/**
 * What a take did, in the service's own figures: the account's `activity` entry of the take in the block the
 * command was applied in (base, quote, fee, and the order that rests or 0). It comes by its event, which may be a
 * moment behind the command's answer: waited for, for a second at most.
 */
const takeEntry = (trade: Trade, market: number, block: number): Promise<Activity | null> =>
    new Promise((done) => {
        const find = () => trade.store.activity.find((a) => (a.kind === 8 || a.kind === 9) && a.market === market && (block === 0 || a.block === block)) ?? null;
        const had = find();
        if (had) return done(had);
        let frames = 0;
        const off = trade.store.onFlush(() => {
            const got = find();
            if (got || ++frames > 60) {
                off();
                clearTimeout(timer);
                done(got);
            }
        });
        const timer = setTimeout(() => {
            off();
            done(find());
        }, 1000);
    });

/** Buy or sell: now (take) or at a price of the person's (place). */
export const OrderTicket = ({ trade, picked, onFunds }: { trade: Trade; picked: { m: number; x: number; n: number } | null; onFunds?: () => void }) => {
    useStorePart(trade.store, (d) => d.pool || d.funds || d.ordersMoved || d.orders.length > 0 || d.levelsMoved[0] || d.levelsMoved[1] || d.levels[0].length > 0 || d.levels[1].length > 0);
    const { m, pb, pq, bl, ql } = tokensOf(trade);
    const kept = useRef(readTicket());
    const draft = kept.current && kept.current.market === (m?.id ?? 0) ? kept.current : null;
    const [side, setSide] = useState<0 | 1>(draft?.side ?? 0);
    const [mode, setMode] = useState<"now" | "price">(draft?.mode ?? "now");
    const [amount, setAmount] = useState(draft?.amount ?? "");
    const [price, setPrice] = useState(draft?.price ?? "");
    const [rest, setRest] = useState(draft?.rest ?? false);
    const { busy, run, said, clear, say } = useCommand(trade);
    const marketId = m?.id ?? 0;

    // A press on a level of the book: its price, and the ticket that rests an order there.
    useEffect(() => {
        if (picked) {
            setPrice(String(priceNumber(picked.m, picked.x, pb, pq)));
            setMode("price");
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [picked?.n]);
    // The ticket as it stands is kept for this tab: a reload brings it back.
    useEffect(() => {
        if (marketId) keepTicket({ market: marketId, side, mode, amount, price, rest });
    }, [marketId, side, mode, amount, price, rest]);

    if (!m) return null;
    const buying = side === 0;
    const [x, y] = [BigInt(m.pool_base), BigInt(m.pool_quote)];
    const poolPrice = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * 10 ** (pb - pq) : 0;
    // A buyer's price is rounded down to the grid, a seller's up: never worse than typed.
    const typedPrice = Number(price.replace(/,/g, ""));
    const grid = price.trim() === "" ? null : gridPrice(typedPrice, pb, pq, !buying);
    const gridWords = grid ? priceWords(priceNumber(grid.m, grid.x, pb, pq)) : "";
    // What the amount is of: base, except a resting buy order, which offers quote.
    const offersQuote = mode === "price" && buying;
    const read = amount.trim() === "" ? null : atomsOf(amount, offersQuote ? pq : pb);
    const atoms = read && "atoms" in read ? read.atoms : "";

    // What there is to spend: a buy spends the quote token, a sell the base. THE ONE BALANCE (lib/funds.ts).
    const spends = buying ? m.quote : m.base;
    const available = trade.store.usable(spends).total;
    // The side a take trades against, best first, as far as the page holds it.
    const against = (): [EstLevel[], boolean] => [levelsOf(trade, buying ? 1 : 0), trade.store.sides[buying ? 1 : 0].more];

    // 25 / 50 / 75 / 100% of the balance, as the amount; never more than the part with the fee counted
    // (Amendment 16, R7: the fee is in what is PAID, on top).
    // - an order that waits ("At my price"): the part itself; a waiting order pays no fee;
    // - a sell "Now": the most base whose amount and 0.1% fee together are within the part, exactly;
    // - a buy "Now": the most base that the part pays for, fee included, by the estimate (about).
    const partOf = (percent: number): string => {
        const part = (available * BigInt(percent)) / 100n;
        if (mode === "price") return amountTyped(`${part}`, buying ? pq : pb);
        if (!buying) return amountTyped(`${mostSellable(part)}`, pb);
        const [levels, more] = against();
        return amountTyped(`${mostBuyable(part, grid, x, y, levels, more)}`, pb);
    };

    let line = "";
    let problem = read && "problem" in read ? read.problem : "";
    if (price.trim() !== "" && !grid) problem = "That price is outside the market's range.";
    if (mode === "price" && price.trim() === "") problem ||= amount ? "Give a price." : "";
    // THE ESTIMATE of a take: what would fill, at what average price, the fee, what is left or rests.
    let est: Estimate | null = null;
    const rows: [string, string, string][] = [];
    if (!problem && atoms) {
        if (mode === "now") {
            const [levels, more] = against();
            est = estimateTake(side, BigInt(atoms), grid, x, y, levels, more);
            const e = est;
            const average = e.base > 0n ? priceWords((Number(e.quote) / Number(e.base)) * 10 ** (pb - pq)) : "—";
            if (e.base === 0n) {
                line = grid ? `Nothing would trade ${buying ? "at or under" : "at or over"} ${gridWords} right now.` : "Nothing would trade right now.";
                if (grid && rest) line += " All of it would wait as an order at that price.";
            } else {
                line = buying
                    ? `Buys ${amountWords(`${e.base}`, pb)} ${bl} now for about ${amountWords(`${e.pays}`, pq)} ${ql}, the 0.1% fee included.`
                    : `Sells ${amountWords(`${e.base}`, pb)} ${bl} now for about ${amountWords(`${e.quote}`, pq)} ${ql}; the 0.1% fee, ${amountWords(`${e.fee}`, pb)} ${bl}, is paid on top.`;
                if (grid) line += buying ? ` Never above ${gridWords}.` : ` Never below ${gridWords}.`;
            }
            rows.push(["pay", "You pay, about", `${amountWords(`${e.pays}`, buying ? pq : pb)} ${buying ? ql : bl}`]);
            rows.push(["get", "You get, about", `${amountWords(`${e.gets}`, buying ? pb : pq)} ${buying ? bl : ql}`]);
            rows.push(["average", "Average price", `${average} ${ql}`]);
            rows.push(["fee", "Fee (0.1%, in what you pay)", `${amountWords(`${e.fee}`, buying ? pq : pb)} ${buying ? ql : bl}`]);
            if (e.base > 0n) rows.push(["from", "From the pool · from orders", `${amountWords(`${e.poolBase}`, pb)} · ${amountWords(`${e.base - e.poolBase}`, pb)} ${bl}`]);
            if (e.left > 0n) {
                if (grid && rest && e.stopped !== "legs") {
                    const waits = buying ? `${amountWords(`${quoteCeil(e.left, grid)}`, pq)} ${ql}` : `${amountWords(`${e.left}`, pb)} ${bl}`;
                    rows.push(["rests", `Waits as an order at ${gridWords}`, waits]);
                } else rows.push(["left", e.stopped === "limit" ? "Not filled (your price stops it)" : "Not filled", `${amountWords(`${e.left}`, pb)} ${bl}, not charged`]);
            }
            const need = e.pays + (grid && rest && e.left > 0n && e.stopped !== "legs" ? (buying ? quoteCeil(e.left, grid) : e.left) : 0n);
            if (trade.user && need > available) problem = `That needs about ${amountWords(`${need}`, buying ? pq : pb)} ${buying ? ql : bl}; you have ${amountWords(`${available}`, buying ? pq : pb)}.`;
        } else if (grid) {
            const offered = BigInt(atoms);
            const would = buying ? baseFor(offered, grid) : quoteFloor(offered, grid);
            line = buying ? `Waits to buy ${bl} at ${gridWords}, spending ${amountWords(atoms, pq)} ${ql}.` : `Waits to sell ${amountWords(atoms, pb)} ${bl} at ${gridWords}.`;
            rows.push(["pay", "You offer", `${amountWords(atoms, buying ? pq : pb)} ${buying ? ql : bl}`]);
            rows.push(["get", "If all of it fills, you get", `${amountWords(`${would}`, buying ? pb : pq)} ${buying ? bl : ql}`]);
            rows.push(["fee", "Fee", "None for an order that waits"]);
            if (trade.user && offered > available) problem = `That needs ${amountWords(atoms, buying ? pq : pb)} ${buying ? ql : bl}; you have ${amountWords(`${available}`, buying ? pq : pb)}.`;
        }
    }
    const short = problem.startsWith("That needs");
    const ready = !!atoms && (!problem || short) && (mode === "now" || !!grid) && !!trade.user && !busy;
    const send = async () => {
        const [sentSide, sentRest, sentAmount, sentGrid] = [side, !!grid && rest, BigInt(atoms || "0"), grid];
        let receipt = { block: 0 };
        const ok = await run(
            async () =>
                (receipt =
                    mode === "now"
                        ? await trade.plugin.call("take", { market: m.id, side, amount: atoms, limit_m: grid ? grid.m : 0, limit_x: grid ? grid.x : 0, rest: !!grid && rest })
                        : await trade.plugin.call("place", { market: m.id, side, m: grid!.m, x: grid!.x, amount: atoms })),
            mode === "now" ? (sentSide === 0 ? "Bought. What was filled is in your balance; anything left over was not charged." : "Sold. What was filled is in your balance; anything left over was not charged.") : "Your order is in the book.",
        );
        if (!ok) return;
        setAmount("");
        if (mode !== "now") return;
        // WHAT THE TAKE DID, in the service's figures (its own history entry): said in place of the general line.
        const entry = await takeEntry(trade, m.id, receipt.block);
        if (entry) say(takeWords(entry, sentSide, sentAmount, sentRest, sentGrid ? priceWords(priceNumber(sentGrid.m, sentGrid.x, pb, pq)) : "", { pb, pq, bl, ql }));
    };

    return (
        <section className="trade-card" id="ticket" aria-label="Buy or sell">
            <div className="trade-tabs" role="tablist">
                <button type="button" role="tab" id="side-buy" aria-selected={buying} className={buying ? "on trade-bid" : ""} onClick={() => (setSide(0), clear())}>
                    Buy {bl}
                </button>
                <button type="button" role="tab" id="side-sell" aria-selected={!buying} className={!buying ? "on trade-ask" : ""} onClick={() => (setSide(1), clear())}>
                    Sell {bl}
                </button>
            </div>
            <div className="trade-tabs trade-tabs-small" role="tablist">
                <button type="button" role="tab" id="mode-now" aria-selected={mode === "now"} className={mode === "now" ? "on" : ""} onClick={() => (setMode("now"), clear())}>
                    Now
                </button>
                <button type="button" role="tab" id="mode-price" aria-selected={mode === "price"} className={mode === "price" ? "on" : ""} onClick={() => (setMode("price"), clear())}>
                    At my price
                </button>
            </div>
            {trade.user && (
                <p className="trade-line trade-available" id="ticket-available">
                    <span>
                        Available in your trading balance: {amountWords(`${available}`, buying ? pq : pb)} {buying ? ql : bl}
                    </span>
                    {onFunds && (
                        <button type="button" className="trade-link" id="open-funds" onClick={onFunds}>
                            Deposit / Withdraw
                        </button>
                    )}
                </p>
            )}
            <Field id="ticket-amount" label={offersQuote ? "Spend" : buying ? "Buy" : "Sell"} value={amount} onChange={setAmount} unit={offersQuote ? ql : bl} />
            {trade.user && available > 0n && (
                <span className="trade-pills trade-parts" role="group" aria-label="Part of your balance" id="ticket-parts">
                    {[25, 50, 75, 100].map((part) => (
                        <button key={part} type="button" className="trade-pill" data-part={part} onClick={() => setAmount(partOf(part))}>
                            {part}%
                        </button>
                    ))}
                </span>
            )}
            <Field id="ticket-price" label={mode === "now" ? (buying ? "At most (optional)" : "At least (optional)") : "Price"} value={price} onChange={setPrice} unit={`${ql} per ${bl}`} placeholder={priceWords(poolPrice)} />
            {mode === "now" && (
                <label className="trade-check">
                    <input id="ticket-rest" type="checkbox" checked={rest} disabled={!grid} onChange={(e) => setRest(e.target.checked)} /> Leave what is not filled as an order
                </label>
            )}
            <p className={short ? "trade-line trade-warn" : "trade-line"} id="ticket-line">
                {problem || line || (trade.user ? "Type an amount." : "Sign in to trade.")}
            </p>
            {rows.length > 0 && (
                <dl className="trade-estimate" id="estimate" data-pays={est ? `${est.pays}` : ""} data-gets={est ? `${est.gets}` : ""} data-fee={est ? `${est.fee}` : ""} data-left={est ? `${est.left}` : ""}>
                    {rows.map(([key, label, value]) => (
                        <div key={key} data-row={key}>
                            <dt>{label}</dt>
                            <dd>{value}</dd>
                        </div>
                    ))}
                    {est?.partial && <p className="trade-line">The book goes on past what is shown here: more may fill.</p>}
                </dl>
            )}
            <button type="button" id="ticket-send" className={`trade-button ${buying ? "trade-button-buy" : "trade-button-sell"}`} disabled={!ready} onClick={() => void send()}>
                {busy ? "Sending…" : mode === "now" ? (buying ? `Buy ${bl}` : `Sell ${bl}`) : buying ? "Place buy order" : "Place sell order"}
            </button>
            {said}
        </section>
    );
};

/**
 * What a take did, in a person's words, from its own history entry. A take whose rest was asked for and NOT placed
 * succeeded all the same (note 3 to Amendment 15, point 66): "the rest was not placed", never an error.
 */
export const takeWords = (entry: Activity, side: number, asked: bigint, rest: boolean, limitWords: string, t: { pb: number; pq: number; bl: string; ql: string }): string => {
    const [base, quote, fee] = [BigInt(entry.base), BigInt(entry.quote), BigInt(entry.fee)];
    const left = asked > base ? asked - base : 0n;
    const parts: string[] = [];
    if (base > 0n) {
        parts.push(
            side === 0
                ? `Bought ${amountWords(`${base}`, t.pb)} ${t.bl} for ${amountWords(`${quote + fee}`, t.pq)} ${t.ql} (fee ${amountWords(`${fee}`, t.pq)} ${t.ql} included).`
                : `Sold ${amountWords(`${base}`, t.pb)} ${t.bl} for ${amountWords(`${quote}`, t.pq)} ${t.ql} (fee ${amountWords(`${fee}`, t.pb)} ${t.bl} on top).`,
        );
    } else parts.push("Nothing was traded.");
    if (left > 0n) {
        if (entry.order) parts.push(`The rest, ${amountWords(`${left}`, t.pb)} ${t.bl}, waits as an order${limitWords ? ` at ${limitWords}` : ""}.`);
        else if (rest) parts.push(`The rest, ${amountWords(`${left}`, t.pb)} ${t.bl}, was not placed as an order and was not charged.`);
        else parts.push(`${amountWords(`${left}`, t.pb)} ${t.bl} was not filled and was not charged.`);
    }
    return parts.join(" ");
};

/** The user's orders in the open market: how each stands, Cancel on each, and "Cancel all orders". */
export const OrdersPanel = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.ordersMoved);
    const { run, said } = useCommand(trade);
    const busy = useRef(0);
    const [asking, setAsking] = useState(false);
    const { store, plugin } = trade;
    const count = store.orderIds.length;
    const onCancel = useCallback(
        (order: Order) => {
            if (busy.current) return;
            busy.current = order.id;
            // (An order that was filled, or that the exchange settled, a moment before the cancel: the cancel is no error and the row goes either way.)
            void run(() => plugin.call("cancel", { order: order.id }), "Order cancelled. What it held is in your balance.").finally(() => {
                busy.current = 0;
            });
        },
        [run, plugin],
    );
    const cancelAll = () => {
        setAsking(false);
        if (busy.current) return;
        busy.current = -1;
        void run(() => cancelEvery(plugin, store.marketId), "All your orders in this market are cancelled. What they held is in your balance.").finally(() => {
            busy.current = 0;
        });
    };
    const more = () => void plugin.call("more_orders", {}).then((page) => ((store.moreOrders = page.more), store.addOrders(page.orders)));
    return (
        <div>
            {count === 0 ? (
                <p className="trade-line">No orders in this market. “At my price” places one.</p>
            ) : (
                <div className="trade-row trade-row-order trade-head">
                    <span>Side</span>
                    <span className="trade-price">Price</span>
                    <span className="trade-num">Filled and left</span>
                    <span className="trade-status">Status</span>
                    <span />
                </div>
            )}
            <OrdersList store={store} onCancel={onCancel} busy={busy} />
            {store.moreOrders && (
                <button type="button" className="trade-link" onClick={more}>
                    More orders
                </button>
            )}
            {/* Only near the most an account may have (Amendment 15, P4): how many there are, over every market where they are all held. */}
            {(store.wholeOrders ? store.orders.size : count) >= NEAR_CAP && !store.moreOrders && (
                <p className="trade-line" id="orders-count">
                    {store.wholeOrders ? store.orders.size : count} of {ORDER_CAP} orders: an account can have {ORDER_CAP} open at a time.
                </p>
            )}
            {count > 0 &&
                (asking ? (
                    <p className="trade-line" id="cancel-all-ask" role="alertdialog" aria-label="Cancel all orders?">
                        Cancel {count === 1 ? "your order" : `all ${count} orders`} in this market? What they hold goes back to your balance.{" "}
                        <button type="button" className="trade-link" id="cancel-all-yes" onClick={cancelAll}>
                            Yes, cancel {count === 1 ? "it" : "them"}
                        </button>{" "}
                        <button type="button" className="trade-link" id="cancel-all-no" onClick={() => setAsking(false)}>
                            No
                        </button>
                    </p>
                ) : (
                    <button type="button" className="trade-link" id="cancel-all" onClick={() => setAsking(true)}>
                        Cancel all orders
                    </button>
                ))}
            {said}
        </div>
    );
};

/**
 * "Cancel all orders" of a market (0: of every market): the service's one action where it has it; else the plugin
 * sends the cancels, sixteen to a transaction, and is asked again until none is left (at most 256 orders: sixteen rounds).
 */
export const cancelEvery = async (plugin: Trade["plugin"], market: number) => {
    let last = { block: 0, cancelled: 0, left: 0 };
    for (let round = 0; round < ORDER_CAP / MOST_CLAIMS; round++) {
        last = await plugin.call("cancel_all", { market });
        if (last.left === 0 || last.cancelled === 0) break;
    }
    return last;
};

const DRAFT = "trade:deposit-draft";
/** The deposit that was being made when the wallet asked, if the page was just entered from there (`/?funds=back`). */
const readDraft = (): { token: number; amount: string } | null => {
    try {
        if (!new URLSearchParams(location.search).has("funds")) return null;
        const kept = JSON.parse(sessionStorage.getItem(DRAFT) ?? "null");
        return kept && typeof kept.token === "number" && typeof kept.amount === "string" ? kept : null;
    } catch {
        return null;
    }
};

/** Balances at the exchange beside the wallet's, with deposit and withdraw. */
export const FundsPanel = ({ trade, initial }: { trade: Trade; initial?: number }) => {
    useStorePart(trade.store, (d) => d.funds || d.pool || d.ordersMoved || d.orders.length > 0);
    const { store, plugin } = trade;
    const { m } = tokensOf(trade);
    // (The open market's two tokens, what the account holds here, and the token asked for.)
    const ids = [...new Set([...(m ? [m.base, m.quote] : []), ...store.balances.keys(), ...(initial ? [initial] : [])])];
    // What was typed is kept across the visit to the wallet (it asks on a page of its own): nothing is lost by leaving.
    const draft = useRef<{ token: number; amount: string } | null>(readDraft());
    const [token, setToken] = useState(draft.current?.token ?? initial ?? 0);
    const [amount, setAmount] = useState(draft.current?.amount ?? "");
    const [back, setBack] = useState(!!draft.current);
    const [wallets, setWallets] = useState<Map<number, Wallet>>(new Map());
    const { busy, run, said } = useCommand(trade);
    const chosen = ids.includes(token) ? token : (ids[0] ?? 0);
    const info = store.tokens.get(chosen);
    const read = amount.trim() === "" ? null : atomsOf(amount, info?.precision ?? 0);
    const atoms = read && "atoms" in read ? read.atoms : "";
    const idsKey = ids.join(",");
    const block = store.block;

    // The wallet's side: asked when the tab opens and after a command of this ticket; never for a visitor.
    const readWallets = useCallback(async () => {
        const next = new Map<number, Wallet>();
        for (const id of idsKey.split(",").filter(Boolean).map(Number)) {
            try {
                next.set(id, await plugin.call("wallet", { token: id }));
            } catch {
                // The wallet's figure is an extra: without it the row shows a dash.
            }
        }
        setWallets(next);
    }, [plugin, idsKey]);
    useEffect(() => {
        if (trade.user) void readWallets();
    }, [trade.user, readWallets]);

    const act = (what: "deposit" | "withdraw") => {
        setBack(false);
        if (what === "deposit") sessionStorage.setItem(DRAFT, JSON.stringify({ token: chosen, amount }));
        return send(what);
    };
    const send = (what: "deposit" | "withdraw") =>
        run(() => (what === "deposit" ? plugin.call("deposit", { token: chosen, amount: atoms, back: backPath(trade.store.marketId) }) : plugin.call("withdraw", { token: chosen, amount: atoms })), what === "deposit" ? "Deposited." : "Withdrawn to your wallet.").then((ok) => {
            if (ok) setAmount("");
            if (ok) sessionStorage.removeItem(DRAFT);
            void readWallets();
        });
    const asks = [...wallets.values()].some((w) => w.state === "ask");
    void block;
    return (
        <div id="funds">
            <div className="trade-row trade-row-3 trade-head">
                <span>Token</span>
                <span className="trade-num">To trade with</span>
                <span className="trade-num">In your wallet</span>
            </div>
            {ids.map((id) => {
                const t = store.tokens.get(id);
                const w = wallets.get(id);
                // THE ONE BALANCE: what is held plus what the account's orders have earned (lib/funds.ts). The split is a detail, under the pointer.
                const one = store.usable(id);
                return (
                    <div key={id} className="trade-row trade-row-3" data-token={id}>
                        <span>{t?.label ?? `#${id}`}</span>
                        <span className="trade-num" data-here data-stored={`${one.stored}`} title={one.fromOrders > 0n ? `Of which ${amountWords(`${one.fromOrders}`, t?.precision ?? 0)} from your filled orders${store.wholeOrders ? "" : " in this market"}` : undefined}>
                            {amountWords(`${one.total}`, t?.precision ?? 0)}
                        </span>
                        <span className="trade-num">{w?.state === "granted" ? amountWords(w.balance, t?.precision ?? 0) : "—"}</span>
                    </div>
                );
            })}
            {[...wallets.values()].flatMap((w) =>
                w.waiting.map((row) => (
                    <p key={`${w.token}/${row.tag}`} className="trade-need">
                        A withdrawal of {amountWords(row.amount, store.tokens.get(w.token)?.precision ?? 0)} {store.tokens.get(w.token)?.label} waits in your wallet: you have not accepted this token yet.{" "}
                        <button type="button" className="trade-link" disabled={busy} onClick={() => void run(() => plugin.call("collect", { token: w.token, tag: row.tag, amount: row.amount, back: backPath(trade.store.marketId) }), "Collected.").then(readWallets)}>
                            Collect it
                        </button>
                    </p>
                )),
            )}
            {asks && (
                <button type="button" className="trade-link" id="grant-wallet" disabled={busy} onClick={() => void run(() => plugin.call("grant_wallet", {}), "Your wallet balance is shown.").then(readWallets)}>
                    Show my wallet balance
                </button>
            )}
            <div className="trade-form">
                <label className="trade-field" htmlFor="funds-token">
                    <span>Token</span>
                    <select id="funds-token" value={chosen} onChange={(e) => setToken(Number(e.target.value))}>
                        {ids.map((id) => (
                            <option key={id} value={id}>
                                {store.tokens.get(id)?.label ?? `#${id}`}
                            </option>
                        ))}
                    </select>
                </label>
                <Field id="funds-amount" label="Amount" value={amount} onChange={setAmount} unit={info?.label} />
                {/* "Max": everything that can be withdrawn as the page sees it. If more became possible meanwhile, the rest simply stays. */}
                <button type="button" className="trade-link" id="funds-max" disabled={store.usable(chosen).total === 0n} onClick={() => setAmount(amountTyped(`${store.usable(chosen).total}`, info?.precision ?? 0))}>
                    Max: {amountWords(`${store.usable(chosen).total}`, info?.precision ?? 0)} {info?.label}
                </button>
                <p className="trade-line" id="funds-line">
                    {read && "problem" in read ? read.problem : back ? "Back from your wallet. Press Deposit to finish." : "Deposit moves tokens from your wallet to trade with. Withdraw sends them back."}
                </p>
                <div className="trade-two">
                    <button type="button" id="funds-deposit" className="trade-button" disabled={!atoms || busy} onClick={() => void act("deposit")}>
                        Deposit
                    </button>
                    <button type="button" id="funds-withdraw" className="trade-button trade-button-quiet" disabled={!atoms || busy} onClick={() => void act("withdraw")}>
                        Withdraw
                    </button>
                </div>
                {said}
            </div>
        </div>
    );
};

/** The user's history here: read when the tab is opened; new lines come by their event. */
export const ActivityPanel = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.activity);
    const { store, plugin } = trade;
    const { m, pb, pq, bl, ql } = tokensOf(trade);
    const [rows, setRows] = useState<Activity[]>([]);
    const [next, setNext] = useState("");
    const [failure, setFailure] = useState("");
    // (How many entries had come by events when the list was read: the plugin joins those into its answer.)
    const [at, setAt] = useState(store.activityCount);
    const market = m?.id ?? 0;
    const read = useCallback(
        async (after: string) => {
            try {
                const count = store.activityCount;
                const page = await plugin.call("history", { market, after });
                // Deposits and withdrawals are kept under market 0 (A11): the newest of them, once.
                const funds = after || market === 0 ? { rows: [] } : await plugin.call("history", { market: 0, after: "" });
                if (!after) setAt(count);
                setRows((held) => (after ? [...held, ...page.rows] : [...page.rows, ...funds.rows]));
                setNext(page.next);
            } catch (e) {
                setFailure(refusalWords(e));
            }
        },
        [plugin, store, market],
    );
    useEffect(() => {
        if (trade.user) void read("");
    }, [trade.user, read]);
    const words = (a: Activity): string => {
        if (a.kind <= 1) {
            const t = store.tokens.get(a.token);
            return `${amountWords(a.amount, t?.precision ?? 0)} ${t?.label ?? `#${a.token}`}`;
        }
        const parts = [];
        if (a.base !== "0") parts.push(`${amountWords(a.base, pb)} ${bl}`);
        if (a.quote !== "0") parts.push(`${amountWords(a.quote, pq)} ${ql}`);
        return parts.join(" · ") || "—";
    };
    const all = [...store.activity.slice(0, Math.max(0, store.activityCount - at)).filter((a) => a.market === market || a.market === 0), ...rows];
    // (A list that holds a kind 9 is of a build that says a take's side by its kind.)
    const sees = (list: Activity[]) => (store.sendsNine ||= list.some((a) => a.kind === 9));
    return (
        <div id="activity">
            {failure && <p className="trade-problem">{failure}</p>}
            {all.length === 0 && <p className="trade-line">Nothing yet in this market.</p>}
            {all.map((a, i) => (
                <div key={i} className="trade-row trade-row-history">
                    <span>{a.kind === 8 || a.kind === 9 ? lineOf(a, sees(all)).what : (KIND_WORDS[a.kind] ?? "—")}</span>
                    <span className="trade-num">{words(a)}</span>
                    {/* The block's time (Amendment 12, D1); an entry that came by its event a moment ago, or a build without it: none yet. */}
                    <span className="trade-time" data-time={a.time || 0}>
                        {a.time ? timeWords(a, store.clock()) : ""}
                    </span>
                </div>
            ))}
            {next && (
                <button type="button" className="trade-link" onClick={() => void read(next)}>
                    Older
                </button>
            )}
        </div>
    );
};
