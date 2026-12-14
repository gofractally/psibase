// What the admin pages say of a node that has no block yet
// (src/lib/node-status.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { withoutChain } from "../src/lib/node-status.ts";

test("a node with no block: nothing done, joining, or not known yet", () => {
    assert.deepEqual(withoutChain([]), { state: "nothing" });
    // (The fault: a node that has just been told to join a network, and is waiting for its first block, told to create or join one.)
    assert.deepEqual(withoutChain(["https://a.example/"]), { state: "joining", peers: ["https://a.example/"] });
    // (The fault: "nothing done" said before the node's configuration was read, which is what a page shows for a moment after a join.)
    assert.deepEqual(withoutChain(undefined), { state: "unknown" });
});
