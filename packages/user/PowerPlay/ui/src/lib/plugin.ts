// PowerPlay's client plugin (../../client-plugin/api/src/lib.rs), as this page uses it. The page is a
// VIEW of it: what it shows of the chain is the answer of one of the plugin's live queries (live.ts,
// queries/), and what a person does on the chain here is one of its three intents (`open`, `submit`, `collect`).
// `keep` and `kept` have it keep, on the device, the wins that wait to be sent; `count` and `mute`, what
// the page counts for the person to see and whether they want the machine silent. Nothing is kept in the
// page's own storage, and nothing else is asked of anything. (The tries themselves are made in the page's
// background thread: miner/.)
// (Types only: a local run of the page, with no network behind it, loads nothing of the host's library.
// chain.tsx connects.)
import type { ClientPlugin } from "@psibase/common-lib";

/** A 64-bit number as a call carries it: a number where one holds it, its digits beyond. */
type U64 = number | string;

/** Each method answers the id of the transaction it sent. */
export type Methods = {
    /** Opens the round of the window of now, if nobody has. Anybody may; whoever is first in a window does. */
    open: { args: Record<string, never>; result: string };
    /** Sends wins of the round of `window`: 1 to 16 nonces, ascending. */
    submit: { args: { window: number; nonces: U64[] }; result: string };
    /** Credits the person's shares of rounds that take no more wins, and pays them what is earned. */
    collect: { args: Record<string, never>; result: string };
    /**
     * Keeps the person's wins that wait to be sent, on this device, in the host's storage (not the page's):
     * those of one round, in place of what was kept. No wins: nothing waits of that round any more.
     */
    keep: { args: { window: number; since: U64; wins: { nonce: U64; digest: Uint8Array }[] }; result: null };
    /** What is kept for the person as waiting; null: nothing, or its round is closed by the chain's word. */
    kept: { args: Record<string, never>; result: Kept | null };
    /** Adds to what the page counts for the person to see (a rate other than 0 takes the last one's place); what is kept now. */
    count: { args: { proofs: number; shares: U64; points: U64; rate: number }; result: Counted };
    /** Keeps whether the person wants the machine silent; what is kept now. */
    mute: { args: { muted: boolean }; result: Counted };
};

/** What the plugin keeps for the person to see, on this device: for show. */
export type Counted = { proofs: number; shares: U64; points: U64; rate: number; muted: boolean };

/** Wins kept as waiting, as the plugin hands them back: a digest is bytes, or their hex where the call gave no bytes. */
export type Kept = { window: number; since: U64; wins: { nonce: U64; digest: Uint8Array | string }[] };

/** What the page uses of the plugin's handle (a test plays exactly this). */
export type PowerPlayPlugin = Pick<ClientPlugin<Methods, Record<string, never>>, "call" | "live" | "state" | "onState" | "onSession">;

export const u64 = (value: bigint): U64 => (value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : value.toString());

/** A refusal, in the words it came in. */
export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));
