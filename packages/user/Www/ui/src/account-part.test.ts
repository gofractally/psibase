// @vitest-environment happy-dom
// WHO THE FRONT PAGE IS SHOWN TO: index.html's own two scripts, run here as they are written in the file, against
// cookies of every kind. (What the file has for them, as text: page.test.ts.)
import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { appInHome, homeAddress } from "./account-part";

const page = readFileSync(path.resolve(process.cwd(), "index.html"), "utf8");
const scripts = [...page.matchAll(/<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
const BAR = `<div id="landing"><a class="brand"><span data-network></span></a><span data-avatar role="img"></span></div>`;
const kept = (value: unknown) => `other=1; psibase-preferences=${encodeURIComponent(typeof value === "string" ? value : JSON.stringify(value))}; x=2`;

/** The page's two scripts, in the file's order, in a browser whose cookies are `cookies` and whose address is `hostname`. */
const load = (cookies: string | (() => string), hostname = "www.psiber.net") => {
    const doc = {
        get cookie() {
            return typeof cookies === "function" ? cookies() : cookies;
        },
        documentElement: document.documentElement,
        querySelector: (selector: string) => document.querySelector(selector),
    };
    for (const script of scripts) new Function("document", "location", script)(doc, { hostname });
    return { account: document.documentElement.getAttribute("data-account"), mark: document.querySelector("[data-avatar]")!, brand: document.querySelector("[data-network]")!.textContent };
};

describe("who the front page is shown to (index.html's scripts)", () => {
    beforeEach(() => {
        document.body.innerHTML = BAR;
        for (const name of ["data-account", "data-front"]) document.documentElement.removeAttribute(name);
    });

    it("the file has two scripts of its own: the one in the head, and the one after the bar", () => {
        expect(scripts.length).toBe(2);
        expect(page.indexOf(scripts[0])).toBeLessThan(page.indexOf("<style>"));
        expect(page.indexOf(scripts[1])).toBeGreaterThan(page.indexOf("</nav>"));
        expect(page.indexOf(scripts[1])).toBeLessThan(page.indexOf("<main"));
    });
    it("AN ACCOUNT IN FRONT: the root says in, the mark is its initial and is named, as text", () => {
        const { account, mark } = load(kept({ now: "bob7", of: { bob7: { appearance: "dark" } } }));
        expect(account).toBe("in");
        expect(mark.textContent).toBe("b");
        expect(mark.getAttribute("aria-label")).toBe("Signed in as bob7");
        expect(mark.children.length).toBe(0);
    });
    it("NOBODY IN FRONT (Home said so when the person signed out), and no cookie at all: a visitor's page, and no mark of anyone", () => {
        for (const cookies of [kept({ now: "", of: { bob7: { appearance: "dark" } } }), "", "other=1"]) {
            document.documentElement.removeAttribute("data-front");
            const { account, mark } = load(cookies);
            expect(account).toBe("out");
            expect(mark.textContent).toBe("");
            expect(mark.hasAttribute("aria-label")).toBe(false);
            expect(document.documentElement.hasAttribute("data-front")).toBe(false);
        }
    });
    it("ONLY A NAME THAT IS AN ACCOUNT'S: anything else is nobody", () => {
        const not = [
            { now: "<img src=x onerror=alert(1)>" },
            { now: "Bob" },
            { now: "a b" },
            { now: "-bob" },
            { now: "a".repeat(33) },
            { now: 7 },
            { now: ["bob7"] },
            { now: { name: "bob7" } },
            null,
            "bob7",
            "{not json",
            "%E0%A4%A",
        ];
        for (const value of not) expect(load(kept(value)).account, JSON.stringify(value)).toBe("out");
    });
    it("A COOKIE THAT IS TOO LONG is not read, whatever it names", () => {
        expect(load(kept({ now: "bob7", of: { bob7: { note: "x".repeat(9000) } } })).account).toBe("out");
        expect(load(kept({ now: "bob7", of: { bob7: { note: "x".repeat(2000) } } })).account).toBe("in");
    });
    it("cookies that cannot be read: a visitor's page", () => {
        expect(
            load(() => {
                throw new Error("refused");
            }).account,
        ).toBe("out");
    });
    it("THE BRAND is the network's own name: this page's host less its first label, as text", () => {
        expect(load("").brand).toBe("psiber.net");
        expect(load("", "www.a.b.lvh.me").brand).toBe("a.b.lvh.me");
    });
});

describe("Open Home", () => {
    it("leads to Home on this page's own network, whatever its labels", () => {
        expect(homeAddress({ protocol: "https:", host: "www.net.example:8443" })).toBe("https://home.net.example:8443/");
        expect(homeAddress({ protocol: "https:", host: "www.a.b.lvh.me" })).toBe("https://home.a.b.lvh.me/");
    });
});

describe("where a featured app's link goes (`appInHome`)", () => {
    const at = { protocol: "https:", host: "www.psiber.net:8443" };
    it("the app's place in Home, on this page's own network: never the app's own address", () => {
        expect(appInHome(at, "tokens")).toBe("https://home.psiber.net:8443/@tokens/");
        expect(appInHome({ protocol: "https:", host: "www.psiber.net" }, "ethbridge")).toBe("https://home.psiber.net/@ethbridge/");
    });
    it("what is not an app's name makes no address", () => {
        for (const no of [undefined, "", "Tokens", "a/b", "tokens.evil.example", "tokens-", "../x", "a b"]) expect(appInHome(at, no), String(no)).toBeUndefined();
    });
    it("the page's own script takes every featured link's address from it and writes none itself", () => {
        const main = readFileSync(path.resolve(process.cwd(), "src/main.ts"), "utf8");
        expect(main).toContain('a.href = appInHome(location, a.dataset.appLink) ?? a.href;');
        expect(main).not.toMatch(/\$\{location\.protocol\}\/\//);
    });
});
