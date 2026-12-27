// THIS BROWSER'S RECORD IS KEPT UP WITH THE KEY THE DEVICE HOLDS (gofractally/psibase#3411).
//
// The record's two numbers for an account are the ones the key kept here was made with, and these pages say "the keys
// were replaced" where they are no longer the network's (device.ts `keysReplaced`). So every road that brings the
// device the account's present key, or changes the key from here, has to leave the record with the network's
// numbers. Two did not:
// - THE LOGIN THAT WAS OWED (main.ts `resumeHandOver`; gofractally/psibase#3252). The vault's own page derived the
//   present key with the passkey and handed it to the vault's frame under the sign-in page, the login was made with
//   it, and the record kept the numbers from before: `loginProvingKey`, `rememberPresentKey`.
// - "SIGN OUT OTHER DEVICES" PRESSED HERE (manage.ts `rotateActive`). The record was told last, after a wait and
//   after the vault's frame took the key: `replaceKeyHere`.
//
// NOT HELD HERE: the pages' own lines that hand these functions their doings (main.ts `resumeHandOver`, manage.ts
// `rotateActive`). No test loads those pages' modules.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { recordRequest, requestsRequest } from "../auth-record";
import { type DeviceEntry, type KeysNow, fetchRecord, keptKeyReplaced, loadDevice, loginProvingKey, recheckDevice, rememberPresentKey, replaceKeyHere } from "./device";

const DEVICE_KEY = "psibase.accounts.v1";
const record = (owner: unknown, active: unknown): KeysNow => ({ owner: { seq: owner }, active: { seq: active } });
/** What the network names for alice: her signing key was replaced twice since this browser's record was written. */
const now = record(0n, 2n);
/** This browser's record of alice from before that, and of bob, whom nothing here is about. */
const behind: DeviceEntry = { name: "alice", ownerSeq: "0", activeSeq: "0", held: true };
const upToDate: DeviceEntry = { name: "alice", ownerSeq: "0", activeSeq: "2", held: true };
const bob: DeviceEntry = { name: "bob", ownerSeq: "1", activeSeq: "4", held: true };
const put = (accounts: DeviceEntry[], rest: Record<string, unknown> = {}) => window.localStorage.setItem(DEVICE_KEY, JSON.stringify({ accounts, ...rest }));
/** The record as it is kept, to the letter. */
const kept = () => window.localStorage.getItem(DEVICE_KEY);
const entry = (name: string) => loadDevice().accounts.find((a) => a.name === name);

beforeEach(() => window.localStorage.clear());

describe("what the record is told of a key that proved to be the account's present one (`rememberPresentKey`)", () => {
    it("THE RECORD WAS BEHIND: it names the network's two numbers, the key is held, and nothing here says \"replaced\" of it any more", () => {
        put([behind, bob]);
        expect(keptKeyReplaced(true, loadDevice().accounts, "alice", now)).toBe(true);
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual(upToDate);
        expect(keptKeyReplaced(true, loadDevice().accounts, "alice", now)).toBe(false);
    });

    it("EITHER NUMBER BEHIND: the owner key's, the signing key's, both", () => {
        for (const [ownerSeq, activeSeq] of [
            ["1", "2"],
            ["0", "1"],
            ["3", "5"],
        ]) {
            put([{ name: "alice", ownerSeq, activeSeq, held: true }]);
            rememberPresentKey("alice", now);
            expect(entry("alice"), `${ownerSeq} ${activeSeq}`).toEqual(upToDate);
        }
    });

    it("AN ENTRY MARKED AS NOT HELD is held again: with the network's numbers, and where it had them already", () => {
        put([{ ...behind, held: false }]);
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual(upToDate);
        put([{ ...upToDate, held: false }]);
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual(upToDate);
    });

    it("THE RECORD ALREADY SAYS SO: nothing is written", () => {
        put([upToDate, bob]);
        const before = kept();
        rememberPresentKey("alice", now);
        expect(kept()).toBe(before);
        // (An entry that does not say `held` is a held one.)
        put([{ name: "alice", ownerSeq: "0", activeSeq: "2" }, bob]);
        const unsaid = kept();
        rememberPresentKey("alice", now);
        expect(kept()).toBe(unsaid);
    });

    it("AN ACCOUNT THE RECORD HAS NOT is not put on the list", () => {
        put([bob]);
        const before = kept();
        rememberPresentKey("alice", now);
        expect(kept()).toBe(before);
    });

    it("A KEY THAT WAS BROUGHT IN from a key file: the numbers say nothing of such a key, and they stay", () => {
        put([{ ...behind, source: "imported" }]);
        const before = kept();
        rememberPresentKey("alice", now);
        expect(kept()).toBe(before);
    });

    it("THE NETWORK DID NOT SAY: nothing is written", () => {
        put([behind]);
        const before = kept();
        rememberPresentKey("alice", undefined);
        expect(kept()).toBe(before);
    });

    it("WHAT ELSE THE ENTRY SAYS STAYS (what opened the account here, that it signs in with its secret key, the mark of a sign-out), and nothing else of the record is touched", () => {
        put([{ ...behind, credentialId: "cred-1", byKey: true, signedOut: true }, bob], { current: "bob", apps: { home: "alice", tokens: "bob" }, displayName: "A" });
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual({ ...upToDate, credentialId: "cred-1", byKey: true, signedOut: true });
        expect(entry("bob")).toEqual(bob);
        const device = loadDevice();
        expect([device.accounts.length, device.current, device.apps, device.displayName]).toEqual([2, "bob", { home: "alice", tokens: "bob" }, "A"]);
    });

    it("AN ACCOUNT THE DOCK SIGNED OUT STAYS MARKED AS SIGNED OUT: the write changes the two numbers and `held`, and the mark is kept as it is found", () => {
        put([{ ...behind, signedOut: true }, bob]);
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual({ ...upToDate, signedOut: true });
        // (And one that is not marked is not marked by it.)
        put([behind, bob]);
        rememberPresentKey("alice", now);
        expect(entry("alice")).toEqual(upToDate);
    });

    it("THE ENTRY IS NOT BUILT ANEW: it stays where it is in the list, and a terminal's note in it is left as it was noted", () => {
        put([{ ...behind, terminal: { at: 5, activeSeq: "0" } }, bob]);
        rememberPresentKey("alice", now);
        expect(loadDevice().accounts).toEqual([{ ...upToDate, terminal: { at: 5, activeSeq: "0" } }, bob]);
    });
});

describe("the login that was owed, made with the key the vault's own page handed over (`loginProvingKey`)", () => {
    /** The page, played: what it was asked to do, in order, and what the record said of alice's signing key as the login was made. */
    const played = (facts: { now?: KeysNow | "fails"; login?: Error } = {}) => {
        const did: string[] = [];
        const run = loginProvingKey("alice", {
            keysNow: async (account) => {
                did.push(`reads ${account}`);
                if (facts.now === "fails") throw new Error("Could not read the account.");
                return "now" in facts ? facts.now : now;
            },
            login: async () => {
                did.push(`logs in, the record at ${entry("alice")?.activeSeq}`);
                if (facts.login) throw facts.login;
            },
        });
        return { run, did };
    };

    it("THE LOGIN WAS MADE: the record names the network's numbers. They are read BEFORE the login and written only AFTER it", async () => {
        put([behind, bob]);
        const { run, did } = played();
        await run;
        expect(did).toEqual(["reads alice", "logs in, the record at 0"]);
        expect(entry("alice")).toEqual(upToDate);
        expect(entry("bob")).toEqual(bob);
    });

    it("AN ACCOUNT THE DOCK SIGNED OUT, where this login is made for it all the same: the record names the network's numbers and the account STAYS MARKED AS SIGNED OUT", async () => {
        put([{ ...behind, signedOut: true }, bob]);
        await played().run;
        expect(loadDevice().accounts).toEqual([{ ...upToDate, signedOut: true }, bob]);
    });

    it("THE LOGIN FAILS: its failure is the caller's, and the record stands as it was", async () => {
        put([behind, bob]);
        const before = kept();
        const failure = new Error("The account is frozen.");
        const { run, did } = played({ login: failure });
        await expect(run).rejects.toBe(failure);
        expect(did).toEqual(["reads alice", "logs in, the record at 0"]);
        expect(kept()).toBe(before);
    });

    it("THE NETWORK DOES NOT SAY (the read fails; there is no key record): the login is made all the same, and the record stands as it was", async () => {
        for (const silent of ["fails", undefined] as const) {
            put([behind, bob]);
            const before = kept();
            const { run, did } = played({ now: silent });
            await run;
            expect(did, String(silent)).toEqual(["reads alice", "logs in, the record at 0"]);
            expect(kept(), String(silent)).toBe(before);
        }
    });
});

// THE NODE, STOOD IN FOR as in keys-replaced.test.ts: the auth service's own packed answers (its test vectors), given
// at the service's `/pql` to the two prepared questions for an account of the file, and to nothing else. A request to
// any other address fails and is noted: the accounts' check takes a failed read as "could not ask" and leaves the
// entry, which would pass for "held".
type Case = { account: string; answer: string; record: null | { owner: { seq: number }; active: { seq: number } } };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[]; recovery: { requests: { cases: { ids: number[] | null; answer: string }[] } } };
const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const AUTH = "https://auth-sig.net.example";
const net = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "t" };

describe("THE FAULT THIS ENDS: the accounts' check (`recheckDevice`) on a device that was brought the present key by the owed login", () => {
    /** What the network names for carol, by the file. */
    const names = file.cases.find((each) => each.account === "carol")!.record!;
    const present: DeviceEntry = { name: "carol", ownerSeq: String(names.owner.seq), activeSeq: String(names.active.seq), held: true };
    let strays: string[] = [];

    beforeEach(() => {
        strays = [];
        // (This browser's record of carol is from before her signing key was last replaced.)
        put([{ ...present, activeSeq: String(names.active.seq - 1) }]);
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init: { body: Uint8Array | string }) => {
                if (url === `${AUTH}/pql`) {
                    const asked = typeof init.body === "string" ? "" : hex(init.body);
                    const requests = file.cases.find((each) => hex(requestsRequest(each.account)) === asked);
                    const answer =
                        file.cases.find((each) => hex(recordRequest(each.account)) === asked)?.answer ??
                        (requests && file.recovery.requests.cases.find((each) => JSON.stringify(each.ids) === JSON.stringify(requests.record ? [] : null))!.answer);
                    return { ok: answer !== undefined, status: answer === undefined ? 404 : 200, arrayBuffer: async () => bytesOf(answer ?? "").slice().buffer };
                }
                strays.push(url);
                throw new Error(`The stand-in for the node has no door at ${url}.`);
            }),
        );
    });
    afterEach(() => {
        expect(strays, `asked at what is no door of the node's: ${[...new Set(strays)].join(", ")}`).toEqual([]);
        vi.unstubAllGlobals();
    });

    /** The owed login as the page makes it: the numbers are the node's. */
    const owedLogin = (login: () => Promise<void>) => loginProvingKey("carol", { keysNow: (account) => fetchRecord(AUTH, account, "t"), login });

    it("AFTER THE OWED LOGIN the check leaves the account HELD, with the network's numbers: the device holds its present key", async () => {
        await owedLogin(async () => undefined);
        await recheckDevice(net);
        expect(entry("carol")).toEqual(present);
    });

    it("THE SAME RECORD WITHOUT THAT LOGIN IS MARKED AS NOT HELD: the check is as it was, and the record was behind in its eyes", async () => {
        await recheckDevice(net);
        expect(entry("carol")).toEqual({ ...present, activeSeq: String(names.active.seq - 1), held: false });
    });

    it("and where the owed login FAILED nothing proved the key: the record is behind still, and the check marks it", async () => {
        await expect(owedLogin(async () => Promise.reject(new Error("The account is frozen.")))).rejects.toThrow("The account is frozen.");
        await recheckDevice(net);
        expect(entry("carol")?.held).toBe(false);
    });
});

describe("\"Sign out other devices\" pressed in this browser (`replaceKeyHere`)", () => {
    /** The new signing key is the third: the network names 0 and 3 once it took it. */
    const next = { name: "alice", ownerSeq: "0", activeSeq: "3" };
    /** The page, played: each of its doings, with what the record said of alice's signing key as it was done. */
    const played = (facts: { push?: Error; adopt?: Error } = {}) => {
        const did: string[] = [];
        const at = (what: string) => void did.push(`${what}, the record at ${entry("alice")?.activeSeq}`);
        const run = replaceKeyHere(next, {
            push: async () => {
                at("pushes");
                if (facts.push) throw facts.push;
            },
            settled: async () => at("waits"),
            adopt: async () => {
                at("adopts");
                if (facts.adopt) throw facts.adopt;
            },
        });
        return { run, did };
    };

    it("THE RECORD IS TOLD AS SOON AS THE NETWORK TOOK THE NEW KEY: before the wait, and before the vault's frame takes the key", async () => {
        put([upToDate, bob]);
        const { run, did } = played();
        await run;
        expect(did).toEqual(["pushes, the record at 2", "waits, the record at 3", "adopts, the record at 3"]);
        expect(entry("alice")).toEqual({ ...next, held: true });
        expect(entry("bob")).toEqual(bob);
    });

    it("THE VAULT'S FRAME DOES NOT TAKE THE KEY: the failure is the caller's. The record names the network's numbers, so nothing here says that the keys were replaced on another device", async () => {
        put([upToDate, bob]);
        const failure = new Error("The vault did not answer.");
        const { run, did } = played({ adopt: failure });
        await expect(run).rejects.toBe(failure);
        expect(did.length).toBe(3);
        expect(entry("alice")).toEqual({ ...next, held: true });
        expect(keptKeyReplaced(true, loadDevice().accounts, "alice", record(0n, 3n))).toBe(false);
    });

    it("THE NETWORK DOES NOT TAKE THE NEW KEY: the failure is the caller's; nothing is written, nothing is waited for, nothing is adopted", async () => {
        put([upToDate, bob]);
        const before = kept();
        const failure = new Error("The transaction was not taken.");
        const { run, did } = played({ push: failure });
        await expect(run).rejects.toBe(failure);
        expect(did).toEqual(["pushes, the record at 2"]);
        expect(kept()).toBe(before);
    });
});
