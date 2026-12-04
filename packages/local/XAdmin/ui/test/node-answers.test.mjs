// How the admin pages read the node's JSON (src/lib/node-answers.ts): a
// 64-bit figure is a number or a string of digits, and an answer that does
// not fit is said to be not understood, by its route.
//
// The first answer below is a C++ node's own to GET /native/admin/perf, as
// it was read from a running node (shortened to three tasks).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { NotUnderstood, Performance, sayError, u64, u64Digits, u64Exact, understood } from "../src/lib/node-answers.ts";

const asNumbers = {
    timestamp: 546446400457,
    memory: { database: 638812160, databaseAttribution: "file-backed", code: 16023552, data: 9633792, wasmMemory: 0, wasmCode: 0, unclassified: 551354368 },
    tasks: [
        { id: 44197028, group: "chain", user: 3449677, system: 826869, pageFaults: 0, read: 0, written: 0 },
        { id: 44197031, group: "", user: 11, system: 67, pageFaults: 0, read: 0, written: 0 },
        { id: 44197036, group: "", user: 3816848, system: 12518368, pageFaults: 0, read: 0, written: 0 },
    ],
};
/** The same answer with every 64-bit figure as a string of digits, as a node that writes them so sends it. */
const asStrings = {
    timestamp: "546446400457",
    memory: { database: "638812160", databaseAttribution: "file-backed", code: "16023552", data: "9633792", wasmMemory: "0", wasmCode: "0", unclassified: "551354368" },
    tasks: asNumbers.tasks.map((t) => ({ ...t, user: String(t.user), system: String(t.system), pageFaults: "0", read: "0", written: "0" })),
};

test("a node's answer to /native/admin/perf is read the same whether its 64-bit figures are numbers or strings", () => {
    const read = understood("/native/admin/perf", Performance, asNumbers);
    assert.deepEqual(read, asNumbers);
    assert.deepEqual(understood("/native/admin/perf", Performance, asStrings), asNumbers);
    assert.equal(read.memory.database + read.memory.code + read.memory.data + read.memory.unclassified, 1215823872);
    assert.equal(read.tasks[0].user, 3449677);
});

test("a figure beyond 2^53 comes as a string and is read: as a number where a figure is drawn, exactly where it is asked for", () => {
    const beyond = "18446744073709551615";
    const read = understood("/native/admin/perf", Performance, { ...asNumbers, timestamp: beyond, tasks: [{ ...asNumbers.tasks[0], user: "9007199254740993" }] });
    assert.equal(read.timestamp, 18446744073709552000);
    assert.equal(read.tasks[0].user, 9007199254740992);
    assert.equal(u64Exact.parse(beyond), 18446744073709551615n);
    assert.equal(u64Exact.parse("9007199254740993"), 9007199254740993n);
    assert.equal(u64Exact.parse(42), 42n);
    assert.equal(u64Digits.parse(42), "42");
    assert.equal(u64Digits.parse("9007199254740993"), "9007199254740993");
});

test("what is not a count is refused: a negative, a fraction of digits, words, nothing", () => {
    for (const bad of [-1, "-1", "1.5", "1e3", "", " 1", "01", "abc", null, undefined, true, {}]) assert.equal(u64.safeParse(bad).success, false, JSON.stringify(bad));
    for (const good of [0, 1, 1.5, "0", "1", "18446744073709551615"]) assert.equal(u64.safeParse(good).success, true, JSON.stringify(good));
    assert.equal(u64Exact.safeParse(1.5).success, false);
});

test("a node with no memory figures and no tasks is understood; the attribution has a default", () => {
    assert.deepEqual(understood("/native/admin/perf", Performance, { timestamp: 1, memory: null, tasks: null }), { timestamp: 1, memory: null, tasks: null });
    const read = understood("/native/admin/perf", Performance, { timestamp: 1, memory: { database: null, code: 1, data: 2, wasmMemory: 3, wasmCode: 4, unclassified: 5 }, tasks: [] });
    assert.equal(read.memory.databaseAttribution, "unavailable");
    assert.equal(read.memory.database, null);
});

test("an answer that does not fit is not understood, and says which route", () => {
    for (const answer of [{ ...asNumbers, timestamp: "soon" }, { ...asNumbers, tasks: [{ id: 1 }] }, "<!doctype html>", null, []]) {
        assert.throws(
            () => understood("/native/admin/perf", Performance, answer),
            (e) => e instanceof NotUnderstood && e.route === "/native/admin/perf" && e.message === "The node's answer was not understood (/native/admin/perf)." && sayError(e) === e.message,
        );
    }
    assert.equal(sayError("Failed to fetch status"), "Failed to fetch status");
});
