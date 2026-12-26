// WHAT A SAVE ON THE PEOPLE TAB THAT WAS TAKEN SAYS, AND WHERE IT LEADS (gofractally/psibase#3031). The account
// page's own module (packages/system/AuthSig/ui/site/main.js) over hooks the test answers, drawn in happy-dom. No
// browser, no plugin, no node.
//
// A SAVE PROPOSES, and nothing takes effect before its proposal is sent: the page says "Saved" of none. What it says
// goes by what the hooks answer of the proposal made (`sendable`: the word of what waits about that proposal, in the
// answer that first showed it; the hooks' part is commands-live.test.ts), and by no count of the record:
//   - THE PERSON'S OWN SEND IS ALL IT STILL TAKES: the page opens that proposal at its own address, one more entry of
//     the window's history (Back is the People tab), and says there, beside "Send now": "Proposed as number N. It
//     takes effect when you press Send now."
//   - OTHERWISE it stays on the People tab and says whose approval it waits for, as before.
//   - The person went elsewhere while it was on its way: they are not taken from where they are, and what is said
//     there says where "Send now" is: "… when you press Send now: see Waiting."
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "nora";
const ACCOUNT = "teamone";
const DAY = 86400e3;
const PEOPLE = `#/${ACCOUNT}/people`;
const SEND_NOW = "Proposed as number 12. It takes effect when you press Send now.";

/**
 * The account's record as the hooks give it: `approvers` approve (nora is the first), `viewers` may view, and
 * `control` approvals change it.
 */
const recordOf = (approvers: string[], viewers: string[], control: number) => (account: string) => ({
    account,
    status: "ok",
    members: [...approvers.map((member) => ({ account: member, level: "approve", label: "" })), ...viewers.map((member) => ({ account: member, level: "view", label: "" }))],
    membersHidden: false,
    invited: [],
    approvalsNeeded: 1,
    approvers: approvers.length,
    public: false,
    controlNeeded: control,
    lifetime: 7 * 86400,
    changes: 0,
    changed: null,
    yourLevel: "approve",
});
/** nora approves alone and omar may view: her approval is all a change takes. */
const ALONE = recordOf([ME], ["omar"], 1);
/** nora, omar and pia approve, and a change takes two of them. */
const TWO_OF_THREE = recordOf([ME, "omar", "pia"], [], 2);
/** nora and omar approve, and a change takes one of them. */
const ONE_OF_TWO = recordOf([ME, "omar"], [], 1);

const TOLD = { title: "The account becomes public", unknown: false, sections: [], cautions: [], compared: true };
/** The proposal the save made, as the hooks give it once it is made: nora's, with her approval on it. */
const proposal = (id: number, needed: number): any => ({
    id,
    account: ACCOUNT,
    onBehalfOf: [],
    proposer: ME,
    reason: "",
    proposed: new Date(),
    expires: new Date(Date.now() + 3 * DAY),
    expired: false,
    control: true,
    approved: [{ member: ME, when: new Date() }],
    rejected: [],
    canStillApprove: needed > 1 ? ["omar"] : [],
    approvalsNeeded: needed,
    approvals: 1,
    complete: needed <= 1,
    steps: [{ account: ACCOUNT, have: 1, needed }],
    sentAs: ACCOUNT,
    actions: [{ sender: ACCOUNT, service: "auth-multi", method: "setRecord", rawData: new Uint8Array([1]) }],
});
/**
 * The hooks of a shared account whose record is `record`. A save is taken as number 12, and `sendable` is what the
 * hooks answer of it; from then on that proposal is open. `save`: the save's own promise, where the test ends it.
 */
const hooksOf = (record: ReturnType<typeof recordOf>, sendable: boolean, save?: Promise<unknown>) => {
    const open: any[] = [];
    return {
        answeredAs: vi.fn(async (_account: string, told: string) => told),
        mayAct: vi.fn(async () => "approve"),
        awaiting: vi.fn(async () => []),
        proposedBy: vi.fn(async () => open),
        proposalsOf: vi.fn(async () => open),
        history: vi.fn(async () => []),
        readyOf: vi.fn(async () => open.filter((p) => p.complete)),
        proposal: vi.fn(async (id: number) => open.find((p) => p.id === id) ?? null),
        describe: vi.fn(async () => structuredClone(TOLD)),
        record: vi.fn(async (account: string) => record(account)),
        proposeSetRecord: vi.fn(async () => {
            await save;
            open.push(proposal(12, sendable ? 1 : 2));
            return { id: 12, sendable };
        }),
        nameOf: (account: string) => account,
        onWaitingChanged: vi.fn(() => () => {}),
    };
};
type Hooks = ReturnType<typeof hooksOf>;

const page = () => document.getElementById("page")!;
const q = <T extends HTMLElement = HTMLElement>(selector: string) => page().querySelector<T>(selector);
const press = async (selector: string) => {
    q<HTMLButtonElement>(selector)!.click();
    await settle();
};
/**
 * The page was told that its address changed. (The drawn document tells that some turns after the change: waited for
 * as what it is.)
 */
const addressChanged = () => new Promise<void>((heard) => window.addEventListener("hashchange", () => heard(), { once: true }));
/** What the page says just happened. */
const said = () => q("#said")?.textContent ?? null;
/** Shows the People tab of the shared account, as `ME`, over `hooks`. */
const show = async (hooks: Hooks) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    if (location.hash !== PEOPLE) {
        const moved = addressChanged();
        location.hash = PEOPLE;
        await moved;
    }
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
/**
 * The same, and where the save led to another address: until the page was told of that address and drew it. (Where
 * it led nowhere, nothing is waited for: the address is changed at once, and only the page is told later.)
 */
const saveAndFollow = async () => {
    const moved = addressChanged();
    await savePublic();
    if (location.hash !== PEOPLE) await moved;
    await settle();
};

beforeAll(async () => {
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});

describe("a save on the People tab that was taken, where the person's own send is all it still takes", () => {
    it("OPENS THE PROPOSAL IT MADE, at that proposal's own address", async () => {
        await show(hooksOf(ALONE, true));
        await saveAndFollow();
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting/12`);
    });

    it('SAYS THERE WHAT IT STILL TAKES: "It takes effect when you press Send now.", beside the proposal\'s controls', async () => {
        await show(hooksOf(ALONE, true));
        await saveAndFollow();
        expect(q("#decide #said")?.textContent).toBe(SEND_NOW);
        expect(q("#said")!.classList.contains("bad")).toBe(false);
    });

    it('with "Send now" there to press', async () => {
        await show(hooksOf(ALONE, true));
        await saveAndFollow();
        const send = q<HTMLButtonElement>('#decide [data-do="send"]');
        expect(send && [send.textContent, send.disabled]).toEqual(["Send now", false]);
    });

    it('says "Saved" nowhere: nothing was sent', async () => {
        await show(hooksOf(ALONE, true));
        await saveAndFollow();
        expect(page().textContent).not.toMatch(/saved/i);
    });

    // (That the proposal's address is one MORE entry of the window's history, and not put in the People tab's place,
    // is a browser's to show: the drawn document here goes back from either. ../../e2e/public-walk.mjs holds it.)
    it("BACK FROM THERE IS THE PEOPLE TAB, where the save was pressed, with nothing left on it as unsaved", async () => {
        await show(hooksOf(ALONE, true));
        await saveAndFollow();
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting/12`);
        const back = addressChanged();
        history.back();
        await back;
        await settle();
        expect(location.hash).toBe(PEOPLE);
        // (And the tab is drawn from the record again: nothing of what was changed is still on it as unsaved.)
        expect(q('[role="switch"][aria-label="Public"]')!.getAttribute("aria-checked")).toBe("false");
    });

    it("IT GOES BY WHAT THE HOOKS ANSWER OF THE PROPOSAL, not by the record's count: opened also where the record the page drew says a change takes two", async () => {
        await show(hooksOf(TWO_OF_THREE, true));
        await saveAndFollow();
        expect([location.hash, said()]).toEqual([`#/${ACCOUNT}/waiting/12`, SEND_NOW]);
    });

    it('THE PERSON WENT TO ANOTHER TAB WHILE IT WAS ON ITS WAY: they are not taken from there, and it is said where they are, with where "Send now" is', async () => {
        let done!: () => void;
        await show(hooksOf(ALONE, true, new Promise<void>((yes) => (done = yes))));
        await savePublic();
        const moved = addressChanged();
        q<HTMLButtonElement>('.ptabs [data-tab="waiting"]')!.click();
        await moved;
        await settle();
        done();
        await settle();
        expect([location.hash, said()]).toEqual([`#/${ACCOUNT}/waiting`, "Proposed as number 12. It takes effect when you press Send now: see Waiting."]);
    });
});

describe("a save on the People tab that was taken, where it takes somebody else's approval too", () => {
    it("STAYS ON THE PEOPLE TAB and says whose approval it waits for", async () => {
        await show(hooksOf(TWO_OF_THREE, false));
        await savePublic();
        expect([location.hash, said()]).toEqual([PEOPLE, "Proposed as number 12. It takes effect when 2 of 3 approvers have approved it: see Waiting."]);
    });

    it('IT GOES BY WHAT THE HOOKS ANSWER OF THE PROPOSAL, not by the record\'s count: where the record the page drew says one approval changes it, it is still not "Saved"', async () => {
        await show(hooksOf(ONE_OF_TWO, false));
        await savePublic();
        expect([location.hash, said()]).toEqual([PEOPLE, "Proposed as number 12. It takes effect when 1 of 2 approvers has approved it: see Waiting."]);
        expect(page().textContent).not.toMatch(/saved/i);
    });
});
