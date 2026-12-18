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
    it("nobody signed in: the form offers Sign in and the account shows nothing of anybody", async () => {
        const doc = await page("show=signedout");
        expect(doc.querySelector("#go")?.textContent).toBe("Sign in");
        expect(doc.querySelectorAll("#acct tr").length).toBe(0);
        expect(doc.querySelector("#avail")?.textContent).toBe("—");
    });
});
