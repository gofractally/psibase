// Where the chain's boot stands, as the node says it (src/lib/boot-state.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { bootStanding, parseBootState, unfinishedWords, within, setupOnLoad } from "../src/lib/boot-state.ts";

test("only the node's own answer is one", () => {
    assert.deepEqual(parseBootState({ chain: true, finished: false, left: 3 }), { chain: true, finished: false, left: 3 });
    // (The fault: an answer that is not one taken for "no chain" or for "finished".)
    for (const not of [undefined, null, {}, [], "finished", { chain: true }, { chain: true, finished: "yes", left: 0 }, { chain: true, finished: true, left: -1 }, { chain: 1, finished: true, left: 0 }])
        assert.equal(parseBootState(not), undefined, JSON.stringify(not));
});

test("no chain, a boot that ran to its end, and one left part-way are three things", () => {
    assert.deepEqual(bootStanding({ chain: false, finished: false, left: 0 }), { is: "none" });
    assert.deepEqual(bootStanding({ chain: true, finished: true, left: 0 }), { is: "finished" });
    // (The fault: a chain left part-way shown as ready, because it has a first block.)
    assert.deepEqual(bootStanding({ chain: true, finished: false, left: 12 }), { is: "unfinished", left: 12 });
    assert.match(unfinishedWords(12), /12 of its transactions have not run/);
    assert.match(unfinishedWords(1), /1 of its transactions has not run/);
    assert.match(unfinishedWords(12), /do not reload it/);
    assert.match(unfinishedWords(12), /has to be started over/);
});

test("a wait that is not answered in its time fails with what was waited for", async () => {
    const timers = [];
    const timer = () => new Promise((r) => timers.push(r));
    assert.equal(await within(1000, "x", Promise.resolve(7), timer), 7);
    const waited = within(30000, "the node's block-signing key", new Promise(() => undefined), timer);
    timers.forEach((r) => r());
    // (The fault: a request before the first push that never answers, and a screen that says "Preparing" for ever.)
    await assert.rejects(waited, /did not answer in 30 s: the node's block-signing key\./);
});

test("the pages that make a chain, loaded on a node that has one, give way to the admin pages", () => {
    assert.equal(setupOnLoad({ chain: false, finished: false, left: 0 }), "setup");
    // (The fault: Create's first screen on a chain that is whole, after the tab that booted it was loaded again.)
    assert.equal(setupOnLoad({ chain: true, finished: true, left: 0 }), "admin");
    // (A boot left part-way is said on the admin pages; Create cannot finish it.)
    assert.equal(setupOnLoad({ chain: true, finished: false, left: 3 }), "admin");
    assert.equal(setupOnLoad(undefined), "setup");
});
