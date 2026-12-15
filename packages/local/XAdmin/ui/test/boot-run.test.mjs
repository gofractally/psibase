// THE BOOT'S TRANSACTIONS, ONE AT A TIME, AND WHAT THE SCREEN SHOWS WHEN ONE
// FAILS (src/lib/boot-run.ts, src/lib/push-to-block.ts;
// gofractally/psibase#2529). The network is stubbed at `fetch`: the page's
// own reading of the node's answers is under test with the rest.
//
// The boot's first block names the hash of every transaction after it
// (`startBoot`), so a failed one can only be sent again AS IT IS: these
// tests hold the page to that, and to never leaving a failure with nothing
// to press. Each test says the fault it is there to catch.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { bootRun } from "../src/lib/boot-run.ts";
import { pushToBlock } from "../src/lib/push-to-block.ts";

const PUSH = "https://transact.node.example/push_transaction?wait_for=block";
const hex = (text) => Buffer.from(text).toString("hex");
const refused = (text) => new Response(JSON.stringify({ cause: "service", error: { trxId: "", actionIndex: null, service: null, method: null, bytes: hex(text) }, text }), { status: 500 });
const applied = () => new Response(JSON.stringify({ outcome: "ok", trace: { actionTraces: [] } }), { status: 200 });

// Four labels after "Initializing chain"; one transaction each. Byte n names transaction n.
const plan = () => ({
    boot: new Uint8Array([100]),
    transactions: [1, 2, 3, 4].map((n, i) => ({ bytes: new Uint8Array([n]), completed: i, started: i + 1 })),
    labels: ["Installing Accounts", "Installing Docs", "Installing Tokens", "Finalizing installation"],
});

/**
 * A node at `fetch`: `answers[n]` is a list of what transaction n's pushes
 * are answered with, in turn (a function is called; "lost": no answer at
 * all); past the list, applied. `log`: every request's start and end.
 */
const world = (answers = {}) => {
    const log = [];
    const sent = [];
    const ask = async (url, init) => {
        const n = new Uint8Array(init.body)[0];
        log.push(`start ${n}`);
        sent.push({ url: String(url), n, bytes: new Uint8Array(init.body) });
        await new Promise((r) => setTimeout(r, 1));
        const next = (answers[n] ?? []).shift();
        log.push(`end ${n}`);
        if (next === "lost") throw new TypeError("Failed to fetch");
        return next ? next() : applied();
    };
    const views = [];
    const run = bootRun(
        plan(),
        { pushBoot: async (bytes) => (log.push("start boot", "end boot"), sent.push({ n: bytes[0] }), { actionTraces: [] }), push: (bytes) => pushToBlock(ask, PUSH, bytes) },
        (view) => views.push(view),
    );
    return { log, sent, views, run };
};
const statuses = (view) => view.steps.map((s) => s.status);

test("every transaction is sent after the one before it settled, and all applied is the last screen: every step done", async () => {
    const w = world();
    await w.run.start();
    // (The fault: sending them together, or the next before the last answer.)
    assert.deepEqual(w.log, ["start boot", "end boot", "start 1", "end 1", "start 2", "end 2", "start 3", "end 3", "start 4", "end 4"]);
    const view = w.run.view();
    assert.equal(view.phase, "done");
    assert.deepEqual(view.steps.map((s) => s.label), ["Initializing chain", "Installing Accounts", "Installing Docs", "Installing Tokens", "Finalizing installation"]);
    assert.deepEqual(statuses(view), ["done", "done", "done", "done", "done"]);
    assert.equal(view.failure, undefined);
    // While the third was out: the truth of each step at that moment.
    const during = w.views.find((v) => v.steps[3].status === "running");
    assert.deepEqual(statuses(during), ["done", "done", "done", "running", "waiting"]);
});

test("the second package's push is answered 500 'transaction has expired': the screen names the package, says the node's words, and has a control", async () => {
    const w = world({ 2: [() => refused("transaction has expired")] });
    await w.run.start();
    const view = w.run.view();
    // (The fault: the failed trace handed to nothing, the step left running with no control.)
    assert.equal(view.phase, "failed");
    assert.equal(view.failure.step, "Installing Docs");
    assert.equal(view.failure.words, "transaction has expired");
    assert.deepEqual(view.failure.controls, ["try-again"]);
    assert.deepEqual(statuses(view), ["done", "done", "failed", "waiting", "waiting"]);
    // Nothing is sent after a failure until somebody presses: no retry by itself, and nothing past it.
    await new Promise((r) => setTimeout(r, 30));
    assert.deepEqual(w.sent.map((s) => s.n), [100, 1, 2]);
});

test("a push that gets no answer at all (fetch rejects: the node closed on a request too slow or too large): the one plain sentence, and the control", async () => {
    const w = world({ 3: ["lost"] });
    // (The faults: an unhandled rejection, the screen left as it was; or the browser's "Failed to fetch" shown as the reason.)
    await w.run.start();
    const view = w.run.view();
    assert.equal(view.phase, "failed");
    assert.equal(view.failure.step, "Installing Tokens");
    assert.equal(view.failure.words, "The node did not take this request: it may be too slow a connection or too large an upload. The node's log says which.");
    assert.deepEqual(view.failure.controls, ["try-again"]);
});

test("the node's 408 and 413, when they do arrive, are shown in the node's own words", async () => {
    for (const [status, words] of [
        [408, "the request did not arrive in whole within 4 s (http-timeout): it is not served"],
        [413, "the request's body is larger than this node takes (20971520 bytes)"],
        [502, "bad gateway"],
    ]) {
        const w = world({ 1: [() => new Response(words, { status, headers: { "Content-Type": "text/plain" } })] });
        await w.run.start();
        // (The fault: any answer that is not a refusal's JSON said to be "no answer".)
        assert.equal(w.run.view().phase, "failed");
        assert.equal(w.run.view().failure.words, words);
        assert.deepEqual(w.run.view().failure.controls, ["try-again"]);
    }
});

test("'Try again' sends that same transaction, byte for byte, then the ones after it; none before it again", async () => {
    const w = world({ 2: [() => refused("the node was busy")] });
    await w.run.start();
    await w.run.tryAgain();
    // (The faults: starting over from the first transaction, which the chain
    // refuses as already taken; or sending other bytes for the failed one:
    // the chain takes only the hashes its first block named.)
    assert.deepEqual(w.sent.map((s) => s.n), [100, 1, 2, 2, 3, 4]);
    assert.deepEqual([...w.sent[3].bytes], [...w.sent[2].bytes]);
    assert.equal(w.run.view().phase, "done");
    assert.equal(w.run.view().failure, undefined);
});

test("'Try again' that fails again shows the new words, and can be pressed again", async () => {
    const w = world({ 2: [() => refused("first"), () => refused("second")] });
    await w.run.start();
    await w.run.tryAgain();
    assert.equal(w.run.view().failure.words, "second");
    await w.run.tryAgain();
    assert.equal(w.run.view().phase, "done");
});

test("a transaction that was applied though its answer was lost is not applied twice: the chain says it is past it, and the run goes on", async () => {
    // The answer to 2 is lost; the node had applied it. The chain takes each
    // named transaction once, in order: sent again it is refused, in these words.
    const w = world({ 2: ["lost", () => refused("Wrong transaction during boot 02")] });
    await w.run.start();
    assert.equal(w.run.view().phase, "failed");
    await w.run.tryAgain();
    // (The fault: showing that refusal as a failure for ever, the boot never finished.)
    assert.deepEqual(w.sent.map((s) => s.n), [100, 1, 2, 2, 3, 4]);
    assert.equal(w.run.view().phase, "done");
});

test("'Wrong transaction during boot' on a first sending is a failure, not a step done", async () => {
    const w = world({ 2: [() => refused("Wrong transaction during boot 02 != 07"), () => refused("Wrong transaction during boot 02 != 07")] });
    await w.run.start();
    assert.equal(w.run.view().phase, "failed");
    // (The fault: any such refusal counted as applied: a page holding the wrong transactions would walk to "done".)
    await w.run.tryAgain();
    assert.equal(w.run.view().phase, "failed");
    assert.deepEqual(w.sent.map((s) => s.n), [100, 1, 2, 2]);
});

test("pressing 'Try again' twice sends once", async () => {
    const w = world({ 2: [() => refused("no")] });
    await w.run.start();
    await Promise.all([w.run.tryAgain(), w.run.tryAgain()]);
    assert.deepEqual(w.sent.map((s) => s.n), [100, 1, 2, 2, 3, 4]);
});

test("the first block's own push failing is shown the same way, and sent again on 'Try again'", async () => {
    let first = true;
    const views = [];
    const run = bootRun(
        plan(),
        {
            pushBoot: async () => (first ? ((first = false), { actionTraces: [], error: "the genesis was refused" }) : { actionTraces: [] }),
            push: async () => ({ actionTraces: [] }),
        },
        (v) => views.push(v),
    );
    await run.start();
    assert.equal(run.view().failure.step, "Initializing chain");
    assert.equal(run.view().failure.words, "the genesis was refused");
    assert.deepEqual(statuses(run.view()), ["failed", "waiting", "waiting", "waiting", "waiting"]);
    await run.tryAgain();
    assert.equal(run.view().phase, "done");
});

test("a node that has not yet taken the producer's name refuses the first block: it is sent again by itself, a few times and no more", async () => {
    // The name is set on the node a moment before the first push, and the
    // node's producer takes it a moment later: "no producer name set".
    // Nothing was booted by a refused first block.
    const quiet = (refusals) => {
        let asked = 0;
        const waits = [];
        const run = bootRun(
            plan(),
            { pushBoot: async () => ((asked += 1), asked <= refusals ? { actionTraces: [], error: "no producer name set" } : { actionTraces: [] }), push: async () => ({ actionTraces: [] }) },
            () => undefined,
            { wait: async (ms) => void waits.push(ms) },
        );
        return { run, waits, asked: () => asked };
    };
    const soon = quiet(2);
    await soon.run.start();
    // (The fault: the first refusal put on the screen, for a person to press through every time.)
    assert.equal(soon.run.view().phase, "done");
    assert.equal(soon.asked(), 3);
    const never = quiet(Infinity);
    await never.run.start();
    // (The fault: asking for ever, the loader up with nothing to press.)
    assert.equal(never.run.view().phase, "failed");
    assert.equal(never.run.view().failure.words, "no producer name set");
    assert.equal(never.asked(), 6);
    assert.equal(never.waits.length, 5);
});

// THE BOOT'S OWN LAST STEP IS REFUSED BY A SERVICE OF THE CHAIN ("Opening the network": what the boot does after
// every package is installed; it shares its transaction with the steps just before it). It can only be sent again
// as it is, on the same chain, so it is refused again, and it cannot be left out: the chain cannot finish its boot.
// FAULTS: the page telling its person to keep pressing "Try again" on a chain that can never go on, with no word
// that the way on is to start over; the same said of a step that only got no answer, of one the node itself
// refused (another try may pass), or of a package's step, sending somebody to throw away a chain for nothing.
test("the chain refuses the boot's last step, the opening: the view says this boot cannot finish, and the page's words say to start over", async () => {
    const { CANNOT_FINISH, CANNOT_FINISH_AGAIN, OPENING_LABEL } = await import("../src/lib/boot-run.ts");
    const opening = (answers) => {
        const views = [];
        const asked = [];
        const ask = async (url, init) => {
            const n = new Uint8Array(init.body)[0];
            asked.push(n);
            const next = (answers[n] ?? []).shift();
            if (next === "lost") throw new TypeError("Failed to fetch");
            return next ? next() : applied();
        };
        // (As a boot is: the last transaction carries the last package step and the opening together.)
        const p = plan();
        p.labels.push("Starting the network", OPENING_LABEL);
        p.transactions.push({ bytes: new Uint8Array([5]), completed: 4, started: 6 });
        const run = bootRun(p, { pushBoot: async () => ({ actionTraces: [] }), push: (bytes) => pushToBlock(ask, PUSH, bytes) }, (view) => views.push(view));
        return { run, views, asked };
    };
    // Refused by the chain: cannot finish.
    const w = opening({ 5: [() => refused("account already exists"), () => refused("account already exists")] });
    await w.run.start();
    const view = w.views.at(-1);
    assert.equal(view.phase, "failed");
    assert.equal(view.failure.step, "Starting the network, Opening the network");
    assert.deepEqual(statuses(view), ["done", "done", "done", "done", "done", "failed", "failed"]);
    assert.equal(view.failure.words, "account already exists");
    assert.equal(view.failure.cannotFinish, true);
    assert.deepEqual(view.failure.controls, ["try-again"], "a failure with nothing to press");
    assert.match(CANNOT_FINISH, /^This network cannot be finished\./);
    assert.match(CANNOT_FINISH, /Start over: stop this node, start it again with an empty data folder, and create the network again\./);
    // (Sent again all the same: the same bytes, the same refusal, the same view.)
    assert.equal(view.failure.again, undefined, "said to have been sent again before it was");
    await w.run.tryAgain();
    assert.deepEqual(w.asked.slice(-2), [5, 5]);
    assert.equal(w.views.at(-1).failure.cannotFinish, true);
    // SENT AGAIN AND REFUSED AGAIN: the note says that it was, not that it would be.
    assert.equal(w.views.at(-1).failure.again, true);
    assert.match(CANNOT_FINISH, /and it would be refused again: nothing can be changed/);
    assert.match(CANNOT_FINISH_AGAIN, /exactly as it was\. It was sent again and refused again: nothing can be changed/);
    assert.equal(CANNOT_FINISH_AGAIN.replace(". It was sent again and refused again", ", and it would be refused again"), CANNOT_FINISH);
    // The same, where the transaction ran and its trace says a service aborted it (cause 0), as a node answers a
    // boot's transaction; and not where the trace says the node stopped it (its cause code).
    const ran = (cause) => () => new Response(JSON.stringify({ outcome: "failed", error: "account already exists", trace: { actionTraces: [], error: "account already exists", cause } }), { status: 200 });
    const aborted = opening({ 5: [ran(0)] });
    await aborted.run.start();
    assert.equal(aborted.views.at(-1).failure.words, "account already exists");
    assert.equal(aborted.views.at(-1).failure.cannotFinish, true);
    const stopped = opening({ 5: [ran(1)] });
    await stopped.run.start();
    assert.equal(stopped.views.at(-1).phase, "failed");
    assert.equal(stopped.views.at(-1).failure.cannotFinish, undefined);
    // SENT AGAIN ALL THE SAME, and this time the node does not answer: the screen that says it is still waiting
    // carries the same word, that this boot cannot finish. (The fault: "keep waiting" said of a step known to be
    // beyond help.)
    {
        const views = [];
        const p = plan();
        p.labels.push("Starting the network", OPENING_LABEL);
        p.transactions.push({ bytes: new Uint8Array([5]), completed: 4, started: 6 });
        let pushes = 0;
        let tick;
        const run = bootRun(
            p,
            {
                pushBoot: async () => ({ actionTraces: [] }),
                push: (bytes) => (bytes[0] !== 5 ? Promise.resolve({ actionTraces: [] }) : (pushes += 1) === 1 ? Promise.resolve({ actionTraces: [], error: "account already exists", cause: 0 }) : new Promise(() => undefined)),
                state: async () => ({ chain: true, finished: false, left: 1 }),
            },
            (view) => views.push(view),
            { timer: () => new Promise((r) => (tick = r)) },
        );
        await run.start();
        assert.equal(views.at(-1).failure.cannotFinish, true);
        void run.tryAgain();
        await new Promise((r) => setTimeout(r, 5));
        tick();
        await new Promise((r) => setTimeout(r, 5));
        assert.equal(views.at(-1).phase, "running");
        assert.equal(views.at(-1).late?.cannotFinish, true);
    }
    // No answer at all to the same step: not known to be refused, so not said to be beyond help.
    const lost = opening({ 5: ["lost"] });
    await lost.run.start();
    assert.equal(lost.views.at(-1).phase, "failed");
    assert.equal(lost.views.at(-1).failure.cannotFinish, undefined);
    // The node's own refusal of it (it ran too long): another try may pass.
    const slow = opening({ 5: [() => new Response(JSON.stringify({ cause: "node", error: { trxId: "", actionIndex: null, service: null, method: null, bytes: "01000000" }, text: "" }), { status: 500 })] });
    await slow.run.start();
    assert.equal(slow.views.at(-1).phase, "failed");
    assert.equal(slow.views.at(-1).failure.cannotFinish, undefined);
    await slow.run.tryAgain();
    assert.equal(slow.views.at(-1).phase, "done");
    // A package's step refused: "Try again", as before.
    const pack = opening({ 2: [() => refused("transaction has expired")] });
    await pack.run.start();
    assert.equal(pack.views.at(-1).failure.step, "Installing Docs");
    assert.equal(pack.views.at(-1).failure.cannotFinish, undefined);
    // And a boot whose opening is taken ends as any other.
    const whole = opening({});
    await whole.run.start();
    assert.equal(whole.views.at(-1).phase, "done");
});
