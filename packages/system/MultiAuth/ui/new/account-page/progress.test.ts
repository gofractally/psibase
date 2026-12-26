// A PRESS THAT WAITS FOR THE CHAIN SHOWS AS IN PROGRESS UNTIL ITS COMMAND IS DONE, HOWEVER LONG, AND BY NO CLOCK. The
// account page's own module (packages/system/AuthSig/ui/site/main.js) over hooks the test answers, drawn in
// happy-dom: each command is a promise that this file ends when it chooses. No browser, no plugin, no node.
//
// A command of a shared account's page is done when what waits shows what it did (the hooks' part:
// commands-live.test.ts), and that may take a while. Held here, for Approve, Reject, Withdraw, Send now and the
// People tab's save:
//   - PRESSED, the button says what is under way ("Approving…", "Rejecting…", "Withdrawing…", "Sending…", "Saving…"),
//     and neither it nor the other controls of that proposal or form can be pressed;
//   - IT STAYS SO WHILE THE COMMAND IS NOT DONE: an hour passes on a clock this file holds, the press set no timer,
//     nothing is said (no failure "after a while"), and nothing is asked of the hooks meanwhile;
//   - DONE, the page says what happened, in the words it had; REFUSED, the controls are back and the refusal is said.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const ME = "nora";
const ACCOUNT = "teamone";
const DAY = 86400e3;
const AN_HOUR = 3600e3;

/** Everything that is due now runs: no time passes. */
const settle = async () => {
    for (let i = 0; i < 8; i++) await vi.advanceTimersByTimeAsync(0);
};
/** A command that this file ends when it chooses. */
const waited = () => {
    let done!: (value?: unknown) => void, fail!: (error: unknown) => void;
    const promise = new Promise<unknown>((yes, no) => ((done = yes), (fail = no)));
    return { promise, done, fail };
};

const TOLD = { title: "tokens: credit", unknown: true, sections: [], cautions: [], compared: true };
/** A proposal of omar's that waits for nora: one of the three approvals it needs is there. */
const proposal = (over: Record<string, unknown> = {}): any => ({
    id: 7,
    account: ACCOUNT,
    onBehalfOf: [],
    proposer: "omar",
    reason: "",
    proposed: new Date(Date.now() - 3600e3),
    expires: new Date(Date.now() + 3 * DAY),
    expired: false,
    control: false,
    approved: [{ member: "omar", when: new Date(Date.now() - 3600e3) }],
    rejected: [],
    canStillApprove: [ME, "pia"],
    approvalsNeeded: 3,
    approvals: 1,
    complete: false,
    steps: [{ account: ACCOUNT, have: 1, needed: 3 }],
    sentAs: ACCOUNT,
    actions: [{ sender: ACCOUNT, service: "tokens", method: "credit", rawData: new Uint8Array([1]) }],
    ...over,
});
/** The hooks of a shared account of three people who approve, with the open proposals `open`: every one counted. */
const hooksOf = (open: any[], over: Record<string, any> = {}) => ({
    answeredAs: vi.fn(async (_account: string, told: string) => told),
    mayAct: vi.fn(async () => "approve"),
    awaiting: vi.fn(async (who: string) => open.filter((p) => p.canStillApprove.includes(who))),
    proposedBy: vi.fn(async (who: string) => open.filter((p) => p.proposer === who)),
    proposalsOf: vi.fn(async () => open),
    history: vi.fn(async () => []),
    readyOf: vi.fn(async () => open.filter((p) => p.complete)),
    proposal: vi.fn(async (id: number) => open.find((p) => p.id === id) ?? null),
    describe: vi.fn(async () => structuredClone(TOLD)),
    record: vi.fn(async (account: string) => ({
        account,
        status: "ok",
        members: [ME, "omar", "pia"].map((member) => ({ account: member, level: "approve", label: "" })),
        membersHidden: false,
        invited: [],
        approvalsNeeded: 3,
        approvers: 3,
        public: false,
        controlNeeded: 3,
        lifetime: 7 * 86400,
        changes: 0,
        changed: null,
        yourLevel: "approve",
    })),
    nameOf: (account: string) => account,
    onWaitingChanged: vi.fn(() => () => {}),
    ...over,
});
type Hooks = ReturnType<typeof hooksOf>;
/** How often the page asked its hooks for anything at all. */
const asked = (hooks: Hooks) => Object.values(hooks).reduce((sum, hook) => sum + (vi.isMockFunction(hook) ? hook.mock.calls.length : 0), 0);

const page = () => document.getElementById("page")!;
const q = <T extends HTMLElement = HTMLElement>(selector: string) => page().querySelector<T>(selector);
const press = async (selector: string) => {
    q<HTMLButtonElement>(selector)!.click();
    await settle();
};
/**
 * The page was told that its address changed. (The drawn document tells that some turns after the change, and not
 * by the clock this file holds: waited for as what it is, so that it never arrives in the middle of a later press.)
 */
const addressChanged = () => new Promise<void>((heard) => window.addEventListener("hashchange", () => heard(), { once: true }));
/** What the page says just happened. */
const said = () => q("#said")?.textContent ?? null;
/** A proposal's own controls (they stay in the window), and everything of the People tab's form. */
const OF_PROPOSAL = "#decide button";
const OF_FORM = "#tab button, #tab input";
/** The controls `of` that can still be pressed or typed in, by what each says. */
const live = (of: string) => [...page().querySelectorAll<HTMLButtonElement | HTMLInputElement>(of)].filter((control) => !control.disabled).map((control) => control.getAttribute("aria-label") ?? control.textContent ?? "");
/** Shows the page of the shared account, as `ME`, at `hash`, over `hooks`. */
const show = async (hooks: Hooks, hash: string) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    if (location.hash !== hash) {
        const moved = addressChanged();
        location.hash = hash;
        await moved;
    }
    world.change(ME);
    await settle();
    return hooks;
};

/**
 * Each press that waits for the chain: where it is, what is pressed (in turn), the hook that it waits on, what the
 * button says meanwhile, what the command answers when done, what the page says then, and the address it goes to
 * for saying it (`leads`; none: it stays).
 */
const LIST = `#/${ACCOUNT}/waiting`;
const PRESSES: { name: string; open: any[]; hash: string; press: string[]; of: string; hook: string; words: string; answers: unknown; says: string; leads?: string }[] = [
    { name: "Approve", open: [proposal()], hash: `#/${ACCOUNT}/waiting/7`, press: ['[data-do="approve"]'], of: OF_PROPOSAL, hook: "approve", words: "Approving…", answers: false, says: "Approved. 1 of 3 have approved." },
    { name: "Reject", open: [proposal()], hash: `#/${ACCOUNT}/waiting/7`, press: ['[data-do="reject"]'], of: OF_PROPOSAL, hook: "reject", words: "Rejecting…", answers: undefined, says: "Rejected.", leads: LIST },
    { name: "Withdraw", open: [proposal({ proposer: ME, canStillApprove: ["pia"] })], hash: `#/${ACCOUNT}/waiting/7`, press: ['[data-do="withdraw"]'], of: OF_PROPOSAL, hook: "withdraw", words: "Withdrawing…", answers: undefined, says: "Withdrawn.", leads: LIST },
    { name: "Withdraw, of a proposal that has its approvals", open: [proposal({ proposer: ME, canStillApprove: [], approvals: 3, complete: true })], hash: `#/${ACCOUNT}/waiting/7`, press: ['[data-do="withdraw"]'], of: OF_PROPOSAL, hook: "withdraw", words: "Withdrawing…", answers: undefined, says: "Withdrawn.", leads: LIST },
    { name: "Send now", open: [proposal({ canStillApprove: [], approvals: 3, complete: true })], hash: `#/${ACCOUNT}/waiting/7`, press: ['[data-do="send"]'], of: OF_PROPOSAL, hook: "sendPreApproved", words: "Sending…", answers: { sent: true }, says: "Sent." },
    { name: "the People tab's save", open: [], hash: `#/${ACCOUNT}/people`, press: ['[role="switch"][aria-label="Public"]', '[data-do="save"]', '[data-do="save"]'], of: OF_FORM, hook: "proposeSetRecord", words: "Saving…", answers: { id: 12, sendable: false }, says: "Proposed as number 12. It takes effect when all approvers have approved it: see Waiting." },
];

beforeAll(async () => {
    // THE CLOCK IS THIS FILE'S: a timer a press set would be counted, and would fire as the clock is moved on.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
afterAll(() => void vi.useRealTimers());

describe("a press that waits for the chain", () => {
    for (const one of PRESSES) {
        describe(one.name, () => {
            /** The page with the command under way: the pressed button, and what ends the command. */
            const pressed = async () => {
                const command = waited();
                const hooks = await show(hooksOf(one.open, { [one.hook]: vi.fn(() => command.promise) }), one.hash);
                for (const selector of one.press.slice(0, -1)) await press(selector);
                const timers = vi.getTimerCount();
                const button = q<HTMLButtonElement>(one.press[one.press.length - 1])!;
                button.click();
                await settle();
                return { hooks, command, button, timers };
            };

            it(`says "${one.words}" on the button, and nothing of that proposal or form can be pressed`, async () => {
                const { hooks, button } = await pressed();
                expect((hooks as any)[one.hook]).toHaveBeenCalledTimes(1);
                expect(button.isConnected && button.textContent).toBe(one.words);
                expect(live(one.of)).toEqual([]);
            });

            it("STAYS SO WHILE THE COMMAND IS NOT DONE: an hour on, by no timer of the press, with nothing said and nothing asked", async () => {
                const { hooks, button, timers } = await pressed();
                expect(vi.getTimerCount()).toBe(timers);
                const before = asked(hooks);
                await vi.advanceTimersByTimeAsync(AN_HOUR);
                await settle();
                expect(button.isConnected && button.textContent).toBe(one.words);
                expect(live(one.of)).toEqual([]);
                expect(said()).toBeNull();
                expect(asked(hooks) - before).toBe(0);
                expect(vi.getTimerCount()).toBe(timers);
            });

            it("DONE, says what happened", async () => {
                const { command } = await pressed();
                const moved = one.leads ? addressChanged() : undefined;
                command.done(one.answers);
                await moved;
                await settle();
                expect(location.hash).toBe(one.leads ?? one.hash);
                expect(said()).toBe(one.says);
            });

            it("REFUSED, says so, and its controls are back", async () => {
                const { command } = await pressed();
                command.fail(new Error("chain: the proposal has expired"));
                await settle();
                expect(said()).toMatch(/^Not \w+: the proposal has expired\.$/);
                expect(q<HTMLButtonElement>(one.press[one.press.length - 1])!.disabled).toBe(false);
                expect(q<HTMLButtonElement>(one.press[one.press.length - 1])!.textContent).not.toBe(one.words);
            });
        });
    }
});
