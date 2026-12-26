// A TRANSACTION SEVERAL APPS' PLUGINS BUILT, SENT WHILE A ROLE IS IN USE (roles-handed.ts; roles-submit.ts hands it on).
// What the dock is handed: the actions the door passed and no other, each with the app whose plugin added it, and
// the list of the apps that added. One thing is held by each test; the fault it holds off is named over it.
import { describe, expect, it } from "vitest";

import { type Checked, type ConsentStores, type HostTransaction, checkSubmit } from "./consent";
import { NOT_THE_CHECKED, forDock, handedInRole, passedBy } from "./roles-handed";
import { ROLES_SUBMIT, type RoleDoors, submitInRole, whyNotHanded } from "./roles-submit";
import { actionsOf, packTransaction } from "./transaction";

const bytes = (...b: number[]) => new Uint8Array(b);
const act = (service: string, method: string, ...data: number[]) => ({ service, method, data: bytes(...data) });
/** A page of `files` publishes, and Accounts' plugin added the entry (setcode's action is its front's: Accounts'). */
const publish = () => [act("files", "publish", 1, 2), act("setcode", "setEntry", 3)];
const ACCOUNTS = [{ service: "accounts", how: "once" }];
const passed = () => true;
const sent = (t: Parameters<typeof handedInRole>[0], page = "files", door: Parameters<typeof handedInRole>[2] = passed) => handedInRole(t, page, door);
const handed = (t: Parameters<typeof handedInRole>[0], page = "files") => {
    const got = sent(t, page);
    if ("no" in got) throw new Error(`not handed: ${got.no}`);
    return got;
};
/** The door's answer for `actions` sent by `user`: the checked actions, as the check reads them from the bytes. */
const checkedFor = (actions: ReturnType<typeof publish>, user: string) => ({ branch: "joined", actions: actionsOf(packTransaction(actions.map((a) => ({ sender: user, ...a })))), evidence: [] }) as unknown as Checked;

describe("a transaction several apps' plugins built, in a role: what the dock is handed", () => {
    // THE FAULT: such a transaction is refused whole, as it was (publishing an app account's pages from a developer's seat).
    it("is handed over", () => {
        expect("no" in sent({ actions: publish(), fuel: 0, joined: ACCOUNTS })).toBe(false);
    });
    // THE FAULT: an action is named by its service where that service names a front, and the sheet says "Added by setcode".
    it("each action says whose plugin added it, a fronted service's as its front", () => {
        expect(handed({ actions: publish(), fuel: 0, joined: ACCOUNTS }).actions.map((a) => a.by)).toEqual(["files", "accounts"]);
    });
    // THE FAULT: a choice the person told the adding app to remember is refused (or its word dropped on the way).
    it("a choice the adding app remembered is handed like one given now, and how it was allowed rides with the list", () => {
        expect(handed({ actions: publish(), fuel: 0, joined: [{ service: "accounts", how: "standing" }] }).joined).toEqual([{ service: "accounts", how: "standing" }]);
    });
    // THE FAULT: what the door did not pass is handed to the dock.
    it("what the door did not pass is not handed", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: ACCOUNTS }, "files", () => false)).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the door is asked about the request's own bytes, which are then changed before they are handed on.
    it("the door is asked about the very copy that is handed", () => {
        const t = { actions: publish(), fuel: 0, joined: ACCOUNTS };
        let asked: readonly { data: Uint8Array }[] = [];
        const got = handedInRole(t, "files", (actions) => ((asked = actions), true));
        t.actions[1].data[0] = 9;
        expect("no" in got ? [] : [asked[1].data[0], got.actions[1].data[0]]).toEqual([3, 3]);
    });
    // THE FAULT: an action of an app that neither is the page's nor said it added one goes to the dock.
    it("an action of an app that is neither the page's nor on the list is not handed", () => {
        expect(sent({ actions: [...publish(), act("tokens", "credit", 5)], fuel: 0, joined: ACCOUNTS })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the list names an app that added nothing, and the dock shows it as having added.
    it("a list that names an app with no action is not handed", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: [...ACCOUNTS, { service: "tokens", how: "once" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the page's own app is listed as having added to its own send.
    it("a list that names the page's own app is not handed", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: [...ACCOUNTS, { service: "files", how: "once" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: a list whose entry is not a name and a word is passed on as it came.
    it("a list that cannot be read is not handed", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: [{ service: "accounts" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: one app is listed twice, and the dock counts two that added.
    it("a list that names an app twice is not handed", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: [...ACCOUNTS, { service: "accounts", how: "standing" }] })).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: the person's own refill is unwound through the role.
    it("the fuel prefix is left out", () => {
        const fuel = [act("tokens", "transfer", 7), act("vserver", "refresh_res")];
        expect(handed({ actions: [...fuel, ...publish()], fuel: 2, joined: ACCOUNTS }).actions.map((a) => a.service)).toEqual(["files", "setcode"]);
    });
    // THE FAULT: evidence rides a role's send because other apps' actions are now let through.
    it("with evidence attached nothing is handed, whoever else added an action", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: ACCOUNTS, evidence: [{}] })).toEqual({ no: "a transaction with evidence attached cannot be sent in a role" });
    });
    // THE FAULT: the terminal page sends in a role because other apps' actions are now let through.
    it("from the terminal page nothing is handed, whoever else added an action", () => {
        expect(sent({ actions: publish(), fuel: 0, joined: ACCOUNTS, terminal: true })).toEqual({ no: "the terminal page does not send in a role" });
    });
    // THE FAULT: what another app's plugin built under its own kept permission is refused in a role, where it was handed before.
    it("what another app's plugin built under its own permission is handed, as that app's", () => {
        expect(handed({ actions: [act("tokens", "credit", 5)], fuel: 0, under: "tokens" }, "wallet").actions.map((a) => a.by)).toEqual(["tokens"]);
    });
    // THE FAULT: the app under whose permission it goes is not said to have added, and the dock takes its actions for the page's app's own.
    it("the app under whose own permission it was built is on the list, as one whose choice was kept", () => {
        expect(handed({ actions: [act("tokens", "credit", 5)], fuel: 0, under: "tokens" }, "wallet").joined).toEqual([{ service: "tokens", how: "standing" }]);
    });
    // `under` NAMING THE PAGE'S OWN APP is the shape of a send no page asked for (a background send). While a role is in
    // use it does not come here: the frame refuses it before the door, and without its mark the door refuses it (below).
    // THE FAULT: it is taken for the app's own send and handed to the dock, and what nobody asked for is unwound in a role.
    it("a send under the page's own app's kept permission is not handed, whatever the door is said to have answered", () => {
        expect(sent({ actions: [act("ex", "cancel", 1)], fuel: 0, under: "ex" }, "ex")).toEqual({ no: NOT_THE_CHECKED });
    });
    // THE FAULT: an app's own send, which no other app added to, is given a list.
    it("an app's own send names no app that added", () => {
        expect(handed({ actions: [act("files", "publish", 1)], fuel: 0 }).joined).toEqual([]);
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
    const t = () => ({ actions: publish(), fuel: 0, joined: ACCOUNTS });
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
});

// THE FAULT'S SENTENCE (`NOT_THE_CHECKED`) IS ON NO ROAD THE DOOR PASSES: each kind of send the door passes for a
// page, with THE DOOR'S OWN ANSWER for it (consent.ts `checkSubmit`, nothing of this file's making), is handed over.
// (Where it IS reached, above: the bytes are not the door's, or the list does not fit the actions.)
describe("what the door itself passed is handed in a role, whichever way it passed", () => {
    const stores: ConsentStores = { enteredAs: async () => "alice", autoFill: async () => ({ ok: false, why: "not read here" }) };
    const road = (page: string, actions: HostTransaction["actions"], more: Partial<HostTransaction> = {}): [string, HostTransaction] => [page, { actions, confirm: false, under: undefined, fuel: 0, opener: page, ...more }];
    const roads: Record<string, [string, HostTransaction]> = {
        // THE FAULT: only a send other apps added to is handed, and an app's own is taken for one whose list is missing.
        "an app's own send": road("files", [act("files", "publish", 1)]),
        // THE FAULT: what the door answers for a send other apps added to is not what the comparison expects.
        "another app's plugin added an action, allowed now": road("files", publish(), { joined: ACCOUNTS }),
        // THE FAULT: a choice the adding app kept is refused in a role (ruled out, 26 Dec: the dock's sheet is due either way).
        "another app's plugin added an action, allowed by a choice it kept": road("files", publish(), { joined: [{ service: "accounts", how: "standing" }] }),
        // THE FAULT: a send built under another app's own permission, which was handed before, is refused now.
        "built by another app's plugin under its own kept permission": road("wallet", [act("tokens", "credit", 5)], { under: "tokens", opener: "tokens" }),
    };
    it.each(Object.entries(roads))("%s", async (_name, [page, t]) => {
        expect(forDock(t, page, "alice", "team", await checkSubmit(t, page, "alice", stores)).no).toBeUndefined();
    });
    // THE ONE ROAD THAT IS NOT ONE: `under` naming the page's own app (the broker says it for a plugin's own send that
    // its own view did not ask for). The door passes that shape as a background send only, which the frame refuses
    // while a role is in use (frame-background.test.ts). As a page's send the door refuses it, role or none.
    // THE FAULT: the door takes the page's own app for the keeper of a standing permission, and there is an answer to hand such a send over by.
    it("under the page's own app's kept permission: the door does not pass it as a page's send", async () => {
        const [page, t] = road("ex", [act("ex", "cancel", 1)], { under: "ex" });
        await expect(checkSubmit(t, page, "alice", stores)).rejects.toThrow("a standing permission is another app's");
    });
});

describe("the dock is asked with who added what", () => {
    const doors = () => {
        const posted: any[] = [];
        const d: RoleDoors = { post: (m) => void posted.push(m), hear: () => () => undefined, timer: () => () => undefined };
        return { d, posted };
    };
    const ask = (t: Parameters<typeof handedInRole>[0] = { actions: publish(), fuel: 0, joined: ACCOUNTS }) => {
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
        expect(ask({ actions: [act("files", "publish", 1)], fuel: 0 }).actions).toEqual([{ service: "files", method: "publish", data: "01", by: "files" }]);
    });
    // THE FAULT: an app's own send is given an empty list of apps that added, which a dock reads as a send other apps added to.
    it("an app's own send goes with no list", () => {
        expect("joined" in ask({ actions: [act("files", "publish", 1)], fuel: 0 })).toBe(false);
    });
    it("it is still the one question, of the one kind", () => {
        expect(ask().type).toBe(ROLES_SUBMIT);
    });
});
