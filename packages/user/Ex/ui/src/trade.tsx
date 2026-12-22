// A MARKET'S PAGE: the strip, the chart, the book, the trades, the order form, the person's own panel and every
// sheet they open. On a network it is FETCHED WHEN A MARKET IS FIRST OPENED (parts.ts): the landing page, the docs
// and the list of all markets load none of it. What it shows and what the person has chosen on it are the page's
// (app.tsx), which holds the live queries open and keeps the choices while another place is shown; this draws them.
import type { ComponentProps, Dispatch, SetStateAction } from "react";

import { Account, type AccountTab } from "./components/account";
import { zoomFor } from "./components/charts";
import { Sheets } from "./components/dialogs";
import { OrderForm } from "./components/form";
import { MarginForm, type MarginSheet, MarginSheets } from "./components/margin";
import { Book, ChartPanel, type ChartMode, Details, Strip, Trades } from "./components/market";
import type { Level, Market, MarketId, Mode, Order, OrderId, Position, Price, Stamp } from "./hooks";
import type { Favs } from "./lib/markets";
import { useNarrow } from "./lib/use";
import { type Pending, type Sheet, usePage } from "./view";

export type NarrowTab = "chart" | "book" | "trades" | "order" | "account";
const NTABS: [NarrowTab, string][] = [["chart", "Chart"], ["book", "Book"], ["trades", "Trades"], ["order", "Order"], ["account", "Account"]]; // prettier-ignore

type Set<T> = Dispatch<SetStateAction<T>>;
type OfAccount = ComponentProps<typeof Account>;
type OfChart = ComponentProps<typeof ChartPanel>;
type OfSheets = ComponentProps<typeof Sheets>;

export type TradeProps = {
    market: Market; stamp: Stamp | undefined; book: Level[]; orders: Order[];
    /** The person's favourites: the menu under the market's name, and the star beside it. */
    favs: Favs;
    stops: OfAccount["stops"]; balances: OfAccount["balances"]; listed: OfSheets["listed"]; extras: OfAccount["extras"];
    /** The market's margin side, the person's margin account of this market, and their accounts of every market. */
    marginSide: OfChart["rates"]; own: Position | undefined; positions: Position[];
    /** (the mock-up's alone) */
    marginBalances: OfAccount["marginBalances"]; before: OfAccount["before"]; margin: OfChart["margin"];
    marginOpen: boolean; mode: Mode; setMode: (m: Mode) => void;
    /** The history's newest rows; what is said where they could not be read; what the plugin keeps of it. */
    tail: OfAccount["tail"]; unread: string | null; kept: OfAccount["kept"]; pages: OfAccount["pages"];
    /** The text of the last failure as it came: for Details alone. */
    failed: string | null;
    // WHAT THE PERSON HAS CHOSEN (kept by the page while another place is shown)
    ntab: NarrowTab; setNtab: (t: NarrowTab) => void; atab: AccountTab; setAtab: (t: AccountTab) => void;
    chart: ChartMode; setChart: (m: ChartMode) => void; interval: number; setInterval: (iv: number) => void;
    punit: number; setPunit: (u: number) => void; zoom: number; setZoom: Set<number>;
    picked: { price: Price; n: number } | null; setPicked: Set<{ price: Price; n: number } | null>;
    marked: OrderId | null; setMarked: (id: OrderId | null) => void;
    pending: Pending[]; setPending: Set<Pending[]>; lendPreview: number | null; setLendPreview: (price: number | null) => void;
    sheet: Sheet | null; setSheet: (s: Sheet | null) => void; msheet: MarginSheet | null; setMsheet: (s: MarginSheet | null) => void;
    go: (market: MarketId) => void;
};

export default function Trade(p: TradeProps) {
    const page = usePage(), { features } = page; // prettier-ignore
    const narrow = useNarrow();
    const { market, book, orders, stamp, margin, extras, balances, marginBalances, mode, punit } = p;

    const pick = (l: Level) => {
        p.setPicked((was) => ({ price: l.price, n: (was?.n ?? 0) + 1 }));
        if (narrow) p.setNtab("order");
    };
    // A row of the person's orders, marked on the depth chart.
    const mark = (order: OrderId | null) => {
        p.setMarked(order);
        const o = order !== null ? orders.find((x) => x.id === order) : undefined;
        const m = o && page.markets.find((x) => x.id === o.market);
        if (!o || !m) return;
        p.go(m.id);
        p.setChart("depth");
        p.setZoom((z) => zoomFor(m, o.price, z));
        if (narrow) p.setNtab("chart");
    };
    const markedOrder = p.marked !== null ? orders.find((o) => o.id === p.marked && o.market === market.id) : undefined;
    const onPending = (one: Pending | null, key: number) => p.setPending((all) => (one ? [one, ...all] : all.filter((x) => x.key !== key)));
    const onPlaced = (rested: boolean) => { if (rested) p.setAtab("orders"); }; // prettier-ignore

    return (
        <>
            <main id="app" data-ntab={p.ntab} data-stage2={features.stage2 ? "on" : "off"}>
                <Strip market={market} stamp={stamp} punit={punit} favs={p.favs} />
                <nav id="ntabs" aria-label="Sections">
                    {NTABS.map(([t, text]) => <button key={t} data-ntab={t} aria-pressed={t === p.ntab} onClick={() => p.setNtab(t)}>{text}</button>)}
                </nav>
                <ChartPanel
                    market={market} book={book} mode={p.chart} setMode={p.setChart} interval={p.interval} setInterval={p.setInterval}
                    punit={punit} setPunit={p.setPunit} zoom={p.zoom} setZoom={p.setZoom} margin={margin} rates={p.marginSide}
                    marked={markedOrder ? { order: markedOrder, lend: markedOrder.kind === "LEND" } : null} preview={p.lendPreview}
                />
                <Book market={market} book={book} mine={orders} onPick={pick} />
                <Trades market={market} />
                {features.margin && mode === "MARGIN" ? (
                    <MarginForm
                        market={market} book={book} position={p.own} margin={p.marginSide} orders={orders} setMode={p.setMode}
                        picked={p.picked} onPending={onPending} onPlaced={onPlaced} open={p.setMsheet}
                    />
                ) : (
                    <OrderForm
                        market={market} book={book} balances={balances} marginBalances={marginBalances} orderCount={orders.length} mode={mode} setMode={p.setMode}
                        marginOpen={p.marginOpen} picked={p.picked} onPending={onPending} onLendPreview={p.setLendPreview} onPlaced={onPlaced}
                    />
                )}
                <Account
                    market={market} orders={orders} extras={extras} stops={p.stops} balances={balances} marginBalances={marginBalances} positions={p.positions} before={p.before} marginOpen={p.marginOpen}
                    pending={p.pending} mode={mode} margin={margin} tab={p.atab} setTab={p.setAtab} marked={p.marked} setMarked={mark}
                    punit={punit} setPunit={p.setPunit} pages={p.pages} tail={p.tail} unread={p.unread !== null} kept={p.kept}
                    openMargin={p.setMsheet}
                />
                <Details market={market} book={book} stamp={stamp} margin={margin} orders={orders} extras={extras} unread={p.unread ?? p.kept.failed} failed={p.failed} />
            </main>
            <Sheets sheet={p.sheet} close={() => p.setSheet(null)} market={market} balances={balances} listed={p.listed} marginBalances={marginBalances} orders={orders} extras={extras} />
            <MarginSheets sheet={p.msheet} close={() => p.setMsheet(null)} balances={balances} />
        </>
    ); // prettier-ignore
}
