// EVERY APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS (the owner, 2026-12-17): what the dock makes of a link, of an
// app's asking for the tab, and of an address it frames nothing for. The rules are desk.ts's and arrive.ts's; the
// last test holds main.ts to them by its source.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { isNetworksOwn, mayFrame, strayWords } from "./arrive";
import { appMayLeave, dockAddress, keepsOwnAddress, leaveInDock, linkWay, tabAddress } from "./desk";

const where = { protocol: "https:", host: "home.example.net:8443" };

describe("the hosts of the network that keep an address of their own (`keepsOwnAddress`)", () => {
    it("the dock, the sign-in page's host, the vault, the front page, an invitation's page, and a node's own services", () => {
        for (const own of ["home", "supervisor", "vault", "www", "invite", "x-admin", "x-signup", "x-files"]) expect(keepsOwnAddress(own), own).toBe(true);
    });
    it("no app does, whatever it is called", () => {
        for (const app of ["teams", "forum", "accounts", "tokens", "appstore", "auth-sig", "x", "x-", "xadmin", "homes", "vault2", "", "www.evil"]) expect(keepsOwnAddress(app), app).toBe(false);
    });
});

describe("a link that asks for a tab of its own (`linkWay`, `tabAddress`)", () => {
    it("AN APP'S OWN ADDRESS is a place in the dock, and the tab opened for it is AT THE DOCK'S ADDRESS, never at the app's host", () => {
        expect(linkWay("https://teams.example.net:8443/c/general?x=1#m3", where)).toEqual({ way: "dock", app: "teams", path: "/c/general?x=1#m3" });
        expect(tabAddress("https://teams.example.net:8443/c/general?x=1#m3", where)).toBe("https://home.example.net:8443/@teams/c/general?x=1#m3");
        expect(tabAddress("https://accounts.example.net:8443/", where)).toBe("https://home.example.net:8443/@accounts/");
        expect(dockAddress({ app: "forum", path: "/t/1" }, where)).toBe("https://home.example.net:8443/@forum/t/1");
    });
    it("the dock's own address for an app's place is that place; the dock's own page is a tab as it is", () => {
        expect(linkWay("https://home.example.net:8443/@forum/c/x/t/1/3", where)).toEqual({ way: "dock", app: "forum", path: "/c/x/t/1/3" });
        expect(tabAddress("https://home.example.net:8443/@forum/c/x", where)).toBe("https://home.example.net:8443/@forum/c/x");
        expect(linkWay("https://home.example.net:8443/ways.html", where)).toEqual({ way: "tab", href: "https://home.example.net:8443/ways.html" });
    });
    it("A HOST THAT KEEPS ITS OWN ADDRESS, and any ordinary web address, is a tab as it is: it is not made a place in the dock", () => {
        for (const own of ["https://www.example.net:8443/", "https://vault.example.net:8443/passkey.html", "https://supervisor.example.net:8443/sign-in.html?step=manage", "https://invite.example.net:8443/i/abc#k", "https://x-admin.example.net:8443/", "https://example.org/page", "https://example.net:8443/", "https://a.teams.example.net:8443/"]) {
            expect(linkWay(own, where), own).toEqual({ way: "tab", href: own });
            expect(tabAddress(own, where), own).toBe(own);
        }
    });
    it("what is not an address, or is of another scheme, opens nothing", () => {
        for (const no of ["javascript:alert(1)", "data:text/html,x", "/c/meta", "", 7, undefined, null, "ftp://example.org/x", `https://example.org/${"a".repeat(5000)}`]) {
            expect(linkWay(no, where)).toBeUndefined();
            expect(tabAddress(no, where)).toBeUndefined();
        }
    });
});

describe("the app in front asks for the tab (`appMayLeave`, `leaveInDock`)", () => {
    it("ONLY AN APP WHOSE HOST KEEPS ITS OWN ADDRESS takes the tab, to a page of its own host", () => {
        expect(appMayLeave("invite", "https://invite.example.net:8443/i/abc#secret", where)).toBe(true);
        expect(leaveInDock("invite", "https://invite.example.net:8443/i/abc#secret", where)).toBeUndefined();
    });
    it("ANY OTHER APP DOES NOT: the page of its own host that it names is a place in the dock", () => {
        expect(appMayLeave("teams", "https://teams.example.net:8443/join/abc", where)).toBe(false);
        expect(leaveInDock("teams", "https://teams.example.net:8443/join/abc?x=1#k", where)).toEqual({ app: "teams", path: "/join/abc?x=1#k" });
        expect(appMayLeave("accounts", "https://accounts.example.net:8443/", where)).toBe(false);
    });
    it("another host is neither: not another app's, not a host that keeps its address, not another site", () => {
        for (const no of ["https://forum.example.net:8443/x", "https://invite.example.net:8443/i/abc", "https://www.example.net:8443/", "https://example.org/", "javascript:alert(1)", "", 7, undefined]) {
            expect(appMayLeave("teams", no, where)).toBe(false);
            expect(leaveInDock("teams", no, where)).toBeUndefined();
        }
    });
});

describe("the dock's line for an address it frames nothing for links to no account's own address (`strayWords`)", () => {
    it("A PAGE OF AN ACCOUNT THAT IS NOT AN APP: a plain line, no press and no link", () => {
        expect(strayWords("genesis", "genesis.psibase.example", "page")).toEqual({ line: "You were sent a link to genesis.psibase.example, which is not an app that opens in Home." });
        expect(strayWords("genesis", "genesis.psibase.example", "page", true)).toEqual({ line: "You were sent a link to genesis.psibase.example, which is not an app that opens in Home." });
    });
    it("A HOST THAT KEEPS ITS OWN ADDRESS: the person is told where the link leads, and one press opens it", () => {
        expect(strayWords("www", "www.psibase.example", "page", false, true)).toEqual({ line: "You were sent a link to www.psibase.example. ", press: "Open it", opens: true });
    });
    it("no other kind of line opens anything, whichever host it is about", () => {
        for (const kind of ["none", "unasked", "unread"] as const) for (const again of [false, true]) expect(strayWords("www", "www.psibase.example", kind, again, true).opens, `${kind} ${again}`).toBeUndefined();
    });
});

describe("the network's own pages are framed without being in anybody's list (`isNetworksOwn`)", () => {
    const producers = { there: true, producers: true };
    it("an account the store does not list, which the chain says the producers speak for", () => {
        expect(isNetworksOwn({ listed: false, standing: producers })).toBe(true);
        expect(mayFrame({ app: "accounts", inDock: false, networksOwn: true })).toBe(true);
    });
    it("NOT one somebody else speaks for, not one there is no account of, and NOT BEFORE THE CHAIN ANSWERED", () => {
        expect(isNetworksOwn({ listed: false, standing: { there: true, producers: false } })).toBe(false);
        expect(isNetworksOwn({ listed: false, standing: { there: false, producers: true } })).toBe(false);
        expect(isNetworksOwn({ listed: false, standing: undefined })).toBe(false);
        expect(mayFrame({ app: "accounts", inDock: false, networksOwn: false })).toBe(false);
        expect(mayFrame({ app: "accounts", inDock: false })).toBe(false);
    });
    it("AN APP THE STORE LISTS IS THE PERSON'S TO ADD, whoever speaks for it: this lets none in", () => {
        expect(isNetworksOwn({ listed: true, standing: producers })).toBe(false);
    });
});

// THE RULES, HELD TO THE SOURCE. The dock's page is not loaded in a test (it is the page), so what it does with the
// tab is read: every place a source of Home's opens a window or moves the tab, and what stands in front of it.
describe("where Home's own sources open a tab or move the tab", () => {
    const src = dirname(fileURLToPath(import.meta.url));
    const lines = (file: string) =>
        readFileSync(join(src, file), "utf8")
            .replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, ""))
            .split("\n")
            .map((line) => line.replace(/^\s*\/\/.*$/, "").replace(/\s\/\/ .*$/, "").trim());
    const found = (what: RegExp) => readdirSync(src).filter((file) => file.endsWith(".ts") && !file.endsWith(".test.ts")).flatMap((file) => lines(file).filter((line) => what.test(line)).map((line) => `${file}: ${line}`));
    it("ONE tab is opened by the dock's page, at the address `tabAddress` makes; the other is the small frame's, for another network", () => {
        expect(found(/window\.open\(/)).toEqual(['main.ts: if (to) window.open(to, "_blank", "noopener,noreferrer");', 'opener.ts: const opened = window.open(href, "_blank");']);
        expect(lines("main.ts").join("\n")).toContain('const ownTab = (href: string) => {\nconst to = tabAddress(href, here);\nif (to) window.open(to, "_blank", "noopener,noreferrer");\n};');
    });
    it("THE TAB IS MOVED in two places, each behind its rule: an app that keeps its own address, and Account & keys", () => {
        expect(found(/location\.(assign|replace)\(|location\.href\s*=[^=]|location\s*=[^=]/)).toEqual([
            "main.ts: if (appMayLeave(app, m.href, here)) return void location.assign(m.href);",
            'main.ts: if (m.want === "go") return void (app === KEYS_APP && keysMayGo(m.href, here) && location.assign(m.href));',
        ]);
    });
    it("no link of the dock's is written at an app's own host: an app's row, the line for a stray address, the account's menu", () => {
        // (An address made of an app's origin and put in a link or handed to a tab.)
        expect(found(/href: `\$\{originOf\(/)).toEqual(["main.ts: ? [el(\"a\", { id: \"stray-open\", class: \"press\", href: `${originOf(stray.app, here)}${stray.path}`, target: \"_blank\", rel: \"noopener noreferrer\" }, words.press)]"]);
        // (That one link is drawn only where `strayWords` says `opens`, which it says only for a host that keeps its own address.)
        expect(lines("main.ts").some((line) => line.includes("strayWords(stray.app") && line.endsWith("keepsOwnAddress(stray.app));"))).toBe(true);
        expect(found(/ownTab\(`\$\{originOf\(/)).toEqual(["main.ts: ownTab(`${originOf(app, here)}${path ?? \"/\"}`);"]);
    });
});
