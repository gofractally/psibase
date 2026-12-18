import { describe, expect, it } from "vitest";

import { headline, sitePath } from "../plugin/roles-host";
import { actionsOf, answerOf, saidOf, whyNotCounted, whyNotSent, whyNotTheDocks, whyNotWrapped, workingOf } from "./roles-wire";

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

describe("who may ask about a send in a role (roles-wrap, roles-send, roles-render, roles-working)", () => {
    const docks = { app: "home", channel: { app: "home" }, user: "alice" };
    it("the dock's own page, on its own channel, for the account it is signed in as: yes", () => {
        expect(whyNotTheDocks("home", docks, "alice")).toBeUndefined();
    });
    it("REFUSED, and in these words: a page of any other app; the dock's channel as an app's view; the terminal's", () => {
        const only = "only the dock unwinds a send";
        expect(whyNotTheDocks("home", { ...docks, app: "tokens", channel: { app: "tokens" } }, "alice")).toBe(only);
        // (An app's page that names the dock as its channel's app.)
        expect(whyNotTheDocks("home", { ...docks, app: "tokens" }, "alice")).toBe(only);
        // (The dock's own page, on a channel it opened as the view of an app: that channel is the app's.)
        expect(whyNotTheDocks("home", { ...docks, channel: { app: "tokens", shell: "home" } }, "alice")).toBe(only);
        expect(whyNotTheDocks("home", { ...docks, channel: { app: "home", shell: "home" } }, "alice")).toBe(only);
        expect(whyNotTheDocks("home", { ...docks, channel: { app: "home", terminal: true } }, "alice")).toBe(only);
    });
    it("REFUSED: for another account than the page is signed in as, for nobody, or said by a page nobody is signed in on", () => {
        const not = "this page is not signed in as that account";
        expect(whyNotTheDocks("home", docks, "bob")).toBe(not);
        expect(whyNotTheDocks("home", docks, undefined)).toBe(not);
        expect(whyNotTheDocks("home", { ...docks, user: undefined }, "alice")).toBe(not);
        expect(whyNotTheDocks("home", { ...docks, user: undefined }, undefined)).toBe(not);
    });
    it("what an action says and whether it waits are asked of ONE action; a wrap and a send take several", () => {
        for (const ask of ["roles-render", "roles-working"] as const) {
            expect(whyNotCounted(ask, 1)).toBeUndefined();
            expect(whyNotCounted(ask, 2)).toBe("one action is described at a time");
            expect(whyNotCounted(ask, 0)).toBe("one action is described at a time");
        }
        expect(whyNotCounted("roles-wrap", 3)).toBeUndefined();
        expect(whyNotCounted("roles-send", 3)).toBeUndefined();
    });
});

describe("what an auth plugin's working-on said, as the dock is told it", () => {
    it("one of the hook's four states, with the service asked, its line cut to a headline and its link a path of its own site", () => {
        expect(workingOf("auth-delg", { state: "none", headline: "", link: undefined }, headline, sitePath)).toEqual({ service: "auth-delg", state: "none", headline: "", link: null });
        expect(workingOf("auth-multi", { state: "deciding", headline: "  1 of 2\napproved ", link: "/#/acme/waiting/4" }, headline, sitePath)).toEqual({ service: "auth-multi", state: "deciding", headline: "1 of 2 approved", link: "/#/acme/waiting/4" });
        expect(workingOf("auth-multi", { state: "sent", headline: "x".repeat(200), link: "https://elsewhere.example/" }, headline, sitePath)).toMatchObject({ state: "sent", link: null });
        expect(workingOf("auth-multi", { state: "sent", headline: "x".repeat(200) }, headline, sitePath)?.headline).toHaveLength(60);
        expect(workingOf("auth-multi", { state: "declined" }, headline, sitePath)?.state).toBe("declined");
    });
    it("anything else is no answer: never read as “none”", () => {
        for (const said of [null, undefined, {}, { state: "maybe" }, { state: 0 }, "none"]) expect(workingOf("auth-multi", said, headline, sitePath)).toBeUndefined();
    });
});
