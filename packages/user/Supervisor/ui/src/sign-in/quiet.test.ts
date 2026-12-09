// @vitest-environment node
import { describe, expect, it } from "vitest";

import { QUIET_KEY, isQuietRound } from "./quiet";

const storage = () => {
    const kept = new Map<string, string>();
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k), kept };
};
const q = (text: string) => new URLSearchParams(text);

describe("whether a round at the sign-in page is quiet (sent back instead of asked)", () => {
    it("a round a page started by itself is quiet, and so is its return from the entering page within a minute, for that app only", () => {
        const s = storage();
        expect(isQuietRound(q("app=home&quiet=1"), s, "home", 1000)).toBe(true);
        expect(isQuietRound(q("app=home"), s, "home", 30_000)).toBe(true);
        expect(isQuietRound(q("app=tokens"), s, "tokens", 30_000)).toBe(false);
        expect(isQuietRound(q("app=home"), s, "home", 61_001)).toBe(false);
    });
    it("A PRESS IS NEVER QUIET: within the minute of a quiet try it is asked, and the note is gone for the rest of its round", () => {
        const s = storage();
        isQuietRound(q("app=home&quiet=1"), s, "home", 1000);
        // The person presses Sign in two seconds later.
        expect(isQuietRound(q("app=home&asked=1"), s, "home", 3000)).toBe(false);
        expect(s.kept.has(QUIET_KEY)).toBe(false);
        // The pressed round comes back from the entering page, which carries no word: still not quiet.
        expect(isQuietRound(q("app=home"), s, "home", 4000)).toBe(false);
        // Both words: the press wins.
        expect(isQuietRound(q("app=home&quiet=1&asked=1"), s, "home", 5000)).toBe(false);
    });
    it("with no note and no word a round is not quiet; with storage that throws, only the word in the address counts", () => {
        expect(isQuietRound(q("app=home"), storage(), "home", 1)).toBe(false);
        const broken = { getItem: () => { throw new Error("no"); }, setItem: () => { throw new Error("no"); }, removeItem: () => { throw new Error("no"); } };
        expect(isQuietRound(q("quiet=1"), broken, "home", 1)).toBe(true);
        expect(isQuietRound(q("asked=1&quiet=1"), broken, "home", 1)).toBe(false);
        expect(isQuietRound(q(""), broken, "home", 1)).toBe(false);
    });
});
