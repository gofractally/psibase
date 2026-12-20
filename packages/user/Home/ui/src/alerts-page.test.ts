// WHEN THE LIST OF ALERTS GIVES WAY TO A NOTICE OF HOME'S OWN (alerts-page.ts `saysMore`): what Home's notices under
// the bar say now, held against what they said before. (The bell kept in its place, and the document's record that
// tells of a notice, need a page: the walk on the made-up-data page plays them, e2e/badges-steps.mjs.)
import { describe, expect, it } from "vitest";

import { saysMore } from "./alerts-page";

describe("Home's notices under the bar say something they did not say before", () => {
    it("one more notice is news", () => {
        expect(saysMore([], ["Mail sent a transaction"])).toBe(true);
        expect(saysMore(["Mail sent a transaction"], ["Mail sent a transaction", "Wallet sent a transaction"])).toBe(true);
    });
    it("a notice that says more than it did is news", () => {
        expect(saysMore(["Mail sent a transaction"], ["Mail sent 2 transactions"])).toBe(true);
    });
    it("the same notices are no news, in whatever order they stand", () => {
        expect(saysMore(["a", "b"], ["a", "b"])).toBe(false);
        expect(saysMore(["a", "b"], ["b", "a"])).toBe(false);
        expect(saysMore([], [])).toBe(false);
    });
    it("a notice that left is no news", () => {
        expect(saysMore(["a", "b"], ["a"])).toBe(false);
        expect(saysMore(["a"], [])).toBe(false);
    });
});
