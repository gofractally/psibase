// What the admin page sends to change something in the node's vault
// (src/lib/vault-admin.ts): against a small stand-in for x-admin's routes
// made here (NOT the node's code), which opens the box as the vault does,
// and a passkey device with the PRF extension made with node's own crypto.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import test from "node:test";

import { fromBase64Url, toBase64Url } from "../src/lib/admin-login.ts";
import { PRF_INPUT, unlockSecret } from "../src/lib/vault-box.ts";
import { parseVaultContents, touchOptions, validLabel, vaultAdmin } from "../src/lib/vault-admin.ts";

const UNLOCK_BOX = Buffer.from("psibase node vault unlock box v1");
/** The vault's `open_box`: what was sealed to `key` with `context`, or nothing. */
const openBox = (key, context, boxed) => {
    try {
        const sender = boxed.subarray(0, 65);
        const aes = crypto.hkdfSync("sha256", key.computeSecret(sender), context, Buffer.concat([UNLOCK_BOX, sender, key.getPublicKey()]), 32);
        const cipher = crypto.createDecipheriv("aes-256-gcm", Buffer.from(aes), boxed.subarray(65, 77));
        cipher.setAAD(context);
        cipher.setAuthTag(boxed.subarray(boxed.length - 16));
        return Buffer.concat([cipher.update(boxed.subarray(77, boxed.length - 16)), cipher.final()]);
    } catch {
        return undefined;
    }
};

const CREDENTIAL = crypto.randomBytes(16);
const PRF_SECRET = crypto.randomBytes(32);

/** A passkey device: it answers `get` with the PRF output for what it is asked to evaluate. */
const device = ({ prf = true } = {}) => {
    const asked = [];
    return {
        asked,
        create: async () => {
            throw new Error("a touch makes no passkey");
        },
        get: async ({ publicKey }) => {
            asked.push(publicKey);
            const first = publicKey.extensions?.prf?.eval?.first;
            const out = crypto.createHmac("sha256", PRF_SECRET).update(first).digest();
            return {
                rawId: CREDENTIAL.buffer,
                response: {},
                getClientExtensionResults: () => (prf ? { prf: { results: { first: new Uint8Array(out).buffer } } } : {}),
            };
        },
    };
};

/** x-admin's vault routes, as far as the page's client needs them. `development`: a test node's vault. */
const node = ({ development = false } = {}) => {
    const n = { requests: [], secrets: new Map(), challenges: [], development };
    const view = () => ({ state: "unlocked", development, admins: [], keys: [{ label: "node.block-signing", curve: "p256", epoch: 0, prepared: false, imported: false, public: "3059" }], secrets: [...n.secrets.keys()] });
    const json = (status, body) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
    n.fetch = async (address, init = {}) => {
        const body = init.body ? JSON.parse(init.body) : undefined;
        n.requests.push({ method: init.method ?? "GET", address, body });
        if (address === "/vault") return json(200, view());
        if (address === "/vault/challenge") {
            const key = crypto.createECDH("prime256v1");
            key.generateKeys();
            const nonce = crypto.randomBytes(32);
            n.challenges.push({ key, nonce });
            return json(200, { publicKey: toBase64Url(key.getPublicKey()), nonce: toBase64Url(nonce), rpId: "x-admin.psibase.localhost", credentialId: toBase64Url(CREDENTIAL) });
        }
        const method = address.replace("/vault/", "");
        if (!development) {
            // The vault's own check: the box opens, with a challenge of its own that is good once, to the admin's unlock secret
            const index = n.challenges.findIndex((c) => body.touch && toBase64Url(c.nonce) === body.touch.nonce);
            if (index < 0) return json(403, { error: "this passkey cannot unlock the node's vault" });
            const [challenge] = n.challenges.splice(index, 1);
            const opened = openBox(challenge.key, challenge.nonce, Buffer.from(fromBase64Url(body.touch.box)));
            const expected = Buffer.from(await unlockSecret(new Uint8Array(crypto.createHmac("sha256", PRF_SECRET).update(PRF_INPUT).digest())));
            if (!opened || !opened.equals(expected)) return json(403, { error: "this passkey cannot unlock the node's vault" });
        }
        if (method === "set-secret") n.secrets.set(body.label, body.value);
        if (method === "remove-secret") n.secrets.delete(body.label);
        return json(200, view());
    };
    return n;
};

test("a secret is set with one touch of the session's passkey, proven to the node's own challenge", async () => {
    const n = node();
    const d = device();
    const vault = vaultAdmin(n.fetch);
    const view = await vault.change("set-secret", "x-signup.github", { passkeys: d, development: false, value: "the-client-secret" });
    // The node took it: the box opened, with the challenge the node gave, to
    // this passkey's unlock secret. (The faults: a change sent with no touch;
    // a box sealed to a key of the page's choosing; a nonce not the node's.)
    assert.deepEqual(view.secrets, ["x-signup.github"]);
    assert.equal(n.secrets.get("x-signup.github"), "the-client-secret");
    // One touch: the passkey was asked once, for the session's credential and no other, with its secret asked for
    assert.equal(d.asked.length, 1);
    assert.deepEqual(d.asked[0].allowCredentials.map((c) => Buffer.from(c.id).toString("hex")), [CREDENTIAL.toString("hex")]);
    assert.equal(d.asked[0].userVerification, "required");
    assert.deepEqual(new Uint8Array(d.asked[0].extensions.prf.eval.first), new Uint8Array(PRF_INPUT));
    // What was sent: the label, the value, the touch, and nothing else
    const sent = n.requests.find((r) => r.address === "/vault/set-secret");
    assert.deepEqual(Object.keys(sent.body).sort(), ["label", "touch", "value"]);
    assert.deepEqual(Object.keys(sent.body.touch).sort(), ["box", "nonce"]);
    // A challenge is good once: the same touch sent again is refused
    const again = await n.fetch("/vault/remove-secret", { method: "POST", body: JSON.stringify({ label: "x-signup.github", touch: sent.body.touch }) });
    assert.equal(again.status, 403);
    assert.ok(n.secrets.has("x-signup.github"));
});

test("each change is a touch of its own, and a removal names no value", async () => {
    const n = node();
    const d = device();
    const vault = vaultAdmin(n.fetch);
    await vault.change("set-secret", "x-signup.github", { passkeys: d, development: false, value: "v" });
    const view = await vault.change("remove-secret", "x-signup.github", { passkeys: d, development: false });
    assert.deepEqual(view.secrets, []);
    // (The fault: one touch kept and used for the next change.)
    assert.equal(d.asked.length, 2);
    assert.equal(n.requests.filter((r) => r.address === "/vault/challenge").length, 2);
    assert.deepEqual(Object.keys(n.requests.at(-1).body).sort(), ["label", "touch"]);
});

test("a passkey that gives no secret changes nothing, and the secret's value is in no error", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    await assert.rejects(
        vault.change("set-secret", "x-signup.github", { passkeys: device({ prf: false }), development: false, value: "do-not-say-this" }),
        (e) => !String(e.message).includes("do-not-say-this") && /cannot unlock/.test(e.message),
    );
    // (The fault: the change sent anyway, without a box.)
    assert.equal(n.requests.filter((r) => r.address === "/vault/set-secret").length, 0);
    // The node's refusal is said in its own words, and the value is not in it
    const wrong = { ...device(), get: async () => ({ rawId: CREDENTIAL.buffer, response: {}, getClientExtensionResults: () => ({ prf: { results: { first: crypto.randomBytes(32).buffer } } }) }) };
    await assert.rejects(
        vault.change("set-secret", "x-signup.github", { passkeys: wrong, development: false, value: "do-not-say-this" }),
        (e) => e.message === "this passkey cannot unlock the node's vault",
    );
    assert.equal(n.secrets.size, 0);
});

test("a name that is not one is refused before the passkey is asked", async () => {
    const n = node();
    const d = device();
    const vault = vaultAdmin(n.fetch);
    for (const label of ["github", "X-Signup.github", "x-signup.", ".github", "x-signup.git hub", `x-signup.${"a".repeat(64)}`])
        await assert.rejects(vault.change("set-secret", label, { passkeys: d, development: false, value: "v" }), /name in the vault/, label);
    await assert.rejects(vault.change("set-secret", "x-signup.github", { passkeys: d, development: false, value: "" }), /empty/);
    assert.equal(d.asked.length, 0);
    assert.equal(n.requests.length, 0);
    assert.ok(validLabel("x-signup.github") && validLabel("x-files.relay") && validLabel("node.pkcs11.token-1"));
});

test("on a test node the vault asks for no touch and none is made", async () => {
    const n = node({ development: true });
    const d = device();
    const vault = vaultAdmin(n.fetch);
    const view = await vault.change("set-secret", "x-signup.github", { passkeys: d, development: true, value: "v" });
    assert.deepEqual(view.secrets, ["x-signup.github"]);
    assert.equal(d.asked.length, 0);
    assert.deepEqual(Object.keys(n.requests.at(-1).body).sort(), ["label", "value"]);
});

test("the vault's view: names of secrets and public keys, and never more", () => {
    const view = parseVaultContents({ state: "unlocked", development: false, keys: [{ label: "x-signup.inviter", curve: "p256", epoch: 2, prepared: true, imported: false, public: "3059aa" }, { label: 7 }], secrets: ["x-signup.github", 5] });
    assert.deepEqual(view, { state: "unlocked", development: false, keys: [{ label: "x-signup.inviter", curve: "p256", epoch: 2, prepared: true, imported: false, publicKey: "3059aa" }], secrets: ["x-signup.github"] });
    assert.equal(parseVaultContents({ keys: [] }), undefined);
    // A locked vault lists nothing
    assert.deepEqual(parseVaultContents({ state: "locked" }), { state: "locked", development: false, keys: [], secrets: [] });
    const options = touchOptions({ publicKey: "", nonce: "AAEC", rpId: "x-admin.h", credentialId: "BAUG" });
    assert.equal(options.rpId, "x-admin.h");
    assert.deepEqual([...options.allowCredentials[0].id], [4, 5, 6]);
});
