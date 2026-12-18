// @vitest-environment happy-dom
// STAGE 2 on the page, over the dummy hooks: a view is drawn where its part is open in the market shown, and not
// otherwise; what it sends is the contract's intent; a refusal is said. (The walk, e2e/ex-mock.mjs, presses the
// real thing in two engines.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Position } from "./hooks";
import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { parseAmount } from "./lib/num";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
let doc: Document;
let hooks: Dummy;
/** `before`: what a test sets up on the hooks before the page is drawn (a spy on a query the page opens at once). */
async function page(query: string, before?: (hooks: Dummy) => void) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query);
    vi.resetModules();
    const { App } = await import("./app");
    hooks = (await import("#hooks")).hooks as Dummy;
    before?.(hooks);
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    doc = document;
}
afterEach(async () => {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    root = null;
});
const $ = <T extends Element = HTMLElement>(selector: string) => doc.querySelector(selector) as T | null;
const all = (selector: string) => [...doc.querySelectorAll(selector)];
const texts = (selector: string) => all(selector).map((e) => e.textContent?.replace(/\d+$/, "").trim());
/** A press, and what follows it (an intent of the mock is applied 250 ms later). */
const press = async (selector: string, wait = 0) => {
    const el = $(selector);
    if (!el) throw new Error("not on the page: " + selector);
    await act(async () => {
        el.dispatchEvent(new MouseEvent("click", { bubbles: true }));
        await new Promise((r) => setTimeout(r, wait));
    });
};
const submit = (wait = 400) => act(async () => {
    $<HTMLFormElement>("#dlg form")!.requestSubmit();
    await new Promise((r) => setTimeout(r, wait));
}); // prettier-ignore
const type = async (selector: string, text: string) => {
    const input = $<HTMLInputElement>(selector)!;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const tab = (name: string) => press(`#atabs [data-atab="${name}"]`);
const cells = (token: number) => all(`#acct tr[data-token="${token}"] td`).map((e) => e.textContent);
const BTC = 3, USD = 2, ETH = 4; // prettier-ignore

describe("stage 2: a view whose part is closed is not drawn", () => {
    it("every part closed: Balances is stage 1's (Available, no Margin, no Transfer), and a deposit does not ask where to", async () => {
        await page("");
        await tab("balances");
        expect(texts("#acct th")).toEqual(["Token", "Available", "In orders", "In wallet", ""]);
        expect([all("#acct [data-margin]").length, all("#acct [data-transfer]").length, $("#modes"), $("#mg-returns")]).toEqual([0, 0, null, null]);
        await press(`#acct tr[data-token="${USD}"] [data-fund="deposit"]`);
        expect([$("#dlg h3")?.textContent, $("#d-side")]).toEqual(["Deposit USD", null]);
    });
    it("margin open in another market only: nothing of it here; shown there; and opened while the page looks, it appears with no reload", async () => {
        await page("open.2=margin");
        expect($("#modes")).toBeNull();
        await act(async () => hooks.set_open(1, ["margin"]));
        expect(texts("#modes button")).toEqual(["Spot", "Margin"]);
        await press("#modes button:nth-child(2)");
        expect($("#l-price")?.textContent).toBe("Worst price");
        // closed again: the form is Spot's again, whatever was chosen
        await act(async () => hooks.set_open(1, []));
        expect([$("#modes"), $("#l-price")?.textContent, $("#mg-returns")]).toEqual([null, "Price", null]);
    });
});

describe("stage 2, margin open: Spot and Margin", () => {
    it("Balances: Spot and Margin columns; Transfer is offered for the two tokens of the market shown, and for no other", async () => {
        await page("open=margin");
        await tab("balances");
        expect(texts("#acct th")).toEqual(["Token", "Spot", "Margin", "In orders", "In wallet", ""]);
        expect(cells(USD).slice(0, 3)).toEqual(["USD", "25,000", "8,000"]);
        expect(all("#acct [data-transfer]").map((b) => b.getAttribute("data-transfer")).sort()).toEqual([String(USD), String(BTC)].sort());
        // with Spot chosen a row offers stage 1's actions and Transfer; with Margin chosen, Transfer and nothing else
        const acts = (token: number) => all(`#acct tr[data-token="${token}"] td.act button`).map((e) => e.textContent);
        expect([acts(USD), acts(ETH)]).toEqual([["Deposit", "Withdraw", "Transfer"], ["Deposit", "Withdraw"]]);
        await press("#modes button:nth-child(2)");
        expect([acts(USD), acts(ETH)]).toEqual([["Transfer"], []]);
        await press("#modes button:nth-child(1)");
        expect(acts(USD)).toEqual(["Deposit", "Withdraw", "Transfer"]);
    });
    it("in Margin the price is the worst price: no order kind, no expiry, the line that says nothing waits; Available is the Margin account's", async () => {
        await page("open=margin");
        expect([$("#l-price")?.textContent, $("#kind") !== null, $("#expires") !== null, $("#mg-returns")]).toEqual(["Price", true, true, null]);
        await press("#modes button:nth-child(2)");
        expect([$("#l-price")?.textContent, $("#kind"), $("#expires"), $("#r-rests"), $("#mg-returns")?.textContent]).toEqual(["Worst price", null, null, null, "What does not trade now is returned"]);
        expect($("#avail")?.textContent).toBe("8,000 USD");
        // Sell: what the account holds of the token sold (nothing yet)
        await press(".sides .s");
        expect($("#avail")?.textContent).toBe("0 BTC");
    });
    it("a Margin order is sent as typed: mode MARGIN, the typed price as its limit, no time; it trades now and no order is left waiting", async () => {
        await page("open=margin");
        const placed = vi.spyOn(hooks, "place_limit");
        await press("#modes button:nth-child(2)");
        await type("#price", "64010");
        await type("#amount", "0.3");
        // a part trades under the worst price; the rest is said to be returned
        const back = Number($("#returned")?.textContent?.replace(/[^0-9.]/g, ""));
        expect(back).toBeGreaterThan(0.25);
        expect(back).toBeLessThan(0.3);
        expect(Number($("#avg")?.textContent?.replace(/,/g, ""))).toBeLessThanOrEqual(64010);
        await press("#go", 1200);
        expect(placed.mock.calls.map(([o]) => [o.mode, o.kind, o.expires, o.amount, Number(o.limit.quote) / Number(o.limit.base)])).toEqual([["MARGIN", "STANDARD", null, 30_000_000n, 6.401]]);
        expect($("#toast")?.textContent).toMatch(/^Bought 0\.0\d+ BTC$/);
        expect([all("#acct tr[data-mark]").length, all("#acct tr[data-pending]").length]).toEqual([4, 0]);
        // the Margin account paid: less than 8,000 USD is left in it
        expect(Number($("#avail")?.textContent?.replace(/[^0-9.]/g, ""))).toBeLessThan(8000);
    });
    it("a market order in Margin is the take with mode MARGIN", async () => {
        await page("open=margin");
        const take = vi.spyOn(hooks, "take");
        await press("#modes button:nth-child(2)");
        await press(".types button:nth-child(2)");
        await type("#amount", "0.05");
        await press("#go", 600);
        expect(take.mock.calls.map((c) => [c[0], c[1], c[2], c[4], c[5]])).toEqual([[1, "BUY", 5_000_000n, 0n, "MARGIN"]]);
        expect($("#toast")?.textContent).toBe("Bought 0.05 BTC");
    });
    it("Max in Margin leaves room for the fee: what it fills in can be paid even if all of it trades at the worst price, and is nearly all there is", async () => {
        await page("open=margin");
        await press("#modes button:nth-child(2)");
        await type("#price", "70000");
        await press(".pct button:nth-child(4)");
        // 8,000 USD in Margin; this market's fee is 0.10%, paid on top
        const cost = Number($<HTMLInputElement>("#amount")!.value) * 70000;
        expect(cost * 1.001).toBeLessThanOrEqual(8000);
        expect(cost).toBeGreaterThan(8000 * 0.99);
        await press("#go", 1200);
        expect([$("#msg")?.textContent, $("#toast")?.textContent?.startsWith("Bought ")]).toEqual(["", true]);
    });
    it("an order the Margin account cannot pay is refused in the form, in a person's words, and nothing is sent", async () => {
        await page("open=margin");
        const placed = vi.spyOn(hooks, "place_limit");
        await press("#modes button:nth-child(2)");
        await type("#price", "70000");
        await type("#amount", "0.2");
        await press("#go", 300);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["Not enough USD in Margin", 0]);
        // a refusal that comes back with the receipt is said too
        await type("#amount", "0.01");
        placed.mockResolvedValueOnce({ state: "REFUSED", id: null, refused: "margin cannot rest", ask: null });
        await press("#go", 300);
        expect([$("#msg")?.textContent, $("#toast")?.textContent]).toEqual(["A Margin order does not wait", "A Margin order does not wait"]);
    });
});

describe("stage 2, margin open: the sheets", () => {
    it("Transfer: Max fills the field with all of the pocket, to the unit, and the transfer sent is that amount between those two pockets", async () => {
        await page("open=margin");
        const sent = vi.spyOn(hooks, "transfer");
        await tab("balances");
        await press(`#acct [data-transfer="${USD}"]`);
        expect([$("#dlg h3")?.textContent, texts("#t-dir button"), $("#t-max")?.textContent]).toEqual(["Transfer USD · BTC/USD", ["Spot → Margin", "Margin → Spot"], "25,000 USD"]);
        await press("#t-max");
        expect($<HTMLInputElement>("#t-amt")!.value).toBe("25000");
        await submit();
        expect(sent.mock.calls).toEqual([[1, USD, 250_000_000n, "SPOT", "MARGIN"]]);
        expect([$("#dlg"), cells(USD).slice(1, 3)]).toEqual([null, ["0", "33,000"]]);
        // back: all that is in Margin may leave while nothing is owed
        await press(`#acct [data-transfer="${USD}"]`);
        await press('#t-dir [data-v="out"]');
        expect($("#t-max")?.textContent).toBe("33,000 USD");
        await type("#t-amt", "1000.5");
        await submit();
        expect(sent.mock.calls[1]).toEqual([1, USD, 10_005_000n, "MARGIN", "SPOT"]);
        expect(cells(USD).slice(1, 3)).toEqual(["1,000.5", "31,999.5"]);
    });
    it("Transfer: more than there is, is refused in the sheet and nothing is sent; a refusal that comes with the receipt is said and the sheet stays", async () => {
        await page("open=margin");
        const sent = vi.spyOn(hooks, "transfer");
        await tab("balances");
        await press(`#acct [data-transfer="${USD}"]`);
        await type("#t-amt", "25000.0001");
        await submit();
        expect([$("#dmsg")?.textContent, sent.mock.calls.length, $("#dlg") !== null]).toEqual(["Not enough balance", 0, true]);
        await type("#t-amt", "100");
        sent.mockResolvedValueOnce({ state: "REFUSED", id: null, refused: "over the margin limit", ask: null });
        await submit();
        expect([$("#dmsg")?.textContent, sent.mock.calls.length, $("#dlg") !== null, cells(USD)[2]]).toEqual(["Over the margin limit", 1, true, "8,000"]);
    });
    it("a deposit says where to, and one into Margin is the deposit with target MARGIN and this market; a withdrawal from Margin goes to the wallet", async () => {
        await page("open=margin");
        const deposit = vi.spyOn(hooks, "deposit"), sent = vi.spyOn(hooks, "transfer"); // prettier-ignore
        await tab("balances");
        await press(`#acct tr[data-token="${USD}"] [data-fund="deposit"]`);
        expect(texts("#d-side button")).toEqual(["To Spot", "To Margin"]);
        await press('#d-side [data-v="MARGIN"]');
        expect($("#dlg h3")?.textContent).toBe("Deposit USD · BTC/USD");
        await type("#d-amt", "100");
        await submit();
        expect(deposit.mock.calls).toEqual([[USD, 1_000_000n, "MARGIN", 1, false]]);
        expect(cells(USD)[2]).toBe("8,100");
        await press(`#acct tr[data-token="${USD}"] [data-fund="withdraw"]`);
        await press('#d-side [data-v="MARGIN"]');
        expect($("#d-max")?.textContent).toBe("8,100 USD");
        await press("#d-max");
        await submit();
        expect(sent.mock.calls).toEqual([[1, USD, 81_000_000n, "MARGIN", "WALLET"]]);
        expect(cells(USD)[2]).toBe("0");
        // a token that is not this market's has no Margin account here
        await press('#acct tr[data-token="4"] [data-fund="deposit"]');
        expect($("#d-side")).toBeNull();
    });
    it("paid into Margin from outside: shown as not counted, with Refresh, which counts it", async () => {
        await page("open=margin");
        const refresh = vi.spyOn(hooks, "refresh_margin");
        await tab("balances");
        expect($("#refreshmargin")).toBeNull();
        await act(async () => hooks.outside_deposit(1, USD, 5_000_000n));
        expect([$("#uncounted")?.textContent, cells(USD)[2]]).toEqual(["Margin +500 USD", "8,000"]);
        await press("#refreshmargin", 400);
        expect([refresh.mock.calls, $("#refreshmargin"), cells(USD)[2]]).toEqual([[[1]], null, "8,500"]);
    });
});

describe("stage 2f: leaving the pool through its queue", () => {
    /** The page of BTC/USD with the clock still and nobody else in the queue; the person asks to leave with 3 of 12 shares. */
    const asked = async () => {
        await page("clock=still");
        await act(async () => hooks.set_open(1, ["exit_queue"]));
        await tab("pool");
        await press('[data-pool="leave"]');
        await type("#x-amt", "3");
        await submit();
    };
    const request = () => ["#x-state", "#x-asked", "#x-waiting", "#x-paid"].map((s) => $(s)?.textContent);
    it("closed: the page does not ask for a request and draws none; Exit pool is stage 1's, paid at once, with its 'at least'", async () => {
        // (hooks that would answer a request all the same: the page must not ask them)
        const waiting = { market: 1, asked: 300_000_000n, waiting: 300_000_000n, paid: { base: 0n, quote: 0n }, claimable: { base: 1n, quote: 1n }, done_by: null };
        let asked = 0;
        await page("open=margin", (h) => void vi.spyOn(h, "exit").mockImplementation(() => (handler) => (asked++, handler(waiting), () => {})));
        const sent = vi.spyOn(hooks, "exit_pool");
        await tab("pool");
        await press('[data-pool="leave"]');
        await type("#x-amt", "3");
        expect([$("#x-out")?.textContent, $("#x-r-ends")]).toEqual(["3 BTC + 192,000 USD", null]);
        await submit();
        expect(sent.mock.calls).toEqual([[1, 300_000_000n, 298_500_000n, 1_910_400_000n]]);
        expect([$("#toast")?.textContent, $("#exitq"), asked]).toEqual(["Exited pool", null, 0]);
    });
    it("open: Exit pool says about what and about when, and sends the shares with no 'at least'; the request is drawn under the pool, waiting, nothing paid, nothing to claim", async () => {
        await page("clock=still&open=exit_queue");
        const sent = vi.spyOn(hooks, "exit_pool");
        await tab("pool");
        expect($("#exitq")).toBeNull();
        await press('[data-pool="leave"]');
        await type("#x-amt", "3");
        // others have 0.42 shares waiting and 2.1 shares a day can leave: 3.42 shares take 39 h 5 min from 12-17 14:30
        expect([$("#x-out")?.textContent, $("#x-ends")?.textContent]).toEqual(["≈ 3 BTC + 192,000 USD", "≈ 12-19 05:35"]);
        await submit();
        expect(sent.mock.calls).toEqual([[1, 300_000_000n, 0n, 0n]]);
        expect($("#toast")?.textContent).toBe("Exiting");
        expect(request()).toEqual(["Exiting · ends 12-19 05:35", "3 shares", "3 shares", "—"]);
        expect([$("#x-claim"), $("#x-cancel")?.textContent, $("#myshares")?.textContent]).toEqual([null, "Cancel", "9 · 21.43%"]);
    });
    it("a slice arrives by itself: Waiting falls and Claim says what it pays; 'Paid out' is not said while a share waits; Claim sends the claim, and Paid is what reached Spot", async () => {
        await asked();
        const claimed = vi.spyOn(hooks, "claim_exit");
        // ten minutes at 5% of 42 shares a day: 0.01458333 shares, each 1 BTC and 64,000 USD
        await act(async () => hooks.elapse(600));
        expect(request()).toEqual([expect.stringMatching(/^Exiting · ends 12-19 \d\d:\d\d$/), "3 shares", "2.9854 shares", "—"]);
        expect([$("#x-claim")?.textContent, $("#x-cancel")?.textContent]).toEqual(["Claim 0.014583 BTC + 933.33 USD", "Cancel"]);
        await press("#x-claim", 400);
        expect(claimed.mock.calls).toEqual([[1]]);
        expect($("#toast")?.textContent).toBe("Claimed");
        expect(request()).toEqual([expect.stringMatching(/^Exiting · ends/), "3 shares", "2.9854 shares", "0.014583 BTC933.33 USD"]);
        expect($("#x-claim")).toBeNull();
        // days later nothing waits: only now it says so, there is nothing to cancel, and after the last claim the request is gone
        await act(async () => hooks.elapse(3 * 86_400));
        expect([$("#x-state")?.textContent, $("#x-waiting")?.textContent, $("#x-cancel")]).toEqual(["Paid out", "0 shares", null]);
        expect($("#x-claim")?.textContent).toMatch(/^Claim 2\.98\d+ BTC \+ 191,0\d\d(\.\d+)? USD$/);
        await press("#x-claim", 400);
        expect($("#exitq")).toBeNull();
    });
    it("Cancel sends the cancel: the shares still waiting are the person's again and the request is gone; the history says each step", async () => {
        await asked();
        const cancelled = vi.spyOn(hooks, "cancel_exit");
        await act(async () => hooks.elapse(600));
        await press("#x-cancel", 400);
        expect(cancelled.mock.calls).toEqual([[1]]);
        expect([$("#toast")?.textContent, $("#exitq"), $("#myshares")?.textContent]).toEqual(["Exit cancelled", null, expect.stringMatching(/^11\.9854 · /)]);
        await tab("history");
        const lines = all("#acct tbody tr").slice(0, 3).map((r) => [r.children[1].textContent, r.children[3].textContent]);
        expect(lines).toEqual([["Exit cancelled", "2.985417 shares"], ["Exit pool", "0.014583 BTC + 933.33 USD"], ["Exit pool", "3 shares"]]);
    });
    it("a refusal of Claim or of Cancel is said in a person's words, and the request stays as it is", async () => {
        await asked();
        await act(async () => hooks.elapse(600));
        const no = (refused: string) => Promise.resolve({ state: "REFUSED" as const, id: null, refused, ask: null });
        vi.spyOn(hooks, "claim_exit").mockReturnValueOnce(no("pool is lent out"));
        await press("#x-claim", 50);
        expect([$("#toast")?.textContent, $("#x-claim")?.textContent]).toEqual(["The pool is lent out. Try again later", "Claim 0.014583 BTC + 933.33 USD"]);
        vi.spyOn(hooks, "cancel_exit").mockReturnValueOnce(no("no exit"));
        await press("#x-cancel", 50);
        expect([$("#toast")?.textContent, $("#x-waiting")?.textContent]).toEqual(["Nothing is leaving the pool", "2.9854 shares"]);
    });
});

describe("stage 2c + 2d: borrowing", () => {
    const OPEN = "clock=still&open=margin,exit_queue,borrow";
    /** The bar of a margin ratio: how far it is filled, where its tick is, its colour. */
    const bar = (id: string) => {
        const el = $(id)!, fill = el.querySelector<HTMLElement>(".hb i")!, tick = el.querySelector<HTMLElement>(".hb u")!; // prettier-ignore
        return { filled: parseFloat(fill.style.width), tick: parseFloat(tick.style.left), colour: el.className.replace("health", "").trim(), says: el.querySelector("b")?.textContent };
    };
    it("closed: nothing of borrowing is drawn: no Borrow, ratio or Liq. price in the Margin form, no Positions, no Rate chart, no borrow rate", async () => {
        // (a preview that would say a ratio: where borrowing is closed the page does not draw it)
        const says = { max: 5n, ratio_after_ppm: 500_000, line_after: { quote: 5n, base: 1n }, refused: null };
        await page("clock=still&open=margin,exit_queue", (h) => void vi.spyOn(h, "move_preview").mockImplementation(() => (handler) => (handler(says), () => {})));
        await press("#modes button:nth-child(2)");
        await type("#amount", "0.05");
        expect([$("#r-borrow"), $("#r-ratio"), $("#r-line"), $('[data-atab="positions"]'), $("#ratebox"), $("#marginbox")]).toEqual([null, null, null, null, null, null]);
        expect(texts("#mode button")).toEqual(["Price", "Depth", "Pool"]);
        await tab("balances");
        await press(`#acct tr[data-token="${USD}"] [data-transfer]`);
        expect([$("#t-max") !== null, $("#t-r-ratio"), $("#t-line")]).toEqual([true, null, null]);
    });
    it("open, in Margin: the form says what an order would borrow and the account after it; the strip says the margin and what borrowing costs; an order over the limit is refused in the form and not sent", async () => {
        await page(OPEN);
        expect([$("#ratebox"), $("#r-borrow")]).toEqual([null, null]);
        await press("#modes button:nth-child(2)");
        const [btc, usd] = (await first(hooks.market_margin(1)))!.debt.map((x) => (x.rate_ppm / 1e4).toFixed(2) + "%");
        expect(btc).not.toBe(usd);
        expect([$("#marginstat")?.textContent, $("#ratestat")?.textContent]).toEqual(["1.25", `${usd} USD · ${btc} BTC`]);
        expect([$("#borrow")?.textContent, bar("#ratio").says, $("#line")?.textContent]).toEqual(["—", "0.0%", "—"]);
        await type("#price", "64400");
        await type("#amount", "0.2");
        // 0.2 BTC cost about 12,830 USD, 8,000 are there: about 4,830 borrowed against 0.2 BTC
        expect($("#borrow")?.textContent).toMatch(/^4,8\d\d(\.\d+)? USD$/);
        const b = bar("#ratio");
        expect(b.says).toMatch(/^37\.\d%$/);
        expect([b.tick, b.colour, b.filled > 37 && b.filled < 38.5]).toEqual([80, "", true]);
        expect($("#line")?.textContent).toMatch(/^25,[3-8]\d\d\.\d\d$/);
        const placed = vi.spyOn(hooks, "place_limit");
        await type("#price", "70000");
        await type("#amount", "0.7");
        expect(bar("#ratio").filled).toBeGreaterThan(80);
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["Over the margin limit", 0]);
        await type("#price", "64400");
        await type("#amount", "0.126");
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["Too little to borrow: transfer USD or buy more", 0]);
        // back in Spot none of it is said
        await press("#modes button:nth-child(1)");
        expect([$("#ratebox"), $("#r-borrow")]).toEqual([null, null]);
    });
    it("the position card: every figure is the position's; inside the limit the bar ends left of its tick and At risk is not said", async () => {
        await page(OPEN + "&show=position&atab=positions");
        expect(texts("#atabs button")).toEqual(["Open orders", "Positions", "Balances", "History", "Pool"]);
        expect(["#pos-holding", "#pos-borrowed", "#pos-collateral", "#posratio", "#pos-line", "#tolimit"].map((s) => $(s)?.textContent)).toEqual(["0.5 BTC", "20,833 USD", "32,000 USD", "65.1%", "44,040.96", "29.5%"]);
        expect($("#tolimit")?.parentElement?.querySelector("small")?.textContent).toBe("To limit 95%");
        expect($("#pos-rate")?.textContent).toMatch(/^\d+\.\d\d%$/);
        expect(bar("#posbar")).toEqual({ filled: 65.1, tick: 80, colour: "", says: "65.1%" });
        expect([$("#atrisk"), $("#pos-line")?.className]).toEqual([null, ""]);
    });
    it("at risk: the bar is past its tick and red, At risk is said, the Liq. price is marked; past the tick and not at risk it is amber", async () => {
        await page(OPEN + "&show=risk&atab=positions");
        expect(bar("#posbar")).toEqual({ filled: 91.3, tick: 80, colour: "low", says: "91.3%" });
        expect([$("#atrisk")?.textContent, $("#pos-line")?.className, $("#tolimit")?.textContent]).toEqual(["▲ At risk", "down", "3.4%"]);
        await act(async () => root?.unmount());
        // (a position the hooks give: 85% borrowed, not at risk)
        const given: Position = {
            market: 1, side: "LONG", holding: { base: 50_000_000n, quote: 0n }, borrowed: { base: 0n, quote: 272_000_000n }, collateral_value: 320_000_000n, borrowed_value: 272_000_000n,
            ratio_ppm: 850_000, limit_ppm: 800_000, to_limit_ppm: 898_450, line: { quote: 575_008n, base: 100_000n }, at_risk: false, entry: null, rate_ppm: 50_000, free: { base: 0n, quote: 0n }, uncounted: { base: 0n, quote: 0n },
        }; // prettier-ignore
        await page(OPEN + "&atab=positions", (h) => void vi.spyOn(h, "position").mockImplementation(() => (handler) => (handler(given), () => {})));
        expect(bar("#posbar")).toEqual({ filled: 85, tick: 80, colour: "mid", says: "85.0%" });
        expect($("#atrisk")).toBeNull();
    });
    it("Pay back: Max is all that is owed, to the unit, and is sent as all of it at a worst price under the pool's; the sheet says what is sold and the account after; then nothing is owed", async () => {
        await page(OPEN + "&show=position&atab=positions");
        // (ten minutes of interest: what is owed is no round number)
        await act(async () => hooks.elapse(600));
        const owed = ((await first(hooks.position(1))) as Position).borrowed.quote;
        expect(owed).toBeGreaterThan(208_330_000n);
        const sent = vi.spyOn(hooks, "pay_back");
        await press("#closepos");
        expect($("#dlg h3")?.textContent).toBe("Pay back USD · BTC/USD");
        expect([bar("#pb-ratio").says, $("#pb-line")?.textContent?.slice(0, 5)]).toEqual(["65.1%", "44,04"]);
        await press("#pb-max");
        expect(parseAmount($<HTMLInputElement>("#pb-amt")!.value, 4)).toBe(owed);
        expect($("#pb-sell")?.textContent).toMatch(/^≈ 0\.32\d+ BTC$/);
        expect([bar("#pb-ratio").says, bar("#pb-ratio").filled, $("#pb-line")?.textContent]).toEqual(["0.0%", 0, "—"]);
        await submit();
        expect(sent.mock.calls.map(([m, amount, worst]) => [m, amount, Number(worst.quote) / Number(worst.base) > 6.27 && Number(worst.quote) / Number(worst.base) < 6.275])).toEqual([[1, null, true]]);
        expect([$("#toast")?.textContent, $("#acct .empty")?.textContent, $("#closepos")]).toEqual(["Paid back", "No open position", null]);
        await tab("history");
        const line = all("#acct tbody tr")[0];
        expect([line.children[1].textContent, line.children[3].textContent]).toEqual(["Paid back", expect.stringMatching(/^0\.32\d+ BTC$/)]);
    });
    it("Pay back a part: that amount is sent, and the ratio after is said; a refusal is said in the sheet and nothing is sent", async () => {
        await page(OPEN + "&show=position&atab=positions");
        const sent = vi.spyOn(hooks, "pay_back"), read = vi.spyOn(hooks, "pay_back_quote"); // prettier-ignore
        await press("#closepos");
        await type("#pb-amt", "10000");
        // what is sold is the sale and its fee, as the preview of that amount at the sheet's worst price says
        expect(read.mock.calls.at(-1)?.slice(0, 2)).toEqual([1, 100_000_000n]);
        const quote = await first(hooks.pay_back_quote(1, 100_000_000n, read.mock.calls.at(-1)![2]));
        expect(quote.fee).toBeGreaterThan(10_000n);
        expect(parseFloat($("#pb-sell")!.textContent!.replace("≈ ", ""))).toBeCloseTo(Number(quote.base + quote.fee) / 1e8, 5);
        expect($("#pb-sell")?.textContent).toMatch(/^≈ 0\.15\d+ BTC$/);
        const after = bar("#pb-ratio");
        expect(after.says).toMatch(/^4[5-9]\.\d%$/);
        expect(after.filled).toBeLessThan(65.1);
        await submit();
        expect(sent.mock.calls.map(([m, amount]) => [m, amount])).toEqual([[1, 100_000_000n]]);
        expect($("#pos-borrowed")?.textContent).toMatch(/^10,8\d\d(\.\d+)? USD$/);
        // a refusal the receipt brings
        sent.mockReturnValueOnce(Promise.resolve({ state: "REFUSED", id: null, refused: "nothing done", ask: null }));
        await press("#closepos");
        await type("#pb-amt", "100");
        await submit();
        expect([$("#dmsg")?.textContent, $("#dlg") !== null]).toEqual(["Nothing to trade at this price", true]);
        // a refusal the preview brings: said, and nothing is sent
        const calls = sent.mock.calls.length;
        read.mockImplementation(() => (handler) => (handler({ base: 0n, quote: 0n, fee: 0n, avg: null, repay: 0n, ratio_after_ppm: null, line_after: null, refused: "insufficient funds" }), () => {}));
        await type("#pb-amt", "200");
        await submit(50);
        expect([$("#dmsg")?.textContent, sent.mock.calls.length - calls]).toEqual(["Not enough balance", 0]);
    });
    it("a liquidation: the position is gone, and the history says it in one line at its price", async () => {
        await page(OPEN + "&show=position&atab=positions");
        const free = ((await first(hooks.position(1))) as Position).free.base;
        await act(async () => void (await hooks.transfer(1, BTC, free, "MARGIN", "SPOT")));
        expect([$("#atrisk")?.textContent, $("#closepos") !== null]).toEqual(["▲ At risk", true]);
        // the price falls (a sale from Spot, down to 60,000): at that clock step the position is outside its line
        await act(async () => void (await hooks.take(1, "SELL", 10_000_000n, { quote: 6n, base: 1n }, 0n)));
        expect([$("#acct .empty")?.textContent, $("#closepos"), $("#atrisk")]).toEqual(["No open position", null, null]);
        await tab("history");
        const line = all("#acct tbody tr").filter((r) => r.children[1].textContent === "Liquidation");
        expect(line.map((r) => [r.children[3].textContent, r.children[4].textContent])).toEqual([[expect.stringMatching(/^0\.32\d+ BTC$/), expect.stringMatching(/^63,[5-9]\d\d\.\d\d$/)]]);
    });
    it("Margin to Spot with something owed: Max is what the line leaves, the sheet says the ratio it leaves, past the tick; more is refused in the sheet and not sent", async () => {
        await page(OPEN + "&show=position&atab=balances");
        const sent = vi.spyOn(hooks, "transfer");
        await press(`#acct tr[data-token="${BTC}"] [data-transfer]`);
        expect($("#t-r-ratio")).toBeNull();
        await press('#t-dir [data-v="out"]');
        expect($("#t-max")?.textContent).toBe("0.15592998 BTC");
        await press("#t-max");
        expect($<HTMLInputElement>("#t-amt")!.value).toBe("0.15592998");
        const b = bar("#t-ratio");
        expect([b.says, b.colour, b.filled > b.tick]).toEqual(["94.6%", "mid", true]);
        expect($("#t-line")?.textContent).toMatch(/^6[34],\d\d\d\.\d\d$/);
        await type("#t-amt", "0.15592999");
        await submit();
        expect([$("#dmsg")?.textContent, sent.mock.calls.length]).toEqual(["Over the margin limit", 0]);
    });
    it("the Rate chart: offered where borrowing is open, it asks the rate's history of the token chosen", async () => {
        await page(OPEN);
        const read = vi.spyOn(hooks, "rate_history");
        expect(texts("#mode button")).toEqual(["Price", "Depth", "Rate", "Pool"]);
        await press("#mode button:nth-child(3)");
        expect(texts("#rtok button")).toEqual(["USD", "BTC"]);
        await press("#rtok button:nth-child(2)");
        expect(read.mock.calls).toEqual([[1, USD, 3600, 300, null], [1, BTC, 3600, 300, null]]); // prettier-ignore
    });
});
