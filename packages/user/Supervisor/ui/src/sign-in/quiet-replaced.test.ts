// A device that was signed out from another one, and the dock's quiet round (quiet-entry.ts rule 6;
// gofractally/psibase#3411): where the key kept here was replaced elsewhere, the round ends on the sign-in page's own
// screen for that state, and everywhere else it goes back as it did.
//
// NOT HELD HERE: the page's own line that hands `afterFailedEntry` its facts and doings (main.ts `goToDestination`),
// and the screen itself (main.ts `showReplaced`). No test loads that page's main module; a walk on a chain holds them.
import { beforeEach, describe, expect, it } from "vitest";

import { parse } from "../../../../Home/ui/src/desk";
import { type DeviceEntry, type KeysNow, keptKeyReplaced } from "./device";
import { retry } from "./key-again";
import { QUIET_KEY, isQuietRound } from "./quiet";
import { type EntryPage, type FailedEntry, afterFailedEntry, appPlaceInDock, asksOfKeptKey, forWantOfKey, goesOnUnlessReplaced, goesOnWithoutLogin, replacedAddress, staysForReplaced } from "./quiet-entry";
import { RELOGIN_STATE, reloginParams, takeRelogin } from "./switch-sent";

/** Nobody pressed for the round, and this page's record has the dock entered as the account. */
const quiet = { quiet: true, entered: true };
/** The wallet's Send page, at the dock's address of it. */
const place = { app: "home", path: "/@tokens/send" };
/** What the supervisor says where the vault's frame keeps no key the network takes (supervisor.ts). */
const noKey = new Error("No key for this account is kept in this browser (PUB_K1_5hLq4aBcDeFg…). Sign in again.");

/** This browser's record: alice's key was made here from the numbers 0 and 0; carol's was brought in from a key file. */
const accounts: Pick<DeviceEntry, "name" | "ownerSeq" | "activeSeq" | "source">[] = [
    { name: "alice", ownerSeq: "0", activeSeq: "0" },
    { name: "carol", ownerSeq: "0", activeSeq: "0", source: "imported" },
];
const record = (owner: unknown, active: unknown): KeysNow => ({ owner: { seq: owner }, active: { seq: active } });
/** The account's signing key was replaced twice on another device: the key record names 0 and 2. */
const elsewhere = record(0n, 2n);

type Facts = {
    round: { quiet: boolean; entered: boolean };
    going: { app: string; path: string };
    account: string;
    failure: unknown;
    /** What the vault's frame says it keeps of the account; "fails": it cannot be asked at all. */
    vault: boolean | undefined | "fails";
    /** The account's key record as the network names it now; undefined: it does not say. */
    now: KeysNow | undefined;
    /** What the round carried of the app's entering page. */
    enter: Record<string, string>;
    /** What `keyAgain` answers in a round a person pressed for. */
    keyAgain: boolean;
};
/** Everything rule 6 asks for holds. */
const all: Facts = { round: quiet, going: place, account: "alice", failure: noKey, vault: true, now: elsewhere, enter: {}, keyAgain: true };

/** A page that is played: what it was told to do, in order, and the tab's storage as it is left. */
const played = async (facts: Partial<Facts> = {}) => {
    const is = { ...all, ...facts };
    const did: string[] = [];
    const tab = new Map<string, string>([
        [QUIET_KEY, JSON.stringify({ app: is.going.app, at: 1 })],
        ["psibase.sign-in.returned.home", "1"],
    ]);
    const page: EntryPage = {
        round: is.round,
        going: is.going,
        account: is.account,
        keptKey: async (account) => {
            did.push(`asks the vault of ${account}`);
            if (is.vault === "fails") throw new Error("the vault's frame did not answer");
            return { replaced: keptKeyReplaced(is.vault, accounts, account, is.now) };
        },
        tab: { removeItem: (key) => void tab.delete(key) },
        pathname: "/sign-in.html",
        enter: () => is.enter,
        word: (app, account) => reloginParams(app, account),
        replace: (address) => void did.push(`goes to ${address}`),
        back: () => void did.push("goes back"),
        keyAgain: async (failure, account) => {
            did.push(`key again for ${account}: ${String((failure as Error)?.message ?? failure).slice(0, 6)}`);
            return is.keyAgain;
        },
        accounts: (account) => void did.push(`accounts, ${account} failed`),
    };
    const does: FailedEntry = await afterFailedEntry(is.failure, page);
    return { does, did, tab, rule: staysForReplaced(is.round, is.going, is.failure, is.vault === "fails" ? false : keptKeyReplaced(is.vault, accounts, is.account, is.now)) };
};
/** The address the played page went to, as its parameters. */
const wentTo = (did: string[]): URLSearchParams => {
    const went = did.filter((line) => line.startsWith("goes to "));
    expect(went.length).toBe(1);
    const address = went[0].slice("goes to ".length);
    expect(address.startsWith("/sign-in.html?")).toBe(true);
    return new URLSearchParams(address.slice("/sign-in.html?".length));
};

beforeEach(() => window.sessionStorage.clear());

describe("the dock's quiet round at an app's place, where the login failed because the key kept here was replaced elsewhere", () => {
    it("ALL OF IT HOLDS: the page sends itself to its screen for that state, and does nothing else: nobody is sent back or on, no passkey is asked for", async () => {
        const { does, did, rule } = await played();
        expect([does, rule]).toEqual(["replaced", true]);
        expect(did.length).toBe(2);
        expect(did[0]).toBe("asks the vault of alice");
        expect(did[1]).toMatch(/^goes to \/sign-in\.html\?app=home&path=%2F%40tokens%2Fsend&relogin=alice&relogin_state=[0-9a-f]{32}&why=replaced$/);
    });

    it("THE QUIET ROUND'S NOTE FOR THE TAB IS GONE where the screen is shown, and nothing else the tab keeps", async () => {
        const { tab } = await played();
        expect([...tab.keys()]).toEqual(["psibase.sign-in.returned.home"]);
    });

    it("and the note stays where the round goes back: that round is as it was", async () => {
        const { does, tab } = await played({ vault: false });
        expect([does, [...tab.keys()]]).toEqual(["back", [QUIET_KEY, "psibase.sign-in.returned.home"]]);
    });
});

describe("back, as it was, where ONE thing of the rule does not hold", () => {
    /** Goes back and nothing else; the vault is not even asked. */
    const backUnasked = { does: "back", did: ["goes back"], rule: false };
    /** Goes back after the vault's frame and the key record were asked. */
    const backAsked = (account = "alice") => ({ does: "back", did: [`asks the vault of ${account}`, "goes back"], rule: false });
    const seen = async (facts: Partial<Facts>) => {
        const { does, did, rule } = await played(facts);
        return { does, did, rule };
    };

    it("THE APP IS NOT THE DOCK: the wallet at its own address, the network's front page", async () => {
        expect(await seen({ going: { app: "tokens", path: "/@tokens/send" } })).toEqual(backUnasked);
        expect(await seen({ going: { app: "www", path: "/@tokens/send" } })).toEqual(backUnasked);
    });

    it("THE DOCK'S OWN PAGE, and what is no app's place in it", async () => {
        for (const path of ["/", "/?from=mail", "/#top", "/@", "/@/send", "/tokens/send", "/x/@tokens/send"]) expect(await seen({ going: { app: "home", path } }), path).toEqual(backUnasked);
    });

    it("THIS PAGE'S RECORD DID NOT HAVE THE DOCK ENTERED AS THE ACCOUNT (it never was, it was logged out of, or it is entered as another)", async () => {
        expect(await seen({ round: { quiet: true, entered: false } })).toEqual(backUnasked);
    });

    it("ANOTHER FAILURE THAN WANT OF THE KEY: the account is frozen, the network did not take the new sign-in, nothing was said", async () => {
        for (const failure of [new Error("The account is frozen."), new Error("Could not log alice in to home: the network did not take the new sign-in. Nothing was changed."), undefined]) expect(await seen({ failure }), String(failure)).toEqual(backUnasked);
    });

    it("NO KEY IS KEPT HERE for the account: a device that keeps nothing of it is shown no log-in", async () => {
        expect(await seen({ vault: false })).toEqual(backAsked());
    });

    it("THE KEY KEPT IS THE ACCOUNT'S STILL: the numbers it was made with are the ones the key record names", async () => {
        expect(await seen({ now: record(0n, 0n) })).toEqual(backAsked());
    });

    it("THE VAULT'S FRAME DOES NOT SAY whether it keeps a key", async () => {
        expect(await seen({ vault: undefined })).toEqual(backAsked());
    });

    it("THE VAULT'S FRAME CANNOT BE ASKED AT ALL: back, and the round does not end in a failure", async () => {
        expect(await seen({ vault: "fails" })).toEqual(backAsked());
    });

    it("THE KEY KEPT WAS BROUGHT IN from a key file: this browser's numbers say nothing of it", async () => {
        expect(await seen({ account: "carol" })).toEqual(backAsked("carol"));
    });

    it("THE NETWORK DOES NOT SAY which key the account has now", async () => {
        expect(await seen({ now: undefined })).toEqual(backAsked());
    });

    it("THIS BROWSER'S RECORD DOES NOT HAVE THE ACCOUNT", async () => {
        expect(await seen({ account: "bob" })).toEqual(backAsked("bob"));
    });
});

describe("a round a person pressed for is as it was, whatever else holds", () => {
    const pressed = { quiet: false, entered: true };

    it("the account's passkey by the page's own guard, and the vault is not asked by this rule; the tab's notes are not touched", async () => {
        const { does, did, tab, rule } = await played({ round: pressed });
        expect([does, did, rule]).toEqual(["key-again", ["key again for alice: No key"], false]);
        expect([...tab.keys()]).toEqual([QUIET_KEY, "psibase.sign-in.returned.home"]);
    });

    it("and where the guard says the failure is not its own: the accounts, with the failure said", async () => {
        const { does, did } = await played({ round: pressed, keyAgain: false, failure: new Error("The account is frozen.") });
        expect([does, did]).toEqual(["accounts", ["key again for alice: The ac", "accounts, alice failed"]]);
    });
});

describe("THE QUIET ROAD IS NEVER LOOSER THAN THE PRESSED ONE", () => {
    it("wherever the quiet round ends on the screen, a round a person pressed for would, with the same failure, have turned to the account's key too (by itself, or on its own screen with the one press); and the quiet one ends there for one state alone", async () => {
        const stays: unknown[][] = [];
        for (const entered of [true, false])
            for (const app of ["home", "tokens"])
                for (const path of ["/@tokens/send", "/"])
                    for (const failure of [noKey, new Error("The account is frozen."), undefined])
                        for (const vault of [true, false, undefined])
                            for (const now of [elsewhere, record(0n, 0n), undefined]) {
                                const facts = { going: { app, path }, failure, vault, now };
                                if ((await played({ ...facts, round: { quiet: true, entered } })).does !== "replaced") continue;
                                stays.push([entered, app, path, failure, vault, now]);
                                // (The pressed road's own guard, as the page asks it: main.ts `keyAgain`. Nothing was opened with the
                                // passkey in a document that asked nobody; the dock's round and any other; the network saying the key or not.)
                                for (const dock of [true, false])
                                    for (const key of [{ owner: "0", active: "2" }, undefined]) {
                                        const kept = new Map<string, string>();
                                        const tab = { getItem: (name: string) => kept.get(name) ?? null, setItem: (name: string, value: string) => void kept.set(name, value), removeItem: (name: string) => void kept.delete(name) };
                                        expect(await retry({ wantOfKey: forWantOfKey(failure), opened: false, dock, tab, account: "alice", keyNow: async () => key })).not.toBe("caller");
                                    }
                            }
        expect(stays).toEqual([[true, "home", "/@tokens/send", noKey, true, elsewhere]]);
    });

    it("the vault is asked what it keeps only where everything else holds", () => {
        expect(asksOfKeptKey(quiet, place, noKey)).toBe(true);
        expect([
            asksOfKeptKey({ quiet: false, entered: true }, place, noKey),
            asksOfKeptKey({ quiet: true, entered: false }, place, noKey),
            asksOfKeptKey(quiet, { app: "tokens", path: place.path }, noKey),
            asksOfKeptKey(quiet, { app: "home", path: "/" }, noKey),
            asksOfKeptKey(quiet, place, new Error("The account is frozen.")),
        ]).toEqual([false, false, false, false, false]);
    });
});

describe("an app's place in the dock, as the sign-in page reads a path", () => {
    const places = ["/@tokens", "/@tokens/", "/@tokens/send", "/@tokens/send?to=bob&amount=1", "/@tokens?x=1", "/@tokens#top", "/@app-store/a/b#c", "/@x9", `/@tokens/${"a".repeat(1999)}`, `/@tokens?${"a".repeat(1998)}`];
    const others = [
        ...["/", "", "/?a=/@tokens", "/#/@tokens", "/@", "/@/", "/@/send", "/@Tokens/send", "/@9lives", "/@tokens-/x", "/@to_kens", "/tokens", "/x/@tokens", "@tokens", "/@a234567890123456789012345"],
        // (What follows the name is no route of the dock's: another host's, one with a backslash or a control character, one too long.)
        ...["/@tokens//net.example/x", "/@tokens/a\\b", "/@tokens/a\u0001b", "/@tokens?x=\u0009", "/@tokens/a\nb", `/@tokens/${"a".repeat(2000)}`, `/@tokens?${"a".repeat(1999)}`],
    ];
    /** The dock's own reading of its address: the path, the query and the fragment as a browser hands them to it. */
    const dockTakes = (path: string): boolean => {
        const cut = path.search(/[?#]/);
        const rest = cut < 0 ? "" : path.slice(cut);
        const mark = rest.indexOf("#");
        return parse(cut < 0 ? path : path.slice(0, cut), mark < 0 ? rest : rest.slice(0, mark), mark < 0 ? "" : rest.slice(mark)) !== undefined;
    };

    it("`/@<an app's name>` and whatever follows it is one", () => {
        for (const path of places) expect(appPlaceInDock(path), path.slice(0, 40)).toBe(true);
    });

    it("the dock's own page is not one, and nothing else is", () => {
        for (const path of others) expect(appPlaceInDock(path), path.slice(0, 40)).toBe(false);
    });

    it("THE SAME PLACES AS THE DOCK'S OWN RULE FOR ITS ADDRESS (Home ui desk.ts `parse`)", () => {
        expect(places.map(dockTakes)).toEqual(places.map(() => true));
        expect(others.map(dockTakes)).toEqual(others.map(() => false));
    });
});

describe("the address the page sends itself to, and its arrival there", () => {
    it("carries THE SAME APP AND THE SAME PATH, this page's word for the account and `why=replaced`; nothing of the quiet round", async () => {
        const going = { app: "home", path: "/@tokens/send?to=bob&memo=a b#frag" };
        const to = wentTo((await played({ going })).did);
        expect([...to.keys()]).toEqual(["app", "path", "relogin", RELOGIN_STATE, "why"]);
        expect([to.get("app"), to.get("path"), to.get("relogin"), to.get("why")]).toEqual(["home", going.path, "alice", "replaced"]);
        expect(to.get(RELOGIN_STATE)).toMatch(/^[0-9a-f]{32}$/);
    });

    it("and what the round carried of the app's entering page, as it came", async () => {
        const enter = { enter: "req-1", enterAgain: "1", via: "enter" };
        const to = wentTo((await played({ enter })).did);
        expect([...to.keys()]).toEqual(["app", "path", "enter", "enterAgain", "via", "relogin", RELOGIN_STATE, "why"]);
        expect([to.get("enter"), to.get("enterAgain"), to.get("via")]).toEqual(["req-1", "1", "enter"]);
    });

    it("the address is made of what it is handed, in that order, and `why` is the page's own: a word handed in under that name does not stand", () => {
        expect(replacedAddress("/supervisor/sign-in.html", { app: "tokens", path: "/send?to=bob" }, { enter: "req-1" }, { relogin: "alice", why: "other" })).toBe("/supervisor/sign-in.html?app=tokens&path=%2Fsend%3Fto%3Dbob&enter=req-1&relogin=alice&why=replaced");
    });

    it("THE ARRIVAL IS THIS PAGE'S OWN, ONCE: the word the address carries is the one the tab keeps, for that app and that account", async () => {
        const to = wentTo((await played()).did);
        expect(takeRelogin(to.get("app") ?? "", to.get("relogin") ?? "", to.get(RELOGIN_STATE))).toBe(true);
    });

    it("A SECOND ARRIVAL AT THAT ADDRESS in the same tab is nobody's: the word was taken, and no screen is shown on it", async () => {
        const to = wentTo((await played()).did);
        const arrives = () => takeRelogin(to.get("app") ?? "", to.get("relogin") ?? "", to.get(RELOGIN_STATE));
        expect([arrives(), arrives(), arrives()]).toEqual([true, false, false]);
    });

    it("AND IT IS NO QUIET ROUND: the address says none and the tab keeps no note of one, so this rule does not bring the tab there again; what stands then is the pressed road's guard", async () => {
        const { did, tab } = await played();
        const to = wentTo(did);
        const kept = { getItem: (key: string) => tab.get(key) ?? null, setItem: (key: string, value: string) => void tab.set(key, value), removeItem: (key: string) => void tab.delete(key) };
        // (A moment after the round that left the note: inside the minute a note would have stood for.)
        expect(isQuietRound(to, kept, "home", 2)).toBe(false);
        const again = await played({ round: { quiet: isQuietRound(to, kept, "home", 2), entered: true } });
        expect([again.does, again.did]).toEqual(["key-again", ["key again for alice: No key"]]);
    });
});

// A BROWSER THAT KEEPS THE VAULT'S STORAGE APART (Safari). There the round that could not make its login for want of
// the key goes on without one, by the vault's own page (rule 2, gofractally/psibase#3208). Rule 6 is asked before it.
//
// NOT HELD HERE: the page's own line that asks it (main.ts `enterApp`'s catch). No test loads that page's main module.
describe("RULE 6 IS ASKED BEFORE RULE 2 where the vault's storage is kept apart (`goesOnUnlessReplaced`)", () => {
    /** What `enterApp` is answered, and how often the vault's frame was asked for it. `apart`: there is a vault's own page to go by. */
    const answered = async (facts: Partial<Facts> & { apart?: boolean } = {}) => {
        const is = { ...all, apart: true, ...facts };
        let asks = 0;
        const goesOn = await goesOnUnlessReplaced(is.round, is.going, is.apart, is.failure, async () => {
            asks += 1;
            if (is.vault === "fails") throw new Error("the vault's frame did not answer");
            return { replaced: keptKeyReplaced(is.vault, accounts, is.account, is.now) };
        });
        return { goesOn, asks };
    };
    /** The round goes on by the vault's own page, as rule 2 says. */
    const onAsked = { goesOn: true, asks: 1 };
    const onUnasked = { goesOn: true, asks: 0 };
    /** The failure is the caller's, as where rule 2 never held; the vault's frame is not asked for that. */
    const notOn = { goesOn: false, asks: 0 };

    it("ALL OF RULE 6 HOLDS: the round does NOT go on without a login. The failure is the caller's, and its rule ends on the screen", async () => {
        expect(await answered()).toEqual({ goesOn: false, asks: 1 });
        expect((await played()).does).toBe("replaced");
    });

    it("THE ORDINARY RETURN AFTER THE BROWSER ENDED STILL GOES ON (gofractally/psibase#3208): the frame here keeps nothing of the account", async () => {
        expect(await answered({ vault: false })).toEqual(onAsked);
    });

    it("and it goes on where the frame does not say, where the key kept is the account's still, where it was brought in, where the network does not say, where the record has not the account", async () => {
        expect(await answered({ vault: undefined })).toEqual(onAsked);
        expect(await answered({ now: record(0n, 0n) })).toEqual(onAsked);
        expect(await answered({ account: "carol" })).toEqual(onAsked);
        expect(await answered({ now: undefined })).toEqual(onAsked);
        expect(await answered({ account: "bob" })).toEqual(onAsked);
    });

    it("THE VAULT'S FRAME CANNOT BE ASKED AT ALL: the round goes on, as it did", async () => {
        expect(await answered({ vault: "fails" })).toEqual(onAsked);
    });

    it("ANOTHER APP, THE DOCK'S OWN PAGE: the round goes on as rule 2 says and the vault's frame is not asked, although the key kept was replaced", async () => {
        expect(await answered({ going: { app: "tokens", path: "/@tokens/send" } })).toEqual(onUnasked);
        expect(await answered({ going: { app: "www", path: "/" } })).toEqual(onUnasked);
        for (const path of ["/", "/?from=mail", "/tokens/send"]) expect(await answered({ going: { app: "home", path } }), path).toEqual(onUnasked);
    });

    it("WHERE RULE 2 DOES NOT HOLD NOTHING IS CHANGED AND NOTHING IS ASKED: a round a person pressed for, a record that has not the app entered, another failure", async () => {
        for (const vault of [true, false] as const) {
            expect(await answered({ vault, round: { quiet: false, entered: true } })).toEqual(notOn);
            expect(await answered({ vault, round: { quiet: true, entered: false } })).toEqual(notOn);
            expect(await answered({ vault, failure: new Error("The account is frozen.") })).toEqual(notOn);
            expect(await answered({ vault, failure: undefined })).toEqual(notOn);
        }
    });

    it("A BROWSER WHERE THE VAULT'S FRAME SEES THE VAULT'S OWN STORAGE has no vault's own page to go by: not on, whatever is kept, and nothing asked here", async () => {
        expect(await answered({ apart: false })).toEqual(notOn);
        expect(await answered({ apart: false, vault: false })).toEqual(notOn);
    });

    it("OVER EVERY STATE: the round goes on exactly where rule 2 says so and the caller's rule would not end on the screen; rule 2 is given up for ONE state alone", async () => {
        const givenUp: unknown[][] = [];
        for (const quietRound of [true, false])
            for (const entered of [true, false])
                for (const apart of [true, false])
                    for (const app of ["home", "tokens"])
                        for (const path of ["/@tokens/send", "/"])
                            for (const failure of [noKey, new Error("The account is frozen."), undefined])
                                for (const vault of [true, false, undefined, "fails"] as const)
                                    for (const now of [elsewhere, record(0n, 0n), undefined]) {
                                        const facts = { round: { quiet: quietRound, entered }, going: { app, path }, failure, vault, now };
                                        const rule2 = goesOnWithoutLogin(facts.round, apart, failure);
                                        const screen = (await played(facts)).does === "replaced";
                                        expect((await answered({ ...facts, apart })).goesOn, JSON.stringify([quietRound, entered, apart, app, path, String(failure), vault, String(now?.active.seq)])).toBe(rule2 && !screen);
                                        if (rule2 && screen) givenUp.push([quietRound, entered, apart, app, path, failure, vault, now]);
                                    }
        expect(givenUp).toEqual([[true, true, true, "home", "/@tokens/send", noKey, true, elsewhere]]);
    });
});
