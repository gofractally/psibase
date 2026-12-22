import { describe, expect, it } from "vitest";

import { SEND_EARLY_MS } from "@/miner/batch";
import { fromHex } from "@/miner/bytes";
import { SPIN_MS } from "@/miner/spin";

import { amount, closedAt, collectable, firstNonce, inRounds, type Me, type Round, roundToMine, windowEnd, windowOf, workOf } from "./rounds";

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
const me = (rounds: Me["rounds"] = [], earned = 0n): Me => ({ account: "alice", number: 0x0123_4567_89ab_cdefn, token: earned ? 3 : 0, earned, rounds, more: false, collecting: false });
const held = (window: number, share: bigint, token = 3) => ({ window, weight: 10_000n, token, share, sending: 0 });

describe("the window of a time", () => {
    it("is its seconds over seven minutes, rounded down", () => {
        expect(windowOf(0)).toBe(0);
        expect(windowOf(419_999)).toBe(0);
        expect(windowOf(420_000)).toBe(1);
        expect(windowOf(1_766_000_000_000)).toBe(4_204_761);
        expect(windowEnd(4_204_761)).toBe(4_204_762 * 420_000);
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
    it("can be collected when something is earned or a round takes no more wins", () => {
        const closed = windowEnd(1001) + 15_000;
        expect(collectable(undefined, closed)).toBe(false);
        expect(collectable(me(), closed)).toBe(false);
        expect(collectable(me([], 5n), 0)).toBe(true);
        expect(collectable(me([held(1000, 9n)]), closed - 1)).toBe(false);
        expect(collectable(me([held(1000, 9n)]), closed)).toBe(true);
    });
    it("says when the first of the rounds held closes", () => {
        expect(closedAt(undefined)).toBeUndefined();
        expect(closedAt(me([], 5n))).toBeUndefined();
        expect(closedAt(me([held(1001, 4n), held(1000, 9n)]))).toBe(windowEnd(1001) + 15_000);
        expect(closedAt(me([held(1000, 9n)]), 300)).toBe(1002 * 300_000 + 15_000);
        expect(collectable(me([held(1001, 4n), held(1000, 9n)]), windowEnd(1001) + 15_000)).toBe(true);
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
