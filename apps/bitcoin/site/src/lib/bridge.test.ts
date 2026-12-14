import { describe, expect, it } from "vitest";

import type { WalletTx } from "./bitcoin/scan";
import {
    depositPayments,
    depositProgressText,
    depositsInProgress,
    onBridgeNetwork,
    relayText,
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
});

describe("the relay and the network", () => {
    it("writes the newest Bitcoin block the relay has", () => {
        expect(relayText({ relay_height: 91204, relay_time: 100 }, () => "4 minutes ago")).toBe(
            "Bitcoin block 91,204, 4 minutes ago",
        );
    });
    it("the bridge acts only where the wallet looks at the bridge's own Bitcoin network", () => {
        expect(onBridgeNetwork("regtest", "regtest")).toBe(true);
        expect(onBridgeNetwork("testnet4", "regtest")).toBe(false);
        expect(onBridgeNetwork("testnet4", undefined)).toBe(false);
    });
});
