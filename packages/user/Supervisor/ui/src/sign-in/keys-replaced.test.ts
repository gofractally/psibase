// THE ONE MEANING OF "REPLACED" (device.ts `keysReplaced`, `keptKeyReplaced`; gofractally/psibase#3369): the two
// numbers this browser's record has an account's key made with are not the two the account's key record names now.
// The accounts' check before they are offered (`recheckDevice`) and the page an app sent the visitor straight back
// to (once-more.ts `sentBack`) decide it by the same function, and are held to the same answers here.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import { requestsRequest } from "../auth-requests";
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

// ONE PREDICATE. Each row is an account this browser's record has and what its key record names now. The accounts'
// check marks an account whose keys were replaced as not held, and the first screen then says so; the page an app
// sent the visitor back to shows that same screen. Both for the same rows.
// (AND OF A KEY THAT WAS BROUGHT IN, pasted and not made from the numbers, which are only the record's as they were
// at the import: neither place says "replaced", whatever the record names since. The second pair of tests below.)
//
// THE NODE IS STOOD IN FOR AS device-record.test.ts STANDS IN FOR IT: an account's key record is the auth service's
// own packed answer for it (the bytes of packages/system/AuthSig/test/vectors/record-pql.json, read, not copied:
// each was written by the running service), given to the prepared query at the service's `/pql` for the account
// asked (`recordRequest`); no recovery request waits, and that too is the file's packed answer, given to the query
// for the requests that wait (`requestsRequest`). So what the network names now is the file's, and a row says what
// this browser's record has beside it (`made`, from the file's two numbers).
// THE NODE HAS ONE DOOR, the service's `/pql`, where it answers those two questions for an account of the file and
// no other question (404; the last test below holds the stand-in to that), and nothing anywhere else. A request to
// any other address fails with words that name the address, and is noted (`strays`): the accounts' check takes a
// read that failed as "could not ask" and leaves the entry, so every test also holds that no request went astray.
// Without that, a read at the wrong address would pass for "not replaced".
type Case = { account: string; answer: string; record: null | { owner: { seq: number }; active: { seq: number } } };
type RequestsCase = { ids: number[] | null; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[]; recovery: { requests: { cases: RequestsCase[] } } };
const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/**
 * The file's packed answer to the question for the recovery requests that wait, in the case whose stored ids are
 * `ids` (null: no record). Such an answer names no account, so it stands for any account's whose requests are those.
 */
const waiting = (ids: number[] | null) => file.recovery.requests.cases.find((each) => JSON.stringify(each.ids) === JSON.stringify(ids))!.answer;
/**
 * The answer to `asked` (a question's bytes as hex) where it is the question for the recovery requests that wait of
 * an account of the file: none waits (and of the account the file has no record of: no record). Else nothing.
 */
const requestsAnswer = (asked: string) => {
    const of = file.cases.find((each) => hex(requestsRequest(each.account)) === asked);
    return of && waiting(of.record ? [] : null);
};

const ROWS: { name: string; what: string; made: (owner: number, active: number) => [number, number]; replaced: boolean }[] = [
    { name: "alice", what: "the same two", made: (owner, active) => [owner, active], replaced: false },
    { name: "erin", what: "the signing key's number another", made: (owner, active) => [owner, active - 1], replaced: true },
    { name: "dave", what: "the owner key's number another", made: (owner, active) => [owner - 1, active], replaced: true },
    { name: "carol", what: "both others", made: (owner, active) => [owner - 2, active - 2], replaced: true },
];
const DEVICE_KEY = "psibase.accounts.v1";
const AUTH = "https://auth-sig.net.test";
const net = { siblingOrigin: (service: string) => `https://${service}.net.test`, token: "t" };
/** The addresses asked at that are no door of the stand-in's. */
let strays: string[] = [];
/** After every test: no request went to an address the node does not answer at, and the stand-in is taken away. */
const noStrays = () => {
    expect(strays, `asked at what is no door of the node's: ${[...new Set(strays)].join(", ")}`).toEqual([]);
    vi.unstubAllGlobals();
};

/**
 * This browser's record of the rows' accounts, each with the row's numbers (`source`: and each with a key that was
 * brought in), and the node stood in for.
 */
const standIn = (source?: "imported") => {
    window.localStorage.clear();
    strays = [];
    const accounts = ROWS.map((row) => {
        const names = file.cases.find((each) => each.account === row.name)!.record!;
        const [ownerSeq, activeSeq] = row.made(names.owner.seq, names.active.seq);
        return { name: row.name, ownerSeq: String(ownerSeq), activeSeq: String(activeSeq), held: true, ...(source ? { source } : {}) };
    });
    window.localStorage.setItem(DEVICE_KEY, JSON.stringify({ accounts }));
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { body: Uint8Array | string }) => {
            if (url === `${AUTH}/pql`) {
                const asked = typeof init.body === "string" ? "" : hex(init.body);
                const answer = file.cases.find((each) => hex(recordRequest(each.account)) === asked)?.answer ?? requestsAnswer(asked);
                return { ok: answer !== undefined, status: answer === undefined ? 404 : 200, arrayBuffer: async () => bytesOf(answer ?? "").slice().buffer };
            }
            strays.push(url);
            throw new Error(`The stand-in for the node has no door at ${url}.`);
        }),
    );
};

describe('ONE PREDICATE: the accounts\' check and the page an app sent the visitor back to say "replaced" for the same accounts', () => {
    beforeEach(() => standIn());
    afterEach(noStrays);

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

// (The file has four accounts with a record, and all four are rows above: the brought-in key is held over the same
// four, with the same numbers, each entry marked as one whose key was brought in.)
describe('ONE PREDICATE, of a key that was brought in: neither place says "replaced", whatever the record names since', () => {
    beforeEach(() => standIn("imported"));
    afterEach(noStrays);

    it("THE ACCOUNTS' CHECK (`recheckDevice`) leaves every one of them held", async () => {
        await recheckDevice(net);
        const after = loadDevice().accounts;
        for (const row of ROWS) expect(after.find((a) => a.name === row.name)?.held, row.what).toBe(true);
    });

    it('THE PAGE AN APP SENT THE VISITOR BACK TO (`keptKeyReplaced`, `sentBack`) answers "anew" for every one of them: by the vault\'s answer alone', async () => {
        const accounts = loadDevice().accounts;
        for (const row of ROWS) {
            const record = await fetchRecord(AUTH, row.name, "t");
            expect(sentBack(false, true, keptKeyReplaced(true, accounts, row.name, record)), row.what).toBe("anew");
        }
    });
});

// THE STAND-IN ITSELF. The tests above are worth what the node's stand-in refuses: were any question answered at its
// door, a page that asked another question than the two it has would be answered too, and pass.
describe("the stand-in for the node, at its one door", () => {
    beforeEach(() => standIn());
    afterEach(noStrays);

    it("A QUESTION THAT IS NEITHER OF THE TWO FOR AN ACCOUNT OF THE FILE IS NOT ANSWERED: the record's and the requests' for an account the file does not have, and a question asked as text", async () => {
        const questions = [recordRequest("unlisted"), requestsRequest("unlisted"), "query { account }"];
        const answers = await Promise.all(questions.map((body) => fetch(`${AUTH}/pql`, { method: "POST", body: body as BodyInit })));
        expect(answers.map((answer) => `${answer.ok} ${answer.status}`)).toEqual(["false 404", "false 404", "false 404"]);
    });
});
