import { describe, expect, it, vi } from "vitest";

import { SEND_EARLY_MS } from "@/miner/batch";
import { fromHex } from "@/miner/bytes";
import { SPIN_MS } from "@/miner/spin";

import { amount, closes, collectable, collectedEver, firstNonce, inRounds, keptBatch, type Me, notCollected, ready, readyNow, type Round, roundToMine, span, windowOf, workOf } from "./rounds";

const round = (window: number, mine: Round["mine"] = null): Round => ({
    window,
    seed: new Uint8Array(32).fill(window % 251),
    difficulty: 12,
    program: new Uint8Array(32).fill(7),
    token: 3,
    pot: 340_277n,
    weight: 0n,
    wins: 0,
    finder: "",
    opensAt: BigInt(window * 420),
    closesAt: BigInt((window + 2) * 420),
    mine,
});
const me = (rounds: Me["rounds"] = [], earned = 0n, paid: Me["paid"] = []): Me => ({ account: "alice", number: 0x0123_4567_89ab_cdefn, token: earned ? 3 : 0, earned, paid, rounds, more: false, collecting: false });
const held = (window: number, share: bigint, token = 3, closed = false) => ({ window, weight: 10_000n, token, share, sending: 0, closesAt: BigInt((window + 2) * 420), closed });

describe("the window of a time", () => {
    it("is its seconds over seven minutes, rounded down", () => {
        expect(windowOf(0)).toBe(0);
        expect(windowOf(419_999)).toBe(0);
        expect(windowOf(420_000)).toBe(1);
        expect(windowOf(1_766_000_000_000)).toBe(4_204_761);
        expect(windowOf(600_000, 300)).toBe(2);
    });
});

describe("the round a spin is made in", () => {
    const now = 1000 * 420_000 + 5_000;
    it("is the newest shown that still takes wins", () => {
        expect(roundToMine([round(1000), round(999)], now)?.window).toBe(1000);
        expect(roundToMine([null, round(999)], now)?.window).toBe(999);
        expect(roundToMine([null, null], now)).toBeUndefined();
        expect(roundToMine(null, now)).toBeUndefined();
    });
    it("is not one with too little time left for a spin and its sending", () => {
        // Round 999 takes wins until window 1001 begins.
        const end = 1001 * 420_000;
        const enough = end - SEND_EARLY_MS - SPIN_MS - 1_000;
        expect(roundToMine([null, round(999)], enough)?.window).toBe(999);
        expect(roundToMine([null, round(999)], end - SEND_EARLY_MS - SPIN_MS)).toBeUndefined();
        expect(roundToMine([null, round(999)], end + 1)).toBeUndefined();
    });
});

/** What `keptBatch` gives to send; null where it gives nothing to send. */
const toSend = (...of: Parameters<typeof keptBatch>) => {
    const got = keptBatch(...of);
    return got === "taken" ? null : got;
};

describe("wins the plugin kept while the page was loaded again", () => {
    // (Difficulty 12: a digest of all zeros is a win; one of all ones is none.)
    const zeros = new Uint8Array(32);
    const kept = { window: 1000, since: 420_100_000, wins: [5, 9, 40].map((nonce) => ({ nonce, digest: zeros })) };
    it("wait again as the batch they were, of the round the page holds", () => {
        const batch = toSend(kept, [round(1001), round(1000)], me());
        expect(batch?.work).toEqual(workOf(round(1000), me()));
        expect(batch?.winners).toEqual([5, 9, 40].map((nonce) => ({ nonce: String(nonce), digest: "0".repeat(64) })));
        expect([batch?.since, batch?.retry]).toEqual([420_100_000, undefined]);
        // (A call that gave no bytes is answered in hex, IN CAPITAL LETTERS as the host writes bytes, and a
        // large nonce in its digits. The page's own digests are in small letters.)
        const asText = { ...kept, since: "420100000", wins: [{ nonce: "18446744073709551615", digest: "0000AB" + "0".repeat(56) + "EF" }] };
        expect(toSend(asText, [round(1000)], me())?.winners).toEqual([{ nonce: "18446744073709551615", digest: "0000ab" + "0".repeat(56) + "ef" }]);
    });
    it("are sent as far as the chain has not taken them", () => {
        const taken = (next: bigint) => [round(1000, { weight: 1n, next, share: 1n, sending: 0 })];
        expect(toSend(kept, taken(9n), me())?.winners.map((w) => w.nonce)).toEqual(["9", "40"]);
        expect(toSend(kept, taken(10n), me())?.winners.map((w) => w.nonce)).toEqual(["40"]);
        // The chain has them all: nothing of it is kept any longer.
        expect(keptBatch(kept, taken(41n), me())).toBe("taken");
    });
    it("are not sent, and stay kept, where their round is not one the page holds, or they are no wins of it", () => {
        expect(keptBatch(null, [round(1000)], me())).toBeNull();
        expect(keptBatch(kept, [round(1002), round(1001)], me())).toBeNull();
        expect(keptBatch(kept, [null], me())).toBeNull();
        expect(keptBatch(kept, undefined, me())).toBeNull();
        const none = { ...kept, wins: [{ nonce: 5, digest: new Uint8Array(32).fill(255) }] };
        expect(keptBatch(none, [round(1000)], me())).toBeNull();
    });
    it("wait again whatever the device's clock says: whether their round still takes them is the chain's to say", () => {
        // Round 1000 takes wins until window 1002 begins. The device's clock is ten minutes past that, and a
        // day past it: the batch is the same, and it is the chain that judges it when it is sent.
        const right = keptBatch(kept, [round(1000)], me());
        vi.useFakeTimers();
        try {
            for (const ahead of [600_000, 86_400_000]) {
                vi.setSystemTime(1002 * 420_000 + ahead);
                expect(keptBatch(kept, [round(1000)], me())).toEqual(right);
            }
        } finally {
            vi.useRealTimers();
        }
        expect(right).not.toBeNull();
    });
});

describe("a spin's work", () => {
    it("is made for the round's seed and difficulty and the account's number", () => {
        const work = workOf(round(1000), me());
        const ticket = fromHex(work.ticket);
        expect(ticket).toHaveLength(41);
        expect([...ticket.subarray(0, 32)]).toEqual(new Array(32).fill(1000 % 251));
        expect(ticket[32]).toBe(12);
        expect(new DataView(ticket.buffer).getBigUint64(33, true)).toBe(0x0123_4567_89ab_cdefn);
        expect(work).toMatchObject({ window: 1000, account: "alice", difficulty: 12, program: "07".repeat(32), closes: 1002 * 420_000 });
    });
    it("begins past what the chain has taken and past what the page has tried", () => {
        expect(firstNonce(round(1000), undefined)).toBe(0n);
        expect(firstNonce(round(1000), 40n)).toBe(40n);
        const taken = round(1000, { weight: 1n, next: 77n, share: 1n, sending: 0 });
        expect(firstNonce(taken, undefined)).toBe(77n);
        expect(firstNonce(taken, 40n)).toBe(77n);
        expect(firstNonce(taken, 78n)).toBe(78n);
    });
});

describe("what is the person's", () => {
    it("can be asked for whenever something is earned or a share is held: the chain judges what has closed", () => {
        expect(collectable(undefined)).toBe(false);
        expect(collectable(me())).toBe(false);
        expect(collectable(me([], 5n))).toBe(true);
        expect(collectable(me([held(1000, 9n)]))).toBe(true);
    });
    it("is ready only where the chain has said so", () => {
        expect(ready(undefined)).toBe(false);
        expect(ready(me([held(1000, 9n)]))).toBe(false);
        expect(ready(me([held(1000, 9n, 3, true), held(1001, 4n)]))).toBe(true);
        expect(ready(me([], 5n))).toBe(true);
    });
    it("says when the first round not yet said closed closes, by the chain's figure", () => {
        expect(closes(undefined)).toBeUndefined();
        expect(closes(me([], 5n))).toBeUndefined();
        expect(closes(me([held(1001, 4n), held(1000, 9n)]))).toBe(1002 * 420_000);
        expect(closes(me([held(1000, 9n, 3, true), held(1001, 4n)]))).toBe(1003 * 420_000);
        expect(closes(me([held(1000, 9n, 3, true)]))).toBeUndefined();
    });
    it("is ready as far as it is earned or of a round the chain has said closed", () => {
        expect(readyNow(undefined, 3)).toBe(0n);
        expect(readyNow(me([held(1000, 9n, 3, true), held(1001, 4n), held(999, 100n, 8, true)], 5n), 3)).toBe(14n);
        expect(readyNow(me([held(1000, 9n)]), 3)).toBe(0n);
    });
    it("is not collected as far as it is earned or of any round of the person's, closed or not", () => {
        expect(notCollected(undefined, 3)).toBe(0n);
        expect(notCollected(me([held(1000, 9n, 3, true), held(1001, 4n), held(999, 100n, 8, true)], 5n), 3)).toBe(18n);
        expect(notCollected(me([], 5n), 8)).toBe(0n);
    });
    it("was collected, ever, as the chain keeps it a token", () => {
        expect(collectedEver(undefined, 3)).toBe(0n);
        expect(collectedEver(me(), 3)).toBe(0n);
        const paid = [{ token: 3, amount: 1_000n }, { token: 8, amount: 7n }];
        expect(collectedEver(me([], 0n, paid), 3)).toBe(1_000n);
        expect(collectedEver(me([held(1000, 9n)], 5n, paid), 8)).toBe(7n);
    });
    it("is summed in one token", () => {
        expect(inRounds(me([held(1000, 9n), held(1001, 4n), held(1002, 100n, 8)]), 3)).toBe(13n);
        expect(inRounds(undefined, 3)).toBe(0n);
    });
    it("is said with the token's places and name", () => {
        expect(amount(340_277n, 4, "PSI")).toBe("34.0277 PSI");
        expect(amount(70_000_0000n, 4, "PSI")).toBe("70,000 PSI");
        expect(amount(5n, 4, "PSI")).toBe("0.0005 PSI");
        expect(amount(12n, 0, "POINT")).toBe("12 POINT");
        expect(amount(0n, 4, "")).toBe("0");
    });
});

describe("a length of time", () => {
    it("is said in seconds, then minutes, then hours", () => {
        expect(span(0.2)).toBe("1 s");
        expect(span(9.13)).toBe("9 s");
        expect(span(89)).toBe("89 s");
        expect(span(90)).toBe("2 min");
        expect(span(5399)).toBe("90 min");
        expect(span(5400)).toBe("1.5 h");
        expect(span(36000)).toBe("10 h");
    });
});
