// The tickets: one for every action of the service. A ticket says in a
// line what pressing will do, and after the press what happened, in the
// service's own outcome (a command resolves when its transaction was
// applied; what it changed arrives by events and is drawn by the lists).
import { useCallback, useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { MOST_CLAIMS, NEAR_CAP, ORDER_CAP } from "@/lib/funds";
import { amountTyped, amountWords, atomsOf, ceilDiv, gridPrice, priceNumber, priceWords } from "@/lib/num";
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
    return { busy, run, said, clear: () => setOutcome({}) };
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

const tokensOf = (trade: Trade) => {
    const m = trade.store.market();
    const base = m ? trade.store.tokens.get(m.base) : undefined;
    const quote = m ? trade.store.tokens.get(m.quote) : undefined;
    return { m, pb: base?.precision ?? 0, pq: quote?.precision ?? 0, bl: base?.label ?? "base", ql: quote?.label ?? "quote" };
};

/** Buy or sell: now (take) or at a price of the person's (place). */
export const OrderTicket = ({ trade, picked }: { trade: Trade; picked: { m: number; x: number; n: number } | null }) => {
    useStorePart(trade.store, (d) => d.pool || d.funds || d.ordersMoved || d.orders.length > 0);
    const { m, pb, pq, bl, ql } = tokensOf(trade);
    const [side, setSide] = useState<0 | 1>(0);
    const [mode, setMode] = useState<"now" | "price">("now");
    const [amount, setAmount] = useState("");
    const [price, setPrice] = useState("");
    const [rest, setRest] = useState(false);
    const { busy, run, said, clear } = useCommand(trade);

    // A press on a level of the book: its price, and the ticket that rests an order there.
    useEffect(() => {
        if (picked) {
            setPrice(String(priceNumber(picked.m, picked.x, pb, pq)));
            setMode("price");
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [picked?.n]);

    if (!m) return null;
    const buying = side === 0;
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

    // 25 / 50 / 75 / 100% of it, as the amount. Exact where the field is in the token spent (a sell; a buy order's
    // "Spend"). A buy "Now" is typed in the base token and paid in quote: the part of the balance is turned into
    // base at the pool's price with the fee and a little room taken off (about), so that it does not ask for more
    // than there is; the service's own figures decide.
    const partOf = (percent: number): string => {
        const part = (available * BigInt(percent)) / 100n;
        if (!buying || offersQuote) return amountTyped(`${part}`, buying ? pq : pb);
        const price = Number(m.pool_base) > 0 ? Number(m.pool_quote) / Number(m.pool_base) : 0;
        const base = price > 0 ? BigInt(Math.floor((Number(part) / price) * 0.99)) : 0n;
        return amountTyped(`${base}`, pb);
    };

    let line = "";
    let problem = read && "problem" in read ? read.problem : "";
    if (price.trim() !== "" && !grid) problem = "That price is outside the market's range.";
    if (mode === "price" && price.trim() === "") problem ||= amount ? "Give a price." : "";
    if (!problem && atoms) {
        if (mode === "now") {
            const about = priceWords((Number(atoms) / 10 ** pb) * poolPrice);
            line = buying ? `Buys ${amountWords(atoms, pb)} ${bl} now, for about ${about} ${ql} plus 0.1%.` : `Sells ${amountWords(atoms, pb)} ${bl} now, for about ${about} ${ql}; the 0.1% fee is paid in ${bl}.`;
            if (grid) line += buying ? ` Never above ${gridWords}.` : ` Never below ${gridWords}.`;
            if (grid && rest) line += " What is left waits as an order at that price.";
        } else if (grid) {
            line = buying ? `Waits to buy ${bl} at ${gridWords}, spending ${amountWords(atoms, pq)} ${ql}.` : `Waits to sell ${amountWords(atoms, pb)} ${bl} at ${gridWords}.`;
        }
    }
    const ready = !!atoms && !problem && (mode === "now" || !!grid) && !!trade.user && !busy;
    const send = () =>
        run(
            () =>
                mode === "now"
                    ? trade.plugin.call("take", { market: m.id, side, amount: atoms, limit_m: grid ? grid.m : 0, limit_x: grid ? grid.x : 0, rest: !!grid && rest })
                    : trade.plugin.call("place", { market: m.id, side, m: grid!.m, x: grid!.x, amount: atoms }),
            // (A take may fill in part, or only rest an order: the page is not told the figures; the lists show them.)
            mode === "now" ? (buying ? "Bought. What was filled is in your balance; anything left over was not charged." : "Sold. What was filled is in your balance; anything left over was not charged.") : "Your order is in the book.",
        ).then((ok) => ok && setAmount(""));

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
            <Field id="ticket-amount" label={offersQuote ? "Spend" : buying ? "Buy" : "Sell"} value={amount} onChange={setAmount} unit={offersQuote ? ql : bl} />
            <Field id="ticket-price" label={mode === "now" ? (buying ? "At most (optional)" : "At least (optional)") : "Price"} value={price} onChange={setPrice} unit={`${ql} per ${bl}`} placeholder={priceWords(poolPrice)} />
            {mode === "now" && (
                <label className="trade-check">
                    <input id="ticket-rest" type="checkbox" checked={rest} disabled={!grid} onChange={(e) => setRest(e.target.checked)} /> Leave what is not filled as an order
                </label>
            )}
            {trade.user && available > 0n && (
                <span className="trade-pills" role="group" aria-label="Part of your balance" id="ticket-parts">
                    {[25, 50, 75, 100].map((part) => (
                        <button key={part} type="button" className="trade-pill" data-part={part} onClick={() => setAmount(partOf(part))}>
                            {part}%
                        </button>
                    ))}
                </span>
            )}
            {trade.user && (
                <p className="trade-line" id="ticket-available">
                    Available in your trading balance: {amountWords(`${available}`, buying ? pq : pb)} {buying ? ql : bl}
                </p>
            )}
            <p className="trade-line" id="ticket-line">
                {problem || line || (trade.user ? "Type an amount." : "Sign in to trade.")}
            </p>
            <button type="button" id="ticket-send" className={`trade-button ${buying ? "trade-button-buy" : "trade-button-sell"}`} disabled={!ready} onClick={() => void send()}>
                {busy ? "Sending…" : mode === "now" ? (buying ? `Buy ${bl}` : `Sell ${bl}`) : buying ? "Place buy order" : "Place sell order"}
            </button>
            {said}
        </section>
    );
};

/** The user's orders: how each stands, Cancel on each, and "Cancel all orders". */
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
            // (An order that was filled a moment before the cancel is settled by the service, and the cancel is no error: the row goes either way.)
            void run(() => plugin.call("cancel", { order: order.id }), "Order cancelled. What it held is in your balance.").finally(() => {
                busy.current = 0;
            });
        },
        [run, plugin],
    );
    // "Cancel all orders": the service's one action where it has it; else the plugin sends the cancels, sixteen
    // to a transaction, and is asked again until none is left (at most 256 orders: sixteen rounds).
    const cancelAll = () => {
        setAsking(false);
        if (busy.current) return;
        busy.current = -1;
        void run(async () => {
            let last = { block: 0, cancelled: 0, left: 0 };
            for (let round = 0; round < ORDER_CAP / MOST_CLAIMS; round++) {
                last = await plugin.call("cancel_all", {});
                if (last.left === 0 || last.cancelled === 0) break;
            }
            return last;
        }, "All your orders in this market are cancelled. What they held is in your balance.").finally(() => {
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
            {/* Only near the most an account may have (Amendment 15, P4): how many there are. */}
            {count >= NEAR_CAP && !store.moreOrders && (
                <p className="trade-line" id="orders-count">
                    {count} of {ORDER_CAP} orders: an account can have {ORDER_CAP} open at a time.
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
export const FundsPanel = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.funds || d.pool || d.ordersMoved || d.orders.length > 0);
    const { store, plugin } = trade;
    const { m } = tokensOf(trade);
    const ids = [...new Set([...(m ? [m.base, m.quote] : []), ...store.balances.keys()])];
    // What was typed is kept across the visit to the wallet (it asks on a page of its own): nothing is lost by leaving.
    const draft = useRef<{ token: number; amount: string } | null>(readDraft());
    const [token, setToken] = useState(draft.current?.token ?? 0);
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
                        <span className="trade-num" data-here data-stored={`${one.stored}`} title={one.fromOrders > 0n ? `Of which ${amountWords(`${one.fromOrders}`, t?.precision ?? 0)} from your filled orders` : undefined}>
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

/** The pool: what the user's shares are worth, join and leave; a new market where there is none. */
export const PoolPanel = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.funds || d.pool);
    const { store, plugin } = trade;
    const { m, pb, pq, bl, ql } = tokensOf(trade);
    const [add, setAdd] = useState("");
    const [out, setOut] = useState("");
    const { busy, run, said } = useCommand(trade);
    if (!m) return <NewMarket trade={trade} />;
    const [x, y, t, fx, fy] = [m.pool_base, m.pool_quote, m.shares, m.fee_base, m.fee_quote].map(BigInt);
    const mine = BigInt(store.shares.get(m.id) ?? "0");
    const part = (v: bigint, shares: bigint) => (t > 0n ? (v * shares) / t : 0n);
    // Joining: the base typed gives the shares; the quote and the pot's part follow (A1), rounded up.
    const addRead = add.trim() === "" ? null : atomsOf(add, pb);
    const shares = addRead && "atoms" in addRead && x > 0n ? (BigInt(addRead.atoms) * t) / x : 0n;
    const cost = shares > 0n ? [ceilDiv(x * shares, t) + ceilDiv(fx * shares, t), ceilDiv(y * shares, t) + ceilDiv(fy * shares, t)] : [0n, 0n];
    const percent = Number(out);
    const leaving = out.trim() !== "" && percent > 0 && percent <= 100 ? (percent === 100 ? mine : (mine * BigInt(Math.round(percent * 100))) / 10000n) : 0n;
    return (
        <div id="pool-panel">
            <p className="trade-line" id="pool-mine">
                {mine > 0n
                    ? `Your part of the pool: ${amountWords(`${part(x + fx, mine)}`, pb)} ${bl} and ${amountWords(`${part(y + fy, mine)}`, pq)} ${ql}, fees earned included.`
                    : "Put both tokens in the pool and earn the 0.1% fee of every trade."}
            </p>
            <div className="trade-form">
                <Field id="pool-add" label="Add" value={add} onChange={setAdd} unit={bl} />
                <p className="trade-line">{addRead && "problem" in addRead ? addRead.problem : shares > 0n ? `Takes ${amountWords(`${cost[0]}`, pb)} ${bl} and ${amountWords(`${cost[1]}`, pq)} ${ql} from your balance.` : `Both tokens go in, at the pool's price.`}</p>
                <button type="button" id="pool-join" className="trade-button" disabled={shares <= 0n || busy || !trade.user} onClick={() => void run(() => plugin.call("join", { market: m.id, shares: `${shares}` }), "You joined the pool.").then((ok) => ok && setAdd(""))}>
                    Join the pool
                </button>
            </div>
            {mine > 0n && (
                <div className="trade-form">
                    <Field id="pool-out" label="Take out" value={out} onChange={setOut} unit="% of your part" placeholder="100" />
                    <p className="trade-line">{leaving > 0n ? `Gives you ${amountWords(`${part(x + fx, leaving)}`, pb)} ${bl} and ${amountWords(`${part(y + fy, leaving)}`, pq)} ${ql}.` : "From 1 to 100."}</p>
                    <button type="button" id="pool-leave" className="trade-button trade-button-quiet" disabled={leaving <= 0n || busy} onClick={() => void run(() => plugin.call("leave", { market: m.id, shares: `${leaving}` }), "You left the pool.").then((ok) => ok && setOut(""))}>
                        Leave the pool
                    </button>
                </div>
            )}
            {said}
            <details className="trade-more">
                <summary>New market</summary>
                <NewMarket trade={trade} />
            </details>
        </div>
    );
};

/** `create`: two tokens by their numbers and the first reserves, from the user's balance here. */
export const NewMarket = ({ trade }: { trade: Trade }) => {
    const { plugin } = trade;
    const [base, setBase] = useState("");
    const [quote, setQuote] = useState("");
    const [x0, setX0] = useState("");
    const [y0, setY0] = useState("");
    const [info, setInfo] = useState<{ pb: number; pq: number; bl: string; ql: string } | null>(null);
    const { busy, run, said } = useCommand(trade);
    const [b, q] = [Number(base), Number(quote)];
    useEffect(() => {
        let live = true;
        setInfo(null);
        if (!(b > 0 && q > 0 && b !== q)) return;
        void Promise.all([plugin.call("token", { id: b }), plugin.call("token", { id: q })]).then(
            ([tb, tq]) => live && setInfo({ pb: tb.precision, pq: tq.precision, bl: tb.label, ql: tq.label }),
            () => undefined,
        );
        return () => {
            live = false;
        };
    }, [plugin, b, q]);
    const rx = info && x0.trim() ? atomsOf(x0, info.pb) : null;
    const ry = info && y0.trim() ? atomsOf(y0, info.pq) : null;
    const ready = !!info && !!rx && "atoms" in rx && !!ry && "atoms" in ry && !!trade.user && !busy;
    const problem = (rx && "problem" in rx && rx.problem) || (ry && "problem" in ry && ry.problem) || (b > 0 && b === q ? "A market needs two different tokens." : "");
    return (
        <div className="trade-form" id="new-market">
            <p className="trade-line">A market is a pool of two tokens. You put in the first of both, from your balance here; that sets the price.</p>
            <div className="trade-two">
                <Field id="new-base" label="Token traded (number)" value={base} onChange={setBase} placeholder="1" />
                <Field id="new-quote" label="Priced in (number)" value={quote} onChange={setQuote} placeholder="2" />
            </div>
            <div className="trade-two">
                <Field id="new-x0" label="First amount" value={x0} onChange={setX0} unit={info?.bl} />
                <Field id="new-y0" label="First amount" value={y0} onChange={setY0} unit={info?.ql} />
            </div>
            {problem && <p className="trade-line">{problem}</p>}
            <button
                type="button"
                id="new-create"
                className="trade-button"
                disabled={!ready}
                onClick={() => void run(() => plugin.call("create", { base: b, quote: q, x0: (rx as { atoms: string }).atoms, y0: (ry as { atoms: string }).atoms }), "The market is open.").then((ok) => ok && trade.open(0))}
            >
                Open the market
            </button>
            {said}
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
    const market = m?.id ?? 0;
    const read = useCallback(
        async (after: string) => {
            try {
                const page = await plugin.call("history", { market, after });
                // Deposits and withdrawals are kept under market 0 (A11): the newest of them, once.
                const funds = after || market === 0 ? { rows: [] } : await plugin.call("history", { market: 0, after: "" });
                if (!after) store.activity = [];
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
    const all = [...store.activity.filter((a) => a.market === market || a.market === 0), ...rows];
    return (
        <div id="activity">
            {failure && <p className="trade-problem">{failure}</p>}
            {all.length === 0 && <p className="trade-line">Nothing yet in this market.</p>}
            {all.map((a, i) => (
                <div key={i} className="trade-row trade-row-history">
                    <span>{KIND_WORDS[a.kind] ?? "—"}</span>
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
