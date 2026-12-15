import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { TO_HINT, TO_WORDS, type ViewState, leavingOnViewChange, quietProps } from "./quiet";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const state = (key: string, navigation = "idle"): ViewState => ({ location: { key }, navigation: { state: navigation } });

describe('Send\'s "To"', () => {
    it("says nothing a password manager takes for a sign-in, and its placeholder is an example", () => {
        const props = quietProps(TO_WORDS);
        expect(props.id).toBe("send-to");
        expect(props.placeholder).toBe("alice or alice@network");
        expect(props.name).toBeUndefined();
        expect(props.autoComplete).toBe("off");
        expect(props.autoCorrect).toBe("off");
        expect(props.autoCapitalize).toBe("none");
        expect(props.spellCheck).toBe(false);
        for (const word of [props.id, props.placeholder, props["aria-label"]]) if (word !== undefined) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
    });

    const send = read("../pages/send.tsx");
    const field = send.slice(send.indexOf('<Label htmlFor="send-to">'), send.indexOf('<Label htmlFor="send-amount"'));

    it("is made with those words, given last, and with nothing of its own a manager reads", () => {
        expect(field).toContain("{...quietProps(TO_WORDS)}");
        const input = field.slice(field.indexOf("<Input"), field.indexOf("/>", field.indexOf("<Input")));
        expect(input.trimEnd().endsWith("{...quietProps(TO_WORDS)}")).toBe(true);
        expect(input).not.toMatch(/placeholder=|name=|\bid=|autoComplete=|aria-label=/);
        expect(field.match(/<Input/g)).toHaveLength(1);
        // (The label a person reads: one word, and not one of a manager's.)
        expect(field).toContain('<Label htmlFor="send-to">To</Label>');
        expect(send).not.toMatch(/Account name, or name@network/);
    });

    it("has what is said of it ABOVE the field: the hint, what is wrong, the other network", () => {
        const at = (text: string) => {
            const index = field.indexOf(text);
            expect(index, text).toBeGreaterThan(-1);
            return index;
        };
        const input = at("<Input");
        expect(at("{TO_HINT}")).toBeLessThan(input);
        expect(at("{toError}")).toBeLessThan(input);
        expect(at('data-testid="send-other-network"')).toBeLessThan(input);
        // (Nothing is said under it.)
        expect(field.slice(field.indexOf("/>", input)).replace(/[\s/>]|<\/div>|<div className="space-y-1.5"|<div|className="[^"]*"/g, "")).toBe("");
        expect(TO_HINT).not.toMatch(/account name/i);
    });

    it("has Safari's own buttons hidden in it", () => {
        expect(read("../wallet.css")).toMatch(/input\[data-form-type="other"\]::-webkit-credentials-auto-fill-button,\s*input\[data-form-type="other"\]::-webkit-contacts-auto-fill-button \{[^}]*display: none !important/);
    });
});

describe("a change of view", () => {
    it("leaves the field as a navigation starts and when the place has changed, and at no other time", () => {
        let left = 0;
        const told = leavingOnViewChange(() => void left++);
        // (The first word of where the person is: nothing changed.)
        told(state("a"));
        told(state("a"));
        expect(left).toBe(0);
        told(state("a", "loading"));
        expect(left).toBe(1);
        told(state("b"));
        expect(left).toBe(2);
        told(state("b"));
        expect(left).toBe(2);
        told(state("c"));
        expect(left).toBe(3);
    });

    it("is listened for by the wallet's router, with the library's own leaving", () => {
        expect(read("../router.tsx")).toMatch(/router\.subscribe\(leavingOnViewChange\(\)\);/);
    });
});

describe("the approval page as a question's sheet", () => {
    it("ends shortly after its last line when framed, and keeps its room at the bottom on a page of its own", () => {
        const page = read("../../approve.html");
        expect(page).toMatch(/main \{[^}]*padding: 1\.25rem 1rem 4rem;/);
        expect(page).toMatch(/html\[data-framed\] main \{\s*padding-bottom: 1rem;/);
        expect(read("../approve/main.ts")).toMatch(/if \(framed\(\)\) document\.documentElement\.dataset\.framed = "";/);
    });
});
