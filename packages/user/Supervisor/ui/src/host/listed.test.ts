// @vitest-environment node
// THE NAMES WRITTEN ON THE CHECK'S LISTS ARE COMPARED BY NUMBER, AND EACH IS HELD TO A NUMBER THAT GIVES THE NAME BACK
// (./origin.ts `listed`): the account-control services (./consent.ts `DENIED`), the fronts (`FRONT`, both sides of a
// pair), the guarded services that may join (`JOINABLE_GUARDED`), the key verifiers (`KEY_VERIFIERS`), the file store
// (`FILES_APP`), the key roots' service (./transaction.ts `KEY_ROOTS_APP`) and the dock (./origin.ts `DOCK_APP`, the
// shell of ./shell.ts). A rule that names an account by a list holds only for such a number: for a number made by
// hashing a name, another name with the same number can be found by search.
//
// HOW IT IS HELD HERE, with nothing read from the source's text: the check is loaded anew over the tree's codec with
// ONE reading of ONE number's name changed, so that this once the number does not give the name back, as it does not
// for a name numbered by a hash. Every place a name is written on a list is such a reading (the first test counts
// them, list by list), and each of them, failed alone, keeps the check from loading (the second).
import { describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";

const CODEC = "../../../../CommonApi/common/packages/common-lib/src/account-number";
type Codec = typeof import("../../../../CommonApi/common/packages/common-lib/src/account-number");

/** What the codec writes for a number that spells no name: `#` and thirteen letters (here, of a name too long for the code). */
const NO_NAME = accountName(accountNumber("an-app-with-a-long-name"));

/**
 * The check and what it loads, LOADED ANEW over the tree's codec. `unspelled`: the one reading that is changed: the
 * `at`-th time the name of `number` is read, the codec says `NO_NAME` for it. What comes back: every name written on
 * a list, as the loaded modules have them, and how many times each account's name was read while they loaded.
 */
const loaded = async (unspelled?: { number: bigint; at: number }) => {
    const read = new Map<bigint, number>();
    vi.resetModules();
    vi.doMock(CODEC, async (original) => {
        const real = await original<Codec>();
        const nameOf = (id: bigint): string => {
            read.set(id, (read.get(id) ?? 0) + 1);
            return unspelled && id === unspelled.number && read.get(id) === unspelled.at ? NO_NAME : real.accountName(id);
        };
        return { ...real, accountName: nameOf };
    });
    try {
        const [consent, transaction, origin] = [await import("./consent"), await import("./transaction"), await import("./origin")];
        const lists: Record<string, string[]> = {
            DENIED: [...consent.DENIED],
            FRONT: [...Object.keys(consent.FRONT), ...Object.values(consent.FRONT)],
            JOINABLE_GUARDED: [...consent.JOINABLE_GUARDED],
            KEY_VERIFIERS: [...consent.KEY_VERIFIERS],
            FILES_APP: [consent.FILES_APP],
            KEY_ROOTS_APP: [transaction.KEY_ROOTS_APP],
            "the dock": [origin.DOCK_APP],
        };
        return { lists, read };
    } finally {
        vi.doUnmock(CODEC);
        vi.resetModules();
    }
};
/** How many places `name` is written at, over all the lists. */
const places = (lists: Record<string, string[]>, name: string) => Object.values(lists).flat().filter((written) => written === name).length;

describe("a name written on a list of the check is held to a number that gives the name back (./origin.ts `listed`)", () => {
    it("WHEN THE CHECK LOADS, the name of each listed account's number is read back once for each place the name is written at, on every list", async () => {
        const { lists, read } = await loaded();
        // THE FAULT: a list is emptied (or is read here as having no name), and nothing below is asked of it.
        expect(Object.entries(lists).filter(([, names]) => names.length === 0).map(([list]) => list)).toEqual([]);
        // THE FAULT (one for each list): its names are numbered with nothing read back, so a name numbered by a hash
        // would stand on it; the names of that list are then read back one time fewer than they are written.
        const counted = (count: (name: string) => number) => Object.fromEntries(Object.entries(lists).map(([list, names]) => [list, names.map((name) => `${name}: ${count(name)}`)]));
        expect(counted((name) => read.get(accountNumber(name)) ?? 0)).toEqual(counted((name) => places(lists, name)));
    });

    // THE FAULT: the number is read back and not compared with the name; or the load goes on past a name that failed.
    it("WITH ANY ONE OF THOSE READINGS NOT GIVING THE NAME BACK, as for a name numbered by a hash, THE CHECK DOES NOT LOAD, and says which name is no entry of a list", async () => {
        const { lists } = await loaded();
        const said: [string, number, string][] = [];
        for (const name of new Set(Object.values(lists).flat()))
            for (let at = 1; at <= places(lists, name); at++)
                said.push([name, at, await loaded({ number: accountNumber(name), at }).then(() => "LOADED", (e: unknown) => (e as Error).message)]);
        expect(said).toEqual(said.map(([name, at]) => [name, at, `host: ${JSON.stringify(name)} stands on a list and is not an account's spelled name`]));
    }, 120_000);
});
