// @vitest-environment node
// An app that sends the visitor straight back, and what this page ends for it (once-more.ts; gofractally/psibase#3237,
// gofractally/psibase#3369).
import { describe, expect, it } from "vitest";

import { isQuietRound } from "./quiet";
import { TRY_AGAIN_MS, keyKeptNow, noteTryAgain, onceMore, pressedAddress, refusedWords, renewedLogIn, sentBack, takeTryAgain, tryAgainKey } from "./once-more";

const storage = () => {
    const kept = new Map<string, string>();
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k), kept };
};

describe("what the page does with a visitor an app sent straight back", () => {
    it("a key of the account is kept where the new login would be signed: the session is ended and the login made anew, as it was", () => {
        expect(onceMore(false, true)).toBe("anew");
    });
    it("NO KEY IS KEPT: nothing is ended, and the visit goes on with the session the app has", () => {
        expect(onceMore(false, false)).toBe("goes-on");
    });
    it("THE VAULT COULD NOT BE ASKED: that is not a key, and nothing is ended", () => {
        expect(onceMore(false, undefined)).toBe("goes-on");
    });
    it("here again after that try: the page stops, whatever the vault keeps", () => {
        expect(onceMore(true, true)).toBe("stops");
        expect(onceMore(true, false)).toBe("stops");
        expect(onceMore(true, undefined)).toBe("stops");
    });
});

describe("what the screen says where the page stops", () => {
    it("a key is kept: the passkey is not needed again, and the screen says so", () => {
        expect(refusedWords("tokens.example.org", true)).toBe("tokens.example.org did not accept the sign-in and sent you back here. Your passkey is not needed again.");
    });
    it("NO KEY IS KEPT, or the vault could not be asked: that sentence is not shown, and none stands in its place", () => {
        expect(refusedWords("tokens.example.org", false)).toBe("tokens.example.org did not accept the sign-in and sent you back here.");
        expect(refusedWords("tokens.example.org", undefined)).toBe("tokens.example.org did not accept the sign-in and sent you back here.");
    });
});

// A KEPT KEY THAT WAS REPLACED (gofractally/psibase#3369). Whether it was is device.ts's to say (`keptKeyReplaced`,
// keys-replaced.test.ts); here, what the page makes of the answer.
describe('"a key is kept", once a kept key that was replaced is counted', () => {
    it("NOT REPLACED, and the vault's frame keeps a key: kept", () => {
        expect(keyKeptNow(true, false)).toBe(true);
    });
    it("NOT REPLACED, and the vault's frame keeps none: not kept", () => {
        expect(keyKeptNow(false, false)).toBe(false);
    });
    it("NOT REPLACED, and the vault's frame could not be asked: that stays what it is, neither", () => {
        expect(keyKeptNow(undefined, false)).toBeUndefined();
    });
    it("A KEPT KEY THAT WAS REPLACED IS NO KEY", () => {
        expect(keyKeptNow(true, true)).toBe(false);
    });
    it("so the page does not end the app's session for it and make a login the node must refuse", () => {
        expect(onceMore(false, keyKeptNow(true, true))).toBe("goes-on");
    });
    it("and its screen does not say that the passkey is not needed, where the passkey is what is needed", () => {
        expect(refusedWords("tokens.example.org", keyKeptNow(true, true))).toBe("tokens.example.org did not accept the sign-in and sent you back here.");
    });
});

describe("a visitor an app sent straight back: a kept key that was replaced comes first", () => {
    it("THE SCREEN THAT SAYS THE KEYS WERE REPLACED, at the first arrival: nothing is tried first", () => {
        expect(sentBack(false, true, true)).toBe("replaced");
    });
    it("and at the arrival after a try: the windows do not decide it", () => {
        expect(sentBack(true, true, true)).toBe("replaced");
    });
    it("NOT REPLACED, a key kept: the login is made anew, as it was", () => {
        expect(sentBack(false, true, false)).toBe("anew");
    });
    it("NOT REPLACED, no key kept: nothing is ended, as it was", () => {
        expect(sentBack(false, false, false)).toBe("goes-on");
    });
    it("NOT REPLACED, the vault not asked: nothing is ended, as it was", () => {
        expect(sentBack(false, undefined, false)).toBe("goes-on");
    });
    it("NOT REPLACED, here again after the try with a key kept: the page stops, as it was", () => {
        expect(sentBack(true, true, false)).toBe("stops");
    });
    it("NOT REPLACED, here again after the try with no key kept: the page stops, as it was", () => {
        expect(sentBack(true, false, false)).toBe("stops");
    });
    it("NOT REPLACED, here again after the try with the vault not asked: the page stops, as it was", () => {
        expect(sentBack(true, undefined, false)).toBe("stops");
    });
});

describe("the log-in pressed on the screen that says the keys were replaced: the one after which the app's kept login is given up", () => {
    it("IN THE DOCUMENT THE PRESS WAS MADE IN: a log-in as the account the screen stands for", () => {
        expect(renewedLogIn("alice", "alice")).toBe(true);
    });
    it("not a log-in as another name typed on that screen", () => {
        expect(renewedLogIn("bob", "alice")).toBe(false);
    });
    it("and not a log-in where no such screen is shown", () => {
        expect(renewedLogIn("alice", undefined)).toBe(false);
    });
    it("AFTER THE WAY TO THE VAULT'S PAGE AND BACK: the word the tab kept for that way, in a document that shows no such screen", () => {
        expect(renewedLogIn("alice", undefined, { kind: "signin", renewed: true })).toBe(true);
    });
    it("AND NOTHING ELSE: what the tab kept has no such word, whatever this document shows", () => {
        expect(renewedLogIn("alice", "alice", { kind: "signin" })).toBe(false);
    });
    it("the word is exactly `true`: anything else kept in its place is none", () => {
        for (const word of ["1", "true", 1, {}, null]) expect(renewedLogIn("alice", undefined, { kind: "signin", renewed: word }), JSON.stringify(word)).toBe(false);
    });
});

describe('the person\'s own press of "Try again"', () => {
    const key = tryAgainKey("tokens");
    it("is noted per app, in a name of this page's own", () => {
        expect(key).toBe("psibase.sign-in.try-again.tokens");
        expect(tryAgainKey("home")).not.toBe(key);
    });
    it("stands for the load that follows it", () => {
        const s = storage();
        noteTryAgain(s, key, 50_000);
        expect(takeTryAgain(s, key, 50_400)).toBe(true);
    });
    it("IS TAKEN UP ONCE: the same address loaded again is an address, not a press", () => {
        const s = storage();
        noteTryAgain(s, key, 50_000);
        expect(takeTryAgain(s, key, 50_400)).toBe(true);
        expect(takeTryAgain(s, key, 50_800)).toBe(false);
        expect(s.kept.has(key)).toBe(false);
    });
    it("does not stand for a load long after it, and is gone all the same", () => {
        const s = storage();
        noteTryAgain(s, key, 50_000);
        expect(takeTryAgain(s, key, 50_000 + TRY_AGAIN_MS)).toBe(false);
        expect(s.kept.has(key)).toBe(false);
        noteTryAgain(s, key, 50_000);
        expect(takeTryAgain(s, key, 50_000 + TRY_AGAIN_MS - 1)).toBe(true);
    });
    it("nothing noted is no press; nor is a note of another app, a note from after this load, or one that is not a time", () => {
        const s = storage();
        expect(takeTryAgain(s, key, 50_000)).toBe(false);
        noteTryAgain(s, tryAgainKey("home"), 50_000);
        expect(takeTryAgain(s, key, 50_400)).toBe(false);
        noteTryAgain(s, key, 60_000);
        expect(takeTryAgain(s, key, 50_000)).toBe(false);
        for (const text of ["", "soon", "1e4", "-5", "50000.5", " 50000"]) {
            s.setItem(key, text);
            expect(takeTryAgain(s, key, 50_400), JSON.stringify(text)).toBe(false);
            expect(s.kept.has(key), JSON.stringify(text)).toBe(false);
        }
    });
});

describe("the address the press goes to", () => {
    it("is this page's own, as a round a person pressed for: everything else in it stays", () => {
        const to = pressedAddress("/sign-in.html", "?app=tokens&path=%2Fsend%3Fto%3Dbob");
        expect(to.startsWith("/sign-in.html?")).toBe(true);
        const query = new URLSearchParams(to.slice(to.indexOf("?")));
        expect(query.get("app")).toBe("tokens");
        expect(query.get("path")).toBe("/send?to=bob");
        expect(query.get("asked")).toBe("1");
    });
    it("IS NEVER THE QUIET ROUND, though a quiet address brought the tab here: the sign-in page's own rule takes it for a press", () => {
        const to = pressedAddress("/sign-in.html", "?app=home&path=%2F&quiet=1");
        const query = new URLSearchParams(to.slice(to.indexOf("?")));
        expect(query.has("quiet")).toBe(false);
        expect(query.get("asked")).toBe("1");
        // (The tab's own note of the quiet round that brought it here is a second old: the press ends it.)
        const s = storage();
        expect(isQuietRound(new URLSearchParams("app=home&path=%2F&quiet=1"), s, "home", 1000)).toBe(true);
        expect(isQuietRound(query, s, "home", 2000)).toBe(false);
    });
    it("an address that says asked already says it once", () => {
        const to = pressedAddress("/sign-in.html", "?app=home&path=%2F&asked=1");
        expect(new URLSearchParams(to.slice(to.indexOf("?"))).getAll("asked")).toEqual(["1"]);
    });
});
