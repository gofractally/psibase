// @vitest-environment happy-dom
// STAGE 2 on the page, over the dummy hooks: a view is drawn where its part is open in the market shown, and not
// otherwise; what it sends is the contract's intent; a refusal is said. (The walk, e2e/ex-mock.mjs, presses the
// real thing in two engines.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { LendOrder, Live, Position } from "./hooks";
import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { parseAmount } from "./lib/num";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
// THE DEVICE'S ZONE, as in app.test.tsx: fourteen hours ahead of UTC all year. A time on the page is the device's own,
// written the device's way, so a test reads its numbers and not its marks.
vi.hoisted(() => void (process.env.TZ = "Pacific/Kiritimati"));
const numbers = (text: string | null | undefined) => ((text ?? "").match(/\d+/g) ?? []).map(Number).sort((a, b) => a - b);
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
/** A choice in a drop-down. */
const choose = async (selector: string, value: string) => {
    const el = $<HTMLSelectElement>(selector)!;
    await act(async () => {
        el.value = value;
        el.dispatchEvent(new Event("change", { bubbles: true }));
    });
};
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
    it("in Margin too a press never does nothing: pressed before the plugin has read what is typed, the order typed leaves with mode MARGIN, or the form says why not", async () => {
        await page("open=margin");
        // THE PLUGIN ANSWERS A MOMENT AFTER IT IS ASKED, as a real one does: its reading of what is typed is not there at the press.
        const late = <A extends unknown[], T>(ask: (...a: A) => Live<T>) => (...a: A): Live<T> => (handler) => {
            let stop: (() => void) | null = null;
            const timer = setTimeout(() => (stop = ask(...a)(handler)), 40);
            return () => { clearTimeout(timer); stop?.(); }; // prettier-ignore
        }; // prettier-ignore
        hooks.parse_price = late(hooks.parse_price.bind(hooks));
        hooks.margin_quote = late(hooks.margin_quote.bind(hooks));
        const take = vi.spyOn(hooks, "take"), placed = vi.spyOn(hooks, "place_limit"), spot = vi.spyOn(hooks, "quote"); // prettier-ignore
        const go = () => $<HTMLButtonElement>("#go")!;
        // (Until the press is over: the button is not to be pressed while it is under way.)
        const settle = async () => {
            for (let i = 0; i < 200 && go().disabled; i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        await press("#modes button:nth-child(2)");
        await press(".types button:nth-child(2)");
        // Typed and pressed in one go: the form has no preview of the order yet.
        await type("#amount", "0.05");
        await press("#go");
        expect([take.mock.calls.length, go().disabled]).toEqual([0, true]);
        await settle();
        expect(take.mock.calls.map((c) => [c[0], c[1], c[2], c[4], c[5]])).toEqual([[1, "BUY", 5_000_000n, 0n, "MARGIN"]]);
        expect([$("#toast")?.textContent, $("#msg")?.textContent, go().disabled]).toEqual(["Bought 0.05 BTC", "", false]);
        // What the plugin answers to the order is looked at, though it came after the press: more than the Margin
        // account can pay is said, and nothing leaves.
        await press(".types button:nth-child(1)");
        await type("#price", "70000");
        await type("#amount", "0.2");
        await press("#go");
        await settle();
        expect([$("#msg")?.textContent, placed.mock.calls.length, take.mock.calls.length]).toEqual(["Not enough USD in Margin", 0, 1]);
        // (What a Margin order would do is the Margin account's preview: the Spot one was not asked for either press.)
        expect(spot.mock.calls.length).toBe(0);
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
        placed.mockResolvedValueOnce({ state: "REFUSED", id: null, refused: "margin cannot rest" });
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
        sent.mockResolvedValueOnce({ state: "REFUSED", id: null, refused: "over the margin limit" });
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
        // (UTC: the 19th at 05:35, which on this device is the 19th at 7:35 in the evening)
        expect([$("#x-out")?.textContent, $("#x-ends")?.textContent?.startsWith("≈ "), numbers($("#x-ends")?.textContent)]).toEqual(["≈ 3 BTC + 192,000 USD", true, [7, 19, 35]]);
        await submit();
        expect(sent.mock.calls).toEqual([[1, 300_000_000n, 0n, 0n]]);
        expect($("#toast")?.textContent).toBe("Exiting");
        expect(request()).toEqual([expect.stringMatching(/^Exiting · ends \D*19\D+7:35/), "3 shares", "3 shares", "—"]);
        expect([$("#x-claim"), $("#x-cancel")?.textContent, $("#myshares")?.textContent]).toEqual([null, "Cancel", "9 · 21.43%"]);
    });
    it("a slice arrives by itself: Waiting falls and Claim says what it pays; 'Paid out' is not said while a share waits; Claim sends the claim, and Paid is what reached Spot", async () => {
        await asked();
        const claimed = vi.spyOn(hooks, "claim_exit");
        // ten minutes at 5% of 42 shares a day: 0.01458333 shares, each 1 BTC and 64,000 USD
        await act(async () => hooks.elapse(600));
        expect(request()).toEqual([expect.stringMatching(/^Exiting · ends \D*19\D+\d+:\d\d/), "3 shares", "2.9854 shares", "—"]);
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
        expect([$("#toast")?.textContent, $("#exitq"), $("#myshares")?.textContent]).toEqual(["Exit cancelled", null, expect.stringMatching(/^11\.98541667 · /)]);
        await tab("history");
        const lines = all("#acct tbody tr").slice(0, 3).map((r) => [r.children[1].textContent, r.children[3].textContent]);
        // (a line of the history writes an amount with its own token's places, to the last)
        expect(lines).toEqual([["Exit cancelled", "2.98541667 shares"], ["Exit pool", "0.01458333 BTC + 933.3331 USD"], ["Exit pool", "3 shares"]]);
    });
    it("a refusal of Claim or of Cancel is said in a person's words, and the request stays as it is", async () => {
        await asked();
        await act(async () => hooks.elapse(600));
        const no = (refused: string) => Promise.resolve({ state: "REFUSED" as const, id: null, refused });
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
        sent.mockReturnValueOnce(Promise.resolve({ state: "REFUSED", id: null, refused: "nothing done" }));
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

describe("stage 2e: lending", () => {
    const OPEN = "clock=still&open=margin,exit_queue,borrow,lend";
    const row = (id: number) => `#acct tr[data-lend="${id}"]`;
    /** The rows of the Lending table: the order, whether it earns, what it can do. */
    const rows = () => all("#acct tbody tr").map((r) => [r.getAttribute("data-lend"), r.querySelector("[data-earning]")?.textContent, [...r.querySelectorAll("td.act button:not(.show-n)")].map((b) => b.textContent)]);
    const usd = (r: { quote: bigint; base: bigint }) => (Number(r.quote) / Number(r.base)) * 1e4;

    it("closed: no Lend in the form or under its (i), no Lending tab, no chip, and the depth chart's zooms are stage 1's", async () => {
        await page("clock=still&open=margin,exit_queue,borrow&view=depth");
        expect(all("#kind option").map((o) => o.textContent)).toEqual(["Standard", "Post only"]);
        await press("#kindinfo");
        expect([$('[data-atab="lending"]'), $("#lendchip"), $("#kindpop-lend"), $("#kindpop") !== null]).toEqual([null, null, null, true]);
        expect(texts("#zooms button")).toEqual(["0.5%", "1%", "2%", "5%", "10%", "All"]);
        await type("#price", "63900");
        await type("#amount", "0.05");
        expect($("#lendchip")).toBeNull();
    });
    it("closed: the page asks nothing of lending", async () => {
        const spies: { mock: { calls: unknown[][] } }[] = [];
        await page("clock=still&open=margin,exit_queue,borrow&view=depth&atab=lending", (h) => void spies.push(vi.spyOn(h, "lending"), vi.spyOn(h, "depth"), vi.spyOn(h, "lend_preview")));
        await type("#price", "63900");
        await type("#amount", "0.05");
        expect(spies.map((s) => s.mock.calls.length)).toEqual([0, 0, 0]);
        // (and the tab asked for in the address is not there: Open orders shows)
        expect($('#atabs [aria-pressed="true"]')?.getAttribute("data-atab")).toBe("orders");
    });
    it("open, in Spot: Lend is one of the form's order kinds, with its line under (i); a Lend order has no time of its own; the chip says whether it would earn at its price; it is sent as kind LEND with no time", async () => {
        await page(OPEN);
        expect(all("#kind option").map((o) => o.textContent)).toEqual(["Standard", "Post only", "Lend"]);
        await press("#kindinfo");
        expect($("#kindpop-lend")?.textContent).toBe("LendWhat waits can be borrowed and earns interest while inside the earning threshold. Moving it away or taking it back can need 24 h notice.");
        await choose("#expires", "86400");
        expect([$("#lendchip"), $("#f-exp") !== null, $("#exp-does") !== null]).toEqual([null, true, true]);
        await choose("#kind", "LEND");
        expect([$("#f-exp"), $("#exp-does")]).toEqual([null, null]);
        await type("#price", "63900");
        expect([$("#lendchip")?.textContent, $("#lendchip [data-earning]")?.getAttribute("data-earning")]).toEqual(["● Earning", "true"]);
        await type("#amount", "0.05");
        expect($("#lendchip")?.textContent).toBe("● Earning");
        await type("#price", "62000");
        expect([$("#lendchip")?.textContent, $("#lendchip .tag")?.className]).toEqual(["▲ Not earning at this price", "tag warn"]);
        // a price that would trade: no chip, and the order is refused in the form and not sent
        const placed = vi.spyOn(hooks, "place_limit");
        await type("#price", "64500");
        expect($("#lendchip")).toBeNull();
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["This price would trade now", 0]);
        // under a thousandth of the pool's USD
        await type("#price", "63900");
        await type("#amount", "0.04");
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["Too little to lend", 0]);
        await type("#amount", "0.05");
        await press("#go", 1000);
        expect(placed.mock.calls.map(([o]) => [o.kind, o.mode, o.expires, o.amount])).toEqual([["LEND", "SPOT", null, 5_000_000n]]);
        // in Margin there is no kind to choose, and a lender's order that would borrow is refused in a person's words
        await press("#modes button:nth-child(2)");
        expect([$("#kind"), $("#lendchip")]).toEqual([null, null]);
        await type("#price", "64400");
        await type("#amount", "0.2");
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["An account that lends here cannot borrow here", 1]);
    });
    it("lending closed while the page looks: a form set to Lend is a Standard order again, with its time and no chip, and nothing more is asked", async () => {
        await page(OPEN);
        await choose("#kind", "LEND");
        await type("#price", "63900");
        await type("#amount", "0.05");
        expect($("#lendchip")?.textContent).toBe("● Earning");
        const asked = vi.spyOn(hooks, "lend_preview"), placed = vi.spyOn(hooks, "place_limit"); // prettier-ignore
        await act(async () => hooks.set_open(1, ["margin", "exit_queue", "borrow"]));
        expect([$<HTMLSelectElement>("#kind")?.value, $("#lendchip"), $("#f-exp") !== null, $('[data-atab="lending"]')]).toEqual(["STANDARD", null, true, null]);
        await press("#go", 1000);
        expect(placed.mock.calls.map(([o]) => o.kind)).toEqual(["STANDARD"]);
        expect(asked.mock.calls.length).toBe(0);
    });
    it("a borrower's Lend order is refused in the form, in a person's words, and not sent", async () => {
        await page(OPEN + "&show=position");
        await choose("#kind", "LEND");
        await type("#price", "63900");
        await type("#amount", "0.05");
        const placed = vi.spyOn(hooks, "place_limit");
        await press("#go", 50);
        expect([$("#msg")?.textContent, placed.mock.calls.length]).toEqual(["An account that borrows here cannot lend here", 0]);
    });
    it("the Lending tab: each order says whether it earns; one that earns gives notice, one that does not is cancelled at once; Give notice sends the notice with a plan to leave, and the row says what is left of it", async () => {
        await page(OPEN + "&atab=lending");
        expect(texts("#atabs button")).toEqual(["Open orders", "Positions", "Balances", "Lending", "History", "Pool"]);
        expect(rows()).toEqual([["9101", "● Earning", ["Edit", "Give notice"]], ["9102", "○ Not earning", ["Edit", "Cancel"]]]); // prettier-ignore
        expect(all(`${row(9101)} td`).slice(1, 4).map((e) => e.textContent)).toEqual(["63,828.13+0 USD", "3,191.4063 USD", "0 USD"]);
        const noticed = vi.spyOn(hooks, "give_notice"), cancelled = vi.spyOn(hooks, "cancel"); // prettier-ignore
        await press('[data-notice="9101"]', 400);
        expect(noticed.mock.calls).toEqual([[9101n, { kind: "LEAVE", limit: null, amount: null, auto: true }]]);
        expect([$("#toast")?.textContent, $(`${row(9101)} [data-leaves]`)?.textContent]).toEqual(["Notice given", "Leaves in 24:00while this app is open on one of your devices"]);
        expect(rows()[0][2]).toEqual([]);
        // the clock moves on: what is left is drawn from the notice's end and the clock
        hooks.advance(3_600 + 90);
        await tab("balances");
        await tab("lending");
        expect($(`${row(9101)} [data-leaves]`)?.textContent).toMatch(/^Leaves in 22:58/);
        // the one that does not earn is cancelled at once
        await press('[data-lcancel="9102"]', 800);
        expect(cancelled.mock.calls).toEqual([[9102n]]);
        expect([$("#toast")?.textContent, rows().map((r) => r[0])]).toEqual(["Order cancelled", ["9101"]]);
        // at the notice's end the plugin's cancel has gone: the order is not there
        hooks.advance(86_400);
        await act(async () => void (await hooks.tick()));
        expect($("#acct .empty")?.textContent).toBe("No lending orders");
    });
    it("what is left of a notice counts down by itself, a minute at a time, with nothing read for it", async () => {
        // (the clock runs here, and the market stands still; the toast has gone before the count: nothing else draws the page again)
        await page("open=margin,exit_queue,borrow,lend&atab=lending");
        await press('[data-notice="9101"]', 2_600);
        expect($("#toast")).toBeNull();
        const read = vi.spyOn(hooks, "lending");
        // 61 seconds are left
        hooks.advance(Number($(`${row(9101)} [data-leaves]`)!.getAttribute("data-leaves")) - hooks.now() - 61);
        await tab("balances");
        await tab("lending");
        expect($(`${row(9101)} [data-leaves]`)?.textContent).toMatch(/^Leaves in 00:01/);
        const calls = read.mock.calls.length;
        await act(async () => void (await new Promise((r) => setTimeout(r, 4_300))));
        expect($(`${row(9101)} [data-leaves]`)?.textContent).toMatch(/^Leaves in 00:00/);
        expect(read.mock.calls.length).toBe(calls);
    }, 15_000);
    it("the page's one wake-up covers a notice's end: the plugin is called once the earliest notice has ended, and not before", async () => {
        let ticks = 0;
        await page("open=margin,exit_queue,borrow,lend&atab=lending", (h) => {
            const ends = h.now() + 2;
            const given: LendOrder = {
                id: 9101n, market: 1, side: "BUY", kind: "LEND", price: { m: 817, x: -7 }, remaining: 31_914_063n, claimable: 0n, open: true, expires: null, auto: "NONE",
                lendable: true, earning: true, interest: 0n, interest_paid: 0n, notice_ends: ends, plan: "LEAVE", plan_limit: null, plan_amount: null, plan_auto: "ARMED", free: false,
            }; // prettier-ignore
            // (with it: one whose notice is over and was asked about already, and one that ends an hour later)
            const over: LendOrder = { ...given, id: 9102n, notice_ends: h.now() - 5, plan_auto: "DUE", earning: false, free: true };
            const later: LendOrder = { ...given, id: 9103n, notice_ends: ends + 3_600 };
            vi.spyOn(h, "lending").mockImplementation(() => (handler) => (handler([over, given, later]), () => {}));
            vi.spyOn(h, "tick").mockImplementation(async () => (ticks++, false));
        });
        // (one call when the page opens, as in stage 1)
        expect(ticks).toBe(1);
        await act(async () => void (await new Promise((r) => setTimeout(r, 1_000))));
        expect(ticks).toBe(1);
        await act(async () => void (await new Promise((r) => setTimeout(r, 2_000))));
        expect(ticks).toBe(2);
    });
    it("Edit: away from the market, while the order earns, the button reads Give notice and the sheet says when the notice ends; the notice is sent with the plan to move, and the row says Moves", async () => {
        await page(OPEN + "&atab=lending");
        const moved = vi.spyOn(hooks, "move_lending_order"), noticed = vi.spyOn(hooks, "give_notice"); // prettier-ignore
        await press('[data-edit="9101"]');
        expect([$("#dlg h3")?.textContent, $<HTMLInputElement>("#e-price")?.value, $<HTMLInputElement>("#e-amt")?.value, $<HTMLButtonElement>("#ok")?.disabled, $("#ok")?.textContent]).toEqual(["Edit BTC/USD", "63828.13", "3191.4063", true, "Move"]);
        expect([$("#e-chip"), $("#e-r-ends")]).toEqual([null, null]);
        await type("#e-price", "63500");
        expect([$("#ok")?.textContent, $<HTMLButtonElement>("#ok")?.disabled, $("#e-chip")?.textContent, numbers($("#e-ends")?.textContent)]).toEqual(["Give notice", false, "● Earning", [4, 19, 30]]);
        await submit();
        expect(moved.mock.calls.length).toBe(0);
        const [id, plan] = noticed.mock.calls[0];
        // the amount is what its 3,191.4063 USD buy at the new price, 63,437.50
        expect([id, plan.kind, plan.auto, usd(plan.limit!).toFixed(2), plan.amount]).toEqual([9101n, "MOVE", false, "63500.00", 5_030_788n]);
        expect([$("#toast")?.textContent, $("#dlg"), $(`${row(9101)} [data-leaves]`)?.textContent]).toEqual(["Notice given", null, "Moves in 24:00"]);
    });
    it("Edit: toward the market the order is moved at once, whatever it earns; a move that would trade is refused in the sheet and nothing is sent", async () => {
        await page(OPEN + "&atab=lending");
        const moved = vi.spyOn(hooks, "move_lending_order"), noticed = vi.spyOn(hooks, "give_notice"); // prettier-ignore
        await press('[data-edit="9101"]');
        await type("#e-price", "64500");
        await submit(50);
        expect([$("#dmsg")?.textContent, $("#e-chip"), moved.mock.calls.length + noticed.mock.calls.length]).toEqual(["This price would trade now", null, 0]);
        await type("#e-price", "63910");
        expect([$("#ok")?.textContent, $("#e-r-ends"), $("#e-chip")?.textContent]).toEqual(["Move", null, "● Earning"]);
        await submit();
        // 3,191.4063 USD at 63,906.25
        expect(moved.mock.calls.map(([id, limit, amount]) => [id, usd(limit).toFixed(2), amount])).toEqual([[9101n, "63910.00", 4_993_887n]]);
        expect(noticed.mock.calls.length).toBe(0);
        expect([$("#toast")?.textContent, $("#dlg"), $(row(9101))]).toEqual(["Moved", null, null]);
        expect(all("#acct tbody tr").map((r) => r.children[1].textContent?.slice(0, 9))).toEqual(["63,906.25", "62,812.50"]);
        // the far order does not earn: away from the market too it moves at once, and the sheet says it would not earn there
        await press('[data-edit="9102"]');
        await type("#e-price", "62000");
        expect([$("#ok")?.textContent, $("#e-chip")?.textContent]).toEqual(["Move", "▲ Not earning at this price"]);
    });
    it("a notice over with nothing sent: the row asks; a plan to move sends that move, a plan to leave the cancel", async () => {
        await page(OPEN + "&atab=lending");
        // (63,500 USD a BTC, in atoms of each)
        const limit = { quote: 635n, base: 100n };
        await act(async () => void (await hooks.give_notice(9101n, { kind: "MOVE", limit, amount: 5_030_788n, auto: false })));
        hooks.advance(86_400);
        await act(async () => void (await hooks.tick()));
        expect(rows()[0]).toEqual(["9101", "○ Not earning", ["Notice over: move now?", "Edit"]]);
        const moved = vi.spyOn(hooks, "move_lending_order"), cancelled = vi.spyOn(hooks, "cancel"); // prettier-ignore
        await press('[data-movenow="9101"]', 400);
        expect(moved.mock.calls).toEqual([[9101n, limit, 5_030_788n]]);
        expect([$("#toast")?.textContent, $(row(9101))]).toEqual(["Moved", null]);
        // the moved order earns again: notice with a plan to leave that the person did not permit
        const again = String(rows()[0][0]);
        await act(async () => void (await hooks.give_notice(BigInt(again), { kind: "LEAVE", limit: null, amount: null, auto: false })));
        hooks.advance(86_400);
        await act(async () => void (await hooks.tick()));
        expect(rows()[0]).toEqual([again, "○ Not earning", ["Notice over: take the order back?"]]);
        await press(`[data-takeback="${again}"]`, 800);
        expect(cancelled.mock.calls).toEqual([[BigInt(again)]]);
        expect([$("#toast")?.textContent, rows().map((r) => r[0])]).toEqual(["Order cancelled", ["9102"]]);
    });
    it("interest: what an order earned is said in its row and collected there; in Open orders a lend order has no time of its own, and its Cancel is refused in a person's words while it earns", async () => {
        await page(OPEN + "&atab=lending");
        await act(async () => hooks.elapse(86_400));
        const earned = ((await first(hooks.lending(1))) as LendOrder[])[0].interest;
        expect(earned).toBeGreaterThan(1_000n);
        const text = (Number(earned) / 1e4).toFixed(4).replace(/0+$/, "");
        expect([$('[data-lcollect="9101"]')?.textContent, $('[data-earned="9102"]')?.textContent, $('[data-lcollect="9102"]')]).toEqual([`Collect ${text} USD`, "0 USD", null]);
        const claimed = vi.spyOn(hooks, "claim");
        await press('[data-lcollect="9101"]', 400);
        expect(claimed.mock.calls).toEqual([[9101n]]);
        expect([$("#toast")?.textContent, $('[data-lcollect="9101"]'), $('[data-earned="9101"]')?.textContent]).toEqual(["Collected", null, `${text} USD`]);
        await tab("orders");
        expect([$('[data-expires="9101"]'), $('[data-expires-n="9101"]'), $('[data-expires="9107"]') !== null]).toEqual([null, null, true]);
        await press('[data-cancel="9101"]', 800);
        expect([$("#toast")?.textContent, $('[data-cancel="9101"]') !== null]).toEqual(["Give notice first", true]);
    });
    it("the depth chart where lending is open: the plugin's picture at one of its four spans, asked again at the span chosen", async () => {
        const asked: unknown[][] = [];
        await page(OPEN, (h) => {
            const real = h.depth.bind(h);
            vi.spyOn(h, "depth").mockImplementation((market, span) => (asked.push([market, span]), real(market, span)));
        });
        // (the Price chart shows: nothing is asked yet)
        expect(asked).toEqual([]);
        await press("#mode button:nth-child(2)");
        expect(texts("#zooms button")).toEqual(["2%", "10%", "50%", "200%"]);
        expect($('#zooms [aria-pressed="true"]')?.textContent).toBe("10%");
        expect(asked).toEqual([[1, 100_000]]);
        await press("#zooms button:nth-child(4)");
        expect(asked).toEqual([[1, 100_000], [1, 2_000_000]]); // prettier-ignore
        await press("#zooms button:nth-child(1)");
        expect(asked[2]).toEqual([1, 20_000]);
        // another chart: nothing more is asked
        await press("#mode button:nth-child(1)");
        expect(asked.length).toBe(3);
    });
});
