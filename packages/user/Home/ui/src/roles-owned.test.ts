// OWNED ACCOUNTS IN THE DOCK, and the dock's own approval before a key is used (roles-core.ts, roles-hooks.ts).
// Each test names the fault it was written against.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { MAX_SHOWN_BYTES, MORE_WORDS, OUT_OF_FUEL, approvalOf, entered, enteredFrom, failureOf, heldAsPerson, keysAfterApproval, keysToSign, mustApprove, notSentWords, ranOrWaits, relayAnswer, relayAnswerAsked, relayOn, relaySend, relayStart, roleRowLabel, roleRowWords, rowsListed, type Entered, type Relay, type WorkingState } from "./roles-core";
import { approvalBody, refusedPlainly } from "./approvals";
import { hooksLive } from "./hooks-live";
import { type Action, connectRoles, connectRolesSend, roles } from "./roles-hooks";

/** The registry's client plugin, answered by the test: the dock's live hooks ask it, as the dock does (hooks-live.ts `rolesOf`). */
const registry = (answer: () => Promise<unknown>) => {
    const live = hooksLive();
    // (Nothing of background transactions, or of who may read the record of what was sent, is asked here: the door's part for them answers nothing.)
    live.connect({ ask: () => answer(), intent: () => Promise.reject(new Error("nothing is pressed here")), on: () => undefined, listen: () => undefined, live: () => () => undefined, backgroundHeard: () => () => undefined, backgroundAnswer: () => Promise.resolve({ ok: true }), backgroundList: () => () => undefined, backgroundSet: () => Promise.resolve({ ok: true }), signedHeard: () => () => undefined, signedAnswer: () => Promise.resolve({ ok: true }), signedList: () => () => undefined, signedSet: () => Promise.resolve({ ok: true }), signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }), signedTold: () => Promise.resolve({ ok: true }) });
    return live.rolesOf;
};

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const shop: Entered = { account: "shop-2026", name: "shop-2026", level: "approve", ownedBy: "alice" };
const act = (service: string, method: string, data = "0a0b"): Action => ({ sender: "", service, method, data });
/**
 * alice > shop: the app asked for two actions. `top`: the shop's own service is asked first, and where it answers
 * KEYS (its owner's one key is enough) it ends there. `unwound`: its service answered ONE ACTION FOR ALICE instead
 * (several must approve where the account is decided), and it is alice's turn.
 */
const asked = [act("profiles", "setProfile", "01"), act("tokens", "credit", "")];
const top = relayStart("alice", [shop], asked) as Relay;
const unwound = relayOn(top, [act("auth-multi", "propose", "ffee")]) as Relay;
const name = (account: string) => account;
const asShop = [
    { sender: "shop-2026", service: "profiles", method: "setProfile", data: "01" },
    { sender: "shop-2026", service: "tokens", method: "credit", data: "" },
];

describe("0. an account you own sends for itself, signed with your own key; where several must approve, it is proposed", () => {
    it("THE ACCOUNT IN USE ENDS IT: what its app asked for goes out as it is, every action sent by that account, and the frame is named that account", () => {
        expect(relaySend(top)).toEqual({ account: "shop-2026", actions: asShop });
        expect(relayAnswer(top)).toBe("sent");
    });
    it("SEVERAL MUST APPROVE: the person sends what the layer answered, the frame is named the layer that answered it, and nothing is sent by the account", () => {
        expect(relaySend(unwound)).toEqual({ account: "shop-2026", actions: [{ sender: "alice", service: "auth-multi", method: "propose", data: "ffee" }] });
        expect(relayAnswer(unwound)).toBe("proposed");
        // (A layer in the middle ends it: it sends what the layer above it answered, and that layer is named.)
        const kiosk: Entered = { account: "kiosk-777", name: "kiosk-777", level: "approve" };
        const middle = relayOn(relayStart("alice", [shop, kiosk], asked) as Relay, [act("auth-multi", "propose", "aa")]) as Relay;
        expect(relaySend(middle)).toEqual({ account: "kiosk-777", actions: [{ sender: "shop-2026", service: "auth-multi", method: "propose", data: "aa" }] });
        // (Two layers answered, and the person ends it: named is the layer NEXT TO THE PERSON, which answered what the person sends.)
        const bottom = relayOn(middle, [act("auth-multi", "propose", "bb")]) as Relay;
        expect(relaySend(bottom)).toEqual({ account: "shop-2026", actions: [{ sender: "alice", service: "auth-multi", method: "propose", data: "bb" }] });
    });
    it("not in a role, nothing is sent this way", () => {
        expect(relaySend({ order: ["alice"], at: 0, handed: [asked] })).toBeUndefined();
    });
    it("the hook asks the frame for exactly that send: the account named, each action with the sender it has", async () => {
        const sent: unknown[] = [];
        connectRolesSend((action, payload) => (sent.push([action, payload]), Promise.resolve(true)));
        const send = relaySend(top) as { account: string; actions: Action[] };
        await roles.sign("alice", send.actions, ["verify-sig:aa"], send.account);
        expect(sent).toEqual([["roles-send", { account: "shop-2026", actions: asShop }]]);
    });
    it("THE KEY IS THE PERSON'S OWN: of the keys an owned account's service answers, only the one the person's own service signs with counts", async () => {
        const sent: unknown[] = [];
        let own: unknown = { service: "auth-sig", answer: { kind: "keys", keys: [{ service: "verify-sig", data: "aa" }], needed: 1 } };
        connectRolesSend((action, payload) => (sent.push([action, payload]), own instanceof Error ? Promise.reject(own) : Promise.resolve(own)));
        expect(await roles.vaultHolds(["verify-sig:aa"], "shop-2026", "alice", asShop)).toEqual(["verify-sig:aa"]);
        // (The person's own service was asked, as the person, what it signs with; the vault was asked nothing.)
        expect(sent).toEqual([["roles-wrap", { account: "alice", actions: asShop.map((a) => ({ ...a, sender: "alice" })) }]]);
        // (A key that is not the person's own: not held, and nothing is signed with it.)
        expect(await roles.vaultHolds(["verify-sig:bb"], "shop-2026", "alice", asShop)).toEqual([]);
        expect(keysToSign({ keys: ["verify-sig:bb"], needed: 1 }, await roles.vaultHolds(["verify-sig:bb"], "shop-2026", "alice", asShop))).toBeUndefined();
        // (The person's own service could not be asked, or asks on a page of its own: no key is taken to be held.)
        own = new Error("no answer");
        expect(await roles.vaultHolds(["verify-sig:aa"], "shop-2026", "alice", asShop)).toEqual([]);
        own = { service: "auth-sig", answer: { kind: "ask", path: "/ask.html" } };
        expect(await roles.vaultHolds(["verify-sig:aa"], "shop-2026", "alice", asShop)).toEqual([]);
        // (The person's own turn is as it was: nobody else is asked.)
        sent.length = 0;
        expect(await roles.vaultHolds(["verify-sig:aa"], "alice", "alice", asked)).toEqual(["verify-sig:aa"]);
        expect(sent).toEqual([]);
    });
    it("A WRAP CHAIN THAT ENDS IN “SEVERAL MUST SIGN” DOES NOT SIGN AS THE ACCOUNT: one key of the person's never makes two", () => {
        const mine = { keys: ["a"], needed: 1 };
        expect(heldAsPerson(["a", "b"], mine)).toEqual(["a"]);
        expect(keysToSign({ keys: ["a", "b"], needed: 2 }, heldAsPerson(["a", "b"], mine))).toBeUndefined();
        expect(keysToSign({ keys: ["a", "b"], needed: 1 }, heldAsPerson(["a", "b"], mine))).toEqual(["a"]);
        // (The same key named twice is one key.)
        expect(heldAsPerson(["a", "a"], mine)).toEqual(["a"]);
        expect(keysToSign({ keys: ["a", "a"], needed: 2 }, heldAsPerson(["a", "a"], mine))).toBeUndefined();
        // (A person whose own service does not answer ONE key that is enough by itself: none of the set is held.)
        expect(heldAsPerson(["a"], { keys: ["a", "b"], needed: 1 })).toEqual([]);
        expect(heldAsPerson(["a"], { keys: ["a"], needed: 2 })).toEqual([]);
        expect(heldAsPerson(["a"], { parentActions: [act("auth-multi", "propose")] })).toEqual([]);
        expect(heldAsPerson(["a"], { refused: "no" })).toEqual([]);
        expect(heldAsPerson(["a"], undefined)).toEqual([]);
    });
    it("the dock's send path sends what `relaySend` says and nothing else", () => {
        expect(main).toMatch(/const send = relaySend\(relay\);\s*if \(!send\) return refuse\(refusedPlainly\("Nothing was sent: no account is in use"\)\);/);
        expect(main.match(/roles\.sign\(/g)).toHaveLength(1);
        expect(main).toContain("return void roles.sign(person, send.actions, keys, send.account).then(");
    });
});

describe("1. the dock's own approval before a key is used", () => {
    it("is due where no layer on the way showed the person a page of its own", () => {
        expect(mustApprove(unwound, { shown: [], pageUp: false, approved: false })).toBe(true);
        // (A layer that ends it at once on the first turn, a shared account whose keys this device holds: the same.)
        expect(mustApprove(top, { shown: [], pageUp: false, approved: false })).toBe(true);
    });
    it("is not due where a layer's own page was shown: an earlier layer's, or the one that answers the keys", () => {
        expect(mustApprove(unwound, { shown: [0], pageUp: false, approved: false })).toBe(false);
        expect(mustApprove(unwound, { shown: [], pageUp: true, approved: false })).toBe(false);
    });
    it("is not asked twice of one send, and never of a send that is not in a role", () => {
        expect(mustApprove(unwound, { shown: [], pageUp: false, approved: true })).toBe(false);
        expect(mustApprove({ order: ["alice"], at: 0, handed: [asked] }, { shown: [], pageUp: false, approved: false })).toBe(false);
    });
    it("no key is asked for before “Approve”, and none at all after anything else", async () => {
        const done: string[] = [];
        let press: (yes: boolean) => void = () => undefined;
        const going = keysAfterApproval(true, () => new Promise<boolean>((answer) => (done.push("sheet"), (press = answer))), () => (done.push("keys"), Promise.resolve(["k1"])));
        await Promise.resolve();
        await Promise.resolve();
        expect(done).toEqual(["sheet"]);
        press(true);
        expect(await going).toEqual({ approved: true, keys: ["k1"] });
        expect(done).toEqual(["sheet", "keys"]);
        // (Cancel, or an answer that is no yes.)
        let keys = 0;
        expect(await keysAfterApproval(true, () => Promise.resolve(false), () => (keys++, Promise.resolve([])))).toEqual({ approved: false });
        expect(await keysAfterApproval(true, () => Promise.resolve(undefined as unknown as boolean), () => (keys++, Promise.resolve([])))).toEqual({ approved: false });
        expect(keys).toBe(0);
    });
    it("where it is not due the person is not asked, and the keys are", async () => {
        let sheets = 0;
        expect(await keysAfterApproval(false, () => (sheets++, Promise.resolve(false)), () => Promise.resolve(["k1"]))).toEqual({ approved: true, keys: ["k1"] });
        expect(sheets).toBe(0);
    });
    it("the sheet lists WHAT THE APP ASKED FOR, every action in order, never what a layer made of it", () => {
        const sheet = approvalOf(unwound, name);
        expect(sheet.title).toBe("As shop-2026");
        expect(sheet.actions.map((a) => a.line)).toEqual(["profiles · setProfile", "tokens · credit"]);
        expect(sheet.actions.map((a) => a.line).join(" ")).not.toContain("propose");
        expect([sheet.approve, sheet.cancel]).toEqual(["Approve", "Cancel"]);
        // (The same list where the account in use itself sends it.)
        expect(approvalOf(top, name).actions.map((a) => a.line)).toEqual(["profiles · setProfile", "tokens · credit"]);
    });
    it("the sheet says WHO SENDS the transaction that “Approve” signs: the account in use, or the person for it", () => {
        const names = (account: string) => (account === "shop-2026" ? "The Shop" : account);
        expect(approvalOf(top, names).sender).toBe("Sent by The Shop");
        expect(approvalOf(unwound, names).sender).toBe("Sent by you, for The Shop");
        const kiosk: Entered = { account: "kiosk-777", name: "kiosk-777", level: "approve" };
        const middle = relayOn(relayStart("alice", [shop, kiosk], asked) as Relay, [act("auth-multi", "propose", "aa")]) as Relay;
        expect(approvalOf(middle, names).sender).toBe("Sent by The Shop, for kiosk-777");
        // (DRAWN in the sheet's body, the one place the window makes it: approvals.ts `approvalBody`.)
        const drawn = (tag: string, attrs: Record<string, string> = {}, ...kids: unknown[]) => ({ tag, attrs, kids });
        expect(approvalBody(drawn as unknown as Parameters<typeof approvalBody>[0], approvalOf(unwound, names))[0]).toEqual({ tag: "p", attrs: { class: "said", id: "ask-approve-sender" }, kids: ["Sent by you, for The Shop"] });
    });
    it("an argument is behind Details: its size, and its bytes up to a bound", () => {
        const long = "ab".repeat(MAX_SHOWN_BYTES + 10);
        const sheet = approvalOf(relayStart("alice", [shop], [act("a", "one", "01"), act("a", "none", ""), act("a", "long", long), { ...act("a", "odd"), data: { not: "hex" } }]) as Relay, name);
        expect(sheet.actions.map((a) => a.details)).toEqual(["1 byte: 01", "Nothing more is sent with it", `${MAX_SHOWN_BYTES + 10} bytes: ${"ab".repeat(MAX_SHOWN_BYTES)}…`, "Its contents cannot be shown"]);
        // (Nothing of an argument is on the line in front.)
        expect(sheet.actions[2].line).toBe("a · long");
    });
    it("the dock's send path asks the vault only through that gate, and takes only the person's own press", () => {
        expect(main).toMatch(/const went = await keysAfterApproval\(\s*mustApprove\(relay, \{ shown: mine\.shown \?\? \[\], pageUp: !!mine\.pageUp, approved: !!mine\.approved \}\),/);
        // (The one place the vault is asked which keys it holds in a send: the gate's last argument.)
        expect(main.match(/roles\.vaultHolds\(/g)).toHaveLength(1);
        expect(main).toMatch(/\(\) => roles\.vaultHolds\(answer\.keys, account, person, turn\),\s*\);\s*delete mine\.approval;\s*if \(!still\(\) \|\| !went\.approved\) return;/);
        // (And nothing is sent before it: the one send is after the gate, in the same function.)
        expect(main.indexOf("const went = await keysAfterApproval(")).toBeLessThan(main.indexOf("return void roles.sign("));
        expect(main.indexOf("const went = await keysAfterApproval(")).toBeGreaterThan(0);
        expect(main).toMatch(/case "role-approve":\s*(?:\/\/[^\n]*\n\s*)*return void \(event\.isTrusted === true && asking\?\.approval\?\.answer\(true\)\);/);
        expect(main).toContain("mine.approval = { sheet: approvalOf(relay, roles.nameOf), answer };");
    });
});

describe("2. sent or proposed, asked after the send", () => {
    const says = (states: Record<string, WorkingState | undefined>) => {
        const heard: [string, string][] = [];
        return { heard, ask: (account: string, action: Action) => (heard.push([account, `${action.service}.${action.method}`]), Promise.resolve(states[account])) };
    };
    it("the layer above the one that sent keeps nothing waiting (its proposal needed no more approvals): “sent”", async () => {
        const { heard, ask } = says({ "shop-2026": "none" });
        expect(await relayAnswerAsked(unwound, ask)).toBe("sent");
        // (Asked of the layer above the one that signed, about the first action IT was handed.)
        expect(heard).toEqual([["shop-2026", "profiles.setProfile"]]);
    });
    it("each of the hook's four words is read as what it means: ran, waits, or neither", async () => {
        expect((["none", "sent", "deciding", "declined", undefined] as const).map(ranOrWaits)).toEqual(["ran", "ran", "waits", undefined, undefined]);
        // (A shared account whose proposal ran at once says `sent`: the app is told "sent".)
        expect(await relayAnswerAsked(unwound, says({ "shop-2026": "sent" }).ask)).toBe("sent");
        expect(await relayAnswerAsked(unwound, says({ "shop-2026": "deciding" }).ask)).toBe("proposed");
        // (`declined` says nothing of this send: by position.)
        expect(await relayAnswerAsked(unwound, says({ "shop-2026": "declined" }).ask)).toBe("proposed");
    });
    it("every layer above the signer is asked: one that waits under an owned account is still a proposal", async () => {
        const kiosk: Entered = { account: "kiosk-777", name: "kiosk-777", level: "approve", ownedBy: "acme" };
        const acme: Entered = { account: "acme", name: "Acme", level: "approve" };
        const deep = relayOn(relayOn(relayStart("alice", [acme, kiosk], asked) as Relay, [act("auth-multi", "propose")]) as Relay, [act("auth-multi", "propose")]) as Relay;
        expect(await relayAnswerAsked(deep, says({ "kiosk-777": "none", acme: "deciding" }).ask)).toBe("proposed");
        expect(await relayAnswerAsked(deep, says({ "kiosk-777": "none", acme: "none" }).ask)).toBe("sent");
        expect(await relayAnswerAsked(deep, says({ "kiosk-777": "none", acme: "sent" }).ask)).toBe("sent");
        // (One that waits is a proposal, whatever a layer that could not be asked would have said.)
        expect(await relayAnswerAsked(deep, says({ acme: "deciding" }).ask)).toBe("proposed");
    });
    it("where it cannot be asked, or the asking fails: by position, as before", async () => {
        expect(await relayAnswerAsked(unwound, says({}).ask)).toBe("proposed");
        expect(await relayAnswerAsked(unwound, () => Promise.reject(new Error("no")))).toBe("proposed");
    });
    it("the account in use itself sent what its app asked for: “sent”, and nobody is asked", async () => {
        const { heard, ask } = says({ "shop-2026": "deciding" });
        expect(await relayAnswerAsked(top, ask)).toBe("sent");
        expect(heard).toEqual([]);
    });
    it("the hook asks the account's own auth plugin through the supervisor's frame, and only one of its four words is an answer", async () => {
        const sent: unknown[] = [];
        let reply: unknown = { service: "auth-delg", state: "none", headline: "", link: null };
        connectRolesSend((action, payload) => (sent.push([action, payload]), reply instanceof Error ? Promise.reject(reply) : Promise.resolve(reply)));
        expect(await roles.workingState("shop-2026", { sender: "shop-2026", service: "profiles", method: "setProfile", data: "01" })).toBe("none");
        expect(sent).toEqual([["roles-working", { account: "shop-2026", actions: [{ sender: "shop-2026", service: "profiles", method: "setProfile", data: "01" }] }]]);
        reply = { service: "auth-multi", state: "deciding", headline: "1 of 2 approved", link: "/?proposal=4" };
        expect(await roles.workingState("acme", act("a", "b"))).toBe("deciding");
        expect(await roles.workingOn("acme", act("a", "b"))).toEqual({ state: "waiting", line: "1 of 2 approved", link: { app: "auth-multi", path: "/?proposal=4" } });
        // (Could not be asked: null, a word that is none of the four, a failure. Never “none”.)
        for (const bad of [null, { service: "auth-multi", state: "maybe" }, { state: "none" }, new Error("only the dock")]) {
            reply = bad;
            expect(await roles.workingState("acme", act("a", "b"))).toBeUndefined();
        }
        // (A service that keeps nothing waiting has no line for a page that asks.)
        reply = { service: "auth-delg", state: "none", headline: "", link: null };
        expect(await roles.workingOn("shop-2026", act("a", "b"))).toBeUndefined();
    });
    it("the dock answers the app with what was asked after the send", () => {
        expect(main).toMatch(/const result = await relayAnswerAsked\(relay, roles\.workingState\)\.catch\(\(\) => relayAnswer\(relay\)\);/);
        expect(main).toContain("mine.roleSend.reply({ result });");
        expect(main).toContain('if (result === "proposed") roleNote("proposed"');
    });
});

describe("3. a person's own owned account is marked owned", () => {
    it("from the row's own word, with no `via`: owned by the account it was asked for", () => {
        expect(enteredFrom({ account: "shop-2026", level: "approve", owned: true }, "alice", "shop-2026")).toEqual({ account: "shop-2026", name: "shop-2026", level: "approve", ownedBy: "alice" });
        expect(enteredFrom({ account: "payroll", level: "approve", owned: true, via: "acme" }, "acme", "Payroll").ownedBy).toBe("acme");
    });
    it("a shared account is not: reached through another or not", () => {
        expect(enteredFrom({ account: "acme", level: "propose", owned: false }, "alice", "Acme")).toEqual({ account: "acme", name: "Acme", level: "propose" });
        expect("ownedBy" in enteredFrom({ account: "union", level: "approve", owned: false, via: "acme" }, "acme", "Union")).toBe(false);
    });
    it("the dock steps into a role by that rule", () => {
        expect(main).toContain("const next = entered(as, rolePath, enteredFrom(fresh, of, roles.nameOf(account)));");
        expect(entered("alice", [], enteredFrom({ account: "shop-2026", level: "approve", owned: true }, "alice", "shop-2026"))).toEqual([shop]);
    });
});

describe("4. an owned account's row", () => {
    it("says whose it is and no level", () => {
        expect(roleRowWords({ name: "shop-2026", level: "approve", public: false, owned: true }, "", 0)).toEqual({ name: "shop-2026", small: "Owned by you", level: "", waits: "" });
        expect(roleRowWords({ name: "Payroll", level: "approve", public: false, owned: true, via: "acme" }, "Acme", 0)).toEqual({ name: "Payroll", small: "Owned by Acme", level: "", waits: "" });
    });
    it("a shared account's row is as it was", () => {
        expect(roleRowWords({ name: "Acme", level: "approve", public: false, owned: false }, "", 1)).toEqual({ name: "Acme", small: "as yourself", level: "Approve", waits: "1 waiting" });
        expect(roleRowWords({ name: "Union", level: "propose", public: false, owned: false, via: "acme" }, "Acme", 0)).toMatchObject({ small: "via Acme", level: "Propose" });
    });
    it("a screen reader is told the same, and never an empty level", () => {
        expect(roleRowLabel(roleRowWords({ name: "shop-2026", level: "approve", public: false, owned: true }, "", 0))).toBe("Act as shop-2026: Owned by you");
        expect(roleRowLabel(roleRowWords({ name: "Acme", level: "approve", public: false, owned: false }, "", 2))).toBe("Act as Acme: Approve, 2 waiting");
    });
    it("no chip is drawn where there is no level", () => {
        expect(main).toContain("...(words.level ? [el(\"span\", { class: `lvl ${r.level}` }, words.level)] : []),");
    });
});

describe("5. a list that was cut off, and the order of the rows", () => {
    const row = (account: string, owned: boolean, more?: boolean) => ({ account, owned, ...(more ? { more } : {}) });
    it("the registry's rows first, as given; the owned accounts after, by name", () => {
        const listed = rowsListed([row("zeta-team", false), row("pear-9", true), row("acme", false), row("apple-7", true)]);
        expect(listed.rows.map((r) => r.account)).toEqual(["zeta-team", "acme", "apple-7", "pear-9"]);
        expect(listed.more).toBe(false);
        // (By the name a person reads, where an account has one.)
        expect(rowsListed([row("b-1", true), row("a-1", true)], (a) => (a === "b-1" ? "Aardvark" : "Zebra")).rows.map((r) => r.account)).toEqual(["b-1", "a-1"]);
    });
    it("`more` on the last row says the list was cut off, in a plain line; on no other row, and never of an empty list", () => {
        expect(rowsListed([row("acme", false), row("pear-9", true, true)]).more).toBe(true);
        expect(rowsListed([row("pear-9", true, true), row("acme", false)]).more).toBe(false);
        expect(rowsListed([]).more).toBe(false);
        expect(MORE_WORDS).toBe("More accounts are not shown");
        expect(main).toContain('...(listed.more ? [el("p", { class: "said", id: "roles-more" }, MORE_WORDS)] : []),');
    });
    it("the registry's `more` is read from its last row, whichever account that row is of", async () => {
        const base = { auth_service: "auth-delg", level: "approve", owned: true };
        connectRoles(registry(async () => [{ account: "union", auth_service: "auth-multi", level: "approve" }, { ...base, account: "shop-2026" }, { ...base, account: "kiosk-777", via: "shop-2026", more: true }]), () => "alice");
        const rows = await roles.rolesOf("alice");
        expect(rows.map((r) => [r.account, r.more])).toEqual([["union", undefined], ["shop-2026", true]]);
        // (Not cut off: no row says so. A `more` that is not on the last row is not the registry's word.)
        connectRoles(registry(async () => [{ ...base, account: "shop-2026", more: true }, { ...base, account: "pear-9" }]), () => "alice");
        expect((await roles.rolesOf("alice")).some((r) => r.more)).toBe(false);
        connectRoles(registry(async () => [{ ...base, account: "shop-2026", more: null }]), () => "alice");
        expect((await roles.rolesOf("alice"))[0].more).toBeUndefined();
    });
});

// A SHARED ACCOUNT WHERE ONE MEMBER'S APPROVAL IS ENOUGH (gofractally/psibase#3031): its service answers that member's
// own key, and the dock sends as the account, as it does for an account the person owns. Nothing here asks whether the
// account is owned.
describe("6. a shared account that takes one member's approval is sent as the account, in one press", () => {
    // (Entered as any shared account is: a member who approves; not owned by anybody.)
    const acme: Entered = { account: "acme", name: "Acme", level: "approve" };
    const asAcme = relayStart("alice", [acme], asked) as Relay;
    const byAcme = asked.map((a) => ({ ...a, sender: "acme" }));
    it("ONE send, every action sent by the account as its app asked for it; the one press is the dock's own sheet, which says the account sends and speaks of no proposal", () => {
        expect(relaySend(asAcme)).toEqual({ account: "acme", actions: byAcme });
        // (No layer showed a page: the dock's own sheet is due, once.)
        expect(mustApprove(asAcme, { shown: [], pageUp: false, approved: false })).toBe(true);
        expect(mustApprove(asAcme, { shown: [], pageUp: false, approved: true })).toBe(false);
        const sheet = approvalOf(asAcme, (account) => (account === "acme" ? "Acme" : account));
        expect([sheet.title, sheet.sender, sheet.says]).toEqual(["As Acme", "Sent by Acme", "Approve signs the actions below on this device."]);
    });
    it("the key that counts is the member's own sign-in key, as the member's own service says it; another member's key signs nothing", async () => {
        const own = { service: "auth-sig", answer: { kind: "keys", keys: [{ service: "verify-sig", data: "aa" }], needed: 1 } };
        connectRolesSend(() => Promise.resolve(own));
        const mine = await roles.vaultHolds(["verify-sig:aa"], "acme", "alice", byAcme);
        expect(keysToSign({ keys: ["verify-sig:aa"], needed: 1 }, mine)).toEqual(["verify-sig:aa"]);
        // (The account's service answered ANOTHER member's key: not held, nothing is signed.)
        const others = await roles.vaultHolds(["verify-sig:bb"], "acme", "alice", byAcme);
        expect(keysToSign({ keys: ["verify-sig:bb"], needed: 1 }, others)).toBeUndefined();
    });
    it("the app is told “sent”, and nobody is asked afterwards whether anything waits: nothing can", async () => {
        const heard: string[] = [];
        expect(await relayAnswerAsked(asAcme, (account) => (heard.push(account), Promise.resolve("deciding" as WorkingState)))).toBe("sent");
        expect(heard).toEqual([]);
    });
    it("WHERE SEVERAL MUST APPROVE its service answers its own action for the person instead: the person sends that, and it is a proposal", () => {
        const proposed = relayOn(asAcme, [act("auth-multi", "propose", "ffee")]) as Relay;
        expect(relaySend(proposed)).toEqual({ account: "acme", actions: [{ sender: "alice", service: "auth-multi", method: "propose", data: "ffee" }] });
        expect(relayAnswer(proposed)).toBe("proposed");
    });
});

// A SEND AS THE ACCOUNT IN USE THAT WAS NOT SENT (gofractally/psibase#3031): the account pays for what is sent as it.
// The dock says why only where the supervisor's frame gave the failure the code for it; it reads nobody's words.
describe("7. a send in a role that was not sent", () => {
    const names = (account: string) => (account === "shop-2026" ? "The Shop" : account === "kiosk-777" ? "The Kiosk" : account);
    const dry = failureOf("roles: shop-2026 is out of fuel", OUT_OF_FUEL, "not said");
    it("OUT OF FUEL, by the frame's code: the dock's plain line says the account that sent it is out of fuel", () => {
        expect(notSentWords(dry, "shop-2026", "shop-2026", names)).toBe("It was not sent: The Shop is out of fuel");
        // (Where an account between sent for the account in use, the one that pays is the one that sent.)
        expect(notSentWords(dry, "kiosk-777", "shop-2026", names)).toBe("It was not sent: The Shop is out of fuel");
    });
    it("ANY OTHER FAILURE: that it was not sent as the account, and no more. The node's words, or words like the code's, with no code are no mark", () => {
        const others = [
            new Error("shop-2026 has insufficient resource balance"),
            new Error("roles: shop-2026 is out of fuel"),
            new Error("out-of-fuel: shop-2026 is out of fuel"),
            new Error("out-of-fuel"),
            failureOf("shop-2026 is out of fuel", "refused", "not said"),
            failureOf("out-of-fuel", "unread", "not said"),
            failureOf("x", "out-of-fuel ", "not said"),
            Object.assign(new Error("x"), { code: 7 }),
            "out-of-fuel",
            undefined,
            null,
        ];
        for (const failure of others) expect(notSentWords(failure, "shop-2026", "shop-2026", names), String((failure as Error)?.message ?? failure)).toBe("It was not sent as The Shop");
    });
    it("the hook gives the frame's failure on as it came, its code with it, and the window's title is that line", async () => {
        connectRolesSend(() => Promise.reject(dry));
        const failed = await roles.sign("alice", asShop, ["verify-sig:aa"], "shop-2026").then(
            () => undefined,
            (e: unknown) => e,
        );
        expect(refusedPlainly(notSentWords(failed, "shop-2026", "shop-2026", names))).toEqual({ title: "It was not sent: The Shop is out of fuel", told: "It was not sent: The Shop is out of fuel" });
    });
});

// A SERVICE'S NAME IS HELD TO AN APP'S, BY THE TREE'S SHARED RULE (gofractally/psibase#2845).
describe("the service that answered working-on, by the tree's shared rule for an app's name (#2845)", () => {
    const said = (service: unknown) => ({ service, state: "deciding", headline: "1 of 2 approved", link: "/?proposal=4" });
    it("what is no service's name was taken for the service (a hyphen at its end, two together), and a page was sent to it: with it, a digit first, more than 24 characters, none or what is not text, it could not be asked", async () => {
        for (const service of ["auth-", "auth--multi", "4auth", "a".repeat(25), "", null]) {
            connectRolesSend(() => Promise.resolve(said(service)));
            expect({ state: await roles.workingState("acme", act("a", "b")), on: await roles.workingOn("acme", act("a", "b")) }, String(service)).toEqual({ state: undefined, on: undefined });
        }
        const longest = "abcdefghijklmnopqrstuvwx";
        connectRolesSend(() => Promise.resolve(said(longest)));
        expect(await roles.workingOn("acme", act("a", "b"))).toEqual({ state: "waiting", line: "1 of 2 approved", link: { app: longest, path: "/?proposal=4" } });
    });
});
