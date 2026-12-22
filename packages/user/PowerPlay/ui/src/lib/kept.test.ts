import { beforeEach, describe, expect, it, vi } from "vitest";

import { addCounts, addPoints, keepRate, keptCounts, keptPoints, keptRate } from "./kept";

/** A browser's storage, as a page loaded again finds it. */
const store = () => {
    const kept = new Map<string, string>();
    return {
        kept,
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => void kept.set(key, value),
        removeItem: (key: string) => void kept.delete(key),
    };
};
let tab = store();
beforeEach(() => {
    tab = store();
    vi.stubGlobal("sessionStorage", tab);
});

describe("the session's counts", () => {
    it("go on from where they were when the page is loaded again, an account its own", () => {
        expect(keptCounts("alice")).toEqual({ proofs: 0, shares: 0 });
        expect(addCounts("alice", 4, 114_916)).toEqual({ proofs: 4, shares: 114_916 });
        expect(addCounts("alice", 1, 10_000)).toEqual({ proofs: 5, shares: 124_916 });
        expect(keptCounts("alice")).toEqual({ proofs: 5, shares: 124_916 });
        expect(keptCounts("bob")).toEqual({ proofs: 0, shares: 0 });
        // Nobody's are nothing.
        expect(keptCounts("")).toEqual({ proofs: 0, shares: 0 });
        // They are this tab's: a new tab starts at nothing.
        expect(tab.kept.size).toBe(1);
        vi.stubGlobal("sessionStorage", store());
        expect(keptCounts("alice")).toEqual({ proofs: 0, shares: 0 });
    });

    it("count the points too, whoever is signed in", () => {
        expect(keptPoints()).toBe(0);
        expect(addPoints(1_250_620)).toBe(1_250_620);
        expect(addPoints(559_000)).toBe(1_809_620);
        expect(keptPoints()).toBe(1_809_620);
    });

    it("keep the tries a second the device last made", () => {
        expect(keptRate()).toBe(0);
        expect(keepRate(1_862.4)).toBe(1_862.4);
        expect(keptRate()).toBe(1_862.4);
    });

    it("are nothing where what is kept is no count", () => {
        tab.kept.set("powerplay.session.alice", JSON.stringify({ proofs: -3, shares: "many" }));
        tab.kept.set("powerplay.session.points", JSON.stringify("lots"));
        expect(keptCounts("alice")).toEqual({ proofs: 0, shares: 0 });
        expect(keptPoints()).toBe(0);
    });

    it("are kept while the page stays open where the browser refuses storage", () => {
        const denied = () => {
            throw new Error("denied");
        };
        vi.stubGlobal("sessionStorage", { getItem: denied, setItem: denied });
        expect(addCounts("carol", 1, 5)).toEqual({ proofs: 1, shares: 5 });
        expect(addCounts("carol", 1, 5)).toEqual({ proofs: 2, shares: 10 });
        expect(addPoints(3)).toBe(3);
        expect(addPoints(4)).toBe(7);
        // (Storage that takes them again has them from then on.)
        vi.stubGlobal("sessionStorage", tab);
        expect(addPoints(1)).toBe(8);
        expect(tab.kept.has("powerplay.session.points")).toBe(true);
    });
});
