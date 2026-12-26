// The note of a press, as the vault's own page takes it for one visit (chosen.ts `chosenFor`): asked for where a press
// can be behind the round, and NOT in a round nobody pressed for (gofractally/psibase#3208).
import { afterEach, describe, expect, it, vi } from "vitest";

import { chosenFor, noteChosen } from "./chosen";

describe("the note that the visitor chose an account for an app, for one visit of the vault's own page", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });
    const NOW = 1_800_000_000_000;
    /** The node, for this host: what was put under each slot, taken once; 404 where there is none. */
    const node = () => {
        const kept = new Map<string, string>();
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            asked.push(`${init.method} ${url}`);
            const slot = /^\/common\/transit\/([a-z]+)(\/take)?$/.exec(url);
            if (!slot) return new Response("", { status: 404 });
            if (init.method === "PUT") return kept.set(slot[1], String(init.body)), new Response(null, { status: 204 });
            const value = kept.get(slot[1]);
            kept.delete(slot[1]);
            return value === undefined ? new Response("", { status: 404 }) : new Response(value, { status: 200 });
        });
        return { kept, asked };
    };
    const at = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);

    it("in a round a person can have pressed for, it is asked for, once, and says what was noted for that app and that account; it is gone once taken", async () => {
        const { kept, asked } = node();
        at(NOW);
        await noteChosen("tokens", "alice4");
        expect(await chosenFor("tokens", "alice4", false)).toBe(true);
        expect(asked).toEqual(["PUT /common/transit/chosen", "POST /common/transit/chosen/take"]);
        expect(kept.size).toBe(0);
        expect(await chosenFor("tokens", "alice4", false)).toBe(false);
    });
    it("in such a round a note for another app or another account says no, and is gone all the same", async () => {
        const { kept } = node();
        at(NOW);
        await noteChosen("tokens", "alice4");
        expect(await chosenFor("wallet", "alice4", false)).toBe(false);
        expect(kept.size).toBe(0);
        await noteChosen("tokens", "alice4");
        expect(await chosenFor("tokens", "bob5", false)).toBe(false);
        expect(kept.size).toBe(0);
    });
    it("IN A ROUND NOBODY PRESSED FOR THE NODE IS ASKED NOTHING: no press is behind it, so the answer is no without a question that would find nothing", async () => {
        const { asked } = node();
        expect(await chosenFor("tokens", "alice4", true)).toBe(false);
        expect(asked).toEqual([]);
    });
    it("and a note that waits is neither used by such a round nor taken away by it: it stays for the round it was written for", async () => {
        const { kept, asked } = node();
        at(NOW);
        await noteChosen("tokens", "alice4");
        expect(await chosenFor("tokens", "alice4", true)).toBe(false);
        expect(asked).toEqual(["PUT /common/transit/chosen"]);
        expect(kept.size).toBe(1);
        expect(await chosenFor("tokens", "alice4", false)).toBe(true);
    });
});
