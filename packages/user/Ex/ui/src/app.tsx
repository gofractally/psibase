// THE PAGE. It holds the live queries open, keeps what the person has
// chosen (market, tabs, chart), and hands both to the panels. Everything
// it knows comes through `#hooks` (src/hooks.ts); it starts no timer to
// refresh. The one wake-up it sets is the plugin's (plugin.schema, "NO
// POLLING"): at the earliest time an order of the person is to be
// cancelled it calls `tick`, which reads nothing from the node.
import { hooks } from "#hooks";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { Account, type AccountTab, HISTORY_PAGE } from "./components/account";
import { zoomFor } from "./components/charts";
import { NewMarket, Sheets } from "./components/dialogs";
import { OrderForm } from "./components/form";
import { Book, ChartPanel, type ChartMode, Details, Strip, Trades } from "./components/market";
import { MarketsHome } from "./components/markets";
import type { Level, MarketId, Mode, OrderId, Price, Receipt, Settings, Side } from "./hooks";
import { accountKey } from "./lib/account";
import { HistoryPages, first, isUnread, rowsOf } from "./lib/history";
import { type Favs, autoFavourites, home } from "./lib/markets";
import { type Place, readPlace, writePlace } from "./lib/place";
import { useLive, useNarrow } from "./lib/use";
import { type Page, PageContext, type Pending, type Sheet, words } from "./view";

type NarrowTab = "chart" | "book" | "trades" | "order" | "account";
const NTABS: [NarrowTab, string][] = [["chart", "Chart"], ["book", "Book"], ["trades", "Trades"], ["order", "Order"], ["account", "Account"]]; // prettier-ignore
const DEFAULTS: Settings = { scheme: "auto", default_expiry: null, tolerance: 5000 };
const NO_FEATURES = { stage2: false };
const NO_STARS: MarketId[] = [];
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const oneOf = <T extends string>(v: string | null, all: readonly T[], or: T): T => (all.includes(v as T) ? (v as T) : or);

export function App() {
    const session = useLive("session", () => hooks.session);
    const settings = useLive("settings", () => hooks.settings) ?? DEFAULTS;
    const features = useLive("features", () => hooks.features) ?? NO_FEATURES;
    const markets = useLive("markets", () => hooks.markets(100, null));
    const stamp = useLive("stamp", () => hooks.stamp);
    const user = session?.user ?? null;
    // (What is held open for the person is keyed by the account's number: lib/account.ts.)
    const who = accountKey(user);
    const narrow = useNarrow();

    // WHERE THE PAGE IS: the markets home, or a market (lib/place.ts: the address says which, and Back returns).
    const [place, setPlace] = useState<Place>(readPlace);
    const marketId = place.market;
    const go = useCallback((market: MarketId | null, side: Side | null = null) => {
        if (side || readPlace().market !== market) {
            writePlace({ market, side });
            // (another place is read from its top)
            if (typeof scrollTo === "function") scrollTo(0, 0);
        }
        setPlace({ market, side });
        // (narrow: the order form is a tab of its own)
        if (side) setNtab("order");
    }, []);
    const setMarketId = useCallback((market: MarketId) => go(market), [go]);
    useEffect(() => {
        const read = () => setPlace(readPlace());
        addEventListener("popstate", read);
        return () => removeEventListener("popstate", read);
    }, []);
    const [ntab, setNtab] = useState<NarrowTab>(() => oneOf(asked.get("tab"), ["chart", "book", "trades", "order", "account"], "chart"));
    const [atab, setAtab] = useState<AccountTab>(() => oneOf(asked.get("atab"), ["orders", "positions", "balances", "lending", "history", "pool"], "orders"));
    const [chart, setChart] = useState<ChartMode>(() => oneOf(asked.get("view"), ["price", "depth", "pool", "rate"], "price"));
    const [interval, setIv] = useState(3600);
    const [punit, setPunit] = useState(0);
    const [zoom, setZoom] = useState(2);
    const [mode, setMode] = useState<Mode>("SPOT");
    const [picked, setPicked] = useState<{ price: Price; n: number } | null>(null);
    const [marked, setMarkedId] = useState<OrderId | null>(null);
    const [pending, setPending] = useState<Pending[]>([]);
    const [lendPreview, setLendPreview] = useState<number | null>(null);
    const [sheet, setSheet] = useState<Sheet | null>(null);
    const [toast, setToast] = useState<{ text: string; n: number } | null>(null);
    const [wanted, setWanted] = useState<{ base: number; quote: number; fee: number } | null>(null);

    const market = (marketId !== null && markets?.find((m) => m.id === marketId)) || null;
    const id = market?.id ?? null;
    const stage2 = features.stage2;
    const book = useLive(`book:${id}`, id !== null ? () => hooks.book(id) : null) ?? [];
    const orders = useLive(`orders:${who}`, user ? () => hooks.orders(null) : null) ?? [];
    const stops = useLive(`stops:${who}`, user ? () => hooks.stops(null) : null) ?? [];
    const balances = useLive(`balances:${who}:${id}`, user ? () => hooks.balances(null) : null) ?? [];
    // (The wallet's own list of the person's tokens: asked while a new market is being made, and not otherwise.)
    const listed = useLive(`listed:${who}`, user && sheet?.kind === "new" ? () => hooks.wallet_tokens : null);
    const extras = useLive(`extras:${who}`, user && stage2 ? () => hooks.order_extras : null) ?? [];
    const marginBalances = useLive(`mbal:${who}:${id}`, user && stage2 && id !== null ? () => hooks.margin_balances(id) : null) ?? [];
    const positions = useLive(`pos:${who}`, user && stage2 ? () => hooks.open_positions : null) ?? [];
    const margin = useLive(`margin:${id}`, stage2 && id !== null ? () => hooks.margin_market(id) : null) ?? null;
    // The newest rows of the history are held open here, whichever tab shows. One that could not be read is not an empty one.
    const tail = useLive(`history:${who}`, user ? () => hooks.history(null, null, null, HISTORY_PAGE, null) : null);
    const unread = tail && isUnread(tail) ? tail.unread : null;
    const kept = useLive(`kept:${who}`, user ? () => hooks.history_state : null) ?? { behind: false, failed: null };

    // THE PERSON'S FAVOURITES: the markets they starred (a setting of theirs), and by themselves the markets in which
    // they have orders, shares of the pool or a position.
    const stars = useLive(`stars:${who}`, user && home.favourites ? () => home.favourites! : null) ?? NO_STARS;
    const auto = autoFavourites(markets ?? [], orders, balances, positions);
    const favs: Favs = {
        stars, auto, signedIn: !!user,
        toggle(m) {
            if (!user) return hooks.sign_in();
            if (!auto.has(m)) void home.set_favourite?.(m, !stars.includes(m));
        },
    }; // prettier-ignore
    // A market opened by a card's Sell (or Buy): the order form is on that side. (The form keeps its side itself.)
    const side = market ? place.side : null;
    useEffect(() => {
        if (side) document.querySelector<HTMLButtonElement>(`#form .sides .${side === "SELL" ? "s" : "b"}:not([aria-pressed=true])`)?.click();
    }, [side, market?.id]);

    // Dark, light or the device's: the person's setting.
    useEffect(() => {
        const root = document.documentElement;
        if (settings.scheme === "auto") delete root.dataset.scheme;
        else root.dataset.scheme = settings.scheme;
    }, [settings.scheme]);

    // The one wake-up: the earliest time an order is to be cancelled. Also when the page opens.
    const next = orders.reduce<number | null>((t, o) => (o.expires !== null && o.auto !== "DUE" && (t === null || o.expires < t) ? o.expires : t), null);
    useEffect(() => {
        void hooks.tick();
    }, []);
    useEffect(() => {
        if (next === null) return;
        const wake = setTimeout(() => void hooks.tick(), Math.max(0, (next - hooks.now()) * 1000) + 200);
        return () => clearTimeout(wake);
    }, [next]);
    // An order seen past its time (the page opened after it, or its cancel did not leave): one call, in which the
    // plugin sends what the person permitted. A browser signs what a page's own call accounts for, and nothing a
    // plugin starts by itself. It follows what is shown; it is no timer.
    const due = orders.filter((o) => o.auto === "DUE").map((o) => String(o.id)).join(" ");
    useEffect(() => {
        if (due) void hooks.tick();
    }, [due]);

    // A market just made is shown as soon as the list has it.
    useEffect(() => {
        const made = wanted && markets?.find((m) => m.base.id === wanted.base && m.quote.id === wanted.quote && m.fee_ppm === wanted.fee);
        if (!made) return;
        setMarketId(made.id);
        setWanted(null);
    }, [wanted, markets, setMarketId]);

    const hide = useRef<ReturnType<typeof setTimeout> | null>(null);
    const say = useCallback((text: string) => {
        setToast((t) => ({ text, n: (t?.n ?? 0) + 1 }));
        if (hide.current) clearTimeout(hide.current);
        hide.current = setTimeout(() => setToast(null), 2200);
    }, []);
    const pages = useMemo(() => new HistoryPages((m, before, last) => first(hooks.history(m, null, null, last, before)).then(rowsOf)), []);

    const page = useMemo<Page>(
        () => ({
            hooks,
            features,
            settings,
            user,
            markets: markets ?? [],
            toast: say,
            // (Where the wallet must ask the person first, Home shows the wallet's page over this one and the intent waits.)
            async act(intent: Promise<Receipt>, done: string | ((applied: Receipt) => string)) {
                const r = await intent.catch((e: unknown): Receipt => ({ state: "REFUSED", id: null, refused: e instanceof Error ? e.message : String(e) }));
                if (r.state === "APPLIED") return say(typeof done === "string" ? done : done(r)), null;
                const refused = words(r.refused ?? "refused");
                say(refused);
                return refused;
            },
            read() {
                return this.act(hooks.request_read(), "Wallet shown");
            },
            go(m: MarketId) {
                setMarketId(m);
                setMarkedId(null);
            },
            goWhenListed: (base, quote, fee) => setWanted({ base, quote, fee }),
            open: setSheet,
        }),
        [features, settings, user, markets, say, setMarketId],
    );

    const toasted = toast && <div id="toast" role="status" key={toast.n}>{toast.text}</div>;
    // (No answer yet: nothing is said of the markets.)
    if (!markets) return <main id="app" data-ntab={ntab} />;
    // A NETWORK WITH NO MARKET YET: said, with the one thing to do about it.
    if (!markets.length)
        return (
            <PageContext.Provider value={page}>
                <main id="app" data-markets="none">
                    <section className="panel" id="nomarkets">
                        <div className="empty">
                            <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2"><path d="M8 38h32M12 30l8-9 7 6 9-13" /></svg>
                            No markets
                            <button className="first" id="firstmarket" onClick={() => (user ? setSheet({ kind: "new" }) : hooks.sign_in())}>{user ? "New market" : "Sign in"}</button>
                        </div>
                    </section>
                </main>
                {sheet?.kind === "new" && <NewMarket close={() => setSheet(null)} balances={balances} listed={listed} />}
                {toasted}
            </PageContext.Provider>
        ); // prettier-ignore
    // THE HOME: the markets, until one is chosen.
    if (!market)
        return (
            <PageContext.Provider value={page}>
                <MarketsHome favs={favs} stamp={stamp} go={go} />
                {sheet?.kind === "new" && <NewMarket close={() => setSheet(null)} balances={balances} listed={listed} />}
                {toasted}
            </PageContext.Provider>
        );

    const pick = (l: Level) => {
        setPicked((p) => ({ price: l.price, n: (p?.n ?? 0) + 1 }));
        if (narrow) setNtab("order");
    };
    // A row of the person's orders, marked on the depth chart.
    const mark = (order: OrderId | null) => {
        setMarkedId(order);
        const o = order !== null ? orders.find((x) => x.id === order) : undefined;
        const m = o && markets?.find((x) => x.id === o.market);
        if (!o || !m) return;
        setMarketId(m.id);
        setChart("depth");
        setZoom((z) => zoomFor(m, o.price, z));
        if (narrow) setNtab("chart");
    };
    const markedOrder = marked !== null ? orders.find((o) => o.id === marked && o.market === market.id) : undefined;
    const onPending = (p: Pending | null, key: number) => setPending((all) => (p ? [p, ...all] : all.filter((x) => x.key !== key)));

    return (
        <PageContext.Provider value={page}>
            <main id="app" data-ntab={ntab} data-stage2={stage2 ? "on" : "off"}>
                <Strip market={market} stamp={stamp} punit={punit} margin={margin} marginMode={mode === "MARGIN"} favs={favs} toHome={() => go(null)} />
                <nav id="ntabs" aria-label="Sections">
                    {NTABS.map(([t, text]) => <button key={t} data-ntab={t} aria-pressed={t === ntab} onClick={() => setNtab(t)}>{text}</button>)}
                </nav>
                <ChartPanel
                    market={market} book={book} mode={chart === "rate" && !margin ? "price" : chart} setMode={setChart} interval={interval} setInterval={setIv}
                    punit={punit} setPunit={setPunit} zoom={zoom} setZoom={setZoom} margin={margin}
                    marked={markedOrder ? { order: markedOrder, lend: markedOrder.kind === "LEND" } : null} preview={lendPreview}
                />
                <Book market={market} book={book} mine={orders} onPick={pick} />
                <Trades market={market} />
                <OrderForm
                    market={market} book={book} balances={balances} marginBalances={marginBalances} orderCount={orders.length} mode={mode} setMode={setMode}
                    picked={picked} onPending={onPending} onLendPreview={setLendPreview}
                    onPlaced={(rested) => { if (rested) setAtab("orders"); }}
                />
                <Account
                    market={market} orders={orders} extras={extras} stops={stops} balances={balances} marginBalances={marginBalances} positions={positions}
                    pending={pending} mode={mode} margin={margin} tab={atab} setTab={setAtab} marked={marked} setMarked={mark}
                    punit={punit} setPunit={setPunit} pages={pages} tail={tail && !isUnread(tail) ? tail : null} unread={unread !== null} kept={kept}
                />
                <Details market={market} book={book} stamp={stamp} margin={margin} orders={orders} extras={extras} unread={unread ?? kept.failed} />
            </main>
            <Sheets sheet={sheet} close={() => setSheet(null)} market={market} balances={balances} listed={listed} marginBalances={marginBalances} orders={orders} extras={extras} />
            {toasted}
        </PageContext.Provider>
    ); // prettier-ignore
}
