// The mark "signed out of the dock" on ONE account of this browser's record (device.ts), and how it is cleared.
import { beforeEach, describe, expect, it } from "vitest";

import { appsEnteredAs, loadDevice, markSignedOut, signedOutHere, withSignedOut } from "./device";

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
