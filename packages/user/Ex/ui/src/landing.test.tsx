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
import { AFTER_SALES, BEFORE_SALES, DEAR, FALL, LEVEL, LONG, POOL, SALES, TESTED, interest, ratePath, standing } from "./lib/example";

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

    it("a network with no market yet: the landing page's one action is the first market, or Sign in for nobody", async () => {
        const mine = await open("?tick=off&markets=none");
        expect(at(mine.doc)).toBe(LANDING);
        expect([...mine.doc.querySelectorAll("#app .primary, #app .first")].map((b) => [b.id, b.textContent])).toEqual([["firstmarket", "New market"]]);
        const nobody = await open("?tick=off&markets=none&show=signedout");
        expect([...nobody.doc.querySelectorAll("#app .primary, #app .first")].map((b) => [b.id, b.textContent])).toEqual([["firstmarket", "Sign in"]]);
        expect(nobody.asked).toHaveBeenCalledTimes(0);
        await press(nobody.doc.querySelector("#firstmarket"));
        expect(nobody.asked).toHaveBeenCalledTimes(1);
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

describe("the top markets where nothing answers their 24 hours or keeps a star (a network: the mock's ?flags=network)", () => {
    it("are drawn of the list of markets alone: the price, the pool and the fee, a dash where the change and the volume would be, a level line, no star; the first markets made, and the way into trading opens the first of them", async () => {
        const { doc } = await open("?tick=off&flags=network");
        const cards = [...doc.querySelectorAll("#landing #markets .card")];
        // (the list itself, as the hooks answer it: the eight made first are the eight lowest numbers)
        const { hooks } = (await import("#hooks")) as unknown as { hooks: { markets(first: number, after: null): (handler: (list: { id: number }[]) => void) => () => void } };
        let made: number[] = [];
        await act(async () => hooks.markets(100, null)((list) => void (made = list.map((m) => m.id).sort((a, b) => a - b)))());
        expect(made.length).toBeGreaterThan(8);
        expect(cards.map((c) => Number(c.getAttribute("data-mk"))).sort((a, b) => a - b)).toEqual(made.slice(0, 8));
        for (const card of cards) {
            const stat = (name: string) => text([...card.querySelectorAll(".stat")].find((x) => x.querySelector("small")?.textContent === name)?.querySelector("b"));
            expect(text(card.querySelector(".px b"))).toMatch(/^[\d.,]+$/);
            expect([text(card.querySelector(".chg")), stat("Volume 24h")]).toEqual(["—", "—"]);
            expect(stat("Pool")).toMatch(/^[\d.,]+[KMB]? \S/);
            expect(stat("Fee")).toMatch(/^[\d.]+%$/);
            expect([card.querySelectorAll(".spark.none").length, card.querySelectorAll(".spark:not(.none)").length, card.querySelectorAll(".star").length]).toEqual([1, 0, 0]);
            expect([...card.querySelectorAll(".acts button")].map((b) => b.textContent)).toEqual(["Buy", "Sell"]);
        }
        expect(doc.querySelector("#trade")?.getAttribute("href")).toBe("#market=" + made[0]);
        await press(cards[0].querySelector(".open"));
        expect(at(doc)).toMatch(/^market: ./);
    });

    it("the list of all markets offers no Favourites and no star, and says a dash for what is not answered", async () => {
        const { doc } = await open("?tick=off&flags=network#markets&list");
        expect(doc.querySelectorAll("#app[data-at=markets] tr[data-mk]").length).toBeGreaterThan(8);
        expect(doc.querySelectorAll("#app .star").length).toBe(0);
        expect([...doc.querySelectorAll("#app[data-at=markets] button")].some((b) => /Favourites/.test(b.textContent ?? ""))).toBe(false);
        expect(new Set([...doc.querySelectorAll("#app[data-at=markets] tr[data-mk] .chg")].map((c) => c.textContent))).toEqual(new Set(["—"]));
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
    it("sees the landing page whole, the list of all markets and every page of the docs, and is not asked to sign in for any of it", async () => {
        const { doc, asked } = await open("?tick=off&show=signedout");
        expect(at(doc)).toBe(LANDING);
        expect(SECTIONS.filter((id) => doc.getElementById(id))).toEqual(SECTIONS);
        expect(doc.querySelectorAll("#landing #markets .card").length).toBeGreaterThan(3);
        for (const d of DOCS) {
            await press(doc.querySelector(`#how [data-door="${d.name}"]`));
            expect(at(doc)).toBe("docs: " + d.title);
            await press(doc.querySelector("#brand"));
        }
        await press(doc.querySelector("#top nav a"));
        expect(at(doc)).toMatch(/^markets: /);
        await press(doc.querySelector("#brand"));
        // a card opens its market for them too
        await press(doc.querySelector("#landing #markets .card .open"));
        expect(at(doc)).toMatch(/^market: ./);
        expect(asked).toHaveBeenCalledTimes(0);
    });

    it("is asked where an account is needed: Buy on a card asks, and the market is where they come back to", async () => {
        const { doc, asked } = await open("?tick=off&show=signedout");
        await press(doc.querySelector("#landing #markets .card [data-buy]"));
        expect(asked).toHaveBeenCalledTimes(1);
        expect(at(doc)).toMatch(/^market: ./);
        expect(location.hash).toMatch(/^#market=\d+&side=buy$/);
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
});
