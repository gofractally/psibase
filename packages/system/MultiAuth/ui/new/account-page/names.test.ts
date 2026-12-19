// THE SHARED ACCOUNT'S HOOKS MODULE (../../site/hooks.js) AND WHAT ACCOUNTS ARE CALLED (long names,
// gofractally/psibase#2608, #2718 item 8). The service, the client plugin's reads and the plugin's `describe` say an
// account as the text of its number, which is no name where the name does not fit the number: `#` and 13 characters.
// The module asks the client plugin for names (`names`: one call, each account answered by its name, and by the
// same name whichever of its texts it came as), and:
//   - what an action would do is shown with names: its title, its lines, its cautions; never in what somebody wrote;
//   - whether two texts are one account is decided by their answers, never by their letters;
//   - every account of what a read answers reaches the page by its name: the page holds names (who is signed in, the
//     account of its address) and tells whose a thing is by holding the two against one another
//     (./names-page.test.ts draws that page over this module).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

/** The accounts the host can name, by the text of their numbers. */
const NAMES: Record<string, string> = { "#nocuqinptieqa": "tkpklnzl", "#kqeh35ftkuwaa": "our-team-of-2026-treasur", "#lahl5g6q6hxia": "tkbznonku", "#mmmmmmmmmmmma": "late-team-2026", "#sssssssssssaa": "roles-by-vote1" };
const [PERSON, TEAM, OTHER, RULES] = ["#nocuqinptieqa", "#kqeh35ftkuwaa", "#lahl5g6q6hxia", "#sssssssssssaa"];
/** An account that is no row of the Accounts service: the host has no name for it. */
const NAMELESS = "#zzzzzzzzzzzza";

/** Every `names` the module asked: the accounts of each call. */
let asked: string[][] = [];
/** Every other read it made: the methods, in order. */
let read: string[] = [];
let calls: any[] = [];
/** The client plugin: `names` as that plugin answers it, and `others` for the rest. */
const plugin = (others: (method: string, args: any) => any = () => undefined, names: (accounts: string[]) => any = (accounts) => accounts.map((account) => NAMES[account] ?? account)) => {
    world.read = async (method, args) => {
        if (method === "names") {
            asked.push([...(args.accounts as string[])]);
            return names(args.accounts as string[]);
        }
        read.push(method);
        return others(method, args);
    };
};
const sorted = (texts: string[]) => [...texts].sort();

beforeEach(() => {
    asked = [];
    read = [];
    calls = [];
    world.preLoadPlugins = async () => {};
    plugin();
});

const line = (name: string, value: string, over: Record<string, unknown> = {}) => ({ name, value, now: undefined, change: "", label: "", labelNow: undefined, ...over });
const ACTION = { sender: TEAM, service: "auth-multi", method: "setRecord", rawData: new Uint8Array([1, 2, 3]) };
/** What the plugin's `describe` answers of a change of the team's people: every account as the text of its number. */
const DESCRIBED = {
    known: true,
    title: `Change who controls ${TEAM}: 3 of 3, 3 listed, public`,
    sections: [
        {
            title: "People",
            lines: [
                line("prod", "Approve"),
                // (Somebody the change would add, with a label somebody wrote.)
                line(PERSON, "Approve", { now: "Not in it", change: "added", label: `${OTHER} asked for it`, labelNow: `${OTHER}` }),
                line(`${OTHER} with Key …9f3a`, "Approve"),
                line(NAMELESS, "View"),
                line("Keys", "None"),
            ],
        },
        { title: "Invited", lines: [line(PERSON, "Approve", { change: "added" })] },
        { title: "Rules", lines: [line("Named by", OTHER, { now: "Its own list", change: "changed" }), line("To send", "3 of 3", { now: `As ${OTHER} set it`, change: "changed" })] },
    ],
    cautions: [`${TEAM} would be public. It is meant for an audit.`],
    quoted: `pay ${PERSON} back`,
    says: undefined,
    compared: true,
};
const describing = (answer: any = DESCRIBED) => {
    world.functionCall = async (call) => {
        calls.push(call);
        return structuredClone(answer);
    };
};

describe("what an action would do says accounts by name", () => {
    it("in its title, its lines and its cautions, with ONE asking for all of them; what somebody wrote is left as written", async () => {
        describing();
        const told = await hooks.describe(ACTION);
        expect(told.title).toBe("Change who controls our-team-of-2026-treasur: 3 of 3, 3 listed, public");
        expect(told.sections[0].lines.map((l: any) => l.name)).toEqual(["prod", "tkpklnzl", "tkbznonku with Key …9f3a", NAMELESS, "Keys"]);
        expect(told.sections[1].lines.map((l: any) => l.name)).toEqual(["tkpklnzl"]);
        expect(told.sections[2].lines.map((l: any) => [l.value, l.now])).toEqual([
            ["tkbznonku", "Its own list"],
            ["3 of 3", "As tkbznonku set it"],
        ]);
        expect(told.cautions).toEqual(["our-team-of-2026-treasur would be public. It is meant for an audit."]);
        // THEIR words: a label and a reason are whoever wrote them's, and are shown as they wrote them.
        expect([told.sections[0].lines[1].label, told.sections[0].lines[1].labelNow, told.quoted]).toEqual([`${OTHER} asked for it`, OTHER, `pay ${PERSON} back`]);
        // One asking, for each account once.
        expect(asked.map(sorted)).toEqual([sorted([TEAM, PERSON, OTHER, NAMELESS])]);
    });

    it("asks for no names where the plugin names nobody by a number", async () => {
        // (A longer word that only begins as the text of a number does is not one.)
        const plain = { ...structuredClone(DESCRIBED), title: "Change who controls larimer1: 2 of 3", sections: [{ title: "People", lines: [line("alice", "Approve"), line(`${TEAM}2`, "View"), line("Keys", "None")] }], cautions: [] };
        describing(plain);
        const told = await hooks.describe({ ...ACTION, sender: "larimer1" });
        expect(told.sections).toEqual(plain.sections);
        expect(asked).toEqual([]);
    });

    it("leaves an account the host cannot name as the service says it, and names the others", async () => {
        describing({ ...structuredClone(DESCRIBED), title: `Invite people to ${NAMELESS}`, sections: [{ title: "Invited", lines: [line(NAMELESS, "View"), line(PERSON, "Approve")] }], cautions: [] });
        const told = await hooks.describe({ ...ACTION, sender: NAMELESS });
        expect([told.title, ...told.sections[0].lines.map((l: any) => l.name)]).toEqual([`Invite people to ${NAMELESS}`, NAMELESS, "tkpklnzl"]);
    });

    it("shows what the service says as it came where the plugin gives no names at all: the action is described all the same", async () => {
        describing();
        plugin(undefined, () => {
            throw new Error("this host names no account");
        });
        const told = await hooks.describe(ACTION);
        expect(told).toMatchObject({ title: DESCRIBED.title, unknown: false, cautions: DESCRIBED.cautions });
        expect(told.sections[0].lines.map((l: any) => l.name)).toEqual(DESCRIBED.sections[0].lines.map((l) => l.name));
    });

    it("and `nameOf` then gives the page the names that description learned: the account's own too", async () => {
        const late = "#mmmmmmmmmmmma";
        // (An action of another service: nothing that is said of it names an account. Its sender is the account.)
        describing({ known: false, title: "tokens: credit", sections: [], cautions: [], quoted: undefined, says: undefined, compared: true });
        expect(hooks.nameOf(late)).toBe(late);
        await hooks.describe({ ...ACTION, sender: late, service: "tokens", method: "credit" });
        expect(asked).toEqual([[late]]);
        expect(hooks.nameOf(late)).toBe("late-team-2026");
        // (A name is its own.)
        expect(hooks.nameOf("alice")).toBe("alice");
    });
});

describe("whose approval, and whose proposal, is found by the account and not by its letters", () => {
    /** The person signed in, as the host names them; the service says them as PERSON. */
    const ME = "tkpklnzl";
    /** A proposal as the client plugin gives one to a page. */
    const held = (over: Record<string, unknown> = {}) => ({
        id: "7",
        account: TEAM,
        on_behalf_of: [],
        points_at: "0",
        proposer: "alice",
        reason: "",
        proposed: "2026-12-14T02:15:00",
        expires: "2026-12-21T02:15:00",
        expired: false,
        control: false,
        approved: [{ member: "alice", when: "2026-12-14T02:15:00" }],
        rejected: [],
        can_still_approve: [PERSON],
        approvals_needed: "2",
        approvals: "1",
        complete: false,
        steps: [],
        sent_as: TEAM,
        actions: [],
        ...over,
    });
    /** What the service has: the one proposal (`proposal`), and the person's own (`proposed_by`). */
    let now: Record<string, unknown> | null = held();
    let mine: Record<string, unknown>[] = [];
    const serving = async (names?: (accounts: string[]) => any, as = ME) => {
        plugin((method) => (method === "proposal" ? now : method === "proposed_by" ? mine : []), names);
        world.functionCall = async (call) => void calls.push(call);
        // (Who the page asked about: the person signed in.)
        await hooks.awaiting(as);
        read = [];
    };
    /** Lets every wait of the module run out, then answers what `doing` came to. */
    const settled = async (doing: Promise<any>) => {
        const came = doing.then(
            (value) => ({ value }),
            (error: Error) => ({ error: error.message }),
        );
        await vi.runAllTimersAsync();
        return came;
    };
    const times = (method: string) => read.filter((m) => m === method).length;

    beforeEach(() => {
        vi.useFakeTimers();
        now = held();
        mine = [];
    });
    afterEach(() => void vi.useRealTimers());

    it("the person's approval is seen at the first reading, though the service says them as the text of a number", async () => {
        await serving();
        now = held({ approved: [...(held().approved as any[]), { member: PERSON, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "2", complete: true });
        expect(await settled(hooks.approve(7))).toEqual({ value: true });
        expect(times("proposal")).toBe(1);
    });

    it("another member's approval is not the person's: the wait goes on to its end", async () => {
        await serving();
        now = held({ approved: [...(held().approved as any[]), { member: OTHER, when: "2026-12-14T04:15:00" }] });
        expect(await settled(hooks.approve(7))).toEqual({ value: false });
        expect(times("proposal")).toBe(24);
    });

    it("the person's rejection is seen at the first reading the same way", async () => {
        await serving();
        now = held({ rejected: [{ member: PERSON, when: "2026-12-14T04:15:00", reason: "no" }] });
        expect(await settled(hooks.reject(7, "no"))).toEqual({ value: undefined });
        expect(times("proposal")).toBe(1);
    });

    it("a change proposed to an account is found again by the account, whichever text names it, and no other account's is taken for it", async () => {
        await serving();
        world.functionCall = async (call) => {
            calls.push(call);
            // (The newer one is another account's.)
            mine = [held({ id: "57", account: "larimer1" }), held({ id: "41", account: TEAM })];
        };
        expect(await settled(hooks.proposeSetRecord("our-team-of-2026-treasur", { members: [], needed: 2, control: 2, public: false, lifetime: 604800 }, "why"))).toEqual({ value: 41 });
        // (Read before the change was sent, and once after.)
        expect(times("proposed_by")).toBe(2);
    });

    it("a proposal of the account that was there before is not the new one: the wait goes on until the new one is listed", async () => {
        await serving();
        const old = held({ id: "30", account: TEAM });
        mine = [old];
        let sent = 0;
        world.functionCall = async (call) => {
            calls.push(call);
            // (Listed at the second reading after it was sent, not at the first.)
            sent = times("proposed_by");
        };
        plugin((method) => (method !== "proposed_by" ? [] : sent && times("proposed_by") > sent + 1 ? [old, held({ id: "41", account: TEAM })] : [old]));
        expect(await settled(hooks.proposeSetRecord("our-team-of-2026-treasur", { members: [], needed: 2, control: 2, public: false, lifetime: 604800 }, "why"))).toEqual({ value: 41 });
        expect(times("proposed_by")).toBe(3);
    });

    it("an invitation proposed to an account is found again the same way", async () => {
        await serving();
        world.functionCall = async (call) => {
            calls.push(call);
            mine = [held({ id: "58", account: "larimer1" }), held({ id: "43", account: TEAM })];
        };
        expect(await settled(hooks.proposeInviteMembers("our-team-of-2026-treasur", [{ account: "erin", level: "view" }], "why"))).toEqual({ value: 43 });
        expect(times("proposed_by")).toBe(2);
    });

    it("and all of it the same where the page holds the person, or the account, as the text of a number", async () => {
        await serving(undefined, PERSON);
        now = held({ approved: [...(held().approved as any[]), { member: PERSON, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "2", complete: true });
        expect(await settled(hooks.approve(7))).toEqual({ value: true });
        now = held({ rejected: [{ member: PERSON, when: "2026-12-14T04:15:00", reason: "no" }] });
        expect(await settled(hooks.reject(7, "no"))).toEqual({ value: undefined });
        expect(times("proposal")).toBe(2);
        world.functionCall = async (call) => {
            calls.push(call);
            mine = [held({ id: "57", account: "larimer1" }), held({ id: "41", account: TEAM })];
        };
        expect(await settled(hooks.proposeSetRecord(TEAM, { members: [], needed: 2, control: 2, public: false, lifetime: 604800 }, "why"))).toEqual({ value: 41 });
        mine = [];
        world.functionCall = async (call) => {
            calls.push(call);
            mine = [held({ id: "58", account: "larimer1" }), held({ id: "43", account: TEAM })];
        };
        expect(await settled(hooks.proposeInviteMembers(TEAM, [{ account: "erin", level: "view" }], "why"))).toEqual({ value: 43 });
        expect(times("proposed_by")).toBe(4);
    });

    it("where the plugin gives no names, or not one for each account, the texts are held against one another as they came", async () => {
        for (const names of [
            () => {
                throw new Error("this host names no account");
            },
            () => [],
        ]) {
            await serving(names);
            // (The service says the person by the same text the host does.)
            now = held({ approved: [{ member: ME, when: "2026-12-14T04:15:00" }], complete: true });
            expect(await settled(hooks.approve(7))).toEqual({ value: true });
            expect(times("proposal")).toBe(1);
        }
    });
});

describe("every account of what the reads answer reaches the page by its name", () => {
    /** The page's own texts: who is signed in, and the account of its address. Names. */
    const [ME, ACCOUNT] = ["tkpklnzl", "our-team-of-2026-treasur"];
    const WHEN = "2026-12-14T02:15:00";
    /** A record as the client plugin gives one: every account as the service says it. */
    const RECORD = {
        account: TEAM,
        status: "ok",
        members: [
            { account: "alice", key_service: "", key: "", level: "approve", label: "" },
            // (A label that looks like the text of a number is its writer's words all the same.)
            { account: PERSON, key_service: "", key: "", level: "approve", label: OTHER },
            { account: "", key_service: "sig-k1", key: "0a0b", level: "approve", label: "the safe" },
            { account: NAMELESS, key_service: "", key: "", level: "view", label: "" },
        ],
        members_hidden: false,
        invited: [{ account: OTHER, level: "view", by: PERSON }],
        defined_by: RULES,
        approvals_needed: "2",
        approvers: "2",
        public: false,
        control_needed: "2",
        lifetime: "604800",
        changes: "3",
        changed: WHEN,
        your_level: "approve",
    };
    /** A proposal as the client plugin gives one. */
    const proposed = (over: Record<string, unknown> = {}) => ({
        id: "7",
        account: TEAM,
        on_behalf_of: [OTHER],
        points_at: "0",
        proposer: PERSON,
        reason: `${OTHER} asked`,
        proposed: WHEN,
        expires: "2026-12-21T02:15:00",
        expired: false,
        control: false,
        approved: [{ member: "alice", when: WHEN }, { member: PERSON, when: WHEN }],
        rejected: [{ member: OTHER, when: WHEN, reason: `not ${PERSON}` }],
        can_still_approve: [NAMELESS, "carol"],
        approvals_needed: "3",
        approvals: "2",
        complete: false,
        steps: [{ account: TEAM, have: "2", needed: "3", proposal: "0" }, { account: OTHER, have: "0", needed: "1", proposal: "9" }],
        sent_as: OTHER,
        // (A method whose name does not fit its number is `#` and 13 characters as well: it is no account.)
        actions: [{ sender: TEAM, service: RULES, method: "#jnt2tw77jegaz", data: "0102" }],
        ...over,
    });
    /** The accounts of a proposal as the page is given it. */
    const accountsOf = (p: any) => ({ account: p.account, onBehalfOf: p.onBehalfOf, proposer: p.proposer, approved: p.approved.map((a: any) => a.member), rejected: p.rejected.map((a: any) => a.member), canStillApprove: p.canStillApprove, steps: p.steps.map((s: any) => s.account), sentAs: p.sentAs, actions: p.actions.map((a: any) => [a.sender, a.service, a.method]) });
    const NAMED = { account: ACCOUNT, onBehalfOf: ["tkbznonku"], proposer: ME, approved: ["alice", ME], rejected: ["tkbznonku"], canStillApprove: [NAMELESS, "carol"], steps: [ACCOUNT, "tkbznonku"], sentAs: "tkbznonku", actions: [[ACCOUNT, "roles-by-vote1", "#jnt2tw77jegaz"]] };

    it("a record: the account, its people, whoever is invited and by whom, and the service that names its people", async () => {
        plugin((method) => (method === "record" ? structuredClone(RECORD) : undefined));
        const r = await hooks.record(ACCOUNT);
        expect([r.account, r.members.map((m: any) => m.account), r.invited, r.definedBy]).toEqual([ACCOUNT, ["alice", ME, undefined, NAMELESS], [{ account: "tkbznonku", level: "view", by: ME }], "roles-by-vote1"]);
        expect(r.members.map((m: any) => m.label)).toEqual(["", OTHER, "the safe", ""]);
        // ONE asking: each account that is said by a number, once.
        expect(asked.map(sorted)).toEqual([sorted([TEAM, PERSON, NAMELESS, OTHER, RULES])]);
        // (An account that is not shown is not shown: nothing is asked of it.)
        plugin(() => null);
        asked = [];
        expect([await hooks.record(ACCOUNT), asked]).toEqual([null, []]);
    });

    it("a proposal, from every read that answers one: whose it is, who proposed, approved, rejected and can approve, its steps, who sends it, each action's sender and service", async () => {
        plugin((method) => (method === "proposal" ? proposed() : [proposed(), proposed({ id: "8", account: "larimer1" })]));
        const one = await hooks.proposal(7);
        expect(accountsOf(one)).toEqual(NAMED);
        // (THEIR words, as they wrote them.)
        expect([one.reason, one.rejected[0].reason]).toEqual([`${OTHER} asked`, `not ${PERSON}`]);
        expect(asked.map(sorted)).toEqual([sorted([TEAM, OTHER, PERSON, NAMELESS, RULES])]);
        for (const [read, of] of [["awaiting", ME], ["proposedBy", ME], ["proposalsOf", ACCOUNT], ["readyOf", ACCOUNT]]) {
            asked = [];
            expect((await hooks[read](of)).map(accountsOf), read).toEqual([NAMED, { ...NAMED, account: "larimer1" }]);
            // (One asking for the whole answer, however many proposals it holds.)
            expect(asked.map(sorted), read).toEqual([sorted([TEAM, OTHER, PERSON, NAMELESS, RULES])]);
        }
        // (A proposal that is not open any more is none.)
        plugin(() => null);
        asked = [];
        expect([await hooks.proposal(7), asked]).toEqual([null, []]);
    });

    it("how a proposal ended: whose it was, who closed it, who proposed, approved and rejected, and each action's service", async () => {
        plugin((method) => (method === "history" ? [{ id: "5", account: TEAM, outcome: "rejected", by: PERSON, when: WHEN, proposer: OTHER, reason: `for ${PERSON}`, close_reason: `${OTHER} is away`, proposed: WHEN, control: false, approved: [{ member: "alice", when: WHEN }, { member: PERSON, when: WHEN }], rejected: [{ member: OTHER, when: WHEN, reason: "" }], methods: [{ service: RULES, method: "#jnt2tw77jegaz" }] }] : undefined));
        const [c] = await hooks.history(ACCOUNT);
        expect([c.account, c.by, c.proposer, c.approved, c.rejected, c.methods]).toEqual([ACCOUNT, ME, "tkbznonku", ["alice", ME], ["tkbznonku"], [{ service: "roles-by-vote1", method: "#jnt2tw77jegaz" }]]);
        expect([c.reason, c.closeReason]).toEqual([`for ${PERSON}`, `${OTHER} is away`]);
        expect(asked.map(sorted)).toEqual([sorted([TEAM, PERSON, OTHER, RULES])]);
    });

    it("asks for no names where no account is said by a number", async () => {
        // (Every account by a name. What somebody wrote, and a method, stay as they are: `#` and 13 characters.)
        const theirs = ["label", "reason", "close_reason", "method"];
        const renamed = (value: any): any => JSON.parse(JSON.stringify(value), (key, text) => (typeof text === "string" && !theirs.includes(key) && (NAMES[text] || text === NAMELESS) ? "alice" : text));
        const ended = { id: "5", account: "alice", outcome: "executed", by: "", when: WHEN, proposer: "alice", reason: `for ${PERSON}`, close_reason: OTHER, proposed: WHEN, control: false, approved: [{ member: "alice", when: WHEN }], rejected: [], methods: [{ service: "tokens", method: "#jnt2tw77jegaz" }] };
        plugin((method) => (method === "record" ? renamed(RECORD) : method === "proposal" ? renamed(proposed()) : method === "history" ? [ended] : [renamed(proposed())]));
        expect((await hooks.record("alice")).members.map((m: any) => m.label)).toEqual(["", OTHER, "the safe", ""]);
        await hooks.proposal(7);
        for (const read of ["awaiting", "proposedBy", "proposalsOf", "readyOf", "history"]) await hooks[read]("alice");
        expect(asked).toEqual([]);
    });

    it("hands on what the service says as it came where the plugin gives no names", async () => {
        plugin(
            (method) => (method === "record" ? structuredClone(RECORD) : proposed()),
            () => {
                throw new Error("this host names no account");
            },
        );
        expect((await hooks.record(ACCOUNT)).members.map((m: any) => m.account)).toEqual(["alice", PERSON, undefined, NAMELESS]);
        expect(accountsOf(await hooks.proposal(7)).canStillApprove).toEqual([NAMELESS, "carol"]);
        expect((await hooks.proposal(7)).proposer).toBe(PERSON);
    });

    it("the person the service answers on an account's page is said by name as well", async () => {
        // (The page is told the account Home shows; the service answers "how many wait" to the person alone.)
        const tried: string[] = [];
        plugin((method, args) => {
            if (method === "record") return structuredClone(RECORD);
            tried.push(args.person);
            if (args.person !== ME && args.person !== PERSON) throw new Error("that is asked by the person alone");
            return 1;
        });
        expect(await hooks.answeredAs(ACCOUNT, ACCOUNT)).toBe(ME);
        expect(tried).toEqual([ACCOUNT, "alice", ME]);
    });
});
