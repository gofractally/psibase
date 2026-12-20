import { describe, expect, it } from "vitest";

import { MAX_HEADLINE, RATE_MOST, RATE_WINDOW_MS, REFUSED, headline, plainLine, sitePath, whyNotPushed, withinRate } from "./roles-host";

const ok = { caller: "auth-multi", pageCall: true, actions: [{ sender: "larimerllc", service: "auth-multi", method: "sendPreApproved" }], authServiceOfSender: "auth-multi", claims: 0, withinRate: true };
const code = (now: Parameters<typeof whyNotPushed>[0]) => whyNotPushed(now)?.code;

describe("push-pre-approved: one action of the caller's own service, sent by an account under that service, with no claim", () => {
    it("the account's own auth plugin, sending its own action for the account: may be sent", () => {
        expect(whyNotPushed(ok)).toBeUndefined();
    });
    it("(1) more than one action, or none: refused by name", () => {
        expect(whyNotPushed({ ...ok, actions: [...ok.actions, ...ok.actions] })).toMatchObject({ code: REFUSED.oneAction.code, message: expect.stringContaining("one-action") });
        expect(code({ ...ok, actions: [] })).toBe(REFUSED.oneAction.code);
    });
    it("(1) an action of any other service: refused by name, whoever sends it", () => {
        expect(whyNotPushed({ ...ok, actions: [{ sender: "larimerllc", service: "tokens", method: "credit" }] })).toMatchObject({ code: REFUSED.service.code, message: expect.stringContaining("service") });
        // (Even where the sender's auth service is the other service's.)
        expect(code({ ...ok, actions: [{ sender: "larimerllc", service: "tokens", method: "credit" }], authServiceOfSender: "tokens" })).toBe(REFUSED.service.code);
    });
    it("(2) a sender whose auth service is not the caller's service: refused by name", () => {
        expect(whyNotPushed({ ...ok, authServiceOfSender: "auth-sig" })).toMatchObject({ code: REFUSED.sender.code, message: expect.stringContaining("auth-sig, not auth-multi") });
    });
    it("(2) a sender the chain does not name, or whose name is no name: refused", () => {
        expect(code({ ...ok, authServiceOfSender: undefined })).toBe(REFUSED.sender.code);
        expect(code({ ...ok, actions: [{ ...ok.actions[0], sender: "Not A Name" }] })).toBe(REFUSED.sender.code);
    });
    it("(3) any claim or proof with it: refused by name", () => {
        expect(whyNotPushed({ ...ok, claims: 1 })).toMatchObject({ code: REFUSED.claims.code });
    });
    it("(4) outside a call a page began: refused by name, before anything else is looked at", () => {
        expect(code({ ...ok, pageCall: false })).toBe(REFUSED.outsideCall.code);
        expect(code({ ...ok, caller: undefined })).toBe(REFUSED.outsideCall.code);
        expect(code({ ...ok, pageCall: false, actions: [] })).toBe(REFUSED.outsideCall.code);
    });
    it("(6) more than the page's bound: refused by name", () => {
        expect(whyNotPushed({ ...ok, withinRate: false })).toMatchObject({ code: REFUSED.rate.code });
    });
});

describe("the per-page bound", () => {
    it("so many in a minute, each page by itself, and the minute passes", () => {
        const pushes = new Map<string, number[]>();
        for (let i = 0; i < RATE_MOST; i++) expect(withinRate(pushes, "auth-multi", 1000 + i)).toBe(true);
        expect(withinRate(pushes, "auth-multi", 2000)).toBe(false);
        // A refused one is not counted, and another page has its own.
        expect(pushes.get("auth-multi")).toHaveLength(RATE_MOST);
        expect(withinRate(pushes, "union-vote", 2000)).toBe(true);
        expect(withinRate(pushes, "auth-multi", 1000 + RATE_WINDOW_MS)).toBe(true);
    });
});

describe("what the host passes on of a plugin's words", () => {
    it("a headline is one bounded line of plain text; anything else is none", () => {
        expect(headline("  Propose for\nLarimer LLC  ")).toBe("Propose for Larimer LLC");
        expect(headline("x".repeat(200))).toHaveLength(MAX_HEADLINE);
        expect(headline(7)).toBe("");
    });
    it("a service that cannot be asked gets the host's plain line", () => {
        expect(plainLine({ service: "tokens", method: "credit" })).toEqual({ headline: "tokens: credit", detail: undefined });
    });
    it("a link is a path of the service's own site, or none", () => {
        expect(sitePath("/?proposal=7")).toBe("/?proposal=7");
        expect(sitePath("//evil.example/")).toBeUndefined();
        expect(sitePath("https://evil.example/")).toBeUndefined();
        expect(sitePath("/" + "a".repeat(300))).toBeUndefined();
    });
});

// NAMES, BY THE TREE'S SHARED RULE (gofractally/psibase#2845): the sender is an account, and its name may begin with
// a digit. One name that reads back from its number, one that is hashed, one of the longest.
describe("push-pre-approved: the sender is an account, by the tree's shared rule (#2845)", () => {
    const sent = (sender: string) => whyNotPushed({ ...ok, actions: [{ ...ok.actions[0], sender }] });
    it('(2) an account whose name begins with a digit could not have its own auth plugin push for it ("the sender or the method is not a name"): it may be sent, as a letter-leading account\'s', () => {
        for (const sender of ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) expect(sent(sender), sender).toBeUndefined();
    });
    it("(2) what is no account's name was taken for a sender: a hyphen at its end, two together; more than 24 characters or none is refused by name", () => {
        for (const sender of ["larimer-", "larimer--llc", "a".repeat(25), ""]) expect(sent(sender), sender).toMatchObject({ code: REFUSED.sender.code, message: "sender: the sender or the method is not a name" });
    });
});
