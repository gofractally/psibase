import { secp256k1 } from "@noble/curves/secp256k1";
import { afterEach, describe, expect, it, vi } from "vitest";

import { methodToNumber } from "../../../../../../external/psio/js/src/compress-name";
import type { Checker } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { SIGNATURE_CHECK_GAS, budgetOutcome } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { accountNumber, publicKeyHex } from "./account-keys";
import { inviteAddress, inviteOrigin, readClaim, readOutcome, signedClaim } from "./invite";
import { FILE_HEAD, HOST_CHECKERS, askOf, checkersOf, hashOfCode, packCheckers, readSigned, signedHashOf, toHex, wireOf } from "./new-form.testkit";
import { type SigningHead, askCheckers } from "./signing";

describe("a sign-up with a gift invite", () => {
    it("speaks to the invite service of this network and nobody else", () => {
        expect(inviteOrigin("psibase.io", "https:")).toBe("https://invite.psibase.io");
        expect(inviteAddress("https://invite.psibase.io/i/8f3k2a", "psibase.io", "https:")?.pathname).toBe("/i/8f3k2a");
        for (const other of [
            null,
            "",
            "https://invite.psibase.io/",
            "https://invite.psibase.io/i/8F3K2A",
            "https://invite.psibase.io/i/8f3k2a?x=1",
            "https://invite.psibase.io/i/8f3k2a#secret",
            "http://invite.psibase.io/i/8f3k2a",
            "https://invite.psibase.io.evil.example/i/8f3k2a",
            "https://evil.psibase.io/i/8f3k2a",
            "https://user@invite.psibase.io/i/8f3k2a",
        ])
            expect(inviteAddress(other, "psibase.io", "https:")).toBeUndefined();
    });

    it("reads an answer as data", () => {
        expect(readOutcome({ created: true })).toEqual({ created: true });
        expect(readOutcome({ created: false, code: "name-taken" })).toEqual({ created: false, code: "name-taken" });
        expect(readOutcome({ created: "yes" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome({ code: "<b>anything</b>" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome(undefined)).toEqual({ created: false, code: "refused" });
    });

    it("reads a list of checkers that could not be had as a code of its own, each of the two kinds: never as a refusal, whose sentence says to press again", () => {
        expect(readOutcome({ created: false, code: "network-cannot", detail: "this chain cannot check that type of key" })).toEqual({ created: false, code: "network-cannot" });
        expect(readOutcome({ created: false, code: "no-answer", detail: "the network did not say which code checks a key (503)" })).toEqual({ created: false, code: "no-answer" });
    });

    it("signs a claim only for accept and then transfer", () => {
        const accept = { method: "accept", rawData: "0401000000" };
        const take = { method: "transfer", rawData: "1a00" };
        expect(readClaim({ actions: [accept, take] })).toEqual([accept, take]);
        expect(readClaim({ actions: [take, accept] })).toBeUndefined();
        expect(readClaim({ actions: [accept] })).toBeUndefined();
        expect(readClaim({ actions: [accept, take, take] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { method: "transfer", rawData: "1A00" }] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { method: "credit", rawData: "1a00" }] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { ...take, sender: "alice", service: "other" }] })).toEqual([accept, take]);
        expect(readClaim(null)).toBeUndefined();
    });
});

// THE NEW ACCOUNT'S FIRST TRANSACTION, as doc/consensus/claims.md has it (sections 2, 3 and 8): sequenced, naming
// the block the head gives, signed for that block's whole id, with a budget counted in the head's pair. The head
// is the first of doc/consensus/vectors/signed-transaction.json. Read back here with psio's records
// (new-form.testkit.ts), not with the module that packed it.
describe("the new account's first transaction", () => {
    const secret = Uint8Array.from({ length: 32 }, (_, i) => 0x40 + i);
    const publicHex = publicKeyHex(secret);
    const ACTIONS = [
        { method: "accept", rawData: "0401000000" },
        { method: "transfer", rawData: "1a00" },
    ];
    /** The same chain with twice the limit: another pair. */
    const OTHER_PAIR: SigningHead = { ...FILE_HEAD, claimGasLimit: FILE_HEAD.claimGasLimit * 2n };

    /**
     * One signing for the account `newcomer1`, where the host answers `checkers` for the code that checks a key now;
     * `log`: every asking, of the head, of that list and of the network, in order.
     */
    const sign = async (head: SigningHead = FILE_HEAD, log: string[] = [], account = "newcomer1", checkers: Checker[] = HOST_CHECKERS) => {
        vi.stubGlobal("fetch", async (path: string) => {
            log.push(path);
            return { ok: false, status: 404 };
        });
        return readSigned(await signedClaim(account, ACTIONS, publicHex, secret, askOf(head, log), checkersOf(checkers, log)));
    };
    afterEach(() => vi.unstubAllGlobals());

    it("has the 13-byte header of a sequenced transaction: its sequence the head's time in seconds, flag 2, the block the head names", async () => {
        const { tapos } = await sign();
        expect({ expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex }).toEqual({ expiration: 1_800_000_000n, flags: 2, refBlockIndex: 3 });
    });

    for (const head of [FILE_HEAD, OTHER_PAIR])
        it(`states the smallest budget that covers one setup and one signature check under the head's pair (limit ${head.claimGasLimit})`, async () => {
            const { tapos } = await sign(head);
            expect(budgetOutcome(head.claimGasLimit, head.claimGasSetup, tapos.claimBudget, [SIGNATURE_CHECK_GAS]).refused).toBeNull();
            expect(budgetOutcome(head.claimGasLimit, head.claimGasSetup, tapos.claimBudget - 1, [SIGNATURE_CHECK_GAS]).refused).toBe("a run is over the budget");
        });

    it("has the two actions, of tokens as the new account, with the opener's bytes as they were given", async () => {
        const { actions } = await sign();
        expect(actions.map((a) => [a.sender, a.service, a.method, toHex(a.rawData)])).toEqual([
            [accountNumber("newcomer1"), accountNumber("tokens"), methodToNumber("accept"), "0401000000"],
            [accountNumber("newcomer1"), accountNumber("tokens"), methodToNumber("transfer"), "1a00"],
        ]);
    });

    it("has one claim: the active key, and THE HASH THE HOST ANSWERED for the code verify-k1 holds now, all 32 bytes of it (not that account's number, not another entry's hash)", async () => {
        const { claims } = await sign();
        expect(claims.map((c) => [toHex(c.verifier), toHex(c.rawData)])).toEqual([[toHex(hashOfCode("the code verify-k1 holds")), publicHex]]);
        // (What it would be if the checker were named by its account, the number and then zero bytes: this test's hash is not that.)
        expect(toHex(hashOfCode("the code verify-k1 holds"))).not.toBe(wireOf(accountNumber("verify-k1")).padEnd(64, "0"));
    });

    it("signs nothing where the host's list has no entry for verify-k1: it is refused in the words for a chain that cannot check that type of key", async () => {
        const others = HOST_CHECKERS.filter((checker) => checker.account !== accountNumber("verify-k1"));
        for (const checkers of [[], others, [{ account: accountNumber("verify-k1") + 1n, codeHash: hashOfCode("the code verify-k1 holds") }]] as Checker[][])
            await expect(sign(FILE_HEAD, [], "newcomer1", checkers), `${checkers.length} entries`).rejects.toThrow(/^this chain cannot check that type of key$/);
    });

    it("READS THE HASH FOR EACH SIGNING, from this page's own host: the host's answer changed between two, and the second carries the new hash", async () => {
        const answers = [HOST_CHECKERS, [{ account: accountNumber("verify-k1"), codeHash: hashOfCode("the code verify-k1 holds after it was replaced") }]];
        const asked: unknown[][] = [];
        const signAtHost = async () => {
            vi.stubGlobal("fetch", async (path: string, init?: unknown) => {
                asked.push([path, init]);
                return new Response(packCheckers(answers.shift()!) as BodyInit, { headers: { "Content-Type": "application/octet-stream" } });
            });
            return readSigned(await signedClaim("newcomer1", ACTIONS, publicHex, secret, askOf(FILE_HEAD, []), askCheckers));
        };
        const hashes = [toHex((await signAtHost()).claims[0].verifier), toHex((await signAtHost()).claims[0].verifier)];
        expect([hashes, asked]).toEqual([
            [toHex(hashOfCode("the code verify-k1 holds")), toHex(hashOfCode("the code verify-k1 holds after it was replaced"))],
            [
                ["/common/checkers", { cache: "no-store", headers: { Accept: "application/octet-stream" } }],
                ["/common/checkers", { cache: "no-store", headers: { Accept: "application/octet-stream" } }],
            ],
        ]);
    });

    it("is signed FOR THE BLOCK IT NAMES: the one proof is the key's signature of signedHash with that block's whole id", async () => {
        const { transaction, proofs } = await sign();
        expect(proofs.map((proof) => proof.length)).toEqual([64]);
        expect(secp256k1.verify(proofs[0], signedHashOf(transaction, FILE_HEAD.refBlockId), secp256k1.getPublicKey(secret, true))).toBe(true);
    });

    it("reads the head and which code checks a key once each, and asks the network nothing else: it packs by itself", async () => {
        const log: string[] = [];
        await sign(FILE_HEAD, log);
        expect(log).toEqual(["head", "checkers"]);
    });

    it("reads the head and which code checks a key again for the next signing: neither is kept", async () => {
        const log: string[] = [];
        await sign(FILE_HEAD, log);
        await sign(FILE_HEAD, log);
        expect(log).toEqual(["head", "checkers", "head", "checkers"]);
    });

    it("signs nothing where the chain's limit does not cover one signature", async () => {
        await expect(sign({ ...FILE_HEAD, claimGasLimit: SIGNATURE_CHECK_GAS })).rejects.toThrow("the chain's limit for proofs does not cover one signature");
    });

    it("signs nothing for a name that is no account's", async () => {
        await expect(sign(FILE_HEAD, [], "New Comer")).rejects.toThrow("New Comer is not an account's name");
    });
});
