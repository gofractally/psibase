import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { headline, sitePath } from "../plugin/roles-host";
import { actionsOf, answerOf, fromHex, isAccount, saidOf, whyNotCounted, whyNotSent, whyNotTheDocks, whyNotWrapped, workingOf } from "./roles-wire";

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
    it("REFUSED, and in these words: a page of any other app; the dock's channel as an app's view", () => {
        const only = "only the dock unwinds a send";
        expect(whyNotTheDocks("home", { ...docks, app: "tokens", channel: { app: "tokens" } }, "alice")).toBe(only);
        // (An app's page that names the dock as its channel's app.)
        expect(whyNotTheDocks("home", { ...docks, app: "tokens" }, "alice")).toBe(only);
        // (The dock's own page, on a channel it opened as the view of an app: that channel is the app's.)
        expect(whyNotTheDocks("home", { ...docks, channel: { app: "tokens", shell: "home" } }, "alice")).toBe(only);
        expect(whyNotTheDocks("home", { ...docks, channel: { app: "home", shell: "home" } }, "alice")).toBe(only);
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
        for (const sender of [READABLE, HASHED, LONGEST]) expect(actionsOf([propose, { ...propose, sender }]), sender).toEqual([propose, { ...propose, sender }]);
        for (const sender of NO_ACCOUNT) expect(actionsOf([propose, { ...propose, sender }]), sender).toBeUndefined();
    });
    it("the service of an action is held to an app's name: a hyphen at its end or two together was taken for one; a digit first, more than 24 characters or none is not one, as before", () => {
        for (const service of [...NO_SERVICE, null]) expect(actionsOf([propose, { ...propose, service }]), String(service)).toBeUndefined();
        expect(actionsOf([{ ...propose, service: LONGEST_APP }])).toEqual([{ ...propose, service: LONGEST_APP }]);
    });
    it("a plugin's answer: the service of an action its parent must send is held to an app's name the same way", () => {
        const one = Uint8Array.from([1]);
        for (const service of [...NO_SERVICE, null]) expect(answerOf({ tag: "parent-actions", val: [{ service, method: "propose", rawData: one }] }).kind, `an action of ${service}`).toBe("refused");
        expect(answerOf({ tag: "parent-actions", val: [{ service: LONGEST_APP, method: "propose", rawData: one }] })).toEqual({ kind: "parent-actions", actions: [{ sender: "", service: LONGEST_APP, method: "propose", data: "01" }] });
    });
});

// A KEY OF A LAYER'S SET (gofractally/psibase#3275). It was told to the dock with the NAME of a verify service, held to
// an app's name. A key's checker is the hash of the code that checks its signatures: 32 bytes beside the key, whole,
// and a hash names no account.
describe("a key of a layer's set comes with the hash of the code that checks it, never with a name", () => {
    // (A hash of doc/consensus/vectors/checkers.json, read and not copied: the second of its list of the default checkers.)
    const DEFAULTS = "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
    const lists = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/checkers.json"), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }).cases;
    const DIGITS = lists.find((c) => c.name === DEFAULTS)!.entries[1]!.codeHash;
    const HASH = fromHex(DIGITS);
    const key = Uint8Array.from([2, 3]);
    const keys = (...of: unknown[]) => answerOf({ tag: "keys", val: { keys: of, needed: 1 } });
    it("the 32 bytes and the key are told to the dock as they are, each in its own member, the bytes in their order: all 64 digits of the hash", () => {
        expect(keys({ checker: HASH, rawData: key })).toEqual({ kind: "keys", keys: [{ checker: DIGITS, data: "0203" }], needed: 1 });
    });
    it("REFUSED, in the host's words: the name of a verify service (the record as it was, or a name where the hash belongs); a hash that is not 32 bytes as bytes, its first eight (the form that left) among them; a name beside the hash", () => {
        const not = { kind: "refused", reason: "its auth plugin's answer could not be read" };
        const told: [string, unknown][] = [
            ["the record as it was: a verify service's name", { verifyService: "verify-sig", rawData: key }],
            ["a name where the hash belongs", { checker: "verify-sig", rawData: key }],
            ["the hash as hex text", { checker: DIGITS, rawData: key }],
            ["the hash as a list of numbers", { checker: [...HASH], rawData: key }],
            ["its first eight bytes: the form that left", { checker: HASH.slice(0, 8), rawData: key }],
            ["31 bytes", { checker: HASH.slice(0, 31), rawData: key }],
            ["33 bytes", { checker: Uint8Array.from([...HASH, 0]), rawData: key }],
            ["a name beside the hash", { checker: HASH, verifyService: "verify-sig", rawData: key }],
        ];
        for (const [what, one] of told) expect(keys({ checker: HASH, rawData: key }, one), what).toEqual(not);
    });
});

// WHY A LAYER ASKS (supervisor:roles `ask-page.reason`, gofractally/psibase#3275). An auth plugin that could not look
// at the account's own keys (its record, a member of it, the vault) still asks on its page, and says what it could
// not read. Those words are the plugin's, for the person: they cross to the dock with the page's path.
describe("an ask page's reason is told to the dock in the plugin's own words", () => {
    const PATH = "/ask.html?account=acme";
    const WHY = "acme sends by proposal here: its record could not be read (the node answered 503: try later)";
    const ask = (reason?: unknown) => answerOf({ tag: "ask", val: reason === undefined ? { path: PATH } : { path: PATH, reason } });
    it("the words cross as they were given, beside the path", () => {
        expect(ask(WHY)).toEqual({ kind: "ask", path: PATH, reason: WHY });
    });
    it("NONE: the answer has no reason at all (no member, and no empty text that a page could draw as a line)", () => {
        for (const none of [undefined, null, "", "  \n "]) expect(ask(none), JSON.stringify(none)).toEqual({ kind: "ask", path: PATH });
        expect(answerOf({ tag: "ask", val: { path: PATH, reason: undefined } })).toEqual({ kind: "ask", path: PATH });
    });
    it("they cross as ONE LINE of at most 200 characters, as a refusal's reason does", () => {
        expect(ask("  its record\n\tcould not   be read ")).toEqual({ kind: "ask", path: PATH, reason: "its record could not be read" });
        expect(ask("x".repeat(300))).toEqual({ kind: "ask", path: PATH, reason: "x".repeat(200) });
        expect(answerOf({ tag: "refused", val: `  no\n\t${"x".repeat(300)}` })).toEqual({ kind: "refused", reason: `no ${"x".repeat(197)}` });
    });
    it("what is not text is no reason, and no answer: the host's own refusal, and no page is put up", () => {
        for (const said of [7, true, { text: WHY }, [WHY], new TextEncoder().encode(WHY)]) expect(ask(said), JSON.stringify(said)).toEqual({ kind: "refused", reason: "its auth plugin's answer could not be read" });
    });
    it("a reason does not make a path that is refused acceptable", () => {
        expect(answerOf({ tag: "ask", val: { path: "//evil.example/", reason: WHY } })).toEqual({ kind: "refused", reason: "its auth plugin's answer could not be read" });
    });
});
