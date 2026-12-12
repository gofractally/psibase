// The Trade page. Three sections: TRADE (one market: its strip, the book
// as a ladder, the charts, the newest trades, the ticket, the account's
// orders and history there), MARKETS (every market, a new one, the pools)
// and YOUR ACCOUNT (one balance for each token, every open order, the
// history as a table). Deposit and withdraw are a dialog over any of them.
//
// It is a VIEW of the trade app's client plugin and speaks to nothing
// else. A visitor is shown the public part only, and only the public
// queries are made for them.
import { type ReactNode, useCallback, useEffect, useState } from "react";

import { Ladder } from "@/components/book";
import { Charts } from "@/components/charts";
import { TradesList } from "@/components/lists";
import { MarketPicker, MarketStrip, marketName } from "@/components/strip";
import { NewMarketForm, PoolDialog } from "@/components/pool";
import { ActivityPanel, OrderTicket, OrdersPanel } from "@/components/tickets";
import { Footer, Toasts } from "@/components/toasts";
import { AccountDialog, AccountView, MarketsView } from "@/components/views";
import { type Trade, useStorePart, useTrade } from "@/hooks/use-trade";
import { amountWords } from "@/lib/num";
import type { TradePlugin } from "@/lib/plugin";
import { leaveGets, poolOf, shareWords } from "@/lib/pool";

import "./trade.css";

const TABS = ["Orders", "History"] as const;
const VIEWS = ["trade", "markets", "account"] as const;
type View = (typeof VIEWS)[number];
const VIEW_WORDS: Record<View, string> = { trade: "Trade", markets: "Markets", account: "Your account" };

/** The section the address names (`#markets`, `#account`): a reload or a link opens it again. Nothing is kept on the device for it. */
const viewOfAddress = (): View => {
    // (`?view=`: where the wallet leads back to after its question; a path it is given carries no `#`.)
    const named = location.hash.replace(/^#/, "") || (new URLSearchParams(location.search).get("view") ?? "");
    return (VIEWS as readonly string[]).includes(named) ? (named as View) : "trade";
};

const Sections = ({ view, setView, user }: { view: View; setView: (v: View) => void; user: string }) => (
    <nav className="trade-sections" id="sections" aria-label="Sections">
        {VIEWS.filter((v) => v !== "account" || user).map((v) => (
            <button key={v} type="button" id={`section-${v}`} className={view === v ? "on" : ""} aria-current={view === v ? "page" : undefined} onClick={() => setView(v)}>
                {VIEW_WORDS[v]}
            </button>
        ))}
    </nav>
);

/**
 * `ownTab`: this page is the top of its own tab (common-lib `ownsTab`). False in a frame of the dock
 * (`home.<network>`), where the dock's bar names the app and the account and the rounds of the account are the
 * dock's (Supervisor/DOCK-APPS.md, sections 3 and 10): the page then draws NO header and no sign-in control of its
 * own; its first line is its sections and which market is shown.
 */
export const App = ({ plugin, chrome, signIn, ownTab = true }: { plugin: TradePlugin; chrome: ReactNode; signIn: () => void; ownTab?: boolean }) => {
    const trade: Trade = useTrade(plugin);
    useStorePart(trade.store, (d) => d.markets && d.pool);
    const [view, setViewState] = useState<View>(viewOfAddress);
    const [tab, setTab] = useState<(typeof TABS)[number]>("Orders");
    // (`/?funds=back`: the wallet led back here after its question; the deposit is where the person left it, in the dialog.)
    const [funds, setFunds] = useState<{ open: boolean; token?: number }>(() => ({ open: new URLSearchParams(location.search).has("funds") }));
    // The pool dialog (Add to the pool / Take out): the market it is of, 0 for shut. (`/?pool=N`: the wallet led back
    // here after its question about the transfers of an addition to market N's pool.)
    const [pool, setPool] = useState<{ market: number; tab: "add" | "out" }>(() => ({ market: Number(new URLSearchParams(location.search).get("pool")) || 0, tab: "add" }));
    // The market this person opened a moment ago: said in a line over its view.
    const [created, setCreated] = useState(0);
    const [picked, setPicked] = useState<{ m: number; x: number; n: number } | null>(null);
    const onPick = useCallback((m: number, x: number) => setPicked((p) => ({ m, x, n: (p?.n ?? 0) + 1 })), []);
    const setView = useCallback((next: View) => {
        setViewState(next);
        // (What led back from the wallet is used up by the first move: the address then names the section alone.)
        const query = new URLSearchParams(location.search);
        for (const used of ["view", "new", "pool", "funds"]) query.delete(used);
        const rest = query.toString();
        history.replaceState(null, "", `${location.pathname}${rest ? `?${rest}` : ""}${next === "trade" ? "" : `#${next}`}`);
    }, []);
    useEffect(() => {
        const changed = () => setViewState(viewOfAddress());
        addEventListener("hashchange", changed);
        return () => removeEventListener("hashchange", changed);
    }, []);
    const { store } = trade;
    const none = !trade.loading && store.marketId === 0;
    const shown = store.market();
    // (A token the wallet has not said how to write: only for a visitor, who is not answered by the wallet.)
    const unknown = !!shown && [shown.base, shown.quote].some((id) => store.tokens.get(id)?.known === false);
    // A visitor has no account view: the address may still name it.
    const at: View = view === "account" && !trade.user ? "trade" : view;
    const openMarket = useCallback(
        (market: number) => {
            if (market !== store.marketId) trade.open(market);
            setView("trade");
        },
        [store, trade, setView],
    );
    const openFunds = useCallback((token?: number) => (setPool((p) => ({ ...p, market: 0 })), setFunds({ open: true, token })), []);
    const openPool = useCallback((market: number, tab: "add" | "out" = "add") => setPool({ market, tab }), []);
    const onCreated = useCallback(
        (market: number) => {
            setCreated(market);
            openMarket(market);
        },
        [openMarket],
    );
    const made = created !== 0 && created === store.marketId ? store.market() : undefined;
    const madeWords = () => {
        if (!made) return "";
        const [tb, tq] = [store.tokens.get(made.base), store.tokens.get(made.quote)];
        const mine = BigInt(store.shares.get(made.id) ?? "0");
        const worth = leaveGets(poolOf(made), mine);
        return `Your market ${marketName(store, made.id)} is open. You provided ${shareWords(mine, BigInt(made.shares))} of its pool: ${amountWords(`${worth.base}`, tb?.precision ?? 0)} ${tb?.label ?? ""} and ${amountWords(`${worth.quote}`, tq?.precision ?? 0)} ${tq?.label ?? ""}.`;
    };

    return (
        <div className="trade-page">
            {ownTab ? (
                <header className="trade-header" id="own-header">
                    <h1>Trade</h1>
                    <Sections view={at} setView={setView} user={trade.user} />
                    {at === "trade" && <MarketPicker trade={trade} />}
                    <span className="trade-grow" />
                    {chrome}
                </header>
            ) : (
                <div className="trade-first" id="first-line">
                    <Sections view={at} setView={setView} user={trade.user} />
                    {at === "trade" && store.marketId !== 0 && <MarketPicker trade={trade} />}
                </div>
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

            {at === "markets" && <MarketsView trade={trade} onOpen={openMarket} onPool={openPool} onCreated={onCreated} />}
            {at === "account" && <AccountView trade={trade} onFunds={openFunds} onOpen={openMarket} />}

            {none && at === "trade" && (
                <section className="trade-card">
                    <h2>No market yet</h2>
                    {trade.user ? (
                        <NewMarketForm trade={trade} onCreated={onCreated} onPool={openPool} />
                    ) : ownTab ? (
                        <button type="button" className="trade-button" onClick={signIn}>
                            Sign in to open one
                        </button>
                    ) : (
                        <p className="trade-line">Sign in at the top right to open one.</p>
                    )}
                </section>
            )}

            {/* The market's own view stays mounted behind the other sections (hidden, and its charts are then not
                drawn): coming back to it asks nothing again. */}
            {store.marketId !== 0 && (
                <div id="trade-view" hidden={at !== "trade"}>
                    {made && (
                        <p className="trade-ok trade-created" id="created" role="status">
                            {madeWords()}{" "}
                            <button type="button" className="trade-link" id="created-add" onClick={() => openPool(made.id, "add")}>
                                Add to the pool
                            </button>{" "}
                            <button type="button" className="trade-link" id="created-out" onClick={() => openPool(made.id, "out")}>
                                Take out
                            </button>
                        </p>
                    )}
                    <MarketStrip trade={trade} onPool={() => openPool(store.marketId)} />
                    <div className="trade-desk">
                        <div className="trade-area-book trade-stack">
                            <Ladder trade={trade} onPick={onPick} />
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
                        <div className="trade-area-chart">
                            <Charts trade={trade} />
                        </div>
                        <div className="trade-area-ticket">
                            {trade.user ? (
                                <OrderTicket trade={trade} picked={picked} onFunds={() => openFunds()} />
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
                        {trade.user && (
                            <section className="trade-card trade-area-yours" id="yours" aria-label="Yours">
                                <div className="trade-tabs trade-tabs-small" role="tablist">
                                    {TABS.map((name) => (
                                        <button key={name} type="button" role="tab" id={`tab-${name.toLowerCase()}`} aria-selected={tab === name} className={tab === name ? "on" : ""} onClick={() => setTab(name)}>
                                            {name === "Orders" ? "Your orders here" : "Your history here"}
                                        </button>
                                    ))}
                                </div>
                                {tab === "Orders" && <OrdersPanel trade={trade} />}
                                {tab === "History" && <ActivityPanel trade={trade} />}
                            </section>
                        )}
                    </div>
                </div>
            )}

            {trade.user && <AccountDialog trade={trade} open={funds.open} token={funds.token} onClose={() => setFunds({ open: false })} onAccount={() => (setFunds({ open: false }), setView("account"))} />}
            {trade.user && <PoolDialog trade={trade} market={pool.market} tab={pool.tab} onClose={() => setPool((p) => ({ ...p, market: 0 }))} onFunds={openFunds} />}
            {trade.user && <Toasts trade={trade} />}
            <Footer trade={trade} />
        </div>
    );
};
