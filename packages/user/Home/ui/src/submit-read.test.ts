// WHAT THE SUPERVISOR'S FRAME HANDED THE DOCK OF A SEND IN A ROLE, READ STRICTLY (submit-read.ts `sendRead`).
// A send that cannot be read is answered "the send could not be read" and nothing is unwound: here, each such send
// reads as nothing. One thing is held by each test; the fault it holds off is named over it.
import { describe, expect, it } from "vitest";
// (The supervisor's own asker, as its frame uses it: submit-asked.test.ts drives it the same way.)
import { type RoleDoors, submitInRole } from "../../../Supervisor/ui/src/host/roles-submit";
import { NOT_READ, sendRead } from "./submit-read";

const isApp = (name: unknown): name is string => typeof name === "string" && /^[a-z][a-z0-9-]*$/.test(name);
/** alice acts as the shop. The chain's word of the sign-in services: alice's own, then the shop's (which is not named `auth-`). */
const at = { who: "alice", sender: "shop-2026", isApp, auth: ["auth-sig", "guild"] };
const publish = { service: "files", method: "publish", data: "0102", by: "files" };
const entry = { service: "setcode", method: "setEntry", data: "03", by: "accounts" };
const ACCOUNTS = [{ service: "accounts", how: "once" }];
/** A page of `files` sends, as the dock's own frame says it. */
const ask = (more: object) => ({ app: "files", user: "alice", as: "shop-2026", ...more });
const read = (more: object, where = at) => sendRead(ask(more), where);

describe("a send in a role, as the supervisor's frame handed it: an app's own", () => {
    // THE FAULT: an app's own action, which the frame says is the app's, is shown as added by somebody.
    it("its actions, sent as the account in use, none marked as added", () => {
        expect(read({ actions: [publish] })?.actions).toEqual([{ sender: "shop-2026", service: "files", method: "publish", data: "0102" }]);
    });
    // THE FAULT: an action another app's plugin added comes in beside the app's own, with no list to hold it to.
    it("an action said to be another app's, where an app's own send stands: not read", () => {
        expect(read({ actions: [publish, entry] })).toBeUndefined();
    });
    // THE FAULT: an action that cannot be read is left out, and the rest is sent without it.
    it("one action that cannot be read: nothing of the send is read", () => {
        expect(read({ actions: [publish, { service: "files", method: 7, data: "01" }] })).toBeUndefined();
    });
    // THE FAULT: a send of nothing is unwound, and the person is asked to approve an empty list.
    it("no action at all: not read", () => {
        expect(read({ actions: [] })).toBeUndefined();
    });
    // THE FAULT: the frame says another person sent it than the dock is signed in as, and it is unwound as this person's.
    it("sent by another person than the one signed in: not read", () => {
        expect(read({ actions: [publish], user: "bob" })).toBeUndefined();
    });
});

describe("a send in a role that other apps' plugins added to: the actions and the apps, in their own place", () => {
    const added = (actions: object[] = [publish, entry], apps: object[] = ACCOUNTS) => ({ joined: { actions, apps } });

    // THE FAULT: an added action is marked by its service, where that service has a front: "Added by setcode".
    it("each action another app's plugin added is marked with that app, and the app's own with none", () => {
        expect(read(added())?.actions.map((a) => a.added)).toEqual([undefined, "accounts"]);
    });
    // THE FAULT: how each app said the person allowed its action is dropped on the way.
    it("the apps that added are kept, each with how it said the person allowed it", () => {
        expect(read(added())?.apps).toEqual([{ service: "accounts", how: "once" }]);
    });
    // THE FAULT: the list names an app that added nothing, and the dock stands behind it.
    it("an app listed with no action of its own: not read", () => {
        expect(read(added([publish, entry], [...ACCOUNTS, { service: "tokens", how: "once" }]))).toBeUndefined();
    });
    // THE FAULT: an action of an app that nobody listed goes with the rest.
    it("an action of an app that is neither the page's nor listed: not read", () => {
        expect(read(added([publish, entry, { service: "tokens", method: "credit", data: "05", by: "tokens" }]))).toBeUndefined();
    });
    // THE FAULT: the dock goes by the name's beginning, and the sign-in service of the shop, which is called `guild`, adds to a send made as the shop.
    it("a listed app that is the sign-in service of an account on the stack, whatever it is called: not read", () => {
        expect(read(added([publish, { service: "guild", method: "propose", data: "07", by: "guild" }], [{ service: "guild", how: "once" }]))).toBeUndefined();
    });
    // THE FAULT: the page's own app is listed as having added to its own send.
    it("the page's own app on the list: not read", () => {
        expect(read(added([publish, entry], [...ACCOUNTS, { service: "files", how: "once" }]))).toBeUndefined();
    });
    // THE FAULT: one app is listed twice.
    it("an app listed twice: not read", () => {
        expect(read(added([publish, entry], [...ACCOUNTS, { service: "accounts", how: "standing" }]))).toBeUndefined();
    });
    // THE FAULT: a list entry that is not a name and a word is taken as it came.
    it("a list entry that is not an app and how: not read", () => {
        expect(read(added([publish, entry], [{ service: "accounts" }]))).toBeUndefined();
    });
    // THE FAULT: a send said to be added to, with nobody who added.
    it("no app on the list: not read", () => {
        expect(read(added([publish], []))).toBeUndefined();
    });
    // THE FAULT: in a send other apps added to, an action with nobody said to have added it is taken for its service's.
    it("an action that does not say whose plugin added it: not read", () => {
        expect(read(added([{ service: "files", method: "publish", data: "0102" }, entry]))).toBeUndefined();
    });
    // THE FAULT: one send stands in both places, and one reader sees one thing and another reader another.
    it("a send that also stands where an app's own send does: not read", () => {
        expect(read({ ...added(), actions: [publish] })).toBeUndefined();
    });
    // THE FAULT: the frame and the dock disagree about the account acted as, and the list makes the dock skip the comparison.
    it("the account the plugin was told is not the one the dock unwinds from: not read", () => {
        expect(read({ ...added(), as: "union" })).toBeUndefined();
    });
});

// THE WIRE, BOTH ENDS: what the supervisor's frame posts (its own `submitInRole`, as its frame calls it) is what the dock reads.
describe("what the supervisor's frame posts is what the dock reads", () => {
    const bytes = (...b: number[]) => new Uint8Array(b);
    const posted = (actions: Parameters<typeof submitInRole>[3], apps?: Parameters<typeof submitInRole>[5]) => {
        const got: Parameters<typeof sendRead>[0][] = [];
        const doors: RoleDoors = { post: (m) => void got.push(m as Parameters<typeof sendRead>[0]), hear: () => () => undefined, timer: () => () => undefined };
        void submitInRole(doors, "files", "alice", actions, "shop-2026", apps);
        return got[0];
    };
    // THE FAULT: the two ends do not agree on where a send other apps added to stands, or on its members, and every such send "could not be read".
    it("a send other apps added to: read, the added action marked with the app that added it", () => {
        const m = posted([{ service: "files", method: "publish", data: bytes(1, 2), by: "files" }, { service: "setcode", method: "setEntry", data: bytes(3), by: "accounts" }], ACCOUNTS);
        expect(sendRead(m, at)?.actions).toEqual([
            { sender: "shop-2026", service: "files", method: "publish", data: "0102" },
            { sender: "shop-2026", service: "setcode", method: "setEntry", data: "03", added: "accounts" },
        ]);
    });
    // THE FAULT: an app's own send is posted where the dock reads a send other apps added to, and is not read at all.
    it("an app's own send: read, nothing marked", () => {
        expect(sendRead(posted([{ service: "files", method: "publish", data: bytes(1, 2), by: "files" }]), at)?.actions).toStrictEqual([{ sender: "shop-2026", service: "files", method: "publish", data: "0102" }]);
    });
});

describe("the words a send that cannot be read is answered with", () => {
    it("are the dock's, as before", () => {
        expect(NOT_READ).toBe("the send could not be read");
    });
});
