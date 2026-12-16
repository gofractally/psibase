// @vitest-environment happy-dom
// (The library's index, which the fields' words come through, reads the page's address as it loads.)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { FEES_PAID_TO_WORDS, FREEZE_SEARCH_WORDS, NO_NAME, PAYMENT_APP_WORDS, quietProps } from "./quiet";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

// THE FAULT THIS HOLDS OFF: a field that takes an account's name read by a password manager as a sign-in's. The
// search of accounts to freeze had the id `account-search` and the placeholder "Account name prefix"; the billing
// field's placeholder was "Enter account name".
describe("Config's fields that take an account's name", () => {
    it("say nothing a password manager takes for a sign-in: an example, no name, an id without its words", () => {
        for (const [words, id, example] of [[FREEZE_SEARCH_WORDS, "freeze-search", "ali"], [PAYMENT_APP_WORDS, "resource-provider-app", "x-portal"]] as const) {
            const props = quietProps(words);
            expect([props.id, props.placeholder, props.name, props.autoComplete, props.autoCapitalize, props.spellCheck]).toEqual([id, example, undefined, "off", "none", false]);
            for (const word of [props.id, props.placeholder]) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
        }
        expect(FEES_PAID_TO_WORDS).toEqual({ example: "alice" });
        expect(NO_NAME).toEqual({ name: undefined });
    });
    it("are made with those words, given last, and no page of Config writes a manager's word into a placeholder or an id", () => {
        const freeze = read("../pages/freeze-accounts.tsx");
        expect(freeze).toMatch(/<field\.TextField\s+label="Search by the first letters"\s+\{\.\.\.quietProps\(FREEZE_SEARCH_WORDS\)\}\s*\/>/);
        const providers = read("../pages/resource-providers.tsx");
        const from = providers.indexOf('<Label htmlFor="resource-provider-app">');
        const input = providers.slice(providers.indexOf("<Input", from), providers.indexOf("/>", providers.indexOf("<Input", from)));
        expect(input.trimEnd().endsWith("{...quietProps(PAYMENT_APP_WORDS)}")).toBe(true);
        expect(input).not.toMatch(/placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
        // (What Billing's field is in the page: components/billing.test.tsx.)
        expect(read("../components/billing.tsx")).not.toMatch(/FieldAccountExisting/);
        expect(read("../pages/branding.tsx")).toMatch(/<field\.TextField label="Network name" \{\.\.\.NO_NAME\} \/>/);
        for (const path of ["../pages/freeze-accounts.tsx", "../pages/resource-providers.tsx", "../components/billing.tsx", "../pages/branding.tsx"])
            // (One-line text fields: a memo's text area is nobody's sign-in to any manager.)
            for (const [field] of read(path).matchAll(/<(?:Input|input|field\.TextField)\b[^>]*>/g))
                for (const [, said] of field.matchAll(/\b(?:placeholder|id)="([^"]*)"/g)) expect(said, path).not.toMatch(WORDS_A_MANAGER_READS);
    });
    it("a change of place leaves the field: the router listens for it", () => {
        expect(read("../router.tsx")).toMatch(/router\.subscribe\(leavingOnViewChange\(\)\);/);
    });
});
