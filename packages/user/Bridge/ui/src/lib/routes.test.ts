import { describe, expect, it } from "vitest";

import { HISTORY, SEND, type Ways, goOn, leaving, leftFor } from "./routes";

const ways = (answer: () => Promise<unknown> = () => Promise.resolve()) => {
    const replaced: string[] = [];
    const asked: string[] = [];
    const w: Ways = { replace: (path) => void replaced.push(path), ask: (path) => (asked.push(path), answer()) };
    return { w, replaced, asked };
};

describe("going on to the page the person left", () => {
    it("in a frame asks the dock and loads nothing itself", () => {
        const { w, replaced, asked } = ways();
        goOn(SEND, true, w);
        expect(asked).toEqual([SEND]);
        expect(replaced).toEqual([]);
    });

    it("on a tab of its own puts the page in its place and asks nobody", () => {
        const { w, replaced, asked } = ways();
        goOn(HISTORY, false, w);
        expect(replaced).toEqual([HISTORY]);
        expect(asked).toEqual([]);
    });

    it("in a frame, a refusal of the dock's is taken: nothing is loaded and nothing is thrown", async () => {
        const unhandled: unknown[] = [];
        const hear = (e: unknown) => void unhandled.push(e);
        process.on("unhandledRejection", hear);
        const { w, replaced } = ways(() => Promise.reject(new Error("refused: busy")));
        expect(() => goOn(SEND, true, w)).not.toThrow();
        await new Promise((r) => setTimeout(r, 20));
        process.off("unhandledRejection", hear);
        expect(unhandled).toEqual([]);
        expect(replaced).toEqual([]);
    });
});

describe("the page the person left", () => {
    const kept = () => {
        const m = new Map<string, string>();
        return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
    };

    it("is given once, and only if it is one of the bridge's own two pages", () => {
        const k = kept();
        leaving(SEND, k);
        expect(leftFor(k)).toBe(SEND);
        expect(leftFor(k)).toBeNull();
        leaving("https://elsewhere.example/", k);
        expect(leftFor(k)).toBeNull();
        leaving("/token/x/terms", k);
        expect(leftFor(k)).toBeNull();
    });
});
