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

describe("what index.html has for it", () => {
    const part = (from: string, to: string) => page.slice(page.indexOf(from), page.indexOf(to, page.indexOf(from)));
    const whens = (html: string) => [...html.matchAll(/<(a|span)\b[^>]*data-when="(in|out)"[^>]*>([^<]*)</g)].map((m) => `${m[2]}: ${m[3]}`);

    it("THE BAR: a visitor has Log in and Sign up; someone signed in has their mark and Open Home, and nothing else of it differs", () => {
        const bar = part('<nav class="nav lp-nav"', "</nav>");
        expect([...bar.matchAll(/<div class="nav-account" data-when="(in|out)">(.*?)<\/div>/g)].map((m) => [m[1], m[2].replace(/<[^>]*>/g, "|")])).toEqual([
            ["out", "|Log in||Sign up|"],
            ["in", "|||Open Home|"],
        ]);
        expect(bar).toMatch(/<a class="nav-cta" data-sign-in href="\/">Sign up<\/a>/);
        expect(bar).toMatch(/<a class="nav-cta" data-open-home href="\/" target="_top">Open Home<\/a>/);
    });
    it("THE HERO AND THE CLOSING: the call to make an account becomes Open Home, in the same place", () => {
        for (const html of [part('<section class="hero lp-hero"', "</section>"), part('<section class="closing"', "</section>")])
            expect(whens(html)).toEqual(["out: Create your account", "out: Sign in", "in: Open Home"]);
    });
    it("ONE PAGE: there is no second view in the file, and nothing in it is marked but those parts", () => {
        expect(page).not.toMatch(/id="home"|data-view|Your apps|Apps on this network|iframe-supervisor/);
        expect(page.match(/<[a-z]+\b[^>]*data-when="in"/g)?.length).toBe(3);
        expect(page.match(/<[a-z]+\b[^>]*data-when="out"/g)?.length).toBe(5);
    });
    it("NOBODY IS SHOWN THE OTHER'S BUTTONS FIRST: where scripts run, the marked parts wait for the answer; one of the two is never drawn", () => {
        expect(page).toContain('html.js:not([data-account]) #landing [data-when] { visibility: hidden; }');
        expect(page).toMatch(/html\[data-account="in"\] #landing \[data-when="out"\],\s*html:not\(\[data-account="in"\]\) #landing \[data-when="in"\] \{ display: none; \}/);
        expect(page).toContain('document.documentElement.classList.add("js");');
    });
});

describe("the page's script (main.ts)", () => {
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    it("shows the account from the node's answer, and loads no second view", () => {
        expect(main).toMatch(/account\.ready\.then\(\(signedInAs\) => \{\s*showAccount\(document, location, signedInAs\);/);
        expect(main).not.toMatch(/import\(|clientPlugin|getSupervisor|from "\.\/home"/);
    });
});
