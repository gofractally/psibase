import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { transactionBytes } from "@psibase/common-lib";

import { fromHex } from "../host/host";
import { accountNumber, actionsOf, signedOf, taposOf } from "../host/transaction";
import { carried, packUnsigned, whyNotAccepted } from "./roles-push";

// The chain's head as a node packs it: the vector file's first (doc/consensus/vectors/signed-transaction.json; read, not copied).
const VECTORS = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    signingHead: { packed: string }[];
    claim: { name: string; verifier: string }[];
};
const HEAD = transactionBytes.readSigningHead(fromHex(VECTORS.signingHead[0].packed));
/** The hash of the code that checks a key's claim: the same file's, by the name of its case. */
const KEY_CHECKER = fromHex(VECTORS.claim.find((c) => c.name === "a key's claim")!.verifier);
const ACTION = { sender: "larimerllc", service: "auth-multi", method: "sendApproved", data: Uint8Array.of(1, 2, 3) };

describe("push-pre-approved: the bytes that leave", () => {
    it("one action of the service, from the sender, and nothing else", () => {
        const packed = packUnsigned(ACTION, HEAD);
        const actions = actionsOf(signedOf(packed).transaction);
        expect(actions).toHaveLength(1);
        expect(actions[0].sender).toBe(accountNumber("larimerllc"));
        expect(actions[0].service).toBe(accountNumber("auth-multi"));
        expect([...actions[0].data]).toEqual([1, 2, 3]);
    });
    it("its header is for the head that was read: the head's block, 8 seconds of life from the head's time, not sequenced, and no budget (it carries no claim)", () => {
        expect(taposOf(signedOf(packUnsigned(ACTION, HEAD)).transaction)).toEqual({ expiration: HEAD.headTime + 8n, flags: 0, refBlockIndex: HEAD.refBlockIndex, claimBudget: 0 });
    });
    it("bound 3, on the bytes: no claim and no proof is carried", () => {
        expect(carried(packUnsigned(ACTION, HEAD))).toBe(0);
    });
    it("bound 3 sees a claim, and sees a proof, in the bytes", () => {
        expect(carried(packUnsigned(ACTION, HEAD, [{ verifier: KEY_CHECKER, data: Uint8Array.of(9) }]))).toBe(1);
        expect(carried(packUnsigned(ACTION, HEAD, [], [Uint8Array.of(9)]))).toBe(1);
    });
    it("a sender that is no account's name packs nothing", () => {
        expect(() => packUnsigned({ ...ACTION, sender: "Not A Name" }, HEAD)).toThrow();
    });
    it("bound 5: accepted only when the node says it is in a block; else the node's words", () => {
        expect(whyNotAccepted(200, JSON.stringify({ outcome: "ok", level: "block" }))).toBeUndefined();
        expect(whyNotAccepted(200, JSON.stringify({ outcome: "ok", level: "speculative" }))).toBe("the node answered 200");
        expect(whyNotAccepted(500, JSON.stringify({ outcome: "failed", error: "Authorization for larimerllc -> auth-multi::sendApproved failed" }))).toBe("Authorization for larimerllc -> auth-multi::sendApproved failed");
        expect(whyNotAccepted(502, "bad gateway")).toBe("bad gateway");
    });
});
