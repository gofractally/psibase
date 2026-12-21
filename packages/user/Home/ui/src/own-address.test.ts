// EVERY APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS (the owner, 2026-12-17): what the dock makes of a link, of an
// app's asking for the tab, and of an address it frames nothing for. The rules are desk.ts's and arrive.ts's; the
// last test holds main.ts to them by its source.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { isNetworksOwn, mayFrame } from "./arrive";
import { appMayLeave, dockAddress, keepsOwnAddress, leaveInDock, linkWay, tabAddress } from "./desk";

const where = { protocol: "https:", host: "home.example.net:8443" };

describe("the hosts of the network that keep an address of their own (`keepsOwnAddress`)", () => {
    it("the dock, the sign-in page's host, the vault, the front page and a node's own services: THE WHOLE HOST, whatever the place", () => {
        for (const own of ["home", "supervisor", "vault", "www", "x-admin", "x-signup", "x-files"])
            for (const path of [undefined, "/", "/anything", "/i/abc", "/sign-in.html?step=manage#x"]) expect(keepsOwnAddress(own, path), `${own} ${path}`).toBe(true);
    });
    it("OF THE INVITATIONS' HOST ONLY AN INVITATION'S PAGE (`/i/<id>`), read as a browser reads the path", () => {
        for (const path of ["/i/abc", "/i/abc?x=1#secret", "/i/1z/", "/x/../i/abc"]) expect(keepsOwnAddress("invite", path), path).toBe(true);
        // Every other place of that host is a place in the dock: its front page, a path that only begins alike, one
        // that holds `/i/` further on or in its query, one that leaves `/i/` again.
        for (const path of [undefined, "/", "/anything", "/?made#list", "/i", "/item", "/item/i/abc", "/x/i/y", "/?to=/i/abc", "/#/i/abc", "/i/../made", "//i/abc", ""]) expect(keepsOwnAddress("invite", path), String(path)).toBe(false);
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
    it("THE INVITATIONS' HOST: an invitation's page is a tab as it is; EVERY OTHER PLACE OF IT is a place in the dock, as any app's", () => {
        expect(linkWay("https://invite.example.net:8443/i/abc", where)).toEqual({ way: "tab", href: "https://invite.example.net:8443/i/abc" });
        expect(linkWay("https://invite.example.net:8443/", where)).toEqual({ way: "dock", app: "invite", path: "/" });
        expect(linkWay("https://invite.example.net:8443/anything?made=#list", where)).toEqual({ way: "dock", app: "invite", path: "/anything?made=#list" });
        expect(linkWay("https://invite.example.net:8443/item", where)).toEqual({ way: "dock", app: "invite", path: "/item" });
        expect(linkWay("https://invite.example.net:8443/x/i/y", where)).toEqual({ way: "dock", app: "invite", path: "/x/i/y" });
        // (The tab opened for such a place is at the dock's address, never at the host's own.)
        expect(tabAddress("https://invite.example.net:8443/", where)).toBe("https://home.example.net:8443/@invite/");
        expect(tabAddress("https://invite.example.net:8443/i/abc#k", where)).toBe("https://invite.example.net:8443/i/abc#k");
    });
    it("what is not an address, or is of another scheme, opens nothing", () => {
        for (const no of ["javascript:alert(1)", "data:text/html,x", "/c/meta", "", 7, undefined, null, "ftp://example.org/x", `https://example.org/${"a".repeat(5000)}`]) {
            expect(linkWay(no, where)).toBeUndefined();
            expect(tabAddress(no, where)).toBeUndefined();
        }
    });
});

describe("the app in front asks for the tab (`appMayLeave`, `leaveInDock`)", () => {
    it("ONLY FOR A PLACE THAT KEEPS ITS OWN ADDRESS does an app take the tab, to a page of its own host: an invitation's page", () => {
        expect(appMayLeave("invite", "https://invite.example.net:8443/i/abc#secret", where)).toBe(true);
        expect(leaveInDock("invite", "https://invite.example.net:8443/i/abc#secret", where)).toBeUndefined();
    });
    it("THE INVITATIONS' OWN PAGE AND EVERY OTHER PLACE OF ITS HOST is a place in the dock: the tab stays", () => {
        for (const [href, path] of [
            ["https://invite.example.net:8443/", "/"],
            ["https://invite.example.net:8443/anything?made=#list", "/anything?made=#list"],
            ["https://invite.example.net:8443/item", "/item"],
            ["https://invite.example.net:8443/x/i/y", "/x/i/y"],
            ["https://invite.example.net:8443/i", "/i"],
        ]) {
            expect(appMayLeave("invite", href, where), href).toBe(false);
            expect(leaveInDock("invite", href, where), href).toEqual({ app: "invite", path });
        }
        // (An invitation's path at ANOTHER host is not the invitations' to take the tab to, nor a place of its own.)
        for (const other of ["https://teams.example.net:8443/i/abc", "https://www.example.net:8443/i/abc", "https://example.org/i/abc"]) {
            expect(appMayLeave("invite", other, where), other).toBe(false);
            expect(leaveInDock("invite", other, where), other).toBeUndefined();
        }
    });
    it("A WHOLE HOST THAT KEEPS ITS OWN ADDRESS is as it was: any page of its own, and never a place in the dock", () => {
        for (const href of ["https://www.example.net:8443/", "https://www.example.net:8443/signing.html", "https://www.example.net:8443/item"]) {
            expect(appMayLeave("www", href, where), href).toBe(true);
            expect(leaveInDock("www", href, where), href).toBeUndefined();
        }
        expect(appMayLeave("x-admin", "https://x-admin.example.net:8443/anything", where)).toBe(true);
        expect(leaveInDock("x-admin", "https://x-admin.example.net:8443/anything", where)).toBeUndefined();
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
    it("a site whose page never came up in the dock's frame is not one of the dock's pages: it has the plain line again", () => {
        expect(isNetworksOwn({ listed: false, standing: producers, silent: true })).toBe(false);
        expect(isNetworksOwn({ listed: false, standing: producers, silent: false })).toBe(true);
    });
    // AN APP A ROW OF THE DOCK'S OWN MENU OFFERS A PAGE OF (`offered`): the store's list does not count for it.
    it("AN APP THE DOCK'S MENU OFFERS A PAGE OF is framed where the producers speak for it, THOUGH THE STORE LISTS IT", () => {
        expect(isNetworksOwn({ listed: true, offered: true, standing: producers })).toBe(true);
        // (One the store does not list was framed already, and still is.)
        expect(isNetworksOwn({ listed: false, offered: true, standing: producers })).toBe(true);
    });
    it("THE ROW ALONE FRAMES NOTHING: not an account of that name the producers do not speak for, not a name no account has", () => {
        expect(isNetworksOwn({ listed: true, offered: true, standing: { there: true, producers: false } })).toBe(false);
        expect(isNetworksOwn({ listed: true, offered: true, standing: { there: false, producers: false } })).toBe(false);
        expect(isNetworksOwn({ listed: true, offered: true, standing: { there: false, producers: true } })).toBe(false);
    });
    it("NOR BEFORE THE CHAIN ANSWERED, or where it could not be asked: no answer is never 'it is'", () => {
        expect(isNetworksOwn({ listed: true, offered: true, standing: undefined })).toBe(false);
    });
    it("ANY OTHER APP THE STORE LISTS IS AS IT WAS: offered by no row, the producers speak for it, NOT framed", () => {
        expect(isNetworksOwn({ listed: true, offered: false, standing: producers })).toBe(false);
    });
    it("an offered page that never came up in the dock's frame is not one of the dock's pages either", () => {
        expect(isNetworksOwn({ listed: true, offered: true, standing: producers, silent: true })).toBe(false);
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
    // (Every source under `src/`, in whatever folder: `*.ts` and `*.tsx`, the tests apart; named by its path under `src/`.)
    const sources = (readdirSync(src, { recursive: true }) as string[]).filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file)).sort();
    const found = (what: RegExp) => sources.flatMap((file) => lines(file).filter((line) => what.test(line)).map((line) => `${file}: ${line}`));
    it("ONE tab is opened by the dock's page, at the address `tabAddress` makes; the other is the small frame's, for another network", () => {
        expect(found(/window\.open\(/)).toEqual(['main.ts: if (to) window.open(to, "_blank", "noopener,noreferrer");', 'opener.ts: const opened = window.open(href, "_blank");']);
        expect(lines("main.ts").join("\n")).toContain('const ownTab = (href: string) => {\nconst to = tabAddress(href, here);\nif (to) window.open(to, "_blank", "noopener,noreferrer");\n};');
    });
    it("THE TAB IS MOVED in three places, each behind its rule: the passkey round when this device cannot act for the account (sign-in-again.ts), an app that keeps its own address, and Account & keys", () => {
        expect(found(/location\.(assign|replace)\(|location\.href\s*=[^=]|location\s*=[^=]/)).toEqual([
            "main.ts: go: (address) => location.assign(address),",
            "main.ts: if (appMayLeave(app, m.href, here)) return void location.assign(m.href);",
            'main.ts: if (m.want === "go") return void (app === KEYS_APP && keysMayGo(m.href, here) && location.assign(m.href));',
        ]);
    });
    it("ONE link of the dock's is written at an account's own host: the line for an address that names AN ACCOUNT THAT IS NOT AN APP; and one tab, for a host that keeps its own address", () => {
        // (An address made of an account's origin and put in a link. The dock's rows and menus are all the dock's own addresses.)
        expect(found(/href: `\$\{originOf\(/)).toEqual(["main.ts: [el(\"a\", { id: \"stray-open\", class: \"press\", href: `${originOf(stray.app, here)}${stray.path}`, target: \"_blank\", rel: \"noopener noreferrer\" }, words.press)]"]);
        // (Handed to a tab: only behind `keepsOwnAddress`, and `ownTab` makes the dock's address of anything that names an app's place.)
        expect(found(/ownTab\(`\$\{originOf\(/)).toEqual(["main.ts: ownTab(`${originOf(app, here)}${path ?? \"/\"}`);"]);
        expect(lines("main.ts").join("\n")).toContain('if (isListed(app) || mayShow(app) || !keepsOwnAddress(app, path) || (carry && (!storeAskedOf.has(app) || storeAsking.waits(app)))) return show(app, path, true, asker);\nownTab(`${originOf(app, here)}${path ?? "/"}`);');
    });
    it("THE NETWORK'S OWN PAGES: each place that asks whether an app is one says whether the dock's menu offers a page of it; and `show` asks the chain BEFORE the store's page of a listed app, and concludes nothing where it could not ask", () => {
        const main = lines("main.ts").join("\n");
        // (The rule a frame is made by, `mayShow`; and the frame taken away from a page that never came up, `slotIs`.)
        expect(main.match(/isNetworksOwn\(\{[^}]*\}\)/g)).toEqual([
            "isNetworksOwn({ listed: isListed(app), offered: menuOffers(app), standing: standings.get(app), silent: silentOwn.has(app) })",
            "isNetworksOwn({ listed: isListed(app), offered: menuOffers(app), standing: standings.get(app) })",
        ]);
        // (The store's page only where the chain is not asked first: what is asked first goes on to the one piece of code that asks.)
        expect(main).toContain("const first = asksStandingFirst({ listed: storeKnown.has(app), offered: menuOffers(app), standing: standings.get(app) });\nif (storeKnown.has(app) && !first) {");
        // (Only an ANSWER is kept as where the account stands; then what `unframedGets` says, which is never a frame.)
        expect(main).toContain("const wanted = accountAsking.take(app);\nif (said) standings.set(app, said.answer);");
        expect(main).toContain('const gets = unframedGets({ listed: storeKnown.has(app) }, said?.answer);\nif (gets === "store") return show(app, wanted.path, wanted.push, wanted.asker, wanted.how);\ncarried = undefined;\nstray = { app, path: wanted.path, kind: gets };');
    });
    it("A PAGE OF THE NETWORK'S OWN THAT DID NOT COME UP is not said to have left the person's list: what took its frame away says which it was", () => {
        // (`dropGone`, for the app that was in front: "silent" only while `slotIs` is taking that page's frame away; an app that left the list, "removed".)
        expect(found(/^show\(front\.app, /)).toEqual(['main.ts: show(front.app, front.path, false, undefined, silentOwn.has(front.app) ? "silent" : "removed");']);
        expect(lines("main.ts").join("\n")).toContain("silentOwn.add(app);\ndropGone();\nsilentOwn.delete(app);");
    });
});
