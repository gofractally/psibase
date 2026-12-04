// When a page asks the branding service at all (shared-ui/lib/no-chain-account.ts).
import assert from "node:assert/strict";
import test from "node:test";

import { asksBranding, isNodeOwnHost, networkHostName } from "../../../../shared-ui/lib/no-chain-account.ts";

test("a page of the node's own never asks: no chain account is entered there, whoever is", () => {
    assert.equal(isNodeOwnHost("x-admin.net.example"), true);
    assert.equal(isNodeOwnHost("tokens.net.example"), false);
    assert.equal(isNodeOwnHost("max-x-.net.example"), false);
    for (const who of ["alice", null, undefined]) assert.equal(asksBranding("x-admin.net.example", who), false);
});

test("an app's page asks for an account that is entered, not for a visitor who is signed out; not knowing concludes nothing", () => {
    assert.equal(asksBranding("tokens.net.example", "alice"), true);
    assert.equal(asksBranding("tokens.net.example", null), false);
    assert.equal(asksBranding("tokens.net.example", undefined), true);
});

test("what is shown in its place is the network's host name", () => {
    assert.equal(networkHostName("x-admin.net.example"), "net.example");
    assert.equal(networkHostName("tokens.psibase.localhost"), "psibase.localhost");
    assert.equal(networkHostName("localhost"), "localhost");
});
