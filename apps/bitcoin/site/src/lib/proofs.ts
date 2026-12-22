// BRINGING YOUR OWN PROOF. What happened on Bitcoin counts on this network
// only by a proof against a block header the relay has. Nobody's help is
// needed for either: this puts together, from the wallet's own Bitcoin
// server, the headers the relay lacks and the proof of one payment, for
// the app's plugin to send as the signed-in account (`prove_deposit`,
// `prove_payout`, `bring_headers`).
//
// A PAYMENT OUT is the same from the other side: once two of the three
// signers have signed a batch's Bitcoin transaction, it is whole and
// public on this network. Whoever it pays sends it to Bitcoin (their own
// server), and when Bitcoin has confirmed it brings its proof, which
// settles the withdrawal here. Nobody else's relayer is waited for.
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

/** What `prove_deposit` is handed, beside the output's index; and `prove_payout`, whole. */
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
 * The proof that the transaction `txid` is in a Bitcoin block deep enough
 * to count, with the headers the relay lacks; or the headers that must be
 * brought first; or why nothing can be done yet. `unconfirmed`: Bitcoin
 * has it in no block. `raw`: the transaction, where it is at hand (the
 * server is asked otherwise).
 */
const placed = async (source: ProofSource, relay: RelaySeen, txid: string, raw?: string): Promise<Step | { kind: "unconfirmed" }> => {
    if (relay.paused) return { kind: "wait", why: "The relay is stopped." };
    const where = await source.merkleProof(txid);
    if (!where) return { kind: "unconfirmed" };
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
        proof: { headers: missing.headers, raw: raw ?? (await source.txHex(txid)), block, siblings: where.merkle, position: where.pos },
    };
};

/**
 * The next step toward proving the payment `txid` to the bridge: the
 * proof with the headers the relay lacks, or the headers that must be
 * brought first, or why nothing can be done yet.
 */
export const depositStep = async (source: ProofSource, relay: RelaySeen, txid: string): Promise<Step> => {
    const step = await placed(source, relay, txid);
    return step.kind === "unconfirmed" ? { kind: "wait", why: "Bitcoin has not confirmed it yet." } : step;
};

/** The next thing to do toward a payment out being settled. */
export type PayoutStep =
    | Step
    /** Bitcoin does not have the transaction: it is sent there (this is it, whole). */
    | { kind: "send"; raw: string };

/**
 * The next step toward settling a batch's payment `txid`, which two
 * signers have signed: send it to Bitcoin where Bitcoin does not have it
 * (`raw`: the whole transaction as the bridge has it; undefined: not at
 * hand yet), then its proof as for a deposit.
 */
export const payoutStep = async (source: ProofSource, relay: RelaySeen, txid: string, raw: string | undefined): Promise<PayoutStep> => {
    const step = await placed(source, relay, txid, raw);
    if (step.kind !== "unconfirmed") return step;
    if (await source.hasTx(txid)) return { kind: "wait", why: "Bitcoin has not confirmed it yet." };
    return raw === undefined ? { kind: "wait", why: "The signed transaction is being read." } : { kind: "send", raw };
};

/** How far a person's own proof of one payment is, as the Bridge screen says it. */
export type ProofState =
    | { kind: "working"; what: string }
    | { kind: "waiting"; why: string }
    /** It can be done now, and waits for the person's press: Bitcoin was looked at, nothing was sent. */
    | { kind: "ready"; what: "send" | "prove" | "headers" }
    | { kind: "failed"; why: string };

/**
 * What one try may send. Each is the caller's to do: `headers` and
 * `prove` are a transaction of this network signed as the account (the
 * plugin's `bring_headers`; `prove_deposit` or `prove_payout`), on the
 * account's fuel; `broadcast` hands a signed payment out to Bitcoin.
 */
export interface Sends {
    headers: (headers: string[]) => Promise<void>;
    prove: (proof: DepositProof) => Promise<void>;
    broadcast: (raw: string) => Promise<void>;
}

const count = (headers: string[]) => `${headers.length} Bitcoin header${headers.length === 1 ? "" : "s"}`;

/** The two steps that are a transaction here: the headers first, or the proof with the headers it stands on. */
const bring = async (step: Exclude<Step, { kind: "wait" }>, sends: Pick<Sends, "headers" | "prove">, say: (state: ProofState) => void, proven: string) => {
    if (step.kind === "headers") {
        say({ kind: "working", what: `bringing ${count(step.headers)} to the relay…` });
        await sends.headers(step.headers);
        // (The relay's next word is what has the rest looked at.)
        say({ kind: "working", what: "more Bitcoin headers to bring…" });
    } else {
        say({ kind: "working", what: step.proof.headers.length ? `bringing ${count(step.proof.headers)} and its proof…` : "bringing its proof…" });
        await sends.prove(step.proof);
        // (The bridge's own word of it takes the line away.)
        say({ kind: "working", what: proven });
    }
};

/**
 * ONE TRY toward proving the payment in `txid`. It reads the Bitcoin
 * server, and then, WITH `send` ONLY, sends what is next (one
 * transaction). Without `send` NOTHING IS SENT: it says what waits for the
 * person's press (`ready`). `send` is the person's press, or their word
 * that the page need not ask each time ("Your part"; off unless they
 * switched it on).
 */
export const tryDeposit = async (
    source: ProofSource,
    relay: RelaySeen,
    txid: string,
    send: boolean,
    sends: Pick<Sends, "headers" | "prove">,
    say: (state: ProofState) => void,
) => {
    const step = await depositStep(source, relay, txid);
    if (step.kind === "wait") say({ kind: "waiting", why: step.why });
    else if (!send) say({ kind: "ready", what: step.kind });
    else await bring(step, sends, say, "proven, being credited…");
};

/**
 * ONE TRY toward settling the signed payment out `txid` (`raw`: the whole
 * transaction as the bridge has it). As `tryDeposit`: without `send` it
 * looks and sends nothing, not to this network and not to Bitcoin.
 */
export const tryPayout = async (
    source: ProofSource,
    relay: RelaySeen,
    txid: string,
    raw: string | undefined,
    send: boolean,
    sends: Sends,
    say: (state: ProofState) => void,
) => {
    const step = await payoutStep(source, relay, txid, raw);
    if (step.kind === "wait") say({ kind: "waiting", why: step.why });
    else if (!send) say({ kind: "ready", what: step.kind });
    else if (step.kind === "send") {
        say({ kind: "working", what: "sending it to Bitcoin…" });
        await sends.broadcast(step.raw);
        // (The wallet's next look at Bitcoin, or the relay's next block, is what has it looked at again.)
        say({ kind: "waiting", why: "Sent to Bitcoin, waiting for a block." });
    } else await bring(step, sends, say, "proven, being settled…");
};

/** What a proof costs the person, said wherever one waits for their press. */
export const COSTS = "(uses your fuel)";

/** How a payment out that is signed is named among the proofs' states: by its batch. */
export const payoutKey = (batch: number) => `payout:${batch}`;

/** How a withdrawal that waits for its batch is named among the proofs' states: by its number. */
export const batchKey = (id: bigint) => `batch:${id}`;

/**
 * What is said after "waiting for the next batch": from when it can be
 * started (`at` writes that time) and whether the app starts it then
 * (`background`: the person allowed that in their client), or how far
 * the person's own start is, or why the app's own was refused (`said`,
 * the plugin's word). `startable`: the plugin says the press is offered.
 */
export const batchStateText = (
    state: ProofState | undefined,
    background: boolean,
    said: string,
    due: number,
    startable: boolean,
    at: (seconds: number) => string,
) =>
    state?.kind === "working"
        ? state.what
        : state?.kind === "failed"
          ? `it could not be started: ${state.why}`
          : said !== ""
            ? `it was not started for you: ${said}`
            : startable
              ? `waiting for you to start it ${COSTS}`
              : `from ${at(due)}${background ? ", started for you then" : ""}`;

/**
 * What "Your part" says of the app starting payments out itself: whether
 * the person allowed it (`on`, the plugin's word of their client's
 * setting), and what became of their last "Allow".
 */
export const backgroundText = (on: boolean, allowed: { on: boolean } | { failed: string } | undefined) =>
    on
        ? `On: started when each is due, while this app is open ${COSTS}. Home tells you of each.`
        : allowed !== undefined && "failed" in allowed
          ? `Off: you could not be asked: ${allowed.failed}`
          : allowed !== undefined
            ? "Off: each waits for your press. To allow it, switch on Background transactions for this app in Home's settings."
            : "Off: each waits for your press.";

/** How far a signed payment out is on its way to Bitcoin and back, as the Bridge screen says it. */
export const payoutStateText = (state: ProofState | undefined, own: boolean) =>
    state?.kind === "working"
        ? state.what
        : state?.kind === "waiting"
          ? state.why.replace(/\.$/, "")
          : state?.kind === "failed"
            ? `it failed: ${state.why}`
            : state?.kind === "ready"
              ? state.what === "send"
                  ? "waiting for you to send it to Bitcoin"
                  : `confirmed on Bitcoin, ${waitsForYou(state.what)}`
              : own
                ? "sending it to Bitcoin is next"
                : "waiting for you to send it to Bitcoin";

/** What a proof that waits for the person's press says, with what it costs them. */
const waitsForYou = (what: "prove" | "headers") => `waiting for you to ${what === "prove" ? "prove it" : "bring Bitcoin headers"} ${COSTS}`;

/** "proving it here…", or why it waits, or why it failed. */
export const proofStateText = (state: ProofState | undefined, own: boolean) =>
    state?.kind === "working"
        ? state.what
        : state?.kind === "waiting"
          ? `waiting: ${state.why}`
          : state?.kind === "failed"
            ? `its proof failed: ${state.why}`
            : state?.kind === "ready" && state.what !== "send"
              ? waitsForYou(state.what)
              : own
                ? "its proof is next"
                : waitsForYou("prove");

/** What the button beside a payment in says. */
export const proofButtonText = (state: ProofState | undefined) =>
    state?.kind === "failed" ? "Try again" : state?.kind === "ready" && state.what === "headers" ? "Bring headers" : "Prove it now";

/** What the button beside a signed payment out says. */
export const payoutButtonText = (state: ProofState | undefined) =>
    state?.kind === "failed"
        ? "Try again"
        : state?.kind === "waiting"
          ? "Look again"
          : state?.kind === "ready" && state.what !== "send"
            ? proofButtonText(state)
            : "Send it now";

/**
 * Whether a press on a signed payment out's button may send. "Look again"
 * (it waits for Bitcoin) only looks where the page is not to send unasked:
 * what it finds then waits for a press of a button that says what it does.
 */
export const payoutPressSends = (state: ProofState | undefined, own: boolean) => own || state?.kind !== "waiting";
