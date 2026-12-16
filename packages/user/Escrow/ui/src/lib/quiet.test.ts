import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { SELLER_WORDS, type ViewState, leavingOnViewChange, quietProps } from "./quiet";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

describe("a new deal's Seller", () => {
    // THE FAULT THIS HOLDS OFF: a field that takes an account's name read by a password manager as a sign-in's
    // (a `name`, a describing placeholder, a word such as "account" in its id).
    it("says nothing a password manager takes for a sign-in, and its placeholder is an example", () => {
        const props = quietProps(SELLER_WORDS);
        expect([props.id, props.placeholder, props.name, props.autoComplete, props.autoCapitalize, props.spellCheck]).toEqual(["seller", "alice", undefined, "off", "none", false]);
        for (const word of [props.id, props.placeholder, props["aria-label"]]) if (word !== undefined) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
    });
    it("is made with those words, given last, with nothing of its own a manager reads; its label points at it", () => {
        const page = read("../pages/new-deal.tsx");
        const from = page.indexOf('<Label htmlFor="seller">');
        const input = page.slice(page.indexOf("<Input", from), page.indexOf("/>", page.indexOf("<Input", from)));
        expect(input.trimEnd().endsWith("{...quietProps(SELLER_WORDS)}")).toBe(true);
        expect(input).not.toMatch(/placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
        expect(page).toMatch(/leaveField\(\);\s*if \(ready\) setStated\(true\);/);
    });
});

describe("a change of place", () => {
    it("leaves the field as a navigation starts and when the place has changed, and the router listens for it", () => {
        const state = (key: string, navigation = "idle"): ViewState => ({ location: { key }, navigation: { state: navigation } });
        let left = 0;
        const told = leavingOnViewChange(() => void left++);
        told(state("a"));
        told(state("a"));
        expect(left).toBe(0);
        told(state("a", "loading"));
        told(state("b"));
        told(state("b"));
        expect(left).toBe(2);
        expect(read("../router.tsx")).toMatch(/router\.subscribe\(leavingOnViewChange\(\)\);/);
    });
});
