// How the vault's page has an account made and the sign-in it signs
// (signup.ts; gofractally/psibase#2390, #2532).
import { secp256k1 } from "@noble/curves/secp256k1";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Checker } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { SIGNATURE_CHECK_GAS, budgetOutcome } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { accountNumber, publicKeyHex } from "./account-keys";
import { FILE_HEAD, FILE_SIGN_IN, HOST_CHECKERS, LOGIN_DATA, askOf, checkersOf, hashOfCode, packCheckers, readSigned, readTransaction, signedHashOf, toHex, wireOf } from "./new-form.testkit";
import { type SigningHead, askCheckers } from "./signing";
import { type Outcome, asksAgain, createAccount, signedLogin } from "./signup";

describe("having the account made", () => {
    const made: Outcome = { created: true };
    const no = (code: "not-confirmed" | "unreachable" | "name-taken"): Outcome => ({ created: false, code });

    it("is one request when the account is created", async () => {
        const create = vi.fn(async () => made);
        const standing = vi.fn(async () => made);
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(1);
        expect(standing).not.toHaveBeenCalled();
    });

    it("asks again, once, when the network did not confirm it in time: the second request is what signs anew", async () => {
        const create = vi.fn().mockResolvedValueOnce(no("not-confirmed")).mockResolvedValueOnce(made);
        const onAgain = vi.fn();
        expect(await createAccount(create, async () => made, { pause: 0, onAgain })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(2);
        expect(onAgain).toHaveBeenCalledTimes(1);
    });

    it("asks no third time: twice not confirmed is what the visitor is told", async () => {
        const create = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, async () => made, { pause: 0 })).toEqual(no("not-confirmed"));
        expect(create).toHaveBeenCalledTimes(2);
    });

    it("does not ask again for a refusal that another request would not change", async () => {
        const create = vi.fn(async () => no("name-taken"));
        expect(await createAccount(create, async () => made, { pause: 0 })).toEqual(no("name-taken"));
        expect(create).toHaveBeenCalledTimes(1);
    });

    it("is one request for a try the visitor pressed for themselves", async () => {
        const create = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, async () => made, { pause: 0, again: false })).toEqual(no("not-confirmed"));
        expect(create).toHaveBeenCalledTimes(1);
    });

    it("asks where the sign-up stands when the connection was lost, and does not tell the keys again for that", async () => {
        const create = vi.fn(async () => no("unreachable"));
        const standing = vi.fn().mockResolvedValueOnce(no("unreachable")).mockResolvedValueOnce(made);
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(1);
        expect(standing).toHaveBeenCalledTimes(2);
    });

    it("asks again when where it stands is not confirmed (the first request was lost, or its transaction ran out)", async () => {
        const create = vi.fn().mockResolvedValueOnce(no("unreachable")).mockResolvedValueOnce(made);
        const standing = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(2);
        expect(standing).toHaveBeenCalledTimes(1);
    });

    it("gives up asking where it stands after three times", async () => {
        const standing = vi.fn(async () => no("unreachable"));
        expect(await createAccount(async () => no("unreachable"), standing, { pause: 0 })).toEqual(no("unreachable"));
        expect(standing).toHaveBeenCalledTimes(3);
    });

    it("offers the visitor another try only where another try can be answered: not confirmed in time, the connection lost, a list of checkers the network did not answer; never where this network cannot check the key", () => {
        expect((["not-confirmed", "unreachable", "no-answer"] as const).map(asksAgain)).toEqual([true, true, true]);
        expect(asksAgain("network-cannot")).toBe(false);
    });
});

// THE SIGN-IN, as doc/consensus/claims.md has it (sections 3 and 8): a transaction that names no block, signed for
// 32 zero bytes, with flag 1 and a budget counted in the pair the head gives. Read back here with psio's records
// (new-form.testkit.ts), not with the module that packed it; its data is held to the bytes the node side wrote
// into doc/consensus/vectors/signed-transaction.json (the list `loginData`, read from the file).
describe("the sign-in the page signs", () => {
    const secret = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
    const publicHex = publicKeyHex(secret);
    /** The computer's clock: 750 ms into a second. */
    const NOW = 1_800_000_000_750;
    /** A millisecond of the computer's clock whose low 32 bits are `nonce`. */
    const millisecondOf = (nonce: number) => 419 * 0x1_0000_0000 + nonce;
    /** The same chain with twice the limit: another pair. */
    const OTHER_PAIR: SigningHead = { ...FILE_HEAD, claimGasLimit: FILE_HEAD.claimGasLimit * 2n };
    /** The file's cases of a sign-in's data on a network that has a name, and the one on a network that has none. */
    const NAMED = LOGIN_DATA.filter((c) => c.rootHost);
    const UNNAMED = LOGIN_DATA.filter((c) => !c.rootHost);
    if (!NAMED.length || !UNNAMED.length) throw new Error("the file's list `loginData` lacks a case with a name or the case with none");

    /**
     * One sign-in of alice to chat, at `now` of the computer's clock, on a network that names itself `network` and
     * whose host answers `checkers` for the code that checks a key now; `log`: every asking, in order.
     */
    const signIn = async ({ head = FILE_HEAD, log = [] as string[], account = "alice", app = "chat", network = "psibase.io", now = NOW, checkers = HOST_CHECKERS } = {}) => {
        vi.spyOn(Date, "now").mockReturnValue(now);
        vi.stubGlobal("fetch", async (path: string) => {
            log.push(path);
            return { ok: true, json: async () => network };
        });
        return readSigned(await signedLogin(account, app, publicHex, secret, askOf(head, log), checkersOf(checkers, log)));
    };
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("has the 13-byte header of a sign-in: good for five minutes of this computer's clock, flag 1, no block named", async () => {
        const { tapos } = await signIn();
        expect({ expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex }).toEqual({ expiration: 1_800_000_300n, flags: 1, refBlockIndex: 0 });
    });

    for (const head of [FILE_HEAD, OTHER_PAIR])
        it(`states the smallest budget that covers one setup and one signature check under the head's pair (limit ${head.claimGasLimit})`, async () => {
            const { tapos } = await signIn({ head });
            expect(budgetOutcome(head.claimGasLimit, head.claimGasSetup, tapos.claimBudget, [SIGNATURE_CHECK_GAS]).refused).toBeNull();
            expect(budgetOutcome(head.claimGasLimit, head.claimGasSetup, tapos.claimBudget - 1, [SIGNATURE_CHECK_GAS]).refused).toBe("a run is over the budget");
        });

    for (const c of NAMED)
        it(`has one action, loginSys of the app as the account, whose data is the file's bytes for the network's name and the millisecond it was made in (${c.rootHost}, ${c.nonce})`, async () => {
            const { actions } = await signIn({ network: c.rootHost, now: millisecondOf(c.nonce) });
            expect(actions.map((a) => [wireOf(a.sender), wireOf(a.service), wireOf(a.method), toHex(a.rawData)])).toEqual([
                [wireOf(accountNumber("alice")), wireOf(accountNumber("chat")), c.method, c.packed],
            ]);
        });

    it("signs nothing on a network that does not say its name (the file's case with no name is no sign-in of this page)", async () => {
        await expect(signIn({ network: UNNAMED[0].rootHost })).rejects.toThrow("the network did not say its name");
    });

    it("names the account, the app and the method by the numbers the file's own sign-in has for alice, transact and loginSys", async () => {
        const [inFile] = readTransaction(FILE_SIGN_IN).actions;
        const { actions } = await signIn({ app: "transact" });
        expect(actions.map((a) => [wireOf(a.sender), wireOf(a.service), wireOf(a.method)])).toEqual([[wireOf(inFile.sender), wireOf(inFile.service), wireOf(inFile.method)]]);
    });

    it("has one claim: the active key, and THE HASH THE HOST ANSWERED for the code verify-k1 holds now, all 32 bytes of it (not that account's number, not another entry's hash)", async () => {
        const { claims } = await signIn();
        expect(claims.map((c) => [toHex(c.verifier), toHex(c.rawData)])).toEqual([[toHex(hashOfCode("the code verify-k1 holds")), publicHex]]);
        // (What it would be if the checker were named by its account, the number and then zero bytes: this test's hash is not that.)
        expect(toHex(hashOfCode("the code verify-k1 holds"))).not.toBe(wireOf(accountNumber("verify-k1")).padEnd(64, "0"));
    });

    it("signs nothing where the host's list has no entry for verify-k1: the person reads that this chain cannot check that type of key", async () => {
        const others = HOST_CHECKERS.filter((checker) => checker.account !== accountNumber("verify-k1"));
        for (const checkers of [[], others, [{ account: accountNumber("verify-k1") + 1n, codeHash: hashOfCode("the code verify-k1 holds") }]] as Checker[][])
            await expect(signIn({ checkers }), `${checkers.length} entries`).rejects.toThrow(/^this chain cannot check that type of key$/);
    });

    it("READS THE HASH FOR EACH SIGN-IN, from this page's own host: the host's answer changed between two, and the second carries the new hash", async () => {
        const answers = [HOST_CHECKERS, [{ account: accountNumber("verify-k1"), codeHash: hashOfCode("the code verify-k1 holds after it was replaced") }]];
        const asked: unknown[][] = [];
        const signInAtHost = async () => {
            vi.stubGlobal("fetch", async (path: string, init?: unknown) => {
                if (path !== "/common/checkers") return { ok: true, json: async () => "psibase.io" };
                asked.push([path, init]);
                return new Response(packCheckers(answers.shift()!) as BodyInit, { headers: { "Content-Type": "application/octet-stream" } });
            });
            return readSigned(await signedLogin("alice", "chat", publicHex, secret, askOf(FILE_HEAD, []), askCheckers));
        };
        const hashes = [toHex((await signInAtHost()).claims[0].verifier), toHex((await signInAtHost()).claims[0].verifier)];
        expect([hashes, asked]).toEqual([
            [toHex(hashOfCode("the code verify-k1 holds")), toHex(hashOfCode("the code verify-k1 holds after it was replaced"))],
            [
                ["/common/checkers", { cache: "no-store", headers: { Accept: "application/octet-stream" } }],
                ["/common/checkers", { cache: "no-store", headers: { Accept: "application/octet-stream" } }],
            ],
        ]);
    });

    it("is signed for NO BLOCK: the one proof is the key's signature of signedHash with 32 zero bytes in the block's place", async () => {
        const { transaction, proofs } = await signIn();
        expect(proofs.map((proof) => proof.length)).toEqual([64]);
        expect(secp256k1.verify(proofs[0], signedHashOf(transaction, null), secp256k1.getPublicKey(secret, true))).toBe(true);
    });

    it("reads the head and which code checks a key once each, after everything else it asks the network", async () => {
        const log: string[] = [];
        await signIn({ log });
        expect(log).toEqual(["/common/rootdomain", "head", "checkers"]);
    });

    it("reads the head and which code checks a key again for the next sign-in: neither is kept", async () => {
        const log: string[] = [];
        await signIn({ log });
        await signIn({ log });
        expect(log.filter((asked) => asked === "head" || asked === "checkers")).toEqual(["head", "checkers", "head", "checkers"]);
    });

    it("signs nothing where the chain's limit does not cover one signature", async () => {
        await expect(signIn({ head: { ...FILE_HEAD, claimGasLimit: SIGNATURE_CHECK_GAS } })).rejects.toThrow("the chain's limit for proofs does not cover one signature");
    });

    it("signs nothing for a name that is no account's", async () => {
        await expect(signIn({ account: "Alice" })).rejects.toThrow("Alice is not an account's name");
        await expect(signIn({ app: "no app" })).rejects.toThrow("no app is not an account's name");
    });
});
