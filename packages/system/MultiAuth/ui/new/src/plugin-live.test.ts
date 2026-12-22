// The page's live query against WHAT THE PLUGIN SAYS: the request bytes the page's prepared query makes are the very
// bytes the plugin's own tests make for the same text, and the answers read here are bytes the plugin wrote in those
// tests (src/fixtures, kept by client-plugin/tests/page_queries.rs). The node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Group, Live, Invite } from "./hooks";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const calls: [string, string, unknown][] = [];
    const posted: unknown[] = [];
    /** What the dock was asked to go to (`dock.go`), and the sentence it refuses with ("": it goes). */
    const went: string[] = [];
    return { opened, stateHandlers, sessionHandlers, calls, posted, went, refuses: "", state: { status: "live", user: "alice", reason: "" }, made: 0, madeAtLoad: -1 };
});
vi.mock("@psibase/common-lib", () => ({
    account: { links: { signIn: () => {} } },
    dockOrigin: () => "https://home.example",
    dock: {
        go: async (to: string) => {
            lib.went.push(to);
            if (lib.refuses) throw new Error(lib.refuses);
        },
    },
    clientPlugin: () => ({
        made: ++lib.made,
        state: () => lib.state,
        onState: (handler: (state: State) => void) => {
            lib.stateHandlers.add(handler);
            handler(lib.state);
            return () => void lib.stateHandlers.delete(handler);
        },
        onSession: (handler: (state: State) => void) => {
            lib.sessionHandlers.add(handler);
            return () => void lib.sessionHandlers.delete(handler);
        },
        live: (query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) => {
            const one = { query, onItem, onEnd, stopped: false };
            lib.opened.push(one);
            return () => void (one.stopped = true);
        },
        call: async (method: string) => {
            lib.calls.push(["", method, {}]);
            return { min: 8, max: 10, allowed: "abc", firstLetter: false, lastHyphen: false, digit: false, reserved: [], doubleHyphen: false };
        },
        callAs: async (as: string, method: string, args: unknown) => {
            lib.calls.push([as, method, args]);
            // (`create` answers the id of the transaction that made the account: EMPTY, as the browser's host answers a plugin's send.)
            return method === "create" ? "" : null;
        },
    }),
}));

import { hooks } from "./hooks-live";
import { createArgs } from "./plugin-live";
import { openProposal, proposalPage } from "./review";
import { askSwitch } from "./switch-ask";

// (Read before any test asks anything: how many times the plugin was made by loading the files.)
lib.madeAtLoad = lib.made;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = () => {
    const items: Live<Group[]>[] = [];
    return { items, onItem: (item: Live<Group[]>) => void items.push(item) };
};

beforeEach(() => {
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.went.length = 0;
    lib.refuses = "";
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
});

describe("the live hooks, loaded", () => {
    // THE FAULT THIS HOLDS OFF: the page's entry loads these files BEFORE it asks whether the tab stays (main.ts); a
    // plugin made as a file loads is a supervisor's frame made at the app's own address.
    it("make no plugin by being loaded: the plugin is made when a hook first asks it", () => {
        expect(lib.madeAtLoad).toBe(0);
        hooks.session();
        expect(lib.made).toBeGreaterThan(0);
    });
});

describe("the live hooks", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        hooks.watchShared!(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("shared.request")]]);
    });

    it("read the person's shared accounts from the plugin's answer: who approves, N of M, a notice of what waits, whose turn it is, what is ready and whose it is to send", () => {
        const { items, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[0].onItem({ block: 43, pending: false, followed: true, answer: fixture("shared.answer") });
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: [
                    // (alice only views this one: she is not among its people, and nothing in it is hers to approve. What
                    // has its approvals in it is ready, and NOT HERS TO SEND.)
                    {
                        account: "famtrust",
                        pending: false,
                        people: ["bob", "carol"],
                        invited: [],
                        needed: 2,
                        approvers: 2,
                        waiting: [{ id: 33, proposer: "bob", reason: "the roof", approvals: 2, needed: 2, yours: false, ready: true, sendable: false }],
                    },
                    {
                        account: "larimerllc",
                        pending: false,
                        people: ["alice", "bob", "carol"],
                        // (erin was invited and has not accepted: not among the people, and the 3 does not count her.)
                        invited: ["erin"],
                        needed: 2,
                        approvers: 3,
                        waiting: [
                            // (What each would send is not among what this page is handed: the account's own page shows that.)
                            { id: 31, proposer: "bob", reason: "rent for May", approvals: 1, needed: 2, yours: true, ready: false, sendable: false },
                            // (Her own, which bob approved too: it has its approvals, and is HERS TO SEND.)
                            { id: 32, proposer: "alice", reason: "", approvals: 2, needed: 2, yours: false, ready: true, sendable: true },
                        ],
                    },
                ],
            },
        ]);
    });

    it("hand on that an answer is not the network's yet, and whether changes arrive by themselves, as the plugin said them", () => {
        const { items, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[0].onItem({ block: 43, pending: true, followed: true, answer: fixture("shared.pending.answer") });
        lib.opened[0].onItem({ block: 43, pending: false, followed: false, answer: fixture("shared.unfollowed.answer") });
        lib.opened[0].onItem({ block: 44, pending: false, followed: false, answer: new Uint8Array([9, 9, 9]) });
        // (The approval on its way was given on the account's page: here it is counted only once the network has it.)
        expect(items.map((item) => [item.pending, item.followed, item.data?.[1].waiting[0].approvals, item.data?.[1].waiting[0].yours])).toEqual([
            [true, true, 1, true],
            [false, false, 1, true],
            [false, false, undefined, undefined],
        ]);
        expect(items[2].error).toBeTruthy();
    });

    it("say in words that it ended, and that nobody is signed in", () => {
        const { items, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[0].onEnd!("not-signed-in");
        expect(items).toEqual([{ pending: false, followed: false, error: "Sign in first." }]);
    });

    it("keep the watch open only while somebody is signed in, and open it anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = hooks.watchShared!(() => {});
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "alice", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "alice", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "bob", reason: "" });
        expect([lib.opened.length, lib.opened[0].stopped]).toEqual([2, true]);
        // The plugin was started again for the same account: what was read is void.
        setState({ status: "live", user: "bob", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        setState({ status: "live", user: "", reason: "" });
        expect([lib.opened.length, lib.opened[2].stopped]).toEqual([3, true]);
        setState({ status: "live", user: "bob", reason: "" });
        stop();
        expect(lib.opened[3].stopped).toBe(true);
        setState({ status: "live", user: "carol", reason: "" });
        expect(lib.opened.length).toBe(4);
    });

    it("take no approval: Review asks the dock for the proposal's own page on the account's page, and the plugin for nothing", async () => {
        hooks.watchShared!(() => {});
        const went: string[] = [];
        await openProposal("famtrust", 9, async (to) => void went.push(to));
        expect(went).toEqual(["/#/famtrust/waiting/9"]);
        expect(proposalPage("famtrust", 9)).toBe("/#/famtrust/waiting/9");
        // The hook is that and no more: the dock is asked for that address (a framed page loads none by itself), no
        // call of the plugin's is made, nothing is read again.
        await hooks.review!("larimerllc", 34);
        expect(lib.went).toEqual(["/#/larimerllc/waiting/34"]);
        expect(lib.calls).toEqual([]);
        expect(lib.opened.length).toBe(1);
        expect(Object.keys(hooks).filter((name) => /approve$/i.test(name))).toEqual([]);
        // A refusal of the dock's is handed on as it is said: the page shows its sentence.
        lib.refuses = "That page was not opened here.";
        await expect(hooks.review!("larimerllc", 34)).rejects.toThrow("That page was not opened here.");
    });

    it("read what the person is invited to from the same answer: an account they are not in, with who is", () => {
        const items: Live<Invite[]>[] = [];
        hooks.invites!.watch((item) => void items.push(item));
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("shared.request")]]);
        lib.opened[0].onItem({ block: 43, pending: false, followed: true, answer: fixture("shared.answer") });
        expect(items).toEqual([{ pending: false, followed: true, data: [{ account: "bookclub", by: "carol", people: ["bob", "carol"], needed: 2, approvers: 2, pending: "" }] }]);
        // And it is not among her shared accounts.
        const { items: groups, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[1].onItem({ block: 43, pending: false, followed: true, answer: fixture("shared.answer") });
        expect(groups[0].data!.map((group) => group.account)).toEqual(["famtrust", "larimerllc"]);
    });

    it("accept and decline as one call of the plugin's each, as the signed-in account", async () => {
        await hooks.invites!.accept("bookclub");
        await hooks.invites!.decline("bookclub");
        expect(lib.calls).toEqual([
            ["alice", "accept_invite", { account: "bookclub" }],
            ["alice", "decline_invite", { account: "bookclub" }],
        ]);
    });

    it("make a shared account as one call: the maker is not among the invited, everybody else is, at the level that approves", async () => {
        expect(createArgs("alice", { name: "ourteam12", people: ["alice", "bob", "carol"], needed: 2 })).toEqual({
            name: "ourteam12",
            needed: 2,
            control: 2,
            invited: [
                { person: "bob", level: "approve" },
                { person: "carol", level: "approve" },
            ],
        });
        expect(() => createArgs("alice", { name: "ourteam12", people: ["bob"], needed: 1 })).toThrow();
        await hooks.making!.create({ name: "ourteam12", people: ["alice", "bob"], needed: 2 });
        expect(lib.calls).toEqual([["alice", "create", { name: "ourteam12", needed: 2, control: 2, invited: [{ person: "bob", level: "approve" }] }]]);
    });

    // "Why can't it be 1 of 1?" It can: the maker alone asks the plugin for 1 for a send, 1 for a change of who is
    // in it, and nobody invited.
    it("make a shared account of the maker alone as one call for 1 of 1, with nobody invited", async () => {
        expect(createArgs("alice", { name: "ourteam12", people: ["alice"], needed: 1 })).toEqual({ name: "ourteam12", needed: 1, control: 1, invited: [] });
        await hooks.making!.create({ name: "ourteam12", people: ["alice"], needed: 1 });
        expect(lib.calls).toEqual([["alice", "create", { name: "ourteam12", needed: 1, control: 1, invited: [] }]]);
    });

    it("ask the dock to go on only as an account this page made, naming the account and nothing else", async () => {
        const post = (message: unknown) => void lib.posted.push(message);
        expect(hooks.switchable!("larimerllc")).toBe(false);
        await expect(askSwitch("larimerllc", post)).rejects.toThrow();
        expect(lib.posted).toEqual([]);
        await hooks.making!.create({ name: "ourteam13", people: ["alice"], needed: 1 });
        expect(hooks.switchable!("ourteam13")).toBe(true);
        await askSwitch("ourteam13", post);
        expect(lib.posted).toEqual([{ dock: 1, type: "enter-account", account: "ourteam13" }]);
    });

    it("answer the rule of a name from the plugin's call, once for whoever is signed in", async () => {
        const items: unknown[] = [];
        hooks.making!.watchRule((item) => void items.push(item));
        await Promise.resolve();
        await Promise.resolve();
        expect(lib.calls).toEqual([["", "name_rule", {}]]);
        expect(items).toEqual([{ pending: false, followed: false, data: expect.objectContaining({ min: 8, max: 10 }) }]);
    });
});
