import { schnorr, secp256k1 } from "@noble/curves/secp256k1.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { hex } from "@scure/base";
import { OutScript, Transaction } from "@scure/btc-signer";
import { hash160 } from "@scure/btc-signer/utils.js";
import { describe, expect, it } from "vitest";

import type { SignRequest, WalletKeys } from "../keys";
import { mockKeys } from "../keys-mock";
import type { Account } from "./accounts";
import { parseRecipient } from "./address";
import { SpendError } from "./coinselect";
import { rateOf } from "./fees";
import { NETWORKS } from "./networks";
import type { WalletTx, WalletUtxo } from "./scan";
import { fakeTxid, mockAccount } from "./testing";
import {
    type Draft,
    RBF_SEQUENCE,
    SignatureError,
    buildUnsigned,
    canBump,
    draftBump,
    draftPayment,
    draftTotals,
    minBumpRate,
    pendingFromDraft,
    signDraft,
} from "./tx";

const net = NETWORKS.testnet4;

// ---- The sighash algorithms written out from BIP143 and BIP341, sharing
// ---- nothing with the code under test but SHA-256. ----

const cat = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
        out.set(p, at);
        at += p.length;
    }
    return out;
};
const u32 = (n: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, n, true);
    return b;
};
const u64 = (n: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, n, true);
    return b;
};
const varBytes = (b: Uint8Array) => cat(Uint8Array.of(b.length), b);
const outpoint = (i: { txid: string; vout: number }) =>
    cat(hex.decode(i.txid).reverse(), u32(i.vout));
const dsha = (b: Uint8Array) => sha256(sha256(b));
const tagged = (tag: string, msg: Uint8Array) => {
    const t = sha256(new TextEncoder().encode(tag));
    return sha256(cat(t, t, msg));
};
const txOut = (o: { script: Uint8Array; amount: bigint }) =>
    cat(u64(o.amount), varBytes(o.script));

const bip143 = (draft: Draft, idx: number) => {
    const input = draft.inputs[idx];
    const scriptCode = cat(
        hex.decode("76a914"),
        hash160(input.address.publicKey),
        hex.decode("88ac"),
    );
    return dsha(
        cat(
            u32(2),
            dsha(cat(...draft.inputs.map(outpoint))),
            dsha(cat(...draft.inputs.map(() => u32(RBF_SEQUENCE)))),
            outpoint(input),
            varBytes(scriptCode),
            u64(input.value),
            u32(RBF_SEQUENCE),
            dsha(cat(...draft.outputs.map(txOut))),
            u32(0),
            u32(1),
        ),
    );
};

const bip341 = (draft: Draft, idx: number) =>
    tagged(
        "TapSighash",
        cat(
            Uint8Array.of(0), // epoch
            Uint8Array.of(0), // SIGHASH_DEFAULT
            u32(2),
            u32(0),
            sha256(cat(...draft.inputs.map(outpoint))),
            sha256(cat(...draft.inputs.map((i) => u64(i.value)))),
            sha256(cat(...draft.inputs.map((i) => varBytes(i.address.script)))),
            sha256(cat(...draft.inputs.map(() => u32(RBF_SEQUENCE)))),
            sha256(cat(...draft.outputs.map(txOut))),
            Uint8Array.of(0), // key path, no annex
            u32(idx),
        ),
    );

const coins = (account: Account, values: bigint[]) =>
    values.map(
        (value, i): WalletUtxo => ({
            txid: fakeTxid(0xa0 + i),
            vout: i,
            value,
            confirmed: true,
            address: account.address(i % 2 ? 1 : 0, i),
        }),
    );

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

describe("spending P2WPKH", async () => {
    const account = await mockAccount("segwit");
    const recipient = parseRecipient("mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn", net);
    const draft = draftPayment({
        account,
        utxos: coins(account, [40_000n, 70_000n, 25_000n]),
        nextChangeIndex: 4,
        recipient,
        amount: 100_000n,
        feeRate: 3000n,
    });

    it("asks for the BIP143 digest of every input", () => {
        expect(draft.inputs.map((i) => i.value)).toEqual([70_000n, 40_000n]);
        const { requests } = buildUnsigned(draft);
        expect(requests.length).toBe(2);
        requests.forEach((r, idx) => {
            expect(r.kind).toBe("ecdsa");
            if (r.kind !== "ecdsa") return;
            expect(r.path).toEqual(draft.inputs[idx].address.path);
            expect(hex.encode(r.digest)).toBe(hex.encode(bip143(draft, idx)));
        });
    });

    it("signs, verifies and finalizes a transaction that parses back", async () => {
        const signed = await signDraft(draft, mockKeys);
        const tx = Transaction.fromRaw(hex.decode(signed.hex));
        expect(tx.id).toBe(signed.txid);
        expect(tx.version).toBe(2);
        expect(tx.lockTime).toBe(0);
        expect(tx.inputsLength).toBe(2);

        for (let idx = 0; idx < tx.inputsLength; idx++) {
            const input = tx.getInput(idx);
            const spent = draft.inputs[idx];
            expect(hex.encode(input.txid!)).toBe(spent.txid);
            expect(input.index).toBe(spent.vout);
            expect(input.sequence).toBe(0xfffffffd);
            expect(input.finalScriptSig?.length ?? 0).toBe(0);
            const [sig, pub] = input.finalScriptWitness!;
            // The witness key is the one the coin is locked to.
            expect(hex.encode(spent.address.script)).toBe(
                `0014${hex.encode(hash160(pub))}`,
            );
            // DER signature plus SIGHASH_ALL, valid for the BIP143 digest.
            expect(sig[sig.length - 1]).toBe(1);
            const parsed = secp256k1.Signature.fromBytes(
                sig.subarray(0, -1),
                "der",
            );
            expect(parsed.hasHighS()).toBe(false);
            expect(
                secp256k1.verify(parsed.toBytes("compact"), bip143(draft, idx), pub, {
                    prehash: false,
                    format: "compact",
                }),
            ).toBe(true);
        }

        expect(tx.outputsLength).toBe(2);
        expect(tx.getOutputAddress(0, net.address)).toBe(recipient.address);
        expect(tx.getOutput(0).amount).toBe(100_000n);
        expect(tx.getOutputAddress(1, net.address)).toBe(
            account.address(1, 4).address,
        );
        const change = tx.getOutput(1).amount!;
        expect(110_000n - 100_000n - change).toBe(signed.fee);
        expect(signed.fee).toBe(draft.fee);
        // The estimate is an upper bound, within a vbyte of the real size.
        expect(signed.vsize).toBeLessThanOrEqual(draft.vsize);
        expect(draft.vsize - signed.vsize).toBeLessThanOrEqual(1);
        expect(rateOf(signed.fee, signed.vsize)).toBeGreaterThanOrEqual(3000n);

        const totals = draftTotals(draft);
        expect(totals.sent).toBe(100_000n);
        expect(totals.total).toBe(100_000n + draft.fee);
    });

    it("refuses signatures that are not from the expected key", async () => {
        const wrongKey: WalletKeys = {
            ...mockKeys,
            sign: (requests) =>
                mockKeys.sign(
                    requests.map((r) => ({ ...r, path: [...r.path.slice(0, -1), 99] })),
                ),
        };
        await expect(signDraft(draft, wrongKey)).rejects.toThrow(SignatureError);

        const swapped: WalletKeys = {
            ...mockKeys,
            sign: async (requests) => (await mockKeys.sign(requests)).reverse(),
        };
        await expect(signDraft(draft, swapped)).rejects.toThrow(/input 1/);

        const tooFew: WalletKeys = {
            ...mockKeys,
            sign: async (requests) => (await mockKeys.sign(requests)).slice(1),
        };
        await expect(signDraft(draft, tooFew)).rejects.toThrow(/wrong number/);

        const highS: WalletKeys = {
            ...mockKeys,
            sign: async (requests) =>
                (await mockKeys.sign(requests)).map((sig) => {
                    const s = secp256k1.Signature.fromBytes(sig, "compact");
                    return new secp256k1.Signature(
                        s.r,
                        secp256k1.CURVE.n - s.s,
                    ).toBytes("compact");
                }),
        };
        await expect(signDraft(draft, highS)).rejects.toThrow(SignatureError);
    });

    it("refuses a draft whose amounts do not add up", () => {
        expect(() => buildUnsigned({ ...draft, fee: draft.fee + 1n })).toThrow(
            /add up/,
        );
    });
});

describe("spending P2TR", async () => {
    const account = await mockAccount("taproot");
    const recipient = parseRecipient(
        "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl",
        net,
    );
    const draft = draftPayment({
        account,
        utxos: coins(account, [30_000n, 55_000n, 20_000n]),
        nextChangeIndex: 0,
        recipient,
        amount: 60_000n,
        feeRate: 5500n,
    });

    it("asks for the BIP341 key-path message with the taproot tweak", () => {
        const { requests } = buildUnsigned(draft);
        expect(requests.length).toBe(2);
        requests.forEach((r, idx) => {
            expect(r.kind).toBe("schnorr");
            if (r.kind !== "schnorr") return;
            const a = draft.inputs[idx].address;
            expect(r.path).toEqual(a.path);
            expect(hex.encode(r.message)).toBe(hex.encode(bip341(draft, idx)));
            // t = H_TapTweak(internal key), written out.
            expect(hex.encode(r.tweak!)).toBe(
                hex.encode(tagged("TapTweak", a.publicKey.subarray(1))),
            );
        });
    });

    it("signs, verifies and finalizes a transaction that parses back", async () => {
        const signed = await signDraft(draft, mockKeys);
        const tx = Transaction.fromRaw(hex.decode(signed.hex));
        expect(tx.id).toBe(signed.txid);
        expect(tx.inputsLength).toBe(2);
        for (let idx = 0; idx < tx.inputsLength; idx++) {
            const input = tx.getInput(idx);
            expect(input.sequence).toBe(0xfffffffd);
            const witness = input.finalScriptWitness!;
            expect(witness.length).toBe(1);
            expect(witness[0].length).toBe(64);
            // Valid for the key in the coin's script: OP_1 <32-byte key>.
            const outputKey = draft.inputs[idx].address.script.subarray(2);
            expect(schnorr.verify(witness[0], bip341(draft, idx), outputKey)).toBe(
                true,
            );
        }
        expect(tx.getOutputAddress(0, net.address)).toBe(recipient.address);
        expect(tx.getOutput(0).amount).toBe(60_000n);
        expect(tx.getOutputAddress(1, net.address)).toBe(
            account.address(1, 0).address,
        );
        expect(85_000n - 60_000n - tx.getOutput(1).amount!).toBe(signed.fee);
        expect(signed.fee).toBe(draft.fee);
        expect(signed.vsize).toBeLessThanOrEqual(draft.vsize);
        expect(draft.vsize - signed.vsize).toBeLessThanOrEqual(1);
    });

    it("refuses an untweaked or foreign signature", async () => {
        const untweaked: WalletKeys = {
            ...mockKeys,
            sign: (requests) =>
                mockKeys.sign(
                    requests.map(
                        (r): SignRequest =>
                            r.kind === "schnorr" ? { ...r, tweak: undefined } : r,
                    ),
                ),
        };
        await expect(signDraft(draft, untweaked)).rejects.toThrow(SignatureError);
        const garbage: WalletKeys = {
            ...mockKeys,
            sign: async (requests) => requests.map(() => new Uint8Array(64).fill(7)),
        };
        await expect(signDraft(draft, garbage)).rejects.toThrow(SignatureError);
    });

    it("sends the whole balance with no change", async () => {
        const all = draftPayment({
            account,
            utxos: coins(account, [30_000n, 55_000n]),
            nextChangeIndex: 0,
            recipient,
            amount: "max",
            feeRate: 1000n,
        });
        expect(all.outputs.length).toBe(1);
        const signed = await signDraft(all, mockKeys);
        const tx = Transaction.fromRaw(hex.decode(signed.hex));
        expect(tx.outputsLength).toBe(1);
        expect(tx.getOutput(0).amount).toBe(85_000n - signed.fee);
    });
});

describe("after broadcast and fee bumps", async () => {
    const account = await mockAccount("segwit");
    const recipient = parseRecipient(
        "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl",
        net,
    );
    const draft = draftPayment({
        account,
        utxos: coins(account, [70_000n]),
        nextChangeIndex: 2,
        recipient,
        amount: 20_000n,
        feeRate: 2000n,
    });
    const signed = await signDraft(draft, mockKeys);
    const pending = pendingFromDraft(draft, signed, 1_800_000_000);
    const sent: WalletTx = pending.tx;

    it("describes the payment as a pending send", () => {
        expect(sent.direction).toBe("sent");
        expect(sent.amount).toBe(20_000n);
        expect(sent.net).toBe(-(20_000n + signed.fee));
        expect(sent.confirmed).toBe(false);
        expect(sent.counterparty).toBe(recipient.address);
        expect(pending.change).toMatchObject({
            txid: signed.txid,
            vout: 1,
            value: 70_000n - 20_000n - signed.fee,
            confirmed: false,
        });
        expect(pending.change!.address.chain).toBe(1);
        expect(pending.change!.address.index).toBe(2);
    });

    it("rebuilds with the same inputs and payee, paying more from change", async () => {
        expect(canBump(sent)).toBe(true);
        const floor = minBumpRate(sent);
        expect(floor).toBeGreaterThanOrEqual(3000n);
        const bump = draftBump(sent, 10_000n);
        expect(bump.replaces).toBe(sent.txid);
        expect(bump.inputs.map((i) => `${i.txid}:${i.vout}`)).toEqual(
            draft.inputs.map((i) => `${i.txid}:${i.vout}`),
        );
        expect(bump.outputs[0]).toMatchObject({
            address: recipient.address,
            amount: 20_000n,
        });
        expect(bump.outputs[0].change).toBeUndefined();
        expect(bump.fee).toBe(1410n);
        expect(bump.outputs[1].amount).toBe(70_000n - 20_000n - 1410n);
        expect(bump.outputs[1].change?.index).toBe(2);
        const resigned = await signDraft(bump, mockKeys);
        expect(resigned.txid).not.toBe(signed.txid);
        expect(resigned.fee).toBeGreaterThan(signed.fee);
    });

    it("refuses a bump below the replacement rules, or with nothing to draw on", () => {
        const codeOf = (fn: () => unknown) => {
            try {
                fn();
            } catch (e) {
                return e instanceof SpendError ? e.code : `other: ${e}`;
            }
            return "ok";
        };
        expect(codeOf(() => draftBump(sent, 2500n))).toBe("bump-too-low");
        expect(codeOf(() => draftBump(sent, minBumpRate(sent)))).toBe("ok");
        expect(codeOf(() => draftBump(sent, 500_000n))).toBe("insufficient");
        expect(canBump({ ...sent, confirmed: true })).toBe(false);
        expect(canBump({ ...sent, rbf: false })).toBe(false);
        expect(canBump({ ...sent, outputs: sent.outputs.slice(0, 1) })).toBe(false);
        expect(
            codeOf(() => draftBump({ ...sent, outputs: sent.outputs.slice(0, 1) }, 9000n)),
        ).toBe("bump-no-change");
    });

    it("drops change that would become dust and gives it to the fee", () => {
        // Change is 49,718; a rate that leaves under 330 of it.
        const rate = ((49_718n + 282n - 200n) * 1000n) / 141n;
        const bump = draftBump(sent, rate);
        expect(bump.outputs.length).toBe(1);
        expect(bump.fee).toBe(50_000n);
        expect(bump.vsize).toBe(110);
    });
});
