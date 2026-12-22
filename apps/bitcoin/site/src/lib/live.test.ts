// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// ../../client-plugin/tests/page_queries.rs). Nothing is text on the way:
// the real prepared queries are used (src/generated, made when the page is
// built), and the plugin is a stub that hands on the fixture's bytes.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { bridgeQuery } from "../generated/bridge.pql";
import { creditedQuery } from "../generated/credited.pql";
import { payoutQuery } from "../generated/payout.pql";
import { depositFeeText, depositsInProgress, queuedWithdrawals, signedPayouts, withdrawalProgressText } from "./bridge";
import type { LiveItem, LivePlugin } from "./bridge-plugin";
import { watchLive } from "./live";
import { batchStateText } from "./proofs";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

/** A plugin that records the live queries opened and lets the test hand them items. */
const stub = () => {
    const opened: { query: Uint8Array; onItem: (item: LiveItem) => void; closed: boolean }[] = [];
    const plugin = {
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            const one = { query, onItem, closed: false };
            opened.push(one);
            return () => void (one.closed = true);
        },
        onSession: () => () => undefined,
    } as unknown as LivePlugin;
    return { plugin, opened };
};
const item = (name: string, block = 30): LiveItem => ({ block, pending: false, followed: true, answer: fixture(name) });
const outpoints = [`${"aa".repeat(32)}:0`, `${"bb".repeat(32)}:1`];

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared (a field renamed on
    // one side, a variable in another order).
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(bridgeQuery.request({}))).toBe(hex(fixture("bridge.request")));
        expect(hex(creditedQuery.request({ outpoints }))).toBe(hex(fixture("credited.request")));
        expect(hex(payoutQuery.request({ batch: 3 }))).toBe(hex(fixture("payout.request")));
    });

    // THE FAULTS THIS CATCHES: a payment that is being signed read as whole (nothing to send is sent, and fails); a
    // signed payment the page never has whole, so that it waits for somebody else to send it to Bitcoin.
    it("reads a batch's payment as none while it is being signed, and whole once two have signed", () => {
        const { plugin, opened } = stub();
        const waiting = watchLive(plugin, "payout", payoutQuery, { batch: 4 }, null, () => undefined, 0);
        opened[0].onItem(item("payout.waiting.answer"));
        expect([waiting.read().data?.payout, waiting.read().error]).toEqual([null, undefined]);
        waiting.stop();
        const whole = watchLive(plugin, "payout", payoutQuery, { batch: 3 }, null, () => undefined, 0);
        opened[1].onItem(item("payout.answer"));
        expect(whole.read().data?.payout).toBe(`02000000${"ab".repeat(60)}`);
        whole.stop();
    });

    // THE FAULT THIS CATCHES: an answer read as another record than the plugin packed (the page would draw another
    // field's figure), an amount that is not whole satoshis, or a later answer not replacing the one shown.
    it("reads the plugin's answers as the records the page draws, and the next answer replaces the one before", () => {
        const { plugin, opened } = stub();
        let told = 0;
        // (Let go of at once when nobody watches: the page keeps an idle query open for a while.)
        const bridge = watchLive(plugin, "bridge", bridgeQuery, {}, "alice", () => void told++, 0);
        expect(bridge.read().data).toBeUndefined();
        opened[0].onItem(item("bridge.answer"));
        const first = bridge.read().data;
        expect(first?.user).toBe("alice");
        expect(first?.bridge).toEqual({
            ready: true,
            network: "regtest",
            token: 7,
            paused: false,
            reason: "",
            required: 2,
            relayHeight: 14,
            relayTime: 1700000000,
            relayPaused: false,
            minDeposit: 1000n,
            minWithdrawal: 10000n,
            serviceFee: 100n,
            depositFeeBps: 10,
            nextFeeBps: 10,
            nextFeeAt: 0n,
        });
        expect(depositFeeText(first!.bridge!, () => "")).toBe("0.1% of the amount");
        expect(first?.mine?.held).toBe(999000n);
        expect(first?.mine?.addresses).toEqual([{ index: 3, address: "bcrt1qmine" }]);
        expect(first?.mine?.withdrawals).toEqual([
            {
                id: 9n,
                address: "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080",
                amount: 500000n,
                maxFee: 10000n,
                serviceFee: 100n,
                status: 1,
                batch: 3,
                signed: 1,
                txid: "cd".repeat(32),
                due: 0n,
                canCancel: false,
            },
        ]);
        expect(withdrawalProgressText(first!.mine!.withdrawals[0])).toBe("batch 3, signed 1 of 3");
        expect([bridge.read().block, bridge.read().followed, bridge.read().error]).toEqual([30, true, undefined]);

        // The second signer signed: the plugin's next answer, with nothing asked of it.
        opened[0].onItem(item("bridge.signed.answer", 42));
        const signed = bridge.read().data;
        expect(withdrawalProgressText(signed!.mine!.withdrawals[0])).toBe("batch 3, signed 2 of 3");
        // (Whole now: the account's own to send to Bitcoin and to prove.)
        expect(signedPayouts(first!.mine!.withdrawals)).toEqual([]);
        expect(signedPayouts(signed!.mine!.withdrawals)).toEqual([{ batch: 3, txid: "cd".repeat(32) }]);
        expect(signed?.mine?.held).toBe(999000n);
        expect(bridge.read().block).toBe(42);

        // Paid: nothing is on its way, and what was not spent of the fee allowance is held again.
        opened[0].onItem(item("bridge.paid.answer", 43));
        const paid = bridge.read().data;
        expect(paid?.mine?.withdrawals).toEqual([]);
        expect(paid?.mine?.held).toBe(1007800n);
        expect(told).toBe(3);
        expect(opened.length).toBe(1);
        bridge.stop();
        expect(opened[0].closed).toBe(true);

        const credited = watchLive(plugin, "credited", creditedQuery, { outpoints }, "alice", () => undefined);
        opened[1].onItem(item("credited.answer"));
        const said = credited.read().data?.credited;
        expect(said).toEqual([false, true]);
        const payments = [
            { txid: "aa".repeat(32), vout: 0, sats: 2000n, confirmations: 1 },
            { txid: "bb".repeat(32), vout: 1, sats: 5000n, confirmations: 6 },
        ];
        expect(depositsInProgress(payments, said).map((p) => p.vout)).toEqual([0]);
        credited.stop();
    });

    // THE FAULTS THIS CATCHES: the plugin's word on who starts a batch, and when, read as another field's (the line
    // would promise a start nobody makes, or offer a press the bridge refuses); the plugin's refused start not shown.
    it("reads what the plugin says of starting a withdrawal's batch, and the line says it", () => {
        const { plugin, opened } = stub();
        const bridge = watchLive(plugin, "bridge", bridgeQuery, {}, "alice", () => undefined, 0);
        const at = (seconds: number) => `t${seconds}`;
        const line = () => {
            const mine = bridge.read().data!.mine!;
            const [next] = queuedWithdrawals(mine.withdrawals);
            return withdrawalProgressText(mine.withdrawals[0], undefined, batchStateText(undefined, mine.background, mine.startSaid, next.due, mine.startable, at));
        };
        // She allowed the app to start it, and its time has not come.
        opened[0].onItem(item("bridge.waiting.answer", 40));
        expect([bridge.read().data?.mine?.startable, bridge.read().data?.mine?.background, bridge.read().data?.mine?.startSaid]).toEqual([false, true, ""]);
        expect(line()).toBe("waiting for the next batch, from t1766000300, started for you then");
        // The time came, and her client refused the app's own start: the line says why, and the press is hers.
        opened[0].onItem(item("bridge.startable.answer", 40));
        expect([bridge.read().data?.mine?.startable, bridge.read().data?.mine?.background]).toEqual([true, true]);
        expect(line()).toBe(
            "waiting for the next batch, it was not started for you: host: no page asked for this transaction: it needs fuel: a refill is not bought in the background",
        );
        bridge.stop();
    });

    // THE FAULTS THIS CATCHES: a bridge that is not set up read as "could not be read" (or the other way round); a
    // failed read shown as an empty page with no reason.
    it("tells a bridge that is not set up from one that could not be read", () => {
        const { plugin, opened } = stub();
        const none = watchLive(plugin, "bridge", bridgeQuery, {}, null, () => undefined);
        opened[0].onItem(item("bridge.not-set-up.answer"));
        expect([none.read().data?.user, none.read().data?.bridge?.ready, none.read().error]).toEqual(["", false, undefined]);
        expect(none.read().data?.mine).toEqual({ held: 0n, startable: false, background: false, startSaid: "", addresses: [], withdrawals: [] });
        none.stop();

        const failed = watchLive(plugin, "bridge", bridgeQuery, {}, "alice", () => undefined);
        opened[1].onItem(item("bridge.failed.answer"));
        expect(failed.read().data?.bridge).toBeNull();
        expect(failed.read().error).toContain("the node is not answering");
        failed.stop();
    });
});
