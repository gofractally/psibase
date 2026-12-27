// A SAVE ON THE PEOPLE TAB THAT IS REFUSED IS SAID, AND WHAT THE PERSON CHANGED STAYS. The account page's own module
// (packages/system/AuthSig/ui/site/main.js) over hooks the test answers, drawn in happy-dom. No browser, no plugin,
// no node.
//
// "Confirm and save" proposes what was changed: the record's change (`proposeSetRecord`), and people added as invites
// (`proposeInviteMembers`). Either can be refused (the account has too many open proposals, the person may not
// propose any more, the network did not take it). Held here:
//   - the refusal is SAID, in the place for what just happened: "Not saved: " and the reason in plain words;
//   - nothing more is sent after a refusal;
//   - what the person had changed is still on the page, and pressing again proposes it again;
//   - a save that is taken is said as it was before;
//   - where the invites were taken and the record's change is refused after them, the invites' proposal is said by
//     its number, the people invited leave what is unsaved, and pressing again proposes the rest alone.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "nora";
const ACCOUNT = "teamone";
/** A refusal as a failed call carries it: a kind, which is a program's, and the words. */
const refusal = () => new Error("chain: the account has too many open proposals");

/** The account's record as the hooks give it: three people who approve, two of whom are needed; and who is invited. */
const recordOf = (account: string, invited: { account: string; level: string; by: string }[] = []) => ({
    account,
    status: "ok",
    members: [ME, "omar", "pia"].map((member) => ({ account: member, level: "approve", label: "" })),
    membersHidden: false,
    invited,
    approvalsNeeded: 2,
    approvers: 3,
    public: false,
    controlNeeded: 2,
    lifetime: 7 * 86400,
    changes: 0,
    changed: null,
    yourLevel: "approve",
});
/**
 * What a propose answers of the proposal it made: its number, and whether the person's own send is all it still
 * takes (here it never is: a change takes two of the three). The record's change is number 12, the invites' 11.
 */
type Made = { id: number; sendable: boolean };
const TAKEN: Made = { id: 12, sendable: false };
const INVITED: Made = { id: 11, sendable: false };
/** The hooks of that shared account: every one counted. */
const hooksOf = (over: Record<string, any> = {}) => ({
    answeredAs: vi.fn(async (_account: string, told: string) => told),
    mayAct: vi.fn(async () => "approve"),
    awaiting: vi.fn(async () => []),
    proposedBy: vi.fn(async () => []),
    proposalsOf: vi.fn(async () => []),
    history: vi.fn(async () => []),
    readyOf: vi.fn(async () => []),
    proposal: vi.fn(async () => null),
    record: vi.fn(async (account: string) => recordOf(account)),
    proposeSetRecord: vi.fn(async (): Promise<Made> => TAKEN),
    proposeInviteMembers: vi.fn(async (): Promise<Made> => INVITED),
    nameOf: (account: string) => account,
    onWaitingChanged: vi.fn(() => () => {}),
    ...over,
});
type Hooks = ReturnType<typeof hooksOf>;

const page = () => document.getElementById("page")!;
const q = <T extends HTMLElement = HTMLElement>(selector: string) => page().querySelector<T>(selector);
const press = async (selector: string) => {
    q<HTMLButtonElement>(selector)!.click();
    await settle();
};
/** What the page says just happened: its words, and whether it is said as a failure. */
const said = () => {
    const line = q("#said");
    return line && { text: line.textContent, bad: line.classList.contains("bad") };
};
/** Shows the People tab of the shared account, as `ME`, over `hooks`. */
const show = async (hooks: Hooks) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    location.hash = `#/${ACCOUNT}/people`;
    world.change(ME);
    await settle();
    return hooks;
};
/** The person makes the account public and presses Save, then "Confirm and save". */
const savePublic = async () => {
    await press('[role="switch"][aria-label="Public"]');
    await press('[data-do="save"]');
    await press('[data-do="save"]');
};
/** The person adds `name` to the people. */
const add = async (name: string) => {
    q<HTMLInputElement>("input.plain-input")!.value = name;
    await press('[data-do="add"]');
};

beforeAll(async () => {
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});

describe("a save on the People tab of a shared account", () => {
    it("that is taken is said as proposed, with its number", async () => {
        const hooks = await show(hooksOf());
        await savePublic();
        expect(hooks.proposeSetRecord).toHaveBeenCalledTimes(1);
        expect(said()).toEqual({ text: "Proposed as number 12. It takes effect when 2 of 3 approvers have approved it: see Waiting.", bad: false });
    });

    it("THAT IS REFUSED IS SAID: \"Not saved\" and the reason in plain words, as a failure", async () => {
        const hooks = await show(hooksOf({ proposeSetRecord: vi.fn(async () => Promise.reject(refusal())) }));
        await savePublic();
        expect(hooks.proposeSetRecord).toHaveBeenCalledTimes(1);
        expect(said()).toEqual({ text: "Not saved: the account has too many open proposals.", bad: true });
    });

    it("that is refused leaves what the person changed on the page, and pressed again it is proposed again", async () => {
        let refuse = true;
        const hooks = await show(hooksOf({ proposeSetRecord: vi.fn(async () => (refuse ? Promise.reject(refusal()) : TAKEN)) }));
        await savePublic();
        expect(q('[role="switch"][aria-label="Public"]')!.getAttribute("aria-checked")).toBe("true");
        expect(q<HTMLButtonElement>('[data-do="save"]')!.disabled).toBe(false);
        refuse = false;
        await press('[data-do="save"]');
        expect(hooks.proposeSetRecord).toHaveBeenCalledTimes(2);
        expect(hooks.proposeSetRecord.mock.calls[1]).toEqual(hooks.proposeSetRecord.mock.calls[0]);
        expect(said()).toEqual({ text: "Proposed as number 12. It takes effect when 2 of 3 approvers have approved it: see Waiting.", bad: false });
    });

    it("whose invites are refused says so, and proposes nothing after them", async () => {
        const hooks = await show(hooksOf({ proposeInviteMembers: vi.fn(async () => Promise.reject(refusal())) }));
        await add("quinn");
        await savePublic();
        expect(hooks.proposeInviteMembers).toHaveBeenCalledTimes(1);
        expect(hooks.proposeSetRecord).not.toHaveBeenCalled();
        expect(said()).toEqual({ text: "Not saved: the account has too many open proposals.", bad: true });
        expect(q('[data-member="quinn"]')).not.toBeNull();
    });
});

// A SAVE OF TWO PROPOSALS (somebody was added AND something of the record was changed: the invites are proposed
// first, then the record's change) WHOSE SECOND IS REFUSED AFTER THE FIRST WAS TAKEN. The first proposal stands: it
// is said by its own number, the people invited are no longer among what is unsaved, and pressing again proposes the
// rest alone. (A second proposal of the same invites would be made by one more press.)
describe("a save on the People tab that makes two proposals, the second refused after the first was taken", () => {
    const ORDINARY = "Proposed as number 12. It takes effect when 2 of 3 approvers have approved it: see Waiting.";
    /**
     * quinn is added and the account made public, and saved: the invites are taken as number 11, the record's change
     * is refused. `taken()`: from now on it is taken, as number 12.
     */
    const partly = async (over: Record<string, any> = {}) => {
        let refuse = true;
        const hooks = await show(hooksOf({ proposeSetRecord: vi.fn(async () => (refuse ? Promise.reject(refusal()) : TAKEN)), ...over }));
        await add("quinn");
        await savePublic();
        return { hooks, taken: () => void (refuse = false) };
    };

    it("says the first proposal by its own number, and that the rest was not saved with the reason, as a failure", async () => {
        const { hooks } = await partly();
        expect([hooks.proposeInviteMembers.mock.calls.length, hooks.proposeSetRecord.mock.calls.length]).toEqual([1, 1]);
        expect(said()).toEqual({ text: "Proposed as number 11: the people invited. The other changes were not saved: the account has too many open proposals.", bad: true });
    });

    it("no longer holds the people invited among what is unsaved, and still holds the rest", async () => {
        await partly();
        expect(q('[data-member="quinn"]')).toBeNull();
        expect(q('[role="switch"][aria-label="Public"]')!.getAttribute("aria-checked")).toBe("true");
        // (What "Confirm and save" would now propose, in the page's words: the rest, and nobody invited.)
        expect(q("[data-preview] b")!.textContent).toBe("The account becomes public.");
        expect(q<HTMLButtonElement>('[data-do="save"]')!.disabled).toBe(false);
    });

    it("shows the people invited where invited people show once the record lists them, and not as people still to be saved", async () => {
        const invites = vi.fn(async (): Promise<Made> => INVITED);
        await partly({ proposeInviteMembers: invites, record: vi.fn(async (account: string) => recordOf(account, invites.mock.calls.length ? [{ account: "quinn", level: "view", by: ME }] : [])) });
        expect(q('[data-invited="quinn"]')).not.toBeNull();
        expect(q('[data-member="quinn"]')).toBeNull();
    });

    it("pressed again, makes ONE propose, the record's: the people invited are not proposed a second time", async () => {
        const { hooks, taken } = await partly();
        taken();
        await press('[data-do="save"]');
        expect([hooks.proposeInviteMembers.mock.calls.length, hooks.proposeSetRecord.mock.calls.length]).toEqual([1, 2]);
        expect(hooks.proposeSetRecord.mock.calls[1]).toEqual(hooks.proposeSetRecord.mock.calls[0]);
    });

    it("pressed again and taken, says the ordinary sentence of that proposal alone", async () => {
        const { taken } = await partly();
        taken();
        await press('[data-do="save"]');
        expect(said()).toEqual({ text: ORDINARY, bad: false });
    });
});
