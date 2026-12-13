// What the page shows when a step of saving or removing a proxy fails
// (src/failed.ts; src/app.tsx throws it and shows its message).
//
// yarn test (from packages/local/XProxy/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { failed } from "../src/failed.ts";

const hex = (text) => Buffer.from(text).toString("hex");
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("the host is not a name")}"},"text":"the host is not a name"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;
const said = async (step, status, body) => (await failed(step, new Response(body, { status }))).message;

test("a step that failed says the step and the plain words", async () => {
    // (a) the service's abort, (b) the node's cause with its words: the node's answer to a run of serve that failed
    assert.equal(await said("set_origin_server", 500, ABORT), "set_origin_server: the host is not a name");
    assert.equal(await said("register_server", 500, TIMED_OUT), "register_server: transaction timed out");
    // (c) an older node: the words as text
    assert.equal(await said("set_origin_server", 500, "the host is not a name\n"), "set_origin_server: the host is not a name");
    // (d) the service's own errors: the body as it is; with none, the status
    assert.equal(await said("unregister_server", 401, "Not authorized"), "unregister_server: Not authorized");
    assert.equal(await said("remove_origin_server", 400, `{"error":"bad request"}`), `remove_origin_server: {"error":"bad request"}`);
    assert.equal(await said("register_server", 502, ""), "register_server: the node answered 502");
});
