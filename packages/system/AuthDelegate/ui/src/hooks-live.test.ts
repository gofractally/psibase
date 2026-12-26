// The live hooks' owner watch against WHAT THE PLUGIN SAYS: the request bytes the page's prepared query makes are
// the very bytes the plugin's own tests make for the same text, and the answers read here are bytes the plugin wrote
// in those tests (src/fixtures, kept by client-plugin/tests/live.rs). The node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Live, Ownership } from "./hooks";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    /** The library's account, played: each sign-in round asked for, and where to where one was named. */
    const rounds: (string | undefined)[] = [];
    return { opened, stateHandlers, sessionHandlers, rounds, state: { status: "live", user: "cornershop", reason: "" } };
});
vi.mock("@psibase/common-lib", () => ({
    account: {
        // THE ROUND: the person is taken to sign in and brought back (to `to.path`, or where they were).
        signIn: (to?: { path?: string }) => {
            lib.rounds.push(to?.path);
            return Promise.resolve();
        },
        // An address of the sign-in page, and no more: building one takes nobody anywhere.
        links: { signIn: () => "https://supervisor.example/sign-in.html" },
    },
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
    }),
}));

import { hooks } from "./hooks-live";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = () => {
    const items: Live<Ownership | null>[] = [];
    return { items, onItem: (item: Live<Ownership | null>) => void items.push(item) };
};

beforeEach(() => {
    lib.rounds.length = 0;
    lib.opened.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "cornershop", reason: "" };
});

describe("the live hooks' “Sign in”", () => {
    it("starts the library's sign-in round, once for one press, and names no address: the round brings the person back to where they were", () => {
        hooks.signIn();
        expect(lib.rounds).toEqual([undefined]);
    });
});

describe("the live hooks' owner watch", () => {
    it("asks in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        hooks.watchOwner!(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("owner.request")]]);
    });

    it("reads who owns the account from the plugin's answer, none where it has no owner, and says it is not followed", () => {
        const { items, onItem } = heard();
        hooks.watchOwner!(onItem);
        lib.opened[0].onItem({ block: 40, pending: false, followed: false, answer: fixture("owner.answer") });
        lib.opened[0].onItem({ block: 41, pending: false, followed: false, answer: fixture("owner.none.answer") });
        lib.opened[0].onItem({ block: 42, pending: false, followed: false, answer: new Uint8Array([9, 9, 9]) });
        expect(items.slice(0, 2)).toEqual([
            { pending: false, followed: false, data: { account: "cornershop", owner: "alice" } },
            { pending: false, followed: false, data: null },
        ]);
        expect([items[2].data, typeof items[2].error]).toEqual([undefined, "string"]);
    });

    it("says in words that it ended", () => {
        const { items, onItem } = heard();
        hooks.watchOwner!(onItem);
        lib.opened[0].onEnd!("not-signed-in");
        expect(items).toEqual([{ pending: false, followed: false, error: "Sign in first." }]);
    });

    it("keeps the watch open only while somebody is signed in, and opens it anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = hooks.watchOwner!(() => {});
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "cornershop", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "alice", reason: "" });
        expect([lib.opened.length, lib.opened[0].stopped]).toEqual([2, true]);
        setState({ status: "live", user: "alice", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        stop();
        expect(lib.opened[2].stopped).toBe(true);
        setState({ status: "live", user: "bob", reason: "" });
        expect(lib.opened.length).toBe(3);
    });
});
