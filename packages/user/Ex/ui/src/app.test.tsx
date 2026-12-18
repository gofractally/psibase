// @vitest-environment happy-dom
// The page over the dummy hooks, in a DOM without a browser: what is on it
// with the `stage2` switch off and on, and that a typed price is answered
// with where it rests. (The walk, e2e/ex-mock.mjs, presses the real thing.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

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
const texts = (doc: Document, selector: string) => [...doc.querySelectorAll(selector)].map((e) => e.textContent?.replace(/\d+$/, "").trim());
const type = async (input: HTMLInputElement, text: string) => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};

describe("the page", () => {
    it("stage 1: spot, the pool and its shares; nothing of margin, lending or stops", async () => {
        const doc = await page("");
        expect(doc.querySelector("#pair")?.textContent).toBe("BTC/USD");
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market"]);
        expect(texts(doc, "#kind option")).toEqual(["Standard", "Post only"]);
        expect(texts(doc, "#atabs button")).toEqual(["Open orders", "Balances", "History", "Pool"]);
        expect(doc.querySelector("#modes")).toBeNull();
        expect(doc.querySelector("#marginbox")).toBeNull();
        expect((doc.querySelector("#expires") as HTMLSelectElement).value).toBe("none");
        expect((doc.querySelector("#expires") as HTMLSelectElement).selectedOptions[0]?.textContent).toBe("Until cancelled");
        expect(doc.querySelectorAll("#acct tr[data-mark]").length).toBe(4);
        expect(doc.querySelector("#go")?.textContent).toBe("Buy BTC");
    });
    it("the one switch on: margin, lending, stops and the rate are there", async () => {
        const doc = await page("stage2=on");
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Rate", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market", "Stop"]);
        expect(texts(doc, "#kind option")).toEqual(["Standard", "Post only", "Lend"]);
        expect(texts(doc, "#atabs button")).toEqual(["Open orders", "Balances", "Lending", "History", "Pool"]);
        expect(texts(doc, "#modes button")).toEqual(["Spot", "Margin"]);
        expect(doc.querySelectorAll("#acct tr[data-stop]").length).toBe(1);
    });
    it("any price typed is made a number as it is typed and answered with where it rests", async () => {
        const doc = await page("");
        const price = doc.querySelector("#price") as HTMLInputElement;
        await type(price, "63,900.12349x");
        expect(price.value).toBe("63900.1234");
        expect(doc.querySelector("#rests")?.textContent).toBe("63,828.125");
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.001");
        expect(doc.querySelector("#msg")?.textContent).toBe("Minimum 0.001224 BTC at this price");
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.01");
        expect(doc.querySelector("#msg")?.textContent).toBe("");
        expect(doc.querySelector("#est")?.textContent).toBe("638.2813 USD");
    });
    it("an order with a time says the app cancels it then, in the contract's words; the person withdraws that on the open order and the row asks", async () => {
        const doc = await page("");
        const when = (id: string) => doc.querySelector(`#acct [data-expires="${id}"]`) as HTMLButtonElement;
        // (the dummy's order 9102 has a time and the person's permission; 9101 has no time)
        expect(when("9102").textContent).toMatch(/^cancels at \d\d-\d\d \d\d:\d\dwhile this app is open on one of your devices$/);
        expect(when("9101").textContent).toBe("Until cancelled");
        await act(async () => when("9102").click());
        const then = doc.querySelector("#e-then") as HTMLSelectElement;
        expect([then.value, doc.querySelector("#e-while")?.textContent]).toEqual(["cancel", "while this app is open on one of your devices"]);
        await act(async () => {
            then.value = "ask";
            then.dispatchEvent(new Event("change", { bubbles: true }));
        });
        expect(doc.querySelector("#e-while")).toBeNull();
        await act(async () => (doc.querySelector("#dlg form") as HTMLFormElement).requestSubmit());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect(when("9102").textContent).toMatch(/^asks at \d\d-\d\d \d\d:\d\d$/);
        // and given again, by the same sheet
        await act(async () => when("9102").click());
        expect((doc.querySelector("#e-then") as HTMLSelectElement).value).toBe("ask");
    });
    it("an order seen past its time is handed to the plugin in the page's own call, once, and on no timer", async () => {
        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
        try {
            // (the dummy's order 9107 is cancelled 2 s from now; 9101 asks 3 s from now)
            const doc = await page("show=expiring");
            const { hooks } = await import("#hooks");
            const tick = vi.spyOn(hooks, "tick");
            const when = (id: string) => doc.querySelector(`#acct [data-expires="${id}"]`);
            // The page's one wake-up, at the earliest time: the order with the permission goes.
            await act(async () => void (await vi.advanceTimersByTimeAsync(2_300)));
            expect([tick.mock.calls.length, when("9107"), when("9101")?.textContent?.slice(0, 7)]).toEqual([1, null, "asks at"]);
            // The next one: the other order is past its time, and the row asks. Seeing it due, the page calls once more.
            await act(async () => void (await vi.advanceTimersByTimeAsync(1_300)));
            expect(when("9101")?.textContent).toBe("Expired: cancel?");
            expect(tick.mock.calls.length).toBe(3);
            // Once for what it saw: not again when the orders change otherwise, and never by itself.
            await act(async () => {
                const cancelled = hooks.cancel(9110n);
                await vi.advanceTimersByTimeAsync(1_000);
                await cancelled;
            });
            expect([when("9110"), when("9101")?.textContent, tick.mock.calls.length]).toEqual([null, "Expired: cancel?", 3]);
            await act(async () => void (await vi.advanceTimersByTimeAsync(600_000)));
            expect(tick.mock.calls.length).toBe(3);
        } finally {
            vi.useRealTimers();
        }
    });
    it("the history says what the person paid: one line a trade, at the average of the match, never an order's own price nor the tape's", async () => {
        const doc = await page("");
        const { hooks } = await import("#hooks");
        const { first, rowsOf } = await import("./lib/history");
        const { prices } = await import("./view");
        const { gridRatio } = await import("./lib/price");
        // A buy order a little under the best offer: part of it trades, and the rest of it rests at its own price.
        const market = (await first(hooks.market(1)))!;
        const offer = gridRatio(market.best_ask!), limit = { quote: offer.quote * 9999n, base: offer.base * 10000n }; // prettier-ignore
        await act(async () => void (await hooks.place_limit({ market: 1, mode: "SPOT", side: "BUY", amount: 30_000_000n, limit, kind: "STANDARD", expires: null, auto: false })));
        const [line] = rowsOf(await first(hooks.history(null, null, null, 1, null)));
        // ONE line of it: the trade, with the order that rests as its detail.
        expect([line.what, line.order !== null, line.price !== null, line.legs > 1, line.avg]).toEqual(["FILL", true, true, true, { quote: line.quote, base: line.base }]);
        // (somebody's trade after hers: the market's last price is no longer her own)
        await act(async () => void (await hooks.take(1, "SELL", 20_000_000n, { quote: 1n, base: 1_000_000n }, 0n)));
        await act(async () => [...doc.querySelectorAll("#atabs button")].find((b) => b.textContent?.startsWith("History"))!.dispatchEvent(new MouseEvent("click", { bubbles: true })));
        const row = doc.querySelector(`#acct tr[data-seq="${line.seq}"]`)!;
        const cell = row.querySelector("[data-price]")!;
        const px = prices(market), after = (await first(hooks.market(1)))!; // prettier-ignore
        // Her price: the average, by the one text function. (The order's own price and the tape's are other figures.)
        const [average, own, reached] = [px.text(px.ratio(line.avg!)), px.grid(line.price!), px.text(px.ratio(after.last!))];
        expect(new Set([average, own, reached]).size).toBe(3);
        expect(cell.textContent).toBe(average);
        expect(cell.getAttribute("title")).toBe(`Order price ${own}`);
        expect(row.textContent).toContain("Bought");
        // A line that is no trade has no price of the person's: an order placed says its own price as a detail only.
        const placed = rowsOf(await first(hooks.history(null, ["PLACE"], null, 1, null)))[0];
        const other = doc.querySelector(`#acct tr[data-seq="${placed.seq}"] [data-price]`)!;
        expect([placed.avg, other.textContent, other.getAttribute("title")?.startsWith("Order price ")]).toEqual([null, "—", true]);
    });
    it("placing with a time, or a stop, says in the form what the app will do then; a stop's row says it in the contract's words", async () => {
        const doc = await page("stage2=on");
        expect(doc.querySelector("#exp-does")).toBeNull();
        const expires = doc.querySelector("#expires") as HTMLSelectElement;
        await act(async () => {
            expires.value = "3600";
            expires.dispatchEvent(new Event("change", { bubbles: true }));
        });
        expect(doc.querySelector("#exp-does")?.textContent).toMatch(/^cancels at \d{4}-\d\d-\d\d \d\d:\d\d while this app is open on one of your devices$/);
        // (the dummy's stop s311: a sell stop of this device, armed)
        expect(doc.querySelector('#acct [data-does="s311"]')?.textContent).toBe("sells when the price reaches 61,000.00while this app is open on this device");
        await act(async () => (doc.querySelectorAll(".types button")[2] as HTMLButtonElement).click());
        await type(doc.querySelector("#price") as HTMLInputElement, "61000");
        // (the form opens on Buy)
        expect(doc.querySelector("#stop-does")?.textContent).toBe("buys when the price reaches 61,000.00 while this app is open on this device");
    });
    it("the wallet must ask first: the sheet stays and says so, and ONE button hands what the receipt carried to the hooks", async () => {
        const doc = await page("state=needs-user");
        const opened: string[] = [];
        (globalThis as unknown as { exMock: { open_wallet(ask: string): void } }).exMock.open_wallet = (ask) => void opened.push(ask);
        await act(async () => (doc.querySelector('#atabs [data-atab="balances"]') as HTMLButtonElement).click());
        await act(async () => (doc.querySelector('#acct tr[data-token="2"] [data-fund="deposit"]') as HTMLButtonElement).click());
        await type(doc.querySelector("#d-amt") as HTMLInputElement, "100");
        await act(async () => (doc.querySelector("#dlg form") as HTMLFormElement).requestSubmit());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        const offered = [...doc.querySelectorAll("#dmsg button")] as HTMLButtonElement[];
        expect([doc.querySelector("#dmsg")?.firstChild?.textContent, offered.map((b) => b.textContent), doc.querySelectorAll("#dmsg a").length]).toEqual(["Approve in your wallet", ["Open wallet"], 0]);
        expect(opened).toEqual([]);
        await act(async () => offered[0].click());
        // (the page builds no address: what it hands on is the receipt's own `ask`, whatever that is)
        expect(opened).toEqual(["https://wallet.mock.invalid/approve?app=ex&token=2"]);
        expect((doc.querySelector("#d-amt") as HTMLInputElement).value).toBe("100");
        // the same where no sheet is open (the read grant): the word under the page carries the button
        const under = [...doc.querySelectorAll("#toast button")] as HTMLButtonElement[];
        expect([under.map((b) => b.textContent), doc.querySelectorAll("#toast a").length]).toEqual([["Open wallet"], 0]);
        // (That a press REACHES this button is the style sheet's doing, which this DOM does not compute: the node walk
        // presses it where it is drawn, e2e/ex-walk.mjs "Show wallet".)
        await act(async () => under[0].click());
        expect(opened.length).toBe(2);
        expect(opened[1]).toBe(opened[0]);
    });
    it("in a sheet, Show's answer is said in the sheet (the word at the foot of the page is under it), and the sheet comes back as it stood after the wallet's page", async () => {
        let doc = await page("state=needs-user&show=nowallet");
        const mock = () => (globalThis as unknown as { exMock: { open_wallet(ask: string): void } }).exMock;
        const opened: string[] = [];
        mock().open_wallet = (ask) => void opened.push(ask);
        await act(async () => (doc.querySelector('#atabs [data-atab="balances"]') as HTMLButtonElement).click());
        await act(async () => (doc.querySelector('#acct tr[data-token="2"] [data-fund="deposit"]') as HTMLButtonElement).click());
        await type(doc.querySelector("#d-amt") as HTMLInputElement, "12.5");
        await act(async () => (doc.querySelector("#d-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        const offered = [...doc.querySelectorAll("#dlg #dmsg button")] as HTMLButtonElement[];
        expect([doc.querySelector("#dmsg")?.firstChild?.textContent, offered.map((b) => b.textContent)]).toEqual(["Approve in your wallet", ["Open wallet"]]);
        // The person goes to the wallet's page: the sheet is kept for this tab ...
        await act(async () => offered[0].click());
        expect(opened.length).toBe(1);
        await act(async () => root?.unmount());
        // ... and the page, loaded anew when they are back, opens it as it stood. Once: loaded again, it does not.
        doc = await page("state=needs-user&show=nowallet");
        expect(doc.querySelector("#dlg h3")?.textContent).toBe("Deposit USD");
        expect((doc.querySelector("#d-amt") as HTMLInputElement).value).toBe("12.5");
        await act(async () => root?.unmount());
        doc = await page("state=needs-user&show=nowallet");
        expect(doc.querySelector("#dlg")).toBeNull();
    });
    it("back from the wallet's page for the read the page asks again by itself, once: the figures show with no second press; no other load asks, nor one after a visit for a payment", async () => {
        const tick = () => act(async () => new Promise((r) => setTimeout(r, 0)));
        const under = (doc: Document) => [...doc.querySelectorAll("#toast button")] as HTMLButtonElement[];
        const show = async (doc: Document) => {
            await act(async () => (doc.querySelector("#readwallet") as HTMLButtonElement).click());
            await tick();
        };
        let doc = await page("state=needs-user&show=nowallet&atab=balances");
        await tick();
        // (Nothing was asked by the page itself: the first press is the wallet's first asking, answered with its page.)
        await show(doc);
        expect(under(doc).map((b) => b.textContent)).toEqual(["Open wallet"]);
        // The person goes to the wallet's page (the mock takes the read as allowed there) ...
        await act(async () => under(doc)[0].click());
        await act(async () => root?.unmount());
        // ... and back, the page loaded anew shows what is in the wallet: nothing to press, nothing said.
        doc = await page("state=needs-user&show=nowallet&atab=balances");
        await tick();
        expect(doc.querySelector("#acct tr[data-token]")).not.toBeNull();
        expect(doc.querySelector("#readwallet")).toBeNull();
        expect(doc.querySelector("#toast")).toBeNull();
        await act(async () => root?.unmount());
        // ONCE: loaded again the page asks nothing, so a press is again the wallet's first asking.
        doc = await page("state=needs-user&show=nowallet&atab=balances");
        await tick();
        await show(doc);
        expect(under(doc).map((b) => b.textContent)).toEqual(["Open wallet"]);
        // A VISIT FOR A PAYMENT is no reason to ask for the read: back from it the page asks nothing.
        await act(async () => (doc.querySelector('#acct tr[data-token="2"] [data-fund="deposit"]') as HTMLButtonElement).click());
        await type(doc.querySelector("#d-amt") as HTMLInputElement, "5");
        await act(async () => (doc.querySelector("#dlg form") as HTMLFormElement).requestSubmit());
        await tick();
        await act(async () => (doc.querySelector("#dmsg button") as HTMLButtonElement).click());
        await act(async () => root?.unmount());
        doc = await page("state=needs-user&show=nowallet&atab=balances");
        await tick();
        expect(doc.querySelector("#dlg h3")?.textContent).toBe("Deposit USD");
        await show(doc);
        expect(under(doc).map((b) => b.textContent)).toEqual(["Open wallet"]);
    });
    it("a history that could not be read is marked Not available with the one way to ask again, and why is behind Details; an answer with no rows says none", async () => {
        const { UNREAD_WORDS } = await import("./hooks-dummy");
        let doc = await page("show=unread&atab=history");
        const mock = (globalThis as unknown as { exMock: { refresh(): void } }).exMock;
        expect(doc.querySelector("#acct #unread .badge.off")?.textContent).toBe("Not available");
        expect(doc.querySelector("#acct")?.textContent).not.toContain("No history");
        // (What the node said is plumbing: behind Details, and not on the panel.)
        expect(doc.querySelector("#acct")?.textContent).not.toContain(UNREAD_WORDS);
        expect(doc.querySelector("#detailtext")?.textContent).toContain(`history could not be read: ${UNREAD_WORDS}`);
        const refresh = vi.spyOn(mock, "refresh");
        await act(async () => (doc.querySelector("#acct #reread") as HTMLButtonElement).click());
        expect(refresh).toHaveBeenCalledTimes(1);
        await act(async () => root?.unmount());
        // An answer that came, with no rows: none. Nothing of "not available", on the panel or behind Details.
        doc = await page("show=empty&atab=history");
        expect(doc.querySelector("#acct .empty")?.textContent).toBe("No history");
        expect(doc.querySelector("#unread")).toBeNull();
        expect(doc.querySelector("#detailtext")?.textContent).not.toContain("history could not be read");
    });
    it("a network with no market yet says so, with the one thing to do: a new market signed in, Sign in otherwise", async () => {
        let doc = await page("markets=none");
        expect(doc.querySelector("#nomarkets .empty")?.textContent).toBe("No marketsNew market");
        await act(async () => (doc.querySelector("#firstmarket") as HTMLButtonElement).click());
        expect(doc.querySelector("#dlg h3")?.textContent).toBe("New market");
        await act(async () => root?.unmount());
        doc = await page("markets=none&show=signedout");
        const mock = (globalThis as unknown as { exMock: { sign_in(): void } }).exMock;
        const signIn = vi.spyOn(mock, "sign_in");
        expect(doc.querySelector("#firstmarket")?.textContent).toBe("Sign in");
        await act(async () => (doc.querySelector("#firstmarket") as HTMLButtonElement).click());
        expect(signIn).toHaveBeenCalledTimes(1);
        expect(doc.querySelector("#dlg")).toBeNull();
    });
    it("nobody signed in: the form offers Sign in and the account shows nothing of anybody", async () => {
        const doc = await page("show=signedout");
        expect(doc.querySelector("#go")?.textContent).toBe("Sign in");
        expect(doc.querySelectorAll("#acct tr").length).toBe(0);
        expect(doc.querySelector("#avail")?.textContent).toBe("—");
    });
});
