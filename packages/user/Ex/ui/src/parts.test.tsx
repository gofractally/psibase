// @vitest-environment happy-dom
// THE PLACES OF THE PAGE ON A NETWORK (parts.ts) and the part fetched when it is first asked for (lib/late.ts):
// that the place the address names is asked for at once and no other place is, what stands until a part has come,
// that it is drawn the moment it has, in the first drawing where it is already here, and that it is fetched once.
// (The tests of the page itself draw over parts-mock.ts, where every place is in the one file.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { late } from "./lib/late";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
const draw = async (what: React.ReactNode) => {
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(what));
    return document.getElementById("root")!;
};
const shut = () => act(async () => root?.unmount());
afterEach(shut);

/** A part whose coming the test decides. `fetched`: how often it was fetched; `waits`: how often what stands in its place was drawn. */
const part = () => {
    const state = { fetched: 0, waits: 0, come: () => {}, fail: () => {} }; // prettier-ignore
    const Waiting = () => {
        state.waits++;
        return <p id="wait">not here yet</p>;
    };
    const Part = late<{ name: string }>(() => {
        state.fetched++;
        return new Promise((ok, no) => {
            state.come = () => ok(({ name }) => <p id="part">the part, given {name}</p>);
            state.fail = () => no(new Error("not fetched"));
        });
    }, <Waiting />);
    return { Part, state };
};

describe("a part fetched when it is first asked for", () => {
    it("has what stands in its place until it has come, and is drawn the moment it has, with what it was given", async () => {
        const { Part, state } = part();
        const at = await draw(<Part name="one" />);
        expect(at.textContent).toBe("not here yet");
        await act(async () => state.come());
        expect(at.textContent).toBe("the part, given one");
    });

    it("is drawn in the first drawing where it is already here: nothing stands in its place first", async () => {
        const { Part, state } = part();
        const asked = Part.ask();
        state.come();
        await asked;
        const at = await draw(<Part name="two" />);
        expect(at.textContent).toBe("the part, given two");
        expect(state.waits).toBe(0);
    });

    it("is fetched once, however often it is asked for and drawn", async () => {
        const { Part, state } = part();
        void Part.ask();
        void Part.ask();
        const at = await draw(<><Part name="a" /><Part name="b" /></>); // prettier-ignore
        await act(async () => state.come());
        expect(at.textContent).toBe("the part, given athe part, given b");
        await shut();
        await draw(<Part name="c" />);
        expect(state.fetched).toBe(1);
    });

    it("is asked for again where it is next drawn, after a fetch that failed", async () => {
        const { Part, state } = part();
        const at = await draw(<Part name="one" />);
        await act(async () => state.fail());
        expect(at.textContent).toBe("not here yet");
        await shut();
        const again = await draw(<Part name="one" />);
        expect(state.fetched).toBe(2);
        await act(async () => state.come());
        expect(again.textContent).toBe("the part, given one");
    });
});

describe("the places of the page on a network", () => {
    // Each place's own file, as parts.ts names it: a test here records which of them the page fetched.
    const FILES = { landing: "./landing/landing", docs: "./docs/docs", markets: "./components/markets", trade: "./trade", dialogs: "./components/dialogs" };
    /** The page's places loaded at an address: the files fetched by the time everything asked for has come. */
    const fetchedAt = async (address: string) => {
        (window as unknown as Happy).happyDOM.setURL("https://ex.test/" + address);
        vi.resetModules();
        const fetched: string[] = [];
        for (const [name, file] of Object.entries(FILES))
            vi.doMock(file, () => {
                fetched.push(name);
                const Nothing = () => null;
                return { default: Nothing, MarketsHome: Nothing, NewMarket: Nothing };
            });
        await import("./parts");
        await vi.dynamicImportSettled();
        for (const file of Object.values(FILES)) vi.doUnmock(file);
        return fetched;
    };

    it.each([
        ["", "landing"],
        ["#home&at=limits", "landing"],
        ["#docs", "docs"],
        ["#doc=margin", "docs"],
        ["#markets", "markets"],
        ["#market=1", "trade"],
        ["?market=1", "trade"],
    ])("at the address '%s' the page asks at once for the place it names, and for no other: %s", async (address, place) => {
        expect(await fetchedAt(address)).toEqual([place]);
    });
});
