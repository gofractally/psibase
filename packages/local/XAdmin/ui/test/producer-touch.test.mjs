// What a page says and sends where it sends the admin's touch itself, for a
// signature by the vault's key for the producer's account
// (src/lib/producer-touch.ts): a transaction sent as that account
// (src/lib/open-signup.ts, `asProducer`: opening sign-up, paying the
// miner's pot) and the hand-over's begin. On a node whose admin is a secret
// key (gofractally/psibase#3019) the key is asked for where a passkey is
// touched, and what is said names the key.
//
// The touch is this node's own (src/lib/vault-touch.ts), taken through the
// page's client of the vault (src/lib/vault-admin.ts) or a vault that
// records how it was called.
//
// It does not show that open-signup.ts or a page calls these: this runner
// can load neither (the page's wasm, a .tsx file).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { keyNotGiven } from "../src/lib/admin-key-setup.ts";
import { AdminLoginError, KEY_REMOVED, KEY_WRONG, wasCancelled } from "../src/lib/admin-login.ts";
import { refusedError, refusedWords, signingTouch, signingWords } from "../src/lib/producer-touch.ts";
import { vaultAdmin } from "../src/lib/vault-admin.ts";
import { vaultTouchFor } from "../src/lib/vault-touch.ts";

/** The person at the key's box, and the browser's passkeys: how often each was asked. Neither is ever to answer here. */
const asked = () => {
    const a = { key: 0, passkey: 0 };
    a.askKey = async () => {
        a.key += 1;
        throw keyNotGiven();
    };
    a.passkeys = {
        create: async () => {
            throw new Error("a touch makes no passkey");
        },
        get: async () => {
            a.passkey += 1;
            throw Object.assign(new Error("The operation either timed out or was not allowed."), { name: "NotAllowedError" });
        },
    };
    return a;
};

/** A vault that records which of its two ways a touch came by, and what it was given. */
const recording = () => {
    const v = { calls: [] };
    const touched = (way, given) => {
        v.calls.push([way, given]);
        return { nonce: `nonce-${v.calls.length}`, box: `box-${v.calls.length}` };
    };
    v.touch = async (passkeys) => touched("touch", passkeys);
    v.touchByKey = async (askKey) => touched("touchByKey", askKey);
    return v;
};

/** One send as the producer `prod`, as `asProducer` does it: what is said, then what the request carries. */
const send = async (what, how, vault) => {
    const said = signingWords(what, { producer: "prod", ...how });
    return { said, carries: await signingTouch(how, vault) };
};

// FAULT: anything a passkey node's admin sees or sends changed by the key's coming: these are the sentence and the
// touch of before.
test("a passkey node's send says what it said before there was a key, and takes one touch of the passkey", async () => {
    const a = asked();
    const vault = recording();
    const how = { admin: vaultTouchFor(false, a.askKey, a.passkeys), development: false };
    assert.deepEqual(await send("Paying 5 to the miner's pot", how, vault), {
        said: "Paying 5 to the miner's pot: touch your passkey to sign as prod.",
        carries: { touch: { nonce: "nonce-1", box: "box-1" } },
    });
    assert.deepEqual(vault.calls, [["touch", a.passkeys]]);
});

// FAULTS: a key node's admin told to touch a passkey they do not have, or shown a passkey prompt; the key asked for
// once and its touch used for the second transaction too (a touch is good once: the second would be refused), or
// kept at all.
test("a key node's send says the key's sentence and takes its touch through the key's asker, anew for each signature", async () => {
    const a = asked();
    const vault = recording();
    const how = { admin: vaultTouchFor(true, a.askKey, a.passkeys), development: false };
    // (Opening sign-up is two transactions: the account made, then paid.)
    assert.deepEqual(await send("Making the account signup-acct", how, vault), {
        said: "Making the account signup-acct: give your secret key to sign as prod.",
        carries: { touch: { nonce: "nonce-1", box: "box-1" } },
    });
    assert.deepEqual(await send("Paying 100 to signup-acct", how, vault), {
        said: "Paying 100 to signup-acct: give your secret key to sign as prod.",
        carries: { touch: { nonce: "nonce-2", box: "box-2" } },
    });
    assert.deepEqual(vault.calls, [
        ["touchByKey", a.askKey],
        ["touchByKey", a.askKey],
    ]);

    // THROUGH THE PAGE'S OWN CLIENT OF THE VAULT: the person is asked in the key's box, once; closing it is a prompt
    // that was closed to the page (which then says the key was not given), the node was asked nothing, and no
    // passkey prompt was put up.
    const requests = [];
    const node = vaultAdmin(async (address) => {
        requests.push(address);
        return new Response("{}", { status: 500 });
    });
    await assert.rejects(signingTouch(how, node), wasCancelled);
    assert.deepEqual([a.key, a.passkey, requests.length], [1, 0, 0]);
    // (A passkey node, the same way: the passkey's prompt after the node's challenge, and never the key's box.)
    const b = asked();
    const challenged = vaultAdmin(async () => new Response(JSON.stringify({ publicKey: "AA", nonce: "AA", rpId: "x-admin.psibase.localhost", credentialId: "AA" }), { status: 200 }));
    await assert.rejects(signingTouch({ admin: vaultTouchFor(false, b.askKey, b.passkeys), development: false }, challenged), wasCancelled);
    assert.deepEqual([b.key, b.passkey], [0, 1]);
});

// FAULT: a test node, whose vault asks for no touch, asking its admin for a passkey or a key.
test("a test node's send says only what is being done, asks nobody and carries no touch", async () => {
    for (const byKey of [true, false]) {
        const a = asked();
        const vault = recording();
        const how = { admin: vaultTouchFor(byKey, a.askKey, a.passkeys), development: true };
        assert.deepEqual(await send("Paying 5 to the miner's pot", how, vault), { said: "Paying 5 to the miner's pot.", carries: {} });
        assert.deepEqual(vault.calls, []);
        assert.deepEqual([a.key, a.passkey], [0, 0]);
    }
});

// The vault cannot tell a key from a passkey, so what it refuses names a passkey. The page knows which it sent.
// FAULTS: a wrong key answered with "this passkey cannot unlock the node's vault" on a node that has no passkey;
// any other sentence of the node's changed; anything at all changed on a passkey node.
test("what the vault refuses after the touch is said of the key on a key node, and as it was said everywhere else", () => {
    const key = { byKey: true };
    const passkey = { byKey: false };
    const WRONG = "this passkey cannot unlock the node's vault";
    const REMOVED = "this passkey was removed from the node's vault";
    assert.equal(refusedWords(key, WRONG), KEY_WRONG);
    assert.equal(refusedWords(key, REMOVED), KEY_REMOVED);
    // (An answer's body as common-lib's `postJson` hands it on: the hand-over's begin.)
    assert.equal(refusedWords(key, JSON.stringify({ error: WRONG })), KEY_WRONG);
    // Anything else is the node's own, as it said it: words, a body, or neither.
    for (const said of ["prod is not this node's producer account, which is other.", JSON.stringify({ error: "This request's value is in use: make a new request" }), JSON.stringify({ error: 7 }), "null", "[]", "", "{"])
        assert.equal(refusedWords(key, said), said);
    // A passkey node: character for character.
    for (const said of [WRONG, REMOVED, JSON.stringify({ error: WRONG })]) assert.equal(refusedWords(passkey, said), said);

    // What was thrown: the key's words where they differ, and otherwise the very error (its kind and status are the caller's to read).
    const refused = new AdminLoginError(403, WRONG);
    const ofKey = refusedError(key, refused);
    assert.ok(ofKey instanceof Error);
    assert.equal(ofKey.message, KEY_WRONG);
    assert.equal(refusedError(passkey, refused), refused);
    const other = new AdminLoginError(503, "the node's vault gave no challenge");
    assert.equal(refusedError(key, other), other);
    const closed = keyNotGiven();
    assert.equal(refusedError(key, closed), closed);
    assert.equal(refusedError(key, "not an error"), "not an error");
});
