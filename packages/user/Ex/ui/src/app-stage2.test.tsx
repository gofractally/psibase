// @vitest-environment happy-dom
// STAGE 2 on the page, over the dummy hooks: a view is drawn where its part is open in the market shown, and not
// otherwise; what it sends is the contract's intent; a refusal is said. (The walk, e2e/ex-mock.mjs, presses the
// real thing in two engines.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Dummy } from "./hooks-dummy";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
let doc: Document;
let hooks: Dummy;
async function page(query: string) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query);
    vi.resetModules();
    const { App } = await import("./app");
    hooks = (await import("#hooks")).hooks as Dummy;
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
