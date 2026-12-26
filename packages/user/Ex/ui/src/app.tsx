// THE PAGE. It holds the live queries open, shows the view the address
// names (market, tabs, chart, form: lib/address.ts), and hands both to the
// panels. Everything it knows comes through `#hooks` (src/hooks.ts); it starts no timer to
// refresh. The one wake-up it sets is the plugin's (plugin.schema, "NO
// POLLING"): at the earliest time an order of the person is to be
// cancelled it calls `tick`, which reads nothing from the node. It makes
// the same call when the person comes back to the page (lib/back.ts).
import { hooks } from "#hooks";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { Account, type AccountTab, HISTORY_PAGE } from "./components/account";
import { zoomFor } from "./components/charts";
import { NewMarket, Sheets } from "./components/dialogs";
import { OrderForm } from "./components/form";
import { MarginForm, type MarginSheet, MarginSheets } from "./components/margin";
import { Book, ChartPanel, type ChartMode, Details, Strip, Trades } from "./components/market";
import type { Features, Level, MarketId, Mode, OrderId, Price, Quantity, Receipt, Settings } from "./hooks";
import { accountKey } from "./lib/account";
import { type NarrowTab, useView } from "./lib/address";
import { onComeBack } from "./lib/back";
import { HistoryPages, first, isUnread, rowsOf } from "./lib/history";
import { readRows, unreadOf } from "./lib/rows";
import { useLive, useNarrow } from "./lib/use";
import { brokeOff } from "./lib/failure";
import { type Asked, type Page, PageContext, type Pending, SUBMITTED, type Sheet, notDoneOf, notDoneSaid, said } from "./view";

const NTABS: [NarrowTab, string][] = [["chart", "Chart"], ["book", "Book"], ["trades", "Trades"], ["order", "Order"], ["account", "Account"]]; // prettier-ignore
const DEFAULTS: Settings = { scheme: "auto", default_expiry: null, tolerance: 5000 };
const NO_FEATURES: Features = { stage2: false };
/** The keys by which an address asks for a dialog (taken out of it as the dialog opens). */
const NEW_ASK = ["sheet", "shares", "amount"], TRANSFER_ASK = ["sheet", "dir", "place", "token"]; // prettier-ignore
// (What the address ASKED FOR as the page was loaded, beyond the view: a dialog, once. The view itself is lib/address.ts.)
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);

/** The clear space between the word at the foot of the page and the order button's box, where the word is moved over it. */
const NOTICE_CLEAR = 8;
/**
 * THE WORD AT THE FOOT OF THE PAGE ("Bought …", "Transferred") NEVER LIES ON THE ORDER BUTTON NOR ON ITS BOX. It
 * stands at the window's foot (ex.css `#toast`), and so does the button's box wherever the form is taller than the
 * window (a phone; a short window): the word would cover the button's lower edge and the room under it, where what a
 * refusal offers is pressed. So where the two would meet, the word stands clear of the box: under it, where the
 * window has the room there (a form that ends above the window's foot); else over it. Measured as the word is drawn,
 * and again while it stands whenever the box could have moved under it: the page scrolled, the window resized, the
 * box another height (an answer or an offer came into it). No timer.
 */
function Notice({ text }: { text: string }) {
    const ref = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const el = ref.current, box = document.getElementById("gobox"); // prettier-ignore
        if (!el) return;
        const place = () => {
            // (from where the style sheet puts it: only a word that would meet the box is moved)
            el.style.bottom = "";
            const kept = document.getElementById("gobox")?.getBoundingClientRect(), own = el.getBoundingClientRect(); // prettier-ignore
            if (!kept || kept.height <= 0 || own.left >= kept.right || own.right <= kept.left || own.bottom <= kept.top || own.top >= kept.bottom) return;
            const under = window.innerHeight - kept.bottom >= own.height + 2 * NOTICE_CLEAR;
            el.style.bottom = `${under ? NOTICE_CLEAR : Math.ceil(window.innerHeight - kept.top) + NOTICE_CLEAR}px`;
        };
        place();
        const sized = typeof ResizeObserver === "undefined" || !box ? null : new ResizeObserver(place);
        if (box) sized?.observe(box);
        window.addEventListener("scroll", place, true);
        window.addEventListener("resize", place);
        return () => {
            sized?.disconnect();
            window.removeEventListener("scroll", place, true);
            window.removeEventListener("resize", place);
        };
    }, [text]);
    return <div id="toast" role="status" ref={ref}>{text}</div>; // prettier-ignore
}

export function App() {
    const session = useLive("session", () => hooks.session);
    const settings = useLive("settings", () => hooks.settings) ?? DEFAULTS;
    const switches = useLive("features", () => hooks.features);
    const features = switches ?? NO_FEATURES;
    const markets = useLive("markets", () => hooks.markets(100, null));
    const stamp = useLive("stamp", () => hooks.stamp);
    const user = session?.user ?? null;
    // (What is held open for the person is keyed by the account's number: lib/account.ts.)
    const who = accountKey(user);
    const narrow = useNarrow();

    // THE VIEW IS THE ADDRESS'S (lib/address.ts): which market, which tabs, what the chart shows, which form.
    const { view, go, correct } = useView();
    const { market: marketId, ntab, atab, chart } = view;
    const [interval, setIv] = useState(3600);
    const [punit, setPunit] = useState(0);
    const [zoom, setZoom] = useState(2);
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

    const market = markets?.find((m) => m.id === marketId) ?? markets?.[0] ?? null;
    const id = market?.id ?? null;
    const stage2 = features.stage2;
    const book = useLive(`book:${id}`, id !== null ? () => hooks.book(id) : null) ?? [];
    const orders = useLive(`orders:${who}`, user ? () => hooks.orders(null) : null) ?? [];
    const stops = useLive(`stops:${who}`, user ? () => hooks.stops(null) : null) ?? [];
    // THE PERSON'S SWITCH for what the exchange sends by itself (`Page.sends`), as the plugin says it: a live answer,
    // never asked of the host from here. THE ONE QUESTION (`Page.allow`) is put by the press on "Send without asking"
    // and by nothing else: not as the page is drawn, not by an effect. A question not answered yes is remembered while
    // the page stands, for the line under that button (`Page.askedNo`); another person: nothing is remembered of it.
    const sends = useLive(`auto:${who}`, user ? () => hooks.auto_permission : null);
    const [askedNo, setAskedNo] = useState<string | null>(null);
    // THE PERSON'S ROWS: a list that could not be read is not an empty one (`page.unread`, lib/rows.ts).
    const balancesAnswer = useLive(`balances:${who}:${id}`, user ? () => hooks.balances(null) : null);
    const balances = useMemo(() => readRows(balancesAnswer), [balancesAnswer]);
    // (The wallet's own list of the person's tokens: asked while a new market is being made, and not otherwise.)
    const listed = useLive(`listed:${who}`, user && sheet?.kind === "new" ? () => hooks.wallet_tokens : null);
    // MARGIN, as the plugin says it: the market's margin side, the person's margin account of the market shown, and
    // every market in which they owe or hold (the Positions tab). Asked where `features.margin` is on.
    const sideAnswer = useLive(`mside:${id}`, features.margin && id !== null ? () => hooks.margin_market(id) : null);
    const marginSide = sideAnswer ?? null;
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
    // (the mock-up's alone: lending; `margin` here is the market's lending side)
    const extras = useLive(`extras:${who}`, user && stage2 ? () => hooks.order_extras : null) ?? [];
    const margin = useLive(`margin:${id}`, stage2 && id !== null ? () => hooks.lending_market(id) : null) ?? null;
    // THE MARKET'S MARGIN IS OPEN: the plugin says so of the market (`MarginMarket.open`). Spot / Margin is offered by
    // the form where this is so, and nowhere else.
    const marginOpen = !!features.margin && !!marginSide?.open;
    // THE FORM is the one the address names (`form=`); where it names none, Spot (the sample page of a margin state
    // opens on Margin: `Features.margin_first`). Margin only where the market's margin is open.
    const mode: Mode = id !== null && marginOpen ? (view.form ?? (features.margin_first ? "MARGIN" : "SPOT")) : "SPOT";
    // A PERSON'S MOVE names the market shown with it: the address then says the whole view, whatever the first market is later.
    const move = useCallback((to: Parameters<typeof go>[0]) => go({ market: id, ...to }), [go, id]);
    const setMode = (m: Mode) => move({ form: m });
    const setNtab = (t: NarrowTab) => move({ ntab: t });
    // (also the page's own move after an order that rests: the press took the person to the open orders, and Back returns)
    const setAtab = (t: AccountTab) => move({ atab: t });
    const setChart = (c: ChartMode) => move({ chart: c });
    // AN ADDRESS THAT NAMES WHAT IS NOT THERE is said truly, in place: a market this network has not (its first is
    // shown), a tab it does not offer (the open orders are), Margin where the market's margin is closed (Spot is).
    // Each only once it is KNOWN: the list has come, the switches have, the plugin has said of the market's margin.
    // A key that names nothing is taken out as the page starts.
    const noMarket = !!markets && marketId !== null && !markets.some((m) => m.id === marketId);
    const noTab = !!switches && ((atab === "positions" && !switches.margin) || (atab === "lending" && !switches.lending));
    const marginClosed = id !== null && !!switches && (!switches.margin || (sideAnswer !== undefined && !marginOpen));
    const noMargin = view.form === "MARGIN" && marginClosed;
    useEffect(() => correct({}), [correct]);
    useEffect(() => {
        if (noMarket) correct({ market: null });
    }, [noMarket, correct]);
    useEffect(() => {
        if (noTab) correct({ atab: "orders" });
    }, [noTab, correct]);
    useEffect(() => {
        if (noMargin) correct({ form: null });
    }, [noMargin, correct]);
    // The newest rows of the history are held open here, whichever tab shows. One that could not be read is not an empty one.
    const tail = useLive(`history:${who}`, user ? () => hooks.history(null, null, null, HISTORY_PAGE, null) : null);
    const unread = tail && isUnread(tail) ? tail.unread : null;
    const kept = useLive(`kept:${who}`, user ? () => hooks.history_state : null) ?? { behind: false, failed: null };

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
    // THE PERSON COMES BACK TO THE PAGE (lib/back.ts): the same call. In it the plugin asks the host for the person's
    // switch, which they may have changed in the host's settings meanwhile, and every row says what is true again.
    useEffect(() => onComeBack(hooks.shown, window, () => void hooks.tick()), []);

    // A market just made is shown as soon as the list has it.
    useEffect(() => {
        const made = wanted && markets?.find((m) => m.base.id === wanted.base && m.quote.id === wanted.quote && m.fee_ppm === wanted.fee);
        if (!made) return;
        go({ market: made.id });
        setWanted(null);
    }, [wanted, markets, go]);

    // The address may ask for the New market sheet (`sheet=new`; `shares=<market>`: of that market's pool shares; `amount=`: the Token amount).
    const wantSheet = useRef(asked.get("sheet") === "new");
    useEffect(() => {
        if (!wantSheet.current || !markets || !user) return;
        wantSheet.current = false;
        const of = markets.find((m) => m.id === Number(asked.get("shares"))), amount = asked.get("amount"); // prettier-ignore
        setSheet({ kind: "new", ...(of ? { shares: { token: of.share_token, of: of.id } } : {}), ...(amount ? { amount } : {}) });
        // (a dialog is no place: the ask is met, and leaves the address)
        correct({}, NEW_ASK);
    }, [markets, user, correct]);

    // The address may ask for the Transfer dialog of the open market's margin account (`sheet=transfer`), set as one of
    // its entries sets it: `dir=out`, out of the account (else into it); `place=wallet` or `spot`, the other place;
    // `token=<id>`, the token. It opens once the market's margin is known to be open and the person is signed in; where
    // the market's margin is known to be closed there is nothing to open, and the ask leaves the address all the same.
    const wantTransfer = useRef(asked.get("sheet") === "transfer");
    useEffect(() => {
        if (wantTransfer.current && marginClosed) {
            wantTransfer.current = false;
            correct({}, TRANSFER_ASK);
        }
        if (!wantTransfer.current || id === null || !user || !marginOpen) return;
        wantTransfer.current = false;
        const place = asked.get("place") === "wallet" ? "WALLET" : asked.get("place") === "spot" ? "SPOT" : null, token = asked.get("token"); // prettier-ignore
        setMsheet({ kind: "move", market: id, dir: asked.get("dir") === "out" ? "out" : "in", ...(place ? { place } : {}), ...(token ? { token: Number(token) } : {}) });
        correct({}, TRANSFER_ASK);
    }, [id, user, marginOpen, marginClosed, correct]);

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
            sends,
            askedNo: askedNo !== null && askedNo === who,
            // (Not a yes: the person said no, now or earlier, or closed the question, or no answer could be had. The
            // plugin cannot tell these apart; the button stays, with where the switch is changed under it.)
            async allow() {
                if (!(await hooks.allow_auto())) setAskedNo(who);
            },
            toast: say,
            // (Where the wallet must ask the person first, Home shows the wallet's page over this one and the intent waits.)
            // A FAILURE IS SAID BY ITS KIND, in the page's own words, here and wherever the caller writes what this resolves
            // to. The word at the foot of the page is those words and never the text as it came.
            async act(intent: Promise<Receipt>, done: string | ((applied: Receipt) => string | null), collateral?: (atoms: Quantity) => string, asked: Asked = "OTHER") {
                const r = await intent.catch((e: unknown) => brokeOff(e));
                // IN A BLOCK IS NOT DONE: a collection only, or an answer that could not be read, is said as what did
                // not happen, and the caller is told so as of a refusal (a form keeps what was typed).
                const not = "state" in r ? notDoneSaid(r, notDoneOf(asked)) : null;
                if ("state" in r && r.state === "APPLIED" && !not) {
                    // NOTHING SAYS WHAT BECAME OF THE ACTION: the transaction went through, and that is all that is
                    // said. The caller's word is one of what the action did, and is not asked for.
                    if (r.outcome !== "DONE") {
                        say(SUBMITTED[asked]);
                        return null;
                    }
                    // (null: the caller's word waits for an answer of its own, and nothing is said now)
                    const word = typeof done === "string" ? done : done(r);
                    if (word !== null) say(word);
                    return null;
                }
                const no = "state" in r ? (not ?? said(r, collateral)) : r;
                say(no.text);
                setFailed(no.raw);
                return no;
            },
            read() {
                return this.act(hooks.request_read(), "Wallet shown");
            },
            go(m: MarketId) {
                go({ market: m });
                setMarkedId(null);
            },
            goWhenListed: (base, quote, fee) => setWanted({ base, quote, fee }),
            open: setSheet,
        }),
        [features, settings, user, markets, say, unreadRows, go, sends, askedNo, who],
    );

    const toasted = toast && <Notice key={toast.n} text={toast.text} />;
    // (No answer yet: nothing is said of the markets.)
    if (!markets) return <main id="app" data-ntab={ntab} />;
    // A NETWORK WITH NO MARKET YET: said, with the one thing to do about it.
    if (!market)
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
        // (one move: the order's market, its depth chart, and where the page is narrow the chart's section)
        go({ market: m.id, chart: "depth", ...(narrow ? { ntab: "chart" as const } : {}) });
        setZoom((z) => zoomFor(m, o.price, z));
    };
    const markedOrder = marked !== null ? orders.find((o) => o.id === marked && o.market === market.id) : undefined;
    const onPending = (p: Pending | null, key: number) => setPending((all) => (p ? [p, ...all] : all.filter((x) => x.key !== key)));

    return (
        <PageContext.Provider value={page}>
            <main id="app" data-ntab={ntab} data-stage2={stage2 ? "on" : "off"}>
                <Strip market={market} stamp={stamp} punit={punit} />
                <nav id="ntabs" aria-label="Sections">
                    {NTABS.map(([t, text]) => <button key={t} data-ntab={t} aria-pressed={t === ntab} onClick={() => setNtab(t)}>{text}</button>)}
                </nav>
                <ChartPanel
                    market={market} book={book} mode={chart} setMode={setChart} interval={interval} setInterval={setIv}
                    punit={punit} setPunit={setPunit} zoom={zoom} setZoom={setZoom} margin={margin} rates={marginSide}
                    marked={markedOrder ? { order: markedOrder, lend: markedOrder.kind === "LEND" } : null} preview={lendPreview}
                />
                <Book market={market} book={book} mine={orders} onPick={pick} />
                <Trades market={market} />
                {mode === "MARGIN" ? (
                    <MarginForm
                        market={market} book={book} position={own} answered={accountAnswer !== undefined} margin={marginSide} orders={orders} setMode={setMode}
                        picked={picked} onPending={onPending} onPlaced={(rested) => { if (rested) setAtab("orders"); }} open={setMsheet}
                    />
                ) : (
                    <OrderForm
                        market={market} book={book} balances={balances} orderCount={orders.length} setMode={setMode} live={stamp?.live === true}
                        marginOpen={marginOpen} picked={picked} onPending={onPending} onLendPreview={setLendPreview}
                        onPlaced={(rested) => { if (rested) setAtab("orders"); }}
                    />
                )}
                <Account
                    market={market} orders={orders} extras={extras} stops={stops} balances={balances} positions={positions} marginOpen={marginOpen} rates={marginSide}
                    pending={pending} tab={atab} setTab={setAtab} marked={marked} setMarked={mark}
                    punit={punit} setPunit={setPunit} pages={pages} tail={tail && !isUnread(tail) ? tail : null} unread={unread !== null} kept={kept}
                    openMargin={setMsheet}
                />
                <Details market={market} book={book} stamp={stamp} margin={margin} orders={orders} extras={extras} unread={unread ?? kept.failed} failed={failed} />
            </main>
            <Sheets sheet={sheet} marginOpen={marginOpen} close={() => setSheet(null)} market={market} balances={balances} listed={listed} orders={orders} extras={extras} />
            <MarginSheets sheet={msheet} close={() => setMsheet(null)} balances={balances} />
            {toasted}
        </PageContext.Provider>
    ); // prettier-ignore
}
