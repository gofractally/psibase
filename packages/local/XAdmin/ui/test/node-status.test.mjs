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

// WHERE THE ADMIN LANDS on a node with no chain (met by hand, 2026-12-15: the dashboard and "No chain running", for
// an admin whose browser came with the dashboard's address, kept from a chain that ran at that address before).
import { CHOICE, chainStanding, landingFor } from "../src/lib/node-status.ts";

test("what the node says of its chain: a chain, nothing, joining, or not known yet", () => {
    assert.equal(chainStanding(undefined, []), "unknown");
    assert.equal(chainStanding(["needgenesis"], undefined), "unknown");
    assert.equal(chainStanding(["needgenesis"], []), "nothing");
    assert.equal(chainStanding(["slow", "needgenesis"], ["wss://a.example"]), "joining");
    assert.equal(chainStanding([], []), "chain");
    assert.equal(chainStanding(["slow"], undefined), "chain");
});

// (The faults: the dashboard, or any admin page, as the landing of a node nobody has made a chain on; the choice
// forced on a node that has a chain or is joining one; the pages of the choice sent to themselves.)
test("on a node with no chain a load lands on the choice, whatever address it came with; with a chain, or joining, or not known, it is left where it is", () => {
    for (const path of ["/dashboard", "/", "", "/configuration", "/logs", "/peers", "/packages", "/health", "/setupx"]) assert.equal(landingFor("nothing", path), CHOICE, path);
    for (const path of ["/setup", "/setup/create", "/setup/join"]) assert.equal(landingFor("nothing", path), undefined, path);
    for (const standing of ["chain", "joining", "unknown"]) for (const path of ["/dashboard", "/", "/setup", "/logs"]) assert.equal(landingFor(standing, path), undefined, `${standing} ${path}`);
});
