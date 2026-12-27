// @vitest-environment happy-dom
// The page over the dummy hooks, in a DOM without a browser: what is on it
// with the `stage2` switch off and on, and that a typed price is answered
// with where it rests. (The walk, e2e/ex-mock.mjs, presses the real thing.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { readRows } from "./lib/rows";
import { fieldText, gridNumber, amount as written } from "./lib/num";
import { notDoneSaid, stopSentWords, stopStateWord } from "./view";

// THE DEVICE'S ZONE here is one where neither the hour nor the day is UTC's (+14 h): a time shown or read as UTC's is seen.
vi.hoisted(() => void (process.env.TZ = "Pacific/Kiritimati"));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
/** `before`: with the dummy hooks made and nothing drawn yet (what a page asks as it is drawn can be answered otherwise). */
async function page(query: string, before?: (mock: Dummy) => void) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query);
    vi.resetModules();
    const { App } = await import("./app");
    before?.((globalThis as unknown as { exMock: Dummy }).exMock);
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
/** The numbers a person reads in a time, whatever the device's words between them. */
const numbers = (text: string | null | undefined) => ((text ?? "").match(/\d+/g) ?? []).map(Number).sort((a, b) => a - b);
const type = async (input: HTMLInputElement, text: string) => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};

/** A token of the New market sheet is chosen as a person does it: its row is pressed, then the entry in the list under it. */
const pickToken = async (doc: Document, id: string, value: string) => {
    await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
    await act(async () => (doc.querySelector(`#${id}-list [data-v="${value}"]`) as HTMLButtonElement).click());
};
/** The token a row of the New market sheet has, by its number. */
const chosenToken = (doc: Document, id: string) => doc.querySelector(`#${id}`)?.getAttribute("data-v");
/** The two short names in the New market sheet's boxes. */
const shortNames = (doc: Document) => ["m-base-name", "m-quote-name"].map((id) => (doc.querySelector(`#${id}`) as HTMLInputElement | null)?.value ?? null);
/** The sheet's button, the reason in its message line, and whether it is off. */
const sheetSays = (doc: Document) => [doc.querySelector("#dlg #ok")?.textContent, doc.querySelector("#dlg #dmsg")?.textContent, (doc.querySelector("#dlg #ok") as HTMLButtonElement | null)?.disabled];
/** The market as the strip names it: its two tokens by their short names. */
const strip = (doc: Document) => [...doc.querySelectorAll("#pair .nm")].map((e) => e.textContent).join("/");
/** The strip is the one place of the page that writes each of the market's two handles whole. */
const handles = (doc: Document) => [...doc.querySelectorAll("#pair .hd")].map((e) => e.textContent);

/** The order form's Advanced fold is opened (pressed again: closed) as a person does it: by a press of its line. */
const fold = (doc: Document) => act(async () => (doc.querySelector("#adv") as HTMLButtonElement).click());

describe("the page", () => {
    it("stage 1: spot, the pool and its shares; nothing of margin, lending or stops", async () => {
        const doc = await page("");
        // (the market by its maker's two short names, each token's handle whole under its own)
        expect([strip(doc), handles(doc)]).toEqual(["BTC/USD", ["bridge-a.btc-main", "mybank.usd"]]);
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market"]);
        await fold(doc);
        expect(texts(doc, "#kind option")).toEqual(["Standard", "Post only"]);
        expect(texts(doc, "#atabs button")).toEqual(["Open orders", "Balances", "History", "Pool"]);
        expect(doc.querySelector("#modes")).toBeNull();
        expect((doc.querySelector("#expires") as HTMLSelectElement).value).toBe("none");
        expect((doc.querySelector("#expires") as HTMLSelectElement).selectedOptions[0]?.textContent).toBe("Until cancelled");
        expect(doc.querySelectorAll("#acct tr[data-mark]").length).toBe(4);
        // (as it opens the form has a price and no amount: its button asks for one)
        expect(doc.querySelector("#go")?.textContent).toBe("Enter an amount");
    });
    it("the one switch on: lending and stops are there, and nothing of margin (no Spot / Margin, no Positions tab); the chart has no Rate tab (the exchange keeps no history of the rate)", async () => {
        const doc = await page("stage2=on");
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market", "Stop"]);
        await fold(doc);
        expect(texts(doc, "#kind option")).toEqual(["Standard", "Post only", "Lend"]);
        expect(texts(doc, "#atabs button")).toEqual(["Open orders", "Balances", "Lending", "History", "Pool"]);
        expect(doc.querySelector("#modes")).toBeNull();
        expect(doc.querySelectorAll("#acct tr[data-stop]").length).toBe(1);
    });
    it("any price typed is made a number as it is typed and answered with where it rests", async () => {
        const doc = await page("");
        const price = doc.querySelector("#price") as HTMLInputElement;
        await type(price, "63,900.12349x");
        // (the number is 63900.1234; the field writes its thousands comma itself)
        expect(price.value).toBe("63,900.1234");
        expect(doc.querySelector("#rests")?.textContent).toBe("63,828.125");
        // Under the minimum of that price: the button says it while it is typed, and is off for as long. Nothing stands under it.
        const go = doc.querySelector("#go") as HTMLButtonElement;
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.001");
        expect([go.textContent, doc.querySelector("#msg")?.textContent, go.disabled]).toEqual(["Minimum 0.001224 BTC", "", true]);
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.01");
        expect([go.textContent, doc.querySelector("#msg")?.textContent, go.disabled]).toEqual(["Buy BTC", "", false]);
        expect(doc.querySelector("#est")?.textContent).toBe("638.2813 USD");
        // A PRICE IS WRITTEN ONE WAY IN THE FORM: where the order rests has the marks, and at least the places, that
        // "Fills to" and every other price of the page have. (The plugin's own text of it has neither: "63750".)
        await type(doc.querySelector("#amount") as HTMLInputElement, "");
        await type(price, "63800");
        expect([(await first(mockOf().parse_price(1, "BUY", "63800")))?.shown, doc.querySelector("#rests")?.textContent]).toEqual(["63750", "63,750.00"]);
        // An order that trades in part and rests with what is left is at ONE price, the grid price under the figure
        // typed (64,500 is none): it fills to that price and no further, and rests there. Both lines say that price,
        // the one as the other, and neither says the figure typed.
        await type(price, "64500");
        await type(doc.querySelector("#amount") as HTMLInputElement, "10");
        await until(() => !!doc.querySelector("#fills") && !!doc.querySelector("#rests"));
        expect([doc.querySelector("#fills")?.textContent, doc.querySelector("#rests")?.textContent]).toEqual(["64,453.125", "64,453.125"]);
    });
    it("the Total of an order that is not nought never reads 0, and never says more than the amount at its price", async () => {
        const doc = await page("");
        const total = () => (doc.querySelector("#total") as HTMLInputElement).value;
        await type(doc.querySelector("#price") as HTMLInputElement, "65000");
        // 0.00000001 BTC at 65,000 is 0.00065 USD: of the four places USD has, cut, 0.0006. (The fault: "0", at the price's two places.)
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.00000001");
        expect(total()).toBe("0.0006");
        // 0.0123 BTC at 65,000.79 is 799.509717 USD: 799.5 where a total of that size is read with two places, never 799.51.
        await type(doc.querySelector("#price") as HTMLInputElement, "65000.79");
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.0123");
        expect(total()).toBe("799.5");
        // (the price changed under an amount that stands: the same rule)
        await type(doc.querySelector("#price") as HTMLInputElement, "65000.89");
        expect(total()).toBe("799.51");
        await type(doc.querySelector("#amount") as HTMLInputElement, "");
        expect(total()).toBe("");
    });
    it("the spot form's You pay, You get and Fee name their token as every line of the page does: by its coin and its name, once", async () => {
        const doc = await page("");
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        /** What a line's figure says of its token: how many tokens, how many coins, the name, and how often the name is written in the cell. */
        const names = (id: string) => {
            const cell = doc.querySelector(id)!, name = cell.querySelector(".tok .nm")?.textContent ?? "";
            return [cell.querySelectorAll(".tok").length, cell.querySelectorAll(".tok .coin").length, name, name ? cell.textContent!.split(name).length - 1 : 0, /\d/.test(cell.textContent ?? "")];
        };
        await act(async () => (doc.querySelector(".types button:nth-child(2)") as HTMLButtonElement).click());
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.01");
        await until(() => /\d/.test(doc.querySelector("#est")?.textContent ?? "") && /\d/.test(doc.querySelector("#fee")?.textContent ?? ""));
        // (a purchase pays, and is charged, in USD)
        expect([doc.querySelector("#l-est")?.textContent, names("#est"), names("#fee")]).toEqual(["You pay", [1, 1, "USD", 1, true], [1, 1, "USD", 1, true]]);
        // (a sale gets USD and is charged in BTC)
        await act(async () => (doc.querySelector(".sides .s") as HTMLButtonElement).click());
        await until(() => doc.querySelector("#l-est")?.textContent === "You get" && /\d/.test(doc.querySelector("#est")?.textContent ?? "") && /\d/.test(doc.querySelector("#fee")?.textContent ?? ""));
        expect([doc.querySelector("#l-est")?.textContent, names("#est"), names("#fee")]).toEqual(["You get", [1, 1, "USD", 1, true], [1, 1, "BTC", 1, true]]);
    });
    it("a market order is held by the exchange's least alone, and the button says that figure: what a limit order's minimum would refuse is sold; under the least, the minimum of the token paid with is the off button's words and nothing is sent", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        const press = (selector: string) => act(async () => (doc.querySelector(selector) as HTMLButtonElement).click());
        const said = (selector: string) => doc.querySelector(selector)?.textContent ?? "";
        const amount = doc.querySelector("#amount") as HTMLInputElement, btc = async () => readRows(await first(mock.balances([3])))[0].spot; // prettier-ignore
        // 0.0005 BTC: A LIMIT ORDER of it is under the minimum of its price (one grid position, some 0.0015 BTC), and the button says that minimum.
        const go = doc.querySelector("#go") as HTMLButtonElement;
        await press(".sides .s");
        await type(amount, "0.0005");
        await until(() => go.disabled);
        expect([said("#go"), said("#msg")]).toEqual([expect.stringMatching(/^Minimum 0\.001\d+ BTC$/), ""]);
        // AT THE MARKET the exchange takes it (it hands over more than 0.0001 BTC): nothing is said against it, and it is sold.
        await press(".types button:nth-child(2)");
        await until(() => /\d/.test(said("#est")));
        expect([said("#go"), said("#msg"), go.disabled]).toEqual(["Sell BTC", "", false]);
        const before = await btc();
        await press("#go");
        await until(() => said("#toast").startsWith("Sold") || said("#msg") !== "");
        expect([said("#msg"), said("#toast")]).toEqual(["", "Sold 0.0005 BTC"]);
        const paid = before - (await btc()); // (the amount and its fee)
        expect([paid > 50_000n, paid < 50_100n]).toEqual([true, true]);
        // 0.00005 BTC and its fee are under the least, 10,000 of BTC's smallest units: the button says the figure while it is
        // typed, and is off for as long. There is nothing to press, and nothing is sent.
        const sent = vi.spyOn(mock, "take");
        await type(amount, "0.00005");
        await until(() => go.disabled);
        expect([said("#go"), said("#msg"), go.disabled]).toEqual(["Minimum 0.0001 BTC", "", true]);
        const held = await btc();
        await press("#go");
        expect([said("#go"), sent.mock.calls.length, await btc()]).toEqual(["Minimum 0.0001 BTC", 0, held]);
        // A PURCHASE PAYS IN USD: its least is one dollar (10,000 of USD's smallest units), said in USD.
        await press(".sides .b");
        await type(amount, "0.00001");
        await until(() => go.disabled);
        expect([said("#go"), said("#msg"), go.disabled]).toEqual(["Minimum 1 USD", "", true]);
        await type(amount, "0.00002");
        await until(() => /\d/.test(said("#est")) && !go.disabled);
        expect([said("#go"), said("#msg"), go.disabled, /^≈ 1\.\d+ USD$/.test(said("#est"))]).toEqual(["Buy BTC", "", false, true]);
    });
    it("an order with a time says the app cancels it then, while Exchange is open on this device; the row says the device's time", async () => {
        const doc = await page("");
        const when = (id: string) => doc.querySelector(`#acct [data-expires="${id}"]`) as HTMLButtonElement;
        // (the dummy's order 9102 has a time; 9101 has none)
        // Its time is 21 Dec 2026 15:30 UTC: on this device, the 22nd at 5:30. The row says the device's.
        expect(when("9102").textContent).toMatch(/^cancels at \D*\d.*while Exchange is open on this device$/);
        expect(numbers(when("9102").textContent)).toEqual([5, 22, 30]);
        expect(numbers(when("9102").getAttribute("title"))).toEqual([5, 22, 30, 2026]);
        expect(when("9101").textContent).toBe("Until cancelled");
    });
    // NO ORDER HAS A CHOICE OF ITS OWN. The sheet of an order's time has the time and nothing to choose beside it
    // ("At that time: Cancel the order / Ask me" left): it says what the order does then, by the person's switch, in
    // the row's words, and every time it sets carries the order's permission.
    it("the sheet of an order's time has no choice of its own: it says what the order does then, and sets the time with the order's permission", async () => {
        const doc = await page(""), set = vi.spyOn(mockOf(), "set_expiry"); // prettier-ignore
        await act(async () => (doc.querySelector('#acct [data-expires="9102"]') as HTMLButtonElement).click());
        expect([doc.querySelector("#e-then"), doc.querySelectorAll("#dlg select").length, doc.querySelector("#dlg")?.textContent?.includes("At that time")]).toEqual([null, 1, false]);
        expect(doc.querySelector("#e-does")?.textContent).toMatch(/^cancels at \D*\d.* while Exchange is open on this device$/);
        await act(async () => (doc.querySelector("#dlg form") as HTMLFormElement).requestSubmit());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([set.mock.calls.map((call) => [call[0], call[2]]), doc.querySelector("#toast")?.textContent]).toEqual([[[9102n, true]], "Time set"]);
    });
    it("with the person's switch off the same sheet says the order asks at its time, and still sets the time with the order's permission: the switch decides, not the order", async () => {
        const doc = await page("background=off"), set = vi.spyOn(mockOf(), "set_expiry"); // prettier-ignore
        const when = () => doc.querySelector('#acct [data-expires="9102"]') as HTMLButtonElement;
        /** It asks at a time, and says nothing of going by itself. */
        const asks = (text: string | null | undefined) => [/^asks at \D*\d/.test(text ?? ""), (text ?? "").includes("while")];
        expect(asks(when().textContent)).toEqual([true, false]);
        await act(async () => when().click());
        // (the one question's button is not in the sheet: the list under it has it once the time is set)
        expect([...asks(doc.querySelector("#e-does")?.textContent), doc.querySelectorAll("#dlg [data-allow]").length]).toEqual([true, false, 0]);
        await act(async () => (doc.querySelector("#dlg form") as HTMLFormElement).requestSubmit());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect(set.mock.calls.map((call) => call[2])).toEqual([true]);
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
    /** Cancel all, as the tests below press and read it. (The dummy does a thing a moment later: `pass` lets the moment go by.) */
    const cancelAll = (doc: Document) => {
        const pass = (make: () => unknown) =>
            act(async () => {
                make();
                await vi.advanceTimersByTimeAsync(1_000);
            });
        const button = () => doc.querySelector("#cancelall") as HTMLButtonElement | null;
        return {
            pass,
            button,
            press: () => pass(() => button()!.click()),
            rows: () => doc.querySelectorAll("#acct tr[data-mark]").length,
            note: () => doc.querySelector("#cancelmore")?.textContent ?? null,
            toast: () => doc.querySelector("#toast")?.textContent ?? null,
        };
    };
    const MORE = "More orders are still open. Press Cancel all again.";
    it("Cancel all with more orders than one press cancels says that more are still open and offers the same press again, of that market only", async () => {
        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
        try {
            const doc = await page("");
            const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
            const { parsePrice } = await import("./lib/price");
            const { pass, press, button, rows, note, toast } = cancelAll(doc);
            const market = async (id: number) => {
                await act(async () => (doc.querySelector("#pick") as HTMLButtonElement).click());
                await act(async () => (doc.querySelector(`button.row[data-mk="${id}"]`) as HTMLButtonElement).click());
            };
            // (the dummy's person has three orders of BTC/USD and one of another market) Thirty more of BTC/USD: 33 there.
            for (let i = 0; i < 30; i++) await pass(() => mock.place_limit({ market: 1, mode: "SPOT", side: "BUY", amount: 1_000_000n, limit: parsePrice("60000", 8, 4, "BUY")!, kind: "STANDARD", expires: null, auto: false }));
            expect([rows(), note()]).toEqual([34, null]);
            // 32 go. ONE of the market's is left: the page says so, and the press is there for it.
            await press();
            expect([rows(), note(), toast(), button()?.textContent]).toEqual([2, MORE, "Orders cancelled, more are still open", "Cancel all BTC/USD"]);
            // It is said of that market, and of no other.
            await market(2);
            expect([strip(doc), rows(), note()]).toEqual(["My ether/USD", 2, null]);
            await market(1);
            expect(note()).toBe(MORE);
            // The same press again: none is left there, and nothing more is said.
            await press();
            expect([rows(), note(), toast(), button()]).toEqual([1, null, "Orders cancelled", null]);
        } finally {
            vi.useRealTimers();
        }
    });
    it("what Cancel all said stands while those orders are open and no longer: it goes with the next answer, and with the orders, and an order placed after does not bring it back", async () => {
        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
        try {
            const doc = await page("");
            const { hooks } = await import("#hooks");
            const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
            const { parsePrice } = await import("./lib/price");
            const { pass, press, rows, note, toast } = cancelAll(doc);
            // THE ANSWER COMES BEFORE THE ORDERS MOVE (the plugin's receipt is before the service's event): played here by
            // answers the dummy's orders do not follow. (Each says DONE: the exchange's own answer of the cancel was handed.)
            const answer = vi.spyOn(hooks, "cancel_all");
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "a", refused: null, outcome: "DONE", more: true });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, MORE, "Orders cancelled, more are still open"]);
            // The next answer says none is left: the note goes at once, before the list has moved.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "b", refused: null, outcome: "DONE", more: false });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, null, "Orders cancelled"]);
            // An answer that says nothing of it (the plugin could not read) says nothing.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "c", refused: null, outcome: "DONE" });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, null, "Orders cancelled"]);
            // Said again; then the orders it was said of go one by one: with the last of them the note goes.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "d", refused: null, outcome: "DONE", more: true });
            await press();
            expect(note()).toBe(MORE);
            for (const id of [9101n, 9102n]) await pass(() => mock.cancel(id));
            expect([rows(), note()]).toEqual([2, MORE]);
            await pass(() => mock.cancel(9107n));
            expect([rows(), note()]).toEqual([1, null]);
            // An order placed after is not one of those.
            await pass(() => mock.place_limit({ market: 1, mode: "SPOT", side: "BUY", amount: 1_000_000n, limit: parsePrice("60000", 8, 4, "BUY")!, kind: "STANDARD", expires: null, auto: false }));
            expect([rows(), note()]).toEqual([2, null]);
        } finally {
            vi.useRealTimers();
        }
    });
    it("the history says what the person paid: one line a trade, at the average of the match, never the tape's price; a payout is a line with no price", async () => {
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
        // ONE line of it: the trade, which names the order it left resting.
        expect([line.what, line.order !== null, line.avg]).toEqual(["FILL", true, { quote: line.quote, base: line.base }]);
        // (another trade after it: the market's last price is no longer that trade's own)
        await act(async () => void (await hooks.take(1, "SELL", 20_000_000n, { quote: 1n, base: 1_000_000n }, 0n)));
        // Proceeds of an order of hers, collected: a line of what was paid.
        await act(async () => void (await hooks.claim(9102n)));
        const [payout] = rowsOf(await first(hooks.history(null, ["PAYOUT"], null, 1, null)));
        await act(async () => [...doc.querySelectorAll("#atabs button")].find((b) => b.textContent?.startsWith("History"))!.dispatchEvent(new MouseEvent("click", { bubbles: true })));
        const row = doc.querySelector(`#hlines tr[data-seq="${line.seq}"]`)!;
        const cell = row.querySelector("[data-price]")!;
        const px = prices(market), after = (await first(hooks.market(1)))!; // prettier-ignore
        // Her price: the average, by the one text function. (The tape's last price is another figure.)
        const [average, reached] = [px.text(px.ratio(line.avg!)), px.text(px.ratio(after.last!))];
        expect(average).not.toBe(reached);
        expect(cell.textContent).toBe(average);
        expect(row.textContent).toContain("Bought");
        expect(row.querySelectorAll("td")[3].textContent).toBe(`${px.base(line.base!)} BTC`);
        // The payout: what it is, what was paid, and no price of the person's.
        const paid = doc.querySelector(`#hlines tr[data-seq="${payout.seq}"]`)!;
        // (It names its order by the number the order's own row above has.)
        expect([paid.getAttribute("data-what"), paid.querySelectorAll("td")[1].textContent, paid.querySelectorAll("td")[3].textContent, paid.querySelector("[data-price]")!.textContent]).toEqual(["PAYOUT", "Order paid out #9102", `${px.base(payout.base!)} BTC`, "—"]);
        expect(doc.querySelector('#hresting tr[data-resting="9102"] td')!.textContent).toContain("#9102");
        // The lines are newest first.
        const shown = [...doc.querySelectorAll("#hlines tbody tr")].map((r) => BigInt(r.getAttribute("data-seq")!));
        expect(shown.slice(0, 3).every((seq, i) => i === 0 || seq < shown[i - 1])).toBe(true);
        expect(shown[0]).toBe(payout.seq);
    });
    it("a pool entered or left is a line of the history: what was pooled, of each token, and no price", async () => {
        const doc = await page("atab=history");
        const { hooks } = await import("#hooks");
        const { first, rowsOf } = await import("./lib/history");
        const { prices } = await import("./view");
        const px = prices((await first(hooks.market(1)))!);
        // An entry with one token (half of it is converted first), then an exit with some of the shares.
        await act(async () => void (await hooks.enter_pool(1, 10_000_000n, 0n, 0n)));
        await act(async () => void (await hooks.exit_pool(1, 100_000_000n, 0n, 0n)));
        const [left] = rowsOf(await first(hooks.history(null, ["EXIT"], null, 1, null)));
        const [entered] = rowsOf(await first(hooks.history(null, ["ENTER"], null, 1, null)));
        expect([entered.base! > 0n && entered.base! < 10_000_000n, entered.quote! > 0n, left.base! > 0n, left.quote! > 0n]).toEqual([true, true, true, true]);
        for (const [line, word] of [[entered, "Enter pool"], [left, "Exit pool"]] as const) {
            const cells = doc.querySelector(`#hlines tr[data-seq="${line.seq}"]`)!.querySelectorAll("td");
            expect([cells[1].textContent, cells[3].textContent, cells[4].textContent, cells[5].textContent]).toEqual([word, `${px.base(line.base!)} BTC + ${px.quote(line.quote!)} USD`, "—", "—"]);
        }
    });
    it("the history's first group is the person's resting orders: of each what still rests and what is ready to collect, and nothing else", async () => {
        const doc = await page("atab=history");
        const { hooks } = await import("#hooks");
        const { first } = await import("./lib/history");
        const { prices, tokenLabel } = await import("./view");
        const { amount } = await import("./lib/num");
        const { baseFloor } = await import("./lib/price");
        const markets = await first(hooks.markets(100, null));
        const said = async () => {
            const mine = await first(hooks.orders(null));
            // (Newest first, as the Open orders tab lists them; an order in another market in that market's own figures.)
            return mine.slice().reverse().map((o) => {
                const m = markets.find((x) => x.id === o.market)!, px = prices(m), sell = o.side === "SELL", gets = sell ? m.quote : m.base; // prettier-ignore
                const left = `${px.base(sell ? o.remaining : baseFloor(o.remaining, o.price))} ${tokenLabel(m.base, markets, m)}`;
                return [String(o.id), left, o.claimable > 0n ? `${amount(o.claimable, gets.precision, 6)} ${tokenLabel(gets, markets, m)}` : "—"];
            });
        };
        const cells = () => [...doc.querySelectorAll("#hresting tbody tr")].map((r) => [r.getAttribute("data-resting"), ...[...r.querySelectorAll("td")].slice(3).map((c) => c.textContent)]);
        const before = await said();
        // (The dummy's person: four orders rest; proceeds wait in 9102 and in no other.)
        expect([before.length, before.filter((r) => r[2] !== "—").map((r) => r[0])]).toEqual([4, ["9102"]]);
        expect(cells()).toEqual(before);
        // Two figures an order and no more: no size, nothing of "filled".
        expect(texts(doc, "#hresting thead th")).toEqual(["Open order", "Side", "Price", "Amount left", "To collect"]);
        // The group is above the lines.
        expect(doc.querySelector("#hresting")!.compareDocumentPosition(doc.querySelector("#hlines")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
        // Collected: as much rests, nothing is to collect; what was paid is the order's line below.
        await act(async () => void (await hooks.claim(9102n)));
        const after = await said();
        expect(after).toEqual(before.map((r) => (r[0] === "9102" ? [r[0], r[1], "—"] : r)));
        expect(cells()).toEqual(after);
        expect(doc.querySelector("#hlines tbody tr [data-order]")?.textContent).toBe("#9102");
        // An order that is cancelled leaves the group.
        await act(async () => void (await hooks.cancel(9102n)));
        expect(cells().map((r) => r[0])).toEqual(before.map((r) => r[0]).filter((id) => id !== "9102"));
    });
    it("cancel all that pays proceeds is one line, Cancelled orders paid out; while the exchange has not said the person's last action the history is marked Not live, and Refresh reads it", async () => {
        let doc = await page("atab=history");
        let { hooks } = await import("#hooks");
        const { first, rowsOf } = await import("./lib/history");
        const { gridRatio } = await import("./lib/price");
        const { prices } = await import("./view");
        // (A sell order of hers at the best offer is bought into, with funds paid in for it: her orders in the market
        // then have proceeds of both tokens waiting, the BTC of her buy order 9102 and the USD of this one.)
        const market = (await first(hooks.market(1)))!, px = prices(market); // prettier-ignore
        const best = (await first(hooks.book(1))).filter((l) => l.side === "SELL")[0].price;
        await act(async () => void (await hooks.deposit(2, 820_000_000n, "SPOT", null, false)));
        await act(async () => void (await hooks.place_limit({ market: 1, mode: "SPOT", side: "SELL", amount: 1_000_000n, limit: gridRatio(best), kind: "STANDARD", expires: null, auto: false })));
        await act(async () => void (await hooks.take(1, "BUY", 100_000_000n, { quote: 1_000_000_000n, base: 1n }, 0n)));
        expect((await first(hooks.orders(1))).filter((o) => o.claimable > 0n).map((o) => o.side).sort()).toEqual(["BUY", "SELL"]);
        await act(async () => void (await hooks.cancel_all(1)));
        const [line] = rowsOf(await first(hooks.history(null, null, null, 1, null)));
        expect([line.what, line.order, line.base! > 0n, line.quote! > 0n]).toEqual(["PAYOUT", null, true, true]);
        // ONE line, in its own words, with what was paid of each token; it names no order.
        const told = doc.querySelector(`#hlines tr[data-seq="${line.seq}"]`)!;
        expect([told.querySelectorAll("td")[1].textContent, told.querySelectorAll("td")[3].textContent, told.querySelector("[data-order]")]).toEqual(["Cancelled orders paid out", `${px.base(line.base!)} BTC + ${px.quote(line.quote!)} USD`, null]);
        expect(doc.querySelector("#notlive")).toBeNull();
        await act(async () => root?.unmount());

        doc = await page("atab=history&index=behind");
        ({ hooks } = await import("#hooks"));
        const before = [...doc.querySelectorAll("#hlines tbody tr")].map((r) => r.getAttribute("data-seq"));
        expect([doc.querySelector("#notlive"), before.length > 0]).toEqual([null, true]);
        await act(async () => void (await hooks.take(1, "BUY", 100_000n, { quote: 1_000_000_000n, base: 1n }, 0n)));
        // Her trade is done and its line is not here yet: the list says it is not live, and claims no more.
        expect(doc.querySelector("#acct #notlive .badge.off")?.textContent).toBe("Not live");
        expect([...doc.querySelectorAll("#hlines tbody tr")].map((r) => r.getAttribute("data-seq"))).toEqual(before);
        expect(doc.querySelector("#unread")).toBeNull();
        await act(async () => (doc.querySelector("#acct #reread") as HTMLButtonElement).click());
        const after = [...doc.querySelectorAll("#hlines tbody tr")];
        expect([doc.querySelector("#notlive"), after.length, after[0].getAttribute("data-what"), after.slice(1).map((r) => r.getAttribute("data-seq"))]).toEqual([null, before.length + 1, "FILL", before]);
    });
    it("a read of the person's lines that did not come leaves what was held, marked Not live; why is behind Details; Refresh reads it", async () => {
        const doc = await page("atab=history&index=failed");
        const { hooks } = await import("#hooks");
        const { UNREAD_WORDS } = await import("./hooks-dummy");
        const lines = () => [...doc.querySelectorAll("#hlines tbody tr")].map((r) => r.getAttribute("data-seq"));
        const before = lines();
        expect([doc.querySelector("#notlive"), before.length > 0, doc.querySelector("#detailtext")?.textContent?.includes("history could not be read")]).toEqual([null, true, false]);
        await act(async () => void (await hooks.take(1, "BUY", 100_000n, { quote: 1_000_000_000n, base: 1n }, 0n)));
        // What was held is shown still, and not as if it were all: "Not live", never "Not available", never "none".
        expect([doc.querySelector("#acct #notlive .badge.off")?.textContent, doc.querySelector("#unread"), lines()]).toEqual(["Not live", null, before]);
        // The words of whoever failed it are behind Details, and nowhere on the panel.
        expect(doc.querySelector("#detailtext")?.textContent).toContain(`history could not be read: ${UNREAD_WORDS}`);
        expect(doc.querySelector("#acct")?.textContent).not.toContain(UNREAD_WORDS);
        await act(async () => (doc.querySelector("#acct #reread") as HTMLButtonElement).click());
        expect([doc.querySelector("#notlive"), lines().length, doc.querySelector("#detailtext")?.textContent?.includes("history could not be read")]).toEqual([null, before.length + 1, false]);
    });
    it("placing with a time, or a stop, says in the form what the app will do then; a stop's row says it in the contract's words", async () => {
        const doc = await page("stage2=on");
        expect(doc.querySelector("#exp-does")).toBeNull();
        await fold(doc);
        const expires = doc.querySelector("#expires") as HTMLSelectElement;
        await act(async () => {
            expires.value = "3600";
            expires.dispatchEvent(new Event("change", { bubbles: true }));
        });
        // (an hour from the dummy's start, 17 Dec 2026 14:30 UTC: on this device the 18th, 5:30)
        expect(doc.querySelector("#exp-does")?.textContent).toMatch(/^cancels at \D*\d.* while Exchange is open on this device$/);
        expect(numbers(doc.querySelector("#exp-does")?.textContent)).toEqual([5, 18, 30, 2026]);
        // (the dummy's stop s311: a sell stop of this device, armed)
        expect(doc.querySelector('#acct [data-does="s311"]')?.textContent).toBe("sells when the price reaches 61,000.00while Exchange is open on this device");
        await act(async () => (doc.querySelectorAll(".types button")[2] as HTMLButtonElement).click());
        // (the form opens on Buy; the pool stands at 64,000, so a buy stop at 66,000 is not reached yet)
        await type(doc.querySelector("#price") as HTMLInputElement, "66000");
        expect(doc.querySelector("#stop-does")?.textContent).toBe("buys when the price reaches 66,000.00 while Exchange is open on this device");
    });
    it("a time is typed as the device has it and the order carries that time; no zone is named anywhere on the page but behind Details", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: { place_limit(o: { expires: number | null }): Promise<unknown> } }).exMock;
        const placed: (number | null)[] = [];
        const place = mock.place_limit.bind(mock);
        mock.place_limit = (o) => (placed.push(o.expires), place(o));
        await fold(doc);
        const expires = doc.querySelector("#expires") as HTMLSelectElement;
        await act(async () => {
            expires.value = "custom";
            expires.dispatchEvent(new Event("change", { bubbles: true }));
        });
        const at = doc.querySelector("#expat") as HTMLInputElement;
        // (a day from the dummy's start, 17 Dec 2026 14:30 UTC: on this device the 19th, 04:30)
        expect(at.value).toBe("2026-12-19 04:30");
        // Digits only are typed: the marks are put in. 25 Dec 08:00 on this device is 24 Dec 18:00 UTC.
        await type(at, "202612250800");
        expect(at.value).toBe("2026-12-25 08:00");
        expect(numbers(doc.querySelector("#exp-does")?.textContent)).toEqual([0, 8, 25, 2026]);
        await type(doc.querySelector("#price") as HTMLInputElement, "60000");
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.01");
        const go = doc.querySelector("#go") as HTMLButtonElement;
        await act(async () => go.click());
        // (Until the order has gone: the form is emptied then.)
        for (let i = 0; i < 200 && (doc.querySelector("#amount") as HTMLInputElement).value !== ""; i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        expect(placed).toEqual([Date.UTC(2026, 11, 24, 18, 0) / 1000]);
        // The order's sheet has the same time in its field, as the device has it.
        const row = [...doc.querySelectorAll("#acct [data-expires]")].find((b) => numbers(b.textContent).join() === "0,8,25") as HTMLButtonElement;
        await act(async () => row.click());
        expect((doc.querySelector("#e-expat") as HTMLInputElement).value).toBe("2026-12-25 08:00");
        // NO ZONE IS NAMED: not in a word, not in a hint, anywhere but behind Details.
        const said = [...doc.querySelectorAll("body *")].filter((e) => !e.closest("#details")).flatMap((e) => [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent ?? "").concat(e.getAttribute("title") ?? "", e.getAttribute("placeholder") ?? "", e.getAttribute("aria-label") ?? ""));
        expect(said.filter((text) => /UTC|GMT/.test(text))).toEqual([]);
        expect(doc.querySelector("#today")?.getAttribute("title")).toMatch(/^Since \D*\d/);
        // (the service's day began 17 Dec 2026 00:00 UTC: on this device, the 17th at 2 in the afternoon)
        expect(numbers(doc.querySelector("#today")?.getAttribute("title"))).toEqual([0, 2, 17]);
    });
    // ---------------------------------------------------------------- the order form's button
    type Live<T> = (handler: (value: T) => void) => () => void;
    type Readings = { parse_price(...a: unknown[]): Live<unknown>; quote(...a: unknown[]): Live<unknown> };
    /**
     * THE PLUGIN ANSWERS A MOMENT AFTER IT IS ASKED, as a real one does: its readings of what is typed (the price, what
     * the order would do) are not there at once. HERE THE MOMENT IS THE TEST'S: a reading asked is held, and answered
     * when the test lets the answers come (`come`), however long the page took to draw in between. `waiting`: how
     * many have been asked and are not answered yet.
     */
    const lateReadings = (mock: Readings) => {
        const held: (() => void)[] = [];
        const late = (ask: (...a: unknown[]) => Live<unknown>) => (...a: unknown[]): Live<unknown> => (handler) => {
            let stop: (() => void) | null = null;
            const answer = () => void (stop = ask(...a)(handler));
            held.push(answer);
            return () => { if (held.includes(answer)) held.splice(held.indexOf(answer), 1); stop?.(); }; // prettier-ignore
        }; // prettier-ignore
        mock.parse_price = late(mock.parse_price.bind(mock));
        mock.quote = late(mock.quote.bind(mock));
        return {
            get waiting() {
                return held.length;
            },
            /** Every reading asked is answered, and those that their answers ask for in turn; what waited for one has gone on. */
            come: async () => {
                do {
                    await act(async () => held.splice(0).forEach((answer) => answer()));
                    await act(async () => new Promise((r) => setTimeout(r, 0)));
                } while (held.length);
            },
        };
    };
    /** The order form, as the tests below type into it and read it. `says`: the button's words, what stands under it, and whether it is off. */
    const orderForm = (doc: Document) => {
        const go = doc.querySelector("#go") as HTMLButtonElement;
        return {
            go,
            field: (id: string) => doc.querySelector("#" + id) as HTMLInputElement,
            press: (selector: string) => act(async () => (doc.querySelector(selector) as HTMLElement).click()),
            says: () => [go.textContent ?? "", doc.querySelector("#msg")?.textContent ?? "", go.disabled],
            until: async (done: () => boolean) => {
                for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
            },
        };
    };
    it("a press of Buy sends what the form says: until the plugin has read what is typed the button is off and says the page is checking the order; when the reading has come the order typed is the one that leaves, or the button says why not; what only the exchange knows stands under the button after the press", async () => {
        const doc = await page("");
        const { parsePrice } = await import("./lib/price");
        const { first } = await import("./lib/history");
        const { hooks } = await import("#hooks");
        const { base: b, quote: q } = (await first(hooks.market(1)))!;
        type Sent = { market: number; side: string; amount: bigint; limit: { quote: bigint; base: bigint }; kind: string };
        type Mock = Readings & { place_limit(o: Sent): Promise<unknown>; take(...a: unknown[]): Promise<unknown> };
        const mock = (globalThis as unknown as { exMock: Mock }).exMock;
        const readings = lateReadings(mock);
        const placed: Sent[] = [], taken: unknown[][] = []; // prettier-ignore
        const place = mock.place_limit.bind(mock), take = mock.take.bind(mock); // prettier-ignore
        mock.place_limit = (o) => (placed.push(o), place(o));
        mock.take = (...a) => (taken.push(a), take(...a));
        const go = doc.querySelector("#go") as HTMLButtonElement, msg = () => doc.querySelector("#msg")?.textContent; // prettier-ignore
        /** The button's words, what stands under it, whether it is off. */
        const says = () => [go.textContent, msg(), go.disabled];
        const field = (id: string) => doc.querySelector("#" + id) as HTMLInputElement;
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 200 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        // (An order that has gone empties the form.)
        const gone = () => until(() => field("amount").value === "");
        const come = readings.come;
        const rows = () => doc.querySelectorAll("#acct tr[data-mark]").length;
        const before = rows();

        // Typed in one go: no reading has come. "Rests at" has its place and says a dash, and the button is off and says
        // that the page is checking the order: a press then sends nothing, and nothing waits for a reading to send later.
        await type(field("price"), "60000.5");
        await type(field("amount"), "0.01");
        expect([doc.querySelector("#rests")?.textContent, ...says()]).toEqual(["—", "Checking the order", "", true]);
        await act(async () => go.click());
        expect([placed.length, readings.waiting > 0, ...says()]).toEqual([0, true, "Checking the order", "", true]);
        await come();
        // (the reading has come: the list says where the order rests, the button is the side's, and still nothing has left)
        expect([doc.querySelector("#rests")?.textContent === "—", ...says(), placed.length]).toEqual([false, "Buy BTC", "", false, 0]);
        await act(async () => go.click());
        await gone();
        expect(says()).toEqual(["Enter an amount", "", true]);
        expect(placed.map((o) => [o.market, o.side, o.amount, o.kind])).toEqual([[1, "BUY", 10n ** BigInt(b.precision - 2), "STANDARD"]]);
        // THE ORDER IS AT THE PRICE IT RESTS AT, not at the figure typed: 60,000, the grid price at or under 60,000.5
        // (768 * 2^-7 quote atoms a base atom), though the field, never left, still holds 60,000.5.
        expect([field("price").value, placed[0].limit]).toEqual(["60,000.5", { quote: 768n, base: 128n }]);
        expect(rows() - before).toBe(1);

        // More than she has: until the reading has come the button says the page is checking, and a press sends nothing.
        await type(field("price"), "60000.5");
        await type(field("amount"), "900000");
        expect(says()).toEqual(["Checking the order", "", true]);
        await act(async () => go.click());
        await come();
        // (The reading is there now: the button says it itself and is off. It is said in that one place.)
        expect([...says(), placed.length]).toEqual(["Not enough USD", "", true, 1]);

        // A price that is none, the plugin says: until it has said so the page is checking; then the button says so. Nothing leaves.
        await type(field("amount"), "");
        await type(field("price"), "0");
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Checking the order", "", true]);
        await act(async () => go.click());
        await come();
        expect([...says(), placed.length]).toEqual(["Enter a price", "", true, 1]);

        // A market order the same: off until its reading has come; pressed then, it is sent at the worst price shown.
        await act(async () => (doc.querySelectorAll(".types button")[1] as HTMLButtonElement).click());
        await type(field("amount"), "0.01");
        await fold(doc);
        expect([...says(), taken.length]).toEqual(["Checking the order", "", true, 0]);
        await come();
        const worst = field("worst").value;
        expect(says()).toEqual(["Buy BTC", "", false]);
        await act(async () => go.click());
        await gone();
        expect(says()).toEqual(["Enter an amount", "", true]);
        expect(taken.map((a) => [a[0], a[1], a[2], a[3], a[4]])).toEqual([[1, "BUY", 10n ** BigInt(b.precision - 2), parsePrice(worst, b.precision, q.precision, "BUY"), 0n]]);

        // WHAT ONLY THE EXCHANGE KNOWS, it says when the order reaches it: the reading had nothing against the order. That
        // answer to the press stands under the button, which is to press again; the next key takes it away.
        mock.take = () => Promise.resolve({ state: "REFUSED", id: null, refused: "market closed" });
        await type(field("amount"), "0.01");
        await come();
        expect(says()).toEqual(["Buy BTC", "", false]);
        await act(async () => go.click());
        await until(() => msg() !== "");
        expect([...says(), field("amount").value]).toEqual(["Buy BTC", "Market closed", false, "0.01"]);
        await type(field("amount"), "0.02");
        await come();
        expect(says()).toEqual(["Buy BTC", "", false]);
    });
    it("more than the person has: the button is off and its words are Not enough of the token paid with, with no press; brought under what they have it is the side's button again, and the order leaves", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const { field, press, says, until } = orderForm(doc);
        const placed = vi.spyOn(mock, "place_limit");
        const has = async (token: number) => readRows(await first(mock.balances([token])))[0].spot;
        const [usd, btc] = [await has(2), await has(3)];
        // A PURCHASE at 60,000 USD a BTC of more BTC than her USD pay for.
        await type(field("price"), "60000");
        await type(field("amount"), String(Math.floor(Number(usd) / 1e4 / 60000) + 1));
        expect(says()).toEqual(["Not enough USD", "", true]);
        await press("#go");
        expect([placed.mock.calls.length, await has(2)]).toEqual([0, usd]);
        // Brought under what she has: nothing is said against it and the button is to press. Pressed, the order leaves.
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await press("#go");
        await until(() => field("amount").value === "");
        expect([placed.mock.calls.length, (await has(2)) < usd]).toEqual([1, true]);
        // A SALE of one of BTC's smallest units more than she has: the token paid with is BTC.
        await press(".sides .s");
        await type(field("amount"), fieldText(btc + 1n, 8));
        expect(says()).toEqual(["Not enough BTC", "", true]);
        await type(field("amount"), fieldText(btc / 2n, 8));
        expect(says()).toEqual(["Sell BTC", "", false]);
    });
    it("a market order ticked All or nothing for more than is offered inside its worst price: the button is off and its words say how much there is, with no press; nothing offered inside it is said so; not ticked, the part that is there is bought", async () => {
        const doc = await page("");
        const { parsePrice } = await import("./lib/price");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        // A READING THAT REFUSES SAYS WHY, AND NOT WHAT THE ORDER WOULD HAVE DONE: the plugin's has no figures then (it
        // answers at the rules' refusal), where the dummy's keeps them. Played here as the plugin answers.
        const ask = mock.quote.bind(mock);
        mock.quote = (order, atLeast) => (handler) => ask(order, atLeast)((does) => handler(does.refused && does.refused !== "insufficient funds" ? { ...does, base: 0n, quote: 0n, fee: 0n, levels: 0, returned: 0n } : does));
        const taken = vi.spyOn(mock, "take");
        const { field, press, says, until } = orderForm(doc);
        await press(".types button:nth-child(2)");
        await fold(doc);
        // (64,010: just over the pool's price and under the best offer. Some of 0.3 BTC is there, and not all of it.)
        await type(field("worst"), "64010");
        await type(field("amount"), "0.3");
        const there = (await first(ask({ market: 1, mode: "SPOT", side: "BUY", amount: 30_000_000n, limit: parsePrice("64010", 8, 4, "BUY")!, kind: "STANDARD", expires: null, auto: true }, 0n))).base;
        expect([there > 0n, there < 30_000_000n]).toEqual([true, true]);
        // NOT TICKED: the part goes and the rest comes back. That is said, and the button is to press.
        expect([doc.querySelector("#returned")?.textContent, ...says()]).toEqual([`${written(30_000_000n - there, 8)} BTC`, "Buy BTC", "", false]);
        // TICKED: all of it or nothing, and all of it is not there. How much is, is said.
        await press("#whole");
        expect(says()).toEqual([`Only ${written(there, 8)} BTC available`, "", true]);
        await press("#go");
        expect(taken.mock.calls.length).toBe(0);
        // NOTHING IS OFFERED INSIDE THE WORST PRICE (60,000: under the pool's price): said, ticked or not.
        await type(field("worst"), "60000");
        expect(says()).toEqual(["Nothing to trade at this price", "", true]);
        await press("#whole");
        expect(says()).toEqual(["Nothing to trade at this price", "", true]);
        // Not ticked, at 64,010 again: the part that is there is bought.
        await type(field("worst"), "64010");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await press("#go");
        await until(() => field("amount").value === "");
        expect(taken.mock.calls.map((a) => [a[0], a[1], a[2], a[4]])).toEqual([[1, "BUY", 30_000_000n, 0n]]);
        expect(doc.querySelector("#toast")?.textContent).toBe(`Bought ${written(there, 8)} BTC`);
    });
    it("a price that is none: the button's words are Enter a price (of a market order: Enter a worst price) and it is off, with no press", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const placed = vi.spyOn(mock, "place_limit"), taken = vi.spyOn(mock, "take"); // prettier-ignore
        const { field, press, says } = orderForm(doc);
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await type(field("price"), "0");
        expect(says()).toEqual(["Enter a price", "", true]);
        await press("#go");
        await type(field("price"), "60000");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await press(".types button:nth-child(2)");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await fold(doc);
        await type(field("worst"), "0");
        expect(says()).toEqual(["Enter a worst price", "", true]);
        await press("#go");
        expect([placed.mock.calls.length, taken.mock.calls.length]).toEqual([0, 0]);
    });
    it("a field that is empty is asked for by the button: with no amount it is off and its words are Enter an amount, with no price Enter a price; nothing stands under it", async () => {
        const doc = await page("");
        const { field, press, says } = orderForm(doc);
        expect([field("amount").value, field("price").value !== "", ...says()]).toEqual(["", true, "Enter an amount", "", true]);
        await press("#go");
        expect(says()).toEqual(["Enter an amount", "", true]);
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Buy BTC", "", false]);
        // (An amount of nothing is no amount.)
        await type(field("amount"), "0.0");
        expect(says()).toEqual(["Enter an amount", "", true]);
        await type(field("amount"), "0.01");
        await type(field("price"), "");
        expect(says()).toEqual(["Enter a price", "", true]);
        await type(field("price"), "60000");
        expect(says()).toEqual(["Buy BTC", "", false]);
        // (The other side's button the same, in its own words when it can be pressed.)
        await press(".sides .s");
        expect(says()).toEqual(["Sell BTC", "", false]);
        await type(field("amount"), "");
        expect(says()).toEqual(["Enter an amount", "", true]);
    });
    it("between two keys the grey and its words stay as the last reading left them: an amount over what she has, typed digit by digit, is never to press in between; they go with the side and with the amount emptied, and when the reading of an amount she has has come", async () => {
        const doc = await page("");
        const readings = lateReadings((globalThis as unknown as { exMock: Readings }).exMock);
        const { field, press, says } = orderForm(doc);
        const come = readings.come;
        await type(field("price"), "60000.5");
        await come();
        // THE FIRST DIGIT: no reading has come and none was before it. The button is off and says the page is checking the order.
        await type(field("amount"), "9");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Checking the order", "", true]);
        await come();
        expect(says()).toEqual(["Not enough USD", "", true]);
        // EACH DIGIT AFTER IT asks anew, and for a moment there is no reading: the button stays off, with the same words.
        for (const typed of ["90", "900", "9000", "90000", "900000"]) {
            await type(field("amount"), typed);
            expect([typed, readings.waiting > 0, ...says()]).toEqual([typed, true, "Not enough USD", "", true]);
            await come();
            expect([typed, ...says()]).toEqual([typed, "Not enough USD", "", true]);
        }
        // THE OTHER SIDE: what was said of the purchase is not said of the sale. Until its own reading has come, the page is checking.
        await press(".sides .s");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Checking the order", "", true]);
        await come();
        expect(says()).toEqual(["Not enough BTC", "", true]);
        // THE AMOUNT EMPTIED: the button asks for one, and nothing is kept for the amount typed next.
        await type(field("amount"), "");
        expect(says()).toEqual(["Enter an amount", "", true]);
        // (An amount of nothing is no amount: the button says so by itself, no reading is waited for.)
        await type(field("amount"), "0.0");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Enter an amount", "", true]);
        await type(field("amount"), "0.01");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Checking the order", "", true]);
        await come();
        expect(says()).toEqual(["Sell BTC", "", false]);
        // AN AMOUNT SHE HAS TYPED OVER ONE SHE HAS: the page checks that one too, and the button is off meanwhile.
        await type(field("amount"), "0.012");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Checking the order", "", true]);
        await come();
        expect(says()).toEqual(["Sell BTC", "", false]);
        // AN AMOUNT OVER, THEN ONE SHE HAS: the words go when the reading of that one has come, and the button is to press.
        await type(field("amount"), "900000");
        await come();
        expect(says()).toEqual(["Not enough BTC", "", true]);
        await type(field("amount"), "0.02");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Not enough BTC", "", true]);
        await come();
        expect(says()).toEqual(["Sell BTC", "", false]);
    });
    it("between two keys, what failed a reading that could not be had stays under the button behind Details, open if it was opened; it goes when a reading is had", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        const readings = lateReadings(mock as unknown as Readings);
        const { field, press, says } = orderForm(doc);
        /** Under the button: whether Details are open (null: there are none), and the text shown. */
        const under = () => [doc.querySelector("#msg .det")?.getAttribute("aria-expanded") ?? null, doc.querySelector("#msg .raw")?.textContent ?? null];
        const UNREAD = "quote 41 of alice42 could not be read at node-7";
        mock.unreadable(UNREAD);
        await type(field("price"), "60000");
        await readings.come();
        await type(field("amount"), "1");
        await readings.come();
        expect([...says(), ...under()]).toEqual(["Not available now", "Details", true, "false", null]);
        await press("#msg .det");
        expect(under()).toEqual(["true", UNREAD]);
        // THE NEXT DIGIT asks anew: in the moment with no reading, and when the same failure has come again, they stand as they stood
        await type(field("amount"), "12");
        expect([readings.waiting > 0, says()[0], says()[2], ...under()]).toEqual([true, "Not available now", true, "true", UNREAD]);
        await readings.come();
        expect([says()[0], says()[2], ...under()]).toEqual(["Not available now", true, "true", UNREAD]);
        // A READING IS HAD: until it has come nothing changes; with it the button is to press and nothing stands under it
        mock.unreadable(null);
        await type(field("amount"), "0.01");
        expect([readings.waiting > 0, says()[0], ...under()]).toEqual([true, "Not available now", "true", UNREAD]);
        await readings.come();
        expect([...says(), ...under()]).toEqual(["Buy BTC", "", false, null, null]);
    });
    // ---- THE PRICE FIELD OF A LIMIT ORDER SHOWS THE PRICE THE ORDER RESTS AT (form.tsx `useGridPrice`)
    // BTC against USD has 8 and 4 places. Near 64,000 its grid prices are 78.125 apart (m * 2^-7 quote atoms a base
    // atom): 63,828.125 (m 817, the sample book's third bid), 63,906.25 (818), 63,984.375 (819, its best bid), 64,062.5
    // (820, its best offer). The field writes a price with two places there: 63,984.375 as 63,984.38, 63,828.125 as
    // 63,828.13. Read again as a figure typed, either text is a sale one grid price higher.
    /** The field is left as a browser tells it: it loses the focus. */
    const leave = (input: HTMLInputElement) => act(async () => void input.dispatchEvent(new Event("focusout", { bubbles: true })));
    /** The places of the lines under the fields (the room of a line that is not said has no name: its class). */
    const lineIds = (doc: Document) => [...doc.querySelectorAll("#lines > div:not(.note)")].map((line) => line.id || line.className);
    const saidAt = (doc: Document, selector: string) => doc.querySelector(selector)?.textContent ?? null;
    /** A figure of 27 digits: over the highest price BTC/USD has (1023 * 2^64 quote atoms a base atom: 188,710,191,874,048,713,031,680,000). */
    const FAR = "2" + "0".repeat(26), FAR_SHOWN = "200" + ",000".repeat(8); // prettier-ignore
    it("the field left with a figure that is not on the grid takes the grid price of the order's side, and Total follows; where the order rests is said while the figure is typed, and not once the field holds it: its room stays, empty, at the foot", async () => {
        const doc = await page("");
        const { field } = orderForm(doc);
        await type(field("price"), "64000");
        await type(field("amount"), "0.01");
        // TYPED, the field not left: the figure as typed, the Total the amount at it; the purchase rests one grid price
        // under it, which the line says, and what is paid is the amount at THAT price.
        expect([field("price").value, field("total").value, saidAt(doc, "#rests"), saidAt(doc, "#est"), lineIds(doc)]).toEqual(["64,000", "640", "63,984.375", "639.8438 USD", ["r-avail", "r-rests", "r-est", "r-fee"]]);
        await leave(field("price"));
        // LEFT: the field has the grid price, written as the book writes a price
        expect(field("price").value).toBe("63,984.38");
        // (0.01 BTC at 63,984.375 is 639.84375 USD: cut to the places a total is read with)
        expect(field("total").value).toBe("639.84");
        // (what is paid is of the same price as before: the order did not change with the field's text)
        expect(saidAt(doc, "#est")).toBe("639.8438 USD");
        expect(doc.querySelector("#r-rests")).toBeNull();
        expect(lineIds(doc)).toEqual(["r-avail", "r-est", "r-fee", "blank"]);
    });
    it("leaving the field asks the plugin nothing anew: the reading in hand is of the order at its grid price already, so the button that was on stays on and is to press", async () => {
        const doc = await page("");
        const readings = lateReadings(mockOf() as unknown as Readings);
        const { field, says } = orderForm(doc);
        await type(field("price"), "64000");
        await type(field("amount"), "0.01");
        await readings.come();
        const before = says();
        await leave(field("price"));
        expect([before, field("price").value, readings.waiting, says()]).toEqual([["Buy BTC", "", false], "63,984.38", 0, ["Buy BTC", "", false]]);
    });
    it("a figure the plugin has not read yet when the field is left: the field takes the grid price when the reading comes", async () => {
        const doc = await page("");
        const readings = lateReadings(mockOf() as unknown as Readings);
        const { field } = orderForm(doc);
        await type(field("price"), "64000");
        await leave(field("price"));
        const then = [readings.waiting > 0, field("price").value];
        await readings.come();
        expect([then, field("price").value]).toEqual([[true, "64,000"], "63,984.38"]);
    });
    it("Enter in the field takes the grid price as leaving does, and sends nothing", async () => {
        const doc = await page(""), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field } = orderForm(doc);
        await type(field("price"), "64000");
        await type(field("amount"), "0.01");
        await act(async () => void field("price").dispatchEvent(Object.assign(new Event("keydown", { bubbles: true }), { key: "Enter" })));
        expect([field("price").value, field("total").value, placed.mock.calls.length]).toEqual(["63,984.38", "639.84", 0]);
    });
    it("a press elsewhere leaves the field whether or not the browser takes the focus from it; a press on the field's own label does not", async () => {
        const doc = await page("");
        const { field } = orderForm(doc);
        const down = (selector: string) => act(async () => void doc.querySelector(selector)!.dispatchEvent(new Event("pointerdown", { bubbles: true })));
        // (the field takes the focus, and no browser ever says that it lost it)
        await act(async () => void field("price").dispatchEvent(new Event("focusin", { bubbles: true })));
        await type(field("price"), "64000");
        await down("#l-price");
        expect(field("price").value).toBe("64,000");
        await down("#amount");
        expect(field("price").value).toBe("63,984.38");
    });
    it("a sale at a price pressed in the book goes AT that price: at the third bid, 63,828.125, and not at 63,906.25, where a sale at the field's text 63,828.13 would rest", async () => {
        const doc = await page(""), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field, press, until } = orderForm(doc);
        await press(".sides .s");
        await press("#bids .lv:nth-child(3)");
        await type(field("amount"), "0.01");
        await press("#go");
        await until(() => placed.mock.calls.length > 0);
        expect([field("price").value, placed.mock.calls.map(([o]) => [o.side, o.amount, o.limit])]).toEqual(["63,828.13", [["SELL", 1_000_000n, { quote: 817n, base: 128n }]]]);
    });
    it("a purchase at the form's first price goes AT that price: ETH against USD at its best bid, 3,198.2421875 (655 * 2^-11), and not at 3,193.359375, where a purchase at the field's text 3,198.24 would rest", async () => {
        const doc = await page("market=2"), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field, press, until } = orderForm(doc);
        await until(() => field("price").value !== "");
        await type(field("amount"), "0.1");
        await press("#go");
        await until(() => placed.mock.calls.length > 0);
        expect([field("price").value, placed.mock.calls.map(([o]) => [o.market, o.side, o.amount, o.limit])]).toEqual(["3,198.24", [[2, "BUY", 10_000_000n, { quote: 655n, base: 2048n }]]]);
    });
    it("the side changed over a grid price the field has taken: nothing moves, and the sale goes at the very price the purchase would have rested at", async () => {
        const doc = await page(""), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field, press, until } = orderForm(doc);
        await type(field("price"), "64000");
        await type(field("amount"), "0.01");
        await leave(field("price"));
        await press(".sides .s");
        // (the field's text read as a sale's would rest at 64,062.50, and the line would say so)
        expect([field("price").value, field("total").value, doc.querySelector("#r-rests")]).toEqual(["63,984.38", "639.84", null]);
        await press("#go");
        await until(() => placed.mock.calls.length > 0);
        expect(placed.mock.calls.map(([o]) => [o.side, o.amount, o.limit])).toEqual([["SELL", 1_000_000n, { quote: 819n, base: 128n }]]);
    });
    it("any change of the field's text by the person drops the price the form kept for it: one key, and a paste; where the order rests is said again, of the figure now in the field", async () => {
        const doc = await page("");
        const { field, press } = orderForm(doc);
        await press("#bids .lv:nth-child(3)");
        await type(field("amount"), "0.01");
        // KEPT: the order is at 63,828.125 (0.01 BTC there: 638.28125 USD), and no line says the field's figure again
        expect([field("price").value, saidAt(doc, "#est"), doc.querySelector("#r-rests")]).toEqual(["63,828.13", "638.2813 USD", null]);
        // ONE KEY (a nought after the figure: the same number, another text): the figure is the person's now, and is read as typed
        await type(field("price"), "63,828.130");
        expect([field("price").value, saidAt(doc, "#rests")]).toEqual(["63,828.130", "63,828.125"]);
        await leave(field("price"));
        expect([field("price").value, doc.querySelector("#r-rests")]).toEqual(["63,828.13", null]);
        // A PASTE, as a browser tells it
        const pasted = field("price");
        await act(async () => {
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(pasted, "63,828.14");
            pasted.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertFromPaste" }));
        });
        expect([field("price").value, saidAt(doc, "#rests")]).toEqual(["63,828.14", "63,828.125"]);
    });
    it("with a grid price kept, the Total of an amount typed and the amount of a Total typed are worked from that price, not from the field's rounded text", async () => {
        const doc = await page("");
        const { field, press } = orderForm(doc);
        await press("#bids .lv:nth-child(3)");
        // (100 BTC at 63,828.125 is 6,382,812.5 USD; at the text's 63,828.13 it would be 6,382,813)
        await type(field("amount"), "100");
        expect(field("total").value).toBe("6,382,812.5");
        // (638,281.25 USD at 63,828.125 buys 10 BTC; at the text's 63,828.13 it would be 9.99999922)
        await type(field("total"), "638281.25");
        expect(field("amount").value).toBe("10");
    });
    it("a figure that is a grid price, typed in full, is the price the order rests at: no line says it a second time, and left, the field keeps it as it was typed", async () => {
        const doc = await page("");
        const { field } = orderForm(doc);
        await type(field("price"), "63984.375");
        expect([doc.querySelector("#r-rests"), lineIds(doc)]).toEqual([null, ["r-avail", "r-est", "r-fee", "blank"]]);
        await leave(field("price"));
        expect(field("price").value).toBe("63,984.375");
    });
    it("a figure above the highest price of the market: the button is off and says so, for a sale and for a purchase, and nothing asks for a price that is there", async () => {
        const doc = await page("");
        const { field, press, says } = orderForm(doc);
        await press(".sides .s");
        await type(field("amount"), "0.01");
        await type(field("price"), FAR);
        expect(says()).toEqual(["Price is above the highest here", "", true]);
        await press(".sides .b");
        expect(says()).toEqual(["Price is above the highest here", "", true]);
    });
    it("a figure outside the grid takes nothing when the field is left: it stays as it was typed, and no line says where it would rest", async () => {
        const doc = await page("");
        const { field } = orderForm(doc);
        await type(field("price"), FAR);
        await leave(field("price"));
        expect([field("price").value, doc.querySelector("#r-rests")]).toEqual([FAR_SHOWN, null]);
    });
    it("a stop's trigger is no resting price: left, the field keeps the figure as it was typed, and the stop is of that figure", async () => {
        const doc = await page("stage2=on");
        const { field, press } = orderForm(doc);
        await press(".types button:nth-child(3)");
        // (a buy stop over the pool's price, 64,000: not reached yet)
        await type(field("price"), "65000");
        await leave(field("price"));
        expect([field("price").value, saidAt(doc, "#stop-does")]).toEqual(["65,000", "buys when the price reaches 65,000.00 while Exchange is open on this device"]);
    });
    it("a limit order is at ONE price, the grid price not past the figure typed, and takes nothing beyond it: with the pool at 64,000 a purchase typed at 64,010 takes nothing and waits whole at 63,984.375, and a sale typed at 63,990 waits whole at 64,062.50; the lines say so before the press, and the limit sent is that grid price", async () => {
        const doc = await page(""), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field, press, until } = orderForm(doc);
        /** Before the press: the lines' places, where the order rests, what it pays or brings, its fee's label and its fee. */
        const lines = () => [lineIds(doc), saidAt(doc, "#rests"), saidAt(doc, "#est"), saidAt(doc, "#l-fee"), saidAt(doc, "#fee")];
        await type(field("price"), "64010");
        await type(field("amount"), "0.01");
        // NOTHING FILLS (no "Fills to") and ALL OF IT WAITS at 63,984.375: what is paid is the amount at THAT price
        // (0.01 BTC there: 639.84375 USD). AN ORDER THAT ONLY WAITS PAYS NO FEE, AND THE LINE SAYS SO: "Fee" with no
        // rate, and 0 of the token a purchase's fee is charged in (never a dash, which reads as a figure that is missing)
        expect(lines()).toEqual([["r-avail", "r-rests", "r-est", "r-fee"], "63,984.375", "639.8438 USD", "Fee", "0 USD"]);
        await press("#go");
        await until(() => placed.mock.calls.length === 1 && field("amount").value === "");
        await press(".sides .s");
        await type(field("price"), "63990");
        await type(field("amount"), "0.01");
        // (the sale: 0.01 BTC at 64,062.50 brings 640.625 USD; its fee of nothing is of the token a sale's fee is charged in)
        expect(lines()).toEqual([["r-avail", "r-rests", "r-est", "r-fee"], "64,062.50", "640.625 USD", "Fee", "0 BTC"]);
        await press("#go");
        await until(() => placed.mock.calls.length === 2);
        // THE LIMIT SENT is the grid price (819 and 820 * 2^-7 quote atoms a base atom), not the figure typed
        expect(placed.mock.calls.map(([o]) => [o.side, o.amount, o.limit])).toEqual([["BUY", 1_000_000n, { quote: 819n, base: 128n }], ["SELL", 1_000_000n, { quote: 820n, base: 128n }]]);
    });
    it("where a limit order fills to is the price the order is at, never a figure typed that is no grid price: a purchase typed at 64,100 takes the market up to 64,062.50 and no further, the line says 64,062.50, and so it does once the field has taken that price", async () => {
        const doc = await page(""), placed = vi.spyOn(mockOf(), "place_limit"); // prettier-ignore
        const { field, press, until } = orderForm(doc);
        await type(field("price"), "64100");
        await type(field("amount"), "0.01");
        // TYPED, the field not left: the order trades at once, and the line says how far it goes
        expect([field("price").value, saidAt(doc, "#fills")]).toEqual(["64,100", "64,062.50"]);
        await leave(field("price"));
        // LEFT: the field has the order's price, and the line says the same price still
        expect([field("price").value, saidAt(doc, "#fills")]).toEqual(["64,062.5", "64,062.50"]);
        await press("#go");
        await until(() => placed.mock.calls.length > 0);
        expect(placed.mock.calls.map(([o]) => [o.side, o.amount, o.limit])).toEqual([["BUY", 1_000_000n, { quote: 820n, base: 128n }]]);
    });
    // ---- THE ADVANCED FOLD of the order form
    /** [what the fold's line says, open or closed as a screen reader is told (null: no fold), which of the fold's controls are on the page] */
    const foldShows = (doc: Document) => [doc.querySelector("#adv")?.textContent ?? null, doc.querySelector("#adv")?.getAttribute("aria-expanded") ?? null, ["kind", "kindinfo", "expires", "worst", "whole"].filter((id) => doc.querySelector("#" + id)).join(" ")];
    const choose = (doc: Document, id: string, value: string) =>
        act(async () => {
            const list = doc.querySelector("#" + id) as HTMLSelectElement;
            list.value = value;
            list.dispatchEvent(new Event("change", { bubbles: true }));
        });
    it("what an order seldom needs is behind Advanced, closed to begin with: a limit order's kind and its time, a market order's worst price and All or nothing. The price, the amount, the total, what the order does and the button are outside it", async () => {
        const doc = await page("stage2=on");
        const { press } = orderForm(doc);
        const box = () => doc.querySelector("#advbox") as HTMLElement;
        /** Of these, which are not on the page, or are inside the fold. */
        const notOutside = (ids: string[]) => ids.filter((id) => !doc.querySelector(id) || doc.querySelector(id)?.closest("#advbox"));
        /** Of the fold's controls on the page, which are not inside it. */
        const notInside = () => ["#kind", "#kindinfo", "#expires", "#worst", "#whole"].filter((id) => doc.querySelector(id) && !doc.querySelector(id)?.closest("#advbox"));
        // CLOSED: one line that says Advanced; a screen reader is told it is closed and what it opens; none of its controls is on the page.
        expect([...foldShows(doc), doc.querySelector("#adv")?.tagName, doc.querySelector("#adv")?.getAttribute("aria-controls"), box().hidden]).toEqual(["Advanced", "false", "", "BUTTON", "advbox", true]);
        // (the form opens with a grid price in its field: where the order rests is the field's own figure, and has no line)
        expect(notOutside(["#price", "#amount", ".pct", "#total", "#avail", "#est", "#go", "#msg"])).toEqual([]);
        // OPEN, a limit order: its kind with the (i), and its time.
        await press("#adv");
        expect([...foldShows(doc), box().hidden, notInside()]).toEqual(["Advanced", "true", "kind kindinfo expires", false, []]);
        expect(notOutside(["#price", "#amount", ".pct", "#total", "#avail", "#est", "#go", "#msg"])).toEqual([]);
        // (and where the order rests, said while a figure off the grid is typed, is outside the fold as well)
        await type(doc.querySelector("#price") as HTMLInputElement, "64000");
        expect(notOutside(["#price", "#rests"])).toEqual([]);
        // A market order: its worst price and All or nothing.
        await press(".types button:nth-child(2)");
        expect([...foldShows(doc), box().hidden, notInside()]).toEqual(["Advanced", "true", "worst whole", false, []]);
        expect(notOutside(["#amount", ".pct", "#total", "#avail", "#avg", "#est", "#go", "#msg"])).toEqual([]);
        await press("#adv");
        expect([...foldShows(doc), box().hidden]).toEqual(["Advanced", "false", "", true]);
        // A stop has none of them: no fold.
        await press(".types button:nth-child(3)");
        expect(foldShows(doc)).toEqual([null, null, ""]);
    });
    it("the (i) by the order's kinds says what they are; its note is closed by a press anywhere else, whether or not the browser gave the pressed (i) the focus, and by a second press of the (i)", async () => {
        const doc = await page("");
        const { press } = orderForm(doc);
        const note = () => [...doc.querySelectorAll("#kindpop b")].map((b) => b.textContent).join(" ");
        /** A press as a browser tells it that gives the pressed thing no focus: the pointer goes down on it, and then (the page drawn in between) it is clicked. */
        const pressed = async (selector: string) => {
            const e = doc.querySelector(selector) as HTMLElement;
            await act(async () => void e.dispatchEvent(new Event("pointerdown", { bubbles: true })));
            await act(async () => e.click());
        };
        await press("#adv");
        await pressed("#kindinfo");
        expect([note(), doc.querySelector("#kindinfo")?.getAttribute("aria-expanded")]).toEqual(["Standard Post only", "true"]);
        await pressed("#amount");
        expect([note(), doc.querySelector("#kindinfo")?.getAttribute("aria-expanded")]).toEqual(["", "false"]);
        // (a second press of the (i) closes it too: it is not closed by the pointer and opened again by the click)
        await pressed("#kindinfo");
        expect(note()).toBe("Standard Post only");
        await pressed("#kindinfo");
        expect(note()).toBe("");
    });
    it("closed, the fold's line says each thing set inside it that an order does not have by itself; with nothing set, and while it is open, it says Advanced alone", async () => {
        const doc = await page("stage2=on");
        const { field, press } = orderForm(doc);
        const line = () => doc.querySelector("#adv")?.textContent ?? "";
        /** The fold is opened, `set` is done inside it, and it is closed: what its line said open, and says closed. */
        const closedAfter = async (set: () => Promise<void>) => {
            await press("#adv");
            await set();
            const open = line();
            await press("#adv");
            return [open, line()];
        };
        // A LIMIT ORDER: its kind, its time.
        expect(await closedAfter(() => choose(doc, "kind", "POST_ONLY"))).toEqual(["Advanced", "Advanced · Post only"]);
        expect(await closedAfter(() => choose(doc, "expires", "86400"))).toEqual(["Advanced", "Advanced · Post only · expires in 1 day"]);
        expect(await closedAfter(() => choose(doc, "kind", "LEND"))).toEqual(["Advanced", "Advanced · Lend · expires in 1 day"]);
        expect(await closedAfter(() => choose(doc, "kind", "STANDARD"))).toEqual(["Advanced", "Advanced · expires in 1 day"]);
        expect(await closedAfter(() => choose(doc, "expires", "3600"))).toEqual(["Advanced", "Advanced · expires in 1 hour"]);
        expect(await closedAfter(() => choose(doc, "expires", "604800"))).toEqual(["Advanced", "Advanced · expires in 1 week"]);
        expect(await closedAfter(() => choose(doc, "expires", "2592000"))).toEqual(["Advanced", "Advanced · expires in 30 days"]);
        // (a date: the day and the time of day as the device writes them, here 25 Dec, 8:00, with no year)
        const dated = await closedAfter(async () => {
            await choose(doc, "expires", "custom");
            await type(field("expat"), "202612250800");
        });
        expect([dated[0], dated[1].startsWith("Advanced · expires "), numbers(dated[1])]).toEqual(["Advanced", true, [0, 8, 25]]);
        expect(await closedAfter(() => choose(doc, "expires", "none"))).toEqual(["Advanced", "Advanced"]);
        // A MARKET ORDER: a worst price of the person's own, All or nothing.
        await press(".types button:nth-child(2)");
        expect(line()).toBe("Advanced");
        expect(await closedAfter(() => type(field("worst"), "64010"))).toEqual(["Advanced", "Advanced · worst price 64,010.00"]);
        expect(await closedAfter(() => press("#whole"))).toEqual(["Advanced", "Advanced · worst price 64,010.00 · all or nothing"]);
        // (the field emptied, the order goes by the price worked out again: no price of the person's own is named)
        expect(await closedAfter(() => type(field("worst"), ""))).toEqual(["Advanced", "Advanced · all or nothing"]);
        expect(await closedAfter(() => press("#whole"))).toEqual(["Advanced", "Advanced"]);
    });
    it("on a phone the fold's press stands in the row of the kinds of order and says Advanced alone: what is set inside the closed fold is a line of its own, and that line begins with a capital", async () => {
        const happy = (window as unknown as { happyDOM: { setViewport(size: { width: number; height: number }): void } }).happyDOM;
        happy.setViewport({ width: 390, height: 844 });
        try {
            const doc = await page("stage2=on");
            const { field, press } = orderForm(doc);
            /** The press's words, whether it stands in the row of kinds, and the line of what is set (null: no such line). */
            const says = () => [doc.querySelector("#adv")?.textContent ?? null, !!doc.querySelector(".types > #adv"), doc.querySelector("#advset")?.textContent ?? null];
            const closedAfter = async (set: () => Promise<void>) => {
                await press("#adv");
                await set();
                const open = says();
                await press("#adv");
                return [open, says()];
            };
            expect(says()).toEqual(["Advanced", true, null]);
            // A LIMIT ORDER.
            expect(await closedAfter(() => choose(doc, "kind", "POST_ONLY"))).toEqual([["Advanced", true, null], ["Advanced", true, "Post only"]]);
            expect(await closedAfter(() => choose(doc, "expires", "86400"))).toEqual([["Advanced", true, null], ["Advanced", true, "Post only · expires in 1 day"]]);
            expect(await closedAfter(() => choose(doc, "kind", "STANDARD"))).toEqual([["Advanced", true, null], ["Advanced", true, "Expires in 1 day"]]);
            // A MARKET ORDER.
            await press(".types button:nth-child(2)");
            expect(says()).toEqual(["Advanced", true, null]);
            expect(await closedAfter(() => type(field("worst"), "64010"))).toEqual([["Advanced", true, null], ["Advanced", true, "Worst price 64,010.00"]]);
            expect(await closedAfter(() => press("#whole"))).toEqual([["Advanced", true, null], ["Advanced", true, "Worst price 64,010.00 · all or nothing"]]);
            expect(await closedAfter(() => type(field("worst"), ""))).toEqual([["Advanced", true, null], ["Advanced", true, "All or nothing"]]);
            expect(await closedAfter(() => press("#whole"))).toEqual([["Advanced", true, null], ["Advanced", true, null]]);
        } finally {
            happy.setViewport({ width: 1024, height: 768 });
        }
    });
    it("a Lend order says under the fold whether it would earn where it rests: inside the market's earning threshold Earning, outside it Not earning at this price; an order of another kind says neither and is not asked about", async () => {
        const doc = await page("stage2=on"), mock = mockOf(), asked = vi.spyOn(mock, "lend_quote"); // prettier-ignore
        const { field, press } = orderForm(doc);
        const chip = () => [doc.querySelector("#lendchip")?.textContent ?? null, doc.querySelector("#lendchip [data-earning]")?.getAttribute("data-earning") ?? null];
        // (the threshold of the bids, as the market's lending side says it: a bid at or over it earns)
        const edge = (await first(mock.lending_market(1)))!.edge.bid!, threshold = gridNumber(edge, 8, 4); // prettier-ignore
        await press("#adv");
        await type(field("amount"), "0.01");
        // (a Standard order: nothing is said, and nothing was asked; its reading has come when what it pays is said)
        await until(() => /\d/.test(doc.querySelector("#est")?.textContent ?? ""));
        expect([chip(), asked.mock.calls.length]).toEqual([[null, null], 0]);
        await choose(doc, "kind", "LEND");
        // at the threshold itself: it earns
        await type(field("price"), String(threshold));
        await until(() => chip()[1] === "true");
        expect(chip()).toEqual(["● Earning", "true"]);
        // well under it: it would rest, and not earn
        await type(field("price"), String(Math.round(threshold * 0.8)));
        await until(() => chip()[1] === "false");
        expect(chip()).toEqual(["▲ Not earning at this price", "false"]);
    });
    it("an order at the form's own choices goes with the fold never opened; what is set inside the fold stays set when it is closed, and the order sent carries it", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const placed = vi.spyOn(mock, "place_limit");
        const { field, press, says, until } = orderForm(doc);
        const sent = () => placed.mock.calls.map(([o]) => [o.kind, o.expires === null ? null : Math.round((o.expires - mock.now()) / 60)]);
        // (60,000: under the market, so the order waits)
        await type(field("price"), "60000");
        await type(field("amount"), "0.01");
        expect([...foldShows(doc), ...says()]).toEqual(["Advanced", "false", "", "Buy BTC", "", false]);
        await press("#go");
        await until(() => field("amount").value === "");
        expect(sent()).toEqual([["STANDARD", null]]);
        // Post only, for an hour, set inside the fold; the fold closed again.
        await press("#adv");
        await choose(doc, "kind", "POST_ONLY");
        await choose(doc, "expires", "3600");
        await press("#adv");
        expect(foldShows(doc)).toEqual(["Advanced · Post only · expires in 1 hour", "false", ""]);
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await press("#go");
        await until(() => field("amount").value === "");
        expect(sent()).toEqual([["STANDARD", null], ["POST_ONLY", 60]]); // prettier-ignore
        // (the order gone, the fold is as it was: closed, and saying what the next order has)
        expect(foldShows(doc)).toEqual(["Advanced · Post only · expires in 1 hour", "false", ""]);
    });
    it("the fold opens by itself when the button goes off for a reason whose cause is inside it; closed again by the person it stays closed while that reason stands, key after key; a reason from outside it leaves it closed", async () => {
        const doc = await page("");
        const readings = lateReadings((globalThis as unknown as { exMock: Readings }).exMock);
        const { field, press, says } = orderForm(doc);
        const come = readings.come;
        const open = () => doc.querySelector("#adv")?.getAttribute("aria-expanded");
        // POST ONLY, set and the fold closed; at a price under the market the order goes, and the fold stays closed.
        await press("#adv");
        await choose(doc, "kind", "POST_ONLY");
        await press("#adv");
        await type(field("price"), "60000");
        await type(field("amount"), "0.01");
        await come();
        expect([open(), ...says()]).toEqual(["false", "Buy BTC", "", false]);
        // A PRICE THAT WOULD TRADE NOW: the button is off, and the fold is open on the kind that is the cause.
        await type(field("price"), "70000");
        await come();
        expect([open(), !!doc.querySelector("#kind"), ...says()]).toEqual(["true", true, "This price would trade now", "", true]);
        // CLOSED BY THE PERSON, it stays closed while the reason stands: at each key after it, before and after its reading.
        await press("#adv");
        for (const typed of ["70001", "70002", "7000"]) {
            await type(field("price"), typed);
            expect([typed, readings.waiting > 0, open()]).toEqual([typed, true, "false"]);
            await come();
            expect([typed, open(), ...says()]).toEqual([typed, "false", typed === "7000" ? "Buy BTC" : "This price would trade now", ...(typed === "7000" ? ["", false] : ["", true])]);
        }
        // (the reason gone with 7,000, and come anew: open again)
        await type(field("price"), "70000");
        await come();
        expect([open(), ...says()]).toEqual(["true", "This price would trade now", "", true]);
        // A REASON FROM OUTSIDE THE FOLD (more than she has, of a standard order): the fold, closed, stays closed.
        await choose(doc, "kind", "STANDARD");
        await press("#adv");
        await type(field("price"), "60000");
        await type(field("amount"), "900000");
        await come();
        expect([open(), ...says()]).toEqual(["false", "Not enough USD", "", true]);
        // A MARKET ORDER, ALL OR NOTHING, of more than is there inside its worst price: open, on the tick and the price.
        await press(".types button:nth-child(2)");
        await type(field("amount"), "");
        await press("#adv");
        await type(field("worst"), "64010");
        await press("#whole");
        await press("#adv");
        await come();
        expect([open(), ...says()]).toEqual(["false", "Enter an amount", "", true]);
        await type(field("amount"), "0.3");
        await come();
        expect([open(), !!doc.querySelector("#whole"), /^Only [\d.]+ BTC available$/.test(String(says()[0])), says()[2]]).toEqual(["true", true, true, true]);
        // NOTHING IS OFFERED INSIDE THE WORST PRICE (60,000: under the pool's price), not ticked: the price is the cause.
        const closedWith = async (worst: string) => {
            await type(field("amount"), "");
            await type(field("worst"), worst);
            await press("#adv");
            await come();
            expect([worst, open(), ...says()]).toEqual([worst, "false", "Enter an amount", "", true]);
            await type(field("amount"), "0.01");
            await come();
        };
        await press("#whole");
        await closedWith("60000");
        expect([open(), !!doc.querySelector("#worst"), ...says()]).toEqual(["true", true, "Nothing to trade at this price", "", true]);
        // A WORST PRICE THAT IS NONE: the field to type one in is shown.
        await closedWith("0");
        expect([open(), !!doc.querySelector("#worst"), ...says()]).toEqual(["true", true, "Enter a worst price", "", true]);
    });
    it("an amount under the minimum is the reason, whatever else the exchange would refuse the order for: a Post only order under it, at a price that would trade now, leaves the fold closed", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        // (Played as an exchange that looks at the price before it looks at the size.)
        const ask = mock.quote.bind(mock);
        mock.quote = (order, atLeast) => (handler) => ask(order, atLeast)((does) => handler(order.kind === "POST_ONLY" && does.refused === "order too small" ? { ...does, refused: "would cross" } : does));
        const { field, press, says } = orderForm(doc);
        await press("#adv");
        await choose(doc, "kind", "POST_ONLY");
        await press("#adv");
        await type(field("price"), "70000");
        await type(field("amount"), "0.0001");
        expect([doc.querySelector("#adv")?.getAttribute("aria-expanded"), /^Minimum [\d.]+ BTC$/.test(String(says()[0])), says()[2]]).toEqual(["false", true, true]);
        // (of the minimum or more, the price is the reason, and the fold opens on the kind)
        await type(field("amount"), "0.01");
        expect([doc.querySelector("#adv")?.getAttribute("aria-expanded"), ...says()]).toEqual(["true", "This price would trade now", "", true]);
    });
    it("at another market the fold is closed again, and its line says what the form still has set", async () => {
        const doc = await page("");
        const { press } = orderForm(doc);
        await press("#adv");
        await choose(doc, "kind", "POST_ONLY");
        expect(foldShows(doc)).toEqual(["Advanced", "true", "kind kindinfo expires"]);
        await press("#pick");
        await press('button.row[data-mk="2"]');
        expect([strip(doc), ...foldShows(doc)]).toEqual(["My ether/USD", "Advanced · Post only", "false", ""]);
    });
    it("the button of somebody it does not trade for is never off, and nothing is said of what they have: signed out it is Sign in, with nothing held Deposit; a minimum is said to them as to anybody", async () => {
        let doc = await page("show=signedout");
        const signIn = vi.spyOn((globalThis as unknown as { exMock: Dummy }).exMock, "sign_in");
        let form = orderForm(doc);
        expect(form.says()).toEqual(["Sign in", "", false]);
        await type(form.field("price"), "63900.1234");
        await type(form.field("amount"), "900000");
        expect(form.says()).toEqual(["Sign in", "", false]);
        // (Its words are what it does for them; the minimum is said under it.)
        await type(form.field("amount"), "0.001");
        expect(form.says()).toEqual(["Sign in", "Minimum 0.001224 BTC", false]);
        await form.press("#go");
        expect(signIn).toHaveBeenCalledTimes(1);
        await act(async () => root?.unmount());

        // NOTHING AT THE EXCHANGE: the plugin's reading says she has not enough. That is not said: her button is Deposit.
        doc = await page("show=empty");
        const { parsePrice } = await import("./lib/price");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        form = orderForm(doc);
        expect(form.says()).toEqual(["Deposit", "", false]);
        await type(form.field("amount"), "1");
        const reading = await first(mock.quote({ market: 1, mode: "SPOT", side: "BUY", amount: 100_000_000n, limit: parsePrice(form.field("price").value, 8, 4, "BUY")!, kind: "STANDARD", expires: null, auto: true }, null));
        expect([reading.refused, ...form.says()]).toEqual(["insufficient funds", "Deposit", "", false]);
        await form.press("#go");
        // (the page's one Transfer dialog, from the wallet to Spot; opened from a market's form, the token is called as that market calls it)
        expect([doc.querySelector("#dlg h3")?.textContent, doc.querySelector<HTMLElement>("#mv")?.dataset.from, doc.querySelector<HTMLElement>("#mv")?.dataset.to, doc.querySelector("#mv-unit")?.textContent]).toEqual(["Transfer", "WALLET", "SPOT", "USD"]);
    });
    it("the depth chart's zooms: eight, from half a percent to half the price each side, then All; 2% to begin with; the one pressed is the one shown; the wheel moves one zoom and never past the last or the first; an order of hers marked far from the price widens the chart to the first zoom that holds it", async () => {
        const doc = await page("");
        const { field, press, until } = orderForm(doc);
        await press("#mode button:nth-child(2)");
        const zooms = () => [...doc.querySelectorAll("#zooms button")] as HTMLButtonElement[];
        const shown = () => zooms().filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent);
        expect(zooms().map((b) => b.textContent)).toEqual(["0.5%", "1%", "2%", "5%", "10%", "25%", "50%", "All"]);
        expect(shown()).toEqual(["2%"]);
        await act(async () => zooms()[6].click());
        expect(shown()).toEqual(["50%"]);
        // THE WHEEL (one step a turn, turns apart in time): out from 50% is All, and All is the last; in from 1% is 0.5%, the first.
        const real = Date.now.bind(Date);
        let ahead = 0;
        const clock = vi.spyOn(Date, "now").mockImplementation(() => real() + ahead);
        try {
            const wheel = async (deltaY: number) => {
                ahead += 1000;
                await act(async () => doc.querySelector("#plot .plotbox")!.dispatchEvent(new WheelEvent("wheel", { deltaY, bubbles: true })));
                return shown();
            };
            expect([await wheel(1), await wheel(1), await wheel(-1), await wheel(-1)]).toEqual([["All"], ["All"], ["50%"], ["25%"]]);
            await act(async () => zooms()[1].click());
            expect([await wheel(-1), await wheel(-1), await wheel(1)]).toEqual([["0.5%"], ["0.5%"], ["1%"]]);
        } finally {
            clock.mockRestore();
        }
        // HER ORDERS FAR UNDER THE PRICE (about 64,000): 20% under it is inside 25%, 30% inside 50%, 60% inside neither.
        const ids = () => [...doc.querySelectorAll("#acct tr[data-mark]")].map((r) => r.getAttribute("data-mark"));
        for (const [price, zoom] of [["51200", "25%"], ["44800", "50%"], ["25600", "All"]]) {
            await act(async () => zooms()[2].click());
            const before = ids();
            await type(field("price"), price);
            await type(field("amount"), "0.01");
            await press("#go");
            await until(() => ids().length === before.length + 1);
            await press(`#acct tr[data-mark="${ids().find((id) => !before.includes(id))}"]`);
            expect([price, shown()]).toEqual([price, [zoom]]);
        }
    });
    it("in a sheet, Show asks the wallet and what it answers is said in the sheet (the word at the foot of the page is under it); allowed, the figure is there to press", async () => {
        const doc = await page("show=nowallet");
        const mock = (globalThis as unknown as { exMock: { request_read(): Promise<unknown> } }).exMock;
        const allowed = mock.request_read.bind(mock);
        let asked = 0;
        mock.request_read = () => (asked++, Promise.resolve({ state: "REFUSED", id: null, refused: "the wallet is closed" }));
        await act(async () => (doc.querySelector('#atabs [data-atab="balances"]') as HTMLButtonElement).click());
        await act(async () => (doc.querySelector('#acct tr[data-token="2"] [data-fund="deposit"]') as HTMLButtonElement).click());
        await type(doc.querySelector("#mv-amt") as HTMLInputElement, "12.5");
        expect([doc.querySelector("#mv-avail"), doc.querySelector("#mv-max"), doc.querySelector("#mv-r-avail")?.textContent]).toEqual([null, null, "AvailableShow"]);
        await act(async () => (doc.querySelector("#mv-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([asked, doc.querySelector("#dlg #dmsg")?.textContent, doc.querySelectorAll("#dlg #dmsg button, #dlg #dmsg a").length]).toEqual([1, "The wallet is closed", 0]);
        // Allowed: the sheet stands as it was, with what is in the wallet where "Show" was.
        mock.request_read = allowed;
        await act(async () => (doc.querySelector("#mv-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([doc.querySelector("#mv-read"), doc.querySelector("#dlg #dmsg")?.textContent, (doc.querySelector("#mv-amt") as HTMLInputElement).value]).toEqual([null, "", "12.5"]);
        // (the sheet was opened from her balances: the token is called as they call it, by the name the market shown gives it; Max fills the amount with what the wallet has)
        expect([doc.querySelector("#mv-avail")?.textContent, doc.querySelector("#mv-unit")?.textContent]).toEqual(["82,000", "USD"]);
        await act(async () => (doc.querySelector("#mv-max") as HTMLButtonElement).click());
        expect((doc.querySelector("#mv-amt") as HTMLInputElement).value).toBe("82,000");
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
        expect(doc.querySelector("#acct .empty")?.textContent).toBe("No history yet");
        expect(doc.querySelector("#unread")).toBeNull();
        expect(doc.querySelector("#detailtext")?.textContent).not.toContain("history could not be read");
        await act(async () => root?.unmount());
        // WAITING IS NOT "NONE": while the first answer is still out the panel says nothing. No words, no mark, no press.
        doc = await page("show=waiting&atab=history");
        expect(doc.querySelector("#atabs [data-atab=history]")?.getAttribute("aria-pressed")).toBe("true");
        expect([doc.querySelector("#acct .empty")?.textContent, doc.querySelector("#acct")?.textContent]).toEqual(["", ""]);
        expect([doc.querySelector("#unread"), doc.querySelector("#notlive"), doc.querySelector("#reread"), doc.querySelector("#hlines"), doc.querySelector("#hresting")]).toEqual([null, null, null, null, null]);
    });
    it("the host holds this app's updates: where the badge is, Not live with the host's own reason and Refresh; after the person's press, Live, and the reason is gone", async () => {
        const { HELD_WORDS } = await import("./hooks-dummy");
        const doc = await page("show=held");
        const there = () => [doc.querySelector("#live .badge")?.textContent, doc.querySelector("#live #whynot")?.textContent ?? null, !!doc.querySelector("#live #refresh")];
        expect(there()).toEqual(["Not live", HELD_WORDS, true]);
        expect(doc.querySelector("#live .badge")?.classList.contains("off")).toBe(true);
        // (The reason is the badge's own, and nowhere else on the page.)
        expect((doc.body.textContent ?? "").split(HELD_WORDS).length).toBe(2);
        await act(async () => (doc.querySelector("#live #refresh") as HTMLButtonElement).click());
        expect(there()).toEqual(["Live", null, false]);
        expect(doc.querySelector("#live .badge")?.classList.contains("off")).toBe(false);
        expect(doc.body.textContent).not.toContain(HELD_WORDS);
    });
    it("not live with no reason given (the node at its limit, the plugin's own word): the badge and Refresh, and no words made up beside them", async () => {
        const doc = await page("show=busy");
        expect([doc.querySelector("#live .badge.off")?.textContent, doc.querySelector("#whynot"), !!doc.querySelector("#live #refresh")]).toEqual(["Not live", null, true]);
        await act(async () => (doc.querySelector("#live #refresh") as HTMLButtonElement).click());
        expect([doc.querySelector("#live .badge.off")?.textContent, doc.querySelector("#whynot"), !!doc.querySelector("#live #refresh")]).toEqual(["Not live", null, true]);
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
    it("a new market while the wallet has not answered yet: nothing to fill in and nothing to press but Cancel", async () => {
        const doc = await page("markets=none&show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        vi.spyOn(mock, "wallet_tokens").mockImplementation(() => () => {});
        await act(async () => (doc.querySelector("#firstmarket") as HTMLButtonElement).click());
        const primary = doc.querySelector("#dlg #ok") as HTMLButtonElement;
        expect([doc.querySelector("#dlg h3")?.textContent, primary.disabled, doc.querySelector("#m-b"), doc.querySelector("#m-q"), doc.querySelector("#m-fee")]).toEqual(["New market", true, null, null, null]);
    });
    it("the first market of a network is made from the page in two presses: the press that opens the sheet asks the wallet, once; the person's tokens as the wallet lists them, each with its handle whole; paid in from the wallet with the market, which keeps the short names its maker gave", async () => {
        const doc = await page("markets=none&show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const read = vi.spyOn(mock, "request_read"), make = vi.spyOn(mock, "create_market"), lists = vi.spyOn(mock, "wallet_tokens"); // prettier-ignore
        const primary = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        let presses = 0;
        const press = async (button: HTMLButtonElement) => (presses++, await act(async () => button.click()));
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 200 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        // (The wallet's list is asked while a market is being made, and not before; nor is the wallet asked to show it.)
        expect([lists.mock.calls.length, read.mock.calls.length]).toEqual([0, 0]);
        await press(doc.querySelector("#firstmarket") as HTMLButtonElement);
        // Nothing at the exchange, and the wallet has not let this app read: the press that opened the sheet was the ask.
        await until(() => primary()?.textContent === "Create");
        expect([lists.mock.calls.length, read.mock.calls.length, presses]).toEqual([1, 1, 1]);
        // The sheet stands, with the person's tokens as the wallet lists them (each with its handle whole, none left out, and
        // no "Other…": everything of theirs is listed), the first two chosen, and what there is of each.
        await act(async () => (doc.querySelector("#m-base") as HTMLButtonElement).click());
        expect([...doc.querySelectorAll("#m-base-list [role=option]")].map((o) => [o.querySelector(".nm")?.textContent ?? null, o.querySelector(".hd")?.textContent ?? o.textContent])).toEqual([
            [null, "psi"], ["US Dollar", "mybank.usd"], ["Bitcoin", "bridge-a.btc-main"], ["US Dollar", "mybanc.usd"], ["Savings Dollar 2027", "intercontinentalexchange+255.usd-savings-2027-a"],
        ]); // prettier-ignore
        await act(async () => (doc.querySelector("#m-base") as HTMLButtonElement).click());
        expect([doc.querySelector("#dlg h3")?.textContent, chosenToken(doc, "m-base"), chosenToken(doc, "m-quote")]).toEqual(["New market", "1", "2"]);
        // (each token's short name is offered from its handle's own name, and the amounts are written with it)
        expect([shortNames(doc), doc.querySelector("#m-bmax")?.textContent, doc.querySelector("#m-qmax")?.textContent]).toEqual([["PSI", "USD"], "50,000 PSI", "82,000 USD"]);
        // MORE THAN THERE IS: the button is off and the line says of which token, with no press; a press sends nothing.
        await type(doc.querySelector("#m-b") as HTMLInputElement, "50000.0001");
        await type(doc.querySelector("#m-q") as HTMLInputElement, "250");
        expect(sheetSays(doc)).toEqual(["Create", "Not enough PSI", true]);
        await act(async () => primary().click());
        expect([make.mock.calls.length, ...sheetSays(doc)]).toEqual([0, "Create", "Not enough PSI", true]);
        await type(doc.querySelector("#m-q") as HTMLInputElement, "82000.0001");
        await type(doc.querySelector("#m-b") as HTMLInputElement, "1000");
        expect(sheetSays(doc)).toEqual(["Create", "Not enough USD", true]);
        await type(doc.querySelector("#m-q") as HTMLInputElement, "250");
        expect(sheetSays(doc)).toEqual(["Create", "", false]);
        await press(primary());
        await until(() => !doc.querySelector("#dlg"));
        expect(make.mock.calls).toEqual([[1, 2, 10_000_000n, 2_500_000n, 1000, { base: "PSI", quote: "USD" }]]);
        expect([presses, read.mock.calls.length]).toEqual([2, 1]);
        // The market stands and is the one shown, by its maker's short names, each handle whole under its own; what it took
        // came out of the wallet, and nothing is left beside it.
        await until(() => strip(doc) === "PSI/USD");
        expect([strip(doc), handles(doc)]).toEqual(["PSI/USD", ["psi", "mybank.usd"]]);
        expect(readRows(await first(mock.balances([1, 2]))).map((b) => [b.wallet, b.spot])).toEqual([[490_000_000n, 0n], [817_500_000n, 0n]]); // prettier-ignore
    });
    it("the wallet's question declined when the sheet opened: it is not asked again by itself; the one thing to press is Show wallet, which asks again", async () => {
        const doc = await page("markets=none&show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const read = vi.spyOn(mock, "request_read").mockImplementationOnce(() => Promise.resolve({ state: "REFUSED", id: null, refused: "declined" }));
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 200 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        await act(async () => (doc.querySelector("#firstmarket") as HTMLButtonElement).click());
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect([read.mock.calls.length, ...sheetSays(doc), doc.querySelector("#m-b"), doc.querySelector("#m-fee"), (doc.querySelector("#m-base") as HTMLButtonElement).disabled]).toEqual([1, "Show wallet", "Declined", false, null, null, true]);
        // (Answers of the wallet's list arriving again, as they do whenever anything of the person's changes, ask nothing.)
        await act(async () => void (await mock.deposit(1, 1n, "SPOT", null, false)));
        expect(read.mock.calls.length).toBe(1);
        await act(async () => (doc.querySelector("#dlg #ok") as HTMLButtonElement).click());
        await until(() => doc.querySelector("#dlg #ok")?.textContent === "Create");
        expect([read.mock.calls.length, doc.querySelector("#dlg h3")?.textContent, !!doc.querySelector("#m-b")]).toEqual([2, "New market", true]);
    });
    it("a new market's tokens are the wallet's and the exchange's together, and what there is of one is both; with the wallet not shown each list ends with Other…, which asks it and leaves the choice as it was", async () => {
        const open = async (query: string) => {
            const doc = await page(query);
            await act(async () => (doc.querySelector("#pick") as HTMLButtonElement).click());
            await act(async () => (doc.querySelector("#newmk") as HTMLButtonElement).click());
            return doc;
        };
        const entries = (doc: Document, id: string) => [...doc.querySelectorAll(`#${id}-list [role=option]`)].map((o) => o.getAttribute("data-v"));
        let doc = await open("");
        // (What the exchange holds first, in its order: mybank.usd, 25,000 there and 82,000 in the wallet. Against it the
        // first token that makes a market there is not yet.)
        expect([doc.querySelector("#dlg #ok")?.textContent, chosenToken(doc, "m-base"), chosenToken(doc, "m-quote"), doc.querySelector("#m-bmax")?.textContent]).toEqual(["Create", "2", "11", "107,000 USD"]);
        // An amount the exchange balance alone does not hold is taken: what it lacks comes from the wallet.
        const made = vi.spyOn((globalThis as unknown as { exMock: Dummy }).exMock, "create_market");
        await type(doc.querySelector("#m-b") as HTMLInputElement, "30000");
        await type(doc.querySelector("#m-q") as HTMLInputElement, "0.1");
        await act(async () => (doc.querySelector("#dlg #ok") as HTMLButtonElement).click());
        expect([doc.querySelector("#dlg #dmsg")?.textContent, made.mock.calls]).toEqual(["", [[2, 11, 300_000_000n, 10_000_000n, 1000, { base: "USD", quote: "BTCMAINS" }]]]);
        await act(async () => root?.unmount());

        // THE WALLET NOT SHOWN, but two tokens at the exchange: a market can be made of those. Nothing is asked by itself,
        // and no second way to ask stands beside the lists.
        doc = await open("show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const read = vi.spyOn(mock, "request_read").mockImplementationOnce(() => Promise.resolve({ state: "REFUSED", id: null, refused: "declined" }));
        expect([doc.querySelector("#dlg #ok")?.textContent, doc.querySelector("#m-bmax")?.textContent, read.mock.calls.length]).toEqual(["Create", "25,000 USD", 0]);
        for (const id of ["m-base", "m-quote"]) {
            await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
            expect([id, entries(doc, id)]).toEqual([id, ["2", "3", "4", "1", "5", "11", "other"]]);
            await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
        }
        await pickToken(doc, "m-quote", "4");
        await act(async () => (doc.querySelector("#m-quote") as HTMLButtonElement).click());
        // DECLINED: nothing changes, and Other… is still there.
        await act(async () => (doc.querySelector('#m-quote-list [data-v="other"]') as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([read.mock.calls.length, entries(doc, "m-quote"), chosenToken(doc, "m-quote"), doc.querySelector("#dlg #dmsg")?.textContent]).toEqual([1, ["2", "3", "4", "1", "5", "11", "other"], "4", "Declined"]);
        // ALLOWED: the list holds the wallet's tokens too, Other… is gone, the choice is the one it was, and what there is counts the wallet.
        await act(async () => (doc.querySelector('#m-quote-list [data-v="other"]') as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([read.mock.calls.length, entries(doc, "m-quote"), chosenToken(doc, "m-base"), chosenToken(doc, "m-quote"), doc.querySelector("#dlg h3")?.textContent]).toEqual([2, ["2", "3", "4", "1", "5", "11", "9", "10"], "2", "4", "New market"]);
        await act(async () => (doc.querySelector("#m-quote") as HTMLButtonElement).click());
        expect(doc.querySelector("#m-bmax")?.textContent).toBe("107,000 USD");
    });
    it("a new market's two tokens stay as the sheet first showed them when the wallet's list comes after it: the list adds to what can be chosen and moves neither token, typed against or not; a token moves at the person's own choice only", async () => {
        // The exchange knows two of the person's tokens, the dollar and Bitcoin (which have a market). The wallet's list,
        // which has three more, is held back until `come`. (Met on a node: "Priced in" went to a token the list had
        // brought, under an amount typed.)
        let come = () => {};
        const open = async () => {
            const doc = await page("", (mock) => {
                const balances = mock.balances, list = mock.wallet_tokens; // prettier-ignore
                vi.spyOn(mock, "balances").mockImplementation((asked) => (tell) => balances(asked)((rows) => tell(readRows(rows).filter((r) => r.token.id === 2 || r.token.id === 3))));
                vi.spyOn(mock, "wallet_tokens").mockImplementation((tell) => {
                    let stop = () => {};
                    come = () => void (stop = list(tell));
                    return () => stop();
                });
            });
            await act(async () => (doc.querySelector("#pick") as HTMLButtonElement).click());
            await act(async () => (doc.querySelector("#newmk") as HTMLButtonElement).click());
            return doc;
        };
        /** What a row's list offers (opened and closed again). */
        const offered = async (doc: Document, id: string) => {
            await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
            const now = [...doc.querySelectorAll(`#${id}-list [role=option]`)].map((o) => o.getAttribute("data-v"));
            await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
            return now;
        };
        const tokens = (doc: Document) => [chosenToken(doc, "m-base"), chosenToken(doc, "m-quote")];
        let doc = await open();
        const first = [tokens(doc), await offered(doc, "m-quote")];
        // NOTHING TYPED, and the list comes. Neither token moves (of what the list brought, the Savings Dollar, 10, is
        // the first that makes a market with the dollar that there is not yet), and all it brought can be chosen.
        await act(async () => come());
        expect([first[0], tokens(doc)]).toEqual([["2", "3"], ["2", "3"]]);
        expect([first[1], await offered(doc, "m-quote")]).toEqual([["2", "3"], ["2", "3", "1", "9", "10"]]);
        // THE PERSON'S OWN CHOICE moves a token, and the other row's stands as it stood...
        await pickToken(doc, "m-base", "10");
        expect(tokens(doc)).toEqual(["10", "3"]);
        // ...but for the one case in which it cannot: the person makes this row's token of it, and it is chosen anew.
        await pickToken(doc, "m-base", "3");
        expect(tokens(doc)).toEqual(["3", "1"]);
        await act(async () => root?.unmount());

        // TYPED AGAINST, as it was met: the tokens stand under the amounts, which are as they were typed.
        doc = await open();
        await type(doc.querySelector("#m-b") as HTMLInputElement, "100");
        await type(doc.querySelector("#m-q") as HTMLInputElement, "0.002");
        await act(async () => come());
        expect([tokens(doc), (doc.querySelector("#m-b") as HTMLInputElement).value, (doc.querySelector("#m-q") as HTMLInputElement).value]).toEqual([["2", "3"], "100", "0.002"]);
    });
    it("two tokens that differ in places and in worth (4 and 8; 0.0000075 of the second pays for one of the first): a price has the places that say it, an amount its own token's, to the last", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        const press = (selector: string) => act(async () => (doc.querySelector(selector) as HTMLButtonElement).click());
        const choose = (id: string, value: string) => pickToken(doc, id, value);
        const said = (selector: string) => doc.querySelector(selector)?.textContent ?? "";
        // PSI has 4 places and BTC 8. A pool of 40,000 PSI and 0.3 BTC: one PSI is 0.0000075 BTC.
        // (Its maker calls the second token BTC: typed in small letters, the box makes them capitals.)
        const make = async (quote: string, amount: string, fee: string, pair: string, name?: string) => {
            await press("#pick");
            await press("#newmk");
            await choose("m-base", "1");
            await choose("m-quote", quote);
            if (name) await type(doc.querySelector("#m-quote-name") as HTMLInputElement, name);
            await type(doc.querySelector("#m-b") as HTMLInputElement, "20000");
            await type(doc.querySelector("#m-q") as HTMLInputElement, amount);
            await type(doc.querySelector("#m-fee") as HTMLInputElement, fee);
            await press("#dlg #ok");
            await until(() => !doc.querySelector("#dlg") && strip(doc) === pair && said("#feestat") === fee + "%");
            expect([strip(doc), said("#feestat")]).toEqual([pair, fee + "%"]);
        };
        await make("3", "0.15", "0.30", "PSI/BTC", "btc");
        // THE PRICE: four digits that say something (five places would make 0.00001 of it), and the pool's size in BTC is not "0".
        expect([said("#last"), said("#poolstat")]).toEqual(["0.000007500", "0.3 BTC"]);
        // A PRICE IS TYPED WHOLE, and the form answers with where it rests.
        await type(doc.querySelector("#price") as HTMLInputElement, "0.000007123");
        expect((doc.querySelector("#price") as HTMLInputElement).value).toBe("0.000007123");
        await until(() => !!doc.querySelector("#rests"));
        expect(said("#rests")).toMatch(/^0\.0000071\d+$/);
        // A BUY OF 3 PSI AT THE MARKET would pay 0.0000225 BTC: under the exchange's least (10,000 of BTC's smallest units, fee
        // included). The button says that least, in BTC, while the amount is typed, and is off: nothing is sent.
        const before = readRows(await first(mock.balances([3])))[0].spot;
        const go = doc.querySelector("#go") as HTMLButtonElement, sent = vi.spyOn(mock, "take"); // prettier-ignore
        await press(".types button:nth-child(2)");
        await type(doc.querySelector("#amount") as HTMLInputElement, "3");
        await until(() => go.disabled);
        expect([said("#go"), said("#msg"), go.disabled]).toEqual(["Minimum 0.0001 BTC", "", true]);
        await press("#go");
        expect([said("#go"), sent.mock.calls.length, readRows(await first(mock.balances([3])))[0].spot]).toEqual(["Minimum 0.0001 BTC", 0, before]);
        // A BUY OF 30 PSI costs some 0.000226 BTC with its fee: what is left is read to the last place.
        await type(doc.querySelector("#amount") as HTMLInputElement, "30");
        await until(() => /\d/.test(said("#est")) && !go.disabled);
        expect([said("#est"), said("#go"), said("#msg")]).toEqual([expect.stringMatching(/^≈ 0\.000226\d* BTC$/), "Buy PSI", ""]);
        await press("#go");
        await until(() => said("#toast").startsWith("Bought"));
        const after = readRows(await first(mock.balances([3])))[0].spot;
        expect([said("#toast"), before - after > 22500n && before - after < 23000n]).toEqual(["Bought 30 PSI", true]);
        await press('#atabs [data-atab="balances"]');
        const written = (atoms: bigint) => `0.${String(atoms).padStart(8, "0").replace(/0+$/, "")}`;
        await until(() => said('#acct tr[data-token="3"] [data-available]') === written(after));
        expect(said('#acct tr[data-token="3"] [data-available]')).toBe(written(after));
        expect(written(after).length).toBeGreaterThan(8);
        // The person's shares are worth some 0.3 BTC (the pool's 0.15 and what the purchase paid, twice), which is not "0"; nor is the pool's size.
        const made = (await first(mock.markets(100, null))).find((m) => m.base.id === 1 && m.quote.id === 3)!, pool = made.pool; // prettier-ignore
        expect(said(`#acct tr[data-token="${made.share_token}"] [data-share-worth]`)).toBe("≈ 0.3005 BTC");
        // LEAVING THE POOL with every share: what comes back, each amount in its own token's places.
        await press('#atabs [data-atab="pool"]');
        expect(said("#poolsize")).toBe("0.3005 BTC");
        await press('[data-pool="leave"]');
        await press("#x-max");
        await until(() => /\d/.test(said("#x-out")));
        const back = /^([\d,.]+) PSI \+ (0\.\d+) BTC$/.exec(said("#x-out"));
        expect(back?.[2]).toBe(written(pool.quote + pool.fee_quote));
        expect(written(pool.quote + pool.fee_quote)).toMatch(/^0\.1502\d*[1-9]$/);
        await press("#dlg button.ghost");

        // THE OTHER WAY ROUND IN PLACES: priced in USD (4 places) at 0.000015. The price still has its digits, and is typed with them.
        // (mybanc.usd, which no pool prices against psi: of the two tokens of a market there is, the one amount follows from the other.)
        await make("9", "0.3", "0.40", "PSI/USD");
        expect(said("#last")).toBe("0.00001500");
        await press(".types button:nth-child(1)");
        // (The form's own price, where the person has typed none for this market and its book has no order to begin
        // from: the market's price, 0.000015, which nobody is typing, taken to the grid at once: for a purchase the grid
        // price at or under it, 1006 * 2^-26 = 0.0000149905..., written with the market's digits.)
        expect((doc.querySelector("#price") as HTMLInputElement).value).toBe("0.00001499");
        await type(doc.querySelector("#price") as HTMLInputElement, "0.00001432");
        expect((doc.querySelector("#price") as HTMLInputElement).value).toBe("0.00001432");
        await until(() => !!doc.querySelector("#rests"));
        expect(said("#rests")).toMatch(/^0\.0000143\d*$/);
    });
    // AN ACCOUNT IS A NUMBER (long account names, gofractally/psibase#2608): a name the coding does not hold is
    // hashed, and the text of its number (`#` and 13 characters) is another text of the same account.
    it("the person is one account under either text of its number: said by the other text, nothing of theirs is asked again; another account's is", async () => {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off");
        vi.resetModules();
        const { hooks } = await import("#hooks");
        let say: (session: { user: string | null }) => void = () => undefined;
        hooks.session = (handler) => {
            say = handler;
            handler({ user: "tkbznonku" });
            return () => undefined;
        };
        const opened = vi.spyOn(hooks, "orders");
        const { App } = await import("./app");
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        await act(async () => say({ user: "#lahl5g6q6hxia" }));
        expect(opened.mock.calls.length).toBe(1);
        await act(async () => say({ user: "bob" }));
        expect(opened.mock.calls.length).toBe(2);
    });
    it("nobody signed in: the form offers Sign in and the account shows nothing of anybody", async () => {
        const doc = await page("show=signedout");
        expect(doc.querySelector("#go")?.textContent).toBe("Sign in");
        expect(doc.querySelectorAll("#acct tr").length).toBe(0);
        expect(doc.querySelector("#avail")?.textContent).toBe("—");
    });
});

const mockOf = () => (globalThis as unknown as { exMock: Dummy }).exMock;
const press = (doc: Document, selector: string) => act(async () => (doc.querySelector(selector) as HTMLElement).click());
const field = (doc: Document, selector: string) => doc.querySelector(selector) as HTMLInputElement;
const until = async (done: () => boolean) => {
    for (let i = 0; i < 200 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
};
/**
 * A token as it is drawn: its short name, its handle where the page writes it (null: it does not, here), what a pointer
 * over it is told, its coin (a picture's address, or a disc's letter) and the coin's other side (null: it has one side).
 */
const drawn = (tok: Element) => {
    const face = (f: Element | null) => (f ? (f.getAttribute("src") ?? f.getAttribute("data-l")) : null);
    return {
        name: tok.querySelector(":scope > .nm, :scope > .nh > .nm")?.textContent ?? null,
        handle: tok.querySelector(":scope > .nh > .hd")?.textContent ?? null,
        title: tok.getAttribute("title"),
        coin: face(tok.querySelector(":scope > .coin .face:not(.back)")),
        back: face(tok.querySelector(":scope > .coin .face.back")),
    };
};
const named = (tok: Element | null) => tok && drawn(tok).name;

describe("how a token is shown", () => {
    it("its short name is the person's own label before the name the market's maker gave it, that before its issuer's, and with none of them its handle; her balances name a token as the page does, never by its handle where a market's maker named it; without a picture its coin is a lettered disc", async () => {
        const doc = await page("market=2&atab=balances");
        const [psi, usd, , ether] = readRows(await first(mockOf().balances([1, 2, 3, 4]))).map((b) => b.token);
        const market = (await first(mockOf().markets(100, null))).find((m) => m.id === 2)!;
        // (etherfund.eth: its issuer calls it Ether, the market's maker ETH, the person labelled it My ether; it has no picture.)
        expect([ether.issuer_name, ether.own_name, market.base_name, market.quote_name, usd.issuer_name]).toEqual(["Ether", "My ether", "ETH", "USD", "US Dollar"]);
        // IN THE MARKET: her own label for the one; the maker's name for the other, which she has not labelled.
        expect([strip(doc), named(doc.querySelector("#bk-a .tok")), named(doc.querySelector("#bk-p .tok")), named(doc.querySelector("#avail .tok"))]).toEqual(["My ether/USD", "My ether", "USD", "USD"]);
        expect(drawn(doc.querySelector("#bk-a .tok")!)).toEqual({ name: "My ether", handle: null, title: "My ether · etherfund.eth", coin: "e", back: "e" });
        // HER BALANCES: one of the shown market's two tokens reads as the strip reads it (USD, not its issuer's "US Dollar"); her own
        // label; and a token of another market by the short name that market's maker gave it, never by its handle (psi, the long one).
        expect([2, 4, 1, 11].map((id) => named(doc.querySelector(`#acct tr[data-token="${id}"] .tok`)))).toEqual(["USD", "My ether", "PSI", "BTCS"]);
        expect(drawn(doc.querySelector('#acct tr[data-token="1"] .tok')!)).toEqual({ name: "PSI", handle: null, title: "PSI · psi", coin: psi.coin, back: null });
        // THE RULE ITSELF: the market shown before any other; a market that gave the token no name names it nowhere; a pool's shares
        // and a token no market names are named in none (their pool's name; the issuer's name, else the handle).
        const { namedIn, tokenLabel } = await import("./view");
        const tk = (id: number, name: string, issuer?: string) => ({ id, name, precision: 2, listable: true, issuer_name: issuer ?? null }) as unknown as Parameters<typeof namedIn>[0];
        const mk = (id: number, base: number, quote: number, base_name: string, quote_name: string, share = 0) => ({ ...market, id, base: tk(base, `i.t${base}`), quote: tk(quote, `i.t${quote}`), base_name, quote_name, share_token: share });
        // (market 4 is of market 2's shares, token 40, which its maker called POOLX; market 5 calls token 14 CASH, as market 1 calls token 11)
        const list = [mk(1, 10, 11, "", "CASH"), mk(2, 10, 12, "GOLD", "SILV", 40), mk(3, 12, 11, "AG", "C"), mk(4, 40, 11, "POOLX", "C"), mk(5, 14, 10, "CASH", "")];
        const reads = (id: number, shown: number | null, issuer?: string) => tokenLabel(tk(id, `i.t${id}`, issuer), list, namedIn(tk(id, `i.t${id}`), list.find((m) => m.id === shown), list));
        expect([reads(12, 3), reads(12, 1), reads(11, 2), reads(10, 1), reads(10, 3), reads(13, 1), reads(13, 1, "Thirteen"), namedIn(tk(40, "i.t40"), list[3], list)]).toEqual(["AG", "SILV", "CASH", "i.t10", "GOLD", "i.t13", "Thirteen", null]);
        // (rows that read alike BY THOSE NAMES are the ones told apart: 11 and 14 are both CASH on the page of market 1, and their handles differ)
        const { tokensAlike: alikeBy } = await import("./view");
        expect([...alikeBy([tk(11, "i.t11"), tk(14, "i.t14"), tk(12, "i.t12")], list, list[0])].sort()).toEqual([11, 14]);
        // The maker's name and the issuer's are nowhere said of the token she labelled.
        expect([doc.body.textContent?.includes("ETH"), doc.body.textContent?.includes("Ether")]).toEqual([false, false]);
        // A DISC'S LETTER is the first of the token's own name; its other side's, the first of its issuer's. A handle that names no issuer has no other side.
        const { tokenShown } = await import("./view");
        const disc = (name: string) => [tokenShown({ id: 99, name, precision: 2, listable: true }, [])].map((s) => [s.letter, s.backLetter])[0];
        expect([disc("zeta-fund.alpha"), disc("alpha")]).toEqual([["a", "z"], ["a", null]]);
    });
    it("a handle is written whole once on the page, in the market's strip under the short name; everywhere else the token has its short name and the whole is what a pointer over it is told", async () => {
        const doc = await page("market=5");
        const LONG = ["bridge-a-custody-trust.btc-main-settled", "intercontinentalexchange+255.usd-savings-2027-a"];
        expect([strip(doc), handles(doc)]).toEqual(["BTCS/USD27", LONG]);
        // A LONG HANDLE MAY BREAK after its own marks, and never so that fewer than four characters stand alone at its end: "…2027-a" goes together.
        const pieces = (hd: Element) => [...hd.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent);
        expect([...doc.querySelectorAll("#pair .hd")].map(pieces)).toEqual([["bridge-", "a-", "custody-", "trust.", "btc-", "main-", "settled"], ["intercontinentalexchange+", "255.", "usd-", "savings-", "2027-a"]]);
        const times = (text: string) => doc.body.textContent!.split(text).length - 1;
        expect(LONG.map(times)).toEqual([1, 1]);
        // Every other token of the page: a coin, a short name, no handle written, and the whole in its title.
        const rest = [...doc.querySelectorAll("#app .tok")].filter((t) => !t.closest("#pair"));
        expect(rest.length).toBeGreaterThan(8);
        expect(rest.filter((t) => t.classList.contains("full") || t.querySelector(".hd") || !t.querySelector(".coin") || !drawn(t).name)).toEqual([]);
        expect([drawn(doc.querySelector("#bk-a .tok")!).title, drawn(doc.querySelector("#bk-p .tok")!).title]).toEqual([`BTCS · ${LONG[0]}`, `USD27 · ${LONG[1]}`]);
        expect([doc.querySelector("#go")?.textContent, named(doc.querySelector("#avail .tok"))]).toEqual(["Enter an amount", "USD27"]);
    });
    it("a pool's shares are called by their pool outside a market, by the name a market's maker gave them in it, drawn as half a coin of each of the pool's two tokens, and never by the wallet's word for them", async () => {
        const doc = await page("market=4&atab=balances");
        const [usd, btc] = readRows(await first(mockOf().balances([2, 3]))).map((b) => b.token);
        const halves = (tok: Element) => [...tok.querySelectorAll(":scope > .coin.two > .coin .face")].map((c) => c.getAttribute("src"));
        const row = doc.querySelector('#acct tr[data-token="5"] .tok')!, inStrip = doc.querySelector("#pair .tok")!; // prettier-ignore
        expect([named(row), drawn(row).title, halves(row)]).toEqual(["BTC/USD Pool", "BTC/USD Pool · bridge-a.btc-main/mybank.usd Pool", [btc.coin, usd.coin]]);
        expect([strip(doc), handles(doc), halves(inStrip)]).toEqual(["BTCUSD/USD", ["bridge-a.btc-main/mybank.usd Pool", "mybank.usd"], [btc.coin, usd.coin]]);
        expect(doc.body.textContent).not.toMatch(/ex\.#\d/);
    });
    it("two tokens their issuers and the market's maker call the same are told apart by what is drawn: each its own coin and, where the handle is written, its own handle", async () => {
        const doc = await page("market=6");
        const [fake, real] = readRows(await first(mockOf().balances([9, 2]))).map((b) => b.token);
        expect([fake.issuer_name, real.issuer_name, fake.coin !== real.coin, fake.issuer_coin !== real.issuer_coin]).toEqual(["US Dollar", "US Dollar", true, true]);
        expect([...doc.querySelectorAll("#pair .tok")].map(drawn)).toEqual([
            { name: "USD", handle: "mybanc.usd", title: null, coin: fake.coin, back: fake.issuer_coin },
            { name: "USD", handle: "mybank.usd", title: null, coin: real.coin, back: real.issuer_coin },
        ]);
        expect([drawn(doc.querySelector("#bk-a .tok")!), drawn(doc.querySelector("#bk-p .tok")!)]).toEqual([
            { name: "USD", handle: null, title: "USD · mybanc.usd", coin: fake.coin, back: fake.issuer_coin },
            { name: "USD", handle: null, title: "USD · mybank.usd", coin: real.coin, back: real.issuer_coin },
        ]);
        await type(field(doc, "#amount"), "5");
        await until(() => doc.querySelector("#go")?.textContent !== "Enter an amount");
        expect([doc.querySelector("#go")?.textContent, drawn(doc.querySelector("#go .tok")!).coin]).toEqual(["Buy USD", fake.coin]);
    });
    it("of the rows of one list, those that read alike and are not the same thing, and only those, are written with their handles: her balances' dollar and its look-alike; the menu's two markets called BTC/USD", async () => {
        // HER BALANCES name a token as the page does: the dollar is the shown market's USD, and its look-alike is USD in the market it is in.
        let doc = await page("atab=balances");
        const rows = () => [...doc.querySelectorAll("#acct tbody tr[data-token]")].map((r) => [Number(r.getAttribute("data-token")), drawn(r.querySelector(".held .tok")!)] as const);
        expect(rows().filter(([, t]) => t.name === "USD").map(([id, t]) => [id, t.handle])).toEqual([[2, "mybank.usd"], [9, "mybanc.usd"]]);
        expect(rows().length).toBeGreaterThan(6);
        expect(rows().filter(([id, t]) => id !== 2 && id !== 9 && (t.handle !== null || !t.name)).map(([id]) => id)).toEqual([]);
        await act(async () => root?.unmount());
        // THE MENU as the sample network is: no two markets read alike (four of them end in USD, and one is USD/USD), and none has a handle written.
        const menu = async (query: string) => {
            doc = await page(query);
            await press(doc, "#pick");
            return [...doc.querySelectorAll("#picker [data-mk]")].map((r) => [Number(r.getAttribute("data-mk")), [...r.querySelectorAll("b > .pair > .tok")].map((t) => drawn(t).name).join("/"), [...r.querySelectorAll("b > .pair > .tok")].map((t) => drawn(t).handle)] as const);
        };
        expect(await menu("")).toEqual([[1, "BTC/USD", [null, null]], [2, "My ether/USD", [null, null]], [3, "PSI/USD", [null, null]], [4, "BTCUSD/USD", [null, null]], [5, "BTCS/USD27", [null, null]], [6, "USD/USD", [null, null]]]); // prettier-ignore
        await act(async () => root?.unmount());
        // WITH ONE MARKET MORE that its maker also called BTC/USD, of the same coin against the look-alike dollar: those two, and no other.
        expect(await menu("markets=alike")).toEqual([[1, "BTC/USD", ["bridge-a.btc-main", "mybank.usd"]], [2, "My ether/USD", [null, null]], [3, "PSI/USD", [null, null]], [4, "BTCUSD/USD", [null, null]], [5, "BTCS/USD27", [null, null]], [6, "USD/USD", [null, null]], [7, "BTC/USD", ["bridge-a.btc-main", "mybanc.usd"]]]); // prettier-ignore
        // THE RULE ITSELF, on lists made for it: a market reads as BOTH its names and is BOTH its tokens.
        const { marketsAlike, tokensAlike } = await import("./view");
        const sample = (await first(mockOf().markets(100, null)))[0];
        const token = (id: number, name: string) => ({ id, name, precision: 4, listable: true });
        const market = (id: number, base: number, quote: number, names: string) => ({ ...sample, id, share_token: 900 + id, base: token(base, `issuer${base}.t`), quote: token(quote, `issuer${quote}.t`), base_name: names.split("/")[0], quote_name: names.split("/")[1] }); // prettier-ignore
        const marked = (...list: ReturnType<typeof market>[]) => [...marketsAlike(list)].sort();
        // the same first name and another second, the same second and another first: neither reads as another does
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 31, 33, "X/Z"), market(3, 34, 32, "W/Y"))).toEqual([]);
        // the same words for other tokens: another first token, another second, the two the other way round
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 35, 32, "X/Y"), market(3, 31, 33, "X/Z"))).toEqual([1, 2]);
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 31, 36, "X/Y"), market(3, 34, 32, "W/Y"))).toEqual([1, 2]);
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 32, 31, "X/Y"))).toEqual([1, 2]);
        // the same two tokens under the same words (the same market at another fee): a handle would not tell them apart, and none is written;
        // with a third that is something else, all three read alike
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 31, 32, "X/Y"))).toEqual([]);
        expect(marked(market(1, 31, 32, "X/Y"), market(2, 31, 32, "X/Y"), market(3, 31, 37, "X/Y"))).toEqual([1, 2, 3]);
        // tokens: by the name they have outside any market; the same token twice in a list is one thing
        const named3 = (id: number, issuer_name: string) => ({ ...token(id, `issuer${id}.t`), issuer_name });
        expect([...tokensAlike([named3(1, "Gold"), named3(2, "Silver"), named3(3, "Gold"), named3(2, "Silver")], [])].sort()).toEqual([1, 3]);
    });
    it("two markets of the same two tokens are told apart by their fee wherever a row could read as the other's: a market's cell in the account's tables, the name of its pool's shares, the market menu; a market that is the only one of its two tokens keeps its plain name", async () => {
        // THE SAMPLE NETWORK WITH ONE MARKET MORE of BTC and USD, at 0.30% (the first is at 0.10%). She has orders in both, and one in ETH/USD.
        let doc = await page("markets=twin&atab=orders");
        const cell = (row: Element) => (row.querySelector(".pair-fee") ?? row.querySelector(".pair"))?.textContent ?? null;
        expect(Object.fromEntries([...doc.querySelectorAll("#acct tr[data-mark]")].map((r) => [r.getAttribute("data-mark"), cell(r)]))).toEqual({ 9101: "BTC/USD 0.10%", 9102: "BTC/USD 0.10%", 9107: "BTC/USD 0.10%", 9110: "My ether/USD", 9115: "BTC/USD 0.30%" });
        expect(doc.querySelector("#cancelall")?.textContent).toBe("Cancel all BTC/USD 0.10%");
        // (the strip says the market's fee beside its name already: the name is the two tokens)
        expect([strip(doc), doc.querySelector("#pick .fee"), doc.querySelector("#feestat")?.textContent]).toEqual(["BTC/USD", null, "0.10%"]);
        // THE MENU: every row says its market's fee in the row's own place, and not a second time beside the name; the two rows that would read
        // alike differ by it, and no handle is written for them. A market said to be the side pool of one of the two says of which, by its fee.
        await press(doc, "#pick");
        const menu = () => [...doc.querySelectorAll("#picker [data-mk]")].map((r) => [Number(r.getAttribute("data-mk")), [...r.querySelectorAll("b > .pair > .tok")].map((t) => drawn(t).name).join("/"), r.querySelector(":scope > .fee")?.textContent, r.querySelector("b > .pair-fee"), r.querySelector(".hd"), r.querySelector(".sidetag")?.textContent ?? null]);
        expect(menu()).toEqual([[1, "BTC/USD", "0.10%", null, null, null], [2, "My ether/USD", "0.15%", null, null, null], [3, "PSI/USD", "0.30%", null, null, null], [4, "BTCUSD/USD", "0.10%", null, null, "Side pool of BTC/USD 0.10%"], [5, "BTCS/USD27", "0.10%", null, null, null], [6, "USD/USD", "0.10%", null, null, null], [8, "BTC/USD", "0.30%", null, null, null]]); // prettier-ignore
        await act(async () => root?.unmount());
        // THE SHARES OF THE TWO POOLS (her balances): each called by its pool and its pool's fee, the fee a piece of its own after the name; neither needs its handle
        doc = await page("markets=twin&atab=balances");
        const shares = (id: number) => [doc.querySelector(`#acct tr[data-token="${id}"] .held .tok`)!].map((t) => [drawn(t).name, t.querySelector(":scope > .fee")?.textContent ?? null, drawn(t).handle, drawn(t).title])[0];
        expect([shares(5), shares(15)]).toEqual([
            ["BTC/USD Pool", " 0.10%", null, "BTC/USD Pool 0.10% · bridge-a.btc-main/mybank.usd Pool 0.10%"],
            ["BTC/USD Pool", " 0.30%", null, "BTC/USD Pool 0.30% · bridge-a.btc-main/mybank.usd Pool 0.30%"],
        ]);
        // (where a market's maker named the shares, in that market, they have that name and no fee: BTCUSD/USD)
        await press(doc, "#pick");
        await press(doc, '#picker [data-mk="4"]');
        expect([strip(doc), doc.querySelector("#bk-a .tok")?.textContent]).toEqual(["BTCUSD/USD", "BTCUSD"]);
        await act(async () => root?.unmount());
        // HER HISTORY: a trade in each of the two
        doc = await page("markets=twin&atab=history");
        expect([...new Set([...doc.querySelectorAll("#hlines tr[data-what=FILL]")].map(cell))].sort()).toEqual(["BTC/USD 0.10%", "BTC/USD 0.30%", "My ether/USD", "PSI/USD"]);
        await act(async () => root?.unmount());
        // THE SAMPLE NETWORK AS IT IS: no two markets are of the same two tokens, and no fee is written beside a name
        doc = await page("atab=orders");
        await press(doc, "#pick");
        expect([cell(doc.querySelector('#acct tr[data-mark="9101"]')!), doc.querySelector("#cancelall")?.textContent, doc.querySelector('#picker [data-mk="4"] .sidetag')?.textContent, doc.querySelectorAll(".pair-fee, .tok > .fee").length]).toEqual(["BTC/USD", "Cancel all BTC/USD", "Side pool of BTC/USD", 0]);
        // THE RULE ITSELF, on lists made for it.
        const { feeMark, tokenShown, tokenLabel } = await import("./view");
        const sample = (await first(mockOf().markets(100, null)))[0];
        const token = (id: number, name: string) => ({ id, name, precision: 4, listable: true });
        const market = (id: number, base: number, quote: number, fee_ppm: number, names = "X/Y") => ({ ...sample, id, fee_ppm, share_token: 900 + id, base: token(base, `issuer${base}.t`), quote: token(quote, `issuer${quote}.t`), base_name: names.split("/")[0], quote_name: names.split("/")[1] }); // prettier-ignore
        const marks = (...list: ReturnType<typeof market>[]) => list.map((m) => feeMark(m, list));
        // the same two tokens the same way round: each by its own fee; a third market of other tokens, and a market alone, by none
        expect(marks(market(1, 31, 32, 1000), market(2, 31, 32, 3000), market(3, 31, 33, 3000))).toEqual(["0.10%", "0.30%", null]);
        expect(marks(market(1, 31, 32, 1000))).toEqual([null]);
        // the two the other way round read the other way round, and one token in common is not two
        expect(marks(market(1, 31, 32, 1000), market(2, 32, 31, 3000), market(3, 33, 32, 500), market(4, 31, 34, 500))).toEqual([null, null, null, null]);
        // THE SHARES OF A POOL OF SUCH SHARES (nobody named them): the inner pool keeps its fee in the name
        const twins = [market(1, 31, 32, 1000), market(2, 31, 32, 3000), market(3, 902, 32, 500, "/Y")];
        expect([tokenLabel(token(902, "ex.#902"), twins), tokenLabel(token(903, "ex.#903"), twins), tokenShown(token(903, "ex.#903"), twins).mark]).toEqual(["X/Y Pool 0.30%", "X/Y Pool 0.30%/Y Pool", null]);
    });
    it("a press on a token that stands in no control turns its coin over to its issuer's and shows the whole of it, and a second press puts both back; a token in a control leaves the press to the control; a token of no issuer has a coin of one side", async () => {
        let doc = await page("");
        const btc = readRows(await first(mockOf().balances([3])))[0].token;
        const tok = () => doc.querySelector("#bk-a .tok")!;
        const shows = () => [tok().classList.contains("turned"), tok().querySelector(".whole")?.textContent ?? null];
        expect([drawn(tok()).back, tok().querySelector(".coin")?.classList.contains("turns"), ...shows()]).toEqual([btc.issuer_coin, true, false, null]);
        await act(async () => (tok() as HTMLElement).click());
        expect(shows()).toEqual([true, "BTCbridge-a.btc-main"]);
        await act(async () => (tok() as HTMLElement).click());
        expect(shows()).toEqual([false, null]);
        // IN A CONTROL (the strip is the button that opens the list of markets): the press opens the list, and the token is as it was.
        const inStrip = doc.querySelector("#pair .tok") as HTMLElement;
        await act(async () => inStrip.click());
        expect([!!doc.querySelector("#picker"), inStrip.classList.contains("turned"), inStrip.querySelector(".whole")]).toEqual([true, false, null]);
        await act(async () => root?.unmount());
        // psi names no issuer: nothing is on the other side of its coin, and it does not turn.
        doc = await page("market=3");
        expect([drawn(tok()).name, drawn(tok()).back, tok().querySelector(".coin")?.classList.contains("turns")]).toEqual(["PSI", null, false]);
    });
});

describe("the sheets: the button is off while the sheet knows the press would be refused, and its line says why; while a field that must be filled is empty it is off and the line says nothing", () => {
    const row = async (doc: Document, token: number, what: string) => {
        await press(doc, '#atabs [data-atab="balances"]');
        await press(doc, `#acct tr[data-token="${token}"] ${what}`);
    };
    /** The one Transfer dialog: from where to where, what stands in its two rows (a choice: its buttons, the pressed one starred), and the token at the amount. */
    const moves = (doc: Document) => [
        doc.querySelector<HTMLElement>("#mv")?.dataset.from, doc.querySelector<HTMLElement>("#mv")?.dataset.to,
        ...["#mv-from", "#mv-to"].map((r) => (doc.querySelector(r + " #mv-place") ? [...doc.querySelectorAll(r + " button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")).join(" | ") : doc.querySelector(r)?.textContent)),
        doc.querySelector("#mv-unit")?.textContent ?? [...doc.querySelectorAll("#mv-token button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")).join(" | "),
    ]; // prettier-ignore
    const swap = (doc: Document) => doc.querySelector("#mv-swap") as HTMLButtonElement;
    it("Deposit and Withdraw open the one Transfer dialog, between the wallet and Spot: with nothing typed the button is off and the line says nothing; more than the wallet has, or than the exchange holds, is said with no press and nothing is sent; what there is goes", async () => {
        const doc = await page(""), mock = mockOf(), deposit = vi.spyOn(mock, "deposit"), withdraw = vi.spyOn(mock, "withdraw"); // prettier-ignore
        await row(doc, 2, '[data-fund="deposit"]');
        // (Opened from her balances, the token is called as her balances call it. No margin here: the other place is Spot, plain, and nothing is chosen.)
        expect([doc.querySelector("#dlg h3")?.textContent, ...sheetSays(doc), ...moves(doc), doc.querySelector("#mv-token"), doc.querySelector("#dlg .sum")]).toEqual(["Transfer", "Transfer", "", true, "WALLET", "SPOT", "Wallet", "Spot", "USD", null, null]);
        expect([doc.querySelector("#mv-avail")?.textContent, swap(doc).disabled]).toEqual(["82,000", false]);
        await type(field(doc, "#mv-amt"), "82000.0001");
        expect(sheetSays(doc)).toEqual(["Transfer", "Not enough in wallet", true]);
        await press(doc, "#dlg #ok");
        expect([deposit.mock.calls.length, !!doc.querySelector("#dlg")]).toEqual([0, true]);
        await type(field(doc, "#mv-amt"), "82000");
        expect(sheetSays(doc)).toEqual(["Transfer", "", false]);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect([deposit.mock.calls, withdraw.mock.calls.length, doc.querySelector("#toast")?.textContent]).toEqual([[[2, 820_000_000n, "SPOT", null, false]], 0, "Transferred"]);
        // (107,000 at the exchange now, and nothing of it in the wallet: the turn is there all the same, and turned round the wallet's nought is said, the button off with that in its line, typed or not)
        await press(doc, '#acct tr[data-token="2"] [data-fund="withdraw"]');
        expect([...moves(doc), doc.querySelector("#mv-avail")?.textContent, swap(doc).disabled, swap(doc).title]).toEqual(["SPOT", "WALLET", "Spot", "Wallet", "USD", "107,000", false, "Swap From and To"]);
        await press(doc, "#mv-swap");
        expect([...moves(doc).slice(0, 2), doc.querySelector("#mv-avail")?.textContent, field(doc, "#mv-max").disabled, ...sheetSays(doc), swap(doc).disabled]).toEqual(["WALLET", "SPOT", "0", true, "Transfer", "Nothing in wallet", true, false]);
        await type(field(doc, "#mv-amt"), "1");
        expect(sheetSays(doc)).toEqual(["Transfer", "Nothing in wallet", true]);
        await press(doc, "#dlg #ok");
        expect([deposit.mock.calls.length, !!doc.querySelector("#dlg")]).toEqual([1, true]);
        await press(doc, "#mv-swap");
        expect([...moves(doc).slice(0, 2), ...sheetSays(doc)]).toEqual(["SPOT", "WALLET", "Transfer", "", true]);
        await type(field(doc, "#mv-amt"), "107000.0001");
        expect(sheetSays(doc)).toEqual(["Transfer", "Not enough balance", true]);
        await press(doc, "#dlg #ok");
        expect(withdraw.mock.calls.length).toBe(0);
        await type(field(doc, "#mv-amt"), "107000");
        expect(sheetSays(doc)).toEqual(["Transfer", "", false]);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect([withdraw.mock.calls, deposit.mock.calls.length]).toEqual([[[2, 1_070_000_000n]], 1]);
    });
    it("the press between From and To turns a deposit into a withdrawal and back: what was typed is gone, Available is the From place's, to its last digit, and each goes by its own call", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        // (half a dollar from the wallet to Spot first: neither figure is a round one)
        await act(async () => void (await mock.deposit(2, 5_000n, "SPOT", null, false)));
        const deposit = vi.spyOn(mock, "deposit"), withdraw = vi.spyOn(mock, "withdraw"); // prettier-ignore
        await row(doc, 2, '[data-fund="deposit"]');
        expect(doc.querySelector("#mv-avail")?.textContent).toBe("81,999.5");
        await type(field(doc, "#mv-amt"), "5");
        await press(doc, "#mv-swap");
        expect([...moves(doc), field(doc, "#mv-amt").value, doc.querySelector("#mv-avail")?.textContent]).toEqual(["SPOT", "WALLET", "Spot", "Wallet", "USD", "", "25,000.5"]);
        await type(field(doc, "#mv-amt"), "25000.5001");
        expect(sheetSays(doc)).toEqual(["Transfer", "Not enough balance", true]);
        await press(doc, "#mv-max");
        expect([field(doc, "#mv-amt").value, ...sheetSays(doc)]).toEqual(["25,000.5", "Transfer", "", false]);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect([withdraw.mock.calls, deposit.mock.calls.length]).toEqual([[[2, 250_005_000n]], 0]);
        // (nothing at Spot now: Withdraw is not offered on the row; in the dialog the turn is there, and turned round Spot's nought is said, the button off with that in its line)
        expect(doc.querySelector('#acct tr[data-token="2"] [data-fund="withdraw"]')).toBeNull();
        await press(doc, '#acct tr[data-token="2"] [data-fund="deposit"]');
        expect([moves(doc).slice(0, 2), swap(doc).disabled, swap(doc).title, ...sheetSays(doc)]).toEqual([["WALLET", "SPOT"], false, "Swap From and To", "Transfer", "", true]);
        await press(doc, "#mv-swap");
        expect([moves(doc).slice(0, 2), doc.querySelector("#mv-avail")?.textContent, field(doc, "#mv-max").disabled, ...sheetSays(doc)]).toEqual([["SPOT", "WALLET"], "0", true, "Transfer", "Nothing in Spot", true]);
        await type(field(doc, "#mv-amt"), "1");
        await press(doc, "#dlg #ok");
        expect([...sheetSays(doc), withdraw.mock.calls.length]).toEqual(["Transfer", "Nothing in Spot", true, 1]);
    });
    it("a deposit while the wallet is not shown: the sheet cannot know what is there, so Show stands for the figure and any amount goes to the wallet to answer", async () => {
        const doc = await page("show=nowallet"), deposit = vi.spyOn(mockOf(), "deposit"); // prettier-ignore
        await row(doc, 2, '[data-fund="deposit"]');
        await type(field(doc, "#mv-amt"), "99000000");
        expect([...sheetSays(doc), doc.querySelector("#mv-avail"), !!doc.querySelector("#mv-read"), swap(doc).disabled]).toEqual(["Transfer", "", false, null, true, false]);
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect([deposit.mock.calls.length, ...sheetSays(doc), field(doc, "#mv-amt").value]).toEqual([1, "Transfer", "Not enough balance", false, "99,000,000"]);
    });
    it("a lending order's move (stage 2): with no price, or no amount, the button is off and the line says nothing; a price that would trade now and more than there is are each said with no press; between two keys the button and its line stay as the last reading left them, and a press before the reading waits for it; where it would rest is written as every price of the page", async () => {
        const doc = await page("stage2=on&atab=lending"), mock = mockOf(), move = vi.spyOn(mock, "move_lending_order"); // prettier-ignore
        await until(() => !!doc.querySelector("#acct [data-edit]"));
        await press(doc, "#acct [data-edit]");
        await until(() => !!doc.querySelector("#e-rests"));
        // (A buy that lends 3,191.4063 USD at 63,828.125; 25,000 more are at the exchange. As it stands there is nothing to move.)
        expect([doc.querySelector("#dlg h3")?.textContent, field(doc, "#e-price").value, field(doc, "#e-amt").value, doc.querySelector("#e-rests")?.textContent, ...sheetSays(doc)]).toEqual(["Edit BTC/USD", "63,828.125", "3,191.4063", "63,828.125", "Move", "", true]);
        await type(field(doc, "#e-price"), "");
        expect(sheetSays(doc)).toEqual(["Move", "", true]);
        // (a zero is no price: off as well once it is read, and nothing is said of it)
        await type(field(doc, "#e-price"), "0");
        await until(() => (doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
        expect(sheetSays(doc)).toEqual(["Move", "", true]);
        // (From here the readings of a price are held back until the test lets them come.)
        const real = mock.parse_price.bind(mock), held: (() => void)[] = []; // prettier-ignore
        vi.spyOn(mock, "parse_price").mockImplementation((m, side, text) => (handler) => {
            let stop: (() => void) | null = null, stopped = false; // prettier-ignore
            held.push(() => void (stopped || (stop = real(m, side, text)(handler))));
            return () => (stopped = true, stop?.());
        }); // prettier-ignore
        const come = () => act(async () => held.splice(0).forEach((open) => open()));
        // 70,000 is over the best offer: the order would trade.
        await type(field(doc, "#e-price"), "70000");
        await come();
        expect([doc.querySelector("#e-rests")?.textContent, ...sheetSays(doc)]).toEqual(["70,000.00", "Move", "This price would trade now", true]);
        // BETWEEN TWO KEYS (7000, then 70001: the one not read yet, the other over the offer too) nothing changes.
        for (const typed of ["7000", "70001"]) {
            await type(field(doc, "#e-price"), typed);
            expect([typed, held.length > 0, ...sheetSays(doc)]).toEqual([typed, true, "Move", "This price would trade now", true]);
        }
        await come();
        expect(sheetSays(doc)).toEqual(["Move", "This price would trade now", true]);
        await press(doc, "#dlg #ok");
        expect(move.mock.calls.length).toBe(0);
        // Under the best offer: nothing against it.
        await type(field(doc, "#e-price"), "64000");
        await come();
        expect([doc.querySelector("#e-rests")?.textContent, ...sheetSays(doc)]).toEqual(["63,984.375", "Move", "", false]);
        // (Less than is lent would be taken back by notice: the button's name says so, and is off all the same.)
        await type(field(doc, "#e-amt"), "");
        expect(sheetSays(doc)).toEqual(["Give notice", "", true]);
        await type(field(doc, "#e-amt"), "28191.4064");
        expect(sheetSays(doc)).toEqual(["Move", "Not enough balance", true]);
        await press(doc, "#dlg #ok");
        expect(move.mock.calls.length).toBe(0);
        await type(field(doc, "#e-amt"), "28191.4063");
        expect(sheetSays(doc)).toEqual(["Move", "", false]);
        // A PRESS BETWEEN TWO KEYS waits for the reading of the price typed, and that price is the one sent.
        await type(field(doc, "#e-price"), "63990");
        await press(doc, "#dlg #ok");
        expect([held.length > 0, move.mock.calls.length]).toEqual([true, 0]);
        await come();
        await until(() => !doc.querySelector("#dlg"));
        const limit = (await first(real(1, "BUY", "63990")))!.limit;
        expect(move.mock.calls.map((c) => [c[1], c[2] > 0n])).toEqual([[limit, true]]);
    });
    it("entering the pool: what the reading of the amounts refuses is the reason, with no press; between two keys the button and its line stay as the last reading left them; a press before the reading waits for it", async () => {
        const doc = await page("atab=pool"), mock = mockOf(), enter = vi.spyOn(mock, "enter_pool"); // prettier-ignore
        // (The readings are held back until the test lets them come: what the sheet shows between two keys is seen.)
        const real = mock.pool_entry.bind(mock), held: (() => void)[] = []; // prettier-ignore
        vi.spyOn(mock, "pool_entry").mockImplementation((m, b, q) => (handler) => {
            let stop: (() => void) | null = null, stopped = false; // prettier-ignore
            held.push(() => void (stopped || (stop = real(m, b, q)(handler))));
            return () => (stopped = true, stop?.());
        }); // prettier-ignore
        const come = () => act(async () => held.splice(0).forEach((open) => open()));
        await press(doc, '[data-pool="join"]');
        expect(sheetSays(doc)).toEqual(["Enter", "", true]);
        // 0.76 of a token she has 0.75 of.
        await type(field(doc, "#p-base"), "0.76");
        expect([held.length > 0, ...sheetSays(doc)]).toEqual([true, "Enter", "", false]);
        await come();
        expect(sheetSays(doc)).toEqual(["Enter", "Not enough balance", true]);
        for (const typed of ["0.7", "0.77"]) {
            await type(field(doc, "#p-base"), typed);
            expect([typed, held.length > 0, ...sheetSays(doc)]).toEqual([typed, true, "Enter", "Not enough balance", true]);
        }
        await come();
        expect(sheetSays(doc)).toEqual(["Enter", "Not enough balance", true]);
        await press(doc, "#dlg #ok");
        expect(enter.mock.calls.length).toBe(0);
        await type(field(doc, "#p-base"), "0.5");
        await come();
        expect(sheetSays(doc)).toEqual(["Enter", "", false]);
        // A PRESS BETWEEN TWO KEYS is never nothing: it waits for the reading of what is typed, and that is what is sent.
        await type(field(doc, "#p-base"), "0.6");
        await press(doc, "#dlg #ok");
        expect([held.length > 0, enter.mock.calls.length]).toEqual([true, 0]);
        await come();
        await until(() => !doc.querySelector("#dlg"));
        expect(enter.mock.calls.map((c) => c.slice(0, 3))).toEqual([[1, 60_000_000n, 0n]]);
    });
    it.each([
        ["atab=pool", ["Your shares", "You receive", "At least"]],
        ["stage2=on&atab=pool", ["Your shares", "You receive", "At least", "Paid out"]],
    ])("leaving the pool says the least it accepts, as entering does (%s): At least stands right under You receive, each token's amount what is shown less the tolerance (0.5%%), cut to the token's smallest unit and never rounded up; that is what the press sends; with no shares typed there is no such line", async (query, lines) => {
        const doc = await page(query), mock = mockOf(), exit = vi.spyOn(mock, "exit_pool"); // prettier-ignore
        const labels = () => [...doc.querySelectorAll("#dlg .sum > div > span")].map((e) => e.textContent);
        /** A figure as it is written, in the smallest units of a token of so many places. */
        const units = (figure: string, places: number) => { const [whole, part = ""] = figure.replace(/,/g, "").split("."); return BigInt(whole + part.padEnd(places, "0")); }; // prettier-ignore
        /** The two amounts of a line "<amount> BTC + <amount> USD" (BTC has 8 places, USD 4); null where the line is not that. */
        const both = (selector: string) => { const found = /^([\d,.]+) BTC \+ ([\d,.]+) USD$/.exec(doc.querySelector(selector)?.textContent ?? ""); return found && [units(found[1], 8), units(found[2], 4)]; }; // prettier-ignore
        await press(doc, '[data-pool="leave"]');
        expect([labels(), doc.querySelector("#x-least")]).toEqual([lines.filter((l) => l !== "At least"), null]);
        await type(field(doc, "#x-amt"), "1.23456789");
        expect(labels()).toEqual(lines);
        // (to the smallest unit: 0.5% under what the line above shows, what is left of the division dropped)
        const out = both("#x-out")!, least = out.map((v) => (v * 995n) / 1000n); // prettier-ignore
        expect(both("#x-least")).toEqual(least);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect(exit.mock.calls).toEqual([[1, 123_456_789n, ...least]]);
    });
    it("leaving the pool and selling its shares: more shares than she has is said with no press", async () => {
        const doc = await page("atab=pool"), mock = mockOf(), exit = vi.spyOn(mock, "exit_pool"), take = vi.spyOn(mock, "take"); // prettier-ignore
        await press(doc, '[data-pool="leave"]');
        expect(sheetSays(doc)).toEqual(["Exit", "", true]);
        await type(field(doc, "#x-amt"), "12.00000001");
        expect(sheetSays(doc)).toEqual(["Exit", "More than your shares", true]);
        await press(doc, "#dlg #ok");
        expect(exit.mock.calls.length).toBe(0);
        await type(field(doc, "#x-amt"), "12");
        expect(sheetSays(doc)).toEqual(["Exit", "", false]);
        await press(doc, "#dlg button.ghost");
        await press(doc, '[data-pool="sell"]');
        // (the shares, by the name the maker of the market that trades them gave them)
        expect([doc.querySelector("#dlg h3")?.textContent, ...sheetSays(doc)]).toEqual(["Sell BTCUSD", "Sell", "", true]);
        await type(field(doc, "#s-amt"), "12.00000001");
        expect(sheetSays(doc)).toEqual(["Sell", "More than your shares", true]);
        await press(doc, "#dlg #ok");
        expect(take.mock.calls.length).toBe(0);
        await type(field(doc, "#s-amt"), "1");
        await until(() => !(doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
        expect(sheetSays(doc)).toEqual(["Sell", "", false]);
    });
    it("a new market: with an amount missing the button is off and the line says nothing; the same token twice and a market there is already are each said with no press; at another fee the same two tokens are a market of their own", async () => {
        const doc = await page("sheet=new"), make = vi.spyOn(mockOf(), "create_market"); // prettier-ignore
        await until(() => !!doc.querySelector("#dlg"));
        expect(sheetSays(doc)).toEqual(["Create", "", true]);
        await pickToken(doc, "m-quote", "2");
        expect(sheetSays(doc)).toEqual(["Create", "Pick two different tokens", true]);
        // mybank.usd against psi: the two tokens of the third sample market, whose fee is 0.30%.
        await pickToken(doc, "m-quote", "1");
        await type(field(doc, "#m-b"), "100");
        await type(field(doc, "#m-fee"), "0.30");
        expect(sheetSays(doc)).toEqual(["Create", "This market exists already", true]);
        await press(doc, "#dlg #ok");
        expect(make.mock.calls.length).toBe(0);
        await type(field(doc, "#m-fee"), "0.31");
        expect(sheetSays(doc)).toEqual(["Create", "", false]);
    });
    it("a new market's two short names: each is offered from its token's handle, what is typed is shaped as it is typed (capitals and digits, eight at most), the sheet's amounts are written with them, and Create is off, with no words, while one is empty", async () => {
        const doc = await page("sheet=new"), make = vi.spyOn(mockOf(), "create_market"); // prettier-ignore
        await until(() => !!doc.querySelector("#dlg"));
        // mybank.usd against bridge-a-custody-trust.btc-main-settled: the handles' own names, cut to eight.
        expect([chosenToken(doc, "m-base"), chosenToken(doc, "m-quote"), shortNames(doc)]).toEqual(["2", "11", ["USD", "BTCMAINS"]]);
        await type(field(doc, "#m-b"), "500");
        await type(field(doc, "#m-q"), "0.25");
        expect(sheetSays(doc)).toEqual(["Create", "", false]);
        // SHAPED AS TYPED: a small letter is a capital; a stroke, a space and a dot are not taken; nor is a ninth character.
        await type(field(doc, "#m-quote-name"), "c-old b.t");
        expect([shortNames(doc), doc.querySelector("#m-qmax")?.textContent, doc.querySelector("#m-price")?.textContent]).toEqual([["USD", "COLDBT"], "0.3 COLDBT", "1 USD = 0.0005000 COLDBT"]);
        await type(field(doc, "#m-quote-name"), "coldbtc2027x");
        expect(shortNames(doc)).toEqual(["USD", "COLDBTC2"]);
        // EMPTY: the button is off, the line says nothing, and a press sends nothing; the amount is then written with the handle.
        await type(field(doc, "#m-base-name"), "");
        expect([shortNames(doc), ...sheetSays(doc), named(doc.querySelector("#m-bmax .tok"))]).toEqual([["", "COLDBTC2"], "Create", "", true, "US Dollar"]);
        await press(doc, "#dlg #ok");
        expect(make.mock.calls.length).toBe(0);
        // ANOTHER TOKEN CHOSEN for a row: its box offers that token's name again.
        await type(field(doc, "#m-base-name"), "dollar");
        await pickToken(doc, "m-quote", "3");
        expect(shortNames(doc)).toEqual(["DOLLAR", "BTCMAIN"]);
        await type(field(doc, "#m-quote-name"), "btc");
        await type(field(doc, "#m-fee"), "0.77");
        await type(field(doc, "#m-b"), "500");
        expect(sheetSays(doc)).toEqual(["Create", "", false]);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg") && strip(doc) === "DOLLAR/BTC");
        // What is sent carries the two names, and the market made is called by them.
        expect([make.mock.calls.map((c) => [c[0], c[1], c[5]]), strip(doc), handles(doc), doc.querySelector("#feestat")?.textContent]).toEqual([[[2, 3, { base: "DOLLAR", quote: "BTC" }]], "DOLLAR/BTC", ["mybank.usd", "bridge-a.btc-main"], "0.77%"]);
    });
    it("a new market is sent with its two names as they stand in the boxes, eight characters at most; a refusal the exchange names by its kind is worded by the kind whatever its text, any other from its text", async () => {
        const doc = await page("sheet=new"), mock = mockOf(); // prettier-ignore
        await until(() => !!doc.querySelector("#dlg"));
        await type(field(doc, "#m-b"), "500");
        await type(field(doc, "#m-q"), "0.25");
        await type(field(doc, "#m-base-name"), "us dollar 2027");
        const make = vi.spyOn(mock, "create_market").mockImplementationOnce(() => Promise.resolve({ state: "REFUSED", id: null, refused: "names are taken as they are", kind: "BAD_NAME" }));
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect(sheetSays(doc)).toEqual(["Create", "Short name: A to Z and 0 to 9, 8 at most", false]);
        expect(make.mock.calls).toEqual([[2, 11, 5_000_000n, 25_000_000n, 1000, { base: "USDOLLAR", quote: "BTCMAINS" }]]);
        make.mockImplementationOnce(() => Promise.resolve({ state: "REFUSED", id: null, refused: "market closed", kind: "NOT_A_KIND_YET" }));
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent === "Market closed");
        expect(sheetSays(doc)).toEqual(["Create", "Market closed", false]);
    });
});

describe("a new market of two tokens a pool already prices", () => {
    const fields = (doc: Document) => [field(doc, "#m-b").value, field(doc, "#m-q").value];
    it("shares against a token of their pool: either amount typed fills the other with what the pool says it is worth, rounded down; emptied, the other is empty; all of one is as much as the other covers; the line says the price", async () => {
        const doc = await page("sheet=new&shares=1"), mock = mockOf(), make = vi.spyOn(mock, "create_market"); // prettier-ignore
        await until(() => !!doc.querySelector("#dlg"));
        // (The shares of the first market's pool, against the first of its two tokens that has no market with them yet.)
        expect([chosenToken(doc, "m-base"), chosenToken(doc, "m-quote"), (doc.querySelector("#m-base") as HTMLButtonElement).disabled, shortNames(doc)]).toEqual(["5", "3", true, ["BTCUSD", "BTCMAIN"]]);
        // The pool as it was made: 42 of the token, 42 shares. One share is twice its part of the side: 2.
        expect(doc.querySelector("#m-now")?.textContent).toBe("1 BTCUSD = 2 BTCMAIN");
        await type(field(doc, "#m-b"), "0.4");
        expect(fields(doc)).toEqual(["0.4", "0.8"]);
        await type(field(doc, "#m-q"), "0.5");
        expect(fields(doc)).toEqual(["0.25", "0.5"]);
        // (the pair is the pool's own arithmetic: no other price can be made, and no distance from one is said)
        expect(doc.querySelector("#m-off")).toBeNull();
        await type(field(doc, "#m-q"), "");
        expect([...fields(doc), ...sheetSays(doc)]).toEqual(["", "", "Create", "", true]);
        // ALL OF ONE: 12 shares would want 24 of the token and she has 1, so as many shares as 1 covers; all of the other is the same pair.
        await press(doc, "#m-bmax");
        expect(fields(doc)).toEqual(["0.5", "1"]);
        await type(field(doc, "#m-b"), "");
        await press(doc, "#m-qmax");
        expect(fields(doc)).toEqual(["0.5", "1"]);

        // SOMEBODY TRADES, AND THE POOL MOVES: the amount typed last stays as typed, and the other is filled again from the pool as it is now.
        await type(field(doc, "#m-q"), "0.7");
        await act(async () => void (await mock.take(1, "BUY", 30_000_000n, { quote: 1n << 62n, base: 1n }, 0n)));
        const pool = (await first(mock.markets(100, null))).find((m) => m.id === 1)!.pool;
        // (as many shares as 0.7 pays for at twice a share's part of the side, the last place cut: not a round figure any more)
        const shares = (70_000_000n * pool.shares) / (2n * pool.base);
        expect([pool.base < 4_200_000_000n, shares % 10_000n !== 0n, ...fields(doc)]).toEqual([true, true, fieldText(shares, 8), "0.7"]);
        // (a share now: twice its part of the side, that part cut to the token's last place)
        expect(doc.querySelector("#m-now")?.textContent).toBe(`1 BTCUSD = ${written(2n * ((pool.base * 100_000_000n) / pool.shares), 8, 8)} BTCMAIN`);
        // What is sent is what the two fields show.
        expect(sheetSays(doc)).toEqual(["Create", "", false]);
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect(make.mock.calls).toEqual([[5, 3, shares, 70_000_000n, 1000, { base: "BTCUSD", quote: "BTCMAIN" }]]);
    });
    it("a new market's list of tokens is brought into the sheet's view as it opens: the list itself, by the least way; closing it brings nothing", async () => {
        const doc = await page("sheet=new");
        await until(() => !!doc.querySelector("#dlg"));
        // (Nothing is laid out here: what is held is what the page asks to have brought into view, and how.)
        const brought: [string, unknown][] = [];
        const all = HTMLElement.prototype as { scrollIntoView?: unknown }, was = Object.getOwnPropertyDescriptor(all, "scrollIntoView"); // prettier-ignore
        Object.defineProperty(all, "scrollIntoView", { configurable: true, writable: true, value(this: Element, how?: unknown) { brought.push([this.id, how]); } }); // prettier-ignore
        try {
            for (const id of ["m-base", "m-quote"]) {
                await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
                expect(brought).toEqual([[`${id}-list`, { block: "nearest" }]]);
                await act(async () => (doc.querySelector(`#${id}`) as HTMLButtonElement).click());
                expect(brought.length).toBe(1);
                brought.length = 0;
            }
        } finally {
            if (was) Object.defineProperty(all, "scrollIntoView", was);
            else delete all.scrollIntoView;
        }
    });
    it("two tokens no pool prices: nothing is filled and no price stands in the sheet; the two tokens of a market there is: the other amount is proposed at that market's price, may be typed over, and the sheet says how far the price made is from that market's", async () => {
        const doc = await page("sheet=new");
        await until(() => !!doc.querySelector("#dlg"));
        // mybank.usd against a token it has no market with.
        expect([chosenToken(doc, "m-base"), chosenToken(doc, "m-quote")]).toEqual(["2", "11"]);
        await type(field(doc, "#m-b"), "500");
        expect([...fields(doc), doc.querySelector("#m-now"), ...sheetSays(doc)]).toEqual(["500", "", null, "Create", "", true]);
        await type(field(doc, "#m-q"), "0.25");
        expect([...fields(doc), doc.querySelector("#m-price")?.textContent, doc.querySelector("#m-price2")?.textContent, doc.querySelector("#m-shares")?.textContent]).toEqual([
            "500", "0.25", "1 USD = 0.0005000 BTCMAINS", "1 BTCMAINS = 2,000.00 USD", "500 USD/BTCMAINS Pool",
        ]); // prettier-ignore
        // THE FIRST MARKET'S OWN TWO TOKENS, the other way round: 64,000 of the one a unit of the other, by its pool.
        // Both amounts were typed: they stand, and the sheet says how far the price they make is from that market's.
        const off = () => doc.querySelector("#m-off")?.textContent ?? null;
        await pickToken(doc, "m-quote", "3");
        // (at another fee than that market's: a market of the same two tokens at the same fee there is already)
        expect(sheetSays(doc)).toEqual(["Create", "This market exists already", true]);
        await type(field(doc, "#m-fee"), "0.25");
        expect([doc.querySelector("#m-now")?.textContent, ...fields(doc), off(), ...sheetSays(doc)]).toEqual(["1 USD = 0.00001562 BTCMAIN", "500", "0.25", "3,100% above BTC/USD", "Create", "", false]);
        // EMPTIED, a field is the person's still, and nothing is put into it under their hand: the button is off until it is filled.
        await type(field(doc, "#m-q"), "");
        expect([...fields(doc), off(), ...sheetSays(doc)]).toEqual(["500", "", null, "Create", "", true]);
        // THE OTHER TYPED IN: the empty one is proposed at the market's price, and follows what is typed.
        await type(field(doc, "#m-b"), "600");
        expect([...fields(doc), off()]).toEqual(["600", "0.009375", "Same as BTC/USD"]);
        await type(field(doc, "#m-b"), "500");
        expect([...fields(doc), off(), ...sheetSays(doc)]).toEqual(["500", "0.0078125", "Same as BTC/USD", "Create", "", false]);
        // TYPED OVER, the proposal is the person's own figure: it stays when the first is changed, and the line says the distance.
        await type(field(doc, "#m-q"), "0.008");
        expect([...fields(doc), off()]).toEqual(["500", "0.008", "2.4% above BTC/USD"]);
        await type(field(doc, "#m-b"), "600");
        expect([...fields(doc), off(), doc.querySelector("#m-price")?.textContent]).toEqual(["600", "0.008", "14.67% below BTC/USD", "1 USD = 0.00001333 BTCMAIN"]);
        // The other way: the first emptied and the second typed, the first is proposed. All of a token is all of it: nothing holds it to the other.
        await type(field(doc, "#m-b"), "");
        await type(field(doc, "#m-q"), "0.5");
        expect([...fields(doc), off()]).toEqual(["32,000", "0.5", "Same as BTC/USD"]);
        await press(doc, "#m-bmax");
        expect([...fields(doc), off()]).toEqual(["107,000", "0.5", "70.09% below BTC/USD"]);
        // (The summary under the fee's own box says the amounts, the prices and the shares, and not the fee a second time.)
        const summary = [...doc.querySelectorAll("#m-funds > div > span")].map((e) => e.textContent).filter(Boolean);
        expect(summary).toEqual(["Into the pool", "Price now", "Starting price", "You receive"]);
        // What is sent is the two amounts as they stand.
        const make = vi.spyOn(mockOf(), "create_market");
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect(make.mock.calls.map((c) => c.slice(0, 5))).toEqual([[2, 3, 1_070_000_000n, 50_000_000n, 2500]]);
    });
});

describe("the account's panel", () => {
    it("a tab opens at its top, wherever the one before it was scrolled to", async () => {
        const doc = await page("");
        const pane = () => doc.querySelector("#acct") as HTMLElement;
        pane().scrollTop = 120;
        expect(pane().scrollTop).toBe(120);
        await press(doc, '#atabs [data-atab="balances"]');
        expect([doc.querySelectorAll("#acct tr[data-token]").length > 0, pane().scrollTop]).toEqual([true, 0]);
    });
});

// What the wallet's question came back as on a node when it was closed: the sheet and the foot of the page printed all of it.
const ASKED = "needs-user: tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5.";
/** Anything of a failure's text as it came (ASKED's, and the made-up one the other kinds are played with). */
const CAME = /needs-user|c8c6|Wallet needs|@ex|0\.00197838|ex\.#5|request 41|alice42|node-7|host:|unknown-outcome/;
describe("a press that did not do its work is said in the page's own words, by what kind of failure it is; the text as it came is behind Details and nowhere else", () => {
    const deposit = async (doc: Document, amount: string) => {
        await press(doc, '#atabs [data-atab="balances"]');
        await press(doc, '#acct tr[data-token="2"] [data-fund="deposit"]');
        await type(field(doc, "#mv-amt"), amount);
    };
    /** The sheet's line: its words, how it is said, its Details (null: none; else whether it is open and what stands under it). */
    const line = (doc: Document, id = "#dlg #dmsg") => {
        const at = doc.querySelector(id)!, det = at.querySelector("button.det");
        return [at.querySelector(".said")?.textContent ?? at.textContent, at.className, det && [det.textContent, det.getAttribute("aria-expanded"), at.querySelector(".raw")?.textContent ?? null]];
    };
    const foot = (doc: Document) => doc.querySelector("#toast")?.textContent;

    it("the wallet's question closed: the sheet and the word at the foot say Not approved, calmly, with nothing of the text that came; the sheet stays open with what was typed, and a second press asks the wallet again", async () => {
        const doc = await page(""), mock = mockOf(), sent = vi.spyOn(mock, "deposit"); // prettier-ignore
        await deposit(doc, "5");
        mock.fail(ASKED, "closed");
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect([line(doc), foot(doc)]).toEqual([["Not approved", "calm", ["Details", "false", null]], "Not approved"]);
        expect(CAME.test(doc.querySelector("#dlg")!.textContent! + foot(doc))).toBe(false);
        // The sheet is as it was: open, the amount typed in it, its button to press.
        expect([sent.mock.calls.length, field(doc, "#mv-amt").value, ...sheetSays(doc).slice(0, 1), (doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled]).toEqual([1, "5", "Transfer", false]);
        // Details pressed: the text as it came stands under the words, in the sheet and not at the foot; pressed again it is gone.
        await press(doc, "#dlg #dmsg .det");
        expect([line(doc), CAME.test(foot(doc)!)]).toEqual([["Not approved", "calm", ["Details", "true", ASKED]], false]);
        await press(doc, "#dlg #dmsg .det");
        expect(line(doc)).toEqual(["Not approved", "calm", ["Details", "false", null]]);
        // The second press asks again; answered with yes this time, the deposit is made.
        await press(doc, "#dlg #ok");
        await until(() => !doc.querySelector("#dlg"));
        expect([sent.mock.calls.length, foot(doc)]).toEqual([2, "Transferred"]);
    });

    it("each way the wallet's question ends with no answer has its own words, and one plain line where the way is not said; a failure after one whose Details were opened comes with them closed", async () => {
        const doc = await page(""), mock = mockOf(), sent = vi.spyOn(mock, "deposit"); // prettier-ignore
        await deposit(doc, "5");
        const read: unknown[] = [];
        for (const how of [undefined, "busy", "blocked", "cannot-show"] as const) {
            const before = sent.mock.calls.length;
            mock.fail(ASKED, how);
            await press(doc, "#dlg #ok");
            await until(() => sent.mock.calls.length > before && !(doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
            read.push([line(doc), foot(doc), CAME.test(doc.querySelector("#dlg")!.textContent! + foot(doc))]);
            await press(doc, "#dlg #dmsg .det");
            expect(doc.querySelector("#dlg #dmsg .raw")?.textContent).toBe(ASKED);
        }
        const closed = ["Details", "false", null];
        expect(read).toEqual([
            [["The wallet's question was not answered", "calm", closed], "The wallet's question was not answered", false],
            [["The wallet was asking something else. Try again", "calm", closed], "The wallet was asking something else. Try again", false],
            [["Blocked. Allow it in Settings › Apps", "calm", closed], "Blocked. Allow it in Settings › Apps", false],
            [["The wallet's question could not be shown", "calm", closed], "The wallet's question could not be shown", false],
        ]);
    });

    it("the other kinds in a sheet: the wallet's no is Declined, calmly, with nothing behind it; what the exchange refused is its sentence as the page says it; a failure of the sending has its few words, as an error, with its text behind Details", async () => {
        const doc = await page(""), mock = mockOf(), sent = vi.spyOn(mock, "deposit"); // prettier-ignore
        await deposit(doc, "5");
        const read: unknown[] = [];
        for (const refused of ["declined", "chain: insufficient funds", "token frozen", "host: request 41 of alice42 at node-7", "unknown-outcome: request 41 of alice42 at node-7"]) {
            const before = sent.mock.calls.length;
            mock.fail(refused);
            await press(doc, "#dlg #ok");
            await until(() => sent.mock.calls.length > before && !(doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
            read.push([line(doc), foot(doc), CAME.test(doc.querySelector("#dlg")!.textContent! + foot(doc)), !!doc.querySelector("#dlg")]);
        }
        expect(read).toEqual([
            [["Declined", "calm", null], "Declined", false, true],
            [["Not enough balance", "", null], "Not enough balance", false, true],
            [["Token frozen", "", null], "Token frozen", false, true],
            [["Could not be sent", "", ["Details", "false", null]], "Could not be sent", false, true],
            [["No answer came. Check before trying again", "", ["Details", "false", null]], "No answer came. Check before trying again", false, true],
        ]);
    });

    it("the order form: its line under the button says the same words, with Details beside them; what was typed stays and the button is to press again", async () => {
        const doc = await page(""), mock = mockOf(), placed = vi.spyOn(mock, "place_limit"); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        await type(field(doc, "#price"), "60000");
        await type(field(doc, "#amount"), "0.01");
        await until(() => !go().disabled);
        mock.fail(ASKED, "closed");
        await press(doc, "#go");
        await until(() => doc.querySelector("#msg")?.textContent !== "");
        expect([line(doc, "#msg"), foot(doc), go().textContent, go().disabled, field(doc, "#amount").value]).toEqual([["Not approved", "calm", ["Details", "false", null]], "Not approved", "Buy BTC", false, "0.01"]);
        expect(CAME.test(doc.querySelector("#form")!.textContent! + foot(doc))).toBe(false);
        await press(doc, "#msg .det");
        expect(line(doc, "#msg")).toEqual(["Not approved", "calm", ["Details", "true", ASKED]]);
        // (a failure of the sending is said as an error is)
        mock.fail("host: request 41 of alice42 at node-7");
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 2 && !go().disabled);
        expect([line(doc, "#msg"), foot(doc)]).toEqual([["Could not be sent", "", ["Details", "false", null]], "Could not be sent"]);
        // Pressed again and let through, the order leaves.
        await press(doc, "#go");
        await until(() => field(doc, "#amount").value === "");
        expect([placed.mock.calls.length, doc.querySelector("#msg")?.textContent]).toEqual([3, ""]);
    });

    it("the margin order form: a press the wallet left unanswered, one whose outcome is not known and one that was declined are said under its button as under the spot form's, the text as it came behind Details only", async () => {
        const doc = await page("margin=long&type=limit&amount=0.01"), mock = mockOf(), placed = vi.spyOn(mock, "place_limit"); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        const all = () => doc.querySelector("#form")!.textContent! + foot(doc);
        await until(() => doc.querySelector("#form")?.getAttribute("data-mode") === "margin" && !!go() && !go().disabled);
        mock.fail(ASKED, "closed");
        await press(doc, "#go");
        await until(() => doc.querySelector("#msg")?.textContent !== "");
        expect([line(doc, "#msg"), foot(doc), go().disabled, field(doc, "#amount").value, CAME.test(all())]).toEqual([["Not approved", "calm", ["Details", "false", null]], "Not approved", false, "0.01", false]);
        await press(doc, "#msg .det");
        expect(line(doc, "#msg")).toEqual(["Not approved", "calm", ["Details", "true", ASKED]]);
        // (an outcome that is not known is said as an error is, and its text is behind Details, closed again)
        mock.fail("unknown-outcome: request 41 of alice42 at node-7");
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 2 && !go().disabled);
        expect([line(doc, "#msg"), foot(doc), CAME.test(all())]).toEqual([["No answer came. Check before trying again", "", ["Details", "false", null]], "No answer came. Check before trying again", false]);
        await press(doc, "#msg .det");
        expect(doc.querySelector("#msg .raw")?.textContent).toBe("unknown-outcome: request 41 of alice42 at node-7");
        // (the wallet's no: calmly, with nothing behind it)
        mock.fail("declined");
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 3 && !go().disabled);
        expect([line(doc, "#msg"), foot(doc)]).toEqual([["Declined", "calm", null], "Declined"]);
    });

    // COLLECTED, NOT DONE: the exchange took the press as a collection from covered borrowers and did nothing else of it.
    it("the order form: an order taken as a collection only is said so, from how many, as an order that was not placed; what was typed stays, and the same button sends it again", async () => {
        const doc = await page(""), mock = mockOf(), placed = vi.spyOn(mock, "place_limit"); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        await type(field(doc, "#price"), "60000");
        await type(field(doc, "#amount"), "0.01");
        await until(() => !go().disabled);
        const typed = [field(doc, "#price").value, field(doc, "#amount").value];
        mock.collects(3);
        await press(doc, "#go");
        // (the press is over: the foot has its word, and the form its line or, were the order placed, no amount)
        await until(() => !!doc.querySelector("#toast") && (doc.querySelector("#msg")?.textContent !== "" || field(doc, "#amount").value === ""));
        const said = "Collected from 3 covered borrowers. Your order was not placed: send it again.";
        expect([line(doc, "#msg"), foot(doc), go().textContent, go().disabled, field(doc, "#price").value, field(doc, "#amount").value]).toEqual([[said, "", null], said, "Buy BTC", false, ...typed]);
        // (from one: a borrower)
        mock.collects(1);
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 2 && !go().disabled);
        expect([foot(doc), field(doc, "#amount").value]).toEqual(["Collected from 1 covered borrower. Your order was not placed: send it again.", typed[1]]);
        // Pressed again, the order is placed, and the form is empty for the next one.
        await press(doc, "#go");
        await until(() => field(doc, "#amount").value === "");
        expect([placed.mock.calls.length, doc.querySelector("#msg")?.textContent]).toEqual([3, ""]);
    });

    it("the margin order form: an order taken as a collection only is said the same way, with no price in it; what was typed stays and the button is to press again", async () => {
        const doc = await page("margin=long&type=limit&amount=0.01"), mock = mockOf(), placed = vi.spyOn(mock, "place_limit"); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        await until(() => doc.querySelector("#form")?.getAttribute("data-mode") === "margin" && !!go() && !go().disabled);
        mock.collects(2);
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 1 && !!doc.querySelector("#toast") && (doc.querySelector("#msg")?.textContent !== "" || field(doc, "#amount").value !== "0.01"));
        const said = "Collected from 2 covered borrowers. Your order was not placed: send it again.";
        expect([line(doc, "#msg"), foot(doc), go().disabled, field(doc, "#amount").value]).toEqual([[said, "", null], said, false, "0.01"]);
    });

    it("a press that has no form (an order's Cancel) taken as a collection only: the word at the foot says from how many and that it did not go through, and the order is still there to cancel", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        const id = doc.querySelector("#acct [data-cancel]")!.getAttribute("data-cancel")!;
        mock.collects(5);
        await press(doc, `#acct [data-cancel="${id}"]`);
        await until(() => !!doc.querySelector("#toast"));
        expect([foot(doc), !!doc.querySelector(`#acct [data-cancel="${id}"]`)]).toEqual(["Collected from 5 covered borrowers. Your request did not go through: send it again.", true]);
    });

    // A REACHED STOP'S BUTTON IS ONE INTENT OF THE PLUGIN'S (`send_stop`): the plugin sends the stop's order and keeps the
    // stop by what the exchange answered. The page takes nothing and cancels nothing itself: "applied" alone ends no stop.
    /** A sell stop of this device that asks, at a price the pool is already under: its row has the button. Its id. */
    const reachedStop = async (doc: Document, mock: Dummy) => {
        await act(async () => void (await mock.place_stop({ market: 1, side: "SELL", trigger: { quote: 10n ** 12n, base: 1n }, amount: 1_000_000n, worst_price: { quote: 1n, base: 10n ** 12n }, at_least: 0n, auto: false })));
        await until(() => !!doc.querySelector("#acct [data-fire]"));
        return doc.querySelector("#acct [data-fire]")!.getAttribute("data-fire")!;
    };
    /** The stop's row: its state's word, what it says it does, whether its two buttons show. */
    const stopRow = (doc: Document, id: string) => [doc.querySelector(`#acct [data-stop="${id}"]`)?.children[4]?.textContent, doc.querySelector(`#acct [data-does="${id}"]`)?.textContent, !!doc.querySelector(`#acct [data-fire="${id}"]`), !!doc.querySelector(`#acct [data-cstop="${id}"]`)];

    it("a reached stop's button sends the stop by the plugin's one intent, and the page takes nothing and cancels nothing itself: done, the row says Done", async () => {
        const doc = await page("stage2=on"), mock = mockOf(), sent = vi.spyOn(mock, "send_stop"), taken = vi.spyOn(mock, "take"), cancelled = vi.spyOn(mock, "cancel_stop"); // prettier-ignore
        const id = await reachedStop(doc, mock);
        await press(doc, `#acct [data-fire="${id}"]`);
        await until(() => !!doc.querySelector("#toast") && !doc.querySelector(`#acct [data-fire="${id}"]`));
        expect([sent.mock.calls, taken.mock.calls.length, cancelled.mock.calls.length, foot(doc), ...stopRow(doc, id)]).toEqual([[[id]], 0, 0, "Sold", "Done", "—", false, false]);
    });

    it("a reached stop whose order was taken as a collection only still asks: its row says from how many and that the order was not placed, and its button is there to send it again", async () => {
        const doc = await page("stage2=on"), mock = mockOf(); // prettier-ignore
        const id = await reachedStop(doc, mock);
        mock.collects(2);
        await press(doc, `#acct [data-fire="${id}"]`);
        await until(() => !!doc.querySelector("#toast"));
        const said = "Collected from 2 covered borrowers. Your order was not placed: send it again.";
        expect([foot(doc), ...stopRow(doc, id).slice(1)]).toEqual([said, said, true, true]);
    });

    /** The row has the button that puts the stop away. */
    const dismissable = (doc: Document, id: string) => !!doc.querySelector(`#acct [data-dstop="${id}"]`);

    it("a reached stop whose order is in a block with nothing said of what it did is Sent: its row says the order was submitted and never Done, nothing of it is cancelled, and the row can be put away", async () => {
        const doc = await page("stage2=on"), mock = mockOf(), cancelled = vi.spyOn(mock, "cancel_stop"); // prettier-ignore
        const id = await reachedStop(doc, mock);
        mock.unanswered(1);
        await press(doc, `#acct [data-fire="${id}"]`);
        await until(() => !!doc.querySelector("#toast") && !doc.querySelector(`#acct [data-fire="${id}"]`));
        expect([foot(doc), cancelled.mock.calls.length, ...stopRow(doc, id), dismissable(doc, id)]).toEqual(["Order submitted", 0, "Sent", "Order submitted", false, false, true]);
    });

    // A SENT STOP WHOSE RESULT IS NOT KNOWN (`Stop.unknown`: the plugin says it of a sent stop whose order is not out
    // now): the row says what is known, and the person puts it away. A press no answer came to is such a stop: it is NOT
    // put back to asking, and the row offers no second press.
    it("a reached stop whose press got no answer is Sent with the result not known: its row says so and offers no second press, and Dismiss puts it away", async () => {
        const doc = await page("stage2=on"), mock = mockOf(), dismissed = vi.spyOn(mock, "dismiss_stop"), sent = vi.spyOn(mock, "send_stop"); // prettier-ignore
        const id = await reachedStop(doc, mock);
        mock.fail("timed out");
        await press(doc, `#acct [data-fire="${id}"]`);
        await until(() => !!doc.querySelector("#toast") && dismissable(doc, id));
        expect([foot(doc), ...stopRow(doc, id), dismissable(doc, id)]).toEqual(["No answer came. Check before trying again", "Sent", "Sent. No answer came: check your orders and balances.", false, false, true]);
        await press(doc, `#acct [data-dstop="${id}"]`);
        await until(() => !doc.querySelector(`#acct [data-stop="${id}"]`));
        expect([dismissed.mock.calls, sent.mock.calls.length, foot(doc), !!doc.querySelector(`#acct [data-stop="${id}"]`)]).toEqual([[[id]], 1, "Dismissed", false]);
    });

    it("while a reached stop's order is out its row is Sent and has no button: nothing is offered before an answer came", async () => {
        const doc = await page("stage2=on"), mock = mockOf(); // prettier-ignore
        const id = await reachedStop(doc, mock);
        await press(doc, `#acct [data-fire="${id}"]`);
        // (the order is out: the played press is answered a quarter of a second later)
        const out = [!!doc.querySelector("#toast"), ...stopRow(doc, id), dismissable(doc, id)];
        await until(() => !!doc.querySelector("#toast"));
        expect([out, stopRow(doc, id)[0], dismissable(doc, id)]).toEqual([[false, "Sent", "—", false, false, false], "Done", false]);
    });

    // ONLY THE STOP'S OWN DEVICE SENDS ITS ORDER AND SAYS WHAT BECAME OF IT (`Stop.here`). In the two tests below the page
    // is the person's OTHER device: it is told the played device's stops with `here` false, each row otherwise as that
    // device holds it (its result not known and all). The page's own rule goes by `here` alone.
    const onAnotherDevice = (mock: Dummy) => {
        const stops = mock.stops.bind(mock);
        mock.stops = (market) => (handler) => stops(market)((rows, stamp) => handler(rows.map((s) => ({ ...s, here: false, watching: false })), stamp)); // prettier-ignore
    };
    /** A sell stop that asks, at a price the pool is already under, placed on the played device: its id, once its row is drawn. */
    const askingStop = async (doc: Document, mock: Dummy) => {
        const before = new Set([...doc.querySelectorAll("#acct [data-stop]")].map((row) => row.getAttribute("data-stop")));
        const placed = () => [...doc.querySelectorAll("#acct [data-stop]")].map((row) => row.getAttribute("data-stop")!).find((id) => !before.has(id));
        await act(async () => void (await mock.place_stop({ market: 1, side: "SELL", trigger: { quote: 10n ** 12n, base: 1n }, amount: 1_000_000n, worst_price: { quote: 1n, base: 10n ** 12n }, at_least: 0n, auto: false })));
        await until(() => placed() !== undefined);
        return placed()!;
    };

    /** The row's Cancel: whether it is drawn off, and the line under it that says where the stop is cancelled (none: null). */
    const cancelOf = (doc: Document, id: string) => [(doc.querySelector(`#acct [data-cstop="${id}"]`) as HTMLButtonElement | null)?.disabled, doc.querySelector(`#acct [data-cstop-where="${id}"]`)?.textContent ?? null];

    // A WAITING STOP IS CANCELLED ON ITS OWN DEVICE ONLY, as it is pressed and put away only there (the plugin refuses
    // the cancel anywhere else): on another device the row's Cancel is drawn off with the reason under it.
    it("on another device a reached stop that asks has no press that sends it and none that cancels it: its row says it is on another device, its Cancel is drawn off with where to cancel it under it, and a press of it asks nothing", async () => {
        const doc = await page("stage2=on", onAnotherDevice), mock = mockOf(), cancelled = vi.spyOn(mock, "cancel_stop"); // prettier-ignore
        const id = await askingStop(doc, mock), row = stopRow(doc, id);
        await press(doc, `#acct [data-cstop="${id}"]`);
        expect([row[0], row[2], ...cancelOf(doc, id), cancelled.mock.calls.length, stopRow(doc, id)[0]]).toEqual(["On another device", false, true, "Cancel it on the device that placed it", 0, "On another device"]);
    });

    it("on its own device a stop that waits has its Cancel to press, and no line under it says where to cancel it", async () => {
        const doc = await page("stage2=on"), mock = mockOf(); // prettier-ignore
        const id = await askingStop(doc, mock);
        expect(cancelOf(doc, id)).toEqual([false, null]);
    });

    it("a stop sent from another device says so and no more: its row is Sent, On another device, and has no button, whatever that device knows of its result", async () => {
        const doc = await page("stage2=on", onAnotherDevice), mock = mockOf(); // prettier-ignore
        const id = await askingStop(doc, mock);
        // (pressed on its own device, and no answer came there: on that device its result is not known, and it is put away there)
        mock.fail("timed out");
        await act(async () => void (await mock.send_stop(id)));
        expect([...stopRow(doc, id), dismissable(doc, id)]).toEqual(["Sent", "On another device", false, false, false]);
    });

    it("a stop's row says of an order sent for it only what is known: submitted, or that the result could not be read, or that no answer came; a collection only where it asks and its button shows; nothing while the order is out, where nothing was sent or where its state says all; of one sent from another device, that alone", () => {
        const sent = { state: "SENT", tx: "tx1", collected: null, unread: false, unknown: true, here: true } as const, asks = { ...sent, state: "ASK", tx: null, collected: 1, unknown: false } as const;
        expect([stopSentWords(sent, false), stopSentWords({ ...sent, unread: true }, false), stopSentWords({ ...sent, tx: null }, true), stopSentWords({ ...sent, tx: null, unknown: false }, true), stopSentWords(asks, true), stopSentWords(asks, false), stopSentWords({ ...sent, state: "DONE", unknown: false }, true)]).toEqual([
            "Order submitted",
            "Sent. The result could not be read: check your orders and balances.",
            "Sent. No answer came: check your orders and balances.",
            null,
            "Collected from 1 covered borrower. Your order was not placed: send it again.",
            null,
            null,
        ]);
        expect([stopSentWords({ ...sent, here: false }, false), stopSentWords({ ...sent, here: false, unread: true }, false)]).toEqual(["On another device", "On another device"]);
    });

    it("a receipt whose action's answer could not be read is said as neither placed nor collected; one that says done, or says nothing of it, has nothing against the caller's word", () => {
        expect([notDoneSaid({ state: "APPLIED", outcome: "UNREAD" }), notDoneSaid({ state: "APPLIED", outcome: "DONE" }), notDoneSaid({ state: "APPLIED" }), notDoneSaid({ state: "REFUSED" })]).toEqual([{ text: "Sent. The result could not be read: check your orders and balances.", calm: false, raw: null }, null, null, null]);
    });

    // IN A BLOCK, AND NOTHING SAYS WHAT BECAME OF THE ACTION (the exchange's own answer was not handed on): the page
    // knows that the transaction went through and no more, and says "submitted", by what was asked. Never the word
    // of a thing done.
    it("the order form: a receipt that does not say what became of the order is said as submitted, never as placed; the form is empty for the next order, as after any order sent", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        await type(field(doc, "#price"), "60000");
        await type(field(doc, "#amount"), "0.01");
        await until(() => !go().disabled);
        mock.unanswered();
        await press(doc, "#go");
        await until(() => !!doc.querySelector("#toast") && (doc.querySelector("#msg")?.textContent !== "" || field(doc, "#amount").value === ""));
        expect([foot(doc), doc.querySelector("#msg")?.textContent, field(doc, "#amount").value]).toEqual(["Order submitted", "", ""]);
    });

    it("the margin order form: a receipt that does not say what became of the order is said the same way", async () => {
        const doc = await page("margin=long&type=limit&amount=0.01"), mock = mockOf(), placed = vi.spyOn(mock, "place_limit"); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        await until(() => doc.querySelector("#form")?.getAttribute("data-mode") === "margin" && !!go() && !go().disabled);
        mock.unanswered();
        await press(doc, "#go");
        await until(() => placed.mock.calls.length === 1 && !!doc.querySelector("#toast") && (doc.querySelector("#msg")?.textContent !== "" || field(doc, "#amount").value !== "0.01"));
        expect([foot(doc), doc.querySelector("#msg")?.textContent]).toEqual(["Order submitted", ""]);
    });

    it("an order's Cancel whose receipt does not say what became of it: the cancel was submitted, and nothing is said of an order cancelled", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        mock.unanswered();
        await press(doc, "#acct [data-cancel]");
        await until(() => !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Cancel submitted");
    });

    it("Cancel all whose receipt does not say what became of it: the cancel was submitted, and nothing is said of orders cancelled", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        mock.unanswered();
        await press(doc, "#cancelall");
        await until(() => !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Cancel submitted");
    });

    it("a transfer into the margin account whose receipt does not say what became of it: the transfer was submitted, and the sheet closes as after any transfer sent", async () => {
        const doc = await page("margin=long"), mock = mockOf(), moved = vi.spyOn(mock, "to_margin"); // prettier-ignore
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await until(() => !!doc.querySelector("#mmove"));
        await press(doc, "#mmove");
        await until(() => !!doc.querySelector("#dlg #mv-amt"));
        await type(field(doc, "#mv-amt"), "100");
        await until(() => !ok().disabled);
        mock.unanswered();
        await press(doc, "#dlg #ok");
        await until(() => moved.mock.calls.length === 1 && !!doc.querySelector("#toast"));
        expect([foot(doc), !!doc.querySelector("#dlg")]).toEqual(["Transfer submitted", false]);
    });

    it("entering the pool with a receipt that does not say what became of it: the pool entry was submitted, never entered", async () => {
        const doc = await page("atab=pool"), mock = mockOf(), enter = vi.spyOn(mock, "enter_pool"); // prettier-ignore
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await press(doc, '[data-pool="join"]');
        await type(field(doc, "#p-base"), "0.5");
        await until(() => !ok().disabled);
        mock.unanswered();
        await press(doc, "#dlg #ok");
        await until(() => enter.mock.calls.length === 1 && !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Pool entry submitted");
    });

    it("leaving the pool with a receipt that does not say what became of it: the pool exit was submitted, never exited", async () => {
        const doc = await page("atab=pool"), mock = mockOf(), exit = vi.spyOn(mock, "exit_pool"); // prettier-ignore
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await press(doc, '[data-pool="leave"]');
        await type(field(doc, "#x-amt"), "1");
        await until(() => !ok().disabled);
        mock.unanswered();
        await press(doc, "#dlg #ok");
        await until(() => exit.mock.calls.length === 1 && !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Pool exit submitted");
    });

    it("selling pool shares from their sheet with a receipt that does not say what became of the order: the order was submitted, never sold", async () => {
        const sold = await page("atab=pool"), mock = mockOf(), take = vi.spyOn(mock, "take"); // prettier-ignore
        const ok = (doc: Document) => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await press(sold, '[data-pool="sell"]');
        await type(field(sold, "#s-amt"), "1");
        await until(() => !ok(sold).disabled);
        mock.unanswered();
        await press(sold, "#dlg #ok");
        await until(() => take.mock.calls.length === 1 && !!sold.querySelector("#toast"));
        expect(foot(sold)).toBe("Order submitted");
    });

    it("closing a position from its sheet with a receipt that does not say what became of the order: the order was submitted, and no word of a position closed follows", async () => {
        const doc = await page("margin=long&atab=positions"), mock = mockOf(), take = vi.spyOn(mock, "take"); // prettier-ignore
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await until(() => !!doc.querySelector("#positions [data-close]"));
        await press(doc, "#positions [data-close]");
        await until(() => !!ok() && !ok().disabled);
        mock.unanswered();
        await press(doc, "#dlg #ok");
        await until(() => take.mock.calls.length === 1 && !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Order submitted");
    });

    it("a press of a kind that has no word of its own (an order's Collect) with a receipt that does not say what became of it: submitted, and no more", async () => {
        const doc = await page(""), mock = mockOf(), claim = vi.spyOn(mock, "claim"); // prettier-ignore
        await until(() => !!doc.querySelector("#acct [data-collect]"));
        mock.unanswered();
        await press(doc, "#acct [data-collect]");
        await until(() => claim.mock.calls.length === 1 && !!doc.querySelector("#toast"));
        expect(foot(doc)).toBe("Submitted");
    });

    it("a margin sheet (a transfer into the account): its message line says a failed press the same way, and the sheet stays open with what was typed", async () => {
        const doc = await page("margin=long"), mock = mockOf(), moved = vi.spyOn(mock, "to_margin"); // prettier-ignore
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await until(() => !!doc.querySelector("#mmove"));
        await press(doc, "#mmove");
        await until(() => !!doc.querySelector("#dlg #mv-amt"));
        await type(field(doc, "#mv-amt"), "100");
        await until(() => !ok().disabled);
        const read: unknown[] = [];
        for (const [refused, how] of [[ASKED, "closed"], ["unknown-outcome: request 41 of alice42 at node-7", undefined], ["declined", undefined]] as const) {
            const before = moved.mock.calls.length;
            mock.fail(refused, how);
            await press(doc, "#dlg #ok");
            await until(() => moved.mock.calls.length > before && !ok().disabled);
            read.push([line(doc), foot(doc), CAME.test(doc.querySelector("#dlg")!.textContent! + foot(doc)), field(doc, "#mv-amt").value]);
            if (doc.querySelector("#dlg #dmsg .det")) {
                await press(doc, "#dlg #dmsg .det");
                expect(doc.querySelector("#dlg #dmsg .raw")?.textContent).toBe(refused);
            }
        }
        expect(read).toEqual([
            [["Not approved", "calm", ["Details", "false", null]], "Not approved", false, "100"],
            [["No answer came. Check before trying again", "", ["Details", "false", null]], "No answer came. Check before trying again", false, "100"],
            [["Declined", "calm", null], "Declined", false, "100"],
        ]);
    });

    it("a press that has no line of its own (an order's Cancel): the word at the foot says it; the text as it came is in the page's Details, under the last press that failed", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        const last = () => (doc.querySelector("#detailtext")!.textContent!.split("\n").find((l) => l.startsWith("the last press that failed")) ?? null);
        const id = doc.querySelector("#acct [data-cancel]")!.getAttribute("data-cancel")!;
        expect(last()).toBeNull();
        mock.fail(ASKED, "closed");
        await press(doc, `#acct [data-cancel="${id}"]`);
        await until(() => !!doc.querySelector("#toast"));
        expect([foot(doc), last(), !!doc.querySelector(`#acct [data-cancel="${id}"]`)]).toEqual(["Not approved", "the last press that failed was answered: " + ASKED, true]);
        // (it is the LAST press that failed: one with nothing more to it than its words leaves no text)
        mock.fail("declined");
        await press(doc, `#acct [data-cancel="${id}"]`);
        await until(() => foot(doc) === "Declined");
        expect(last()).toBeNull();
    });

    it("an intent that broke off in the page says Something went wrong, and what broke is behind Details", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        await deposit(doc, "5");
        mock.deposit = () => Promise.reject(new Error("x is undefined at node-7"));
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect([line(doc), foot(doc)]).toEqual([["Something went wrong", "", ["Details", "false", null]], "Something went wrong"]);
        await press(doc, "#dlg #dmsg .det");
        expect(doc.querySelector("#dlg #dmsg .raw")?.textContent).toBe("x is undefined at node-7");
    });

    it("what an order would do could not be read: the button is off and says so by the kind of what failed the read; that text is under the button behind Details, and nowhere else; when the reading is had again both are gone", async () => {
        const doc = await page(""), mock = mockOf(); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        const UNREAD = "quote 41 of alice42 could not be read at node-7";
        mock.unreadable(UNREAD);
        await type(field(doc, "#price"), "60000");
        await type(field(doc, "#amount"), "0.01");
        await until(() => go().textContent !== "Enter an amount" && go().disabled);
        // the button says it; under it Details alone, closed: the words are not said twice
        expect([go().textContent, go().disabled, line(doc, "#msg")]).toEqual(["Not available now", true, ["Details", "", ["Details", "false", null]]]);
        expect([doc.querySelector("#msg .said"), CAME.test(doc.querySelector("#form")!.textContent!), doc.querySelector("#toast")]).toEqual([null, false, null]);
        await press(doc, "#msg .det");
        expect(line(doc, "#msg")[2]).toEqual(["Details", "true", UNREAD]);
        // what failed the read names a kind that has its own words: the button says those
        mock.unreadable("lost: request 41 of alice42 at node-7");
        await type(field(doc, "#amount"), "0.02");
        await until(() => go().textContent === "Connection lost");
        expect([go().disabled, line(doc, "#msg")[2]]).toEqual([true, ["Details", "false", null]]);
        // another reason of the button's has no Details under it
        await type(field(doc, "#amount"), "");
        expect([go().textContent, doc.querySelector("#msg")?.textContent]).toEqual(["Enter an amount", ""]);
        // had again: the button is to press and nothing stands under it
        mock.unreadable(null);
        await type(field(doc, "#amount"), "0.01");
        await until(() => !go().disabled);
        expect([go().textContent, doc.querySelector("#msg")?.textContent]).toEqual(["Buy BTC", ""]);
    });

    it("in a sheet (selling pool shares) a reading that could not be had is the reason the button is off, with what failed the read behind Details; a press that waited for that reading sends nothing and is answered with no more; between two keys the line stands as it stood", async () => {
        const doc = await page("atab=pool"), mock = mockOf(), take = vi.spyOn(mock, "take"); // prettier-ignore
        const UNREAD = "quote 41 of alice42 could not be read at node-7";
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        // (The readings are held back until the test lets them come: what the sheet shows between two keys is seen.)
        const real = mock.quote.bind(mock), held: (() => void)[] = []; // prettier-ignore
        mock.quote = (order, least) => (handler) => {
            let stop: (() => void) | null = null, stopped = false; // prettier-ignore
            held.push(() => void (stopped || (stop = real(order, least)(handler))));
            return () => (stopped = true, stop?.());
        }; // prettier-ignore
        const come = () => act(async () => held.splice(0).forEach((open) => open()));
        await press(doc, '[data-pool="sell"]');
        mock.unreadable(UNREAD);
        // A PRESS BEFORE THE READING waits for it. It could not be had: nothing is sent, the foot says so, and the sheet's line is that reason
        await type(field(doc, "#s-amt"), "1");
        expect([held.length > 0, ...sheetSays(doc)]).toEqual([true, "Sell", "", false]);
        await press(doc, "#dlg #ok");
        await come();
        await until(() => !!doc.querySelector("#toast"));
        expect([take.mock.calls.length, foot(doc), ok().disabled, CAME.test(doc.querySelector("#dlg")!.textContent!)]).toEqual([0, "Not available now", true, false]);
        expect(line(doc)).toEqual(["Not available now", "why", ["Details", "false", null]]);
        await press(doc, "#dlg #dmsg .det");
        expect(line(doc)[2]).toEqual(["Details", "true", UNREAD]);
        // THE NEXT KEY: in the moment with no reading, and when the same failure has come again, the line stands as it stood
        await type(field(doc, "#s-amt"), "3");
        expect([held.length > 0, ok().disabled, ...line(doc)]).toEqual([true, true, "Not available now", "why", ["Details", "true", UNREAD]]);
        await come();
        expect(line(doc)).toEqual(["Not available now", "why", ["Details", "true", UNREAD]]);
        // HAD AGAIN: nothing against the sale
        mock.unreadable(null);
        await type(field(doc, "#s-amt"), "2");
        await come();
        expect(sheetSays(doc)).toEqual(["Sell", "", false]);
    });

    it("the margin order form: what an order would do could not be read: its button is off and says so in the spot form's words, by the kind of what failed the read; that text is under the button behind Details, and nowhere else; nothing is offered; when the reading is had again both are gone", async () => {
        const doc = await page("margin=long&type=limit&amount=0.01"), mock = mockOf(); // prettier-ignore
        const go = () => doc.querySelector("#go") as HTMLButtonElement;
        const UNREAD = "quote 41 of alice42 could not be read at node-7";
        await until(() => doc.querySelector("#form")?.getAttribute("data-mode") === "margin" && !!go() && !go().disabled);
        mock.unreadable(UNREAD);
        await type(field(doc, "#amount"), "0.02");
        await until(() => go().disabled);
        // the button says it; under it Details alone, closed: the words are not said twice
        expect([go().textContent, go().disabled, line(doc, "#msg")]).toEqual(["Not available now", true, ["Details", "", ["Details", "false", null]]]);
        expect([doc.querySelector("#msg .said"), CAME.test(doc.querySelector("#form")!.textContent!), doc.querySelector("#toast"), doc.querySelector("#offers")]).toEqual([null, false, null, null]);
        await press(doc, "#msg .det");
        expect(line(doc, "#msg")[2]).toEqual(["Details", "true", UNREAD]);
        // what failed the read names a kind that has its own words: the button says those
        mock.unreadable("lost: request 41 of alice42 at node-7");
        await type(field(doc, "#amount"), "0.03");
        await until(() => go().textContent === "Connection lost");
        expect([go().disabled, line(doc, "#msg")[2]]).toEqual([true, ["Details", "false", null]]);
        // another reason of the button's has no Details under it: no price (the amount still typed), no amount
        const price = field(doc, "#price").value;
        await type(field(doc, "#price"), "");
        expect([go().textContent, doc.querySelector("#msg")?.textContent]).toEqual(["Enter a price", ""]);
        await type(field(doc, "#price"), price);
        await until(() => go().textContent === "Connection lost");
        await type(field(doc, "#amount"), "");
        expect([go().textContent, doc.querySelector("#msg")?.textContent]).toEqual(["Enter an amount", ""]);
        // had again: the button is to press and nothing stands under it
        mock.unreadable(null);
        await type(field(doc, "#amount"), "0.01");
        await until(() => !go().disabled);
        expect([go().textContent, doc.querySelector("#msg")?.textContent]).toEqual(["Buy BTC", ""]);
    });

    it("a margin sheet (closing a position): a reading that could not be had is the reason its button is off, in the same words, with what failed the read behind Details; nothing is sent; had again, nothing stands against it", async () => {
        const doc = await page("margin=long&atab=positions"), mock = mockOf(), take = vi.spyOn(mock, "take"); // prettier-ignore
        const UNREAD = "quote 41 of alice42 could not be read at node-7";
        const ok = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        await until(() => !!doc.querySelector("#positions [data-close]"));
        await press(doc, "#positions [data-close]");
        await until(() => !!ok() && !ok().disabled);
        // (a press that the wallet said no to: its answer stands in the line)
        mock.fail("declined");
        await press(doc, "#dlg #ok");
        await until(() => line(doc)[0] === "Declined");
        expect(take.mock.calls.length).toBe(1);
        // THEN THE READING COULD NOT BE HAD: the line is that reason, which stands before what the press was answered with
        mock.unreadable(UNREAD);
        await press(doc, '#dlg #c-part [data-v="75"]');
        await until(() => !!doc.querySelector("#dlg #dmsg .det"));
        expect([line(doc), ok().disabled, CAME.test(doc.querySelector("#dlg")!.textContent!)]).toEqual([["Not available now", "why", ["Details", "false", null]], true, false]);
        await press(doc, "#dlg #dmsg .det");
        expect(line(doc)[2]).toEqual(["Details", "true", UNREAD]);
        await press(doc, "#dlg #ok");
        expect(take.mock.calls.length).toBe(1);
        // (a kind that has its own words)
        mock.unreadable("lost: request 41 of alice42 at node-7");
        await press(doc, '#dlg #c-part [data-v="50"]');
        await until(() => line(doc)[0] === "Connection lost");
        expect([ok().disabled, line(doc)[2]]).toEqual([true, ["Details", "false", null]]);
        // HAD AGAIN: nothing against the close
        mock.unreadable(null);
        await press(doc, '#dlg #c-part [data-v="25"]');
        await until(() => !ok().disabled);
        expect([ok().textContent, ok().disabled, line(doc)[2]]).toEqual(["Close 25%", false, null]);
    });

    it("the mock's address plays a failure of every press: ?fail=closed is the wallet's question closed, ?fail=host a failure of the sending", async () => {
        let doc = await page("fail=closed");
        await deposit(doc, "5");
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        await press(doc, "#dlg #ok");
        await until(() => !(doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
        expect(line(doc)).toEqual(["Not approved", "calm", ["Details", "false", null]]);
        await act(async () => root?.unmount());
        doc = await page("fail=host");
        await deposit(doc, "5");
        await press(doc, "#dlg #ok");
        await until(() => doc.querySelector("#dlg #dmsg")?.textContent !== "");
        expect(line(doc)).toEqual(["Could not be sent", "", ["Details", "false", null]]);
        // (and of every reading of what an order would do: ?unread=plain names no kind, ?unread=lost that one)
        for (const [unread, says] of [["plain", "Not available now"], ["lost", "Connection lost"]]) {
            await act(async () => root?.unmount());
            doc = await page("unread=" + unread);
            await type(field(doc, "#price"), "60000");
            await type(field(doc, "#amount"), "0.01");
            await until(() => doc.querySelector("#go")?.textContent === says);
            expect([doc.querySelector("#go")?.textContent, !!doc.querySelector("#msg .det")]).toEqual([says, true]);
        }
    });
});

// THE SPOT STOP BY ITS OWN FLAG (`Features.stops`), AND THE PERSON'S SWITCH (the host's "Background transactions" for
// this app on this device: `auto_permission`). The pages below have a network's flags and that one more
// (`flags=network&stops=on`): nothing else of stage 2 is on them.
//   THE SWITCH DECIDES for every order with a time and every waiting stop of this device, at the moment each is
//   reached. On: it goes by itself, while Exchange is open on this device. Off: its row asks then.
//   THE ONE QUESTION ("Send without asking") is put at the press of its button and nowhere else: in the stop form, and
//   over the open orders where a row asks because of the switch.
describe("the Spot stop by its own flag, and the person's switch for what is sent without asking", () => {
    const LIVE = "flags=network&stops=on";
    const said = (doc: Document, selector: string) => doc.querySelector(selector)?.textContent ?? null;
    /** A stop of that side (`b` buys, `s` sells) is typed into the form with that trigger: what the form says it will do. */
    const stopForm = async (doc: Document, side: "b" | "s", trigger: string) => {
        await press(doc, ".types button:nth-child(3)");
        await press(doc, `.sides .${side}`);
        await type(field(doc, "#price"), trigger);
        await until(() => !!doc.querySelector("#stop-does"));
        return said(doc, "#stop-does");
    };
    /** The one question's button where it stands in the stop form, and the line under it where there is one. */
    const inForm = (doc: Document) => [...doc.querySelectorAll("#stop-allow .allow > *")].map((e) => e.textContent);
    /** The same over the open orders. */
    const overOrders = (doc: Document) => [...doc.querySelectorAll("#acct .toolbar .allow > *")].map((e) => e.textContent);
    /** A stop's state in the one word of its row. */
    const stateOf = (doc: Document, id: string) => said(doc, `#acct [data-stop="${id}"] > :nth-child(5)`);
    /** A sell stop of this device at a price the pool is already under, placed with the permission, as the page places every stop. */
    const REACHED = { market: 1, side: "SELL" as const, trigger: { quote: 10n ** 12n, base: 1n }, amount: 1_000_000n, worst_price: { quote: 1n, base: 10n ** 12n }, at_least: 0n, auto: true };
    /** The stop of the list that the dummy did not start with: its id (null: none). */
    const placed = (doc: Document) => doc.querySelector('#acct tr[data-stop]:not([data-stop="s311"])')?.getAttribute("data-stop") ?? null;

    it("with the flag the form offers Stop and the person's stops are listed, and nothing else of stage 2 is on the page; without it a network's page has neither, whatever stops the plugin holds", async () => {
        let doc = await page(LIVE);
        expect([texts(doc, ".types button"), said(doc, "#atabs")?.includes("Lending"), doc.querySelector("#app")?.getAttribute("data-stage2")]).toEqual([["Limit", "Market", "Stop"], false, "off"]);
        expect(doc.querySelectorAll("#acct tr[data-stop]").length).toBe(1);
        await act(async () => root?.unmount());
        doc = await page("flags=network");
        // (a stop the plugin holds all the same: placed by its own call, and the orders beside it are drawn)
        await act(async () => void (await mockOf().place_stop(REACHED)));
        expect([texts(doc, ".types button"), doc.querySelectorAll("#acct tr[data-stop]").length, doc.querySelectorAll("#acct [data-cancel]").length > 0]).toEqual([["Limit", "Market"], 0, true]);
    });

    it("behind Details the page says of an order's time, and of a stop where stops are on, that this app does it while Exchange is open on this device and the host's switch is on for it", async () => {
        // (the place is named as the line under "Send without asking" names it: one name for one place on the whole page)
        const LIMIT = 'while Exchange is open on this device and "Background transactions" is on for it in Settings › Apps (off, ';
        /** Of the Details' lines that begin so: whether each says that limit. */
        const about = (doc: Document, start: string) => (said(doc, "#detailtext") ?? "").split("\n").filter((line) => line.startsWith(start)).map((line) => line.includes(LIMIT)); // prettier-ignore
        let doc = await page(LIVE);
        expect([about(doc, "an order with a time "), about(doc, "a stop ")]).toEqual([[true], [true]]);
        await act(async () => root?.unmount());
        doc = await page("flags=network");
        expect([about(doc, "an order with a time "), about(doc, "a stop ")]).toEqual([[true], []]);
    });

    it("the stop form says what the stop will do by the person's switch: on, it sells at its price while Exchange is open on this device, and no question is offered anywhere; off, it asks at its price, and the one question's button stands beside that with nothing under it", async () => {
        let doc = await page(LIVE);
        expect([await stopForm(doc, "s", "61000"), doc.querySelector("[data-allow]")]).toEqual(["sells when the price reaches 61,000.00 while Exchange is open on this device", null]);
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&background=off");
        expect([await stopForm(doc, "s", "61000"), inForm(doc)]).toEqual(["asks when the price reaches 61,000.00", ["Send without asking"]]);
    });

    it("the one question is put at the press of its button and never as the page is drawn; allowed, the form says the stop goes by itself and the button leaves, in the form and over the orders", async () => {
        // (counted from before anything is drawn: a question put as the page is drawn would be seen)
        let asked = () => -1;
        const doc = await page(LIVE + "&background=off", (mock) => {
            const question = vi.spyOn(mock, "allow_auto");
            asked = () => question.mock.calls.length;
        });
        await stopForm(doc, "s", "61000");
        expect([asked(), inForm(doc).length, overOrders(doc).length]).toEqual([0, 1, 1]);
        await press(doc, "#stop-allow [data-allow]");
        await until(() => !doc.querySelector("[data-allow]"));
        expect([asked(), said(doc, "#stop-does"), doc.querySelector("[data-allow]")]).toEqual([1, "sells when the price reaches 61,000.00 while Exchange is open on this device", null]);
    });

    it("answered no, the button stays and from then on the place where the switch is changed stands under it, in plain words and as no link, wherever the button stands; the form still says the stop asks", async () => {
        const doc = await page(LIVE + "&background=no"), asked = vi.spyOn(mockOf(), "allow_auto"); // prettier-ignore
        await stopForm(doc, "s", "61000");
        expect([inForm(doc), overOrders(doc)]).toEqual([["Send without asking"], ["Send without asking"]]);
        await press(doc, "#stop-allow [data-allow]");
        await until(() => !!doc.querySelector("[data-allow-where]"));
        expect([asked.mock.calls.length, inForm(doc), said(doc, "#stop-does"), doc.querySelector("#stop-allow a")]).toEqual([1, ["Send without asking", "Change in Settings › Apps"], "asks when the price reaches 61,000.00", null]);
        expect(overOrders(doc)).toEqual(["Send without asking", "Change in Settings › Apps"]);
    });

    it("an order's time says the same in the form by the same switch, in the Spot form and in the Margin form: on, it is cancelled then while Exchange is open on this device; off, it asks then", async () => {
        /** The form's line for an order with a time an hour on: that it cancels, that it asks, and whether it speaks of going by itself. */
        const note = async (query: string) => {
            const doc = await page(query);
            await fold(doc);
            const expires = doc.querySelector("#expires") as HTMLSelectElement;
            await act(async () => {
                expires.value = "3600";
                expires.dispatchEvent(new Event("change", { bubbles: true }));
            });
            const text = said(doc, "#exp-does") ?? "";
            await act(async () => root?.unmount());
            return [/^cancels at \D*\d/.test(text), /^asks at \D*\d/.test(text), text.endsWith(" while Exchange is open on this device")];
        };
        expect(await note(LIVE)).toEqual([true, false, true]);
        expect(await note(LIVE + "&background=off")).toEqual([false, true, false]);
        const MARGIN = "margin=long&form=margin&type=limit&" + LIVE;
        expect(await note(MARGIN)).toEqual([true, false, true]);
        expect(await note(MARGIN + "&background=off")).toEqual([false, true, false]);
    });

    // THE ONE QUESTION'S BUTTON BESIDE AN ORDER'S TIME, in the form: who sets a time expects the order cancelled at it;
    // where the form says it will ask instead, the press that changes that stands beside it, as in the stop form.
    /** The button where it stands beside an order's time in the form that is open, and the line under it where there is one. */
    const besideTime = (doc: Document) => [...doc.querySelectorAll("#exp-allow .allow > *")].map((e) => e.textContent);
    /** A time an hour on is chosen in the limit form that is open. */
    const anHourOn = async (doc: Document) => {
        await fold(doc);
        const expires = doc.querySelector("#expires") as HTMLSelectElement;
        await act(async () => {
            expires.value = "3600";
            expires.dispatchEvent(new Event("change", { bubbles: true }));
        });
    };
    for (const [name, form] of [["Spot", LIVE], ["Margin", "margin=long&form=margin&type=limit&" + LIVE]]) { // prettier-ignore
        it(`in the ${name} form "Send without asking" stands beside an order's time that asks: with the switch off and a time chosen, not before a time is chosen, and not with the switch on`, async () => {
            let doc = await page(form + "&background=off");
            const before = besideTime(doc);
            await anHourOn(doc);
            expect([before, besideTime(doc), said(doc, "#exp-does")?.slice(0, 7)]).toEqual([[], ["Send without asking"], "asks at"]);
            await act(async () => root?.unmount());
            doc = await page(form);
            await anHourOn(doc);
            expect([besideTime(doc), said(doc, "#exp-does")?.slice(0, 10)]).toEqual([[], "cancels at"]);
        });
    }

    it("pressed beside an order's time and allowed, the form says the order is cancelled then and the button is gone from beside it; answered no, it stays there with where the switch is changed under it, and the form still says the order asks", async () => {
        let doc = await page(LIVE + "&background=off"), asked = vi.spyOn(mockOf(), "allow_auto"); // prettier-ignore
        await anHourOn(doc);
        await press(doc, "#exp-allow [data-allow]");
        await until(() => asked.mock.calls.length === 1 && !!said(doc, "#exp-does")?.startsWith("cancels at"));
        expect([besideTime(doc), said(doc, "#exp-does")?.endsWith(" while Exchange is open on this device")]).toEqual([[], true]);
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&background=no");
        asked = vi.spyOn(mockOf(), "allow_auto");
        await anHourOn(doc);
        await press(doc, "#exp-allow [data-allow]");
        await until(() => !!doc.querySelector("#acct [data-allow-where]"));
        expect([asked.mock.calls.length, besideTime(doc), said(doc, "#exp-does")?.slice(0, 7)]).toEqual([1, ["Send without asking", "Change in Settings › Apps"], "asks at"]);
    });

    it('over the open orders "Send without asking" stands only where a row asks BECAUSE the switch is off: not with the switch on, though an order there asks by its own record; and with the switch off only while an order has a time or a stop waits', async () => {
        let doc = await page(LIVE);
        // (the dummy's orders 9102 and 9107 have a time and its stop s311 waits. The switch is on: each goes by itself.)
        expect(overOrders(doc)).toEqual([]);
        // An order whose own record has no permission asks at its time, switch or no switch: the question would change nothing for it.
        await act(async () => void (await mockOf().set_expiry(9102n, mockOf().now() + 3600, false)));
        expect([said(doc, '#acct [data-expires="9102"]')?.slice(0, 7), overOrders(doc)]).toEqual(["asks at", []]);
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&background=off");
        // The stop is cancelled: the orders with a time ask still, and the button stands for them.
        await act(async () => void (await mockOf().cancel_stop("s311")));
        await until(() => !doc.querySelector("#acct tr[data-stop]"));
        expect([doc.querySelector("#acct tr[data-stop]"), overOrders(doc)]).toEqual([null, ["Send without asking"]]);
        // Their times are taken off: no row asks, and the button is gone while the orders and their Cancel all stand.
        for (const id of [9102n, 9107n]) await act(async () => void (await mockOf().set_expiry(id, null, true)));
        await until(() => overOrders(doc).length === 0);
        expect([overOrders(doc), !!doc.querySelector("#acct #cancelall")]).toEqual([[], true]);
        // A stop is placed, far from its price: it waits and will ask, and the button stands for it alone.
        await act(async () => void (await mockOf().place_stop({ ...REACHED, trigger: { quote: 1n, base: 10n ** 12n } })));
        await until(() => placed(doc) !== null);
        expect([stateOf(doc, placed(doc) ?? ""), doc.querySelector("#acct [data-fire]"), overOrders(doc)]).toEqual(["Waiting", null, ["Send without asking"]]);
    });

    it("pressed over the open orders and allowed, what is already due goes in that one press: the order past its time is cancelled and the stop past its price is sent; the page sends neither itself, and the button leaves", async () => {
        const doc = await page(LIVE + "&background=off"), mock = mockOf(), sent = vi.spyOn(mock, "send_stop"), cancelled = vi.spyOn(mock, "cancel"), asked = vi.spyOn(mock, "allow_auto"); // prettier-ignore
        await act(async () => void (await mock.place_stop(REACHED)));
        await until(() => placed(doc) !== null);
        const id = placed(doc)!;
        // (ten days on: the order 9102 is past its time. The switch is off: its row asks, and so does the reached stop's.)
        mock.advance(10 * 86400);
        await act(async () => void (await mock.tick()));
        expect([said(doc, '#acct [data-expires="9102"]'), said(doc, `#acct [data-fire="${id}"]`), stateOf(doc, id)]).toEqual(["Expired: cancel?", "Stop reached: sell?", "Waiting"]);
        await press(doc, "#acct .toolbar [data-allow]");
        await until(() => !doc.querySelector("[data-allow]"));
        expect([asked.mock.calls.length, doc.querySelector('#acct [data-expires="9102"]'), stateOf(doc, id), doc.querySelector("[data-allow]")]).toEqual([1, null, "Done", null]);
        expect([sent.mock.calls.length, cancelled.mock.calls.length]).toEqual([0, 0]);
    });

    it("a waiting stop's row follows the switch: on, it is Armed and sells at its price while Exchange is open on this device; off, it is Waiting and asks at its price, and Armed again when the switch is on again", async () => {
        const doc = await page(LIVE), mock = mockOf(); // prettier-ignore
        const row = () => [stateOf(doc, "s311"), said(doc, '#acct [data-does="s311"]')];
        expect(row()).toEqual(["Armed", "sells when the price reaches 61,000.00while Exchange is open on this device"]);
        await act(async () => mock.switched(false));
        expect(row()).toEqual(["Waiting", "asks when the price reaches 61,000.00"]);
        await act(async () => mock.switched(true));
        expect(row()[0]).toBe("Armed");
    });

    // THE SWITCH TURNED OFF IN THE HOST'S SETTINGS WHILE THE PERSON WAS AWAY FROM THE PAGE. Neither the page nor the plugin
    // is told of it: the row goes on saying what the host last said. Back at the page, the page makes its one call of the
    // plugin, in which the plugin asks the host, and the row says what is true, with no press.
    it("the switch turned off while Home's settings stood over the page: the stop's row still says Armed, and when the page is shown again it says Waiting and that it asks at its price", async () => {
        const doc = await page(LIVE), mock = mockOf(); // prettier-ignore
        const row = () => [stateOf(doc, "s311"), said(doc, '#acct [data-does="s311"]')];
        await act(async () => mock.shown_now(false));
        await act(async () => mock.switched_unseen(false));
        const behind = row()[0];
        await act(async () => mock.shown_now(true));
        expect([behind, row()]).toEqual(["Armed", ["Waiting", "asks when the price reaches 61,000.00"]]);
    });

    it("the same at the two other ways back to the page: the window is focused; the page is shown from the browser's cache", async () => {
        const doc = await page(LIVE), mock = mockOf(); // prettier-ignore
        await act(async () => mock.switched_unseen(false));
        await act(async () => void window.dispatchEvent(new Event("focus")));
        expect(stateOf(doc, "s311")).toBe("Waiting");
        await act(async () => mock.switched_unseen(true));
        await act(async () => void window.dispatchEvent(Object.assign(new Event("pageshow"), { persisted: true })));
        expect(stateOf(doc, "s311")).toBe("Armed");
    });

    it("a stop's state in one word: Armed only where its order goes by itself; Waiting where it will ask; Not watching where this device does not watch it now, whichever of the two; On another device for one that waits there; and what became of one that was reached", () => {
        const s = { state: "ARMED", here: true, watching: true } as const;
        expect([stopStateWord(s), stopStateWord({ ...s, state: "ASK" }), stopStateWord({ ...s, watching: false }), stopStateWord({ ...s, state: "ASK", watching: false }), stopStateWord({ ...s, here: false, watching: false }), stopStateWord({ ...s, state: "ASK", here: false })]).toEqual(["Armed", "Waiting", "Not watching", "Not watching", "On another device", "On another device"]);
        expect([stopStateWord({ ...s, state: "DONE" }), stopStateWord({ ...s, state: "FAILED" }), stopStateWord({ ...s, state: "SENT", here: false })]).toEqual(["Done", "Failed", "Sent"]);
    });

    it("a stop typed past its price in a live market says what happens at once: with the switch on its order goes at once, at its worst price or better; off, it goes at the press of its row, which the form names; where the market's picture is not live the form says the plain line", async () => {
        // (the pool stands at 64,000: a sell stop at 64,200 and a buy stop at 63,800 are past their price as typed. The
        // worst price is the trigger moved by the person's tolerance, half a percent.)
        let doc = await page(LIVE);
        expect([await stopForm(doc, "s", "64200"), await stopForm(doc, "b", "63800")]).toEqual(["Already reached: sells at once, at 63,879.00 or better", "Already reached: buys at once, at 64,119.00 or better"]);
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&background=off");
        expect([await stopForm(doc, "s", "64200"), await stopForm(doc, "b", "63800")]).toEqual(['Already reached: sells when you press "Stop reached: sell?"', 'Already reached: buys when you press "Stop reached: buy?"']);
        // NOT LIVE (the node sends this page no events): where the price stands now is not known, and nothing is said of "already".
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&show=busy");
        expect(await stopForm(doc, "s", "64200")).toBe("sells when the price reaches 64,200.00 while Exchange is open on this device");
    });

    it("placed past its price, the stop does what the form said: with the switch on its order goes with the placing and its row says Done; with the switch off its row asks at once, by the very press the form named, and that press sends it", async () => {
        /** The stop is placed from the form, as typed: its id once its row is drawn. */
        const place = async (doc: Document) => {
            await type(field(doc, "#amount"), "0.01");
            await until(() => !(doc.querySelector("#go") as HTMLButtonElement).disabled);
            await press(doc, "#go");
            await until(() => placed(doc) !== null && !!doc.querySelector("#toast"));
            return placed(doc)!;
        };
        let doc = await page(LIVE);
        await stopForm(doc, "s", "64200");
        let id = await place(doc);
        expect([stateOf(doc, id), doc.querySelector(`#acct [data-fire="${id}"]`)]).toEqual(["Done", null]);
        await act(async () => root?.unmount());
        doc = await page(LIVE + "&background=off");
        const named = /"(.*)"$/.exec((await stopForm(doc, "s", "64200")) ?? "")?.[1];
        id = await place(doc);
        expect([stateOf(doc, id), said(doc, `#acct [data-fire="${id}"]`)]).toEqual(["Waiting", named]);
        await press(doc, `#acct [data-fire="${id}"]`);
        await until(() => stateOf(doc, id) === "Done");
        expect(stateOf(doc, id)).toBe("Done");
    });
});
