// THE PAGE. It knows where it is (lib/place.ts: the landing page, the
// list of all markets, a market, the docs), holds the live queries open,
// keeps what the person has chosen (tabs, chart), and hands both to the
// panels. Each place is loaded when it is first opened (parts.ts), a
// market's page too (trade.tsx): no place fetches another's. Everything
// it knows comes through `#hooks` (src/hooks.ts); it starts no timer to
// refresh. The one wake-up it sets is the plugin's (plugin.schema, "NO
// POLLING"): at the earliest time an order of the person is to be
// cancelled it calls `tick`, which reads nothing from the node.
import { hooks } from "#hooks";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { Docs, Landing, MarketsHome, NewMarket, Trade } from "#parts";

// (Of a market's page the names of its choices alone: nothing of it is loaded by this file.)
import type { AccountTab } from "./components/account";
import type { MarginSheet } from "./components/margin";
import type { ChartMode } from "./components/market";
import { TopBar, Unlisted } from "./components/top";
import type { Features, MarketId, Mode, OrderId, Price, Receipt, Settings, Side } from "./hooks";
import { accountKey, nobodyHere } from "./lib/account";
import { HISTORY_PAGE, HistoryPages, first, isUnread, rowsOf } from "./lib/history";
import { type Favs, autoFavourites, home } from "./lib/markets";
import { LANDING, type Place, forSomebody, readPlace, samePlace, writePlace } from "./lib/place";
import { readRows, unreadOf } from "./lib/rows";
import { useLive } from "./lib/use";
import { brokeOff } from "./lib/failure";
import type { NarrowTab } from "./trade";
import { type Front, type Page, PageContext, type Pending, type Sheet, said } from "./view";

const DEFAULTS: Settings = { scheme: "auto", default_expiry: null, tolerance: 5000 };
const NO_FEATURES: Features = { stage2: false };
const NO_STARS: MarketId[] = [];
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const oneOf = <T extends string>(v: string | null, all: readonly T[], or: T): T => (all.includes(v as T) ? (v as T) : or);

export function App() {
    const session = useLive("session", () => hooks.session);
    const settings = useLive("settings", () => hooks.settings) ?? DEFAULTS;
    const features = useLive("features", () => hooks.features) ?? NO_FEATURES;
    // THE LIST OF MARKETS: answered (an empty one is a network with no market yet), not come yet, or not to be read.
    const listing = useLive("markets", () => hooks.markets(100, null));
    const markets = listing && !isUnread(listing) ? listing : undefined;
    const stamp = useLive("stamp", () => hooks.stamp);
    const user = session?.user ?? null;
    // WHAT THE FIRST SCREEN STANDS ON, each decided before the next: nobody is signed in (lib/account.ts: nothing of a
    // market is drawn or said for a visitor, whatever the list answered); the list could not be read; it is not known
    // yet (who is signed in, or the list); the network has no market yet; there are markets.
    const nobody = nobodyHere(session);
    const front: Front = nobody ? "nobody" : listing && isUnread(listing) ? "unread" : !markets || !user ? "coming" : markets.length ? "trade" : "empty";
    const visitor = useRef(nobody);
    visitor.current = nobody;
    // (What is held open for the person is keyed by the account's number: lib/account.ts.)
    const who = accountKey(user);

    // WHERE THE PAGE IS (lib/place.ts: the address says it, and Back returns). `moves` counts the moves the person
    // made on the page itself: a place moved to is read from its top, or from the part asked for; a place come back to
    // by Back or Forward is where the browser left it.
    const [place, setPlace] = useState<Place>(readPlace);
    const [moves, setMoves] = useState(0);
    const to = useCallback((next: Place) => {
        if (!samePlace(readPlace(), next) || (next.at === "market" && next.side)) writePlace(next);
        setPlace(next);
        setMoves((n) => n + 1);
        // (narrow: the order form is a tab of its own)
        if (next.at === "market" && next.side) setNtab("order");
        // NOBODY IS SIGNED IN, AND THE PERSON PRESSED FOR A PLACE THAT IS SOMEBODY'S (a market, the list of them): the
        // sign-in round, which comes back to the address as it now stands, that place's. Only a press comes through
        // here: an address opened as it is starts nothing, and shows the landing page with its Sign in (`shown`).
        if (visitor.current && forSomebody(next)) hooks.sign_in();
    }, []);
    const go = useCallback((market: MarketId, side: Side | null = null) => to({ at: "market", market, side }), [to]);
    const setMarketId = useCallback((market: MarketId) => go(market), [go]);
    useEffect(() => {
        const read = () => setPlace(readPlace());
        addEventListener("popstate", read);
        addEventListener("hashchange", read);
        return () => {
            removeEventListener("popstate", read);
            removeEventListener("hashchange", read);
        };
    }, []);
    // (a market's page moved to is read from its top; the other places see to their own parts)
    useEffect(() => {
        if (moves && place.at === "market" && typeof scrollTo === "function") scrollTo(0, 0);
    }, [moves, place.at]);
    const marketId = place.at === "market" ? place.market : null;
    const [ntab, setNtab] = useState<NarrowTab>(() => oneOf(asked.get("tab"), ["chart", "book", "trades", "order", "account"], "chart"));
    const [atab, setAtab] = useState<AccountTab>(() => oneOf(asked.get("atab"), ["orders", "positions", "balances", "lending", "history", "pool"], "orders"));
    const [chart, setChart] = useState<ChartMode>(() => oneOf(asked.get("view"), ["price", "depth", "pool"], "price"));
    const [interval, setIv] = useState(3600);
    const [punit, setPunit] = useState(0);
    const [zoom, setZoom] = useState(2);
    // Spot or Margin is chosen for each market (`?margin=`, the mock: the form opens on Margin).
    const [modes, setModes] = useState<Record<MarketId, Mode>>({});
    const [msheet, setMsheet] = useState<MarginSheet | null>(null);
    const [picked, setPicked] = useState<{ price: Price; n: number } | null>(null);
    const [marked, setMarkedId] = useState<OrderId | null>(null);
    const [pending, setPending] = useState<Pending[]>([]);
    const [lendPreview, setLendPreview] = useState<number | null>(null);
    const [sheet, setSheet] = useState<Sheet | null>(null);
    const [toast, setToast] = useState<{ text: string; n: number } | null>(null);
    /** The text of the last failure as it came: for Details alone. */
    const [failed, setFailed] = useState<string | null>(null);
    const [wanted, setWanted] = useState<{ base: number; quote: number; fee: number } | null>(null);

    const market = (marketId !== null && markets?.find((m) => m.id === marketId)) || null;
    const id = market?.id ?? null;
    const stage2 = features.stage2;
    const book = useLive(`book:${id}`, id !== null ? () => hooks.book(id) : null) ?? [];
    const orders = useLive(`orders:${who}`, user ? () => hooks.orders(null) : null) ?? [];
    const stops = useLive(`stops:${who}`, user ? () => hooks.stops(null) : null) ?? [];
    // THE PERSON'S ROWS: a list that could not be read is not an empty one (`page.unread`, lib/rows.ts).
    const balancesAnswer = useLive(`balances:${who}:${id}`, user ? () => hooks.balances(null) : null);
    const balances = useMemo(() => readRows(balancesAnswer), [balancesAnswer]);
    // (The wallet's own list of the person's tokens: asked while a new market is being made, and not otherwise.)
    const listed = useLive(`listed:${who}`, user && sheet?.kind === "new" ? () => hooks.wallet_tokens : null);
    // MARGIN, as the plugin says it: the market's margin side, the person's margin account of the market shown, and
    // every market in which they owe or hold (the Positions tab). Asked where `features.margin` is on.
    const marginSide = useLive(`mside:${id}`, features.margin && id !== null ? () => hooks.margin_market(id) : null) ?? null;
    const accountAnswer = useLive(`macct:${who}:${id}`, user && features.margin && id !== null && marginSide?.open ? () => hooks.positions(id) : null);
    const everywhereAnswer = useLive(`mpos:${who}`, user && features.margin ? () => hooks.positions(null) : null);
    const account = useMemo(() => readRows(accountAnswer), [accountAnswer]);
    const everywhere = useMemo(() => readRows(everywhereAnswer), [everywhereAnswer]);
    const noBalances = unreadOf(balancesAnswer), noPositions = unreadOf(accountAnswer) ?? unreadOf(everywhereAnswer); // prettier-ignore
    const unreadRows = useMemo(() => ({ balances: noBalances, positions: noPositions }), [noBalances, noPositions]);
    // ONE ANSWER FOR THE MARKET SHOWN. The form's lines and the Positions pane's row of this market are drawn from the
    // same answer, the market's own account (`account`): one drawing changes both. The list of every market says the
    // other markets' rows, and this market's only where its own account has no row (it is not asked, or could not be
    // read). A row the list does not have yet stands where the list will have it (by the market's number).
    const own = account.find((p) => p.market === id);
    const positions = useMemo(() => {
        const list = everywhere;
        if (!own) return list;
        if (list.some((p) => p.market === own.market)) return list.map((p) => (p.market === own.market ? own : p));
        const next = list.findIndex((p) => p.market > own.market);
        return next < 0 ? [...list, own] : [...list.slice(0, next), own, ...list.slice(next)];
    }, [own, everywhere]);
    // (the mock-up's alone: lending, and the margin screens of the design before)
    const extras = useLive(`extras:${who}`, user && (stage2 || features.order_loan) ? () => hooks.order_extras : null) ?? [];
    const marginBalances = useLive(`mbal:${who}:${id}`, user && stage2 && id !== null ? () => hooks.margin_balances(id) : null) ?? [];
    const before = useLive(`pos:${who}`, user && stage2 && !features.margin ? () => hooks.open_positions : null) ?? [];
    const margin = useLive(`margin:${id}`, stage2 && id !== null ? () => hooks.lending_market(id) : null) ?? null;
    // THE MARKET'S MARGIN IS OPEN: the plugin says so of the market (`MarginMarket.open`); in the mock-up's design before,
    // the market has a lending side. Spot / Margin is offered by the form where this is so, and nowhere else.
    const marginOpen = features.margin ? !!marginSide?.open : !!margin;
    const mode: Mode = id !== null && marginOpen ? (modes[id] ?? (features.margin && asked.has("margin") ? "MARGIN" : "SPOT")) : "SPOT";
    const setMode = (m: Mode) => { if (id !== null) setModes((all) => ({ ...all, [id]: m })); }; // prettier-ignore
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
    const side = market && place.at === "market" ? place.side : null;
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

    // The address may ask for the New market sheet (`sheet=new`; `shares=<market>`: of that market's pool shares; `amount=`: the Token amount).
    const wantSheet = useRef(asked.get("sheet") === "new");
    useEffect(() => {
        if (!wantSheet.current || !markets || !user) return;
        wantSheet.current = false;
        const of = markets.find((m) => m.id === Number(asked.get("shares"))), amount = asked.get("amount"); // prettier-ignore
        setSheet({ kind: "new", ...(of ? { shares: { token: of.share_token, of: of.id } } : {}), ...(amount ? { amount } : {}) });
    }, [markets, user]);

    // The address may ask for the Transfer dialog of the open market's margin account (`sheet=transfer`), set as one of
    // its entries sets it: `dir=out`, out of the account (else into it); `place=wallet` or `spot`, the other place;
    // `token=<id>`, the token. It opens once the market's margin is known to be open and the person is signed in.
    const wantTransfer = useRef(asked.get("sheet") === "transfer");
    useEffect(() => {
        if (!wantTransfer.current || id === null || !user || !features.margin || !marginOpen) return;
        wantTransfer.current = false;
        const place = asked.get("place") === "wallet" ? "WALLET" : asked.get("place") === "spot" ? "SPOT" : null, token = asked.get("token"); // prettier-ignore
        setMsheet({ kind: "move", market: id, dir: asked.get("dir") === "out" ? "out" : "in", ...(place ? { place } : {}), ...(token ? { token: Number(token) } : {}) });
    }, [id, user, features.margin, marginOpen]);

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
            unread: unreadRows,
            toast: say,
            // (Where the wallet must ask the person first, Home shows the wallet's page over this one and the intent waits.)
            // A FAILURE IS SAID BY ITS KIND, in the page's own words, here and wherever the caller writes what this resolves
            // to. The word at the foot of the page is those words and never the text as it came.
            async act(intent: Promise<Receipt>, done: string | ((applied: Receipt) => string | null)) {
                const r = await intent.catch((e: unknown) => brokeOff(e));
                if ("state" in r && r.state === "APPLIED") {
                    // (null: the caller's word waits for an answer of its own, and nothing is said now)
                    const word = typeof done === "string" ? done : done(r);
                    if (word !== null) say(word);
                    return null;
                }
                const no = "state" in r ? said(r) : r;
                say(no.text);
                setFailed(no.raw);
                return no;
            },
            read() {
                return this.act(hooks.request_read(), "Wallet shown");
            },
            go(m: MarketId) {
                setMarketId(m);
                setMarkedId(null);
            },
            to,
            goWhenListed: (base, quote, fee) => setWanted({ base, quote, fee }),
            open: setSheet,
        }),
        [features, settings, user, markets, say, setMarketId, to, unreadRows],
    );

    const toasted = toast && <div id="toast" role="status" key={toast.n}>{toast.text}</div>;
    // THE LANDING PAGE AND THE DOCS are shown to everyone, signed in or not. THE LANDING PAGE IS ALSO WHAT STANDS AT
    // AN ADDRESS THAT CANNOT BE SHOWN: one that names a market the network does not have (a network with no market
    // yet has none: its one thing to do is the landing page's button), and, with nobody signed in, a market's and
    // the list's (somebody's places: the address stays, and signing in leads to it). WHERE THE LIST COULD NOT BE READ
    // a market's address is the list's place, which says so.
    const shown: Place =
        (nobody && forSomebody(place)) || (place.at === "market" && markets && !market) ? LANDING : front === "unread" && place.at === "market" ? { at: "markets" } : place;
    if (shown.at !== "market")
        return (
            <PageContext.Provider value={page}>
                <main id="app" data-at={shown.at}>
                    <TopBar place={shown} />
                    {shown.at === "landing" ? (
                        <Landing part={shown.part} moves={moves} favs={favs} go={go} front={front} />
                    ) : shown.at === "docs" ? (
                        <Docs doc={shown.doc} part={shown.part} moves={moves} />
                    ) : markets ? (
                        <MarketsHome favs={favs} stamp={stamp} go={go} />
                    ) : (
                        front === "unread" && <Unlisted />
                    )}
                </main>
                {sheet?.kind === "new" && <NewMarket close={() => setSheet(null)} balances={balances} listed={listed} />}
                {toasted}
            </PageContext.Provider>
        );
    // (No answer yet: nothing is said of the markets.)
    if (!market) return <main id="app" data-ntab={ntab} />;

    // A MARKET'S PAGE (trade.tsx), drawn of what is held open and chosen here.
    return (
        <PageContext.Provider value={page}>
            <Trade
                market={market} stamp={stamp} book={book} orders={orders} favs={favs} stops={stops} balances={balances} listed={listed} extras={extras}
                marginSide={marginSide} own={own} positions={positions} marginBalances={marginBalances} before={before} margin={margin}
                marginOpen={marginOpen} mode={mode} setMode={setMode} tail={tail && !isUnread(tail) ? tail : null} unread={unread} kept={kept} pages={pages} failed={failed}
                ntab={ntab} setNtab={setNtab} atab={atab} setAtab={setAtab} chart={chart} setChart={setChart} interval={interval} setInterval={setIv}
                punit={punit} setPunit={setPunit} zoom={zoom} setZoom={setZoom} picked={picked} setPicked={setPicked} marked={marked} setMarked={setMarkedId}
                pending={pending} setPending={setPending} lendPreview={lendPreview} setLendPreview={setLendPreview}
                sheet={sheet} setSheet={setSheet} msheet={msheet} setMsheet={setMsheet} go={setMarketId}
            />
            {toasted}
        </PageContext.Provider>
    ); // prettier-ignore
}
