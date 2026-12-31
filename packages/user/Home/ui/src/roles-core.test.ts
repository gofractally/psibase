import { readFileSync } from "node:fs";

import { describe, expect, it, vi } from "vitest";

import { type Entered, MAX_PATH, roleUse, eventBlockOf, confirmDown, isRefusal, failureOf, REFUSED, saysUnread, UNREAD_SAID_AFTER, cantConfirmWords, askTillAnswered, oneAnswer, couldNotAsk, COULD_NOT_ASK, readThrough, SESSION_ENDED, stackOnStart, stackFor, notEnteredWords, PROPOSED_NOTE_MS, roleNoteOf, roleNoteAfter, sendAfterConfirm, MEMBERS_CHANGED, HELD_CONFIRMING, roleLeftWords, sendHold, proposedWords, keptPath, roleWordFor, shownAccount, afterRemoval, appSession, barOf, billedWords, entered, inUse, levelOf, keysToSign, roleKeysOf, type RoleKey, mayHandWhole, parentOf, pathWords, relayAnswer, relayBack, relayOn, relaySends, relayStart, returnedTo, roleRowWords, settingsSlot, stripOf, viewRefusal, rolesAsked, rolesDrawn, ROLES_AGAIN } from "./roles-core";
import { type Action, type Answer, layerHeight } from "./roles-hooks";
import { story as roles, storyKey } from "./roles-story";

const acme: Entered = { account: "acme-treasury", name: "Acme Treasury", level: "approve" };
const payroll: Entered = { account: "payroll", name: "Payroll", level: "approve", ownedBy: "acme-treasury" };
const family: Entered = { account: "family", name: "Family", level: "propose" };
const news: Entered = { account: "psibase-news", name: "psibase-news", level: "view" };
const name = (account: string) => roles.nameOf(account);
// (The accounts service, as the dummy asks it of an account that is not one of its story's: a person's own auth service.)
vi.stubGlobal("fetch", () => Promise.resolve(new Response(JSON.stringify({ data: { getAccount: { authService: "auth-sig" } } }))));

describe("the path of roles", () => {
    it("the account in use is the deepest role, or the person", () => {
        expect(inUse("alice", [])).toBe("alice");
        expect(inUse("alice", [acme, payroll])).toBe("payroll");
    });
    it("the level is the lowest along the path", () => {
        expect(levelOf([])).toBe("approve");
        expect(levelOf([acme, payroll])).toBe("approve");
        expect(levelOf([family, payroll])).toBe("propose");
        expect(levelOf([acme, news])).toBe("view");
    });
    it("a step that gives no level is not taken, nor one back onto the path", () => {
        expect(entered("alice", [], { ...acme, level: "none" })).toEqual([]);
        expect(entered("alice", [acme], acme)).toEqual([acme]);
        expect(entered("alice", [acme], { ...acme, account: "alice" })).toEqual([acme]);
        expect(entered("alice", [acme], payroll)).toEqual([acme, payroll]);
    });
    it("returning to the person leaves every role; to a role, those under it; to anything else, nothing", () => {
        expect(returnedTo("alice", [acme, payroll], "alice")).toEqual([]);
        expect(returnedTo("alice", [acme, payroll], "acme-treasury")).toEqual([acme]);
        expect(returnedTo("alice", [acme, payroll], "bob")).toEqual([acme, payroll]);
    });
});

describe("a member change that removes somebody", () => {
    it("the person taken out of a role they entered leaves it and all under it", () => {
        expect(afterRemoval("alice", [acme, payroll], { account: "acme-treasury", removed: ["alice"] })).toEqual([]);
    });
    it("the account one step up taken out of a deeper one leaves from there", () => {
        expect(afterRemoval("alice", [acme, payroll], { account: "payroll", removed: ["acme-treasury"] })).toEqual([acme]);
    });
    it("somebody else removed, or another account's change, changes nothing", () => {
        expect(afterRemoval("alice", [acme], { account: "acme-treasury", removed: ["bob"] })).toEqual([acme]);
        expect(afterRemoval("alice", [acme], { account: "family", removed: ["alice"] })).toEqual([acme]);
        expect(afterRemoval("alice", [acme, payroll], { account: "payroll", removed: ["alice"] })).toEqual([acme, payroll]);
    });
});

describe("what a framed app is told", () => {
    it("in a role: the role account and the level, and nothing of the person or the path", () => {
        const said = appSession("alice", [acme, payroll]);
        expect(said).toEqual({ account: "payroll", level: "approve" });
        expect(JSON.stringify(said)).not.toContain("alice");
        expect(JSON.stringify(appSession("alice", [news]))).not.toContain("alice");
        expect(appSession("alice", [news])).toEqual({ account: "psibase-news", level: "view" });
    });
    it("with no role: the person's own account and no level; nobody: nobody", () => {
        expect(appSession("alice", [])).toEqual({ account: "alice" });
        expect(appSession(null, [acme])).toEqual({ account: null });
    });
});

describe("the bar's account button", () => {
    it("is the account's own with no role", () => {
        expect(barOf("alice", [])).toBeUndefined();
    });
    it("in a role says the path, the level and the depth, whatever the depth", () => {
        for (const path of [[acme], [acme, payroll], [family], [news]]) {
            const bar = barOf("alice", path)!;
            expect(bar).toBeDefined();
            expect(bar.deepest).toBe(path[path.length - 1].name);
            expect(bar.depth).toBe(path.length);
            expect(bar.chip).toBe({ approve: "Approve", propose: "Propose", view: "View" }[levelOf(path) as "approve"]);
            expect(bar.crumbs[0]).toEqual({ account: "alice", label: "alice", person: true, last: false });
            expect(bar.crumbs[bar.crumbs.length - 1]).toMatchObject({ account: path[path.length - 1].account, last: true });
            expect(bar.label).toContain(path[path.length - 1].name);
        }
    });
    it("collapses the middle of a long path and keeps the person and the last two", () => {
        const deep: Entered = { account: "desk", name: "Desk", level: "approve" };
        const bar = barOf("alice", [acme, payroll, deep])!;
        expect(bar.crumbs.map((c) => ("gap" in c ? "…" : c.label))).toEqual(["alice", "…", "Payroll", "Desk"]);
        expect(bar.depth).toBe(3);
    });
    it("the full path, as the approval window says it", () => {
        expect(pathWords("alice", [acme, payroll])).toBe("alice, for Acme Treasury, for Payroll");
        expect(pathWords("alice", [])).toBe("alice");
    });
});

describe("the Roles section and who pays", () => {
    it("a row says how the account is reached, the level and what waits", () => {
        expect(roleRowWords({ name: "Acme Treasury", level: "approve", public: false, owned: false }, "", 2)).toEqual({ name: "Acme Treasury", small: "as yourself", level: "Approve", waits: "2 waiting" });
        expect(roleRowWords({ name: "Payroll", level: "approve", public: false, owned: true, via: "acme-treasury" }, "Acme Treasury", 0)).toEqual({ name: "Payroll", small: "Owned by Acme Treasury", level: "", waits: "" });
        expect(roleRowWords({ name: "psibase-news", level: "view", public: true, owned: false }, "", 0).small).toBe("Public");
    });
    it("ready to send is said beside waiting", () => {
        expect(roleRowWords({ name: "Acme", level: "approve", public: false, owned: false }, "", 2, 1).waits).toBe("2 waiting · 1 ready to send");
        expect(roleRowWords({ name: "Acme", level: "approve", public: false, owned: false }, "", 0, 1).waits).toBe("1 ready to send");
    });
    it("the stack kept across a reload is read strictly", () => {
        expect(keptPath(JSON.stringify([{ account: "larimerllc", name: "Larimer LLC", level: "approve" }]))).toEqual([{ account: "larimerllc", name: "Larimer LLC", level: "approve" }]);
        expect(keptPath(JSON.stringify([{ account: "larimerllc", name: "x", level: "owner" }]))).toEqual([]);
        expect(keptPath(JSON.stringify([{ account: "Not A Name", name: "x", level: "view" }]))).toEqual([]);
        expect(keptPath("{")).toEqual([]);
        expect(keptPath(null)).toEqual([]);
    });
    it("an auth service is a rung's own only for an account ON THE STACK: any other is an app, and its sends are unwound", () => {
        // alice > larimerllc: the stack's own services are auth-sig and auth-multi. union-vote is the auth service of an
        // account she ALSO has a row for in the registry, but it is not on the stack: an app like any other.
        const auth = ["auth-sig", "auth-multi"];
        // THE FAULT THIS HOLDS: union-vote's vote going out as alice, with no question.
        expect(roleWordFor("alice", ["larimerllc"], true, auth, "union-vote")).toEqual({ role: "role", as: "larimerllc", rungs: 1 });
        expect(roleWordFor("alice", ["larimerllc"], true, auth, "auth-multi")).toEqual({ role: "none" });
        expect(roleWordFor("alice", ["larimerllc"], true, auth, "tokens")).toEqual({ role: "role", as: "larimerllc", rungs: 1 });
        expect(roleWordFor("alice", [], true, [], "union-vote")).toEqual({ role: "none" });
    });
    it("the auth service of a deeper rung is told the rung directly below, and what it sends unwinds from there", () => {
        // alice > larimerllc > tradeunion. THE FAULT THIS HOLDS: the union's page is told the person (its vote going
        // out as alice), or told the union itself (its vote unwound through its own wrap).
        const stack = ["larimerllc", "tradeunion"];
        const auth = ["auth-sig", "auth-multi", "union-vote"];
        expect(roleWordFor("alice", stack, true, auth, "union-vote")).toEqual({ role: "role", as: "larimerllc", rungs: 1 });
        expect(roleWordFor("alice", stack, true, auth, "auth-multi")).toEqual({ role: "none" });
        expect(roleWordFor("alice", stack, true, auth, "tokens")).toEqual({ role: "role", as: "tradeunion", rungs: 2 });
    });
    it("the dock's own answer to a page names the account its plugin is told", () => {
        // THE FAULT THIS HOLDS: auth-multi's own page, loaded afresh in the role alice > larimerllc, told "larimerllc"
        // by the dock's answer (every page was answered the account in use, whichever app it was).
        expect(shownAccount("alice", ["larimerllc"], true, ["auth-sig", "auth-multi"], "auth-multi")).toBe("alice");
        expect(shownAccount("alice", ["larimerllc"], true, ["auth-sig", "auth-multi"], "auth-sig")).toBe("alice");
        expect(shownAccount("alice", ["larimerllc"], true, ["auth-sig", "auth-multi"], "tokens")).toBe("larimerllc");
        expect(shownAccount("alice", ["larimerllc", "tradeunion"], true, ["auth-sig", "auth-multi", "union-vote"], "union-vote")).toBe("larimerllc");
        // Not confirmed yet (a fresh load): no answer yet, neither the person nor the role.
        expect(shownAccount("alice", ["larimerllc"], false, [], "auth-multi")).toBeUndefined();
        expect(shownAccount("alice", ["larimerllc"], false, [], "tokens")).toBeUndefined();
        expect(shownAccount("alice", [], false, [], "tokens")).toBe("alice");
        expect(shownAccount(null, [], true, [], "tokens")).toBeNull();
    });
    it("a layer's frame is as tall as its page asks, within the screen", () => {
        expect(layerHeight(512.2)).toBe("min(513px, calc(100vh - 230px))");
        expect(layerHeight(20)).toBe("min(120px, calc(100vh - 230px))");
        expect(layerHeight(1e9)).toBe("min(4000px, calc(100vh - 230px))");
        expect(layerHeight("600")).toBeUndefined();
        expect(layerHeight(NaN)).toBeUndefined();
        expect(proposedWords("Larimer LLC")).toBe("Proposed for Larimer LLC — waiting for approval");
    });
    it("a stack the frame has not confirmed yet sends nothing", () => {
        // THE FAULT THIS HOLDS: after a reload, a rung's own service judged before the rungs were read.
        expect(roleWordFor("alice", ["larimerllc"], false, [], "auth-multi")).toEqual({ role: "unknown" });
        expect(roleWordFor("alice", ["larimerllc"], false, [], "tokens")).toEqual({ role: "unknown" });
        // (Services that are not the ones of this stack: not known either.)
        expect(roleWordFor("alice", ["larimerllc", "tradeunion"], true, ["auth-sig", "auth-multi"], "tokens")).toEqual({ role: "unknown" });
    });
    it("who is charged is said in words: each account its own step", () => {
        expect(billedWords("alice", "Larimer LLC")).toBe("Your own step is charged to @alice; what Larimer LLC then does is charged to Larimer LLC.");
    });
});

const union: Entered = { account: "dockers-union", name: "Dockers Union", level: "approve" };
const pay: Action = { sender: "", service: "wallet", method: "pay", data: { to: "printer", amount: 500 } };

/**
 * The hashes of two checkers' code, each all 64 digits (doc/consensus/vectors/checkers.json, the first two of its list
 * of the default checkers: read, not copied), and keys: three under the first hash, one of them (`other`) also under
 * the second; two the sets do not name.
 */
const DEFAULTS = "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
const LISTS = (JSON.parse(readFileSync(new URL("../../../../../doc/consensus/vectors/checkers.json", import.meta.url), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }).cases;
const HASHES = LISTS.find((c) => c.name === DEFAULTS)!.entries.map((entry) => entry.codeHash);
const CODE = HASHES[1]!;
const OTHER_CODE = HASHES[0]!;
const [a, b, c, x, y]: RoleKey[] = ["01", "02", "03", "0a", "0b"].map((data) => ({ checker: CODE, data }));
const other: RoleKey = { checker: OTHER_CODE, data: a.data };

/** The stack unwound as the dock unwinds it, with every page's Continue pressed at once (what the dummy's pages answer), until a layer answers keys. */
const drive = async (person: string, path: Entered[], actions: Action[], asked: string[] = []) => {
    let relay = relayStart(person, path, actions)!;
    for (;;) {
        const account = relay.order[relay.at];
        asked.push(`${account}<${parentOf(relay) ?? ""}`);
        const said = await roles.wrap(account, relaySends(relay), parentOf(relay));
        // (A page: the shared account's and the union's answer their one action around the whole; a person's own answers their key.)
        const answer: Answer = "answer" in said ? said.answer : account === person ? { keys: [storyKey(person)], needed: 1 } : { parentActions: [{ sender: "", service: said.page.service, method: "propose", data: { account, actions: relaySends(relay) } }] };
        if (!("parentActions" in answer)) return { relay, keys: answer as { keys: RoleKey[]; needed: number } };
        relay = relayOn(relay, answer.parentActions)!;
    }
};

describe("a send in a role unwinds the stack the person entered: each account's own auth service in turn", () => {
    it("two layers of two different services, then the person, whose service answers their key: 1 of 1", async () => {
        const asked: string[] = [];
        const { relay, keys } = await drive("alice", [acme, union], [pay], asked);
        // The account in use first, told its parent on the stack; the person last, with no parent.
        expect(asked).toEqual(["dockers-union<acme-treasury", "acme-treasury<alice", "alice<"]);
        // Each layer was handed what the one before answered, with its own account written as the sender.
        expect(relay.handed.map((h) => `${h[0].sender}>${h[0].service}`)).toEqual(["dockers-union>wallet", "acme-treasury>union-vote", "alice>auth-roles"]);
        expect(relaySends(relay)).toHaveLength(1);
        expect(keysToSign(keys, await roles.vaultHolds(keys.keys, "alice", "alice"))).toEqual([storyKey("alice")]);
        // What the app asked for did not go out as it was: it waits somewhere.
        expect(relayAnswer(relay)).toBe("proposed");
    });
    it("THE SAME ACCOUNT ENTERED TWO WAYS is sent through two different stacks, each the one entered", async () => {
        const direct: string[] = [];
        const through: string[] = [];
        await drive("alice", [union], [pay], direct);
        await drive("alice", [acme, union], [pay], through);
        expect(direct).toEqual(["dockers-union<alice", "alice<"]);
        expect(through).toEqual(["dockers-union<acme-treasury", "acme-treasury<alice", "alice<"]);
        // The registry lists it once for each way.
        expect((await roles.rolesOf("alice")).some((r) => r.account === "dockers-union" && !r.via)).toBe(true);
        expect((await roles.rolesOf("acme-treasury")).some((r) => r.account === "dockers-union" && r.via === "acme-treasury")).toBe(true);
    });
    it("a layer with nothing to ask answers at once, and the dock is told so by the answer alone", async () => {
        expect(await roles.wrap("payroll", [pay], "acme-treasury")).toMatchObject({ answer: { parentActions: [{ service: "auth-roles" }] } });
        expect(await roles.wrap("acme-treasury", [pay], "alice")).toEqual({ page: { service: "auth-roles", path: "/ask.html?account=acme-treasury" } });
        expect(await roles.wrap("dockers-union", [pay], "acme-treasury")).toMatchObject({ page: { service: "union-vote" } });
    });
    it("A LAYER HIGHER UP MAY END IT: keys the vault holds, answered by the account in use, and the app's own actions go out", () => {
        const relay = relayStart("alice", [acme], [pay])!;
        expect(keysToSign({ keys: [a, b], needed: 1 }, [b])).toEqual([b]);
        expect(relaySends(relay)).toEqual([{ ...pay, sender: "acme-treasury" }]);
        expect(relayAnswer(relay)).toBe("sent");
    });
    it("THE VAULT HOLDS TOO FEW: nothing to sign with, whatever else it holds", () => {
        expect(keysToSign({ keys: [a, b, c], needed: 2 }, [a])).toBeUndefined();
        expect(keysToSign({ keys: [a, b, c], needed: 2 }, [a, x, y])).toBeUndefined();
        expect(keysToSign({ keys: [a, { ...a }], needed: 2 }, [a])).toBeUndefined();
        expect(keysToSign({ keys: [a, b, c], needed: 2 }, [c, { ...a }, b])).toEqual([a, b]);
        // A set that makes no sense is satisfied by nothing.
        expect(keysToSign({ keys: [a], needed: 0 }, [a])).toBeUndefined();
        expect(keysToSign({ keys: [a], needed: 2 }, [a])).toBeUndefined();
        expect(keysToSign({ keys: [], needed: 0 }, [])).toBeUndefined();
    });
    // (gofractally/psibase#3275) A key came as ONE TEXT, a verify service's name joined to the key. It comes as the
    // hash of the code that checks it (32 bytes, whole) beside the key, and the chain counts a claim for a key only
    // where both are equal: the same key bytes under another hash is ANOTHER KEY.
    it("THE SAME KEY BYTES UNDER ANOTHER CHECKER'S CODE IS ANOTHER KEY: two of a set are two, and holding the one is not holding the other; A HASH IS COMPARED WHOLE", () => {
        expect(keysToSign({ keys: [a, other], needed: 2 }, [other, a])).toEqual([a, other]);
        expect(keysToSign({ keys: [a], needed: 1 }, [other])).toBeUndefined();
        // (A hash that only begins as the set's does, or only ends as it does, is another checker's code.)
        const begins = `${CODE.slice(0, 16)}${OTHER_CODE.slice(16)}`;
        const ends = `${OTHER_CODE.slice(0, 48)}${CODE.slice(48)}`;
        for (const near of [begins, ends]) expect(keysToSign({ keys: [a], needed: 1 }, [{ checker: near, data: a.data }]), near).toBeUndefined();
    });
    it("a layer's keys are read as the records they are: the hash's 64 hex digits and the key's, lowercase; anything else is no set of keys", () => {
        expect(roleKeysOf([{ checker: CODE, data: "0203" }, { checker: OTHER_CODE, data: "04" }])).toEqual([{ checker: CODE, data: "0203" }, { checker: OTHER_CODE, data: "04" }]);
        // (The story's own keys are such records: what the dummy answers is read as any layer's answer is.)
        expect(roleKeysOf([storyKey("alice"), storyKey("alice", true)])).toEqual([storyKey("alice"), storyKey("alice", true)]);
        const not: [string, unknown][] = [
            ["a key as it was told before: a verify service's name beside it", [{ service: "verify-sig", data: "0203" }]],
            ["a name where the hash belongs", [{ checker: "verify-sig", data: "0203" }]],
            ["the first 16 digits of a hash: the form that left", [{ checker: CODE.slice(0, 16), data: "0203" }]],
            ["a hash of 31 bytes", [{ checker: CODE.slice(2), data: "0203" }]],
            ["a hash of 33 bytes", [{ checker: `${CODE}00`, data: "0203" }]],
            ["a hash in upper case", [{ checker: CODE.toUpperCase(), data: "0203" }]],
            ["a key in upper case", [{ checker: CODE, data: "0A" }]],
            ["one key that cannot be read among those that can", [a, { checker: "verify-sig", data: "0203" }]],
            ["no list", { checker: CODE, data: "0203" }],
        ];
        for (const [what, said] of not) expect(roleKeysOf(said), what).toBeUndefined();
    });
    it("the person has no parent: an action answered for one has nobody to send it", async () => {
        const { relay } = await drive("alice", [acme], [pay]);
        expect(parentOf(relay)).toBeUndefined();
        expect(relayOn(relay, [pay])).toBeUndefined();
    });
    it("Back: the layers after are forgotten, and nothing at or beyond the layer in turn is gone back to", async () => {
        const { relay } = await drive("alice", [acme, union], [pay]);
        const back = relayBack(relay, 1);
        expect(back).toMatchObject({ at: 1 });
        expect(back.handed).toHaveLength(2);
        expect(relayBack(relay, 2)).toBe(relay);
        expect(relayBack(relay, -1)).toBe(relay);
    });
    it("a path deeper than the dock's bound is not unwound, and none deeper is entered", () => {
        const deep = Array.from({ length: MAX_PATH + 1 }, (_, i): Entered => ({ account: `r${i}`, name: `R${i}`, level: "approve" }));
        expect(relayStart("alice", deep, [pay])).toBeUndefined();
        expect(entered("alice", deep.slice(0, MAX_PATH), deep[MAX_PATH])).toHaveLength(MAX_PATH);
    });
});

describe("only an account's own auth service is handed the whole of what the account sends", () => {
    it("the account's own service: yes", () => {
        expect(mayHandWhole({ service: "union-vote" }, "union-vote")).toBe(true);
    });
    it("an ordinary app's ask page: no", () => {
        expect(mayHandWhole({ service: "wallet" }, "union-vote")).toBe(false);
    });
    it("another account's auth service: no", () => {
        expect(mayHandWhole({ service: "auth-roles" }, "union-vote")).toBe(false);
    });
    it("the accounts service has not said whose it is: nobody", () => {
        expect(mayHandWhole({ service: "union-vote" }, undefined)).toBe(false);
        expect(mayHandWhole({ service: "" }, "")).toBe(false);
    });
});

describe("the step strip: the path's names, the account in use first, You last, the layer in turn marked", () => {
    it("Dockers Union > Acme Treasury > You", async () => {
        const start = relayStart("alice", [acme, union], [pay])!;
        expect(stripOf(start, name).map((s) => `${s.label}:${s.state}`)).toEqual(["Dockers Union:now", "Acme Treasury:later", "You:later"]);
        const { relay } = await drive("alice", [acme, union], [pay]);
        expect(stripOf(relay, name).map((s) => `${s.label}:${s.state}`)).toEqual(["Dockers Union:done", "Acme Treasury:done", "You:now"]);
        expect(stripOf(relayBack(relay, 1), name).map((s) => s.state)).toEqual(["done", "now", "later"]);
    });
});

describe("a level that only views sends nothing, and no service is asked", () => {
    it("View: said in the dock's words", () => {
        expect(viewRefusal("alice", [news], name)).toBe("You can view psibase-news but not act for it");
        expect(viewRefusal("alice", [acme, news], name)).toBe("You can view psibase-news but not act for it");
    });
    it("any level that acts: no refusal of the dock's", () => {
        expect(viewRefusal("alice", [family], name)).toBeUndefined();
        expect(viewRefusal("alice", [], name)).toBeUndefined();
    });
});

describe("settings are kept per person, per role account in use", () => {
    it("a role's are beside the person's own and beside every other role's, whatever the path", () => {
        const own = settingsSlot("alice", []);
        expect(own).toBe("alice");
        expect(settingsSlot("alice", [acme])).toBe("alice/roles/acme-treasury");
        expect(settingsSlot("alice", [acme, payroll])).toBe("alice/roles/payroll");
        expect(settingsSlot("alice", [family, payroll])).toBe(settingsSlot("alice", [acme, payroll]));
        expect(new Set([own, settingsSlot("alice", [acme]), settingsSlot("alice", [family]), settingsSlot("bob", [acme])]).size).toBe(4);
    });
});

describe("the dummy hooks tell the story the walk goes by", () => {
    it("the registry lists the person's roles and a role's own, and the person is listed at each by its level", async () => {
        expect((await roles.rolesOf("alice")).map((r) => `${r.account}:${r.level}`)).toEqual(["acme-treasury:approve", "family:propose", "book-club:approve", "psibase-news:view", "dockers-union:approve"]);
        expect((await roles.rolesOf("acme-treasury")).map((r) => `${r.account}:${r.owned}:${r.via}`)).toEqual(["payroll:true:acme-treasury", "www.acme:true:acme-treasury", "dockers-union:false:acme-treasury"]);
    });
});

describe("a role left without the person asking", () => {
    it("NOTHING GOES OUT AS THE PERSON until the notice of the role that was left is acknowledged", () => {
        // (The stack is already empty: by the stack alone the send would be the person's, signed at once.)
        expect(roleWordFor("alice", [], false, [], "profiles")).toEqual({ role: "none" });
        expect(sendHold("alice", [], false, "Larimer LLC")).toMatch(/^You are no longer acting as Larimer LLC\. Nothing was sent/);
        expect(sendHold("alice", [], true, "Larimer LLC")).not.toBeNull();
        // (Acknowledged: the person's sends are the person's again.)
        expect(sendHold("alice", [], false, null)).toBeNull();
        expect(sendHold("alice", [], true, null)).toBeNull();
    });
    it("a stack in use that is not confirmed yet holds, a confirmed one does not, and nobody signed in is not held", () => {
        expect(sendHold("alice", ["team"], false, null)).toBe(HELD_CONFIRMING);
        expect(sendHold("alice", ["team"], true, null)).toBeNull();
        expect(sendHold(null, [], false, null)).toBeNull();
    });
    it("the notice says who the person is now", () => {
        expect(roleLeftWords("Larimer LLC", "alice")).toBe("You are no longer acting as Larimer LLC. You are now yourself, alice.");
    });
});

describe("a rung the frame does not confirm", () => {
    /** The frame's refusal, as the carrier gives it on: its words and the code. */
    const refused = (words: string) => failureOf(words, REFUSED, "not said");
    const tell = (good: number) => (stack: readonly string[]) => (stack.length <= good ? Promise.resolve(stack.map((a) => `auth-of-${a}`)) : Promise.reject(refused(`no: ${stack.length}`)));
    /** No real sleep between the tries; `waits` counts them. */
    let waits = 0;
    const quick = { wait: () => (waits++, Promise.resolve()) };
    /** A `tell` that keeps what it was asked, and fails as `fails` says (the nth request, counted from 1). */
    const counted = (fails: (stack: readonly string[], nth: number) => boolean) => {
        const asked: string[] = [];
        const tell = (stack: readonly string[]) => (asked.push(stack.join(">")), fails(stack, asked.length) ? Promise.reject(refused(`no: ${stack.length}`)) : Promise.resolve(stack.map((a) => `auth-of-${a}`)));
        return { asked, tell };
    };
    it("ONE FAILED ANSWER DOES NOT COST A RUNG: a stack that fails once and then confirms stays whole in use", async () => {
        // FAULT CAUGHT: no retry (the rung dropped at the first failure): kept would be 2, asked ["team>union>guild", "team>union"].
        waits = 0;
        const { asked, tell } = counted((_stack, nth) => nth === 1);
        const down = await confirmDown(["team", "union", "guild"], tell, quick);
        expect(down.kept).toBe(3);
        expect(down.said).toEqual(["auth-of-team", "auth-of-union", "auth-of-guild"]);
        expect(asked).toEqual(["team>union>guild", "team>union>guild"]);
        expect(waits).toBe(1);
        // (No rung is dropped: main.ts `sayRole` says "could not be entered" only where kept < the stack.)
    });
    it("A REFUSAL THAT REPEATS DROPS THE RUNG AFTER EXACTLY THREE TRIES: the rungs below stay, with the words as before", async () => {
        // FAULT CAUGHT: retries without bound (never returns), one try too few (2) or too many (4), or the wait left out between tries.
        waits = 0;
        const { asked, tell } = counted((stack) => stack.length === 3);
        const down = await confirmDown(["team", "union", "guild"], tell, quick);
        expect(asked).toEqual(["team>union>guild", "team>union>guild", "team>union>guild", "team>union"]);
        expect(waits).toBe(2);
        expect(down).toEqual({ kept: 2, said: ["auth-of-team", "auth-of-union"], why: "no: 3" });
        // (The note main.ts makes of it: the rung dropped, through the one below.)
        expect(notEnteredWords(["team", "union", "guild"][down.kept], ["team", "union", "guild"][down.kept - 1])).toBe("guild could not be entered through union yet");
    });
    it("A STACK THAT CONFIRMS AT ONCE COSTS ONE REQUEST AND NO WAIT", async () => {
        // FAULT CAUGHT: a wait before the first try, or a second request to make sure.
        waits = 0;
        const { asked, tell } = counted(() => false);
        expect(await confirmDown(["team", "union", "guild"], tell, quick)).toEqual({ kept: 3, said: ["auth-of-team", "auth-of-union", "auth-of-guild"] });
        expect(asked).toEqual(["team>union>guild"]);
        expect(waits).toBe(0);
    });
    it("THE RUNGS THAT DO CONFIRM ARE KEPT: only what is above them is left, and the first refusal's words are kept", async () => {
        expect(await confirmDown(["llc", "holdings"], tell(1), quick)).toEqual({ kept: 1, said: ["auth-of-llc"], why: "no: 2" });
        expect(await confirmDown(["llc", "holdings", "deeper"], tell(1), quick)).toEqual({ kept: 1, said: ["auth-of-llc"], why: "no: 3" });
    });
    it("a stack that confirms whole is kept whole, and one of which nothing confirms is left whole", async () => {
        expect(await confirmDown(["llc", "holdings"], tell(2), quick)).toEqual({ kept: 2, said: ["auth-of-llc", "auth-of-holdings"] });
        expect(await confirmDown(["llc", "holdings"], tell(0), quick)).toEqual({ kept: 0, why: "no: 2" });
        expect(await confirmDown([], tell(0), quick)).toEqual({ kept: 0 });
    });
    it("IT COULD NOT BE READ (no code of refusal: the frame's 'unread', no answer, no frame yet): NOTHING IS CONCLUDED, no rung is dropped and nothing below is asked", async () => {
        for (const failure of [failureOf("the sign-in service of an account on the way could not be read", "unread", "not said"), new Error("no answer"), new Error("no supervisor yet"), failureOf(undefined, undefined, "not said")]) {
            waits = 0;
            const asked: string[] = [];
            const down = await confirmDown(["team", "union"], (stack) => (asked.push(stack.join(">")), Promise.reject(failure)), quick);
            expect(down.unread).toBe(true);
            expect(down.kept).toBe(0);
            expect(down.said).toBeUndefined();
            expect(asked).toEqual(["team>union"]);
            expect(waits).toBe(0);
        }
    });
    it("UNREAD COUNTS OVER A REFUSAL ON THE WAY: the top rung refused, the stack below could not be read: nothing is dropped", async () => {
        const down = await confirmDown(["team", "union"], (stack) => Promise.reject(stack.length === 2 ? refused("no: 2") : new Error("no answer")), quick);
        expect(down).toEqual({ kept: 0, unread: true, why: "no answer" });
    });
    it("ONLY THE CODE IS A REFUSAL, never the words; and the carrier gives the code on", () => {
        expect(isRefusal(failureOf("x", "refused", "not said"))).toBe(true);
        expect(isRefusal(failureOf("refused", "unread", "not said"))).toBe(false);
        expect(isRefusal(new Error("refused"))).toBe(false);
        expect(isRefusal(failureOf("does not say this person may", undefined, "not said"))).toBe(false);
        expect(failureOf(undefined, undefined, "not said").message).toBe("not said");
        expect(failureOf("the words", "refused", "not said").message).toBe("the words");
    });
    it("SAID ONCE IT HAS LASTED, in the role's name; a first failed asking is not said", () => {
        expect(saysUnread(1)).toBe(false);
        expect(saysUnread(UNREAD_SAID_AFTER)).toBe(true);
        expect(saysUnread(5)).toBe(true);
        expect(cantConfirmWords("Larimer LLC")).toBe("Can't confirm Larimer LLC just now");
        // (It stays until it is read or closed: it does not go by itself.)
        expect(roleNoteOf("unread", cantConfirmWords("Larimer LLC"), 1000)).toEqual({ words: "Can't confirm Larimer LLC just now", page: false });
    });
    it("the words are plain and name the two accounts", () => {
        expect(notEnteredWords("L Holdings", "Larimer LLC")).toBe("L Holdings could not be entered through Larimer LLC yet");
    });
});

describe("a send after the person was taken out of the account", () => {
    it("A SEND MADE IN A STACK THAT NO LONGER CONFIRMS IS NOT SENT: the role left whole, or a rung gone", () => {
        expect(sendAfterConfirm(["team"], [], "Larimer LLC", true)).toBe("You are no longer acting as Larimer LLC. Nothing was sent");
        expect(sendAfterConfirm(["team", "union"], ["team"], null, true)).toBe("The account you act as has changed. Nothing was sent");
        expect(sendAfterConfirm(["team"], ["other"], null, true)).not.toBeNull();
    });
    it("a stack that confirms as it was goes on, and the event has the contract's name", () => {
        expect(sendAfterConfirm(["team", "union"], ["team", "union"], null, true)).toBeNull();
        // THE STACK IS AS IT WAS BUT COULD NOT BE READ AGAIN: nothing goes out on a confirmation that did not happen.
        expect(sendAfterConfirm(["team", "union"], ["team", "union"], null, false, (a) => (a === "union" ? "Dockers Union" : a))).toBe("Can't confirm Dockers Union just now. Nothing was sent");
        expect(sendAfterConfirm([], [], null, false)).toBeNull();
        expect(MEMBERS_CHANGED).toBe("roles_members_changed");
    });
    // FAULT CAUGHT: the stack is confirmed again because an auth service said its members changed, and the frame is
    // not told the event's block: it reads the level as of before that block was done, confirms the person in the
    // account they were just taken out of, and no notice comes (seen on a chain, three times of four).
    it("WHAT IS ASKED BECAUSE OF AN EVENT NAMES THE EVENT'S BLOCK: the frame reads at it or after", () => {
        expect(roleUse(["team", "union"], 6759)).toEqual({ account: "union", stack: ["team", "union"], atLeast: 6759 });
        // (Asked for another reason, a fresh load or before a send: no block, as ever.)
        expect(roleUse(["team"])).toEqual({ account: "team", stack: ["team"] });
        expect(roleUse(["team"], 0)).toEqual({ account: "team", stack: ["team"] });
        // (No role in use: nothing is named.)
        expect(roleUse([], 6759)).toEqual({});
        expect([6759, 0, -1, 1.5, "6759", undefined, 2 ** 32].map(eventBlockOf)).toEqual([6759, undefined, undefined, undefined, undefined, undefined, undefined]);
    });
});

describe("the dock's small notice (roleNoteOf, roleNoteAfter)", () => {
    it("THAT A RUNG COULD NOT BE ENTERED STAYS: an hour later it is up as it was, and it goes when it is closed or the role changes", () => {
        const note = roleNoteOf("not-entered", notEnteredWords("L Holdings", "Larimer LLC"), 1000);
        expect(roleNoteAfter(note, { now: 1000 + PROPOSED_NOTE_MS })).toEqual({ words: "L Holdings could not be entered through Larimer LLC yet", page: false });
        expect(roleNoteAfter(note, { now: 1000 + 3_600_000 })).toBe(note);
        expect(roleNoteAfter(note, "closed")).toBeUndefined();
        expect(roleNoteAfter(note, "role-changed")).toBeUndefined();
    });
    it("that a send became a proposal has the press to the account's page and goes by itself, at its time and not before", () => {
        const note = roleNoteOf("proposed", "said", 1000);
        expect(note.page).toBe(true);
        expect(roleNoteAfter(note, { now: 999 + PROPOSED_NOTE_MS })).toBe(note);
        expect(roleNoteAfter(note, { now: 1000 + PROPOSED_NOTE_MS })).toBeUndefined();
        expect(roleNoteAfter(note, "closed")).toBeUndefined();
        expect(roleNoteAfter(undefined, { now: 5 })).toBeUndefined();
    });
});

describe("nothing of a role before the person is known (stackOnStart, stackFor)", () => {
    const kept = JSON.stringify([{ account: "larimerllc", name: "Larimer LLC", level: "approve" }]);
    it("THE KEPT STACK IS TAKEN UP ONLY FOR AN ACCOUNT THE NETWORK HAS ANSWERED, and only what was kept under that account; nothing is even read otherwise", () => {
        const read: string[] = [];
        const store = (account: string) => (read.push(account), account === "alice" ? kept : null);
        expect(stackOnStart(undefined, store)).toEqual([]);
        expect(stackOnStart(null, store)).toEqual([]);
        expect(stackOnStart("", store)).toEqual([]);
        expect(read).toEqual([]);
        expect(stackOnStart("alice", store).map((s) => s.account)).toEqual(["larimerllc"]);
        // (Another account signed in, in the same tab: alice's stack is not bob's.)
        expect(stackOnStart("bob", store)).toEqual([]);
        expect(read).toEqual(["alice", "bob"]);
    });
    it("WHILE THE NETWORK HAS NOT ANSWERED (or cannot be reached) NO ROLE IS DRAWN OR SAID, whatever is held; for a known account the stack is as it is", () => {
        const stack = keptPath(kept);
        expect(stackFor(undefined, stack)).toEqual([]);
        expect(stackFor(null, stack)).toEqual([]);
        expect(stackFor("alice", stack)).toBe(stack);
        // (So the bar has no role in it: the account's own word alone.)
        expect(barOf("alice", stackFor(undefined, stack) as Entered[])).toEqual(barOf("alice", []));
        expect(barOf("alice", stack)).not.toEqual(barOf("alice", []));
    });
});

describe("a read of the dock's that a change of session does not lose (readThrough)", () => {
    /** A read that fails with each of `whys` in turn, then answers "rows". */
    const reader = (whys: string[]) => {
        let asked = 0;
        return { read: async () => { if (asked < whys.length) throw new Error(whys[asked++]); asked++; return "rows"; }, asked: () => asked };
    };
    it("THE SESSION ENDED UNDER IT (a role was just entered): it is asked again, of the new session, and its answer is the read's", async () => {
        const once = reader([SESSION_ENDED]);
        expect(await readThrough(once.read, () => true)).toBe("rows");
        expect(once.asked()).toBe(2);
        // (A change of role is told as two states: both may end what was asked.)
        const twice = reader([SESSION_ENDED, SESSION_ENDED]);
        expect(await readThrough(twice.read, () => true)).toBe("rows");
        expect(twice.asked()).toBe(3);
    });
    it("NOT COUNTED: a host that went has not answered, however many went; the host that is there in the end is asked, and its answer is the read's", async () => {
        const many = reader(Array(10).fill(SESSION_ENDED));
        expect(await readThrough(many.read, () => true)).toBe("rows");
        // (One asking for each session that ended under it, and the one that was answered.)
        expect(many.asked()).toBe(11);
    });
    it("ONLY FOR AS LONG AS THE ANSWER IS WANTED: the account in use is another after the third session ended, and nothing more is asked", async () => {
        const ever = reader(Array(10).fill(SESSION_ENDED));
        let wanted = true;
        const read = async () => {
            if (ever.asked() === 2) wanted = false;
            return ever.read();
        };
        await expect(readThrough(read, () => wanted)).rejects.toThrow(SESSION_ENDED);
        expect(ever.asked()).toBe(3);
    });
    it("any other failure is the answer at once, and nothing is asked again once the answer is no longer wanted", async () => {
        const refused = reader(["no answer"]);
        await expect(readThrough(refused.read, () => true)).rejects.toThrow("no answer");
        expect(refused.asked()).toBe(1);
        const moved = reader([SESSION_ENDED]);
        await expect(readThrough(moved.read, () => false)).rejects.toThrow(SESSION_ENDED);
        expect(moved.asked()).toBe(1);
    });
});

describe("a question has three states: not asked, could not be asked, answered (askTillAnswered, oneAnswer)", () => {
    /** The auth service of an account, where the first `fails` askings could not be put. */
    const service = (fails: number, answer: string | undefined) => {
        let asked = 0;
        return { ask: async () => { if (asked++ < fails) throw couldNotAsk("who is signed in is not known"); return answer; }, asked: () => asked };
    };
    const noWait = () => Promise.resolve();
    it("COULD NOT BE ASKED is asked again until it is answered; the waits are the caller's, one per failed asking", async () => {
        const s = service(2, "auth-sig");
        const waits: number[] = [];
        expect(await askTillAnswered(s.ask, () => true, async (n) => void waits.push(n))).toEqual({ answer: "auth-sig" });
        expect(s.asked()).toBe(3);
        expect(waits).toEqual([1, 2]);
    });
    it("AN ANSWER OF 'NONE' IS AN ANSWER (the account names no service): it is not asked again", async () => {
        const s = service(0, undefined);
        expect(await askTillAnswered(s.ask, () => true, noWait)).toEqual({ answer: undefined });
        expect(s.asked()).toBe(1);
    });
    it("NO LONGER WANTED: nothing is answered (not 'none'), and it is not asked again", async () => {
        const s = service(5, "auth-sig");
        let wanted = true;
        expect(await askTillAnswered(s.ask, () => wanted, async () => void (wanted = false))).toBeUndefined();
        expect(s.asked()).toBe(1);
        expect(await askTillAnswered(s.ask, () => false, noWait)).toBeUndefined();
        expect(s.asked()).toBe(1);
        // (It stopped being wanted while the question was out: no wait is begun for an answer nobody wants.)
        let out = true;
        let waited = 0;
        expect(await askTillAnswered(async () => { out = false; throw couldNotAsk("no answer"); }, () => out, async () => void waited++)).toBeUndefined();
        expect(waited).toBe(0);
    });
    it("NOTHING IS KEPT FROM A COULD-NOT-ASK: the next read asks anew, and only then is there an answer", async () => {
        const kept = oneAnswer<string | undefined>();
        expect(kept.known("alice")).toBeUndefined();
        // (The question could not be put, and whoever asked stopped wanting it: nothing answered.)
        expect(await kept.read("alice", async () => undefined)).toBe(false);
        expect(kept.known("alice")).toBeUndefined();
        // (So too where the asking itself fails.)
        expect(await kept.read("alice", () => Promise.reject(new Error(COULD_NOT_ASK)))).toBe(false);
        expect(kept.known("alice")).toBeUndefined();
        let asked = 0;
        expect(await kept.read("alice", async () => (asked++, { answer: "auth-sig" }))).toBe(true);
        expect(kept.known("alice")).toEqual({ answer: "auth-sig" });
        // (Answered: not asked again. And the answer is that account's alone.)
        expect(await kept.read("alice", async () => (asked++, { answer: "other" }))).toBe(true);
        expect(asked).toBe(1);
        expect(kept.known("team")).toBeUndefined();
    });
    it("'IT HAS NONE' IS KEPT AS AN ANSWER, apart from not known", async () => {
        const kept = oneAnswer<string | undefined>();
        expect(await kept.read("ghost", async () => ({ answer: undefined }))).toBe(true);
        expect(kept.known("ghost")).toEqual({ answer: undefined });
    });
    it("ONE ASKING however many wait for it; an answer on its way for the account before is dropped", async () => {
        const kept = oneAnswer<string | undefined>();
        let asked = 0;
        let give: (said: { answer: string }) => void = () => undefined;
        const ask = () => (asked++, new Promise<{ answer: string }>((r) => (give = r)));
        const first = kept.read("alice", ask);
        const second = kept.read("alice", ask);
        expect(asked).toBe(1);
        const old = give;
        // (A role was entered meanwhile: the account in use is another.)
        kept.forget();
        const team = kept.read("team", ask);
        old({ answer: "auth-sig" });
        expect(await first).toBe(false);
        expect(await second).toBe(false);
        expect(kept.known("alice")).toBeUndefined();
        give({ answer: "auth-multi" });
        expect(await team).toBe(true);
        expect(kept.known("team")).toEqual({ answer: "auth-multi" });
    });
});

describe("the Roles section of the account's panel: none, could not ask, and not answered yet never look alike (rolesDrawn, rolesAsked)", () => {
    type Row = { account: string };
    const tick = () => new Promise<void>((done) => setTimeout(done, 0));
    /** A registry that answers what it is told to, in turn; and what it was asked. */
    const registry = (...answers: (Row[] | Error)[]) => {
        const asked: string[] = [];
        const ask = (of: string) => {
            asked.push(of);
            const next = answers.shift();
            return next === undefined || next instanceof Error ? Promise.reject(next ?? new Error("nothing more")) : Promise.resolve(next);
        };
        return { asked, ask };
    };

    it("ANSWERED, WITH ROWS: the rows", () => {
        expect(rolesDrawn({ answer: [{ account: "union" }] })).toEqual({ draw: "rows", rows: [{ account: "union" }] });
    });
    it("ANSWERED, AND THERE ARE NONE: a person is told so in plain words, with no press to ask again", () => {
        expect(rolesDrawn<Row>({ answer: [] })).toEqual({ draw: "none", words: "You have no shared accounts yet." });
    });
    it("in a role, none is said of that account", () => {
        expect(rolesDrawn<Row>({ answer: [] }, "Union")).toEqual({ draw: "none", words: "Union has no roles of its own." });
    });
    it("COULD NOT BE ASKED: said as that, with 'Try again'; never the words for none (as a person, and in a role)", () => {
        const failed = { draw: "failed", words: "Shared accounts could not be read.", again: { press: ROLES_AGAIN, label: "Try again" } };
        expect(rolesDrawn<Row>(COULD_NOT_ASK)).toEqual(failed);
        expect(rolesDrawn<Row>(COULD_NOT_ASK, "Union")).toEqual(failed);
    });
    it("NOT ANSWERED YET: neither of the two is said", () => {
        expect(rolesDrawn<Row>(undefined)).toEqual({ draw: "waiting" });
        expect(rolesDrawn<Row>(undefined, "Union")).toEqual({ draw: "waiting" });
    });

    it("a registry that fails is kept as COULD NOT ASK (not as an empty answer), and the panel is told", async () => {
        const { ask } = registry(new Error("the node did not answer"));
        let told = 0;
        const kept = rolesAsked<Row>(ask, () => ++told);
        await kept.read("alice");
        expect(kept.known("alice")).toBe(COULD_NOT_ASK);
        expect(rolesDrawn(kept.known("alice")).draw).toBe("failed");
        expect(told).toBe(1);
    });
    it("a registry that answers none is kept as an answer of none (not as a failure)", async () => {
        const { ask } = registry([]);
        const kept = rolesAsked<Row>(ask, () => undefined);
        await kept.read("alice");
        expect(kept.known("alice")).toEqual({ answer: [] });
        expect(rolesDrawn(kept.known("alice")).draw).toBe("none");
    });
    it("'TRY AGAIN' ASKS AGAIN: the failure's line comes down at once, and the new answer is what is drawn", async () => {
        const { ask, asked } = registry(new Error("the node did not answer"), [{ account: "union" }]);
        const drawn: string[] = [];
        const kept = rolesAsked<Row>(ask, () => drawn.push(rolesDrawn(kept.known("alice")).draw));
        await kept.read("alice");
        const again = kept.again("alice");
        expect(asked).toEqual(["alice", "alice"]);
        expect(kept.known("alice")).toBeUndefined();
        await again;
        expect(kept.known("alice")).toEqual({ answer: [{ account: "union" }] });
        expect(drawn).toEqual(["failed", "waiting", "rows"]);
    });
    it("rows that cannot be read again are not shown as if they had been: the failure replaces them", async () => {
        const { ask } = registry([{ account: "union" }], new Error("the node did not answer"));
        const kept = rolesAsked<Row>(ask, () => undefined);
        await kept.read("alice");
        const second = kept.read("alice");
        // (Until the new word is in, what was answered stays up.)
        expect(kept.known("alice")).toEqual({ answer: [{ account: "union" }] });
        await second;
        expect(kept.known("alice")).toBe(COULD_NOT_ASK);
    });
    it("what is known is ONE ACCOUNT'S: nothing of it is said for another, and a word on its way for the account before is dropped", async () => {
        let late: (rows: Row[]) => void = () => undefined;
        const answers: Promise<Row[]>[] = [new Promise<Row[]>((done) => (late = done)), Promise.resolve([])];
        const kept = rolesAsked<Row>(() => answers.shift()!, () => undefined);
        void kept.read("alice");
        await kept.read("union");
        expect(kept.known("alice")).toBeUndefined();
        late([{ account: "union" }]);
        await tick();
        expect(kept.known("union")).toEqual({ answer: [] });
        expect(kept.known("alice")).toBeUndefined();
    });
    it("forgotten (the account in use changed): nothing is known, and an answer on its way is dropped", async () => {
        let late: (rows: Row[]) => void = () => undefined;
        let told = 0;
        const kept = rolesAsked<Row>(() => new Promise<Row[]>((done) => (late = done)), () => ++told);
        void kept.read("alice");
        kept.forget();
        late([{ account: "union" }]);
        await tick();
        expect(kept.known("alice")).toBeUndefined();
        expect(told).toBe(0);
    });
});

// AN ACCOUNT'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845): it may begin with a digit (a
// bought name). One name that reads back from its number, one that is hashed (#2608), one of the longest.
describe("the stack kept across a reload, by the tree's shared rule for an account's name (#2845)", () => {
    const step = (account: unknown) => ({ account, name: "x", level: "approve" });
    it("a person acting as a shared account whose name begins with a digit lost the role at every reload of the dock: the kept stack is read, first rung or deeper", () => {
        for (const account of ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) {
            expect(keptPath(JSON.stringify([step(account)])), account).toEqual([step(account)]);
            expect(keptPath(JSON.stringify([step("larimerllc"), step(account)])), account).toEqual([step("larimerllc"), step(account)]);
        }
    });
    it("what is no account's name was kept as a rung: a hyphen at its end, two together; more than 24 characters, none, or what is not text is no stack", () => {
        for (const account of ["larimer-", "larimer--llc", "a".repeat(25), "", 7]) expect(keptPath(JSON.stringify([step("larimerllc"), step(account)])), String(account)).toEqual([]);
    });
});
