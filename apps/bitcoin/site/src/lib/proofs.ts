// BRINGING YOUR OWN PROOF. What happened on Bitcoin counts on this network
// only by a proof against a block header the relay has. Nobody's help is
// needed for either: this puts together, from the wallet's own Bitcoin
// server, the headers the relay lacks and the proof of one payment, for
// the app's plugin to send as the signed-in account (`prove_deposit`,
// `bring_headers`).
//
// NOTHING THE SERVER SAYS IS BELIEVED HERE OR ON THE CHAIN: the relay
// checks every header by its proof of work, and the bridge checks the
// payment's place in its block. A server that lies can only make the
// transaction fail.
//
// (No React, no plugin: what to bring, worked out from what the relay says
// and what a server answers. hooks/use-own-proofs.tsx acts on it.)
import type { ProofSource } from "./bitcoin/esplora";
import type { Relay } from "./relay";

/** The most headers one transaction brings: the relay's own bound. */
export const MAX_HEADERS = 32;

/** What `prove_deposit` is handed, beside the output's index. */
export interface DepositProof {
    /** The headers the relay lacks, oldest first; none where it has them. */
    headers: string[];
    raw: string;
    block: string;
    siblings: string[];
    position: number;
}

/** The next thing to do toward a proof. */
export type Step =
    /** Everything is at hand: one transaction proves the payment. */
    | { kind: "prove"; proof: DepositProof }
    /** The relay is more than one transaction's headers behind: these first. */
    | { kind: "headers"; headers: string[] }
    /** Nothing to do yet, and why, in words. */
    | { kind: "wait"; why: string };

type RelaySeen = Pick<Relay, "network" | "height" | "first" | "required" | "paused" | "blocks">;

const n = (height: number) => height.toLocaleString("en");

/**
 * The newest block of the relay's that the server has too, among the
 * blocks the relay shows: where the two chains last agree. Undefined: at
 * none of them (the server is on another network, or far behind).
 */
export const lastShared = async (source: ProofSource, relay: Pick<Relay, "blocks">): Promise<number | undefined> => {
    for (const block of relay.blocks) if ((await source.blockHashAt(block.height)) === block.id) return block.height;
    return undefined;
};

/** The server's headers of the blocks `from` to `to`, oldest first. */
const headersOf = async (source: ProofSource, from: number, to: number): Promise<string[]> => {
    const headers: string[] = [];
    for (let height = from; height <= to; ++height) {
        const hash = await source.blockHashAt(height);
        if (hash === undefined) throw new Error(`Your Bitcoin server has no block ${n(height)}.`);
        headers.push(await source.blockHeader(hash));
    }
    return headers;
};

/**
 * The headers the relay lacks so that it has the server's chain up to
 * `upTo`: none where it has them. More than one transaction's worth: the
 * first 32, and `more` says so.
 */
export const missingHeaders = async (
    source: ProofSource,
    relay: RelaySeen,
    upTo: number,
): Promise<{ headers: string[]; more: boolean } | { wait: string }> => {
    const shared = await lastShared(source, relay);
    if (shared === undefined) return { wait: "Your Bitcoin server and the relay do not have a block in common." };
    // (Where the relay follows another branch, the server's must be brought past the relay's newest block to count.)
    const to = shared < relay.height ? Math.max(upTo, relay.height + 1) : upTo;
    if (to <= shared) return { headers: [], more: false };
    // On Signet a header needs its block's signature, which this page does not bring.
    if (relay.network === "signet") return { wait: `The relay is at block ${n(relay.height)}. On Signet, headers are brought with their block signatures by a relayer.` };
    const tip = await source.tipHeight();
    if (tip < to) return { wait: `Bitcoin is at block ${n(tip)}. Block ${n(to)} is needed.` };
    const last = Math.min(to, shared + MAX_HEADERS);
    return { headers: await headersOf(source, shared + 1, last), more: last < to };
};

/**
 * The next step toward proving the payment `txid` to the bridge: the
 * proof with the headers the relay lacks, or the headers that must be
 * brought first, or why nothing can be done yet.
 */
export const depositStep = async (source: ProofSource, relay: RelaySeen, txid: string): Promise<Step> => {
    if (relay.paused) return { kind: "wait", why: "The relay is stopped." };
    const where = await source.merkleProof(txid);
    if (!where) return { kind: "wait", why: "Bitcoin has not confirmed it yet." };
    if (where.blockHeight < relay.first) return { kind: "wait", why: `It is in block ${n(where.blockHeight)}, before the relay's trusted block ${n(relay.first)}: no proof may name it.` };
    // The block that makes it deep enough: the relay must have it.
    const needed = where.blockHeight + Math.max(relay.required, 1) - 1;
    const missing = await missingHeaders(source, relay, needed);
    if ("wait" in missing) return { kind: "wait", why: missing.wait };
    if (missing.more) return { kind: "headers", headers: missing.headers };
    const block = await source.blockHashAt(where.blockHeight);
    if (block === undefined) return { kind: "wait", why: `Your Bitcoin server has no block ${n(where.blockHeight)}.` };
    return {
        kind: "prove",
        proof: { headers: missing.headers, raw: await source.txHex(txid), block, siblings: where.merkle, position: where.pos },
    };
};

/** How far a person's own proof of one payment is, as the Bridge screen says it. */
export type ProofState =
    | { kind: "working"; what: string }
    | { kind: "waiting"; why: string }
    | { kind: "failed"; why: string };

/** "proving it here…", or why it waits, or why it failed. */
export const proofStateText = (state: ProofState | undefined, own: boolean) =>
    state?.kind === "working"
        ? state.what
        : state?.kind === "waiting"
          ? `waiting: ${state.why}`
          : state?.kind === "failed"
            ? `its proof failed: ${state.why}`
            : own
              ? "its proof is next"
              : "waiting for its proof here";
