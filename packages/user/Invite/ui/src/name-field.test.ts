import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { LABEL, LONGEST, RULE, WORDS, asTyped, nameField } from "./name-field";

/** An element, as far as the field's making goes. */
const element = (attributes: Record<string, string> = {}) => {
    const has = new Map(Object.entries(attributes));
    return {
        has,
        maxLength: -1,
        setAttribute: (name: string, value: string) => void has.set(name, String(value)),
        removeAttribute: (name: string) => void has.delete(name),
    };
};

describe("the field where a new account's name is chosen", () => {
    it("says nothing a password manager takes for a sign-in: no name, no such word in its id, example or label", () => {
        const made = element({ name: "username", autocomplete: "username", id: "name" });
        nameField(made as unknown as HTMLInputElement);
        expect(made.has.has("name")).toBe(false);
        expect(made.has.get("autocomplete")).toBe("off");
        for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) expect(made.has.get(name), name).toBe(value);
        for (const word of [made.has.get("id"), made.has.get("placeholder"), made.has.get("aria-label"), LABEL]) if (word !== undefined) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
        expect(made.has.get("id")).toBe(WORDS.id);
        // (An example of a name, which the rule allows as it stands.)
        expect(asTyped(made.has.get("placeholder")!)).toBe(made.has.get("placeholder"));
        expect(made.has.get("placeholder")!.length).toBeGreaterThanOrEqual(8);
        expect(made.maxLength).toBe(LONGEST);
    });

    it("states the rule the service has: eight or more, and no upper end it does not have", () => {
        expect(RULE).toBe("8 or more lowercase letters, digits or hyphens, starting with a letter.");
        expect(RULE).not.toMatch(/8 to 10/);
        expect(LONGEST).toBe(24);
    });

    it("takes what is typed as a name is written, and asks nobody to fix it", () => {
        expect(asTyped("Alice123")).toBe("alice123");
        expect(asTyped("  al ice_12.3!")).toBe("alice123");
        expect(asTyped("alice@network")).toBe("alicenetwork");
        expect(asTyped("álice")).toBe("lice");
        // (A name starts with a letter: a digit or a hyphen before the first one is not taken.)
        expect(asTyped("9-alice-1")).toBe("alice-1");
        expect(asTyped("-")).toBe("");
        expect(asTyped("alice-1-")).toBe("alice-1-");
        expect(asTyped("a".repeat(30))).toBe("a".repeat(18));
        expect(asTyped("")).toBe("");
    });
});

describe("the page the field is on (accept.ts, read as it is written)", () => {
    const source = readFileSync(new URL("./accept.ts", import.meta.url), "utf8");
    const style = readFileSync(new URL("../public/accept.css", import.meta.url), "utf8");

    it("puts the rule and what went wrong ABOVE the field, and the button under it", () => {
        // (Under the button, small: "Other options", which is no second button and no field. accept.css `.other`.)
        expect(source).toMatch(/form\.append\(label, says, alert, field, go, other, note\);/);
        expect(source).toMatch(/const other = el\("button", "Other options", "other"\);/);
        expect(source.match(/el\("input"\)/g)).toHaveLength(1);
        expect(style).toMatch(/\.other \{[^}]*min-height: 44px/);
        expect(source.match(/form\.append\(/g)).toHaveLength(1);
    });

    it("makes the field by the one maker, and declares nothing of a sign-in on it", () => {
        expect(source).toMatch(/const input = nameField\(el\("input"\)\);/);
        expect(source).not.toMatch(/autocomplete\s*=|input\.name\s*=|input\.id\s*=|"username"/);
        expect(source).not.toMatch(/8 to 10/);
        expect(source).not.toMatch(/credentials\s*\.\s*(get|create)\s*\(|mediation/);
    });

    it("leaves the field as the person goes on in the other window, and as the page turns to what is over", () => {
        expect(source).toMatch(/busy = true;\s*alert\.hidden = true;[^;]*\s*leaveField\(\);\s*input\.disabled = true;/);
        // (Every place the page's content is replaced leaves the field first.)
        const replaced = [...source.matchAll(/main\.replaceChildren\(/g)];
        expect(replaced).toHaveLength(2);
        for (const at of replaced) expect(source.slice(at.index! - 40, at.index!)).toMatch(/leaveField\(\);\s*$/);
    });

    it("takes what is typed through the one rule", () => {
        expect(source).toMatch(/const typed = asTyped\(input\.value\);\s*if \(typed !== input\.value\) input\.value = typed;/);
    });

    it("hides the buttons Safari draws inside a field", () => {
        expect(style).toMatch(/\.field input::-webkit-credentials-auto-fill-button, \.field input::-webkit-contacts-auto-fill-button \{[^}]*display: none !important/);
    });
});
