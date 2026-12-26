// Which verify service checks which type of key, as common-lib has it. The
// table is written three times, by hand: psibase/verifier.hpp (C++),
// psibase::verifier (Rust) and src/verifier.ts; there is no shared file the
// three read. The P-384 key below is the one the C++ test
// (packages/psibase_tests/test/test_verifier_keys.cpp) and the Rust test
// (rust/psibase/tests/p384.rs) use, byte for byte. Runs on Node's built-in
// TypeScript support.
import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { test } from "node:test";
import {
    allowedVerifiers,
    allowedVerifiersForKeyType,
    checkerAccounts,
    isAllowedVerifier,
    requireVerifierFor,
    verifiedKeyType,
    verifierFor,
    verifierForKeyType,
} from "../src/verifier.ts";

const unhex = (text) => Uint8Array.from(Buffer.from(text, "hex"));

const p384Compressed = unhex(
    "3046301006072a8648ce3d020106052b81040022033200030f48eb0702399b0ba7167fd4e7a5" +
        "cb5e38926bb0d5b0e33cb30b4ea6f5fcd4d58731808fe4a862d8c2e18b0b5c133944",
);
const p384Uncompressed = unhex(
    "3076301006072a8648ce3d020106052b81040022036200040f48eb0702399b0ba7167fd4e7a5" +
        "cb5e38926bb0d5b0e33cb30b4ea6f5fcd4d58731808fe4a862d8c2e18b0b5c1339445974e9a3" +
        "8a2018152bdedf656bed8935754e73c1bb2dcbf89d0146edfe91540f67498a35e115164fd31b" +
        "29d161e9e3a3",
);

// The key with its point compressed: the same algorithm identifier, the tag
// 02 or 03 by the parity of y, and x alone.
function compressed(spki, coordinate) {
    const point = spki.subarray(spki.length - (1 + 2 * coordinate));
    const header = spki.subarray(0, spki.length - point.length);
    const algorithm = header.subarray(2, header.length - 3);
    const tag = 2 + (point[point.length - 1] & 1);
    const bits = [0x03, coordinate + 2, 0x00, tag, ...point.subarray(1, 1 + coordinate)];
    return Uint8Array.from([0x30, algorithm.length + bits.length, ...algorithm, ...bits]);
}
const generated = (namedCurve) =>
    new Uint8Array(
        generateKeyPairSync("ec", { namedCurve }).publicKey.export({ type: "spki", format: "der" }),
    );

const types = [
    { type: "secp256k1", curve: "secp256k1", coordinate: 32, verifiers: ["verify-k1"] },
    { type: "secp256r1", curve: "prime256v1", coordinate: 32, verifiers: ["verify-r1", "verify-br1"] },
    { type: "secp384r1", curve: "secp384r1", coordinate: 48, verifiers: ["verify-384"] },
];
const everyVerifier = types.flatMap((t) => t.verifiers);

for (const { type, curve, coordinate, verifiers } of types) {
    test(`${type}: both forms of the point, its verifiers and no others`, () => {
        assert.deepEqual([...allowedVerifiersForKeyType(type)], verifiers);
        assert.equal(verifierForKeyType(type), verifiers[0]);
        const full = generated(curve);
        for (const key of [full, compressed(full, coordinate)]) {
            assert.equal(verifiedKeyType(key), type);
            assert.equal(verifierFor(key), verifiers[0]);
            assert.equal(requireVerifierFor(key), verifiers[0]);
            assert.deepEqual([...allowedVerifiers(key)], verifiers);
            for (const service of everyVerifier)
                assert.equal(isAllowedVerifier(service, key), verifiers.includes(service));
        }
    });
}

test("every checker account of the table, read as one list: each type's accounts in the table's order, the default first within a type, each once, and no other name", () => {
    assert.deepEqual([...checkerAccounts()], ["verify-k1", "verify-r1", "verify-br1", "verify-384"]);
});

test("P-384: the key the C++ and Rust tests use, 72 and 120 bytes", () => {
    assert.equal(p384Compressed.length, 72);
    assert.equal(p384Uncompressed.length, 120);
    assert.deepEqual(compressed(p384Uncompressed, 48), p384Compressed);
    for (const key of [p384Compressed, p384Uncompressed]) {
        assert.equal(verifiedKeyType(key), "secp384r1");
        assert.equal(verifierFor(key), "verify-384");
        assert.ok(!isAllowedVerifier("verify-r1", key));
    }
});

test("anything else has no verifier", () => {
    // P-384's identifier with a point of a 256-bit curve's size
    const small = Uint8Array.from([
        ...[0x30, 0x56], ...p384Uncompressed.subarray(2, 20), ...[0x03, 0x42, 0x00, 0x04],
        ...new Uint8Array(64).fill(0x11),
    ]);
    // secp521r1's identifier (the last byte of the curve) in P-384's shape
    const otherCurve = Uint8Array.from(p384Uncompressed);
    otherCurve[19] = 0x23;
    // a wrong length byte, unused bits, a byte too many
    const wrongLength = Uint8Array.from(p384Uncompressed);
    wrongLength[1] -= 1;
    const unusedBits = Uint8Array.from(p384Uncompressed);
    unusedBits[22] = 0x01;
    const trailing = Uint8Array.from([...p384Uncompressed, 0x00]);
    for (const key of [small, otherCurve, wrongLength, unusedBits, trailing, new Uint8Array(0)]) {
        assert.equal(verifiedKeyType(key), undefined);
        assert.equal(verifierFor(key), undefined);
        assert.deepEqual([...allowedVerifiers(key)], []);
        assert.throws(() => requireVerifierFor(key), /unsupported public key/);
        for (const service of everyVerifier) assert.ok(!isAllowedVerifier(service, key));
    }
});
