// The views beside the market's own: MARKETS (every market, a new one,
// the pool of each), YOUR ACCOUNT (one balance for each token, every open
// order of every market, the history as a table) and the ACCOUNT DIALOG
// (deposit and withdraw with the one balance; positions).
//
// WHAT EACH ASKS, AND WHEN (nothing at page load; each is a person's press):
// - Markets, when opened: `spreads` (ONE public request: every market
//   with its pool and best prices), and how a token is written for those
//   not known yet. After that a market's row changes by its events.
// - Your account, when opened: the wallet's balance of each token shown
//   (as the funds ticket did), and the history's newest entries: `activity`
//   (one personal request) or, from a build without it, `history` of each
//   market in turn (few markets) or of the open market.
// - The dialog: the wallet's balances, as the funds ticket.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { orderWords } from "@/lib/funds";
import { type Line, type Part, lineOf, merged } from "@/lib/history";
import { amountWords, priceNumber, priceWords } from "@/lib/num";
import type { Activity, Market, Order, Wallet } from "@/lib/plugin";
import { shareWords } from "@/lib/pool";
import { refusalWords } from "@/lib/words";

import { percentWords, spreadOf } from "./book";
import { timeWords } from "./lists";
import { learnTokens, marketName } from "./strip";
import { NewMarketForm } from "./pool";
import { FundsPanel, cancelEvery, useCommand } from "./tickets";

/** For a build that has no history over every market: the most markets whose history is asked each in turn. */
export const MOST_MARKETS_ASKED = 8;

const tokenOf = (trade: Trade, id: number) => trade.store.tokens.get(id) ?? { id, precision: 0, label: `Token ${id}`, known: false };

// ---------------------------------------------------------------- Markets

const bestWords = (trade: Trade, m: Market): { bid: string; ask: string; spread: string } => {
    const { store } = trade;
    const [pb, pq] = [tokenOf(trade, m.base).precision, tokenOf(trade, m.quote).precision];
    // The open market's best prices are the book's own (exact); another market's are what the plugin knows.
    if (m.id === store.marketId) {
        const s = spreadOf(store);
        return { bid: s.bid > 0 ? priceWords(s.bid) : "—", ask: s.ask > 0 ? priceWords(s.ask) : "—", spread: s.spread > 0 ? percentWords(s.percent) : "—" };
    }
    const bid = m.bid_known && m.bid_m ? priceNumber(m.bid_m, m.bid_x, pb, pq) : 0;
    const ask = m.ask_known && m.ask_m ? priceNumber(m.ask_m, m.ask_x, pb, pq) : 0;
    return { bid: bid > 0 ? priceWords(bid) : "—", ask: ask > 0 ? priceWords(ask) : "—", spread: bid > 0 && ask > 0 ? percentWords(((ask - bid) / ((ask + bid) / 2)) * 100) : "—" };
};

export const MarketsView = ({ trade, onOpen, onPool, onCreated }: { trade: Trade; onOpen: (market: number) => void; onPool: (market: number) => void; onCreated: (market: number, put: string) => void }) => {
    useStorePart(trade.store, (d) => d.markets || d.pool || d.funds || d.levelsMoved[0] || d.levelsMoved[1]);
    const { store, plugin } = trade;
    const [state, setState] = useState<{ read: boolean; noBest: boolean; more: boolean; failure: string }>({ read: false, noBest: false, more: false, failure: "" });
    const [number, setNumber] = useState("");
    // (`/?new=back`: the wallet led back here after its question about a new market's transfers.)
    const [creating, setCreating] = useState(() => new URLSearchParams(location.search).has("new"));

    useEffect(() => {
        let live = true;
        void (async () => {
            try {
                const got = await plugin.call("spreads", {});
                if (!live) return;
                store.setMarkets(got.markets);
                setState({ read: true, noBest: got.unavailable, more: got.more_markets, failure: "" });
            } catch (e) {
                if (live) setState({ read: true, noBest: true, more: false, failure: refusalWords(e) });
            }
            await learnTokens(trade);
        })();
        return () => {
            live = false;
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [plugin, store, trade.user]);

    const markets = [...store.markets.values()].sort((a, b) => a.id - b.id);
    const wanted = Number(number);
    if (creating && trade.user)
        return (
            <div id="markets-view">
                <div className="trade-view-head">
                    <div>
                        <h2>New market</h2>
                        <p>A market is a pool of two tokens. You put in the first of both; the two amounts set its starting price.</p>
                    </div>
                    <span className="trade-grow" />
                    <button type="button" className="trade-button trade-button-quiet trade-button-small" id="market-list" onClick={() => setCreating(false)}>
                        Back to all markets
                    </button>
                </div>
                <NewMarketForm trade={trade} onCreated={onCreated} onPool={onPool} />
            </div>
        );
    return (
        <div id="markets-view">
            <div className="trade-view-head">
                <div>
                    <h2>Markets</h2>
                    <p>Every market of the exchange. Anyone can open one by putting in the first of both tokens.</p>
                </div>
                <span className="trade-grow" />
                <form
                    className="trade-inline"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (wanted > 0) onOpen(wanted);
                    }}
                >
                    <label className="trade-field" htmlFor="market-number">
                        <span>Open a market by its number</span>
                        <span className="trade-input">
                            <input id="market-number" inputMode="numeric" autoComplete="off" size={8} placeholder="e.g. 12" value={number} onChange={(e) => setNumber(e.target.value.replace(/\D/g, ""))} />
                        </span>
                    </label>
                    <button type="submit" className="trade-button trade-button-quiet trade-button-small" id="market-open" disabled={!(wanted > 0)}>
                        Open
                    </button>
                </form>
                {trade.user && (
                    <button type="button" className="trade-button trade-button-small" id="market-new" aria-expanded={creating} onClick={() => setCreating((c) => !c)}>
                        + New market
                    </button>
                )}
            </div>
            {state.failure && (
                <p className="trade-problem" role="alert">
                    {state.failure}
                </p>
            )}
            <div>
                <section className="trade-card trade-scroll">
                    <table className="trade-table" id="markets-table">
                        <thead>
                            <tr>
                                <th>Market</th>
                                <th className="n">Price</th>
                                <th className="n">In the pool</th>
                                <th className="n">Best buyer / seller</th>
                                <th className="n">Spread</th>
                                {trade.user && <th className="n">Your share of the pool</th>}
                                <th />
                            </tr>
                        </thead>
                        <tbody>
                            {markets.map((m) => {
                                const [base, quote] = [tokenOf(trade, m.base), tokenOf(trade, m.quote)];
                                const price = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * 10 ** (base.precision - quote.precision) : 0;
                                const best = bestWords(trade, m);
                                const [mine, all] = [BigInt(store.shares.get(m.id) ?? "0"), BigInt(m.shares)];
                                return (
                                    <tr key={m.id} data-market={m.id} className={m.id === store.marketId ? "on" : ""}>
                                        <td>
                                            <b>{marketName(store, m.id)}</b> <small>#{m.id}</small>
                                        </td>
                                        <td className="n" data-cell="price">
                                            {priceWords(price)} {quote.label}
                                        </td>
                                        <td className="n" data-cell="pool">
                                            {amountWords(m.pool_base, base.precision)} {base.label} · {amountWords(m.pool_quote, quote.precision)} {quote.label}
                                        </td>
                                        <td className="n" data-cell="best">
                                            <span className="trade-bid">{best.bid}</span> / <span className="trade-ask">{best.ask}</span>
                                        </td>
                                        <td className="n" data-cell="spread">
                                            {best.spread}
                                        </td>
                                        {trade.user && (
                                            <td className="n" data-cell="part">
                                                {mine > 0n && all > 0n ? shareWords(mine, all) : "—"}
                                            </td>
                                        )}
                                        <td className="n">
                                            <button type="button" className="trade-link" data-what="trade" onClick={() => onOpen(m.id)}>
                                                Trade
                                            </button>{" "}
                                            {trade.user && (
                                                <button type="button" className="trade-link" data-what="pool" onClick={() => onPool(m.id)}>
                                                    Pool
                                                </button>
                                            )}
                                        </td>
                                    </tr>
                                );
                            })}
                        </tbody>
                    </table>
                    <p className="trade-line" id="markets-note">
                        {markets.length === 0 ? "No market yet." : `${markets.length} ${markets.length === 1 ? "market" : "markets"}. Prices and pools change here as trades happen.`}
                        {state.more || store.markets.size >= 50 ? " The first 50 are listed; open another by its number." : ""}
                        {state.read && state.noBest ? " This exchange does not say the best buyer and seller of a market that is not open." : ""}
                        {!trade.user ? " Sign in to open a market or to put tokens in a pool." : " “Pool” adds to a market’s pool or takes your share out."}
                    </p>
                </section>
            </div>
        </div>
    );
};

// ---------------------------------------------------------------- Your account

/** The wallet's side of the tokens named, read when asked (the wallet's plugin answers; a dash where it does not). */
const useWallets = (trade: Trade, ids: number[]) => {
    const { plugin } = trade;
    const [wallets, setWallets] = useState<Map<number, Wallet>>(new Map());
    const key = ids.join(",");
    const read = useCallback(async () => {
        const next = new Map<number, Wallet>();
        for (const id of key.split(",").filter(Boolean).map(Number)) {
            try {
                next.set(id, await plugin.call("wallet", { token: id }));
            } catch {
                // (An extra: without it the cell shows a dash.)
            }
        }
        setWallets(next);
    }, [plugin, key]);
    useEffect(() => {
        if (trade.user) void read();
    }, [trade.user, read]);
    return { wallets, read };
};

const partWords = (trade: Trade, a: Activity, part: Part): string => {
    const m = trade.store.markets.get(a.market);
    const t = tokenOf(trade, part.of === "token" ? a.token : part.of === "base" ? (m?.base ?? 0) : (m?.quote ?? 0));
    return `${amountWords(part.atoms, t.precision)} ${t.label}`;
};

const Parts = ({ trade, a, parts }: { trade: Trade; a: Activity; parts: Part[] }) =>
    parts.length === 0 ? (
        <>—</>
    ) : (
        <>
            {parts.map((part, i) => (
                <span key={i}>
                    {i > 0 && " · "}
                    {part.note === "fee" ? <small>fee {partWords(trade, a, part)}</small> : partWords(trade, a, part)}
                    {part.note && part.note !== "fee" ? <small> {part.note}</small> : null}
                </span>
            ))}
        </>
    );

/** An entry's price: a take's average (quote for one base); an order's own while the page still holds the order. */
const entryPrice = (trade: Trade, a: Activity, line: Line): string => {
    const m = trade.store.markets.get(a.market);
    if (!m) return "—";
    const [pb, pq] = [tokenOf(trade, m.base).precision, tokenOf(trade, m.quote).precision];
    if (line.price && Number(line.price.base) > 0) return priceWords((Number(line.price.quote) / Number(line.price.base)) * 10 ** (pb - pq));
    const o = a.order ? trade.store.orders.get(a.order) : undefined;
    return o ? priceWords(priceNumber(o.m, o.x, pb, pq)) : "—";
};

type HistoryState = { rows: Activity[]; next: string; how: "all" | "each" | "open"; failure: string; at: number; read: boolean };

/** The history as a table: time, market, what, price, paid, received, block. */
const HistoryTable = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.activity || d.markets);
    const { store, plugin } = trade;
    const [only, setOnly] = useState(false);
    const [h, setH] = useState<HistoryState>({ rows: [], next: "", how: "all", failure: "", at: store.activityCount, read: false });
    const open = store.marketId;

    const read = useCallback(
        async (after: string) => {
            try {
                // (What came by events up to now is in the answer: the plugin joins them. Later ones are put in front.)
                const at = store.activityCount;
                const got = await plugin.call("activity", { after });
                if (!got.unavailable) {
                    setH((held) => ({ rows: after ? [...held.rows, ...got.rows] : got.rows, next: got.next, how: "all", failure: "", at: after ? held.at : at, read: true }));
                    return;
                }
                // A build with no history over every market: each market's in turn, where there are few; deposits and withdrawals are under market 0.
                const ids = [...store.markets.keys()];
                const each = ids.length <= MOST_MARKETS_ASKED;
                const lists: Activity[][] = [];
                for (const market of [0, ...(each ? ids : open ? [open] : [])]) lists.push((await plugin.call("history", { market, after: "" })).rows);
                setH({ rows: merged(lists), next: "", how: each ? "each" : "open", failure: "", at, read: true });
            } catch (e) {
                setH((held) => ({ ...held, failure: refusalWords(e), read: true }));
            }
        },
        [plugin, store, open],
    );
    useEffect(() => {
        if (trade.user) void read("");
    }, [trade.user, read]);

    // The entries that came by their events since the read, newest first, then what was read.
    const fresh = store.activity.slice(0, Math.max(0, Math.min(store.activity.length, store.activityCount - h.at)));
    const all = [...fresh, ...h.rows].filter((a) => !only || a.market === open || a.market === 0);
    // (A list that holds a kind 9 is of a build that says a take's side by its kind: Amendment 17, U1.)
    const sendsNine = (store.sendsNine ||= all.some((a) => a.kind === 9));
    return (
        <section className="trade-card trade-scroll" id="history">
            <div className="trade-card-head">
                <h3>History</h3>
                <span className="trade-grow" />
                <label htmlFor="history-market">
                    Show{" "}
                    <select id="history-market" value={only ? "open" : "all"} onChange={(e) => setOnly(e.target.value === "open")}>
                        <option value="all">{h.how === "open" ? `${marketName(store, open)} and transfers` : "All markets"}</option>
                        <option value="open">{marketName(store, open)} only</option>
                    </select>
                </label>
            </div>
            {h.failure && <p className="trade-problem">{h.failure}</p>}
            <table className="trade-table" id="history-table">
                <thead>
                    <tr>
                        <th>Time</th>
                        <th>Market</th>
                        <th>What</th>
                        <th className="n">Price</th>
                        <th className="n">Paid</th>
                        <th className="n">Received</th>
                        <th className="n">Block</th>
                    </tr>
                </thead>
                <tbody>
                    {all.map((a, i) => {
                        const line = lineOf(a, sendsNine);
                        return (
                            <tr key={i} data-kind={a.kind} data-market={a.market} data-order={a.order || undefined}>
                                <td data-time={a.time || 0}>{a.time ? timeWords(a, store.clock()) : "just now"}</td>
                                <td>{a.market ? marketName(store, a.market) : "—"}</td>
                                <td data-cell="what">{line.what}</td>
                                <td className="n" data-cell="price">
                                    {entryPrice(trade, a, line)}
                                </td>
                                <td className="n" data-cell="paid">
                                    <Parts trade={trade} a={a} parts={line.paid} />
                                </td>
                                <td className="n" data-cell="received">
                                    <Parts trade={trade} a={a} parts={line.received} />
                                </td>
                                <td className="n" data-cell="block">
                                    {a.block ? a.block.toLocaleString("en-US") : "—"}
                                </td>
                            </tr>
                        );
                    })}
                </tbody>
            </table>
            {h.read && all.length === 0 && <p className="trade-line">Nothing yet.</p>}
            {h.how === "each" && h.read && <p className="trade-line">The newest 20 entries of each market are listed.</p>}
            {h.how === "open" && h.read && (
                <p className="trade-line" id="history-partial">
                    Listed: what you did in {marketName(store, open)}, and your deposits and withdrawals. For another market, open that market first.
                </p>
            )}
            {h.next && (
                <button type="button" className="trade-link" id="history-older" onClick={() => void read(h.next)}>
                    Older
                </button>
            )}
        </section>
    );
};

export const AccountView = ({ trade, onFunds, onOpen }: { trade: Trade; onFunds: (token?: number) => void; onOpen: (market: number) => void }) => {
    useStorePart(trade.store, (d) => d.funds || d.pool || d.markets || d.ordersMoved || d.orders.length > 0);
    const { store, plugin } = trade;
    const { run, said } = useCommand(trade);
    const busy = useRef(false);
    const [asking, setAsking] = useState(false);
    const orders = store.allOrders();

    // Every token the account has anything of here: a balance, an order, a part of a pool; and the open market's two.
    const ids = useMemo(() => {
        const set = new Set<number>();
        const open = store.market();
        if (open) for (const t of [open.base, open.quote]) set.add(t);
        for (const t of store.balances.keys()) set.add(t);
        for (const o of store.orders.values()) {
            const m = store.markets.get(o.market);
            if (m) for (const t of [m.base, m.quote]) set.add(t);
        }
        for (const id of store.shares.keys()) {
            const m = store.markets.get(id);
            if (m) for (const t of [m.base, m.quote]) set.add(t);
        }
        return [...set].sort((a, b) => a - b);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [store, store.balances, store.orders.size, store.shares.size, store.marketId]);
    const { wallets, read: readWallets } = useWallets(trade, ids);
    useEffect(() => void learnTokens(trade), [trade]);

    /** What the account's parts of the pools are worth of a token (fees earned included). */
    const inPools = (token: number): bigint => {
        let sum = 0n;
        for (const [id, shares] of store.shares) {
            const m = store.markets.get(id);
            if (!m || BigInt(m.shares) === 0n) continue;
            if (m.base === token) sum += ((BigInt(m.pool_base) + BigInt(m.fee_base)) * BigInt(shares)) / BigInt(m.shares);
            if (m.quote === token) sum += ((BigInt(m.pool_quote) + BigInt(m.fee_quote)) * BigInt(shares)) / BigInt(m.shares);
        }
        return sum;
    };
    const act = (command: () => Promise<{ block: number }>, done: string) => {
        if (busy.current) return;
        busy.current = true;
        void run(command, done).finally(() => (busy.current = false));
    };
    const asks = [...wallets.values()].some((w) => w.state === "ask");
    const several = store.markets.size > 1;
    return (
        <div id="account-view">
            <div className="trade-view-head">
                <div>
                    <h2>Your account at the exchange</h2>
                    <p>What the exchange holds for you, your orders{store.wholeOrders || !several ? " in every market" : ""}, and what you did here.</p>
                </div>
                <span className="trade-grow" />
                <button type="button" className="trade-button trade-button-small" id="account-funds" onClick={() => onFunds()}>
                    Deposit or withdraw
                </button>
            </div>
            <section className="trade-card trade-scroll" id="account-balances">
                <div className="trade-card-head">
                    <h3>Balances</h3>
                </div>
                <table className="trade-table">
                    <thead>
                        <tr>
                            <th>Token</th>
                            <th className="n">To trade with</th>
                            <th className="n">In open orders</th>
                            <th className="n">In pools</th>
                            <th className="n">In your wallet</th>
                            <th />
                        </tr>
                    </thead>
                    <tbody>
                        {ids.map((id) => {
                            const t = tokenOf(trade, id);
                            const one = store.usable(id);
                            const w = wallets.get(id);
                            return (
                                <tr key={id} data-token={id}>
                                    <td>
                                        <b>{t.label}</b>
                                    </td>
                                    <td className="n" data-cell="usable" data-atoms={`${one.total}`}>
                                        {amountWords(`${one.total}`, t.precision)}
                                    </td>
                                    <td className="n" data-cell="reserved" data-atoms={`${store.reserved(id)}`}>
                                        {amountWords(`${store.reserved(id)}`, t.precision)}
                                    </td>
                                    <td className="n" data-cell="pools">
                                        {amountWords(`${inPools(id)}`, t.precision)}
                                    </td>
                                    <td className="n" data-cell="wallet">
                                        {w?.state === "granted" ? amountWords(w.balance, t.precision) : "—"}
                                    </td>
                                    <td className="n">
                                        <button type="button" className="trade-link" data-what="funds" onClick={() => onFunds(id)}>
                                            Deposit / Withdraw
                                        </button>
                                    </td>
                                </tr>
                            );
                        })}
                    </tbody>
                </table>
                <p className="trade-line" id="account-note">
                    “To trade with” already counts what your filled orders earned.
                    {/* Said only where a figure would otherwise be wrong: the orders of other markets are not known to the page. */}
                    {!store.wholeOrders && several ? ` Of your orders, only those in ${marketName(store, store.marketId)} are counted here and listed below; with orders in another market you have more than is shown.` : ""}{" "}
                    {asks && (
                        <button type="button" className="trade-link" id="account-grant" onClick={() => void run(() => plugin.call("grant_wallet", {}), "Your wallet balance is shown.").then(readWallets)}>
                            Show my wallet balance
                        </button>
                    )}
                </p>
            </section>
            <section className="trade-card trade-scroll" id="account-orders">
                <div className="trade-card-head">
                    <h3>Your open orders{!store.wholeOrders && several ? ` in ${marketName(store, store.marketId)}` : ""}</h3>
                    <span className="trade-grow" />
                    {orders.length > 0 &&
                        (asking ? (
                            <span id="account-cancel-ask" role="alertdialog" aria-label="Cancel all orders?">
                                Cancel {orders.length === 1 ? "your order" : `all ${orders.length} orders`}?{" "}
                                <button
                                    type="button"
                                    className="trade-link"
                                    id="account-cancel-yes"
                                    onClick={() => {
                                        setAsking(false);
                                        // (Every market's where they are all held: the service's one action for all markets. Else the open market's.)
                                        act(() => cancelEvery(plugin, store.wholeOrders ? 0 : store.marketId), "All your orders are cancelled. What they held is in your balance.");
                                    }}
                                >
                                    Yes
                                </button>{" "}
                                <button type="button" className="trade-link" onClick={() => setAsking(false)}>
                                    No
                                </button>
                            </span>
                        ) : (
                            <button type="button" className="trade-link" id="account-cancel-all" onClick={() => setAsking(true)}>
                                Cancel all orders
                            </button>
                        ))}
                </div>
                {orders.length === 0 ? (
                    <p className="trade-line">No open orders.</p>
                ) : (
                    <table className="trade-table" id="account-orders-table">
                        <thead>
                            <tr>
                                <th>Market</th>
                                <th>Side</th>
                                <th className="n">Price</th>
                                <th className="n">Filled</th>
                                <th className="n">Left</th>
                                <th>Status</th>
                                <th />
                            </tr>
                        </thead>
                        <tbody>
                            {orders.map((o: Order) => {
                                const m = store.markets.get(o.market);
                                const [base, quote] = [tokenOf(trade, m?.base ?? 0), tokenOf(trade, m?.quote ?? 0)];
                                const bid = o.side === 0;
                                const { filled, left, status } = orderWords(o);
                                return (
                                    <tr key={o.id} data-order={o.id} data-market={o.market} data-status={status}>
                                        <td>
                                            <button type="button" className="trade-plain" onClick={() => onOpen(o.market)}>
                                                {marketName(store, o.market)}
                                            </button>
                                        </td>
                                        <td>
                                            <span className={bid ? "trade-bid" : "trade-ask"}>{bid ? "Buy" : "Sell"}</span>
                                        </td>
                                        <td className="n">{priceWords(priceNumber(o.m, o.x, base.precision, quote.precision))}</td>
                                        <td className="n">
                                            {amountWords(`${filled}`, bid ? base.precision : quote.precision)} {bid ? base.label : quote.label}
                                        </td>
                                        <td className="n">
                                            {amountWords(`${left}`, bid ? quote.precision : base.precision)} {bid ? quote.label : base.label}
                                            {status === "ended" ? " returned" : ""}
                                        </td>
                                        <td>{status === "ended" ? "Ended" : status === "filled" ? "Filled" : status === "partly filled" ? "Partly filled" : "Open"}</td>
                                        <td className="n">
                                            <button type="button" className="trade-link" data-what="cancel" onClick={() => act(() => plugin.call("cancel", { order: o.id }), "Order cancelled. What it held is in your balance.")}>
                                                Cancel
                                            </button>
                                        </td>
                                    </tr>
                                );
                            })}
                        </tbody>
                    </table>
                )}
                {said}
            </section>
            <HistoryTable trade={trade} />
        </div>
    );
};

// ---------------------------------------------------------------- The account dialog

/** Deposit and withdraw with the one balance, over any view; and where the account's tokens are. */
export const AccountDialog = ({ trade, open, token, onClose, onAccount }: { trade: Trade; open: boolean; token?: number; onClose: () => void; onAccount: () => void }) => {
    useStorePart(trade.store, (d) => d.funds || d.ordersMoved || d.markets);
    const ref = useRef<HTMLDialogElement>(null);
    const [tab, setTab] = useState<"funds" | "positions">("funds");
    const { store } = trade;
    useEffect(() => {
        const el = ref.current;
        if (!el) return;
        if (open && !el.open) el.showModal?.();
        if (!open && el.open) el.close();
        // (Opened again: deposit and withdraw first.)
        if (open) setTab("funds");
    }, [open]);
    const byMarket = new Map<number, number>();
    for (const o of store.orders.values()) byMarket.set(o.market, (byMarket.get(o.market) ?? 0) + 1);
    const places = [...new Set([...byMarket.keys(), ...store.shares.keys()])].sort((a, b) => a - b);
    return (
        <dialog ref={ref} className="trade-dialog" id="account-dialog" aria-label="Deposit or withdraw" onClose={onClose} onClick={(e) => e.target === ref.current && onClose()}>
            {open && (
                <>
                    <div className="trade-dialog-head">
                        <h2>Deposit or withdraw</h2>
                        <button type="button" className="trade-close" id="dialog-close" aria-label="Close" onClick={onClose}>
                            ×
                        </button>
                    </div>
                    <div className="trade-tabs trade-tabs-small" role="tablist">
                        <button type="button" role="tab" id="dialog-funds" aria-selected={tab === "funds"} className={tab === "funds" ? "on" : ""} onClick={() => setTab("funds")}>
                            Deposit and withdraw
                        </button>
                        <button type="button" role="tab" id="dialog-positions" aria-selected={tab === "positions"} className={tab === "positions" ? "on" : ""} onClick={() => setTab("positions")}>
                            Positions
                        </button>
                    </div>
                    {tab === "funds" ? (
                        <FundsPanel trade={trade} initial={token} key={token ?? 0} />
                    ) : (
                        <div id="dialog-places">
                            {places.length === 0 ? (
                                <p className="trade-line">No open orders and no part of a pool.</p>
                            ) : (
                                <table className="trade-table">
                                    <thead>
                                        <tr>
                                            <th>Market</th>
                                            <th className="n">Open orders</th>
                                            <th className="n">Your share of the pool</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {places.map((id) => {
                                            const m = store.markets.get(id);
                                            const [mine, all] = [BigInt(store.shares.get(id) ?? "0"), BigInt(m?.shares ?? "0")];
                                            return (
                                                <tr key={id} data-market={id}>
                                                    <td>{marketName(store, id)}</td>
                                                    <td className="n">{byMarket.get(id) ?? 0}</td>
                                                    <td className="n">{mine > 0n && all > 0n ? shareWords(mine, all) : "—"}</td>
                                                </tr>
                                            );
                                        })}
                                    </tbody>
                                </table>
                            )}
                            {!store.wholeOrders && store.markets.size > 1 && <p className="trade-line">Orders are counted for {marketName(store, store.marketId)} only.</p>}
                            <button type="button" className="trade-link" id="dialog-account" onClick={onAccount}>
                                See every order and the history
                            </button>
                        </div>
                    )}
                    <p className="trade-line trade-small">What the exchange may do with your wallet is your wallet’s to show: its permissions are in your wallet.</p>
                </>
            )}
        </dialog>
    );
};
