// THE KEYS A PASSKEY MAKES DO NOT FOLLOW WHICH CODE CHECKS A KEY (gofractally/psibase#3275).
//
// Two things were one constant once. THE LABEL of a key's type in the derivation (account-keys.ts `TYPE_LABEL`) is
// the NUMBER of the account that checked keys of the type when the derivation was fixed: it is that for good, or
// every key of every account would change. WHAT A CLAIM CARRIES is the hash of the code that account holds NOW, which
// the host answers and which is another whenever the code is replaced (signing.ts `claimChecker`). Held here to the
// derivation's own vectors (packages/user/Vault/vectors/derivation-v3.json: read, not copied).
import { secp256k1 } from "@noble/curves/secp256k1";
import { hexToBytes } from "@noble/hashes/utils";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";

import { TYPE_LABEL, accountNumber, activeSecret, publicKeyHex, rootFrom } from "./account-keys";
import { FILE_HEAD, askOf, checkersOf, hashOfCode, readSigned, signedHashOf, toHex } from "./new-form.testkit";
import { signedLogin } from "./signup";

const VECTORS = JSON.parse(readFileSync(new URL("../../../vectors/derivation-v3.json", import.meta.url), "utf8")) as {
    verifiers: Record<string, { number: string }>;
    cases: { name: string; chainId: string; secret: string; account: string; accountNumber: string; ownerSeq: string; activeSeq: string; active: Record<string, { publicKey: string }> }[];
};
if (!VECTORS.cases.length) throw new Error("packages/user/Vault/vectors/derivation-v3.json has no case");
/** The heading of a compressed secp256k1 point in a public key as the chain stores it (hex DER). */
const SPKI_K1 = "3036301006072a8648ce3d020106052b8104000a032200";

describe("a key type's label in the derivation, and the checker a claim names", () => {
    afterEach(() => vi.unstubAllGlobals());

    for (const v of VECTORS.cases)
        it(`${v.name}: the account's signing key is the vectors' WHATEVER THE HOST ANSWERS for the code that checks it; only the claim's 32 bytes of that code's hash follow the host`, async () => {
            // (The one thing a sign-in asks the network besides the head and the list: its name.)
            vi.stubGlobal("fetch", async () => ({ ok: true, json: async () => "net.example" }));
            const chain = hexToBytes(v.chainId);
            const answers = ["as it was when the account was made", "after the code was replaced", "after it was replaced once more"].map((code) => [{ account: accountNumber("verify-k1"), codeHash: hashOfCode(code) }]);
            const made: unknown[] = [];
            for (const checkers of answers) {
                // (As the page does it: the key is made, and the account's sign-in is signed with it under the host's answer of that moment. A sign-in is signed for no block.)
                const secret = activeSecret(chain, rootFrom(chain, hexToBytes(v.secret)), BigInt(v.accountNumber), BigInt(v.ownerSeq), BigInt(v.activeSeq));
                const { claims, transaction, proofs } = readSigned(await signedLogin(v.account, "notes", publicKeyHex(secret), secret, askOf(FILE_HEAD, []), checkersOf(checkers, [])));
                made.push([toHex(claims[0].verifier), toHex(claims[0].rawData), secp256k1.verify(proofs[0], signedHashOf(transaction, null), hexToBytes(v.active["verify-k1"].publicKey))]);
            }
            expect(made).toEqual(answers.map(([{ codeHash }]) => [toHex(codeHash), SPKI_K1 + v.active["verify-k1"].publicKey, true]));
        });

    it("the labels are the checker ACCOUNTS' numbers as the vectors have them: a number that never follows the code an account holds", () => {
        expect([TYPE_LABEL.k1, TYPE_LABEL.r1, TYPE_LABEL.p384].map(String)).toEqual(["verify-k1", "verify-r1", "verify-384"].map((name) => VECTORS.verifiers[name].number));
    });
});
