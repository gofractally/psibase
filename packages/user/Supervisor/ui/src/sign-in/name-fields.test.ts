import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { IMPORT_WORDS, PARTNER_WORDS, quietField } from "./name-fields";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const element = (attributes: Record<string, string> = {}) => {
    const has = new Map(Object.entries(attributes));
    return { has, setAttribute: (name: string, value: string) => void has.set(name, String(value)), removeAttribute: (name: string) => void has.delete(name) };
};

describe("the sign-in page's fields that take a name and are not the sign-in", () => {
    it.each([
        ["the new recovery partner", PARTNER_WORDS],
        ["whose key is imported", IMPORT_WORDS],
    ])("%s: nothing a password manager takes for a sign-in, an example as the placeholder", (_, words) => {
        const made = element({ name: "username", autocomplete: "username" });
        quietField(made as unknown as HTMLInputElement, words);
        expect(made.has.has("name")).toBe(false);
        for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) expect(made.has.get(name), name).toBe(value);
        expect(made.has.get("placeholder")).toBe("alice");
        expect(made.has.get("aria-label")).toBeTruthy();
        for (const word of [made.has.get("id"), made.has.get("placeholder"), made.has.get("aria-label")]) if (word !== undefined) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
    });

    it("manage.ts makes the partner's field with those words and none of its own", () => {
        const source = read("./manage.ts");
        expect(source).toMatch(/const input = quietField\(el\("input", \{ class: "si-input" \}\), PARTNER_WORDS\);/);
        expect(source).not.toMatch(/new partner's account/);
        expect(source.slice(source.indexOf("PARTNER_WORDS);"), source.indexOf("form.append(input, submit);"))).not.toMatch(/input\.(placeholder|name|id|autocomplete)\s*=/);
    });

    it("account.ts makes the import's field with those words, none of its own, and what is said above it", () => {
        const source = read("./account.ts");
        expect(source).toMatch(/const name = quietField\(document\.createElement\("input"\), IMPORT_WORDS\);/);
        const made = source.slice(source.indexOf("IMPORT_WORDS);"), source.indexOf("list.append(hint, name, key, go);"));
        expect(made.length).toBeGreaterThan(100);
        expect(made).not.toMatch(/name\.(placeholder|name|id|autocomplete)\s*=/);
        expect(source).not.toMatch(/placeholder = "account name"/);
        expect(source).toMatch(/list\.append\(hint, name, key, go\);/);
    });

    it("the page hides Safari's own buttons in such a field", () => {
        expect(read("../../sign-in.html")).toMatch(/input\[data-form-type="other"\]::-webkit-credentials-auto-fill-button,\s*input\[data-form-type="other"\]::-webkit-contacts-auto-fill-button \{[^}]*display: none !important/);
    });
});
