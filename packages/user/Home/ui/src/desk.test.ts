import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import names from "../../../../../rust/psibase_client_plugin/apps.txt?raw";
import page from "../index.html?raw";

import { openSettings } from "../../../CommonApi/common/packages/common-lib/src/settings";
import { type HomeSettings, comesBack, HOME_SETTINGS, accountWays, asksAllowing, asksBlocking, goneApps, mayAsk, cleanSettings, mayReachClosed, mayUseMedia, frameAllow, settingsKeyOf, MAX_APPS, MAX_FAVS, MAX_ICON, appsOf, fuelPercent, isIcon, readIcons, markPicture, address, closed, deskOf, isRoute, opened, originOf, parse, read, said, widthClass, whyNotShown, parted, partedNote, noteLines, isWelcomeRoute, welcomeAsked, welcomeSteps, STORE_KEY, isShown, makeFront, welcomeOnStart, ownPagePaints, waitsPlain, welcomeLater, welcomeUnderWay, waitingWelcomeFires, welcomeEnds } from "./desk";
import { type Known, whatGoes } from "./what-goes";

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
        expect(again.desks.alice).toEqual({ open: ["ipfs"], routes: {} });
        expect(again.desks.bob.open).toEqual(["contacts"]);
    });
    it("leaves out what it did not write", () => {
        const stored = read(JSON.stringify({ v: 1, desks: { alice: { open: ["tokens", "tokens", "BAD", 3], routes: { tokens: "//x", ipfs: "/ok" }, side: "middle" }, "NOT AN ACCOUNT": { open: [] } } }));
        expect(stored.desks).toEqual({ alice: { open: ["tokens"], routes: { ipfs: "/ok" } } });
        expect(read("{").desks).toEqual({});
        expect(read(JSON.stringify({ v: 2, desks: { alice: {} } })).desks).toEqual({});
    });
    it("A PERSON'S DESK IN A ROLE IS KEPT APART, under the person and the role, and comes back as it was kept", () => {
        const stored = read(null);
        opened(deskOf(stored, "alice1"), "notes", "/today");
        opened(deskOf(stored, "alice1/roles/acme1"), "shop", "/cart");
        expect(read(JSON.stringify(stored)).desks).toEqual({ alice1: { open: ["notes"], routes: { notes: "/today" } }, "alice1/roles/acme1": { open: ["shop"], routes: { shop: "/cart" } } });
    });
    it("a name that is neither a person's nor a person's in a role is left out", () => {
        const kept = { open: ["shop"], routes: {} };
        const stored = read(JSON.stringify({ v: 1, desks: { "alice1/roles/acme1": kept, "alice1/roles": kept, "alice1/desks/acme1": kept, "alice1/roles/NOT ONE": kept, "alice1/roles/acme1/more": kept, "/roles/acme1": kept } }));
        expect(Object.keys(stored.desks)).toEqual(["alice1/roles/acme1"]);
    });
    it("ONLY A DESK THAT WAS KEPT IS READ: under a name every object carries by itself there is none, and a new one is made as under any name with none", () => {
        const stored = read(JSON.stringify({ v: 1, desks: { alice1: { open: ["notes"], routes: {} } } }));
        expect(["constructor", "toString", "alice1", "bob22"].map((who) => deskOf(stored, who).open)).toEqual([[], [], ["notes"], []]);
    });
    it("and where an app was is only what the desk kept for THAT app: no place under a name every object carries by itself", () => {
        const desk = deskOf(read(null), "alice1");
        opened(desk, "notes", "/today");
        expect(["constructor", "toString", "notes", "shop"].map((app) => desk.routes[app])).toEqual([undefined, undefined, "/today", undefined]);
    });
});

describe("the dock's widths", () => {
    it("are narrow (a phone) and wide", () => {
        expect(widthClass(390)).toBe("narrow");
        expect(widthClass(700)).toBe("narrow");
        expect(widthClass(701)).toBe("wide");
        expect(widthClass(1400)).toBe("wide");
    });
});

describe("why an app's page is not showing in its frame (`whyNotShown`)", () => {
    it("THERE IS NO 'not opened as you yet': the dock's session serves every app, so a page that does not show is never answered with a round", () => {
        for (const saidWhoAsked of [true, false, undefined]) expect(["no-referer", "refused"]).toContain(whyNotShown({ saidWhoAsked }));
    });
    it("the browser does not say which page asks: the app's host refused the dock, and that is said", () => {
        expect(whyNotShown({ saidWhoAsked: false })).toBe("no-referer");
    });
    it("otherwise why is not known here, and the browser is not blamed", () => {
        expect(whyNotShown({ saidWhoAsked: true })).toBe("refused");
        // (The dock's small frame has not loaded yet: nothing is concluded from that.)
        expect(whyNotShown({ saidWhoAsked: undefined })).toBe("refused");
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
    it("only an icon that was kept for THAT app is read: none under a name every object carries by itself", () => {
        const kept = readIcons(JSON.stringify({ tokens: svg }));
        expect(["constructor", "toString", "tokens", "shop"].map((app) => kept[app])).toEqual([undefined, undefined, svg, undefined]);
    });
});

describe("which picture stands for an app in the bar (markPicture)", () => {
    const listing = "/proxy/appstore/listing/shop/icon?v=b1";
    const told = { shop: "data:image/png;base64,iVBORw0KGgo=", bob: "data:image/png;base64,AAAA" };
    it("a listed app's own listing picture, in place of the icon its page told", () => {
        expect(markPicture({ icon: listing }, told, "shop")).toBe(listing);
    });
    it("the icon the app's own page told only where the listing has no picture, or the app is not listed", () => {
        expect(markPicture({}, told, "shop")).toBe(told.shop);
        expect(markPicture(undefined, told, "shop")).toBe(told.shop);
    });
    it("neither: none (the letter stands in), whatever other apps told", () => {
        expect(markPicture({}, told, "alice")).toBeUndefined();
        expect(markPicture(undefined, {}, "shop")).toBeUndefined();
    });
    it("only what a page told for THAT app: none under a name every object carries by itself", () => {
        expect(["constructor", "toString", "shop", "alice"].map((app) => markPicture(undefined, told, app))).toEqual([undefined, undefined, told.shop, undefined]);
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
    it("the list itself: the wallet first, and the names a person reads in the dock and psicl alike", () => {
        const apps = appsOf(names);
        expect(apps[0]).toMatchObject({ app: "tokens", name: "Wallet" });
        const called = Object.fromEntries(apps.map((a) => [a.app, a.name]));
        expect(called).toMatchObject({ bridge: "Token Bridge", relay: "Networks", ipfs: "Files", profiles: "Profile", vserver: "Resources" });
        for (const app of apps) expect(app.about.length).toBeGreaterThan(10);
    });
});

describe("THE DOCK'S ACCOUNT BY ITS TWO KEEPERS: the node's session and this device's supervisor", () => {
    it("they agree, or the supervisor has not said yet: apps are shown", () => {
        expect(parted("alice", "alice")).toBe("agree");
        expect(parted("alice", undefined)).toBe("unknown");
        // Nobody is signed in to the dock: there is nothing to part.
        expect(parted(null, "")).toBe("unknown");
        expect(parted(null, "bob")).toBe("unknown");
    });
    it("the node has a session and this device's supervisor holds nobody (the session was made at another port): parted", () => {
        expect(parted("alice", "")).toBe("nobody");
    });
    it("this device's supervisor is entered as somebody else", () => {
        expect(parted("alice", "bob")).toBe("another");
    });
    it("nobody on this device: the note greets, offers the one press as the account and explains nothing; for two accounts it names both and offers both", () => {
        const nobody = partedNote("alice", "");
        expect(nobody.said).toBe("Welcome back");
        expect(nobody.hint).toBe("");
        expect(nobody.presses).toEqual([{ account: "alice", label: "Sign in as alice" }]);
        const another = partedNote("alice", "bob");
        expect(another.said).toContain("alice");
        expect(another.said).toContain("bob");
        expect(another.presses.map((p) => p.account)).toEqual(["alice", "bob"]);
        expect(another.presses.map((p) => p.label)).toEqual(["Continue as alice", "Continue as bob"]);
    });
    it("no paragraph is drawn for a hint that is not there, and one is for a hint that is", () => {
        expect(noteLines(partedNote("alice", ""))).toEqual([{ text: "Welcome back", hint: false }]);
        const another = partedNote("alice", "bob");
        expect(another.hint).not.toBe("");
        expect(noteLines(another)).toEqual([
            { text: another.said, hint: false },
            { text: another.hint, hint: true },
        ]);
    });
});

describe("the stars a device kept before the account had settings", () => {
    it("are carried with the account's desk as they were kept, held to app names (keeping the desk does not take them away)", () => {
        const stored = read(JSON.stringify({ v: 1, desks: { alice: { open: [], routes: {}, favs: ["forum", "forum", "BAD", 3, "tokens"] }, bob: { open: [], routes: {} } } }));
        expect(stored.desks.alice.favs).toEqual(["forum", "tokens"]);
        expect(stored.desks.bob.favs).toBeUndefined();
        const many = read(JSON.stringify({ v: 1, desks: { alice: { favs: Array.from({ length: 60 }, (_, i) => `app${i}`) } } }));
        expect(many.desks.alice.favs).toHaveLength(MAX_FAVS);
    });
});

describe("fuel as one number (`fuelPercent`): the tank's balance as a share of its capacity", () => {
    it("is whole percent, rounded down, held to 0..100", () => {
        expect(fuelPercent("72", "100")).toBe(72);
        expect(fuelPercent("0", "100000")).toBe(0);
        expect(fuelPercent("99999", "100000")).toBe(99);
        expect(fuelPercent("100000", "100000")).toBe(100);
        expect(fuelPercent("250000", "100000")).toBe(100);
        expect(fuelPercent("123456789012345678901234", "246913578024691357802468")).toBe(50);
    });
    it("says nothing where the figures are not whole numbers of the smallest unit, or there is no capacity", () => {
        expect(fuelPercent("7.5", "10")).toBeUndefined();
        expect(fuelPercent(7, 10)).toBeUndefined();
        expect(fuelPercent("5", "0")).toBeUndefined();
        expect(fuelPercent("-1", "10")).toBeUndefined();
        expect(fuelPercent(undefined, "10")).toBeUndefined();
    });
});

describe("the welcome of a new account", () => {
    // (Apps of a network built on this one stand among the account's: none of them is a step, whatever it is called.)
    const installed = ["tokens", "favor", "contacts", "profiles", "forum"];
    it("is Profile's page and nothing else, for an account that has the app", () => {
        expect(welcomeSteps(installed)).toEqual([{ app: "profiles", path: "/welcome.html" }]);
    });
    it("an account without Profiles has no step: the home screen", () => {
        expect(welcomeSteps(["tokens", "contacts", "favor"])).toEqual([]);
    });
    it("is asked for by the dock's own address: `welcome` in its query, at the dock's first page and nowhere else", () => {
        expect(welcomeAsked("/", "?welcome")).toEqual({ at: 0 });
        expect(welcomeAsked("/", "")).toBeUndefined();
        expect(welcomeAsked("/", "?q=1")).toBeUndefined();
        expect(welcomeAsked("/@tokens/", "?welcome")).toBeUndefined();
    });
    it("the address an invitation's sign-up writes asks for the same welcome and names nobody", () => {
        // (What stands after `welcome`, and beside it, is not read: no inviter, no invite, and nothing is held to who is signed in.)
        for (const search of ["?welcome=bob22&invite=1z", "?welcome=", "?welcome=carol22", "?welcome=Not%20A%20Name", "?welcome=//evil.example", "?invite=1z&welcome=sat"]) expect(welcomeAsked("/", search), search).toEqual({ at: 0 });
    });
    it("knows a welcome page's route, which is not a place to open the app at again", () => {
        expect(isWelcomeRoute("/welcome.html")).toBe(true);
        expect(isWelcomeRoute("/welcome.html?inviter=dan")).toBe(true);
        expect(isWelcomeRoute("/welcome.htmlx")).toBe(false);
        expect(isWelcomeRoute("/")).toBe(false);
        expect(isWelcomeRoute(undefined)).toBe(false);
    });
    it("is kept with the account's desk: the step it stands at, and whether it waits", () => {
        const kept = (welcome: unknown) => read(JSON.stringify({ v: 1, desks: { sat: { open: [], routes: {}, welcome } } })).desks.sat.welcome;
        expect(kept({ at: 0 })).toEqual({ at: 0 });
        expect(kept({ at: 0, later: true })).toEqual({ at: 0, later: true });
        expect(kept({ at: -1 })).toBeUndefined();
        expect(kept({ at: "1" })).toBeUndefined();
        expect(STORE_KEY).toBe("home.desk.v1");
    });
    it("a welcome kept on the device from before is kept only where its step is still a step", () => {
        const kept = (welcome: unknown) => read(JSON.stringify({ v: 1, desks: { sat: { open: [], routes: {}, welcome } } })).desks.sat.welcome;
        // (One kept when the itinerary had three steps and named an inviter: neither word of it is read.)
        expect(kept({ inviter: "", at: 0 })).toEqual({ at: 0 });
        expect(kept({ inviter: "carol", at: 1, invite: "p4w8ah" })).toEqual({ at: 1 });
        expect(kept({ inviter: "carol", at: 2, invite: "p4w8ah" })).toBeUndefined();
    });
});

describe('"Account & keys" in the dock\'s frame (`keysPage`, `keysMayGo`)', async () => {
    const { KEYS_APP, keysMayGo, keysPage } = await import("./desk");
    const where = { protocol: "https:", host: "home.example.net:8443" };
    it("is the sign-in page's manage step, returning to the dock's address of it", () => {
        const q = new URLSearchParams(keysPage("alice").split("?")[1]);
        expect(keysPage("alice").startsWith("/sign-in.html?")).toBe(true);
        expect([q.get("step"), q.get("app"), q.get("path"), q.get("account")]).toEqual(["manage", "home", `/@${KEYS_APP}/`, "alice"]);
    });
    it("takes the tab to the sign-in page, the vault's passkey page or the dock, and nowhere else", () => {
        expect(keysMayGo("https://supervisor.example.net:8443/sign-in.html?step=account&app=home", where)).toBe(true);
        expect(keysMayGo("https://vault.example.net:8443/passkey.html?do=get", where)).toBe(true);
        expect(keysMayGo("https://home.example.net:8443/", where)).toBe(true);
        for (const no of [
            "https://supervisor.example.net:8443/switch.html?app=tokens",
            "https://vault.example.net:8443/cli-login.html",
            "https://vault.example.net:8443/",
            "https://tokens.example.net:8443/",
            "https://supervisor.example.net/sign-in.html",
            "http://supervisor.example.net:8443/sign-in.html",
            "https://supervisor.example.net.evil.example/sign-in.html",
            "javascript:alert(1)",
            "/sign-in.html",
            "",
            7,
            null,
        ])
            expect(keysMayGo(no, where)).toBe(false);
    });
});

// "ACCOUNT & KEYS" SAID ITS KEYS ARE NOT IN THE DOCK'S FRAME (gofractally/psibase#3338): in a browser that keeps a
// framed origin's storage apart the sign-in page, framed, found no session and drew its first form there. It now
// draws nothing and says `keys-not-here`; this is what the dock does with that word.
describe('"Account & keys" whose keys are not in the dock\'s frame (`keysElsewhere`, `keysBack`, `keysLine`)', async () => {
    const { keysBack, keysElsewhere, keysLine } = await import("./desk");
    const FROM = "/@forum/c/general?sort=new#invite";

    it("from the keys frame, in front: the tab goes to that page's own keys, and the way back is the place the person was at before", () => {
        // FAULT: the way back is the view's own address; back there its frame says the same and the tab leaves again.
        expect(keysElsewhere({ taken: true, inFront: true, from: FROM })).toEqual({ does: "round", back: FROM });
    });

    it("from another frame or origin, or with another word (not taken): nothing", () => {
        // FAULT: any page in any slot of the dock can send the tab to the sign-in page.
        expect(keysElsewhere({ taken: false, inFront: true, from: FROM })).toEqual({ does: "nothing" });
    });

    it("the person has gone elsewhere meanwhile: the frame is taken away, and nobody is taken from what they are looking at", () => {
        // FAULT: the tab leaves the app the person went on to.
        expect(keysElsewhere({ taken: true, inFront: false, from: FROM })).toEqual({ does: "drop" });
    });

    it("the address itself named the view (typed, loaded again): there is no place before, and the way back is the dock's first page", () => {
        // FAULT: the way back is nothing, or the view's own address.
        expect(keysBack(undefined)).toBe("/");
    });

    it("the place before is never the view's own address, nor anything that is not a place of the dock", () => {
        // FAULT: an address of the view (another path under it) is the way back, and Back from the sign-in page is the view again.
        expect(keysBack("/@supervisor/anything?x=1")).toBe("/");
        // FAULT: what is not a path of the dock's own is put in the tab's history and handed to the sign-in page.
        expect(keysBack("//elsewhere.example/@forum/")).toBe("/");
    });

    it("the dock's own places are the way back as they are: an app's, Settings, the first page", () => {
        // FAULT: only an app's place counts, and the person comes back to the first page from anywhere else.
        expect(["/#settings", "/", "/@tokens/"].map(keysBack)).toEqual(["/#settings", "/", "/@tokens/"]);
    });

    const view = { inFront: true, going: false, cover: "wait" as const, framed: true };

    it("the line says the view is opening, with nothing to press, from the making of its frame until the page answers", () => {
        // FAULT: the stage is plain ground while the view loads (a wait with no progress).
        expect(keysLine(view)).toEqual({ is: "opening", said: "Opening Account & keys" });
    });

    it("and while the tab is on its way to the keys' own page, whatever is in front by then", () => {
        // FAULT: the line goes with the frame, and the stage says nothing until the tab has left.
        expect(keysLine({ inFront: false, going: true, cover: undefined, framed: false })).toEqual({ is: "opening", said: "Opening Account & keys" });
    });

    it("the frame's page never answered: said in words, with the way to the same keys on the sign-in page and the press that tries again", () => {
        // FAULT: the bar moves for good over a page that did not load.
        expect(keysLine({ ...view, cover: "silent" })).toEqual({ is: "failed", said: "Account & keys could not be opened here.", press: "Open it on the sign-in page", again: "Try again" });
    });

    it("no line once the view is shown, nor over another app, nor where its page left (the dock's cover says that)", () => {
        // FAULT: the line stays over the keys the person is reading.
        expect(keysLine({ ...view, cover: undefined })).toBeUndefined();
        // FAULT: the line is drawn over whatever app is in front while the view loads behind it.
        expect(keysLine({ ...view, inFront: false })).toBeUndefined();
        // FAULT: two things are said of a page that left: the dock's cover with its press, and this line.
        expect(keysLine({ ...view, cover: "left" })).toBeUndefined();
        // FAULT: the line is drawn for a view that has no frame (the device's supervisor is not the dock's account).
        expect(keysLine({ ...view, framed: false })).toBeUndefined();
    });
});

describe("the app in front asks for the tab (`appMayLeave`)", async () => {
    const { appMayLeave } = await import("./desk");
    const where = { protocol: "https:", host: "home.example.net:8443" };
    it("goes to a page of that app's own host, and to no other host", () => {
        expect(appMayLeave("vault", "https://vault.example.net:8443/passkey.html#secret", where)).toBe(true);
        for (const no of ["https://tokens.example.net:8443/passkey.html", "https://vault.example.net/passkey.html", "http://vault.example.net:8443/passkey.html", "https://vault.example.net:8443.evil.example/", "javascript:alert(1)", "/passkey.html", "", 7, undefined, `https://vault.example.net:8443/${"a".repeat(5000)}`])
            expect(appMayLeave("vault", no, where)).toBe(false);
    });
    it("AN APP CALLED `invite` OR `www` IS AN APP LIKE ANY OTHER: a page of its own host does not get the tab", () => {
        expect(appMayLeave("invite", "https://invite.example.net:8443/i/abc#secret", where)).toBe(false);
        expect(appMayLeave("www", "https://www.example.net:8443/", where)).toBe(false);
    });
});

describe("a link a framed page hands over names an app of this network, or it does not (`appAt`)", async () => {
    const { appAt } = await import("./desk");
    const where = { protocol: "https:", host: "home.example.net:8443" };
    it("an app's own host is that app, with the place in it", () => {
        expect(appAt("https://forum.example.net:8443/", where)).toEqual({ app: "forum", path: "/" });
        expect(appAt("https://forum.example.net:8443/c/meta?sort=new#top", where)).toEqual({ app: "forum", path: "/c/meta?sort=new#top" });
    });
    it("anything else is not: another site, port or scheme, a host below an app's, the network itself, no address", () => {
        for (const no of ["https://example.org/", "https://forum.example.net/", "http://forum.example.net:8443/", "https://a.forum.example.net:8443/", "https://example.net:8443/", "https://forum.example.net:8443.evil.example/", "javascript:alert(1)", "/c/meta", "", 7, undefined, `https://forum.example.net:8443/${"a".repeat(5000)}`])
            expect(appAt(no, where)).toBeUndefined();
    });
});

describe("the look is the person's choice", () => {
    it("the dock's own page has both palettes, asks the device the ordinary way, and reads the choice before it is drawn", () => {
        const palette = readFileSync(new URL("./dock.css", import.meta.url), "utf8");
        expect(page).toContain('<meta name="color-scheme" content="dark light" />');
        // (Before the style and before the body: the first picture is already in the person's scheme.)
        expect(page.indexOf('<script src="/common/preferences.js"></script>')).toBeGreaterThan(0);
        expect(page.indexOf('<script src="/common/preferences.js"></script>')).toBeLessThan(page.indexOf("<body>"));
        expect(palette).toMatch(/@media \(prefers-color-scheme: light\) \{\s*:root \{/);
        // (A scheme fixed on the root would be the dock's, not the person's.)
        expect(palette).not.toMatch(/:root \{[^}]*color-scheme:/);
    });
    it("every colour of the dark palette has its light one", () => {
        const palette = readFileSync(new URL("./dock.css", import.meta.url), "utf8");
        const names = (block: string) => [...block.matchAll(/(--[a-z-]+):\s*(#|0 18px)/g)].map((m) => m[1]).sort();
        const dark = palette.slice(palette.indexOf(":root {"), palette.indexOf("@media (prefers-color-scheme: light)"));
        const light = palette.slice(palette.indexOf("@media (prefers-color-scheme: light)"), palette.indexOf("* { box-sizing"));
        expect(names(light)).toEqual(names(dark));
        expect(names(light).length).toBe(12);
    });
});

describe("the account's settings", () => {
    it("keeps which apps the account blocked from asking for approvals, through the one filter", () => {
        expect(mayAsk(undefined, "shop")).toBe(true);
        expect(mayAsk({}, "shop")).toBe(true);
        const asks = asksBlocking(undefined, "shop");
        expect(mayAsk({ asks }, "shop")).toBe(false);
        expect(mayAsk({ asks }, "tokens")).toBe(true);
        // (Read back from the file or the device: only well-made entries.)
        expect(cleanSettings({ asks: { shop: false, "Not An App": false, tokens: "no" } })).toEqual({ asks: { shop: false } });
        expect(cleanSettings({ asks: ["shop"] })).toEqual({});
        expect(mayAsk(cleanSettings({ asks }), "shop")).toBe(false);
        // "Allow again" takes the entry out, and leaves the others.
        expect(asksAllowing(asksBlocking(asks, "forum"), "shop")).toEqual({ forum: false });
        expect(mayAsk({ asks: asksAllowing(asks, "shop") }, "shop")).toBe(true);
    });
    it("are auto and no edited list for an account that chose nothing", () => {
        expect(HOME_SETTINGS).toEqual({ appearance: "auto" });
        expect(cleanSettings({})).toEqual({});
    });
    it("THE ACCOUNT'S OWN LIST OF APPS (`apps`): app names in their order, each once, and what is no app's name is dropped; what is not a list is no list", () => {
        expect(cleanSettings({ apps: ["forum", "Not An App", "tokens", 7, "forum"] })).toEqual({ apps: ["forum", "tokens"] });
        expect(cleanSettings({ apps: "forum" })).toEqual({});
    });
    it('a list the account emptied is a list with no app in it, not "never chosen"', () => {
        expect(cleanSettings({ apps: [] })).toEqual({ apps: [] });
    });
    it("the list holds MAX_APPS names at the most: the first of them", () => {
        const many = Array.from({ length: MAX_APPS + 3 }, (_, i) => `app${i}`);
        expect(cleanSettings({ apps: many }).apps).toEqual(many.slice(0, MAX_APPS));
    });
    it("take only what is well made", () => {
        expect(cleanSettings({ appearance: "sepia", favourites: "forum" })).toEqual({});
        expect(cleanSettings({ appearance: "light", favourites: ["forum", "Not An App", "forum", 7, "tokens"] })).toEqual({ appearance: "light", favourites: ["forum", "tokens"] });
        expect(cleanSettings({ favourites: [] })).toEqual({ favourites: [] });
        // The home screen as the person arranged it (launcher-kept.ts): a layout of apps' accounts, or nothing.
        expect(cleanSettings({ launcher: { pages: [["tokens", "Not An App", { id: "f:1", name: "Money", apps: ["forum", "chat"] }], ["mail"]] } })).toEqual({ launcher: { pages: [["tokens", { id: "f:1", name: "Money", apps: ["forum", "chat"] }], ["mail"]] } });
        expect(cleanSettings({ launcher: ["tokens"] })).toEqual({});
        // "May reach me when closed": the account's word app by app; NO app is on until it says so, whatever its name.
        expect(cleanSettings({ reach: { chat: false, mailapp: true, "Not An App": true, forum: "yes" } })).toEqual({ reach: { chat: false, mailapp: true } });
        expect(cleanSettings({ reach: ["chat"] })).toEqual({});
        expect(mayReachClosed(undefined, "chat")).toBe(false);
        expect(mayReachClosed({}, "chat")).toBe(false);
        expect(mayReachClosed({ reach: { chat: true } }, "chat")).toBe(true);
        expect(mayReachClosed({}, "mailapp")).toBe(false);
        expect(mayReachClosed({ reach: { chat: false, mailapp: true } }, "chat")).toBe(false);
        expect(mayReachClosed({ reach: { chat: false, mailapp: true } }, "mailapp")).toBe(true);
        // "May use the camera and microphone": NO app until the account says so, whatever its name; it is the frame's `allow`.
        expect(cleanSettings({ media: { chat: false, mailapp: true, "Not An App": true } })).toEqual({ media: { chat: false, mailapp: true } });
        expect(frameAllow(undefined, "chat")).toBe("clipboard-write");
        expect(frameAllow({}, "chat")).toBe("clipboard-write");
        expect(frameAllow({ media: { chat: true } }, "chat")).toBe("clipboard-write; camera; microphone");
        expect(frameAllow(undefined, "forum")).toBe("clipboard-write");
        expect(frameAllow({ media: { chat: false } }, "chat")).toBe("clipboard-write");
        expect(mayUseMedia({ media: { mailapp: true } }, "mailapp")).toBe(true);
        expect(settingsKeyOf("alice")).toBe("home.settings.v1.alice");
    });
    it("ONLY THE ACCOUNT'S OWN WORD FOR AN APP IS READ: a name every object carries by itself is no entry of a setting, so an app of that name stands as any app the account said nothing about", () => {
        // (The settings as they are handed: through the one filter.)
        const now = cleanSettings({ reach: { chat: true }, media: { chat: true }, asks: { chat: false } });
        const apps = ["constructor", "toString", "chat", "shop"];
        expect(apps.map((app) => mayReachClosed(now, app))).toEqual([false, false, true, false]);
        expect(apps.map((app) => mayUseMedia(now, app))).toEqual([false, false, true, false]);
        expect(apps.map((app) => frameAllow(now, app))).toEqual(["clipboard-write", "clipboard-write", "clipboard-write; camera; microphone", "clipboard-write"]);
        expect(apps.map((app) => mayAsk(now, app))).toEqual([true, true, false, true]);
    });
});

describe("WHAT SHE ALLOWED OR REFUSED AN APP GOES WITH THE APP (gofractally/psibase#3494): one way for `reach`, `media` and `asks`", () => {
    // (alice let `chat` reach her while closed and use the camera and microphone, said no to both for `shop`, and
    // blocked `shop` and `forum` from asking for approvals. `mail` may reach her, and `meet` has the camera.)
    const hers: Partial<HomeSettings> = { reach: { chat: true, shop: false, mail: true }, media: { chat: true, shop: false, meet: true }, asks: { shop: false, forum: false } };
    /** A device: what its store keeps (the settings' copy, and the notes of what was dropped). */
    const deviceOf = () => {
        const kept = new Map<string, string>();
        return { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, text: string) => void kept.set(key, text), removeItem: (key: string) => void kept.delete(key) };
    };
    type Device = ReturnType<typeof deviceOf>;
    /** The dock's page loaded on that device as `account`: its settings from the device's copy, and what the device noted as dropped. */
    const load = (device: Device, account = "alice1") => {
        const key = settingsKeyOf(account);
        const settings = openSettings<HomeSettings>({ account, app: "home", name: "preferences", defaults: HOME_SETTINGS, clean: cleanSettings, cache: { read: () => device.getItem(key), write: (text) => device.setItem(key, text) } });
        const gone = goneApps({ account: () => account, store: () => device });
        gone.read();
        return { device, settings, gone, now: () => gone.now(settings.get()) };
    };
    /** Her page with those settings, as her own presses made them. */
    const page = (device: Device = deviceOf()) => {
        const loaded = load(device);
        loaded.settings.set(hers);
        return loaded;
    };
    /** No role is in use, and her account's auth service is `auth-sig`: the dock may frame its page though it is in nobody's list. */
    const known = (list: string[]): Known => ({ inDock: (app) => list.includes(app), sessionAuth: { answer: "auth-sig" }, stack: { inUse: false, confirmed: true, auth: [] }, networksOwn: () => false });
    /** HER LIST IS READ, as the page does it (`said` false: only this device's copy of it is there), and what goes by it is dropped. */
    const listRead = (at: ReturnType<typeof load>, list: string[], said = true) =>
        at.gone.drop(whatGoes({ storeSaid: said, ...at.gone.named(at.settings.get()), offer: undefined, refused: undefined, open: [], places: [], loaded: [], front: undefined, onTop: [] }, known(list)));

    it("REMOVED, THE PAGE LOADED AGAIN, ADDED AGAIN, AND NO SETTINGS WRITE IN BETWEEN: she is not present for it while closed, and its frame has no camera or microphone", () => {
        const at = page();
        listRead(at, ["shop", "mail", "meet", "forum"]);
        const again = load(at.device);
        listRead(again, ["shop", "mail", "meet", "forum", "chat"]);
        // FAULT: what was dropped is kept in the page's memory only, and a load forgets it.
        expect([mayReachClosed(again.now(), "chat"), frameAllow(again.now(), "chat")]).toEqual([false, "clipboard-write"]);
    });
    it("the app is off her list: what she allowed it holds no longer, at once", () => {
        const at = page();
        at.gone.drop({ allowed: ["chat"], blocks: [] });
        // FAULT: `reach` does not go this way: added again, the app is present for her while closed.
        expect(mayReachClosed(at.now(), "chat")).toBe(false);
        // FAULT: `media` does not: added again, its frame has the camera and microphone.
        expect(frameAllow(at.now(), "chat")).toBe("clipboard-write");
    });
    it("NEVER WHILE HER LIST IS NOT KNOWN: only this device's copy of it is there, and nothing is dropped by that", () => {
        const at = page();
        listRead(at, [], false);
        // FAULT: dropped though the list was not known.
        expect([mayReachClosed(at.now(), "chat"), frameAllow(at.now(), "chat")]).toEqual([true, "clipboard-write; camera; microphone"]);
    });
    it("an entry that says no goes too: added again, the app is one she never decided anything for", () => {
        const at = page();
        at.gone.drop({ allowed: ["shop"], blocks: [] });
        // FAULT: only an entry that says yes is dropped.
        expect({ reach: at.now()?.reach, media: at.now()?.media }).toEqual({ reach: { chat: true, mail: true }, media: { chat: true, meet: true } });
    });
    it("another app's entries are untouched", () => {
        const at = page();
        at.gone.drop({ allowed: ["chat"], blocks: ["shop"] });
        // FAULT: a setting is emptied when one of its apps goes.
        expect([mayReachClosed(at.now(), "mail"), frameAllow(at.now(), "meet"), mayAsk(at.now(), "forum")]).toEqual([true, "clipboard-write; camera; microphone", false]);
    });
    it("THE BLOCK GOES WHEN THE DOCK MAY NOT FRAME THE APP, as before, and not with what she allowed it", () => {
        const at = page();
        at.gone.drop({ allowed: ["shop"], blocks: [] });
        // FAULT: the block goes with the app's place in the list: an app the dock still frames can ask again.
        expect(mayAsk(at.now(), "shop")).toBe(false);
        at.gone.drop({ allowed: [], blocks: ["shop"] });
        // FAULT: a block outlives the app's removal.
        expect(mayAsk(at.now(), "shop")).toBe(true);
    });
    it("AN APP OFF HER LIST THAT THE DOCK MAY STILL FRAME (her account's auth service): its frame has no camera or microphone after the drop, and the block on it stays", () => {
        const at = load(deviceOf());
        at.settings.set({ media: { "auth-sig": true }, asks: { "auth-sig": false } });
        listRead(at, ["forum"]);
        // FAULT: these two go by the block's rule: her auth service's page keeps them, with no switch anywhere.
        expect(frameAllow(at.now(), "auth-sig")).toBe("clipboard-write");
        expect(mayAsk(at.now(), "auth-sig")).toBe(false);
    });
    it("IT RIDES THE NEXT WRITE SHE CAUSES: her settings are then without the app's entries", () => {
        const at = page();
        at.gone.drop({ allowed: ["chat"], blocks: [] });
        at.settings.set({ ...at.gone.riding(at.settings.get()), appearance: "dark" });
        // FAULT: nothing rides: her file keeps the entries, and a device that never saw the app gone revives them.
        expect(at.settings.get()).toEqual({ appearance: "dark", reach: { shop: false, mail: true }, media: { shop: false, meet: true }, asks: { shop: false, forum: false } });
    });
    it("A SETTING THAT DOES NOT NAME THE APP IS NOT WRITTEN, and with nothing dropped nothing rides", () => {
        const at = page();
        // FAULT: each of the three is written with every write of hers.
        expect(at.gone.riding(at.settings.get())).toEqual({});
        at.gone.drop({ allowed: ["mail"], blocks: [] });
        // FAULT: once an app is dropped, all three are written, the two that never named it too.
        expect(at.gone.riding(at.settings.get())).toEqual({ reach: { chat: true, shop: false } });
    });
    it("NO SETTING STAYS NO SETTING: with an app dropped, a setting she never kept is not made for it, and where there are no settings there are none", () => {
        const at = load(deviceOf());
        at.settings.set({ reach: { chat: true } });
        at.gone.drop({ allowed: ["chat", "shop"], blocks: ["shop"] });
        // FAULT: the taking-out makes a setting she never kept (`media` and `asks` here, each empty).
        expect(at.now()).toEqual({ ...at.settings.get(), reach: {} });
        // FAULT: settings are made where there are none.
        expect(at.gone.now(undefined)).toBeUndefined();
    });
    it("ONCE IT RODE, THE NOTE IS OVER: what she says of the app after adding it again holds, on this page and after a load", () => {
        const at = page();
        at.gone.drop({ allowed: ["chat"], blocks: [] });
        at.settings.set({ ...at.gone.riding(at.settings.get()), appearance: "dark" });
        at.settings.set({ reach: { ...at.now()?.reach, chat: true } });
        // FAULT: the app stays dropped on this page after the write, and her new word is hidden.
        expect(mayReachClosed(at.now(), "chat")).toBe(true);
        // FAULT: the device's note outlives the write, and the next load hides her new word.
        expect(mayReachClosed(load(at.device).now(), "chat")).toBe(true);
    });
    it("what the page hands the rule: the apps each setting names AS THEY HOLD NOW, the blocked apart from those she allowed something", () => {
        const at = page();
        // FAULT: one list for both, or a setting left out of its list.
        expect(at.gone.named(at.settings.get())).toEqual({ blocked: ["shop", "forum"], allowed: ["chat", "shop", "mail", "meet"] });
        at.gone.drop({ allowed: ["chat"], blocks: ["shop"] });
        // FAULT: an app that was dropped is named again at every reading of the list.
        expect(at.gone.named(at.settings.get())).toEqual({ blocked: ["forum"], allowed: ["shop", "mail", "meet"] });
    });
    it("the note is the account's own: another account on this device has nothing dropped by it", () => {
        const at = page();
        at.gone.drop({ allowed: ["chat"], blocks: ["shop"] });
        const other = load(at.device, "bob");
        other.settings.set(hers);
        // FAULT: one note for whoever uses the device.
        expect([mayReachClosed(other.now(), "chat"), mayAsk(other.now(), "shop")]).toEqual([true, false]);
    });
    it("a block this device noted as dropped before holds: the note is where it was", () => {
        const device = deviceOf();
        device.setItem("home.asks.gone.v1.alice1", JSON.stringify(["shop"]));
        // FAULT: the note moved, and a block dropped before is back for an app she added again.
        expect(mayAsk(page(device).now(), "shop")).toBe(true);
    });
    it("a note that cannot be read is no note: the page loads", () => {
        const device = deviceOf();
        device.setItem("home.allowed.gone.v1.alice1", "{");
        // FAULT: the dock's page does not start on a device whose note was damaged.
        expect(() => load(device)).not.toThrow();
    });
    it("ONLY AN ENTRY OF THE SETTING'S OWN IS DROPPED: a name every object carries by itself is no entry, and no setting is written for it", () => {
        const rides = ["constructor", "toString", "chat", "shop"].map((app) => {
            const at = load(deviceOf());
            at.settings.set({ reach: { chat: true, notes: true } });
            at.gone.drop({ allowed: [app], blocks: [app] });
            return at.gone.riding(at.settings.get());
        });
        expect(rides).toEqual([{}, {}, { reach: { notes: true } }, {}]);
    });
});

describe("shown to the person or not: what the dock tells each page (decision 40)", () => {
    it("the app in front is shown, and no other, though every frame is kept", () => {
        const at = { active: "forum", visible: true };
        expect(isShown({ app: "forum" }, at)).toBe(true);
        expect(isShown({ app: "mining" }, at)).toBe(false);
        // The desktop in front: no app's page is shown.
        expect(isShown({ app: "forum" }, { active: undefined, visible: true })).toBe(false);
    });
    it("with the dock's own tab hidden nothing is shown, the app in front included", () => {
        expect(isShown({ app: "forum" }, { active: "forum", visible: false })).toBe(false);
    });
    it("an approval page is on top of the app that asked: shown while that app is in front, whose page it is does not matter", () => {
        const approval = { app: "tokens", asked: { askerApp: "invite" } };
        expect(isShown(approval, { active: "invite", visible: true })).toBe(true);
        expect(isShown(approval, { active: "tokens", visible: true })).toBe(false);
        expect(isShown(approval, { active: "invite", visible: false })).toBe(false);
    });

    const state = (active: string | undefined, visible: boolean, pages: [number, string][]) => pages.map(([id, app]) => [id, isShown({ app }, { active, visible })] as const);
    const PAGES: [number, string][] = [
        [1, "forum"],
        [2, "mining"],
    ];
    it("a page is told nothing before its hello: the hello says how it starts", () => {
        const front = makeFront<number>();
        expect(front.changes(state("forum", true, PAGES))).toEqual([]);
    });
    it("switching to another app tells the one that went to the back, and the one that came to the front, once each", () => {
        const front = makeFront<number>();
        front.greeted(1, true);
        expect(front.changes(state("forum", true, PAGES))).toEqual([]);
        // Mining is opened: its frame is made, Forum goes to the back. Mining has not said hello yet.
        expect(front.changes(state("mining", true, PAGES))).toEqual([[1, false]]);
        front.greeted(2, true);
        // Said again with nothing changed (the dock draws often): nobody is told twice.
        expect(front.changes(state("mining", true, PAGES))).toEqual([]);
        // Back to Forum: both are told.
        expect(front.changes(state("forum", true, PAGES))).toEqual([
            [1, true],
            [2, false],
        ]);
    });
    it("hiding the dock's tab tells the app in front; the ones in the back were told already; showing it again tells the one in front alone", () => {
        const front = makeFront<number>();
        front.greeted(1, true);
        front.greeted(2, false);
        expect(front.changes(state("forum", false, PAGES))).toEqual([[1, false]]);
        expect(front.changes(state("forum", true, PAGES))).toEqual([[1, true]]);
    });
    it("a page loaded in the back is told so in its hello, and then only when it comes to the front", () => {
        const front = makeFront<number>();
        front.greeted(2, false);
        expect(front.changes(state("forum", true, PAGES))).toEqual([]);
        expect(front.changes(state("mining", true, PAGES))).toEqual([[2, true]]);
    });
    it("a frame that is gone is forgotten: a new page under the same number starts from its own hello", () => {
        const front = makeFront<number>();
        front.greeted(1, true);
        expect(front.changes([])).toEqual([]);
        expect(front.changes(state(undefined, true, PAGES))).toEqual([]);
    });
});

describe("the account panel's ways to an account that is not listed", () => {
    // THE FAULTS: the old label back ("＋ Another account", which a person looking to MAKE an account pressed and
    // was sent to the sign-in page's chooser); a "＋" on the row that makes nothing; a row of the dock's own that
    // makes an account by an app the dock names (the rows that make one are the auth services', handed in).
    it("the rows that make an account under an auth service, in the order handed in; then logging in, in the sign-in page's own words and with no ＋; and nothing after it", () => {
        const make = [
            { way: "make" as const, id: "a", label: "＋ New account", app: "one", path: "/new.html" },
            { way: "make" as const, id: "b", label: "＋ New shared account", app: "two", path: "/new.html" },
        ];
        expect(accountWays(make)).toEqual([...make, { way: "log-in", label: "Log in to another account" }]);
    });
    it("no row handed in: logging in, and nothing else", () => {
        expect(accountWays()).toEqual([{ way: "log-in", label: "Log in to another account" }]);
    });
});

describe("the first thing painted after a new account arrives is the right one (welcomeOnStart, ownPagePaints)", () => {
    it("AN ARRIVAL THAT ASKS FOR A WELCOME is undecided: as an invitation's sign-up writes it, or with the one word", () => {
        expect(welcomeOnStart("/", "?welcome=alice&invite=1z", undefined)).toBe("undecided");
        expect(welcomeOnStart("/", "?welcome=alice&invite=1z&next=home/", undefined)).toBe("undecided");
        expect(welcomeOnStart("/", "?welcome", undefined)).toBe("undecided");
    });
    it("a welcome KEPT for the account (it was in the middle of one, or one waits for the dock's own page) is undecided at the dock's own page", () => {
        expect(welcomeOnStart("/", "", { at: 1 })).toBe("undecided");
        expect(welcomeOnStart("/", "", { at: 0, later: true })).toBe("undecided");
    });
    it("NOTHING ASKS FOR A WELCOME: there is nothing to decide, and nothing to wait for", () => {
        expect(welcomeOnStart("/", "", undefined)).toBe("decided");
        expect(welcomeOnStart("/", "?q=1", undefined)).toBe("decided");
    });
    it("at an app's address the app is shown: nothing to decide, whatever is kept", () => {
        expect(welcomeOnStart("/@forum/c/x", "?welcome=alice&invite=1z", undefined)).toBe("decided");
        expect(welcomeOnStart("/@forum/", "", { at: 0 })).toBe("decided");
    });
    it("WHILE UNDECIDED THE DOCK'S OWN PAGE PAINTS ITS PLAIN GROUND: never the landing page (its tiles, its sentence) for a moment", () => {
        expect(ownPagePaints({ welcome: "undecided" })).toBe("ground");
    });
    it("ONCE DECIDED: the landing page; the ground is not kept", () => {
        expect(ownPagePaints({ welcome: "decided" })).toBe("landing");
    });
    it("an ordinary visit paints the landing page from the first: decided at once", () => {
        expect(ownPagePaints({ welcome: welcomeOnStart("/", "", undefined) })).toBe("landing");
    });
});

describe("a welcome that waits, and Settings (waitingWelcomeFires, welcomeUnderWay; gofractally/psibase#3293)", () => {
    // (The new account was on its way somewhere: its welcome waits for the dock's own first page.)
    const waits = welcomeLater({ at: 0 });
    const underWay = { at: 1 };
    it("is offered at the dock's first page", () => {
        expect(waitingWelcomeFires(waits, { settings: false })).toBe(true);
    });
    it("GOES ON WAITING AT SETTINGS, which is at the dock's own address too (with a fragment): a press on Settings is not answered with the welcome", () => {
        expect(waitingWelcomeFires(waits, { settings: true })).toBe(false);
    });
    it("nothing is offered where no welcome is kept", () => {
        expect(waitingWelcomeFires(undefined, { settings: false })).toBe(false);
    });
    it("one under way is not offered by this: its itinerary shows its own steps", () => {
        expect(waitingWelcomeFires(underWay, { settings: false })).toBe(false);
    });
    it("DOES NOT KEEP SETTINGS DOWN: one that only waits is not under way", () => {
        expect(welcomeUnderWay(waits)).toBe(false);
    });
    it("one whose steps are being shown is under way", () => {
        expect(welcomeUnderWay(underWay)).toBe(true);
    });
    it("no welcome is none under way", () => {
        expect(welcomeUnderWay(undefined)).toBe(false);
    });
});

describe("a welcome the person leaves (welcomeEnds): by the bar's Home, Settings, an app of their own choosing, Back", () => {
    const deskWith = (welcome: unknown) => read(JSON.stringify({ v: 1, desks: { alice: { open: [], routes: {}, welcome } } })).desks.alice;
    it("one under way is over: it says so, and nothing of it is kept for the next visit", () => {
        const desk = deskWith({ at: 0 });
        expect(welcomeEnds(desk)).toBe(true);
        expect("welcome" in desk).toBe(false);
    });
    it("one that WAITS for the dock's own page is not ended by where the person goes meanwhile", () => {
        const desk = deskWith({ at: 0, later: true });
        expect(welcomeEnds(desk)).toBe(false);
        expect(desk.welcome).toEqual({ at: 0, later: true });
    });
    it("none is none: nothing is ended", () => {
        expect(welcomeEnds(deskWith(undefined))).toBe(false);
    });
});

describe("the stage stays plain for an app that waits for the account's list to be read (waitsPlain)", () => {
    const waiting = { pending: true, appsRead: true, listRead: false };
    it("ONLY until the list is read: the app's place is not painted over with the landing page for a moment", () => {
        expect(waitsPlain(waiting)).toBe(true);
        expect(waitsPlain({ ...waiting, listRead: true })).toBe(false);
        expect(waitsPlain({ ...waiting, pending: false })).toBe(false);
        expect(waitsPlain({ ...waiting, appsRead: false })).toBe(false);
    });
});

describe("whether the dock comes back by itself where the node, asked again, names its account and this device's supervisor does not say it (gofractally/psibase#3208)", () => {
    it("the node CONFIRMED the account, NOBODY is on the device and no round was made in this tab: the tab makes the quiet round by itself", () => {
        expect(comesBack("nobody", true, null, "alice4")).toBe("by-itself");
    });
    it("the node COULD NOT BE ASKED: nothing is started on what it said before; the note", () => {
        expect(comesBack("nobody", false, null, "alice4")).toBe("note");
    });
    it("THE MARK NAMES THIS ACCOUNT (the round was made in this tab and the device still says nobody): no second try, the note as before", () => {
        expect(comesBack("nobody", true, "alice4", "alice4")).toBe("note");
    });
    it("the mark names ANOTHER account (a round made in this tab for whoever was here before): it does not hold this account's round back", () => {
        expect(comesBack("nobody", true, "bob5", "alice4")).toBe("by-itself");
        expect(comesBack("nobody", true, "alice", "alice4")).toBe("by-itself");
    });
    it("ANOTHER ACCOUNT on the device is never put right unasked, whatever the mark says: who to continue as is the person's to say", () => {
        for (const mark of [null, "alice4", "bob5"]) expect(comesBack("another", true, mark, "alice4"), String(mark)).toBe("note");
    });
});
