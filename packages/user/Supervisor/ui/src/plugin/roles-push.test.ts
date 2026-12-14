import { describe, expect, it } from "vitest";

import { accountNumber, actionsOf, signedOf } from "../host/transaction";
import { carried, packUnsigned, whyNotAccepted } from "./roles-push";

const HEAD = { refBlockIndex: 7, refBlockSuffix: 99, time: "2026-12-14T00:00:00.000Z" };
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
    it("bound 3, on the bytes: no claim and no proof is carried", () => {
        expect(carried(packUnsigned(ACTION, HEAD))).toBe(0);
    });
    it("bound 3 sees a claim, and sees a proof, in the bytes", () => {
        expect(carried(packUnsigned(ACTION, HEAD, [{ service: accountNumber("verify-sig")!, data: Uint8Array.of(9) }]))).toBe(1);
        expect(carried(packUnsigned(ACTION, HEAD, [], [Uint8Array.of(9)]))).toBe(1);
    });
    it("a head that cannot be read packs nothing", () => {
        expect(() => packUnsigned(ACTION, { ...HEAD, time: "soon" })).toThrow(/head/);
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
