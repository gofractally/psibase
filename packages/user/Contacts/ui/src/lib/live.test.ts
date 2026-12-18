// The pages' own module of the plugin against WHAT THE PLUGIN SAYS: the request bytes the pages' prepared queries
// make are the very bytes the plugin's own tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (../fixtures, kept by client-plugin/tests/live.rs). The node's library is answered
// here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

// (The node's library is not loaded: the module is handed the one played here.)
vi.mock("@psibase/common-lib", () => ({ clientPlugin: () => undefined }));

import { livePlugin } from "./live";
import type { ContactsPlugin, Live } from "./plugin";
import { watchRows } from "./plugin";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
type Opened = { query: Uint8Array; onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; stopped: boolean };

/** The node's library, played: what the module opened and called. */
const lib = {
    opened: [] as Opened[],
    stateHandlers: new Set<(state: State) => void>(),
    sessionHandlers: new Set<(state: State) => void>(),
    calls: [] as [string, unknown][],
    state: { status: "live", user: "alice", reason: "" } as State,
};
const made = {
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
    call: async (method: string, args: unknown) => void lib.calls.push([method, args]),
};
let plugin: ContactsPlugin;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const REQUEST_ID = "shop-resolve-1796385720000";
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = <T>() => {
    const items: Live<T>[] = [];
    return { items, onItem: (item: Live<T>) => void items.push(item) };
};
const says = (at: number, answer: string, more: Partial<LiveItem> = {}) => lib.opened[at].onItem({ block: 42, pending: false, followed: true, answer: fixture(answer), ...more });

beforeEach(() => {
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
    plugin = livePlugin(made as never);
});

describe("the pages' prepared queries", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        plugin.watchList({ skip: 0, first: 20, prefix: null }, () => {});
        plugin.watchList({ skip: 0, first: 20, prefix: "au" }, () => {});
        plugin.watchList({ skip: 0, first: 40, prefix: null }, () => {});
        plugin.watchContact("carol", () => {});
        plugin.watchRequest(REQUEST_ID, () => {});
        plugin.watchPermissions(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual(["list.request", "list.found.request", "list.more.request", "contact.request", "request.request", "permissions.request"].map((name) => [...fixture(name)]));
    });

    it("read a window of the list from the plugin's answer, a picture's address with the block it changed in", () => {
        const { items, onItem } = heard();
        plugin.watchList({ skip: 0, first: 20, prefix: null }, onItem);
        says(0, "list.answer");
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: {
                    status: { contacts: 2, profiles_on: true, profiles_refused: false, waiting: 0 },
                    contacts: [
                        { account: "carol", nickname: "Aunt Carol", note: "lives in Lyon", added_at: 1_796_385_600, display_name: "Carol Jones", avatar: "/avatar/carol?v=42", bio: "Gardener." },
                        { account: "bob", nickname: "", note: "", added_at: 1_796_385_660, display_name: "", avatar: "", bio: "" },
                    ],
                    total: 2,
                },
            },
        ]);
    });

    it("hand on whether the plugin's answer is followed and whether it waits for the network, as the plugin said it", () => {
        const { items, onItem } = heard();
        plugin.watchList({ skip: 0, first: 20, prefix: null }, onItem);
        says(0, "list.answer", { followed: false });
        says(0, "list.answer", { pending: true });
        lib.opened[0].onItem({ block: 43, pending: false, followed: false, answer: new Uint8Array([9, 9, 9]) });
        expect(items.map((item) => [item.followed, item.pending, item.data !== undefined])).toEqual([
            [false, false, true],
            [true, true, true],
            [false, false, false],
        ]);
    });

    it("read one contact, and null for an account that is not one", () => {
        const { items, onItem } = heard<{ account: string; display_name: string } | null>();
        plugin.watchContact("carol", onItem as never);
        says(0, "contact.answer");
        says(0, "contact.none.answer");
        expect(items.map((item) => item.data && [item.data.account, item.data.display_name])).toEqual([["carol", "Carol Jones"], null]);
        expect(items[1]).toEqual({ pending: false, followed: true, data: null });
    });

    it("read one request by its id, null once it was decided, and the apps that may look up names", () => {
        const request = heard();
        plugin.watchRequest(REQUEST_ID, request.onItem);
        says(0, "request.answer");
        says(0, "request.decided.answer");
        expect(request.items).toEqual([
            { pending: false, followed: true, data: { id: REQUEST_ID, app: "shop", origin: "shop", what: "resolve", text: "aunt carol", asked_at: 1_796_385_720 } },
            { pending: false, followed: true, data: null },
        ]);
        const apps = heard();
        plugin.watchPermissions(apps.onItem);
        says(1, "permissions.answer");
        expect(apps.items).toEqual([{ pending: false, followed: true, data: [{ app: "shop", what: "resolve", since: 1_796_385_720 }] }]);
    });

    it("say in words what failed: nobody signed in; an answer that is none; a query that ended", () => {
        const { items, onItem } = heard();
        plugin.watchList({ skip: 0, first: 20, prefix: null }, onItem);
        says(0, "list.nobody.answer");
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        lib.opened[0].onEnd?.("the session ended");
        expect(items[0]).toEqual({ pending: false, followed: true, error: "Sign in first." });
        expect(items[1].data).toBeUndefined();
        expect(items[1].error).toBeTruthy();
        expect(items[2]).toEqual({ pending: false, followed: false, error: "the session ended" });
        // (A field that failed is null in the answer: that is not "they are not a contact".)
        const one = heard();
        plugin.watchContact("carol", one.onItem);
        says(1, "contact.nobody.answer");
        expect(one.items).toEqual([{ pending: false, followed: true, error: "Sign in first." }]);
    });
});

describe("a watch follows who is signed in", () => {
    it("nothing is open for nobody; it opens at sign-in, and is opened anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = plugin.watchPermissions(() => {});
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "", reason: "" });
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "alice", reason: "" });
        expect(lib.opened.length).toBe(1);
        // (The same account said again: the watch stays.)
        setState({ status: "stale", user: "alice", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "bob", reason: "" });
        expect([lib.opened.length, lib.opened[0].stopped, lib.opened[1].stopped]).toEqual([2, true, false]);
        // The plugin was started again, the account the same: what was said is void.
        setState({ status: "live", user: "bob", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        stop();
        expect(lib.opened[2].stopped).toBe(true);
        setState({ status: "live", user: "carol", reason: "" });
        expect(lib.opened.length).toBe(3);
    });
});

describe("the first rows of the list", () => {
    it("are one answer of all their windows: said whole once each has said, followed only if all are", () => {
        const { items, onItem } = heard<{ contacts: unknown[]; total: number }>();
        const stop = watchRows(plugin, 220, null, onItem as never);
        expect(lib.opened.length).toBe(2);
        says(0, "list.answer");
        expect(items).toEqual([]);
        says(1, "list.answer", { followed: false });
        expect(items.map((item) => [item.followed, item.data?.contacts.length, item.data?.total])).toEqual([[false, 4, 2]]);
        says(1, "list.answer");
        expect(items[1].followed).toBe(true);
        stop();
        expect(lib.opened.map((o) => o.stopped)).toEqual([true, true]);
    });
});

describe("what the person does is a call of the plugin", () => {
    it("with the plugin's own names, and nothing else is called", async () => {
        await plugin.call("add", { account: "erin", nickname: "E", note: "" });
        await plugin.call("show_profiles", { on: true });
        await plugin.call("answer_request", { id: "r1", allow: false });
        expect(lib.calls).toEqual([
            ["add", { account: "erin", nickname: "E", note: "" }],
            ["show_profiles", { on: true }],
            ["answer_request", { id: "r1", allow: false }],
        ]);
    });
});
