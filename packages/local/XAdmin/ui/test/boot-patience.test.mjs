// NO WAIT OF THE BOOT IS WITHOUT A BOUND (src/lib/boot-run.ts). A push whose
// answer does not come is not waited for in silence: after a while the run
// asks the NODE where the boot stands, goes on if the node has the
// transaction (the answer was lost), and otherwise says what it is waiting
// for and offers "Try again".
//
// The node here is made in the test: which transactions it has taken, and
// which pushes it answers. Time is the test's (`timer`).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { bootRun } from "../src/lib/boot-run.ts";

const plan = () => ({
    boot: new Uint8Array([100]),
    transactions: [1, 2, 3, 4].map((n, i) => ({ bytes: new Uint8Array([n]), completed: i, started: i + 1 })),
    labels: ["Installing Accounts", "Installing Docs", "Installing Tokens", "Finalizing installation"],
});
const never = () => new Promise(() => undefined);
const tick = () => new Promise((r) => setTimeout(r, 0));

/**
 * `silent`: the pushes (by transaction number, 100 for the first block)
 * whose answer never comes. `takes`: whether the node applies such a push
 * all the same. `asked`: what the node says when asked where the boot stands
 * (default: the truth).
 */
const world = ({ silent = [], takes = true, asked, rejects = [] } = {}) => {
    const node = { chain: false, applied: 0, sent: [], stateAsked: 0 };
    const timers = [];
    const views = [];
    const seen = new Map();
    const push = (n) => {
        node.sent.push(n);
        const times = (seen.get(n) ?? 0) + 1;
        seen.set(n, times);
        const quiet = silent.includes(n) && times === 1;
        if (!quiet || takes) {
            if (n === 100) node.chain = true;
            else if (n === node.applied + 1) node.applied = n;
        }
        if (rejects.includes(n) && times === 1) return Promise.reject(new TypeError("Failed to fetch"));
        return quiet ? never() : Promise.resolve({ actionTraces: [] });
    };
    const truth = () => ({ chain: node.chain, finished: node.chain && node.applied === 4, left: node.chain ? 4 - node.applied : 0 });
    const run = bootRun(
        plan(),
        {
            pushBoot: (bytes) => push(bytes[0]),
            push: (bytes) => push(bytes[0]),
            state: async () => ((node.stateAsked += 1), asked ? asked(truth()) : truth()),
        },
        (view) => views.push(view),
        { timer: (ms) => new Promise((resolve) => timers.push({ ms, resolve })) },
    );
    /** Time passes: every wait that is pending ends. */
    const elapse = async () => {
        for (let i = 0; i < 6; i += 1) {
            timers.splice(0).forEach((t) => t.resolve());
            await tick();
        }
    };
    return { node, views, run, elapse, last: () => views.at(-1) };
};

test("the answer to the LAST transaction never comes, and the node has it: the boot ends as done", { timeout: 3000 }, async () => {
    const w = world({ silent: [4] });
    const done = w.run.start();
    await tick();
    await w.elapse();
    await done;
    // (The fault: the page waiting for ever on a boot the node finished, with nothing drawn and nothing to press.)
    assert.equal(w.last().phase, "done");
    assert.deepEqual(w.last().steps.map((s) => s.status), ["done", "done", "done", "done", "done"]);
    assert.deepEqual(w.node.sent, [100, 1, 2, 3, 4]);
    assert.ok(w.node.stateAsked >= 1);
});

test("an answer in the middle never comes, and the node has that transaction: the run goes on with the next, and sends none twice", { timeout: 3000 }, async () => {
    const w = world({ silent: [2] });
    const done = w.run.start();
    await tick();
    await w.elapse();
    await done;
    assert.equal(w.last().phase, "done");
    // (The fault: the one the node has sent again, or the ones after it never sent.)
    assert.deepEqual(w.node.sent, [100, 1, 2, 3, 4]);
});

test("the first block's answer never comes, and the node has a chain: the run goes on", { timeout: 3000 }, async () => {
    const w = world({ silent: [100] });
    const done = w.run.start();
    await tick();
    await w.elapse();
    await done;
    assert.equal(w.last().phase, "done");
    assert.deepEqual(w.node.sent, [100, 1, 2, 3, 4]);
});

test("no answer, and the node has NOT taken it: the screen says what is waited for and offers Try again, which sends the same transaction", { timeout: 3000 }, async () => {
    const w = world({ silent: [2], takes: false });
    const done = w.run.start();
    await tick();
    await w.elapse();
    const late = w.last().late;
    // (The fault: a wait with no words and no control.)
    assert.ok(late, "nothing is said of the wait");
    assert.equal(late.step, "Installing Docs");
    assert.match(late.words, /has not answered/);
    assert.match(late.words, /has not taken it/);
    assert.deepEqual(late.controls, ["try-again"]);
    assert.equal(w.last().phase, "running");
    assert.deepEqual(w.node.sent, [100, 1, 2]);
    await w.run.tryAgain();
    await tick();
    await done;
    assert.equal(w.last().phase, "done");
    assert.equal(w.last().late, undefined);
    // The same one again, then the rest
    assert.deepEqual(w.node.sent, [100, 1, 2, 2, 3, 4]);
});

test("no answer, and the node cannot be asked either: that is said, with Try again; nothing is assumed", { timeout: 3000 }, async () => {
    const w = world({ silent: [3], takes: false, asked: () => Promise.reject(new TypeError("Failed to fetch")) });
    void w.run.start();
    await tick();
    await w.elapse();
    const late = w.last().late;
    assert.ok(late);
    assert.equal(late.step, "Installing Tokens");
    // (The fault: a node that did not answer taken for one that has the transaction, or for one that has not.)
    assert.match(late.words, /could not be asked/);
    assert.deepEqual(late.controls, ["try-again"]);
    assert.deepEqual(w.node.sent, [100, 1, 2, 3]);
});

test("a push that fails without an answer, where the node has the transaction all the same: no failure is shown, the run goes on", { timeout: 3000 }, async () => {
    const w = world({ rejects: [3] });
    const done = w.run.start();
    await tick();
    await w.elapse();
    await done;
    assert.equal(w.last().phase, "done");
    // (The fault: "Try again" offered for a transaction the chain is past: sent again as a first sending it is refused.)
    assert.equal(w.views.some((v) => v.phase === "failed"), false);
    assert.deepEqual(w.node.sent, [100, 1, 2, 3, 4]);
});
