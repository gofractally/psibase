// SETTING UP A NETWORK, FROM THE PRESS OF "Boot" TO ITS END, AS ONE SCREEN SHOWS IT (gofractally/psibase#2552).
//
// The fault this is for, met by hand in Safari while the public network was created: "preparing transactions can
// take a while and there is no animation or progress indicator while setting up the chain". Between the press and
// the first push the page showed one still line. What is done in that time (src/lib/boot-chain.ts, `prepareBoot`):
// the packages are fetched from the node, one request each, and then ALL the boot's transactions are built by one
// call of the page's wasm, which compresses every package's files. That call returns only when it is done, so it is
// made in a worker (src/lib/boot-worker.ts): the page goes on drawing and the seconds go on ticking, and the wasm
// says from inside the call how many of the packages it has prepared.
//
// THE COUNTS ARE OF REAL WORK: packages read, of the packages of the boot; packages prepared, as the wasm says
// while it builds; transactions sent, of the boot's transactions; transactions applied, as THE NODE says (x-admin's
// GET /boot: how many of the boot's transactions are still to run). The bar is those counts weighted by the share
// of the whole each step took when it was measured ([`PHASE_WEIGHTS`]); nothing of it is made from the time gone
// by. The last step, the page's own last things after the last transaction, has no count: it shows that it is
// working.
//
// A VIEW AT LEAST EVERY SECOND, whatever the work does: the seconds since the press are part of the view, and the
// run gives a view at each of them. (test/boot-setup.test.mjs holds the longest gap between two views.)
//
// Nothing here reads `window`, the wasm or the node: the page gives the preparation and the run
// (src/pages/create-page.tsx), a test its own.
import type { BootPlan, BootState, BootView } from "./boot-run.ts";

/** What the preparation says of itself as it goes (src/lib/boot-chain.ts). */
export type PrepProgress = { phase: "reading" | "preparing"; done: number; of: number };

export type SetupStepKey = "reading" | "preparing" | "sending" | "applied" | "finishing";

export interface SetupStep {
    key: SetupStepKey;
    label: string;
    status: "waiting" | "now" | "done";
    /** How far, of how many; left out where the step cannot say (it then shows that it is working). */
    count?: { done: number; of: number };
}

export interface SetupView {
    steps: SetupStep[];
    /** The key of the step that is going on now; "" before the first and after the last. */
    current: SetupStepKey | "";
    /** The whole, 0 to 100, from the counts ([`PHASE_WEIGHTS`]). */
    percent: number;
    /** Whole seconds since the press. */
    elapsed: number;
    /** The sending's own view, from its first push on (src/lib/boot-run.ts): what a failure or a late answer shows. */
    boot?: BootView;
    /** What failed before anything was sent, in words. */
    prepError?: string;
    done: boolean;
}

export const STEP_LABELS: Record<SetupStepKey, string> = {
    reading: "Reading the packages",
    preparing: "Preparing the transactions",
    sending: "Sending",
    applied: "Applied by the node",
    finishing: "Finishing",
};

/**
 * THE SHARE OF THE WHOLE EACH STEP TAKES, for the bar: the one place they are set.
 *
 * MEASURED on 2026-12-15 with the page's own marks (`create:*`, which e2e/production-walk.mjs prints on every run),
 * on this tree's Production set (ProdDefault: 71 packages, 1 first block and 51 transactions), an M-series Mac with
 * the node on the same machine, one run in each browser:
 *
 *                                   Chromium    WebKit
 *   reading the packages              0.5 s      0.4 s     (1 %)
 *   preparing the transactions        0.8 s      0.8 s     (1.5 %)
 *   sending, and applied by the node 53.4 s     52.9 s     (97 %: a transaction is sent when the one before it is in
 *                                                           a block, and the node makes a block a second)
 *   finishing                         0.1 s      0.1 s     (0.2 %)
 *   the whole                        54.8 s     54.1 s
 *
 * Sending and applying are one stretch of time: its share is split evenly between the two counts. No step is given
 * less than 1, so that each moves the bar. NOT MEASURED: a browser far from its node, where reading and sending
 * take longer, and a larger set on a slower device, where preparing does (the public network's 119 packages in
 * Safari, where this fault was met): there the bar is slow at its beginning, and the counts and the seconds are
 * what moves.
 */
export const PHASE_WEIGHTS = { reading: 1, preparing: 2, sending: 48, applied: 48, finishing: 1 } as const;

interface State {
    startedAt: number;
    now: number;
    /** The press was made: from then on a step is going on, the first before it has anything to count. */
    started?: boolean;
    reading?: { done: number; of: number };
    /** The packages are read and the transactions are being built: how many of the packages are prepared. */
    preparing?: { done: number; of: number };
    plan?: { of: number };
    boot?: BootView;
    applied: number;
    prepError?: string;
    finished: boolean;
}

const fraction = (count: { done: number; of: number } | undefined) => (count && count.of > 0 ? Math.min(1, count.done / count.of) : 0);

/** The screen's view of a state. */
export const setupView = (s: State): SetupView => {
    const of = s.plan?.of ?? 0;
    const sent = s.boot?.progress ? s.boot.progress.sent : 0;
    const bootDone = s.boot?.phase === "done";
    const applied = bootDone ? of : Math.min(of, Math.max(s.applied, 0));
    const readDone = !!s.preparing || !!s.plan;
    const current: SetupView["current"] = s.finished ? "" : bootDone ? "finishing" : s.plan ? "sending" : s.preparing ? "preparing" : s.reading || s.started ? "reading" : "";
    const status = (key: SetupStepKey, done: boolean): SetupStep["status"] => (done ? "done" : key === current || (key === "applied" && current === "sending") ? "now" : "waiting");
    const steps: SetupStep[] = [
        { key: "reading", label: STEP_LABELS.reading, status: status("reading", readDone), ...(s.reading ? { count: readDone ? { done: s.reading.of, of: s.reading.of } : s.reading } : {}) },
        { key: "preparing", label: STEP_LABELS.preparing, status: status("preparing", !!s.plan), ...(s.preparing ? { count: s.plan ? { done: s.preparing.of, of: s.preparing.of } : s.preparing } : {}) },
        { key: "sending", label: STEP_LABELS.sending, status: status("sending", bootDone), ...(s.plan ? { count: { done: bootDone ? of : sent, of } } : {}) },
        { key: "applied", label: STEP_LABELS.applied, status: status("applied", bootDone), ...(s.plan ? { count: { done: applied, of } } : {}) },
        { key: "finishing", label: STEP_LABELS.finishing, status: status("finishing", s.finished) },
    ];
    const w = PHASE_WEIGHTS;
    const whole = w.reading + w.preparing + w.sending + w.applied + w.finishing;
    const got =
        w.reading * (readDone ? 1 : fraction(s.reading)) +
        w.preparing * (s.plan ? 1 : fraction(s.preparing)) +
        w.sending * (bootDone ? 1 : fraction({ done: sent, of })) +
        w.applied * (bootDone ? 1 : fraction({ done: applied, of })) +
        w.finishing * (s.finished ? 1 : 0);
    return {
        steps,
        current,
        percent: Math.round((100 * got) / whole),
        elapsed: Math.max(0, Math.floor((s.now - s.startedAt) / 1000)),
        ...(s.boot ? { boot: s.boot } : {}),
        ...(s.prepError !== undefined ? { prepError: s.prepError } : {}),
        done: s.finished,
    };
};

/** "1:12": the seconds since the press, as the screen writes them. */
export const elapsedWords = (seconds: number): string => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

/** A place in the run, for whoever measures it: the page marks each (`performance.mark`), a walk reads them. */
export type SetupMark = "press" | "read" | "prepared" | "first-push" | "applied" | "end";

export interface SetupClock {
    now: () => number;
    /** Calls `tick` every `ms` until the function it returns is called. */
    every: (ms: number, tick: () => void) => () => void;
}

const wallClock: SetupClock = {
    now: () => Date.now(),
    every: (ms, tick) => {
        const id = setInterval(tick, ms);
        return () => clearInterval(id);
    },
};

/**
 * One set-up: the preparation, then the run of its plan, as ONE view that is given again whenever anything of it
 * changes and at every second. `prepare` reports as it goes; `run` is src/lib/boot-run.ts's, given the plan; `state`
 * asks the node where the boot stands (the count of what it applied); `finish` is what the page does after the last
 * transaction, shown as the last step (it may fail without the set-up failing: the chain is whole).
 */
export const setupRun = (how: {
    prepare: (said: (progress: PrepProgress) => void) => Promise<BootPlan>;
    run: (plan: BootPlan, onBoot: (view: BootView) => void) => { start: () => Promise<void>; tryAgain: () => Promise<void> };
    state?: () => Promise<BootState>;
    finish?: () => Promise<void>;
    onView: (view: SetupView) => void;
    onMark?: (mark: SetupMark) => void;
    clock?: SetupClock;
}) => {
    const clock = how.clock ?? wallClock;
    const s: State = { startedAt: clock.now(), now: clock.now(), applied: 0, finished: false };
    const show = () => {
        s.now = clock.now();
        how.onView(setupView(s));
    };
    const mark = (name: SetupMark) => how.onMark?.(name);
    let stop: (() => void) | undefined;
    let asking = false;
    let running: ReturnType<typeof how.run> | undefined;
    let pushed = false;

    /** What the node says it applied, asked at a tick while the transactions are sent; never two questions at once. */
    const askNode = async () => {
        if (!how.state || !s.plan || asking || s.boot?.phase !== "running") return;
        asking = true;
        try {
            const state = await how.state();
            const applied = !state.chain ? 0 : state.finished ? s.plan.of : Math.max(0, s.plan.of - state.left);
            if (applied > s.applied) {
                s.applied = applied;
                show();
            }
        } catch {
            // (The node could not be asked: the count stays where it was. The run itself says so where it matters.)
        } finally {
            asking = false;
        }
    };

    const tick = () => {
        show();
        void askNode();
    };

    const start = async () => {
        s.startedAt = clock.now();
        s.started = true;
        s.prepError = undefined;
        s.reading = undefined;
        s.preparing = undefined;
        stop?.();
        stop = clock.every(1000, tick);
        mark("press");
        show();
        let plan: BootPlan;
        try {
            plan = await how.prepare((progress) => {
                const count = { done: progress.done, of: progress.of };
                if (progress.phase === "reading") s.reading = count;
                else {
                    if (!s.preparing) mark("read");
                    // (A count never goes back, whatever order the reports come in.)
                    s.preparing = s.preparing && s.preparing.done > count.done ? s.preparing : count;
                }
                show();
            });
        } catch (e) {
            s.prepError = e instanceof Error ? e.message : String(e);
            stop?.();
            stop = undefined;
            show();
            return;
        }
        mark("prepared");
        s.preparing ??= { done: 0, of: 0 };
        // (The first block, and each transaction after it.)
        s.plan = { of: 1 + plan.transactions.length };
        show();
        running = how.run(plan, (boot) => {
            s.boot = boot;
            if (!pushed && (boot.progress?.sent ?? 0) > 0) {
                pushed = true;
                mark("first-push");
            }
            show();
        });
        await running.start();
        await ended();
    };

    /** After a start or a "Try again": where every transaction is applied, the page's own last things, and the end. */
    const ended = async () => {
        if (s.boot?.phase !== "done" || s.finished) return;
        mark("applied");
        show();
        await how.finish?.().catch(() => undefined);
        s.finished = true;
        stop?.();
        stop = undefined;
        mark("end");
        show();
    };

    return {
        /** From the press: prepares, sends, and ends. Again after a failed preparation: from its beginning. */
        start,
        /** Sends the failed transaction again, as it is (src/lib/boot-run.ts), and goes on to the end. */
        tryAgain: async () => {
            await running?.tryAgain();
            await ended();
        },
        /** Stops the ticking (the screen is gone). */
        stop: () => {
            stop?.();
            stop = undefined;
        },
        view: () => setupView({ ...s, now: clock.now() }),
    };
};

export type SetupRun = ReturnType<typeof setupRun>;
