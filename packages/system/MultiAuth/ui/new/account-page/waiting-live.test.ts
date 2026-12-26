// THE WAITING LIST OF A SHARED ACCOUNT IS READ AGAIN WHEN ITS HOOKS TELL A CHANGE, AND BY NO CLOCK. The account
// page's own module (packages/system/AuthSig/ui/site/main.js) over hooks the test answers, drawn in happy-dom. No
// browser, no plugin, no node. What is held here is what the page ASKS of its hooks, and when:
//
//   - NOTHING IS ASKED WHILE NOTHING HAPPENS: a minute passes on a clock this file holds and no hook is called;
//   - while the Waiting tab of a shared account is shown the page has ONE watch open (`onWaitingChanged`), for the
//     account of its address; the watch is CLOSED when the page is no longer shown, at another tab, at another
//     account and when nobody is signed in, and one is opened anew when the page is shown again or is back at the
//     tab;
//   - told (the watch's first word, and each change after it), the page reads its lists again and draws what is
//     there now, while the list is in front: not with a proposal open, and not over something it just said;
//   - what a watch that was closed still tells is not heard;
//   - where the hooks say that changes do NOT arrive by themselves, nothing is read by the clock either: when the
//     person comes back to the page (focus, a page shown again from the browser's cache) the watch is opened anew;
//     a watch whose changes do arrive is left as it is.
//
// (That closing a watch ends the plugin's live query, and what the hooks tell from the plugin's answers, is held
// over the hooks module itself: waiting-hook.test.ts.)
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "bob";
const ACCOUNT = "larimer1";
const OTHER = "larimer2";
const DAY = 86400e3;
/** As long as the clock is watched for: a minute and a second. */
const A_MINUTE = 61_000;

const TOLD = { title: "tokens: credit", unknown: true, sections: [], cautions: [], compared: true };
const proposal = (over: Record<string, unknown> = {}): any => ({
    id: 7,
    account: ACCOUNT,
    onBehalfOf: [],
    proposer: "alice",
    reason: "",
    proposed: new Date(Date.now() - 3600e3),
    expires: new Date(Date.now() + 3 * DAY),
    expired: false,
    control: false,
    approved: [{ member: "alice", when: new Date(Date.now() - 3600e3) }],
    rejected: [],
    canStillApprove: [ME, "carol"],
    approvalsNeeded: 2,
    approvals: 1,
    complete: false,
    steps: [{ account: ACCOUNT, have: 1, needed: 2 }],
    sentAs: ACCOUNT,
    actions: [{ sender: ACCOUNT, service: "tokens", method: "credit", rawData: new Uint8Array([1]) }],
    ...over,
});

/** A watch the page asked its hooks for: the account, what to tell, and whether the page closed it. */
type Watch = { account: string; tell: (state: { followed: boolean }) => void; stopped: boolean };
let watches: Watch[] = [];
/** The hooks of a shared account with the open proposals `open`: every one counted. */
const hooksOf = (open: any[]) => ({
    answeredAs: vi.fn(async (_account: string, told: string) => told),
    mayAct: vi.fn(async () => "approve"),
    awaiting: vi.fn(async (who: string) => open.filter((p) => p.canStillApprove.includes(who))),
    proposedBy: vi.fn(async (who: string) => open.filter((p) => p.proposer === who)),
    proposalsOf: vi.fn(async () => open),
    history: vi.fn(async () => []),
    readyOf: vi.fn(async () => open.filter((p) => p.complete)),
    proposal: vi.fn(async (id: number) => open.find((p) => p.id === id) ?? null),
    describe: vi.fn(async () => structuredClone(TOLD)),
    // (The People tab's one reading.)
    record: vi.fn(async (account: string) => ({
        account,
        status: "ok",
        members: [ME, "alice", "carol"].map((member) => ({ account: member, level: "approve", label: "" })),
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
    reject: vi.fn(async () => {}),
    nameOf: (account: string) => account,
    onWaitingChanged: vi.fn((account: string, tell: Watch["tell"]) => {
        const watch = { account, tell, stopped: false };
        watches.push(watch);
        return () => void (watch.stopped = true);
    }),
});
type Hooks = ReturnType<typeof hooksOf>;
/** How often the page asked its hooks for anything at all. */
const asked = (hooks: Hooks) => Object.values(hooks).reduce((sum, hook) => sum + (vi.isMockFunction(hook) ? hook.mock.calls.length : 0), 0);
/** How often the page read its lists (each reading asks what waits for the person once). */
const readings = (hooks: Hooks) => hooks.awaiting.mock.calls.length;
/** The watches, as (account, closed). */
const held = () => watches.map((watch) => [watch.account, watch.stopped]);

const page = () => document.getElementById("page")!;
const q = <T extends HTMLElement = HTMLElement>(selector: string) => page().querySelector<T>(selector);
const go = async (hash: string) => {
    location.hash = hash;
    await settle();
};
/** Shows the page of the shared account, as `ME`, at `hash`, over `hooks`. */
const show = async (hooks: Hooks, hash = `#/${ACCOUNT}/waiting`) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    watches = [];
    location.hash = hash;
    world.change(ME);
    await settle();
    return hooks;
};

beforeAll(async () => {
    // THE CLOCK IS THIS FILE'S, for the one thing it is watched for: a timer the page set would fire as it is moved
    // on, and what it asked would be counted.
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(() => {
    world.shown(true);
});

describe("the Waiting list of a shared account", () => {
    it("asks nothing while nothing happens: a minute passes on the clock and no hook is called", async () => {
        const hooks = await show(hooksOf([proposal()]));
        expect(q(`[data-proposal="7"]`)).not.toBeNull();
        const before = asked(hooks);
        vi.advanceTimersByTime(A_MINUTE);
        await settle();
        expect(asked(hooks) - before).toBe(0);
    });

    it("has one watch open, for the account of its address, while its Waiting tab is shown", async () => {
        await show(hooksOf([proposal()]));
        expect(held()).toEqual([[ACCOUNT, false]]);
        // (A proposal of the tab opened, and the list again: the same tab, the same watch.)
        await go(`#/${ACCOUNT}/waiting/7`);
        await go(`#/${ACCOUNT}/waiting`);
        expect(held()).toEqual([[ACCOUNT, false]]);
    });

    it("closes its watch at another tab of the account, and opens one anew back at Waiting", async () => {
        await show(hooksOf([proposal()]));
        await go(`#/${ACCOUNT}/people`);
        expect(q(`#tab[data-tab="people"]`)).not.toBeNull();
        expect(held()).toEqual([[ACCOUNT, true]]);
        await go(`#/${ACCOUNT}/waiting`);
        expect(held()).toEqual([
            [ACCOUNT, true],
            [ACCOUNT, false],
        ]);
    });

    it("closes its watch at another account, and when nobody is signed in", async () => {
        const hooks = await show(hooksOf([proposal()]));
        await go(`#/${OTHER}/waiting`);
        expect(held()).toEqual([
            [ACCOUNT, true],
            [OTHER, false],
        ]);
        world.change(null);
        await settle();
        expect(held()).toEqual([
            [ACCOUNT, true],
            [OTHER, true],
        ]);
        expect(hooks.onWaitingChanged).toHaveBeenCalledTimes(2);
    });

    it("closes its watch when the page is no longer shown, and opens one anew when it is shown again", async () => {
        await show(hooksOf([proposal()]));
        world.shown(false);
        await settle();
        expect(held()).toEqual([[ACCOUNT, true]]);
        world.shown(true);
        await settle();
        expect(held()).toEqual([
            [ACCOUNT, true],
            [ACCOUNT, false],
        ]);
    });

    it("told, reads its lists again and draws what is there now: at the watch's first word and at each change after it", async () => {
        const open = [proposal()];
        const hooks = await show(hooksOf(open));
        const before = readings(hooks);
        watches[0].tell({ followed: true });
        await settle();
        expect(readings(hooks) - before).toBe(1);
        open.push(proposal({ id: 8, proposer: "carol", approved: [{ member: "carol", when: new Date() }], canStillApprove: [ME, "alice"] }));
        watches[0].tell({ followed: true });
        await settle();
        expect(readings(hooks) - before).toBe(2);
        expect(q(`[data-proposal="8"]`)).not.toBeNull();
        // And what went is no longer drawn.
        open.shift();
        watches[0].tell({ followed: true });
        await settle();
        expect(q(`[data-proposal="7"]`)).toBeNull();
    });

    it("told with a proposal open, reads nothing: what the person is reading stays", async () => {
        const hooks = await show(hooksOf([proposal()]), `#/${ACCOUNT}/waiting/7`);
        expect(q(".decide")).not.toBeNull();
        const before = asked(hooks);
        watches[0].tell({ followed: true });
        await settle();
        expect(asked(hooks) - before).toBe(0);
        expect(q(".decide")).not.toBeNull();
    });

    it("told over something it just said, reads nothing: what was said stays", async () => {
        const hooks = await show(hooksOf([proposal()]), `#/${ACCOUNT}/waiting/7`);
        q(`.decide [data-do="reject"]`)!.click();
        await settle();
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting`);
        expect(q("#said")!.textContent).toBe("Rejected.");
        const before = asked(hooks);
        watches[0].tell({ followed: true });
        await settle();
        expect(asked(hooks) - before).toBe(0);
        expect(q("#said")!.textContent).toBe("Rejected.");
    });

    it("does not hear what a watch it closed still tells", async () => {
        const hooks = await show(hooksOf([proposal()]));
        await go(`#/${OTHER}/waiting`);
        const before = asked(hooks);
        watches[0].tell({ followed: true });
        await settle();
        expect(asked(hooks) - before).toBe(0);
    });

    it("where changes do not arrive by themselves, reads by no clock: the watch is opened anew when the person comes back to the page", async () => {
        const hooks = await show(hooksOf([proposal()]));
        watches[0].tell({ followed: false });
        await settle();
        const before = asked(hooks);
        vi.advanceTimersByTime(A_MINUTE);
        await settle();
        expect(asked(hooks) - before).toBe(0);
        for (const [event, count] of [
            ["focus", 2],
            ["pageshow", 3],
        ] as const) {
            window.dispatchEvent(new Event(event));
            await settle();
            expect(held(), event).toEqual([...Array.from({ length: count - 1 }, () => [ACCOUNT, true]), [ACCOUNT, false]]);
            // (The new watch's first word is what reads the list again.)
            const read = readings(hooks);
            watches[count - 1].tell({ followed: false });
            await settle();
            expect(readings(hooks) - read, event).toBe(1);
        }
    });

    it("leaves a watch whose changes do arrive as it is when the person comes back to the page", async () => {
        const hooks = await show(hooksOf([proposal()]));
        watches[0].tell({ followed: true });
        await settle();
        const before = asked(hooks);
        window.dispatchEvent(new Event("focus"));
        window.dispatchEvent(new Event("pageshow"));
        await settle();
        expect(held()).toEqual([[ACCOUNT, false]]);
        expect(asked(hooks) - before).toBe(0);
    });
});
