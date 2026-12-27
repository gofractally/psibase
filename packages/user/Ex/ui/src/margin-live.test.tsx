// @vitest-environment happy-dom
// THE MARGIN SCREENS OVER THE PLUGIN'S OWN ANSWERS (queries/answers.fixture.json: the bytes the plugin's page test
// wrote over a margin play, in the contract's shapes as the live hooks hand them on), with the flags a network has
// (`margin` alone). Every figure the screens draw is compared with the plugin's answer, never with one worked out
// here; what the plugin does not know (null) is not drawn; a refusal is the plugin's kind, worded by the one table,
// with the button off; what the plugin has no answer for is not on the page. THE SPOT FORM's fee line and "You pay"
// are held here too, over the same answers of the play to a forced cover (the trade back pays over the fee).
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Balance, Entry, ExHooks, Features, Market, MarginMarket, MoveQuote, Order, OrderInput, OrderMost, Position, Quote, Receipt, Refusal, Trade } from "./hooks";
import { about, amount, grouped, units } from "./lib/num";
import { quoteCeil, quoteFloor } from "./lib/price";
import { readRows } from "./lib/rows";
import { shape } from "./lib/shape";
import fixture from "./queries/answers.fixture.json";
import type { Page } from "./view";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };
const cases = fixture as unknown as Record<string, { data: Record<string, unknown> }>;
/** The plugin's answer `name`, as the live hooks hand it on. */
const said = <T,>(name: string, field: string, ids = false) => shape(cases[name].data[field], ids) as T;
const LIVE: Features = { stage2: false, margin: true, margin_level: true, order_most: true, profit: true };
const APPLIED: Receipt = { state: "APPLIED", id: "1", refused: null };

let root: Root | null = null;
afterEach(async () => {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    root = null;
});
const settle = async () => {
    for (let i = 0; i < 12; i++) await act(async () => new Promise((r) => setTimeout(r, 5)));
};
const text = (selector: string) => document.querySelector(selector)?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const press = (selector: string) => act(async () => (document.querySelector(selector) as HTMLElement).click());
/** The balance in the margin form's head: its two lines, a token each, as they read. */
const held = () => [...document.querySelectorAll("#mcoll .of")].map((line) => line.textContent!.replace(/\s+/g, " ").trim());
const type = async (selector: string, value: string) => {
    const input = document.querySelector(selector) as HTMLInputElement;
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
/** A field is left: it loses the focus (to another control, or with the window). */
const leave = (selector: string) => act(async () => void document.querySelector(selector)!.dispatchEvent(new Event("focusout", { bubbles: true })));

// The margin play's market (1: token 1 with 4 places against token 2 with 2), and the person's account in it.
const market = { ...said<Market[]>("markets", "markets")[0] };
const side = said<MarginMarket>("margin-market", "marginMarket");
const position = said<Position[]>("positions", "positions")[0], owes = position.owes!; // prettier-ignore
const orders = said<Order[]>("orders-margin", "orders", true);
/** A margin level as the page writes one: the plugin's millionths, cut to two places (1,600,000: 1.60x). */
const times = (ppm: number) => (Math.floor(ppm / 1e4) / 100).toFixed(2) + "x";
/** A rate of interest as the page writes one: the plugin's millionths a year, to two places, and the page's one word for a rate. */
const apr = (ppm: number) => (ppm / 1e4).toFixed(2) + "% APR";
/** An amount of the base (1) or the quote (2) token as the page writes one that is owed, borrowed, paid back or needed: in four digits that say something. */
const coin = (atoms: bigint, token: number) => `${about(units(atoms, token === 1 ? 4 : 2), token === 1 ? 4 : 2)} ${token === 1 ? "issuer.#1" : "issuer.#2"}`;
/** WHAT A PERSON HOLDS (the margin balance in the form's head, a position's collateral, a long's size) is written to the last unit, as Balances writes it: 189,801.98, never 189,802. */
const has = (atoms: bigint, token: number) => `${amount(atoms, token === 1 ? 4 : 2)} ${token === 1 ? "issuer.#1" : "issuer.#2"}`;

/**
 * THE PLAY TO A FORCED COVER (the model's own play, in a market of its own: token 1 with 8 places against token 2 with
 * 4): the purchase on a loan before its press, the account right after it, and the account after the exchange sold
 * some of the collateral; the trade back right after.
 */
const coverMarket = { ...said<Market[]>("markets-cover", "markets")[0] };
const coverSide = said<MarginMarket>("margin-market-cover", "marginMarket");
const bought = said<Position[]>("positions-cover-price", "positions")[0], covered = said<Position[]>("positions-covered", "positions")[0]; // prettier-ignore
/** A price as the plugin says one (the two reserves of a pool standing at it), as a number of the market. */
const priceOf = (at: { base: bigint; quote: bigint }, m: Market) => (Number(at.quote) / Number(at.base)) * 10 ** (m.base.precision - m.quote.precision);
/** A price the page wrote is that figure, to the last place the page wrote. */
const isPrice = (wrote: string | null, at: { base: bigint; quote: bigint }, m: Market) => {
    const digits = (wrote ?? "").replace(/[^\d.]/g, "");
    return digits !== "" && Math.abs(Number(digits) - priceOf(at, m)) <= 0.5 / 10 ** (digits.split(".")[1]?.length ?? 0) + 1e-9;
};

/** The screens' context: the hooks answer the plugin's bytes; `calls` is every intent sent. */
async function mount(query: string, features: Features, hooks: Partial<ExHooks>, draw: (m: typeof import("./components/margin"), f: typeof import("./components/form")) => React.ReactNode, markets: Market[] = [market]) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?" + query);
    vi.resetModules();
    const margin = await import("./components/margin"), spot = await import("./components/form"); // prettier-ignore
    const { PageContext, needsMore, said: saidOf } = await import("./view");
    const calls: unknown[][] = [];
    const sent = (name: string) => (...args: unknown[]) => (calls.push([name, ...args]), Promise.resolve(APPLIED)); // prettier-ignore
    const all = {
        now: () => 1_800_100_000,
        sign_in: () => undefined,
        book: () => (h: (v: unknown[]) => void) => (h([]), () => undefined),
        parse_price: (_m: number, _s: string, typed: string) => (h: (v: unknown) => void) => (h({ limit: { quote: BigInt(Math.round(Number(typed) * 1000)), base: 100_000n }, rests_at: { m: 576, x: -8 }, shown: typed }), () => undefined),
        margin_market: () => (h: (v: MarginMarket) => void) => (h(side), () => undefined),
        positions: () => (h: (v: Position[]) => void) => (h([position]), () => undefined),
        take: sent("take"), place_limit: sent("place_limit"), to_margin: sent("to_margin"), to_spot: sent("to_spot"), withdraw_margin: sent("withdraw_margin"), deposit: sent("deposit"),
        ...hooks,
    } as unknown as ExHooks; // prettier-ignore
    const words: string[] = [];
    const page = {
        user: "alice", markets, hooks: all, features, settings: { scheme: "auto", default_expiry: null, tolerance: 5000 },
        unread: { balances: null, positions: null },
        toast: (word: string) => void words.push(word),
        act: async (intent: Promise<Receipt>, done: string | ((applied: Receipt) => string | null), collateral?: (atoms: bigint) => string) => {
            const r = await intent;
            // (a refusal that names an amount of collateral: as the page says it, by the amount the screen reads it with)
            if (r.refused && collateral && needsMore(r.refused) !== null) return saidOf(r, collateral).text;
            if (r.refused) return r.refused;
            const word = typeof done === "string" ? done : done(r);
            if (word !== null) words.push(word);
            return null;
        },
    } as unknown as Page; // prettier-ignore
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    const drawn = (node: (m: typeof margin, f: typeof spot) => React.ReactNode) => act(async () => root!.render(<PageContext.Provider value={page}>{node(margin, spot)}</PageContext.Provider>));
    await drawn(draw);
    await settle();
    /** `again`: the same screen drawn anew with other properties (the same component, as on a change of market). `words`: what the page said at its foot, in order. */
    return Object.defineProperties(calls, { again: { value: drawn }, words: { value: words } }) as unknown[][] & { again: typeof drawn; words: string[] };
}
const quoting = (name: string) => ({ quote: () => (h: (v: Quote) => void) => (h(said<Quote>(name, "quote")), () => undefined) }) as unknown as Partial<ExHooks>;
/** The hooks answer this quote, whatever is asked. */
const answering = (q: Quote | null) => ({ quote: () => (h: (v: Quote) => void) => (q && h(q), () => undefined) }) as unknown as Partial<ExHooks>;
/** "Fee" with a market's rate, as the fee line's label has it where nothing is charged over the fee. */
const feeAt = (m: Market) => `Fee ${(m.fee_ppm / 1e4).toFixed(2)}%`;
/** The fee line of a form or a sheet (`at`: what stands before its ids): its label, its figure, and what stands RIGHT UNDER it if that is the surcharge's line (its words, its figure). */
const feeLines = (at = "") => [text(`#${at}l-fee`), text(`#${at}fee`), document.querySelector(`#${at}r-fee`)?.nextElementSibling?.id === at + "r-surcharge" ? [text(`#${at}l-surcharge`), text(`#${at}surcharge`)] : null];
const formOf = (market: Market, account: Position | undefined = position, margin: MarginMarket = side, waiting: Order[] = orders) => (m: typeof import("./components/margin")) => <m.MarginForm market={market} book={[]} position={account} margin={margin} orders={waiting} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={() => undefined} />;
const form = formOf(market);

describe("a position, on a network", () => {
    it("says what is owed, the interest it runs at (the plugin's rate, as an APR, and no money a day), the collateral and the forced-cover price as the plugin answered them; which way and how much from what is owed; and draws nothing for what the plugin does not answer", async () => {
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[position]} orders={orders} stops={[]} open={() => undefined} />);
        // (a loan of the base token: a short of what is owed)
        expect([text(".pos [data-dir]"), text(".pos [data-size]"), text(".pos [data-borrowed] [data-owed]"), text(".pos [data-coll]")]).toEqual(["Short", coin(owes.amount, 1), coin(owes.amount, 1), has(position.held.base, 1) + " · " + has(position.held.quote, 2)]);
        // THE LOAN'S COST IS ITS RATE, the plugin's (`rate_ppm`), on the loan's line after an "@", as an APR; the cell holds
        // the loan and that, and nothing else: no money a day, and not the word "interest". One who hears the page is told
        // that the rate is the interest.
        const rate = document.querySelector(".pos [data-borrowed] .cost")!;
        expect([text(".pos [data-borrowed]"), rate.getAttribute("aria-label"), rate.getAttribute("title"), rate.getAttribute("role")]).toEqual([`${coin(owes.amount, 1)} @ ${apr(owes.rate_ppm)}`, `interest ${apr(owes.rate_ppm)}`, "Interest rate", "img"]);
        expect([text(".pos [data-borrowed] .cost"), [...document.querySelector(".pos [data-borrowed]")!.children].map((e) => e.className || Object.keys((e as HTMLElement).dataset).join())]).toEqual([`@ ${apr(owes.rate_ppm)}`, ["owed", "cost"]]);
        // THE FORCED-COVER PRICE IS THE PLUGIN'S (`at`), and under it the plugin's price a day on (`in_a_day`): each that
        // figure, written as a price of this market; they are two figures. THE SECOND SAYS WHAT MOVES IT: a day's interest.
        expect([isPrice(text(".pos [data-liq]"), owes.at!, market), isPrice(text(".pos [data-drift]"), owes.in_a_day!, market), /^≈ [\d,.]+ after a day's interest$/.test(text(".pos [data-drift]") ?? ""), text(".pos [data-drift]")!.startsWith(text(".pos [data-liq]")!)]).toEqual([true, true, true, false]);
        // THE MARGIN LEVEL is the plugin's figure, read (never a sum of the page's), and its bar is full well before it.
        expect([text(".pos .plevel .lvl b"), (document.querySelector(".pos .plevel .lb i") as HTMLElement).style.width, owes.level > 2_000_000]).toEqual([times(owes.level), "100%", true]);
        // WHAT THE PLUGIN HAS NO ANSWER FOR is not there: stops.
        expect([document.querySelector(".pos [data-stops]"), document.querySelector(".pos [data-sl]"), /Stop|Take profit/.test(text(".pos") ?? "")]).toEqual([null, null, false]);
        // (its waiting order: what a cancel would repay now, the plugin's figure, written with ≈)
        expect([text(".pos .pwait [data-back]"), text(".pos [data-waiting]")]).toEqual(["≈ " + coin(orders[0].cancel_repays!, 1), "1 waiting order"]);
        expect((document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled).toBe(!owes.holds);
    });

    it("a loan the plugin says is near its forced cover is marked so behind its level, in its row and in the form's head, and its forced-cover price stands in the warning's ink; one the plugin says is only under the market's figure says that, in plain ink", async () => {
        // (the plugin's answer of the play, with the plugin's words of a level low down: `near`, and `holds` false with it)
        const near: Position = { ...position, owes: { ...owes, level: 1_050_000, holds: false, near: true } }, under: Position = { ...near, owes: { ...near.owes!, near: false } }; // prettier-ignore
        const row = () => [document.querySelector(".pos")!.getAttribute("data-standing"), text(".pos .plevel .tag"), document.querySelector(".pos [data-liq]")!.className];
        const rows = await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[near]} orders={[]} stops={[]} open={() => undefined} />);
        expect(row()).toEqual(["near", "▲ Near liq. price", "warnink"]);
        await rows.again((m) => <m.MarginPositions positions={[under]} orders={[]} stops={[]} open={() => undefined} />);
        expect(row()).toEqual(["under", "Under " + times(side.open_margin_ppm), ""]);
        // THE FORM'S HEAD says the same of the same loan, beside the level's figure
        const head = () => [text("#mhead .mlv .tag"), text("#mlevel b"), document.querySelector("#mliqnow")!.className];
        const screen = await mount("", LIVE, answering(null), formOf(market, near));
        expect(head()).toEqual(["▲ Near liq. price", times(1_050_000), "warnink"]);
        await screen.again(formOf(market, under));
        expect(head()).toEqual(["Under " + times(side.open_margin_ppm), times(1_050_000), ""]);
    });

    it("says what the loan has won or lost as the plugin answered it: a shape and a sign with the amount, in the quote token, and the share, to the nearest hundredth of a percent; a share that rounds to nothing with no sign and dim; a dash in no colour where the plugin says none; and nothing of it where its flag is off", async () => {
        const row = (p: Position) => (m: typeof import("./components/margin")) => <m.MarginPositions positions={[p]} orders={[]} stops={[]} open={() => undefined} />;
        const figure = () => [text(".pos [data-pl]"), document.querySelector(".pos [data-pl]")!.className];
        /** The plugin's amount as the page writes one of the quote token (two places), and its share to the nearest hundredth of a percent (the test's own writing). */
        const won = owes.profit!, money = about(units(won.amount, 2), 2, 2), nearest = (ppm: number) => (Math.round(ppm / 100) / 100).toFixed(2) + "%"; // prettier-ignore
        // (the play's sale on loan has won)
        const screen = await mount("", LIVE, {}, row(position));
        expect([won.loss, ...figure()]).toEqual([false, `▲ +${money} issuer.#2 +${nearest(won.ppm)}`, "up"]);
        // A LOSS, of a share that is no whole hundredth: the other shape and sign, and the share TO THE NEAREST (22.4557% is 22.46%; cut, it read 22.45%)
        await screen.again(row({ ...position, owes: { ...owes, profit: { ...won, loss: true, ppm: 224_557 } } }));
        expect(figure()).toEqual([`▼ −${money} issuer.#2 −22.46%`, "down"]);
        // A SHARE THAT ROUNDS TO NOTHING (0.0049% lost): 0.00% with no sign, dim, in no colour of a loss; the amount beside it keeps its sign and its colour
        const share = () => [text(".pos [data-pl] > i"), document.querySelector(".pos [data-pl] > i")!.className];
        await screen.again(row({ ...position, owes: { ...owes, profit: { ...won, loss: true, ppm: 49 } } }));
        const nothing = [...share(), ...figure()];
        // (and one that does not, half a hundredth lost: its sign, and its colour the figure's own)
        await screen.again(row({ ...position, owes: { ...owes, profit: { ...won, loss: true, ppm: 50 } } }));
        expect([nothing, share()]).toEqual([["0.00%", "dim", `▼ −${money} issuer.#2 0.00%`, "down"], ["−0.01%", ""]]);
        // NOTHING OF THE LOAN HAS TRADED YET (the plugin says no figure): a dash, in no colour
        await screen.again(row({ ...position, owes: { ...owes, profit: null } }));
        expect(figure()).toEqual(["—", ""]);
        // (its flag off: nothing of it is drawn)
        await mount("", { ...LIVE, profit: false }, {}, row(position));
        expect([document.querySelector(".pos [data-pl]"), /Profit/.test(text(".pos") ?? "")]).toEqual([null, false]);
    });

    it("the profit figure is a button with a sign that it can be pressed, and a pointer resting on it is told what the figure counts; pressed, its guide: the price now as the row says it and the interest so far as the plugin says it, what is counted and what is not; it closes by its own close, by Escape and by a press outside it, the keys back on the figure, and a press inside it leaves it open", async () => {
        const FIGURE = ".pos .ppl", at = () => document.querySelector(FIGURE) as HTMLElement, guide = (part: string) => text(`#pguide [data-part="${part}"]`), onFigure = () => document.activeElement === at(); // prettier-ignore
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[position]} orders={[]} stops={[]} open={() => undefined} />);
        expect([at().tagName, at().getAttribute("title"), at().getAttribute("aria-expanded"), !!at().querySelector(".q"), document.querySelector("#pguide")]).toEqual(["BUTTON", "Interest so far counted in, the closing fee left out", "false", true, null]);
        await press(FIGURE);
        expect([text("#pguide h3"), at().getAttribute("aria-expanded")]).toEqual(["Profit / loss", "true"]);
        // (the price now is the row's own; the interest so far is the plugin's, of the token owed, and here it is some)
        const price = [...document.querySelectorAll(".pos .pgrid .stat")].find((cell) => cell.querySelector("small")?.textContent === "Price")!.querySelector("b")!.textContent;
        expect([guide("price"), guide("interest"), owes.profit!.interest > 0n]).toEqual([price, coin(owes.profit!.interest, 1), true]);
        expect([guide("counts"), guide("of"), guide("none")]).toEqual(["Interest so far counted in, the closing fee left out.", "It is what the loan has won or lost at the price now. What you traded with your own funds is not in it, and what still waits in an order is left out.", null]);
        await press("#pg-close");
        expect([document.querySelector("#pguide"), at().getAttribute("aria-expanded"), onFigure()]).toEqual([null, "false", true]);
        at().blur();
        await press(FIGURE);
        // (Escape: the browser tells an open sheet that it is cancelled)
        await act(async () => void document.querySelector("#pguide")!.dispatchEvent(new Event("cancel")));
        expect([document.querySelector("#pguide"), onFigure()]).toEqual([null, true]);
        at().blur();
        await press(FIGURE);
        await press('#pguide [data-part="of"]');
        expect([!!document.querySelector("#pguide"), onFigure()]).toEqual([true, false]);
        // (outside it: a press that lands on the sheet's own backdrop)
        await press("#pguide");
        expect([document.querySelector("#pguide"), onFigure()]).toEqual([null, true]);
    });

    it("the guide of a figure the plugin does not say (a dash) says that nothing of the loan has traded yet, and no price and no interest", async () => {
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[{ ...position, owes: { ...owes, profit: null } }]} orders={[]} stops={[]} open={() => undefined} />);
        await press(".pos .ppl");
        const guide = (part: string) => text(`#pguide [data-part="${part}"]`);
        expect([guide("none"), guide("price"), guide("interest"), guide("counts")]).toEqual(["Nothing of the loan has traded yet.", null, null, "Interest so far counted in, the closing fee left out."]);
    });

    it("a waiting order of which the plugin says no repayment (null, where the account's rows could not be said) has no repayment line and never a nought; one it says a repayment of has its line", async () => {
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[position]} orders={[{ ...orders[0], cancel_repays: null }]} stops={[]} open={() => undefined} />);
        expect([document.querySelector(".pos .pwait"), text(".pos [data-waiting]")]).toEqual([null, "1 waiting order"]);
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[position]} orders={orders} stops={[]} open={() => undefined} />);
        expect(document.querySelectorAll(".pos .pwait [data-back]").length).toBe(1);
    });

    it("that the collateral no longer carries is said so, and nothing can be taken out; one whose forced-cover price the plugin knows has it drawn, and the same a day on", async () => {
        const at = { base: 100_000n, quote: 2_500_000n }, later = { base: 100_000n, quote: 2_400_000n }; // prettier-ignore
        // (and a day's interest and a rate that no sum of the page's joins: the rate drawn is the plugin's rate, read)
        // (and what is owed far over what was borrowed: the row says what is owed, the interest in it)
        const under: Position = { ...position, owes: { ...owes, holds: false, at, in_a_day: later, interest_day: 120n, rate_ppm: 123_400, level: 1_180_000, amount: owes.borrowed * 2n } };
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[under]} orders={[]} stops={[]} open={() => undefined} />);
        expect([text(".pos [data-borrowed] [data-owed]"), text(".pos [data-size]")]).toEqual([coin(owes.borrowed * 2n, 1), coin(owes.borrowed * 2n, 1)]);
        expect([text(".pos .plevel"), (document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled, text(".pos .pwhy")]).toEqual(["Margin level1.18xUnder 1.25x", true, "Withdraw: 1.25x needed"]);
        expect((document.querySelector(".pos .plevel .lb i") as HTMLElement).style.width).toBe("18%");
        // (25,000.00 of the quote token for 10.0000 of the base token: 2,500 for one)
        expect([text(".pos [data-liq]"), text(".pos [data-drift]"), text(".pos [data-borrowed] .cost")]).toEqual(["≈ 2,500.00", "≈ 2,400.00 after a day's interest", "@ 12.34% APR"]);
        // THE PLUGIN'S LARGEST FIGURE stands for itself and anything over: said so, and the bar no fuller than full.
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[{ ...position, owes: { ...owes, level: 4_294_967_295 } }]} orders={[]} stops={[]} open={() => undefined} />);
        expect([text(".pos .plevel .lvl b"), (document.querySelector(".pos .plevel .lb i") as HTMLElement).style.width]).toEqual(["over 4,294x", "100%"]);
        // NO PRICE BRINGS A COVER (the plugin says none): no Liq. price, and no dash or zero in its place.
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[{ ...position, owes: { ...owes, at: null, in_a_day: null } }]} orders={[]} stops={[]} open={() => undefined} />);
        expect([document.querySelector(".pos [data-liq]"), document.querySelector(".pos [data-drift]"), /Liq\. price|—/.test(text(".pos .pgrid") ?? "")]).toEqual([null, null, false]);
    });

    it("the play to a forced cover: a purchase on a loan has the plugin's forced-cover price and the same a day on; after the exchange sold some of the collateral the row says the plugin's new price, less held and less owed, and that the collateral does not carry the loan", async () => {
        const row = (p: Position) => mount("", LIVE, { margin_market: () => (h: (v: MarginMarket) => void) => (h(coverSide), () => undefined), positions: () => (h: (v: Position[]) => void) => (h([p]), () => undefined) } as unknown as Partial<ExHooks>, (m) => <m.MarginPositions positions={[p]} orders={[]} stops={[]} open={() => undefined} />, [coverMarket]); // prettier-ignore
        const held = (p: Position) => `${amount(p.held.base, 8)} issuer.#1`, owed = (p: Position) => `${about(units(p.owes!.amount, 4), 4)} issuer.#2`; // prettier-ignore
        await row(bought);
        const before = [text(".pos [data-liq]"), text(".pos [data-drift]")];
        expect([text(".pos [data-dir]"), text(".pos [data-size]"), text(".pos [data-borrowed] [data-owed]"), bought.owes!.holds, (document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled]).toEqual(["Long", held(bought), owed(bought), true, false]);
        expect([isPrice(before[0], bought.owes!.at!, coverMarket), isPrice(before[1], bought.owes!.in_a_day!, coverMarket), isPrice(before[1], bought.owes!.at!, coverMarket)]).toEqual([true, true, false]);
        await row(covered);
        expect([text(".pos [data-size]"), text(".pos [data-borrowed] [data-owed]"), covered.held.base < bought.held.base, covered.owes!.amount < bought.owes!.amount]).toEqual([held(covered), owed(covered), true, true]);
        expect([isPrice(text(".pos [data-liq]"), covered.owes!.at!, coverMarket), isPrice(text(".pos [data-drift]"), covered.owes!.in_a_day!, coverMarket), text(".pos [data-liq]") === before[0]]).toEqual([true, true, false]);
        expect([covered.owes!.holds, text(".pos .plevel .lvl b"), (document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled, text(".pos .pwhy")]).toEqual([false, times(covered.owes!.level), true, "Withdraw: 1.25x needed"]);
    });
});

describe("the margin order form, on a network", () => {
    it("has no Stop tab; its row of parts is 25%, 50%, 75% and Max with no figure in it, and no most is written anywhere; says what the order borrows (now, where it waits) and what is owed after it as the plugin quotes it, and sends the order from the margin account", async () => {
        const rests = said<Quote>("quote-margin-rests", "quote").margin!;
        // (the market's rate of the token and the loan's own are two answers of the plugin: here they are two figures)
        const dearer: MarginMarket = { ...side, base: { ...side.base!, rate_ppm: owes.rate_ppm + 55_500 } };
        const calls = await mount("type=limit&side=sell&price=225&amount=40", LIVE, quoting("quote-margin-rests"), formOf(market, position, dearer));
        expect([[...document.querySelectorAll(".types button")].map((b) => b.textContent), document.querySelector("#mmax"), [...document.querySelectorAll(".pct button")].map((b) => b.textContent), text("#f-amount .lrow")]).toEqual([["Limit", "Market", "Transfer"], null, ["25%", "50%", "75%", "Max"], "Amount"]);
        // THE LOAN THAT STANDS says its rate, the loan's own as an APR, after an "@" on the line of what is owed: no money a day.
        expect([text("#mowed"), document.querySelector("#mowed .cost")!.getAttribute("aria-label")]).toEqual([`${coin(owes.amount, 1)} @ ${apr(owes.rate_ppm)}`, `interest ${apr(owes.rate_ppm)}`]);
        expect([text("#mowed [data-owed]"), text("#mowed .cost"), held()]).toEqual([coin(owes.amount, 1), `@ ${apr(owes.rate_ppm)}`, [has(position.held.base, 1), has(position.held.quote, 2)]]);
        // (the order borrows more of the token owed: its rate is said once, at the loan; the two lines are the money alone.
        // WHAT THE ORDER BORROWS IS AN EXACT AMOUNT OF THE ORDER, written to the token's last unit as what it pays is: the
        // play's 39.9999, never "40"; what is owed after is a figure "about", in four digits as it was)
        expect([text("#l-borrow"), text("#borrows"), text("#owedafter")]).toEqual(["Borrows now", has(rests.borrows, 1), "≈ " + coin(rests.owes_after, 1)]);
        // (PART OF THE ORDER RESTS: a pointer resting on "Margin level after" is told why the level reads as it does while the order waits)
        expect(document.querySelector("#r-after")!.getAttribute("title")).toBe("While the order waits, what is set aside for it does not count as collateral.");
        // (the level now is the position's and the level after is the quote's, each the plugin's own: they are two
        // figures; and so the forced-cover price now, the position's, and the one after the order, the quote's)
        expect([text("#mlevel b"), text("#mafter b")]).toEqual([times(owes.level), times(rests.level_after!)]);
        expect(rests.level_after).not.toBe(owes.level);
        expect([isPrice(text("#mliqnow"), owes.at!, market), isPrice(text("#mliq"), rests.at_after!, market), isPrice(text("#mliq"), owes.at!, market), text("#r-liq span")]).toEqual([true, true, false, "Liq. price"]);
        // THE HEAD SAYS THE LIQ. PRICE ALONE: the plugin has the price a day on (the Positions row says it, with its
        // cause), and the head, where it would stand beside the price as a second price with no word, does not draw it.
        expect([owes.in_a_day !== null, document.querySelector("[data-drift]"), document.querySelector("#mliqnow")!.closest("div")!.textContent]).toEqual([true, null, "Liq. price" + text("#mliqnow")]);
        expect([(document.querySelector("#go") as HTMLButtonElement).disabled, text("#go")]).toEqual([false, "Sell issuer.#1"]);
        await press("#go");
        await settle();
        expect(calls.map((c) => [c[0], (c[1] as { mode?: string }).mode, (c[1] as { side?: string }).side])).toEqual([["place_limit", "MARGIN", "SELL"]]);
    });

    it("a market order: borrows at the trade, or repays; and is sent as a take of the margin account", async () => {
        const takes = said<Quote>("quote-margin-takes", "quote").margin!, repays = said<Quote>("quote-margin-repays", "quote").margin!; // prettier-ignore
        let calls = await mount("type=market&side=sell&amount=60", LIVE, quoting("quote-margin-takes"), form);
        // (what it borrows, to the last unit: the play's 60.2615, never "60.26")
        expect([text("#l-borrow"), text("#borrows [data-owed]"), document.querySelector("#r-repay")]).toEqual(["Borrows", has(takes.borrows, 1), null]);
        // (ALL OF IT TRADES NOW, nothing waits: "Margin level after" has no such tip)
        expect([text("#mafter b") !== null, document.querySelector("#r-after")!.getAttribute("title")]).toEqual([true, null]);
        await press("#go");
        await settle();
        expect(calls.map((c) => [c[0], c[1], c[2], c[6]])).toEqual([["take", 1, "SELL", "MARGIN"]]);
        calls = await mount("type=market&side=buy&amount=30", LIVE, quoting("quote-margin-repays"), form);
        expect([text("#repays"), document.querySelector("#r-borrow"), text("#owedafter [data-owed]")]).toEqual([`≈ ${coin(repays.repays, 1)} of your loan`, null, "≈ " + coin(repays.owes_after, 1)]);
    });

    it("a market order the market fills only in part: how much it buys (or sells) and how much comes back stand before the press, the quote's own two figures; an order filled whole has neither line", async () => {
        const part = said<Quote>("quote-margin-clears", "quote"), whole = said<Quote>("quote-margin-takes", "quote"); // prettier-ignore
        // (the play's own: of 3,000 asked for, the market sells 329.3568 and the rest comes back; the other order is filled whole)
        expect([part.base > 0n, part.returned > 0n, part.base + part.returned, whole.returned]).toEqual([true, true, 30_000_000n, 0n]);
        await mount("type=market&side=buy&amount=3000", LIVE, quoting("quote-margin-clears"), form);
        // (written whole, to the token's last place: what the page says was bought after the press is the same figure)
        const exact = (atoms: bigint) => `${amount(atoms, 4)} issuer.#1`;
        expect([text("#l-part"), text("#part"), text("#l-returned"), text("#returned")]).toEqual(["Buys", exact(part.base), "Returned", exact(part.returned)]);
        // (the two lines stand together, the trade's figures after them)
        expect([document.querySelector("#r-part")?.nextElementSibling?.id, document.querySelector("#r-returned")?.nextElementSibling?.id]).toEqual(["r-returned", "r-avg"]);
        await mount("type=market&side=sell&amount=3000", LIVE, quoting("quote-margin-clears"), form);
        expect([text("#l-part"), text("#part"), text("#returned")]).toEqual(["Sells", exact(part.base), exact(part.returned)]);
        await mount("type=market&side=sell&amount=60", LIVE, quoting("quote-margin-takes"), form);
        expect([text("#avg") !== null, document.querySelector("#r-part"), document.querySelector("#r-returned")]).toEqual([true, null, null]);
    });
    it("a purchase on a loan from nothing owed: the forced-cover price it would have is the quote's; and no price is drawn of an account that owes nothing, or after an order that leaves nothing owed", async () => {
        const does = said<Quote>("quote-cover-price", "quote").margin!;
        const holds: Position = { ...bought, owes: null };
        // (the market's two rates are two figures here: the loan is of the quote token)
        const rates: MarginMarket = { ...coverSide, base: { ...coverSide.base!, rate_ppm: coverSide.quote!.rate_ppm + 20_000 } };
        const borrowed = `${about(units(does.borrows, 4), 4)} issuer.#2`;
        await mount("type=market&side=buy&amount=0.1", LIVE, quoting("quote-cover-price"), formOf(coverMarket, holds, rates, []), [coverMarket]);
        expect([document.querySelector("#mliqnow"), isPrice(text("#mliq"), does.at_after!, coverMarket)]).toEqual([null, true]);
        // NO LOAN STANDS: the order's own line says the interest the loan would run at, the market's rate of the token
        // it borrows, as an APR; "Owed after" is the money alone.
        expect([document.querySelector("#mowed"), text("#borrows [data-owed]"), text("#borrows .cost"), text("#owedafter")]).toEqual([null, borrowed, `@ ${apr(rates.quote!.rate_ppm)}`, "≈ " + borrowed]);
        // (a loan of that token stands: the rate is at the loan, in the head, and not said again at the order's line)
        await mount("type=market&side=buy&amount=0.1", LIVE, quoting("quote-cover-price"), formOf(coverMarket, bought, rates, []), [coverMarket]);
        expect([bought.owes!.token, text("#mowed .cost"), text("#borrows")]).toEqual([2, `@ ${apr(bought.owes!.rate_ppm)}`, borrowed]);
        // (a loan of the OTHER token stands: the head says that loan's rate, the order's line the rate of what it borrows)
        const other: Position = { ...bought, owes: { ...bought.owes!, token: 1, collateral_token: 2, rate_ppm: rates.base!.rate_ppm } };
        await mount("type=market&side=buy&amount=0.1", LIVE, quoting("quote-cover-price"), formOf(coverMarket, other, rates, []), [coverMarket]);
        expect([text("#mowed .cost"), text("#borrows .cost")]).toEqual([`@ ${apr(rates.base!.rate_ppm)}`, `@ ${apr(rates.quote!.rate_ppm)}`]);
        // (an order that pays the whole loan back: nothing is owed after it, and the plugin says no price)
        const clears = said<Quote>("quote-margin-clears", "quote").margin!;
        await mount("type=market&side=buy&amount=3000", LIVE, quoting("quote-margin-clears"), form);
        // (the line has its place, and says a dash)
        expect([clears.at_after, text("#r-liq"), document.querySelector("#mliq"), isPrice(text("#mliqnow"), owes.at!, market)]).toEqual([null, "Liq. price—", null, true]);
    });

    it("You pay is the quote's own figure: of a trade back after a forced cover it holds what the exchange charges over the fee, and of an order that waits what waits; the page adds nothing up", async () => {
        const back = said<Quote>("quote-after-cover", "quote"), waits = said<Quote>("quote", "quote"); // prettier-ignore
        // (the trade back: more than the trade and the fee at the market's rate, by what the plugin calls the surcharge)
        expect([back.surcharge > 0n, back.at_most > back.quote + (back.quote * BigInt(coverMarket.fee_ppm)) / 1_000_000n + 1n]).toEqual([true, true]);
        await mount("type=market&side=buy&amount=0.001", LIVE, quoting("quote-after-cover"), formOf(coverMarket, covered, coverSide, []), [coverMarket]);
        expect([text("#l-est"), text("#est")]).toEqual(["You pay", `≈ ${amount(back.at_most, 4, 4)} issuer.#2`]);
        // (a limit purchase that trades nothing and waits: what it takes is what waits)
        expect([waits.quote, waits.fee, waits.rests > 0n, waits.at_most > 0n]).toEqual([0n, 0n, true, true]);
        await mount("type=limit&side=buy&price=1.9&amount=1.5", LIVE, quoting("quote"), form);
        expect(text("#est")).toBe(`${amount(waits.at_most, 2, 2)} issuer.#2`);
        // IT IS THAT ONE FIGURE, AND NO SUM OF THE QUOTE'S OTHERS: the same answer with it seven atoms over what its
        // trade, its fee and what waits come to is written as it stands
        await mount("type=market&side=buy&amount=0.001", LIVE, answering({ ...back, at_most: back.at_most + 7n }), formOf(coverMarket, covered, coverSide, []), [coverMarket]);
        expect([back.at_most, text("#est")]).toEqual([back.quote + back.fee, `≈ ${amount(back.at_most + 7n, 4, 4)} issuer.#2`]);
    });

    it("You get, of a sale that waits, is never more than the person receives: what waits brings at its price, rounded DOWN to the atom", async () => {
        // (the plugin's reading of a sale that waits, with one atom more waiting: there the two roundings differ)
        const rests = said<Quote>("quote-margin-rests", "quote"), odd = { ...rests, rests: rests.rests + 1n, at_most: rests.at_most + 1n }; // prettier-ignore
        const brings = quoteFloor(odd.rests, odd.rests_at!);
        expect([odd.quote, quoteCeil(odd.rests, odd.rests_at!) - brings]).toEqual([0n, 1n]);
        await mount("type=limit&side=sell&price=2.25&amount=40.0001", LIVE, answering(odd), form);
        expect([text("#l-est"), text("#est")]).toEqual(["You get", `${amount(brings, 2, 2)} issuer.#2`]);
    });

    it("the fee line: Fee with the market's rate and the quote's fee; where the quote says a surcharge, Fee alone with the quote's fee, and right under it the surcharge, the quote's own figure in the same token: of a purchase the quote token, of a sale the base", async () => {
        const plain = said<Quote>("quote-cover-price", "quote"), back = said<Quote>("quote-after-cover", "quote"), sale = said<Quote>("quote-margin-takes", "quote"); // prettier-ignore
        // (the plugin's answers: none; a part of the fee, which is then far over the market's rate of the trade)
        expect([plain.surcharge, back.surcharge > 0n, back.fee > back.surcharge, back.fee > (back.quote * BigInt(coverMarket.fee_ppm) * 2n) / 1_000_000n, sale.surcharge > 0n, sale.fee > sale.surcharge]).toEqual([0n, true, true, true, true, true]);
        await mount("type=market&side=buy&amount=0.1", LIVE, quoting("quote-cover-price"), formOf(coverMarket, { ...bought, owes: null }, coverSide, []), [coverMarket]);
        expect([feeAt(coverMarket), feeLines()]).toEqual(["Fee 0.10%", [feeAt(coverMarket), `${amount(plain.fee, 4, 4)} issuer.#2`, null]]);
        expect(document.querySelector("#r-surcharge")).toBeNull();
        await mount("type=market&side=buy&amount=0.001", LIVE, quoting("quote-after-cover"), formOf(coverMarket, covered, coverSide, []), [coverMarket]);
        expect(feeLines()).toEqual(["Fee", `${amount(back.fee, 4, 4)} issuer.#2`, ["of which surcharge", `${amount(back.surcharge, 4, 4)} issuer.#2`]]);
        await mount("type=market&side=sell&amount=60", LIVE, quoting("quote-margin-takes"), form);
        expect(feeLines()).toEqual(["Fee", `${amount(sale.fee, 4, 4)} issuer.#1`, ["of which surcharge", `${amount(sale.surcharge, 4, 4)} issuer.#1`]]);
        // (AN ORDER THAT ONLY WAITS IS CHARGED NOTHING, AND THE LINE SAYS SO: "Fee" alone, no rate beside it, and 0 of the
        // token a purchase's fee is charged in; a dash would read as a figure that is missing)
        await mount("type=limit&side=buy&price=1.9&amount=1.5", LIVE, quoting("quote"), form);
        expect([text("#l-fee"), text("#fee"), document.querySelector("#r-surcharge")]).toEqual(["Fee", "0 issuer.#2", null]);
    });

    it("an order the plugin would refuse: the button is off before any press, its words are the kind's sentence with the plugin's figures, and what the refusal offers is a press that fills the field", async () => {
        const under = said<Quote>("quote-under-opening", "quote").refusal!, off = said<Quote>("quote-off-grid", "quote").refusal!; // prettier-ignore
        const calls = await mount("type=limit&side=sell&price=225&amount=3000", LIVE, quoting("quote-under-opening"), form);
        const go = () => document.querySelector("#go") as HTMLButtonElement;
        expect([go().disabled, text("#go"), text("#o-most"), text("#o-borrows")]).toEqual([true, `${coin(under.more!, 2)} more collateral needed`, `Max ${coin(under.most!, 1)}`, `borrows ${coin(under.most_borrow!, 1)}`]);
        // (nothing of an account after the order is drawn for an order that would be refused: the places say a dash)
        expect([text("#r-borrow"), text("#r-owed"), document.querySelector("#borrows"), document.querySelector("#owedafter")]).toEqual(["Borrows—", "Owed after—", null, null]);
        await press("#go");
        await press("#o-most");
        // (the press fills the whole figure, not the rounded one the button shows: nothing was sent by either press)
        expect([calls, (document.querySelector("#amount") as HTMLInputElement).value, under.most]).toEqual([[], "483.9224", 4_839_224n]);

        await mount("type=limit&side=sell&price=220.1&amount=40", LIVE, quoting("quote-off-grid"), form);
        expect([go().disabled, text("#go"), text("#o-below"), text("#o-above")]).toEqual([true, "This price has too many digits here", "218.75", "225.00"]);
        expect([off.below, off.above]).toEqual([{ m: 560, x: -8 }, { m: 576, x: -8 }]);
        // (a press on either fills the field with that price: the lower one, and then the upper one over it)
        await press("#o-below");
        expect((document.querySelector("#price") as HTMLInputElement).value).toBe("218.75");
        await press("#o-above");
        expect((document.querySelector("#price") as HTMLInputElement).value).toBe("225");

        for (const [name, says] of [["quote-owes-other", "You owe issuer.#1 in this market: repay it first"], ["quote-too-small", `The least loan is ${coin(10_000n, 1)}`], ["quote-not-open", "Margin is not open yet"]]) {
            await mount("type=limit&side=sell&price=225&amount=40", LIVE, quoting(name), form);
            expect([name, go().disabled, text("#go"), document.querySelector("#offers")]).toEqual([name, true, says, null]);
        }
    });

    // ---- THE PRICE FIELD SHOWS THE PRICE THE ORDER RESTS AT (form.tsx `useGridPrice`; the spot form's own tests of it,
    // with Enter, a press elsewhere, a paste and the two sides, are in app.test.tsx). Here the reader of a typed price
    // says of every figure that an order with it rests at 225 (576 × 2^-8 of the smallest units): 225 itself is that
    // price, and any other figure is none of the grid's.
    describe("the price field and the grid's price", () => {
        const value = (selector: string) => (document.querySelector(selector) as HTMLInputElement).value;
        /** The lines of what the order does, each by its name; the room of a line that is not said has none: its class. */
        const places = () => [...document.querySelectorAll("#mlines > div")].map((line) => line.id || line.className);
        const go = () => document.querySelector("#go") as HTMLButtonElement;
        const KEPT = ["r-borrow", "r-owed", "r-after", "r-liq", "r-est", "r-fee", "blank"];
        const sent = (calls: unknown[][]) => calls.map((c) => [c[0], (c[1] as OrderInput).side, (c[1] as OrderInput).limit]);

        it("a figure typed that is no grid price: \"Rests at\" stands while it is typed; the field left, it takes the grid's price, Total follows, the line is gone and its room stays, empty, at the foot; the order goes at that price", async () => {
            const calls = await mount("type=limit&side=sell&price=225&amount=40", LIVE, quoting("quote-margin-rests"), form);
            // (the address's own figure is a grid price: it stays as it is, and Total is of it)
            expect([value("#price"), value("#total"), places()]).toEqual(["225", "9,000", KEPT]);
            await type("#price", "226");
            await settle();
            expect([value("#price"), value("#total"), places(), document.querySelector("#rests")?.className]).toEqual(["226", "9,040", ["r-borrow", "r-owed", "r-after", "r-liq", "r-rests", "r-est", "r-fee"], "rest"]);
            await leave("#price");
            expect([value("#price"), value("#total"), places()]).toEqual(["225", "9,000", KEPT]);
            await press("#go");
            await settle();
            expect(sent(calls)).toEqual([["place_limit", "SELL", { quote: 576n, base: 256n }]]);
        });

        it("a price the address gave that is no grid price is nobody's typing: the field has the grid's price as the form opens, Total is of it, and no line says where the order rests", async () => {
            await mount("type=limit&side=sell&price=220.1&amount=40", LIVE, quoting("quote-margin-rests"), form);
            expect([value("#price"), value("#total"), document.querySelector("#r-rests"), places()]).toEqual(["225", "9,000", null, KEPT]);
        });

        it("a price a refusal offers is kept as the grid price it is: the order goes AT it, though the field's text read anew would rest elsewhere, and Total is of it", async () => {
            const off = said<Quote>("quote-off-grid", "quote"), waits = said<Quote>("quote-margin-rests", "quote"); // prettier-ignore
            // (the plugin's part here: every order is refused, with the two prices offered, but one at the lower of them, 218.75: 560 × 2^-8)
            const quote = (order: OrderInput) => (h: (v: Quote) => void) => (h(order.limit.quote * 256n === 560n * order.limit.base ? waits : off), () => undefined);
            const calls = await mount("type=limit&side=sell&price=220.1&amount=40", LIVE, { quote } as unknown as Partial<ExHooks>, form);
            expect([value("#price"), go().disabled, text("#o-below")]).toEqual(["225", true, "218.75"]);
            await press("#o-below");
            await settle();
            expect([value("#price"), value("#total"), go().disabled, text("#go"), document.querySelector("#r-rests")]).toEqual(["218.75", "8,750", false, "Sell issuer.#1", null]);
            await press("#go");
            await settle();
            expect(sent(calls)).toEqual([["place_limit", "SELL", { quote: 560n, base: 256n }]]);
        });

        it("a figure above the highest price the market takes: the button is off and says so, and does not ask for a price", async () => {
            await mount("type=limit&side=sell&price=225&amount=40", LIVE, quoting("quote-margin-rests"), form);
            await type("#price", "2" + "0".repeat(24));
            await settle();
            expect([go().disabled, text("#go")]).toEqual([true, "Price is above the highest here"]);
        });
    });

    it("what a failed press was answered with stands under the button of the market it was pressed in, and not under the button of another market", async () => {
        const refusing = { ...quoting("quote-margin-rests"), place_limit: () => Promise.resolve({ state: "REFUSED", id: null, refused: "token frozen" }) } as unknown as Partial<ExHooks>;
        const screen = await mount("type=limit&side=sell&price=225&amount=40", LIVE, refusing, form);
        await press("#go");
        await settle();
        expect(text("#msg")).toBe("token frozen");
        await screen.again(formOf({ ...market, id: 7 }));
        await settle();
        expect([text("#msg"), document.querySelector("#form")?.getAttribute("data-mode")]).toEqual(["", "margin"]);
    });

    it("the exchange's own refusal at a press that names how much more collateral the loan needs is said under the button with that amount, of the loan's collateral", async () => {
        // (a sale on a loan of token 1: its collateral is token 2)
        const refusing = { ...quoting("quote-margin-rests"), place_limit: () => Promise.resolve({ state: "REFUSED", id: null, refused: "needs more collateral: 12345" }) } as unknown as Partial<ExHooks>;
        await mount("type=limit&side=sell&price=225&amount=40", LIVE, refusing, form);
        await press("#go");
        await settle();
        expect(text("#msg")).toBe(`${coin(12_345n, 2)} more collateral needed`);
    });

    it("no amount passes: where the plugin says the smallest order, the button says the collateral is too little for it, with the plugin's figure, and there is no Max press, of a limit sale and of a market purchase; where it is the loan that refuses the smallest order, the kind's sentence with how much more, no Max press, and the way to add collateral is there", async () => {
        const go = () => document.querySelector("#go") as HTMLButtonElement;
        const sale = said<Quote>("quote-least-order", "quote").refusal!, buy = said<Quote>("quote-least-order-buy", "quote").refusal!, small = said<Quote>("quote-small-collateral", "quote").refusal!; // prettier-ignore
        // (what the plugin answered: the smallest order and no most; another figure for the purchase; neither where the loan refuses)
        expect([[sale.kind, sale.most, sale.least_order], [buy.kind, buy.most, buy.least_order], [small.kind, small.most, small.least_order, small.more! > 0n]]).toEqual([["UNDER_OPENING", null, 18n], ["UNDER_OPENING", null, 49n], ["UNDER_OPENING", null, null, true]]);
        let calls = await mount("type=limit&side=sell&price=225&amount=100", LIVE, quoting("quote-least-order"), form);
        expect([go().disabled, text("#go"), document.querySelector("#o-most"), document.querySelector("#offers")]).toEqual([true, `Too little in margin for the smallest order (${coin(sale.least_order!, 1)})`, null, null]);
        await press("#go");
        expect(calls).toEqual([]);
        calls = await mount("type=market&side=buy&amount=100", LIVE, quoting("quote-least-order-buy"), form);
        expect([go().disabled, text("#go"), document.querySelector("#o-most"), document.querySelector("#offers")]).toEqual([true, `Too little in margin for the smallest order (${coin(buy.least_order!, 1)})`, null, null]);
        // the loan refuses the smallest order: how much more collateral, and the press that adds it
        calls = await mount("type=limit&side=sell&price=225&amount=100", LIVE, quoting("quote-small-collateral"), form);
        expect([go().disabled, text("#go"), document.querySelector("#o-most"), document.querySelector("#offers"), (document.querySelector("#mmove") as HTMLButtonElement).disabled]).toEqual([true, `${coin(small.more!, 2)} more collateral needed`, null, null, false]);
        await press("#go");
        expect(calls).toEqual([]);
    });
    /**
     * A plugin's `order_most` for these tests: `answers` in their order, each said at once; null: held back until it is
     * let go (`log.say`). `log`: how many questions were opened, how many stand open, and what each asked.
     */
    const asking = (answers: (OrderMost | null)[]) => {
        const log = { opened: 0, open: 0, asked: [] as unknown[][], say: [] as ((v: OrderMost) => void)[] };
        const order_most = (...asked: unknown[]) => (h: (v: OrderMost) => void) => {
            let closed = false;
            log.opened++;
            log.open++;
            log.asked.push(asked);
            const answer = answers.shift();
            if (answer) h(answer);
            else log.say.push(h);
            return () => {
                if (!closed) log.open--;
                closed = true;
            };
        }; // prettier-ignore
        return { log, hooks: { order_most } as unknown as Partial<ExHooks> };
    };
    const parts = () => [...document.querySelectorAll<HTMLButtonElement>(".pct button")].map((b) => [b.textContent, b.disabled]);
    const busy = () => [...document.querySelectorAll<HTMLButtonElement>(".pct button")].filter((b) => b.getAttribute("aria-busy") === "true").map((b) => b.textContent);
    const typed = () => (document.querySelector("#amount") as HTMLInputElement).value;
    const off = [["25%", true], ["50%", true], ["75%", true], ["Max", true]], on = off.map(([word]) => [word, false]); // prettier-ignore
    it("no question for the most of an order is open while the form stands, with an amount typed and without; the row is 25%, 50%, 75% and Max with no figure, and no most is written", async () => {
        for (const query of ["type=limit&side=sell&price=225&amount=3000", "type=limit&side=sell&price=225", "type=market&side=sell&amount=40", "type=market&side=buy"]) {
            const { log, hooks } = asking([]);
            await mount(query, LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
            await settle();
            expect([query, log.opened, log.open, parts(), document.querySelector("#mmax"), text("#f-amount .lrow")]).toEqual([query, 0, 0, on, null, "Amount"]);
        }
    });
    it("where the plugin's refusal says that no amount passes, or the form has no price to ask the most at, Max and the parts of it are off: a press there asks nothing and writes nothing", async () => {
        // NO AMOUNT PASSES: the smallest order is too large; collateral is missing and the plugin offers no most
        for (const name of ["quote-least-order", "quote-small-collateral"]) {
            const { log, hooks } = asking([{ most: 40_000n, refused: null }]);
            await mount("type=limit&side=sell&price=225&amount=100", LIVE, { ...quoting(name), ...hooks }, form);
            expect([name, (document.querySelector("#go") as HTMLButtonElement).disabled, parts()]).toEqual([name, true, off]);
            await press('.pct [data-pct="100"]');
            expect([name, typed(), log.opened]).toEqual([name, "100", 0]);
        }
        // NO PRICE YET (a limit order with none typed): the button asks for one, and the row is off
        const { log, hooks } = asking([{ most: 40_000n, refused: null }]);
        await mount("type=limit&side=sell&price=225&amount=100", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
        expect(parts()).toEqual(on);
        await type("#price", "");
        expect([parts(), text("#go"), log.opened]).toEqual([off, "Enter a price", 0]);
        // (a plugin that cannot say the most at all: the row is off)
        await mount("type=limit&side=sell&price=225&amount=100", LIVE, quoting("quote-margin-rests"), form);
        expect(parts()).toEqual(off);
    });
    it("a press of Max or of a part opens ONE question for the most, of this market, side and price, takes its first answer and closes it; that part of the most goes into Amount, cut and never rounded up", async () => {
        // (the most is 4.6789 of token 1: a quarter of it is 1.169725, a half 2.33945, three quarters 3.509175)
        for (const [part, reads] of [[25, "1.1697"], [50, "2.3394"], [75, "3.5091"], [100, "4.6789"]] as const) {
            const { log, hooks } = asking([{ most: 46_789n, refused: null }]);
            await mount("type=limit&side=sell&price=225&amount=3000", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
            await press(`.pct [data-pct="${part}"]`);
            expect([part, typed(), log.opened, log.open, busy()]).toEqual([part, reads, 1, 0, []]);
            expect([log.asked[0][0], log.asked[0][1], log.asked[0][3]]).toEqual([market.id, "SELL", false]);
        }
        // (a market order: asked as one that takes, at its worst price)
        const { log, hooks } = asking([{ most: 46_789n, refused: null }]);
        await mount("type=market&side=buy", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
        await press('.pct [data-pct="100"]');
        expect([typed(), log.opened, log.open, log.asked[0][1], log.asked[0][3]]).toEqual(["4.6789", 1, 0, "BUY", true]);
    });
    it("while the most is awaited the pressed part says so and nothing else is held up; a newer press overtakes the older, whose question is closed and whose answer is dropped", async () => {
        const { log, hooks } = asking([null, null]);
        await mount("type=limit&side=sell&price=225&amount=3000", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
        await press('.pct [data-pct="100"]');
        expect([log.opened, log.open, busy(), parts(), typed(), (document.querySelector("#amount") as HTMLInputElement).disabled]).toEqual([1, 1, ["Max"], on, "3,000", false]);
        await press('.pct [data-pct="50"]');
        expect([log.opened, log.open, busy()]).toEqual([2, 1, ["50%"]]);
        // the older answer comes after all: it is dropped
        await act(async () => log.say[0]({ most: 990_000n, refused: null }));
        expect([typed(), busy(), log.open]).toEqual(["3,000", ["50%"], 1]);
        // the newer one: half of it goes into Amount, and nothing is open any more
        await act(async () => log.say[1]({ most: 46_789n, refused: null }));
        expect([typed(), busy(), log.open]).toEqual(["2.3394", [], 0]);
        // (and a later word of the same question, were one to come, changes nothing)
        await type("#amount", "7");
        await act(async () => log.say[1]({ most: 990_000n, refused: null }));
        expect(typed()).toBe("7");
    });
    it("another side, another kind of order or another price typed closes the question that is open and drops its answer", async () => {
        const changes: [string, () => Promise<void>][] = [
            ["the side", () => press(".sides button.b")],
            ["the kind of order", () => act(async () => ([...document.querySelectorAll(".types button")].find((b) => b.textContent === "Market") as HTMLElement).click())],
            ["the price", () => type("#price", "226")],
        ];
        for (const [what, change] of changes) {
            const { log, hooks } = asking([null]);
            await mount("type=limit&side=sell&price=225&amount=3000", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
            await press('.pct [data-pct="100"]');
            expect([what, log.opened, log.open, busy()]).toEqual([what, 1, 1, ["Max"]]);
            await change();
            expect([what, log.opened, log.open, busy()]).toEqual([what, 1, 0, []]);
            await act(async () => log.say[0]({ most: 46_789n, refused: null }));
            expect([what, typed()]).toEqual([what, "3,000"]);
        }
    });
    it("a press that finds nothing can be had writes nothing into Amount and says the exchange's own reason where the form says a refusal; with no reason said, that there is nothing to trade", async () => {
        for (const [refused, says] of [["under the opening margin", "Under the opening margin"], ["insufficient funds", "Not enough balance"], [null, "Nothing to trade at this price"]] as const) {
            const { log, hooks } = asking([{ most: 0n, refused }]);
            await mount("type=limit&side=sell&price=225&amount=3000", LIVE, { ...quoting("quote-margin-rests"), ...hooks }, form);
            expect(text("#msg")).toBe("");
            await press('.pct [data-pct="100"]');
            expect([refused, typed(), text("#msg"), log.opened, log.open, busy()]).toEqual([refused, "3,000", says, 1, 0, []]);
        }
    });
    it('what a refusal offers as "Max" is written cut, never rounded up: the figure typed as it reads is not more than the most; a press fills the whole of it', async () => {
        const under = said<Quote>("quote-under-opening", "quote");
        // (the most the refusal offers is 483.9876 of token 1: rounded to four digits 484, which is more than there is)
        await mount("type=limit&side=sell&price=225&amount=3000", LIVE, answering({ ...under, refusal: { ...under.refusal!, most: 4_839_876n } }), form);
        expect(text("#o-most")).toBe("Max 483.9 issuer.#1");
        await press("#o-most");
        expect(typed()).toBe("483.9876");
    });
});

describe("the Close sheet, on a network", () => {
    const sheet = (m: typeof import("./components/margin")) => <m.MarginSheets sheet={{ kind: "close", market: 1 }} close={() => undefined} balances={[]} />;
    it("what a short pays to buy back is the quote's own figure; its fee line is the forms': Fee alone with the surcharge under it where the quote says one, Fee with the market's rate where it says none, and a dash until the quote has come", async () => {
        const clears = said<Quote>("quote-margin-clears", "quote");
        expect([owes.token, clears.surcharge > 0n, clears.fee > clears.surcharge, clears.at_most]).toEqual([market.base.id, true, true, clears.quote + clears.fee]);
        await mount("", LIVE, quoting("quote-margin-clears"), sheet);
        expect(feeLines("c-")).toEqual(["Fee", `${amount(clears.fee, 2, 2)} issuer.#2`, ["of which surcharge", `${amount(clears.surcharge, 2, 2)} issuer.#2`]]);
        expect(text("#c-for")).toBe(`≈ ${amount(clears.at_most, 2, 2)} issuer.#2`);
        // (that one figure, and no sum of the quote's others; and the same answer with no surcharge)
        await mount("", LIVE, answering({ ...clears, at_most: clears.at_most + 700n, surcharge: 0n }), sheet);
        expect([text("#c-for"), feeLines("c-"), feeAt(market)]).toEqual([`≈ ${amount(clears.at_most + 700n, 2, 2)} issuer.#2`, [feeAt(market), `${amount(clears.fee, 2, 2)} issuer.#2`, null], "Fee 0.30%"]);
        // (the same purchase where the quote says a fee of nothing: "Fee" alone, no rate, and 0 of the line's token; never a dash)
        await mount("", LIVE, answering({ ...clears, fee: 0n, surcharge: 0n }), sheet);
        expect(feeLines("c-")).toEqual(["Fee", "0 issuer.#2", null]);
        // (no quote yet: the line is there with a dash, as the sheet's other lines are)
        await mount("", LIVE, answering(null), sheet);
        expect([feeLines("c-"), text("#c-for")]).toEqual([[feeAt(market), "—", null], "—"]);
    });
});

describe("a sheet opens with the focus on what is chosen", () => {
    const sheet = (m: typeof import("./components/margin")) => <m.MarginSheets sheet={{ kind: "close", market: 1 }} close={() => undefined} balances={[]} />;
    it("the Close sheet: the browser gives the focus to the sheet's first control, 25%; the page moves it to All, the part that is chosen, so that a ring drawn around the focus is around the choice", async () => {
        // (THE BROWSER'S OWN RULE stands in for it here, where there is none: a sheet shown takes the focus to its first control.)
        const dialog = HTMLDialogElement.prototype as { showModal?: () => void }, was = dialog.showModal, first: (string | null)[] = []; // prettier-ignore
        dialog.showModal = function (this: HTMLDialogElement) {
            this.setAttribute("open", "");
            const control = this.querySelector<HTMLElement>("button, input, select");
            control?.focus();
            first.push(control?.getAttribute("data-v") ?? null, (document.activeElement as HTMLElement | null)?.getAttribute("data-v") ?? null);
        };
        try {
            await mount("", LIVE, quoting("quote-margin-clears"), sheet);
            const at = document.activeElement as HTMLElement | null;
            expect([first, at?.parentElement?.id, at?.getAttribute("data-v"), at?.getAttribute("aria-pressed")]).toEqual([["25", "25"], "c-part", "100", "true"]);
        } finally {
            if (was) dialog.showModal = was;
            else delete dialog.showModal;
        }
    });
    it("the Transfer dialog opens with the focus in its amount, whatever opened it and whatever control the browser begins at: the press between From and To (Deposit, Withdraw, out of a margin account), or the choice of a place (into one)", async () => {
        // (THE BROWSER'S OWN RULE again: a sheet shown takes the focus to its first control; `first`: which one that was)
        const dialog = HTMLDialogElement.prototype as { showModal?: () => void }, was = dialog.showModal; // prettier-ignore
        let first: string[] = [];
        dialog.showModal = function (this: HTMLDialogElement) {
            this.setAttribute("open", "");
            const control = this.querySelector<HTMLElement>("button, input, select");
            control?.focus();
            first.push(control?.id || control?.parentElement?.id || "");
        };
        const row: Balance = { token: market.base, wallet: 900_000n, spot: 5_000_000n, in_orders: 0n, claimable: 0n };
        const hooks = { margin_move: () => (h: (v: MoveQuote) => void) => (h(said<MoveQuote>("move-in-repays", "marginMove")), () => undefined) } as unknown as Partial<ExHooks>;
        /** Deposit (out of the wallet) and Withdraw (into it): the dialog between the wallet and Spot. */
        const fund = (out: boolean) => (m: typeof import("./components/margin")) => <m.TransferSheet anchor="WALLET" market={null} out={out} other="SPOT" token={1} close={() => undefined} balances={[row]} />;
        const move = (dir: "in" | "out") => (m: typeof import("./components/margin")) => <m.MarginSheets sheet={{ kind: "move", market: 1, dir, token: 1 }} close={() => undefined} balances={[row]} />;
        try {
            const begun: (string | null)[][] = [];
            for (const draw of [fund(true), fund(false), move("in"), move("out")]) {
                first = [];
                await mount("", LIVE, hooks, draw);
                begun.push([...first, document.activeElement?.id ?? null]);
            }
            expect(begun).toEqual([["mv-swap", "mv-amt"], ["mv-swap", "mv-amt"], ["mv-place", "mv-amt"], ["mv-swap", "mv-amt"]]);
        } finally {
            if (was) dialog.showModal = was;
            else delete dialog.showModal;
        }
    });
});

/**
 * WHAT A CLOSE LEAVES. The judge here is THE SERVICE'S OWN RULE, as the tested model has it (none of the sheet's
 * figures is worked out here; the order the sheet SENDS is put before the rule):
 *  - a sale hands over its fee with it, out of the same account: the market's part of what is handed over, rounded
 *    up (`more`: the atoms a fee charged at several prices rounds up over that);
 *  - a loan is paid whole only by at least what is owed WHEN THE ORDER LANDS, and interest runs on until then.
 */
describe("the Close sheet: all of a position, and what stands after", () => {
    const sheet = (m: typeof import("./components/margin")) => <m.MarginSheets sheet={{ kind: "close", market: 1 }} close={() => undefined} balances={[]} />;
    const NOW = 1_800_100_000, F = BigInt(market.fee_ppm), REST = 1_000_000n - F; // prettier-ignore
    const filled = said<Quote>("quote-margin-takes", "quote"), clears = said<Quote>("quote-margin-clears", "quote"), no = said<Quote>("quote-owes-other", "quote"); // prettier-ignore
    const sentOf = (calls: unknown[][]) => calls.filter((c) => c[0] === "take").map((c) => c[3] as bigint);
    const base = (atoms: bigint) => `${amount(atoms, 4)} issuer.#1`;

    // ---- a long: 210 of the base token held, the quote token owed
    const HELD = 2_100_000n;
    const long: Position = { ...position, held: { base: HELD, quote: 0n }, owes: { ...owes, token: market.quote.id, collateral_token: market.base.id, collateral: HELD, amount: 720_400n, as_of: NOW } };
    /** What a sale of `a` takes out of the account: the amount and its fee. */
    const takes = (a: bigint, more = 0n) => a + (a * F + REST - 1n) / REST + more;
    /** The plugin's answer of a sale, by that rule: an order that takes more than the account holds is refused (it would borrow the other token), with its figures. */
    const selling = (more = 0n) => ({
        positions: () => (h: (v: Position[]) => void) => (h([long]), () => undefined),
        quote: (o: OrderInput) => (h: (v: Quote) => void) => {
            const out = takes(o.amount, more), fee = out - o.amount, got = o.amount * 2n; // prettier-ignore
            const figures = { base: o.amount, quote: got, fee, at_most: out, rests: 0n, rests_at: null, returned: 0n, surcharge: 0n };
            h(out > HELD ? { ...no, ...figures } : { ...filled, ...figures, margin: { ...filled.margin!, borrows: 0n, repays: long.owes!.amount, owes_token: null, owes_after: 0n, held_after: { base: HELD - out, quote: got - long.owes!.amount } } });
            return () => undefined;
        },
    }) as unknown as Partial<ExHooks>;

    it("All, of a long, sells all the account holds of the base token less the sale's own fee: the order sent takes what the account holds and one atom more would not pass; the sheet's figures are that order's; a part is that part of what is held", async () => {
        let calls = await mount("", LIVE, selling(), sheet);
        expect(text("#dlg h3")).toContain("long");
        await press("#dlg #ok");
        await settle();
        const [all] = sentOf(calls);
        expect([calls.length, takes(all) <= HELD, takes(all + 1n) > HELD]).toEqual([1, true, true]);
        // (and the sheet said that order before the press: drawn anew, its figures)
        calls = await mount("", LIVE, selling(), sheet);
        expect([text("#c-amount"), text("#c-fee"), (document.querySelector("#dlg #ok") as HTMLButtonElement).disabled]).toEqual([base(all), base(takes(all) - all), false]);
        // A PART: that part of what is held leaves the account, the fee in it
        for (const of of [25n, 50n, 75n]) {
            calls = await mount("", LIVE, selling(), sheet);
            await press(`#dlg #c-part [data-v="${of}"]`);
            await settle();
            await press("#dlg #ok");
            await settle();
            const [part] = sentOf(calls), leaves = (HELD * of) / 100n; // prettier-ignore
            expect([of, calls.length, takes(part) <= leaves, takes(part + 1n) > leaves]).toEqual([of, 1, true, true]);
        }
    });

    it("All, of a long, where the fee is rounded up at several prices: the plugin's quote is the judge, and the order sent is the one it accepts, with no more left than that rounding; what is left of the base token is said with what comes back", async () => {
        const calls = await mount("", LIVE, selling(3n), sheet);
        expect((document.querySelector("#dlg #ok") as HTMLButtonElement).disabled).toBe(false);
        const said = text("#c-back");
        await press("#dlg #ok");
        await settle();
        const [all] = sentOf(calls), left = HELD - takes(all, 3n); // prettier-ignore
        expect([calls.length, left >= 0n, left <= 3n]).toEqual([1, true, true]);
        expect(said).toBe(`≈ ${amount(all * 2n - long.owes!.amount, 2, 2)} issuer.#2${left > 0n ? " · " + base(left) : ""}`);
    });

    // ---- a short: the base token owed, as the play has it (a day's interest: the plugin's figure)
    const day = owes.interest_day;
    /** The account as of a reading `age` seconds old. */
    const short = (age: number): Position => ({ ...position, held: { base: 0n, quote: position.held.quote }, owes: { ...owes, as_of: NOW - age } });
    /** What is owed `seconds` after the reading: the interest of that time, by the day's figure, rounded up. */
    const owedAfter = (seconds: number) => owes.amount + (day * BigInt(seconds) + 86_399n) / 86_400n;
    /** The plugin's answer of a purchase, as of the reading: what of it pays the loan, and what is left over. */
    const buying = (account: Position) => (o: OrderInput) => (h: (v: Quote) => void) => {
        const cost = o.amount * 2n, fee = (cost * F + REST - 1n) / REST, pays = o.amount < owes.amount ? o.amount : owes.amount; // prettier-ignore
        h({ ...clears, base: o.amount, quote: cost, fee, at_most: cost + fee, returned: 0n, surcharge: 0n, margin: { ...clears.margin!, repays: pays, owes_token: pays < owes.amount ? owes.token : null, owes_after: owes.amount - pays, held_after: { base: o.amount - pays, quote: account.held.quote - cost - fee } } });
        return () => undefined;
    };
    const closing = (age: number) => ({ positions: () => (h: (v: Position[]) => void) => (h([short(age)]), () => undefined), quote: buying(short(age)) }) as unknown as Partial<ExHooks>;

    it("All, of a short, buys what is owed WHEN IT LANDS: a reading that is fresh, one atom stale, many atoms stale; ten minutes after the press nothing is owed, and no more is bought than that needs; a part buys that part of the reading", async () => {
        // (the play's loan grows an atom in about this many seconds)
        const atom = Math.floor(86_400 / Number(day));
        expect([owes.token, day > 0n, owedAfter(atom) - owes.amount, owedAfter(3 * 86_400) - owes.amount > 100n]).toEqual([market.base.id, true, 1n, true]);
        for (const age of [0, atom, 3 * 86_400]) {
            const calls = await mount("", LIVE, closing(age), sheet);
            expect(text("#dlg h3")).toContain("short");
            const lines = [text("#c-amount"), text("#c-repays"), text("#c-back")];
            await press("#dlg #ok");
            await settle();
            const [all] = sentOf(calls);
            // NOTHING IS OWED AFTER: at the press, and where the wallet asked first and the order landed ten minutes on
            expect([age, calls.length, all >= owedAfter(age), all >= owedAfter(age + 600)]).toEqual([age, 1, true, true]);
            // (and no more than twenty minutes of interest and an atom over what is owed at the press)
            expect(all - owedAfter(age) <= (day * 1200n) / 86_400n + 2n).toBe(true);
            // THE SHEET'S FIGURES ARE THAT ORDER'S: what it buys, what of it pays the loan, what is left over (both tokens)
            const left = all - owes.amount, cost = all * 2n, fee = (cost * F + REST - 1n) / REST; // prettier-ignore
            expect(lines).toEqual([base(all), `≈ ${about(units(owes.amount, 4), 4)} issuer.#1`, `≈ ${amount(position.held.quote - cost - fee, 2, 2)} issuer.#2 · ${base(left)}`]);
        }
        // A PART buys that part of what the reading says is owed, and nothing over it
        for (const of of [25n, 50n, 75n]) {
            const calls = await mount("", LIVE, closing(atom), sheet);
            await press(`#dlg #c-part [data-v="${of}"]`);
            await settle();
            await press("#dlg #ok");
            await settle();
            expect([of, sentOf(calls)]).toEqual([of, [(owes.amount * of + 99n) / 100n]]);
        }
    });

    it("a loan so small that a day's interest is under an atom: All still buys an atom over what the reading says", async () => {
        const tiny: Position = { ...position, held: { base: 0n, quote: position.held.quote }, owes: { ...owes, amount: 900n, interest_day: 0n, as_of: NOW } };
        const calls = await mount("", LIVE, { positions: () => (h: (v: Position[]) => void) => (h([tiny]), () => undefined), quote: buying(tiny) } as unknown as Partial<ExHooks>, sheet);
        await press("#dlg #ok");
        await settle();
        expect(sentOf(calls)).toEqual([901n]);
    });

    /**
     * THE CLOSE'S WORD (issues 2997 and 3027). A node says a block's events a transaction at a time, and the plugin
     * says its answer again after each: UNDER ONE BLOCK'S NUMBER THE PAGE HEARS THE ACCOUNT MORE THAN ONCE, and only the
     * last of them is the block whole. So, of the answers stamped with the receipt's block or a later one, in the order
     * they come: nothing owed is "Position closed" at once; a loan standing under exactly the receipt's block decides
     * nothing (the close's own transaction may not be in it yet), and the first answer of a LATER block decides (it
     * holds all of the receipt's block): what the order did. No row of the account, an account that could not be
     * read, a source that is not live while the word is waited for: what the order did, and nothing more is waited for.
     * While the word is waited for, the position's row is marked as being worked.
     *
     * KNOWN LIMIT, not hidden: a close that truly leaves a loan, which SOMETHING ELSE then pays whole in the very next
     * block (a transfer in from another device, a forced cover), is said as "Position closed": the page cannot tell
     * the last answer of a block from one in the middle of it (the plugin's answers carry no mark of "this block is
     * whole"), so it holds the first answer of the next block to be the account as the close left it. The position IS
     * closed by then; what the word leaves out is that the close alone did not do it. It is asserted below as it is.
     *
     * The account's answers, as the page hears them: `say` is one, stamped with a block (the same account again is one
     * too: the plugin says an answer again as it stands, at a press and at every block; `stampLive`: this answer's own
     * word of its source). `take` is answered when the test says: `applied` in a block (null: the receipt names none).
     * `live`: the plugin's word of its source. `quote`: the plugin's answer of the order (absent: a purchase's).
     */
    const heard = (first: Position, live = true, quote: unknown = buying(first)) => {
        const hears = new Set<(v: Position[], stamp?: { block: number; live: boolean }) => void>();
        let now = [first], at = 7, answer: (r: Receipt) => void = () => undefined; // prettier-ignore
        const hooks = {
            positions: () => (h: (v: Position[], stamp?: { block: number; live: boolean }) => void) => (hears.add(h), h(now, { block: at, live }), () => void hears.delete(h)),
            quote,
            take: () => new Promise<Receipt>((done) => (answer = done)),
        } as unknown as Partial<ExHooks>;
        return {
            hooks,
            say: (next: Position | null, block: number, stampLive = live) => act(async () => ((now = next ? [next] : []), (at = block), [...hears].forEach((h) => h(now, { block, live: stampLive })))),
            /** An answer in which the account could not be read (`stampLive`: the stamp's word of its source, whatever it is). */
            lose: (block: number, stampLive = false) => act(async () => [...hears].forEach((h) => h({ unread: "the wallet's words" } as unknown as Position[], { block, live: stampLive }))),
            applied: (block: number | null) => act(async () => answer({ ...APPLIED, block })),
            listening: () => hears.size,
        }; // prettier-ignore
    };
    const paid: Position = { ...position, held: { base: 9n, quote: 11_969_293n }, owes: null };
    const stands: Position = { ...position, held: { base: 9n, quote: 11_969_293n }, owes: { ...owes, amount: 10n } };
    /** The account as it stood at the press, a block on: the interest of the seconds between, and nothing else. */
    const aged: Position = { ...position, held: { base: 0n, quote: position.held.quote }, owes: { ...owes, amount: owes.amount + 1n, as_of: NOW + 3 } };
    const did = /^Bought [\d,.]+ issuer\.#1$/;
    /** The sheet of the play's short with the account's answers in hand (the last one stamped with block 7), its button pressed. `shut`: the sheet is taken away, as the page does after a press that was applied. */
    const pressed = async (live = true) => {
        const at = heard(short(0), live), calls = await mount("", LIVE, at.hooks, sheet); // prettier-ignore
        await press("#dlg #ok");
        return { ...at, words: calls.words, shut: () => calls.again(() => null) };
    };

    it("a close says one word, of its own answer (stamped with the receipt's block or a later one): \"Position closed\" where it says nothing is owed, what the order did where it has no row of the account; with the receipt where the answer came first; where the receipt came first NOTHING is said until the answer comes", async () => {
        // THE ANSWER FIRST, then the receipt
        let at = await pressed();
        await at.say(paid, 9);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // THE RECEIPT FIRST: the sheet goes and nothing is said; then the answer: closed
        at = await pressed();
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(paid, 9);
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // (the first answer came a block on: it is stamped later than the receipt's block, and is the close's)
        at = await pressed();
        await at.applied(9);
        await at.shut();
        await at.say(paid, 11);
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // IT HAS NO ROW of the account (it says nothing of what is owed): what the order did, once, and never "closed"
        for (const before of [true, false]) {
            at = await pressed();
            if (before) await at.say(null, 9);
            await at.applied(9);
            await at.shut();
            expect([before, at.words.length, at.listening()]).toEqual([before, before ? 1 : 0, before ? 0 : 1]);
            if (!before) await at.say(null, 9);
            expect([before, at.words.length, did.test(at.words[0]), at.listening()]).toEqual([before, 1, true, 0]);
            // (what a still later answer says is the Positions pane's to show: the sheet says no more)
            await at.say(paid, 10);
            expect(at.words.length).toBe(1);
        }
    });

    it("issue 2997: a block's events come a transaction at a time, and an answer is said after each: the answer stamped with the receipt's block in which the account is still as it stood (another's trade of that block came first) is not the close's word; the one that follows it under the same block is", async () => {
        // ANOTHER'S TRADE IS FIRST IN THE CLOSE'S OWN BLOCK (a bot trading in every block). What the page hears under the
        // receipt's block (9): the account again as it stood at the press, a block's interest more (the picture heard
        // block 9 with the other's trade); then the account after the close (the person's own transaction of block 9).
        // The receipt before both, between them, after both.
        const said: unknown[] = [];
        for (const receipt of [0, 1, 2]) {
            const at = await pressed(), answers = [aged, paid]; // prettier-ignore
            for (const [i, answer] of answers.entries()) if (i < receipt) await at.say(answer, 9);
            await at.applied(9);
            await at.shut();
            // (between the two, nothing is said yet and the close's answer is still listened for)
            if (receipt === 1) expect([at.words, at.listening()]).toEqual([[], 1]);
            for (const [i, answer] of answers.entries()) if (i >= receipt) await at.say(answer, 9);
            said.push([receipt, at.words, at.listening()]);
        }
        expect(said).toEqual([[0, ["Position closed"], 0], [1, ["Position closed"], 0], [2, ["Position closed"], 0]]); // prettier-ignore
    });

    it("a loan stands after the close (an atom short, as the service pays a loan): its answer under the receipt's block is not said (it may not be the block whole), however often it comes; the FIRST answer of a later block says what the order did, once, never \"Position closed\", and nothing after it is said", async () => {
        for (const before of [true, false]) {
            const at = await pressed();
            if (before) await at.say(stands, 9);
            await at.applied(9);
            await at.shut();
            if (!before) await at.say(stands, 9);
            await at.say(stands, 9);
            expect([before, at.words, at.listening()]).toEqual([before, [], 1]);
            await at.say(stands, 10);
            expect([before, at.words.length, did.test(at.words[0]), at.listening()]).toEqual([before, 1, true, 0]);
            await at.say(paid, 11);
            expect(at.words.length).toBe(1);
        }
        // (both came before the receipt: the word is said with the receipt)
        let at = await pressed();
        await at.say(stands, 9);
        await at.say(stands, 10);
        await at.say(paid, 11);
        await at.applied(9);
        await at.shut();
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        // (the first answer heard after the receipt is a later block's: it decides by itself)
        at = await pressed();
        await at.applied(9);
        await at.shut();
        await at.say(stands, 11);
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        // THE KNOWN LIMIT (the note above): the close left a loan, and something else paid it whole in the next block.
        // The first answer of that block is held to be the account as the close left it: "Position closed".
        for (const before of [true, false]) {
            at = await pressed();
            const next = async () => (await at.say(stands, 9), at.say(paid, 10));
            if (before) await next();
            await at.applied(9);
            await at.shut();
            if (!before) await next();
            expect([before, at.words, at.listening()]).toEqual([before, ["Position closed"], 0]);
        }
    });

    it("an answer stamped before the receipt's block is not the close's, whatever it says, before the receipt or after it: the account again as it stood at the press, a block's interest more, an account another press moved", async () => {
        // AS A NODE SAYS THEM: the account again as it stands at the press (block 7), the receipt of block 9, a block
        // between, and then the close's answer
        let at = await pressed();
        await at.say(short(0), 7);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(aged, 8);
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(paid, 9);
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // THE OTHER ORDER: again as it stands, a block between, the close's answer (and that one again a block on), then the receipt
        at = await pressed();
        await at.say(short(0), 7);
        await at.say(aged, 8);
        await at.say(paid, 9);
        await at.say(paid, 10);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // THE BLOCK BEFORE, WITH THE ACCOUNT MOVED (something else took the same token out; a loan stands): not the close's
        for (const before of [true, false]) {
            at = await pressed();
            if (before) await at.say(stands, 8);
            await at.applied(9);
            await at.shut();
            if (!before) await at.say(stands, 8);
            expect([before, at.words, at.listening()]).toEqual([before, [], 1]);
            await at.say(paid, 9);
            expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        }
        // THE BLOCK BEFORE, WITH NOTHING OWED (another press paid the loan a block earlier): not the close's either: nothing
        // is said of this press until its own answer comes
        for (const before of [true, false]) {
            at = await pressed();
            if (before) await at.say(paid, 8);
            await at.applied(9);
            await at.shut();
            if (!before) await at.say(paid, 8);
            expect([before, at.words, at.listening()]).toEqual([before, [], 1]);
            await at.say(paid, 9);
            expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        }
    });

    it("a receipt that names no block: nothing is claimed of the position: what the order did is said at the receipt, never \"Position closed\" for that press, and nothing is waited for, whatever the answers say on either side of it", async () => {
        for (const before of [true, false]) {
            const at = await pressed();
            if (before) await at.say(paid, 9);
            await at.applied(null);
            await at.shut();
            expect([before, at.words.length, did.test(at.words[0]), at.listening()]).toEqual([before, 1, true, 0]);
            await at.say(paid, 10);
            expect(at.words.length).toBe(1);
        }
    });

    it("a long's close: closed by its own answer, or Sold with the figure where a loan still stands a block on; a part says the position is reduced, a block on, and nothing after it whatever comes later", async () => {
        const play = async (part: boolean) => {
            const at = heard(long, true, selling().quote), calls = await mount("", LIVE, at.hooks, sheet); // prettier-ignore
            if (part) await press('#dlg #c-part [data-v="50"]');
            await settle();
            await press("#dlg #ok");
            return { ...at, words: calls.words, shut: () => calls.again(() => null) };
        };
        const sold: Position = { ...long, held: { base: 3n, quote: 3_000_000n }, owes: null };
        const half: Position = { ...long, held: { base: HELD / 2n, quote: 0n }, owes: { ...long.owes!, amount: 1n } };
        let at = await play(false);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(sold, 9);
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        at = await play(false);
        await at.applied(9);
        await at.shut();
        await at.say(half, 9);
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(half, 10);
        expect([at.words.length, /^Sold [\d,.]+ issuer\.#1$/.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        at = await play(true);
        await at.applied(9);
        await at.shut();
        await at.say(half, 9);
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.say(half, 10);
        expect([at.words, at.listening()]).toEqual([["Position reduced"], 0]);
        await at.say(sold, 11);
        expect(at.words).toEqual(["Position reduced"]);
    });

    it("an account that could not be read is no answer of the close and no answer of its block: where one is waited for, what the order did is said at once, and nothing is waited for after one; the account read in the same block is the close's answer all the same", async () => {
        // THE RECEIPT FIRST, then the account cannot be read (even in an earlier block): what the order did, once
        let at = await pressed();
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([[], 1]);
        await at.lose(8);
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        await at.say(paid, 9);
        expect(at.words.length).toBe(1);
        // NOT READ FIRST (whatever its stamp says of the source), then the receipt: nothing is waited for
        at = await pressed();
        await at.lose(9, true);
        await at.applied(9);
        await at.shut();
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        // NOT READ, AND THEN READ IN THE SAME BLOCK, then the receipt: the account read is the close's answer
        at = await pressed();
        await at.lose(9, true);
        await at.say(paid, 9);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
    });

    it("not live (the plugin's word of its source): nothing is waited for: the receipt says what the order did; the close's answer that came before it is still heard; and a source that stops being live WHILE the word is waited for ends the wait: what the answer settles is said, and else what the order did, never \"Position closed\" of a loan that stands", async () => {
        let at = await pressed(false);
        await at.applied(9);
        await at.shut();
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        at = await pressed(false);
        await at.say(paid, 9);
        await at.applied(9);
        await at.shut();
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
        // (a loan stands under the receipt's block, and no later block will be heard: what the order did, with the receipt)
        at = await pressed(false);
        await at.say(stands, 9);
        await at.applied(9);
        await at.shut();
        expect([at.words.length, did.test(at.words[0]), at.listening()]).toEqual([1, true, 0]);
        // LIVE AT THE PRESS AND AT THE RECEIPT, a loan standing under the receipt's block: the word is waited for. Then an
        // answer says its source is not live: of the receipt's block with the loan still standing, or of an earlier block
        // (the account as it stood): no later block's answer is to come: what the order did, once
        for (const [answer, block] of [[stands, 9], [aged, 8]] as const) {
            at = await pressed();
            await at.applied(9);
            await at.shut();
            await at.say(stands, 9);
            expect([block, at.words, at.listening()]).toEqual([block, [], 1]);
            await at.say(answer, block, false);
            expect([block, at.words.length, did.test(at.words[0]), at.listening()]).toEqual([block, 1, true, 0]);
            await at.say(paid, 10);
            expect(at.words.length).toBe(1);
        }
        // (... and one that says nothing is owed under the receipt's block settles it, live or not)
        at = await pressed();
        await at.applied(9);
        await at.shut();
        await at.say(stands, 9);
        await at.say(paid, 9, false);
        expect([at.words, at.listening()]).toEqual([["Position closed"], 0]);
    });

    it("while the close's word is waited for, the position's row says the press is being worked: marked busy, with its bar, from the receipt until the word, however the wait ends; no other market's row is marked, nothing in the row is turned off, and a close whose word is said with its receipt marks nothing", async () => {
        const rows = (m: typeof import("./components/margin")) => <m.MarginPositions positions={[short(0), { ...short(0), market: 2 }]} orders={[]} stops={[]} open={() => undefined} />;
        const both = (m: typeof import("./components/margin")) => <>{rows(m)}{sheet(m)}</>; // prettier-ignore
        /** Of each market's row: whether it says it is busy, and how many bars it draws. */
        const marks = () => [1, 2].map((id) => [document.querySelector(`[data-pos="${id}"]`)!.getAttribute("aria-busy"), document.querySelectorAll(`[data-pos="${id}"] .pwork`).length]);
        const off = () => [...document.querySelectorAll<HTMLButtonElement>('[data-pos="1"] button')].map((b) => b.disabled);
        const NONE = [[null, 0], [null, 0]], WORKED = [["true", 1], [null, 0]]; // prettier-ignore
        const play = async () => {
            const at = heard(short(0)), calls = await mount("", LIVE, at.hooks, both, [market, { ...market, id: 2 }]); // prettier-ignore
            const before = [marks(), off()];
            await press("#dlg #ok");
            return { ...at, before, words: calls.words, shut: () => calls.again(rows) };
        };
        // THE RECEIPT FIRST: marked from the receipt; an answer that settles nothing leaves it; the word ends it
        let at = await play();
        expect([at.before[0], marks(), at.before[1].length > 0]).toEqual([NONE, NONE, true]);
        await at.applied(9);
        await at.shut();
        expect([marks(), off(), at.words]).toEqual([WORKED, at.before[1], []]);
        await at.say(stands, 9);
        expect([marks(), at.words]).toEqual([WORKED, []]);
        await at.say(stands, 10);
        expect([marks(), at.words.length]).toEqual([NONE, 1]);
        // (... "Position closed" ends it too; an account that could not be read too)
        at = await play();
        await at.applied(9);
        await at.shut();
        expect(marks()).toEqual(WORKED);
        await at.say(paid, 9);
        expect([marks(), at.words]).toEqual([NONE, ["Position closed"]]);
        at = await play();
        await at.applied(9);
        await at.shut();
        expect(marks()).toEqual(WORKED);
        await at.lose(8);
        expect([marks(), at.words.length]).toEqual([NONE, 1]);
        // THE WORD WITH THE RECEIPT (its answer came first; the receipt names no block): never marked
        at = await play();
        await at.say(paid, 9);
        await at.applied(9);
        await at.shut();
        expect([marks(), at.words]).toEqual([NONE, ["Position closed"]]);
        at = await play();
        await at.applied(null);
        await at.shut();
        expect([marks(), at.words.length]).toEqual([NONE, 1]);
    });

    it("a sheet that stood open while its reading aged: the press sizes the order anew and sends nothing; the sheet says the new order, and the next press sends that one", async () => {
        let now = NOW;
        const calls = await mount("", LIVE, { ...closing(0), now: () => now } as unknown as Partial<ExHooks>, sheet);
        const before = text("#c-amount");
        // (an hour on, with no reading since)
        now = NOW + 3600;
        await press("#dlg #ok");
        await settle();
        expect([sentOf(calls), text("#c-amount") !== before]).toEqual([[], true]);
        const says = text("#c-amount");
        await press("#dlg #ok");
        await settle();
        const [all] = sentOf(calls);
        expect([calls.length, says, all >= owedAfter(3600 + 600)]).toEqual([1, base(all), true]);
    });
});

/**
 * A MARKET ORDER'S TOTAL. The best offer of the book stands at one price and the pool trades at another: the Total box
 * is the plugin's figure of the trade (its quote's), never the amount at the best offer's price. The stand-in of the
 * plugin here trades at a price that rises with the size and can be moved; the test reads its figures back.
 */
describe("a market order's Total is the quote's figure of the trade, in both forms", () => {
    const takes = said<Quote>("quote-margin-takes", "quote");
    const offer = [{ side: "SELL" as const, price: market.best_ask!, remaining: 50_000_000n }];
    const forms: [string, string, (m: typeof import("./components/margin"), f: typeof import("./components/form")) => React.ReactNode][] = [
        ["margin", "type=market&side=buy", (m) => <m.MarginForm market={market} book={offer} position={undefined} margin={side} orders={[]} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={() => undefined} />],
        ["spot", "", (_m, f) => <f.OrderForm market={market} book={offer} balances={[]} orderCount={0} setMode={() => undefined} picked={null} onPending={() => undefined} onLendPreview={() => undefined} onPlaced={() => undefined} />],
    ]; // prettier-ignore
    /** What `amount` of the base token trades for (quote atoms): about 1.99 a token, more with the size; `moved`: the market since. */
    const tradesFor = (a: bigint, moved = 0n) => (a * (19_900n + moved + a / 50_000n)) / 1_000_000n;
    const market_ = () => {
        const asks = new Set<[OrderInput, (v: Quote) => void]>();
        let moved = 0n;
        const answer = (o: OrderInput): Quote => {
            const trade = tradesFor(o.amount, moved), fee = (trade * 3n) / 1000n; // prettier-ignore
            return { ...takes, base: trade > 0n ? o.amount : 0n, quote: trade, fee, at_most: trade + fee, returned: 0n, surcharge: 0n, margin: null };
        };
        const hooks = { quote: (o: OrderInput) => (h: (v: Quote) => void) => { const ask: [OrderInput, (v: Quote) => void] = [o, h]; asks.add(ask); h(answer(o)); return () => void asks.delete(ask); } } as unknown as Partial<ExHooks>; // prettier-ignore
        return { hooks, move: (by: bigint) => act(async () => ((moved = by), [...asks].forEach(([o, h]) => h(answer(o))))) };
    };
    const box = (id: string) => (document.querySelector(id) as HTMLInputElement).value;
    const figure = (atoms: bigint) => String(+units(atoms, 2).toFixed(2));
    const tab = (name: string) => act(async () => ([...document.querySelectorAll(".types button")].find((b) => b.textContent === name) as HTMLElement).click());

    for (const [name, query, draw] of forms) {
        it(`the ${name} form: with the amount typed the box is what the quote says the order trades for, and follows it as the market moves; with the total typed the amount is what that total trades for at the quote's own price; a limit order's total is its price times its amount`, async () => {
            const at = market_();
            await mount(query, LIVE, at.hooks, draw);
            if (name === "spot") await tab("Market");
            // THE AMOUNT TYPED: 150 of the base token, which the best offer would price at over 307
            await type("#amount", "150");
            await settle();
            const trade = tradesFor(1_500_000n);
            expect([box("#total"), Number(box("#total")) < 300, text("#est")]).toEqual([figure(trade), true, `≈ ${amount(trade + (trade * 3n) / 1000n, 2, 2)} issuer.#2`]);
            // (the market moves: the box is the new quote's figure)
            await at.move(700n);
            await settle();
            expect([box("#total"), tradesFor(1_500_000n, 700n) > trade]).toEqual([figure(tradesFor(1_500_000n, 700n)), true]);
            await at.move(0n);
            // THE TOTAL TYPED: 100 of the quote token; the amount is what trades for it, to a cent
            await type("#total", "100");
            await settle();
            const bought = BigInt(Math.round(Number(box("#amount")) * 10_000));
            expect([box("#total"), bought > 0n, tradesFor(bought) <= 10_000n, 10_000n - tradesFor(bought) <= 1n]).toEqual(["100", true, true, true]);
            // (and an amount typed after it is the amount's again)
            await type("#amount", "20");
            await settle();
            expect(box("#total")).toBe(figure(tradesFor(200_000n)));
            // A LIMIT ORDER: its price times its amount, from the press of Limit on; and the market order's again when Market is pressed
            await tab("Limit");
            await settle();
            expect([Number(box("#price")) > 0, box("#total")]).toEqual([true, grouped(String(+(20 * Number(box("#price"))).toFixed(2)))]);
            await type("#price", "2");
            await settle();
            expect(box("#total")).toBe("40");
            await tab("Market");
            await settle();
            expect(box("#total")).toBe(figure(tradesFor(200_000n)));
            // (a total typed, then Limit and Market again: the amount it made stays the order's amount)
            await type("#total", "100");
            await settle();
            const made = box("#amount");
            await tab("Limit");
            await settle();
            await tab("Market");
            await settle();
            expect([box("#amount"), box("#total")]).toEqual([made, figure(tradesFor(BigInt(Math.round(Number(made) * 10_000))))]);
            // (nothing typed: nothing in the box)
            await type("#amount", "");
            await settle();
            expect(box("#total")).toBe("");
        });
    }
});

describe("the spot form, over the plugin's answers of the play to a forced cover", () => {
    const spotIn = (market: Market) => (_m: unknown, f: typeof import("./components/form")) => <f.OrderForm market={market} book={[]} balances={[]} orderCount={0} setMode={() => undefined} picked={null} onPending={() => undefined} onLendPreview={() => undefined} onPlaced={() => undefined} />;
    /** The form with an order typed: at the market, or at a price; a purchase, or a sale. */
    const typed = async (q: Quote | null, market: Market, order: { sell?: boolean; price?: string; amount: string }) => {
        await mount("", LIVE, answering(q), spotIn(market), [market]);
        if (order.sell) await press(".sides .s");
        if (order.price === undefined) await act(async () => ([...document.querySelectorAll(".types button")].find((b) => b.textContent === "Market") as HTMLElement).click());
        else await type("#price", order.price);
        await type("#amount", order.amount);
        await settle();
    };
    const back = said<Quote>("quote-after-cover", "quote");

    it("You pay is the quote's own figure, and no sum of the page's: of a trade back after a forced cover, of a purchase that waits, of a refused reading that has figures; a reading without figures has a dash", async () => {
        await typed(back, coverMarket, { amount: "0.001" });
        expect([text("#l-est"), text("#est")]).toEqual(["You pay", `≈ ${amount(back.at_most, 4, 4)} issuer.#2`]);
        // (that one figure: the same answer with it seven atoms over what its trade and its fee come to)
        await typed({ ...back, at_most: back.at_most + 7n }, coverMarket, { amount: "0.001" });
        expect([back.at_most, text("#est")]).toEqual([back.quote + back.fee, `≈ ${amount(back.at_most + 7n, 4, 4)} issuer.#2`]);
        // (a purchase at a price that trades nothing and waits: what waits)
        const waits = said<Quote>("quote", "quote");
        await typed(waits, market, { price: "1.9", amount: "1.5" });
        expect([waits.quote, waits.rests > 0n, text("#est")]).toEqual([0n, true, `${amount(waits.at_most, 2, 2)} issuer.#2`]);
        // (a reading that is refused and says what the order would take: still that figure)
        const refused = said<Quote>("quote-owes-other", "quote");
        await typed(refused, market, { price: "1.75", amount: "3000" });
        expect([refused.refused !== null, refused.at_most > 0n, text("#est")]).toEqual([true, true, `${amount(refused.at_most, 2, 2)} issuer.#2`]);
        // (a reading that is refused and has no figures: a dash)
        const none = said<Quote>("quote-off-grid", "quote");
        await typed(none, market, { price: "2.201", amount: "40" });
        expect([none.at_most, text("#est")]).toEqual([0n, "—"]);
    });

    it("Max, and a part of it, after a forced cover: the plugin's reading is the judge. The page's own figure would take more than is held, by what the exchange charges over the fee there; Max is the amount the reading passes, nearly all that is held, and 50% is half of that", async () => {
        const after = { ...said<Market[]>("markets-covered", "markets")[0] }, have = 5_000_000n; // prettier-ignore
        // (a plugin that reads any amount at the rate of its own reading of the trade back: the trade, the fee and the charge over it)
        const reads = (of: bigint): Quote => ({ ...back, base: of, quote: (of * back.quote) / back.base, fee: (of * back.fee) / back.base + 1n, at_most: (of * back.at_most) / back.base + 1n });
        const plugin = { quote: (order: OrderInput) => (h: (v: Quote) => void) => (h(reads(order.amount)), () => undefined) } as unknown as Partial<ExHooks>;
        const balances: Balance[] = [{ token: after.quote, wallet: 0n, spot: have, in_orders: 0n, claimable: 0n }];
        await mount("", LIVE, plugin, (_m, f) => <f.OrderForm market={after} book={[]} balances={balances} orderCount={0} setMode={() => undefined} picked={null} onPending={() => undefined} onLendPreview={() => undefined} onPlaced={() => undefined} />, [after]);
        await act(async () => ([...document.querySelectorAll(".types button")].find((b) => b.textContent === "Market") as HTMLElement).click());
        await settle();
        const atoms = () => BigInt(Math.round(Number((document.querySelector("#amount") as HTMLInputElement).value) * 10 ** after.base.precision));
        // (the premise: the page's own figure, what is held at the last price with room for twice the fee, is refused money)
        const own = BigInt(Math.floor((Number(have) / 10 ** after.quote.precision / priceOf(after.last!, after) / (1 + (2 * after.fee_ppm) / 1e6)) * 1e6)) * BigInt(10 ** (after.base.precision - 6));
        expect([back.surcharge > 0n, reads(own).at_most > have]).toEqual([true, true]);
        await press("#form .pct button:last-child");
        await settle();
        const most = atoms();
        expect([most > 0n, reads(most).at_most <= have, reads(most).at_most * 1000n >= have * 998n]).toEqual([true, true, true]);
        await press("#form .pct button:nth-child(2)");
        await settle();
        expect([document.querySelector("#form .pct button:nth-child(2)")?.textContent, atoms() * 2n <= most, atoms() * 2n >= most - 200n]).toEqual(["50%", true, true]);
    });

    it("Max: a reading that comes after the person has typed an amount of their own changes nothing", async () => {
        const after = { ...said<Market[]>("markets-covered", "markets")[0] }, have = 5_000_000n; // prettier-ignore
        const reads = (of: bigint): Quote => ({ ...back, base: of, quote: (of * back.quote) / back.base, fee: (of * back.fee) / back.base + 1n, at_most: (of * back.at_most) / back.base + 1n });
        // (a plugin whose readings come when they are let go)
        const held: (() => void)[] = [];
        const plugin = { quote: (order: OrderInput) => (h: (v: Quote) => void) => (held.push(() => h(reads(order.amount))), () => undefined) } as unknown as Partial<ExHooks>;
        const balances: Balance[] = [{ token: after.quote, wallet: 0n, spot: have, in_orders: 0n, claimable: 0n }];
        await mount("", LIVE, plugin, (_m, f) => <f.OrderForm market={after} book={[]} balances={balances} orderCount={0} setMode={() => undefined} picked={null} onPending={() => undefined} onLendPreview={() => undefined} onPlaced={() => undefined} />, [after]);
        await act(async () => ([...document.querySelectorAll(".types button")].find((b) => b.textContent === "Market") as HTMLElement).click());
        const box = () => (document.querySelector("#amount") as HTMLInputElement).value;
        await press("#form .pct button:last-child");
        // (the press wrote the page's own figure at once, and its reading is out)
        expect([Number(box()) > 0, held.length > 0]).toEqual([true, true]);
        await type("#amount", "0.0001");
        await act(async () => held.splice(0).forEach((say) => say()));
        await settle();
        await act(async () => held.splice(0).forEach((say) => say()));
        await settle();
        expect(box()).toBe("0.0001");
    });

    it("You get, of a sale, is not that figure (it is of the token handed over): what the sale trades for, as the quote says it, and what the part that waits would bring at its price", async () => {
        const sale = said<Quote>("quote-margin-takes", "quote"), rests = said<Quote>("quote-margin-rests", "quote"); // prettier-ignore
        await typed(sale, market, { sell: true, amount: "60" });
        expect([text("#l-est"), text("#est"), sale.at_most === sale.quote]).toEqual(["You get", `≈ ${amount(sale.quote, 2, 2)} issuer.#2`, false]);
        await typed(rests, market, { sell: true, price: "2.25", amount: "40" });
        expect([rests.quote, text("#est"), rests.at_most === quoteFloor(rests.rests, rests.rests_at!)]).toEqual([0n, `${amount(quoteFloor(rests.rests, rests.rests_at!), 2, 2)} issuer.#2`, false]);
    });

    it("the fee line: Fee with the market's rate and the quote's fee; where the quote says a surcharge, Fee alone with the quote's fee and right under it the surcharge, the quote's own figure in the same token", async () => {
        const plain = said<Quote>("quote-cover-price", "quote"), sale = said<Quote>("quote-margin-takes", "quote"); // prettier-ignore
        await typed(plain, coverMarket, { amount: "0.1" });
        expect([feeLines(), document.querySelector("#r-surcharge")]).toEqual([[feeAt(coverMarket), `${amount(plain.fee, 4, 4)} issuer.#2`, null], null]);
        await typed(back, coverMarket, { amount: "0.001" });
        expect(feeLines()).toEqual(["Fee", `${amount(back.fee, 4, 4)} issuer.#2`, ["of which surcharge", `${amount(back.surcharge, 4, 4)} issuer.#2`]]);
        // (a sale is charged in the base token: both lines in it)
        await typed(sale, market, { sell: true, amount: "60" });
        expect(feeLines()).toEqual(["Fee", `${amount(sale.fee, 4, 4)} issuer.#1`, ["of which surcharge", `${amount(sale.surcharge, 4, 4)} issuer.#1`]]);
    });
});

describe("a refusal is a kind with figures: the one table", () => {
    it("words every kind of the plugin's in a trader's words with its figures, and a kind it does not have in the plugin's own text", async () => {
        const { refusalSays } = await import("./view");
        const none: Refusal = { kind: "", token: 2, more: null, most: null, most_borrow: null, least: null, below: null, above: null, least_order: null };
        const amount = (v: bigint, token: number | null) => `${v} of ${token}`, name = (token: number | null) => `T${token}`; // prettier-ignore
        const says = (kind: string, figures: Partial<Refusal> = {}) => refusalSays("the exchange's text", { ...none, kind, ...figures }, amount, name)!.says;
        expect({
            NOT_OPEN: says("NOT_OPEN"), NOT_THIS_MARKET: says("NOT_THIS_MARKET"), INSUFFICIENT: says("INSUFFICIENT", { most: 7n }), OWES_OTHER: says("OWES_OTHER", { token: 1 }),
            BORROW_TOO_SMALL: says("BORROW_TOO_SMALL", { least: 5n, token: 1 }), RISK_GROUPS_IN_USE: says("RISK_GROUPS_IN_USE"), RISK_GROUPS_IN_USE_more: says("RISK_GROUPS_IN_USE", { more: 9n }),
            UNDER_OPENING: says("UNDER_OPENING", { more: 3n }), COLLATERAL_IN_USE: says("COLLATERAL_IN_USE", { most: 4n }), DEBT_LIMIT: says("DEBT_LIMIT"), RISK_GROUP_FULL: says("RISK_GROUP_FULL", { more: 8n }),
            UNDER_MAINTENANCE: says("UNDER_MAINTENANCE"), POOL_LENT_OUT: says("POOL_LENT_OUT"), OFF_GRID: says("OFF_GRID"),
        }).toEqual({
            NOT_OPEN: "Margin is not open yet", NOT_THIS_MARKET: "This token is not one of this market's", INSUFFICIENT: "Only 7 of 2 available", OWES_OTHER: "You owe T1 in this market: repay it first",
            BORROW_TOO_SMALL: "The least loan is 5 of 1", RISK_GROUPS_IN_USE: "This loan cannot be taken at this collateral now", RISK_GROUPS_IN_USE_more: "This loan cannot be taken at this collateral now: 9 of 2 more needed",
            UNDER_OPENING: "3 of 2 more collateral needed", COLLATERAL_IN_USE: "Your collateral is backing your loan", DEBT_LIMIT: "The pool lends no more of this now", RISK_GROUP_FULL: "This loan cannot be taken at this collateral now: 8 of 2 more needed",
            UNDER_MAINTENANCE: "Your collateral does not cover this loan", POOL_LENT_OUT: "The pool cannot pay this out now", OFF_GRID: "This price has too many digits here",
        }); // prettier-ignore
        // (no word of how the exchange files a loan is in any sentence)
        // THE KINDS ARE THE PLUGIN'S, AND NO OTHER: one it no longer says (a loan at its forced-cover price refuses
        // nothing: the exchange covers it) has no sentence of the page's
        const { REFUSALS } = await import("./view");
        expect(Object.keys(REFUSALS).sort()).toEqual(["BORROW_TOO_SMALL", "COLLATERAL_IN_USE", "DEBT_LIMIT", "INSUFFICIENT", "NOT_OPEN", "NOT_THIS_MARKET", "OFF_GRID", "OWES_OTHER", "POOL_LENT_OUT", "RISK_GROUPS_IN_USE", "RISK_GROUP_FULL", "UNDER_MAINTENANCE", "UNDER_OPENING"]);
        for (const kind of ["RISK_GROUPS_IN_USE", "RISK_GROUP_FULL", "UNDER_MAINTENANCE", "UNDER_OPENING"]) expect([kind, /rung|step|group|level|unit|ratio|1\.25/i.test(says(kind, { more: 1n, most: 2n }))]).toEqual([kind, false]);
        // what it offers: the most that passes and what that borrows; the nearest prices; INSUFFICIENT says its most in the sentence
        const below = { m: 560, x: -8 }, above = { m: 576, x: -8 }; // prettier-ignore
        expect(refusalSays("x", { ...none, kind: "UNDER_OPENING", more: 3n, most: 4n, most_borrow: 2n }, amount, name)).toMatchObject({ most: 4n, borrows: 2n, below: null, above: null });
        expect(refusalSays("x", { ...none, kind: "OFF_GRID", below, above }, amount, name)).toMatchObject({ most: null, below, above });
        expect(refusalSays("x", { ...none, kind: "INSUFFICIENT", most: 7n }, amount, name)!.most).toBeNull();
        // NO AMOUNT PASSES, FOR THE SMALLEST ORDER IS TOO LARGE: that sentence whatever the kind, with the smallest order
        // in the token an order's amount is counted in (no token of the refusal's), and nothing offered
        for (const kind of ["UNDER_OPENING", "DEBT_LIMIT", "RISK_GROUP_FULL"]) expect([kind, refusalSays("x", { ...none, kind, more: 3n, least_order: 18n }, amount, name)]).toEqual([kind, { says: "Too little in margin for the smallest order (18 of null)", most: null, borrows: null, below: null, above: null, none_passes: true }]);
        // (no most and no smallest order on a kind that says how much more: the kind's sentence, nothing offered)
        expect(refusalSays("x", { ...none, kind: "UNDER_OPENING", more: 3n }, amount, name)).toEqual({ says: "3 of 2 more collateral needed", most: null, borrows: null, below: null, above: null, none_passes: true });
        // (an amount passes, or the refusal is not of the amount: not said)
        expect([refusalSays("x", { ...none, kind: "UNDER_OPENING", more: 3n, most: 4n, most_borrow: 2n }, amount, name)!.none_passes, refusalSays("x", { ...none, kind: "BORROW_TOO_SMALL", least: 5n }, amount, name)!.none_passes, refusalSays("x", { ...none, kind: "OWES_OTHER" }, amount, name)!.none_passes, refusalSays("a new rule", { ...none, kind: "NOT_A_KIND_YET", more: 3n }, amount, name)!.none_passes]).toEqual([false, false, false, false]);
        // A LEAST IS WRITTEN TO ITS LAST DIGIT (what is typed as it reads must pass): the least loan and the smallest order
        // are asked for whole; what is missing is an amount for reading
        const marks = (v: bigint, token: number | null, whole?: boolean) => `${v}${whole ? " whole" : ""} of ${token}`;
        expect([refusalSays("x", { ...none, kind: "BORROW_TOO_SMALL", least: 5n, token: 1 }, marks, name)!.says, refusalSays("x", { ...none, kind: "UNDER_OPENING", more: 3n, least_order: 18n }, marks, name)!.says, refusalSays("x", { ...none, kind: "UNDER_OPENING", more: 3n }, marks, name)!.says])
            .toEqual(["The least loan is 5 whole of 1", "Too little in margin for the smallest order (18 whole of null)", "3 of 2 more collateral needed"]); // prettier-ignore
        // AN UNKNOWN KIND, and a refusal without a kind: the plugin's own text, never nothing; no refusal: nothing
        expect([refusalSays("a new rule of the exchange", { ...none, kind: "NOT_A_KIND_YET" }, amount, name)!.says, refusalSays("market closed", null, amount, name)!.says, refusalSays(null, null, amount, name)]).toEqual(["A new rule of the exchange", "Market closed", null]);
    });
});

describe("a refusal of the exchange's own at a press, which names an amount of collateral", () => {
    it("is said with that amount where the screen says which token it is of, and without a figure where nothing does: never the atoms as they came", async () => {
        const { said: saidOf, words } = await import("./view");
        const no = (refused: string) => ({ refused, kind: "RISK_GROUPS_IN_USE" });
        expect(saidOf(no("chain: needs more collateral: 12345"), (atoms) => `${atoms} of the collateral`)).toEqual({ text: "12345 of the collateral more collateral needed", calm: false, raw: null });
        expect([saidOf(no("chain: needs more collateral: 12345")).text, words("needs more collateral: 12345")]).toEqual(["More collateral needed", "More collateral needed"]);
        // (another sentence of the exchange's is said as it was, with or without the amount's reading)
        expect(saidOf(no("chain: under the opening margin"), (atoms) => `${atoms} of the collateral`).text).toBe("Under the opening margin");
    });
});

describe("a transfer, on a network", () => {
    /** What the plugin is asked for a move's quote (the last asking: market, token, amount, from where, where to), answered with its answer `name`. */
    let asked: unknown[] = [];
    const moving = (name: string) => ({ margin_move: (...args: unknown[]) => ((asked = args), (h: (v: MoveQuote) => void) => (h(said<MoveQuote>(name, "marginMove")), () => undefined)) }) as unknown as Partial<ExHooks>; // prettier-ignore
    /**
     * The dialog as an entry opens it. The exchange balance and the wallet have some of the base token (1); the balances
     * have NO LINE of the quote token (2). `wallet`: what the wallet says of the base token (null: it has not let the app read).
     */
    const sheet = (dir: "in" | "out", token?: number, place?: "WALLET" | "SPOT", wallet: bigint | null = 900_000n) => (m: typeof import("./components/margin")) => <m.MarginSheets sheet={{ kind: "move", market: 1, dir, ...(token ? { token } : {}), ...(place ? { place } : {}) }} close={() => undefined} balances={[{ token: market.base, wallet, spot: 5_000_000n, in_orders: 0n, claimable: 0n }]} />;
    /** Which tokens' own lines the plugin is asked for, by number (each asking); answered with `says` (a function of the numbers asked; absent: nothing is answered). */
    let named: number[][] = [];
    const lines = (says?: (tokens: number[]) => Balance[] | { unread: string }) => ({ balances: (tokens: number[] | null) => (named.push(tokens ?? []), (h: (v: Balance[] | { unread: string }) => void) => (says && h(says(tokens ?? [])), () => undefined)) }) as unknown as Partial<ExHooks>; // prettier-ignore
    /** A token's own line as the plugin says one of a token the person holds nowhere at the exchange: what the wallet has of it (null: it may not be read). */
    const line = (wallet: bigint | null) => (tokens: number[]): Balance[] => tokens.map((id) => ({ token: id === 1 ? market.base : market.quote, wallet, spot: 0n, in_orders: 0n, claimable: 0n }));
    /** An amount as the dialog writes what a place has: the figure alone (its token is the one chosen at the amount). */
    const figure = (atoms: bigint, token: number) => about(units(atoms, token === 1 ? 4 : 2), token === 1 ? 4 : 2);
    const ok = () => document.querySelector("#ok") as HTMLButtonElement;
    /** From where to where the dialog says it goes, and what stands in its two rows: the choice Wallet | Spot (the pressed one), or the plain value. */
    const rows = () => [
        [document.querySelector<HTMLElement>("#mv")!.dataset.from, document.querySelector<HTMLElement>("#mv")!.dataset.to],
        ...["#mv-from", "#mv-to"].map((row) => (document.querySelector(row + " #mv-place") ? [...document.querySelectorAll(row + " button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")) : text(row))),
    ];

    it("is ONE dialog: From, To and Amount, one of the two places the margin account as a plain value and the other the choice Wallet | Spot; a press between them turns the two round; the token is chosen at the amount and named nowhere else; nothing of it says collateral", async () => {
        await mount("", LIVE, moving("move-in-repays"), sheet("in", 1));
        expect([text("#dlg h3"), text("#ok"), [...document.querySelectorAll("#mv .lbl")].map((l) => l.textContent)]).toEqual(["Transfer", "Transfer", ["From", "To", "Amount"]]);
        // (into the account: From is the choice, with the exchange balance chosen where it has some of the token; To is the account)
        expect(rows()).toEqual([["SPOT", "MARGIN"], ["Wallet", "Spot*"], "Margin issuer.#1/issuer.#2"]);
        // (the account is a plain value: nothing in its row can be pressed)
        expect([document.querySelectorAll("#mv-from button").length, document.querySelectorAll("#mv-to button").length]).toEqual([2, 0]);
        // (the rows stand in that order, the press that turns them round between the two)
        expect([...document.querySelector("#mv")!.children].map((e) => e.id || e.className)).toEqual(["mv-l-from", "mv-from", "mv-swap", "mv-l-to", "mv-to", "lbl", "tamt", "mv-r-avail"]);
        // THE TOKEN IS CHOSEN AT THE AMOUNT: the choice stands in the amount's own row, the field has no unit in it, and
        // what the place has is a figure alone.
        const at = document.querySelector("#mv-amt")!.closest(".tamt")!;
        expect([[...at.querySelectorAll("#mv-token button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")), at.querySelector("em"), text("#mv-r-avail"), document.querySelectorAll("#mv-r-avail .tok").length]).toEqual([["issuer.#2", "issuer.#1*"], null, `Available${figure(5_000_000n, 1)}Max`, 0]);
        // (no switch of a direction, no second switch of an account, and the word is nowhere)
        expect([document.querySelector("#mv-dir"), document.querySelector("#mv-acct"), /collateral/i.test(text("#dlg") ?? "")]).toEqual([null, null, false]);
        // TURNED ROUND: out of the account, to the place that was chosen; what was typed is gone, and the quote asked is of that way
        await type("#mv-amt", "40");
        await settle();
        expect(asked).toEqual([1, 1, 400_000n, "SPOT", "MARGIN"]);
        await press("#mv-swap");
        await settle();
        expect([rows(), (document.querySelector("#mv-amt") as HTMLInputElement).value]).toEqual([[["MARGIN", "SPOT"], "Margin issuer.#1/issuer.#2", ["Wallet", "Spot*"]], ""]);
        await type("#mv-amt", "40");
        await settle();
        expect(asked).toEqual([1, 1, 400_000n, "MARGIN", "SPOT"]);
        await press('#mv-place [data-v="WALLET"]');
        await press("#mv-swap");
        await settle();
        expect(rows()).toEqual([["WALLET", "MARGIN"], ["Wallet*", "Spot"], "Margin issuer.#1/issuer.#2"]);
    });

    it("opens as its entry sets it: into the account or out of it, the place and the token; where no place is said, from the exchange balance if it has some of the token and else from the wallet", async () => {
        await mount("", LIVE, moving("move-in-repays"), sheet("in", 1));
        expect([rows()[0], document.querySelector('#mv-token [aria-pressed="true"]')?.textContent]).toEqual([["SPOT", "MARGIN"], "issuer.#1"]);
        // (nothing of the quote token is in the exchange balance: from the wallet, which has not let the app read: no figure is drawn, and Show stands for it)
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(null)) }, sheet("in", 2, undefined, null));
        expect([rows()[0], document.querySelector('#mv-token [aria-pressed="true"]')?.textContent, text("#mv-r-avail"), document.querySelector("#mv-avail"), document.querySelector("#mv-max")]).toEqual([["WALLET", "MARGIN"], "issuer.#2", "AvailableShow", null, null]);
        // (the entry names the place: that place, though it has none; Max has nothing to fill)
        await mount("", LIVE, moving("move-in-repays"), sheet("in", 2, "SPOT"));
        expect([rows()[0], text("#mv-avail"), (document.querySelector("#mv-max") as HTMLButtonElement).disabled]).toEqual([["SPOT", "MARGIN"], "0", true]);
        await mount("", LIVE, moving("move-in-repays"), sheet("in", 1, "WALLET"));
        expect([rows()[0], text("#mv-avail")]).toEqual([["WALLET", "MARGIN"], figure(900_000n, 1)]);
        // (out of the account: to the exchange balance, or to the place the entry names; no token said, the one the account holds... the quote token here)
        await mount("", LIVE, moving("move-to-wallet"), sheet("out", 2));
        expect(rows()[0]).toEqual(["MARGIN", "SPOT"]);
        await mount("", LIVE, moving("move-to-wallet"), sheet("out", 2, "WALLET"));
        expect(rows()[0]).toEqual(["MARGIN", "WALLET"]);
        // (no token said: into the account the quote token; out of it the base token where the account holds some)
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(0n)) }, sheet("in"));
        expect(document.querySelector('#mv-token [aria-pressed="true"]')?.textContent).toBe("issuer.#2");
        await mount("", LIVE, moving("move-to-wallet"), sheet("out"));
        expect([position.held.base > 0n, document.querySelector('#mv-token [aria-pressed="true"]')?.textContent]).toEqual([true, "issuer.#1"]);
    });

    it("says what it repays and what is owed after as the plugin quotes it, and each way is its own action: in from the exchange balance or from the wallet, out to either; what was done is said as Transferred", async () => {
        const pays = said<MoveQuote>("move-in-repays", "marginMove");
        let calls = await mount("", LIVE, moving("move-in-repays"), sheet("in", 1));
        await type("#mv-amt", "40");
        await settle();
        expect([text("#mv-repays"), text("#mv-owed"), text("#mv-avail"), text("#mv-after b")]).toEqual([`≈ ${coin(pays.repays, 1)} of your loan`, "≈ " + coin(pays.owes_after, 1), figure(5_000_000n, 1), times(pays.level_after!)]);
        expect(pays.level_after).not.toBe(owes.level);
        expect(asked).toEqual([1, 1, 400_000n, "SPOT", "MARGIN"]);
        await press("#ok");
        await settle();
        expect([calls, calls.words]).toEqual([[["to_margin", 1, 1, 400_000n]], ["Transferred"]]);
        // straight from the wallet: a deposit into this market's margin account
        calls = await mount("", LIVE, moving("move-in-repays"), sheet("in", 1));
        await press('#mv-place [data-v="WALLET"]');
        await type("#mv-amt", "40");
        await settle();
        expect(text("#mv-avail")).toBe(figure(900_000n, 1));
        // (the plugin is asked for a move FROM THE WALLET, and what it says the move repays is drawn as for any other)
        expect([asked, text("#mv-repays"), text("#mv-owed"), text("#mv-after b")]).toEqual([[1, 1, 400_000n, "WALLET", "MARGIN"], `≈ ${coin(pays.repays, 1)} of your loan`, "≈ " + coin(pays.owes_after, 1), times(pays.level_after!)]);
        await press("#ok");
        await settle();
        expect([calls, calls.words]).toEqual([[["deposit", 1, 400_000n, "MARGIN", 1, false]], ["Transferred"]]);
        // out: to the exchange balance, and to the wallet
        const out = said<MoveQuote>("move-to-wallet", "marginMove");
        calls = await mount("", LIVE, moving("move-to-wallet"), sheet("out", 2));
        await type("#mv-amt", "5000");
        await settle();
        // (what may leave is said to the last unit, as the exchange balance and the wallet are: a figure rounded for reading could say more than is there)
        expect([text("#mv-avail"), text("#mv-avail") === figure(out.most!, 2), asked]).toEqual([amount(out.most!, 2), false, [1, 2, 500_000n, "MARGIN", "SPOT"]]);
        await press("#ok");
        await settle();
        await press('#mv-place [data-v="WALLET"]');
        await type("#mv-amt", "5000");
        await settle();
        expect(asked).toEqual([1, 2, 500_000n, "MARGIN", "WALLET"]);
        await press("#ok");
        await settle();
        expect([calls, calls.words]).toEqual([[["to_spot", 1, 2, 500_000n], ["withdraw_margin", 1, 2, 500_000n]], ["Transferred", "Transferred"]]); // prettier-ignore
    });

    it("Max fills the amount with all the From place has; the token chosen and the place chosen each empty the amount", async () => {
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(0n)) }, sheet("in", 1));
        const typed = () => (document.querySelector("#mv-amt") as HTMLInputElement).value;
        await press("#mv-max");
        await settle();
        expect([typed(), asked]).toEqual(["500", [1, 1, 5_000_000n, "SPOT", "MARGIN"]]);
        await press('#mv-place [data-v="WALLET"]');
        expect(typed()).toBe("");
        await press("#mv-max");
        expect(typed()).toBe("90");
        await press(`#mv-token [data-v="${market.quote.id}"]`);
        expect([typed(), document.querySelector('#mv-token [aria-pressed="true"]')?.textContent]).toEqual(["", "issuer.#2"]);
    });

    it("the button is off while the dialog knows the transfer would be refused, with the reason in its line: more than the wallet has; what the plugin says; with nothing entered it is off and no words are said; and nothing is sent", async () => {
        const held = said<MoveQuote>("move-in-use", "marginMove");
        let calls = await mount("", LIVE, moving("move-in-use"), sheet("out", 2));
        // (an empty field: the button is off, and the line, which is for what would be refused, says nothing)
        expect([ok().disabled, text("#dmsg")]).toEqual([true, ""]);
        await type("#mv-amt", "189000");
        await settle();
        expect([ok().disabled, text("#dmsg"), text("#mv-avail")]).toEqual([true, "Your collateral is backing your loan", amount(held.most!, 2)]);
        await press("#ok");
        expect(calls).toEqual([]);
        // (more than the wallet has: the wallet's own figure is the judge, not the move's quote)
        calls = await mount("", LIVE, moving("move-in-repays"), sheet("in", 1, "WALLET"));
        await type("#mv-amt", "90.0001");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Not enough in wallet"]);
        await press("#ok");
        expect(calls).toEqual([]);
        await type("#mv-amt", "90");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([false, ""]);
        // (from the wallet, an amount the wallet has, and a move the exchange would refuse: off, in the plugin's words;
        // more than the wallet has is said before that, as the page's own)
        calls = await mount("", LIVE, moving("move-in-use"), sheet("in", 1, "WALLET"));
        await type("#mv-amt", "40");
        await settle();
        expect([asked.slice(3), ok().disabled, text("#dmsg")]).toEqual([["WALLET", "MARGIN"], true, "Your collateral is backing your loan"]);
        await press("#ok");
        expect(calls).toEqual([]);
        await type("#mv-amt", "90.0001");
        await settle();
        expect(text("#dmsg")).toBe("Not enough in wallet");
    });

    it("more than may leave Margin: the button is off and its line names what is there to the last unit, as Available does (written for reading it could say more than there is), and nothing is sent", async () => {
        const short = said<MoveQuote>("move-insufficient", "marginMove");
        const calls = await mount("", LIVE, moving("move-insufficient"), sheet("out", 2));
        await type("#mv-amt", "189801.99");
        await settle();
        // (148,850.98 is there: four digits to the nearest would say 148,851)
        expect([ok().disabled, text("#dmsg"), text("#mv-avail")]).toEqual([true, `Only ${amount(short.most!, 2)} issuer.#2 available`, amount(short.most!, 2)]);
        await press("#ok");
        expect(calls).toEqual([]);
    });

    /** The press between From and To; the amount's field; what the dialog says of its From place: the figure, whether Max can be pressed, the button off, and the line. */
    const swap = () => document.querySelector("#mv-swap") as HTMLButtonElement;
    const typed = () => (document.querySelector("#mv-amt") as HTMLInputElement).value;
    const stands = () => [text("#mv-avail"), !(document.querySelector("#mv-max") as HTMLButtonElement | null)?.disabled, ok().disabled, text("#dmsg")];
    /** The plugin's answers of a move: into the account as its play has it; out of it, that nothing can leave now. */
    const nothingLeaves = { margin_move: (_market: number, _token: number, _amount: bigint, _from: string, to: string) => (h: (v: MoveQuote) => void) => (h(to === "MARGIN" ? said<MoveQuote>("move-in-repays", "marginMove") : { ...said<MoveQuote>("move-to-wallet", "marginMove"), most: 0n }), () => undefined) } as unknown as Partial<ExHooks>; // prettier-ignore
    const account = (of: Position) => ({ positions: () => (h: (v: Position[]) => void) => (h([of]), () => undefined) }) as unknown as Partial<ExHooks>;

    it("out of an account whose funds do not carry its loan nothing can go: the press between From and To is there all the same and turns the two round, and then Available says what can leave, the button is off and its line says why, typed or not; opened that way it is the same; into it a transfer goes", async () => {
        const under: Position = { ...position, owes: { ...owes, holds: false, level: 1_180_000 } };
        const hooks = { ...nothingLeaves, ...account(under) };
        let calls = await mount("", LIVE, hooks, sheet("in", 1));
        await type("#mv-amt", "40");
        await settle();
        expect([ok().disabled, text("#dmsg"), swap().disabled, swap().title]).toEqual([false, "", false, "Swap From and To"]);
        // TURNED ROUND: out of the account. What was typed is gone; nothing can leave, and the line says why with nothing typed
        await press("#mv-swap");
        await settle();
        expect([rows()[0], typed(), stands(), swap().disabled]).toEqual([["MARGIN", "SPOT"], "", ["0", false, true, "Margin level under 1.25x"], false]);
        await type("#mv-amt", "40");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Margin level under 1.25x"]);
        await press("#ok");
        expect(calls).toEqual([]);
        // (and round again: into it a transfer goes)
        await press("#mv-swap");
        await type("#mv-amt", "40");
        await settle();
        expect([rows()[0], ok().disabled, text("#dmsg")]).toEqual([["SPOT", "MARGIN"], false, ""]);
        // (opened out of it, as by an address: the same, and the turn back into it is there)
        calls = await mount("", LIVE, hooks, sheet("out", 1));
        expect([stands(), swap().disabled]).toEqual([["0", false, true, "Margin level under 1.25x"], false]);
        await type("#mv-amt", "40");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Margin level under 1.25x"]);
        await press("#ok");
        expect(calls).toEqual([]);
    });

    it("the press between From and To is never off: where the place funds would then leave holds nothing that could go, it turns the two round all the same, Available says 0 with Max off, and the button is off with \"Nothing in Margin\", \"Nothing in Spot\" or \"Nothing in wallet\" in its line, typed or not; a place that has some of the market's other token says nothing while nothing is typed", async () => {
        /** The dialog over these balances of the base token (1) and the quote token (2): [wallet, exchange balance] each; null: the balances have no line of it. */
        const over = (dir: "in" | "out", place: "WALLET" | "SPOT", base: [bigint, bigint] | null, quote: [bigint, bigint] | null) => (m: typeof import("./components/margin")) => {
            const row = (token: Market["base"], has: [bigint, bigint] | null): Balance[] => (has ? [{ token, wallet: has[0], spot: has[1], in_orders: 0n, claimable: 0n }] : []);
            return <m.MarginSheets sheet={{ kind: "move", market: 1, dir, place, token: 1 }} close={() => undefined} balances={[...row(market.base, base), ...row(market.quote, quote)]} />;
        };
        // AN ACCOUNT THAT HOLDS NOTHING: into it from the exchange balance, then turned round
        const empty: Position = { ...position, held: { base: 0n, quote: 0n }, owes: null };
        let calls = await mount("", LIVE, { ...nothingLeaves, ...account(empty) }, over("in", "SPOT", [900_000n, 5_000_000n], null));
        expect([rows()[0], stands(), swap().disabled, swap().title]).toEqual([["SPOT", "MARGIN"], [figure(5_000_000n, 1), true, true, ""], false, "Swap From and To"]);
        await type("#mv-amt", "40");
        await press("#mv-swap");
        await settle();
        expect([rows()[0], typed(), stands(), swap().disabled]).toEqual([["MARGIN", "SPOT"], "", ["0", false, true, "Nothing in Margin"], false]);
        await type("#mv-amt", "40");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Nothing in Margin"]);
        await press("#ok");
        expect(calls).toEqual([]);
        // (round again, the exchange balance has some: the line says nothing, and it goes)
        await press("#mv-swap");
        await type("#mv-amt", "40");
        await settle();
        expect([rows()[0], ok().disabled, text("#dmsg")]).toEqual([["SPOT", "MARGIN"], false, ""]);
        // AN EXCHANGE BALANCE WITH NONE OF EITHER TOKEN (a line with nothing of the one, no line of the other): out of the account to it, then turned round
        calls = await mount("", LIVE, moving("move-to-wallet"), over("out", "SPOT", [900_000n, 0n], null));
        expect([rows()[0], ok().disabled, text("#dmsg"), swap().disabled]).toEqual([["MARGIN", "SPOT"], true, "", false]);
        await press("#mv-swap");
        await settle();
        expect([rows()[0], stands()]).toEqual([["SPOT", "MARGIN"], ["0", false, true, "Nothing in Spot"]]);
        await type("#mv-amt", "40");
        await settle();
        await press("#ok");
        expect([text("#dmsg"), calls]).toEqual(["Nothing in Spot", []]);
        // A WALLET WITH NONE OF EITHER
        calls = await mount("", LIVE, moving("move-to-wallet"), over("out", "WALLET", [0n, 5_000_000n], [0n, 0n]));
        await press("#mv-swap");
        await settle();
        expect([rows()[0], stands(), swap().disabled]).toEqual([["WALLET", "MARGIN"], ["0", false, true, "Nothing in wallet"], false]);
        await type("#mv-amt", "40");
        await settle();
        await press("#ok");
        expect([text("#dmsg"), calls]).toEqual(["Nothing in wallet", []]);
        // (the wallet has none of the token chosen and some of the market's other: 0, and nothing is said until an amount is typed; of the other it goes)
        calls = await mount("", LIVE, moving("move-to-wallet"), over("in", "WALLET", [0n, 5_000_000n], [700n, 0n]));
        expect([rows()[0], stands()]).toEqual([["WALLET", "MARGIN"], ["0", false, true, ""]]);
        await type("#mv-amt", "40");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Not enough in wallet"]);
        await press(`#mv-token [data-v="${market.quote.id}"]`);
        await type("#mv-amt", "7");
        await settle();
        expect([stands(), calls]).toEqual([[figure(700n, 2), true, false, ""], []]);
    });

    it("what the wallet has of a token the balances have no line of is asked by the token's number: a wallet that was read and has none of it is 0, with Max off, and \"Show\" stands only where the wallet has not let the app read; until it is answered no figure is drawn and the button is off; a line the balances have is not asked for again", async () => {
        const drawn = () => [text("#mv-r-avail"), !!document.querySelector("#mv-read"), (document.querySelector("#mv-max") as HTMLButtonElement | null)?.disabled ?? null];
        // READ, AND NONE: the wallet says its figure of the base token, and of the quote token, asked by its number, that it has none
        named = [];
        let calls = await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(0n)) }, sheet("in", 2));
        expect([rows()[0], named, drawn(), text("#dmsg")]).toEqual([["WALLET", "MARGIN"], [[2]], ["Available0Max", false, true], ""]);
        await type("#mv-amt", "5");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([true, "Not enough in wallet"]);
        await press("#ok");
        expect(calls).toEqual([]);
        // NOT READ: the wallet has not let the app read (no figure of any token): Show, and a transfer goes for the wallet to answer
        calls = await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(null)) }, sheet("in", 2, undefined, null));
        expect(drawn()).toEqual(["AvailableShow", true, null]);
        await type("#mv-amt", "5");
        await settle();
        expect([ok().disabled, text("#dmsg")]).toEqual([false, ""]);
        await press("#ok");
        await settle();
        expect(calls).toEqual([["deposit", 2, 500n, "MARGIN", 1, false]]);
        // NOT ANSWERED YET: neither a figure nor Show, and the button off with nothing said
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines() }, sheet("in", 2));
        await type("#mv-amt", "5");
        await settle();
        expect([drawn(), ok().disabled, text("#dmsg")]).toEqual([["Available—Max", false, true], true, ""]);
        // THE LINE COULD NOT BE READ: a dash, and off with that reason, what failed the read behind Details
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines(() => ({ unread: "the wallet did not answer" })) }, sheet("in", 2));
        await type("#mv-amt", "5");
        await settle();
        expect([drawn(), ok().disabled, text("#dmsg")]).toEqual([["Available—Max", false, true], true, "Balances not availableDetails"]);
        await press("#dmsg .det");
        expect(text("#dmsg .raw")).toBe("the wallet did not answer");
        // (a token the balances have a line of: its figure is the line's, and nothing is asked)
        named = [];
        await mount("", LIVE, { ...moving("move-in-repays"), ...lines(line(0n)) }, sheet("in", 1, "WALLET"));
        expect([named, text("#mv-avail")]).toEqual([[], figure(900_000n, 1)]);
    });
});

describe("the entries to the transfer, and the word collateral", () => {
    type Opened = { kind: string; market: number; dir?: string; place?: string; token?: number };
    const formWith = (account: Position, opened: Opened[]) => (m: typeof import("./components/margin")) => <m.MarginForm market={market} book={[]} position={account} margin={side} orders={[]} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={(sheet) => void opened.push(sheet)} />;
    /** The account the plugin says the person has here; no quote is answered (nothing is typed in these forms). */
    const hold = (account: Position) => ({ ...answering(null), positions: () => (h: (v: Position[]) => void) => (h([account]), () => undefined) }) as unknown as Partial<ExHooks>;

    it("the form: an account with nothing in it is given funds (Add funds); what an account holds is its Margin balance where nothing is owed and Collateral where a loan stands; Transfer stands with the kinds of order, is none of them, and the head has no press", async () => {
        // (nothing held, nothing owed: the button opens the transfer into the account, of the quote token)
        let opened: Opened[] = [];
        const nothing: Position = { ...position, held: { base: 0n, quote: 0n }, in_orders: { base: 0n, quote: 0n }, owes: null };
        await mount("", LIVE, hold(nothing), formWith(nothing, opened));
        expect([text("#go"), text("#l-mcoll"), text("#mmove"), /collateral/i.test(text("#form") ?? "")]).toEqual(["Add funds", "Margin balance", "Transfer", false]);
        // TRANSFER IS THE LAST OF THE ORDER-TYPE ROW, drawn as the kinds of order are and never the chosen one: a press
        // opens the transfer into the account (the dialog chooses the place and the token) and the kind chosen stays.
        const kinds = () => [...document.querySelectorAll(".types button")].map((b) => [b.textContent, b.getAttribute("aria-pressed")]);
        expect([kinds(), document.querySelector("#mmove")!.parentElement!.className, document.querySelectorAll("#mhead button").length]).toEqual([[["Limit", "true"], ["Market", "false"], ["Transfer", null]], "types", 0]);
        await press("#go");
        await press("#mmove");
        expect(opened).toEqual([{ kind: "move", market: 1, dir: "in", token: market.quote.id }, { kind: "move", market: 1, dir: "in" }]);
        expect(kinds()).toEqual([["Limit", "true"], ["Market", "false"], ["Transfer", null]]);
        // (funds held, nothing owed: still the account's balance, not collateral)
        opened = [];
        const funded: Position = { ...position, owes: null };
        await mount("", LIVE, hold(funded), formWith(funded, opened));
        expect([text("#l-mcoll"), held(), /collateral/i.test(text("#mhead") ?? "")]).toEqual(["Margin balance", [has(position.held.base, 1), has(position.held.quote, 2)], false]);
        // (a loan stands: what the account holds is its collateral)
        await mount("", LIVE, hold(position), formWith(position, opened));
        expect([text("#l-mcoll"), text("#mmove")]).toEqual(["Collateral", "Transfer"]);
    });

    it("a position's row: Add collateral opens the transfer into the account, Withdraw the transfer out of it; Withdraw is off with its reason where the funds do not carry the loan", async () => {
        const opened: Opened[] = [];
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[position]} orders={[]} stops={[]} open={(sheet) => void opened.push(sheet)} />);
        expect([text(".pos [data-add]"), text(".pos [data-out]"), (document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled]).toEqual(["Add collateral", "Withdraw", false]);
        await press(".pos [data-add]");
        await press(".pos [data-out]");
        expect(opened).toEqual([{ kind: "move", market: 1, dir: "in" }, { kind: "move", market: 1, dir: "out" }]);
        const under: Position = { ...position, owes: { ...owes, holds: false, level: 1_180_000 } };
        await mount("", LIVE, {}, (m) => <m.MarginPositions positions={[under]} orders={[]} stops={[]} open={() => undefined} />);
        expect([(document.querySelector(".pos [data-out]") as HTMLButtonElement).disabled, text(".pos .pwhy")]).toEqual([true, "Withdraw: 1.25x needed"]);
    });
});

describe("the history's lines of a margin account, in the terminal's words", () => {
    /** The plugin's own lines of the margin play, newest first: out of margin to the wallet (two lines: the move to the exchange balance and the withdrawal), a move back, a cancel that paid the loan, two loans at posting, a margin sale, the move in. */
    const lines = said<Entry[]>("history-margin", "history");

    it("each line's word, whether it names its order, and what stands under it: what it borrowed, repaid, and the interest in that; a figure of 0 has no line and nothing is said twice", async () => {
        const { marginLine, loanLines } = await import("./view");
        expect(lines.map((e) => [e.what, e.to, marginLine(e), loanLines(e)])).toEqual([
            ["MOVE", "SPOT", { word: "Moved to spot", order: false }, []],
            // (a withdrawal is no line of the margin account: it is worded as any withdrawal)
            ["WITHDRAW", null, null, []],
            ["MOVE", "SPOT", { word: "Moved to spot", order: false }, []],
            // (a cancel that paid her nothing and paid the loan: the line's amount is what was paid back, so only the interest stands under it)
            ["PAYOUT", null, { word: "Repaid from order", order: true }, [["of which interest", lines[3].interest]]],
            ["BORROW", null, { word: "Borrowed for order", order: true }, []],
            ["BORROW", null, { word: "Borrowed for order", order: true }, []],
            // (a trade of the margin account is worded as a trade; what it borrowed stands under it)
            ["FILL", null, null, [["Borrowed", lines[6].borrowed]]],
            ["MOVE", "MARGIN", { word: "Moved to margin", order: false }, []],
        ]);
        expect([lines[3].amount, lines[3].repaid! > 0n, lines[3].interest! > 0n, lines[6].borrowed! > 0n, lines[4].borrowed! > 0n]).toEqual([0n, true, true, true, true]);
        // (NO LINE SAYS "TO THE WALLET": a line given that name, as lines once could carry it, is no line of the margin
        // account, as one that names a place nobody knows and one that names none)
        expect([marginLine({ ...lines[0], to: "WALLET" as never }), marginLine({ ...lines[0], to: "ELSEWHERE" as never }), marginLine({ ...lines[0], to: null })]).toEqual([null, null, null]);
        // (what the play has no line of: several orders' cancel that paid the loan alone; a loan that names no order; a
        // payment that also paid her something keeps the payout's words and says what was paid back under it)
        const payout = lines[3], loan = lines[4]; // prettier-ignore
        expect([marginLine({ ...payout, order: null }), marginLine({ ...loan, order: null }), marginLine({ ...payout, amount: 5n })]).toEqual([{ word: "Repaid from cancelled orders", order: false }, { word: "Borrowed", order: false }, null]);
        expect(loanLines({ ...payout, amount: 5n })).toEqual([["Repaid", payout.repaid], ["of which interest", payout.interest]]);
        // (a line that is not the margin account's has nothing under it, whatever figures it carries)
        expect(loanLines({ ...payout, amount: 5n, loan_token: null })).toEqual([]);
    });

    it("the History table draws them so: the word, the order's number after it, the amount in its token, and the loan's lines under their line in the loan's token", async () => {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=history");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        let listed: Market | null = null;
        hooks.market(1)((v) => (listed = v))();
        const { base, quote } = listed!; // prettier-ignore
        // (the play's market is the mock-up's first market here: its base token stands for the play's token 1, its quote token for 2)
        const here = (token: number | null) => (token === 1 ? base.id : token === 2 ? quote.id : token);
        const drawn = lines.map((e) => ({ ...e, token: here(e.token)!, loan_token: here(e.loan_token) }));
        hooks.history = () => (handler) => (handler(drawn), () => undefined);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector('#hlines tr[data-what="MOVE"]'); i++) await settle();
        const cells = (r: Element) => [...r.querySelectorAll("td")].map((c) => (c.textContent ?? "").replace(/\s+/g, " ").trim());
        const rows = [...document.querySelectorAll("#hlines tbody tr")].map((r) => [r.getAttribute("data-what") ?? "under", cells(r)[1], cells(r)[3]]);
        const of = (atoms: bigint | null, t: typeof base) => `${amount(atoms!, t.precision)} ${t.id === base.id ? "BTC" : "USD"}`;
        expect(rows.filter((r) => r[0] !== "FILL")).toEqual([
            ["MOVE", "Moved to spot", of(lines[0].amount, quote)],
            // (a withdrawal names no market: its token reads as her balances read it, by the market shown)
            ["WITHDRAW", "Withdraw", of(lines[1].amount, quote)],
            ["MOVE", "Moved to spot", of(lines[2].amount, quote)],
            ["PAYOUT", "Repaid from order #3", of(lines[3].repaid, base)],
            ["under", "of which interest", of(lines[3].interest, base)],
            ["BORROW", "Borrowed for order #3", of(lines[4].amount, base)],
            ["BORROW", "Borrowed for order #1", of(lines[5].amount, base)],
            ["under", "Borrowed", of(lines[6].borrowed, base)],
            ["MOVE", "Moved to margin", of(lines[7].amount, quote)],
        ]);
        // (the margin sale is a trade as any, and its loan's line stands right under it)
        expect(rows.map((r) => r[0] + ":" + r[1]).slice(6, 9)).toEqual(["BORROW:Borrowed for order #1", "FILL:Sold", "under:Borrowed"]);
    });

    it("a forced cover, as the plugin says it: what the exchange sold is the line's amount, its price the cover's own; under it what that paid back of the loan, in the loan's token, and the charge, in the token it is counted in", async () => {
        const { loanLines, coverSold, coverCharge } = await import("./view");
        const [cover, purchase, moved] = said<Entry[]>("history-cover", "history");
        expect([cover.what, cover.side, cover.mode, cover.incoming, purchase.what, moved.what]).toEqual(["FORCED_COVER", "SELL", "MARGIN", false, "FILL", "MOVE"]);
        // (the plugin's line: base was sold, the charge in it and counted in it; all the sale brought paid the loan of the other token)
        expect([cover.fee_token, cover.loan_token, cover.repaid, cover.fee! > 0n, cover.fee! < cover.base!, cover.interest]).toEqual([coverMarket.base.id, coverMarket.quote.id, cover.quote, true, true, null]);
        expect([loanLines(cover), coverSold(cover, coverMarket), coverCharge(cover)]).toEqual([[["Repaid", cover.repaid]], [cover.base, coverMarket.base], [cover.fee, coverMarket.base.id]]);
        // (where the base token is owed, base is bought back: what was sold is the quote, and so is the charge's token, as the plugin says it)
        const short = { ...cover, side: "BUY" as const, fee_token: coverMarket.quote.id };
        expect([coverSold(short, coverMarket), coverCharge(short)]).toEqual([[cover.quote, coverMarket.quote], [cover.fee, coverMarket.quote.id]]);
        // (no other line names the token of a charge: a trade's fee stands in its own column)
        expect([purchase.fee! > 0n, purchase.fee_token, coverCharge(purchase), coverCharge(moved), coverCharge({ fee: null, fee_token: 1 })]).toEqual([true, null, null, null, null]);
    });

    it("the History table draws the plugin's forced cover with a network's flags: Forced cover, what was sold, the cover's price, and under it Repaid in the loan's token and Charge in the token sold, converted to nothing", async () => {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=history");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        let listed: Market | null = null;
        hooks.market(1)((v) => (listed = v))();
        const { base, quote } = listed!; // prettier-ignore
        // (the play's market is the mock-up's first market here: its base token stands for the play's token 1, its quote token for 2)
        const here = (token: number | null) => (token === 1 ? base.id : token === 2 ? quote.id : token);
        const lines = said<Entry[]>("history-cover", "history"), cover = lines[0]; // prettier-ignore
        const drawn = lines.map((e) => ({ ...e, token: here(e.token)!, loan_token: here(e.loan_token), fee_token: here(e.fee_token) }));
        hooks.history = () => (handler) => (handler(drawn), () => undefined);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector('#hlines tr[data-what="FORCED_COVER"]'); i++) await settle();
        const cells = (r: Element) => [...r.querySelectorAll("td")].map((c) => (c.textContent ?? "").replace(/\s+/g, " ").trim());
        const rows = [...document.querySelectorAll("#hlines tbody tr")].map((r) => [r.getAttribute("data-what") ?? "under", cells(r)[1], cells(r)[3]]);
        const of = (atoms: bigint | null, t: typeof base) => `${amount(atoms!, t.precision)} ${t.id === base.id ? "BTC" : "USD"}`;
        expect(rows).toEqual([
            ["FORCED_COVER", "Forced cover", of(cover.base, base)],
            ["under", "Repaid", of(cover.repaid, quote)],
            ["under", "Charge", of(cover.fee, base)],
            ["FILL", "Bought", of(lines[1].base, base)],
            ["under", "Borrowed", of(lines[1].borrowed, quote)],
            ["MOVE", "Moved to margin", of(lines[2].amount, quote)],
        ]);
        // (the cover's own price, as a price of the market it is drawn in; no fee in the trade's column, where the charge is not a trade's fee)
        const row = document.querySelector('#hlines tr[data-what="FORCED_COVER"]')!;
        expect([isPrice(cells(row)[4], cover.avg!, listed!), cells(row)[5], row.querySelector(".tag")?.className]).toEqual([true, "—", "tag warn"]);
    });
});

describe("a forced cover among the past trades, as the plugin says it", () => {
    /**
     * The page with a network's flags over the mock-up's first market (which stands for the play's: the same places of
     * its two tokens), its tape the rows handed in; `tape`: the plugin says the tape anew. `lines`: the History's.
     */
    async function pageWith(first: Trade[], lines?: Entry[]) {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=history");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        let listed: Market | null = null;
        hooks.market(1)((v) => (listed = v))();
        const { base, quote } = listed!; // prettier-ignore
        const here = (token: number | null) => (token === 1 ? base.id : token === 2 ? quote.id : token);
        let push: (rows: Trade[]) => void = () => undefined;
        hooks.trades = () => (handler) => ((push = handler), handler(first), () => undefined);
        if (lines) hooks.history = () => (handler) => (handler(lines.map((e) => ({ ...e, token: here(e.token)!, loan_token: here(e.loan_token), fee_token: here(e.fee_token) }))), () => undefined);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector(lines ? '#hlines tr[data-what="FORCED_COVER"]' : "#traderows .tr"); i++) await settle();
        return { market: listed!, tape: (rows: Trade[]) => act(async () => push(rows)) };
    }
    const tape = said<Trade[]>("trades-cover", "trades"), at = tape.findIndex((t) => t.cover), cover = tape[at]; // prettier-ignore
    const rows = () => [...document.querySelectorAll("#traderows .tr")];
    const mark = (row: Element | undefined) => row?.querySelector("[data-cover]")?.textContent ?? null;
    /** A row's first cell: its colour (the class), its arrow, and the price it writes. */
    const priced = (row: Element) => [row.querySelector("span")!.className, row.querySelector("span")!.textContent![0], row.querySelector("span")!.textContent];

    it("the row the plugin marks is marked in History's words and no other is; its colour is its side's (a sale's where the quote token was owed, a purchase's where the base was); its price is its own average; every row is drawn, in the plugin's order, whatever its number", async () => {
        // (the premise: one cover among the play's trades, the exchange's own sale; the rows' numbers have gaps)
        expect([tape.filter((t) => t.cover).length, cover.side, tape.some((t, i) => i > 0 && tape[i - 1].seq - t.seq !== 1n)]).toEqual([1, "SELL", true]);
        const drawn = await pageWith(tape, said<Entry[]>("history-cover", "history"));
        expect(rows().map((row) => row.getAttribute("data-seq"))).toEqual(tape.map((t) => String(t.seq)));
        const word = document.querySelector('#hlines tr[data-what="FORCED_COVER"] .tag')?.textContent;
        expect(word).toBe("Forced cover");
        expect(rows().map(mark)).toEqual(tape.map((t) => (t.cover ? word : null)));
        const [colour, arrow, price] = priced(rows()[at]);
        expect([colour, arrow, isPrice(price, cover, drawn.market)]).toEqual(["down", "▼", true]);
        // (a short's cover: the exchange bought the base token back, and the plugin says BUY)
        await drawn.tape(tape.map((t) => (t.cover ? { ...t, side: "BUY" } : t)));
        expect([...priced(rows()[at]).slice(0, 2), mark(rows()[at])]).toEqual(["up", "▲", word]);
    });

    it("a trade too small for the list's four places is not written as 0: the eleven atoms an entry to the pool converted are a trade of 0.00000011; a larger trade keeps its four places", async () => {
        const trades = tape.filter((t) => !t.cover);
        await pageWith([{ ...trades[0], seq: trades[0].seq + 3n, base: 11n, quote: 46n }, { ...trades[0], seq: trades[0].seq + 2n, base: 2_814_567n }, ...trades]);
        expect(rows().slice(0, 2).map((row) => row.querySelectorAll("span")[1].textContent)).toEqual(["0.00000011", "0.0281"]);
    });

    it("a cover's row moves nothing else on the page: with a cover as the newest row of the tape, at three times the market's price, the strip (the last price, the day's change, high, low and volume), the chart and the book's last price are what they were without it", async () => {
        const trades = tape.filter((t) => !t.cover);
        const drawn = await pageWith(trades);
        const panels = () => ["#strip", "#chart", "#book"].map((panel) => text(panel));
        const before = panels();
        expect([before.every((said) => (said ?? "").length > 20), isPrice(text("#last"), drawn.market.last!, drawn.market), rows().length]).toEqual([true, true, trades.length]);
        await drawn.tape([{ ...cover, seq: trades[0].seq + 7n, time: trades[0].time + 1, quote: cover.quote * 3n }, ...trades]);
        expect([rows().length, mark(rows()[0])]).toEqual([trades.length + 1, "Forced cover"]);
        expect(panels()).toEqual(before);
        expect(isPrice(text("#last"), drawn.market.last!, drawn.market)).toBe(true);
    });
});

describe("what the plugin has no answer for is not on a network's page", () => {
    it("with a network's flags over the mock-up's own data: no Lending tab, no Stop tab in Margin, no Max, no stops of a position; the Positions tab is there, and a position's profit or loss", async () => {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=positions&form=margin");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector(".pos [data-borrowed] [data-owed]"); i++) await settle();
        const tabs = [...document.querySelectorAll("#atabs button")].map((b) => (b.textContent ?? "").replace(/\d+$/, ""));
        expect(tabs).toEqual(["Open orders", "Positions", "Balances", "History", "Pool"]);
        expect([[...document.querySelectorAll("#form .types button")].map((b) => b.textContent), document.querySelector("#form")?.getAttribute("data-mode")]).toEqual([["Limit", "Market", "Transfer"], "margin"]);
        expect([document.querySelector("#mmax"), [...document.querySelectorAll("#form .pct button")].map((b) => b.textContent), document.querySelectorAll(".pos [data-pl]").length, document.querySelector(".pos [data-stops]")]).toEqual([null, ["25%", "50%", "75%", "Max"], 1, null]);
        // THE STRIP IS THE ONE ROW IT IS IN SPOT (no margin figure, no rate in it); the two rates of borrowing now stand
        // among the Pool tab's figures, as the market's margin side says them, and nowhere on another chart tab.
        let rates: MarginMarket | null = null;
        hooks.margin_market(1)((v) => (rates = v))();
        const pct = (ppm: number) => (ppm / 1e4).toFixed(2) + "%";
        expect(document.querySelector("#brates")).toBeNull();
        await act(async () => ([...document.querySelectorAll("#mode button")].find((b) => b.textContent === "Pool") as HTMLElement).click());
        await settle();
        expect([text("#brates span"), text('#brates [data-rate="quote"]'), text('#brates [data-rate="base"]')]).toEqual(["Borrow APR", pct(rates!.quote!.rate_ppm) + " USD", pct(rates!.base!.rate_ppm) + " BTC"]);
        expect(rates!.quote!.rate_ppm).not.toBe(rates!.base!.rate_ppm);
    });
});

describe("the Pool tab, to whoever lends: what the pool lends now and what that earns", () => {
    /** The page on the mock-up's first market with a network's flags, its Pool tab open; `side`: the market's margin side as the plugin would say it; the person holds a quarter of the pool's shares. */
    const opened = async (side: (m: Market) => MarginMarket | null, unit = "", more?: (hooks: ExHooks) => void) => {
        (window as unknown as Happy).happyDOM.setURL(`https://ex.test/?tick=off&margin=long&atab=pool${unit}`);
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        let listed: Market | null = null;
        hooks.market(1)((v) => (listed = v))();
        const m = listed!; // prettier-ignore
        hooks.margin_market = () => (handler) => (handler(side(m)), () => undefined);
        hooks.balances = () => (handler) => (handler([{ token: { ...m.base, id: m.share_token }, wallet: null, spot: m.pool.shares / 4n, in_orders: 0n, claimable: 0n }]), () => undefined);
        more?.(hooks);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector("#poolsize"); i++) await settle();
        await settle();
        return m;
    };
    /** 0.2599% of what the pool has of its quote token is owed at 5% a year; nothing of the base token, whose rate is 3%. */
    const lends = (m: Market): MarginMarket => ({
        market: m.id, open: true, open_margin_ppm: 1_250_000, as_of: 0,
        base: { token: m.base.id, borrowed: 0n, rate_ppm: 30_000, min_borrow: 1n },
        quote: { token: m.quote.id, borrowed: ((m.pool.quote + m.pool.fee_quote) * 2_599n) / 1_000_000n, rate_ppm: 50_000, min_borrow: 1n },
    }); // prettier-ignore
    const parts = (line: string) => [...document.querySelectorAll(`#lent [data-lent="${line}"] [data-part]`)].map((e) => [e.getAttribute("data-part"), (e.textContent ?? "").replace(/\s+/g, " ").trim(), !!e.getAttribute("title")]);

    it("Lent out, a line a token: the amount owed, its part of what the pool has of the token, and the rate after @; each of the three has a tip of its own; then what borrowers pay a day at that rate, and the person's part of it by their shares", async () => {
        const m = await opened(lends), owed = ((m.pool.quote + m.pool.fee_quote) * 2_599n) / 1_000_000n, qp = m.quote.precision; // prettier-ignore
        expect(text("#lent small")).toBe("Lent out");
        // (the part is cut to its two places: 0.2599% is said as 0.25%, never as more than is lent)
        expect(parts("quote")).toEqual([["amount", `${about(units(owed, qp), qp)} USD`, true], ["part", "0.25%", true], ["rate", "@ 5.00% APR", true]]);
        expect(parts("base")).toEqual([["amount", "0 BTC", true], ["part", "0.00%", true], ["rate", "@ 3.00% APR", true]]);
        // (three tips, and no two the same: each says what its own figure is)
        expect(new Set([...document.querySelectorAll('#lent [data-lent="quote"] [data-part]')].map((e) => e.getAttribute("title"))).size).toBe(3);
        const day = units((owed * 50_000n) / 365_000_000n, qp);
        expect([text("#interestday"), text("#myinterest"), !!document.querySelector("#interestday")?.getAttribute("title")]).toEqual([`≈ ${about(day, qp, 2)} USD`, `≈ ${about(day / 4, qp, 2)} USD`, true]);
        expect(day > 0).toBe(true);
        // (said in the market's other token, chosen beside the tabs: at the pool's price now, as the fees are)
        const { prices } = await import("./view");
        await press("#aunit button:nth-child(2)");
        await settle();
        const bp = m.base.precision, at = prices(m).pool; // prettier-ignore
        expect([text("#interestday"), text("#myinterest")]).toEqual([`≈ ${about(day / at, bp, 6)} BTC`, `≈ ${about(day / at / 4, bp, 6)} BTC`]);
    });

    it("what is owed of the base token pays its interest in that token: said in the quote token at the pool's price now, and in its own as it is", async () => {
        const owes = (m: Market): MarginMarket => ({ ...lends(m), base: { token: m.base.id, borrowed: (m.pool.base + m.pool.fee_base) / 50n, rate_ppm: 30_000, min_borrow: 1n }, quote: { token: m.quote.id, borrowed: 0n, rate_ppm: 50_000, min_borrow: 1n } });
        const m = await opened(owes), owed = (m.pool.base + m.pool.fee_base) / 50n, bp = m.base.precision, qp = m.quote.precision; // prettier-ignore
        const { prices } = await import("./view");
        const day = units((owed * 30_000n) / 365_000_000n, bp), at = prices(m).pool; // prettier-ignore
        expect([parts("base"), parts("quote")[0]]).toEqual([[["amount", `${about(units(owed, bp), bp)} BTC`, true], ["part", "2.00%", true], ["rate", "@ 3.00% APR", true]], ["amount", "0 USD", true]]);
        expect([text("#interestday"), day > 0]).toEqual([`≈ ${about(day * at, qp, 2)} USD`, true]);
        await press("#aunit button:nth-child(2)");
        await settle();
        expect(text("#interestday")).toBe(`≈ ${about(day, bp, 6)} BTC`);
    });

    it("a pool with no history yet: the tab draws no charts and says nothing in their place; its first words are its first figure's", async () => {
        await opened(lends, "", (hooks) => (hooks.pool_history = () => (handler) => (handler([]), () => undefined)));
        const pane = document.querySelector("#acct")!;
        expect([document.querySelector("#poolchart svg"), text("#poolchart"), (pane.textContent ?? "").trim().slice(0, 9)]).toEqual([null, "", "Pool size"]);
    });

    it("none of it where margin is not open in the market, or the market's margin side is not known", async () => {
        await opened((m) => ({ ...lends(m), open: false }));
        expect([document.querySelector("#lent"), document.querySelector("#interestday"), document.querySelector("#myinterest"), !!document.querySelector("#poolsize")]).toEqual([null, null, null, true]);
        await opened(() => null);
        expect([document.querySelector("#lent"), document.querySelector("#interestday"), !!document.querySelector("#poolsize")]).toEqual([null, null, true]);
    });
});

/**
 * ONE DRAWING. The form's Borrowed and Collateral and the Positions pane's row of the market shown are drawn from ONE
 * answer, the market's own account: a single answer changes both. (On a node the list of every market says the same a
 * few milliseconds later, in another answer: the pane said "No open position" beside the form's new loan meanwhile.)
 */
describe("the market shown: the form's lines and the Positions row are of one answer", () => {
    /** The page with a network's flags over the mock-up's long; from then on the test says each of the two queries' answers itself. */
    async function pageOver() {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=positions&form=margin");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        hooks.features = (handler) => (handler(LIVE), () => undefined);
        let own: Position[] = [], listed: Position[] = [], second: Market | null = null; // prettier-ignore
        hooks.positions(1)((v) => (own = readRows(v)))();
        hooks.positions(null)((v) => (listed = readRows(v)))();
        hooks.market(2)((v) => (second = v))();
        const one = new Set<(v: Position[]) => void>(), all = new Set<(v: Position[]) => void>(); // prettier-ignore
        hooks.positions = (market) => (handler) => {
            const to = market === null ? all : one;
            to.add(handler);
            handler(market === null ? listed : own);
            return () => void to.delete(handler);
        };
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        for (let i = 0; i < 100 && !document.querySelector("#positions .pm"); i++) await settle();
        return {
            row: own[0], listed, second: second!,
            /** The market's own account says this, and nothing else is said. */
            one: (rows: Position[]) => act(async () => ((own = rows), one.forEach((h) => h(rows)))),
            /** The list of every market says this, and nothing else is said. */
            all: (rows: Position[]) => act(async () => ((listed = rows), all.forEach((h) => h(rows)))),
        }; // prettier-ignore
    }
    /** The first figure a text says. */
    const figure = (said: string | null) => /[\d,]*\.?\d+/.exec(said ?? "")?.[0] ?? null;
    const drawn = () => ({
        // (the head's balance names both tokens, one it has none of as 0; the row names what is held: the same figures)
        form: [figure(text("#mowed")), [...document.querySelectorAll("#mcoll .of:not(.dim)")].map((line) => line.textContent!.replace(/\s+/g, " ").trim()).join(" · ")],
        rows: [...document.querySelectorAll("#positions .pm")].map((pm) => pm.textContent),
        row: [figure(text("#positions [data-borrowed] [data-owed]")), text("#positions [data-coll]")],
        none: !!document.querySelector("#nopos"),
        count: text("#n-pos"),
    });

    it("one answer of the market's own account changes the form's Borrowed and Collateral and the Positions row together: a position closed, one opened, one that grew; what the list of every market says of that market, before or after, changes nothing; the other markets' rows are the list's, in the list's order", async () => {
        const at = await pageOver();
        const first = drawn();
        expect([first.rows.length, first.none, first.count, first.form[0] !== null, first.form[0] === first.row[0], first.form[1] === first.row[1]]).toEqual([1, false, "1", true, true, true]);
        // CLOSED: the market's own answer says nothing is owed (the list of every market has not said so yet)
        await at.one([{ ...at.row, held: { base: 0n, quote: at.row.held.quote + 77_770_000n }, owes: null }]);
        const closed = drawn();
        expect([closed.form[0], closed.rows, closed.none, closed.count]).toEqual([null, [], true, null]);
        expect(closed.form[1]).not.toBe(first.form[1]);
        // (the list says the old row once more, and then that there is none: nothing is drawn anew)
        await at.all(at.listed);
        expect(drawn()).toEqual(closed);
        await at.all([]);
        expect(drawn()).toEqual(closed);
        // OPENED: the market's own answer says a loan twice the first (the list still says no row)
        const grown: Position = { ...at.row, held: { base: at.row.held.base * 2n, quote: 0n }, owes: { ...at.row.owes!, amount: at.row.owes!.amount * 2n, collateral: at.row.held.base * 2n } };
        await at.one([grown]);
        const opened = drawn();
        expect([opened.rows, opened.none, opened.count]).toEqual([first.rows, false, "1"]);
        expect([opened.form[0] !== first.form[0], opened.form[0] === opened.row[0], opened.form[1] !== first.form[1], opened.form[1] === opened.row[1]]).toEqual([true, true, true, true]);
        // (the list catches up with an older figure of this market: the row stays the market's own answer's)
        await at.all(at.listed);
        expect(drawn()).toEqual(opened);
        // ANOTHER MARKET'S ROW is the list's: after this market's, as the list has them (by the market's number)
        const other: Position = { market: 2, held: { base: 50_000_000n, quote: 0n }, in_orders: { base: 0n, quote: 0n }, claimable: { base: 0n, quote: 0n }, owes: { ...at.row.owes!, token: at.second.quote.id, collateral_token: at.second.base.id } };
        await at.all([other]);
        let now = drawn();
        expect([now.rows.length, now.rows[0], now.count, now.row]).toEqual([2, first.rows[0], "2", opened.row]);
        await at.all([...at.listed, other]);
        expect(drawn()).toEqual(now);
        // THE MARKET'S OWN ACCOUNT HAS NO ANSWER OF ITS ROW (it could not be read): the list's row of it is what is drawn
        await at.one([]);
        now = drawn();
        expect([now.rows.length, now.rows[0], now.row]).toEqual([2, first.rows[0], first.row]);
    });

    it("what the account holds reads the same wherever it is said, to the last unit: the form's Collateral, the Positions row's collateral and a long's size, and the Margin column of Balances", async () => {
        const at = await pageOver();
        // (eight digits of each token: 0.12345678 BTC and 1,234.5678 USD. In four digits they would read 0.1235 and 1,235.)
        await at.one([{ ...at.row, held: { base: 12_345_678n, quote: 12_345_678n }, owes: { ...at.row.owes!, collateral: 12_345_678n } }]);
        const form = held(), row = [text("#positions [data-dir]"), text("#positions [data-size]"), text("#positions [data-coll]")]; // prettier-ignore
        await act(async () => ([...document.querySelectorAll("#atabs button")].find((tab) => /^Balances/.test(tab.textContent ?? "")) as HTMLButtonElement).click());
        const balances = ["BTC", "USD"].map((name) => `${[...document.querySelectorAll("#acct table.bals tbody tr")].find((line) => line.querySelector(".tk .nm")?.textContent === name)?.querySelector("td[data-margin]")?.textContent} ${name}`);
        expect([balances, form, row]).toEqual([["0.12345678 BTC", "1,234.5678 USD"], balances, ["Long", balances[0], balances.join(" · ")]]);
    });
});

describe("the lines of the margin form's head", () => {
    /** The head's lines of text as a person reads them, in their order: each line's name (the balance's second line has none) and what it says. */
    const lines = () => [...document.querySelectorAll("#mhead > div:not(.mbal), #mhead > .lvrow, #mhead > .mbal > div")].map((line) => [line.children[0].textContent, line.children[1].textContent!.replace(/\s+/g, " ").trim()]);
    /** Which of a loan's own figures the head has: what the page's walks read a loan by. */
    const figures = () => ["#mowed", "#mlevel", "#mliqnow"].filter((id) => document.querySelector(id));
    /** Which lines are dim: a dash, or a token the account has none of. */
    const dim = () => [...document.querySelectorAll("#mhead > div:not(.mbal), #mhead > .lvrow, #mhead > .mbal > div")].map((line) => line.children[1].classList.contains("dim"));
    const base = has(position.held.base, 1), quote = has(position.held.quote, 2), [baseName, quoteName] = [base, quote].map((said) => said.split(" ")[1]); // prettier-ignore
    const NOTHING_OWED = [["Borrowed", "—"], ["Margin balance", base], ["", quote], ["Margin level", "—"], ["Liq. price", "—"]]; // prettier-ignore

    it("Borrowed, Margin level and Liq. price are lines of the head whether or not a loan stands: with nothing owed each says a dash and is no figure of a loan; with a loan each says the plugin's figure; a figure the plugin does not say of a loan is a dash in its line", async () => {
        const screen = await mount("", LIVE, answering(null), formOf(market, { ...position, owes: null }));
        expect([lines(), figures()]).toEqual([NOTHING_OWED, []]);
        // A LOAN STANDS: the same lines in the same order, each with its figure
        await screen.again(form);
        const loan = lines();
        expect(loan.map(([name]) => name)).toEqual(["Borrowed", "Collateral", "", "Margin level", "Liq. price"]);
        expect([loan[0][1], loan[1][1], loan[2][1], loan[3][1], isPrice(loan[4][1], owes.at!, market), figures()]).toEqual([`${coin(owes.amount, 1)} @ ${apr(owes.rate_ppm)}`, base, quote, times(owes.level), true, ["#mowed", "#mlevel", "#mliqnow"]]);
        // NO PRICE BRINGS A COVER (the plugin says none): the line stays, and says a dash
        await screen.again(formOf(market, { ...position, owes: { ...owes, at: null, in_a_day: null } }));
        expect([lines()[4], figures()]).toEqual([["Liq. price", "—"], ["#mowed", "#mlevel"]]);
        // PAID BACK IN FULL: the dashes again, and no figure of a loan
        await screen.again(formOf(market, { ...position, owes: null }));
        expect([lines(), figures()]).toEqual([NOTHING_OWED, []]);
        // WHERE THE LEVEL IS NOT DRAWN AS A FIGURE (its flag off): of a loan the collateral carries the line says a dash; of
        // one it does not carry, that it does not
        const plain = await mount("", { ...LIVE, margin_level: false }, answering(null), form);
        expect([lines()[3], figures()]).toEqual([["Margin level", "—"], ["#mowed", "#mliqnow"]]);
        await plain.again(formOf(market, { ...position, owes: { ...owes, holds: false } }));
        expect(lines()[3]).toEqual(["Margin level", "Under 1.25x"]);
    });

    it("the balance is both tokens of the market, always, a line each, the base token first: a token the account has none of says 0, dim, and one that arrives or leaves changes a figure and never the lines; with a loan the same two lines are the collateral", async () => {
        const account = (base: bigint, quote: bigint, loan = false): Position => ({ ...position, held: { base, quote }, owes: loan ? owes : null });
        const balance = () => [lines().slice(1, 3), dim().slice(1, 3), lines().length];
        // (both held; the quote token leaves; the base token leaves too; the quote token arrives)
        const screen = await mount("", LIVE, answering(null), formOf(market, account(position.held.base, position.held.quote)));
        expect(balance()).toEqual([[["Margin balance", base], ["", quote]], [false, false], 5]);
        await screen.again(formOf(market, account(position.held.base, 0n)));
        expect(balance()).toEqual([[["Margin balance", base], ["", `0 ${quoteName}`]], [false, true], 5]);
        await screen.again(formOf(market, account(0n, 0n)));
        expect(balance()).toEqual([[["Margin balance", `0 ${baseName}`], ["", `0 ${quoteName}`]], [true, true], 5]);
        await screen.again(formOf(market, account(0n, position.held.quote)));
        expect(balance()).toEqual([[["Margin balance", `0 ${baseName}`], ["", quote]], [true, false], 5]);
        // (a loan: the same two lines, named Collateral)
        await screen.again(formOf(market, account(0n, position.held.quote, true)));
        expect(balance()).toEqual([[["Collateral", `0 ${baseName}`], ["", quote]], [true, false], 5]);
    });

    it("no figure of an account that has not been said yet: each line of the balance says a dash before its token, dim, and the figures stand once the account is said", async () => {
        const waits = (m: typeof import("./components/margin"), answered: boolean, account: Position | undefined) => <m.MarginForm market={market} book={[]} position={account} answered={answered} margin={side} orders={[]} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={() => undefined} />;
        const screen = await mount("", LIVE, answering(null), (m) => waits(m, false, undefined));
        expect([held(), dim().slice(1, 3), lines().length]).toEqual([[`— ${baseName}`, `— ${quoteName}`], [true, true], 5]);
        await screen.again((m) => waits(m, true, { ...position, owes: null }));
        expect([held(), dim().slice(1, 3), lines().length]).toEqual([[base, quote], [false, false], 5]);
    });
});

/**
 * THE FORM WHILE THE MARKET MOVES AND WHILE THE PLUGIN HAS NOT ANSWERED. A market order's worst price follows the best
 * offer: at every move of it the page asks the plugin anew for that price and for what the order does. Here the test
 * hands out the plugin's answers itself, so the time between asking and the answer is as long as the test makes it.
 */
/** The price as the stand-in plugin reads a text (one that is no price: none). */
const limitOf = (typed: string) => ({ quote: BigInt(Math.round(Number(typed.replace(/,/g, "")) * 1000)), base: 100_000n });
/** Hooks whose answers of a price and of a quote wait until the test hands them out (`held` on); `waiting`: what was asked and has no answer yet. `quote`: what the plugin says an order does. */
const handingOut = (quote: (order: OrderInput) => Quote | null) => {
    const waiting: { what: "price" | "quote"; answer: () => void }[] = [];
    const state = { held: false };
    const ask = (what: "price" | "quote", answer: () => void) => void (state.held ? waiting.push({ what, answer }) : answer());
    const hooks = {
        parse_price: (_m: number, _s: string, typed: string) => (h: (v: unknown) => void) => (ask("price", () => h(Number(typed) > 0 ? { limit: limitOf(typed), rests_at: { m: 576, x: -8 }, shown: typed } : null)), () => undefined),
        quote: (order: OrderInput) => (h: (v: Quote) => void) => (ask("quote", () => { const q = quote(order); if (q) h(q); }), () => undefined),
    } as unknown as Partial<ExHooks>; // prettier-ignore
    /** The answers that wait are handed out (of one kind, or all), and the page draws. */
    const hand = async (what?: "price" | "quote") => {
        const now = waiting.filter((w) => !what || w.what === what);
        for (const w of now) waiting.splice(waiting.indexOf(w), 1);
        await act(async () => now.forEach((w) => w.answer()));
        await settle();
    };
    return { hooks, waiting, state, hand, asked: () => waiting.map((w) => w.what) };
};

describe("the margin form between asking the plugin and its answer", () => {
    const plain = said<Quote>("quote-cover-price", "quote");
    const account: Position = { ...bought, owes: null };
    const offer = (m: number) => [{ side: "SELL" as const, price: { m, x: -7 }, remaining: 5_000_000_000n }];
    const formAt = (book: ReturnType<typeof offer>, waiting: Order[] = []) => (m: typeof import("./components/margin")) => <m.MarginForm market={coverMarket} book={book} position={account} margin={coverSide} orders={waiting} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={() => undefined} />; // prettier-ignore
    /** The order's quote: the play's, with what is paid told apart by the worst price and the amount it is of. */
    const quoteOf = (order: OrderInput): Quote => ({ ...plain, base: order.amount, at_most: plain.at_most + order.limit.quote + order.amount });
    const handing = (quote: (order: OrderInput) => Quote | null = quoteOf) => handingOut(quote);
    const go = () => document.querySelector("#go") as HTMLButtonElement;
    /** The lines of what the order does: each one's place and what it says. */
    const lines = () => [...document.querySelectorAll("#mlines > div")].map((line) => [line.id, line.textContent!.replace(/\s+/g, " ").trim()]);
    const places = () => lines().map(([id]) => id);
    const worst = () => (document.querySelector("#worst") as HTMLInputElement).value;
    const MARKET = ["r-borrow", "r-owed", "r-after", "r-liq", "r-avg", "r-est", "r-fee"];
    /** The form of a market purchase of 0.1 on a loan, its fold open, every answer in: what it says. */
    const standing = async (h: ReturnType<typeof handing>) => {
        const screen = await mount("type=market&side=buy&amount=0.1", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await press("#adv");
        return { screen, lines: lines(), worst: worst(), button: [go().disabled, text("#go")] };
    };

    it("the best offer moves: until the plugin has answered for the new worst price, every line says what it said, the worst price shown is the one those lines are of, and the button is on as it was; then all of them are of the new price", async () => {
        const h = handing(), was = await standing(h); // prettier-ignore
        // (the premise: a purchase on a loan, each line with its figure)
        expect([places(), was.button, was.lines.filter(([, says]) => says.endsWith("—"))]).toEqual([MARKET, [false, "Buy issuer.#1"], []]);
        expect(was.lines.find(([id]) => id === "r-est")![1]).toBe(`You pay≈ ${amount(quoteOf({ amount: 10_000_000n, limit: limitOf(was.worst) } as OrderInput).at_most, 4, 4)} issuer.#2`);
        h.state.held = true;
        await was.screen.again(formAt(offer(704)));
        // (asked for the new price, and nothing answered)
        expect(h.asked()).toEqual(["price"]);
        expect([lines(), worst(), [go().disabled, text("#go")]]).toEqual([was.lines, was.worst, was.button]);
        // (the price answered, what the order does asked for and not answered)
        await h.hand("price");
        expect(h.asked()).toEqual(["quote"]);
        expect([lines(), worst(), [go().disabled, text("#go")]]).toEqual([was.lines, was.worst, was.button]);
        await h.hand("quote");
        // (all of it is of the new worst price: the price in the fold, and what is paid at it; the places are the same)
        expect([worst() === was.worst, limitOf(worst()).quote > limitOf(was.worst).quote, places(), [go().disabled, text("#go")]]).toEqual([false, true, MARKET, was.button]);
        expect(lines().find(([id]) => id === "r-est")![1]).toBe(`You pay≈ ${amount(quoteOf({ amount: 10_000_000n, limit: limitOf(worst()) } as OrderInput).at_most, 4, 4)} issuer.#2`);
    });

    for (const [when, answered] of [["before the plugin has read the new worst price", []], ["after it has read the new worst price and before it has said what the order does", ["price"]]] as [string, ("price" | "quote")[]][]) {
        it(`a press on the button ${when}: the order is sent, with the worst price the fold shows, and the page says Bought`, async () => {
            const h = handing(), was = await standing(h); // prettier-ignore
            h.state.held = true;
            await was.screen.again(formAt(offer(704)));
            for (const what of answered) await h.hand(what);
            expect([worst(), go().disabled]).toEqual([was.worst, false]);
            await press("#go");
            await settle();
            expect(was.screen.filter(([name]) => name === "take")).toEqual([["take", coverMarket.id, "BUY", 10_000_000n, limitOf(was.worst), 0n, "MARGIN"]]);
            expect(was.screen.words).toEqual(["Bought 0.1 issuer.#1"]);
        });
    }

    it("another amount typed over one whose figures stand: until the plugin has answered, the lines say the figures they said, the button is off and says the page is checking the order, and a press sends nothing; then the lines are of the amount typed and the button is on", async () => {
        const h = handing(), was = await standing(h); // prettier-ignore
        h.state.held = true;
        await type("#amount", "0.2");
        expect(h.asked()).toEqual(["quote"]);
        expect([lines(), [go().disabled, text("#go"), go().className.includes("why")]]).toEqual([was.lines, [true, "Checking the order", true]]);
        await press("#go");
        await settle();
        expect([was.screen.filter(([name]) => name === "take"), was.screen.words]).toEqual([[], []]);
        await h.hand();
        expect([places(), [go().disabled, text("#go")]]).toEqual([MARKET, [false, "Buy issuer.#1"]]);
        expect(lines().find(([id]) => id === "r-est")![1]).toBe(`You pay≈ ${amount(quoteOf({ amount: 20_000_000n, limit: limitOf(was.worst) } as OrderInput).at_most, 4, 4)} issuer.#2`);
    });

    it("another amount typed over one the plugin refuses: until the plugin has answered, what the refusal offers stands under the button as it stood, and the button says the page is checking the order", async () => {
        const refused = said<Quote>("quote-under-opening", "quote");
        const h = handing(() => refused);
        await mount("type=market&side=buy&amount=0.1", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        const offers = () => document.querySelector("#offers")?.textContent ?? null;
        const was = { offers: offers(), says: text("#go") };
        // (the premise: a refusal that offers its most)
        expect([go().disabled, was.says === "Checking the order", document.querySelector("#o-most") === null]).toEqual([true, false, false]);
        h.state.held = true;
        await type("#amount", "0.2");
        expect([offers(), go().disabled, text("#go")]).toEqual([was.offers, true, "Checking the order"]);
        await h.hand();
        expect([offers(), go().disabled, text("#go")]).toEqual([was.offers, true, was.says]);
    });

    it("the market turns an order that would go into one the plugin refuses with its most, and back: in both the lines are followed by the button at once, and the button by the room under it, and by nothing else; what the refusal offers stands in that room, under the button, and is gone from it when the order would go again", async () => {
        const refused = said<Quote>("quote-under-opening", "quote");
        // (the plugin's answer turns with the market: the order as typed is the same)
        const market = { refuses: false };
        const h = handing((order) => (market.refuses ? refused : quoteOf(order)));
        const screen = await mount("type=market&side=buy&amount=0.1", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        const ids = (selector: string) => [...document.querySelector(selector)!.children].map((e) => e.id);
        /** What stands right over the button's box, what the box holds in turn, what the room under the button holds, and whether the button is on. */
        const drawn = () => ({ over: document.querySelector("#gobox")!.previousElementSibling?.id, box: ids("#gobox"), under: ids("#under"), on: !go().disabled, most: document.querySelector("#under > #offers > #o-most") !== null });
        const goes = drawn();
        expect(goes).toEqual({ over: "mlines", box: ["go", "under"], under: ["msg"], on: true, most: false });
        market.refuses = true;
        await screen.again(formAt(offer(704)));
        // (off by the plugin's own reason, not while the page asks)
        expect([drawn(), text("#go") === "Checking the order"]).toEqual([{ over: "mlines", box: ["go", "under"], under: ["offers", "msg"], on: false, most: true }, false]);
        market.refuses = false;
        await screen.again(formAt(offer(691)));
        expect(drawn()).toEqual(goes);
    });

    it("the first amount typed into an empty form: every line has its place and says a dash, and the button is off and says the page is checking the order, until the plugin has said what the order does", async () => {
        const h = handing();
        await mount("type=market&side=buy", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        const dashes = MARKET.map((id) => [id, id === "r-fee" ? "Fee 0.10%—" : `${{ "r-borrow": "Borrows", "r-owed": "Owed after", "r-after": "Margin level after", "r-liq": "Liq. price", "r-avg": "Avg. price", "r-est": "You pay" }[id]}—`]);
        expect([lines(), [go().disabled, text("#go")]]).toEqual([dashes, [true, "Enter an amount"]]);
        h.state.held = true;
        await type("#amount", "0.1");
        expect([lines(), [go().disabled, text("#go"), go().className.includes("why")]]).toEqual([dashes, [true, "Checking the order", true]]);
        await h.hand();
        expect([places(), lines().filter(([, says]) => says.endsWith("—")), [go().disabled, text("#go")]]).toEqual([MARKET, [], [false, "Buy issuer.#1"]]);
    });

    it("the lines' places are those of the kind of order, whatever figures there are: of a market order and of a limit order, with nothing typed, with an order on a loan, with one the account pays itself, and with one the plugin refuses; a limit order's place of where it goes says where it fills to, or, while a figure that is no grid price is typed, where it rests; with a grid price in the field that place is kept empty at the foot", async () => {
        const own: Quote = { ...plain, margin: { ...plain.margin!, borrows: 0n, owes_token: null, owes_after: 0n, level_after: null, at_after: null, in_a_day_after: null } };
        const refused: Quote = { ...said<Quote>("quote-under-opening", "quote"), base: 0n, rests: 0n };
        // (a limit order that trades whole at once, and one that waits whole)
        const trades: Quote = { ...plain, rests: 0n, rests_at: null }, waits: Quote = { ...plain, base: 0n, quote: 0n, fee: 0n, rests: 1_000_000n, rests_at: { m: 576, x: -8 } }; // prettier-ignore
        // (one that trades in part and waits with the rest)
        const partly: Quote = { ...plain, rests: 4_000_000n, rests_at: { m: 576, x: -8 } };
        const LIMIT = (goes: string) => ["r-borrow", "r-owed", "r-after", "r-liq", goes, "r-est", "r-fee"];
        // (a grid price in the field and nothing of the order trades now: no line of where it goes; its room, a place with no name, at the foot)
        const KEPT = ["r-borrow", "r-owed", "r-after", "r-liq", "r-est", "r-fee", ""];
        const seen: [string, string[], string[]][] = [];
        // (`typed`: a figure typed into the price's field, and the field not left. The address's own figure, 5.3, is
        // nobody's typing: the field has taken the grid's price for it as the form opened.)
        const CASES: [string, string, string, [string, string, Quote, string[]][]][] = [
            ["market", "type=market&side=buy", "", [["nothing typed", "", plain, MARKET], ["on a loan", "&amount=0.1", plain, MARKET], ["paid by the account", "&amount=0.1", own, MARKET], ["refused", "&amount=0.1", refused, MARKET]]],
            ["limit, a grid price in the field", "type=limit&side=buy&price=5.3", "", [["nothing typed", "", trades, KEPT], ["trades whole", "&amount=0.1", trades, LIMIT("r-fills")], ["waits whole", "&amount=0.1", waits, KEPT], ["trades in part", "&amount=0.1", partly, LIMIT("r-fills")], ["paid by the account", "&amount=0.1", { ...own, rests: 0n }, LIMIT("r-fills")], ["refused", "&amount=0.1", refused, KEPT]]],
            ["limit, a figure that is no grid price being typed", "type=limit&side=buy&price=5.3", "5.4", [["nothing typed", "", trades, LIMIT("r-rests")], ["trades whole", "&amount=0.1", trades, LIMIT("r-fills")], ["waits whole", "&amount=0.1", waits, LIMIT("r-rests")], ["refused", "&amount=0.1", refused, LIMIT("r-rests")]]],
        ]; // prettier-ignore
        for (const [kind, query, typed, cases] of CASES) {
            for (const [what, more, q] of cases) {
                await mount(query + more, LIVE, answering(q), formAt(offer(691)), [coverMarket]);
                if (typed) {
                    await type("#price", typed);
                    await settle();
                }
                seen.push([`${kind}, ${what}`, places(), [...document.querySelectorAll("#mlines > div[data-extra]")].map((line) => line.id)]);
                await act(async () => root?.unmount());
                root = null;
            }
        }
        expect(seen).toEqual(CASES.flatMap(([kind, , , cases]) => cases.map(([what, , , want]) => [`${kind}, ${what}`, want, []])));
        // (the two kinds of order have as many places, and a limit order as many with its room empty as with its line)
        expect([LIMIT("r-rests").length, KEPT.length]).toEqual([MARKET.length, MARKET.length]);
        // (a limit order that trades in part and waits with the rest, a figure that is no grid price being typed: where it rests is a line MORE, marked as one)
        await mount("type=limit&side=buy&price=5.3&amount=0.1", LIVE, answering(partly), formAt(offer(691)), [coverMarket]);
        await type("#price", "5.4");
        await settle();
        expect([places(), [...document.querySelectorAll("#mlines > div[data-extra]")].map((line) => line.id), text("#r-fills")?.startsWith("Fills to"), text("#r-rests")?.startsWith("Rests at")]).toEqual([["r-borrow", "r-owed", "r-after", "r-liq", "r-fills", "r-rests", "r-est", "r-fee"], ["r-rests"], true, true]);
        await act(async () => root?.unmount());
        root = null;
        // (what is seldom there is a line MORE, marked as one: the order the market fills only in part)
        await mount("type=market&side=buy&amount=0.1", LIVE, answering({ ...plain, base: 6_000_000n, returned: 4_000_000n }), formAt(offer(691)), [coverMarket]);
        expect([places(), [...document.querySelectorAll("#mlines > div[data-extra]")].map((line) => line.id)]).toEqual([["r-borrow", "r-owed", "r-after", "r-liq", "r-part", "r-returned", "r-avg", "r-est", "r-fee"], ["r-part", "r-returned"]]);
        // (... the loan taken by an order that also repays one: the loan's place is the repayment's, and the new loan a line more)
        await mount("type=market&side=buy&amount=0.1", LIVE, answering({ ...plain, margin: { ...plain.margin!, repays: 30_000n, borrows: 50_000n } }), (m) => <m.MarginForm market={coverMarket} book={offer(691)} position={bought} margin={coverSide} orders={[]} setMode={() => undefined} picked={null} onPending={() => undefined} onPlaced={() => undefined} open={() => undefined} />, [coverMarket]);
        expect([places(), [...document.querySelectorAll("#mlines > div[data-extra]")].map((line) => line.id)]).toEqual([["r-repay", "r-borrow", ...MARKET.slice(1)], ["r-borrow"]]);
        // (... and a surcharge within the fee)
        await mount("type=market&side=buy&amount=0.1", LIVE, answering({ ...plain, fee: 500n, surcharge: 200n }), formAt(offer(691)), [coverMarket]);
        expect([places(), [...document.querySelectorAll("#mlines > div[data-extra]")].map((line) => line.id)]).toEqual([[...MARKET, "r-surcharge"], ["r-surcharge"]]);
    });

    it("where a limit order fills to is the price the order is at, as the plugin reads the figure typed, and never that figure: an order typed at 5.4 which the plugin reads at 5.25 fills to 5.25 and rests there, and both lines say so", async () => {
        // (the order trades in part and waits with the rest; the plugin's own text of where 5.4 rests is "5.25")
        const partly: Quote = { ...plain, rests: 4_000_000n, rests_at: { m: 576, x: -8 } };
        const reads = { parse_price: (_m: number, _s: string, typed: string) => (h: (v: unknown) => void) => (h({ limit: { quote: BigInt(Math.round(Number(typed) * 1000)), base: 100_000n }, rests_at: { m: 576, x: -8 }, shown: typed === "5.4" ? "5.25" : typed }), () => undefined) }; // prettier-ignore
        await mount("type=limit&side=buy&price=5.3&amount=0.1", LIVE, { ...answering(partly), ...reads } as unknown as Partial<ExHooks>, formAt(offer(691)), [coverMarket]);
        await type("#price", "5.4");
        await settle();
        expect([text("#fills"), text("#rests")]).toEqual(["5.25", "5.25"]);
    });

    it("a button that is on has no reason, and a button with a reason is off: no amount, the order being checked, an order the plugin refuses, a worst price that is none, the order limit reached; and the order that would go", async () => {
        const refused = said<Quote>("quote-under-opening", "quote");
        const many = Array.from({ length: 256 }, (_v, i) => ({ ...orders[0], id: BigInt(1000 + i) }));
        const button = () => [go().disabled, go().className.includes("why"), text("#go")];
        const seen: unknown[][] = [];
        const h = handing();
        await mount("type=market&side=buy", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        seen.push(["no amount", ...button()]);
        h.state.held = true;
        await type("#amount", "0.1");
        seen.push(["being checked", ...button()]);
        await h.hand();
        seen.push(["would go", ...button()]);
        await press("#adv");
        await type("#worst", "0");
        await h.hand();
        seen.push(["a worst price that is none", go().disabled, go().className.includes("why")]);
        await mount("type=market&side=buy&amount=0.1", LIVE, answering(refused), formAt(offer(691)), [coverMarket]);
        seen.push(["refused", go().disabled, go().className.includes("why")]);
        await mount("type=limit&side=buy&price=5.3&amount=0.1", LIVE, answering(plain), formAt(offer(691), many), [coverMarket]);
        seen.push(["order limit", ...button()]);
        expect(seen).toEqual([
            ["no amount", true, true, "Enter an amount"], ["being checked", true, true, "Checking the order"], ["would go", false, false, "Buy issuer.#1"],
            ["a worst price that is none", true, true], ["refused", true, true], ["order limit", true, true, "Order limit reached"],
        ]); // prettier-ignore
    });
});

describe("the spot form between asking the plugin and its answer", () => {
    const plain: Quote = { ...said<Quote>("quote-cover-price", "quote"), margin: null };
    const has: Balance[] = [coverMarket.base, coverMarket.quote].map((token) => ({ token, wallet: 0n, spot: 1_000_000_000_000n, in_orders: 0n, claimable: 0n }));
    const offer = (m: number) => [{ side: "SELL" as const, price: { m, x: -7 }, remaining: 5_000_000_000n }];
    const formAt = (book: ReturnType<typeof offer>, count = 0, balances = has) => (_m: typeof import("./components/margin"), f: typeof import("./components/form")) => <f.OrderForm market={coverMarket} book={book} balances={balances} orderCount={count} setMode={() => undefined} picked={null} onPending={() => undefined} onLendPreview={() => undefined} onPlaced={() => undefined} />; // prettier-ignore
    /** The order's quote: the play's, with what is paid told apart by the worst price and the amount it is of. */
    const quoteOf = (order: OrderInput): Quote => ({ ...plain, base: order.amount, at_most: plain.at_most + order.limit.quote + order.amount });
    const handing = (quote: (order: OrderInput) => Quote | null = quoteOf) => handingOut(quote);
    const go = () => document.querySelector("#go") as HTMLButtonElement;
    /** The lines under the fields: each one's place (the room of a line that is not said has no name: its class) and what it says. */
    const lines = () => [...document.querySelectorAll("#lines > div:not(.note)")].map((line) => [line.id || line.className, line.textContent!.replace(/\s+/g, " ").trim()]);
    const places = () => lines().map(([id]) => id);
    const extras = () => [...document.querySelectorAll("#lines > div[data-extra]")].map((line) => line.id);
    const worst = () => (document.querySelector("#worst") as HTMLInputElement).value;
    const MARKET = ["r-avail", "r-avg", "r-est", "r-fee", "blank"], LIMIT = (goes: string) => ["r-avail", goes, "r-est", "r-fee"]; // prettier-ignore
    const market = () => press(".types button:nth-child(2)");
    /** The form of a market purchase of 0.1, its fold open, every answer in: what it says. */
    const standing = async (h: ReturnType<typeof handing>) => {
        const screen = await mount("", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await market();
        await type("#amount", "0.1");
        await settle();
        await press("#adv");
        return { screen, lines: lines(), worst: worst(), button: [go().disabled, text("#go")] };
    };
    const pays = (amount10: bigint, worstText: string) => `You pay≈ ${amount(quoteOf({ amount: amount10, limit: limitOf(worstText) } as OrderInput).at_most, 4, 4)} issuer.#2`;

    it("the best offer moves: until the plugin has answered for the new worst price, every line says what it said, the worst price shown is the one those lines are of, and the button is on as it was; then all of them are of the new price", async () => {
        const h = handing(), was = await standing(h); // prettier-ignore
        // (the premise: a purchase, each line of the order with its figure)
        expect([places(), was.button, was.lines.filter(([id, says]) => id !== "blank" && says.endsWith("—"))]).toEqual([MARKET, [false, "Buy issuer.#1"], []]);
        expect(was.lines.find(([id]) => id === "r-est")![1]).toBe(pays(10_000_000n, was.worst));
        h.state.held = true;
        await was.screen.again(formAt(offer(704)));
        // (asked for the new price, and nothing answered)
        expect(h.asked()).toEqual(["price"]);
        expect([lines(), worst(), [go().disabled, text("#go")]]).toEqual([was.lines, was.worst, was.button]);
        // (the price answered, what the order does asked for and not answered)
        await h.hand("price");
        expect(h.asked()).toEqual(["quote"]);
        expect([lines(), worst(), [go().disabled, text("#go")]]).toEqual([was.lines, was.worst, was.button]);
        await h.hand("quote");
        // (all of it is of the new worst price: the price in the fold, and what is paid at it; the places are the same)
        expect([worst() === was.worst, limitOf(worst()).quote > limitOf(was.worst).quote, places(), [go().disabled, text("#go")]]).toEqual([false, true, MARKET, was.button]);
        expect(lines().find(([id]) => id === "r-est")![1]).toBe(pays(10_000_000n, worst()));
    });

    for (const [when, answered] of [["before the plugin has read the new worst price", []], ["after it has read the new worst price and before it has said what the order does", ["price"]]] as [string, ("price" | "quote")[]][]) {
        it(`a press on the button ${when}: the order is sent, with the worst price the fold shows, no answer is waited for first, and the page says Bought`, async () => {
            const h = handing(), was = await standing(h); // prettier-ignore
            h.state.held = true;
            await was.screen.again(formAt(offer(704)));
            for (const what of answered) await h.hand(what);
            const asked = h.asked();
            expect([worst(), go().disabled]).toEqual([was.worst, false]);
            await press("#go");
            await settle();
            expect(was.screen.filter(([name]) => name === "take")).toEqual([["take", coverMarket.id, "BUY", 10_000_000n, limitOf(was.worst), 0n]]);
            // (every answer that waited still waits: none was handed out for the order to leave. The form, emptied by the order, asks anew of its own.)
            expect([was.screen.words, h.asked().slice(0, asked.length)]).toEqual([["Bought 0.1 issuer.#1"], asked]);
        });
    }

    it("another amount typed over one whose figures stand: until the plugin has answered, the lines say the figures they said, the button is off and says the page is checking the order, and a press sends nothing; then the lines are of the amount typed and the button is on", async () => {
        const h = handing(), was = await standing(h); // prettier-ignore
        h.state.held = true;
        await type("#amount", "0.2");
        expect(h.asked()).toEqual(["quote"]);
        expect([lines(), [go().disabled, text("#go")]]).toEqual([was.lines, [true, "Checking the order"]]);
        await press("#go");
        await settle();
        expect([was.screen.filter(([name]) => name === "take"), was.screen.words]).toEqual([[], []]);
        await h.hand();
        expect([places(), [go().disabled, text("#go")]]).toEqual([MARKET, [false, "Buy issuer.#1"]]);
        expect(lines().find(([id]) => id === "r-est")![1]).toBe(pays(20_000_000n, was.worst));
    });

    it("Sell pressed over a purchase whose figures stand: no line says a figure of the purchase, every place of the order says a dash, and the button is off and says the page is checking the order, until the plugin has said what the sale does", async () => {
        const h = handing();
        // (a book with a bid: a sale at the market has a worst price of its own to be read)
        const book = [...offer(691), { ...offer(680)[0], side: "BUY" }] as unknown as ReturnType<typeof offer>;
        await mount("", LIVE, h.hooks, formAt(book), [coverMarket]);
        await market();
        await type("#amount", "0.1");
        await settle();
        // (the premise: the purchase's figures stand, each place of the order with its own)
        const order = () => lines().filter(([id]) => ["r-avg", "r-est", "r-fee"].includes(id)).map(([, says]) => says);
        expect([places(), order().filter((says) => says.endsWith("—")), [go().disabled, text("#go")]]).toEqual([MARKET, [], [false, "Buy issuer.#1"]]);
        h.state.held = true;
        await press(".sides .s");
        expect(h.asked()).toEqual(["price"]);
        expect([places(), order(), [go().disabled, text("#go")]]).toEqual([MARKET, ["Avg. price—", "You get—", "Fee 0.10%—"], [true, "Checking the order"]]);
        await h.hand("price");
        expect([order(), [go().disabled, text("#go")]]).toEqual([["Avg. price—", "You get—", "Fee 0.10%—"], [true, "Checking the order"]]);
        await h.hand();
        expect([places(), order().filter((says) => says.endsWith("—")), [go().disabled, text("#go")]]).toEqual([MARKET, [], [false, "Sell issuer.#1"]]);
    });

    it("another amount typed over one the plugin refuses: until the plugin has answered, the button's grey words stand as that reading left them, with no other words in between", async () => {
        const refused: Quote = { ...plain, base: 0n, quote: 0n, fee: 0n, refused: "insufficient funds" };
        const h = handing(() => refused);
        await mount("", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await market();
        await type("#amount", "0.1");
        await settle();
        expect([go().disabled, text("#go")]).toEqual([true, "Not enough issuer.#2"]);
        h.state.held = true;
        await type("#amount", "0.2");
        expect([h.asked(), go().disabled, text("#go")]).toEqual([["quote"], true, "Not enough issuer.#2"]);
        await h.hand();
        expect([go().disabled, text("#go")]).toEqual([true, "Not enough issuer.#2"]);
    });

    it("the first amount typed into an empty form: every line has its place, those of the order say a dash, and the button is off and says the page is checking the order, until the plugin has said what the order does", async () => {
        const h = handing();
        await mount("", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await market();
        await settle();
        const empty = [["r-avg", "Avg. price—"], ["r-est", "You pay—"], ["r-fee", "Fee 0.10%—"], ["blank", ""]]; // prettier-ignore
        expect([places(), lines().slice(1), [go().disabled, text("#go")]]).toEqual([MARKET, empty, [true, "Enter an amount"]]);
        h.state.held = true;
        await type("#amount", "0.1");
        expect([lines().slice(1), [go().disabled, text("#go")]]).toEqual([empty, [true, "Checking the order"]]);
        await h.hand();
        expect([places(), lines().filter(([id, says]) => id !== "blank" && says.endsWith("—")), [go().disabled, text("#go")]]).toEqual([MARKET, [], [false, "Buy issuer.#1"]]);
    });

    it("how far one order reaches is of the book: said with nothing typed, it stays said, as it was, while the first amount typed is being checked, and the lines under it stand where they stood", async () => {
        const h = handing((order) => ({ ...quoteOf(order), reach: { m: 720, x: -7 } }));
        await mount("", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await market();
        await settle();
        const REACH = ["r-avail", "r-avg", "r-reach", "r-est", "r-fee"], said = text("#r-reach");
        expect([places(), said?.startsWith("One order reaches to"), said?.endsWith("—")]).toEqual([REACH, true, false]);
        h.state.held = true;
        await type("#amount", "0.1");
        expect([places(), text("#r-reach"), text("#r-est"), [go().disabled, text("#go")]]).toEqual([REACH, said, "You pay—", [true, "Checking the order"]]);
        await h.hand();
        expect([places(), text("#r-reach"), text("#r-est")?.endsWith("—"), [go().disabled, text("#go")]]).toEqual([REACH, said, false, [false, "Buy issuer.#1"]]);
    });

    it("the lines' places are those of the kind of order, whatever figures there are: of a market order and of a limit order, with nothing typed, with an order that would go and with one the plugin refuses; a limit order's place of where it goes says where it fills to, or, while a figure that is no grid price is typed, where it rests; with a grid price in the field that place is room, empty, at the foot; how far one order reaches has its line where the plugin says it and its room, empty, at the foot where it does not", async () => {
        const refused: Quote = { ...plain, base: 0n, quote: 0n, fee: 0n, rests: 0n, refused: "insufficient funds" };
        // (a limit order that trades whole at once, and one that waits whole)
        const trades: Quote = { ...plain, rests: 0n, rests_at: null }, waits: Quote = { ...plain, base: 0n, quote: 0n, fee: 0n, rests: 1_000_000n, rests_at: { m: 576, x: -8 } }; // prettier-ignore
        // (one that trades in part and waits with the rest)
        const partly: Quote = { ...plain, rests: 4_000_000n, rests_at: { m: 576, x: -8 } };
        const reaches: Quote = { ...plain, reach: { m: 720, x: -7 } };
        const REACH = ["r-avail", "r-avg", "r-reach", "r-est", "r-fee"];
        // (a grid price in the field and nothing of the order trades now: no line of where it goes; its room at the foot)
        const KEPT = ["r-avail", "r-est", "r-fee", "blank"];
        const seen: [string, string[], string[]][] = [];
        // (`price`: a figure typed into the price's field, and the field not left. With none typed the field holds the
        // price the form began with, which it has taken to the grid.)
        const CASES: [string, boolean, string, [string, string, Quote, string[]][]][] = [
            ["market", true, "", [["nothing typed", "", plain, MARKET], ["would go", "0.1", plain, MARKET], ["refused", "0.1", refused, MARKET], ["nothing typed, a book with an end for one order", "", reaches, REACH], ["would go, a book with an end for one order", "0.1", reaches, REACH]]],
            ["limit, a grid price in the field", false, "", [["nothing typed", "", trades, KEPT], ["trades whole", "0.1", trades, LIMIT("r-fills")], ["waits whole", "0.1", waits, KEPT], ["trades in part", "0.1", partly, LIMIT("r-fills")], ["refused", "0.1", refused, KEPT]]],
            ["limit, a figure that is no grid price being typed", false, "5.4", [["nothing typed", "", trades, LIMIT("r-rests")], ["trades whole", "0.1", trades, LIMIT("r-fills")], ["waits whole", "0.1", waits, LIMIT("r-rests")], ["refused", "0.1", refused, LIMIT("r-rests")]]],
        ]; // prettier-ignore
        const shown = async (taking: boolean, typed: string, q: Quote, price = "") => {
            await mount("", LIVE, answering(q), formAt(offer(691)), [coverMarket]);
            if (taking) await market();
            if (price) await type("#price", price);
            if (typed) await type("#amount", typed);
            await settle();
        };
        for (const [kind, taking, price, cases] of CASES) {
            for (const [what, typed, q] of cases) {
                await shown(taking, typed, q, price);
                seen.push([`${kind}, ${what}`, places(), extras()]);
                await act(async () => root?.unmount());
                root = null;
            }
        }
        expect(seen).toEqual(CASES.flatMap(([kind, , , cases]) => cases.map(([what, , , want]) => [`${kind}, ${what}`, want, []])));
        // (as many places with the line of how far one order reaches as with its room alone; and a limit order as many with its room empty as with its line)
        expect([REACH.length, KEPT.length]).toEqual([MARKET.length, LIMIT("r-rests").length]);
        // (THE FEE OF AN ORDER THAT ONLY WAITS IS NOTHING, AND ITS PLACE SAYS SO: "Fee" with no rate and 0 of its token, never a dash)
        await shown(false, "0.1", waits, "5.4");
        expect([text("#r-fee"), text("#r-rests")?.startsWith("Rests at"), document.querySelector("#rests")?.className]).toEqual(["Fee0 issuer.#2", true, "rest"]);
        await act(async () => root?.unmount());
        root = null;
        // (a quote that says nothing of the order, one refused before it ran: the rate and a dash, as where no amount is typed)
        await shown(false, "0.1", refused, "5.4");
        expect(text("#r-fee")).toBe("Fee 0.10%—");
        await act(async () => root?.unmount());
        root = null;
        // (a limit order that trades in part and waits with the rest, a figure that is no grid price being typed: where it rests is a line MORE, marked as one)
        await shown(false, "0.1", partly, "5.4");
        expect([places(), extras(), text("#r-fills")?.startsWith("Fills to"), text("#r-rests")?.startsWith("Rests at")]).toEqual([["r-avail", "r-fills", "r-rests", "r-est", "r-fee"], ["r-rests"], true, true]);
        await act(async () => root?.unmount());
        root = null;
        // (what is seldom there is a line MORE, marked as one: what an order hands back, and a surcharge within the fee.
        // Where the room of how far one order reaches is empty, the first of them stands in that room and is no line
        // more; the room is then not kept a second time)
        const back = { base: 6_000_000n, returned: 4_000_000n }, charge = { fee: 500n, surcharge: 200n }; // prettier-ignore
        const SELDOM: [string, Quote, string[], string[]][] = [
            ["handed back, a book with an end for one order", { ...reaches, ...back }, [...REACH, "r-returned"], ["r-returned"]],
            ["a surcharge, a book with an end for one order", { ...reaches, ...charge }, [...REACH, "r-surcharge"], ["r-surcharge"]],
            ["handed back, no such end", { ...plain, ...back }, ["r-avail", "r-avg", "r-est", "r-fee", "r-returned"], []],
            ["a surcharge, no such end", { ...plain, ...charge }, ["r-avail", "r-avg", "r-est", "r-fee", "r-surcharge"], []],
            ["a surcharge and handed back, no such end", { ...plain, ...charge, ...back }, ["r-avail", "r-avg", "r-est", "r-fee", "r-surcharge", "r-returned"], ["r-returned"]],
        ];
        const more: [string, string[], string[]][] = [];
        for (const [what, q] of SELDOM) {
            await shown(true, "0.1", q);
            more.push([what, places(), extras()]);
            await act(async () => root?.unmount());
            root = null;
        }
        expect(more).toEqual(SELDOM.map(([what, , want, marked]) => [what, want, marked]));
    });

    it("a button that is on has no reason, and a button with a reason is off and the reason is its tip: no amount, the order being checked, an order the plugin refuses, a worst price that is none, the order limit reached; and the order that would go", async () => {
        const refused: Quote = { ...plain, base: 0n, quote: 0n, fee: 0n, refused: "insufficient funds" };
        const button = () => [go().disabled, go().title, text("#go")];
        const seen: unknown[][] = [];
        const h = handing();
        await mount("", LIVE, h.hooks, formAt(offer(691)), [coverMarket]);
        await market();
        await settle();
        seen.push(["no amount", ...button()]);
        h.state.held = true;
        await type("#amount", "0.1");
        seen.push(["being checked", ...button()]);
        await h.hand();
        seen.push(["would go", ...button()]);
        await press("#adv");
        await type("#worst", "0");
        await h.hand();
        seen.push(["a worst price that is none", ...button()]);
        await mount("", LIVE, answering(refused), formAt(offer(691)), [coverMarket]);
        await market();
        await type("#amount", "0.1");
        await settle();
        seen.push(["refused", ...button()]);
        await mount("", LIVE, answering(plain), formAt(offer(691), 256), [coverMarket]);
        await type("#amount", "0.1");
        await settle();
        seen.push(["order limit", ...button()]);
        expect(seen).toEqual([
            ["no amount", true, "Enter an amount", "Enter an amount"], ["being checked", true, "Checking the order", "Checking the order"], ["would go", false, "", "Buy issuer.#1"],
            ["a worst price that is none", true, "Enter a worst price", "Enter a worst price"], ["refused", true, "Not enough issuer.#2", "Not enough issuer.#2"], ["order limit", true, "Order limit reached", "Order limit reached"],
        ]); // prettier-ignore
    });
});
