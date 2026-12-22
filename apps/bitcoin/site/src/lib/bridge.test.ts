import { describe, expect, it } from "vitest";

import type { WalletTx } from "./bitcoin/scan";
import {
    depositFeeText,
    depositPayments,
    depositProgressText,
    depositsInProgress,
    queuedWithdrawals,
    onBridgeNetwork,
    outpointOf,
    relayText,
    signedPayouts,
    withdrawalProgressText,
} from "./bridge";

const tx = (txid: string, confirmations: number, outputs: [string | undefined, bigint][]): WalletTx =>
    ({
        txid,
        confirmations,
        outputs: outputs.map(([address, value]) => ({ address, script: "", value })),
    }) as unknown as WalletTx;

describe("deposits in progress", () => {
    const history = [
        tx("aa", 0, [
            ["bcrt1qchange", 700n],
            ["bcrt1qbridge", 2000n],
        ]),
        tx("bb", 3, [["bcrt1qbridge", 5000n]]),
        tx("cc", 9, [["bcrt1qsomebody", 1n]]),
    ];

    it("finds the outputs that pay the account's deposit addresses, and only those", () => {
        expect(depositPayments(history, ["bcrt1qbridge"])).toEqual([
            { txid: "aa", vout: 1, sats: 2000n, confirmations: 0 },
            { txid: "bb", vout: 0, sats: 5000n, confirmations: 3 },
        ]);
        expect(depositPayments(history, [])).toEqual([]);
    });

    it("drops what the bridge has credited, and keeps what it has not been asked about", () => {
        const payments = depositPayments(history, ["bcrt1qbridge"]);
        expect(depositsInProgress(payments, [false, true]).map((p) => p.txid)).toEqual(["aa"]);
        expect(depositsInProgress(payments, undefined).map((p) => p.txid)).toEqual(["aa", "bb"]);
        // The bridge's word could not be read: every payment is still shown.
        expect(depositsInProgress(payments, null).map((p) => p.txid)).toEqual(["aa", "bb"]);
    });

    it("names a payment as the bridge is asked about it", () => {
        expect(depositPayments(history, ["bcrt1qbridge"]).map(outpointOf)).toEqual(["aa:1", "bb:0"]);
    });

    it("says how far a deposit is of what the bridge needs", () => {
        expect(depositProgressText(3, 6)).toBe("3 of 6 confirmations");
        expect(depositProgressText(0, 2)).toBe("0 of 2 confirmations");
        expect(depositProgressText(7, 6)).toBe("6 of 6 confirmations, waiting for its proof here");
    });
});

describe("a withdrawal's progress", () => {
    it("names the batch and its signatures once it is in one", () => {
        expect(withdrawalProgressText({ status: 1, batch: 12, signed: 2 })).toBe("batch 12, signed 2 of 3");
        expect(withdrawalProgressText({ status: 0, batch: 0, signed: 0 })).toBe("waiting for the next batch");
        expect(withdrawalProgressText({ status: 5, batch: 0, signed: 0 })).toBe("waiting until the bridge can pay it");
    });

    // THE FAULT THIS CATCHES: "sending it to Bitcoin" said of a payment nobody can send yet (one signature).
    it("says the account's own part once two have signed, and not before", () => {
        expect(withdrawalProgressText({ status: 1, batch: 12, signed: 2 }, "sending it to Bitcoin…")).toBe("batch 12, signed 2 of 3, sending it to Bitcoin…");
        expect(withdrawalProgressText({ status: 1, batch: 12, signed: 1 }, "sending it to Bitcoin…")).toBe("batch 12, signed 1 of 3");
    });

    // THE FAULTS THIS CATCHES: a batch made for a withdrawal that is already in one, or for one whose time the bridge
    // did not say; the newest queued withdrawal worked on before the oldest.
    it("lists the withdrawals that wait for a batch, the oldest first, with the time the bridge named", () => {
        const w = (id: bigint, status: number, due: bigint) => ({ id, status, due });
        expect(queuedWithdrawals([w(9n, 0, 1_766_000_300n), w(4n, 1, 0n), w(7n, 0, 1_766_000_100n), w(8n, 0, 0n), w(6n, 5, 0n)])).toEqual([
            { id: 7n, due: 1_766_000_100 },
            { id: 9n, due: 1_766_000_300 },
        ]);
        expect(withdrawalProgressText({ status: 0, batch: 0, signed: 0 }, undefined, "from 14:32")).toBe("waiting for the next batch, from 14:32");
        // (What is said of a batch is not said of a withdrawal that is in one.)
        expect(withdrawalProgressText({ status: 1, batch: 12, signed: 0 }, undefined, "from 14:32")).toBe("batch 12, signed 0 of 3");
    });

    // THE FAULTS THIS CATCHES: one batch's payment sent once for each withdrawal it pays; a payment that lacks a
    // signature, or that the page was not told the id of, taken as ready.
    it("lists the signed payments, one for each batch, the oldest first", () => {
        const w = (batch: number, signed: number, txid = `${batch}`.padStart(64, "0"), status = 1) => ({ status, batch, signed, txid });
        expect(signedPayouts([w(7, 2), w(5, 3), w(7, 2), w(6, 1), w(8, 2, ""), w(0, 0, "", 0)])).toEqual([
            { batch: 5, txid: "5".padStart(64, "0") },
            { batch: 7, txid: "7".padStart(64, "0") },
        ]);
    });
});

describe("the relay and the network", () => {
    it("writes the newest Bitcoin block the relay has", () => {
        expect(relayText({ relayHeight: 91204, relayTime: 100 }, () => "4 minutes ago")).toBe(
            "Bitcoin block 91,204, 4 minutes ago",
        );
        expect(relayText({ relayHeight: 0, relayTime: 0 }, () => "never")).toBe("Bitcoin block 0");
    });
    it("writes the deposit fee, and a fee that was announced with its first day", () => {
        const day = (seconds: number) => `day ${seconds}`;
        expect(depositFeeText({ depositFeeBps: 10, nextFeeBps: 10, nextFeeAt: 0n }, day)).toBe("0.1% of the amount");
        expect(depositFeeText({ depositFeeBps: 10, nextFeeBps: 25, nextFeeAt: 1800000000n }, day)).toBe(
            "0.1% of the amount (0.25% from day 1800000000)",
        );
        // Announced again at the share that applies: nothing to say.
        expect(depositFeeText({ depositFeeBps: 10, nextFeeBps: 10, nextFeeAt: 1800000000n }, day)).toBe("0.1% of the amount");
    });
    it("the bridge acts only where the wallet looks at the bridge's own Bitcoin network", () => {
        expect(onBridgeNetwork("regtest", "regtest")).toBe(true);
        expect(onBridgeNetwork("testnet4", "regtest")).toBe(false);
        expect(onBridgeNetwork("testnet4", undefined)).toBe(false);
    });
});
