// The page's half of the node's vault (src/lib/vault-box.ts): the unlock
// secret from the passkey's PRF output, and that secret in a box to the
// node's challenge. The ground truth is the vault's core,
// rust/node/psinode-vault/src (lib.rs `seal_box_with`, tests.rs
// `the_derivations_are_these`); the constants below are copied from there.
//
// The core's one box vector (VECTOR_BOX) seals 33 bytes with a 7-byte
// context, which the page's function rightly refuses (a secret and a
// challenge nonce are 32 bytes each). So the chain is: the box written
// here with node's own crypto reproduces VECTOR_BOX byte for byte, and the
// page's function reproduces what that same code makes for a 32-byte
// secret and nonce, with the vector's sender key, nonce and recipient.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import * as vaultBox from "../src/lib/vault-box.ts";

const { PRF_INPUT, sealToChallenge, unlockSecret } = vaultBox;

// ---- from rust/node/psinode-vault/src ----
const PRF_SALT = "psibase node vault v1";
const UNLOCK_INFO = "psibase node vault unlock v1";
const ADMIN_INFO = "psibase node vault admin v1";
const UNLOCK_BOX = "psibase node vault unlock box v1";
const MASTER_BOX = "psibase node vault master v1";
const VECTOR_ADMIN_POINT =
    "04b9a44edf8041b2dea7675848a5eade787b6ad153ba26a3a41aa7d478028172eb82f5bef945d4bcf482795448dee9dae721a82ed54a32c7468120224ae21f7b54";
const VECTOR_BOX =
    "0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c3818421a5184c70596ea6b5e9e1dbfb81aed62dd610d2223694d555555555555555555555555ce196a1d217ed31648c18fe168a2c617c9d3395a2a80a3c249ee6e87bafb2be4e6b143444444c37d01479fcda07048836b";

// ---- fixed here: the core has no vector for these (see each test) ----
const PRF = new Uint8Array(32).fill(0x66);
const VECTOR_U =
    "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e";
const SECRET = new Uint8Array(32).fill(0x11); // tests.rs U_ALICE
const NONCE = new Uint8Array(32).fill(0x77);
const VECTOR_PAGE_BOX =
    "0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c3818421a5184c70596ea6b5e9e1dbfb81aed62dd610d2223694d55555555555555555555555598fbcc1e136dc53f9e931051669f69489924c0cbbf19eb5f0e713893108e9b0ebc45c3fc8b0e95dc9e53b0ce08ca4770";

const hex = (bytes) => Buffer.from(bytes).toString("hex");
const unhex = (text) => new Uint8Array(Buffer.from(text, "hex"));
const utf8 = (text) => new TextEncoder().encode(text);
const concat = (...parts) => new Uint8Array(Buffer.concat(parts));

// ---- the core's derivations again, with node's crypto, not WebCrypto ----

/** lib.rs `hkdf`: RFC 5869 written out, the salt as the HMAC key as it is. */
const hkdf32 = (ikm, salt, info) => {
    const prk = crypto.createHmac("sha256", salt).update(ikm).digest();
    return new Uint8Array(
        crypto
            .createHmac("sha256", prk)
            .update(info)
            .update(Uint8Array.of(1))
            .digest(),
    );
};

/** lib.rs `derive_key`: the first counter gives a scalar for these inputs. */
const deriveKey = (ikm, info) =>
    hkdf32(ikm, new Uint8Array(0), concat(utf8(info), Uint8Array.of(0)));

const ecdh = (scalar) => {
    const key = crypto.createECDH("prime256v1");
    key.setPrivateKey(scalar);
    return key;
};

/** lib.rs `box_key`. */
const boxKey = (mine, theirs, context, purpose, sender, recipient) =>
    hkdf32(
        ecdh(mine).computeSecret(theirs),
        context,
        concat(utf8(purpose), sender, recipient),
    );

/** lib.rs `seal_box_with`. */
const sealBoxWith = (sender, nonce, recipient, context, purpose, plaintext) => {
    const from = new Uint8Array(ecdh(sender).getPublicKey());
    const key = boxKey(sender, recipient, context, purpose, from, recipient);
    const cipher = crypto.createCipheriv("aes-256-gcm", key, nonce);
    cipher.setAAD(context);
    const sealed = [cipher.update(plaintext), cipher.final()];
    return concat(from, nonce, ...sealed, cipher.getAuthTag());
};

/** lib.rs `open_box`: what was sealed, or null. */
const openBox = (recipient, context, purpose, boxed) => {
    if (boxed.length < 65 + 12 + 16) return null;
    const sender = boxed.subarray(0, 65);
    const to = new Uint8Array(ecdh(recipient).getPublicKey());
    const key = boxKey(recipient, sender, context, purpose, sender, to);
    const cipher = crypto.createDecipheriv(
        "aes-256-gcm",
        key,
        boxed.subarray(65, 77),
    );
    cipher.setAAD(context);
    cipher.setAuthTag(boxed.subarray(boxed.length - 16));
    try {
        return concat(
            cipher.update(boxed.subarray(77, boxed.length - 16)),
            cipher.final(),
        );
    } catch {
        return null;
    }
};

// The vector's two keys, as tests.rs makes them.
const ADMIN_SCALAR = deriveKey(SECRET, ADMIN_INFO);
const ADMIN_POINT = unhex(VECTOR_ADMIN_POINT);
const SENDER_SCALAR = deriveKey(new Uint8Array(32).fill(0x44), "test sender");
const SENDER_POINT = unhex(VECTOR_BOX).subarray(0, 65);
const SENDER_NONCE = new Uint8Array(12).fill(0x55);

const base64Url = (bytes) => Buffer.from(bytes).toString("base64url");

/** The vector's sender key as WebCrypto holds one: from its scalar and the box's first 65 bytes. */
const senderKeyPair = async () => {
    const jwk = {
        kty: "EC",
        crv: "P-256",
        x: base64Url(SENDER_POINT.subarray(1, 33)),
        y: base64Url(SENDER_POINT.subarray(33, 65)),
    };
    const curve = { name: "ECDH", namedCurve: "P-256" };
    return {
        privateKey: await crypto.subtle.importKey(
            "jwk",
            { ...jwk, d: base64Url(SENDER_SCALAR) },
            curve,
            false,
            ["deriveBits"],
        ),
        publicKey: await crypto.subtle.importKey("jwk", jwk, curve, true, []),
    };
};

const refuses = (promise) => assert.rejects(promise, Error);

test("the box written here is the core's: VECTOR_BOX byte for byte", () => {
    assert.equal(hex(ecdh(ADMIN_SCALAR).getPublicKey()), VECTOR_ADMIN_POINT);
    const boxed = sealBoxWith(
        SENDER_SCALAR,
        SENDER_NONCE,
        ADMIN_POINT,
        utf8("context"),
        UNLOCK_BOX,
        utf8("thirty-two bytes of unlock secret"),
    );
    assert.equal(hex(boxed), VECTOR_BOX);
    assert.deepEqual(
        openBox(ADMIN_SCALAR, utf8("context"), UNLOCK_BOX, boxed),
        utf8("thirty-two bytes of unlock secret"),
    );
    assert.equal(
        openBox(ADMIN_SCALAR, utf8("another"), UNLOCK_BOX, boxed),
        null,
    );
    assert.equal(
        openBox(ADMIN_SCALAR, utf8("context"), MASTER_BOX, boxed),
        null,
    );
});

test("the PRF input is the core's PRF_SALT, as bytes", () => {
    assert.ok(PRF_INPUT instanceof Uint8Array);
    assert.deepEqual(PRF_INPUT, utf8(PRF_SALT));
    assert.equal(PRF_INPUT.length, 21);
});

test("the unlock secret is HKDF-SHA256 of the PRF output, salt empty, the core's UNLOCK_INFO", async () => {
    // The core does not compute U ("Not computed here") and has no vector
    // for it: this one is fixed here, from RFC 5869 written out above.
    assert.equal(
        hex(hkdf32(PRF, new Uint8Array(0), utf8(UNLOCK_INFO))),
        VECTOR_U,
    );
    const secret = await unlockSecret(PRF);
    assert.ok(secret instanceof Uint8Array);
    assert.equal(secret.length, 32);
    assert.equal(hex(secret), VECTOR_U);
    assert.notEqual(hex(await unlockSecret(new Uint8Array(32))), VECTOR_U);
});

test("with the vector's sender key and nonce, the box is the core's byte for byte", async () => {
    const expected = sealBoxWith(
        SENDER_SCALAR,
        SENDER_NONCE,
        ADMIN_POINT,
        NONCE,
        UNLOCK_BOX,
        SECRET,
    );
    const boxed = await sealToChallenge(
        SECRET,
        { publicKey: ADMIN_POINT, nonce: NONCE },
        { ephemeral: await senderKeyPair(), iv: SENDER_NONCE },
    );
    assert.ok(boxed instanceof Uint8Array);
    assert.equal(boxed.length, 65 + 12 + 32 + 16);
    assert.equal(hex(boxed), hex(expected));
    // The sender's point and the nonce are VECTOR_BOX's own first 77 bytes
    assert.equal(hex(boxed.subarray(0, 77)), VECTOR_BOX.slice(0, 154));
    assert.equal(hex(boxed), VECTOR_PAGE_BOX);
    assert.deepEqual(openBox(ADMIN_SCALAR, NONCE, UNLOCK_BOX, boxed), SECRET);
});

test("a fresh box opens to the secret with the node's key, and no two are alike", async () => {
    const secret = await unlockSecret(PRF);
    const nonce = crypto.getRandomValues(new Uint8Array(32));
    const challenge = { publicKey: ADMIN_POINT, nonce };
    const first = await sealToChallenge(secret, challenge);
    const second = await sealToChallenge(secret, challenge);
    for (const boxed of [first, second]) {
        assert.equal(boxed.length, 125);
        assert.equal(boxed[0], 4);
        assert.deepEqual(
            openBox(ADMIN_SCALAR, nonce, UNLOCK_BOX, boxed),
            secret,
        );
        // Another challenge's nonce, another purpose, another key: nothing
        assert.equal(openBox(ADMIN_SCALAR, NONCE, UNLOCK_BOX, boxed), null);
        assert.equal(openBox(ADMIN_SCALAR, nonce, MASTER_BOX, boxed), null);
        assert.equal(openBox(SENDER_SCALAR, nonce, UNLOCK_BOX, boxed), null);
    }
    assert.notEqual(hex(first.subarray(0, 65)), hex(second.subarray(0, 65)));
    assert.notEqual(hex(first.subarray(65, 77)), hex(second.subarray(65, 77)));
    assert.notEqual(hex(first.subarray(77)), hex(second.subarray(77)));
    // The arguments are left as they were
    assert.equal(hex(secret), VECTOR_U);
});

test("a box to a key made here opens there", async () => {
    const node = crypto.createECDH("prime256v1");
    const publicKey = new Uint8Array(node.generateKeys());
    const boxed = await sealToChallenge(SECRET, { publicKey, nonce: NONCE });
    assert.deepEqual(
        openBox(node.getPrivateKey(), NONCE, UNLOCK_BOX, boxed),
        SECRET,
    );
});

test("wrong lengths are refused", async () => {
    const challenge = { publicKey: ADMIN_POINT, nonce: NONCE };
    await refuses(unlockSecret(new Uint8Array(31)));
    await refuses(unlockSecret(new Uint8Array(33)));
    await refuses(unlockSecret(new Uint8Array(0)));
    await refuses(sealToChallenge(new Uint8Array(31), challenge));
    await refuses(sealToChallenge(new Uint8Array(33), challenge));
    await refuses(
        sealToChallenge(SECRET, { ...challenge, nonce: new Uint8Array(31) }),
    );
    await refuses(
        sealToChallenge(SECRET, { ...challenge, nonce: new Uint8Array(33) }),
    );
    await refuses(
        sealToChallenge(SECRET, {
            ...challenge,
            publicKey: ADMIN_POINT.subarray(0, 64),
        }),
    );
    for (const first of [0x02, 0x03, 0x00]) {
        const publicKey = ADMIN_POINT.slice();
        publicKey[0] = first;
        await refuses(sealToChallenge(SECRET, { ...challenge, publicKey }));
    }
    // The compressed form of the same point is no challenge either
    const compressed = ADMIN_POINT.slice(0, 33);
    compressed[0] = 0x02 + (ADMIN_POINT[64] & 1);
    await refuses(
        sealToChallenge(SECRET, { ...challenge, publicKey: compressed }),
    );
    // 65 bytes from 0x04 that are no point of the curve: WebCrypto's refusal
    const off = ADMIN_POINT.slice();
    off[64] ^= 1;
    await refuses(sealToChallenge(SECRET, { ...challenge, publicKey: off }));
    // An injected nonce of the wrong length
    await refuses(
        sealToChallenge(SECRET, challenge, {
            ephemeral: await senderKeyPair(),
            iv: new Uint8Array(11),
        }),
    );
});

test("a refusal does not say the secret", async () => {
    const said = async (promise) => {
        try {
            await promise;
        } catch (error) {
            return `${error.name} ${error.message} ${error.stack} ${String(error.cause ?? "")}`;
        }
        assert.fail("not refused");
    };
    const prf = Uint8Array.from({ length: 31 }, (_, i) => 0xa0 + i);
    const secret = Uint8Array.from({ length: 32 }, (_, i) => 0xc0 + i);
    const texts = [
        await said(unlockSecret(prf)),
        await said(
            sealToChallenge(secret.subarray(0, 31), {
                publicKey: ADMIN_POINT,
                nonce: NONCE,
            }),
        ),
        await said(
            sealToChallenge(secret, {
                publicKey: ADMIN_POINT,
                nonce: NONCE.subarray(1),
            }),
        ),
        await said(
            sealToChallenge(secret, {
                publicKey: ADMIN_POINT.subarray(1),
                nonce: NONCE,
            }),
        ),
    ];
    for (const text of texts) {
        for (const bytes of [prf, secret]) {
            for (const form of [
                hex(bytes.subarray(0, 4)),
                Buffer.from(bytes.subarray(0, 6)).toString("base64"),
                Array.from(bytes.subarray(0, 3)).join(","),
            ]) {
                assert.ok(!text.includes(form), text);
            }
        }
    }
});

test("the module is three names, and its source neither logs nor encodes", () => {
    assert.deepEqual(Object.keys(vaultBox).sort(), [
        "PRF_INPUT",
        "sealToChallenge",
        "unlockSecret",
    ]);
    const source = readFileSync(
        new URL("../src/lib/vault-box.ts", import.meta.url),
        "utf8",
    );
    for (const banned of [
        /console\s*\./,
        /\bbtoa\b|\batob\b/,
        /base64/i,
        /\bhex\b/i,
        /toString\s*\(\s*(16|["'`])/,
        /\bBuffer\b/,
        /JSON\.stringify/,
        /\bfetch\b|\bdocument\b|\bwindow\b|localStorage|sessionStorage|indexedDB/,
        /\$\{/, // no value is put into a text, an Error's least of all
    ]) {
        assert.doesNotMatch(source, banned);
    }
});
