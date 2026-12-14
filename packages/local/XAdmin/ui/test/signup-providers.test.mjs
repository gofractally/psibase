// The GitHub block of the Sign-up settings: what Save sends for the
// providers (src/lib/signup-providers.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { githubClientId, withGithubClientId } from "../src/lib/signup-providers.ts";

const other = { name: "standin", label: "Stand-in", client_id: "cid", token_url: "https://p.example/token" };

test("the client id shown is the github provider's, or nothing", () => {
    assert.equal(githubClientId([other, { name: "github", client_id: "Iv1.abc" }]), "Iv1.abc");
    assert.equal(githubClientId([other]), "");
    assert.equal(githubClientId([{ name: "github" }]), "");
    assert.equal(githubClientId(undefined), "");
});

test("a client id typed is the github provider's, and every other provider and setting is as it was read", () => {
    // None yet: one is added, after the others
    assert.deepEqual(withGithubClientId([other], " Iv1.abc "), [other, { name: "github", client_id: "Iv1.abc" }]);
    // One there: its id is changed, and whatever else it was set up with is kept (an address of another GitHub, a label)
    const mine = { name: "github", client_id: "old", label: "Our GitHub", token_url: "https://gh.example/token" };
    assert.deepEqual(withGithubClientId([mine, other], "new"), [{ ...mine, client_id: "new" }, other]);
    // (The faults: a second github provider added at each Save; another provider dropped or reordered.)
    const twice = withGithubClientId(withGithubClientId([other], "a"), "b");
    assert.deepEqual(twice, [other, { name: "github", client_id: "b" }]);
    // What was read is not changed in place
    const read = [other];
    withGithubClientId(read, "x");
    assert.deepEqual(read, [other]);
});

test("the field cleared takes the github provider away, and nothing else", () => {
    assert.deepEqual(withGithubClientId([other, { name: "github", client_id: "Iv1.abc" }], "  "), [other]);
    assert.deepEqual(withGithubClientId([other], ""), [other]);
    // (The fault: a github provider kept with an empty id, which the service lists and cannot use.)
    assert.deepEqual(withGithubClientId([{ name: "github", client_id: "x" }], ""), []);
});
