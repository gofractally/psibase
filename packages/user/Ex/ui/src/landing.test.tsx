// @vitest-environment happy-dom
// THE LANDING PAGE AND THE DOCS, drawn over the dummy hooks in a DOM without a browser: where an address leads, what a
// press on the exchange's name, a card and a door does, what somebody not signed in is shown and asked, that every
// claim has its source, and that the figures in the drawings are the example's (lib/example.ts, itself held to the
// exchange's own test files by lib/example.test.ts). What needs a window (widths, colours as drawn, Back and Forward
// of a real browser) is the walk's: e2e/ex-landing.mjs.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DOCS } from "./docs/contents";
import { SOURCES } from "./docs/sources";
import { AFTER_SALES, BEFORE_SALES, BOOK, DEAR, FALL, FEE_MOST_PPM, LEVEL, LONG, PAID, POOL, SALES, SHARES, SHORT, TESTED, TURN, interest, nextBit, price, priceOf, ratePath, sharesAt, standing } from "./lib/example";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
// (a test here opens the page anew at every address it speaks of, each time from the modules up: on a busy machine
// that is more than the usual five seconds for the tests that go through every page of the docs)
vi.setConfig({ testTimeout: 60_000 });
type Happy = { happyDOM: { setURL(url: string): void } };
type Hooks = { sign_in(): void };

let root: Root | null = null;
const setAddress = (address: string) => (window as unknown as Happy).happyDOM.setURL("https://ex.test/" + address);
/** The page at an address (its query and what follows `#`). `asked`: how often the page asked for somebody to be signed in. */
async function open(address: string) {
    // (the page that was open before is closed first: what it still heard would be drawn into nothing)
    await shut();
    setAddress(address);
    vi.resetModules();
    const { App } = await import("./app");
    const { hooks } = (await import("#hooks")) as unknown as { hooks: Hooks };
    const asked = vi.spyOn(hooks, "sign_in");
    document.documentElement.removeAttribute("data-scheme");
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    return { doc: document, asked };
}
async function shut() {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    root = null;
}
afterEach(shut);
const press = (el: Element | null | undefined) => {
    if (!el) throw new Error("nothing to press");
    return act(async () => (el as HTMLElement).click());
};
/** The browser's Back or Forward to an address: the address is the old one again and the page is told. */
const browserTo = (address: string) =>
    act(async () => {
        setAddress(address);
        window.dispatchEvent(new Event("popstate"));
    });
/** Where the page is, as a person sees it: the place, and what names it there. */
const at = (doc: Document) => {
    const place = doc.querySelector("#app")?.getAttribute("data-at") ?? (doc.querySelector("#strip") ? "market" : "nothing");
    const name = place === "market" ? doc.querySelector("#strip #pair")?.textContent : place === "docs" ? (doc.querySelector("article.doc h1")?.textContent ?? "contents") : place === "landing" ? doc.querySelector("#pitch h1")?.textContent : "";
    return `${place}: ${name}`;
}; // prettier-ignore
const LANDING = "landing: An exchange that does not pool your funds";
const SECTIONS = ["pitch", "markets", "who", "different", "how", "questions", "limits", "status"];
const text = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
/** THE BUTTONS THAT STAND OUT on the page: what it offers as the thing to do. (One at the most, on every first screen.) */
const buttons = (doc: Document) => [...doc.querySelectorAll("#app .primary, #app .first")].map((b) => [b.id, b.tagName, b.textContent]);

describe("where an address leads", () => {
    it("the root is the landing page and not a market: its pitch, every section, and one way into trading", async () => {
        const { doc } = await open("?tick=off");
        expect(at(doc)).toBe(LANDING);
        expect(doc.querySelector("#strip")).toBeNull();
        expect(SECTIONS.filter((id) => doc.getElementById(id))).toEqual(SECTIONS);
        // ONE primary action on the screen: into trading
        expect([...doc.querySelectorAll("#app .primary")].map((b) => [b.id, b.textContent])).toEqual([["trade", "Start trading"]]);
    });

    it("a market's address opens that market, written after # or in the query", async () => {
        const third = (await open("?tick=off#market=3")).doc;
        const pair3 = text(third.querySelector("#strip #pair"));
        expect(at(third)).toBe("market: " + pair3);
        const second = (await open("?tick=off&market=2")).doc;
        const pair2 = text(second.querySelector("#strip #pair"));
        expect(pair2).toBeTruthy();
        expect(pair2).not.toBe(pair3);
        expect(second.querySelector("#landing")).toBeNull();
    });

    it("an address that names a market the network does not have is the landing page", async () => {
        expect(at((await open("?tick=off#market=99999")).doc)).toBe(LANDING);
    });

    it("the way into trading opens the most traded market, and Back returns to the landing page", async () => {
        const { doc } = await open("?tick=off");
        const cards = [...doc.querySelectorAll("#landing #markets .card")].map((c) => c.getAttribute("data-mk"));
        await press(doc.querySelector("#trade"));
        expect(at(doc)).toMatch(/^market: ./);
        expect(cards).toContain(location.hash.replace("#market=", ""));
        await browserTo("?tick=off");
        expect(at(doc)).toBe(LANDING);
    });

    it("a network whose list was answered and is empty: the one button is New market, where Start trading stands, and it opens the sheet; under it the markets say that there are none, with no second button", async () => {
        const { doc, asked } = await open("?tick=off&markets=none");
        expect(at(doc)).toBe(LANDING);
        expect(buttons(doc)).toEqual([["firstmarket", "BUTTON", "New market"]]);
        expect(doc.querySelector("#pitch .acts")?.firstElementChild?.id).toBe("firstmarket");
        expect(doc.querySelector("#trade")).toBeNull();
        expect([text(doc.querySelector("#landing #markets #nomarkets")), doc.querySelectorAll("#landing #markets button").length, doc.querySelector("#groups")]).toEqual(["No markets", 0, null]);
        await press(doc.querySelector("#firstmarket"));
        expect([doc.querySelector("#dlg h3")?.textContent, asked.mock.calls.length]).toEqual(["New market", 0]);
    });

    it("a market's address on a network with no market is the landing page, with that one button", async () => {
        const { doc } = await open("?tick=off&markets=none&market=1");
        expect(at(doc)).toBe(LANDING);
        expect(buttons(doc)).toEqual([["firstmarket", "BUTTON", "New market"]]);
        expect(doc.querySelectorAll("#firstmarket, #nomarkets").length).toBe(2);
    });
});

describe("while the list of markets has not come", () => {
    type Held = { markets(first: number, after: string | null): (handler: (...answer: unknown[]) => void) => () => void };
    /** The page at an address, with the list's answer held back until `come` lets it through. */
    async function openHeld(address: string) {
        await shut();
        setAddress(address);
        vi.resetModules();
        const { App } = await import("./app");
        const { hooks } = (await import("#hooks")) as unknown as { hooks: Held };
        const real = hooks.markets.bind(hooks);
        let come = () => {};
        vi.spyOn(hooks, "markets").mockImplementation((first, after) => (handler) => {
            let stop = () => {};
            come = () => void (stop = real(first, after)(handler));
            return () => stop();
        });
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        return { doc: document, come: () => act(async () => come()) };
    }

    it("the landing page is whole, the cards' place is kept and the way into trading stands there and cannot be pressed yet; nothing says there is no market; then both are there", async () => {
        const { doc, come } = await openHeld("?tick=off");
        expect(at(doc)).toBe(LANDING);
        expect(SECTIONS.filter((id) => doc.getElementById(id))).toEqual(SECTIONS);
        expect(doc.querySelector("#landing #markets #groups")?.getAttribute("aria-busy")).toBe("true");
        expect(doc.querySelectorAll("#landing .card").length).toBe(0);
        expect(doc.querySelector("#nomarkets")).toBeNull();
        expect(doc.body.textContent).not.toMatch(/no markets/i);
        const way = () => { const a = doc.querySelector("#app .primary")!; return [a.id, a.textContent, a.getAttribute("aria-disabled"), a.getAttribute("href")]; }; // prettier-ignore
        expect(way()).toEqual(["trade", "Start trading", "true", null]);
        await press(doc.querySelector("#trade"));
        expect(at(doc)).toBe(LANDING);
        await come();
        expect(doc.querySelector("#landing #markets #groups")?.hasAttribute("aria-busy")).toBe(false);
        expect(doc.querySelectorAll("#landing .card").length).toBeGreaterThan(3);
        expect(way().slice(0, 3)).toEqual(["trade", "Start trading", null]);
        expect(way()[3]).toMatch(/^#market=\d+$/);
        await press(doc.querySelector("#trade"));
        expect(at(doc)).toMatch(/^market: ./);
    });

    it("a market's address and the list of all markets say nothing of the markets until it has, and then show them", async () => {
        const market = await openHeld("?tick=off#market=2");
        expect(market.doc.body.textContent).toBe("");
        await market.come();
        expect(at(market.doc)).toMatch(/^market: ./);
        const list = await openHeld("?tick=off#markets");
        expect(text(list.doc.querySelector("#app"))).toBe("ExchangeMarketsHow it works");
        await list.come();
        expect(list.doc.querySelectorAll("#app[data-at=markets] [data-mk]").length).toBeGreaterThan(3);
    });
});

describe("the exchange's name", () => {
    it("one press on it leads to the landing page from a market, from the list of all markets and from a page of the docs; the address says so and Back returns", async () => {
        for (const [address, was] of [["?tick=off#market=3", /^market: ./], ["?tick=off#markets", /^markets: /], ["?tick=off#doc=money", /^docs: Where your money is$/], ["?tick=off#docs", /^docs: contents$/]] as const) {
            const { doc } = await open(address);
            expect(at(doc)).toMatch(was);
            const name = doc.querySelectorAll("#brand");
            expect([name.length, text(name[0])]).toEqual([1, "Exchange"]);
            await press(name[0]);
            expect(at(doc)).toBe(LANDING);
            expect(location.hash).toBe("#home");
            await browserTo(address);
            expect(at(doc)).toMatch(was);
        }
    }); // prettier-ignore

    it("beside it, the list of all markets and the docs are entries of their own, each one press", async () => {
        const { doc } = await open("?tick=off");
        const entries = [...doc.querySelectorAll("#top nav a")];
        expect(entries.map(text)).toEqual(["Markets", "How it works"]);
        await press(entries[0]);
        expect(at(doc)).toMatch(/^markets: /);
        await press(doc.querySelectorAll("#top nav a")[1]);
        expect(at(doc)).toBe("docs: contents");
    });
});

describe("the top markets", () => {
    it("a card opens its market; its star makes a favourite and opens nothing", async () => {
        const direct = (await open("?tick=off#market=3")).doc;
        const pair = text(direct.querySelector("#strip #pair"));
        const { doc } = await open("?tick=off");
        // (a star the person may press: one that is not a favourite by itself)
        const star = doc.querySelector("#landing #markets .card .star:not([disabled])")!;
        const starred = star.closest(".card")!.getAttribute("data-mk"), was = star.getAttribute("aria-pressed"); // prettier-ignore
        await press(star);
        expect(at(doc)).toBe(LANDING);
        expect(doc.querySelector(`#landing #markets .card[data-mk="${starred}"] .star`)!.getAttribute("aria-pressed")).toBe(was === "true" ? "false" : "true");
        await press(doc.querySelector('#landing #markets .card[data-mk="3"] .open'));
        expect(at(doc)).toBe("market: " + pair);
        expect(location.hash).toBe("#market=3");
    });
});

describe("the markets where nothing answers their 24 hours or keeps a star (a network: the mock's ?flags=network)", () => {
    type Listed = { id: number; last: unknown; day: unknown; prev_close: unknown };
    /** The list of markets as the hooks answer it, by number. */
    const listed = async () => {
        const { hooks } = (await import("#hooks")) as unknown as { hooks: { markets(first: number, after: null): (handler: (list: Listed[]) => void) => () => void } };
        let all: Listed[] = [];
        await act(async () => hooks.markets(100, null)((list) => void (all = [...list].sort((x, y) => x.id - y.id)))());
        return all;
    };
    /** What a market's strip says of its day: the two words and the two figures. */
    const strip = (doc: Document) => {
        const volume = doc.querySelector("#strip #vol");
        return { word: text(doc.querySelector("#strip #today small")), change: text(doc.querySelector("#strip #chg")), since: doc.querySelector("#strip #today")?.getAttribute("title"), volumeWord: text(volume?.parentElement?.querySelector("small")), volume: text(volume) };
    };
    /** A figure as a card writes it ("9.63M", "471.2K", "1,052.5") or as the strip does ("9,631,388.48"), as a number. */
    const number = (s: string) => Number(s.replace(/,/g, "").replace(/[KMB]$/, "")) * ({ K: 1e3, M: 1e6, B: 1e9 }[s.slice(-1)] ?? 1);
    /** An amount with its token, apart. */
    const amount = (s: string | null | undefined) => { const [figure, ...token] = (s ?? "").split(" "); return { n: number(figure), token: token.join(" ") }; }; // prettier-ignore
    /**
     * A day's volume in a card or a row: THE STRIP'S FIGURE, WRITTEN SHORT. What the pointer shows (`title`) is the
     * strip's own writing of it, and the short writing is of that same amount, to the digits a short writing keeps
     * (one in two hundred at the most), and of the same token.
     */
    const volumeOf = (el: Element | null | undefined) => {
        const whole = el?.getAttribute("title"), short = amount(text(el)), said = amount(whole); // prettier-ignore
        expect(short.token).toBe(said.token);
        expect(Math.abs(short.n - said.n)).toBeLessThanOrEqual(said.n * 0.0051);
        return whole;
    };
    /** What a card says of its market's day. */
    const card = (el: Element) => {
        const volume = el.querySelector(".stat[data-day=volume]");
        return { word: text(el.querySelector(".day small")), change: text(el.querySelector(".day b")), since: el.querySelector(".day")?.getAttribute("title"), volumeWord: text(volume?.querySelector("small")), volume: volumeOf(volume?.querySelector("b")) };
    };
    /** What is of the 24 hours, of the 7 days or of a kept star, anywhere in a box: there is to be none. */
    const of24 = (el: Element) => ({ lines: el.querySelectorAll(".spark, .sparkbox, .sp").length, changes: el.querySelectorAll(".chg").length, stars: el.querySelectorAll(".star, .st").length, words: (el.textContent ?? "").match(/24h|7d|Trades|No trades yet|—/g) ?? [] });
    const NONE = { lines: 0, changes: 0, stars: 0, words: [] };

    it("a card says its market's day as the market's strip says it, the change and the volume in the strip's own words, with the price, the pool and the fee; it draws no line, no 24h, no dash and no star", async () => {
        const { doc } = await open("?tick=off&flags=network");
        const made = (await listed()).map((m) => m.id);
        const cards = () => [...doc.querySelectorAll("#landing #markets .card")];
        // (the eight made first; the way into trading opens the first of them)
        expect(cards().map((c) => Number(c.getAttribute("data-mk"))).sort((x, y) => x - y)).toEqual(made.slice(0, 8));
        expect(doc.querySelector("#trade")?.getAttribute("href")).toBe("#market=" + made[0]);
        expect(of24(doc.querySelector("#landing #markets")!)).toEqual(NONE);
        const said = cards().map((c) => {
            const stat = (name: string) => text([...c.querySelectorAll(".stat")].find((x) => x.querySelector("small")?.textContent === name)?.querySelector("b"));
            expect(text(c.querySelector(".px > b"))).toMatch(/^[\d.,]+$/);
            expect(stat("Pool")).toMatch(/^[\d.,]+[KMB]? \S/);
            expect(stat("Fee")).toMatch(/^[\d.]+%$/);
            expect([...c.querySelectorAll(".acts button")].map((b) => b.textContent)).toEqual(["Buy", "Sell"]);
            return [Number(c.getAttribute("data-mk")), card(c)] as const;
        });
        for (const [, day] of said) {
            expect([day.word, day.volumeWord]).toEqual(["Today", "Volume"]);
            expect(day.change).toMatch(/^(▲ \+|▼ -)\d+\.\d\d%$/);
            expect(day.volume).toMatch(/^[\d.,]+ \S/);
            expect(day.since).toMatch(/^Since \D*\d/);
        }
        // EACH CARD AGAINST ITS MARKET'S OWN STRIP
        for (const [id, day] of said) {
            await press(doc.querySelector(`#landing #markets .card[data-mk="${id}"] .open`));
            expect(at(doc)).toMatch(/^market: ./);
            expect(strip(doc)).toEqual(day);
            await press(doc.querySelector("#brand"));
        }
        // (they are not all one figure: the cards would say the same of every market otherwise)
        expect(new Set(said.map(([, d]) => d.change)).size).toBeGreaterThan(2);
        expect(new Set(said.map(([, d]) => d.volume)).size).toBeGreaterThan(2);
    });

    /** Which way a change is said to go, by the class its figure wears: up, down, or neither. */
    const way = (el: Element | null | undefined) => (el?.classList.contains("up") ? "up" : el?.classList.contains("down") ? "down" : "neither");
    /** The day's change of a market in each of its three places: its card, its row of the list, its strip. */
    const three = async (query: string, id: number) => {
        const { doc } = await open(`${query}#markets`);
        const el = doc.querySelector(`#app[data-at=markets] .card[data-mk="${id}"]`)!;
        const inCard = { drawn: !!el.querySelector(".day"), says: text(el.querySelector(".day b")), way: way(el.querySelector(".day b")), price: text(el.querySelector(".px")) ?? "" };
        await browserTo(`${query}#markets&list`);
        const cell = doc.querySelector(`#mklist tr[data-mk="${id}"] td[data-day=change]`), under = doc.querySelector(`#mklist tr[data-mk="${id}"] td.pr .show-n`); // prettier-ignore
        const inRow = { says: text(cell), way: way(cell?.querySelector("b")), narrow: text(under) };
        await press(doc.querySelector(`#mklist tr[data-mk="${id}"] .mkname`));
        const inStrip = { word: text(doc.querySelector("#strip #today small")), says: text(doc.querySelector("#strip #chg")), way: way(doc.querySelector("#strip #chg")), price: way(doc.querySelector("#strip #last")) };
        return { inCard, inRow, inStrip };
    };

    it("a market with no trade today says 0.00% against yesterday's close, with no arrow and no colour of a way, on its card, in its row and in its strip; its volume is 0", async () => {
        const { doc } = await open("?tick=off&flags=network#markets");
        const quiet = (await listed()).find((m) => m.last && m.prev_close && !m.day);
        expect(!!quiet).toBe(true);
        const el = doc.querySelector(`#app[data-at=markets] .card[data-mk="${quiet!.id}"]`)!;
        expect([card(el).word, card(el).volumeWord]).toEqual(["Today", "Volume"]);
        expect(card(el).volume).toMatch(/^0 \S/);
        expect(of24(el)).toEqual(NONE);
        const said = await three("?tick=off&flags=network", quiet!.id);
        expect(said.inCard).toMatchObject({ drawn: true, says: "0.00%", way: "neither" });
        expect(said.inRow).toEqual({ says: "0.00%", way: "neither", narrow: "0.00%" });
        expect(said.inStrip).toEqual({ word: "Today", says: "0.00%", way: "neither", price: "neither" });
    });

    it("a market with no price from before today, one never traded and one whose every trade is today's, says no change: no arrow, no percentage and no colour of a way; its card draws none, its row's place is empty, and its strip has a dash, the price in no colour of a way", async () => {
        // (the sample markets as young ones, ?candles=: every trade of theirs is today's, so none has a close to compare with)
        for (const [query, which] of [["?tick=off&flags=network", "never"], ["?tick=off&flags=network&candles=2", "today"]] as const) {
            await open(`${query}#markets`);
            const all = await listed();
            const m = which === "never" ? all.find((x) => !x.last) : all.find((x) => x.last && x.day && !x.prev_close);
            expect([which, !!m]).toEqual([which, true]);
            const said = await three(query, m!.id);
            expect([which, said.inCard.drawn, said.inCard.says]).toEqual([which, false, null]);
            expect(said.inCard.price).not.toMatch(/[▲▼%—]|Today/);
            expect([which, said.inRow]).toEqual([which, { says: "", way: "neither", narrow: "" }]);
            expect([which, said.inStrip]).toEqual([which, { word: "Today", says: "—", way: "neither", price: "neither" }]);
        }
    });

    it("a market that traded today above or below yesterday's close says so with an arrow, a sign and the colour of its way, the same on its card, in its row and in its strip, where the price wears that colour too", async () => {
        const { doc } = await open("?tick=off&flags=network#markets");
        const figures = [...doc.querySelectorAll("#app[data-at=markets] .card[data-mk]")].map((c) => [Number(c.getAttribute("data-mk")), text(c.querySelector(".day b")) ?? ""] as const);
        for (const [arrow, sign, goes] of [["▲", "+", "up"], ["▼", "-", "down"]] as const) {
            const found = figures.find(([, says]) => says.startsWith(arrow));
            expect([arrow, !!found]).toEqual([arrow, true]);
            const said = await three("?tick=off&flags=network", found![0]);
            expect(said.inCard.says).toMatch(new RegExp(`^${arrow} \\${sign}\\d+\\.\\d\\d%$`));
            expect(Number(said.inCard.says!.replace(/[^\d.]/g, ""))).toBeGreaterThan(0);
            expect([said.inCard.way, said.inRow, said.inStrip]).toEqual([goes, { says: said.inCard.says, way: goes, narrow: said.inCard.says }, { word: "Today", says: said.inCard.says, way: goes, price: goes }]);
        }
    });

    it("the list of all markets has the day's two columns in the strip's words and no column of the 24 hours, the 7 days or the trades, no line, no star and no Favourites; a row says what its market's strip says; the tiles above it are the new markets alone", async () => {
        const { doc } = await open("?tick=off&flags=network#markets&list");
        const here = doc.querySelector("#app[data-at=markets]")!;
        expect([...here.querySelectorAll("#mklist thead th")].map((h) => text(h)).filter(Boolean)).toEqual(["#", "Market", "Price", "Today", "Volume", "Pool", "Fee"]);
        expect(of24(here)).toEqual(NONE);
        expect([...here.querySelectorAll("#hometabs button")].some((b) => /Favourites/.test(b.textContent ?? ""))).toBe(false);
        expect([...here.querySelectorAll("#tiles .tile")].map((t) => t.getAttribute("data-tile"))).toEqual(["fresh"]);
        const rows = [...here.querySelectorAll("#mklist tr[data-mk]")];
        expect(rows.length).toBeGreaterThan(8);
        const row = (r: Element) => ({ change: text(r.querySelector("td[data-day=change]")), volume: volumeOf(r.querySelector("td[data-day=volume]")) });
        const said = rows.slice(0, 3).map((r) => [Number(r.getAttribute("data-mk")), row(r)] as const);
        for (const [id, day] of said) {
            await press(doc.querySelector(`#mklist tr[data-mk="${id}"] .mkname`));
            const s = strip(doc);
            expect(day).toEqual({ change: s.change, volume: s.volume });
            await browserTo("?tick=off&flags=network#markets&list");
        }
        // THE DAY'S CHANGE ORDERS THE LIST where its column is pressed: the largest first, then the other way
        // (a market with no change to say has an empty place: those stand last, whichever way the column runs)
        const cells = () => [...doc.querySelectorAll("#mklist tr[data-mk] td[data-day=change]")].map((c) => text(c)!);
        const changes = () => cells().filter(Boolean).map((c) => Number(c.replace(/[▲▼ +%]/g, "")));
        const emptyLast = () => cells().slice(changes().length).every((c) => c === "") && cells().length > changes().length;
        await press(doc.querySelector("#mklist th button[data-sort=change]"));
        expect([changes(), emptyLast()]).toEqual([[...changes()].sort((x, y) => y - x), true]);
        await press(doc.querySelector("#mklist th button[data-sort=change]"));
        expect([changes(), emptyLast()]).toEqual([[...changes()].sort((x, y) => x - y), true]);
        expect(new Set(changes()).size).toBeGreaterThan(3);
        // THE DAY'S VOLUME is an amount of the token traded: the rows of one token stand together, the largest first
        const volumes = () => [...doc.querySelectorAll("#mklist tr[data-mk] td[data-day=volume]")].map((c) => amount(c.getAttribute("title")));
        await press(doc.querySelector("#mklist th button[data-sort=volume]"));
        const down = volumes(), tokens = down.map((v) => v.token); // prettier-ignore
        expect(tokens.filter((t, i) => t !== tokens[i - 1]).length).toBe(new Set(tokens).size);
        expect(new Set(tokens).size).toBeGreaterThan(2);
        const runs = (list: typeof down) => [...new Set(list.map((v) => v.token))].map((t) => list.filter((v) => v.token === t).map((v) => v.n));
        for (const run of runs(down)) expect(run).toEqual([...run].sort((x, y) => y - x));
        expect(runs(down).some((run) => new Set(run).size > 1)).toBe(true);
        await press(doc.querySelector("#mklist th button[data-sort=volume]"));
        for (const run of runs(volumes())) expect(run).toEqual([...run].sort((x, y) => x - y));
    });

    it("the mock as it opens keeps the design for when a network answers them: a card's line, its 24h and its star; the list's 24h, 7d, Volume 24h and Trades", async () => {
        const { doc } = await open("?tick=off");
        for (const c of doc.querySelectorAll("#landing #markets .card")) {
            expect([c.querySelectorAll(".sparkbox .spark").length, c.querySelectorAll(".star").length, text(c.querySelector(".day small")), c.querySelectorAll(".day .chg").length]).toEqual([1, 1, "24h", 1]);
            expect([...c.querySelectorAll(".stat small")].map((x) => x.textContent)).toEqual(["Volume 24h", "Pool", "Fee"]);
            expect(c.querySelectorAll("[data-day]").length).toBe(0);
        }
        const list = (await open("?tick=off#markets&list")).doc;
        expect([...list.querySelectorAll("#mklist thead th")].map((h) => text(h)).filter(Boolean)).toEqual(["#", "Market", "Price", "24h", "7d", "Volume 24h", "Trades", "Pool", "Fee", "Last 24h"]);
        expect(list.querySelectorAll("#mklist [data-day]").length).toBe(0);
    });
});

describe("the docs", () => {
    it("every page opens by its address and by its door on the landing page, under its own title, and the contents list has them all in order", async () => {
        for (const d of DOCS) {
            const byAddress = (await open("?tick=off#doc=" + d.name)).doc;
            expect(at(byAddress)).toBe("docs: " + d.title);
            const { doc } = await open("?tick=off");
            await press(doc.querySelector(`#how [data-door="${d.name}"]`));
            expect(at(doc)).toBe("docs: " + d.title);
            expect(location.hash).toBe("#doc=" + d.name);
            await browserTo("?tick=off");
            expect(at(doc)).toBe(LANDING);
        }
        const { doc } = await open("?tick=off#docs");
        expect([...doc.querySelectorAll("#doclist a")].map(text)).toEqual(DOCS.map((d) => d.title));
        await press(doc.querySelector("#doclist a"));
        expect(at(doc)).toBe("docs: " + DOCS[0].title);
    });

    it("an address that names no page of the docs is their contents list", async () => {
        expect(at((await open("?tick=off#doc=nothing-here")).doc)).toBe("docs: contents");
    });

    it("every page is led by a drawing, ends with its fine print, and leads on: to the next page, the last one to the limits on the landing page", async () => {
        for (const [i, d] of DOCS.entries()) {
            const { doc } = await open("?tick=off#doc=" + d.name);
            const page = doc.querySelector("article.doc")!;
            // the first thing after the opening words is a drawing, with a caption and words for a screen reader
            const first = page.querySelector("figure.fig")!;
            expect(page.querySelector("h2")!.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy();
            for (const fig of page.querySelectorAll("figure.fig")) {
                expect(text(fig.querySelector("figcaption"))!.length).toBeGreaterThan(20);
                expect(text(fig.querySelector("svg[role=img] > desc"))!.length).toBeGreaterThan(40);
                expect(fig.querySelector("svg[role=img]")!.getAttribute("aria-labelledby")!.split(" ").every((id) => doc.getElementById(id))).toBe(true);
            }
            expect(page.querySelectorAll("#fine li").length).toBeGreaterThan(0);
            const next = page.querySelector(".next a")!;
            expect(next.getAttribute("data-next")).toBe(DOCS[i + 1]?.name ?? "limits");
            await press(next);
            expect(at(doc)).toBe(DOCS[i + 1] ? "docs: " + DOCS[i + 1].title : LANDING);
        }
    });
});

describe("nobody signed in", () => {
    const VISITORS = SECTIONS.filter((id) => id !== "markets");

    it("sees the pitch and every section but the markets; the one button is Sign in, where Start trading stands; nothing of a market is drawn or said, and nothing is asked until the button is pressed", async () => {
        const { doc, asked } = await open("?tick=off&show=signedout");
        expect(at(doc)).toBe(LANDING);
        expect(SECTIONS.filter((id) => doc.getElementById(id))).toEqual(VISITORS);
        expect(buttons(doc)).toEqual([["signin", "BUTTON", "Sign in"]]);
        expect(doc.querySelector("#pitch .acts")?.firstElementChild?.id).toBe("signin");
        expect([doc.querySelectorAll("#landing .card").length, doc.querySelector("#groups"), doc.querySelector("#nomarkets"), doc.querySelector("#unlisted"), doc.querySelector("#trade")]).toEqual([0, null, null, null, null]);
        expect(doc.querySelector("#landing")?.textContent).not.toMatch(/Top markets|All markets|No markets|Not available/);
        expect(asked).toHaveBeenCalledTimes(0);
        await press(doc.querySelector("#signin"));
        expect(asked).toHaveBeenCalledTimes(1);
        // (the mock's round signs the sample person in at once: they are back where they were, as somebody)
        expect(at(doc)).toBe(LANDING);
        expect(buttons(doc)).toEqual([["trade", "A", "Start trading"]]);
        expect(doc.querySelectorAll("#landing #markets .card").length).toBeGreaterThan(3);
    });

    it("on a network with no market, and where the list could not be read, the visitor's button is Sign in all the same: never New market, never Not available", async () => {
        for (const which of ["none", "failed"]) {
            const { doc } = await open(`?tick=off&markets=${which}&show=signedout`);
            expect([which, ...buttons(doc)]).toEqual([which, ["signin", "BUTTON", "Sign in"]]);
            expect([doc.querySelector("#firstmarket"), doc.querySelector("#nomarkets"), doc.querySelector("#unlisted"), doc.getElementById("markets")]).toEqual([null, null, null, null]);
            expect(doc.querySelector("#landing")?.textContent).not.toMatch(/New market|No markets|Not available/);
        }
    });

    it("reads every page of the docs, and is not asked to sign in for any of it", async () => {
        const { doc, asked } = await open("?tick=off&show=signedout");
        for (const d of DOCS) {
            await press(doc.querySelector(`#how [data-door="${d.name}"]`));
            expect(at(doc)).toBe("docs: " + d.title);
            await press(doc.querySelector("#brand"));
            expect(at(doc)).toBe(LANDING);
        }
        expect(asked).toHaveBeenCalledTimes(0);
    });

    it("an address of the markets or of a market, opened as it is, shows the landing page and asks nothing; Sign in pressed there leads to the place the address names", async () => {
        for (const [address, place] of [["?tick=off&show=signedout#markets", /^markets: /], ["?tick=off&show=signedout#market=2", /^market: ./], ["?tick=off&show=signedout&market=2", /^market: ./]] as const) {
            const { doc, asked } = await open(address);
            const before = location.href;
            expect([address, at(doc), ...buttons(doc)]).toEqual([address, LANDING, ["signin", "BUTTON", "Sign in"]]);
            expect(doc.querySelector("#strip")).toBeNull();
            expect(doc.getElementById("markets")).toBeNull();
            expect([asked.mock.calls.length, location.href]).toEqual([0, before]);
            await press(doc.querySelector("#signin"));
            expect([asked.mock.calls.length, location.href]).toEqual([1, before]);
            expect(at(doc)).toMatch(place);
            expect(doc.querySelectorAll("#app .card, #strip #pair").length).toBeGreaterThan(0);
        }
    });

    it("Markets pressed in the bar leads into the sign-in round, once, with that place as the address to come back to; while the round is on its way, and back from a round they left, the landing page stands there and nothing is asked again", async () => {
        const { doc, asked } = await open("?tick=off&show=signedout");
        // (a round that signs nobody in: the person left it. A round comes back to the address as it stands WHEN IT IS ASKED FOR.)
        const from: string[] = [];
        asked.mockImplementation(() => void from.push(location.hash));
        await press(doc.querySelector("#top nav a"));
        expect([from, location.hash]).toEqual([["#markets"], "#markets"]);
        expect([at(doc), ...buttons(doc)]).toEqual([LANDING, ["signin", "BUTTON", "Sign in"]]);
        await browserTo("?tick=off&show=signedout#markets");
        expect([asked.mock.calls.length, at(doc)]).toEqual([1, LANDING]);
        // (and the round that does sign them in comes back to the place)
        asked.mockRestore();
        const again = await open("?tick=off&show=signedout");
        await press(again.doc.querySelector("#top nav a"));
        expect([again.asked.mock.calls.length, location.hash]).toEqual([1, "#markets"]);
        expect(at(again.doc)).toMatch(/^markets: /);
    });
});

describe("while it is not known yet who is signed in", () => {
    type Said = { user: string | null; starting?: boolean };
    type Told = { session(handler: (session: Said) => void): () => void };
    /** The page at an address, told who is signed in only by `say`. */
    async function openTold(address: string) {
        await shut();
        setAddress(address);
        vi.resetModules();
        const { App } = await import("./app");
        const { hooks } = (await import("#hooks")) as unknown as { hooks: Told };
        let tell: (session: Said) => void = () => {};
        vi.spyOn(hooks, "session").mockImplementation((handler) => {
            tell = handler;
            return () => undefined;
        });
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
        await act(async () => root!.render(<App />));
        return { doc: document, say: (session: Said) => act(async () => tell(session)) };
    }
    const way = (doc: Document) => buttons(doc).map(([id, , says]) => [id, says, doc.getElementById(id!)?.getAttribute("aria-disabled") ?? null]);

    it("the page stands as while the list has not come: the way into trading in its place and not to be pressed, and no Sign in; once it is known that nobody is, Sign in takes its place and the markets' section goes", async () => {
        const { doc, say } = await openTold("?tick=off&markets=late");
        expect(way(doc)).toEqual([["trade", "Start trading", "true"]]);
        await say({ user: null, starting: true });
        expect(way(doc)).toEqual([["trade", "Start trading", "true"]]);
        expect([doc.querySelector("#landing #markets #groups")?.getAttribute("aria-busy"), doc.querySelector("#signin")]).toEqual(["true", null]);
        await say({ user: null });
        expect(way(doc)).toEqual([["signin", "Sign in", null]]);
        expect(doc.getElementById("markets")).toBeNull();
    });

    it("the mock's own state of it (?session=late) is that page", async () => {
        const { doc } = await open("?tick=off&session=late");
        expect(way(doc)).toEqual([["trade", "Start trading", "true"]]);
        expect([doc.querySelector("#landing #markets #groups")?.getAttribute("aria-busy"), doc.querySelector("#signin"), doc.querySelectorAll("#landing .card").length]).toEqual(["true", null, 0]);
    });
});

describe("the list of markets could not be read", () => {
    type Mock = { refresh(): void };
    const mark = (doc: Document) => [text(doc.querySelector("#unlisted .badge")), text(doc.querySelector("#unlisted button"))];
    const mock = () => (globalThis as unknown as { exMock: Mock }).exMock;

    it("is said where the cards would be, with Refresh, and is never drawn as a network with no market: no outlines, no way into trading, no New market; Refresh asks for it again and the markets are there", async () => {
        const { doc, asked } = await open("?tick=off&markets=failed");
        expect(at(doc)).toBe(LANDING);
        expect(SECTIONS.filter((id) => doc.getElementById(id))).toEqual(SECTIONS);
        expect(doc.querySelector("#landing #markets #unlisted")).not.toBeNull();
        expect(mark(doc)).toEqual(["Not available", "Refresh"]);
        expect(buttons(doc)).toEqual([]);
        expect([doc.querySelector("#groups"), doc.querySelector("#nomarkets"), doc.querySelector("#firstmarket"), doc.querySelector("#trade"), doc.querySelector("#signin"), doc.querySelectorAll("#landing .card").length]).toEqual([null, null, null, null, null, 0]);
        expect(doc.querySelector("#landing")?.textContent).not.toMatch(/No markets|New market|All markets/);
        // (the words of whoever failed the read are written for a log: nowhere on the page)
        expect(doc.body.textContent).not.toMatch(/request 41|node-7|lost/);
        const refresh = vi.spyOn(mock(), "refresh");
        await press(doc.querySelector("#relist"));
        expect([refresh.mock.calls.length, asked.mock.calls.length]).toEqual([1, 0]);
        expect(doc.querySelector("#unlisted")).toBeNull();
        expect(buttons(doc)).toEqual([["trade", "A", "Start trading"]]);
        expect(doc.querySelectorAll("#landing #markets .card").length).toBeGreaterThan(3);
    });

    it("on a narrow window it is said in the pitch, directly after the sentence and before the promises' place in what is pressed, once, and no markets' heading is drawn with nothing under it; Refresh brings the markets and the way into trading", async () => {
        // (a window 700 px wide or less, as the page asks its device)
        vi.stubGlobal("matchMedia", (query: string) => ({ matches: /max-width:\s*700px/.test(query), addEventListener: () => undefined, removeEventListener: () => undefined }));
        try {
            const { doc } = await open("?tick=off&markets=failed");
            expect(mark(doc)).toEqual(["Not available", "Refresh"]);
            expect([doc.querySelectorAll("#unlisted").length, doc.querySelector("#pitch .acts")?.firstElementChild?.id, doc.getElementById("markets"), doc.getElementById("markets-h")]).toEqual([1, "unlisted", null, null]);
            expect(buttons(doc)).toEqual([]);
            expect(doc.querySelector("#landing")?.textContent).not.toMatch(/Top markets|No markets|New market|All markets/);
            await press(doc.querySelector("#relist"));
            expect([doc.querySelector("#unlisted"), doc.querySelector("#pitch .acts")?.firstElementChild?.id]).toEqual([null, "trade"]);
            expect(doc.querySelectorAll("#landing #markets .card").length).toBeGreaterThan(3);
        } finally {
            vi.unstubAllGlobals();
        }
    });

    it("at the address of the markets and of a market it is said under the bar, with nothing else of a market; Refresh leads to the place the address names", async () => {
        for (const [address, place] of [["?tick=off&markets=failed#markets", /^markets: /], ["?tick=off&markets=failed#market=2", /^market: ./]] as const) {
            const { doc } = await open(address);
            expect([address, doc.querySelector("#top #brand") !== null, ...mark(doc)]).toEqual([address, true, "Not available", "Refresh"]);
            expect([doc.querySelector("#strip"), doc.querySelector("#landing"), doc.querySelector("#nomarkets"), doc.querySelector("#firstmarket"), doc.querySelectorAll(".card, .trow").length]).toEqual([null, null, null, null, 0]);
            expect(doc.body.textContent).not.toMatch(/request 41|node-7|lost/);
            await press(doc.querySelector("#relist"));
            expect(doc.querySelector("#unlisted")).toBeNull();
            expect(at(doc)).toMatch(place);
            expect(doc.querySelectorAll("#app .card, #strip #pair").length).toBeGreaterThan(0);
        }
    });
});

describe("what is on this network", () => {
    const status = (doc: Document) => Object.fromEntries([...doc.querySelectorAll("#status li")].map((li) => [li.getAttribute("data-part"), text(li.querySelector("em"))]));
    const off = (doc: Document) => [...new Set([...doc.querySelectorAll("#landing [data-off]")].map((e) => e.getAttribute("data-off")))].sort();

    it("the one status box is drawn from the page's own flags, and what is said of a part that is not here says so beside it", async () => {
        const spot = (await open("?tick=off")).doc;
        expect(spot.querySelectorAll("#status").length).toBe(1);
        expect(status(spot)).toEqual({ spot: "On this network", margin: "Not on this network", lending: "Not on this network", stops: "Not on this network", exit: "Not on this network" });
        expect(off(spot)).toEqual(["lending", "margin"]);
        const network = (await open("?tick=off&flags=network")).doc;
        expect(status(network)).toEqual({ spot: "On this network", margin: "On this network, in the markets that have it open", lending: "Not on this network", stops: "Not on this network", exit: "Not on this network" });
        expect(off(network)).toEqual(["lending"]);
        // (the mock-up's one switch turns every part on)
        const all = (await open("?tick=off&stage2=on")).doc;
        expect(Object.values(status(all)).filter((v) => v === "Not on this network")).toEqual([]);
        expect(off(all)).toEqual([]);
    });

    it("a page of the docs about a part that is not here says so at that part, with the way to the status box; where it is here it says nothing", async () => {
        const { doc } = await open("?tick=off#doc=money");
        const note = doc.querySelector('article.doc [data-nothere="margin"]')!;
        expect(text(note)).toMatch(/^Not on this network\./);
        await press(note.querySelector("a"));
        expect(at(doc)).toBe(LANDING);
        expect(location.hash).toBe("#home&at=status");
        expect((await open("?tick=off&flags=network#doc=money")).doc.querySelector("[data-nothere]")).toBeNull();
    });

    it("the page on pool shares says of margin and of leaving a part at a time that they are not here, each directly before the paragraph that speaks of it and in words of that place; of a part that is here it says nothing", async () => {
        const notes = (doc: Document) => [...doc.querySelectorAll("article.doc [data-nothere]")].map((note) => [note.getAttribute("data-nothere"), text(note.querySelector("span")), note.nextElementSibling!.querySelector("[data-claim]")!.getAttribute("data-claim")]);
        expect(notes((await open("?tick=off#doc=shares")).doc)).toEqual([
            ["margin", "Not on this network. The next paragraph says what margin pays the pool where it is switched on. What is on this network", "interest-to-pool"],
            ["exit", "Not on this network. This page says how leaving the pool a part at a time works where it is switched on. What is on this network", "exit-slow"],
        ]);
        expect(notes((await open("?tick=off&flags=network#doc=shares")).doc).map((note) => note[0])).toEqual(["exit"]);
        expect(notes((await open("?tick=off&stage2=on#doc=shares")).doc)).toEqual([]);
    });
});

describe("the person's setting of dark and light", () => {
    it("is applied on the landing page and in the docs as in a market: dark, light, or left to the device", async () => {
        for (const place of ["", "#doc=money", "#markets"]) {
            await open("?tick=off&scheme=dark" + place);
            expect(document.documentElement.getAttribute("data-scheme")).toBe("dark");
            await open("?tick=off&scheme=light" + place);
            expect(document.documentElement.getAttribute("data-scheme")).toBe("light");
            await open("?tick=off" + place);
            expect(document.documentElement.hasAttribute("data-scheme")).toBe(false);
        }
    });
});

describe("the claims", () => {
    /** Every claim's key on the place shown. */
    const claims = (doc: Document) => [...doc.querySelectorAll("#app [data-claim]")].map((e) => e.getAttribute("data-claim")!);

    it("every claim of the landing page and of every page of the docs has a source, and every source listed is of a claim made", async () => {
        const made = new Set<string>();
        for (const address of ["?tick=off", ...DOCS.map((d) => "?tick=off#doc=" + d.name)]) {
            const here = claims((await open(address)).doc);
            expect(here.length).toBeGreaterThan(5);
            expect(here.filter((k) => !SOURCES[k])).toEqual([]);
            for (const k of here) made.add(k);
        }
        expect(Object.keys(SOURCES).filter((k) => !made.has(k))).toEqual([]);
        // a source says of which kind it is
        expect(Object.entries(SOURCES).filter(([, s]) => !/^(BUILT|RULE|USUAL) \S/.test(s)).map(([k]) => k)).toEqual([]);
    });

    it("the mock's ?review=1 lists the claims of the place shown, each in the page's words beside its source; without it the page has no such table", async () => {
        expect((await open("?tick=off#doc=money")).doc.querySelector("#review")).toBeNull();
        const { doc } = await open("?tick=off&review=1#doc=money");
        const rows = [...doc.querySelectorAll("#review tbody tr")].map((r) => [...r.children].map(text));
        expect(rows.map((r) => r[0])).toEqual([...new Set(claims(doc))]);
        for (const [k, says, source] of rows) {
            expect(source).toBe(SOURCES[k!]);
            expect(says).toContain(text(doc.querySelector(`article.doc [data-claim="${k}"]`)));
        }
    });
});

describe("the drawings' figures", () => {
    // HOW THE TEST WRITES A FIGURE (its own, not the page's): an amount of USD to the cent, of BTC with the places it has.
    const n = (v: number, places = 2) => v.toLocaleString("en-US", { minimumFractionDigits: places, maximumFractionDigits: places });
    const U = (atoms: bigint, places = 2) => n(Number(atoms) / 1e4, places);
    const B = (atoms: bigint) => (Number(atoms) / 1e8).toLocaleString("en-US", { maximumFractionDigits: 8 });
    const pct = (ppm: number, places = 2) => (ppm / 1e4).toFixed(places);
    /** A price of the book, or a step between two: with the places it has, never fewer than the cents. */
    const X = (v: number) => v.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 4 });
    const NUMBER = /\d[\d,]*(?:\.\d+)?/g;
    const uniq = (list: string[]) => [...new Set(list)].sort();
    /** Every number written in a drawing, each once (the numbers of its steps and of its axes apart). */
    const written = (fig: Element) => uniq([...fig.querySelectorAll("svg[role=img] text")].filter((t) => !t.closest(".step, .tick") && !t.classList.contains("xt")).flatMap((t) => t.textContent!.match(NUMBER) ?? []));
    /** A chart's table, row by row. */
    const table = (fig: Element) => [...fig.querySelectorAll(".figtable tbody tr")].map((r) => [...r.children].map((c) => c.textContent));
    /** What a chart's slider says at a point. */
    const readAt = async (fig: Element, i: number) => {
        const input = fig.querySelector("input[type=range]") as HTMLInputElement;
        await act(async () => {
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, String(i));
            input.dispatchEvent(new Event("input", { bubbles: true }));
            input.dispatchEvent(new Event("change", { bubbles: true }));
        });
        return text(fig.querySelector("output"))!;
    };
    const open125 = String(TESTED.open), sold = LONG.out - AFTER_SALES.holds, repaid = SALES.reduce((s, x) => s + x.repaid, 0n); // prettier-ignore
    const LOAN = [U(LONG.own), B(LONG.out), U(LONG.loan), U(LONG.total)];
    /** THE FIGURES OF EVERY DRAWING, by the page it is on: worked out here from the example alone. A drawing not listed here fails. */
    const DRAWN: Record<string, Record<string, string[]>> = {
        money: { "fig-map": [], "fig-apart": [] },
        moves: {
            "fig-inout": [open125],
            "fig-take": [B(LONG.out), U(LONG.pays), U(LONG.fee), B(POOL.base), U(POOL.quote, 0), B(LONG.after.base), U(LONG.after.quote)],
            "fig-share": [B(LEVEL.bea), B(LEVEL.dan), n(LEVEL.price), B(LEVEL.bea + LEVEL.dan), "3", "7", "10", B(LEVEL.taken), U(LEVEL.fee), U(LEVEL.pays), U(LEVEL.toBea), U(LEVEL.toDan), B(LEVEL.bea - LEVEL.soldBea), B(LEVEL.dan - LEVEL.soldDan)],
            "fig-loan": LOAN,
        },
        pool: {
            "fig-turn": [B(TURN.rests.base), X(LEVEL.price)],
            "fig-paid": [B(POOL.base), U(POOL.quote, 0), B(TURN.after.base), U(TURN.after.quote), U(TURN.moved.toPool), B(TURN.moved.fromPool), B(TURN.want), U(TURN.moved.toOrders), B(TURN.moved.fromOrders), X(LEVEL.price)],
            "fig-steps": [B(TURN.rests.base), n(price(POOL)), n(BOOK.buy.typed), n(BOOK.sell.typed), ...[BOOK.buy.rests, BOOK.under, BOOK.over, BOOK.sell.rests].map((a) => X(priceOf(a)))],
        },
        shares: {
            "fig-tenth": [B(SHARES.made.shares), B(SHARES.mine), B(SHARES.made.base), U(SHARES.made.quote, 0), B(SHARES.before.base), U(SHARES.before.quote, 0), B(SHARES.traded.base), U(SHARES.traded.quote), U(SHARES.traded.feeQuote), B(SHARES.after.base), U(SHARES.after.quote - SHARES.after.fees.quote), U(SHARES.after.fees.quote)],
            "fig-enter": [U(SHARES.entry.brings - SHARES.entry.back.quote), B(SHARES.entry.shares), U(SHARES.entry.converted), B(SHARES.entry.bought), U(SHARES.entry.fee), U(SHARES.entry.paidIn.quote)],
            "fig-hold": [],
        },
        fees: {
            // (0.1: the market's fee, in percent)
            "fig-where": [U(PAID.all), U(PAID.toReserve), B(PAID.fromPool), U(PAID.toOrders), B(PAID.fromOrders), U(PAID.fee), "0.1"],
            "fig-side": [B(LONG.out), U(LONG.total), U(LONG.pays), U(LONG.fee), B(SHORT.sold), B(SHORT.total), B(SHORT.fee), U(SHORT.gets)],
        },
        margin: {
            // (1.00: where a part is sold, the rule's own figure)
            "fig-level": ["1.00", n(TESTED.open)],
            "fig-loan": LOAN,
            "fig-fall": [n(LONG.entry), n(SALES[0].average)],
            "fig-part": [B(LONG.out), B(AFTER_SALES.holds), B(sold), U(BEFORE_SALES.owes), U(AFTER_SALES.owes), U(repaid)],
        },
        interest: { "fig-rate": [pct(TESTED.rate.ceiling, 0)], "fig-steer": [pct(TESTED.rate.target, 1)] },
    };

    it("every number in every drawing of the docs is the example's, and no drawing has another", async () => {
        expect(DOCS.map((d) => d.name).filter((name) => !DRAWN[name])).toEqual([]);
        for (const d of DOCS) {
            const { doc } = await open("?tick=off&flags=network#doc=" + d.name);
            const figs = [...doc.querySelectorAll("article.doc figure.fig")];
            expect(figs.map((f) => f.id).sort()).toEqual(Object.keys(DRAWN[d.name]).sort());
            for (const fig of figs) expect([fig.id, written(fig)]).toEqual([fig.id, uniq(DRAWN[d.name][fig.id])]);
        }
    });

    it("the fall's chart: its table and what its slider says are the long play's hours, sales and standing", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=margin");
        const fig = doc.querySelector("#fig-fall")!;
        const hours = [0, 8, 16, 24, 26, ...SALES.map((s) => s.hour)];
        expect(table(fig)).toEqual(hours.map((h) => {
            const sale = SALES.find((s) => s.hour === h), done = SALES.filter((s) => s.hour <= h).length, now = standing(done); // prettier-ignore
            const owes = done === 0 ? U(LONG.loan) + " USD and interest" : "about " + U(done === SALES.length ? AFTER_SALES.owes : now.owes, 0) + " USD";
            return [String(h), n(FALL[h]), sale ? B(sale.sold) + " BTC" : "nothing", sale ? U(sale.repaid) + " USD" : "nothing", B(now.holds) + " BTC", owes];
        })); // prettier-ignore
        expect(await readAt(fig, 5)).toBe(`Hour 5. The pool\u2019s price is ${n(FALL[5])}. Nothing is sold. She holds ${B(LONG.out)} BTC and owes ${U(LONG.loan)} USD and the interest so far.`);
        const s = SALES[1];
        expect(await readAt(fig, s.hour)).toBe(`Hour ${s.hour}. The pool\u2019s price is ${n(FALL[s.hour])}. The average price has reached ${n(s.average)}: ${B(s.sold)} BTC is sold and ${U(s.repaid)} USD of the loan is paid back. She holds ${B(standing(2).holds)} BTC and owes about ${U(standing(2).owes, 0)} USD.`);
        // (each of the six sales is said by the slider at its hour: the last one too)
        const last = SALES[SALES.length - 1];
        expect(await readAt(fig, last.hour)).toBe(`Hour ${last.hour}. The pool\u2019s price is ${n(FALL[last.hour])}. The average price has reached ${n(last.average)}: ${B(last.sold)} BTC is sold and ${U(last.repaid)} USD of the loan is paid back. She holds ${B(AFTER_SALES.holds)} BTC and owes about ${U(AFTER_SALES.owes, 0)} USD.`);
    });

    it("the rate's chart: its table and what its slider says are the rate's own steps, and a day's interest at each", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=interest");
        const fig = doc.querySelector("#fig-rate")!, climb = ratePath(DEAR.lentPpm, 96); // prettier-ignore
        const day = (ppm: number) => n(interest(1000, ppm, 86_400)) + " USD";
        expect(table(fig)).toEqual([0, 24, 48, 72, 96].map((h) => [h === 0 ? "start" : `${h / 24} ${h === 24 ? "day" : "days"}`, pct(climb[h]) + "%", day(climb[h])]));
        expect(await readAt(fig, 48)).toBe(`After 48 hours. The rate is ${pct(climb[48])}% a year. At that rate 1,000 USD owed costs ${day(climb[48])} a day.`);
    });

    it("the order's chart: its three stretches, its table, its caption and what its slider says are the example's order of 1 BTC, part by part", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=pool");
        const fig = doc.querySelector("#fig-turn")!, [first, orders] = TURN.parts, toOrders = first.base, toPool = first.base + orders.base; // prettier-ignore
        // each stretch is named over its own part of the amount bought (where the plot stands is read from the drawing)
        const plot = fig.querySelector(".plot .hit")!, left = Number(plot.getAttribute("x")), wide = Number(plot.getAttribute("width")); // prettier-ignore
        const over = (from: bigint, to: bigint) => left + (wide * (Number(from) + Number(to))) / 2 / Number(TURN.want);
        const named = [...fig.querySelectorAll(".span text")].map((t) => [text(t), Math.round(Number(t.getAttribute("x")))]);
        expect(named).toEqual([["the pool", Math.round(over(0n, toOrders))], ["orders", Math.round(over(toOrders, toPool))], ["the pool", Math.round(over(toPool, TURN.want))]]);
        // the resting orders' price is named at the left end of its line, where the chart's line runs under it
        const rule = fig.querySelector(".rule text")!;
        expect([text(rule), rule.getAttribute("text-anchor"), Number(rule.getAttribute("x")) < over(0n, toOrders)]).toEqual([`${B(TURN.rests.base)} BTC rests at ${X(LEVEL.price)}`, "start", true]);
        expect(table(fig)).toEqual([
            ...TURN.parts.map((p, i) => [String(i + 1), p.by === "pool" ? "the pool" : "resting orders", B(p.base) + " BTC", U(p.quote) + " USD", U(p.fee) + " USD"]),
            ["All", "the pool and the orders", B(TURN.want) + " BTC", U(TURN.pays) + " USD", U(TURN.fee) + " USD"],
        ]);
        expect(text(fig.querySelector("figcaption"))).toContain(`All of it cost ${U(TURN.pays)} USD and a fee of ${U(TURN.fee)} USD; bought from the pool alone it would have cost ${U(TURN.dearer)} USD more.`);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`A purchase of ${B(TURN.want)} BTC at the market, as it fills. The pool sells the first ${B(first.base)} BTC, and its price climbs from ${n(price(POOL))} to ${X(LEVEL.price)}. At that price ${B(TURN.rests.base)} BTC of resting orders is for sale, and the orders sell all of it. The pool sells the last ${B(TURN.parts[2].base)} BTC, and its price ends at ${n(price(TURN.after))}.`);
        // the slider reads the order at every twentieth of it and at the two amounts where the turn passes
        const stops = [...new Set([...Array.from({ length: 21 }, (_, i) => (TURN.want * BigInt(i)) / 20n), toOrders, toPool])].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
        const after = (bought: bigint) => readAt(fig, stops.indexOf(bought));
        const asked = X(LEVEL.price), quarter = TURN.want / 4n, inOrders = (TURN.want * 3n) / 5n; // prettier-ignore
        expect([toOrders < inOrders, inOrders < toPool]).toEqual([true, true]);
        expect(await after(0n)).toBe(`Before the order. The pool\u2019s price is ${n(price(POOL))}, under the ${asked} the resting orders ask: the pool sells first.`);
        expect(await after(quarter)).toBe(`${B(quarter)} BTC bought. The pool is selling. Its price has reached ${n(nextBit(quarter).price)}.`);
        expect(await after(toOrders)).toBe(`${B(toOrders)} BTC bought, all of it from the pool. Its price has reached ${asked}, the resting orders\u2019 price: they sell next.`);
        expect(await after(inOrders)).toBe(`${B(inOrders)} BTC bought. The resting orders are selling, at ${asked}. The pool\u2019s price stands still.`);
        expect(await after(toPool)).toBe(`${B(toPool)} BTC bought. The orders at ${asked} are sold. The pool sells again, and its price climbs on.`);
        expect(await after(TURN.want)).toBe(`${B(TURN.want)} BTC bought. The order is filled. The pool\u2019s price is now ${n(price(TURN.after))}.`);
    });

    it("the drawing of the book's prices: the four prices stand one step apart, the dearest on top; a sell's arrow ends on the price above what was typed and a buy's on the price below", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=pool");
        const fig = doc.querySelector("#fig-steps")!;
        // (a price's mark is a stroke across the scale; its figure stands beside it)
        const marks = [...fig.querySelectorAll("path.mk")].map((m) => Number(m.getAttribute("d")!.match(/^M[\d.]+ ([\d.]+)/)![1]));
        const beside = (y: number) => text([...fig.querySelectorAll("svg[role=img] text")].find((t) => t.getAttribute("text-anchor") === "end" && Math.abs(Number(t.getAttribute("y")) - y) < 6));
        expect(marks.map(beside)).toEqual([BOOK.sell.rests, BOOK.over, BOOK.under, BOOK.buy.rests].map((a) => X(priceOf(a))));
        expect(marks.slice(1).map((y, i) => Math.round((y - marks[i]) * 100))).toEqual([1, 1, 1].map(() => Math.round((marks[1] - marks[0]) * 100)));
        expect(marks[1] - marks[0]).toBeGreaterThan(40);
        // an arrow: where it starts (the price typed), where its head ends, and what it says
        const arrows = [...fig.querySelectorAll(".flow")].map((a) => ({ from: Number(a.querySelector("line")!.getAttribute("y1")), to: Number(a.querySelector("polygon")!.getAttribute("points")!.split(" ")[0].split(",")[1]), says: [...a.querySelectorAll("text")].map(text) }));
        const yOf = (p: number) => marks[0] + ((priceOf(BOOK.sell.rests) - p) / BOOK.step) * (marks[1] - marks[0]);
        expect(arrows.map((a) => [a.says, Math.round(a.from), Math.round(a.to)])).toEqual([
            [[`Sell typed at ${n(BOOK.sell.typed)}`, `rests at ${X(priceOf(BOOK.sell.rests))}`], Math.round(yOf(BOOK.sell.typed)), Math.round(marks[0])],
            [[`Buy typed at ${n(BOOK.buy.typed)}`, `rests at ${X(priceOf(BOOK.buy.rests))}`], Math.round(yOf(BOOK.buy.typed)), Math.round(marks[3])],
        ]);
        // the sell rests above what was typed, the buy below it (up the drawing is dearer)
        expect([arrows[0].to < arrows[0].from, arrows[1].to > arrows[1].from]).toEqual([true, true]);
        const [down, under, over, up] = [BOOK.buy.rests, BOOK.under, BOOK.over, BOOK.sell.rests].map((a) => X(priceOf(a)));
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`A scale of prices with the pool along all of it: the pool trades at every price, and its price is ${n(price(POOL))}. Four of the book's prices are marked on it, ${X(BOOK.step)} USD apart: ${down}, ${under}, ${over}, ${up}. A buy typed at ${n(BOOK.buy.typed)} rests at ${down}, the book's next price down. A sell typed at ${n(BOOK.sell.typed)} rests at ${up}, the next price up. At ${over} ${B(TURN.rests.base)} BTC is for sale.`);
    });

    it("the drawing of what the order moved: four movements, each with its own figure and its own way: the pool is paid its price and the whole fee, the resting orders their price", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=pool");
        const fig = doc.querySelector("#fig-paid")!, m = TURN.moved; // prettier-ignore
        // (a box's top edge; a movement from a box lower on the drawing to one higher goes up)
        const top = (title: string) => Number(fig.querySelector(`[data-node="${title}"] rect`)!.getAttribute("y"));
        const [pool, you, orders] = [top("The pool"), top("Your spot balance"), top(`Resting at ${X(LEVEL.price)}`)];
        expect([pool < you, you < orders]).toEqual([true, true]);
        const moves = [...fig.querySelectorAll(".flow")].map((a) => {
            const from = Number(a.querySelector("line")!.getAttribute("y1")), to = Number(a.querySelector("polygon")!.getAttribute("points")!.split(" ")[0].split(",")[1]); // prettier-ignore
            // (between which two boxes it runs, and which way)
            const between = Math.max(from, to) <= you ? "the pool" : "the orders";
            return [text(a.querySelector(".step text")), between, to < from ? "up" : "down", ...[...a.querySelectorAll(":scope > text")].map(text)];
        });
        expect(moves).toEqual([
            ["1", "the pool", "up", U(m.toPool) + " USD", "with the whole fee"],
            ["2", "the pool", "down", B(m.fromPool) + " BTC"],
            ["3", "the orders", "down", U(m.toOrders) + " USD", "their price"],
            ["4", "the orders", "up", B(m.fromOrders) + " BTC"],
        ]);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`Your spot balance is in the middle, the pool above it, the orders resting at ${X(LEVEL.price)} below it. Four movements in one step. You pay the pool ${U(m.toPool)} USD: the price of what it sold you, and the fee of the whole order. ${B(m.fromPool)} BTC comes to you from the pool. You pay ${U(m.toOrders)} USD for what the resting orders sold you; it waits in the market's account for them to collect. ${B(m.fromOrders)} BTC comes to you from the resting orders. The pool held ${B(POOL.base)} BTC and ${U(POOL.quote, 0)} USD before, and ${B(TURN.after.base)} BTC and ${U(TURN.after.quote)} USD after.`);
    });

    it("the page's sentences that state a figure state the example's: the step between the book's prices, and the smallest order that may rest", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=pool");
        const said = (k: string) => [...doc.querySelectorAll(`article.doc [data-claim="${k}"]`)].map(text);
        expect(said("price-steps")[0]).toContain(`Near ${n(price(POOL))} the steps are ${X(BOOK.step)} USD.`);
        expect(said("smallest-rest")).toEqual([`The smallest order that may rest is worth one step of the price: at ${X(LEVEL.price)} that is ${B(BOOK.least)} BTC, about ${U(BOOK.leastWorth)} USD.`]);
        expect(said("pool-price-moves")[0]).toContain(`${U(POOL.quote, 0)} USD over ${B(POOL.base)} BTC is ${n(price(POOL))}.`);
    });

    it("the drawing of a share: 100 of the pool's 1,000 shares, one of its ten parts marked yours, are a tenth of each reserve and of the fees beside it, before the docs' order and after it", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=shares");
        const fig = doc.querySelector("#fig-tenth")!, { made, traded, before, after, mine } = SHARES; // prettier-ignore
        expect([...fig.querySelectorAll("svg[role=img] > text")].map(text)).toEqual(["Before the order", "After the order"]);
        // (a box's words: its name, its lines, and the count of shares at its right)
        const boxes = [...fig.querySelectorAll("[data-node]")].map((box) => [...box.querySelectorAll("text")].map(text));
        expect(boxes).toEqual([
            ["The pool", `${B(made.base)} BTC`, `${U(made.quote, 0)} USD`, "Fees beside it: none yet", `${B(made.shares)} shares`],
            ["Yours", `${B(before.base)} BTC`, `${U(before.quote, 0)} USD`, "Of the fees: nothing yet", `${B(mine)} shares`],
            ["The pool", `${B(traded.base)} BTC`, `${U(traded.quote)} USD`, `Fees beside it: ${U(traded.feeQuote)} USD`, `${B(traded.shares)} shares`],
            ["Yours", `${B(after.base)} BTC`, `${U(after.quote - after.fees.quote)} USD`, `Of the fees: ${U(after.fees.quote)} USD`, `${B(mine)} shares`],
        ]);
        // the pool's strip: ten parts of one width, as many of them yours as your shares are of all, and it says so in words
        const strips = [...fig.querySelectorAll(".tenths")].map((strip) => ({ whose: [...strip.querySelectorAll("rect")].map((r) => r.parentElement!.getAttribute("class")), wide: new Set([...strip.querySelectorAll("rect")].map((r) => r.getAttribute("width"))).size, says: text(strip.querySelector("text")) }));
        const yours = Number((mine * 10n) / made.shares), ten = Array.from({ length: 10 }, (_, i) => (i < yours ? "who-you" : "who-pool")); // prettier-ignore
        expect(strips).toEqual([{ whose: ten, wide: 1, says: "a tenth is yours" }, { whose: ten, wide: 1, says: "a tenth is yours" }]);
        expect(yours).toBe(1);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`You hold ${B(mine)} of the pool's ${B(made.shares)} shares: a tenth. Before the order the pool holds ${B(made.base)} BTC and ${U(made.quote, 0)} USD, with no fees beside it yet, and your shares are ${B(before.base)} BTC and ${U(before.quote, 0)} USD of it. After an order that bought ${B(TURN.want)} BTC in this market the pool holds ${B(traded.base)} BTC and ${U(traded.quote)} USD, with ${U(traded.feeQuote)} USD of fees beside it, and your shares are ${B(after.base)} BTC, ${U(after.quote - after.fees.quote)} USD and ${U(after.fees.quote)} USD of the fees.`);
    });

    it("the drawing of an entry with one token: two movements, the USD down to the pool and the shares up to the spot balance; the pool's box says what was converted, the fee, and what was paid in for the shares", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=shares");
        const fig = doc.querySelector("#fig-enter")!, e = SHARES.entry; // prettier-ignore
        const top = (title: string) => Number(fig.querySelector(`[data-node="${title}"] rect`)!.getAttribute("y"));
        expect(top("Your spot balance") < top("The pool")).toBe(true);
        const moves = [...fig.querySelectorAll(".flow")].map((a) => {
            const from = Number(a.querySelector("line")!.getAttribute("y1")), to = Number(a.querySelector("polygon")!.getAttribute("points")!.split(" ")[0].split(",")[1]); // prettier-ignore
            return [text(a.querySelector(".step text")), to < from ? "up" : "down", ...[...a.querySelectorAll(":scope > text")].map(text)];
        });
        expect(moves).toEqual([["1", "down", `${U(e.brings - e.back.quote)} USD`], ["2", "up", `${B(e.shares)} shares`]]);
        expect([...fig.querySelectorAll('[data-node="The pool"] text')].map(text)).toEqual(["The pool", `${U(e.converted)} USD of it buys ${B(e.bought)} BTC from the pool,`, `at a fee of ${U(e.fee)} USD that stays with the pool.`, `That BTC and the other ${U(e.paidIn.quote)} USD are paid in`, "for the shares."]);
        // (the drawing's sentence holds only while all that was bought is paid in)
        expect([e.paidIn.base, e.back.base]).toEqual([e.bought, 0n]);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`You enter with ${U(e.brings, 0)} USD and no BTC. Two movements in one step: the USD goes from your spot balance to the pool, and ${B(e.shares)} shares come to your spot balance. In the pool ${U(e.converted)} USD of it buys ${B(e.bought)} BTC from the pool itself, at a fee of ${U(e.fee)} USD that stays with the pool; then that BTC and the other ${U(e.paidIn.quote)} USD are paid in for the shares.`);
        expect(text(fig.querySelector("figcaption"))).toContain(`here from ${n(price(SHARES.made))} to ${n(price(e.after))}.`);
    });

    it("the chart of shares against simply holding: its line meets holding at the price the shares were entered at and is under it everywhere else, as far under at half the price as at twice; its table and its slider say what the shares are and are worth at each price", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=shares");
        const fig = doc.querySelector("#fig-hold")!, entered = price(POOL), prices = Array.from({ length: 16 }, (_, i) => (entered * (5 + i)) / 10); // prettier-ignore
        // (how much less a pool that keeps the product of its reserves is worth than its two tokens held, the price having changed r times: worked out here)
        const less = (p: number) => 1 - (2 * Math.sqrt(p / entered)) / (1 + p / entered);
        const held = (p: number) => (Number(SHARES.before.base) / 1e8) * p + Number(SHARES.before.quote) / 1e4;
        // the line, point by point (up the drawing is more)
        const ys = fig.querySelector("path.ln")!.getAttribute("d")!.match(/[\d.]+ [\d.]+/g)!.map((xy) => Number(xy.split(" ")[1]));
        const same = Number(fig.querySelector(".rule line")!.getAttribute("y1"));
        expect([ys.length, text(fig.querySelector(".rule text"))]).toEqual([16, "the same as holding"]);
        expect(ys.map((y, i) => (Math.abs(y - same) < 0.06 ? i : -1)).filter((i) => i >= 0)).toEqual([prices.indexOf(entered)]);
        expect(ys.every((y, i) => i === prices.indexOf(entered) || y > same)).toBe(true);
        expect(Math.abs(ys[0] - ys[15]) < 0.11).toBe(true);
        // (the scale: the line is as far under holding as the shares are worth less, point by point)
        const perPercent = (ys[0] - same) / (less(prices[0]) * 100);
        expect(ys.map((y) => Math.round(y - same))).toEqual(prices.map((p) => Math.round(less(p) * 100 * perPercent)));
        expect(table(fig)).toEqual([0, 3, 5, 7, 10, 15].map((i) => { const s = sharesAt(prices[i]); return [n(prices[i]), `${B(s.base)} BTC and ${U(s.quote)} USD`, `${n(held(prices[i]) * (1 - less(prices[i])))} USD`, `${n(held(prices[i]))} USD`, `${n(less(prices[i]) * 100)}%`]; })); // prettier-ignore
        const began = `${B(SHARES.before.base)} BTC and ${U(SHARES.before.quote, 0)} USD`, worth = (i: number) => held(prices[i]) * (1 - less(prices[i])); // prettier-ignore
        // (a point away from the price entered at: the shares are worth so much LESS than what they began as would be: a part of the larger sum)
        const says = (i: number) => { const s = sharesAt(prices[i]); return `BTC at ${n(prices[i])}. Your ${B(SHARES.mine)} shares are ${B(s.base)} BTC and ${U(s.quote)} USD, worth ${n(worth(i))} USD: ${n(((held(prices[i]) - worth(i)) / held(prices[i])) * 100)}% less than the ${n(held(prices[i]))} USD that the ${began} they began as would be worth.`; }; // prettier-ignore
        expect(await readAt(fig, 5)).toBe(`BTC at ${n(entered)}. Your ${B(SHARES.mine)} shares are ${B(SHARES.before.base)} BTC and ${U(SHARES.before.quote)} USD, worth ${n(held(entered))} USD: the same as the ${began} they began as.`);
        expect(await readAt(fig, 15)).toBe(says(15));
        expect(await readAt(fig, 0)).toBe(says(0));
        expect(await readAt(fig, 8)).toBe(says(8));
        expect(n(less(prices[0]) * 100)).toBe("5.72");
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`How much less ${B(SHARES.mine)} shares are worth than the ${began} they began as, at BTC prices from ${n(prices[0])} to ${n(prices[15])}, with nothing but trades moving the pool and the fees not counted. At ${n(entered)}, the price they were entered at, nothing less. At half that price and at twice that price, ${n(less(prices[15]) * 100)}% less.`);
    });

    it("the page's sentences on shares that state a figure state the example's: the market, what a share began as, and what the entry gave and left", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=shares");
        const said = (k: string) => [...doc.querySelectorAll(`article.doc [data-claim="${k}"]`)].map(text), e = SHARES.entry; // prettier-ignore
        expect(text(doc.querySelector("article.doc p.lead"))).toContain(`a pool of ${B(POOL.base)} BTC and ${U(POOL.quote, 0)} USD, a fee of 0.1%, and ${B(SHARES.made.shares)} shares.`);
        expect(said("first-shares")[0]).toContain(`Here that is ${B(SHARES.made.shares)} shares, so a share began as ${B(SHARES.one.base)} BTC and ${U(SHARES.one.quote, 0)} USD.`);
        expect(said("enter-back")).toEqual([`Here ${U(e.brings, 0)} USD became ${B(e.shares)} shares; ${U(e.back.quote, 4)} USD of it made no whole unit of a share and stayed in your balance.`]);
        expect([e.back.quote > 0n, e.back.quote < 100n]).toEqual([true, true]);
        // the exit's least: what the form says less the page's own tolerance (the setting the mock's page has: 5,000 millionths)
        expect(said("exit-now")[0]).toContain(`the page sends your exit with the least you accept of each token, ${(5000 / 1e4).toFixed(1)}% under that: an exit that would pay less is refused.`);
    });

    it("the drawing of where an order's payment goes: three ways, each with its own figure: the pool's reserve, the resting orders with no fee taken, the pool's fees; the three figures are all that was paid, to the cent", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=fees");
        const fig = doc.querySelector("#fig-where")!, nodes = [...fig.querySelectorAll("[data-node]")]; // prettier-ignore
        // (a box's words: its name, its line, and the figure at its right)
        const boxes = nodes.map((box) => [...box.querySelectorAll("text")].map(text));
        // (the fee as a part of all that was paid, worked out here from the two figures)
        const rate = `${((Number(PAID.fee) / Number(PAID.all)) * 100).toFixed(1)}%`;
        expect(boxes).toEqual([
            ["You pay", `${U(PAID.all)} USD`],
            ["The pool's reserve", `The price of the ${B(PAID.fromPool)} BTC the pool sold.`, `${U(PAID.toReserve)} USD`],
            ["Resting orders", `Their whole price for ${B(PAID.fromOrders)} BTC: no fee.`, `${U(PAID.toOrders)} USD`],
            ["The pool's fees", `${rate} of all you paid, kept beside the reserve.`, `${U(PAID.fee)} USD`],
        ]);
        const cents = (said: string | null) => Math.round(Number(said!.replace(/[^\d.]/g, "")) * 100);
        expect(boxes.slice(1).reduce((sum, box) => sum + cents(box[2]), 0)).toBe(cents(boxes[0][1]));
        // whose each box is: the payment yours, the reserve and the fees the pool's, the orders another trader's
        expect(nodes.map((box) => box.getAttribute("class"))).toEqual(["node who-you", "node who-pool", "node who-other", "node who-pool"]);
        // each way leaves the payment's line and ends at its own box; none is numbered, for the three are one step
        const ways = [...fig.querySelectorAll(".flow")].map((a) => ({ numbered: !!a.querySelector(".step"), y: Number(a.querySelector("line")!.getAttribute("y1")), from: Number(a.querySelector("line")!.getAttribute("x1")), to: Number(a.querySelector("polygon")!.getAttribute("points")!.split(" ")[0].split(",")[0]) }));
        const edges = nodes.slice(1).map((box) => { const r = box.querySelector("rect")!; return { top: Number(r.getAttribute("y")), bottom: Number(r.getAttribute("y")) + Number(r.getAttribute("height")), left: Number(r.getAttribute("x")) }; }); // prettier-ignore
        expect(ways.map((w) => w.numbered)).toEqual([false, false, false]);
        expect(ways.map((w, i) => [w.y > edges[i].top && w.y < edges[i].bottom, w.from < w.to, Math.abs(w.to - edges[i].left) < 1])).toEqual([[true, true, true], [true, true, true], [true, true, true]]);
        // (the line they leave hangs from the payment's box and reaches the last of them)
        const trunk = fig.querySelector("path.trunk")!.getAttribute("d")!.match(/^M([\d.]+) ([\d.]+)V([\d.]+)$/)!.slice(1).map(Number), paid = nodes[0].querySelector("rect")!; // prettier-ignore
        expect([trunk[0] === ways[0].from, trunk[1] === Number(paid.getAttribute("y")) + Number(paid.getAttribute("height")), trunk[2] === ways[2].y]).toEqual([true, true, true]);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`You buy ${B(TURN.want)} BTC at the market and pay ${U(PAID.all)} USD in all. It goes three ways in one step. ${U(PAID.toReserve)} USD goes into the pool's reserve: the price of the ${B(PAID.fromPool)} BTC the pool sold. ${U(PAID.toOrders)} USD is for the resting orders: their whole price for the ${B(PAID.fromOrders)} BTC they sold, with no fee taken from it. ${U(PAID.fee)} USD is the fee, ${rate} of all you paid: it goes to the pool and is kept beside its reserve.`);
    });

    it("the drawing of a purchase and a sale: each hands over the price and the fee in one token, top to bottom through the pool, and receives the other token; the fee is in the token handed over", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=fees");
        const fig = doc.querySelector("#fig-side")!, nodes = [...fig.querySelectorAll("[data-node]")]; // prettier-ignore
        expect([...fig.querySelectorAll("svg[role=img] > text")].map(text)).toEqual([`Buying ${B(LONG.out)} BTC`, `Selling ${B(SHORT.sold)} BTC`]);
        const boxes = nodes.map((box) => [...box.querySelectorAll("text")].map(text));
        expect(boxes).toEqual([
            ["You hand over", `${U(LONG.total)} USD`], ["The pool", `To its reserve: ${U(LONG.pays)} USD`, `To its fees: ${U(LONG.fee)} USD`], ["You receive", `${B(LONG.out)} BTC`],
            ["You hand over", `${B(SHORT.total)} BTC`], ["The pool", `To its reserve: ${B(SHORT.sold)} BTC`, `To its fees: ${B(SHORT.fee)} BTC`], ["You receive", `${U(SHORT.gets)} USD`],
        ]); // prettier-ignore
        // in each column the three boxes stand one under the other in that order, and both movements point down
        const tops = nodes.map((box) => Number(box.querySelector("rect")!.getAttribute("y")));
        expect([tops[0] < tops[1], tops[1] < tops[2], tops[3] < tops[4], tops[4] < tops[5]]).toEqual([true, true, true, true]);
        const down = [...fig.querySelectorAll(".flow")].map((a) => Number(a.querySelector("polygon")!.getAttribute("points")!.split(" ")[0].split(",")[1]) > Number(a.querySelector("line")!.getAttribute("y1")));
        expect(down).toEqual([true, true, true, true]);
        // the fee's token is the token handed over, and what is received is the other
        const token = (said: string | null) => said!.split(" ").pop();
        expect([0, 3].map((i) => [token(boxes[i][1]), token(boxes[i + 1][1]), token(boxes[i + 1][2]), token(boxes[i + 2][1])])).toEqual([["USD", "USD", "USD", "BTC"], ["BTC", "BTC", "BTC", "USD"]]);
        expect(text(fig.querySelector("svg[role=img] > desc"))).toBe(`Two trades with the pool. Buying ${B(LONG.out)} BTC: you hand over ${U(LONG.total)} USD; ${U(LONG.pays)} USD of it, the price, goes into the pool's reserve and ${U(LONG.fee)} USD, the fee, to the pool's fees; you receive ${B(LONG.out)} BTC. Selling ${B(SHORT.sold)} BTC: you hand over ${B(SHORT.total)} BTC; ${B(SHORT.sold)} BTC of it goes into the pool's reserve and ${B(SHORT.fee)} BTC, the fee, to the pool's fees; you receive ${U(SHORT.gets)} USD.`);
        expect(text(fig.querySelector("figcaption"))).toContain("Either way it is 0.1% of all you handed over.");
    });

    it("the page on fees: what the exchange charges nothing for is a list of seven things, each a claim; the most a fee can be is the example's; the network's fuel is said once and as no fee of the exchange", async () => {
        const { doc } = await open("?tick=off&flags=network#doc=fees");
        const said = (k: string) => [...doc.querySelectorAll(`article.doc [data-claim="${k}"]`)].map(text);
        // (the list stands directly under its heading; an item names the thing first, in bold, and every word of it is a claim)
        const list = doc.querySelector("article.doc #free-list")!;
        expect(text(list.previousElementSibling)).toBe("What the exchange charges nothing for");
        expect([...list.querySelectorAll("li")].map((li) => [text(li.querySelector("b")), [...li.querySelectorAll("[data-claim]")].map((c) => c.getAttribute("data-claim")), text(li) === [...li.querySelectorAll("[data-claim]")].map(text).join(" ")])).toEqual([
            ["Resting an order.", ["maker-free"], true],
            ["Cancelling an order.", ["cancel-free"], true],
            ["Collecting what an order sold for.", ["collect-free"], true],
            ["Depositing and withdrawing.", ["wallet-free"], true],
            ["Entering the pool with both tokens in its proportion.", ["enter-both", "enter-fee"], true],
            ["Leaving the pool.", ["exit-free"], true],
            ["Making a market.", ["create-free"], true],
        ]);
        expect(text(doc.querySelector("article.doc p.lead"))).toContain(`a pool of ${B(POOL.base)} BTC and ${U(POOL.quote, 0)} USD and a fee of 0.1%.`);
        expect(said("fee-max")).toEqual([`It can be anything from nothing to ${Number(FEE_MOST_PPM) / 1e4}%.`]);
        expect(said("network-fuel")).toEqual(["Every transaction you send also uses your account\u2019s fuel, which the network meters for the transaction\u2019s size, its computing and the storage it takes. That is the network\u2019s charge, not a fee of the exchange, and the exchange receives none of it."]);
        expect(text(doc.querySelector("article.doc"))!.match(/fuel/gi)!.length).toBe(1);
    });

    it("the page on fees says of margin that it is not here directly before the paragraph on what margin adds, in words of that place; where margin is on it says nothing", async () => {
        const notes = (doc: Document) => [...doc.querySelectorAll("article.doc [data-nothere]")].map((note) => [note.getAttribute("data-nothere"), text(note.querySelector("span")), note.nextElementSibling!.querySelector("[data-claim]")!.getAttribute("data-claim")]);
        expect(notes((await open("?tick=off#doc=fees")).doc)).toEqual([["margin", "Not on this network. The next paragraph says what a margin trade can cost beside the fee, where margin is switched on. What is on this network", "interest-rate"]]);
        expect(notes((await open("?tick=off&flags=network#doc=fees")).doc)).toEqual([]);
    });
});
