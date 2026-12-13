// What index.html says before any script of the build has run.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");

describe("the look is the person's choice, from the first picture", () => {
    it("the page reads the choice in its head, before its style sheet and its body, with a script that is not a module", () => {
        const script = '<script src="/common/preferences.js"></script>';
        // (A module is read after the first picture whenever it is not in the browser's cache: the first visit was
        // drawn once with no scheme said, which the scheme walk found as "sign-in.html at its own address (www/)".)
        expect(page.indexOf(script)).toBeGreaterThan(0);
        expect(page.indexOf(script)).toBeLessThan(page.indexOf("<style>"));
        expect(page.indexOf(script)).toBeLessThan(page.indexOf("<body>"));
        // After the one inline script, which sends the question of whose session this is: that waits for nothing.
        expect(page.indexOf(script)).toBeGreaterThan(page.indexOf("window.__whoami = fetch("));
        expect(page).toContain('<meta name="color-scheme" content="light dark" />');
    });
});
