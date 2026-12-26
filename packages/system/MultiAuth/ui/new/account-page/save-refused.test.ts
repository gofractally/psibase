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
//   - a save that is taken is said as it was before.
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

/** The hooks of a shared account of three people who approve, two of whom are needed: every one counted. */
const hooksOf = (over: Record<string, any> = {}) => ({
    answeredAs: vi.fn(async (_account: string, told: string) => told),
    mayAct: vi.fn(async () => "approve"),
    awaiting: vi.fn(async () => []),
    proposedBy: vi.fn(async () => []),
    proposalsOf: vi.fn(async () => []),
    history: vi.fn(async () => []),
    readyOf: vi.fn(async () => []),
    proposal: vi.fn(async () => null),
    record: vi.fn(async (account: string) => ({
        account,
        status: "ok",
        members: [ME, "omar", "pia"].map((member) => ({ account: member, level: "approve", label: "" })),
        membersHidden: false,
        invited: [],
        approvalsNeeded: 2,
        approvers: 3,
        public: false,
        controlNeeded: 2,
        lifetime: 7 * 86400,
        changes: 0,
        changed: null,
        yourLevel: "approve",
    })),
    proposeSetRecord: vi.fn(async (): Promise<number> => 12),
    proposeInviteMembers: vi.fn(async (): Promise<number> => 11),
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
        const hooks = await show(hooksOf({ proposeSetRecord: vi.fn(async () => (refuse ? Promise.reject(refusal()) : 12)) }));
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
