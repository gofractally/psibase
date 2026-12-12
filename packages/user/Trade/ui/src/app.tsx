// The Trade page: one market at a time. For everybody: the pool, the
// book by price level, the newest trades. For the account signed in: a
// ticket for every action, its balances, its orders with what is left
// and what can be claimed, its part of the pool, its history.
//
// It is a VIEW of the trade app's client plugin and speaks to nothing
// else. A visitor is shown the public part only, and only the public
// queries are made for them.
import { type ReactNode, useCallback, useState } from "react";

import { Charts } from "@/components/charts";
import { BookSideList, TradesList } from "@/components/lists";
import { ActivityPanel, FundsPanel, NewMarket, OrderTicket, OrdersPanel, PoolPanel } from "@/components/tickets";
import { type Trade, useStorePart, useTrade } from "@/hooks/use-trade";
import { amountWords, priceWords } from "@/lib/num";
import type { TradePlugin } from "@/lib/plugin";

import "./trade.css";

const PoolCard = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.pool);
    const { store } = trade;
    const m = store.market();
    if (!m) return null;
    const base = store.tokens.get(m.base);
    const quote = store.tokens.get(m.quote);
    const [pb, pq] = [base?.precision ?? 0, quote?.precision ?? 0];
    const price = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * 10 ** (pb - pq) : 0;
    return (
        <section className="trade-card trade-pool" id="pool" aria-label="The pool">
            <div>
                <div className="trade-label">Price</div>
                <div className="trade-big" id="pool-price">
                    {priceWords(price)} <small>{quote?.label}</small>
                </div>
            </div>
            <div>
                <div className="trade-label">In the pool</div>
                <div id="pool-reserves">
                    {amountWords(m.pool_base, pb)} {base?.label} · {amountWords(m.pool_quote, pq)} {quote?.label}
                </div>
            </div>
            <div>
                <div className="trade-label">Fees earned by the pool</div>
                <div id="pool-fees">
                    {amountWords(m.fee_base, pb)} {base?.label} · {amountWords(m.fee_quote, pq)} {quote?.label}
                </div>
            </div>
        </section>
    );
};

const MarketPicker = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.markets);
    const { store } = trade;
    const name = (id: number) => {
        const m = store.markets.get(id);
        return m ? `${store.tokens.get(m.base)?.label ?? `#${m.base}`} / ${store.tokens.get(m.quote)?.label ?? `#${m.quote}`}` : "";
    };
    if (store.markets.size < 2) return <span className="trade-market">{name(store.marketId)}</span>;
    return (
        <select id="market" className="trade-market" value={store.marketId} onChange={(e) => trade.open(Number(e.target.value))} aria-label="Market">
            {[...store.markets.keys()].map((id) => (
                <option key={id} value={id}>
                    {id === store.marketId ? name(id) : `Market ${id}`}
                </option>
            ))}
        </select>
    );
};

const TABS = ["Orders", "Funds", "Pool", "History"] as const;

/**
 * `ownTab`: this page is the top of its own tab (common-lib `ownsTab`). False in a frame of the dock
 * (`home.<network>`), where the dock's bar names the app and the account and the rounds of the account are the
 * dock's (Supervisor/DOCK-APPS.md, sections 3 and 10): the page then draws NO header and no sign-in control of its
 * own; its first line is which market is shown.
 */
export const App = ({ plugin, chrome, signIn, ownTab = true }: { plugin: TradePlugin; chrome: ReactNode; signIn: () => void; ownTab?: boolean }) => {
    const trade = useTrade(plugin);
    useStorePart(trade.store, (d) => d.markets && d.pool);
    // (`/?funds=back`: the wallet led back here after its question; the deposit ticket is where the person left it.)
    const [tab, setTab] = useState<(typeof TABS)[number]>(() => (new URLSearchParams(location.search).has("funds") ? "Funds" : "Orders"));
    const [picked, setPicked] = useState<{ m: number; x: number; n: number } | null>(null);
    const onPick = useCallback((m: number, x: number) => setPicked((p) => ({ m, x, n: (p?.n ?? 0) + 1 })), []);
    const { store } = trade;
    const none = !trade.loading && store.marketId === 0;
    const shown = store.market();
    // (A token the wallet has not said how to write: only for a visitor, who is not answered by the wallet.)
    const unknown = !!shown && [shown.base, shown.quote].some((id) => store.tokens.get(id)?.known === false);
    const more = (side: 0 | 1) => void plugin.call("more_levels", { side }).then((page) => store.addLevels(side, page.levels, page.more));

    return (
        <div className="trade-page">
            {ownTab ? (
                <header className="trade-header" id="own-header">
                    <h1>Trade</h1>
                    <MarketPicker trade={trade} />
                    <span className="trade-grow" />
                    {chrome}
                </header>
            ) : (
                store.marketId !== 0 && (
                    <div className="trade-first" id="first-line">
                        <MarketPicker trade={trade} />
                    </div>
                )
            )}

            {trade.user && trade.status !== "live" && trade.status !== "starting" && (
                <p className="trade-stale" id="stale" role="status">
                    Not live: what you see may be behind. It catches up by itself.
                </p>
            )}
            {/* A visitor is not sent the service's events (the network follows a market for an account only): what
                is shown is as of when it was read, and says so; a press reads it again. */}
            {!trade.user && store.marketId !== 0 && (
                <p className="trade-line" id="visitor-line" role="status">
                    The market as of block {store.block}. Sign in to trade and to see it change as it happens.{" "}
                    <button type="button" className="trade-link" id="visitor-refresh" disabled={trade.loading} onClick={() => trade.open(store.marketId)}>
                        Read again
                    </button>
                </p>
            )}
            {unknown && (
                <p className="trade-line" id="units-note">
                    Token names and decimal places are shown once you sign in: until then a token is shown by its number and amounts are in its smallest unit.
                </p>
            )}
            {trade.failure && (
                <p className="trade-problem" role="alert">
                    {trade.failure}
                </p>
            )}
            {trade.loading && store.marketId === 0 && <p className="trade-line">Loading…</p>}

            {none && (
                <section className="trade-card">
                    <h2>No market yet</h2>
                    {trade.user ? (
                        <NewMarket trade={trade} />
                    ) : ownTab ? (
                        <button type="button" className="trade-button" onClick={signIn}>
                            Sign in to open one
                        </button>
                    ) : (
                        <p className="trade-line">Sign in at the top right to open one.</p>
                    )}
                    {trade.user && <FundsPanel trade={trade} />}
                </section>
            )}

            {store.marketId !== 0 && (
                <>
                    <PoolCard trade={trade} />
                    {/* The charts, and the newest trades beside them (under them on a phone). */}
                    <div className="trade-top">
                        <Charts trade={trade} />
                        <section className="trade-card" aria-label="Recent trades">
                            <div className="trade-row trade-row-4 trade-head">
                                <span>Trades</span>
                                <span className="trade-price">Price</span>
                                <span className="trade-num">Size</span>
                                <span className="trade-time">Time</span>
                            </div>
                            <TradesList store={store} />
                        </section>
                    </div>
                <div className="trade-grid">
                    <div className="trade-col">
                        <section className="trade-card" aria-label="The book">
                            <div className="trade-book">
                                <div>
                                    <div className="trade-row trade-row-2 trade-head">
                                        <span>Buyers pay</span>
                                        <span className="trade-num">Size</span>
                                    </div>
                                    <BookSideList store={store} side={0} onPick={onPick} />
                                    {store.sides[0].more && (
                                        <button type="button" className="trade-link" onClick={() => more(0)}>
                                            More
                                        </button>
                                    )}
                                </div>
                                <div>
                                    <div className="trade-row trade-row-2 trade-head">
                                        <span>Sellers ask</span>
                                        <span className="trade-num">Size</span>
                                    </div>
                                    <BookSideList store={store} side={1} onPick={onPick} />
                                    {store.sides[1].more && (
                                        <button type="button" className="trade-link" onClick={() => more(1)}>
                                            More
                                        </button>
                                    )}
                                </div>
                            </div>
                        </section>
                    </div>

                    <div className="trade-col">
                        {trade.user ? (
                            <>
                                <OrderTicket trade={trade} picked={picked} />
                                <section className="trade-card" id="yours" aria-label="Yours">
                                    <div className="trade-tabs trade-tabs-small" role="tablist">
                                        {TABS.map((name) => (
                                            <button key={name} type="button" role="tab" id={`tab-${name.toLowerCase()}`} aria-selected={tab === name} className={tab === name ? "on" : ""} onClick={() => setTab(name)}>
                                                {name}
                                            </button>
                                        ))}
                                    </div>
                                    {tab === "Orders" && <OrdersPanel trade={trade} />}
                                    {tab === "Funds" && <FundsPanel trade={trade} />}
                                    {tab === "Pool" && <PoolPanel trade={trade} />}
                                    {tab === "History" && <ActivityPanel trade={trade} />}
                                </section>
                            </>
                        ) : (
                            <section className="trade-card" id="signed-out">
                                <h2>Buy, sell, or earn fees in the pool.</h2>
                                {ownTab ? (
                                    <>
                                        <p className="trade-line">Anyone can watch. Sign in to trade.</p>
                                        <button type="button" id="sign-in" className="trade-button" onClick={signIn}>
                                            Sign in
                                        </button>
                                    </>
                                ) : (
                                    // (In the dock signing in is the dock's: the bar's top right. No control of the page's own.)
                                    <p className="trade-line" id="sign-in-where">
                                        Anyone can watch. To trade, sign in at the top right.
                                    </p>
                                )}
                            </section>
                        )}
                    </div>
                </div>
                </>
            )}
        </div>
    );
};
