import { describe, expect, it } from "vitest";

import { answerFor } from "./probe-answer";

const record = (device: object) => JSON.stringify(device);
/** The record the supervisor's frame under the dock keeps once its account signed out there: listed, and the dock left. */
const dockLeft = record({ current: "alice", accounts: [{ name: "alice" }], apps: { home: "" } });
// (THE RULE KNOWS NO LIST OF ASKERS: it answers for the name it is given. `second` is this file's own second name,
// and no page's: the rule is by the asker's name, whichever asks.)

describe("the signed-in page's answer: someone who logged out of the asker is not brought back in to it", () => {
    it("says no to the dock in a frame that is kept apart, where the record kept there says the dock was left", () => {
        expect(answerFor("home", { apart: true, guest: false, record: dockLeft, left: false })).toBe(false);
        expect(answerFor("home", { apart: true, guest: true, record: dockLeft, left: false })).toBe(false);
    });

    it("says no to the asker that was left where the sign-in pages' own record is seen, whoever is current", () => {
        expect(answerFor("home", { apart: false, guest: true, record: dockLeft, left: false })).toBe(false);
        expect(answerFor("second", { apart: false, guest: true, record: record({ current: "alice", accounts: [{ name: "alice" }], apps: { second: "" } }), left: false })).toBe(false);
    });

    it("answers another asker by the rest of the rule: the dock that was left says nothing of any other name", () => {
        expect(answerFor("second", { apart: true, guest: false, record: dockLeft, left: false })).toBe(true);
        expect(answerFor("second", { apart: false, guest: true, record: dockLeft, left: false })).toBe(true);
    });
});

describe("the signed-in page's answer in a frame that is kept apart: the sign-in pages' mark is all it has", () => {
    it("says yes where nothing is kept under the record's name", () => {
        expect(answerFor("second", { apart: true, guest: false, record: null, left: false })).toBe(true);
        expect(answerFor("home", { apart: true, guest: false, record: null, left: false })).toBe(true);
    });

    it("says yes where the record kept there names the asker as entered, or cannot be read", () => {
        expect(answerFor("home", { apart: true, guest: false, record: record({ apps: { home: "alice" } }), left: false })).toBe(true);
        expect(answerFor("home", { apart: true, guest: false, record: "{not a record", left: false })).toBe(true);
    });
});

describe("the signed-in page's answer where the sign-in pages' record is seen", () => {
    const signed = record({ current: "alice", accounts: [{ name: "alice" }, { name: "bob", held: false }], apps: { home: "alice" } });

    it("says yes for a session and a current account whose keys are held", () => {
        expect(answerFor("home", { apart: false, guest: true, record: signed, left: false })).toBe(true);
    });

    it("says no with no session of the supervisor's own, whatever the record says", () => {
        expect(answerFor("home", { apart: false, guest: false, record: signed, left: false })).toBe(false);
    });

    it("says no where nobody is current, or the current account's keys are not held", () => {
        expect(answerFor("home", { apart: false, guest: true, record: record({ accounts: [{ name: "alice" }] }), left: false })).toBe(false);
        expect(answerFor("home", { apart: false, guest: true, record: record({ current: "bob", accounts: [{ name: "alice" }, { name: "bob", held: false }] }), left: false })).toBe(false);
        expect(answerFor("home", { apart: false, guest: true, record: record({ current: "carol", accounts: [{ name: "alice" }] }), left: false })).toBe(false);
    });

    it("says no where nothing is kept, or what is kept cannot be read", () => {
        expect(answerFor("home", { apart: false, guest: true, record: null, left: false })).toBe(false);
        expect(answerFor("home", { apart: false, guest: true, record: "{not a record", left: false })).toBe(false);
        expect(answerFor("home", { apart: false, guest: true, record: "null", left: false })).toBe(false);
    });
});

// gofractally/psibase#3405. THE STATE AFTER THE APP WAS ENDED AND STARTED AGAIN: the frame under the dock is kept apart,
// its storage is new (nothing under the record's name), and the sign-in pages' mark still stands. The record that
// said "the dock was left" is gone with the storage; the standing note (../left-list.ts `askerLeft`) is what says it.
// (WHERE THE ASKER IS NOT NOTED THE ANSWER THERE IS YES, as before, and a signed-in browser's quiet entry stays: held
// above, "says yes where nothing is kept under the record's name", for both names.)
describe("the signed-in page's answer where the standing note says the asker was left", () => {
    it("SAYS NO to an asker that is noted as left, in a frame kept apart with nothing under the record's name", () => {
        expect(answerFor("home", { apart: true, guest: false, record: null, left: true })).toBe(false);
    });

    it("BY WHAT IT IS TOLD OF THE ASKER, WHICHEVER NAME ASKS: no for another name that is noted", () => {
        expect(answerFor("second", { apart: true, guest: false, record: null, left: true })).toBe(false);
    });

    it("AND NOT ONLY KEPT APART: no where the sign-in pages' own record is seen and the rest of the rule would say yes", () => {
        expect(answerFor("home", { apart: false, guest: true, record: record({ current: "alice", accounts: [{ name: "alice" }], apps: { home: "alice" } }), left: true })).toBe(false);
    });
});
