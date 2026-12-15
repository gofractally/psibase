// The mark "signed out of the dock" on ONE account of this browser's record (device.ts), and how it is cleared.
import { beforeEach, describe, expect, it } from "vitest";

import { loadDevice, markSignedOut, withSignedOut } from "./device";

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

function loadDeviceOf(record: unknown) {
    keep(record);
    return loadDevice();
}
