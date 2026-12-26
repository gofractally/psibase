// @vitest-environment happy-dom
// THE MARGIN SCREENS' TOKENS (components/margin.tsx over the dummy hooks, `?margin=`): every token the margin order
// form, the Positions row, their sheets, an order's loan line and the forced cover's lines show is drawn by the
// page's ONE component (components/token.tsx), by the name it has in that market; a sentence names it by that same
// name; the handle is written once on the page, in the strip; a pool's shares are never called by the wallet's word
// for them.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Entry, Market, Order, OrderExtra, Position } from "./hooks";
import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { readRows } from "./lib/rows";
import type { Page } from "./view";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
async function page(query: string) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query);
    vi.resetModules();
    const { App } = await import("./app");
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    return document;
}
afterEach(async () => {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    root = null;
});
const mock = () => (globalThis as unknown as { exMock: Dummy }).exMock;
const until = async (what: string, done: () => boolean) => {
    for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
    if (!done()) throw new Error("never came: " + what);
};
const press = (doc: Document, selector: string) => act(async () => (doc.querySelector(selector) as HTMLElement).click());
const one = (doc: ParentNode, selector: string): Element => {
    const found = doc.querySelector(selector);
    if (!found) throw new Error("not on the page: " + selector);
    return found;
};
/** The tokens drawn in a place, by the page's component: their numbers, in the order they stand. */
const toks = (doc: ParentNode, selector: string) => [...one(doc, selector).querySelectorAll(".tok")].map((e) => Number(e.getAttribute("data-tok")));
/** What a place says with every token the component drew taken out of it. */
const outside = (doc: ParentNode, place: string | Element) => {
    const copy = (typeof place === "string" ? one(doc, place) : place).cloneNode(true) as Element;
    for (const tok of [...copy.querySelectorAll(".tok")]) tok.remove();
    return copy.textContent ?? "";
};
/** Every way the two tokens of a market could be written: its maker's short names, their handles, their issuers' names, the person's own labels. */
const waysToName = (m: Market) => [m.base_name, m.quote_name, m.base.name, m.quote.name, m.base.issuer_name, m.quote.issuer_name, m.base.own_name, m.quote.own_name].filter((x): x is string => !!x);
/** Of those, the ones written in a text as a word of their own. */
const named = (text: string, names: string[]) => names.filter((name) => new RegExp("(^|[^A-Za-z0-9])" + name.replace(/[.*+?^${}()|[\]\\/#-]/g, "\\$&") + "($|[^A-Za-z0-9])").test(text));
/** How often a text stands in what the page says. */
const times = (doc: Document, text: string) => (doc.body.textContent ?? "").split(text).length - 1;
const marginMarket = async () => (await first(mock().markets(100, null))).find((m) => m.id === 1)!;

describe("the margin screens name a token one way: the page's component", () => {
    it("the order form: what is owed and held, each field's token, the most, what the order borrows and pays, each by the component and by its short name in this market; nothing of the form names a token beside it", async () => {
        const doc = await page("margin=long&type=limit&amount=0.01");
        await until("what the order borrows", () => !!doc.querySelector("#borrows [data-owed] .tok") && !!doc.querySelector("#owedafter [data-owed] .tok") && !!doc.querySelector("#est .tok"));
        const m = await marginMarket(), names = waysToName(m), [btc, usd] = [m.base.id, m.quote.id]; // prettier-ignore
        // the account: 4,000 USD owed (its interest is a rate: no token in it); 0.1 BTC held, and the balance's other line: none of the USD
        expect([toks(doc, "#mowed"), toks(doc, "#mcoll")]).toEqual([[usd], [btc, usd]]);
        expect([one(doc, "#mowed [data-owed]").textContent, [...doc.querySelectorAll("#mcoll .of")].map((line) => line.textContent)]).toEqual(["4,000 USD", ["0.1 BTC", "0 USD"]]);
        // the fields: the price and the total in the quote token, the amount in the base token
        expect([toks(doc, "#f-price em"), toks(doc, "#amount ~ em"), toks(doc, "#f-total em")]).toEqual([[usd], [btc], [usd]]);
        // the lines: what it borrows, what is owed after it, and what it pays
        expect([toks(doc, "#borrows"), toks(doc, "#owedafter"), toks(doc, "#est")]).toEqual([[usd], [usd], [usd]]);
        // (every name drawn is the market's own short name for the token, with its coin)
        expect([...new Set([...doc.querySelectorAll("#form .tok")].map((e) => `${e.getAttribute("data-tok")}:${e.querySelector(".nm")?.textContent}:${e.querySelectorAll(".coin").length}`))].sort()).toEqual([`${usd}:USD:1`, `${btc}:BTC:1`].sort());
        // NOTHING BESIDE THE COMPONENT names a token in the form's figures (the button's reason is a sentence: below)
        for (const place of ["#mhead", "#f-price", "#f-total", "#mlines"]) expect([place, named(outside(doc, place), names)]).toEqual([place, []]);
        expect(named(outside(doc, one(doc, "#amount").closest(".fld")!), names)).toEqual([]);
    });

    it("the form's button: Buy or Sell and the token by the component; a reason is a sentence, and names the token by its short name in this market (the maker's; the person's own label before it), never by its issuer's name or its handle", async () => {
        let doc = await page("margin=long&type=limit&amount=0.01");
        await until("the button", () => doc.querySelector("#go")?.textContent === "Buy BTC");
        const m = await marginMarket();
        expect([toks(doc, "#go"), outside(doc, "#go").trim(), (one(doc, "#go") as HTMLButtonElement).disabled]).toEqual([[m.base.id], "Buy", false]);
        // (a stop's button says what it sets, and names no token)
        doc = await page("margin=long&type=stop&side=sell&price=58000&amount=0.05");
        await until("the stop's button", () => /^Set /.test(doc.querySelector("#go")?.textContent ?? ""));
        expect([one(doc, "#go").textContent, toks(doc, "#go"), (one(doc, "#go") as HTMLButtonElement).disabled]).toEqual(["Set stop loss", [], false]);
        // (the base token by a short name of 8 from the market's maker; the quote token by the person's own label)
        doc = await page("margin=long&tokens=long&type=limit&side=sell&price=70000&amount=0.2");
        await until("the reason", () => (one(doc, "#go") as HTMLButtonElement).disabled && /owe/.test(one(doc, "#go").textContent ?? ""));
        expect(one(doc, "#go").textContent).toBe("You owe My dollar savings in this market: repay it first");
        doc = await page("margin=waiting&tokens=long&type=limit&amount=0.01");
        await until("the reason", () => (one(doc, "#go") as HTMLButtonElement).disabled && /smallest order/.test(one(doc, "#go").textContent ?? ""));
        // (the most this account could borrow is under the smallest order at that price: said so, with the token's short name)
        expect(one(doc, "#go").textContent).toBe("Too little in margin for the smallest order (0.00122101 BTCONPSI)");
    });

    it("the Positions row and its three sheets: the market, the position, what is held and owed, a waiting order's loan, every amount of a sheet and its title, each by the component", async () => {
        const doc = await page("margin=waiting&atab=positions");
        await until("the position", () => !!doc.querySelector(".pos [data-borrowed] [data-owed] .tok") && !!doc.querySelector(".pos .pwait .loan .tok"));
        const m = await marginMarket(), names = waysToName(m), [btc, usd] = [m.base.id, m.quote.id]; // prettier-ignore
        expect([toks(doc, ".pos .pm"), toks(doc, ".pos [data-size]"), toks(doc, ".pos [data-coll]"), toks(doc, ".pos [data-borrowed]")]).toEqual([[btc, usd], [btc], [btc], [usd]]);
        // (the waiting buy: its amount in the base token; its loan in the quote token)
        expect([toks(doc, ".pos .pwait .pwo"), toks(doc, ".pos .pwait .loan")]).toEqual([[btc], [usd]]);
        expect(named(outside(doc, ".pos"), names)).toEqual([]);

        // CLOSE: what it sells and for how much, its fee, what it repays
        await press(doc, "[data-close]");
        await until("the close sheet's reading", () => !!doc.querySelector("#dlg #c-for .tok") && !!doc.querySelector("#dlg #c-repays .tok"));
        expect([toks(doc, "#dlg h3"), toks(doc, "#c-amount"), toks(doc, "#c-for"), toks(doc, "#c-fee"), toks(doc, "#c-repays")]).toEqual([[btc, usd], [btc], [usd], [btc], [usd]]);
        expect([outside(doc, "#dlg h3").replace(/\s+/g, " ").trim(), named(outside(doc, "#dlg"), names)]).toEqual(["Close / long", []]);
        await press(doc, "#dlg .foot .ghost");

        // TRANSFER: the account's market, and the two tokens to choose from at the amount; what the place has is a figure alone
        await press(doc, "[data-add]");
        await until("the transfer dialog", () => !!doc.querySelector("#dlg #mv-token .tok"));
        expect([toks(doc, "#dlg h3"), toks(doc, "#mv-margin"), toks(doc, "#mv-token"), toks(doc, "#mv-r-avail")]).toEqual([[], [btc, usd], [usd, btc], []]);
        expect(named(outside(doc, "#dlg"), names)).toEqual([]);
        await press(doc, "#dlg .foot .ghost");

        // STOP / TAKE PROFIT: each price's token, what the closing order sells
        await press(doc, "[data-stops]");
        await until("the stops sheet", () => !!doc.querySelector("#dlg #st-amount .tok"));
        expect([toks(doc, "#dlg h3"), [...doc.querySelectorAll("#dlg .inp em")].map((e) => Number(e.querySelector(".tok")?.getAttribute("data-tok"))), toks(doc, "#st-amount")]).toEqual([[btc, usd], [usd, usd], [btc]]);
        expect(named(outside(doc, "#dlg"), names)).toEqual([]);
    });

    it("Stop / take profit: a price typed that is none (a zero) turns the button off and the line says nothing; a price that is one turns it on", async () => {
        const doc = await page("margin=long&atab=positions");
        await until("the position", () => !!doc.querySelector(".pos [data-stops]"));
        await press(doc, ".pos [data-stops]");
        await until("the stops sheet", () => !!doc.querySelector("#dlg #st-sl"));
        const button = () => one(doc, "#dlg .foot .primary") as HTMLButtonElement, says = () => [button().disabled, one(doc, "#dlg #dmsg").textContent];
        const typed = (text: string) =>
            act(async () => {
                const field = one(doc, "#st-sl") as HTMLInputElement;
                Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
                field.dispatchEvent(new Event("input", { bubbles: true }));
            });
        // (a stop loss under the price, read by the plugin: the sheet can be set)
        await typed("50000");
        await until("the price read", () => !button().disabled);
        expect(says()).toEqual([false, ""]);
        // (a zero is no price: nothing to set, and nothing to tell of)
        await typed("0");
        await until("the zero read", () => button().disabled);
        expect(says()).toEqual([true, ""]);
    });

    it("an order that carries a loan, and a forced cover: the loan and what cancel repays, what was sold and repaid and charged, each by the component; the notice of the cancel names the token in words by the same short name", async () => {
        let doc = await page("margin=waiting&atab=orders");
        await until("the order's loan line", () => !!doc.querySelector("tr.oloan[data-loan] [data-owed] .tok"));
        const m = await marginMarket(), names = waysToName(m), [btc, usd] = [m.base.id, m.quote.id]; // prettier-ignore
        const loan = one(doc, "tr.oloan[data-loan]"), order = loan.getAttribute("data-loan"); // prettier-ignore
        expect([toks(loan, ".loan"), toks(loan, "[data-repays]"), named(outside(doc, "tr.oloan[data-loan]"), names)]).toEqual([[usd], [usd], []]);
        await press(doc, `[data-cancel="${order}"]`);
        await until("the notice of the cancel", () => /cancelled/.test(doc.querySelector("#toast")?.textContent ?? ""));
        expect(one(doc, "#toast").textContent).toBe("Order cancelled: ≈ 2,500 USD repaid");

        doc = await page("margin=covered&atab=history");
        await until("the forced cover", () => !!doc.querySelector("tr[data-what=FORCED_COVER] + tr.hloan .tok"));
        const row = one(doc, "tr[data-what=FORCED_COVER]"), repaid = row.nextElementSibling!, charge = repaid.nextElementSibling!; // prettier-ignore
        const of = (line: Element) => [line.getAttribute("data-loan-line"), [...line.querySelectorAll(".tok")].map((e) => Number(e.getAttribute("data-tok")))];
        // (its row: the market, how much was sold; under it, each on a line of its own: what of the loan that repaid, in
        // the loan's token, and the charge, in the token that was sold)
        expect([[...row.querySelectorAll(".tok")].map((e) => Number(e.getAttribute("data-tok"))), of(repaid), of(charge)]).toEqual([[btc, usd, btc], ["Repaid", [usd]], ["Charge", [btc]]]);
        expect([named(outside(doc, row), names), named(outside(doc, repaid), names), named(outside(doc, charge), names)]).toEqual([[], [], []]);
    });

    it("the mock-up's forced cover is a line as the plugin says one: what was sold with the charge in it, what that paid back in the loan's token, the charge in the token sold; and the table writes each figure in its own token, converting none", async () => {
        const doc = await page("margin=covered&atab=history");
        await until("the forced cover", () => !!doc.querySelector("tr[data-what=FORCED_COVER] + tr.hloan .tok"));
        const m = await marginMarket(), [btc, usd] = [m.base, m.quote]; // prettier-ignore
        const line = ((await first(mock().history(null, ["FORCED_COVER"], null, 10, null))) as Entry[])[0];
        expect([line.side, line.mode, line.token, line.loan_token, line.fee_token, line.incoming, line.borrowed, line.interest]).toEqual(["SELL", "MARGIN", usd.id, usd.id, btc.id, false, 0n, null]);
        // (all that the sale brought paid the loan; the price is the cover's own; the charge is a thousandth of what left the account)
        expect([line.amount, line.repaid, line.avg, line.fee]).toEqual([line.quote, line.quote, { quote: line.quote, base: line.base }, line.base! / 1000n]);
        const row = one(doc, "tr[data-what=FORCED_COVER]"), under = [row.nextElementSibling!, row.nextElementSibling!.nextElementSibling!]; // prettier-ignore
        const cells = (r: Element) => [...r.querySelectorAll("td")].map((c) => (c.textContent ?? "").replace(/\s+/g, " ").trim());
        const { amount } = await import("./lib/num");
        expect([cells(row)[1], cells(row)[3], cells(row)[5], under.map((r) => [cells(r)[1], cells(r)[3]])]).toEqual([
            "Forced cover", `${amount(line.base!, btc.precision)} BTC`, "—",
            [["Repaid", `${amount(line.repaid!, usd.precision)} USD`], ["Charge", `${amount(line.fee!, btc.precision)} BTC`]],
        ]); // prettier-ignore
        // (and nothing more stands under it)
        expect(under[1].nextElementSibling?.className).not.toBe("hloan");
    });

    it("THE HANDLE IS WRITTEN ONCE on the page, in the strip: not by the margin form, the Positions row, a waiting order's line, nor by any of the three sheets", async () => {
        const doc = await page("margin=waiting&type=limit&amount=0.01&atab=positions");
        await until("the form and the position", () => !!doc.querySelector("#mowed [data-owed] .tok") && !!doc.querySelector(".pos .pwait .loan .tok"));
        const m = await marginMarket(), handles = [m.base.name!, m.quote.name!]; // prettier-ignore
        const counted = () => handles.map((h) => times(doc, h));
        expect([handles, [...doc.querySelectorAll("#pair .hd")].map((e) => e.textContent), counted()]).toEqual([["bridge-a.btc-main", "mybank.usd"], handles, [1, 1]]);
        for (const [opens, shown] of [["[data-close]", "#c-amount .tok"], ["[data-add]", "#mv-token .tok"], ["[data-stops]", "#st-amount .tok"]]) {
            await press(doc, opens);
            await until("the sheet of " + opens, () => !!doc.querySelector("#dlg " + shown));
            expect([opens, counted()]).toEqual([opens, [1, 1]]);
            await press(doc, "#dlg .foot .ghost");
        }
    });
});

describe("the account pane's row of tabs", () => {
    it("moves along itself until the selected tab is whole within it: at a load on a tab past the right edge, at a press of one further on, back to the first; a tab that is in view moves nothing", async () => {
        // (Nothing is laid out here: the row is given 390 across and each tab 120, one after the other, as on a narrow
        // screen, and a tab's place follows how far the row is moved.)
        const rect = (left: number, right: number) => ({ left, right, top: 0, bottom: 44, width: right - left, height: 44, x: left, y: 0, toJSON: () => ({}) }) as DOMRect;
        const laid = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
            if (this.id === "atabs") return rect(0, 390);
            const row = this.parentElement?.id === "atabs" ? this.parentElement : null;
            if (!row) return rect(0, 0);
            const i = [...row.children].indexOf(this);
            return rect(i * 120 - row.scrollLeft, (i + 1) * 120 - row.scrollLeft);
        });
        try {
            const doc = await page("margin=covered&atab=history");
            const row = () => one(doc, "#atabs") as HTMLElement;
            const pressed = () => one(doc, '#atabs [aria-pressed="true"]').getAttribute("data-atab");
            const at = (tab: string) => [...row().children].findIndex((b) => b.getAttribute("data-atab") === tab);
            await until("the History tab", () => pressed() === "history");
            // History is the fifth of six: 480 to 600 across, 210 past the edge
            expect([at("history"), row().scrollLeft]).toEqual([4, 210]);
            await press(doc, '#atabs [data-atab="pool"]');
            expect([pressed(), row().scrollLeft]).toEqual(["pool", 330]);
            await press(doc, '#atabs [data-atab="orders"]');
            expect([pressed(), row().scrollLeft]).toEqual(["orders", 0]);
            // (Positions is whole within the row as it stands)
            await press(doc, '#atabs [data-atab="positions"]');
            expect([pressed(), row().scrollLeft]).toEqual(["positions", 0]);
        } finally {
            laid.mockRestore();
        }
    });
});

describe("Max and the parts of it, over the sample", () => {
    const parts = (doc: Document) => [...doc.querySelectorAll<HTMLButtonElement>("#form .pct button")].map((b) => b.disabled);
    const typed = (doc: Document) => (one(doc, "#amount") as HTMLInputElement).value;
    it("are off where the refusal of the order as typed says that no amount passes (too little collateral for the smallest order; a small collateral whose loan would be under the least loan); no most is written anywhere", async () => {
        for (const [query, says] of [["margin=waiting&type=limit&amount=0.01", "Too little in margin for the smallest order (0.00122101 BTC)"], ["margin=small&type=market&amount=0.01", "0.002125 BTC more collateral needed"]]) {
            const doc = await page(query);
            await until("the button's reason: " + query, () => one(doc, "#go").textContent === says);
            expect([query, parts(doc), doc.querySelector("#mmax")]).toEqual([query, [true, true, true, true], null]);
            await act(async () => root?.unmount());
        }
    });
    it("with no amount typed they are on; a press that finds nothing can be had writes nothing into Amount and says the exchange's reason under the button", async () => {
        for (const [query, reason] of [["margin=waiting&type=limit", "Under the opening margin"], ["margin=small&type=market", "Borrow too small"]]) {
            const doc = await page(query);
            await until("the button's reason: " + query, () => one(doc, "#go").textContent === "Enter an amount");
            expect([query, parts(doc), doc.querySelector("#mmax")]).toEqual([query, [false, false, false, false], null]);
            await act(async () => (one(doc, '#form .pct [data-pct="100"]') as HTMLElement).click());
            await until("the reason: " + query, () => (one(doc, "#msg").textContent ?? "") !== "");
            expect([query, typed(doc), one(doc, "#msg").textContent]).toEqual([query, "", reason]);
            await act(async () => root?.unmount());
        }
    });
    it("where an amount passes a press fills it: Max the most, an amount whose order the sample takes; a half, half of it, cut", async () => {
        const doc = await page("margin=long&type=limit");
        await until("the form's price", () => (one(doc, "#price") as HTMLInputElement).value !== "");
        expect([parts(doc), doc.querySelector("#mmax")]).toEqual([[false, false, false, false], null]);
        await act(async () => (one(doc, '#form .pct [data-pct="100"]') as HTMLElement).click());
        await until("the amount", () => typed(doc) !== "");
        const most = typed(doc);
        await until("the order would go", () => one(doc, "#go").textContent === "Buy BTC");
        await act(async () => (one(doc, '#form .pct [data-pct="50"]') as HTMLElement).click());
        await until("half of it", () => typed(doc) !== most);
        const half = Number(typed(doc));
        expect([Number(most) > 0, half <= Number(most) / 2, half >= Number(most) / 2 - 1e-8]).toEqual([true, true, true]);
    });
});

describe("a trade back after the mock-up's forced cover (`?margin=covered`)", () => {
    it("a purchase at the market says Fee without the rate and the surcharge right under it, the mock-up's own figures in the quote token, in the margin form and in the spot form, and You pay is what the mock-up says the order takes; a sale says the fee with the market's rate and no surcharge", async () => {
        const { amount } = await import("./lib/num");
        const { parsePrice } = await import("./lib/price");
        const lines = (doc: Document) => {
            const said = (id: string) => doc.querySelector(id)?.textContent?.replace(/\s+/g, " ").trim() ?? null;
            return [said("#l-fee"), said("#fee"), doc.querySelector("#r-fee")?.nextElementSibling?.id === "r-surcharge" ? [said("#l-surcharge"), said("#surcharge")] : null, said("#est")];
        };
        const doc = await page("margin=covered&type=market&side=buy&amount=0.01");
        await until("the fee line", () => !!doc.querySelector("#fee .tok"));
        const m = await marginMarket(), usd = (atoms: bigint) => `${amount(atoms, m.quote.precision, m.quote.precision)} USD`; // prettier-ignore
        // (what the mock-up answers for that purchase: its worst price is not reached, so the trade is the same at any)
        const q = await first(mock().quote({ market: 1, mode: "MARGIN", side: "BUY", amount: 1_000_000n, limit: parsePrice("70000", m.base.precision, m.quote.precision, "BUY")!, kind: "STANDARD", expires: null, auto: false }, 0n));
        expect([q.surcharge > 0n, q.fee > q.surcharge, q.at_most]).toEqual([true, true, q.quote + q.fee]);
        expect(lines(doc)).toEqual(["Fee", usd(q.fee), ["of which surcharge", usd(q.surcharge)], "≈ " + usd(q.at_most)]);
        // THE SPOT FORM, the same purchase typed there
        await press(doc, "#modes button:first-child");
        await act(async () => ([...doc.querySelectorAll(".types button")].find((b) => b.textContent === "Market") as HTMLElement).click());
        const field = doc.querySelector("#amount") as HTMLInputElement;
        await act(async () => {
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "0.01");
            field.dispatchEvent(new Event("input", { bubbles: true }));
        });
        await until("the spot form's fee line", () => doc.querySelector("#form")?.getAttribute("data-mode") !== "margin" && !!doc.querySelector("#surcharge"));
        expect(lines(doc)).toEqual(["Fee", usd(q.fee), ["of which surcharge", usd(q.surcharge)], "≈ " + usd(q.at_most)]);
        await act(async () => root?.unmount());
        // A SALE there pays the fee alone
        const sale = await page("margin=covered&type=market&side=sell&amount=0.01");
        await until("the sale's fee line", () => !!sale.querySelector("#fee .tok"));
        expect([lines(sale)[0], lines(sale)[2], sale.querySelector("#r-surcharge")]).toEqual(["Fee 0.10%", null, null]);
    });
});

describe("the way into Margin, with the flags a network has (`?flags=network`: only what the live hooks switch on)", () => {
    /** The switch of the form that is drawn: each button's word, whether it is the pressed one, whether it is off. */
    const modes = (doc: Document) => [...doc.querySelectorAll("#form #modes button")].map((b) => [b.textContent, b.getAttribute("aria-pressed"), (b as HTMLButtonElement).disabled]);
    const inMargin = (doc: Document) => doc.querySelector("#form")?.getAttribute("data-mode") === "margin";
    it("where the plugin says the market's margin is open, the Spot form offers Spot / Margin (no flag of the build is asked), and each form leads to the other", async () => {
        const doc = await page("margin=long&flags=network");
        // (a network's page opens on the Spot form: its address names no form. The switch stands in it once the plugin
        // has said the market's margin is open.)
        await until("the spot form's switch", () => !!doc.querySelector("#form #modes"));
        // (a network's flags: nothing of stage 2 is on the page, and margin is)
        expect([inMargin(doc), one(doc, "#app").getAttribute("data-stage2"), (await first(mock().features)).margin, (await first(mock().margin_market(1)))?.open]).toEqual([false, "off", true, true]);
        expect(modes(doc)).toEqual([["Spot", "true", false], ["Margin", "false", false]]);
        await press(doc, "#modes button:nth-child(2)");
        await until("the margin form", () => inMargin(doc));
        expect(modes(doc)).toEqual([["Spot", "false", false], ["Margin", "true", false]]);
        await press(doc, "#modes button:first-child");
        await until("the spot form again", () => !!doc.querySelector("#form") && !inMargin(doc));
        expect(modes(doc)).toEqual([["Spot", "true", false], ["Margin", "false", false]]);
    });
    it("where the market's margin is not open (the plugin says so of that market; or of every market), no switch is offered at all", async () => {
        // (market 2 of the mock-up has no margin side; and without `margin=` no market of it has one)
        for (const [query, market] of [["margin=long&flags=network&market=2", 2], ["flags=network", 1]] as [string, number][]) {
            const doc = await page(query);
            const side = await first(mock().margin_market(market));
            // (the switch stands in the form, above its button, and is drawn with it: once the form's button stands, a
            // switch stands too if the page draws one. The absence is read from that drawing, not after a wait.)
            await until("the form", () => !!doc.querySelector("#form #go"));
            expect([query, side?.open ?? false, inMargin(doc), doc.querySelector("#modes")]).toEqual([query, false, false, null]);
            await act(async () => root?.unmount());
            root = null;
        }
    });
});

describe("Balances: the Margin column and the heading of the first figure", () => {
    /** The first figure's heading, the Margin column's (null: there is none), and whether every row has a Margin cell or none has. */
    const heads = (doc: Document) => {
        const rows = doc.querySelectorAll("#acct tr[data-token]").length, cells = doc.querySelectorAll("#acct td[data-margin]").length; // prettier-ignore
        return [doc.querySelector("#th-spot")?.textContent ?? null, doc.querySelector("#th-margin")?.textContent ?? null, cells === 0 ? "none" : cells === rows ? "every row" : `${cells} of ${rows}`];
    };
    it("the column stands only where the margin of the market shown is open, and the first figure is headed by what stands beside it: Spot beside a Margin column, Available where there is none; the sample page and a network's flags draw the same from the same facts, and the switch of lending and stops alone draws no column", async () => {
        const open = ["Spot", "MarginBTC/USD", "every row"], none = ["Available", null, "none"]; // prettier-ignore
        // (market 2 of the mock-up has no margin side; without `margin=` no market has one)
        const pages: [string, number, boolean][] = [["margin=long", 1, true], ["margin=long&flags=network", 1, true], ["margin=long&market=2", 2, false], ["margin=long&flags=network&market=2", 2, false], ["stage2=on", 1, false], ["", 1, false]];
        for (const [query, market, isOpen] of pages) {
            const doc = await page(query + "&atab=balances");
            expect((await first(mock().margin_market(market)))?.open ?? false).toBe(isOpen);
            // (the table is one drawing: its headings and its rows' cells come together. Once the first heading and the
            // rows stand, a Margin column and its cells stand too if the page draws any: where there is to be none, the
            // absence is read from that drawing, not after a wait.)
            await until("the table", () => !!doc.querySelector("#th-spot") && !!doc.querySelector("#acct tr[data-token]") && (!isOpen || !!doc.querySelector("#th-margin")));
            expect([query, ...heads(doc)]).toEqual([query, ...(isOpen ? open : none)]);
            await act(async () => root?.unmount());
            root = null;
        }
    });
});

describe("the Positions tab's count", () => {
    /** What the tab says (its word, its count if it has one), and what its pane lists. */
    const tab = (doc: Document) => ({ says: outsideCount(one(doc, '#atabs [data-atab="positions"]')), count: doc.querySelector("#n-pos")?.textContent ?? null, rows: doc.querySelectorAll("#positions .pm").length, none: doc.querySelector("#nopos")?.textContent ?? null });
    const outsideCount = (e: Element) => [...e.childNodes].filter((n) => !(n instanceof Element && n.id === "n-pos")).map((n) => n.textContent).join("").trim();
    it("is of what the pane lists: collateral held with nothing owed is no position (no count, and the pane says so), and is shown where the page shows collateral; a loan is one", async () => {
        // (1,000 USD in the margin account and nothing owed: the plugin's answer has the market, with nothing owed in it)
        let doc = await page("margin=none&atab=positions");
        await until("the pane", () => !!doc.querySelector("#nopos, #positions"));
        const held = readRows(await first(mock().positions(null)));
        expect(held.map((p) => [p.market, p.owes, p.held.quote > 0n])).toEqual([[1, null, true]]);
        expect(tab(doc)).toEqual({ says: "Positions", count: null, rows: 0, none: "No open position" });
        // (the collateral is where the page shows collateral: the margin form's head)
        expect([...doc.querySelectorAll("#mcoll .of")].map((line) => line.textContent)).toEqual(["0 BTC", "1,000 USD"]);
        await act(async () => root?.unmount());
        root = null;
        doc = await page("margin=long&atab=positions");
        await until("the pane", () => !!doc.querySelector("#positions .pm"));
        expect(tab(doc)).toEqual({ says: "Positions", count: "1", rows: 1, none: null });
    });
});

describe("two markets of the same two tokens (`?markets=twin`): the margin tables tell them apart by the fee, as the page's own tables do", () => {
    const cell = (e: Element | null | undefined) => e?.textContent?.replace(/\s+/g, " ").trim() ?? null;
    /** A market's name in a place: its words, and the fee as the piece of its own after the two names (null: no fee is written). */
    const named = (e: Element | null | undefined) => [cell(e), (e?.matches(".pair-fee") ? e : e?.querySelector(".pair-fee"))?.querySelector(":scope > .fee")?.textContent ?? null];
    /** The market as a cell names it (the pair, with its fee where it has one), apart from the tags after it. */
    const market = (row: Element) => row.querySelector("td .pair-fee") ?? row.querySelector("td .pair");
    it("the Positions row, a margin order's row, a margin stop's row, and the History's lines that only a margin account has (a forced cover, a move); with no other such market none of them writes a fee", async () => {
        for (const [twin, name, fee] of [["&markets=twin", "BTC/USD 0.10%", " 0.10%"], ["", "BTC/USD", null]] as const) {
            // THE POSITIONS ROW, and the order waiting on loan in Open orders
            let doc = await page("margin=waiting&atab=positions" + twin);
            await until("the position", () => !!doc.querySelector("#positions .pm"));
            expect([twin, named(one(doc, "#positions .pm"))]).toEqual([twin, [name, fee]]);
            await press(doc, '#atabs [data-atab="orders"]');
            const onLoan = [...doc.querySelectorAll("#acct tr[data-mark]")].filter((row) => [...row.querySelectorAll(".tag")].some((tag) => tag.textContent === "Margin"));
            expect([twin, onLoan.map((row) => named(row.querySelector(".pairname")))]).toEqual([twin, [[name, fee]]]);
            await act(async () => root?.unmount());
            // A MARGIN STOP'S ROW
            doc = await page("margin=stops&atab=orders" + twin);
            await until("the stops", () => doc.querySelectorAll("#acct tr[data-stop]").length === 2);
            expect([twin, [...doc.querySelectorAll("#acct tr[data-stop]")].map((row) => [named(market(row)), cell(row.querySelector("td .tag"))])]).toEqual([twin, [[[name, fee], "Margin"], [[name, fee], "Margin"]]]);
            await act(async () => root?.unmount());
            // THE HISTORY: a forced cover's line, and a move of collateral made now
            doc = await page("margin=covered&atab=history" + twin);
            await until("the history", () => !!doc.querySelector("#hlines tr[data-what=FORCED_COVER]"));
            await act(async () => void (await mock().to_margin(1, 2, 5_000n)));
            await until("the move's line", () => !!doc.querySelector("#hlines tr[data-what=MOVE]"));
            expect([twin, named(one(doc, "#hlines tr[data-what=FORCED_COVER]").children[2]), named(one(doc, "#hlines tr[data-what=MOVE]").children[2]), cell(one(doc, "#hlines tr[data-what=MOVE] .tag"))]).toEqual([twin, [name, fee], [name, fee], "Moved to margin"]);
            await act(async () => root?.unmount());
        }
    });
});

describe("a pool's shares in the margin screens", () => {
    it("are called by the name they have in that market (its maker's; where the maker gave none, by their pool), drawn as the two coins of the pool, and never by the wallet's word for them (an issuer and a number)", async () => {
        vi.resetModules();
        const { makeDummy } = await import("./hooks-dummy");
        const { PageContext } = await import("./view");
        const { OrderLoanRow, cancelRepays } = await import("./components/margin");
        const hooks = makeDummy({ margin: "long", frozen: true });
        (globalThis as { exMock?: unknown }).exMock = hooks;
        const markets = await first(hooks.markets(100, null));
        // (the sample market whose base token is the first market's pool's shares; and that market had its maker named neither token)
        const named4 = markets.find((m) => markets.some((of) => of.share_token === m.base.id))!, bare = { ...named4, base_name: "", quote_name: "" }; // prettier-ignore
        const shares = named4.base, word = shares.name!; // prettier-ignore
        expect([/^ex\.#\d+$/.test(word), named4.base_name]).toEqual([true, "BTCUSD"]);
        const order = { id: 77n, market: named4.id, side: "SELL", kind: "STANDARD", price: { m: 512, x: 0 }, remaining: 150_000_000n, claimable: 0n, open: true, expires: null, auto: "NONE", mode: "MARGIN", cancel_repays: 150_000_000n, claim_repays: 0n } as unknown as Order;
        const extra: OrderExtra = { id: order.id, mode: "MARGIN", earning: false, interest: 0n, notice_ends: null, after_notice: null, borrowed: 150_000_000n };
        const none = { base: 0n, quote: 0n };
        const positions: Position[] = [{
            market: named4.id, held: none, in_orders: none, claimable: none,
            owes: { token: shares.id, amount: 400_000_000n, collateral_token: named4.quote.id, collateral: 0n, rate_ppm: 0, interest_day: 0n, at: null, in_a_day: null, due_at: null, holds: true, level: 2_000_000, borrowed: 400_000_000n, cost: 0n, entry: null, as_of: 0 },
        }]; // prettier-ignore
        const shown: Record<string, { says: (string | undefined)[]; text: string; drawn: number; halves: number }> = {};
        for (const [name, m] of [["named by its maker", named4], ["not named", bare]] as [string, Market][]) {
            const ctx = { user: "alice42", markets: markets.map((x) => (x.id === m.id ? m : x)), hooks, features: { stage2: true, margin: true, order_loan: true }, unread: { balances: null, positions: null } } as unknown as Page;
            const repays = cancelRepays(order, m, positions, ctx.markets);
            document.body.innerHTML = '<div id="root"></div>';
            root = createRoot(document.getElementById("root")!);
            await act(async () =>
                root!.render(
                    <PageContext.Provider value={ctx}>
                        <table><tbody>
                            <OrderLoanRow order={order} extra={extra} market={m} repays={repays} span={7} />
                        </tbody></table>
                    </PageContext.Provider>,
                ),
            ); // prettier-ignore
            const said = (selector: string) => one(document, selector).textContent?.replace(/\s+/g, " ").trim();
            shown[name] = {
                // the order's loan, what its cancel repays (drawn, and in words)
                says: [said("tr.oloan[data-loan] [data-owed]"), said("[data-repays]"), repays?.words],
                text: document.body.textContent ?? "",
                drawn: document.querySelectorAll(`.tok[data-tok="${shares.id}"]`).length,
                halves: document.querySelectorAll(`.tok[data-tok="${shares.id}"] .coin.two`).length,
            };
            await act(async () => root!.unmount());
            root = null;
        }
        expect(shown["named by its maker"].says).toEqual(["1.5 BTCUSD", "Cancel repays ≈ 1.5 BTCUSD", "≈ 1.5 BTCUSD"]);
        expect(shown["not named"].says).toEqual(["1.5 BTC/USD Pool", "Cancel repays ≈ 1.5 BTC/USD Pool", "≈ 1.5 BTC/USD Pool"]);
        // (drawn twice, each time as the two coins of the pool, half of each)
        expect([shown["named by its maker"].drawn, shown["named by its maker"].halves, shown["not named"].drawn, shown["not named"].halves]).toEqual([2, 2, 2, 2]);
        // THE WALLET'S WORD FOR THE SHARES is written nowhere
        expect([shown["named by its maker"].text.includes(word), shown["not named"].text.includes(word), /ex\.#/.test(shown["named by its maker"].text + shown["not named"].text)]).toEqual([false, false, false]);
    });
});

describe("the transfer of a margin account opens from its entries, and by an address", () => {
    /** From where to where the open dialog goes, and the token chosen at its amount; null: no dialog. */
    const stands = (doc: Document) => {
        const grid = doc.querySelector<HTMLElement>("#dlg #mv");
        return grid ? [grid.dataset.from, grid.dataset.to, Number(doc.querySelector('#mv-token [aria-pressed="true"]')?.getAttribute("data-v"))] : null;
    };
    const shut = (doc: Document) => press(doc, "#dlg .foot .ghost");

    it("Balances: a row's Transfer opens it set by the row: the row's token, from the exchange balance into the margin account where the row has some there, and out of the account to the exchange balance where it has none", async () => {
        const doc = await page("margin=long&atab=balances");
        await until("the rows", () => doc.querySelectorAll("#acct [data-move]").length === 2);
        const m = await marginMarket(), [btc, usd] = [m.base.id, m.quote.id]; // prettier-ignore
        expect([...doc.querySelectorAll("#acct [data-move]")].map((b) => [Number(b.getAttribute("data-move")), b.textContent])).toEqual([[usd, "Transfer"], [btc, "Transfer"]]); // prettier-ignore
        await press(doc, `#acct [data-move="${usd}"]`);
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect([one(doc, "#dlg h3").textContent, stands(doc)]).toEqual(["Transfer", ["SPOT", "MARGIN", usd]]);
        await shut(doc);
        await press(doc, `#acct [data-move="${btc}"]`);
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect(stands(doc)).toEqual(["SPOT", "MARGIN", btc]);
        await shut(doc);
        // (all of the base token leaves the exchange balance: the row has it in the margin account alone, and its Transfer is out of it)
        const held = readRows(await first(mock().balances([btc])))[0].spot;
        await act(async () => void (await mock().withdraw(btc, held)));
        await until("the row with none in the exchange balance", () => one(doc, `#acct tr[data-token="${btc}"] [data-available]`).textContent === "0");
        await press(doc, `#acct [data-move="${btc}"]`);
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect(stands(doc)).toEqual(["MARGIN", "SPOT", btc]);
    });

    it("the address opens the same dialog as an entry sets it: into the account or out of it, the place, the token", async () => {
        let doc = await page("margin=none&sheet=transfer");
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        const m = await marginMarket(), [btc, usd] = [m.base.id, m.quote.id]; // prettier-ignore
        expect([one(doc, "#dlg h3").textContent, stands(doc)]).toEqual(["Transfer", ["SPOT", "MARGIN", usd]]);
        doc = await page("margin=long&sheet=transfer&dir=out");
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect(stands(doc)).toEqual(["MARGIN", "SPOT", btc]);
        doc = await page(`margin=long&sheet=transfer&place=wallet&token=${btc}`);
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect(stands(doc)).toEqual(["WALLET", "MARGIN", btc]);
        doc = await page(`margin=long&sheet=transfer&dir=out&place=wallet&token=${usd}`);
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect(stands(doc)).toEqual(["MARGIN", "WALLET", usd]);
        // (no such word in the address: no dialog)
        doc = await page("margin=long");
        await until("the form", () => !!doc.querySelector("#mmove"));
        expect(stands(doc)).toBeNull();
    });

    it("Transfer in the order-type row opens the dialog over the form, which is as it was when the dialog closes; signed out it is not drawn", async () => {
        const kinds = (doc: Document) => [...doc.querySelectorAll("#form .types button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : ""));
        let doc = await page("margin=long&type=market&amount=0.05");
        await until("the form", () => !!doc.querySelector("#mmove"));
        const before = [kinds(doc), (one(doc, "#amount") as HTMLInputElement).value];
        expect(before).toEqual([["Limit", "Market*", "Stop", "Transfer"], "0.05"]);
        await press(doc, "#mmove");
        await until("the dialog", () => !!doc.querySelector("#dlg #mv"));
        expect([one(doc, "#dlg h3").textContent, one(doc, "#mv").getAttribute("data-to")]).toEqual(["Transfer", "MARGIN"]);
        await press(doc, "#dlg .foot .ghost");
        await until("the dialog gone", () => !doc.querySelector("#dlg"));
        expect([kinds(doc), (one(doc, "#amount") as HTMLInputElement).value]).toEqual(before);
        // (signed out there is no account to transfer to: the kinds of order alone)
        doc = await page("margin=long&show=signedout");
        await until("the form", () => doc.querySelectorAll("#form .types button").length > 0);
        expect([kinds(doc).map((k) => k.replace("*", "")), doc.querySelector("#mmove")]).toEqual([["Limit", "Market", "Stop"], null]);
    });
});

// THE THIRTEEN FIELDS A FIGURE IS TYPED IN ARE THE ONE COMPONENT (components/figure.tsx): each writes its thousands
// commas itself as its number is typed, in the two forms and in every sheet. A field of a time is not one of them.
describe("Deposit and Withdraw where the market's margin is open: the same Transfer dialog, the wallet plain and the other place Spot or that market's margin account", () => {
    /** From where to where the open dialog goes and what stands in its two rows (a choice: its buttons, the pressed one starred); null: no dialog. */
    const moves = (doc: Document) => {
        const grid = doc.querySelector<HTMLElement>("#dlg #mv");
        const row = (r: string) => (doc.querySelector(r + " #mv-place") ? [...doc.querySelectorAll(r + " button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")).join(" | ") : doc.querySelector(r)?.textContent);
        return grid ? [grid.dataset.from, grid.dataset.to, row("#mv-from"), row("#mv-to")] : null;
    };
    /** The token at the amount: chosen there from the market's two (its number), or the amount's plain unit (its words). */
    const tokenAt = (doc: Document) => (doc.querySelector("#mv-token") ? Number(doc.querySelector('#mv-token [aria-pressed="true"]')?.getAttribute("data-v")) : doc.querySelector("#mv-unit")?.textContent);
    const type = (doc: Document, text: string) => act(async () => { const field = one(doc, "#mv-amt") as HTMLInputElement; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text); field.dispatchEvent(new Event("input", { bubbles: true })); }); // prettier-ignore
    const swap = (doc: Document) => one(doc, "#mv-swap") as HTMLButtonElement;
    const ok = (doc: Document) => one(doc, "#dlg #ok") as HTMLButtonElement;
    const shut = (doc: Document) => press(doc, "#dlg .foot .ghost");
    const opened = async (query: string) => {
        const doc = await page(query);
        await until("the rows", () => !!doc.querySelector('#acct tr[data-token] [data-fund="deposit"]'));
        const m = await marginMarket();
        return { doc, btc: m.base.id, usd: m.quote.id };
    };

    it("Deposit on a row of one of the market's two tokens: from the wallet, to Spot or to the margin account; with the account chosen the token is chosen at the amount from the market's two, the account's lines stand, and it goes as a deposit into the account", async () => {
        const { doc, btc, usd } = await opened("margin=long&atab=balances"), deposit = vi.spyOn(mock(), "deposit"); // prettier-ignore
        const called = one(doc, `#acct tr[data-token="${usd}"] td.tk .held .nm`).textContent;
        await press(doc, `#acct tr[data-token="${usd}"] [data-fund="deposit"]`);
        expect([one(doc, "#dlg h3").textContent, moves(doc), tokenAt(doc), doc.querySelector("#dlg .sum")]).toEqual(["Transfer", ["WALLET", "SPOT", "Wallet", "Spot* | Margin BTC/USD"], called, null]);
        await press(doc, '#mv-place [data-v="MARGIN"]');
        expect([moves(doc), tokenAt(doc), !!doc.querySelector("#dlg .sum")]).toEqual([["WALLET", "MARGIN", "Wallet", "Spot | Margin BTC/USD*"], usd, true]);
        // (the other of the market's two, chosen at the amount; and back to Spot it is the amount's unit)
        await press(doc, `#mv-token [data-v="${btc}"]`);
        expect(tokenAt(doc)).toBe(btc);
        await press(doc, '#mv-place [data-v="SPOT"]');
        expect([moves(doc)?.slice(0, 2), tokenAt(doc)]).toEqual([["WALLET", "SPOT"], one(doc, `#acct tr[data-token="${btc}"] td.tk .held .nm`).textContent]);
        await press(doc, '#mv-place [data-v="MARGIN"]');
        await press(doc, `#mv-token [data-v="${usd}"]`);
        await type(doc, "100");
        await until("the button", () => !ok(doc).disabled);
        await press(doc, "#dlg #ok");
        await until("the dialog gone", () => !doc.querySelector("#dlg"));
        expect(deposit.mock.calls).toEqual([[usd, 1_000_000n, "MARGIN", 1, false]]);
    });

    it("Deposit on a row of a token that is none of the market's two: to Spot alone, a plain value, and nothing is chosen at the amount", async () => {
        const { doc, btc, usd } = await opened("margin=long&atab=balances");
        const other = [...doc.querySelectorAll("#acct tr[data-token]")].map((r) => Number(r.getAttribute("data-token"))).find((t) => t !== btc && t !== usd)!;
        await press(doc, `#acct tr[data-token="${other}"] [data-fund="deposit"]`);
        expect([moves(doc), doc.querySelector("#mv-place"), doc.querySelector("#mv-token"), tokenAt(doc)]).toEqual([["WALLET", "SPOT", "Wallet", "Spot"], null, null, one(doc, `#acct tr[data-token="${other}"] td.tk .held .nm`).textContent]);
    });

    it("Withdraw on a row with none at Spot and some in the margin account: out of the account to the wallet, and it goes as the account's withdrawal; with some at Spot, from Spot", async () => {
        const { doc, btc } = await opened("margin=long&atab=balances"), out = vi.spyOn(mock(), "withdraw_margin"); // prettier-ignore
        await press(doc, `#acct tr[data-token="${btc}"] [data-fund="withdraw"]`);
        expect(moves(doc)).toEqual(["SPOT", "WALLET", "Spot* | Margin BTC/USD", "Wallet"]);
        await shut(doc);
        const held = readRows(await first(mock().balances([btc])))[0].spot;
        await act(async () => void (await mock().withdraw(btc, held)));
        await until("the row with none in the exchange balance", () => one(doc, `#acct tr[data-token="${btc}"] [data-available]`).textContent === "0");
        await press(doc, `#acct tr[data-token="${btc}"] [data-fund="withdraw"]`);
        expect([moves(doc), tokenAt(doc)]).toEqual([["MARGIN", "WALLET", "Spot | Margin BTC/USD*", "Wallet"], btc]);
        await type(doc, "0.01");
        await until("the button", () => !ok(doc).disabled);
        await press(doc, "#dlg #ok");
        await until("the dialog gone", () => !doc.querySelector("#dlg"));
        expect(out.mock.calls).toEqual([[1, btc, 1_000_000n]]);
    });

    it("the press between From and To is never off: turned round out of a margin account that holds nothing, Available says 0, Max is off, and the button is off with \"Nothing in Margin\" in its line; where the account holds some it turns the two round and the line says nothing", async () => {
        /** What the dialog says of its From place: the figure, whether Max can be pressed, the button off, and the line. */
        const stands = (doc: Document) => [doc.querySelector("#mv-avail")?.textContent, !(one(doc, "#mv-max") as HTMLButtonElement).disabled, ok(doc).disabled, one(doc, "#dlg #dmsg").textContent];
        let { doc, usd } = await opened("margin=empty&atab=balances");
        const out = vi.spyOn(mock(), "withdraw_margin");
        await press(doc, `#acct tr[data-token="${usd}"] [data-fund="deposit"]`);
        await press(doc, '#mv-place [data-v="MARGIN"]');
        await until("the account's answer", () => !!doc.querySelector("#mv-avail"));
        expect([moves(doc)?.slice(0, 2), swap(doc).disabled, swap(doc).title, one(doc, "#dlg #dmsg").textContent]).toEqual([["WALLET", "MARGIN"], false, "Swap From and To", ""]);
        await press(doc, "#mv-swap");
        await until("the account's answer", () => doc.querySelector("#mv-avail")?.textContent === "0");
        expect([moves(doc), stands(doc), swap(doc).disabled]).toEqual([["MARGIN", "WALLET", "Spot | Margin BTC/USD*", "Wallet"], ["0", false, true, "Nothing in Margin"], false]);
        await type(doc, "5");
        await press(doc, "#dlg #ok");
        expect([one(doc, "#dlg #dmsg").textContent, out.mock.calls.length, !!doc.querySelector("#dlg")]).toEqual(["Nothing in Margin", 0, true]);
        // (the same dialog opened from the margin form's own entry, and turned round)
        doc = await page("margin=empty&sheet=transfer");
        await until("the dialog", () => !!doc.querySelector("#dlg #mv-avail"));
        expect([swap(doc).disabled, one(doc, "#dlg #dmsg").textContent]).toEqual([false, ""]);
        await press(doc, "#mv-swap");
        await until("the account's answer", () => doc.querySelector("#mv-avail")?.textContent === "0");
        expect([one(doc, "#mv").getAttribute("data-from"), stands(doc)]).toEqual(["MARGIN", ["0", false, true, "Nothing in Margin"]]);
        ({ doc, usd } = await opened("margin=long&atab=balances"));
        await press(doc, `#acct tr[data-token="${usd}"] [data-fund="deposit"]`);
        await press(doc, '#mv-place [data-v="MARGIN"]');
        expect([swap(doc).disabled, swap(doc).title]).toEqual([false, "Swap From and To"]);
        await press(doc, "#mv-swap");
        await until("the account's answer", () => !!doc.querySelector("#mv-avail"));
        expect([moves(doc), one(doc, "#dlg #dmsg").textContent]).toEqual([["MARGIN", "WALLET", "Spot | Margin BTC/USD*", "Wallet"], ""]);
    });
});

describe("every field a figure is typed in writes its thousands commas", () => {
    const key = async (doc: Document, selector: string, text: string) => {
        const field = one(doc, selector) as HTMLInputElement;
        await act(async () => {
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
            field.dispatchEvent(new Event("input", { bubbles: true }));
        });
        return field.value;
    };
    const there = (doc: Document, selector: string) => until(selector, () => !!doc.querySelector(selector));

    it("the spot form: price, amount, total, and a market order's worst price", async () => {
        let doc = await page("");
        expect([await key(doc, "#price", "1234567"), await key(doc, "#amount", "1234567"), await key(doc, "#total", "1234567")]).toEqual(["1,234,567", "1,234,567", "1,234,567"]);
        doc = await page("");
        // (a market order: its worst price is in the Advanced fold)
        await press(doc, "#form .types button:nth-child(2)");
        await press(doc, "#adv");
        await there(doc, "#worst");
        // (a worst price within what one order reaches: one past it is set back to that, the form's own rule)
        expect(await key(doc, "#worst", "65000.5")).toBe("65,000.5");
    });

    it("the margin form: price, amount, total, a market order's worst price and a stop's", async () => {
        let doc = await page("margin=long&type=limit");
        expect([await key(doc, "#price", "1234567"), await key(doc, "#amount", "1234567"), await key(doc, "#total", "1234567")]).toEqual(["1,234,567", "1,234,567", "1,234,567"]);
        doc = await page("margin=long&type=market");
        await press(doc, "#adv");
        await there(doc, "#worst");
        expect(await key(doc, "#worst", "1234567")).toBe("1,234,567");
        doc = await page("margin=long&type=stop");
        await there(doc, "#worst");
        expect(await key(doc, "#worst", "1234567")).toBe("1,234,567");
    });

    it("the sheets: a transfer's amount, the two prices of Stop / take profit, a deposit's amount, a new market's two amounts; and a time's field is left as it is", async () => {
        let doc = await page("margin=long&sheet=transfer");
        await there(doc, "#dlg #mv-amt");
        expect(await key(doc, "#mv-amt", "1234567")).toBe("1,234,567");
        doc = await page("margin=long&atab=positions");
        await there(doc, ".pos [data-stops]");
        await press(doc, ".pos [data-stops]");
        await there(doc, "#st-tp");
        expect([await key(doc, "#st-sl", "1234567"), await key(doc, "#st-tp", "1234567")]).toEqual(["1,234,567", "1,234,567"]);
        doc = await page("atab=balances");
        await there(doc, '#acct tr[data-token="2"] [data-fund="deposit"]');
        await press(doc, '#acct tr[data-token="2"] [data-fund="deposit"]');
        // (a deposit: the same dialog, from the wallet to Spot)
        await there(doc, '#mv[data-from="WALLET"][data-to="SPOT"] #mv-amt');
        expect(await key(doc, "#mv-amt", "1234567")).toBe("1,234,567");
        doc = await page("sheet=new");
        await there(doc, "#m-b");
        expect([await key(doc, "#m-b", "1234567"), await key(doc, "#m-q", "7654321")]).toEqual(["1,234,567", "7,654,321"]);
        // (the time an order ends at: digits with the page's own marks between them, and no comma)
        doc = await page("margin=long&type=limit");
        await press(doc, "#adv");
        await act(async () => { const choice = one(doc, "#expires") as HTMLSelectElement; choice.value = "custom"; choice.dispatchEvent(new Event("change", { bubbles: true })); }); // prettier-ignore
        await there(doc, "#expat");
        expect(await key(doc, "#expat", "202612251230")).toBe("2026-12-25 12:30");
    });
});

describe("the History's lines of a loan paid back and of a payout (`?margin=`): each a line of its own, in the terminal's words", () => {
    const cells = (r: Element) => [...r.querySelectorAll("td")].map((c) => (c.textContent ?? "").replace(/\s+/g, " ").trim());
    /** The History's lines as they read, from the newest: of each row its kind (a line under another: "under"), its words and its amount. */
    const table = (doc: Document) => [...doc.querySelectorAll("#hlines tbody tr")].map((r) => [r.getAttribute("data-what") ?? "under", cells(r)[1], cells(r)[3]]);
    /** The page on History in a state of the margin account, and its lines before anything is pressed. */
    const history = async (state: string) => {
        const doc = await page(`margin=${state}&atab=history`);
        await until("the history", () => !!doc.querySelector("#hlines tbody tr"));
        return { doc, had: table(doc) };
    };

    it("by a move into margin: Repaid, with what was paid back in the loan's token, ABOVE the move's own line, which has nothing under it", async () => {
        const { amount } = await import("./lib/num");
        const { doc, had } = await history("long"), usd = (await marginMarket()).quote; // prettier-ignore
        await act(async () => void (await mock().to_margin(1, usd.id, 1_000_000n)));
        await until("the move's lines", () => table(doc).length > had.length);
        expect(table(doc)).toEqual([["REPAY", "Repaid", `${amount(1_000_000n, usd.precision)} USD`], ["MOVE", "Moved to margin", `${amount(1_000_000n, usd.precision)} USD`], ...had]);
    });

    it("by an order of the margin account cancelled: Repaid from order, with that order's number and what was paid back; what the order gave back is no payout, and no line says one", async () => {
        const { amount } = await import("./lib/num");
        const { doc, had } = await history("waiting"), usd = (await marginMarket()).quote; // prettier-ignore
        await act(async () => void (await mock().cancel(9120n)));
        await until("the cancel's line", () => table(doc).length > had.length);
        expect(table(doc)).toEqual([["REPAY", "Repaid from order #9120", `${amount(25_000_000n, usd.precision)} USD`], ...had]);
    });

    it("by the orders Cancel all cancelled: ONE line, Repaid from cancelled orders, which names no order, above Order paid out for the one order that had proceeds; the payout has nothing under it", async () => {
        const { amount } = await import("./lib/num");
        const { prices } = await import("./view");
        const { doc, had } = await history("waiting"), m = await marginMarket(); // prettier-ignore
        const due = (await first(mock().orders(1))).find((o) => o.id === 9102n)!.claimable;
        await act(async () => void (await mock().cancel_all(1)));
        await until("the cancel's lines", () => table(doc).length > had.length);
        expect(table(doc)).toEqual([["REPAY", "Repaid from cancelled orders", `${amount(25_000_000n, m.quote.precision)} USD`], ["PAYOUT", `Order paid out #9102`, `${prices(m).base(due)} BTC`], ...had]);
        expect([due > 0n, one(doc, "#hlines tr[data-what=REPAY]").querySelector("[data-order]")]).toEqual([true, null]);
    });

    it("an order's payout that paid the loan back, as the plugin says it, is TWO lines: Order paid out with what it paid and nothing under it; and above it Repaid from order, with what was paid back in the loan's token and, under that, the interest in it. Repaid is said once", async () => {
        const { amount } = await import("./lib/num");
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&margin=long&atab=history");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        const m = (await first(hooks.markets(100, null))).find((x) => x.id === 1)!, [btc, usd] = [m.base, m.quote]; // prettier-ignore
        const line = (seq: bigint, what: Entry["what"], more: Partial<Entry>): Entry => ({
            seq, time: hooks.now(), what, market: 1, side: null, order: 7n, token: usd.id, amount: 0n, incoming: true, base: null, quote: null, fee: null, fee_token: null, avg: null, memo: "", final: true,
            mode: "MARGIN", borrowed: null, repaid: null, interest: null, loan_token: null, to: null, ...more,
        }); // prettier-ignore
        // (A sale of the margin account collected: 500 USD paid into the account, 300 USD of the loan paid back by them,
        // 1.23 of that interest. And a purchase's payout, in the base token, that paid nothing back: the one line.)
        const lines = [
            line(3n, "REPAY", { amount: 3_000_000n, incoming: false, borrowed: 0n, repaid: 3_000_000n, interest: 12_300n, loan_token: usd.id }),
            line(2n, "PAYOUT", { amount: 5_000_000n, quote: 5_000_000n }),
            line(1n, "PAYOUT", { order: 8n, token: btc.id, amount: 40_000n, base: 40_000n }),
        ];
        hooks.history = () => (handler) => (handler(lines), () => undefined);
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        await until("the lines", () => !!document.querySelector("#hlines tr[data-what=REPAY]"));
        expect(table(document)).toEqual([
            ["REPAY", "Repaid from order #7", `${amount(3_000_000n, usd.precision)} USD`],
            ["under", "of which interest", `${amount(12_300n, usd.precision)} USD`],
            ["PAYOUT", "Order paid out #7", `${amount(5_000_000n, usd.precision)} USD`],
            ["PAYOUT", "Order paid out #8", `${amount(40_000n, btc.precision)} BTC`],
        ]);
    });
});

/** The page in a window of that size (the size is put back after): the unit tests' DOM answers media queries by it. */
const sized = async <T,>(width: number, height: number, walk: () => Promise<T>): Promise<T> => {
    const happy = (window as unknown as { happyDOM: { setViewport(size: { width: number; height: number }): void } }).happyDOM;
    await act(async () => happy.setViewport({ width, height }));
    try {
        return await walk();
    } finally {
        await act(async () => happy.setViewport({ width: 1024, height: 768 }));
    }
};

describe("the price's label: over its box in a wide window, inside the box at the left on a phone", () => {
    /** The price's field: what the field holds, what its box holds, and how often the label is on the page. */
    const field = (doc: Document) => ({
        field: [...one(doc, "#f-price").children].map((e) => e.id || e.className),
        box: [...one(doc, "#f-price .inp").children].map((e) => e.id || e.tagName.toLowerCase()),
        labels: doc.querySelectorAll("#l-price").length,
        says: one(doc, "#l-price").textContent,
        // (the amount and the total: each label a child of its field, over its box)
        over: ["#f-amount", "#f-total"].map((f) => [one(doc, f).firstElementChild?.tagName.toLowerCase(), one(doc, f).lastElementChild?.className]),
    });
    for (const [form, query] of [["the spot form", ""], ["the margin form", "margin=long&type=limit"]]) {
        it(`${form}, a wide window: the label is the field's first piece, over the box, and the box holds the figure and its token`, async () => {
            const doc = await page(query);
            expect(field(doc)).toEqual({ field: ["l-price", "inp"], box: ["price", "em"], labels: 1, says: "Price", over: [["span", "inp"], ["span", "inp"]] });
        });
        it(`${form}, on a phone, at both heights: the label is the box's first piece, the figure after it and the token last, and the field has no line over its box; the amount and the total keep their labels over their boxes`, async () => {
            for (const [width, height] of [[390, 844], [402, 670]]) {
                await sized(width, height, async () => {
                    const doc = await page(query);
                    expect([width, height, field(doc)]).toEqual([width, height, { field: ["inp"], box: ["l-price", "price", "em"], labels: 1, says: "Price", over: [["span", "inp"], ["span", "inp"]] }]);
                    // (it is the field's own label still: inside the label element that holds the field)
                    expect(one(doc, "#l-price").closest("label")?.contains(one(doc, "#price"))).toBe(true);
                    await act(async () => root?.unmount());
                });
            }
        });
    }
});

describe("the margin form's head in a short phone window", () => {
    /** The head: whether it folds, its pieces in the order they stand (hidden ones marked), and what its press says of itself. */
    const head = (doc: Document) => {
        const el = one(doc, "#mhead"), press = el.querySelector("#mfold");
        return {
            fold: el.getAttribute("data-fold"),
            pieces: [...el.children].map((e) => (e.id || (e.querySelector("#mlevel, #mliqnow")?.id ?? e.firstElementChild?.textContent ?? "")) + ((e as HTMLElement).hidden ? " (hidden)" : "")),
            press: press && { tag: press.tagName.toLowerCase(), open: press.getAttribute("aria-expanded"), opens: press.getAttribute("aria-controls"), says: press.getAttribute("aria-label") },
        };
    };
    const there = (doc: Document) => until("the loan's level in the head", () => !!doc.querySelector("#mhead #mlevel") && !!doc.querySelector("#mhead #mowed"));

    it("opens closed, to its line of the margin level and the liq. price: what is borrowed and the balance are there and hidden, after that line and its press; the press says it is closed and names the two it opens", async () => {
        await sized(402, 670, async () => {
            const doc = await page("margin=long&type=limit");
            await there(doc);
            expect(head(doc)).toEqual({ fold: "closed", pieces: ["mlevel", "mliqnow", "mfold", "mloan (hidden)", "mcoll (hidden)"], press: { tag: "button", open: "false", opens: "mloan mcoll", says: "Borrowed and collateral" } });
            // (the two it names are on the page, each once)
            expect(["mloan", "mcoll"].map((id) => doc.querySelectorAll("#" + id).length)).toEqual([1, 1]);
        });
    });

    it("a press opens what is borrowed, with its rate, and the balance's two lines, in place under that line; the press says it is open and is the same press, the focus still on it; pressed again it closes them", async () => {
        await sized(402, 670, async () => {
            const doc = await page("margin=long&type=limit");
            await there(doc);
            const press = one(doc, "#mfold") as HTMLElement;
            press.focus();
            await act(async () => press.click());
            expect(head(doc)).toEqual({ fold: "open", pieces: ["mlevel", "mliqnow", "mfold", "mloan", "mcoll"], press: { tag: "button", open: "true", opens: "mloan mcoll", says: "Borrowed and collateral" } });
            expect([one(doc, "#mfold") === press, doc.activeElement === press]).toEqual([true, true]);
            expect([one(doc, "#mloan").textContent?.replace(/\s+/g, " "), [...doc.querySelectorAll("#mcoll .of")].map((line) => line.textContent)]).toEqual(["Borrowed4,000 USD @ 2.17% APR", ["0.1 BTC", "0 USD"]]);
            await act(async () => press.click());
            expect([head(doc).fold, head(doc).press?.open, head(doc).pieces.slice(3), one(doc, "#mfold") === press, doc.activeElement === press]).toEqual(["closed", "false", ["mloan (hidden)", "mcoll (hidden)"], true, true]);
        });
    });

    it("what was opened is kept nowhere: the page loaded again opens closed", async () => {
        await sized(402, 670, async () => {
            let doc = await page("margin=long&type=limit");
            await there(doc);
            await press(doc, "#mfold");
            expect(head(doc).fold).toBe("open");
            await act(async () => root?.unmount());
            doc = await page("margin=long&type=limit");
            await there(doc);
            expect([head(doc).fold, head(doc).press?.open]).toEqual(["closed", "false"]);
        });
    });

    it("the margin level's row keeps its own press on the closed head: it opens its guide and leaves the head closed", async () => {
        await sized(402, 670, async () => {
            const doc = await page("margin=long&type=limit");
            await there(doc);
            await press(doc, "#mhead .lvrow");
            expect([!!doc.querySelector("#lguide"), head(doc).fold, head(doc).press?.open]).toEqual([true, "closed", "false"]);
        });
    });

    /** What of the head, itself or a piece of it, can be pressed, takes the focus, or says of itself that it opens something. */
    const pressable = (doc: Document) => [one(doc, "#mhead"), ...one(doc, "#mhead").querySelectorAll("*")].filter((e) => e.matches("button, a, input, [tabindex], [role], [aria-expanded], [aria-controls]")).map((e) => e.id || e.tagName.toLowerCase());
    /** The balance in the head: its lines, each the pieces it holds as they are said. */
    const balance = (doc: Document) => [...one(doc, "#mhead > #mcoll").children].map((line) => [...line.children].map((piece) => piece.textContent?.replace(/\s+/g, " ").trim() ?? ""));
    /** An amount typed into the order form, as a person types one. */
    const typeAmount = (doc: Document, text: string) => act(async () => { const field = one(doc, "#amount") as HTMLInputElement; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text); field.dispatchEvent(new Event("input", { bubbles: true })); }); // prettier-ignore
    /** The order as typed, sent by the form's own button once the form offers it. */
    const send = async (doc: Document) => {
        const go = () => one(doc, "#go") as HTMLButtonElement;
        await until("the order's button", () => !go().disabled).catch((e: Error) => Promise.reject(new Error(`${e.message}: it says "${go().textContent}" (${go().title})`)));
        await press(doc, "#go");
    };
    const ALONE = { fold: null, pieces: ["mcoll"], press: null };

    it("with nothing owed the head is the balance and nothing else: the balance's name and what the account holds; no press, no chevron, nothing that takes the focus, no line that would say a dash; and a press on it changes nothing", async () => {
        await sized(402, 670, async () => {
            const doc = await page("margin=none");
            await until("the balance", () => !!doc.querySelector("#mhead #mcoll .of:not(.dim)"));
            expect([head(doc), one(doc, "#mhead").getAttribute("data-only"), pressable(doc), balance(doc)]).toEqual([ALONE, "balance", [], [["Margin balance", "1,000 USD"]]]);
            const before = one(doc, "#form").innerHTML;
            for (const at of ["#mhead", "#l-mcoll", "#mcoll"]) {
                await press(doc, at);
                expect([at, one(doc, "#form").innerHTML === before, head(doc)]).toEqual([at, true, ALONE]);
            }
        });
    });

    it("that balance is of the tokens the account holds and no other, the base token first; an account that holds nothing says 0 of both, dim; one that is not known says one dash and names no token", async () => {
        await sized(402, 670, async () => {
            let doc = await page("margin=none");
            await until("the balance", () => !!doc.querySelector("#mhead #mcoll .of:not(.dim)"));
            await act(async () => void (await mock().deposit(3, 5_000_000n, "MARGIN", 1, false)));
            await until("the second token", () => doc.querySelectorAll("#mhead #mcoll .of").length === 2);
            expect([balance(doc), toks(doc, "#mcoll"), doc.querySelectorAll("#mcoll .dim").length, head(doc)]).toEqual([[["Margin balance", "0.05 BTC"], ["", "1,000 USD"]], [3, 2], 0, ALONE]);
            await act(async () => root?.unmount());
            doc = await page("margin=empty");
            await until("the empty account", () => doc.querySelectorAll("#mhead #mcoll .of.dim").length === 2);
            expect([balance(doc), doc.querySelectorAll("#mcoll .of:not(.dim)").length, head(doc)]).toEqual([[["Margin balance", "0 BTC"], ["", "0 USD"]], 0, ALONE]);
            await act(async () => root?.unmount());
            doc = await page("margin=none&show=signedout");
            await until("the head", () => !!doc.querySelector("#mhead #mcoll"));
            expect([balance(doc), doc.querySelectorAll("#mhead .tok").length, one(doc, "#mcoll > div > :last-child").className, head(doc)]).toEqual([[["Margin balance", "—"]], 0, "dim", ALONE]);
        });
    });

    it("a loan opened by an order: the head is the line of the margin level and the liq. price again, closed, with its press, and the balance is under it; the loan paid back by an order: the balance alone again, no press; and a loan opened after the head had been open finds it closed", async () => {
        await sized(402, 670, async () => {
            const doc = await page("margin=none&type=market&side=buy&amount=0.02");
            await until("the balance", () => !!doc.querySelector("#mhead #mcoll .of:not(.dim)"));
            expect([head(doc), pressable(doc)]).toEqual([ALONE, []]);
            // (a purchase of more than the account's 1,000 USD pays for: the rest is borrowed)
            await send(doc);
            await there(doc);
            const CLOSED = { fold: "closed", pieces: ["mlevel", "mliqnow", "mfold", "mloan (hidden)", "mcoll (hidden)"], press: { tag: "button", open: "false", opens: "mloan mcoll", says: "Borrowed and collateral" } };
            expect([head(doc), one(doc, "#mhead").getAttribute("data-only"), one(doc, "#l-mcoll").textContent, toks(doc, "#mowed")]).toEqual([CLOSED, null, "Collateral", [2]]);
            // (opened by its press; then half of what was bought is sold again, which pays the loan back and leaves some of both tokens)
            await press(doc, "#mfold");
            expect(head(doc).fold).toBe("open");
            await press(doc, "#form .sides .s");
            await typeAmount(doc, "0.01");
            await send(doc);
            await until("the loan paid back", () => !doc.querySelector("#mhead #mowed") && !!doc.querySelector("#mhead[data-only]"));
            expect([head(doc), pressable(doc), balance(doc).map((line) => line[0]), toks(doc, "#mcoll")]).toEqual([ALONE, [], ["Margin balance", ""], [3, 2]]);
            // (the same purchase again: the head that was open when the loan was paid back is closed now)
            await press(doc, "#form .sides .b");
            await typeAmount(doc, "0.02");
            await send(doc);
            await there(doc);
            expect(head(doc)).toEqual(CLOSED);
        });
    });

    it("in a phone window that is not short, and in a wide one, a head with nothing owed is as it was: its four names, a dash where there is nothing to say, both tokens of the market with a 0 for the one not held; no press", async () => {
        for (const [width, height] of [[390, 844], [402, 730], [1024, 768]]) {
            await sized(width, height, async () => {
                const doc = await page("margin=none");
                await until("the balance", () => !!doc.querySelector("#mhead #mcoll .of:not(.dim)"));
                expect([width, height, head(doc), one(doc, "#mhead").getAttribute("data-only"), balance(doc), one(doc, "#mloan").textContent]).toEqual([width, height, { fold: null, pieces: ["mloan", "mcoll", "Margin level", "Liq. price"], press: null }, null, [["Margin balance", "0 BTC"], ["", "1,000 USD"]], "Borrowed—"]);
                await act(async () => root?.unmount());
            });
        }
    });

    it("in a phone window that is not short (390x844), in the lowest that is not (730 high), and in a wide one, the head stands open as it did: no press, its lines in their order, none hidden; one pixel lower (729) it folds", async () => {
        for (const [width, height] of [[390, 844], [402, 730], [1024, 768], [1280, 600]]) {
            await sized(width, height, async () => {
                const doc = await page("margin=long&type=limit");
                await there(doc);
                expect([width, height, head(doc)]).toEqual([width, height, { fold: null, pieces: ["mloan", "mcoll", "mlevel", "mliqnow"], press: null }]);
                await act(async () => root?.unmount());
            });
        }
        await sized(402, 729, async () => {
            const doc = await page("margin=long&type=limit");
            await there(doc);
            expect(head(doc).fold).toBe("closed");
        });
    });
});

describe("how the balance stands in a head that is the balance alone: the rule of widths", () => {
    // (a line of 241 px, as a window 320 wide has; the balance's name with its gap 102.5; 12 px between two amounts)
    const ROOM = 241, NAME = 102.5, GAP = 12;
    const rule = async () => (await import("./components/margin")).balanceLines;

    it("one amount: on the name's line wherever that line holds the two, to the pixel; where it does not, under the name, and the name is not asked to give way", async () => {
        const lines = await rule(), stands = (...amounts: number[]) => lines(ROOM, NAME, amounts, GAP);
        expect([stands(89.3), stands(ROOM - NAME), stands(ROOM - NAME + 0.1), stands(143.8), stands(11.3)]).toEqual(["one", "one", "over", "over", "one"]);
    });

    it("two amounts: one line wherever one line holds the name, the two and the gap between them, to the pixel; else the second under the first, where the first stands beside the name", async () => {
        const lines = await rule(), stands = (...amounts: number[]) => lines(ROOM, NAME, amounts, GAP);
        const first = 57.6, fits = ROOM - NAME - GAP - first;
        expect([stands(first, 59.3), stands(first, fits), stands(first, fits + 0.1), stands(first, fits + GAP), stands(ROOM - NAME, 200)]).toEqual(["one", "one", "under", "under", "under"]);
    });

    it("two amounts, the first too wide to stand beside the name: the name on the first line and the two side by side under it, wherever a line holds the two and their gap, to the pixel; only where it does not is the second under the first, and the name gives way", async () => {
        const lines = await rule(), stands = (...amounts: number[]) => lines(ROOM, NAME, amounts, GAP);
        const first = ROOM - NAME + 0.1, fits = ROOM - GAP - first;
        expect([stands(first, 59.3), stands(first, fits), stands(first, fits + 0.1), stands(170.1, 225)]).toEqual(["over", "over", "under", "under"]);
    });

    it("the room decides, not the amounts: what is two lines in a narrow window is one line in a wider one", async () => {
        const lines = await rule();
        expect([320, 360, 390, 402].map((window) => lines(window - 79, NAME, [79.4, 89.3], GAP))).toEqual(["under", "under", "one", "one"]);
        expect([320, 360].map((window) => lines(window - 79, NAME, [143.8], GAP))).toEqual(["over", "one"]);
    });
});
