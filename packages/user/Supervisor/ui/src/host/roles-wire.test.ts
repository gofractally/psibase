import { describe, expect, it } from "vitest";

import { actionsOf, answerOf, saidOf, whyNotSent, whyNotWrapped } from "./roles-wire";

const propose = { sender: "alice", service: "auth-multi", method: "propose", data: "0a0b" };

describe("the whole is handed to the account's own auth plugin only", () => {
    it("every action is the account's to send", () => {
        expect(whyNotWrapped("larimerllc", [{ ...propose, sender: "larimerllc", service: "tokens", method: "credit" }])).toBeUndefined();
        expect(whyNotWrapped("larimerllc", [{ ...propose, sender: "tradeunion" }])).toBe("not every action is larimerllc's to send");
    });
});

describe("what is sent as the person at the bottom of an unwind", () => {
    it("the auth service's own action, sent by the person: yes", () => {
        expect(whyNotSent("alice", "auth-multi", [propose])).toBeUndefined();
    });
    it("an action of any other service: no (an ordinary app's action is not sent through this door)", () => {
        expect(whyNotSent("alice", "auth-multi", [propose, { ...propose, service: "tokens", method: "credit" }])).toBe("an action of tokens is not what auth-multi answered");
    });
    it("another account's auth service: no", () => {
        expect(whyNotSent("alice", "union-vote", [propose])).toBe("an action of auth-multi is not what union-vote answered");
    });
    it("an action whose sender is not the person: no", () => {
        expect(whyNotSent("alice", "auth-multi", [{ ...propose, sender: "larimerllc" }])).toBe("an action sent by another account is not signed as alice");
    });
    it("the chain does not name the account's auth service: no", () => {
        expect(whyNotSent("alice", undefined, [propose])).toMatch(/could not be read/);
    });
});

describe("what crosses is read strictly", () => {
    it("actions: names, a method, hex; none, too many, or anything else is not actions", () => {
        expect(actionsOf([propose])).toEqual([propose]);
        expect(actionsOf([])).toBeUndefined();
        expect(actionsOf([{ ...propose, data: "0A" }])).toBeUndefined();
        expect(actionsOf([{ ...propose, service: "Not A Name" }])).toBeUndefined();
        expect(actionsOf(Array.from({ length: 17 }, () => propose))).toBeUndefined();
        expect(actionsOf("x")).toBeUndefined();
    });
    it("said: hex bytes or none", () => {
        expect(saidOf("0aff")).toEqual(Uint8Array.from([10, 255]));
        expect(saidOf("zz")).toBeUndefined();
        expect(saidOf(undefined)).toBeUndefined();
    });
    it("a plugin's answer: one of the four, with the sender left to the host; anything else is a refusal in the host's words", () => {
        expect(answerOf({ tag: "parent-actions", val: [{ sender: "mallory", service: "auth-multi", method: "propose", rawData: Uint8Array.from([1]) }] })).toEqual({ kind: "parent-actions", actions: [{ sender: "", service: "auth-multi", method: "propose", data: "01" }] });
        expect(answerOf({ tag: "keys", val: { keys: [{ verifyService: "verify-sig", rawData: Uint8Array.from([2, 3]) }], needed: 1 } })).toEqual({ kind: "keys", keys: [{ service: "verify-sig", data: "0203" }], needed: 1 });
        expect(answerOf({ tag: "refused", val: "View only" })).toEqual({ kind: "refused", reason: "View only" });
        expect(answerOf({ tag: "ask", val: { path: "/ask.html?account=larimerllc" } })).toEqual({ kind: "ask", path: "/ask.html?account=larimerllc" });
        expect(answerOf({ tag: "ask", val: { path: "//evil.example/" } }).kind).toBe("refused");
        expect(answerOf({ tag: "parent-actions", val: [] }).kind).toBe("refused");
        expect(answerOf(undefined).kind).toBe("refused");
    });
});
