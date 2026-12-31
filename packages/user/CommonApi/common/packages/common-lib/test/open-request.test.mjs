// WHAT A PAGE ASKS THE FRAME TO OPEN, AND THREE REQUESTS THAT ARE NONE (src/messaging/client-plugin.ts,
// `isClientPluginRequest`).
//
// No page is a terminal. The frame serves no page an app's terminal view, the list of the apps that have one, or
// a question of the host's about the person's own files. The three requests that were for those (`view-module`,
// `views`, `host-answer`) are no requests of a page: the guard takes none of them, so no frame hears one.
//
// An `open` names nothing, or the app the channel is the view of (the dock's page only: the frame's rule, not the
// guard's). The guard knows no member `terminal`. An `open` that says it, whatever it says, is an `open` to the
// guard and goes on to the frame, which refuses it whole (Supervisor ui src/host/frame.ts): dropped here, a page
// that still says the word would be passed over in silence, and the frame's refusal would never be seen.
import assert from "node:assert/strict";
import { test } from "node:test";

const { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } = await import("../src/messaging/client-plugin.ts");

const ask = (more) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more });

test("the three requests only a terminal page made are no requests: formed as they were, the guard takes none", () => {
    assert.equal(ask({ action: "view-module", id: 1 }), false);
    assert.equal(ask({ action: "views", id: 1, apps: ["tokens"] }), false);
    assert.equal(ask({ action: "views", id: 1, apps: [] }), false);
    assert.equal(ask({ action: "host-answer", id: 1, ok: true, json: "[]" }), false);
    assert.equal(ask({ action: "host-answer", id: 1, ok: false, json: '"no"' }), false);
});

test("`open` is a request, with or without the app it is the view of; a view that is not text is none", () => {
    assert.equal(ask({ action: "open" }), true);
    assert.equal(ask({ action: "open", view: "tokens" }), true);
    assert.equal(ask({ action: "open", view: 7 }), false);
    assert.equal(ask({ action: "open", view: null }), false);
});

test("the guard knows no member `terminal`: an `open` that says it goes on to the frame, whatever it says", () => {
    for (const terminal of [true, false, "yes", 1, null, {}]) assert.equal(ask({ action: "open", terminal }), true, JSON.stringify(terminal));
    assert.equal(ask({ action: "open", view: "tokens", terminal: "yes" }), true);
});

// THE DOCK'S `key-rows`: a press says what its row showed (`shown`) as a number. What is said otherwise is no request:
// the frame is never handed a text or a truth value to read a row's kind from. A press that says none is still a
// request, and the frame answers it: dropped here, the dock would wait for an answer nobody gives.
test("`key-rows`: what the pressed row showed is a number, or is not said; anything else is no request", () => {
    const rows = (more) => ask({ action: "key-rows", id: 1, as: "alice", press: true, remove: "chat", ...more });
    for (const shown of [0, 1, 2, 3]) assert.equal(rows({ shown }), true, String(shown));
    assert.equal(rows({}), true);
    for (const shown of ["0", "2", true, null, {}, [0]]) assert.equal(rows({ shown }), false, JSON.stringify(shown));
});

// And whether the row was shown as holding a key that is not this device's (`other`): the one value `true`, or not
// said. A row's own `other` is `true` or absent, and the request says it the same way.
test("`key-rows`: that the pressed row was shown as another passkey's key is `true`, or is not said; anything else is no request", () => {
    const rows = (more) => ask({ action: "key-rows", id: 1, as: "alice", press: true, remove: "chat", shown: 2, ...more });
    assert.equal(rows({ other: true }), true);
    assert.equal(rows({}), true);
    for (const other of [false, "true", 1, null, {}]) assert.equal(rows({ other }), false, JSON.stringify(other));
});
