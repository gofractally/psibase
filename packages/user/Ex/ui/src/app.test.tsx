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
    it("nobody signed in: the form offers Sign in and the account shows nothing of anybody", async () => {
        const doc = await page("show=signedout");
        expect(doc.querySelector("#go")?.textContent).toBe("Sign in");
        expect(doc.querySelectorAll("#acct tr").length).toBe(0);
        expect(doc.querySelector("#avail")?.textContent).toBe("—");
    });
});
