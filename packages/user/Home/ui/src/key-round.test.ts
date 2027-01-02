// "THIS DEVICE CANNOT SIGN FOR THE ACCOUNT": the dock leads the person to their passkey and back to the same place
// (key-round.ts; gofractally/psibase#2905; Supervisor DOCK-APPS.md).
//
// THREE THINGS ARE HELD HERE, each by what a hostile app, site or link could otherwise do:
//   a. WHEN THE TAB IS TAKEN WITH NOBODY PRESSING: once for an account in a tab, only while somebody is signed in, the
//      dock's two keepers agree, and the app whose call it was is in front. After that only by the press in the
//      dock's own note.
//   b. WHAT LETS "ONCE" GO: the supervisor's frame saying this device signed a transaction while that account is the
//      one signed in, and nothing else. Not the round, not a page load, not another app in front, not another account
//      in between or signing, not anything a page says. The tab keeps EVERY account it was taken for (a list).
//   c. WHERE THE TAB GOES AND COMES BACK TO: the network's sign-in page, and the dock's own place. Nothing of the
//      frame's word is in the address but the vault's request, in the form of one, and the cause, in one of the
//      supervisor's two words (gofractally/psibase#3359: the sign-in page acts on it however long ago the call failed).
//
// WHAT IS PLAYED: the tab's own storage; for the last group the dock's page as far as the making of the supervisor's
// frame touches it (a document that makes one frame, a window that takes listeners). WHAT IS REAL: the rule and the
// round (`keyLead`, `keyRound`, `roundAddress`), the carrier and its frame's listener (carry.ts `startCarrier`, `startHostFrame`), and the
// keeping of the fragment (kept-fragment.ts). (The tab's storage and the played page are those of the dock's earlier
// test of a round the supervisor's frame asked for.)
//
// NOT HELD HERE: the page's own lines that hand the rule its facts and draw the note (main.ts). The page cannot be
// loaded in a test; a walk on a node shows them.
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { MESSAGE, PROTOCOL, READY, REQUEST, startCarrier, startHostFrame } from "./carry";
import type { Parted } from "./desk";
import { type Keeper, placeForRound, takeFragment } from "./kept-fragment";
import { KEY_MARK, KEY_MARKS, type KeyLead, keepMark, keyLead, keyNote, keyRound, marksOf, roundAddress, signedLetsGo } from "./key-round";

const SUPERVISOR = "https://supervisor.psibase.localhost";
const APP = "https://tokens.psibase.localhost";
const T0 = 1_800_000_000_000;
const ENTER = "rq.A_b~c-9";

// WHO IS SIGNED IN, of both kinds of name (gofractally/psibase#2608): one whose number reads back as the name, and one
// whose number is a hash, by its spelling and by the text of its number. The kinds are checked, not assumed.
const READABLE = "alice1";
const HASHED = "tkbznonku";
const isHashed = (name: string) => accountNumber(name) >= 1n << 63n;
if (isHashed(READABLE) || !isHashed(HASHED)) throw new Error("the names of this test are not of the kinds it says");
const SIGNED_IN = [READABLE, HASHED, accountName(accountNumber(HASHED))];

/** The tab's own storage, played. */
const tab = (): Keeper => {
    const kept = new Map<string, string>();
    return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, value), removeItem: (key) => void kept.delete(key) };
};
/** A storage that takes nothing and says nothing (a browser that keeps none for this page). */
const deaf = (): Keeper => ({ getItem: () => null, setItem: () => undefined, removeItem: () => undefined });
/** One that throws at every touch. */
const broken = (): Keeper => {
    const no = () => {
        throw new Error("no storage");
    };
    return { getItem: no, setItem: no, removeItem: no };
};
/** One that holds `held` under the mark's key and takes nothing new: every read goes on answering that. */
const stuck = (held: string): Keeper => ({ getItem: (key) => (key === KEY_MARK ? held : null), setItem: () => undefined, removeItem: () => undefined });
/** What the mark's key may hold that is NOT a list of accounts (each read as none): the one name of an earlier form, other JSON, a list with something in it that is no name, a list too long, and no JSON at all. */
const NOT_LISTS = ["alice1", '"alice1"', "{}", '{"0":"alice1"}', "null", "7", "[1]", '["alice1",""]', '["alice1",7]', '[["alice1"]]', JSON.stringify(["x".repeat(65)]), JSON.stringify(Array.from({ length: KEY_MARKS + 1 }, (_, i) => `acct${i}`)), "", "["];

/** An address of the sign-in page, as that page reads one: the page, and each thing its query says. */
const read = (address: string) => {
    const url = new URL(address);
    return { page: `${url.origin}${url.pathname}`, ...Object.fromEntries(url.searchParams) };
};
const ROUND = { page: `${SUPERVISOR}/sign-in.html`, app: "home", path: "/@tokens/send?to=bob", refresh: "1", asked: "1" };

type Facts = { who: string | null | undefined; how: Parted; front: string | undefined; here: string; keeper: Keeper | undefined };
/** THE DOCK'S PART, LOADED ONCE in a tab (`keeper`: the tab's storage, which outlives the page). */
const dock = (given: Partial<Facts> = {}) => {
    const facts: Facts = { who: READABLE, how: "agree", front: "tokens", here: "/@tokens/send?to=bob#memo", keeper: tab(), ...given };
    const went: string[] = [];
    /** Each app whose place the round said had changed (the note up over it, or down from it), in turn. */
    const changed: string[] = [];
    const keys = keyRound({
        origin: SUPERVISOR,
        who: () => facts.who,
        how: () => facts.how,
        front: () => facts.front,
        keeper: () => facts.keeper,
        place: () => placeForRound(facts.keeper, facts.here, T0),
        go: (address) => void went.push(address),
        changed: (app) => void changed.push(app),
    });
    return { facts, keys, went, changed, drawn: () => changed.length };
};

afterEach(() => {
    vi.unstubAllGlobals();
});

describe("THE ADDRESS OF THE ROUND (`roundAddress`)", () => {
    it("is the network's sign-in page, for the dock, back to the place given, in the round that mends it, never the quiet one; nothing else is in it", () => {
        expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob"))).toEqual(ROUND);
        expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", ENTER))).toEqual({ ...ROUND, enter: ENTER });
        // (A place with what an address would otherwise read as its own: carried as one value.)
        expect(read(roundAddress(SUPERVISOR, "/@x/a?app=evil&refresh=0&enter=zz"))).toEqual({ ...ROUND, path: "/@x/a?app=evil&refresh=0&enter=zz" });
    });

    it("WHAT IS NO REQUEST OF THE VAULT'S is not passed on as `enter`; the longest that is one goes as it came", () => {
        for (const enter of ["rq 1", "rq/1", "a&refresh=0", "", "x".repeat(513), 7, ["rq"], null, undefined]) expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", enter)), JSON.stringify(enter)).toEqual(ROUND);
        expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", "x".repeat(512)))).toEqual({ ...ROUND, enter: "x".repeat(512) });
    });

    // (gofractally/psibase#3359: the sign-in page knew the cause only from a note it takes for a minute. A press
    // later than that reached a page that knew of none.)
    it("THE CAUSE is in the address, in one of the supervisor's two words, with or without the vault's request", () => {
        expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", undefined, "locked"))).toEqual({ ...ROUND, why: "locked" });
        expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", ENTER, "no-key"))).toEqual({ ...ROUND, enter: ENTER, why: "no-key" });
    });

    it("WHAT IS NEITHER OF THE TWO WORDS is not passed on as the cause", () => {
        for (const why of ["", "replaced", "Locked", "no-key&relogin=bob", "locked ", 7, ["locked"], null, undefined]) expect(read(roundAddress(SUPERVISOR, "/@tokens/send?to=bob", undefined, why)), JSON.stringify(why)).toEqual(ROUND);
    });
});

describe("THE RULE (`keyLead`): what the dock does with the frame's word that this device could not sign", () => {
    const base = { who: READABLE as string | null | undefined, how: "agree" as Parted, front: "tokens" as string | undefined, app: "tokens", marks: [] as string[] };
    const cases: [string, Partial<typeof base>, KeyLead][] = [
        ["somebody is signed in, the keepers agree, the app is in front, and the tab was taken for nobody", {}, "by-itself"],
        ["the tab was taken for OTHER accounts only", { marks: ["bob", "carol"] }, "by-itself"],
        ["the tab was taken for THIS account already", { marks: [READABLE] }, "note"],
        ["the tab was taken for this account, and for others before and since", { marks: ["bob", READABLE, "carol"] }, "note"],
        ["NOBODY is signed in", { who: null }, "nothing"],
        ["nobody, and the tab was taken for accounts before", { who: null, marks: [READABLE, "bob"] }, "nothing"],
        ["the network has not said who is signed in", { who: undefined }, "nothing"],
        ["the supervisor's frame has not said who it runs as", { how: "unknown" }, "nothing"],
        ["this device's supervisor is entered as NOBODY", { how: "nobody" }, "nothing"],
        ["this device's supervisor is entered as ANOTHER account", { how: "another" }, "nothing"],
        ["NO APP is in front (the dock's own page)", { front: undefined }, "nothing"],
        ["ANOTHER APP is in front: the one whose call it was is behind", { front: "chat" }, "nothing"],
        ["behind, and the tab was taken for this account already: no note either", { front: "chat", marks: [READABLE] }, "nothing"],
        ["the keepers differ, and the tab was taken for this account already: no note either", { how: "nobody", marks: [READABLE] }, "nothing"],
    ];
    for (const [what, change, does] of cases) it(`${what}: ${does}`, () => expect(keyLead({ ...base, ...change })).toBe(does));
});

describe("THE MARK OF `ONCE`, kept in the tab", () => {
    it("is THE LIST OF THE ACCOUNTS the tab was taken for, the oldest first, read back; an account kept again is in it once, as its newest; a storage that kept nothing, or none, says so", () => {
        const keeper = tab();
        expect(marksOf(keeper)).toEqual([]);
        expect(keepMark(keeper, READABLE)).toBe(true);
        expect([marksOf(keeper), keeper.getItem(KEY_MARK)]).toEqual([[READABLE], JSON.stringify([READABLE])]);
        expect(keepMark(keeper, "bob")).toBe(true);
        expect(marksOf(keeper)).toEqual([READABLE, "bob"]);
        expect(keepMark(keeper, READABLE)).toBe(true);
        expect(marksOf(keeper)).toEqual(["bob", READABLE]);
        expect([keepMark(deaf(), READABLE), keepMark(broken(), READABLE), keepMark(undefined, READABLE)]).toEqual([false, false, false]);
        expect([marksOf(broken()), marksOf(undefined)]).toEqual([[], []]);
    });

    it(`HOLDS ${KEY_MARKS} ACCOUNTS AT MOST: one more lets THE OLDEST go, which is then an account the tab was not taken for; every other stays`, () => {
        expect(KEY_MARKS).toBe(16);
        const keeper = tab();
        const names = Array.from({ length: KEY_MARKS + 1 }, (_, i) => `acct${i}`);
        for (const name of names.slice(0, KEY_MARKS)) keepMark(keeper, name);
        expect(marksOf(keeper)).toEqual(names.slice(0, KEY_MARKS));
        expect(keepMark(keeper, names[KEY_MARKS])).toBe(true);
        expect(marksOf(keeper)).toEqual(names.slice(1));
        const lead = (who: string) => keyLead({ who, how: "agree", front: "tokens", app: "tokens", marks: marksOf(keeper) });
        expect([lead(names[0]), lead(names[1]), lead(names[KEY_MARKS])]).toEqual(["by-itself", "note", "note"]);
    });

    it("WHAT THE KEY HOLDS THAT IS NOT SUCH A LIST IS READ AS NONE", () => {
        for (const held of NOT_LISTS) {
            const keeper = tab();
            keeper.setItem(KEY_MARK, held);
            expect(marksOf(keeper), JSON.stringify(held)).toEqual([]);
        }
    });

    it("WHAT IS NO NAME (empty, or longer than a name is) IS NOT KEPT AS ONE, and the list is as it was", () => {
        const keeper = tab();
        keepMark(keeper, READABLE);
        expect([keepMark(keeper, ""), keepMark(keeper, "x".repeat(65))]).toEqual([false, false]);
        // (And the list is as it was: a name that is none did not spoil it.)
        expect(marksOf(keeper)).toEqual([READABLE]);
    });

    it("IS LET GO BY THE FRAME'S WORD THAT THIS DEVICE SIGNED, only where that is the dock's account's doing, and ONLY THAT ACCOUNT'S: the others' marks stay", () => {
        const keeper = tab();
        for (const name of [READABLE, "bob", "carol"]) keepMark(keeper, name);
        // (Nobody signed in, the network has not said, or this device's supervisor is not the dock's account's: the transaction was not this account's.)
        expect([signedLetsGo(keeper, null, "agree"), signedLetsGo(keeper, undefined, "agree"), signedLetsGo(keeper, READABLE, "nobody"), signedLetsGo(keeper, READABLE, "another"), signedLetsGo(keeper, READABLE, "unknown")]).toEqual([false, false, false, false, false]);
        expect(marksOf(keeper)).toEqual([READABLE, "bob", "carol"]);
        expect(signedLetsGo(keeper, "bob", "agree")).toBe(true);
        expect(marksOf(keeper)).toEqual([READABLE, "carol"]);
        // (Signed as an account the tab was not taken for: true, there was none; the others' stay.)
        expect(signedLetsGo(keeper, "dave", "agree")).toBe(true);
        expect(marksOf(keeper)).toEqual([READABLE, "carol"]);
        signedLetsGo(keeper, READABLE, "agree");
        signedLetsGo(keeper, "carol", "agree");
        // (The last one let go: nothing is left under the key.)
        expect([marksOf(keeper), keeper.getItem(KEY_MARK)]).toEqual([[], null]);
        expect([signedLetsGo(broken(), READABLE, "agree"), signedLetsGo(undefined, READABLE, "agree")]).toEqual([true, true]);
    });

    it("THE WORD COMES WITH EVERY SIGNED TRANSACTION: where the account has no mark, nothing is written in the tab for it", () => {
        const kept = tab();
        keepMark(kept, "bob");
        let writes = 0;
        const counted: Keeper = { getItem: (key) => kept.getItem(key), setItem: (key, value) => (++writes, kept.setItem(key, value)), removeItem: (key) => (++writes, kept.removeItem(key)) };
        for (let i = 0; i < 3; ++i) signedLetsGo(counted, READABLE, "agree");
        expect([writes, marksOf(kept)]).toEqual([0, ["bob"]]);
        signedLetsGo(counted, "bob", "agree");
        expect(writes).toBe(1);
    });
});

describe("THE DOCK'S NOTE", () => {
    it("says the reason in the supervisor's two cases, naming the account only where the key is what is missing, and has ONE press", () => {
        expect(keyNote(HASHED, "locked")).toEqual({ said: "Your vault is locked on this device.", press: "Use your passkey" });
        expect(keyNote(HASHED, "no-key")).toEqual({ said: `This device has no key for ${HASHED}.`, press: "Use your passkey" });
    });
});

describe("a. THE TAB IS TAKEN WITH NOBODY PRESSING ONCE FOR AN ACCOUNT IN A TAB; after that only the press in the dock's note takes it", () => {
    for (const who of SIGNED_IN)
        for (const [why, enter, round] of [
            ["locked", undefined, { ...ROUND, why: "locked" }],
            ["no-key", undefined, { ...ROUND, why: "no-key" }],
            ["no-key", ENTER, { ...ROUND, enter: ENTER, why: "no-key" }],
        ] as const)
            it(`signed in as ${who}, ${why}${enter ? " with the vault's request" : ""}: taken once, to the round, which says the cause, back to the dock's own place without its fragment; then the note with the reason, and its press makes the same round`, () => {
                const keeper = tab();
                const first = dock({ who, keeper });
                first.keys.heard({ why, app: "tokens", ...(enter ? { enter } : {}) });
                expect(first.went.map(read)).toEqual([round]);
                expect(first.keys.note()).toBeUndefined();
                // (The fragment is not in the address: it is kept for the way back to exactly that place.)
                expect(takeFragment(keeper, "/@tokens/send?to=bob", T0 + 1000)).toBe("#memo");
                // (Said again while the tab is leaving, as the frame says it for each call that failed: the tab is sent once.)
                first.keys.heard({ why, app: "tokens" });
                expect([first.went.length, first.keys.note(), first.drawn()]).toEqual([1, undefined, 0]);
                // THE TAB IS BACK (the page loaded anew, the same tab), and a call is refused again.
                const back = dock({ who, keeper });
                back.keys.heard({ why, app: "tokens", ...(enter ? { enter } : {}) });
                expect(back.went).toEqual([]);
                expect([back.keys.note(), back.changed]).toEqual([{ app: "tokens", why }, ["tokens"]]);
                back.keys.press();
                expect(back.went.map(read)).toEqual([round]);
                // (Pressed twice: the tab is leaving.)
                back.keys.press();
                expect(back.went).toHaveLength(1);
            });

    it("NOT FOR NOBODY, not while the keepers differ, not for an app behind another, not at the dock's own page: nobody is taken, no note is up, nothing is kept in the tab", () => {
        for (const given of [{ who: null }, { who: undefined }, { how: "unknown" }, { how: "nobody" }, { how: "another" }, { front: "chat" }, { front: undefined }] as Partial<Facts>[]) {
            const d = dock(given);
            d.keys.heard({ why: "locked", app: "tokens", enter: ENTER });
            expect([d.went, d.keys.note(), d.drawn(), marksOf(d.facts.keeper)], JSON.stringify(given)).toEqual([[], undefined, 0, []]);
        }
    });

    it("A TAB THAT KEEPS NOTHING is taken by nobody's word but the person's: the note at once, and its press makes the round", () => {
        for (const keeper of [deaf(), broken(), undefined]) {
            const d = dock({ keeper });
            d.keys.heard({ why: "no-key", app: "tokens" });
            expect([d.went, d.keys.note()]).toEqual([[], { app: "tokens", why: "no-key" }]);
            d.keys.press();
            expect(d.went.map(read)).toEqual([{ ...ROUND, why: "no-key" }]);
        }
    });

    it("WHAT THE TAB HOLDS UNDER THE KEY IS NOT A LIST OF ACCOUNTS: read as none, and the tab is taken by itself ONLY where a list could be written in its place and read back; where it could not, the note", () => {
        for (const held of NOT_LISTS) {
            // (A tab that goes on answering what it held, whatever is written.)
            const d = dock({ keeper: stuck(held) });
            d.keys.heard({ why: "locked", app: "tokens" });
            expect([d.went, d.keys.note()], JSON.stringify(held)).toEqual([[], { app: "tokens", why: "locked" }]);
            // (A tab that takes what is written: the list stands in its place, and the tab is taken, once.)
            const keeper = tab();
            keeper.setItem(KEY_MARK, held);
            const w = dock({ keeper });
            w.keys.heard({ why: "locked", app: "tokens" });
            expect([w.went.map(read), marksOf(keeper)], JSON.stringify(held)).toEqual([[{ ...ROUND, why: "locked" }], [READABLE]]);
        }
    });

    it("THE PRESS IS ONLY THE NOTE'S: with no note up, with the app it is over not in front, or with nobody signed in, it takes nobody anywhere", () => {
        const none = dock();
        none.keys.press();
        expect(none.went).toEqual([]);
        const keeper = tab();
        keepMark(keeper, READABLE);
        const d = dock({ keeper });
        d.keys.heard({ why: "locked", app: "tokens" });
        d.facts.front = "chat";
        d.keys.press();
        d.facts.front = "tokens";
        d.facts.who = null;
        d.keys.press();
        expect(d.went).toEqual([]);
        d.facts.who = READABLE;
        d.keys.press();
        expect(d.went.map(read)).toEqual([{ ...ROUND, why: "locked" }]);
    });

    // (gofractally/psibase#3359. The press may come long after the call that failed: the cause goes with it.)
    it("THE PRESS SAYS THE CAUSE THE NOTE SAYS: the one the frame said last for the app in front, with the vault's request it said then", () => {
        const keeper = tab();
        keepMark(keeper, READABLE);
        const d = dock({ keeper });
        d.keys.heard({ why: "locked", app: "tokens", enter: ENTER });
        d.keys.heard({ why: "no-key", app: "tokens" });
        expect(d.keys.note()).toEqual({ app: "tokens", why: "no-key" });
        d.keys.press();
        expect(d.went.map(read)).toEqual([{ ...ROUND, why: "no-key" }]);
    });

    it("THE ROUND LEFT BY BACK, in a browser that kept the page: shown again as it was while leaving, what fails next is heard again, and is the note (the tab was taken once)", () => {
        const keeper = tab();
        keepMark(keeper, "bob");
        const d = dock({ keeper });
        // (The tab was taken for another account: by itself, for this one.)
        d.keys.heard({ why: "locked", app: "tokens" });
        expect([d.went.length, marksOf(keeper)]).toEqual([1, ["bob", READABLE]]);
        d.keys.shown();
        d.keys.heard({ why: "locked", app: "tokens" });
        expect([d.went.length, d.keys.note()]).toEqual([1, { app: "tokens", why: "locked" }]);
        // (And its press takes the tab: it is no longer "leaving".)
        d.keys.press();
        expect(d.went).toHaveLength(2);
    });
});

describe("b. WHAT LETS `ONCE` GO: the frame's word that this device signed, and nothing else", () => {
    /** A tab taken once for the account, back at the place: the next refusal is the note. */
    const takenOnce = (given: Partial<Facts> = {}) => {
        const keeper = tab();
        const first = dock({ keeper, ...given });
        first.keys.heard({ why: "no-key", app: "tokens" });
        expect(first.went).toHaveLength(1);
        return keeper;
    };

    it("NOT THE ROUND ITSELF, NOT A PAGE LOAD: back in the tab, however often the page is loaded, the next refusal is the note", () => {
        const keeper = takenOnce();
        expect(marksOf(keeper)).toEqual([READABLE]);
        for (let load = 0; load < 3; ++load) {
            const d = dock({ keeper });
            d.keys.forget();
            d.keys.shown();
            d.keys.heard({ why: "no-key", app: "tokens" });
            expect([d.went, d.keys.note()], `load ${load}`).toEqual([[], { app: "tokens", why: "no-key" }]);
        }
    });

    it("NOT ANOTHER APP IN FRONT: the mark is the account's, so a refusal in a second app's page is the note too; and coming back to the first changes nothing", () => {
        const keeper = takenOnce();
        const d = dock({ keeper, front: "chat" });
        d.keys.heard({ why: "locked", app: "chat" });
        expect([d.went, d.keys.note()]).toEqual([[], { app: "chat", why: "locked" }]);
        d.facts.front = "tokens";
        d.keys.heard({ why: "no-key", app: "tokens" });
        expect([d.went, d.keys.note(), marksOf(keeper)]).toEqual([[], { app: "tokens", why: "no-key" }, [READABLE]]);
        // (ONE note: the app it was over before has its place back, and the dock is told of each place that changed.)
        expect(d.changed).toEqual(["chat", "chat", "tokens"]);
    });

    it("NOT A REFUSED OR ABANDONED ROUND, pressed for or not: after any number of them the next refusal is still the note", () => {
        const keeper = takenOnce();
        for (let round = 0; round < 3; ++round) {
            const d = dock({ keeper });
            d.keys.heard({ why: "no-key", app: "tokens" });
            d.keys.press();
            expect([d.went.length, marksOf(keeper)], `round ${round}`).toEqual([1, [READABLE]]);
        }
        const d = dock({ keeper });
        d.keys.heard({ why: "no-key", app: "tokens" });
        expect(d.went).toEqual([]);
    });

    it("THE FRAME SAYS THIS DEVICE SIGNED (`why` \"\"): the note comes down and the mark is let go, so that a later refusal takes the tab once more", () => {
        const keeper = takenOnce();
        const d = dock({ keeper });
        d.keys.heard({ why: "no-key", app: "tokens" });
        expect(d.keys.note()).toEqual({ app: "tokens", why: "no-key" });
        d.keys.heard({ why: "", app: "tokens" });
        expect([d.keys.note(), marksOf(keeper), d.changed, d.went]).toEqual([undefined, [], ["tokens", "tokens"], []]);
        d.keys.heard({ why: "locked", app: "tokens" });
        expect([d.went.map(read), marksOf(keeper)]).toEqual([[{ ...ROUND, why: "locked" }], [READABLE]]);
    });

    it("HEARD WITH EVERY SIGNED TRANSACTION, however often: with no note up and no mark of the account nothing is drawn, nobody is moved, and the next refusal takes the tab once as the first did", () => {
        const d = dock();
        for (let i = 0; i < 5; ++i) d.keys.heard({ why: "", app: "tokens" });
        expect([d.went, d.keys.note(), d.drawn(), marksOf(d.facts.keeper)]).toEqual([[], undefined, 0, []]);
        d.keys.heard({ why: "locked", app: "tokens" });
        expect(d.went.map(read)).toEqual([{ ...ROUND, why: "locked" }]);
    });

    it("SAID OF A PAGE BEHIND ANOTHER it lets go all the same (it is the frame's word of the account, not a page's); said while the keepers differ, or for nobody, it lets nothing go", () => {
        const keeper = takenOnce();
        const behind = dock({ keeper, front: "chat" });
        behind.keys.heard({ why: "", app: "tokens" });
        expect(marksOf(keeper)).toEqual([]);
        for (const given of [{ how: "nobody" }, { how: "another" }, { how: "unknown" }, { who: null }] as Partial<Facts>[]) {
            const kept = takenOnce();
            const d = dock({ keeper: kept });
            d.keys.heard({ why: "locked", app: "tokens" });
            Object.assign(d.facts, given);
            d.keys.heard({ why: "", app: "tokens" });
            expect([marksOf(kept), d.keys.note()], JSON.stringify(given)).toEqual([[READABLE], { app: "tokens", why: "locked" }]);
        }
    });

    it("NOT ANOTHER ACCOUNT IN BETWEEN: taken for one account, the dock starts again as a second and the tab is taken for that one, then as the first again: the first's next refusal is THE NOTE, and nobody is moved", () => {
        const keeper = takenOnce();
        const d = dock({ keeper });
        d.keys.heard({ why: "locked", app: "tokens" });
        d.keys.forget();
        d.facts.who = "bob";
        // (No note is up for the second account, and the first's mark stands.)
        expect([d.keys.note(), marksOf(keeper)]).toEqual([undefined, [READABLE]]);
        // (For the second account the tab was not taken: once, for it. Both are kept.)
        d.keys.heard({ why: "locked", app: "tokens" });
        expect([d.went.map(read), marksOf(keeper)]).toEqual([[{ ...ROUND, why: "locked" }], [READABLE, "bob"]]);
        // BACK AS THE FIRST ACCOUNT (the page loaded anew, the same tab), with nothing signed since.
        const first = dock({ keeper });
        first.keys.heard({ why: "locked", app: "tokens" });
        expect([first.went, first.keys.note()]).toEqual([[], { app: "tokens", why: "locked" }]);
        // (And the second's next refusal is the note as well.)
        const second = dock({ keeper, who: "bob" });
        second.keys.heard({ why: "no-key", app: "tokens" });
        expect([second.went, second.keys.note()]).toEqual([[], { app: "tokens", why: "no-key" }]);
    });

    it("NOT ANOTHER ACCOUNT SIGNING: signed as the second account lets go the second's mark and LEAVES THE FIRST'S; back as the first, the next refusal is still the note", () => {
        const keeper = takenOnce();
        const asSecond = dock({ keeper, who: "bob" });
        asSecond.keys.heard({ why: "no-key", app: "tokens" });
        expect([asSecond.went.length, marksOf(keeper)]).toEqual([1, [READABLE, "bob"]]);
        // (Back from the round as the second account, which then signs a transaction.)
        const signed = dock({ keeper, who: "bob" });
        signed.keys.heard({ why: "", app: "tokens" });
        expect(marksOf(keeper)).toEqual([READABLE]);
        const asFirst = dock({ keeper });
        asFirst.keys.heard({ why: "no-key", app: "tokens" });
        expect([asFirst.went, asFirst.keys.note()]).toEqual([[], { app: "tokens", why: "no-key" }]);
        // (The second, having signed since, is taken once more.)
        const secondAgain = dock({ keeper, who: "bob" });
        secondAgain.keys.heard({ why: "locked", app: "tokens" });
        expect(secondAgain.went.map(read)).toEqual([{ ...ROUND, why: "locked" }]);
    });
});

describe("c. WHERE THE TAB GOES: nothing of the frame's word is in the address but the vault's request and the cause", () => {
    it("THE PLACE IS THE DOCK'S OWN, whichever app the word names and whatever it holds beside", () => {
        const d = dock({ front: "evil", here: "/@evil/x?y=1#frag" });
        d.keys.heard({ why: "no-key", app: "evil", enter: ENTER, ...({ path: "/@tokens/send?to=mallory", place: "https://elsewhere.example/", return: "https://elsewhere.example/", session: 9, account: "mallory", relogin: "mallory" } as object) });
        expect(d.went.map(read)).toEqual([{ ...ROUND, path: "/@evil/x?y=1", enter: ENTER, why: "no-key" }]);
        expect(d.went[0]).not.toContain("elsewhere");
        expect(d.went[0]).not.toContain("mallory");
    });
});

describe("WHO IS HEARD: the frame the dock made, by its window and its origin; and no page is told", () => {
    /** THE DOCK'S PAGE, LOADED ONCE: the one frame of the supervisor's host is made in it, and the round hears what the carrier hears. */
    const page = (given: Partial<Facts> = {}) => {
        const d = dock(given);
        const host = { postMessage: vi.fn() };
        const frame = { id: "", dataset: {} as Record<string, string>, src: "", hidden: false, title: "", contentWindow: host };
        const listeners: ((event: object) => void)[] = [];
        vi.stubGlobal("document", { createElement: () => frame, body: { append: () => undefined } });
        vi.stubGlobal("window", { addEventListener: (type: string, hear: (event: object) => void) => void (type === "message" && listeners.push(hear)) });
        const told: unknown[] = [];
        const carry = startCarrier(startHostFrame(SUPERVISOR), {
            tell: (id, message) => void told.push([id, message]),
            who: () => d.facts.who ?? null,
            present: () => undefined,
            dismiss: () => undefined,
            serves: () => true,
            asks: () => true,
            parted: () => false,
            device: () => undefined,
            unpublished: () => undefined,
            keyNeeded: (said) => d.keys.heard(said),
        });
        const say = (data: unknown, from: { source?: object | null; origin?: string } = {}) => {
            for (const hear of listeners) hear({ data, source: "source" in from ? from.source : host, origin: from.origin ?? SUPERVISOR });
        };
        say({ type: READY, protocol: PROTOCOL, answers: [] });
        carry.from(3, "tokens", { type: REQUEST, channel: "c1", action: "open" });
        return { ...d, say, told, carry, posted: host.postMessage };
    };
    const WORD = { type: MESSAGE, channel: "tokens:3:c1", payload: { kind: "dock-key-needed", session: 3, why: "no-key", enter: ENTER } };

    it("THE HOST'S ANSWER, THEN ITS WORD: the page is told the answer word for word and nothing of the word; the tab is taken once", () => {
        const p = page();
        const answer = { kind: "reply", id: 5, ok: false, source: "host", code: "key-needed", message: `Not sent. Use your passkey for ${READABLE} on this device, then do it again.` };
        p.say({ type: MESSAGE, channel: "tokens:3:c1", payload: answer });
        p.say(WORD);
        expect(p.told).toEqual([[3, { type: MESSAGE, channel: "c1", payload: answer }]]);
        expect(p.went.map(read)).toEqual([{ ...ROUND, enter: ENTER, why: "no-key" }]);
    });

    it("THE SAME WORD FROM AN APP'S FRAME, from that frame's window under another origin, from another window at the supervisor's origin, or from no window, takes nobody and lets nothing go; the dock's own frame is heard after each", () => {
        const others: [string, { source?: object | null; origin?: string }][] = [
            ["an app's frame at the app's origin", { source: { postMessage: () => undefined }, origin: APP }],
            ["another window that says it is at the supervisor's origin", { source: { postMessage: () => undefined }, origin: SUPERVISOR }],
            ["the frame's own window, reported under another origin", { origin: APP }],
            ["no window", { source: null, origin: SUPERVISOR }],
        ];
        for (const [what, from] of others) {
            const keeper = tab();
            keepMark(keeper, READABLE);
            const p = page({ keeper });
            // (Neither the refusal nor the word that would let the mark go.)
            p.say(WORD, from);
            p.say({ ...WORD, payload: { kind: "dock-key-needed", session: 3, why: "" } }, from);
            expect([p.went, p.keys.note(), marksOf(keeper), p.told], what).toEqual([[], undefined, [READABLE], []]);
            p.say(WORD);
            expect(p.keys.note(), what).toEqual({ app: "tokens", why: "no-key" });
        }
    });

    it("WHAT A PAGE ASKS THE DOCK IN THOSE WORDS is carried to nobody: not to the supervisor, not to the round", () => {
        const keeper = tab();
        keepMark(keeper, READABLE);
        const p = page({ keeper });
        const before = p.posted.mock.calls.length;
        p.carry.from(3, "tokens", { type: REQUEST, channel: "c1", action: "dock-key-needed", why: "", session: 3 });
        p.carry.from(3, "tokens", { type: MESSAGE, channel: "c1", payload: { kind: "dock-key-needed", session: 3, why: "" } });
        p.carry.from(3, "tokens", { type: MESSAGE, channel: "tokens:3:c1", payload: { kind: "dock-key-needed", session: 3, why: "locked" } });
        expect([p.went, p.keys.note(), marksOf(keeper), p.told, p.posted.mock.calls.length - before]).toEqual([[], undefined, [READABLE], [], 0]);
    });
});
