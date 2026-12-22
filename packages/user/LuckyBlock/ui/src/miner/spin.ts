import type { Work } from "@/lib/plugin";

import { toHex, TICKET_BYTES } from "./pow";

export const SPIN_MS = 3_000;
export const SETTLE_MS = 1_300;
export const PRACTICE_BITS = 14;
export const MAX_BATCH = 100;

export type Winner = { nonce: string; digest: string };

export type SpinResult = {
    reels: [number, number, number];
    award: number;
    slot: number;
    pointUnits: number;
    shareUnits: number;
    localOnly: boolean;
    work: Work;
    attempts: number;
    digest: string;
    gas: number;
    bits: number;
    nonce: string;
    winners: Winner[];
};

export type WorkerRequest = { id: number; ticket: string; practice: boolean; deadline: number; limit?: number };
// A practice game can reserve one following window. A null reservation
// disarms auto play while the active search finishes.
export type QueuePractice = {
    after: number;
    next: { id: number; ticket: string; durationMs: number } | null;
};

export type Progress = {
    attempts: number;
    elapsedMs: number;
    digest: string;
    rewardUnits: number;
};
export type WorkerReply =
    | ({ kind: "progress"; id: number } & Progress)
    | ({ kind: "complete"; id: number; nextId?: number; bits: number; gas: number; nonce: string; winners: Winner[] } & Progress)
    | { kind: "error"; id: number; message: string };

export function practiceWork(): Work {
    const ticket = new Uint8Array(TICKET_BYTES);
    crypto.getRandomValues(ticket.subarray(0, 32));
    ticket[32] = PRACTICE_BITS;
    new DataView(ticket.buffer).setBigUint64(33, 1n, true);
    const now = Math.floor(Date.now() / 1_000);
    return {
        active: true, account: "Practice", ticket: toHex(ticket), seed: toHex(ticket.subarray(0, 32)),
        difficulty: PRACTICE_BITS, round: String(Math.floor(now / 30)), expires_at: String(now + 30),
        epoch: String(Math.floor(now / 300)), owner_sequence: "0", block_num: 0, token: 0, target_shares_per_block: 100,
    };
}
