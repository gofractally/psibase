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

// SIGN-UP ON, AND NO WAY THROUGH IT: the boot switches sign-up on and pays for it, and a node nobody set a provider
// on offers a visitor nothing to sign up with.
// FAULTS: the operator told nothing, so that "sign-up is on" reads as "people can sign up"; the notice left up after
// GitHub is set up (id and secret), or shown where the development sign-in lets anybody through, or shown before
// the node has said which providers it offers.
test("the notice: sign-up on, the development sign-in off, and no provider with both its id and its secret", async () => {
    const { NOBODY_CAN_SIGN_UP, nobodyCanSignUp } = await import("../src/lib/signup-providers.ts");
    const on = { open: true, dev_provider: false, providers: [] };
    const github = { name: "github", client_id: "Iv1.abc" };
    assert.equal(nobodyCanSignUp(on, []), true);
    // An id with no secret is not offered to anybody: still nobody.
    assert.equal(nobodyCanSignUp({ ...on, providers: [github] }, [{ name: "github", secret_set: false }]), true);
    // A secret with no id saved: still nobody.
    assert.equal(nobodyCanSignUp(on, [{ name: "github", secret_set: true }]), true);
    assert.equal(nobodyCanSignUp({ ...on, providers: [{ name: "github", client_id: "" }] }, [{ name: "github", secret_set: true }]), true);
    // Both: gone.
    assert.equal(nobodyCanSignUp({ ...on, providers: [github] }, [{ name: "github", secret_set: true }]), false);
    // Another provider's secret does not make github offered.
    assert.equal(nobodyCanSignUp({ ...on, providers: [github] }, [{ name: "other", secret_set: true }, { name: "github", secret_set: false }]), true);
    // The development sign-in on, or sign-up off: no notice.
    assert.equal(nobodyCanSignUp({ ...on, dev_provider: true }, []), false);
    assert.equal(nobodyCanSignUp({ ...on, open: false }, []), false);
    // Not known yet what the node offers: nothing is said.
    assert.equal(nobodyCanSignUp(on, undefined), false);
    assert.equal(
        NOBODY_CAN_SIGN_UP,
        'Sign-up is on and paid for, but nobody new can sign up by themselves yet: this node has no way set up for a new person to show they are a person. Set up "Sign in with GitHub" below. Until then, people join by an invitation made in Home.',
    );
});
