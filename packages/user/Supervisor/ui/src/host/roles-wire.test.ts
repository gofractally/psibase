import { describe, expect, it } from "vitest";

import { accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { headline, sitePath } from "../plugin/roles-host";
import { actingOf } from "./acting";
import { type Leaving, actionsOf as wireActionsOf, answerOf, isAccount, outOfFuel, refusedForFuel, saidOf, sendFailure, whyNotCounted, whyNotLeaving, whyNotSent, whyNotTheDocks, whyNotWrapped, workingOf } from "./roles-wire";
import { accountNumber as packedAccountNumber, actionsOf, methodNumber, packSignedTransaction, packTransaction, transactionOfSigned } from "./transaction";

const propose = { sender: "alice", service: "auth-multi", method: "propose", data: "0a0b" };

describe("the whole is handed to the account's own auth plugin only", () => {
    it("every action is the account's to send", () => {
        expect(whyNotWrapped("larimerllc", [{ ...propose, sender: "larimerllc", service: "tokens", method: "credit" }])).toBeUndefined();
        expect(whyNotWrapped("larimerllc", [{ ...propose, sender: "tradeunion" }])).toBe("not every action is larimerllc's to send");
    });
});

// alice entered shop-2026 (an account she owns: auth-delg) and, from it, the union (auth-multi, whose member is the shop).
const one = actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["approve"]);
const two = actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["approve", "approve"]);
const save = { sender: "shop-2026", service: "profiles", method: "setProfile", data: "01" };

describe("what is sent as the person: the answer of the layer above, a proposal", () => {
    it("the auth service's own action, sent by the person: yes, with or without a stack", () => {
        expect(whyNotSent("alice", undefined, "acme", "auth-multi", [propose])).toBeUndefined();
        expect(whyNotSent("alice", one, "acme", "auth-multi", [propose])).toBeUndefined();
    });
    it("an action of any other service: no (an ordinary app's action is not sent through this door as the person)", () => {
        expect(whyNotSent("alice", undefined, "acme", "auth-multi", [propose, { ...propose, service: "tokens", method: "credit" }])).toBe("an action of tokens is not what auth-multi answered");
        // (THE KEYS CASE, sent the old way: the app's own actions with the person as their sender, naming the owned account.)
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [{ ...save, sender: "alice" }])).toBe("an action of profiles is not what auth-delg answered");
    });
    it("another account's auth service: no", () => {
        expect(whyNotSent("alice", undefined, "union", "union-vote", [propose])).toBe("an action of auth-multi is not what union-vote answered");
    });
    it("the chain does not name the account's auth service, or there is nothing to send: no", () => {
        expect(whyNotSent("alice", undefined, "acme", undefined, [propose])).toMatch(/could not be read/);
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [])).toBe("nothing to send");
    });
});

describe("what is sent as an account the person entered: the direct send", () => {
    it("the account in use sends what its app asked for, as it is: yes", () => {
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [save, { ...save, service: "tokens", method: "credit" }])).toBeUndefined();
        expect(whyNotSent("alice", two, "union", "auth-multi", [{ ...save, sender: "union" }])).toBeUndefined();
    });
    it("NO STACK IS CONFIRMED (no role entered, or one of somebody else): nothing is signed as another account", () => {
        expect(whyNotSent("alice", undefined, "shop-2026", "auth-delg", [save])).toBe("no account is entered: nothing is signed as shop-2026");
        expect(whyNotSent("bob", one, "shop-2026", "auth-delg", [save])).toBe("no account is entered: nothing is signed as shop-2026");
    });
    it("an account that is not on the stack the person entered: no", () => {
        expect(whyNotSent("alice", one, "treasury", "auth-delg", [{ ...save, sender: "treasury" }])).toBe("treasury is not an account you entered");
    });
    it("NO MIXING: the account's actions with the person's own, or with another account's, in one send", () => {
        const mixed = "the actions of one send are not all sent by one account";
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [save, { ...save, sender: "alice" }])).toBe(mixed);
        expect(whyNotSent("alice", two, "union", "auth-multi", [{ ...save, sender: "union" }, save])).toBe(mixed);
        // (The person first: the person's own rule would have passed an action of the layer's service.)
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [{ ...propose, service: "auth-delg" }, { ...save, service: "auth-delg" }])).toBe(mixed);
    });
    it("AN ACCOUNT BELOW THE TOP OF THE STACK does not send an app's action: it is not the account in use", () => {
        expect(whyNotSent("alice", two, "shop-2026", "auth-delg", [save])).toBe("an action of profiles is not sent as shop-2026: it is not the account in use");
    });
    it("a rung below the top sends only the actions of the auth service of the rung above it: that service's page, or its plugin's answer", () => {
        const vote = { sender: "shop-2026", service: "auth-multi", method: "approve", data: "07" };
        // (The union's own page is told the shop, the rung below: what it sends as the shop.)
        expect(whyNotSent("alice", two, "shop-2026", "auth-delg", [vote])).toBeUndefined();
        // (The union's plugin answered a proposal for its parent on the stack, the shop, whose own service answered keys.)
        expect(whyNotSent("alice", two, "union", "auth-multi", [{ ...vote, method: "propose" }])).toBeUndefined();
        expect(whyNotSent("alice", two, "union", "auth-multi", [{ ...vote, service: "tokens" }])).toBe("an action of tokens is not what auth-multi answered");
        // (A layer names only the rung it was entered from as the sender of its answer.)
        const three = actingOf("alice", ["shop-2026", "union", "fund"], ["auth-sig", "auth-delg", "auth-multi", "auth-multi"], ["approve", "approve", "approve"]);
        expect(whyNotSent("alice", three, "fund", "auth-multi", [vote])).toBe("shop-2026 is not the account fund was entered from");
    });
    it("A TOP ENTERED AT VIEW is read as, never signed as: the direct send is refused; at Approve it is sent", () => {
        const viewed = actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["view"]);
        expect(whyNotSent("alice", viewed, "shop-2026", "auth-delg", [save])).toBe("shop-2026 may be viewed, not acted for");
        expect(whyNotSent("alice", actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["propose"]), "shop-2026", "auth-delg", [save])).toBe("shop-2026 may be proposed for, not acted for");
        // (No level kept, a word that is no level, or not one for each rung: nothing is signed as it.)
        for (const levels of [undefined, ["owner"], ["approve", "approve"], []]) expect(whyNotSent("alice", actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], levels), "shop-2026", "auth-delg", [save]), JSON.stringify(levels)).toBe("shop-2026 was not confirmed at a level that acts for it");
        expect(whyNotSent("alice", one, "shop-2026", "auth-delg", [save])).toBeUndefined();
    });
    it("A VIEW-LEVEL RUNG ON THE WAY refuses every send from it and from above it; a view-level rung ABOVE the sender does not", () => {
        const vote = { sender: "shop-2026", service: "auth-multi", method: "approve", data: "07" };
        const auth = ["auth-sig", "auth-delg", "auth-multi", "auth-multi"];
        const stack = ["shop-2026", "union", "fund"];
        // (The middle rung was entered at View: the top, reached through it, is not signed as; nor is the middle itself.)
        const middle = actingOf("alice", stack, auth, ["approve", "view", "approve"]);
        expect(whyNotSent("alice", middle, "fund", "auth-multi", [{ ...save, sender: "fund" }])).toBe("union may be viewed, not acted for");
        expect(whyNotSent("alice", middle, "fund", "auth-multi", [{ ...vote, sender: "union" }])).toBe("union may be viewed, not acted for");
        // (The first rung at View: the layer's action sent by it, the rung below the union, is refused.)
        const first = actingOf("alice", stack, auth, ["view", "approve", "approve"]);
        expect(whyNotSent("alice", first, "union", "auth-multi", [vote])).toBe("shop-2026 may be viewed, not acted for");
        expect(whyNotSent("alice", first, "shop-2026", "auth-delg", [vote])).toBe("shop-2026 may be viewed, not acted for");
        // (Only the rungs from the person up to the sender count: the shop sends the union's action though the fund above is viewed.)
        const above = actingOf("alice", stack, auth, ["approve", "approve", "view"]);
        expect(whyNotSent("alice", above, "union", "auth-multi", [vote])).toBeUndefined();
        expect(whyNotSent("alice", above, "fund", "auth-multi", [{ ...save, sender: "fund" }])).toBe("fund may be viewed, not acted for");
    });
    it("THE PERSON'S OWN SEND (a proposal) asks no level of any rung: as it was", () => {
        const viewed = actingOf("alice", ["acme"], ["auth-sig", "auth-multi"], ["view"]);
        expect(whyNotSent("alice", viewed, "acme", "auth-multi", [propose])).toBeUndefined();
        expect(whyNotSent("alice", viewed, "acme", "auth-multi", [{ ...propose, service: "tokens" }])).toBe("an action of tokens is not what auth-multi answered");
    });
    it("the account's sign-in service is not the one read when it was entered: no", () => {
        const changed = "the sign-in service of shop-2026 is not the one it was entered with";
        expect(whyNotSent("alice", one, "shop-2026", "auth-any", [save])).toBe(changed);
        expect(whyNotSent("alice", two, "union", "union-vote", [{ ...save, service: "union-vote" }])).toBe("the sign-in service of union is not the one it was entered with");
    });
});

describe("the door where a send of the dock's leaves", () => {
    const named: Leaving = { sender: "shop-2026", actions: [{ service: "profiles", method: "setProfile", data: Uint8Array.of(1) }, { service: "tokens", method: "credit", data: Uint8Array.of() }] };
    const number = { account: packedAccountNumber, method: methodNumber };
    const signed = (actions: { sender: string; service: string; method: string; data: Uint8Array }[]) => packSignedTransaction(packTransaction(actions, undefined, [{ service: packedAccountNumber("verify-sig") as bigint, data: Uint8Array.of(9) }]), [Uint8Array.of(7)]);
    const leaves = (actions: { sender: string; service: string; method: string; data: Uint8Array }[]) => {
        const bytes = signed(actions);
        return whyNotLeaving(named, () => actionsOf(transactionOfSigned(bytes)), number);
    };
    const made = named.actions.map((a) => ({ sender: named.sender, ...a }));
    it("exactly the actions the send named, each sent by its one sender: it leaves", () => {
        expect(leaves(made)).toBeUndefined();
    });
    it("AN ACTION SENT BY ANOTHER ACCOUNT (the person's, where the account's was named; the account's, where the person's was): not sent", () => {
        expect(leaves(made.map((a) => ({ ...a, sender: "alice" })))).toMatch(/action 0 is not sent by shop-2026/);
        expect(leaves([made[0], { ...made[1], sender: "alice" }])).toMatch(/action 1 is not sent by shop-2026/);
        const asPerson: Leaving = { ...named, sender: "alice" };
        const bytes = signed(made);
        expect(whyNotLeaving(asPerson, () => actionsOf(transactionOfSigned(bytes)), number)).toMatch(/action 0 is not sent by alice/);
    });
    it("an action added, left out, re-addressed or changed on the way: not sent", () => {
        expect(leaves([...made, { ...made[0], service: "tokens", method: "transfer" }])).toMatch(/3 action\(s\), not 2/);
        expect(leaves([made[0]])).toMatch(/1 action\(s\), not 2/);
        expect(leaves([made[1], made[0]])).toMatch(/action 0 is not profiles::setProfile/);
        expect(leaves([{ ...made[0], method: "setAvatar" }, made[1]])).toMatch(/action 0 is not profiles::setProfile/);
        expect(leaves([{ ...made[0], data: Uint8Array.of(2) }, made[1]])).toMatch(/action 0 has other contents/);
        expect(leaves([made[0], { ...made[1], data: Uint8Array.of(0) }])).toMatch(/action 1 has other contents/);
    });
    it("bytes that are not one signed transaction: not sent", () => {
        expect(whyNotLeaving(named, () => actionsOf(transactionOfSigned(Uint8Array.of(1, 2, 3))), number)).toMatch(/could not be read/);
    });
});

// A SEND AS AN ENTERED ACCOUNT THAT THE NODE REFUSES BECAUSE THAT ACCOUNT HAS NO FUEL (gofractally/psibase#3031): the
// account pays for what is sent as it. The host reads the node's words in ONE place and gives the dock a code.
describe("a send of the dock's that the account billed for it cannot pay", () => {
    /** A failed call as the supervisor gives it on (acting.ts `failedBy`): its words, and whose plugin produced it. */
    const failed = (message: string, producer?: string) => Object.assign(new Error(message), { unanswered: false }, producer ? { producer } : {});
    it("is the resource service's sentence about exactly the account that sends, from the transaction's own plugin", () => {
        expect(refusedForFuel("shop-2026", failed("shop-2026 has insufficient resource balance", "transact"))).toBe(true);
        expect(refusedForFuel("acme", failed("acme has insufficient resource balance", "transact"))).toBe(true);
    });
    it("nothing else is: another account's fuel, the words inside a longer text or cut off, another plugin's words, another refusal", () => {
        for (const [message, producer] of [
            ["alice has insufficient resource balance", "transact"],
            ["shop-20260 has insufficient resource balance", "transact"],
            ["xshop-2026 has insufficient resource balance", "transact"],
            ["shop-2026 has insufficient resource balance.", "transact"],
            ["shop-2026 has insufficient resource balance for this", "transact"],
            ["profiles: shop-2026 has insufficient resource balance", "transact"],
            ["shop-2026 has insufficient resource", "transact"],
            ["SHOP-2026 has insufficient resource balance", "transact"],
            ["Missing required authority", "transact"],
            ["", "transact"],
            // (The same words, said by a plugin that is not the transaction's own: an app's, the account's own service's, nobody's.)
            ["shop-2026 has insufficient resource balance", "profiles"],
            ["shop-2026 has insufficient resource balance", "auth-multi"],
            ["shop-2026 has insufficient resource balance", "transact2"],
            ["shop-2026 has insufficient resource balance", undefined],
        ] as const)
            expect(refusedForFuel("shop-2026", failed(message, producer)), `${producer}: ${message}`).toBe(false);
        // (No sender: nothing is anybody's fuel. What is no failure at all.)
        expect(refusedForFuel("", failed(" has insufficient resource balance", "transact"))).toBe(false);
        for (const not of [undefined, null, "shop-2026 has insufficient resource balance", 7]) expect(refusedForFuel("shop-2026", not)).toBe(false);
    });
    it("the frame answers it with the code and words that can be read; any other failure with its words and NO code, whatever code it carries", () => {
        expect(sendFailure(outOfFuel("shop-2026"))).toEqual({ ok: false, code: "out-of-fuel", message: "roles: shop-2026 is out of fuel" });
        expect(sendFailure(failed("shop-2026 has insufficient resource balance", "transact"))).toEqual({ ok: false, message: "shop-2026 has insufficient resource balance" });
        expect(sendFailure(Object.assign(new Error("roles: nothing was sent"), { code: "refused" }))).toEqual({ ok: false, message: "roles: nothing was sent" });
        expect(sendFailure(Object.assign(new Error("no"), { code: 7 }))).toEqual({ ok: false, message: "no" });
        expect(sendFailure("the frame is gone")).toEqual({ ok: false, message: "the frame is gone" });
        // (Its words are cut as every failure's are.)
        expect(sendFailure(new Error("x".repeat(400))).message).toHaveLength(300);
    });
});

describe("what crosses is read strictly", () => {
    it("actions: names, a method, hex; none, too many, or anything else is not actions", () => {
        expect(wireActionsOf([propose])).toEqual([propose]);
        expect(wireActionsOf([])).toBeUndefined();
        expect(wireActionsOf([{ ...propose, data: "0A" }])).toBeUndefined();
        expect(wireActionsOf([{ ...propose, service: "Not A Name" }])).toBeUndefined();
        expect(wireActionsOf(Array.from({ length: 17 }, () => propose))).toBeUndefined();
        expect(wireActionsOf("x")).toBeUndefined();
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

// NAMES, BY THE TREE'S SHARED RULES (gofractally/psibase#2845). An account's name may begin with a digit (a bought
// name); a service's is held to an app's. One name whose number reads back as the name, one whose number is a hash
// of it (#2608), and one of the longest an account's may be.
const READABLE = "4you";
const HASHED = "2fast4u-9";
const LONGEST = "4bcdefghijklmnopqrstuvwx";
const LONGEST_APP = "abcdefghijklmnopqrstuvwx";
const isHashed = (name: string) => accountNumber(name) >= 1n << 63n;
if (isHashed(READABLE) || !isHashed(HASHED) || LONGEST.length !== 24 || LONGEST_APP.length !== 24) throw new Error("the names these tests use are not of the kinds they say");
const NO_ACCOUNT = ["larimer-", "larimer--llc", "a".repeat(25), ""];
const NO_SERVICE = ["auth-", "auth--multi", "4auth", "a".repeat(25), ""];

describe("names in a send in a role, by the tree's shared rules (#2845)", () => {
    it('a person or a shared account whose name begins with a digit could not send in a role ("not a send the host can read"; its stack was "not a role the host can read"; as a parent it was passed on as absent): it is an account', () => {
        for (const account of [READABLE, HASHED, LONGEST]) expect(isAccount(account), account).toBe(true);
    });
    it("what is no account's name was taken for an account, a parent or a rung: a hyphen at its end, two together; more than 24 characters, none, or what is not text is none", () => {
        for (const not of [...NO_ACCOUNT, 7, null]) expect(isAccount(not), String(not)).toBe(false);
    });
    it("an action whose sender's name begins with a digit was not a send the host could read: it is read as a letter-leading sender's is", () => {
        for (const sender of [READABLE, HASHED, LONGEST]) expect(wireActionsOf([propose, { ...propose, sender }]), sender).toEqual([propose, { ...propose, sender }]);
        for (const sender of NO_ACCOUNT) expect(wireActionsOf([propose, { ...propose, sender }]), sender).toBeUndefined();
    });
    it("the service of an action is held to an app's name: a hyphen at its end or two together was taken for one; a digit first, more than 24 characters or none is not one, as before", () => {
        for (const service of [...NO_SERVICE, null]) expect(wireActionsOf([propose, { ...propose, service }]), String(service)).toBeUndefined();
        expect(wireActionsOf([{ ...propose, service: LONGEST_APP }])).toEqual([{ ...propose, service: LONGEST_APP }]);
    });
    it("a plugin's answer: the service of an action its parent must send, and the verify service of a key, are held to an app's name the same way", () => {
        const one = Uint8Array.from([1]);
        for (const service of [...NO_SERVICE, null]) {
            expect(answerOf({ tag: "parent-actions", val: [{ service, method: "propose", rawData: one }] }).kind, `an action of ${service}`).toBe("refused");
            expect(answerOf({ tag: "keys", val: { keys: [{ verifyService: service, rawData: one }], needed: 1 } }).kind, `a key of ${service}`).toBe("refused");
        }
        expect(answerOf({ tag: "parent-actions", val: [{ service: LONGEST_APP, method: "propose", rawData: one }] })).toEqual({ kind: "parent-actions", actions: [{ sender: "", service: LONGEST_APP, method: "propose", data: "01" }] });
        expect(answerOf({ tag: "keys", val: { keys: [{ verifyService: LONGEST_APP, rawData: one }], needed: 1 } })).toEqual({ kind: "keys", keys: [{ service: LONGEST_APP, data: "01" }], needed: 1 });
    });
});
