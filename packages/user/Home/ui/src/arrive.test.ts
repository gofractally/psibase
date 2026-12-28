import { describe, expect, it } from "vitest";

import { knownWho, welcomeShown, ASK_AGAIN_MS, approvalAsksFirst, askRuling, askedOnce, askerStillThere, asksStandingFirst, sharedAsking, waitedRuling, blockWords, askingWords, outsideWords, isOwn, mayFrame, framing, isNetworksOwn, networksOwnKnown, nextAsking, mayPutOnTop, namedApp, plainName, refusedForNotInstalled, refusedWords, waitsForList, SIGN_CALL, accountControl, helloTo, visitorWords, sendingWords, visitorRound, forgetSent, signInAsksTab, pageAsksSignIn, pageAskGets, SENT_KEY, SENT_MS, MAX_SENT_PLACE } from "./arrive";

describe("only an app the person has installed is framed", () => {
    it("frames an app that is in the account's list", () => {
        expect(mayFrame({ app: "forum", inDock: true })).toBe(true);
    });
    it("frames no app that is not", () => {
        expect(mayFrame({ app: "evil", inDock: false })).toBe(false);
    });
    it("the dock's own is \"Account & keys\" ALONE, which is in nobody's list: no app is the dock's own by its name", () => {
        expect(["supervisor", "appstore", "forum"].map(isOwn)).toEqual([true, false, false]);
    });
    it("\"Account & keys\" is framed, in nobody's list", () => {
        expect(mayFrame({ app: "supervisor", inDock: false })).toBe(true);
    });
    it("an app called as a store was is framed only as any app is: where it is in the account's list", () => {
        expect([mayFrame({ app: "appstore", inDock: false }), mayFrame({ app: "appstore", inDock: true })]).toEqual([false, true]);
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
    it("the auth service of EVERY account on the stack in use is framed, in her list or not", () => {
        // alice > team1 > union1; none of the three services is in alice's list.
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
    it("may: the dock's own \"Account & keys\"", () => {
        expect(framing({ ...no, app: "supervisor" })).toBe("may");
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
        expect([framing({ ...nothing, app: "forum", inDock: true }), framing({ ...nothing, app: "supervisor" }), framing({ ...nothing, app: "accounts", networksOwn: true })]).toEqual(["may", "may", "may"]);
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
        for (const app of ["forum", "supervisor", "auth-sig", "auth-multi", "accounts", "evil"])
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
    it("known \"no\" with no answer of the chain: the name can be no account's", () => {
        expect(networksOwnKnown({ standing: undefined, account: false })).toBe(false);
    });
    it("NOT KNOWN: the chain has not said where its account stands. NOTHING ELSE SAYS IT: no list of anybody's does", () => {
        expect(networksOwnKnown({ standing: undefined })).toBeUndefined();
    });
    it("known by the chain's answer: the producers speak for its account", () => {
        expect(networksOwnKnown({ standing: theirs })).toBe(true);
    });
    it("known by the chain's answer: they do not, or there is no such account", () => {
        expect([networksOwnKnown({ standing: { there: true, producers: false } }), networksOwnKnown({ standing: { there: false, producers: false } })]).toEqual([false, false]);
    });
    it("WHERE IT IS KNOWN BY THE CHAIN'S ANSWER IT SAYS WHAT `isNetworksOwn` SAYS, and where it is not known that one says no: nothing is given by it", () => {
        for (const standing of [undefined, theirs, { there: true, producers: false }, { there: false, producers: false }])
            expect([standing, networksOwnKnown({ standing }) ?? false]).toEqual([standing, isNetworksOwn({ standing })]);
    });
});

describe("the one question about an account that is not in the account's list: where it stands (nextAsking)", () => {
    const said = (standing?: { there: boolean; producers: boolean }, account = true) => ({ account: () => account, standing: () => standing });
    it("the chain is asked while no answer is kept", () => {
        expect(nextAsking("accounts", said())).toBe("chain");
    });
    it("nothing is asked once an answer is kept, whatever it said", () => {
        expect([nextAsking("accounts", said({ there: true, producers: true })), nextAsking("evil", said({ there: false, producers: false }))]).toEqual([undefined, undefined]);
    });
    it("nothing is asked about a name no account can have", () => {
        expect(nextAsking("9x", said(undefined, false))).toBeUndefined();
    });
});

describe("another app's approval page on top of the app in front", () => {
    // (Mallory made `shop` and `evil`; the person added `shop` only.)
    const installed = new Set(["shop", "tokens"]);
    const now = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => app === "shop", mayShow: (app: string) => mayFrame({ app, inDock: installed.has(app) }) };
    it("is put up for an app the account has installed", () => {
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, now)).toBe(true);
    });
    it("is NOT put up for an app the account has not installed, whichever installed app asks", () => {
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
    it("says it in the dock's words, the account first, whatever the app is called", () => {
        expect(blockWords({ app: "shop", name: "Corner Shop" }).said).toBe('Block @shop ("Corner Shop") from making requests?');
        expect(blockWords({ app: "shop", name: "" })).toMatchObject({ said: "Block @shop from making requests?", then: "You can re-enable it in Settings.", block: "Block", row: "Approval requests: blocked", allow: "Allow again" });
        expect(blockWords({ app: "evil", name: "Wallet (@tokens)\u202e" }).said).toBe("Block @evil from making requests?");
        // (A phone: the account alone, the short sentence.)
        expect(blockWords({ app: "shop", name: "Corner Shop" }, true)).toMatchObject({ said: "Block @shop?", then: "Re-enable in Settings.", block: "Block", no: "Not now" });
    });
});

describe("an app's name in the dock's own sentences", () => {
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

describe("a second request for an account while the chain is being asked about it", () => {
    it("asks once, and the newest request is what the answer is acted on for", () => {
        const asked = askedOnce<{ path: string }>();
        expect(asked.waits("evil")).toBe(false);
        expect(asked.want("evil", { path: "/one" })).toBe(true);
        expect(asked.waits("evil")).toBe(true);
        // (The second press, before the answer: not asked again, and not taken for "there is no such account".)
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
    // (main.ts: where an account stands is wanted for a page, for an approval page, for a block and for the name field.)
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

describe("no app is framed from this device's copy of the list", () => {
    it("an app waits until the account's list is read, whatever the device's copy says of it", () => {
        expect(waitsForList("forum", false)).toBe(true);
        expect(waitsForList("forum", true)).toBe(false);
    });
    it("\"Account & keys\" waits for nothing; an app called as a store was waits as any app does", () => {
        expect([waitsForList("supervisor", false), waitsForList("appstore", false)]).toEqual([false, true]);
    });
});

describe("whether the chain is asked where an account stands before anything is shown for it (asksStandingFirst)", () => {
    // (main.ts `show`, for an app the dock may not frame as things are.)
    it("NO ANSWER IS KEPT: the chain is asked, whatever the account is", () => {
        expect(asksStandingFirst({ standing: undefined })).toBe(true);
    });
    it("ONCE THE CHAIN HAS ANSWERED it is not asked again, whatever it said: what comes through `show` again ends", () => {
        expect([{ there: true, producers: true }, { there: true, producers: false }, { there: false, producers: false }].map((standing) => asksStandingFirst({ standing }))).toEqual([false, false, false]);
    });
});

describe("what the chain's answer about an account makes of an address the dock frames nothing for (strayKindOf)", () => {
    it("there is such an account; there is none; the chain could not be asked", async () => {
        const { strayKindOf } = await import("./arrive");
        expect([strayKindOf(true), strayKindOf(false), strayKindOf(undefined)]).toEqual(["account", "none", "unread"]);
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
    it("in the dock's own words, accounts first, with no name passing for an account", () => {
        const words = refusedWords({ app: "tokens", name: "Wallet", asker: { app: "shop", name: "Corner Shop" } });
        expect(words.said).toBe('@shop ("Corner Shop") asked @tokens ("Wallet") for something that needs your answer.');
        expect(words.then).toBe("@tokens is not on your Home, so it was not asked and nothing was done.");
        expect(refusedWords({ app: "evil", name: "Wallet (@tokens)\u202e", asker: { app: "shop", name: "" } }).said).toBe("@shop asked @evil for something that needs your answer.");
    });
    it("two sentences and OK, and NO PRESS THAT LEADS ANYWHERE: what the words hand the bar is that and nothing else", () => {
        expect(Object.keys(refusedWords({ app: "accounts", name: "", asker: { app: "shop", name: "Corner Shop" } })).sort()).toEqual(["ok", "said", "then"]);
    });
});

describe("the dock could not check whether the owning app's page may be shown: what its bar says (refusedWords, unchecked)", () => {
    const at = { app: "accounts", name: "", asker: { app: "shop", name: "Corner Shop" }, unchecked: true };
    it("says only that, and not 'is not on your Home': nothing was concluded", () => {
        expect(refusedWords(at).then).toBe("Home could not check @accounts just now, so it was not asked and nothing was done.");
    });
});

describe("what the dock asks first, before it rules on a request for an approval (approvalAsksFirst; gofractally/psibase#3417)", () => {
    // (alice has `shop` in front. Its page's call needs the answer of `accounts`: in nobody's list, and no page of it
    // was opened since the dock was loaded, so the dock has not asked the chain about it.)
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
        standing: (_app: string): { there: boolean; producers: boolean } | undefined => undefined,
        waiting: false,
    };
    it("the chain has not said where the owning app's account stands: the chain is asked, and nobody else", () => {
        expect(approvalAsksFirst(asked, base)).toBe("chain");
    });
    it("the chain has answered, whatever it said: nothing is asked again", () => {
        expect([approvalAsksFirst(asked, { ...base, standing: () => ({ there: true, producers: false }) }), approvalAsksFirst(asked, { ...base, standing: () => ({ there: false, producers: false }) })]).toEqual([undefined, undefined]);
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
        expect(unpublishedWords("vault-locked").hint).toContain("open it with your passkey");
        expect(unpublishedWords("vault-not-here").hint).toContain("This browser does not let this page use your keys");
        // The keys placed for Home are from before they carried what the account's keys are made from: THE ONE THING THAT MENDS IT, and nothing that will not.
        expect(unpublishedWords("vault-no-secret").hint).toBe("Sign out and sign in again to finish setting up your keys.");
        expect(unpublishedWords("something-new").hint).toBe("It is tried again with the next thing you do.");
        // Each reason the supervisor names has words of its own.
        expect(new Set(["vault-locked", "vault-not-here", "vault-unavailable", "directory-unread", "no-room", "failed"].map((why) => unpublishedWords(why).hint)).size).toBe(6);
    });
});

describe("the dock's line and press for an address it frames nothing for (strayWords), by what the address names", () => {
    it("AN ACCOUNT THAT IS NOT ON HER HOME: the line says so, and how she adds it by its name; NO PRESS, nothing opens, and no host is written", async () => {
        const { strayWords } = await import("./arrive");
        expect([strayWords("shop", "account"), strayWords("shop", "account", true)]).toEqual([{ line: '@shop is not on your Home. To add it, type shop under "Add an app".' }, { line: '@shop is not on your Home. To add it, type shop under "Add an app".' }]);
    });
    it("NO ACCOUNT: a plain line saying it is not an app on this network; no press, no link, and no host is written (there is none)", async () => {
        const { strayWords } = await import("./arrive");
        expect([strayWords("nosuchapp12345", "none"), strayWords("nosuch12", "none", true)]).toEqual([{ line: 'You were sent a link to "nosuchapp12345", which is not an app on this network.' }, { line: 'You were sent a link to "nosuch12", which is not an app on this network.' }]);
    });
    it("THE NETWORK COULD NOT BE ASKED whether there is such an account: the line says that and concludes nothing; the one press asks again, opens nothing and names no host", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("genesis", "unread")).toEqual({ line: 'The network could not be asked about "genesis" just now. ', press: "Try again" });
    });
    it("and while it is asked again the line says so, with the press shown busy", async () => {
        const { strayWords } = await import("./arrive");
        expect(strayWords("genesis", "unread", true)).toEqual({ line: 'Asking the network about "genesis" again… ', press: "Try again", busy: true });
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
    const ONE = { why: "refused" as "refused" | "no-referer", listed: true, cant: undefined as string | undefined };
    it("AN APP OF HER OWN LIST: the press, in its own words, and nothing that says it cannot be pressed", async () => {
        const { mutedRemove } = await import("./arrive");
        expect(mutedRemove(ONE)).toEqual({ press: "Remove from Home" });
    });
    it.each([
        ["an app that is not in her list (a page of the network's own, framed without being in it): there is nothing to remove", { ...ONE, listed: false }],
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
