// @vitest-environment happy-dom
// THE MARGIN LEVEL'S BAR SAYS WHAT ITS PARTS ARE (the owner, 2026-12-21: "without tool tips I don't know what the green
// is, what the white line is, and what the full bar means ... clicking on it should bring up a guide that explains how
// to read it"). Each part has a tip with the person's own figure, and the row is a button that opens the guide: the
// same bar, larger, each part labelled where it stands. Every figure is one the page holds already (the plugin's level
// and forced-cover price of the position, its figure of the market); nothing is asked for the guide.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Position } from "./hooks";
import type { Dummy } from "./hooks-dummy";
import { first } from "./lib/history";
import { readRows } from "./lib/rows";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
/** `before`: with the dummy hooks made and nothing drawn yet. */
async function page(query: string, before?: (mock: Dummy) => void) {
    // (These are the tests of a MARKET's page, on the six sample markets: the address names the first market unless the test's own names one.)
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query + "&market=1&markets=few");
    vi.resetModules();
    const { App } = await import("./app");
    before?.(mock());
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    await act(async () => new Promise((r) => setTimeout(r, 30)));
    return document;
}
afterEach(async () => {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    document.body.innerHTML = "";
    root = null;
});
const mock = () => (globalThis as unknown as { exMock: Dummy }).exMock;
const until = async (what: string, done: () => boolean) => {
    for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
    if (!done()) throw new Error("never came: " + what);
};
const el = (selector: string) => document.querySelector(selector) as HTMLElement | null;
const press = (selector: string) => act(async () => el(selector)!.click());
const text = (selector: string) => el(selector)?.textContent ?? null;
const there = (selector: string) => !!el(selector);
const attr = (selector: string, name: string) => el(selector)?.getAttribute(name) ?? null;
const style = (selector: string, name: "width" | "left") => el(selector)?.style[name] ?? null;
/** Keys typed into a field, as the page hears them. */
const key = (selector: string, typed: string) =>
    act(async () => {
        const field = el(selector) as HTMLInputElement;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, typed);
        field.dispatchEvent(new Event("input", { bubbles: true }));
    });
/** A level as it is written: two places, never rounded up (the test's own writing of it). */
const written = (ppm: number) => (Math.floor(ppm / 1e4 + 1e-6) / 100).toFixed(2) + "x";
/** What a pointer resting on each part of a bar is told. */
const tips = (bar: string) => ({ fill: attr(`${bar} .lb i`, "title"), line: attr(`${bar} .lb u`, "title"), from: attr(`${bar} .lb [data-end="from"]`, "title"), full: attr(`${bar} .lb [data-end="full"]`, "title"), figure: attr(`${bar} > b`, "title") });
/** The guide's labels, by the part each is of. */
const label = (part: string) => text(`#lguide [data-part="${part}"]`);
/** The person's own figures of the market shown, as the hooks say them. */
const figures = async () => {
    const owes = readRows(await first(mock().positions(1)))[0].owes!, market = (await first(mock().margin_market(1)))!; // prettier-ignore
    // (`fill`: how much of the bar that level fills, from 1.00x at its left end to 2.00x at its right)
    return { level: written(owes.level), needed: written(market.open_margin_ppm), fill: `${(owes.level - 1_000_000) / 10_000}%` };
};
const ROW = "#mhead .lvrow";

describe("the margin level's bar: each part says what it is", () => {
    it("the fill and the figure say the person's level now, the line what the market needs to borrow or withdraw, the left end the forced cover and the right end what a full bar stands for", async () => {
        await page("margin=long");
        const { level, needed } = await figures();
        expect([text("#mlevel > b"), needed]).toEqual([level, "1.25x"]);
        expect(tips("#mlevel")).toEqual({ fill: `Your level now: ${level}`, line: `${needed}: needed to borrow or withdraw`, from: "1.00x: forced cover", full: "2.00x or more", figure: `Your level now: ${level}` });
        // (a position's row in the Positions pane: the same, of its own bar)
        await page("margin=long&atab=positions");
        await until("the position", () => there("#positions .lvl"));
        expect(tips("#positions .lvl")).toEqual({ fill: `Your level now: ${level}`, line: `${needed}: needed to borrow or withdraw`, from: "1.00x: forced cover", full: "2.00x or more", figure: `Your level now: ${level}` });
    });
    it("the bar is empty at the level its left end names and full at the one its right end names, and over; the line stands at the market's figure", async () => {
        const { LevelBar } = await import("./components/margin");
        const drawn = async (ppm: number, needed: number) => {
            document.body.innerHTML = '<div id="root"></div>';
            root = createRoot(document.getElementById("root")!);
            await act(async () => root!.render(<LevelBar ppm={ppm} needed={needed} standing="ok" id="bar" />));
            const said = [style("#bar .lb i", "width"), style("#bar .lb u", "left"), attr("#bar .lb i", "title")];
            await act(async () => root!.unmount());
            return said;
        };
        expect(await drawn(1_000_000, 1_250_000)).toEqual(["0%", "25%", "Your level now: 1.00x"]);
        expect(await drawn(900_000, 1_250_000)).toEqual(["0%", "25%", "Your level now: 0.90x"]);
        expect(await drawn(1_590_000, 1_250_000)).toEqual(["59%", "25%", "Your level now: 1.59x"]);
        expect(await drawn(2_000_000, 1_500_000)).toEqual(["100%", "50%", "Your level now: 2.00x"]);
        expect(await drawn(3_700_000, 1_500_000)).toEqual(["100%", "50%", "Your level now: 3.70x"]);
        root = null;
    });
    it("the level an order would leave says that it is the level after, on its fill and its figure", async () => {
        await page("margin=long&side=buy&amount=0.01");
        await until("the order's lines", () => there("#mafter"));
        const after = text("#mafter > b");
        expect([/^\d+\.\d\dx$/.test(after ?? ""), after === text("#mlevel > b")]).toEqual([true, false]);
        expect([attr("#mafter .lb i", "title"), attr("#mafter > b", "title"), attr("#mlevel > b", "title")]).toEqual([`Level after: ${after}`, `Level after: ${after}`, `Your level now: ${text("#mlevel > b")}`]);
    });
    it("the level a part close would leave, and the one a transfer would leave, say that they are the level after; a Transfer with no amount keyed says the level now", async () => {
        await page("margin=long&atab=positions");
        await until("the position", () => there("#positions [data-close]"));
        await press("#positions [data-close]");
        await until("the close sheet", () => there("#dlg #c-part"));
        await press('#dlg #c-part [data-v="50"]');
        await until("the level a half close leaves", () => there("#c-after"));
        const left = text("#c-after > b");
        expect([/^\d+\.\d\dx$/.test(left ?? ""), attr("#c-after .lb i", "title"), attr("#c-after > b", "title")]).toEqual([true, `Level after: ${left}`, `Level after: ${left}`]);

        await page("margin=long&sheet=transfer&dir=in");
        await until("the transfer sheet", () => there("#mv-after"));
        const now = text("#mv-after > b");
        expect([now, attr("#mv-after > b", "title"), attr("#mv-after .lb i", "title")]).toEqual([text("#mlevel > b"), `Your level now: ${now}`, `Your level now: ${now}`]);
        await key("#mv-amt", "400");
        await until("the level the transfer leaves", () => text("#mv-after > b") !== now);
        const then = text("#mv-after > b");
        expect([attr("#mv-after .lb i", "title"), attr("#mv-after > b", "title")]).toEqual([`Level after: ${then}`, `Level after: ${then}`]);
    });
    it("the line's figure is the market's own, as the plugin says it; where the plugin says none the line has no tip and the guide no label for it", async () => {
        const needs = (ppm: number) => (m: Dummy) => {
            const market = m.margin_market.bind(m);
            vi.spyOn(m, "margin_market").mockImplementation((id) => (tell) => market(id)((v, stamp) => tell(v && { ...v, open_margin_ppm: ppm }, stamp)));
        };
        await page("margin=long&guide=level", needs(1_500_000));
        expect([attr("#mlevel .lb u", "title"), label("line"), style('#lguide [data-part="line"]', "left"), style("#lguide .lb u", "left")]).toEqual(["1.50x: needed to borrow or withdraw", "1.50x needed to borrow or withdraw", "50%", "50%"]);
        await page("margin=long&guide=level", needs(0));
        expect([attr("#mlevel .lb u", "title"), there('#lguide [data-part="line"]'), label("from")]).toEqual([null, false, "1.00x forced cover"]);
    });
});

describe("the margin level's row is a button that opens the guide to its bar", () => {
    it("a button with a sign that it can be pressed; pressed, the guide: the same bar with each part labelled, the person's level now and the forced-cover price as the page says it", async () => {
        await page("margin=long");
        const { level, needed, fill } = await figures();
        expect([el(ROW)?.tagName, attr(ROW, "aria-expanded"), attr(ROW, "title"), there(`${ROW} .q`), there("#lguide")]).toEqual(["BUTTON", "false", "How to read this", true, false]);
        await press(ROW);
        expect([there("#lguide"), attr(ROW, "aria-expanded"), text("#lguide h3")]).toEqual([true, "true", "How to read this"]);
        expect([label("line"), label("from"), label("full"), label("fill")]).toEqual([`${needed} needed to borrow or withdraw`, "1.00x forced cover", "2.00x or more", `Your level now: ${level}`]);
        // (the same bar: its fill and its line where the row's are; the line's label stands at the line)
        expect([style("#mlevel .lb i", "width"), style("#lguide .lb i", "width"), style("#lguide .lb u", "left"), style('#lguide [data-part="line"]', "left")]).toEqual([fill, fill, "25%", "25%"]);
        // (the forced-cover price: the figure the form's own row says, written the same)
        expect([text("#mliqnow"), text('#lguide [data-part="cover"] b')]).toEqual(["≈ 42,200.00", "≈ 42,200.00"]);
        // (three marks on the bar; and the guide's own lines: what under the line means, how the forced cover is checked, what the level counts)
        expect([...document.querySelectorAll("#lguide .lgbar [data-part]")].map((e) => e.getAttribute("data-part"))).toEqual(["line", "from", "full"]);
        expect([label("under"), label("cover"), label("counts")]).toEqual([
            "Under the line: nothing can be taken out and no new loan is given. Only an order that pays the loan down is taken.",
            "Forced cover is checked at a slowed average price: in a fast move it can come a little before or after the bar shows. Liq. price ≈ 42,200.00",
            "The level counts what buying the whole loan back would cost (the fee, the forced-cover charge, a safety margin and the price that purchase would move), so it is lower than collateral divided by the loan.",
        ]);
        // (the level carried: the bar and the level's swatch in the colour of a level that holds)
        expect([attr("#lguide .lgbar", "data-standing"), el('#lguide [data-part="fill"] .sw')?.className, el('#lguide [data-part="under"] .sw')?.className]).toEqual(["ok", "sw ok", "sw warn"]);
    });
    it("it closes by its own close, by Escape and by a press outside it, the keys back on its row; a press inside it leaves it open", async () => {
        await page("margin=long");
        const onRow = () => document.activeElement === el(ROW);
        await press(ROW);
        expect(onRow()).toBe(false);
        await press("#lg-close");
        expect([there("#lguide"), attr(ROW, "aria-expanded"), onRow()]).toEqual([false, "false", true]);
        (document.activeElement as HTMLElement).blur();
        await press(ROW);
        // (Escape: the browser tells an open sheet that it is cancelled)
        await act(async () => void el("#lguide")!.dispatchEvent(new Event("cancel")));
        expect([there("#lguide"), onRow()]).toEqual([false, true]);
        (document.activeElement as HTMLElement).blur();
        await press(ROW);
        await press('#lguide [data-part="counts"]');
        await press("#lguide .lb");
        expect([there("#lguide"), onRow()]).toEqual([true, false]);
        // (outside it: a press that lands on the sheet's own backdrop)
        await press("#lguide");
        expect([there("#lguide"), onRow()]).toEqual([false, true]);
    });
    it("a level under the line: the row has no bar and opens the guide all the same, with the bar and the level's swatch in the colour of that", async () => {
        await page("margin=edge");
        const { level, fill } = await figures();
        expect([parseFloat(level) < 1.25 && parseFloat(level) > 1, text("#mlevel > b"), there("#mlevel .lb"), text("#mhead [data-under]"), el(ROW)?.tagName]).toEqual([true, level, false, "Under 1.25x", "BUTTON"]);
        await press(ROW);
        expect([label("fill"), attr("#lguide .lgbar", "data-standing"), el('#lguide [data-part="fill"] .sw')?.className, style("#lguide .lb i", "width")]).toEqual([`Your level now: ${level}`, "under", "sw warn", fill]);
    });
    it("a position's row in the Positions pane opens the guide with that position's figures", async () => {
        await page("margin=long&atab=positions");
        await until("the position", () => there("#positions .lvrow"));
        expect([el("#positions .lvrow")?.tagName, there("#positions .lvrow .q")]).toEqual(["BUTTON", true]);
        await press("#positions .lvrow");
        expect([label("fill"), text('#lguide [data-part="cover"] b')]).toEqual([`Your level now: ${text("#positions .lvl > b")}`, text("#positions [data-liq]")]);
    });
    it("where the plugin gives no forced-cover price the guide says none", async () => {
        await page("margin=long", (m) => {
            const positions = m.positions.bind(m);
            vi.spyOn(m, "positions").mockImplementation((market) => (tell) => positions(market)((rows, stamp) => tell(readRows(rows).map((p): Position => ({ ...p, owes: p.owes && { ...p.owes, at: null } })), stamp)));
        });
        await until("the row", () => there(ROW));
        expect(there("#mliqnow")).toBe(false);
        await press(ROW);
        expect([there('#lguide [data-part="cover"] b'), label("cover")]).toEqual([false, "Forced cover is checked at a slowed average price: in a fast move it can come a little before or after the bar shows."]);
    });
    it("the mock's address opens it as the page is drawn, and no other address does", async () => {
        await page("margin=long&guide=level");
        expect([there("#lguide"), attr(ROW, "aria-expanded")]).toEqual([true, "true"]);
        await page("margin=long");
        expect([there(ROW), there("#lguide")]).toEqual([true, false]);
    });
    it("nothing is asked for the guide: no query is opened by opening it", async () => {
        const calls = new Map<string, () => number>();
        await page("margin=long", (m) => {
            for (const name of Object.keys(m) as (keyof Dummy)[]) {
                if (typeof m[name] !== "function") continue;
                const spy = vi.spyOn(m as unknown as Record<string, (...args: unknown[]) => unknown>, name as string);
                calls.set(name as string, () => spy.mock.calls.length);
            }
        });
        const asked = () => [...calls].map(([name, count]) => `${name}:${count()}`).join(" ");
        const before = asked();
        expect(/positions:[1-9]/.test(before)).toBe(true);
        await press(ROW);
        expect([there("#lguide"), asked()]).toEqual([true, before]);
    });
});
