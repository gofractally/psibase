// @vitest-environment happy-dom
// The page over the dummy hooks, in a DOM without a browser: what is on it
// with the `stage2` switch off and on, and that a typed price is answered
// with where it rests. (The walk, e2e/ex-mock.mjs, presses the real thing.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { fieldText, amount as written } from "./lib/num";

// THE DEVICE'S ZONE here is one where neither the hour nor the day is UTC's (+14 h): a time shown or read as UTC's is seen.
vi.hoisted(() => void (process.env.TZ = "Pacific/Kiritimati"));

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
/** The numbers a person reads in a time, whatever the device's words between them. */
const numbers = (text: string | null | undefined) => ((text ?? "").match(/\d+/g) ?? []).map(Number).sort((a, b) => a - b);
const type = async (input: HTMLInputElement, text: string) => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};

/** The order form's Advanced fold is opened (pressed again: closed) as a person does it: by a press of its line. */
const fold = (doc: Document) => act(async () => (doc.querySelector("#adv") as HTMLButtonElement).click());

describe("the page", () => {
    it("stage 1: spot, the pool and its shares; nothing of margin, lending or stops", async () => {
        const doc = await page("");
        expect(doc.querySelector("#pair")?.textContent).toBe("BTC/USD");
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market"]);
        await fold(doc);
        expect(texts(doc, "#kind option")).toEqual(["Standard", "Post only"]);
        expect(texts(doc, "#atabs button")).toEqual(["Open orders", "Balances", "History", "Pool"]);
        expect(doc.querySelector("#modes")).toBeNull();
        expect(doc.querySelector("#marginbox")).toBeNull();
        expect((doc.querySelector("#expires") as HTMLSelectElement).value).toBe("none");
        expect((doc.querySelector("#expires") as HTMLSelectElement).selectedOptions[0]?.textContent).toBe("Until cancelled");
        expect(doc.querySelectorAll("#acct tr[data-mark]").length).toBe(4);
        // (as it opens the form has a price and no amount: its button asks for one)
        expect(doc.querySelector("#go")?.textContent).toBe("Enter an amount");
    });
    it("the one switch on: margin, lending, stops and the rate are there", async () => {
        const doc = await page("stage2=on");
        expect(texts(doc, "#mode button")).toEqual(["Price", "Depth", "Rate", "Pool"]);
        expect(texts(doc, ".types button")).toEqual(["Limit", "Market", "Stop"]);
        await fold(doc);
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
        // Under the minimum of that price: the button says it while it is typed, and is off for as long. Nothing stands under it.
        const go = doc.querySelector("#go") as HTMLButtonElement;
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.001");
        expect([go.textContent, doc.querySelector("#msg")?.textContent, go.disabled]).toEqual(["Minimum 0.001224 BTC", "", true]);
        await type(doc.querySelector("#amount") as HTMLInputElement, "0.01");
        expect([go.textContent, doc.querySelector("#msg")?.textContent, go.disabled]).toEqual(["Buy BTC", "", false]);
        expect(doc.querySelector("#est")?.textContent).toBe("638.2813 USD");
    });
    it("a market order is held by the exchange's least alone, and the button says that figure: what a limit order's minimum would refuse is sold; under the least, the minimum of the token paid with is the off button's words and nothing is sent", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        const press = (selector: string) => act(async () => (doc.querySelector(selector) as HTMLButtonElement).click());
        const said = (selector: string) => doc.querySelector(selector)?.textContent ?? "";
        const amount = doc.querySelector("#amount") as HTMLInputElement, btc = async () => (await first(mock.balances([3])))[0].spot; // prettier-ignore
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
    it("an order with a time says the app cancels it then, in the contract's words; the person withdraws that on the open order and the row asks", async () => {
        const doc = await page("");
        const when = (id: string) => doc.querySelector(`#acct [data-expires="${id}"]`) as HTMLButtonElement;
        // (the dummy's order 9102 has a time and the person's permission; 9101 has no time)
        // Its time is 21 Dec 2026 15:30 UTC: on this device, the 22nd at 5:30. The row says the device's.
        expect(when("9102").textContent).toMatch(/^cancels at \D*\d.*while this app is open on one of your devices$/);
        expect(numbers(when("9102").textContent)).toEqual([5, 22, 30]);
        expect(numbers(when("9102").getAttribute("title"))).toEqual([5, 22, 30, 2026]);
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
        expect(when("9102").textContent).toMatch(/^asks at \D*\d/);
        expect(numbers(when("9102").textContent)).toEqual([5, 22, 30]);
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
            expect([doc.querySelector("#pair")?.textContent === "BTC/USD", rows(), note()]).toEqual([false, 2, null]);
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
            // answers the dummy's orders do not follow.
            const answer = vi.spyOn(hooks, "cancel_all");
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "a", refused: null, more: true });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, MORE, "Orders cancelled, more are still open"]);
            // The next answer says none is left: the note goes at once, before the list has moved.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "b", refused: null, more: false });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, null, "Orders cancelled"]);
            // An answer that says nothing of it (the plugin could not read) says nothing.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "c", refused: null });
            await press();
            expect([rows(), note(), toast()]).toEqual([4, null, "Orders cancelled"]);
            // Said again; then the orders it was said of go one by one: with the last of them the note goes.
            answer.mockResolvedValueOnce({ state: "APPLIED", id: "d", refused: null, more: true });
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
                const left = `${px.base(sell ? o.remaining : baseFloor(o.remaining, o.price))} ${tokenLabel(m.base, markets)}`;
                return [String(o.id), left, o.claimable > 0n ? `${amount(o.claimable, gets.precision, 6)} ${tokenLabel(gets, markets)}` : "—"];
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
        expect(doc.querySelector("#exp-does")?.textContent).toMatch(/^cancels at \D*\d.* while this app is open on one of your devices$/);
        expect(numbers(doc.querySelector("#exp-does")?.textContent)).toEqual([5, 18, 30, 2026]);
        // (the dummy's stop s311: a sell stop of this device, armed)
        expect(doc.querySelector('#acct [data-does="s311"]')?.textContent).toBe("sells when the price reaches 61,000.00while this app is open on this device");
        await act(async () => (doc.querySelectorAll(".types button")[2] as HTMLButtonElement).click());
        await type(doc.querySelector("#price") as HTMLInputElement, "61000");
        // (the form opens on Buy)
        expect(doc.querySelector("#stop-does")?.textContent).toBe("buys when the price reaches 61,000.00 while this app is open on this device");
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
    it("a press of Buy never does nothing: pressed before the plugin has read what is typed, the order typed is the one that leaves, or the form says why not: under the button what the press was answered, until the button says it itself", async () => {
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

        // Typed and pressed in one go: the form has no "Rests at" yet, and nothing against the order: the button is to press.
        await type(field("price"), "60000.5");
        await type(field("amount"), "0.01");
        expect([doc.querySelector("#rests"), ...says()]).toEqual([null, "Buy BTC", "", false]);
        await act(async () => go.click());
        // (while the press waits for the reading the button is off, and says what it does)
        expect([placed.length, readings.waiting > 0, ...says()]).toEqual([0, true, "Buy BTC", "", true]);
        await come();
        await gone();
        expect(says()).toEqual(["Enter an amount", "", true]);
        expect(placed.map((o) => [o.market, o.side, o.amount, o.kind])).toEqual([[1, "BUY", 10n ** BigInt(b.precision - 2), "STANDARD"]]);
        expect(placed[0].limit).toEqual(parsePrice("60000.5", b.precision, q.precision, "BUY"));
        expect(rows() - before).toBe(1);

        // What the plugin answers to the order is looked at, though it came after the press: more than she has is said, and
        // nothing leaves. (Nothing was said against it when it was pressed: no reading had come.)
        await type(field("price"), "60000.5");
        await type(field("amount"), "900000");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await act(async () => go.click());
        await come();
        // (The reading is there now: the button says it itself and is off. It is said in that one place.)
        expect([...says(), placed.length]).toEqual(["Not enough USD", "", true, 1]);

        // A price that is none, the plugin says, pressed before it has said so: the form says so. Nothing leaves.
        await type(field("amount"), "");
        await type(field("price"), "0");
        await type(field("amount"), "0.01");
        expect(says()).toEqual(["Buy BTC", "", false]);
        await act(async () => go.click());
        await come();
        expect([...says(), placed.length]).toEqual(["Enter a price", "", true, 1]);

        // A market order the same: pressed at once, it is sent at the worst price shown.
        await act(async () => (doc.querySelectorAll(".types button")[1] as HTMLButtonElement).click());
        await type(field("amount"), "0.01");
        await fold(doc);
        const worst = field("worst").value;
        expect(says()).toEqual(["Buy BTC", "", false]);
        await act(async () => go.click());
        await come();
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
        const has = async (token: number) => (await first(mock.balances([token])))[0].spot;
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
        // THE FIRST DIGIT: no reading has come and none was before it. The button is to press (a press would wait for the reading).
        await type(field("amount"), "9");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Buy BTC", "", false]);
        await come();
        expect(says()).toEqual(["Not enough USD", "", true]);
        // EACH DIGIT AFTER IT asks anew, and for a moment there is no reading: the button stays off, with the same words.
        for (const typed of ["90", "900", "9000", "90000", "900000"]) {
            await type(field("amount"), typed);
            expect([typed, readings.waiting > 0, ...says()]).toEqual([typed, true, "Not enough USD", "", true]);
            await come();
            expect([typed, ...says()]).toEqual([typed, "Not enough USD", "", true]);
        }
        // THE OTHER SIDE: what was said of the purchase is not said of the sale. Until its own reading has come, nothing is.
        await press(".sides .s");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Sell BTC", "", false]);
        await come();
        expect(says()).toEqual(["Not enough BTC", "", true]);
        // THE AMOUNT EMPTIED: the button asks for one, and nothing is kept for the amount typed next.
        await type(field("amount"), "");
        expect(says()).toEqual(["Enter an amount", "", true]);
        // (An amount of nothing is no amount: the button says so by itself, no reading is waited for.)
        await type(field("amount"), "0.0");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Enter an amount", "", true]);
        await type(field("amount"), "0.01");
        expect([readings.waiting > 0, ...says()]).toEqual([true, "Sell BTC", "", false]);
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
        expect(notOutside(["#price", "#amount", ".pct", "#total", "#avail", "#rests", "#est", "#go", "#msg"])).toEqual([]);
        // OPEN, a limit order: its kind with the (i), and its time.
        await press("#adv");
        expect([...foldShows(doc), box().hidden, notInside()]).toEqual(["Advanced", "true", "kind kindinfo expires", false, []]);
        expect(notOutside(["#price", "#amount", ".pct", "#total", "#avail", "#rests", "#est", "#go", "#msg"])).toEqual([]);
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
        expect([doc.querySelector("#pair")?.textContent === "BTC/USD", ...foldShows(doc)]).toEqual([false, "Advanced · Post only", "false", ""]);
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
        expect(doc.querySelector("#dlg h3")?.textContent).toBe("Deposit USD");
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
        await type(doc.querySelector("#d-amt") as HTMLInputElement, "12.5");
        expect(doc.querySelector("#d-max")).toBeNull();
        await act(async () => (doc.querySelector("#d-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([asked, doc.querySelector("#dlg #dmsg")?.textContent, doc.querySelectorAll("#dlg #dmsg button, #dlg #dmsg a").length]).toEqual([1, "The wallet is closed", 0]);
        // Allowed: the sheet stands as it was, with what is in the wallet where "Show" was.
        mock.request_read = allowed;
        await act(async () => (doc.querySelector("#d-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([doc.querySelector("#d-read"), doc.querySelector("#dlg #dmsg")?.textContent, (doc.querySelector("#d-amt") as HTMLInputElement).value]).toEqual([null, "", "12.5"]);
        expect(doc.querySelector("#d-max")?.textContent).toMatch(/USD$/);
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
    it("the first market of a network is made from the page: the person's tokens as the wallet lists them, paid in from the wallet with the market; three presses", async () => {
        const doc = await page("markets=none&show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const read = vi.spyOn(mock, "request_read"), make = vi.spyOn(mock, "create_market"), lists = vi.spyOn(mock, "wallet_tokens"); // prettier-ignore
        const primary = () => doc.querySelector("#dlg #ok") as HTMLButtonElement;
        const chosen = (id: string) => (doc.querySelector("#" + id) as HTMLSelectElement).value;
        let presses = 0;
        const press = async (button: HTMLButtonElement) => (presses++, await act(async () => button.click()));
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 200 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        // (The wallet's list is asked while a market is being made, and not before.)
        expect(lists).not.toHaveBeenCalled();
        await press(doc.querySelector("#firstmarket") as HTMLButtonElement);
        expect(lists).toHaveBeenCalledTimes(1);
        // Nothing at the exchange, and the wallet has not let this app read: the ONE thing to do is to show it.
        expect([primary().textContent, primary().disabled, texts(doc, "#m-base option"), doc.querySelector("#m-b"), doc.querySelector("#d-read")]).toEqual(["Show wallet", false, [], null, null]);
        await press(primary());
        await until(() => primary()?.textContent === "Create");
        expect(read).toHaveBeenCalledTimes(1);
        // The sheet stands, now with the person's tokens as the wallet lists them, the first two chosen, and what there is of each.
        expect([doc.querySelector("#dlg h3")?.textContent, texts(doc, "#m-base option"), chosen("m-base"), chosen("m-quote")]).toEqual(["New market", ["PSI", "USD", "BTC"], "1", "2"]);
        expect([doc.querySelector("#m-bmax")?.textContent, doc.querySelector("#m-qmax")?.textContent]).toEqual(["50,000 PSI", "82,000 USD"]);
        // More than there is: said, and nothing leaves. (A press that is refused; not one of the three.)
        await type(doc.querySelector("#m-b") as HTMLInputElement, "50000.0001");
        await type(doc.querySelector("#m-q") as HTMLInputElement, "250");
        await act(async () => primary().click());
        expect([doc.querySelector("#dlg #dmsg")?.textContent, make.mock.calls.length]).toEqual(["Not enough balance", 0]);
        await type(doc.querySelector("#m-b") as HTMLInputElement, "1000");
        await press(primary());
        await until(() => !doc.querySelector("#dlg"));
        expect(make.mock.calls).toEqual([[1, 2, 10_000_000n, 2_500_000n, 1000]]);
        expect(presses).toBe(3);
        // The market stands and is the one shown; what it took came out of the wallet, and nothing is left beside it.
        await until(() => doc.querySelector("#pair")?.textContent === "PSI/USD");
        expect(doc.querySelector("#pair")?.textContent).toBe("PSI/USD");
        expect((await first(mock.balances([1, 2]))).map((b) => [b.wallet, b.spot])).toEqual([[490_000_000n, 0n], [817_500_000n, 0n]]); // prettier-ignore
    });
    it("a new market's tokens are the wallet's and the exchange's together, and what there is of one is both; a wallet not shown is offered beside what the exchange holds", async () => {
        const open = async (query: string) => {
            const doc = await page(query);
            await act(async () => (doc.querySelector("#pick") as HTMLButtonElement).click());
            await act(async () => (doc.querySelector("#newmk") as HTMLButtonElement).click());
            return doc;
        };
        let doc = await open("");
        // (What the exchange holds first, in its order: USD 25,000 there and 82,000 in the wallet.)
        expect([doc.querySelector("#dlg #ok")?.textContent, (doc.querySelector("#m-base") as HTMLSelectElement).value, doc.querySelector("#m-bmax")?.textContent, doc.querySelector("#d-read")]).toEqual(["Create", "2", "107,000 USD", null]);
        // An amount the exchange balance alone does not hold is taken: what it lacks comes from the wallet.
        const made = vi.spyOn((globalThis as unknown as { exMock: Dummy }).exMock, "create_market");
        await act(async () => {
            const quote = doc.querySelector("#m-quote") as HTMLSelectElement;
            quote.value = "1";
            quote.dispatchEvent(new Event("change", { bubbles: true }));
        });
        await type(doc.querySelector("#m-b") as HTMLInputElement, "30000");
        await type(doc.querySelector("#m-q") as HTMLInputElement, "100");
        await act(async () => (doc.querySelector("#dlg #ok") as HTMLButtonElement).click());
        expect([doc.querySelector("#dlg #dmsg")?.textContent, made.mock.calls]).toEqual(["", [[2, 1, 300_000_000n, 1_000_000n, 1000]]]);
        await act(async () => root?.unmount());

        // THE WALLET NOT SHOWN, but two tokens at the exchange: a market can be made of those, and Show is beside them.
        doc = await open("show=nowallet");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const read = vi.spyOn(mock, "request_read");
        expect([doc.querySelector("#dlg #ok")?.textContent, doc.querySelector("#m-bmax")?.textContent, read.mock.calls.length]).toEqual(["Create", "25,000 USD", 0]);
        await act(async () => (doc.querySelector("#d-read") as HTMLButtonElement).click());
        await act(async () => new Promise((r) => setTimeout(r, 0)));
        expect([read.mock.calls.length, doc.querySelector("#d-read"), doc.querySelector("#m-bmax")?.textContent, doc.querySelector("#dlg h3")?.textContent]).toEqual([1, null, "107,000 USD", "New market"]);
    });
    it("two tokens that differ in places and in worth (4 and 8; 0.0000075 of the second pays for one of the first): a price has the places that say it, an amount its own token's, to the last", async () => {
        const doc = await page("");
        const mock = (globalThis as unknown as { exMock: Dummy }).exMock;
        const until = async (done: () => boolean) => {
            for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
        };
        const press = (selector: string) => act(async () => (doc.querySelector(selector) as HTMLButtonElement).click());
        const choose = (id: string, value: string) => act(async () => {
            const select = doc.querySelector("#" + id) as HTMLSelectElement;
            select.value = value;
            select.dispatchEvent(new Event("change", { bubbles: true }));
        }); // prettier-ignore
        const said = (selector: string) => doc.querySelector(selector)?.textContent ?? "";
        // PSI has 4 places and BTC 8. A pool of 40,000 PSI and 0.3 BTC: one PSI is 0.0000075 BTC.
        const make = async (quote: string, amount: string, fee: string, pair: string) => {
            await press("#pick");
            await press("#newmk");
            await choose("m-base", "1");
            await choose("m-quote", quote);
            await type(doc.querySelector("#m-b") as HTMLInputElement, "20000");
            await type(doc.querySelector("#m-q") as HTMLInputElement, amount);
            await type(doc.querySelector("#m-fee") as HTMLInputElement, fee);
            await press("#dlg #ok");
            await until(() => !doc.querySelector("#dlg") && said("#pair") === pair && said("#feestat") === fee + "%");
            expect([said("#pair"), said("#feestat")]).toEqual([pair, fee + "%"]);
        };
        await make("3", "0.15", "0.30", "PSI/BTC");
        // THE PRICE: four digits that say something (five places would make 0.00001 of it), and the pool's size in BTC is not "0".
        expect([said("#last"), said("#poolstat")]).toEqual(["0.000007500", "0.3 BTC"]);
        // A PRICE IS TYPED WHOLE, and the form answers with where it rests.
        await type(doc.querySelector("#price") as HTMLInputElement, "0.000007123");
        expect((doc.querySelector("#price") as HTMLInputElement).value).toBe("0.000007123");
        await until(() => !!doc.querySelector("#rests"));
        expect(said("#rests")).toMatch(/^0\.0000071\d+$/);
        // A BUY OF 3 PSI AT THE MARKET would pay 0.0000225 BTC: under the exchange's least (10,000 of BTC's smallest units, fee
        // included). The button says that least, in BTC, while the amount is typed, and is off: nothing is sent.
        const before = (await first(mock.balances([3])))[0].spot;
        const go = doc.querySelector("#go") as HTMLButtonElement, sent = vi.spyOn(mock, "take"); // prettier-ignore
        await press(".types button:nth-child(2)");
        await type(doc.querySelector("#amount") as HTMLInputElement, "3");
        await until(() => go.disabled);
        expect([said("#go"), said("#msg"), go.disabled]).toEqual(["Minimum 0.0001 BTC", "", true]);
        await press("#go");
        expect([said("#go"), sent.mock.calls.length, (await first(mock.balances([3])))[0].spot]).toEqual(["Minimum 0.0001 BTC", 0, before]);
        // A BUY OF 30 PSI costs some 0.000226 BTC with its fee: what is left is read to the last place.
        await type(doc.querySelector("#amount") as HTMLInputElement, "30");
        await until(() => /\d/.test(said("#est")) && !go.disabled);
        expect([said("#est"), said("#go"), said("#msg")]).toEqual([expect.stringMatching(/^≈ 0\.000226\d* BTC$/), "Buy PSI", ""]);
        await press("#go");
        await until(() => said("#toast").startsWith("Bought"));
        const after = (await first(mock.balances([3])))[0].spot;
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
        await make("2", "0.3", "0.40", "PSI/USD");
        expect(said("#last")).toBe("0.00001500");
        await press(".types button:nth-child(1)");
        // (The form's own price, where the person has typed none for this market: the market's, with its digits.)
        expect((doc.querySelector("#price") as HTMLInputElement).value).toBe("0.000015");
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
