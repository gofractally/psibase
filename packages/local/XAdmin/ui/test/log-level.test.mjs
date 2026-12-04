// The log page's level choice (src/log/level.ts): what is sent on the log's
// socket for each level, and the line that says what the page is showing.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { LEVELS, filterMessage, filterNote, levelFilter, levelOf } from "../src/log/level.ts";

test("a level's filter is the node's own filter language, as a logger's `filter` in its config", () => {
    assert.deepEqual([...LEVELS], ["info", "debug"]);
    assert.equal(levelFilter("info"), "Severity >= info");
    assert.equal(levelFilter("debug"), "Severity >= debug");
});

test("what is sent on the socket: the connection's logger configuration, a JSON object with the one member `filter`", () => {
    assert.equal(filterMessage(levelFilter("info")), '{"filter":"Severity >= info"}');
    assert.equal(filterMessage(levelFilter("debug")), '{"filter":"Severity >= debug"}');
    // A filter written by hand is sent as it was written.
    assert.equal(filterMessage('Severity >= warning and Channel = "p2p"'), '{"filter":"Severity >= warning and Channel = \\"p2p\\""}');
});

test("the level a filter is, where it is one of the two; a filter written by hand is neither", () => {
    assert.equal(levelOf("Severity >= info"), "info");
    assert.equal(levelOf("  Severity  >=  debug "), "debug");
    assert.equal(levelOf("Severity >= warning"), undefined);
    assert.equal(levelOf("Severity >= info and Channel = p2p"), undefined);
    assert.equal(levelOf(""), undefined);
});

test("the line under the filter says what is shown, and why a quiet page is not a dead one", () => {
    assert.equal(filterNote(levelFilter("info")), "Showing info and above; an idle node writes one summary a minute");
    assert.equal(filterNote(levelFilter("debug")), "Showing debug and above");
    assert.equal(filterNote("Severity >= warning"), "Showing what this filter lets through: Severity >= warning");
    assert.equal(filterNote(""), "No filter is set: the node sends nothing until one is");
});
