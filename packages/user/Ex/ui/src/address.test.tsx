// @vitest-environment happy-dom
// THE ADDRESS SAYS THE VIEW (lib/address.ts): read as the page starts, written at each move of the person's with an
// entry of the tab's history, read again at Back and Forward, said truly in place where it named what is not there.
// The page is the mock-up's, over the dummy hooks; a tab's history here is the DOM's own.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Dummy } from "./hooks-dummy";
import { type View, searchOf, viewOf } from "./lib/address";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
/** The page loaded at an address: `search` whole, as a tab loads it (a reload is the page loaded at the address it was at). */
async function load(search: string) {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/" + search);
    vi.resetModules();
    const { App } = await import("./app");
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    return document;
}
const page = (query: string) => load("?tick=off&" + query);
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
const type = async (input: HTMLInputElement, text: string) => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const pressed = (doc: Document, group: string) => doc.querySelector(`${group} [aria-pressed="true"]`)?.textContent?.replace(/\d+$/, "").trim() ?? null;
/**
 * WHAT IS SHOWN, as a person sees it: the market (the Details' line says its number), the account's tab that is
 * pressed, what the chart shows, the form (margin or spot), and whether the form offers Spot / Margin at all.
 */
const shown = (doc: Document) => ({
    market: Number(/^market (\d+) /.exec(doc.querySelector("#detailtext")?.textContent ?? "")?.[1] ?? 0),
    atab: pressed(doc, "#atabs"),
    chart: pressed(doc, "#chart #mode"),
    form: doc.querySelector("#form")?.getAttribute("data-mode") ?? "spot",
    offered: !!doc.querySelector("#form #modes"),
});
/** The page is drawn: its form and the account's tabs stand, and the plugin has said of the market's margin (the form offers Spot / Margin, or it is known not to). */
const drawn = (doc: Document, offered: boolean) => until("the page", () => !!doc.querySelector("#form #go") && !!doc.querySelector("#atabs [aria-pressed]") && !!doc.querySelector("#detailtext") && !!doc.querySelector("#form #modes") === offered);
const here = () => location.search;
const USUAL: View = { market: null, ntab: "chart", atab: "orders", chart: "price", form: null };

describe("an address and the view it names (the two functions the page reads and writes it with)", () => {
    it("each of the five keys is read; what is not named is the usual; what is named as nothing that is, is the usual too", () => {
        expect(viewOf("?market=2&tab=order&atab=balances&view=depth&form=margin")).toEqual({ market: 2, ntab: "order", atab: "balances", chart: "depth", form: "MARGIN" });
        expect(viewOf("?form=spot&atab=pool&view=pool&tab=account&market=10")).toEqual({ market: 10, ntab: "account", atab: "pool", chart: "pool", form: "SPOT" });
        expect([viewOf(""), viewOf("?tick=off&margin=long&scheme=dark")]).toEqual([USUAL, USUAL]);
        expect(viewOf("?market=two&tab=zz&atab=&view=rate&form=1")).toEqual(USUAL);
        expect(viewOf("?market=-1").market).toBe(null);
    });
    it("a view is written as its keys, one at its usual value left out, every other key of the address as it stands and where it stood; keys to be dropped are", () => {
        const kept = "?tick=off&margin=long&scheme=dark";
        expect(searchOf(kept, { market: 2, ntab: "order", atab: "positions", chart: "depth", form: "SPOT" })).toBe(kept + "&market=2&tab=order&atab=positions&view=depth&form=spot");
        expect(searchOf(kept + "&market=2&tab=order&atab=positions&view=depth&form=spot", USUAL)).toBe(kept);
        expect(searchOf("?market=2&x=1&form=spot", { ...USUAL, market: 3, form: "MARGIN" })).toBe("?market=3&x=1&form=margin");
        expect([searchOf("", USUAL), searchOf("?atab=orders&tab=chart&view=price", USUAL)]).toEqual(["", ""]);
        expect(searchOf("?sheet=transfer&dir=out&market=1&place=spot&token=2&x=1", { ...USUAL, market: 1 }, ["sheet", "dir", "place", "token"])).toBe("?market=1&x=1");
        // (what is written is read back as it was)
        const all: View = { market: 7, ntab: "trades", atab: "history", chart: "pool", form: "MARGIN" };
        expect(viewOf(searchOf("?a=b", all))).toEqual(all);
    });
});

describe("a person's move writes the address and adds an entry of the tab's history", () => {
    it("an account tab, what the chart shows, Spot and Margin, a market chosen: after each the address names the whole view, the market with it, and the tab's history is one entry longer; a press on what is shown already adds none", async () => {
        const doc = await page("margin=long");
        await drawn(doc, true);
        await until("the margin form", () => shown(doc).form === "margin");
        const base = "?tick=off&margin=long", entries = history.length; // prettier-ignore
        // (as loaded: nothing is written by a page whose address names only what is)
        expect([here(), shown(doc)]).toEqual([base, { market: 1, atab: "Open orders", chart: "Price", form: "margin", offered: true }]);
        await press(doc, '#atabs [data-atab="balances"]');
        expect([here(), history.length - entries, shown(doc).atab]).toEqual([base + "&market=1&atab=balances", 1, "Balances"]);
        await press(doc, '#atabs [data-atab="balances"]');
        expect([here(), history.length - entries]).toEqual([base + "&market=1&atab=balances", 1]);
        await press(doc, "#chart #mode button:nth-child(2)");
        expect([here(), history.length - entries, shown(doc).chart]).toEqual([base + "&market=1&atab=balances&view=depth", 2, "Depth"]);
        await press(doc, "#form #modes button:first-child");
        await until("the spot form", () => shown(doc).form === "spot");
        expect([here(), history.length - entries]).toEqual([base + "&market=1&atab=balances&view=depth&form=spot", 3]);
        await press(doc, "#form #modes button:nth-child(2)");
        await until("the margin form", () => shown(doc).form === "margin");
        expect([here(), history.length - entries]).toEqual([base + "&market=1&atab=balances&view=depth&form=margin", 4]);
        await press(doc, "#pick");
        await press(doc, '#picker [data-mk="2"]');
        // (market 2's margin is closed: the move's entry is said truly in place, the Spot form, and is still one entry)
        await until("market 2, its address said truly", () => shown(doc).market === 2 && !here().includes("form="));
        expect([here(), history.length - entries, shown(doc).form, shown(doc).offered]).toEqual([base + "&market=2&atab=balances&view=depth", 5, "spot", false]);
    });
    it("the form a person chose goes with them to another market and back: Spot chosen where the page opens on Margin is Spot still, and the address says so at each market", async () => {
        const doc = await page("margin=long");
        await drawn(doc, true);
        await until("the margin form", () => shown(doc).form === "margin");
        await press(doc, "#form #modes button:first-child");
        await until("the spot form", () => shown(doc).form === "spot");
        const entries = history.length;
        await press(doc, "#pick");
        await press(doc, '#picker [data-mk="2"]');
        await until("market 2", () => shown(doc).market === 2);
        expect([here(), history.length - entries]).toEqual(["?tick=off&margin=long&market=2&form=spot", 1]);
        await press(doc, "#pick");
        await press(doc, '#picker [data-mk="1"]');
        await until("market 1", () => shown(doc).market === 1 && shown(doc).offered);
        expect([here(), history.length - entries, shown(doc).form]).toEqual(["?tick=off&margin=long&market=1&form=spot", 2, "spot"]);
    });
    it("where the address names no form: the sample page of a margin state opens on Margin, a network's page on Spot with Margin offered; `form=margin` opens a network's page on Margin", async () => {
        let doc = await page("margin=long&flags=network");
        await drawn(doc, true);
        expect([here(), shown(doc).form]).toEqual(["?tick=off&margin=long&flags=network", "spot"]);
        doc = await page("margin=long&flags=network&form=margin");
        await drawn(doc, true);
        await until("the margin form", () => shown(doc).form === "margin");
        expect(here()).toBe("?tick=off&margin=long&flags=network&form=margin");
    });
    it("where the page is narrow, a section's tab is a move too", async () => {
        const doc = await page("stage2=on");
        await drawn(doc, false);
        const entries = history.length;
        await press(doc, '#ntabs [data-ntab="account"]');
        expect([here(), history.length - entries, doc.querySelector("#app")?.getAttribute("data-ntab")]).toEqual(["?tick=off&stage2=on&market=1&tab=account", 1, "account"]);
    });
});

describe("the address loaded again, and Back and Forward", () => {
    it("the address a person moved to, loaded anew, shows the view they were at: market, account tab, chart, form", async () => {
        let doc = await page("margin=long");
        await drawn(doc, true);
        await press(doc, '#atabs [data-atab="positions"]');
        await press(doc, "#chart #mode button:nth-child(3)");
        await press(doc, "#form #modes button:first-child");
        await until("the spot form", () => shown(doc).form === "spot");
        const at = here(), was = shown(doc); // prettier-ignore
        expect(was).toEqual({ market: 1, atab: "Positions", chart: "Pool", form: "spot", offered: true });
        doc = await load(at);
        await drawn(doc, true);
        expect([here(), shown(doc)]).toEqual([at, was]);
    });
    it("Back shows the view before the move and Forward the one after it: the page follows the address it is told (as the tab's Back does it, and as Home's dock does: the address written in place, then `popstate`), is not loaded again, and writes nothing", async () => {
        const doc = await page("margin=long");
        await drawn(doc, true);
        const places = [here()];
        await press(doc, '#atabs [data-atab="balances"]');
        places.push(here());
        await press(doc, "#form #modes button:first-child");
        await until("the spot form", () => shown(doc).form === "spot");
        places.push(here());
        const entries = history.length, page0 = doc.querySelector("#app"); // prettier-ignore
        const told = async (place: string) => {
            await act(async () => {
                history.replaceState(null, "", "/" + place);
                window.dispatchEvent(new PopStateEvent("popstate", { state: null }));
            });
        };
        await told(places[1]);
        await until("the margin form again", () => shown(doc).form === "margin");
        expect([here(), shown(doc).atab, shown(doc).form]).toEqual([places[1], "Balances", "margin"]);
        await told(places[0]);
        expect([here(), shown(doc).atab, shown(doc).form]).toEqual([places[0], "Open orders", "margin"]);
        await told(places[2]);
        await until("the spot form again", () => shown(doc).form === "spot");
        expect([here(), shown(doc).atab]).toEqual([places[2], "Balances"]);
        // (the same document all along, and no entry of the page's own while it was told)
        expect([doc.querySelector("#app") === page0, history.length - entries]).toEqual([true, 0]);
    });
});

describe("an address that names what is not there is said truly in place: the nearest thing that is, shown; no entry added", () => {
    it("a market the network has not: its first market is shown, and the address names none", async () => {
        const entries = history.length;
        const doc = await page("market=99&atab=balances");
        await drawn(doc, false);
        await until("the address said truly", () => here() === "?tick=off&atab=balances");
        expect([shown(doc).market, shown(doc).atab, history.length - entries]).toEqual([1, "Balances", 0]);
    });
    it("Margin in a market whose margin is closed: the Spot form, no switch, and the address names no form; in the market whose margin is open the address is left as it is", async () => {
        const entries = history.length;
        let doc = await page("margin=long&market=2&form=margin");
        await drawn(doc, false);
        await until("the address said truly", () => here() === "?tick=off&margin=long&market=2");
        expect([shown(doc).form, history.length - entries]).toEqual(["spot", 0]);
        doc = await page("margin=long&market=1&form=margin");
        await drawn(doc, true);
        expect([here(), shown(doc).form]).toEqual(["?tick=off&margin=long&market=1&form=margin", "margin"]);
    });
    it("a tab this network does not offer (Lending with a network's flags; Positions where the page has no margin): the open orders, and the address names no tab", async () => {
        const entries = history.length;
        for (const [query, said] of [["flags=network&atab=lending", "?tick=off&flags=network"], ["stage2=on&atab=positions", "?tick=off&stage2=on"]]) {
            const doc = await page(query);
            await drawn(doc, false);
            await until("the address said truly: " + query, () => here() === said);
            expect([query, shown(doc).atab]).toEqual([query, "Open orders"]);
        }
        expect(history.length - entries).toBe(0);
        // (and a tab the page does offer is left where it is: Lending with the lending switch)
        const doc = await page("stage2=on&atab=lending");
        await drawn(doc, false);
        expect([here(), shown(doc).atab]).toEqual(["?tick=off&stage2=on&atab=lending", "Lending"]);
    });
    it("a key that names nothing (a tab, a chart, a market that is no number, a form that is none) is taken out as the page starts; a key at its usual value is too", async () => {
        const entries = history.length;
        const doc = await page("tab=zz&view=rate&market=two&form=1&atab=orders&scheme=dark");
        await drawn(doc, false);
        expect([here(), history.length - entries]).toEqual(["?tick=off&scheme=dark", 0]);
    });
});

describe("what is no place writes nothing", () => {
    it("what is typed in the form, and a dialog opened and left: the address and the tab's history are as they were", async () => {
        const doc = await page("margin=long&market=1");
        await drawn(doc, true);
        await until("the margin form", () => shown(doc).form === "margin");
        const at = here(), entries = history.length; // prettier-ignore
        await type(doc.querySelector("#form #amount") as HTMLInputElement, "0.25");
        await type(doc.querySelector("#form #price") as HTMLInputElement, "64000");
        expect([(doc.querySelector("#form #amount") as HTMLInputElement).value, here(), history.length - entries]).toEqual(["0.25", at, 0]);
        await press(doc, "#form .types #mmove");
        await until("the Transfer dialog", () => !!doc.querySelector("#dlg #mv-amt"));
        await type(doc.querySelector("#dlg #mv-amt") as HTMLInputElement, "1");
        expect([here(), history.length - entries]).toEqual([at, 0]);
        await press(doc, "#dlg .foot .ghost");
        await until("the dialog gone", () => !doc.querySelector("#dlg"));
        expect([here(), history.length - entries]).toEqual([at, 0]);
    });
    it("an address that asks for the Transfer dialog: it opens once, the ask leaves the address in place, and the address loaded anew shows the view without it", async () => {
        const entries = history.length;
        let doc = await page("margin=long&market=1&sheet=transfer&dir=out&place=spot&token=2");
        await until("the Transfer dialog", () => !!doc.querySelector("#dlg #mv-amt"));
        expect([doc.querySelector("#dlg #mv")?.getAttribute("data-from"), doc.querySelector("#dlg #mv")?.getAttribute("data-to")]).toEqual(["MARGIN", "SPOT"]);
        expect([here(), history.length - entries]).toEqual(["?tick=off&margin=long&market=1", 0]);
        doc = await load(here());
        await drawn(doc, true);
        expect([here(), doc.querySelector("#dlg")]).toEqual(["?tick=off&margin=long&market=1", null]);
    });
    it("an address that asks for the Transfer dialog of a market whose margin is closed: no dialog, and the ask leaves the address", async () => {
        const entries = history.length;
        const doc = await page("margin=long&market=2&sheet=transfer&dir=out&place=spot&token=2&atab=balances");
        await drawn(doc, false);
        await until("the address said truly", () => here() === "?tick=off&margin=long&market=2&atab=balances");
        expect([doc.querySelector("#dlg"), shown(doc).atab, history.length - entries]).toEqual([null, "Balances", 0]);
    });
    it("an address that asks for the New market dialog: the same", async () => {
        const entries = history.length;
        const doc = await page("sheet=new&shares=1&amount=2&atab=pool");
        await until("the New market dialog", () => !!doc.querySelector("#dlg #m-base"));
        expect([here(), history.length - entries]).toEqual(["?tick=off&atab=pool", 0]);
    });
});

describe("a press on an open order shows it on its market's depth chart: one move", () => {
    it("the address names the order's market and the depth chart, with one entry more; the press that takes the mark off is no move", async () => {
        const doc = await page("market=1");
        await drawn(doc, false);
        await until("the open orders", () => !!doc.querySelector("#acct tr[data-mark]"));
        const entries = history.length;
        await press(doc, "#acct tr[data-mark]");
        await until("the depth chart", () => shown(doc).chart === "Depth");
        expect([here(), history.length - entries, doc.querySelector("#acct tr[data-mark]")?.getAttribute("aria-pressed")]).toEqual([`?tick=off&market=${shown(doc).market}&view=depth`, 1, "true"]);
        await press(doc, "#acct tr[data-mark]");
        expect([here(), history.length - entries, doc.querySelector("#acct tr[data-mark]")?.getAttribute("aria-pressed")]).toEqual([`?tick=off&market=${shown(doc).market}&view=depth`, 1, "false"]);
    });
});

describe("where a press that sent something took the person is a move too", () => {
    it("a market made: the page shows it, the address names it, one entry is added (the dialog's own ask had left the address in place)", async () => {
        const doc = await page("sheet=new");
        await until("the New market dialog", () => !!doc.querySelector("#dlg #m-b"));
        expect(here()).toBe("?tick=off");
        const entries = history.length, made = vi.spyOn(mock(), "create_market"); // prettier-ignore
        await type(doc.querySelector("#dlg #m-b") as HTMLInputElement, "500");
        await type(doc.querySelector("#dlg #m-q") as HTMLInputElement, "0.25");
        await until("Create on", () => !(doc.querySelector("#dlg #ok") as HTMLButtonElement).disabled);
        await press(doc, "#dlg #ok");
        await until("the market made, shown", () => !doc.querySelector("#dlg") && shown(doc).market > 1 && here().includes("market="));
        expect([made.mock.calls.length, here(), history.length - entries]).toEqual([1, `?tick=off&market=${shown(doc).market}`, 1]);
    });
    it("an order that rests, placed from another tab: the open orders are shown, the address names them, one entry is added; told the place before, the page shows the tab they were at", async () => {
        const doc = await page("market=1&atab=balances");
        await drawn(doc, false);
        expect(shown(doc).atab).toBe("Balances");
        const entries = history.length, placed = vi.spyOn(mock(), "place_limit"); // prettier-ignore
        await type(doc.querySelector("#form #price") as HTMLInputElement, "60000");
        await type(doc.querySelector("#form #amount") as HTMLInputElement, "0.01");
        await until("the form's button on", () => !(doc.querySelector("#form #go") as HTMLButtonElement).disabled);
        await press(doc, "#form #go");
        await until("the open orders", () => shown(doc).atab === "Open orders");
        expect([placed.mock.calls.length, here(), history.length - entries]).toEqual([1, "?tick=off&market=1", 1]);
        await act(async () => {
            history.replaceState(null, "", "/?tick=off&market=1&atab=balances");
            window.dispatchEvent(new PopStateEvent("popstate", { state: null }));
        });
        expect(shown(doc).atab).toBe("Balances");
    });
});
