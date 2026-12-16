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
    it("NOBODY IS SHOWN THE OTHER'S BUTTONS: the root says who the page is for before the style sheet and the body are read, and one of the two is never drawn", () => {
        const said = page.indexOf('root.setAttribute("data-account", name ? "in" : "out");');
        expect(said).toBeGreaterThan(0);
        expect(said).toBeLessThan(page.indexOf("<style>"));
        expect(said).toBeLessThan(page.indexOf("<body>"));
        expect(page).toMatch(/html\[data-account="in"\] #landing \[data-when="out"\],\s*html:not\(\[data-account="in"\]\) #landing \[data-when="in"\] \{ display: none; \}/);
        // (Nothing is held back while an answer is waited for: there is none to wait for.)
        expect(page).not.toMatch(/visibility: hidden; \}\s*\n[^\n]*data-when|not\(\[data-account\]\)/);
    });
    it("THE BRAND is not a fixed name: the script after the bar writes the network's", () => {
        expect(page).toMatch(/<a class="brand" href="#top"><span class="brand-mark" aria-hidden="true"><\/span><span class="brand-name" data-network><\/span><\/a>/);
    });
});

describe("the page's script (main.ts) and what the page asks of the network", () => {
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    it("NOTHING ABOUT THE PERSON: no session is asked for, no round of signing in is begun, no frame is made, and no second view is loaded", () => {
        expect(main).not.toMatch(/whoami|enterQuietly|common-lib|import\(|clientPlugin|getSupervisor|createElement\("iframe"\)|fetch\(/);
        expect(page).not.toMatch(/whoami|enterQuietly|import\(|createElement\("iframe"\)|fetch\(|<iframe/);
        expect(main).not.toMatch(/from "\.\/home"/);
    });
    it("Open Home is a plain link to Home", () => {
        expect(main).toMatch(/for \(const a of document\.querySelectorAll<HTMLAnchorElement>\("\[data-open-home\]"\)\) a\.href = homeAddress\(location\);/);
    });
});
