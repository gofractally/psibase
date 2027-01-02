// `transaction-maker.wasm` through its loader, against the TypeScript packers the host's own senders used before it
// (common-lib transaction-bytes.ts, ./transaction.ts): for the same head, actions, claims and sequence, the same
// bytes, the same id and the same 32 bytes for the key. Each header is stated here member by member: none is asked
// of the module, or of a helper that makes one.
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { transactionBytes } from "@psibase/common-lib";
import { readSigningHead } from "@psibase/common-lib/tapos";

import { MAKER_WASM, compiledMaker, makerBuilt, realMaker } from "../test/maker-wasm";
import { loadMaker } from "./maker";
import { accountNumber, methodNumber, packSignedTransaction, packTransaction } from "./transaction";

const VECTORS = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] };
const bytes = (digits: string) => Uint8Array.from(digits.match(/../g) ?? [], (b) => parseInt(b, 16));
const PACKED_HEAD = bytes(VECTORS.signingHead[0].packed);
const HEAD = readSigningHead(PACKED_HEAD);
const KEY = bytes("3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
const CHECKER = new Uint8Array(32).fill(0x5a);
const named = [
    { sender: "alice", service: "tokens", method: "credit", data: Uint8Array.of(1, 2, 3) },
    { sender: "alice", service: "symbol", method: "create", data: new Uint8Array(0) },
];
const actions = named.map((a) => ({ sender: accountNumber(a.sender)!, service: accountNumber(a.service)!, method: methodNumber(a.method), data: a.data }));
const claims = [
    { verifier: CHECKER, data: KEY },
    { verifier: new Uint8Array(32).fill(7), data: Uint8Array.of(9) },
];
const signs = (packed: Uint8Array) => sha256(transactionBytes.signedPreimage(HEAD.refBlockId, sha256(packed)));

describe.skipIf(!makerBuilt)("transaction-maker.wasm, through its loader", () => {
    it("HASH MODE: the bytes, the id and what the key signs are the TypeScript packers', claim for claim", async () => {
        const maker = await realMaker();
        for (const some of [[], claims.slice(0, 1), claims]) {
            const made = maker.toSign(PACKED_HEAD, actions, some, null);
            const packed = packTransaction(
                actions,
                {
                    expiration: HEAD.headTime + BigInt(transactionBytes.HASH_SIGN_AHEAD_SECONDS),
                    flags: 0,
                    refBlockIndex: HEAD.refBlockIndex,
                    claimBudget: some.length ? transactionBytes.signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, some.length)! : 0,
                },
                some,
            );
            expect(made).toEqual({ packed, id: sha256(packed), signedHash: signs(packed), sequence: null });
        }
    });

    it("SEQUENCED: the header is the sequenced flag, the head's index, the budget for one signature and the sequence; the sequence is the head's time, then one above the one kept", async () => {
        const maker = await realMaker();
        const claimBudget = transactionBytes.signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1)!;
        let kept: number | null = null;
        for (let n = 0; n < 3; ++n) {
            const sequence = Number(HEAD.headTime) + n;
            const made = maker.toSign(PACKED_HEAD, actions, claims.slice(0, 1), { kept });
            const packed = packTransaction(actions, { expiration: BigInt(sequence), flags: transactionBytes.SEQUENCED_FLAG, refBlockIndex: HEAD.refBlockIndex, claimBudget }, claims.slice(0, 1));
            expect(made).toEqual({ packed, id: sha256(packed), signedHash: signs(packed), sequence });
            kept = made.sequence;
        }
    });

    it("THE PUSHED RECORD is the TypeScript packer's: the transaction, then one proof for each claim", async () => {
        const maker = await realMaker();
        const made = maker.toSign(PACKED_HEAD, actions, claims, { kept: null });
        const proofs = [Uint8Array.of(7, 7), new Uint8Array(300).fill(3)];
        expect(maker.signed(made.packed, proofs)).toEqual(packSignedTransaction(made.packed, proofs));
        expect(maker.signed(made.packed, [])).toEqual(packSignedTransaction(made.packed, []));
    });

    it("AN ANSWER IS THE HOST'S OWN COPY: the module writes its next answers where the last one stood, and what was handed out before does not change", async () => {
        const maker = await realMaker();
        const made = maker.toSign(PACKED_HEAD, actions, claims, null);
        const madeThen = { packed: made.packed.slice(), id: made.id.slice(), signedHash: made.signedHash.slice(), sequence: made.sequence };
        const signed = maker.signed(madeThen.packed, [Uint8Array.of(7, 7), Uint8Array.of(8)]);
        const signedThen = signed.slice();
        // (Answers of other sizes, and a megabyte of proof: the module's memory is written over, and it grows.)
        maker.toSign(PACKED_HEAD, actions.slice(0, 1), [], { kept: 7 });
        maker.signed(madeThen.packed, [new Uint8Array(1 << 20).fill(5), Uint8Array.of(1)]);
        expect(made).toEqual(madeThen);
        expect(signed).toEqual(signedThen);
    });

    it("THE NODE'S ANSWER: a refusal comes back as common-lib's record of one, bytes as bytes and no member that was not said", async () => {
        const maker = await realMaker();
        const trxId = "bc6b9b6d77bdbcf9d27da8549f9a9a417d6c1a751554537fa81e5a3ad678bde8";
        const refusal = { cause: "service", error: { trxId, actionIndex: 1, service: "tokens", method: "credit", bytes: "0102" }, text: "insufficient balance" };
        expect(maker.answered(500, JSON.stringify(refusal))).toEqual({
            applied: false,
            words: "insufficient balance",
            step: "action 2 (tokens::credit)",
            refusal: { cause: "service", trxId: bytes(trxId), actionIndex: 1, service: "tokens", method: "credit", bytes: Uint8Array.of(1, 2), text: "insufficient balance" },
            sequenceLast: null,
        });
        expect(maker.answered(500, "the service is not there").refusal).toEqual({ cause: "service", trxId: new Uint8Array(0), bytes: new TextEncoder().encode("the service is not there"), text: "the service is not there" });
        expect(maker.answered(200, JSON.stringify({ level: "block", outcome: "ok", id: trxId }))).toEqual({ applied: true, words: null, step: null, refusal: null, sequenceLast: null });
    });

    it("what the module refuses is thrown in its own words, and the module is asked for once", async () => {
        const maker = await realMaker();
        expect(() => maker.toSign(Uint8Array.of(0), actions, [], null)).toThrow(/^the node's answer is no head to sign for: /);
        expect(() => maker.answered(500, "")).toThrow("The node refused the transaction, and its answer could not be read: the answer is empty");
        let asked = 0;
        const module = () => (++asked, compiledMaker());
        expect(await loadMaker(module)).toBe(await loadMaker(module));
        expect(asked).toBe(1);
    });

    describe("the loader, in a context that has loaded none", () => {
        afterEach(() => vi.unstubAllGlobals());
        const fresh = async () => (vi.resetModules(), (await import("./maker")).loadMaker);

        it("a load that failed is not kept: whoever asks next loads again", async () => {
            const load = await fresh();
            await expect(load(async () => Promise.reject(new Error("no module")))).rejects.toThrow("no module");
            const maker = await load(compiledMaker);
            expect(maker.toSign(PACKED_HEAD, actions, [], null).sequence).toBeNull();
        });

        it("asks Supervisor's own site for `/transaction-maker.wasm`; an answer that is not the file (a status that is not 200) is no module", async () => {
            const asked: unknown[] = [];
            const answers = [new Response("not found", { status: 404 }), new Response(readFileSync(MAKER_WASM))];
            vi.stubGlobal("fetch", async (...request: unknown[]) => (asked.push(request), answers.shift()));
            const load = await fresh();
            await expect(load()).rejects.toThrow("/transaction-maker.wasm was answered with status 404");
            expect((await load()).toSign(PACKED_HEAD, actions, [], null).sequence).toBeNull();
            expect(asked).toEqual([["/transaction-maker.wasm"], ["/transaction-maker.wasm"]]);
        });
    });
});
