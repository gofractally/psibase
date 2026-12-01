import { describe, expect, it } from "vitest";

import type { Account } from "./accounts";
import { parseRecipient } from "./address";
import { SpendError, dustLimit, selectCoins } from "./coinselect";
import {
    MIN_FEE_RATE,
    estimateVsize,
    feeFor,
    feeTiers,
    formatRate,
    parseRate,
    rateOf,
} from "./fees";
import { NETWORKS } from "./networks";
import type { WalletUtxo } from "./scan";
import { fakeTxid, mockAccount } from "./testing";

const net = NETWORKS.testnet4;
const toSegwit = parseRecipient("tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl", net);
const toLegacy = parseRecipient("mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn", net);

const coins = (account: Account, values: bigint[], confirmed = true) =>
    values.map(
        (value, i): WalletUtxo => ({
            txid: fakeTxid(i + 1),
            vout: 0,
            value,
            confirmed,
            address: account.address(0, i),
        }),
    );

const code = (fn: () => unknown) => {
    try {
        fn();
    } catch (e) {
        return e instanceof SpendError ? e.code : `other: ${e}`;
    }
    return "ok";
};

describe("fee rates", () => {
    it("computes fees in integers, rounding up", () => {
        expect(feeFor(141, 1000n)).toBe(141n);
        expect(feeFor(141, 1500n)).toBe(212n); // 211.5
        expect(feeFor(110, 2001n)).toBe(221n); // 220.11
        expect(rateOf(212n, 141)).toBe(1503n);
    });

    it("parses and prints sat/vB", () => {
        expect(parseRate("12")).toBe(12_000n);
        expect(parseRate("1.5")).toBe(1500n);
        expect(parseRate(".25")).toBe(250n);
        expect(parseRate("1.2345")).toBeNull();
        expect(parseRate("abc")).toBeNull();
        expect(parseRate("")).toBeNull();
        expect(formatRate(12_000n)).toBe("12");
        expect(formatRate(1500n)).toBe("1.5");
        expect(formatRate(1001n)).toBe("1.001");
    });

    it("makes three ordered tiers with a floor of 1 sat/vB", () => {
        const tiers = feeTiers({ "1": 25.3, "2": 20, "3": 12.001, "6": 4, "144": 1 });
        expect(tiers.map((t) => [t.id, t.rate])).toEqual([
            ["fast", 25_300n],
            ["normal", 12_001n],
            ["economy", 4000n],
        ]);
        // Quiet mempool: servers report below the relay floor.
        expect(feeTiers({ "1": 0.5, "3": 0.2, "6": 0.1 }).map((t) => t.rate)).toEqual(
            [MIN_FEE_RATE, MIN_FEE_RATE, MIN_FEE_RATE],
        );
        // Missing targets fall to the next one out; no estimates at all, the floor.
        expect(feeTiers({ "2": 9, "25": 3 }).map((t) => t.rate)).toEqual([
            9000n,
            3000n,
            3000n,
        ]);
        expect(feeTiers({}).map((t) => t.rate)).toEqual([1000n, 1000n, 1000n]);
        // A slower tier is never dearer than a faster one.
        expect(feeTiers({ "1": 5, "3": 8, "6": 2 }).map((t) => t.rate)).toEqual([
            5000n,
            5000n,
            2000n,
        ]);
    });

    it("estimates the usual transaction sizes", () => {
        // 1-in 2-out P2WPKH is 141 vB with a 72-byte signature (140.25 → 141).
        expect(estimateVsize(["segwit"], [22, 22])).toBe(141);
        // 1-in 2-out P2TR is 154 vB.
        expect(estimateVsize(["taproot"], [34, 34])).toBe(154);
        expect(estimateVsize(["segwit", "segwit"], [22])).toBe(178);
    });
});

describe("dust", () => {
    it("is 330 for witness outputs and 546 for legacy ones", () => {
        expect(dustLimit(toSegwit.script)).toBe(330n);
        expect(dustLimit(toLegacy.script)).toBe(546n);
        expect(
            dustLimit(
                parseRecipient(
                    "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
                    NETWORKS.mainnet,
                ).script,
            ),
        ).toBe(330n);
        expect(
            dustLimit(
                parseRecipient("2MzQwSSnBHWHqSAqtTVQ6v47XtaisrJa1Vc", net).script,
            ),
        ).toBe(546n);
    });
});

describe("coin selection", async () => {
    const account = await mockAccount("segwit");
    const base = {
        recipientScript: toSegwit.script,
        feeRate: 2000n,
        changeType: "segwit" as const,
    };

    it("takes the largest coin first and returns change", () => {
        const utxos = coins(account, [10_000n, 80_000n, 30_000n]);
        const sel = selectCoins({ ...base, utxos, amount: 50_000n });
        expect(sel.inputs.map((i) => i.value)).toEqual([80_000n]);
        expect(sel.vsize).toBe(141);
        expect(sel.fee).toBe(282n);
        expect(sel.change).toBe(80_000n - 50_000n - 282n);
        expect(sel.amount + sel.fee + sel.change).toBe(80_000n);
    });

    it("adds coins until the amount and fee are covered", () => {
        const utxos = coins(account, [10_000n, 80_000n, 30_000n]);
        const sel = selectCoins({ ...base, utxos, amount: 100_000n });
        expect(sel.inputs.map((i) => i.value)).toEqual([80_000n, 30_000n]);
        expect(sel.fee).toBe(feeFor(estimateVsize(["segwit", "segwit"], [22, 22]), 2000n));
        expect(sel.change).toBe(110_000n - 100_000n - sel.fee);
    });

    it("prefers confirmed coins over larger unconfirmed ones", () => {
        const utxos = [
            ...coins(account, [90_000n], false),
            ...coins(account, [0n, 60_000n]).slice(1),
        ];
        const sel = selectCoins({ ...base, utxos, amount: 20_000n });
        expect(sel.inputs.map((i) => i.value)).toEqual([60_000n]);
    });

    it("folds change below the dust limit into the fee", () => {
        // 1-in 1-out is 110 vB → 220 sats; 100 left over is not worth an output.
        const utxos = coins(account, [50_320n]);
        const sel = selectCoins({ ...base, utxos, amount: 50_000n });
        expect(sel.change).toBe(0n);
        expect(sel.fee).toBe(320n);
        expect(sel.vsize).toBe(110);
        // Exactly at the limit, change is kept: 282 fee + 330 change.
        const kept = selectCoins({
            ...base,
            utxos: coins(account, [50_612n]),
            amount: 50_000n,
        });
        expect(kept.change).toBe(330n);
        expect(kept.fee).toBe(282n);
        // One sat less and it is folded.
        const folded = selectCoins({
            ...base,
            utxos: coins(account, [50_611n]),
            amount: 50_000n,
        });
        expect(folded.change).toBe(0n);
        expect(folded.fee).toBe(611n);
    });

    it("sends everything with 'max', leaving no change", () => {
        const utxos = coins(account, [10_000n, 80_000n, 30_000n]);
        const sel = selectCoins({ ...base, utxos, amount: "max" });
        expect(sel.inputs.length).toBe(3);
        expect(sel.change).toBe(0n);
        expect(sel.fee).toBe(feeFor(estimateVsize(["segwit", "segwit", "segwit"], [22]), 2000n));
        expect(sel.amount).toBe(120_000n - sel.fee);
    });

    it("explains why a payment cannot be made", () => {
        expect(code(() => selectCoins({ ...base, utxos: [], amount: 1000n }))).toBe(
            "no-funds",
        );
        const utxos = coins(account, [50_000n]);
        expect(code(() => selectCoins({ ...base, utxos, amount: 0n }))).toBe("zero");
        expect(code(() => selectCoins({ ...base, utxos, amount: 329n }))).toBe("dust");
        expect(code(() => selectCoins({ ...base, utxos, amount: 330n }))).toBe("ok");
        expect(
            code(() =>
                selectCoins({
                    ...base,
                    utxos,
                    recipientScript: toLegacy.script,
                    amount: 545n,
                }),
            ),
        ).toBe("dust");
        // The amount is there but the fee is not.
        try {
            selectCoins({ ...base, utxos, amount: 50_000n });
            expect.unreachable();
        } catch (e) {
            expect(e).toBeInstanceOf(SpendError);
            const err = e as SpendError;
            expect(err.code).toBe("insufficient");
            expect(err.figures).toEqual({
                available: 50_000n,
                needed: 50_220n,
                fee: 220n,
            });
        }
        // Max of a coin that cannot pay its own way out.
        expect(
            code(() =>
                selectCoins({
                    ...base,
                    utxos: coins(account, [400n]),
                    amount: "max",
                }),
            ),
        ).toBe("dust");
        expect(
            code(() =>
                selectCoins({
                    ...base,
                    utxos: coins(account, [200n]),
                    amount: "max",
                }),
            ),
        ).toBe("insufficient");
    });
});
