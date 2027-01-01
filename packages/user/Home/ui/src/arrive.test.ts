import { describe, expect, it } from "vitest";

import { knownWho, welcomeShown, ASK_AGAIN_MS, MAX_SHOWN_PATH, approvalAsksFirst, askRuling, askedFrom, askedOnce, askerStillThere, asksStandingFirst, sharedAsking, waitedRuling, unframedGets, stillWhereAsked, blockWords, askingWords, outsideWords, atListing, carriedWords, holdsPresses, isOwn, keptPlace, mayFrame, framing, isNetworksOwn, networksOwnKnown, mayGoOn, mayPutOnTop, namedApp, plainName, plainPath, refusedForNotInstalled, refusedWords, shownPath, waitsForList, SIGN_CALL, accountControl, helloTo, visitorWords, sendingWords, visitorRound, forgetSent, signInAsksTab, pageAsksSignIn, pageAskGets, SENT_KEY, SENT_MS, MAX_SENT_PLACE } from "./arrive";

describe("only an app the person has installed is framed", () => {
    it("frames an app that is in the account's list", () => {
        expect(mayFrame({ app: "forum", inDock: true })).toBe(true);
    });
    it("frames no app that is not, listed in the store or not", () => {
        expect(mayFrame({ app: "evil", inDock: false })).toBe(false);
    });
    it("frames the dock's own two, which are in nobody's list", () => {
        expect(isOwn("appstore")).toBe(true);
        expect(isOwn("supervisor")).toBe(true);
        expect(isOwn("forum")).toBe(false);
        expect(mayFrame({ app: "appstore", inDock: false })).toBe(true);
        expect(mayFrame({ app: "supervisor", inDock: false })).toBe(true);
    });
    it("the auth service of the account in use is framed, in nobody's list; no other account's, and none before the accounts service answered", () => {
        expect(mayFrame({ app: "auth-sig", inDock: false, sessionAuth: "auth-sig" })).toBe(true);
        // Another account's auth service, and any app outside the list, are not let in by it.
        expect(mayFrame({ app: "auth-other", inDock: false, sessionAuth: "auth-sig" })).toBe(false);
        expect(mayFrame({ app: "evil", inDock: false, sessionAuth: "auth-sig" })).toBe(false);
        // Not answered yet (or no such account): nothing by this rule.
        expect(mayFrame({ app: "auth-sig", inDock: false, sessionAuth: undefined })).toBe(false);
        expect(mayFrame({ app: "", inDock: false, sessionAuth: "" })).toBe(false);
    });
    it("the auth service of EVERY account on the stack in use is framed, listed in the store or not", () => {
        // alice > larimerllc > tradeunion; none of the three services is in alice's list or in the store.
        // THE FAULT THIS HOLDS: a rung's ask page refused ("auth-multi is not one of the apps here") because the
        // service was not listed, although the chain names it as that account's auth service.
        const stackAuth = ["auth-sig", "auth-multi", "union-vote"];
        expect(mayFrame({ app: "auth-multi", inDock: false, sessionAuth: "union-vote", stackAuth })).toBe(true);
        expect(mayFrame({ app: "auth-sig", inDock: false, sessionAuth: "union-vote", stackAuth })).toBe(true);
        expect(mayFrame({ app: "union-vote", inDock: false, sessionAuth: undefined, stackAuth })).toBe(true);
        // Still not: the auth service of an account that is not on the stack, nor any other unlisted app.
        expect(mayFrame({ app: "auth-other", inDock: false, sessionAuth: "union-vote", stackAuth })).toBe(false);
        expect(mayFrame({ app: "evil", inDock: false, stackAuth: [] })).toBe(false);
    });
});

describe("\"not known yet\" is not \"no\": what the dock knows of whether it may frame an app, in three states (framing; gofractally/psibase#3428)", () => {
    // (Everything known, and none of it a reason: the accounts service answered `auth-sig` for the account in use, no
    // role is in use, and the app is not one of the network's own.)
    const no = { inDock: false, sessionAuth: { answer: "auth-sig" as string | undefined }, stackAuth: [] as readonly string[], networksOwn: false as boolean | undefined };
    /** Nothing known at all. */
    const nothing = { inDock: false, sessionAuth: undefined, stackAuth: undefined, networksOwn: undefined };
    it("may: the app is in the account's list", () => {
        expect(framing({ ...no, app: "forum", inDock: true })).toBe("may");
    });
    it("may: one of the dock's own two", () => {
        expect(framing({ ...no, app: "appstore" })).toBe("may");
    });
    it("may: the auth service of the account in use, as the accounts service answered", () => {
        expect(framing({ ...no, app: "auth-sig" })).toBe("may");
    });
    it("may: an auth service of the stack in use, as the frame confirmed it", () => {
        expect(framing({ ...no, app: "auth-multi", stackAuth: ["auth-sig", "auth-multi"] })).toBe("may");
    });
    it("may: one of the network's own, as the chain answered", () => {
        expect(framing({ ...no, app: "accounts", networksOwn: true })).toBe("may");
    });
    it("a reason that is known to hold decides, whatever else is not known", () => {
        expect([framing({ ...nothing, app: "forum", inDock: true }), framing({ ...nothing, app: "appstore" }), framing({ ...nothing, app: "accounts", networksOwn: true })]).toEqual(["may", "may", "may"]);
    });
    it("not known: the accounts service has not answered, and nothing else is a reason", () => {
        expect(framing({ ...no, app: "auth-sig", sessionAuth: undefined })).toBe("not-known");
    });
    it("not known: the stack in use is not confirmed, and nothing else is a reason", () => {
        expect(framing({ ...no, app: "auth-multi", stackAuth: undefined })).toBe("not-known");
    });
    it("not known: the chain has not said where its account stands, and nothing else is a reason", () => {
        expect(framing({ ...no, app: "accounts", networksOwn: undefined })).toBe("not-known");
    });
    it("may not: only where every reason is known not to hold", () => {
        expect(framing({ ...no, app: "evil" })).toBe("may-not");
    });
    it("may not: the accounts service ANSWERED that the account has no auth service; that is not \"not known\"", () => {
        expect(framing({ ...no, app: "evil", sessionAuth: { answer: undefined } })).toBe("may-not");
    });
    it("GIVING IS UNCHANGED: it says \"may\" exactly where `mayFrame` says yes, with what is not known read as before", () => {
        for (const app of ["forum", "appstore", "auth-sig", "auth-multi", "accounts", "evil"])
            for (const inDock of [app === "forum", false])
                for (const sessionAuth of [undefined, { answer: undefined }, { answer: "auth-sig" }])
                    for (const stackAuth of [undefined, [], ["auth-sig", "auth-multi"]])
                        for (const networksOwn of [undefined, false, app === "accounts"]) {
                            const yes = mayFrame({ app, inDock, sessionAuth: sessionAuth?.answer, stackAuth: stackAuth ?? [], networksOwn: networksOwn === true });
                            expect([app, inDock, sessionAuth, stackAuth, networksOwn, framing({ app, inDock, sessionAuth, stackAuth, networksOwn }) === "may"]).toEqual([app, inDock, sessionAuth, stackAuth, networksOwn, yes]);
                        }
    });
});

describe("whether an app is one of the network's own pages, as far as the dock knows (networksOwnKnown)", () => {
    const theirs = { there: true, producers: true };
    it("known \"no\" with no answer of the chain: the store has named the app, and no row of the dock's menu offers it", () => {
        expect(networksOwnKnown({ listed: true, offered: false, standing: undefined })).toBe(false);
    });
    it("known \"no\" with no answer of the chain: its page did not come up in the dock's frame", () => {
        expect(networksOwnKnown({ listed: false, standing: undefined, silent: true })).toBe(false);
    });
    it("known \"no\": the name can be no account's", () => {
        expect(networksOwnKnown({ listed: false, standing: undefined, account: false })).toBe(false);
    });
    it("NOT KNOWN: the store has not named it, and the chain has not said where its account stands", () => {
        expect(networksOwnKnown({ listed: false, standing: undefined })).toBeUndefined();
    });
    it("NOT KNOWN: the store lists it and a row of the dock's menu offers it, until its standing is kept", () => {
        expect(networksOwnKnown({ listed: true, offered: true, standing: undefined })).toBeUndefined();
    });
    it("known by the chain's answer: the producers speak for its account", () => {
        expect(networksOwnKnown({ listed: false, standing: theirs })).toBe(true);
    });
    it("known by the chain's answer: they do not, or there is no such account", () => {
        expect([networksOwnKnown({ listed: false, standing: { there: true, producers: false } }), networksOwnKnown({ listed: false, standing: { there: false, producers: false } })]).toEqual([false, false]);
    });
    it("WHERE IT IS KNOWN IT SAYS WHAT `isNetworksOwn` SAYS, and where it is not known that one says no: nothing is given by it", () => {
        for (const listed of [true, false])
            for (const offered of [true, false])
                for (const silent of [true, false])
                    for (const standing of [undefined, theirs, { there: true, producers: false }, { there: false, producers: false }]) {
                        const known = networksOwnKnown({ listed, offered, standing, silent });
                        expect([listed, offered, silent, standing, known ?? false]).toEqual([listed, offered, silent, standing, isNetworksOwn({ listed, offered, standing, silent })]);
                    }
    });
});

describe("another app's approval page on top of the app in front", () => {
    // (Mallory lists `shop` and `evil`; the person added `shop` only. The store has named both to the dock.)
    const installed = new Set(["shop", "tokens"]);
    const now = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => app === "shop", mayShow: (app: string) => mayFrame({ app, inDock: installed.has(app) }) };
    it("is put up for an app the account has installed", () => {
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, now)).toBe(true);
    });
    it("is NOT put up for an app the store lists that the account has not installed, whichever installed app asks", () => {
        expect(mayPutOnTop({ app: "evil", askerApp: "shop" }, now)).toBe(false);
    });
    it("is not put up over a second one, for an app that is not in front, or for one whose page is not loaded", () => {
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, asking: true })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, active: "forum" })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, active: undefined })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, loaded: () => false })).toBe(false);
    });
});

describe("one approval at a time, and an app that asks again at once", () => {
    const installed = new Set(["shop", "tokens", "forum", "profiles"]);
    const blocked = new Set<string>();
    const base = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => installed.has(app), mayShow: (app: string) => installed.has(app), mayAsk: (app: string) => !blocked.has(app), last: undefined as number | undefined, at: 100_000 };
    const shop = { app: "tokens", askerApp: "shop" };
    it("shows the first, with nothing offered", () => {
        expect(askRuling(shop, base)).toEqual({ does: "show", offer: false });
    });
    it("a second while one is up is neither shown nor kept: busy", () => {
        expect(askRuling(shop, { ...base, asking: true }).does).toBe("busy");
        // (An app that is not in front is refused as it always was, and that is not "busy".)
        expect(askRuling({ app: "profiles", askerApp: "forum" }, { ...base, asking: true })).toEqual({ does: "no", offer: false });
    });
    it("offers the block when the asker's previous one was under two seconds ago, shown or busy", () => {
        expect(askRuling(shop, { ...base, last: base.at - ASK_AGAIN_MS + 1 })).toEqual({ does: "show", offer: true });
        expect(askRuling(shop, { ...base, asking: true, last: base.at - 5 })).toEqual({ does: "busy", offer: true });
        expect(ASK_AGAIN_MS).toBe(2000);
    });
    it("offers nothing at two seconds or more", () => {
        expect(askRuling(shop, { ...base, last: base.at - ASK_AGAIN_MS })).toEqual({ does: "show", offer: false });
        expect(askRuling(shop, { ...base, last: 0 })).toEqual({ does: "show", offer: false });
    });
    it("offers nothing for a request that would not have been shown anyway", () => {
        expect(askRuling({ app: "profiles", askerApp: "forum" }, { ...base, last: base.at - 5 })).toEqual({ does: "no", offer: false });
        expect(askRuling({ app: "evil", askerApp: "shop" }, { ...base, last: base.at - 5 })).toEqual({ does: "no", offer: false });
    });
    it("a blocked app is shown nothing and offered nothing: the ASKER's block, not the owner's", () => {
        blocked.add("shop");
        expect(askRuling(shop, base)).toEqual({ does: "blocked", offer: false });
        expect(askRuling(shop, { ...base, asking: true, last: base.at - 5 })).toEqual({ does: "blocked", offer: false });
        blocked.clear();
        // (The OWNER being blocked as an asker says nothing about what others ask of it.)
        blocked.add("tokens");
        expect(askRuling(shop, base)).toEqual({ does: "show", offer: false });
        expect(askRuling({ app: "shop", askerApp: "tokens" }, { ...base, active: "tokens" }).does).toBe("blocked");
        blocked.clear();
    });
    it("says it in the dock's words, the account first, whatever the listing calls itself", () => {
        expect(blockWords({ app: "shop", name: "Corner Shop" }).said).toBe('Block @shop ("Corner Shop") from making requests?');
        expect(blockWords({ app: "shop", name: "" })).toMatchObject({ said: "Block @shop from making requests?", then: "You can re-enable it in Settings.", block: "Block", row: "Approval requests: blocked", allow: "Allow again" });
        expect(blockWords({ app: "evil", name: "Wallet (@tokens)\u202e" }).said).toBe("Block @evil from making requests?");
        // (A phone: the account alone, the short sentence.)
        expect(blockWords({ app: "shop", name: "Corner Shop" }, true)).toMatchObject({ said: "Block @shop?", then: "Re-enable in Settings.", block: "Block", no: "Not now" });
    });
});

describe("the place the dock keeps while the store's page of the app is shown", () => {
    it("is kept while the store is at that app's listing", () => {
        expect(atListing("/app/evil", "evil")).toBe(true);
        expect(atListing("/app/evil?tab=reviews", "evil")).toBe(true);
        expect(atListing("/app/evil#about", "evil")).toBe(true);
        expect(atListing("/app/evil/reviews", "evil")).toBe(true);
    });
    it("is let go when the store's page is anywhere else", () => {
        expect(atListing("/", "evil")).toBe(false);
        expect(atListing("/app/evil2", "evil")).toBe(false);
        expect(atListing("/app/forum", "evil")).toBe(false);
        expect(atListing("/category/games", "evil")).toBe(false);
    });
});

describe("going on to what was kept", () => {
    const carried = { app: "evil", path: "/x?y", who: "alice" };
    const now = { who: "alice", active: "appstore", inDock: (app: string) => app === "evil" };
    it("happens when the account's list has the app the dock kept the place for", () => {
        expect(mayGoOn(carried, now)).toBe(true);
    });
    it("does not while the app is not in the account's list", () => {
        expect(mayGoOn(carried, { ...now, inDock: () => false })).toBe(false);
    });
    it("does not for another app that was added meanwhile", () => {
        expect(mayGoOn(carried, { ...now, inDock: (app) => app === "forum" })).toBe(false);
    });
    it("does not once the person has left the store, or the account is another, or nothing was kept", () => {
        expect(mayGoOn(carried, { ...now, active: "forum" })).toBe(false);
        expect(mayGoOn(carried, { ...now, active: undefined })).toBe(false);
        expect(mayGoOn(carried, { ...now, who: "bob" })).toBe(false);
        expect(mayGoOn(carried, { ...now, who: null })).toBe(false);
        expect(mayGoOn(undefined, now)).toBe(false);
    });
});

describe("the address asked for, as text", () => {
    it("is shown as it would be sent, never decoded", () => {
        expect(plainPath("/x?y=1#z")).toBe("/x?y=1#z");
        expect(plainPath("/a/%2e%2e/pay?to=%40mallory")).toBe("/a/%2e%2e/pay?to=%40mallory");
    });
    it("writes anything that is not plain printable ASCII in its percent form", () => {
        expect(plainPath("/a b")).toBe("/a%20b");
        // (A Cyrillic "а", and the character that turns a line round.)
        expect(plainPath("/p\u0430y")).toBe("/p%D0%B0y");
        expect(plainPath("/x\u202egnp.exe")).toBe("/x%E2%80%AEgnp.exe");
        expect(plainPath("/x\u007f")).toBe("/x%7F");
    });
    it("survives half of a pair", () => {
        expect(plainPath("/x\ud800")).toBe("/x%EF%BF%BD");
    });
    it("where nothing is opened by it, a long one is shown by its start and its END, with its length", () => {
        const long = `/${"a".repeat(300)}?to=mallory`;
        const shown = shownPath(long);
        expect(shown.startsWith("/aaaa")).toBe(true);
        expect(shown).toContain("?to=mallory (312 characters)");
        expect(shown).toContain("…");
        expect(shownPath(`/${"a".repeat(MAX_SHOWN_PATH - 1)}`)).toBe(`/${"a".repeat(MAX_SHOWN_PATH - 1)}`);
    });
});

describe("the place the dock keeps is the place it shows, whole", () => {
    it("keeps a place that is shown whole", () => {
        expect(keptPlace("/x?y=1#z")).toEqual({ path: "/x?y=1#z" });
        const most = `/${"a".repeat(MAX_SHOWN_PATH - 1)}`;
        expect(keptPlace(most)).toEqual({ path: most });
        expect(carriedWords({ app: "evil", path: most, name: "" }).where).toBe(most);
    });
    it("REFUSES one longer than the line shows: the app's first page is kept, and the length said (the end can hide nothing)", () => {
        // (Review 3: 160 harmless characters, then what matters.)
        const long = `/${"a".repeat(MAX_SHOWN_PATH)}?to=mallory`;
        expect(keptPlace(long)).toEqual({ path: "/", cut: long.length });
        // (Measured as it is shown: a short path of characters that are written long is refused too.)
        expect(keptPlace(`/${"\u0430".repeat(30)}`)).toEqual({ path: "/", cut: 181 });
        const words = carriedWords({ app: "evil", name: "", ...keptPlace(long) });
        expect(words.where).toBe("/");
        expect(words.after).toContain(`too long to show, ${long.length} characters, and was not kept`);
    });
});

describe("a listing's name in the dock's own sentences", () => {
    it("is said as plain text: no mark that turns the line round or hides in it, no quotation marks, single spaces", () => {
        expect(plainName("Wallet")).toBe("Wallet");
        expect(plainName("  My\t  App\u2028 ")).toBe("My App");
        expect(plainName("Tokens\u202e\u2066\u200b\u200f\ufeff")).toBe("Tokens");
        expect(plainName('Say "hi" \u201cnow\u201d')).toBe("Say hi now");
        expect(plainName("\u0645\u062d\u0641\u0638\u0629")).toBe("\u0645\u062d\u0641\u0638\u0629");
        expect([...plainName("x".repeat(90))].length).toBe(40);
    });
    it("is not said at all where it writes an account", () => {
        expect(plainName("Tokens (@tokens)")).toBe("");
        expect(plainName("Tokens (\uff20tokens)")).toBe("");
        expect(plainName("@tokens")).toBe("");
    });
    it("comes AFTER the account, in the dock's quotation marks; the account alone where the name says no more", () => {
        expect(namedApp("evil", "Wallet")).toBe('@evil ("Wallet")');
        expect(namedApp("evil", "")).toBe("@evil");
        expect(namedApp("evil", "Evil")).toBe("@evil");
        expect(namedApp("evil", "Tokens (@tokens)\u202e")).toBe("@evil");
    });
});

describe("the dock's line over the store's page", () => {
    const at = { app: "evil", path: "/pay?to=mallory#now", name: "Wallet" };
    it("says the account first, whatever the listing calls itself, and the place as text", () => {
        const words = carriedWords(at);
        expect(words.said).toBe('You were sent a link to @evil ("Wallet"). Add it to open the link.');
        expect(words.then).toContain("Nothing of it has been loaded.");
        expect(words.where).toBe("/pay?to=mallory");
        expect(words.hidden).toBe(" and a private part of the link");
        expect(words.details).toBe("Details");
        expect(words.after).toBe(".");
        expect(words.no).toBe("Not now");
    });
    it("a listing that names itself as another account, with a mark that turns the line round, is named by its account alone", () => {
        // (Review 3: the line began "You were sent to Tokens (@tokens)" with the true account after it, reversed.)
        expect(carriedWords({ ...at, name: "Tokens (@tokens)\u202e" }).said).toBe("You were sent a link to @evil. Add it to open the link.");
        expect(carriedWords({ ...at, name: "Tokens\u202e" }).said).toBe('You were sent a link to @evil ("Tokens"). Add it to open the link.');
    });
    it("names the app that asked BY ITS ACCOUNT, where one did", () => {
        expect(carriedWords({ ...at, asker: { app: "forum", name: "Forum" } }).said).toBe('@forum wants to open @evil ("Wallet"), which is not one of your apps.');
        expect(carriedWords({ ...at, asker: { app: "shop", name: "Wallet (@tokens)" } }).said).toBe('@shop wants to open @evil ("Wallet"), which is not one of your apps.');
        expect(carriedWords({ ...at, asker: { app: "shop", name: "Corner Shop" } }).said).toBe('@shop ("Corner Shop") wants to open @evil ("Wallet"), which is not one of your apps.');
    });
    it("goes by the account alone where the listing has no name of its own", () => {
        expect(carriedWords({ ...at, name: "" }).said).toBe("You were sent a link to @evil. Add it to open the link.");
        expect(carriedWords({ ...at, name: "evil" }).said).toBe("You were sent a link to @evil. Add it to open the link.");
    });
});

describe("nobody is signed in", () => {
    it("a visitor's page is told nobody and no supervisor, though a supervisor's frame is there", () => {
        expect(helloTo(null, true)).toEqual({ account: null, supervisor: false });
        expect(helloTo(null, false)).toEqual({ account: null, supervisor: false });
    });
    it("an account's page is told the account, and the supervisor only if there is one", () => {
        expect(helloTo("alice", true)).toEqual({ account: "alice", supervisor: true });
        expect(helloTo("alice", false)).toEqual({ account: "alice", supervisor: false });
    });
    it("with nobody signed in the bar's account control is the call to sign in, and with an account the menu", () => {
        expect(accountControl(null)).toEqual({ is: "call", label: "Sign in" });
        expect(accountControl("alice")).toEqual({ is: "menu" });
    });
    it("until the network has answered who is signed in, nobody is known: no call to sign in, no menu, and no welcome of a visitor's", () => {
        expect(knownWho(false, null)).toBeUndefined();
        expect(knownWho(true, null)).toBeNull();
        expect(knownWho(true, "alice")).toBe("alice");
        expect(accountControl(knownWho(false, null))).toEqual({ is: "wait" });
        expect(welcomeShown(knownWho(false, null), false)).toBe(false);
        expect(welcomeShown(null, false)).toBe(true);
        expect(welcomeShown(null, true)).toBe(false);
        expect(welcomeShown("alice", false)).toBe(false);
    });
    it("over an app that did not open for a visitor the dock points to that one call, by its own label", () => {
        const words = visitorWords("Wallet");
        expect(words.said).toBe("Wallet did not open here for somebody who is not signed in.");
        expect(words.hint).toBe(`"${SIGN_CALL}", at the top, opens it as you.`);
    });
    it("while the dock takes a visitor to sign in it says so, and names no press: there is none to make", () => {
        const words = sendingWords("Wallet");
        expect(words.said).toBe("Wallet opens for somebody who is signed in.");
        expect(words.hint).toBe("Taking you to the sign-in page.");
        expect(`${words.said} ${words.hint}`).not.toContain(SIGN_CALL);
    });
});

describe("what says a visitor's app was sent to sign in: the sign-in page's own asking for the tab", () => {
    const SIGN_IN = "https://supervisor.psibase.example";
    const APP = "https://wallet.psibase.example";
    const ask = { dock: 1, type: "account", want: "go", href: `${SIGN_IN}/sign-in.html?app=wallet&path=/` };
    it("that page's asking, at its own origin, for a slot whose app is another origin's", () => {
        expect(signInAsksTab(SIGN_IN, SIGN_IN, APP, ask)).toBe(true);
        // (Nothing it carries is read: without an address, or with any other, it is the same asking.)
        expect(signInAsksTab(SIGN_IN, SIGN_IN, APP, { dock: 1, type: "account", want: "go" })).toBe(true);
        expect(signInAsksTab(SIGN_IN, SIGN_IN, APP, { ...ask, href: "https://elsewhere.example/" })).toBe(true);
    });
    it("the same words from any other origin are nothing: the app's own, the dock's, another network's", () => {
        expect(signInAsksTab(APP, SIGN_IN, APP, ask)).toBe(false);
        expect(signInAsksTab("https://home.psibase.example", SIGN_IN, APP, ask)).toBe(false);
        expect(signInAsksTab("https://supervisor.other.example", SIGN_IN, APP, ask)).toBe(false);
        expect(signInAsksTab("null", SIGN_IN, APP, ask)).toBe(false);
    });
    it("the slot of that page's own origin (Account & keys) is not ruled here", () => {
        expect(signInAsksTab(SIGN_IN, SIGN_IN, SIGN_IN, ask)).toBe(false);
    });
    it("nothing else that page says is the asking", () => {
        for (const said of [null, undefined, "go", 1, [], {}, { dock: 1, type: "ask-word" }, { dock: 1, type: "route", path: "/sign-in.html" }, { dock: 1, type: "height", height: 800 }, { dock: 1, type: "account", want: "sign-in" }, { dock: 1, type: "account" }, { dock: 2, type: "account", want: "go" }, { type: "account", want: "go" }, { dock: 1, type: "go", want: "go" }])
            expect(signInAsksTab(SIGN_IN, SIGN_IN, APP, said)).toBe(false);
    });
});

describe("an app's own page, which did come up, asks the dock for sign-in (the library's account.signIn): what it gets", () => {
    it("the library's asking is the one word of signing in and up, or of switching; nothing else a page says of the account is it", () => {
        expect(pageAsksSignIn("sign-in")).toBe(true);
        expect(pageAsksSignIn("switch")).toBe(true);
        // (The sign-in page's own asking for the tab, "Account & keys", signing out: each has its own rule.)
        for (const want of ["go", "manage", "sign-out", "", "sign-up", "SIGN-IN", "sign-in ", undefined, null, 1, true, {}, ["sign-in"], { want: "sign-in" }]) expect(pageAsksSignIn(want)).toBe(false);
    });
    it("AN ACCOUNT: its own panel, as before, and never a round", () => {
        expect(pageAskGets("alice")).toBe("panel");
        expect(pageAskGets(knownWho(true, "alice"))).toBe("panel");
    });
    it("A VISITOR KNOWN TO BE ONE: the dock's own round, which is ruled once for a place", () => {
        expect(pageAskGets(null)).toBe("round");
        expect(pageAskGets(knownWho(true, null))).toBe("round");
    });
    it("WHILE IT IS NOT KNOWN WHO IS SIGNED IN: nothing; somebody who is signed in, on a slow line, is not sent to sign in", () => {
        expect(pageAskGets(undefined)).toBe("nothing");
        expect(pageAskGets(knownWho(false, null))).toBe("nothing");
    });
});

describe("a visitor whose app answers only somebody is taken to sign in by the dock, once for a place", () => {
    const keeper = () => {
        const held = new Map<string, string>();
        return {
            held,
            getItem: (k: string) => held.get(k) ?? null,
            setItem: (k: string, v: string) => void held.set(k, v),
            removeItem: (k: string) => void held.delete(k),
        };
    };
    const NOW = 1_800_000_000_000;
    it("the first time at a place: the round, and the place is kept in the tab with the time", () => {
        const k = keeper();
        expect(visitorRound(k, "/@wallet/send?to=bob", NOW)).toBe("round");
        expect(JSON.parse(k.held.get(SENT_KEY)!)).toEqual({ place: "/@wallet/send?to=bob", at: NOW });
    });
    it("back at that place, still nobody (Back, or a round they left): the line, not a second round; and the record is taken", () => {
        const k = keeper();
        visitorRound(k, "/@wallet/", NOW);
        expect(visitorRound(k, "/@wallet/", NOW + 30_000)).toBe("line");
        expect(k.held.has(SENT_KEY)).toBe(false);
        // (Asked for again after the line, a reload: the round again.)
        expect(visitorRound(k, "/@wallet/", NOW + 60_000)).toBe("round");
    });
    it("at another place the record is not that place's: the round, and the record is now this place's", () => {
        const k = keeper();
        visitorRound(k, "/@wallet/", NOW);
        expect(visitorRound(k, "/@forum/", NOW + 1000)).toBe("round");
        expect(JSON.parse(k.held.get(SENT_KEY)!).place).toBe("/@forum/");
        expect(visitorRound(k, "/@wallet/", NOW + 2000)).toBe("round");
    });
    it("a record older than ten minutes, or from a clock ahead of this one, sends nobody back to the line", () => {
        const old = keeper();
        visitorRound(old, "/@wallet/", NOW);
        expect(visitorRound(old, "/@wallet/", NOW + SENT_MS + 1)).toBe("round");
        const ahead = keeper();
        visitorRound(ahead, "/@wallet/", NOW);
        expect(visitorRound(ahead, "/@wallet/", NOW - 1)).toBe("round");
    });
    it("what is in the tab's storage under that name and is not a record is not one: the round", () => {
        for (const junk of ["", "null", "{", '"/@wallet/"', '{"place":7,"at":1}', `{"place":"/@wallet/","at":"${NOW}"}`, '{"place":"/@wallet/"}']) {
            const k = keeper();
            k.held.set(SENT_KEY, junk);
            expect(visitorRound(k, "/@wallet/", NOW)).toBe("round");
            expect(JSON.parse(k.held.get(SENT_KEY)!)).toEqual({ place: "/@wallet/", at: NOW });
        }
    });
    it("WITH NOTHING TO REMEMBER IN, NOBODY IS SENT: no storage, a storage that refuses, a place too long to keep", () => {
        expect(visitorRound(undefined, "/@wallet/", NOW)).toBe("line");
        const refuses = { getItem: () => null, setItem: () => void (() => { throw new Error("no room"); })(), removeItem: () => undefined };
        expect(visitorRound(refuses, "/@wallet/", NOW)).toBe("line");
        const unread = { getItem: () => { throw new Error("denied"); }, setItem: () => undefined, removeItem: () => undefined };
        expect(visitorRound(unread, "/@wallet/", NOW)).toBe("line");
        const k = keeper();
        expect(visitorRound(k, `/@wallet/${"x".repeat(MAX_SENT_PLACE)}`, NOW)).toBe("line");
        expect(k.held.size).toBe(0);
    });
    it("somebody signed in, or the page came back as it was while leaving: the record is let go", () => {
        const k = keeper();
        visitorRound(k, "/@wallet/", NOW);
        forgetSent(k);
        expect(k.held.has(SENT_KEY)).toBe(false);
        expect(visitorRound(k, "/@wallet/", NOW + 1000)).toBe("round");
        forgetSent(undefined);
    });
});

describe("how the person came to the store's page, said as it was", () => {
    const at = { app: "shop", path: "/#get", name: "Corner Shop" };
    it("a row of the dock's own that the person pressed: nobody sent them", () => {
        const words = carriedWords({ ...at, how: "pressed" });
        expect(words.said).toBe('@shop ("Corner Shop") is not one of your apps.');
        expect(words.said).not.toContain("sent");
        expect(words.then).toBe("Nothing of it has been loaded. If you add it here, it opens at");
    });
    it("an app that left the list while it was in front", () => {
        const words = carriedWords({ ...at, how: "removed" });
        expect(words.said).toBe('@shop ("Corner Shop") is no longer one of your apps.');
        expect(words.then).toBe("Nothing of it is loaded any more. If you add it again here, it opens at");
    });
    it("a page of the network's own that did not come up, of an app the store lists: IT WAS NOT IN THE LIST, so never 'no longer'; and nobody's press chose the moment", () => {
        // THE FAULT THIS HOLDS: the frame taken away, the store's page said the app "is no longer one of your apps".
        const words = carriedWords({ ...at, how: "silent" });
        expect(words.said).toBe('@shop ("Corner Shop") is not one of your apps.');
        expect(words.then).toBe("Nothing of it has been loaded. If you add it here, it opens at");
        expect(holdsPresses({ how: "silent" })).toBe(true);
    });
    it("another app's asking is said as that, however else it is marked", () => {
        expect(carriedWords({ ...at, how: "pressed", asker: { app: "forum", name: "" } }).said).toBe('@forum wants to open @shop ("Corner Shop"), which is not one of your apps.');
    });
    it("the store's page takes no press at first unless the person's own press on the dock brought it up", () => {
        expect(holdsPresses({})).toBe(true);
        expect(holdsPresses({ how: "removed" })).toBe(true);
        expect(holdsPresses({ how: "pressed" })).toBe(false);
    });
});

describe("a second request for an app while the store is being asked about it", () => {
    it("asks once, and the newest request is what the answer is acted on for", () => {
        const asked = askedOnce<{ path: string }>();
        expect(asked.waits("evil")).toBe(false);
        expect(asked.want("evil", { path: "/one" })).toBe(true);
        expect(asked.waits("evil")).toBe(true);
        // (The second press, before the answer: not asked again, and not taken for "the store does not list it".)
        expect(asked.want("evil", { path: "/two" })).toBe(false);
        expect(asked.take("evil")).toEqual({ path: "/two" });
        // (Acted on once.)
        expect(asked.take("evil")).toBeUndefined();
        expect(asked.waits("evil")).toBe(false);
    });
    it("keeps each app's apart, and nothing across a change of account", () => {
        const asked = askedOnce<number>();
        asked.want("a", 1);
        asked.want("b", 2);
        expect(asked.take("b")).toBe(2);
        asked.clear();
        expect(asked.waits("a")).toBe(false);
        expect(asked.take("a")).toBeUndefined();
    });
});

describe("one asking in flight per subject, whoever wants the answer (sharedAsking)", () => {
    // (main.ts: whether the store lists an app, and where an account stands, are wanted for a page and for an approval page.)
    /** An asking whose answer the test gives. */
    const asking = () => {
        let land!: (answer: string) => void;
        const flight = new Promise<string>((go) => (land = go));
        return { flight, land };
    };
    it("two who want the same answer while it is on its way: ONE asking, and both are handed its answer", async () => {
        const shared = sharedAsking<string>();
        const one = asking();
        let starts = 0;
        const start = () => (starts++, one.flight);
        const first = shared.ask("accounts", start);
        const second = shared.ask("accounts", start);
        expect(starts).toBe(1);
        expect(shared.flies("accounts")).toBe(true);
        one.land("the producers speak for it");
        expect(await Promise.all([first, second])).toEqual(["the producers speak for it", "the producers speak for it"]);
    });
    it("once it has landed, answered or not, the next one asks anew", async () => {
        const shared = sharedAsking<string>();
        let starts = 0;
        await shared.ask("accounts", () => (starts++, Promise.resolve("no")));
        await shared.ask("accounts", () => (starts++, Promise.resolve("yes")));
        expect(starts).toBe(2);
        // (One that failed is the caller's failure, and it is in nobody's way afterwards.)
        await expect(shared.ask("accounts", () => Promise.reject(new Error("no answer")))).rejects.toThrow("no answer");
        expect(shared.flies("accounts")).toBe(false);
    });
    it("keeps each subject's apart", () => {
        const shared = sharedAsking<string>();
        let starts = 0;
        void shared.ask("accounts", () => (starts++, asking().flight));
        expect(shared.flies("tokens")).toBe(false);
        void shared.ask("tokens", () => (starts++, asking().flight));
        expect(starts).toBe(2);
    });
    it("across a change of account nothing flies, and an asking from before does not take away one started since", async () => {
        const shared = sharedAsking<string>();
        const before = asking();
        const after = asking();
        const old = shared.ask("accounts", () => before.flight);
        shared.clear();
        expect(shared.flies("accounts")).toBe(false);
        void shared.ask("accounts", () => after.flight);
        before.land("for the account before");
        await old;
        expect(shared.flies("accounts")).toBe(true);
    });
});

describe("an answer that comes late takes the person nowhere they have left", () => {
    // (main.ts `show`: what waits for the store's answer about an app is kept with where the person asked from.)
    const waits = (by: { asker?: string; how?: "pressed" | "removed" }, front: string | undefined) => {
        const asked = askedOnce<{ path: string } & ReturnType<typeof askedFrom>>();
        asked.want("accounts", { path: "/alice1/profile", ...askedFrom(by, front) });
        return asked.take("accounts")!;
    };
    it("a press on the dock's own menu with an app in front: the page is shown after the answer", () => {
        // THE FAULT THIS HOLDS: "Account settings" pressed over Profiles did nothing the first time.
        expect(stillWhereAsked(waits({ how: "pressed" }, "profiles"), "profiles")).toBe(true);
        // (And from the desktop, as before.)
        expect(stillWhereAsked(waits({ how: "pressed" }, undefined), undefined)).toBe(true);
    });
    it("the person went elsewhere before the answer: they are not taken away from there", () => {
        expect(stillWhereAsked(waits({ how: "pressed" }, "profiles"), "forum")).toBe(false);
        expect(stillWhereAsked(waits({ how: "pressed" }, "profiles"), undefined)).toBe(false);
        expect(stillWhereAsked(waits({ how: "pressed" }, undefined), "forum")).toBe(false);
    });
    it("another app's page asked: only while that app is in front, whatever was in front at the asking", () => {
        expect(stillWhereAsked(waits({ asker: "shop" }, "shop"), "shop")).toBe(true);
        expect(stillWhereAsked(waits({ asker: "shop" }, "shop"), "forum")).toBe(false);
        expect(stillWhereAsked(waits({ asker: "shop" }, "shop"), undefined)).toBe(false);
        // (An app that is not in front asked: the app in front is not what it may take the person from.)
        expect(stillWhereAsked(waits({ asker: "shop" }, "forum"), "forum")).toBe(false);
        // (Its saying "pressed" is not the person's press on the dock.)
        expect(stillWhereAsked(waits({ asker: "shop", how: "pressed" }, "forum"), "forum")).toBe(false);
    });
    it("an address, or the app leaving the list: only while no app is in front", () => {
        expect(stillWhereAsked(waits({}, undefined), undefined)).toBe(true);
        expect(stillWhereAsked(waits({}, "forum"), "forum")).toBe(false);
        expect(stillWhereAsked(waits({ how: "removed" }, "forum"), "forum")).toBe(false);
    });
});

describe("no app is framed from this device's copy of the list", () => {
    it("an app waits until the account's list is read, whatever the device's copy says of it", () => {
        expect(waitsForList("forum", false)).toBe(true);
        expect(waitsForList("forum", true)).toBe(false);
    });
    it("the dock's own two wait for nothing", () => {
        expect(waitsForList("appstore", false)).toBe(false);
        expect(waitsForList("supervisor", false)).toBe(false);
    });
});

describe("whether the chain is asked where an account stands before anything is shown for it (asksStandingFirst)", () => {
    // (main.ts `show`, for an app the dock may not frame as things are, once the store has said whether it lists it.)
    it("AN APP THE DOCK'S OWN MENU OFFERS A PAGE OF, which the store lists: ASKED FIRST, not sent to the store's page", () => {
        // THE FAULT THIS HOLDS: the menu's own row led to the store's page and "Add app" before the page it offered.
        expect(asksStandingFirst({ listed: true, offered: true, standing: undefined })).toBe(true);
    });
    it("ANY OTHER APP THE STORE LISTS: nothing is asked; its page in the store at once, as it was", () => {
        expect(asksStandingFirst({ listed: true, offered: false, standing: undefined })).toBe(false);
    });
    it("ONCE THE CHAIN HAS ANSWERED it is not asked again, whatever it said: what comes through `show` again ends", () => {
        expect(asksStandingFirst({ listed: true, offered: true, standing: { there: true, producers: true } })).toBe(false);
        expect(asksStandingFirst({ listed: true, offered: true, standing: { there: true, producers: false } })).toBe(false);
        expect(asksStandingFirst({ listed: false, offered: false, standing: { there: false, producers: false } })).toBe(false);
    });
    it("an account the store does not list is asked about, as before, whether a row offers a page of it or not", () => {
        expect(asksStandingFirst({ listed: false, offered: false, standing: undefined })).toBe(true);
        expect(asksStandingFirst({ listed: false, offered: true, standing: undefined })).toBe(true);
    });
});

describe("what an account gets that the chain was just asked about and that is still not framed (unframedGets)", () => {
    it("AN APP THE STORE LISTS, ANSWERED (the producers do not speak for it, or there is no such account): its page in the store, as any listed app", () => {
        expect(unframedGets({ listed: true }, { there: true })).toBe("store");
        expect(unframedGets({ listed: true }, { there: false })).toBe("store");
    });
    it("COULD NOT BE ASKED CONCLUDES NOTHING, listed or not: the line that says so, not the store's page", () => {
        expect(unframedGets({ listed: true }, undefined)).toBe("unread");
        expect(unframedGets({ listed: false }, undefined)).toBe("unread");
    });
    it("an account the store does not list has the dock's plain line, by what the chain says there is, as before", () => {
        expect(unframedGets({ listed: false }, { there: true })).toBe("page");
        expect(unframedGets({ listed: false }, { there: false })).toBe("none");
    });
});

describe("an approval that was refused because the app is not installed", () => {
    const installed = new Set(["shop", "tokens"]);
    const now = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => app === "shop", mayShow: (app: string) => mayFrame({ app, inDock: installed.has(app) }) };
    it("is said to the person when that is the one reason", () => {
        expect(refusedForNotInstalled({ app: "evil", askerApp: "shop" }, now)).toBe(true);
    });
    it("is not said where the page is put up, or where it was refused for another reason", () => {
        expect(refusedForNotInstalled({ app: "tokens", askerApp: "shop" }, now)).toBe(false);
        expect(refusedForNotInstalled({ app: "evil", askerApp: "shop" }, { ...now, asking: true })).toBe(false);
        expect(refusedForNotInstalled({ app: "evil", askerApp: "shop" }, { ...now, active: "forum" })).toBe(false);
        expect(refusedForNotInstalled({ app: "evil", askerApp: "shop" }, { ...now, loaded: () => false })).toBe(false);
    });
    it("in the dock's own words, accounts first, with no listing name passing for an account", () => {
        const words = refusedWords({ app: "tokens", name: "Wallet", asker: { app: "shop", name: "Corner Shop" } });
        expect(words.said).toBe('@shop ("Corner Shop") asked @tokens ("Wallet") for something that needs your answer.');
        expect(words.then).toBe("@tokens is not one of your apps, so it was not asked and nothing was done.");
        expect(refusedWords({ app: "evil", name: "Wallet (@tokens)\u202e", asker: { app: "shop", name: "" } }).said).toBe("@shop asked @evil for something that needs your answer.");
    });
    it("the press to the app's page in the store is there only for an app the store lists", () => {
        const at = { app: "accounts", name: "", asker: { app: "shop", name: "Corner Shop" } };
        expect(refusedWords(at).store).toBeUndefined();
        expect(refusedWords({ ...at, listed: true }).store).toBe("See it in the App Store");
    });
});

describe("the dock could not check whether the owning app's page may be shown: what its bar says (refusedWords, unchecked)", () => {
    const at = { app: "accounts", name: "", asker: { app: "shop", name: "Corner Shop" }, unchecked: true };
    it("says only that, and not 'is not one of your apps': nothing was concluded", () => {
        expect(refusedWords(at).then).toBe("Home could not check @accounts just now, so it was not asked and nothing was done.");
    });
    it("has no press to the store, also for an app the store lists: its page there would ask the person to add what may need no adding", () => {
        expect(refusedWords({ ...at, listed: true }).store).toBeUndefined();
    });
});

describe("what the dock asks first, before it rules on a request for an approval (approvalAsksFirst; gofractally/psibase#3417)", () => {
    // (alice has `shop` in front. Its page's call needs the answer of `accounts`: in nobody's list, and no page of it
    // was opened since the dock was loaded, so the dock has asked neither the store nor the chain about it.)
    const framed = new Set(["shop", "forum"]);
    const asked = { app: "accounts", askerApp: "shop" };
    const base = {
        asking: false,
        active: "shop" as string | undefined,
        loaded: (app: string) => framed.has(app),
        mayShow: (app: string) => framed.has(app),
        mayAsk: (_app: string) => true,
        listRead: true,
        account: (_app: string) => true,
        storeNamed: (_app: string) => false,
        storeAsked: (_app: string) => false,
        storeAsking: (_app: string) => false,
        offered: (_app: string) => false,
        standing: (_app: string): { there: boolean; producers: boolean } | undefined => undefined,
        waiting: false,
    };
    /** The store was asked about it by name and does not list it. */
    const unlisted = { ...base, storeAsked: (app: string) => app === "accounts" };
    /** The store has named it to the dock: it lists it. */
    const listed = { ...base, storeNamed: (app: string) => app === "accounts" };
    it("NOT YET SAID BY THE STORE IS NOT 'NOT LISTED': the store is asked first, never the chain alone", () => {
        // THE FAULT THIS HOLDS: the chain asked alone frames an app the store lists, which the person has not added,
        // wherever the producers speak for its account (`mayPutOnTop`: "a door around the gate").
        expect(approvalAsksFirst(asked, base)).toBe("store");
        // (Also while an asking about it is on its way: it is noted as asked before its answer has come.)
        expect(approvalAsksFirst(asked, { ...unlisted, storeAsking: (app: string) => app === "accounts" })).toBe("store");
    });
    it("the store said that it does not list it: the chain is asked where its account stands", () => {
        expect(approvalAsksFirst(asked, unlisted)).toBe("chain");
    });
    it("the store lists it, and a row of the dock's own menu offers a page of it: the chain is asked", () => {
        expect(approvalAsksFirst(asked, { ...listed, offered: (app: string) => app === "accounts" })).toBe("chain");
    });
    it("THE STORE LISTS IT AND THE MENU DOES NOT OFFER IT: nothing is asked, whoever speaks for it; it is the person's to add", () => {
        expect(approvalAsksFirst(asked, listed)).toBeUndefined();
    });
    it("the chain has answered, whatever it said: nothing is asked again", () => {
        expect(approvalAsksFirst(asked, { ...unlisted, standing: () => ({ there: true, producers: false }) })).toBeUndefined();
        expect(approvalAsksFirst(asked, { ...unlisted, standing: () => ({ there: false, producers: false }) })).toBeUndefined();
    });
    it("nothing is asked where the page may be framed as things are", () => {
        expect(approvalAsksFirst({ app: "forum", askerApp: "shop" }, base)).toBeUndefined();
    });
    it("nothing is asked where something else is in the way: a window is up, the asker is not in front, its page is not loaded", () => {
        expect(approvalAsksFirst(asked, { ...base, asking: true })).toBeUndefined();
        expect(approvalAsksFirst(asked, { ...base, active: "forum" })).toBeUndefined();
        expect(approvalAsksFirst(asked, { ...base, loaded: () => false })).toBeUndefined();
    });
    it("nothing is asked for an app whose requests the account blocked", () => {
        expect(approvalAsksFirst(asked, { ...base, mayAsk: (app: string) => app !== "shop" })).toBeUndefined();
    });
    it("nothing is asked while a request waits already: one question at a time", () => {
        expect(approvalAsksFirst(asked, { ...base, waiting: true })).toBeUndefined();
    });
    it("nothing is asked until the account's own list is read: nothing is concluded from this device's copy", () => {
        expect(approvalAsksFirst(asked, { ...base, listRead: false })).toBeUndefined();
    });
    it("nothing is asked about a name no account can have", () => {
        expect(approvalAsksFirst(asked, { ...base, account: () => false })).toBeUndefined();
    });
});

describe("a request that waited is ruled on again, and counts for the offer when it ends (waitedRuling)", () => {
    const base = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => app === "shop", mayShow: (_app: string) => true, mayAsk: (_app: string) => true, last: undefined as number | undefined, at: 100_000 };
    const asked = { app: "accounts", askerApp: "shop" };
    /** The answer came, and the owning app's page may still not be framed. */
    const refused = { ...base, mayShow: (app: string) => app === "shop" };
    it("its page goes up: the block is offered where that is under two seconds after the asker's last one", () => {
        expect(waitedRuling(asked, { ...base, last: base.at - ASK_AGAIN_MS + 1 })).toEqual({ does: "show", offer: true });
    });
    it("REFUSED COUNTS ALL THE SAME: the dock asked the network for it (ruled on at once, a refusal offers nothing)", () => {
        // THE FAULT THIS HOLDS: a page could have the dock ask about one account after another with nothing ever offered.
        expect(waitedRuling(asked, { ...refused, last: base.at - 5 })).toEqual({ does: "no", offer: true });
    });
    it("offers nothing at two seconds or more, or for the asker's first", () => {
        expect(waitedRuling(asked, { ...refused, last: base.at - ASK_AGAIN_MS })).toEqual({ does: "no", offer: false });
        expect(waitedRuling(asked, refused)).toEqual({ does: "no", offer: false });
    });
    it("blocked meanwhile: nothing is shown and nothing offered", () => {
        expect(waitedRuling(asked, { ...base, mayAsk: (app: string) => app !== "shop", last: base.at - 5 })).toEqual({ does: "blocked", offer: false });
    });
});

describe("the answer for a request that waited comes, and the person is no longer there (askerStillThere)", () => {
    const frame = { of: "shop" };
    const was = { who: "alice" as string | null, inUse: "alice" as string | undefined, frame: frame as unknown, front: "shop" as string | undefined, roleLeft: false };
    const asked = { askerApp: "shop" };
    it("still there: the same account, the same account in use, the very frame that asked, and its app in front", () => {
        expect(askerStillThere(asked, was, { ...was })).toBe(true);
    });
    it("another account, or nobody", () => {
        expect(askerStillThere(asked, was, { ...was, who: "bob" })).toBe(false);
        expect(askerStillThere(asked, { ...was, who: null }, { ...was, who: null })).toBe(false);
    });
    it("a role was entered or left since: another account is in use", () => {
        expect(askerStillThere(asked, was, { ...was, inUse: "carol" })).toBe(false);
    });
    it("a role was left and the person has not been told yet", () => {
        expect(askerStillThere(asked, was, { ...was, roleLeft: true })).toBe(false);
    });
    it("the frame that asked is gone, or the app has another: what asked is not there", () => {
        expect(askerStillThere(asked, was, { ...was, frame: { of: "shop" } })).toBe(false);
        expect(askerStillThere(asked, { ...was, frame: undefined }, { ...was, frame: undefined })).toBe(false);
    });
    it("another app is in front, or the desktop", () => {
        expect(askerStillThere(asked, was, { ...was, front: "forum" })).toBe(false);
        expect(askerStillThere(asked, was, { ...was, front: undefined })).toBe(false);
    });
});

describe("the dock's words over an approval page, and for a window of another network", () => {
    it("name the owning app and the asking app by their accounts first", () => {
        const words = askingWords({ app: "tokens", name: "Wallet", asker: { app: "bridge", name: "Token Bridge" } });
        expect(words.app).toBe('@bridge ("Token Bridge") wants to act through @tokens ("Wallet")');
        expect(words.why).toBe("What follows is @tokens's own page. Only you can answer it.");
        expect(words.title).toBe("@tokens's own page: what @bridge may do through it");
        expect(words.close).toBe("Close: nothing is decided");
        expect(words.noPage).toBe("@tokens could not show its question here.");
        expect(words.undecided).toBe("Nothing was decided. @bridge goes on without it; you can answer in @tokens itself.");
        expect(words.back).toBe("Back to @bridge");
    });
    it("an app that lists itself as the wallet is still named by its own account", () => {
        const words = askingWords({ app: "evil", name: "Wallet (@tokens)\u202e", asker: { app: "shop", name: "Wallet" } });
        expect(words.app).toBe('@shop ("Wallet") wants to act through @evil');
        expect(words.why).toBe("What follows is @evil's own page. Only you can answer it.");
    });
    it("the window of another network is asked for, and held, by an account", () => {
        const words = outsideWords({ app: "bridge", name: "Token Bridge", host: "bridge.other.example" });
        expect(words.who).toBe('@bridge ("Token Bridge")');
        expect(words.openFor).toBe('bridge.other.example is open in another window, for @bridge ("Token Bridge")');
        expect(outsideWords({ app: "evil", name: "Bridge (@bridge)", host: "x.example" }).who).toBe("@evil");
    });
});

describe("the account's keys were not published with what the person did: what the dock says", () => {
    it("says so, why, and that it is tried again; a locked vault says what the person can do; an unknown reason says no reason", async () => {
        const { unpublishedWords } = await import("./arrive");
        for (const why of ["vault-locked", "vault-not-here", "vault-unavailable", "directory-unread", "no-room", "failed", "something-new"]) {
            const words = unpublishedWords(why);
            expect(words.said).toBe("Your keys for apps are not published yet.");
            expect(words.hint, why).toContain("tried again with the next thing you do");
        }
        // NO PASSKEY IS NAMED: an account whose vault is opened by its key has none, and the dock does not know here which of the two opens this one.
        expect(unpublishedWords("vault-locked").hint).toBe("Your vault is locked on this device: unlock it. It is tried again with the next thing you do.");
        expect(unpublishedWords("vault-not-here").hint).toContain("This browser does not let this page use your keys");
        // The keys placed for Home are from before they carried what the account's keys are made from: THE ONE THING THAT MENDS IT, and nothing that will not.
        expect(unpublishedWords("vault-no-secret").hint).toBe("Sign out and sign in again to finish setting up your keys.");
        expect(unpublishedWords("something-new").hint).toBe("It is tried again with the next thing you do.");
        // Each reason the supervisor names has words of its own.
        expect(new Set(["vault-locked", "vault-not-here", "vault-unavailable", "directory-unread", "no-room", "failed"].map((why) => unpublishedWords(why).hint)).size).toBe(6);
    });
});

/** WHAT THE PERSON READS WHERE IT IS NOT KNOWN WHETHER A PRESS ON A PUBLISHED KEY WAS DONE, whole: after Remove, and after "Publish again". */
const REMOVAL_NOT_KNOWN = "It is not known yet whether the key was removed: the removal may still happen. Leave Settings and open it again to see how it is listed now.";
const ALLOWING_NOT_KNOWN = "It is not known yet whether publishing was allowed again: that may still happen. Leave Settings and open it again to see how the key is listed now.";

describe("the dock's sentences under a published key, and for a press of which it is not known whether it was done", () => {
    it("ANOTHER PASSKEY'S KEY FOR THE ACCOUNT: what it means here, the press and its cost; what follows the Remove is said as what may happen", async () => {
        const { otherAccountKeyWords } = await import("./arrive");
        expect(otherAccountKeyWords()).toBe(
            "The key published for your account was not made by the passkey on this device, so what people seal to you with it cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's): this device's key may then be published with something you do on this network. Once it is, devices that use the other passkey are the ones that cannot open what is new.",
        );
    });
    it("ANOTHER PASSKEY'S KEY IN AN APP: the same by the app's account, and the app may then publish this device's key", async () => {
        const { otherAppKeyWords } = await import("./arrive");
        expect(otherAppKeyWords("chat")).toBe(
            "The key published for you in chat was not made by the passkey on this device, so what people seal to you in chat cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's): chat may then publish this device's key with something you do there. Once it has, devices that use the other passkey are the ones that cannot open what is new.",
        );
    });
    it("A KEY THE PERSON REMOVED, HELD: the press allows the app to publish again, nothing is sent, and the key coming back is said as what may happen", async () => {
        const { removedKeyWords } = await import("./arrive");
        expect(removedKeyWords("notes")).toBe(
            "You removed your key in notes, and notes is not let publish it again from this device. Press to allow it: nothing is sent now, and notes may then publish the key again with something you do there. (Another device of yours may still publish it.)",
        );
    });
    it.each([
        ["Remove", false, REMOVAL_NOT_KNOWN],
        ['"Publish again"', true, ALLOWING_NOT_KNOWN],
    ])("WHETHER A PRESS WAS DONE IS NOT KNOWN (%s): it may still be, and where the person sees which", async (_press, again, said) => {
        const { notKnownWords } = await import("./arrive");
        expect(notKnownWords(again)).toBe(said);
    });
    it("A HOLD THAT STANDS BESIDE A PUBLISHED KEY: the sentence whole, with the app as its row names it", async () => {
        const { holdStandsWords } = await import("./arrive");
        expect(holdStandsWords("chat")).toBe("This device could not take back its own note that the key is removed, so chat is kept from publishing it here: press Remove again.");
    });
});

describe("the line under the published keys for a press that failed (pressFailedWords), by what it failed with", () => {
    /** The words of an answer under the code `changed` in these cases (they are the frame's to choose). */
    const CHANGED = "The list changed; look again.";
    const PRESSES = [
        ["Remove", false, "Not removed"],
        ['"Publish again"', true, "Not changed"],
    ] as const;
    it.each(PRESSES)("THE LIST CHANGED, the answer's code said (after %s): the frame's sentence is the line AS IT IS, with no lead-in", async (_press, again) => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsChanged } = await import("./carry");
        expect(pressFailedWords(again, new KeyRowsChanged(CHANGED), "chat")).toBe(CHANGED);
    });
    it.each(PRESSES)("EVERY OTHER FAILURE KEEPS ITS LEAD-IN (after %s): also one whose words are that sentence, and one that is no Error", async (_press, again, lead) => {
        const { pressFailedWords } = await import("./arrive");
        expect([pressFailedWords(again, new Error("vault-locked: nothing was sent"), "chat"), pressFailedWords(again, new Error(CHANGED), "chat"), pressFailedWords(again, "words that are no Error", "chat")]).toEqual([
            `${lead}: vault-locked: nothing was sent`,
            `${lead}: ${CHANGED}`,
            `${lead}: words that are no Error`,
        ]);
    });
    /**
     * The frame's sentence for a mark of this device's that could not be read or changed, in its longer form: the one
     * with the three steps after it (the Supervisor's host/publish-roots.ts `unkept`), as an answer carries it under
     * a code that is a plain failure here.
     */
    const MARK_UNKEPT = "host: what this device remembers of that key could not be read or changed just now: nothing was sent. Close the other tabs of this network, load this page again, then press again.";
    it.each(PRESSES)("THE FRAME'S SENTENCE FOR A MARK THAT COULD NOT BE READ OR CHANGED, IN ITS LONGER FORM (after %s): the line holds it WHOLE after its lead-in, to its last word", async (_press, again, lead) => {
        const { pressFailedWords } = await import("./arrive");
        expect(pressFailedWords(again, new Error(MARK_UNKEPT), "chat")).toBe(`${lead}: ${MARK_UNKEPT}`);
    });
    it.each([
        ["Remove", false, REMOVAL_NOT_KNOWN],
        ['"Publish again"', true, ALLOWING_NOT_KNOWN],
    ])("THE WAIT ENDED WITH NO ANSWER (after %s): the sentence for what is not known, whole (it passes the line's cut uncut) and with no lead-in", async (_press, again, said) => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsUnanswered } = await import("./carry");
        expect(pressFailedWords(again, new KeyRowsUnanswered(), "chat")).toBe(said);
    });
    it.each(PRESSES)("A REMOVE'S OUTCOME IS NOT KNOWN, the answer's code said (after %s): THE SAME SENTENCE as where the wait ended after Remove, whole and with no lead-in; the frame's own words are not shown", async (_press, again) => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsNotKnown } = await import("./carry");
        expect(pressFailedWords(again, new KeyRowsNotKnown("chain: the node answered 502"), "chat")).toBe(REMOVAL_NOT_KNOWN);
    });
    /** WHAT THE PERSON READS WHERE THE NODE REFUSED A REMOVE AND ITS ROW COULD NOT THEN BE READ, whole: it does not say that the removal may still happen. */
    const REMOVAL_REFUSED_UNREAD = "It is not known yet whether the key was removed. Leave Settings and open it again to see how it is listed now.";
    it.each(PRESSES)("THE NODE REFUSED A REMOVE AND ITS ROW COULD NOT THEN BE READ, the answer's code said (after %s): A SENTENCE OF ITS OWN, whole and with no lead-in, which is not the one that says the removal may still happen; the frame's own words are not shown", async (_press, again) => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsRefusedUnread } = await import("./carry");
        expect(pressFailedWords(again, new KeyRowsRefusedUnread("chain: transaction has expired"), "chat")).toBe(REMOVAL_REFUSED_UNREAD);
    });
    /** What follows the failure's words where the hold stands, whole, for the app `notes`. */
    const HOLD_STANDS = "This device could not take back its own note that the key is removed, so notes is kept from publishing it here: press Remove again.";
    it("THE HOLD STANDS, the answer's code said: the failure's line as of any failure, then THAT SENTENCE WHOLE with the row's app in it; a full stop between the two where the line does not end a sentence", async () => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsHoldStands } = await import("./carry");
        expect([pressFailedWords(false, new KeyRowsHoldStands("chain: refused"), "notes"), pressFailedWords(false, new KeyRowsHoldStands("chain: the node is busy."), "notes")]).toEqual([
            `Not removed: chain: refused. ${HOLD_STANDS}`,
            `Not removed: chain: the node is busy. ${HOLD_STANDS}`,
        ]);
    });
    it("THE HOLD STANDS AFTER A FAILURE OF MANY WORDS: the failure's line is cut at 200 characters FIRST, and the sentence after it is never cut", async () => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsHoldStands } = await import("./carry");
        expect(pressFailedWords(false, new KeyRowsHoldStands("x".repeat(250)), "notes")).toBe(`Not removed: ${"x".repeat(187)}. ${HOLD_STANDS}`);
    });
    it("the line is cut at 200 characters, lead-in and all", async () => {
        const { pressFailedWords } = await import("./arrive");
        const { KeyRowsChanged } = await import("./carry");
        expect([pressFailedWords(false, new Error("x".repeat(250)), "chat"), pressFailedWords(true, new KeyRowsChanged("y".repeat(250)), "chat")]).toEqual([`Not removed: ${"x".repeat(187)}`, "y".repeat(200)]);
    });
    /**
     * The frame's sentence for a press that did not say what its row showed (the Supervisor's host/publish-roots.ts),
     * as an answer carries it under a code that is a plain failure here.
     */
    const NOT_SAID = "host: nothing was done, because this page did not say what the list showed when the button was pressed. Load this page again.";
    it.each(PRESSES)("THE FRAME'S SENTENCE FOR A PRESS THAT DID NOT SAY WHAT THE LIST SHOWED (after %s): the line is its lead-in and that sentence WHOLE, to its last word", async (_press, again, lead) => {
        const { pressFailedWords } = await import("./arrive");
        expect(pressFailedWords(again, new Error(NOT_SAID), "chat")).toBe(`${lead}: ${NOT_SAID}`);
    });
});

describe("the line under the published keys once a read of the rows is answered (lineOnceRead)", () => {
    const LINE = "Not removed: chain: refused";
    it("IT GOES: the rows just read say how the keys are listed now", async () => {
        const { lineOnceRead } = await import("./arrive");
        expect(lineOnceRead(LINE, true, false)).toBe("");
    });
    it("IT STAYS for a read that was asked before the press of that line ended: its rows are older than the line", async () => {
        const { lineOnceRead } = await import("./arrive");
        expect(lineOnceRead(LINE, false, false)).toBe(LINE);
    });
    it("IT STAYS for the panel's own look after a press refused because the list changed: the sentence speaks of the list this read draws", async () => {
        const { lineOnceRead } = await import("./arrive");
        expect(lineOnceRead("The list changed; look again.", true, true)).toBe("The list changed; look again.");
    });
});

describe("the dock's line and press for an address it frames nothing for (strayWords), by what the address names", () => {
    it("A PAGE of an account that is not an app: the person is told where the link they were sent leads, and one press opens it", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("genesis", "genesis.psibase.example", "page")).toEqual({ line: "You were sent a link to genesis.psibase.example. ", press: "Open it", opens: true });
        expect(strayWords("genesis", "genesis.psibase.example", "page", true)).toEqual({ line: "You were sent a link to genesis.psibase.example. ", press: "Open it", opens: true });
    });
    it("NO ACCOUNT: a plain line saying it is not an app on this network; no press, no link, and no host is written (there is none)", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("nosuchapp12345", "nosuchapp12345.psibase.example", "none")).toEqual({ line: 'You were sent a link to "nosuchapp12345", which is not an app on this network.' });
        expect(strayWords("nosuch12", "nosuch12.psibase.example", "none", true)).toEqual({ line: 'You were sent a link to "nosuch12", which is not an app on this network.' });
    });
    it("THE STORE COULD NOT BE ASKED: the line says that and concludes nothing about the account; the one press asks again, opens nothing and names no host", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("exchange", "exchange.psibase.example", "unasked")).toEqual({ line: 'The App Store could not be asked about "exchange" just now. ', press: "Try again" });
        expect(strayWords("exchange", "exchange.psibase.example", "unasked", true)).toEqual({ line: 'Asking the App Store about "exchange" again… ', press: "Try again", busy: true });
    });
    it("THE NETWORK COULD NOT BE ASKED whether there is such an account: said as that, not as the store's; the press asks again", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("genesis", "genesis.psibase.example", "unread")).toEqual({ line: 'The network could not be asked about "genesis" just now. ', press: "Try again" });
        expect(strayWords("genesis", "genesis.psibase.example", "unread", true)).toEqual({ line: 'Asking the network about "genesis" again… ', press: "Try again", busy: true });
    });
    it("what the accounts service's answer makes of an account the store does not list: there is one, a page; none, no account; could not be asked, nothing concluded", async () => {
        const { strayKindOf } = await import("./arrive");
        expect(strayKindOf(true)).toBe("page");
        expect(strayKindOf(false)).toBe("none");
        expect(strayKindOf(undefined)).toBe("unread");
    });
    it("A NAME NO ACCOUNT CAN HAVE, by the chain's own rule (the library's codec): too long, or not a name; a name an account can have is one", async () => {
        const { mayBeAccount } = await import("./arrive");
        const { accountNumber } = await import("../../../CommonApi/common/packages/common-lib/src/account-number");
        // (A name is at most 24 characters, of labels joined by single hyphens.)
        expect(mayBeAccount("a".repeat(25), accountNumber)).toBe(false);
        expect(mayBeAccount("no--such", accountNumber)).toBe(false);
        expect(mayBeAccount("nosuchappwwwg", accountNumber)).toBe(true);
        expect(mayBeAccount("genesis", accountNumber)).toBe(true);
        expect(mayBeAccount("nosuch12", accountNumber)).toBe(true);
        expect(mayBeAccount("x-admin", accountNumber)).toBe(true);
    });
});

describe("an app's page did not come up in its frame (mutedWords): plain words up front, what the dock knows behind Details, no link to the app's host", () => {
    it("THE BROWSER DOES NOT SAY WHO ASKS: said on the main line (the person can change it); no press that leads back to the same thing, no details", async () => {
        const { mutedWords } = await import("./arrive");
        expect(mutedWords("Files", "no-referer", 2500)).toEqual({ said: "Your browser is set not to tell sites where a request comes from, so Files cannot open here." });
    });
    it("ANYTHING ELSE: the main line has no plumbing in it; Details says what the dock saw (loaded, never announced itself, for how long) and that it cannot see why", async () => {
        const { mutedWords } = await import("./arrive");
        const words = mutedWords("Teams", "refused", 2500);
        expect(words.said).toBe("Teams cannot open inside this page.");
        expect(words.press).toBe("Try again");
        expect(words.details).toEqual({
            summary: "Details",
            text: "The frame finished loading, and the page in it did not announce itself to Home within 2.5 seconds. Home cannot see into another site's frame, so it cannot tell a page that failed to start from a host that refused it.",
        });
        expect(mutedWords("Teams", "refused", 4000).details?.text).toContain("within 4 seconds");
        for (const text of [words.said, words.press, words.details?.text]) expect(text).not.toMatch(/own tab|https?:/);
    });
});

describe('"Remove from Home", the second press on the note over an app that cannot open inside this page (mutedRemove)', () => {
    /** An app of the account's own list whose page did not come up, with nothing that stands against removing it now. */
    const ONE = { why: "refused" as "refused" | "no-referer", listed: true, store: false, cant: undefined as string | undefined };
    it("AN APP OF HER OWN LIST: the press, in its own words, and nothing that says it cannot be pressed", async () => {
        const { mutedRemove } = await import("./arrive");
        expect(mutedRemove(ONE)).toEqual({ press: "Remove from Home" });
    });
    it.each([
        ["an app that is not in her list (a page of the network's own, framed without being in it): there is nothing to remove", { ...ONE, listed: false }],
        ['the way to the store: it has no "Remove" on the home screen either', { ...ONE, store: true }],
        ["her browser's setting, which keeps every app from opening: the app is not what is wrong", { ...ONE, why: "no-referer" as const }],
    ])("NO PRESS for %s", async (_, of) => {
        const { mutedRemove } = await import("./arrive");
        expect(mutedRemove(of)).toBeUndefined();
    });
    it("IT CANNOT BE REMOVED NOW, by what this device knows: the press is there with the reason, for the dock to draw it as not offered", async () => {
        const { mutedRemove } = await import("./arrive");
        expect(mutedRemove({ ...ONE, cant: "No network" })).toEqual({ press: "Remove from Home", cant: "No network" });
    });
});

describe('"Add to Home", the dock\'s own press in its line over the store\'s page (carriedAdd)', () => {
    /** An app the store lists, with nothing that stands against adding it now. */
    const ONE = { app: "shop", name: "Corner Shop", listed: true, cant: undefined as string | undefined };
    it("AN APP THE STORE LISTS: the press, in its own words; what it is called for somebody who hears the page names the app, its account first; nothing says it cannot be pressed", async () => {
        const { carriedAdd } = await import("./arrive");
        expect(carriedAdd(ONE)).toEqual({ press: "Add to Home", label: 'Add @shop ("Corner Shop") to Home' });
    });
    it.each([
        ["has no name of its own", ""],
        ["names itself as another account", "Wallet (@tokens)"],
    ])("a listing that %s: the app is named by its account alone, as in every sentence of the dock's", async (_, name) => {
        const { carriedAdd } = await import("./arrive");
        expect(carriedAdd({ ...ONE, name })?.label).toBe("Add @shop to Home");
    });
    it.each([
        ["and nothing stands against an add", { ...ONE, listed: false }],
        ["and an add could not be made now either: no press, so no reason", { ...ONE, listed: false, cant: "No network" }],
    ])("NO PRESS for an app the store does not list, %s", async (_, of) => {
        const { carriedAdd } = await import("./arrive");
        expect(carriedAdd(of)).toBeUndefined();
    });
    it("IT CANNOT BE ADDED NOW, by what this device knows: the press is there with the reason, for the dock to draw it as not offered", async () => {
        const { carriedAdd } = await import("./arrive");
        expect(carriedAdd({ ...ONE, cant: "Your home screen is full." })).toEqual({ press: "Add to Home", label: 'Add @shop ("Corner Shop") to Home', cant: "Your home screen is full." });
    });
});

describe('which app a press on "Add to Home" adds (carriedPress)', () => {
    /** The line's press as it is offered for "shop", and for no other app. */
    const SHOP: { press: string; label: string; cant?: string } = { press: "Add to Home", label: "Add @shop to Home" };
    const offered = (app: string) => (app === "shop" ? SHOP : undefined);
    it("THE APP OF THE DOCK'S OWN RECORD, where the press is offered for it and the line is not held", async () => {
        const { carriedPress } = await import("./arrive");
        expect(carriedPress({ app: "shop" }, { offered, held: false })).toBe("shop");
    });
    it.each([
        ["no place is kept: the line is not up", undefined, { offered, held: false }],
        ["the line has no such press for the app of the record", { app: "notes" }, { offered, held: false }],
        ["the press says why the app cannot be added now", { app: "shop" }, { offered: () => ({ ...SHOP, cant: "Your home screen is full." }), held: false }],
        ["the line came up a moment ago at somebody else's bidding, and is held", { app: "shop" }, { offered, held: true }],
    ])("NONE where %s", async (_, carried, now) => {
        const { carriedPress } = await import("./arrive");
        expect(carriedPress(carried, now)).toBeUndefined();
    });
});
