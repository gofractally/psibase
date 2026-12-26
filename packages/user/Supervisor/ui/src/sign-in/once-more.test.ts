// @vitest-environment node
// An app that sends the visitor straight back, and what this page ends for it (once-more.ts; gofractally/psibase#3237).
import { describe, expect, it } from "vitest";

import { isQuietRound } from "./quiet";
import { TRY_AGAIN_MS, noteTryAgain, onceMore, pressedAddress, refusedWords, takeTryAgain, tryAgainKey } from "./once-more";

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
