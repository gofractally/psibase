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

export interface BootSender {
    pushBoot: (bytes: Uint8Array) => Promise<TransactionTrace>;
    push: (bytes: Uint8Array) => Promise<TransactionTrace>;
}

export type StepStatus = "waiting" | "running" | "done" | "failed";
export type BootControl = "try-again";

export interface BootView {
    phase: "waiting" | "running" | "failed" | "done";
    steps: { label: string; status: StepStatus }[];
    failure?: {
        /** The step that failed: "Installing Docs". */
        step: string;
        /** The node's own words; with no answer, that in plain words. */
        words: string;
        /** The actions on the way to the failure, then the words (src/lib/action-stack.ts). */
        lines: string[];
        controls: BootControl[];
    };
}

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

export const bootRun = (
    plan: BootPlan,
    sender: BootSender,
    onView: (view: BootView) => void = () => undefined,
    { wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms)) }: { wait?: (ms: number) => Promise<void> } = {},
) => {
    const labels = [FIRST_LABEL, ...plan.labels];
    /** -1: the first block; n: `plan.transactions[n]`; past the last: all applied. */
    let at = -1;
    let phase: BootView["phase"] = "waiting";
    let failure: BootView["failure"];
    /** How the transaction at `at` failed before, if it did: the words. */
    let failedBefore: string | undefined;
    let busy = false;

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
            failure,
        };
    };
    const show = () => onView(view());

    const fail = (words: string, lines: string[]) => {
        const [done, started] = range();
        phase = "failed";
        failedBefore = words;
        failure = { step: labels.slice(done, Math.max(started, done + 1)).join(", "), words, lines, controls: ["try-again"] };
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
                let trace: TransactionTrace;
                try {
                    trace = at < 0 ? await sender.pushBoot(plan.boot) : await sender.push(plan.transactions[at].bytes);
                } catch (e) {
                    // No answer. A node that refuses a request before it has
                    // read it (too slow, too large) closes the connection,
                    // and the browser then gives no status: the one honest
                    // sentence, and the browser's own words under it.
                    return fail(NOT_TAKEN, [NOT_TAKEN, said(e)]);
                }
                if (at < 0 && trace.error === NO_NAME && nameTries < NAME_TRIES) {
                    nameTries += 1;
                    await wait(1000);
                    continue;
                }
                if (trace.error) {
                    // Sent again, and the chain says it is past it: it was applied the first time.
                    const pastIt = at >= 0 && failedBefore !== undefined && !PAST_IT.test(failedBefore) && PAST_IT.test(trace.error);
                    if (!pastIt) return fail(trace.error, failureLines(trace));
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
        },
        view,
    };
};

export type BootRun = ReturnType<typeof bootRun>;
