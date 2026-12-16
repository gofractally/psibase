import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { CALLED_ID, FIND, WHO_WORDS, quietProps } from "./quiet";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

// THE FAULT THIS HOLDS OFF: a field read by a password manager as a sign-in's: "Add a contact" had the id `account`,
// the fields for what a contact is called had the id `nickname`, and the search said "Find by nickname".
describe("Contacts' fields", () => {
    it("whose account to add: an example, an id that is not a manager's word, no name, the opt-outs", () => {
        const props = quietProps(WHO_WORDS);
        expect([props.id, props.placeholder, props.name, props.autoComplete, props.autoCapitalize, props.spellCheck]).toEqual(["contact-who", "alice", undefined, "off", "none", false]);
        for (const word of [props.id, props.placeholder]) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
        const form = read("../components/contact-form.tsx");
        const from = form.indexOf("<Label htmlFor={WHO_WORDS.id}>");
        expect(from).toBeGreaterThan(-1);
        const input = form.slice(form.indexOf("<Input", from), form.indexOf("/>", form.indexOf("<Input", from)));
        expect(input.trimEnd().endsWith("{...quietProps(WHO_WORDS)}")).toBe(true);
        expect(input).not.toMatch(/placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
    });
    it("no field of the form, the list or the approval page has a name, or a manager's word in its id, placeholder or aria-label", () => {
        expect(CALLED_ID).not.toMatch(WORDS_A_MANAGER_READS);
        for (const word of [FIND.example, FIND.label]) expect(word).not.toMatch(WORDS_A_MANAGER_READS);
        for (const path of ["../components/contact-form.tsx", "../app.tsx", "../../approve.html"]) {
            const page = read(path);
            for (const [input] of page.matchAll(/<(?:Input|input)\b[^>]*>/g)) {
                expect(input, path).not.toMatch(/\bname=/);
                for (const [, said] of input.matchAll(/\b(?:id|placeholder|aria-label)="([^"]*)"/g)) expect(said, `${path}: ${input}`).not.toMatch(WORDS_A_MANAGER_READS);
            }
        }
    });
    it("a dialog that closes leaves its field first", () => {
        expect(read("../app.tsx")).toMatch(/const close = useCallback\(\(\) => \{\s*leaveField\(\);\s*setOpen\(null\);/);
    });
});
