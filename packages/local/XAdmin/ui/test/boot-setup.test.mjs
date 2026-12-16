// SETTING UP A NETWORK, AS THE SCREEN SHOWS IT FROM THE PRESS ON (src/lib/boot-setup.ts; gofractally/psibase#2552).
//
// THE FAULT: between the press and the first push the view shows no step and no changing count. It was met by hand
// while the public network was created: a still page for as long as the packages were read and the transactions
// built. Each test says the fault it is there to catch.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { bootRun } from "../src/lib/boot-run.ts";
import { PHASE_WEIGHTS, elapsedWords, setupRun, setupView } from "../src/lib/boot-setup.ts";

/** A clock a test moves: `advance(ms)` runs every tick that falls due, in order, and lets what they started settle. */
const fakeClock = () => {
    let now = 1_000_000;
    const timers = [];
    const settle = async () => {
        for (let i = 0; i < 60; i += 1) await Promise.resolve();
    };
    return {
        clock: {
            now: () => now,
            every: (ms, tick) => {
                const timer = { ms, tick, due: now + ms, on: true };
                timers.push(timer);
                return () => void (timer.on = false);
            },
        },
        advance: async (ms) => {
            const end = now + ms;
            for (;;) {
                const next = timers.filter((t) => t.on && t.due <= end).sort((a, b) => a.due - b.due)[0];
                if (!next) break;
                now = next.due;
                next.due += next.ms;
                next.tick();
                await settle();
            }
            now = end;
            await settle();
        },
        settle,
        ticking: () => timers.filter((t) => t.on).length,
    };
};

const plan = (n = 3) => ({
    boot: new Uint8Array([100]),
    transactions: Array.from({ length: n }, (_, i) => ({ bytes: new Uint8Array([i + 1]), completed: i, started: i + 1 })),
    labels: Array.from({ length: n }, (_, i) => `Installing P${i + 1}`),
});

/** A set-up whose preparation and pushes go on only when the test says: `read()`, `prepared()`, `answer()`. */
const world = ({ packages = 5, transactions = 3, node = true } = {}) => {
    const time = fakeClock();
    const views = [];
    const at = [];
    const marks = [];
    let said;
    let ready;
    let fail;
    const pushes = [];
    let applied = 0;
    let read = 0;
    const sender = {
        pushBoot: () => new Promise((answer) => pushes.push(answer)),
        push: () => new Promise((answer) => pushes.push(answer)),
        state: async () => ({ chain: applied > 0, finished: applied === transactions + 1, left: Math.max(0, transactions + 1 - Math.max(applied, 1)) }),
    };
    const run = setupRun({
        prepare: (progress) => {
            said = progress;
            return new Promise((resolve, reject) => {
                ready = resolve;
                fail = reject;
            });
        },
        // (The run's own bounds on a push are not this file's matter, test/boot-patience.test.mjs: no real clock here.)
        run: (p, onBoot) => bootRun(p, sender, onBoot, { timer: () => new Promise(() => undefined) }),
        ...(node ? { state: sender.state } : {}),
        finish: async () => void marks.push("(the page's last things)"),
        onView: (view) => {
            views.push(view);
            at.push(time.clock.now());
        },
        onMark: (mark) => marks.push(mark),
        clock: time.clock,
    });
    return {
        time,
        views,
        at,
        marks,
        run,
        last: () => views[views.length - 1],
        /** One more package is read. */
        read: async () => {
            read += 1;
            said({ phase: "reading", done: read, of: packages });
            await time.settle();
        },
        /** The transactions are being built: `done` of the packages are prepared. */
        preparing: async (done = 0) => {
            said({ phase: "preparing", done, of: packages });
            await time.settle();
        },
        prepared: async () => {
            ready(plan(transactions));
            await time.settle();
        },
        prepFails: async (words) => {
            fail(new Error(words));
            await time.settle();
        },
        /** The node applies the push that is out, and answers it. */
        answer: async (trace = {}) => {
            if (!trace.error) applied += 1;
            pushes.shift()(trace);
            await time.settle();
        },
        out: () => pushes.length,
    };
};

const step = (view, key) => view.steps.find((s) => s.key === key);
const line = (view) => view.steps.map((s) => `${s.status} ${s.label}${s.count ? ` ${s.count.done} of ${s.count.of}` : ""}`);

// (The fault itself: a preparation that takes time, and a view that shows no step and no count until the first push.)
test("between the press and the first push the view shows the step that is going on and a count that advances", async () => {
    const w = world({ packages: 5 });
    void w.run.start();
    await w.time.settle();
    assert.equal(w.out(), 0, "nothing is pushed yet");
    // From the press: the five steps are there, none of them done, the time at 0.
    assert.deepEqual(w.last().steps.map((s) => s.label), ["Reading the packages", "Preparing the transactions", "Sending", "Applied by the node", "Finishing"]);
    assert.equal(w.last().elapsed, 0);
    // (Before the first package has come there is already a step going on: the first.)
    assert.equal(w.last().current, "reading");
    assert.equal(step(w.last(), "reading").status, "now");
    const seen = [];
    for (let i = 0; i < 5; i += 1) {
        await w.read();
        await w.time.advance(700);
        seen.push({ current: w.last().current, count: step(w.last(), "reading").count, percent: w.last().percent });
    }
    assert.deepEqual(seen.map((s) => s.current), ["reading", "reading", "reading", "reading", "reading"]);
    assert.deepEqual(seen.map((s) => `${s.count.done} of ${s.count.of}`), ["1 of 5", "2 of 5", "3 of 5", "4 of 5", "5 of 5"]);
    // The bar moves with the count, and by no more than the reading's share.
    for (let i = 1; i < seen.length; i += 1) assert.ok(seen[i].percent >= seen[i - 1].percent, `the bar went back: ${seen.map((s) => s.percent)}`);
    assert.equal(seen[4].percent, PHASE_WEIGHTS.reading, `the bar over the reading: ${seen.map((s) => s.percent)}`);
    assert.ok(seen[0].percent < seen[4].percent, `the bar over the reading: ${seen.map((s) => s.percent)}`);
    // Then the transactions are built, which takes several seconds: that step is the one going on, and its count is
    // of the packages prepared, as the building says it.
    await w.preparing();
    assert.equal(w.last().current, "preparing");
    assert.deepEqual(line(w.last()), ["done Reading the packages 5 of 5", "now Preparing the transactions 0 of 5", "waiting Sending", "waiting Applied by the node", "waiting Finishing"]);
    const built = [];
    for (let k = 1; k <= 5; k += 1) {
        await w.time.advance(900);
        await w.preparing(k);
        built.push({ current: w.last().current, count: step(w.last(), "preparing").count, percent: w.last().percent, status: step(w.last(), "preparing").status });
    }
    assert.deepEqual(built.map((s) => `${s.status} ${s.current} ${s.count.done} of ${s.count.of}`), ["now preparing 1 of 5", "now preparing 2 of 5", "now preparing 3 of 5", "now preparing 4 of 5", "now preparing 5 of 5"]);
    // The bar moves with that count too, by the preparing's share and no more, and never back.
    for (let i = 1; i < built.length; i += 1) assert.ok(built[i].percent >= built[i - 1].percent, `the bar went back: ${built.map((s) => s.percent)}`);
    assert.ok(built[0].percent >= seen[4].percent, "the bar went back as the preparing began");
    assert.equal(built[4].percent, PHASE_WEIGHTS.reading + PHASE_WEIGHTS.preparing, `the bar over the preparing: ${built.map((s) => s.percent)}`);
    // (A report that comes late does not take the count back.)
    await w.preparing(3);
    assert.equal(step(w.last(), "preparing").count.done, 5);
    assert.equal(w.out(), 0, "still nothing is pushed");
    assert.equal(w.last().boot, undefined);
    // FROM THE PRESS TO HERE, nothing pushed: never longer than a second without a view, and the view changed in
    // more than its seconds (the step or a count) at least once for each package read and each prepared.
    const gaps = w.at.slice(1).map((t, i) => t - w.at[i]);
    assert.ok(Math.max(...gaps) <= 1000, `the longest time with no view was ${Math.max(...gaps)} ms`);
    const work = w.views.map((v) => JSON.stringify([v.current, v.steps.map((s) => s.count), v.percent]));
    assert.ok(new Set(work).size >= 10, `the view's work changed ${new Set(work).size} times before the first push`);
});

// (The faults: a still screen while one long piece of work runs: the building of the transactions says nothing of
// itself for as long as it takes; a time that stands still.)
test("a view at least every second while the work says nothing, with the time since the press", async () => {
    const w = world();
    void w.run.start();
    await w.time.settle();
    await w.read();
    await w.preparing(2);
    const from = w.views.length;
    // A minute and a half in which the preparation reports nothing.
    await w.time.advance(90_000);
    const during = w.at.slice(from - 1);
    assert.ok(during.length > 80, `${during.length} views in 90 s`);
    const gaps = during.slice(1).map((t, i) => t - during[i]);
    assert.ok(Math.max(...gaps) <= 1000, `the longest time with no view was ${Math.max(...gaps)} ms`);
    assert.equal(w.last().elapsed, 90);
    assert.equal(elapsedWords(w.last().elapsed), "1:30");
    assert.equal(elapsedWords(5), "0:05");
    assert.equal(w.last().current, "preparing");
    // (The bar is not made from the time gone by: it stood where the counts put it.)
    assert.equal(w.last().percent, w.views[from - 1].percent);
});

// (The faults: counts that are not of the boot's own transactions; "applied" taken from what the page sent and not
// from what the node says; a bar that reaches the end before the end, or goes back.)
test("sending and applying are counted in the boot's transactions, the applied ones as the node says; the bar ends at 100 with the end", async () => {
    const w = world({ packages: 2, transactions: 3 });
    const done = w.run.start();
    await w.time.settle();
    await w.read();
    await w.read();
    await w.preparing();
    await w.prepared();
    // The first block is out.
    assert.equal(w.out(), 1);
    assert.equal(w.last().current, "sending");
    assert.deepEqual(line(w.last()), ["done Reading the packages 2 of 2", "done Preparing the transactions 2 of 2", "now Sending 1 of 4", "now Applied by the node 0 of 4", "waiting Finishing"]);
    const percents = [w.last().percent];
    for (let n = 1; n <= 3; n += 1) {
        await w.answer();
        // (The next one is sent as soon as the one before it is answered: one more sent than answered.)
        assert.equal(step(w.last(), "sending").count.done, n + 1, `sent after ${n} answers`);
        // What the node applied is read at the next second.
        await w.time.advance(1000);
        assert.equal(step(w.last(), "applied").count.done, n, `applied after ${n} answers, as the node says`);
        percents.push(w.last().percent);
    }
    for (let i = 1; i < percents.length; i += 1) assert.ok(percents[i] > percents[i - 1], `the bar: ${percents}`);
    assert.ok(percents[percents.length - 1] < 100, `the bar before the end: ${percents}`);
    await w.answer();
    await done;
    assert.equal(w.last().done, true);
    assert.equal(w.last().percent, 100);
    assert.deepEqual(line(w.last()), ["done Reading the packages 2 of 2", "done Preparing the transactions 2 of 2", "done Sending 4 of 4", "done Applied by the node 4 of 4", "done Finishing"]);
    assert.deepEqual(w.marks, ["press", "read", "prepared", "first-push", "applied", "(the page's last things)", "end"]);
    assert.equal(w.time.ticking(), 0, "the seconds still tick after the end");
});

// (The faults: a failure before anything was sent that leaves the steps turning; a failed transaction whose own view,
// with its step and "Try again", is lost behind the set-up's.)
test("a failure is still the run's own: the preparation's words, or the failed step with something to press", async () => {
    const early = world();
    void early.run.start();
    await early.time.settle();
    await early.read();
    await early.prepFails("The packages could not be fetched from the node: gone");
    assert.equal(early.last().prepError, "The packages could not be fetched from the node: gone");
    assert.equal(early.time.ticking(), 0, "the seconds tick over a failure");

    const late = world({ packages: 1, transactions: 2 });
    void late.run.start();
    await late.time.settle();
    await late.read();
    await late.preparing();
    await late.prepared();
    await late.answer();
    await late.answer({ error: "service 'tokens' aborted: nothing to give", actionTraces: [] });
    const failed = late.last().boot;
    assert.equal(failed.phase, "failed");
    assert.equal(failed.failure.step, "Installing P1");
    assert.deepEqual(failed.failure.controls, ["try-again"]);
    assert.equal(late.last().done, false);
    // "Try again" sends that one again, and the set-up goes on to its end.
    const again = late.run.tryAgain();
    await late.time.settle();
    await late.answer();
    await late.answer();
    await again;
    assert.equal(late.last().done, true);
    assert.equal(late.last().percent, 100);
});

// (The fault: a bar that jumps or a step marked as going on before its time, from a view made of a state by hand.)
test("the view of a state: nothing is going on before the press's first report, and the weights are of the whole", () => {
    const view = setupView({ startedAt: 0, now: 0, applied: 0, finished: false });
    assert.equal(view.current, "");
    assert.equal(view.percent, 0);
    assert.deepEqual(view.steps.map((s) => s.status), ["waiting", "waiting", "waiting", "waiting", "waiting"]);
    assert.equal(Object.values(PHASE_WEIGHTS).reduce((a, b) => a + b, 0), 100);
});
