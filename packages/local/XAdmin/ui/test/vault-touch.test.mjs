// How a page proves a change to the node's vault on THIS node
// (src/lib/vault-touch.ts): by the admin's passkey, or by the box that asks
// for the admin's secret key (gofractally/psibase#3019), and never by both.
//
// What a page spreads into a change is held against the page's own client
// of the vault (src/lib/vault-admin.ts), which is what reads it, and a node
// that records what it was asked. A touch by itself is held against a vault
// that records which of its two ways was called.
//
// It does not show the box itself (src/admin-login/key-screens.tsx), nor
// that a page takes its touch from here: this runner cannot draw a .tsx
// file.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { keyNotGiven } from "../src/lib/admin-key-setup.ts";
import { wasCancelled } from "../src/lib/admin-login.ts";
import { vaultAdmin } from "../src/lib/vault-admin.ts";
import { TOUCH_WORDS, vaultTouchFor } from "../src/lib/vault-touch.ts";

const json = (status, body) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

/** The person at the key's box, who closes it each time: how often they were asked. */
const person = () => {
    const p = { asked: 0 };
    p.ask = async () => {
        p.asked += 1;
        throw keyNotGiven();
    };
    return p;
};

/** The browser's passkeys, whose prompt is closed each time: how often it was put up. */
const browser = () => {
    const b = { asked: 0 };
    b.create = async () => {
        throw new Error("a touch makes no passkey");
    };
    b.get = async () => {
        b.asked += 1;
        throw Object.assign(new Error("The operation either timed out or was not allowed."), { name: "NotAllowedError" });
    };
    return b;
};

/** The node, as far as a change gets before the admin has answered: it gives a challenge, and records every request. */
const node = () => {
    const n = { requests: [] };
    n.fetch = async (address, init = {}) => {
        n.requests.push({ address, body: init.body ? JSON.parse(init.body) : undefined });
        if (address === "/vault/challenge") return json(200, { publicKey: "AA", nonce: "AA", rpId: "x-admin.psibase.localhost", credentialId: "AA" });
        return json(200, { state: "unlocked", development: false, keys: [], secrets: [] });
    };
    return n;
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

// FAULTS: a key node's change that puts up a passkey prompt (its admin has no passkey: nothing could be changed), or
// a passkey node's that asks for a key; what is handed to a change under a name the vault's client does not read.
test("what a page hands to a change: the key's asker and no passkeys on a key node, the passkeys and no asker on a passkey node", async () => {
    for (const byKey of [true, false]) {
        const typed = person();
        const keys = browser();
        const touch = vaultTouchFor(byKey, typed.ask, keys);
        assert.equal(touch.byKey, byKey);
        assert.deepEqual(Object.keys(touch.how), byKey ? ["key"] : ["passkeys"]);
        assert.equal(byKey ? touch.how.key : touch.how.passkeys, byKey ? typed.ask : keys);
        // AS THE VAULT'S CLIENT READS IT, spread as a page spreads it. The admin is asked their own way and closes
        // it: to the page that is a prompt that was closed (`wasCancelled`), and nothing was changed.
        const n = node();
        await assert.rejects(vaultAdmin(n.fetch).change("set-secret", "x-signup.github", { ...touch.how, development: false, value: "v" }), wasCancelled);
        assert.deepEqual([typed.asked, keys.asked], byKey ? [1, 0] : [0, 1], byKey ? "a key node" : "a passkey node");
        assert.equal(n.requests.some((r) => r.address === "/vault/set-secret"), false, "something was changed");
    }
});

// FAULTS: an answer kept, so that a second change goes through on the first one's key; a test node asked for
// anything.
test("the key is asked for at every change, and a test node asks for nothing", async () => {
    const typed = person();
    const keys = browser();
    const { how } = vaultTouchFor(true, typed.ask, keys);
    const vault = vaultAdmin(node().fetch);
    for (const method of ["set-secret", "remove-secret", "set-secret"])
        await assert.rejects(vault.change(method, "x-signup.github", { ...how, development: false, value: "v" }), wasCancelled);
    assert.equal(typed.asked, 3);
    // (A test node's vault asks for no touch: the change is sent without one, whichever the admin is.)
    for (const byKey of [true, false]) {
        const testNode = node();
        await vaultAdmin(testNode.fetch).change("set-secret", "x-signup.github", { ...vaultTouchFor(byKey, typed.ask, keys).how, development: true, value: "v" });
        assert.deepEqual(testNode.requests, [{ address: "/vault/set-secret", body: { label: "x-signup.github", value: "v" } }]);
    }
    assert.deepEqual([typed.asked, keys.asked], [3, 0]);
});

// FAULTS: a touch sent by itself (a transaction as the producer account, the hand-over) taken the other admin's
// way, or both ways; one touch answered from the one before.
test("a touch by itself is one call of the vault's way for this node's admin, and never the other", async () => {
    const typed = person();
    const keys = browser();
    let vault = recording();
    const byKey = vaultTouchFor(true, typed.ask, keys);
    assert.deepEqual(await byKey.touch(vault), { nonce: "nonce-1", box: "box-1" });
    assert.deepEqual(vault.calls, [["touchByKey", typed.ask]]);
    // (Each touch is taken anew: what the vault gives now is handed on, not what it gave before.)
    assert.deepEqual(await byKey.touch(vault), { nonce: "nonce-2", box: "box-2" });
    assert.deepEqual(vault.calls.map(([way]) => way), ["touchByKey", "touchByKey"]);

    vault = recording();
    const byPasskey = vaultTouchFor(false, typed.ask, keys);
    assert.deepEqual(await byPasskey.touch(vault), { nonce: "nonce-1", box: "box-1" });
    assert.deepEqual(vault.calls, [["touch", keys]]);
    // (Nobody was asked by this itself: the asking is the vault's client's.)
    assert.deepEqual([typed.asked, keys.asked], [0, 0]);
});

// FAULTS: a passkey node's sentences changed by this (they are what its pages said before there was a key); a key
// node told to touch a passkey it does not have; the closed box said in two different sentences.
test("the two sentences about the touch: a passkey node's as they were, a key node's of the key", () => {
    assert.deepEqual(TOUCH_WORDS, {
        passkey: { before: "You will be asked to touch your passkey.", notGiven: "The passkey was not touched: nothing was changed." },
        key: { before: "You will be asked for your secret key.", notGiven: "The secret key was not given: nothing was changed." },
    });
    const typed = person();
    const keys = browser();
    assert.equal(vaultTouchFor(true, typed.ask, keys).words, TOUCH_WORDS.key);
    assert.equal(vaultTouchFor(false, typed.ask, keys).words, TOUCH_WORDS.passkey);
    // (What the box itself says when it is closed is what a page says of it.)
    assert.equal(keyNotGiven().message, TOUCH_WORDS.key.notGiven);
});
