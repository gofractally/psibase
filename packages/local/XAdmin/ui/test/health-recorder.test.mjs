// The recorder's setting and what the page says of changing it
// (src/health/recorder.ts), against the answers the format gives
// (doc/node-files/health-ring.md, "The setting").
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { NotUnderstood } from "../src/lib/node-answers.ts";
import { NOT_PERSISTED, NO_SPAN, settingOf, turnOffQuestion } from "../src/health/recorder.ts";

test("the node's answers to GET and PUT: the setting, whether the file was removed, and whether the setting was written", () => {
    assert.deepEqual(settingOf(JSON.parse('{"enabled":true}')), { enabled: true, removed: false, persisted: true });
    assert.deepEqual(settingOf(JSON.parse('{"enabled":false}')), { enabled: false, removed: false, persisted: true });
    assert.deepEqual(settingOf(JSON.parse('{"enabled":false,"removed":true}')), { enabled: false, removed: true, persisted: true });
    assert.deepEqual(settingOf(JSON.parse('{"enabled":false,"removed":true,"persisted":false}')), { enabled: false, removed: true, persisted: false });
    assert.deepEqual(settingOf(JSON.parse('{"enabled":true,"persisted":false}')), { enabled: true, removed: false, persisted: false });
    assert.throws(() => settingOf({}), NotUnderstood);
    assert.throws(() => settingOf({ enabled: "yes" }), NotUnderstood);
});

test("turning the record off deletes it: the question says so, with how far back the history goes", () => {
    assert.equal(turnOffQuestion(604800), "Turn the record off? Its history (7 days) is deleted.");
    assert.equal(turnOffQuestion(86400), "Turn the record off? Its history (1 day) is deleted.");
    assert.equal(turnOffQuestion(60), "Turn the record off? Its history (60 seconds) is deleted.");
});

test("the page's words for a setting that was not written, and for a node set to keep no record", () => {
    assert.equal(NOT_PERSISTED, "This holds until the node stops; the node could not write its settings.");
    assert.equal(NO_SPAN, "This node is set to keep no health record (health-span is 0): only what arrives while this page is open is shown");
});
