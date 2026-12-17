// The page's live query against WHAT THE PLUGIN SAYS: the request bytes the page's prepared query makes are the very
// bytes the plugin's own tests make for the same text, and the answers read here are bytes the plugin wrote in those
// tests (src/fixtures, kept by client-plugin/tests/page_queries.rs). The node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Group, Live } from "./hooks";

type LiveItem = { block: number; pending: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const calls: [string, string, unknown][] = [];
    return { opened, stateHandlers, sessionHandlers, calls, state: { status: "live", user: "alice", reason: "" } };
});
vi.mock("@psibase/common-lib", () => ({
    account: { links: { signIn: () => {} } },
    clientPlugin: () => ({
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
        callAs: async (as: string, method: string, args: unknown) => void lib.calls.push([as, method, args]),
    }),
}));

import { hooks } from "./hooks-live";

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
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
});

describe("the live hooks", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        hooks.watchShared!(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("shared.request")]]);
    });

    it("read the person's shared accounts from the plugin's answer: who approves, N of M, what waits and whose turn it is", () => {
        const { items, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[0].onItem({ block: 43, pending: false, answer: fixture("shared.answer") });
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: [
                    // (alice only views this one: she is not among its people, and nothing in it is hers to approve.)
                    { account: "famtrust", pending: false, people: ["bob", "carol"], needed: 2, approvers: 2, waiting: [] },
                    {
                        account: "larimerllc",
                        pending: false,
                        people: ["alice", "bob", "carol"],
                        needed: 2,
                        approvers: 3,
                        waiting: [
                            { id: 31, proposer: "bob", reason: "rent for May", approvals: 1, needed: 2, yours: true, pending: false, actions: [{ service: "tokens", method: "credit" }] },
                            {
                                id: 32,
                                proposer: "alice",
                                reason: "",
                                approvals: 1,
                                needed: 2,
                                yours: false,
                                pending: false,
                                actions: [
                                    { service: "tokens", method: "credit" },
                                    { service: "invite", method: "send" },
                                ],
                            },
                        ],
                    },
                ],
            },
        ]);
    });

    it("hand on an approval that is on its way, and whether changes arrive by themselves, as the plugin said them", () => {
        const { items, onItem } = heard();
        hooks.watchShared!(onItem);
        lib.opened[0].onItem({ block: 43, pending: true, answer: fixture("shared.pending.answer") });
        lib.opened[0].onItem({ block: 43, pending: false, answer: fixture("shared.unfollowed.answer") });
        lib.opened[0].onItem({ block: 44, pending: false, answer: new Uint8Array([9, 9, 9]) });
        expect(items.map((item) => [item.pending, item.followed, item.data?.[1].waiting[0].pending, item.data?.[1].waiting[0].yours])).toEqual([
            [true, true, true, true],
            [false, false, false, true],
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

    it("approve as one call of the plugin's, as the signed-in account, and read nothing after it", async () => {
        hooks.watchShared!(() => {});
        await hooks.approve(31);
        expect(lib.calls).toEqual([["alice", "approve", { id: 31 }]]);
        expect(lib.opened.length).toBe(1);
    });

    it("have nothing that makes a shared account or switches to one: the plugin cannot", () => {
        expect(hooks.making).toBeUndefined();
        expect(hooks.switchTo).toBeUndefined();
    });
});
