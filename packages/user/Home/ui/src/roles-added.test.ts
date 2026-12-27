// A SEND IN A ROLE WITH AN ACTION ANOTHER APP'S PLUGIN ADDED (a page of Files publishes, and Accounts' plugin adds the
// entry): THE DOCK'S OWN SHEET IS ALWAYS DUE before any key, whatever page a layer showed, and under each such action
// it says "Added by <App>" and nothing more. The person's press on the sheet is the OK: the dock vouches for none.
// One thing is held by each test; the fault it holds off is named over it.
import { describe, expect, it } from "vitest";
import { approvalBody } from "./approvals";
import { namedApp } from "./arrive";
import { type Entered, type Relay, approvalOf, keysAfterApproval, mustApprove, relayBack, relayOn, relayStart } from "./roles-core";
import type { Action } from "./roles-hooks";
import { sendRead } from "./submit-read";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof approvalBody>[0];

const shop: Entered = { account: "shop-2026", name: "shop-2026", level: "approve", ownedBy: "alice" };
const name = (account: string) => (account === "shop-2026" ? "The Shop" : account);
/** An app as the dock's sentences name it: its account, and what its listing calls it where that says more (arrive.ts `namedApp`). */
const LISTED: Record<string, string> = { accounts: "Account Center" };
const app = (account: string) => namedApp(account, LISTED[account] ?? "");
const isApp = (given: unknown): given is string => typeof given === "string" && /^[a-z][a-z0-9-]*$/.test(given);
const at = { who: "alice", sender: "shop-2026", isApp, auth: ["auth-sig", "auth-delg"] };

const publish: Action = { sender: "", service: "files", method: "publish", data: "0102" };
const entry: Action = { sender: "", service: "setcode", method: "setEntry", data: "03", added: "accounts" };
const relayOf = (actions: Action[]) => relayStart("alice", [shop], actions) as Relay;
const added = () => relayOf([publish, entry]);
/** A layer's own page was shown and went on: by the rule as it was, that page was the asking. */
const PAGE_SHOWN = { shown: [0], pageUp: false, approved: false };

describe("the dock's sheet, for a send another app's plugin added to", () => {
    // THE FAULT: the sheet lists only the page's own app's actions, and what was added is signed unseen.
    it("every action is on it, in the order sent, the added ones too", () => {
        expect(approvalOf(added(), name, app).actions.map((a) => a.line)).toEqual(["files · publish", "setcode · setEntry"]);
    });
    // THE FAULT: an added action stands on the sheet as if the app that asked had made it.
    it("under an added action: Added by, and the app as the dock names one; under the app's own: nothing", () => {
        expect(approvalOf(added(), name, app).actions.map((a) => a.added)).toEqual([undefined, 'Added by @accounts ("Account Center")']);
    });
    // THE FAULT: every action is given the line, its own service's, and the line says nothing any more.
    it("a send nobody added to has no such line", () => {
        expect(approvalOf(relayOf([publish]), name, app).actions).toStrictEqual([{ line: "files · publish", details: "2 bytes: 0102" }]);
    });
    // THE FAULT: the sheet's maker has the line and the window does not draw it.
    it("the line is drawn under the action's own, in the dock's words and not set apart as the app's", () => {
        expect((approvalBody(el, approvalOf(added(), name, app))[2] as unknown as Made).kids[1]).toEqual({
            tag: "li",
            attrs: {},
            kids: [
                { tag: "span", attrs: { class: "what app-said" }, kids: ["setcode · setEntry"] },
                { tag: "small", attrs: { class: "added-by" }, kids: ['Added by @accounts ("Account Center")'] },
                { tag: "details", attrs: {}, kids: [{ tag: "summary", attrs: {}, kids: ["Details"] }, { tag: "code", attrs: {}, kids: ["1 byte: 03"] }] },
            ],
        });
    });
});

describe("when the dock's sheet is due, for a send another app's plugin added to", () => {
    // THE FAULT: the sheet is skipped because something was added (the adding app "already asked").
    it("no layer showed a page: due, as for any send", () => {
        expect(mustApprove(added(), { shown: [], pageUp: false, approved: false })).toBe(true);
    });
    // THE FAULT: `mustApprove` as it was: a layer's page stands in for the dock's sheet.
    it("A LAYER SHOWED ITS OWN PAGE and went on: the dock's sheet is still due", () => {
        expect(mustApprove(added(), PAGE_SHOWN)).toBe(true);
    });
    // THE FAULT: the layer in turn answered from its page, and that page stands in for the dock's sheet.
    it("the layer in turn answered from its own page: the dock's sheet is still due", () => {
        expect(mustApprove(added(), { shown: [], pageUp: true, approved: false })).toBe(true);
    });
    // THE FAULT: the person is asked again and again for what they approved on the sheet.
    it("approved on the sheet already: not asked a second time", () => {
        expect(mustApprove(added(), { ...PAGE_SHOWN, approved: true })).toBe(false);
    });
    // THE FAULT: the dock's sheet comes up for the person's own send.
    it("not in a role: never", () => {
        expect(mustApprove({ order: ["alice"], at: 0, handed: [[publish, entry]] }, { shown: [], pageUp: false, approved: false })).toBe(false);
    });
    // THE FAULT: the mark is lost while the stack is unwound (a layer answered, the person went Back), and the sheet is skipped.
    it("what the app asked for keeps its marks while the stack is unwound and after Back", () => {
        const on = relayOn(added(), [{ sender: "", service: "auth-delg", method: "act", data: "aa" }]) as Relay;
        expect(mustApprove(relayBack(on, 0), PAGE_SHOWN) && mustApprove(on, PAGE_SHOWN)).toBe(true);
    });
});

// THE WHOLE OF IT, from what the supervisor's frame handed to the press: read, unwound, asked.
describe("from what the frame handed to the person's press", () => {
    const ask = (more: object) => ({ app: "files", user: "alice", as: "shop-2026", ...more });
    const wire = (a: Action, by?: string) => ({ service: a.service, method: a.method, data: a.data, ...(by ? { by } : {}) });
    /** What happens before anybody presses: whether the sheet was put up, whether a key was asked for, and the sheet's lines. */
    const before = (handed: object, seen = PAGE_SHOWN) => {
        const relay = relayOf(sendRead(ask(handed), at)?.actions ?? []);
        let sheets = 0;
        let keys = 0;
        void keysAfterApproval(mustApprove(relay, seen), () => new Promise<boolean>(() => void ++sheets), () => Promise.resolve(++keys));
        return { sheets, keys, lines: approvalOf(relay, name, app).actions.map((a) => [a.line, a.added]) };
    };

    // THE FAULT: the sheet is skipped for a choice the adding app kept (`standing`): the kept choice signs by itself.
    it("AN ADDING APP SAYS THE PERSON'S CHOICE WAS KEPT: the sheet is up, the action on it with Added by, and no key was asked for", () => {
        expect(before({ joined: { actions: [wire(publish, "files"), wire(entry, "accounts")], apps: [{ service: "accounts", how: "standing" }] } })).toEqual({
            sheets: 1,
            keys: 0,
            lines: [
                ["files · publish", undefined],
                ["setcode · setEntry", 'Added by @accounts ("Account Center")'],
            ],
        });
    });
    // THE FAULT: what a legacy page's plugins added (no word of who added: an action's service is the plugin that added
    // it) is shown as the app's own, and a layer's page stands in for the dock's sheet.
    it("A LEGACY PAGE'S SEND with another service's action: each action by its service, the other's with Added by, the sheet up and no key asked for", () => {
        expect(before({ user: undefined, actions: [wire(publish), wire({ sender: "", service: "tokens", method: "credit", data: "05" })] })).toEqual({
            sheets: 1,
            keys: 0,
            lines: [
                ["files · publish", undefined],
                ["tokens · credit", "Added by @tokens"],
            ],
        });
    });
    // THE FAULT: every send in a role gets the dock's sheet on top of a layer's page: the person is asked twice for an app's own send.
    it("an app's own send, where a layer showed its page: no second asking, as before", () => {
        expect(before({ actions: [wire(publish, "files")] })).toEqual({ sheets: 0, keys: 1, lines: [["files · publish", undefined]] });
    });
});
