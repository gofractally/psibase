// THIS BROWSER'S RECORD IS KEPT UP WITH THE KEY THE DEVICE HOLDS (gofractally/psibase#3411).
//
// The record's two numbers for an account are the ones the key kept here was made with, and these pages say "the keys
// were replaced" where they are no longer the network's (device.ts `keysReplaced`). So every road that brings the
// device the account's present key, or changes the key from here, has to leave the record with the network's
// numbers. Two did not:
// - THE LOGIN THAT WAS OWED (main.ts `resumeHandOver`; gofractally/psibase#3252). The vault's own page derived the
//   present key with the passkey and handed it to the vault's frame under the sign-in page, the login was made with
//   it, and the record kept the numbers from before: `loginProvingKey`, `rememberPresentKey`.
//   ONLY A LOGIN A KEY SIGNED PROVES THE KEY. host:login makes one from a token host:auth keeps wherever the node
//   still takes it, and then no key signs (Host plugin login/src/kept_token.rs). So the record is told only where no
//   token was kept as the login was about to be made: held below against that rule, played.
// - "SIGN OUT OTHER DEVICES" PRESSED HERE (manage.ts `rotateActive`). The record was told last, after a wait and
//   after the vault's frame took the key: `replaceKeyHere`.
//
// NOT HELD HERE: the pages' own lines that hand these functions their doings (main.ts `resumeHandOver`, manage.ts
// `rotateActive`). No test loads those pages' modules.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import { requestsRequest } from "../auth-requests";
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

    it("NOBODY IS PUT IN FRONT BY IT (gofractally/psibase#3409): a record that stores nobody in front, or one who is not listed, stores nobody after the write. The first account of the list is a reader's guess, and it is not written back", () => {
        for (const rest of [{}, { current: "carol" }]) {
            put([behind, bob], rest);
            rememberPresentKey("alice", now);
            expect(entry("alice"), JSON.stringify(rest)).toEqual(upToDate);
            expect((JSON.parse(kept()!) as { current?: string }).current, JSON.stringify(rest)).toBeUndefined();
        }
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
    /**
     * The page, played: what it was asked to do, in order, and what the record said of alice's signing key as the login
     * was made. `token`: what host:auth keeps for the app and alice as the login is about to be made (nothing: none).
     */
    const played = (facts: { now?: KeysNow | "fails"; token?: string | "fails"; login?: Error } = {}) => {
        const did: string[] = [];
        const run = loginProvingKey("alice", {
            keysNow: async (account) => {
                did.push(`reads ${account}`);
                if (facts.now === "fails") throw new Error("Could not read the account.");
                return "now" in facts ? facts.now : now;
            },
            keptToken: async () => {
                did.push("asks for the token kept");
                if (facts.token === "fails") throw new Error("The plugins did not answer.");
                return facts.token;
            },
            login: async () => {
                did.push(`logs in, the record at ${entry("alice")?.activeSeq}`);
                if (facts.login) throw facts.login;
            },
        });
        return { run, did };
    };
    /** The page's three doings in their order: the numbers, THEN the token kept, and the login straight after it. */
    const ASKED = ["reads alice", "asks for the token kept", "logs in, the record at 0"];

    it("THE LOGIN WAS MADE, AND NO TOKEN WAS KEPT FOR IT: a key signed it, and the record names the network's numbers. They are read BEFORE the login and written only AFTER it", async () => {
        put([behind, bob]);
        const { run, did } = played();
        await run;
        expect(did).toEqual(ASKED);
        expect(entry("alice")).toEqual(upToDate);
        expect(entry("bob")).toEqual(bob);
    });

    it("A TOKEN WAS KEPT for the app and the account as the login was about to be made: the login is made all the same, and THE RECORD STANDS. A login made from a kept token is signed by no key and proves nothing of the one kept here", async () => {
        for (const before of [behind, { ...behind, held: false }]) {
            put([before, bob]);
            const was = kept();
            const { run, did } = played({ token: "a token another document kept" });
            await run;
            expect(did, String(before.held)).toEqual(ASKED);
            expect(kept(), String(before.held)).toBe(was);
        }
    });

    it("THE TOKEN KEPT CANNOT BE ASKED FOR (the plugins do not answer): the login is made all the same, and the record stands. Nothing proves that a key signed", async () => {
        put([behind, bob]);
        const was = kept();
        const { run, did } = played({ token: "fails" });
        await run;
        expect(did).toEqual(ASKED);
        expect(kept()).toBe(was);
    });

    it("THE TOKEN IS ASKED FOR JUST BEFORE THE LOGIN, after the numbers: one that another document keeps while the network is asked is seen, and the record stands", async () => {
        put([behind, bob]);
        const was = kept();
        let row: string | undefined;
        await loginProvingKey("alice", {
            keysNow: async () => {
                row = "kept while the network was asked";
                return now;
            },
            keptToken: async () => row,
            login: async () => undefined,
        });
        expect(kept()).toBe(was);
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
        expect(did).toEqual(ASKED);
        expect(kept()).toBe(before);
    });

    it("THE NETWORK DOES NOT SAY (the read fails; there is no key record): the login is made all the same, and the record stands as it was", async () => {
        for (const silent of ["fails", undefined] as const) {
            put([behind, bob]);
            const before = kept();
            const { run, did } = played({ now: silent });
            await run;
            expect(did, String(silent)).toEqual(ASKED);
            expect(kept(), String(silent)).toBe(before);
        }
    });
});

// HOST:LOGIN'S RULE, PLAYED (Host plugin login/src/kept_token.rs `login`). The token host:auth keeps for the app and the
// account is used where the node still takes it, AND NO KEY SIGNS. Where none is kept, or the node refuses the one
// kept (host:auth then drops its row), the login is signed anew by the key the vault's frame keeps for the key the
// network names; it fails for want of the key where the frame keeps another.
const hostLogin = (facts: { row?: string; taken?: string[]; frame: string; network: string }) => {
    let row = facts.row;
    const signedBy: string[] = [];
    return {
        keptToken: async () => row,
        login: async () => {
            if (row !== undefined && !(facts.taken ?? []).includes(row)) row = undefined;
            if (row !== undefined) return;
            if (facts.frame !== facts.network) throw new Error("No key for this account is kept in this browser (…). Sign in again.");
            signedBy.push(facts.frame);
            row = `the token of a login signed by ${facts.frame}`;
        },
        /** The keys that signed a login. */
        signedBy,
        /** host:auth's row as it stands. */
        row: () => row,
    };
};

describe("ONLY A LOGIN A KEY SIGNED PROVES THE KEY: `loginProvingKey` over host:login's rule, played", () => {
    const owed = (host: ReturnType<typeof hostLogin>) => loginProvingKey("alice", { keysNow: async () => now, keptToken: host.keptToken, login: host.login });

    it("ANOTHER DOCUMENT KEPT A TOKEN while the visitor was on the vault's own page, AND THE KEY CARRIED TO THE FRAME IS NOT THE NETWORK'S: the login is made, no key signed it, and the record is NOT told that the present key is held", async () => {
        for (const before of [behind, { ...behind, held: false }]) {
            put([before, bob]);
            const was = kept();
            const host = hostLogin({ row: "another tab's token", taken: ["another tab's token"], frame: "the key from before", network: "the present key" });
            await owed(host);
            expect([host.signedBy, host.row()], String(before.held)).toEqual([[], "another tab's token"]);
            expect(kept(), String(before.held)).toBe(was);
        }
    });

    it("NO TOKEN KEPT, and the frame keeps the present key: the login is signed anew by it, and the record is told", async () => {
        put([behind, bob]);
        const host = hostLogin({ frame: "the present key", network: "the present key" });
        await owed(host);
        expect(host.signedBy).toEqual(["the present key"]);
        expect(entry("alice")).toEqual(upToDate);
    });

    it("NO TOKEN KEPT, and the frame was handed a key that is not the network's: the login fails for want of the key, and the record stands", async () => {
        put([behind, bob]);
        const was = kept();
        const host = hostLogin({ frame: "the key from before", network: "the present key" });
        await expect(owed(host)).rejects.toThrow(/No key for this account/);
        expect(kept()).toBe(was);
    });

    it("A TOKEN KEPT THAT THE NODE NO LONGER TAKES: the login is signed anew, yet the page saw a token and cannot know that it was refused. THE SAFE SIDE: the record is not told", async () => {
        put([behind, bob]);
        const was = kept();
        const host = hostLogin({ row: "a token from before", taken: [], frame: "the present key", network: "the present key" });
        await owed(host);
        expect(host.signedBy).toEqual(["the present key"]);
        expect(kept()).toBe(was);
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

    /** The owed login as the page makes it: the numbers are the node's, and no token is kept for it (the first try's failure left none). */
    const owedLogin = (login: () => Promise<void>) => loginProvingKey("carol", { keysNow: (account) => fetchRecord(AUTH, account, "t"), keptToken: async () => undefined, login });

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
