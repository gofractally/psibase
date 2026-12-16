// THE BOOT'S TRANSACTIONS, SENT ONE AT A TIME, AND WHAT THE SCREEN SHOWS OF
// THEM (gofractally/psibase#2529).
//
// WHAT CAN AND CANNOT BE DONE WHEN ONE FAILS. A chain is booted by a first
// block and a list of transactions after it, and the first block NAMES THE
// HASH OF EVERY ONE OF THEM (`Transact::startBoot`,
// rust/psibase/src/boot.rs). Until all of them have run, in order, the
// chain takes nothing else. So:
//
//   - a failed transaction can only be sent again AS IT IS. Built again
//     (another expiration) it has another hash, and the chain refuses it;
//   - none can be skipped: the packages of a boot are one piece. (Their
//     actions also share transactions: there is not one transaction per
//     package to leave out.)
//   - sending one twice cannot apply it twice: the chain takes each named
//     hash once, in order. One that was applied though its answer was lost
//     is refused when sent again ("Wrong transaction during boot"), and
//     that refusal, on a transaction sent AGAIN, is the chain saying it is
//     past it: the run goes on.
//
// Their expiration is therefore set far ahead when they are built
// (wasm/src/lib.rs): the chain does not hold a boot's transactions to the
// short window of ordinary ones, and a slow connection must not outrun it.
//
// NO WAIT IS WITHOUT A BOUND. The pushes go over a connection that may go
// quiet (a node far away, a forward that drops): an answer that never comes
// and never fails either would leave the run waiting for ever, with the
// boot whole on the node and nothing on the screen. So a push that has not
// been answered in `patience` is not waited for in silence. The run asks
// THE NODE where the boot stands (`BootSender.state`: x-admin's GET /boot,
// the chain's own record of the boot's transactions still to run):
//
//   - the node has the transaction (its answer was lost): the run goes on
//     with the next one; where it was the last, the boot is done;
//   - the node has not taken it: the screen says what is waited for and
//     since when, and offers "Try again" (the same transaction, as it is);
//     the node is asked again every `again`, and the answer is still taken
//     if it comes;
//   - the node cannot be asked: that is said, with "Try again". Nothing is
//     assumed of a node that did not answer.
//
// The same question settles a push that FAILED without an answer: where the
// node has the transaction, nothing failed.
//
// A FAILURE NEVER LEAVES NOTHING TO PRESS: the view names the step, says
// the node's own words (or, with no answer, that in plain words), and
// offers "Try again". Nothing is sent again by itself.
//
// Nothing here reads `window` or the wasm: the page gives the plan and the
// two pushes (src/lib/boot-chain.ts), a test its own
// (test/boot-run.test.mjs).
import { type TransactionTrace, failureLines } from "./action-stack.ts";

export interface BootPlan {
    /** The first block's transactions, packed: pushed whole. */
    boot: Uint8Array;
    /**
     * The transactions after it, in order. While one is out, the labels
     * `[completed, started)` are in progress; those below are done.
     */
    transactions: { bytes: Uint8Array; completed: number; started: number }[];
    /** What is installed, step by step, after the first block. */
    labels: string[];
}

/** Where the node says the chain's boot stands (x-admin's GET /boot). */
export interface BootState {
    /** The node has a chain: the first block was taken. */
    chain: boolean;
    /** Every transaction of the boot has run. */
    finished: boolean;
    /** How many of the boot's transactions have not run. */
    left: number;
}

export interface BootSender {
    pushBoot: (bytes: Uint8Array) => Promise<TransactionTrace>;
    push: (bytes: Uint8Array) => Promise<TransactionTrace>;
    /** Asks the node where the boot stands. Without it a push is waited for as long as it takes. */
    state?: () => Promise<BootState>;
}

export type StepStatus = "waiting" | "running" | "done" | "failed";
export type BootControl = "try-again";

export interface BootView {
    phase: "waiting" | "running" | "failed" | "done";
    steps: { label: string; status: StepStatus }[];
    /**
     * How many of the boot's pushes have been sent to the node (the first block is one of them; the one that is out
     * and not yet answered is counted), of how many there are: what the set-up's screen counts as sent
     * (src/lib/boot-setup.ts). What the node APPLIED is the node's to say, not this count.
     */
    progress?: { sent: number; of: number };
    /**
     * A push has not been answered for a while, and the node does not have
     * the transaction (or could not be asked): what is waited for, in
     * words, and what can be pressed. The run is still waiting.
     */
    late?: {
        /** The step that is waited for: "Installing Docs". */
        step: string;
        words: string;
        controls: BootControl[];
        /** This step was refused before as one that cannot pass ([`CANNOT_FINISH`]) and was sent again all the same. */
        cannotFinish?: true;
    };
    failure?: {
        /** The step that failed: "Installing Docs". */
        step: string;
        /** The node's own words; with no answer, that in plain words. */
        words: string;
        /** The actions on the way to the failure, then the words (src/lib/action-stack.ts). */
        lines: string[];
        controls: BootControl[];
        /**
         * A SERVICE OF THE CHAIN REFUSED THE LAST PART OF THE BOOT, the transaction that holds the boot's own last
         * step ([`OPENING_LABEL`]: what the boot does after every package is installed, as the producer's
         * account; it shares its transaction with the steps just before it). Nothing about it changes when it is
         * sent again (it can only be sent as it is, and the chain it runs on is the same), and it cannot be left
         * out, so this chain cannot finish its boot: the page says so, and that the way on is to start over
         * ([`CANNOT_FINISH`]). Not said where the node itself refused (too slow, too large: another try may
         * pass), nor where no answer came.
         */
        cannotFinish?: true;
        /** With `cannotFinish`: it was sent again after that, and refused again ([`CANNOT_FINISH_AGAIN`]). */
        again?: true;
    };
}

/** The label of the boot's own last step (rust/psibase/src/boot.rs, the opening's group). */
export const OPENING_LABEL = "Opening the network";
/** What the page says of a chain whose boot the chain itself refused to finish. */
const cannotFinish = (again: string) =>
    `This network cannot be finished. The chain refused the last part of its set-up, a part can only be sent again exactly as it was${again}: nothing can be changed or left out now. Start over: stop this node, start it again with an empty data folder, and create the network again. What was refused is written above; put that right first. Nothing of value is lost: this network has no accounts or balances of anybody's yet.`;
export const CANNOT_FINISH = cannotFinish(", and it would be refused again");
/** The same, where it WAS sent again and the chain refused it again. */
export const CANNOT_FINISH_AGAIN = cannotFinish(". It was sent again and refused again");

export const FIRST_LABEL = "Initializing chain";
/** What is said of a push that got no answer at all. */
export const NOT_TAKEN = "The node did not take this request: it may be too slow a connection or too large an upload. The node's log says which.";
const PAST_IT = /^Wrong transaction during boot\b/;

const said = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * The node's refusal of a first block while its producer has not yet taken
 * the name the page set a moment before (rust/node/psinode/src/producer.rs,
 * `push_boot`). Nothing was booted: the first block is sent again by itself,
 * `NAME_TRIES` times a second apart, and then it is a failure like any other.
 */
const NO_NAME = "no producer name set";
const NAME_TRIES = 5;

/** How long a push is waited for before the node is asked where the boot stands, and how often it is asked again. */
export const PATIENCE = 60_000;
export const ASK_AGAIN = 15_000;

export const bootRun = (
    plan: BootPlan,
    sender: BootSender,
    onView: (view: BootView) => void = () => undefined,
    {
        wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms)),
        timer = (ms: number) => new Promise<void>((r) => setTimeout(r, ms)),
        patience = PATIENCE,
        again = ASK_AGAIN,
    }: {
        wait?: (ms: number) => Promise<void>;
        /** The clock of the bounds on a push (a test gives its own). */
        timer?: (ms: number) => Promise<void>;
        patience?: number;
        again?: number;
    } = {},
) => {
    const labels = [FIRST_LABEL, ...plan.labels];
    /** -1: the first block; n: `plan.transactions[n]`; past the last: all applied. */
    let at = -1;
    let phase: BootView["phase"] = "waiting";
    let failure: BootView["failure"];
    /** How the transaction at `at` failed before, if it did: the words. */
    let failedBefore: string | undefined;
    let busy = false;
    let late: BootView["late"];
    /** The transaction at `at` was refused as one that cannot pass, and is being sent again. */
    let refusedForGood = false;
    /** How many of the pushes have been sent at least once (the first block is the first). */
    let out = 0;
    /** Ends the wait for the push that is out: "Try again" while it is late. */
    let sendAgain: (() => void) | undefined;

    /** The labels in progress while the transaction at `at` is out. */
    const range = (): [number, number] => {
        if (at < 0) return [0, 1];
        if (at >= plan.transactions.length) return [labels.length, labels.length];
        const { completed, started } = plan.transactions[at];
        return [completed + 1, started + 1];
    };

    const view = (): BootView => {
        const [done, started] = range();
        return {
            phase,
            steps: labels.map((label, i) => ({
                label,
                status: phase === "done" || i < done ? "done" : i < started && phase !== "waiting" ? (phase === "failed" ? "failed" : "running") : "waiting",
            })),
            // (Never fewer than the node is known to have taken: the run may go on from where the node is.)
            progress: { sent: Math.min(Math.max(out, at + 1), plan.transactions.length + 1), of: plan.transactions.length + 1 },
            late,
            failure,
        };
    };

    const stepNow = () => {
        const [done, started] = range();
        return labels.slice(done, Math.max(started, done + 1)).join(", ");
    };

    /**
     * Where the run would go on from, by what the node says: the index of
     * the first transaction it has not run (-1: no chain, the first block
     * is still to be taken; the plan's length: all of them). Nothing where
     * the node cannot be asked.
     */
    const nodeIsAt = async (): Promise<number | undefined> => {
        if (!sender.state) return undefined;
        try {
            const state = await sender.state();
            if (!state.chain) return -1;
            if (state.finished) return plan.transactions.length;
            return Math.max(0, plan.transactions.length - state.left);
        } catch {
            return undefined;
        }
    };

    type Settled = { trace: TransactionTrace } | { lost: unknown } | { ahead: number } | { again: true };

    /**
     * One push, to its end: its answer; that it failed with no answer; that
     * the node has the transaction though no answer came (`ahead`: where to
     * go on from); or that "Try again" was pressed while it was late.
     */
    const pushed = async (): Promise<Settled> => {
        const here = at;
        if (here + 2 > out) {
            out = here + 2;
            show();
        }
        const attempt: Promise<Settled> = (here < 0 ? sender.pushBoot(plan.boot) : sender.push(plan.transactions[here].bytes)).then(
            (trace) => ({ trace }),
            (lost) => ({ lost }),
        );
        if (!sender.state) return attempt;
        const pressed = new Promise<Settled>((resolve) => (sendAgain = () => resolve({ again: true })));
        const since = Date.now();
        try {
            for (let first = true; ; first = false) {
                const settled = await Promise.race([attempt, pressed, timer(first ? patience : again).then(() => undefined)]);
                if (settled) return settled;
                // Not answered in time: the node is asked.
                const node = await nodeIsAt();
                if (node !== undefined && node > here) return { ahead: node };
                const seconds = Math.max(1, Math.round((Date.now() - since) / 1000));
                late = {
                    step: stepNow(),
                    words:
                        node === undefined
                            ? `The node has not answered for this step in ${seconds} s, and it could not be asked where the boot stands. Still waiting for its answer.`
                            : `The node has not answered for this step in ${seconds} s, and says it has not taken it. Still waiting for its answer.`,
                    controls: ["try-again"],
                    ...(refusedForGood ? { cannotFinish: true as const } : {}),
                };
                show();
            }
        } finally {
            sendAgain = undefined;
            late = undefined;
        }
    };

    const show = () => onView(view());

    /** `refused`: the answer was a refusal by a service of the chain (not the node's own, and not a request that got no answer). */
    const fail = (words: string, lines: string[], refused = false) => {
        const [done, started] = range();
        const failed = labels.slice(done, Math.max(started, done + 1));
        phase = "failed";
        failedBefore = words;
        const before = refusedForGood;
        refusedForGood = refused && failed.includes(OPENING_LABEL);
        failure = { step: failed.join(", "), words, lines, controls: ["try-again"], ...(refusedForGood ? { cannotFinish: true as const, ...(before ? { again: true as const } : {}) } : {}) };
        show();
    };

    const go = async () => {
        if (busy || phase === "done") return;
        busy = true;
        try {
            phase = "running";
            failure = undefined;
            let nameTries = 0;
            while (at < plan.transactions.length) {
                show();
                const settled = await pushed();
                // "Try again" while the answer was late: the same one, again.
                // (If the first sending is applied after all, the chain
                // answers this one that it is past it: not a failure.)
                if ("again" in settled) {
                    failedBefore ??= "sent again while its answer was late";
                    continue;
                }
                // The node has it (and maybe more) though no answer came: on from where the node is.
                if ("ahead" in settled) {
                    failedBefore = undefined;
                    at = settled.ahead;
                    continue;
                }
                if ("lost" in settled) {
                    // No answer. Where the node has the transaction all the
                    // same, nothing failed.
                    const node = await nodeIsAt();
                    if (node !== undefined && node > at) {
                        failedBefore = undefined;
                        at = node;
                        continue;
                    }
                    // A node that refuses a request before it has read it
                    // (too slow, too large) closes the connection, and the
                    // browser then gives no status: the one honest sentence,
                    // and the browser's own words under it.
                    return fail(NOT_TAKEN, [NOT_TAKEN, said(settled.lost)]);
                }
                const trace = settled.trace;
                if (at < 0 && trace.error === NO_NAME && nameTries < NAME_TRIES) {
                    nameTries += 1;
                    await wait(1000);
                    continue;
                }
                if (trace.error) {
                    // Sent again, and the chain says it is past it: it was applied the first time.
                    const pastIt = at >= 0 && failedBefore !== undefined && !PAST_IT.test(failedBefore) && PAST_IT.test(trace.error);
                    // (A service's own refusal: said so by the node where it refused the push, or by the
                    // trace of a transaction that ran, whose cause 0 is a service's abort.)
                    const byService = trace.refused ? trace.refused.cause === "service" : trace.cause === 0;
                    if (!pastIt) return fail(trace.error, failureLines(trace), byService);
                }
                failedBefore = undefined;
                at += 1;
            }
            phase = "done";
            show();
        } finally {
            busy = false;
        }
    };

    return {
        /** Sends the first block, then each transaction after the one before it is in a block; stops at a failure. */
        start: go,
        /** Sends the failed transaction again, as it is, and goes on from it. */
        tryAgain: async () => {
            if (phase === "failed") await go();
            // While a push is late: it is sent again (the run is still going).
            else sendAgain?.();
        },
        view,
    };
};

export type BootRun = ReturnType<typeof bootRun>;
