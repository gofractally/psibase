// When a page asks the branding service at all (shared-ui/lib/no-chain-account.ts).
import assert from "node:assert/strict";
import test from "node:test";

import { asksBranding, hostHeading, isNodeOwnHost, networkHostName } from "../../../../shared-ui/lib/no-chain-account.ts";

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

test("the node's admin with no chain account: the host stands where the network's name would, and it is never empty or a placeholder", () => {
    // The node's word for its root host (its sign-in state), with the producer's name before it.
    assert.equal(hostHeading("x-admin.net.example", "net.example", "prod"), "prod@net.example");
    // A node that does not say (it has no passkey routes): the page's own host without its first label.
    assert.equal(hostHeading("x-admin.net.example", "", "prod"), "prod@net.example");
    assert.equal(hostHeading("x-admin.net.example", undefined, undefined), "net.example");
    // No producer's name yet, and a host of one label: the host all the same.
    assert.equal(hostHeading("localhost", undefined, ""), "localhost");
    for (const said of [hostHeading("x-admin.net.example", undefined, "prod"), hostHeading("x-admin.psibase.localhost", "", undefined)]) assert.ok(said.length > 0 && !said.includes("?"), said);
});
