// A COMMAND OF A SHARED ACCOUNT'S PAGE IS DONE WHEN WHAT WAITS SHOWS WHAT IT DID, AND BY NO CLOCK. The shared
// account's hooks module (../src/account-hooks.js) as it is, over the service's plugin (the command's one send, which
// this file answers or refuses) and the client plugin as a live query meets it. The answers are bytes the plugin
// wrote in its own tests (../src/fixtures/waiting.*, kept by ../../../client-plugin/tests/page_queries.rs), as alice
// is given them:
//
//   waiting.answer                     31 of bob's is open in larimerllc, approved by bob (2 of 3 are needed)
//   waiting.rejected.answer            carol rejected 31: it stays open
//   waiting.approved.answer            carol approved 31 after all: it has its approvals, and none of them is alice's
//   waiting.own-approved.answer        ALICE approved 31: it has its approvals
//   waiting.gone.answer                31 was sent: nothing waits in larimerllc
//   waiting.other-proposed.answer      bob proposed 32 there
//   waiting.own-proposed.answer        ALICE proposed 33 there: with her approval it has one of the two it takes
//   waiting.own-rejected.answer        ALICE rejected 32: it stays open
//   waiting.own-approved-short.answer  bob proposed 34, a change of control (3 of 3), and ALICE approved it: not enough
//
// and as pat is given them, who approves alone in workshop (ray may propose there) and with ray in storeroom:
//
//   waiting.alone.own-proposed.answer   ray's 31 waits in workshop, approved by nobody; PAT proposed 32 there, which
//                                       has all it takes: pat's to send
//   waiting.alone.other-account.answer  and PAT proposed 33 in storeroom, which takes ray too: not pat's to send,
//                                       beside 32 that still is
//
// Held here, for approve, reject, withdraw, the two sends and the two proposals:
//   - THE SEND FIRST, one call. Refused, the command fails at once with the refusal as it came, and nothing is watched.
//   - Sent, the command has ONE live query of its own open, and is done at the first answer that shows what it did.
//   - An answer WITHOUT it (the list as it was; somebody else's change of the same proposal, or of the same account)
//     leaves it waiting.
//   - WHILE NO SUCH ANSWER COMES IT WAITS, however long: an hour passes on a clock this file holds, and the command
//     has neither answered nor failed, and has asked nothing.
//   - WHERE CHANGES DO NOT ARRIVE BY THEMSELVES and the answer does not show it, the command asks anew when the
//     person comes back to the page (shown again, its window focused, shown from the browser's cache), and by nothing
//     else. Where they do arrive it asks nothing anew.
//   - Done, it leaves nothing behind at the plugin, and no longer hears the person come back.
//   - A PROPOSAL'S COMMAND ANSWERS, of the proposal it made, its number and whether it is the person's to send as it
//     is (gofractally/psibase#3031): the word of that same answer about that same row, and nothing is read for it.
/* eslint-disable @typescript-eslint/no-explicit-any */
import fs from "node:fs";
import path from "node:path";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../src/account-hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => Promise<any>> };

const ME = "alice";
const ACCOUNT = "larimerllc";
const AN_HOUR = 3600e3;

type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
/** A live query the module opened at the plugin: its request, where its answers go, whether it was ended, and how often. */
type Opened = { query: Uint8Array; onItem: (item: Item) => void; onEnd?: (error?: string) => void; ended: boolean; ends: number };
let opened: Opened[] = [];
const stateHandlers = new Set<(state: State) => void>();
const sessionHandlers = new Set<(state: State) => void>();
/** The calls of the service's plugin, and the reads of the client plugin, in turn. */
let calls: any[] = [];
let reads: string[] = [];
/** What the service's plugin refuses a command with (nothing: it is sent). */
let refusal: Error | undefined;
/** The person's open proposals as a read lists them (`proposed_by`). */
let proposedBy: any[] = [];
/** Who the plugin says is signed in, to whoever asks from now on. */
let signedIn = ME;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../src/fixtures", `${name}.bin`)));
/** The plugin answers the newest query with the bytes it wrote as `name`. */
const answer = (name: string) => opened[opened.length - 1].onItem({ block: 43, pending: false, followed: true, answer: fixture(name) });
/** Everything that is due now runs: no time passes. */
const settle = async () => {
    for (let i = 0; i < 8; i++) await vi.advanceTimersByTimeAsync(0);
};
/** What became of a command by now: "waiting", or what it answered, or what it failed with. */
const became = async (command: Promise<unknown>) => {
    let now: unknown = "waiting";
    command.then(
        (value) => (now = { answered: value }),
        (error) => (now = { failed: error }),
    );
    await settle();
    return now;
};

/** A proposal as the client plugin gives one to a read (`proposal`, `proposed_by`): as it was BEFORE any command. */
const held = (over: Record<string, unknown> = {}) => ({
    id: "31",
    account: ACCOUNT,
    on_behalf_of: [],
    points_at: "0",
    proposer: "bob",
    reason: "rent for May",
    proposed: "2026-12-14T02:15:00",
    expires: "2026-12-21T02:15:00",
    expired: false,
    control: false,
    approved: [{ member: "bob", when: "2026-12-14T02:15:00" }],
    rejected: [],
    can_still_approve: [ME, "carol"],
    approvals_needed: "2",
    approvals: "1",
    complete: false,
    steps: [],
    sent_as: ACCOUNT,
    actions: [],
    ...over,
});

beforeAll(() => void vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] }));
afterAll(() => void vi.useRealTimers());
beforeEach(async () => {
    opened = [];
    stateHandlers.clear();
    sessionHandlers.clear();
    calls = [];
    refusal = undefined;
    proposedBy = [];
    signedIn = ME;
    world.plugin = {
        live: (query, onItem, onEnd) => {
            const one = { query, onItem, onEnd, ended: false, ends: 0 };
            opened.push(one);
            return () => void ((one.ended = true), one.ends++);
        },
        onState: (handler) => {
            stateHandlers.add(handler);
            handler({ status: "live", user: signedIn, reason: "" });
            return () => void stateHandlers.delete(handler);
        },
        onSession: (handler) => {
            sessionHandlers.add(handler);
            return () => void sessionHandlers.delete(handler);
        },
    };
    world.functionCall = async (call) => {
        calls.push(call);
        if (refusal) throw refusal;
    };
    // A READ ANSWERS THE CHAIN AS IT WAS BEFORE THE COMMAND, every time: no read ever shows what a command did.
    world.read = async (method, args) => {
        reads.push(method);
        return method === "proposal" ? held({ id: String(args.id) }) : method === "proposed_by" ? proposedBy : [];
    };
    // (Who the page asked about: the person signed in.)
    await hooks.awaiting(ME);
    reads = [];
});
// WHAT A TEST LEFT WAITING HEARS NOTHING OF THE NEXT ONE. Each query a test left open is answered here by a plugin
// that follows the node's events: nothing waits any more, and then a proposal of alice's does. That ends every command
// of this file but the two proposals that can never be done (the last two tests); those are told by it that changes
// arrive by themselves, so they ask nothing anew.
afterEach(async () => {
    for (const name of ["waiting.gone.answer", "waiting.own-proposed.answer"]) for (const query of opened) if (!query.ended) query.onItem({ block: 99, pending: false, followed: true, answer: fixture(name) });
    await settle();
});

/** What the People tab hands over for a change of the record. */
const NEXT = { members: [{ account: "alice", level: "approve", label: "" }], needed: 2, control: 3, public: false, lifetime: 604800 };
/** The answers that leave a command about 31 waiting: the list as it was, and other people's changes of 31. */
const NOT_31 = ["waiting.answer", "waiting.rejected.answer", "waiting.approved.answer"];
/**
 * Every command: its send, the one call it makes, the answers that do NOT show what it did (in turn), the answer
 * that does, and what the command answers then.
 */
const COMMANDS: { name: string; send: () => Promise<unknown>; call: [string, unknown[]]; not: string[]; done: string; answers: unknown }[] = [
    { name: "approve, which completes it", send: () => hooks.approve(31), call: ["approve", [31n]], not: NOT_31, done: "waiting.own-approved.answer", answers: true },
    { name: "approve, short of its approvals", send: () => hooks.approve(34), call: ["approve", [34n]], not: [], done: "waiting.own-approved-short.answer", answers: false },
    { name: "approve of what is closed meanwhile", send: () => hooks.approve(31), call: ["approve", [31n]], not: NOT_31, done: "waiting.gone.answer", answers: false },
    { name: "reject, after which it stays open", send: () => hooks.reject(32, "no"), call: ["reject", [32n, "no"]], not: ["waiting.other-proposed.answer", "waiting.own-proposed.answer"], done: "waiting.own-rejected.answer", answers: undefined },
    { name: "reject, which closes it", send: () => hooks.reject(31, ""), call: ["reject", [31n, ""]], not: NOT_31, done: "waiting.gone.answer", answers: undefined },
    { name: "withdraw", send: () => hooks.withdraw(31), call: ["withdraw", [31n]], not: [...NOT_31, "waiting.own-approved.answer"], done: "waiting.gone.answer", answers: undefined },
    { name: "the account's own send", send: () => hooks.sendPreApproved(31), call: ["sendPreApproved", [ACCOUNT, 31n]], not: [...NOT_31, "waiting.own-approved.answer"], done: "waiting.gone.answer", answers: { sent: true } },
    { name: "the person's own send", send: () => hooks.payAndSend(31), call: ["payAndSend", [31n]], not: [...NOT_31, "waiting.own-approved.answer"], done: "waiting.gone.answer", answers: undefined },
    {
        name: "a change of the record, proposed",
        send: () => hooks.proposeSetRecord(ACCOUNT, NEXT, ""),
        call: ["proposeSetRecord", [ACCOUNT, [{ account: "alice", level: "approve", label: "" }], 2, 3, false, 604800, ""]],
        not: ["waiting.answer", "waiting.gone.answer", "waiting.other-proposed.answer"],
        done: "waiting.own-proposed.answer",
        answers: { id: 33, sendable: false },
    },
    {
        name: "people invited, proposed",
        send: () => hooks.proposeInviteMembers(ACCOUNT, [{ account: "erin", level: "view" }], ""),
        call: ["proposeInviteMembers", [ACCOUNT, [{ account: "erin", level: "view" }], ""]],
        not: ["waiting.answer", "waiting.gone.answer", "waiting.other-proposed.answer"],
        done: "waiting.own-proposed.answer",
        answers: { id: 33, sendable: false },
    },
];

describe("a command of a shared account's page is done when what waits shows what it did", () => {
    for (const one of COMMANDS) {
        describe(one.name, () => {
            it("is ONE call of the service's plugin, and then ONE live query of its own, asked in the bytes the plugin's tests prepare", async () => {
                const command = one.send();
                expect(await became(command)).toBe("waiting");
                expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: one.call[0], params: one.call[1] }]);
                expect(opened.map((query) => [...query.query])).toEqual([[...fixture("waiting.request")]]);
            });

            it("is done by the FIRST answer where that one shows what it did", async () => {
                const command = one.send();
                await settle();
                answer(one.done);
                expect(await became(command)).toStrictEqual({ answered: one.answers });
            });

            it("is not done by an answer that does not show what it did, and is done by a later one that does", async () => {
                const command = one.send();
                await settle();
                for (const name of one.not) {
                    answer(name);
                    expect(await became(command), name).toBe("waiting");
                }
                answer(one.done);
                expect(await became(command)).toStrictEqual({ answered: one.answers });
            });

            it("WAITS WHILE NO SUCH ANSWER COMES, AND BY NO CLOCK: no timer is set, and an hour on it has neither answered nor failed, and has asked nothing", async () => {
                const command = one.send();
                await settle();
                if (one.not.length) answer(one.not[0]);
                await settle();
                expect(vi.getTimerCount()).toBe(0);
                const asked = [calls.length, reads.length, opened.length];
                await vi.advanceTimersByTimeAsync(AN_HOUR);
                expect(await became(command)).toBe("waiting");
                expect([calls.length, reads.length, opened.length]).toEqual(asked);
                expect(vi.getTimerCount()).toBe(0);
                // (And the answer still ends it.)
                answer(one.done);
                expect(await became(command)).toStrictEqual({ answered: one.answers });
            });

            it("REFUSED, fails at once with the refusal as it came: nothing is watched, and nothing more is sent", async () => {
                refusal = Object.assign(new Error("node-refused: as the service says it"), { name: "PluginError", pluginId: { service: "supervisor", plugin: "roles" } });
                const command = one.send();
                expect(await became(command)).toStrictEqual({ failed: refusal });
                expect(calls.map((call) => call.method)).toEqual([one.call[0]]);
                expect(opened.length).toBe(0);
            });

            it("DONE, LEAVES NOTHING BEHIND: its live query is ended, and neither the plugin's state nor its session is listened to", async () => {
                const command = one.send();
                await settle();
                expect([opened.length, opened[0]?.ended, stateHandlers.size, sessionHandlers.size]).toEqual([1, false, 1, 1]);
                answer(one.done);
                await became(command);
                expect([opened.length, opened[0].ended, stateHandlers.size, sessionHandlers.size]).toEqual([1, true, 0, 0]);
            });
        });
    }

    // WHERE CHANGES DO NOT ARRIVE BY THEMSELVES (the plugin does not follow the node's events) the first answer of the
    // command's query is a read made after the send was taken, and shows it. The one case it does not: another node
    // answered that read, a block behind. Then nothing more comes by itself, and no clock asks: the command asks anew
    // when the person comes back to the page.
    const BACK: [string, () => void][] = [
        ["the page is shown again", () => world.shown(true)],
        ["its window is focused", () => void window.dispatchEvent(new Event("focus"))],
        ["it is shown from the browser's cache", () => void window.dispatchEvent(new Event("pageshow"))],
    ];
    /** The plugin answers the newest query as `name`, saying that it does not follow the node's events. */
    const unfollowed = (name: string) => opened[opened.length - 1].onItem({ block: 43, pending: false, followed: false, answer: fixture(name) });

    for (const [how, back] of BACK)
        it(`NOT FOLLOWED, and the answer does not show it: asked anew when ${how}, and done by the answer that shows it`, async () => {
            const command = hooks.withdraw(31);
            await settle();
            unfollowed("waiting.answer");
            expect(await became(command)).toBe("waiting");
            expect(opened.map((query) => query.ended)).toEqual([false]);
            back();
            await settle();
            expect(opened.map((query) => query.ended)).toEqual([true, false]);
            expect(await became(command)).toBe("waiting");
            unfollowed("waiting.gone.answer");
            expect(await became(command)).toStrictEqual({ answered: undefined });
            expect(opened.map((query) => query.ended)).toEqual([true, true]);
        });

    it("FOLLOWED, it asks nothing anew however the person comes back: the change arrives by itself", async () => {
        const command = hooks.withdraw(31);
        await settle();
        answer("waiting.answer");
        for (const [, back] of BACK) back();
        expect(await became(command)).toBe("waiting");
        expect(opened.map((query) => query.ended)).toEqual([false]);
    });

    it("not followed, it asks nothing anew when the page goes to the back", async () => {
        const command = hooks.withdraw(31);
        await settle();
        unfollowed("waiting.answer");
        world.shown(false);
        expect(await became(command)).toBe("waiting");
        expect(opened.map((query) => query.ended)).toEqual([false]);
    });

    it("DONE, it no longer hears the person come back: nothing is asked for a command that ended", async () => {
        const command = hooks.withdraw(31);
        await settle();
        unfollowed("waiting.answer");
        world.shown(true);
        await settle();
        unfollowed("waiting.gone.answer");
        expect(await became(command)).toStrictEqual({ answered: undefined });
        for (const [, back] of BACK) back();
        await settle();
        expect(opened.map((query) => query.ended)).toEqual([true, true]);
    });

    it("not followed, it asks nothing anew at a window that is focused while the page is not in front", async () => {
        const command = hooks.withdraw(31);
        await settle();
        unfollowed("waiting.answer");
        // (The document says so for as long as this test runs: its own answer is on its prototype, and is back after.)
        Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
        try {
            window.dispatchEvent(new Event("focus"));
            window.dispatchEvent(new Event("pageshow"));
            expect(await became(command)).toBe("waiting");
            expect(opened.map((query) => query.ended)).toEqual([false]);
        } finally {
            delete (document as any).visibilityState;
        }
        expect(document.visibilityState).toBe("visible");
    });

    it("DONE, what its query still tells is not heard: the query was ended once, and nothing else is", async () => {
        const command = hooks.withdraw(31);
        await settle();
        answer("waiting.gone.answer");
        expect(await became(command)).toStrictEqual({ answered: undefined });
        opened[0].onItem({ block: 44, pending: false, followed: true, answer: fixture("waiting.gone.answer") });
        opened[0].onItem({ block: 45, pending: false, followed: false, answer: fixture("waiting.answer") });
        for (const [, back] of BACK) back();
        await settle();
        expect(opened.map((query) => query.ends)).toEqual([1]);
    });

    it("an answer that cannot be read is as one that says changes do not arrive: asked anew when the person comes back", async () => {
        const command = hooks.withdraw(31);
        await settle();
        opened[0].onItem({ block: 44, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        expect(await became(command)).toBe("waiting");
        world.shown(true);
        await settle();
        expect(opened.map((query) => query.ended)).toEqual([true, false]);
    });

    it("an answer that cannot be read shows nothing: the command waits on", async () => {
        const command = hooks.withdraw(31);
        await settle();
        opened[0].onItem({ block: 44, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        expect(await became(command)).toBe("waiting");
        answer("waiting.gone.answer");
        expect(await became(command)).toStrictEqual({ answered: undefined });
    });

    it("a proposal is open no more when IT is not among what waits, whatever else waits there", async () => {
        const command = hooks.withdraw(31);
        await settle();
        answer("waiting.other-proposed.answer");
        expect(await became(command)).toStrictEqual({ answered: undefined });
    });

    it("a proposal of the person's that was open BEFORE the command is not the one it made", async () => {
        proposedBy = [held({ id: "33", proposer: ME })];
        const command = hooks.proposeInviteMembers(ACCOUNT, [{ account: "erin", level: "view" }], "");
        await settle();
        answer("waiting.own-proposed.answer");
        expect(await became(command)).toBe("waiting");
    });

    it("a proposal of the person's in ANOTHER account is not the one it made", async () => {
        const command = hooks.proposeInviteMembers("teamtwo", [{ account: "erin", level: "view" }], "");
        await settle();
        answer("waiting.own-proposed.answer");
        expect(await became(command)).toBe("waiting");
    });
});

// WHETHER WHAT WAS PROPOSED IS THE PERSON'S TO SEND AS IT IS (the row's `sendable`: it has the approvals it takes, and
// the person may send). The page's save says what the proposal still takes by it. It is the word of the answer that
// showed the proposal, about that proposal's own row: not of another row of that answer, and nothing is read for it.
describe("what a proposal's command answers of the proposal it made (as pat, who approves alone in workshop)", () => {
    beforeEach(async () => {
        signedIn = "pat";
        await hooks.awaiting("pat");
        reads = [];
    });

    it("ITS NUMBER, AND THAT IT IS THE PERSON'S TO SEND where their own approval is all it takes: beside somebody else's that waits there and is not", async () => {
        const command = hooks.proposeSetRecord("workshop", NEXT, "");
        await settle();
        answer("waiting.alone.own-proposed.answer");
        expect(await became(command)).toStrictEqual({ answered: { id: 32, sendable: true } });
    });

    it("AND THAT IT IS NOT where it takes somebody else's approval too: beside a proposal of theirs in another account that is", async () => {
        proposedBy = [held({ id: "32", account: "workshop", proposer: "pat" })];
        const command = hooks.proposeSetRecord("storeroom", NEXT, "");
        await settle();
        answer("waiting.alone.other-account.answer");
        expect(await became(command)).toStrictEqual({ answered: { id: 33, sendable: false } });
    });

    it("NOTHING IS READ FOR IT: what the person had open is read before the send, and nothing after it", async () => {
        const command = hooks.proposeSetRecord("workshop", NEXT, "");
        await settle();
        expect([calls.map((call) => call.method), reads]).toEqual([["proposeSetRecord"], ["proposed_by"]]);
        answer("waiting.alone.own-proposed.answer");
        await became(command);
        expect(reads).toEqual(["proposed_by"]);
    });
});
