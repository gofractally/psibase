// @vitest-environment node
// A quiet round into an app this page's record has entered as the account (quiet-entry.ts; gofractally/psibase#3208).
import { describe, expect, it } from "vitest";

import { forWantOfKey, goesOnWithoutLogin, goesStraightBack, leavesNote, noteMark, passingWords, takesLoginBack, tellsVault } from "./quiet-entry";

/** The round that puts back what was there: nobody pressed, and this page's record has the app entered as the account. */
const back = { quiet: true, entered: true };
const pressed = { quiet: false, entered: true };
const stranger = { quiet: true, entered: false };
/** What the supervisor says where the vault's frame holds no key to sign with (supervisor.ts). */
const noKey = new Error("No key for this account is kept in this browser (PUB_K1_5hLq4aBcDeFg…). Sign in again.");

describe("whether the vault is told that this page's record has the app entered as the account", () => {
    it("it is, in a round nobody pressed for, where the record has the app entered as the account", () => {
        expect(tellsVault(back)).toBe(true);
    });
    it("NOT for a round a person pressed for: the vault's page asks them, or takes the note of their press", () => {
        expect(tellsVault(pressed)).toBe(false);
    });
    it("NOT where the record does not have the app entered as the account (the app was logged out of on its own page, is entered as another account, or was never chosen for)", () => {
        expect(tellsVault(stranger)).toBe(false);
        expect(tellsVault({ quiet: false, entered: false })).toBe(false);
    });
});

// (gofractally/psibase#3359, rule 5. What the vault's own page then does with the note is held in dock-round-note.test.ts.)
describe("whether the note is left for the visit to the vault's own page (`leavesNote`)", () => {
    /** What the address says: the dock's own round, and a request of the vault's frame with it. */
    const dockWithRequest = { dock: true, withRequest: true };
    it("in a round nobody pressed for, where the record has the app entered as the account, whatever the address says: as it was", () => {
        expect([leavesNote(back, { dock: false, withRequest: false }), leavesNote(back, { dock: false, withRequest: true })]).toEqual([true, true]);
    });
    it("ALSO in the dock's own round that came with the vault's request, where the record had the dock entered as the account", () => {
        expect(leavesNote(pressed, dockWithRequest)).toBe(true);
    });
    it("NOT in the dock's round without the vault's request, and NOT in another app's round with one: both must hold", () => {
        expect([leavesNote(pressed, { dock: true, withRequest: false }), leavesNote(pressed, { dock: false, withRequest: true }), leavesNote(pressed, { dock: false, withRequest: false })]).toEqual([false, false, false]);
    });
    it("NOT where the record does not have the app entered as the account, in the dock's round with the request or in a round nobody pressed for", () => {
        expect([leavesNote({ quiet: false, entered: false }, dockWithRequest), leavesNote(stranger, dockWithRequest), leavesNote(stranger, { dock: false, withRequest: false })]).toEqual([false, false, false]);
    });
});

// (gofractally/psibase#3413, rule 6. What the vault's own page then does with the note is held in arrival-round-note.test.ts.)
describe("whether the note is left in the round that takes up an arrival (`leavesNote`, rule 6)", () => {
    /** What the page knows of the round: it is not the dock's own, it came with the vault's request, and this load took up an arrival of this account at this app. */
    const arrivalWithRequest = { dock: false, withRequest: true, arrival: true };
    it("it is: the round is not quiet and not the dock's own, the record has the app entered as the account, the round came with the vault's request, and this load took up an arrival of this account at this app", () => {
        // FAULT (the note is left as before #3413: in a round nobody pressed for and in the dock's own, and in no other): red here.
        expect(leavesNote(pressed, arrivalWithRequest)).toBe(true);
    });
    it("NOT without the vault's request: no frame under the app's pages asked for keys to be placed", () => {
        // FAULT (an arrival that was taken up leaves the note whether or not the round came with a request): red here.
        expect(leavesNote(pressed, { dock: false, withRequest: false, arrival: true })).toBe(false);
    });
    it("NOT where this load took up no arrival of this account at this app, with the request all the same: the round is any other a person pressed for", () => {
        // FAULT (a round with the vault's request leaves the note, arrival or none): red here.
        expect([leavesNote(pressed, { dock: false, withRequest: true, arrival: false }), leavesNote(pressed, { dock: false, withRequest: true })]).toEqual([false, false]);
    });
    it("NOT where the record does not have the app entered as the account: the note would say what the record does not", () => {
        // FAULT (an arrival that was taken up leaves the note whatever the record says): red here.
        expect(leavesNote({ quiet: false, entered: false }, arrivalWithRequest)).toBe(false);
    });
});

// (gofractally/psibase#3413. WHICH round it is, the page says from what its load took up: main.ts `begin`, which no test can load.)
describe("the words of the passing screen, while a visit that is signed in already goes on to the app (`passingWords`)", () => {
    it('in the round that takes up an arrival of the account at the app: "One moment", and where it goes. Nobody comes back there: the person signed up a moment ago', () => {
        // FAULT (the screen says "Welcome back" in every round, as before #3413): red here.
        expect(passingWords(true, "home.psibase.localhost")).toEqual(["One moment", "Opening home.psibase.localhost"]);
    });
    it('in any other round: "Welcome back", as ever', () => {
        // FAULT (the screen says "One moment" in every round): red here.
        expect(passingWords(false, "home.psibase.localhost")).toEqual(["Welcome back", "Opening home.psibase.localhost"]);
    });
    it("where the address names no app, no line says where it goes, arrival or none", () => {
        // FAULT (the line is written whether or not a host is named): red here.
        expect([passingWords(true)[1], passingWords(false)[1]]).toEqual(["", ""]);
    });
});

describe("the mark of the vault's note, out of what the vault's frame answered when it was told (`noteMark`)", () => {
    const MARK = "AAECAwQFBgcICQoLDA0ODw";
    it("is the answer's `mark` where that is one: 22 characters of A-Z a-z 0-9 - _", () => {
        expect(noteMark({ mark: MARK })).toBe(MARK);
        expect(noteMark({ mark: "abcdefghijklmnopqrst-_", more: 1 })).toBe("abcdefghijklmnopqrst-_");
    });
    it("is nothing where the answer holds none (a vault that leaves notes without marks answers `{}`), or holds what is not one: the address then says nothing of a note", () => {
        for (const answer of [{}, undefined, null, "", MARK, { mark: undefined }, { mark: null }, { mark: 7 }, { mark: "" }, { mark: MARK.slice(1) }, { mark: `${MARK}A` }, { mark: `${MARK.slice(1)}&` }, { mark: `${MARK.slice(1)}=` }, { mark: `${MARK.slice(1)} ` }, { Mark: MARK }])
            expect(noteMark(answer), JSON.stringify(answer)).toBeUndefined();
    });
});

describe("whether the round goes on although the app's login could not be made", () => {
    it("it does where no key is kept to sign the login with, in a round nobody pressed for, into an app the record has entered as the account, where there is a vault's own page to go by", () => {
        expect(goesOnWithoutLogin(back, true, noKey)).toBe(true);
        expect(goesOnWithoutLogin(back, true, "Error: No key for this account is kept in this browser")).toBe(true);
    });
    it("NOT for another failure: the account is paused, its key was replaced, the network refused, or nothing was said", () => {
        expect(goesOnWithoutLogin(back, true, new Error("The account is frozen."))).toBe(false);
        expect(goesOnWithoutLogin(back, true, new Error("That account is not known to this device."))).toBe(false);
        expect(goesOnWithoutLogin(back, true, undefined)).toBe(false);
    });
    it("NOT for a round a person pressed for: their passkey is asked for, as it was", () => {
        expect(goesOnWithoutLogin(pressed, true, noKey)).toBe(false);
    });
    it("NOT where the record does not have the app entered as the account", () => {
        expect(goesOnWithoutLogin(stranger, true, noKey)).toBe(false);
    });
    it("NOT where the vault's frame here sees the vault's own storage: no key is kept at all, and there is no page of the vault's to go by", () => {
        expect(goesOnWithoutLogin(back, false, noKey)).toBe(false);
    });
    it("a failure is for want of the key by what it says, as an error or as its text", () => {
        expect(forWantOfKey(noKey)).toBe(true);
        expect(forWantOfKey(String(noKey))).toBe(true);
        expect(forWantOfKey(new Error("The account is frozen."))).toBe(false);
        expect(forWantOfKey(undefined)).toBe(false);
    });
});

describe("whether the app's login is taken back where the vault's own page gave the app's pages nothing", () => {
    it("A LOGIN THE ROUND MADE is taken back, in every round", () => {
        for (const round of [back, pressed, stranger]) expect(takesLoginBack(round, "made"), JSON.stringify(round)).toBe(true);
    });
    it("A LOGIN THE ROUND DID NOT MAKE STAYS, in a round nobody pressed for into an app the record has entered as the account: the plugins held the app's session as the account before, or no login was made here", () => {
        expect(takesLoginBack(back, "held")).toBe(false);
        expect(takesLoginBack(back, "none")).toBe(false);
    });
    it("a round a person pressed for is as it was: the app is left with nobody signed in, whatever became of its login", () => {
        expect(takesLoginBack(pressed, "held")).toBe(true);
        expect(takesLoginBack(pressed, "none")).toBe(true);
    });
    it("and so is a quiet round into an app the record does not have entered as the account", () => {
        expect(takesLoginBack(stranger, "held")).toBe(true);
        expect(takesLoginBack(stranger, "none")).toBe(true);
    });
});

describe("whether a round ends at once, back at the page it came from", () => {
    it("it does where nobody pressed for it and this page holds no session of its own: going on would take the passkey", () => {
        expect(goesStraightBack(true, false)).toBe(true);
    });
    it("NOT where the page holds its session: the round goes on, and is sent back only where a question would be needed", () => {
        expect(goesStraightBack(true, true)).toBe(false);
    });
    it("NOT for a round a person pressed for, session or none: the first screen is theirs", () => {
        expect(goesStraightBack(false, false)).toBe(false);
        expect(goesStraightBack(false, true)).toBe(false);
    });
});
