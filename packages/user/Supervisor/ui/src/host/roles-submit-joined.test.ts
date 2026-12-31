// A TRANSACTION SEVERAL APPS' PLUGINS BUILT, SENT WHILE A ROLE IS IN USE (roles-handed.ts; roles-submit.ts hands it on).
// What the dock is handed: the actions the door passed and no other, each with the app whose plugin added it, and
// the list of the apps that added. One thing is held by each test; the fault it holds off is named over it.
import { describe, expect, it } from "vitest";

import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { methodName } from "../method-number";
import { type Checked, type ConsentStores, type HostTransaction, checkSubmit } from "./consent";
import { NOT_SPELLED, NOT_THE_CHECKED, forDock, handedInRole, passedBy, sendOfWire, wireOfSend } from "./roles-handed";
import { ROLES_SUBMIT, type RoleDoors, submitInRole, whyNotHanded } from "./roles-submit";
import { accountNumber, actionsOf, methodNumber, packTransaction, sentBy } from "./transaction";
import { byNumber, named, pageNamed } from "../test/named";

const bytes = (...b: number[]) => new Uint8Array(b);
const act = (service: string, method: string, ...data: number[]) => ({ service, method, data: bytes(...data) });
/** A page of `files` publishes, and Accounts' plugin added the entry (setcode's action is its front's: Accounts'). */
const publish = () => [act("files", "publish", 1, 2), act("setcode", "setEntry", 3)];
/** Accounts' plugin said the person allowed its action now, AS THE DOCK'S WIRE SAYS IT: the app by name, how by its word. */
const ACCOUNTS = [{ service: "accounts", how: "once" }];
/** The same AS THE FRAME HOLDS IT: the app by number, how as the library numbers it (1 once, 2 standing). */
const ACCOUNTS_HELD = [{ service: accountNumber("accounts")!, how: 1 }];
const passed = () => true;
const sent = (t: Parameters<typeof handedInRole>[0], page = "files", door: Parameters<typeof handedInRole>[2] = passed) => handedInRole(t, page, door);
const handed = (t: Parameters<typeof handedInRole>[0], page = "files") => {
    const got = sent(t, page);
    if ("no" in got) throw new Error(`not handed: ${got.no}`);
    return got;
};
/** The door's answer for `actions` sent by `user`: the checked actions, as the check reads them from the bytes. */
const checkedFor = (actions: ReturnType<typeof publish>, user: string) => ({ branch: "joined", actions: actionsOf(packTransaction(named(actions.map((a) => ({ sender: user, ...a }))))), evidence: [] }) as unknown as Checked;

describe("a transaction several apps' plugins built, in a role: what the dock is handed", () => {
    // THE FAULT: such a transaction is refused whole, as it was (publishing an app account's pages from a developer's seat).
    it("is handed over", () => {
        expect("no" in sent({ actions: publish(), joined: ACCOUNTS })).toBe(false);
    });
    // THE FAULT: an action is named by its service where that service names a front, and the sheet says "Added by setcode".
    it("each action says whose plugin added it, a fronted service's as its front", () => {
        expect(handed({ actions: publish(), joined: ACCOUNTS }).actions.map((a) => a.by)).toEqual(["files", "accounts"]);
    });
    // THE FAULT: a choice the person told the adding app to remember is refused (or its word dropped on the way).
    it("a choice the adding app remembered is handed like one given now, and how it was allowed rides with the list", () => {
        expect(handed({ actions: publish(), joined: [{ service: "accounts", how: "standing" }] }).joined).toEqual([{ service: "accounts", how: "standing" }]);
    });
    // THE FAULT: what the door did not pass is handed to the dock.
    it("what the door did not pass is not handed", () => {
        expect(sent({ actions: publish(), joined: ACCOUNTS }, "files", () => false)).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the door is asked about the request's own bytes, which are then changed before they are handed on.
    it("the door is asked about the very copy that is handed", () => {
        const t = { actions: publish(), joined: ACCOUNTS };
        let asked: readonly { data: Uint8Array }[] = [];
        const got = handedInRole(t, "files", (actions) => ((asked = actions), true));
        t.actions[1].data[0] = 9;
        expect("no" in got ? [] : [asked[1].data[0], got.actions[1].data[0]]).toEqual([3, 3]);
    });
    // THE FAULT: an action of an app that neither is the page's nor said it added one goes to the dock.
    it("an action of an app that is neither the page's nor on the list is not handed", () => {
        expect(sent({ actions: [...publish(), act("tokens", "credit", 5)], joined: ACCOUNTS })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the list names an app that added nothing, and the dock shows it as having added.
    it("a list that names an app with no action is not handed", () => {
        expect(sent({ actions: publish(), joined: [...ACCOUNTS, { service: "tokens", how: "once" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the page's own app is listed as having added to its own send.
    it("a list that names the page's own app is not handed", () => {
        expect(sent({ actions: publish(), joined: [...ACCOUNTS, { service: "files", how: "once" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: a list whose entry is not a name and a word is passed on as it came.
    it("a list that cannot be read is not handed", () => {
        expect(sent({ actions: publish(), joined: [{ service: "accounts" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: one app is listed twice, and the dock counts two that added.
    it("a list that names an app twice is not handed", () => {
        expect(sent({ actions: publish(), joined: [...ACCOUNTS, { service: "accounts", how: "standing" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: actions in front of a send are left out of what is handed by a count the send carries (a rule of
    // their own), and the dock's sheet shows less than the door was asked about.
    it("two actions of other services in front are judged as any action is: nothing is handed, a count on the send or none", () => {
        const led = { actions: [act("ledger", "transfer", 7), act("meter", "refill"), ...publish()], joined: ACCOUNTS };
        const marked = { ...led, fuel: 2 } as Parameters<typeof handedInRole>[0];
        expect([sent(led), sent(marked)]).toEqual([{ no: NOT_THE_CHECKED }, { no: NOT_THE_CHECKED }]);
    });
    // THE FAULT: evidence rides a role's send because other apps' actions are now let through.
    it("with evidence attached nothing is handed, whoever else added an action", () => {
        expect(sent({ actions: publish(), joined: ACCOUNTS, evidence: [{}] })).toEqual({ no: "a transaction with evidence attached cannot be sent in a role" });
    });
    // THE FAULT: what another app's plugin built under its own kept permission is refused in a role, where it was handed before.
    it("what another app's plugin built under its own permission is handed, as that app's", () => {
        expect(handed({ actions: [act("tokens", "credit", 5)], under: "tokens" }, "wallet").actions.map((a) => a.by)).toEqual(["tokens"]);
    });
    // THE FAULT: the app under whose permission it goes is not said to have added, and the dock takes its actions for the page's app's own.
    it("the app under whose own permission it was built is on the list, as one whose choice was kept", () => {
        expect(handed({ actions: [act("tokens", "credit", 5)], under: "tokens" }, "wallet").joined).toEqual([{ service: "tokens", how: "standing" }]);
    });
    // `under` NAMING THE PAGE'S OWN APP is the shape of a send no page asked for (a background send). While a role is in
    // use it does not come here: the frame refuses it before the door, and without its mark the door refuses it (below).
    // THE FAULT: it is taken for the app's own send and handed to the dock, and what nobody asked for is unwound in a role.
    it("a send under the page's own app's kept permission is not handed, whatever the door is said to have answered", () => {
        expect(sent({ actions: [act("ex", "cancel", 1)], under: "ex" }, "ex")).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: an app's own send, which no other app added to, is given a list.
    it("an app's own send names no app that added", () => {
        expect(handed({ actions: [act("files", "publish", 1)] }).joined).toEqual([]);
    });
    it("other apps' actions are no reason by themselves not to hand over", () => {
        expect(whyNotHanded({ joined: ACCOUNTS })).toBeUndefined();
    });
});

describe("what the door passed, compared where a role's send is handed on (passedBy)", () => {
    it("the actions the door checked, sent by the person, are the ones", () => {
        expect(passedBy(checkedFor(publish(), "alice"), "alice")(publish())).toBe(true);
    });
    // THE FAULT: only the count, or only the first action, is compared.
    it("one byte of a later action changed: not the ones", () => {
        expect(passedBy(checkedFor(publish(), "alice"), "alice")([publish()[0], act("setcode", "setEntry", 4)])).toBe(false);
    });
    // THE FAULT: an action added after the check goes with the rest.
    it("an action more than was checked: not the ones", () => {
        expect(passedBy(checkedFor(publish(), "alice"), "alice")([...publish(), act("tokens", "credit", 5)])).toBe(false);
    });
    // THE FAULT: the comparison is made for another sender than the door checked for.
    it("checked for another person: not the ones", () => {
        expect(passedBy(checkedFor(publish(), "bob"), "alice")(publish())).toBe(false);
    });
    // THE FAULT: with no answer of the door's at hand, the send is taken as passed.
    it("no answer of the door's: nothing passed", () => {
        expect(passedBy(undefined, "alice")(publish())).toBe(false);
    });
});

describe("what the dock is asked with, for the account the plugin that made the send was told (forDock)", () => {
    // (The send as the host holds it: each action's service and method, and each joined service, by number.)
    const t = () => ({ actions: publish().map(byNumber), joined: ACCOUNTS_HELD });
    // THE FAULT: what a plugin made with no role told is handed to the dock, to be unwound as a role's.
    it("a plugin told no role: the dock is asked with nothing", () => {
        expect(forDock(t(), "files", "alice", undefined, checkedFor(publish(), "alice")).actions).toEqual([]);
    });
    // THE FAULT: with no answer of the door's at hand the send is handed all the same.
    it("told a role, with no answer of the door's: nothing is handed, and why", () => {
        expect(forDock(t(), "files", "alice", "team", undefined)).toEqual({ no: NOT_THE_CHECKED, actions: [], joined: [] });
    });
    // THE FAULT: the door's answer is at hand and is not compared: what it answered for other bytes is handed.
    it("told a role, and the door answered for other bytes: nothing is handed, and why", () => {
        expect(forDock(t(), "files", "alice", "team", checkedFor([publish()[0], act("setcode", "setEntry", 4)], "alice"))).toEqual({ no: NOT_THE_CHECKED, actions: [], joined: [] });
    });
    // THE FAULT: what the door passed for this person is refused in a role, or compared as another's.
    it("told a role, with the door's answer for these bytes: they are handed, each with who added it", () => {
        expect(forDock(t(), "files", "alice", "team", checkedFor(publish(), "alice")).actions.map((a) => a.by)).toEqual(["files", "accounts"]);
    });
    // THE FAULT: how a service joined goes to the dock as the library's number (1, 2), or the service as its number's
    // digits: the dock reads a name and one of the two words, and holds the actions to neither.
    it("the list is handed in the wire's form: each service by the name its number spells, how by its word", () => {
        expect(forDock(t(), "files", "alice", "team", checkedFor(publish(), "alice")).joined).toEqual(ACCOUNTS);
        const kept = { actions: publish().map(byNumber), joined: [{ service: accountNumber("accounts")!, how: 2 }] };
        expect(forDock(kept, "files", "alice", "team", checkedFor(publish(), "alice")).joined).toEqual([{ service: "accounts", how: "standing" }]);
    });
});

// NUMBERS AND THE WIRE (roles-handed.ts `wireOfSend`, `sendOfWire`). The frame holds an action by its two numbers; the
// dock is handed names, which are the texts the numbers spell, and hands names back.
describe("in a role an action crosses to the dock by the names its numbers spell, and comes back as the same numbers", () => {
    const n = (name: string) => accountNumber(name)!;
    /** A send of one action, as the frame holds it. */
    const one = (service: bigint, method: bigint) => ({ actions: [{ service, method, data: bytes(1, 2) }] });
    /** The door's answer for that very send, as alice's: nothing below is refused for what the door checked. */
    const doorFor = (t: ReturnType<typeof one>) => ({ branch: "own", actions: actionsOf(packTransaction(sentBy("alice", t.actions))), evidence: [] }) as unknown as Checked;
    const inRole = (t: ReturnType<typeof one>) => forDock(t, "files", "alice", "team", doorFor(t));
    /** Numbers that spell no name: a method and a service whose names a number cannot hold (so it is their hash), and an account's numbered sub-account. */
    const HASHED_METHOD = methodNumber("someVeryLongMethodNameThatHashes");
    const HASHED_SERVICE = n("a-very-long-account-name");
    const SUB_ACCOUNT = accountNumberFromString("files+255");
    const NOT_SENT = { no: "in a role an action is sent only when its service and its method have a spelled name", actions: [], joined: [] };
    const SENT = { no: undefined, actions: [{ service: "files", method: "publish", data: bytes(1, 2), by: "files" }], joined: [] };

    it("the numbers are of the kinds the cases say, by the tree's own codec", () => {
        expect([accountName(HASHED_SERVICE), methodName(HASHED_METHOD)]).toEqual([expect.stringMatching(/^#[a-z2-7]{13}$/), expect.stringMatching(/^#[a-z2-7]{13}$/)]);
        expect(accountName(SUB_ACCOUNT)).toBe("files+255");
    });
    // THE FAULT: a name some plugin wrote is kept beside the number and handed on with its capitals; or the number goes as digits.
    it("a spelled service and method go as their names, a method's in small letters", () => {
        const wire = wireOfSend({ actions: publish().map(byNumber) });
        expect("no" in wire ? wire : wire.actions.map((a) => [a.service, a.method, [...a.data]])).toEqual([
            ["files", "publish", [1, 2]],
            ["setcode", "setentry", [3]],
        ]);
    });
    // THE FAULT: what the dock hands back is numbered another way than what went, and the door's answer is for other bytes.
    it("and what went comes back as the same numbers", () => {
        const sent = publish().map(byNumber);
        const wire = wireOfSend({ actions: sent });
        expect("no" in wire ? wire : sendOfWire(wire.actions)).toEqual(sent);
    });
    // THE FAULT: a method whose number spells no name is handed to the dock as `#` and thirteen letters, for the person to approve.
    it("A METHOD whose number spells no name: refused in words, and nothing is handed", () => {
        expect(inRole(one(n("files"), HASHED_METHOD))).toEqual(NOT_SENT);
    });
    // THE FAULT: the same of a service: its `#` text is handed over, or the send fails with no words of this host's.
    it("A SERVICE whose number spells no name: refused in words, and nothing is handed", () => {
        expect(inRole(one(HASHED_SERVICE, methodNumber("publish")))).toEqual(NOT_SENT);
    });
    // THE FAULT: a sub-account's text (`files+255`) is handed over as if it were a name, which nothing numbers back.
    it("A SERVICE that is an account's numbered sub-account: refused in the same words", () => {
        expect(inRole(one(SUB_ACCOUNT, methodNumber("publish")))).toEqual(NOT_SENT);
    });
    // THE FAULT: the refusal takes every send in a role with it.
    it("the same send with a spelled service and method is handed", () => {
        expect(inRole(one(n("files"), methodNumber("publish")))).toEqual(SENT);
    });
    // THE FAULT: the refusal is said and the action is posted to the dock all the same.
    it("nothing with `#` reaches the dock: it is asked with no action", () => {
        const posted: unknown[] = [];
        const hand = inRole(one(n("files"), HASHED_METHOD));
        void submitInRole({ post: (m) => void posted.push(m), hear: () => () => undefined, timer: () => () => undefined }, "files", "alice", hand.actions, "team", hand.joined);
        expect([posted.length, JSON.stringify(posted).includes("#")]).toEqual([1, false]);
    });
    // THE FAULT: a send that is not a role's is refused for a name it never needs (it goes by its numbers, as ever).
    it("told no role, a send whose method spells no name is not refused here: the dock is asked with nothing, and no reason", () => {
        const t = one(n("files"), HASHED_METHOD);
        expect(forDock(t, "files", "alice", undefined, doorFor(t))).toEqual({ no: undefined, actions: [], joined: [] });
    });
    // THE FAULT: a name the dock hands back that the codec numbers nothing by is numbered as something (0, a hash) and sent.
    it("a name that comes back and is no account's, or no method's, is refused in the codec's words", () => {
        expect([sendOfWire([act("Not An App", "publish", 1)]), sendOfWire([act("files", "no way", 1)])]).toEqual([{ no: "not an account: Not An App" }, { no: "Invalid method name" }]);
    });
    // THE FAULT: `under` is handed on as its number or left behind, or how a service joined goes as the library's
    // number: the dock cannot name the app whose kept permission the send is under, or reads no word it knows.
    it("`under` and each joined service go as the names their numbers spell, and how a service joined as its word; a send with neither has neither", () => {
        const both = { actions: [], under: n("tokens"), joined: [{ service: n("accounts"), how: 1 }, { service: n("files"), how: 2 }] };
        expect(wireOfSend(both)).toEqual({ actions: [], under: "tokens", joined: [{ service: "accounts", how: "once" }, { service: "files", how: "standing" }] });
        expect(wireOfSend({ actions: [] })).toEqual({ actions: [] });
    });
    // THE FAULT: the `#` text of an `under` or of a joined service whose number spells no name is handed to the dock as an app's name.
    it("`under` or a joined service whose number spells no name (a hash, a numbered sub-account, the number of no account): refused in the same words", () => {
        for (const account of [HASHED_SERVICE, SUB_ACCOUNT, 0n]) {
            expect(wireOfSend({ actions: [], under: account }), `under ${account}`).toEqual({ no: NOT_SPELLED });
            expect(wireOfSend({ actions: [], joined: [{ service: account, how: 1 }] }), `joined ${account}`).toEqual({ no: NOT_SPELLED });
        }
    });
    // THE FAULT: a way of joining the library has no number for is given a word, or goes as no word at all; a name
    // where a number is held is taken for the account.
    it("what is no number where a number is held, and a way of joining that is neither 1 nor 2: not what the door passed", () => {
        for (const how of [0, 3, 1.5, "once", undefined, 1n]) expect(wireOfSend({ actions: [], joined: [{ service: n("accounts"), how }] }), String(how)).toEqual({ no: NOT_THE_CHECKED });
        expect(wireOfSend({ actions: [], joined: [{ service: "accounts", how: 1 }] })).toEqual({ no: NOT_THE_CHECKED });
        expect(wireOfSend({ actions: [], under: "tokens" as unknown as bigint })).toEqual({ no: NOT_THE_CHECKED });
    });
});

// THE FAULT'S SENTENCE (`NOT_THE_CHECKED`) IS ON NO ROAD THE DOOR PASSES: each kind of send the door passes for a
// page, with THE DOOR'S OWN ANSWER for it (consent.ts `checkSubmit`, nothing of this file's making), is handed over.
// (Where it IS reached, above: the bytes are not the door's, or the list does not fit the actions.)
describe("what the door itself passed is handed in a role, whichever way it passed", () => {
    const stores: ConsentStores = { enteredAs: async () => "alice" };
    const road = (page: string, actions: HostTransaction["actions"], more: Partial<HostTransaction> = {}): [string, HostTransaction] => [page, { actions, confirm: false, under: undefined, opener: page, ...more }];
    const roads: Record<string, [string, HostTransaction]> = {
        // THE FAULT: only a send other apps added to is handed, and an app's own is taken for one whose list is missing.
        "an app's own send": road("files", [act("files", "publish", 1)].map(byNumber)),
        // THE FAULT: what the door answers for a send other apps added to is not what the comparison expects.
        "another app's plugin added an action, allowed now": road("files", publish().map(byNumber), { joined: ACCOUNTS_HELD }),
        // THE FAULT: a choice the adding app kept is refused in a role (ruled out, 26 Dec: the dock's sheet is due either way).
        "another app's plugin added an action, allowed by a choice it kept": road("files", publish().map(byNumber), { joined: [{ service: accountNumber("accounts")!, how: 2 }] }),
        // THE FAULT: a send built under another app's own permission, which was handed before, is refused now.
        "built by another app's plugin under its own kept permission": road("wallet", [act("tokens", "credit", 5)].map(byNumber), { under: accountNumber("tokens"), opener: "tokens" }),
    };
    it.each(Object.entries(roads))("%s", async (_name, [page, t]) => {
        expect(forDock(t, page, "alice", "team", await checkSubmit(t, pageNamed(page), "alice", stores)).no).toBeUndefined();
    });
    // THE ONE ROAD THAT IS NOT ONE: `under` naming the page's own app (the broker says it for a plugin's own send that
    // its own view did not ask for). The door passes that shape as a background send only, which the frame refuses
    // while a role is in use (frame-background.test.ts). As a page's send the door refuses it, role or none.
    // THE FAULT: the door takes the page's own app for the keeper of a standing permission, and there is an answer to hand such a send over by.
    it("under the page's own app's kept permission: the door does not pass it as a page's send", async () => {
        const [page, t] = road("ex", [act("ex", "cancel", 1)].map(byNumber), { under: accountNumber("ex") });
        await expect(checkSubmit(t, pageNamed(page), "alice", stores)).rejects.toThrow("a standing permission is another app's");
    });
});

describe("the dock is asked with who added what", () => {
    const doors = () => {
        const posted: any[] = [];
        const d: RoleDoors = { post: (m) => void posted.push(m), hear: () => () => undefined, timer: () => () => undefined };
        return { d, posted };
    };
    const ask = (t: Parameters<typeof handedInRole>[0] = { actions: publish(), joined: ACCOUNTS }) => {
        const to = doors();
        const h = handed(t);
        void submitInRole(to.d, "files", "alice", h.actions, "team", h.joined);
        return to.posted[0];
    };
    // THE FAULT: the dock is not told whose plugin added an action, and shows every action as the app's own.
    it("each action goes with the app whose plugin added it", () => {
        expect(ask().joined.actions).toEqual([
            { service: "files", method: "publish", data: "0102", by: "files" },
            { service: "setcode", method: "setEntry", data: "03", by: "accounts" },
        ]);
    });
    // THE FAULT: the list is left behind, and the dock cannot hold the actions to it.
    it("the list of the apps that added goes with them", () => {
        expect(ask().joined.apps).toEqual(ACCOUNTS);
    });
    // THE FAULT: a dock's page that was loaded before it knew of added actions reads them as the app's own send, and
    // unwinds them by its old rule (a layer's page stands in for the dock's sheet).
    it("a send other apps added to is not handed where a dock that does not know of it reads an app's own send", () => {
        expect("actions" in ask()).toBe(false);
    });
    // THE FAULT: an app's own send is moved too, and a dock that does not know the new place takes no send in a role at all.
    it("an app's own send is handed where it always was, each action with the app", () => {
        expect(ask({ actions: [act("files", "publish", 1)] }).actions).toEqual([{ service: "files", method: "publish", data: "01", by: "files" }]);
    });
    // THE FAULT: an app's own send is given an empty list of apps that added, which a dock reads as a send other apps added to.
    it("an app's own send goes with no list", () => {
        expect("joined" in ask({ actions: [act("files", "publish", 1)] })).toBe(false);
    });
    it("it is still the one question, of the one kind", () => {
        expect(ask().type).toBe(ROLES_SUBMIT);
    });
});
