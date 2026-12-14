import { base64, hex } from "@scure/base";
import { OutScript, Transaction } from "@scure/btc-signer";
import { hash160 } from "@scure/btc-signer/utils.js";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { SignRequest } from "../keys";
import { createMockKeys, mockKeys } from "../keys-mock";
import type { AccountType } from "./accounts";
import { parseRecipient } from "./address";
import { Coins } from "./coins";
import { NETWORKS } from "./networks";
import {
    FakeEsplora,
    bip143,
    bip341,
    mockAccounts,
    spendFacts,
    testBdk,
    witnessesValid,
} from "./testing";
import { SignatureError, draftTotals, signDraft, unsignedStep } from "./tx";

const net = NETWORKS.testnet4;
const payee = parseRecipient("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", net);

/** A wallet with two coins of one kind, and a payment BDK built from both. */
const drafted = async (type: AccountType) => {
    const chain = new FakeEsplora();
    vi.stubGlobal("fetch", chain.fetch);
    const accounts = await mockAccounts();
    const coins = await Coins.open({ bdk: await testBdk(), network: net, accounts });
    chain.fund([{ script: accounts[type].address(0, 0).script, value: 40_000n }], { height: 900 });
    chain.fund([{ script: accounts[type].address(0, 1).script, value: 35_000n }], { height: 901 });
    await coins.sync([chain.base]);
    const draft = coins.draftPayment({
        recipient: payee,
        amount: 60_000n,
        feeRate: 2000n,
        changeType: type,
    });
    return { chain, accounts, coins, draft };
};

/** The unsigned transaction inside a PSBT, as bytes. */
const unsignedHex = (psbt: string) =>
    hex.encode(Transaction.fromPSBT(base64.decode(psbt)).unsignedTx);

afterEach(() => vi.unstubAllGlobals());

describe("BIP143 reference vector", () => {
    it("matches the published sighash for the native P2WPKH example", () => {
        const raw = hex.decode(
            "0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffffef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac11000000",
        );
        const tx = Transaction.fromRaw(raw, { allowUnknownOutputs: true });
        const pub = hex.decode(
            "025476c2e83188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee6357",
        );
        const scriptCode = OutScript.encode({ type: "pkh", hash: hash160(pub) });
        expect(
            hex.encode(tx.preimageWitnessV0(1, scriptCode, 1, 600_000_000n)),
        ).toBe("c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670");
    });
});

describe("from BDK's PSBT to what the keys sign", () => {
    it("asks for the BIP143 digest of every P2WPKH input, at the address's path", async () => {
        const { chain, draft } = await drafted("segwit");
        const [step] = draft.steps;
        expect(step.signers.length).toBe(2);
        const { requests } = unsignedStep(step);
        const facts = spendFacts(unsignedHex(step.psbt), chain);
        requests.forEach((r, idx) => {
            const signer = step.signers[idx];
            expect(r.kind).toBe("ecdsa");
            expect(r.path).toEqual(signer.path);
            expect(hex.encode((r as Extract<SignRequest, { kind: "ecdsa" }>).digest)).toBe(
                hex.encode(bip143(facts, idx, signer.publicKey)),
            );
        });
    });

    it("asks for the BIP341 key-path message of every P2TR input, with the taproot tweak", async () => {
        const { chain, draft } = await drafted("taproot");
        const [step] = draft.steps;
        const { requests } = unsignedStep(step);
        const facts = spendFacts(unsignedHex(step.psbt), chain);
        requests.forEach((r, idx) => {
            const signer = step.signers[idx];
            if (r.kind !== "schnorr") throw new Error("expected a Schnorr request");
            expect(r.path).toEqual(signer.path);
            expect(r.tweak).toEqual(signer.taproot!.tweak);
            expect(hex.encode(r.message)).toBe(hex.encode(bip341(facts, idx)));
        });
    });

    it("signs, verifies and finalizes a transaction that a node would accept", async () => {
        for (const type of ["segwit", "taproot"] as const) {
            const { chain, draft } = await drafted(type);
            const signed = await signDraft(draft, mockKeys);
            expect(signed.txs).toEqual([{ hex: signed.hex, txid: signed.txid }]);
            expect(witnessesValid(signed.hex, chain)).toBe(true);
            expect(signed.fee).toBe(draft.fee);
            expect(signed.vsize).toBeLessThanOrEqual(draft.vsize);
            const totals = draftTotals(draft);
            expect(totals).toMatchObject({ sent: 60_000n, fee: draft.fee, total: 60_000n + draft.fee });
            // 2 sat/vB, shown against the largest the signed size can be.
            expect(totals.feeRate).toBeGreaterThanOrEqual(1950n);
            expect(totals.feeRate).toBeLessThanOrEqual(2050n);
            const outputs = spendFacts(signed.hex, chain).outputs;
            expect(outputs[0]).toEqual({ script: payee.script, amount: 60_000n });
            expect(chain.accept(signed.hex)).toBe(signed.txid);
        }
    });

    it("refuses signatures that are not from the expected key", async () => {
        const stranger = createMockKeys(
            "legal winner thank year wave sausage worth useful legal winner thank yellow",
        );
        for (const type of ["segwit", "taproot"] as const) {
            const { draft } = await drafted(type);
            await expect(signDraft(draft, stranger)).rejects.toThrow(SignatureError);
            await expect(
                signDraft(draft, { sign: async (r) => (await mockKeys.sign(r)).slice(1) }),
            ).rejects.toThrow(/wrong number of signatures/);
            await expect(
                signDraft(draft, { sign: async (r) => r.map(() => new Uint8Array(64)) }),
            ).rejects.toThrow(SignatureError);
        }
        // A Taproot signature by the untweaked key is not the address's.
        const { draft } = await drafted("taproot");
        await expect(
            signDraft(draft, {
                sign: (requests) =>
                    mockKeys.sign(
                        requests.map((r) => (r.kind === "schnorr" ? { ...r, tweak: undefined } : r)),
                    ),
            }),
        ).rejects.toThrow(SignatureError);
    });

    it("refuses a draft that is not what its PSBT says", async () => {
        const { accounts, draft } = await drafted("segwit");
        const [step] = draft.steps;
        // An input said to be signed for by another address.
        const elsewhere = { ...step, signers: [accounts.segwit.address(0, 5), step.signers[1]] };
        expect(() => unsignedStep(elsewhere)).toThrow(/not all this wallet's/);
        expect(() => unsignedStep({ ...step, signers: step.signers.slice(1) })).toThrow(
            /not all this wallet's/,
        );
        // A fee other than the one the transaction pays.
        await expect(
            signDraft({ ...draft, steps: [{ ...step, fee: step.fee + 1n }] }, mockKeys),
        ).rejects.toThrow(/not the one reviewed/);
    });
});
