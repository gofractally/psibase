// The mark "signed out of the dock" on ONE account of this browser's record (device.ts), and how it is cleared.
import { beforeEach, describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { noteSignedOut, takeSignedOut } from "../left-list";
import { appsEnteredAs, loadDevice, markSignedOut, sameAccount, signedOutHere, withSignedOut } from "./device";

/** A name that is stored hashed (its code does not fit the number), and the other way it is written: the text of its number. */
const HASHED = "zzyzx-quartz-vortex-9917";
const HASHED_TEXT = accountName(accountNumber(HASHED));

const KEY = "psibase.accounts.v1";
const keep = (record: unknown) => window.localStorage.setItem(KEY, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(KEY) ?? "{}");

const two = () => ({
    current: "alice1",
    accounts: [
        { name: "alice1", sequence: 0, credentialId: "aa" },
        { name: "bobby2", sequence: 0, credentialId: "bb", held: false },
    ],
    apps: { home: "alice1" },
});

describe("the mark of an account that signed out of the dock", () => {
    beforeEach(() => window.localStorage.clear());

    it("is put on that ONE account; the other account, who is current, and the apps are as they were", () => {
        keep(two());
        markSignedOut("alice1", true);
        const expected = two();
        (expected.accounts[0] as Record<string, unknown>).signedOut = true;
        expect(kept()).toEqual(expected);
        expect(loadDevice().accounts.map((a) => a.signedOut)).toEqual([true, undefined]);
    });

    it("is taken away again by a log-in, leaving no trace and nothing else changed", () => {
        keep(two());
        markSignedOut("alice1", true);
        markSignedOut("bobby2", true);
        markSignedOut("alice1", false);
        const expected = two();
        (expected.accounts[1] as Record<string, unknown>).signedOut = true;
        expect(kept()).toEqual(expected);
        expect("signedOut" in kept().accounts[0]).toBe(false);
    });

    it("IS WHAT THE FRAME ASKS BEFORE IT TAKES ANYTHING UP (`signedOutHere`): true for that account only, false again after a log-in, false for a name not listed", () => {
        keep(two());
        expect([signedOutHere("alice1"), signedOutHere("bobby2")]).toEqual([false, false]);
        markSignedOut("alice1", true);
        expect([signedOutHere("alice1"), signedOutHere("bobby2"), signedOutHere("carol3")]).toEqual([true, false, false]);
        markSignedOut("alice1", false);
        expect(signedOutHere("alice1")).toBe(false);
    });

    it("is not `held === false`: an account that signed out keeps what the record says of its key", () => {
        const record = withSignedOut(loadDeviceOf(two()), "alice1", true);
        expect(record.accounts[0].held).toBeUndefined();
        expect(withSignedOut(record, "bobby2", true).accounts[1].held).toBe(false);
    });

    it("adds no account: a name this browser does not list is not written", () => {
        keep(two());
        markSignedOut("carol3", true);
        expect(kept()).toEqual(two());
    });
});

// THE NOTE OF A SIGN-OUT IS DROPPED BY A LOG-IN (../left-list.ts `forgetSignedOut`): the frame under the dock's page
// notes every sign-out of the dock, and a page that was open before can log the account in again while the note stands.
describe("an account that is logged in to again is no longer noted as signed out", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    it("the note of THAT account is dropped with its mark, and another account's note stays", () => {
        keep(two());
        markSignedOut("alice1", true);
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
        markSignedOut("alice1", false);
        expect(signedOutHere("alice1")).toBe(false);
        expect(takeSignedOut()).toEqual(["bobby2"]);
    });

    it("ALSO WHERE THE RECORD HAS NO MARK TO REMOVE (kept apart from the frame that signed it out, this page never took the note up), and where the record does not list the account at all", () => {
        keep(two());
        noteSignedOut("alice1");
        noteSignedOut("carol3");
        markSignedOut("alice1", false);
        markSignedOut("carol3", false);
        expect(takeSignedOut()).toEqual([]);
        expect(kept()).toEqual(two());
    });

    it("MARKING AN ACCOUNT AS SIGNED OUT DROPS NO NOTE: only the log-in does", () => {
        keep(two());
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
        markSignedOut("alice1", true);
        expect(new Set(takeSignedOut())).toEqual(new Set(["alice1", "bobby2"]));
    });
});

// BY THE ACCOUNT'S NUMBER (`sameAccount`). The note names an account as the frame knew it; the record may name the
// same account the other way a hashed name is written. Each case is held for a readable name and for a hashed one.
describe("accounts are told apart by their number, not by their text", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    it("the two ways a hashed name is written are one account; a readable name is itself only; what names no account equals nothing, itself included", () => {
        expect(HASHED_TEXT).toMatch(/^#[a-z2-7]{13}$/);
        expect(sameAccount(HASHED, HASHED_TEXT)).toBe(true);
        expect(sameAccount(HASHED_TEXT, HASHED)).toBe(true);
        expect(sameAccount(HASHED, HASHED)).toBe(true);
        expect(sameAccount("alice1", "alice1")).toBe(true);
        expect(sameAccount("alice1", "alice")).toBe(false);
        expect(sameAccount("alice1", HASHED_TEXT)).toBe(false);
        for (const nobody of ["", "Not A Name", "#", undefined, null, 7]) {
            expect(sameAccount(nobody, nobody), String(nobody)).toBe(false);
            expect(sameAccount(nobody, "alice1"), String(nobody)).toBe(false);
            expect(sameAccount("alice1", nobody), String(nobody)).toBe(false);
        }
    });

    for (const [kind, noted, recorded] of [
        ["a readable name", "alice1", "alice1"],
        ["a hashed name, written the same way in both", HASHED, HASHED],
        ["a hashed name the record writes as the text of its number", HASHED, HASHED_TEXT],
        ["a hashed name the record spells and the asker writes as the text of its number", HASHED_TEXT, HASHED],
    ] as const) {
        it(`${kind}: the apps the record says are entered as it are found, it is marked in the record UNDER THE RECORD'S OWN TEXT, and the log-in takes the mark away`, () => {
            const record = () => ({ current: "bobby2", accounts: [{ name: recorded, sequence: 0 }, { name: "bobby2", sequence: 0 }], apps: { home: recorded, chat: recorded, tokens: "bobby2", www: "" } });
            keep(record());
            expect(new Set(appsEnteredAs(noted))).toEqual(new Set(["home", "chat"]));
            expect(appsEnteredAs("bobby2")).toEqual(["tokens"]);
            markSignedOut(noted, true);
            const marked = record();
            (marked.accounts[0] as Record<string, unknown>).signedOut = true;
            expect(kept()).toEqual(marked);
            markSignedOut(noted, false);
            expect(kept()).toEqual(record());
        });
    }

    it("an app that was left (the empty name) and an entry that is no text are nobody's: found for no account, the hashed one included", () => {
        keep({ ...two(), apps: { www: "", odd: 7, home: "alice1" } });
        for (const account of ["", HASHED, HASHED_TEXT, "bobby2"]) expect(appsEnteredAs(account), account).toEqual([]);
    });
});

describe("the apps this browser's record says are entered as an account", () => {
    beforeEach(() => window.localStorage.clear());

    it("are those whose entry is that account: not another account's, not one that was left, and none for no account or no record", () => {
        keep({ ...two(), apps: { home: "alice1", chat: "alice1", tokens: "bobby2", www: "" } });
        expect(appsEnteredAs("alice1")).toEqual(["home", "chat"]);
        expect(appsEnteredAs("bobby2")).toEqual(["tokens"]);
        expect(appsEnteredAs("carol3")).toEqual([]);
        expect(appsEnteredAs("")).toEqual([]);
        window.localStorage.clear();
        expect(appsEnteredAs("alice1")).toEqual([]);
    });
});

function loadDeviceOf(record: unknown) {
    keep(record);
    return loadDevice();
}
