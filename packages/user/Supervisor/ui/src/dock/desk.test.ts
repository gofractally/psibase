import { describe, expect, it } from "vitest";

import names from "../../../../../../rust/psibase_client_plugin/apps.txt?raw";

import { MAX_ICON, DOCK_PATH, appsOf, dockAddress, parseHash, isIcon, readIcons, address, closed, deskOf, isRoute, opened, originOf, parse, read, said, widthClass, whyNotShown } from "./desk";

describe("the dock's addresses", () => {
    it("reads /@app/rest with its query and fragment", () => {
        expect(parse("/@tokens/send", "?to=bob", "#memo")).toEqual({ app: "tokens", path: "/send?to=bob#memo" });
        expect(parse("/@tokens")).toEqual({ app: "tokens", path: "/" });
        expect(parse("/@ipfs/")).toEqual({ app: "ipfs", path: "/" });
    });
    it("has the desktop at / and refuses what is not an app's name", () => {
        expect(parse("/")).toBeUndefined();
        expect(parse("/@Tokens/")).toBeUndefined();
        expect(parse("/@a.b/")).toBeUndefined();
        expect(parse("/@tokens-/")).toBeUndefined();
        expect(parse("/tokens/")).toBeUndefined();
    });
    it("writes what it reads", () => {
        expect(address("tokens", "/send?to=bob#memo")).toBe("/@tokens/send?to=bob#memo");
        expect(address("tokens")).toBe("/@tokens/");
        expect(parse(address("ipfs", "/f/a b"))).toEqual({ app: "ipfs", path: "/f/a b" });
    });
    it("makes an app's origin from its own host, port and all", () => {
        expect(originOf("tokens", { protocol: "https:", host: "home.net.example:8815" })).toBe("https://tokens.net.example:8815");
    });
});

describe("a route a frame reports", () => {
    it("is the app's own path only", () => {
        expect(isRoute("/")).toBe(true);
        expect(isRoute("/a?b#c")).toBe(true);
        expect(isRoute("//evil.example/")).toBe(false);
        expect(isRoute("https://evil.example/")).toBe(false);
        expect(isRoute("/\\evil")).toBe(false);
        expect(isRoute("/a\nb")).toBe(false);
        expect(isRoute(`/${"a".repeat(2000)}`)).toBe(false);
        expect(isRoute(7)).toBe(false);
        expect(address("tokens", "//evil.example/")).toBe("/@tokens/");
    });
    it("has its title shown cut short, on one line", () => {
        expect(said("  Send\ntokens ")).toBe("Send tokens");
        expect(said("x".repeat(200))).toHaveLength(60);
        expect(said({})).toBe("");
    });
});

describe("what is kept", () => {
    it("is one desk per account", () => {
        const stored = read(null);
        opened(deskOf(stored, "alice"), "tokens", "/send");
        opened(deskOf(stored, "alice"), "ipfs");
        opened(deskOf(stored, "bob"), "contacts");
        const again = read(JSON.stringify(stored));
        expect(again.desks.alice.open).toEqual(["tokens", "ipfs"]);
        expect(again.desks.alice.routes).toEqual({ tokens: "/send" });
        expect(again.desks.bob.open).toEqual(["contacts"]);
        closed(deskOf(again, "alice"), "tokens");
        expect(again.desks.alice).toEqual({ open: ["ipfs"], routes: {}, side: "left" });
        expect(again.desks.bob.open).toEqual(["contacts"]);
    });
    it("leaves out what it did not write", () => {
        const stored = read(JSON.stringify({ v: 1, desks: { alice: { open: ["tokens", "tokens", "BAD", 3], routes: { tokens: "//x", ipfs: "/ok" }, side: "middle" }, "NOT AN ACCOUNT": { open: [] } } }));
        expect(stored.desks).toEqual({ alice: { open: ["tokens"], routes: { ipfs: "/ok" }, side: "left" } });
        expect(read("{").desks).toEqual({});
        expect(read(JSON.stringify({ v: 2, desks: { alice: {} } })).desks).toEqual({});
    });
});

describe("the dock's widths", () => {
    it("are narrow, medium and wide", () => {
        expect(widthClass(390)).toBe("narrow");
        expect(widthClass(700)).toBe("narrow");
        expect(widthClass(1024)).toBe("medium");
        expect(widthClass(1400)).toBe("wide");
    });
});

describe("why an app's page is not showing in its frame (`whyNotShown`)", () => {
    it("with no sign otherwise, the app was not opened as this account yet: one press", () => {
        expect(whyNotShown({ saidWhoAsked: true, entered: false })).toBe("not-opened");
        // (The dock's small frame has not loaded yet: nothing is concluded from that.)
        expect(whyNotShown({ saidWhoAsked: undefined, entered: false })).toBe("not-opened");
    });
    it("the browser does not say which page asks: the app's host refused the dock, and the press would lead back here", () => {
        expect(whyNotShown({ saidWhoAsked: false, entered: false })).toBe("no-referer");
    });
    it("the person already went through the round for this app and it still does not show: refused, and the browser is not blamed", () => {
        expect(whyNotShown({ saidWhoAsked: true, entered: true })).toBe("refused");
        expect(whyNotShown({ saidWhoAsked: undefined, entered: true })).toBe("refused");
        // (Both signs: the browser's is the one that is known.)
        expect(whyNotShown({ saidWhoAsked: false, entered: true })).toBe("no-referer");
    });
});

describe("an app's own icon, as its page told the dock", () => {
    const svg = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg'/%3E";
    it("is an image carried in the address itself: an SVG or a PNG, of modest size", () => {
        expect(isIcon(svg)).toBe(true);
        expect(isIcon("data:image/png;base64,iVBORw0KGgo=")).toBe(true);
        for (const icon of ["https://tokens.example/icon.svg", "/favicon.ico", "data:text/html,<script>1</script>", "data:image/gif;base64,R0lG", "javascript:alert(1)", "data:,", "", 7, null, `data:image/svg+xml,${"a".repeat(MAX_ICON)}`])
            expect(isIcon(icon), String(icon).slice(0, 40)).toBe(false);
    });
    it("what is kept is read back the same way: only apps' names and images of that form", () => {
        const kept = JSON.stringify({ tokens: svg, "Not-an-app": svg, bridge: "https://x.example/i.png", symbol: 3 });
        expect(readIcons(kept)).toEqual({ tokens: svg });
        expect(readIcons("not json")).toEqual({});
        expect(readIcons(null)).toEqual({});
    });
});

describe("what each app is called (`appsOf`): the one list every client reads", () => {
    it("reads an account, a name and one line from each line, in order, and leaves remarks and bad lines out", () => {
        const apps = appsOf("# a remark\n\ntokens | Wallet | Your tokens.\nipfs|Files|Keep files and folders.\nBad Name | X | y\nnoname\ntokens | Twice | again\n");
        expect(apps).toEqual([
            { app: "tokens", name: "Wallet", about: "Your tokens." },
            { app: "ipfs", name: "Files", about: "Keep files and folders." },
        ]);
    });
    it("the list itself: the wallet first, and the names a person reads in the dock, the Terminal and clpsi alike", () => {
        const apps = appsOf(names);
        expect(apps[0]).toMatchObject({ app: "tokens", name: "Wallet" });
        const called = Object.fromEntries(apps.map((a) => [a.app, a.name]));
        expect(called).toMatchObject({ bridge: "Bridge", symbol: "Symbols", ipfs: "Files", favor: "Favor", exchange: "Exchange", contacts: "Contacts", profiles: "Profile", cli: "Terminal", vserver: "Resources" });
        for (const app of apps) expect(app.about.length).toBeGreaterThan(10);
    });
});

describe("the dock's addresses on the supervisor's host: one page, the app and its route in the fragment", () => {
    it("writes /dock/#/@app/route, and /dock/ for the desktop", () => {
        expect(DOCK_PATH).toBe("/dock/");
        expect(dockAddress()).toBe("/dock/");
        expect(dockAddress("tokens")).toBe("/dock/#/@tokens/");
        expect(dockAddress("tokens", "/send?to=bob#memo")).toBe("/dock/#/@tokens/send?to=bob#memo");
    });
    it("reads them back: the app, and the route with its query and its own fragment", () => {
        expect(parseHash("#/@tokens/send?to=bob#memo")).toEqual({ app: "tokens", path: "/send?to=bob#memo" });
        expect(parseHash("#/@ipfs/")).toEqual({ app: "ipfs", path: "/" });
        expect(parseHash("#/@tokens")).toEqual({ app: "tokens", path: "/" });
        expect(parseHash("#/@tokens/a#b?c")).toEqual({ app: "tokens", path: "/a#b?c" });
    });
    it("nothing else is one of the dock's addresses: no fragment, another form, a name that is not an app's", () => {
        for (const hash of ["", "#", "#/", "#tokens", "#/tokens/", "#/@Tokens/", "#/@a.b/", "#@tokens/"]) expect(parseHash(hash), hash).toBeUndefined();
    });
});
