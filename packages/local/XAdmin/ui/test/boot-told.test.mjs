// The boot's end is TOLD to the person who started it, whatever became of
// the page meanwhile; and the pages are not taken away, with the boot's
// transactions, for one question the node did not answer.
import assert from "node:assert/strict";
import { test } from "node:test";

import { bootMark } from "../src/lib/boot-mark.ts";
import { setupOnLoad } from "../src/lib/boot-state.ts";
import { readingThrough, staysThroughSilence } from "../src/lib/gate-hold.ts";

const storage = () => {
    const kept = new Map();
    return { getItem: (k) => (kept.has(k) ? kept.get(k) : null), setItem: (k, v) => void kept.set(k, String(v)), removeItem: (k) => void kept.delete(k), kept };
};

test("a boot started in this tab is remembered by the tab, with its packages, until the person has been told its end", () => {
    const store = storage();
    const mark = bootMark(store);
    assert.equal(mark.get(), undefined);
    mark.set(["Accounts", "Tokens"]);
    assert.deepEqual(mark.get(), { packages: ["Accounts", "Tokens"] });
    // (Another page object of the same tab: the page drawn again, or loaded again.)
    assert.deepEqual(bootMark(store).get(), { packages: ["Accounts", "Tokens"] });
    mark.clear();
    assert.equal(bootMark(store).get(), undefined);
    // (The fault: something else's text under the key taken for a boot.)
    for (const not of ["", "x", "{}", '{"packages":"all"}', '{"packages":[1]}', "null"]) {
        store.setItem([...store.kept.keys()][0] ?? "k", not);
        mark.set([]);
        for (const key of store.kept.keys()) store.setItem(key, not);
        assert.equal(mark.get(), undefined, not);
    }
    // (A tab whose storage cannot be used: nothing is remembered, and nothing throws.)
    const broken = bootMark({ getItem: () => { throw new Error("no"); }, setItem: () => { throw new Error("no"); }, removeItem: () => { throw new Error("no"); } });
    broken.set(["A"]);
    assert.equal(broken.get(), undefined);
    broken.clear();
});

test("a setup page loaded on a chain whose boot this tab started shows the boot's end, not the dashboard", () => {
    const whole = { chain: true, finished: true, left: 0 };
    // (The fault: the person who pressed Create sent to the dashboard with nothing said, because the page was
    // drawn or loaded again while the boot ran to its end.)
    assert.equal(setupOnLoad(whole, true), "told");
    // Nobody's boot in this tab: the admin pages.
    assert.equal(setupOnLoad(whole, false), "admin");
    // A boot left part-way is said on the admin pages, whoever started it: its transactions are gone.
    assert.equal(setupOnLoad({ chain: true, finished: false, left: 3 }, true), "admin");
    // No chain: the setup pages, mark or none (a mark of a chain that is no more).
    assert.equal(setupOnLoad({ chain: false, finished: false, left: 0 }, true), "setup");
    assert.equal(setupOnLoad(undefined, true), "setup");
});

test("while the pages hold work, a question the node did not answer does not take them away", () => {
    // (The fault: a boot's transactions, which exist only in the page, lost to one unanswered question.)
    assert.equal(staysThroughSilence(true, true), true);
    // Nothing held: the pages go, as they do (a node that is not there).
    assert.equal(staysThroughSilence(true, false), false);
    // The pages were not shown: there is nothing to keep.
    assert.equal(staysThroughSilence(false, true), false);
});

test("while the pages hold work, a reading of the vault that got no answer leaves what was last read", () => {
    const open = { state: "unlocked", development: false };
    const locked = { state: "locked", development: false };
    assert.deepEqual(readingThrough(undefined, open, true), open);
    // An ANSWER is always taken: a vault locked meanwhile takes the pages away, work or none.
    assert.deepEqual(readingThrough(locked, open, true), locked);
    assert.deepEqual(readingThrough(open, locked, true), open);
    // Nothing held: not known is not open, as before.
    assert.equal(readingThrough(undefined, open, false), undefined);
    // Never read before: nothing to leave.
    assert.equal(readingThrough(undefined, undefined, true), undefined);
});
