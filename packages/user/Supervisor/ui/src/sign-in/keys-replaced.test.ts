// THE ONE MEANING OF "REPLACED" (device.ts `keysReplaced`, `keptKeyReplaced`; gofractally/psibase#3369): the two
// numbers this browser's record has an account's key made with are not the two the account's key record names now.
// The accounts' check before they are offered (`recheckDevice`) and the page an app sent the visitor straight back
// to (once-more.ts `sentBack`) decide it by the same function, and are held to the same answers here.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type DeviceEntry, type KeysNow, fetchRecord, keptKeyReplaced, keysReplaced, loadDevice, recheckDevice } from "./device";
import { keyKeptNow, onceMore, refusedWords, sentBack } from "./once-more";

/** The account's key record as the network names it now. */
const now = (owner: unknown, active: unknown): KeysNow => ({ owner: { seq: owner }, active: { seq: active } });

describe("the two numbers a key was made with, against the two the account's key record names now", () => {
    it("THE SAME TWO: not replaced", () => {
        expect(keysReplaced({ ownerSeq: "2", activeSeq: "5" }, now(2n, 5n))).toBe(false);
    });
    it("THE SIGNING KEY'S NUMBER IS ANOTHER (it was replaced, as when other devices are signed out): replaced", () => {
        expect(keysReplaced({ ownerSeq: "0", activeSeq: "0" }, now(0n, 1n))).toBe(true);
    });
    it("THE OWNER KEY'S NUMBER IS ANOTHER and the signing key's the same (the account was recovered: its signing key is the first again): replaced", () => {
        expect(keysReplaced({ ownerSeq: "0", activeSeq: "0" }, now(1n, 0n))).toBe(true);
    });
    it("AS TEXT: a number this browser's record kept as a number is its text", () => {
        expect(keysReplaced({ ownerSeq: 0, activeSeq: 3 } as never, now("0", "3"))).toBe(false);
    });
});

describe("whether the key the vault keeps for an account is one the account no longer has", () => {
    const accounts: Pick<DeviceEntry, "name" | "ownerSeq" | "activeSeq" | "source">[] = [
        { name: "alice1", ownerSeq: "0", activeSeq: "0" },
        { name: "bobby2", ownerSeq: "0", activeSeq: "4" },
        { name: "frank6", ownerSeq: "0", activeSeq: "0", source: "imported" },
    ];
    it("the vault keeps a key, this browser's record has the account, and the numbers are others: replaced", () => {
        expect(keptKeyReplaced(true, accounts, "alice1", now(0n, 1n))).toBe(true);
    });
    it("the same numbers: the kept key is the account's", () => {
        expect(keptKeyReplaced(true, accounts, "alice1", now(0n, 0n))).toBe(false);
    });
    it('THE VAULT KEEPS NOTHING: that is "no key", not "replaced", whatever the numbers', () => {
        expect(keptKeyReplaced(false, accounts, "alice1", now(0n, 1n))).toBe(false);
    });
    it('THE VAULT COULD NOT BE ASKED: not "replaced" either, whatever the numbers', () => {
        expect(keptKeyReplaced(undefined, accounts, "alice1", now(0n, 1n))).toBe(false);
    });
    it('THE KEY RECORD COULD NOT BE READ, or there is none: the page cannot say, and does not say "replaced"', () => {
        expect(keptKeyReplaced(true, accounts, "alice1", undefined)).toBe(false);
    });
    it('THIS BROWSER\'S RECORD DOES NOT HAVE THE ACCOUNT: the page cannot say, and does not say "replaced"', () => {
        expect(keptKeyReplaced(true, accounts, "carol3", now(0n, 1n))).toBe(false);
    });
    it("THE ACCOUNT'S OWN ENTRY IS THE ONE READ: another account's numbers say nothing of it", () => {
        expect(keptKeyReplaced(true, accounts, "bobby2", now(0n, 4n))).toBe(false);
    });
    it('THE KEPT KEY WAS BROUGHT IN, not made from the two numbers (the owner key was changed since; the pasted key still signs): the page cannot say, and does not say "replaced"', () => {
        expect(keptKeyReplaced(true, accounts, "frank6", now(1n, 0n))).toBe(false);
    });
});

describe("from the record to what the page does: a kept key that was replaced, at an app that sent the visitor straight back", () => {
    const accounts = [{ name: "alice1", ownerSeq: "0", activeSeq: "0" }];
    const replaced = () => keptKeyReplaced(true, accounts, "alice1", now(0n, 1n));
    it("THE SCREEN THAT SAYS SO, at the first arrival", () => {
        expect(sentBack(false, true, replaced())).toBe("replaced");
    });
    it("and at the arrival after a try", () => {
        expect(sentBack(true, true, replaced())).toBe("replaced");
    });
    it("the app's session is not ended for a login the node must refuse", () => {
        expect(onceMore(false, keyKeptNow(true, replaced()))).toBe("goes-on");
    });
    it("and no screen of the page says that the passkey is not needed", () => {
        expect(refusedWords("tokens.example.org", keyKeptNow(true, replaced()), "passkey")).toBe("tokens.example.org did not accept the sign-in and sent you back here.");
    });
    const unread = () => keptKeyReplaced(true, accounts, "alice1", undefined);
    it("WHERE THE PAGE CANNOT SAY (the key record was not read): as before, the login is made anew on the vault's answer alone", () => {
        expect(sentBack(false, true, unread())).toBe("anew");
    });
    it("and the screen where the page stops says what it said before", () => {
        expect(refusedWords("tokens.example.org", keyKeptNow(true, unread()), "passkey")).toBe("tokens.example.org did not accept the sign-in and sent you back here. Your passkey is not needed again.");
    });
});

// ONE PREDICATE. Each row is an account this browser's record has (`made`: the numbers its key was made with) and
// what its key record names now. The accounts' check marks an account whose keys were replaced as not held, and the
// first screen then says so; the page an app sent the visitor back to shows that same screen. Both for the same rows.
// (`source`: the key was BROUGHT IN, pasted and not made from the numbers, which are only the record's as they were
// at the import. Neither place says "replaced" of such an account, whatever the record names since.)
const ROWS: { name: string; what: string; made: [string, string]; now: [number, number]; replaced: boolean; source?: "imported" }[] = [
    { name: "alice1", what: "the same two", made: ["0", "0"], now: [0, 0], replaced: false },
    { name: "bobby2", what: "the signing key's number another", made: ["0", "0"], now: [0, 1], replaced: true },
    { name: "carol3", what: "the owner key's number another", made: ["0", "0"], now: [1, 0], replaced: true },
    { name: "david4", what: "both others", made: ["1", "2"], now: [2, 0], replaced: true },
    { name: "ellen5", what: "larger numbers, the same two", made: ["10", "12"], now: [10, 12], replaced: false },
    { name: "frank6", what: "a key that was brought in, the owner key's number another", made: ["0", "0"], now: [1, 0], replaced: false, source: "imported" },
];
const DEVICE_KEY = "psibase.accounts.v1";
const AUTH = "https://auth-sig.net.test";
const net = { siblingOrigin: (service: string) => `https://${service}.net.test`, token: "t" };

describe('ONE PREDICATE: the accounts\' check and the page an app sent the visitor back to say "replaced" for the same accounts', () => {
    beforeEach(() => {
        window.localStorage.clear();
        window.localStorage.setItem(DEVICE_KEY, JSON.stringify({ accounts: ROWS.map((row) => ({ name: row.name, ownerSeq: row.made[0], activeSeq: row.made[1], held: true, ...(row.source ? { source: row.source } : {}) })) }));
        // The node's answer for each account's key record, as auth-sig gives it.
        vi.stubGlobal(
            "fetch",
            vi.fn(async (_to: string, init: { body: string }) => {
                const row = ROWS.find((each) => init.body.includes(`account(name: ${JSON.stringify(each.name)})`));
                const key = (seq: number) => ({ key: "00", seq: String(seq) });
                const account = row ? { account: row.name, owner: key(row.now[0]), active: key(row.now[1]), state: "Normal", pauseSeconds: 0, freezeSeconds: 0 } : null;
                return { ok: true, json: async () => ({ data: { account } }) };
            }),
        );
    });
    afterEach(() => vi.unstubAllGlobals());

    it("THE ACCOUNTS' CHECK (`recheckDevice`): an account is marked as not held exactly where its keys were replaced", async () => {
        await recheckDevice(net);
        const after = loadDevice().accounts;
        for (const row of ROWS) expect(after.find((a) => a.name === row.name)?.held === false, row.what).toBe(row.replaced);
    });

    it("THE PAGE AN APP SENT THE VISITOR BACK TO (`keptKeyReplaced`, `sentBack`): the replaced screen for exactly the same accounts", async () => {
        const accounts = loadDevice().accounts;
        for (const row of ROWS) {
            const record = await fetchRecord(AUTH, row.name, "t");
            expect(sentBack(false, true, keptKeyReplaced(true, accounts, row.name, record)), row.what).toBe(row.replaced ? "replaced" : "anew");
        }
    });
});
