// Every field that takes text is made in components/fields.tsx, and none of them can be read as a sign-in's.
import fs from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { MANAGER_WORDS } from "@/components/fields";

const SRC = path.resolve(__dirname);
/** A source without its comments' lines. */
const code = (file: string) => fs.readFileSync(file, "utf8").split("\n").filter((line) => !/^\s*(\/\/|\*|\/\*)/.test(line)).join("\n");
const sources = (dir: string): string[] => fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? sources(path.join(dir, entry.name)) : /\.tsx$/.test(entry.name) && !/\.test\./.test(entry.name) ? [path.join(dir, entry.name)] : []));

describe("text fields", () => {
    it("are made only in components/fields.tsx; nothing is a form", () => {
        for (const file of sources(SRC)) {
            const text = code(file);
            const name = path.relative(SRC, file);
            expect(text, `${name} has a <form>`).not.toMatch(/<form[\s>]/);
            if (name === path.join("components", "fields.tsx")) continue;
            expect(text, `${name} has a <textarea>`).not.toMatch(/<textarea[\s>]/);
            // (The one input made elsewhere is the hidden file chooser.)
            for (const input of text.match(/<input[^>]*>/g) ?? []) expect(input, `${name} makes a field of its own: ${input}`).toMatch(/type="file"[^>]*hidden/);
        }
    });

    it("have no name and no id, say they are nobody's sign-in, and are never of a type a manager fills", () => {
        const text = code(path.join(SRC, "components", "fields.tsx"));
        const made = text.match(/<(input|textarea)[^]*?\/>/g) ?? [];
        expect(made.length).toBe(5);
        for (const field of made) {
            expect(field).not.toMatch(/\s(name|id)=/);
            if (!field.includes('type="checkbox"')) expect(field).toContain("{...QUIET}");
            expect(field).not.toMatch(/type="(email|password|tel|url)"/);
        }
        expect(text).toMatch(/autoComplete: "off"/);
    });

    it("every word a manager would read of a field is one it does not go by", () => {
        const words: string[] = [];
        for (const file of sources(SRC)) for (const found of fs.readFileSync(file, "utf8").matchAll(/(?:<(?:SearchField|LineField|BodyField|PersonField)\b[^]*?\bwords=|label=)"([^"]+)"/g)) words.push(found[1]);
        expect(words.length).toBeGreaterThan(6);
        for (const word of words) expect(MANAGER_WORDS.test(word), `"${word}" would be read as a sign-in's`).toBe(false);
    });

    it("the words a manager goes by are the ones a mail program would naturally use", () => {
        for (const word of ["Email", "Username", "To address", "Account", "Sign in", "Your name"]) expect(MANAGER_WORDS.test(word)).toBe(true);
        for (const word of ["To", "Cc", "Bcc", "Subject", "Search mail", "Write your message", "New label"]) expect(MANAGER_WORDS.test(word)).toBe(false);
    });
});
