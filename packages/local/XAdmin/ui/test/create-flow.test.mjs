// The Create flow has no security-device step: the node's vault, which the
// admin's passkey unlocked, holds the block-signing key
// (rust/node/psinode/VAULT.md). The flow asks the node for the claim of
// that key, with no device and no key of its own, and boots with it.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { Step, createSteps } from "../src/lib/create-steps.ts";
import { accountKeyPem, blockSigningKey } from "../src/lib/vault-key.ts";

test("the steps of the Create flow: no device step and no key to save or type back, on any template", () => {
    const shown = createSteps().filter((s) => !s.skip).map((s) => s.step);
    assert.deepEqual(shown, ["CHAIN_TYPE", "BLOCK_PRODUCER", "PRE_BOOT_CONFIRMATION", "BOOT"]);
    // (The faults: a device step; a step that shows a key made in the page.)
    assert.equal(Object.values(Step).some((step) => /DEVICE|KEY/i.test(step)), false);
});

test("the producer's account key is the vault's: its public half, asked by its name, as PEM", async () => {
    const der = Buffer.from("3059301306072a8648ce3d020106082a8648ce3d03010703420004" + "cd".repeat(64), "hex");
    const sent = [];
    const post = async (path, body) => (sent.push({ path, body }), new Response(JSON.stringify({ label: body.label, publicKey: der.toString("base64url") }), { status: 200 }));
    const pem = await accountKeyPem(post, "node.account.producer");
    // (The fault: a key made in the page, or another key of the vault's, given to the boot.)
    assert.deepEqual(sent, [{ path: "/vault/account-key", body: { label: "node.account.producer" } }]);
    assert.match(pem, /^-----BEGIN PUBLIC KEY-----\n[A-Za-z0-9+/=\n]+\n-----END PUBLIC KEY-----\n$/);
    assert.deepEqual(Buffer.from(pem.replace(/-----[A-Z ]+-----|\n/g, ""), "base64"), der);
    for (const bad of [{}, { publicKey: 5 }, { publicKey: "short" }, []])
        await assert.rejects(accountKeyPem(async () => new Response(JSON.stringify(bad), { status: 200 }), "node.account.producer"), /account's key/);
});

test("the block-signing key is the vault's: asked with no device and no key, and the key answered is the one used", async () => {
    const sent = [];
    // (A key as the node's call for its keys answers it: the word of its type and its bytes. It is no claim, and names no code.)
    const key = { service: "verify-r1", rawData: "3059301306072a8648ce3d020106082a8648ce3d03010703420004" + "ab".repeat(64) };
    const post = async (path, body) => (sent.push({ path, body }), new Response(JSON.stringify([key]), { status: 200 }));
    assert.deepEqual(await blockSigningKey(post, "verify-r1"), key);
    // (The fault: a device, or a key made in the page, sent along.)
    assert.deepEqual(sent,[{ path: "/native/admin/keys", body: { service: "verify-r1" } }]);
    // The same answer every time is the node's to give; an answer that is not a key of that type is refused here.
    for (const bad of[[], {}, [{ service: "verify-k1", rawData: key.rawData }], [{ service: "verify-r1" }], [{ service: "verify-r1", rawData: "not hex" }]])
        await assert.rejects(blockSigningKey(async () => new Response(JSON.stringify(bad), { status: 200 }), "verify-r1"), /block-signing key/);
});
