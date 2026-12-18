// A LIVE QUERY'S MESSAGES (src/messaging/client-plugin.ts): the query and every answer are BYTES in the message
// itself, each at most its size; what is text, a list of numbers or a buffer is not one of them.
import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";

const { CLIENT_HOST_ANSWERS, CLIENT_PLUGIN_REQUEST, LIVE_ITEM_MAX_BYTES, LIVE_QUERY_MAX_BYTES, isBytes, isClientPluginRequest, isLiveItem } = await import("../src/messaging/client-plugin.ts");

const ask = (more) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more });
const item = (more) => isLiveItem({ kind: "live", id: 1, block: 4, pending: false, followed: true, answer: new Uint8Array([0, 0xff]), ...more });

test("the sizes: a query is at most 64 KiB, an answer at most 8 MiB", () => {
    assert.equal(LIVE_QUERY_MAX_BYTES, 64 * 1024);
    assert.equal(LIVE_ITEM_MAX_BYTES, 8 * 1024 * 1024);
});

test("a frame says that it answers live queries", () => {
    assert.ok(CLIENT_HOST_ANSWERS.includes("live"));
});

test("`live` is a request with a number and bytes of at most the size; `live-stop` with a number", () => {
    assert.equal(ask({ action: "live", id: 1, query: new Uint8Array([0, 0xff, 0x80]) }), true);
    assert.equal(ask({ action: "live", id: 1, query: new Uint8Array(0) }), true);
    assert.equal(ask({ action: "live", id: 1, query: new Uint8Array(LIVE_QUERY_MAX_BYTES) }), true);
    assert.equal(ask({ action: "live", id: 1, query: new Uint8Array(LIVE_QUERY_MAX_BYTES + 1) }), false);
    assert.equal(ask({ action: "live", id: "1", query: new Uint8Array(1) }), false);
    assert.equal(ask({ action: "live", id: 1 }), false);
    assert.equal(ask({ action: "live-stop", id: 1 }), true);
    assert.equal(ask({ action: "live-stop" }), false);
});

test("a query that is text (hex, base64), a list of numbers, a buffer or another view is not bytes", () => {
    for (const query of ["00ff80", "AP+A", [0, 255, 128], new ArrayBuffer(3), new Uint16Array(2), new DataView(new ArrayBuffer(2)), { length: 3, byteLength: 3 }, null])
        assert.equal(ask({ action: "live", id: 1, query }), false, String(query));
});

test("bytes made in another window are bytes (a message's are the receiving window's own, a test's or a dock's may not be)", () => {
    const other = vm.runInNewContext("new Uint8Array([0, 255, 128])");
    assert.equal(other instanceof Uint8Array, false, "another realm's");
    assert.equal(isBytes(other, 8), true);
    assert.equal(ask({ action: "live", id: 1, query: other }), true);
});

test("an answer is a block, whether it is pending, whether it is followed, and bytes of at most the size", () => {
    assert.equal(item({}), true);
    assert.equal(item({ followed: false }), true);
    assert.equal(item({ followed: undefined }), false);
    assert.equal(item({ followed: 1 }), false);
    assert.equal(item({ answer: new Uint8Array(LIVE_ITEM_MAX_BYTES) }), true);
    assert.equal(item({ answer: new Uint8Array(LIVE_ITEM_MAX_BYTES + 1) }), false);
    assert.equal(item({ answer: "00ff" }), false);
    assert.equal(item({ answer: [0, 255] }), false);
    assert.equal(item({ answer: undefined }), false);
    assert.equal(item({ block: -1 }), false);
    assert.equal(item({ block: 1.5 }), false);
    assert.equal(item({ block: "4" }), false);
    assert.equal(item({ pending: 0 }), false);
    assert.equal(item({ id: "1" }), false);
    assert.equal(item({ kind: "reply" }), false);
});
