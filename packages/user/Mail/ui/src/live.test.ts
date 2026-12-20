// The page's own module of the plugin against WHAT THE PLUGIN SAYS: the request bytes the page's prepared queries
// make are the very bytes the plugin's own tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (./fixtures, kept by client-plugin/tests/live.rs: alice wrote "One" to bob, in two
// lines; one more letter there bob cannot open; bob wrote "Two" to alice; read at 00:00 UTC of 1 January 2024). The
// node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { livePlugin } from "./live";
import type { Live, MailPlugin } from "./plugin";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
type Opened = { query: Uint8Array; onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; stopped: boolean };

/** The node's library, played: what the module opened and called. */
const lib = {
    opened: [] as Opened[],
    stateHandlers: new Set<(state: State) => void>(),
    sessionHandlers: new Set<(state: State) => void>(),
    calls: [] as [string, unknown][],
    state: { status: "live", user: "bob", reason: "" } as State,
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
let plugin: MailPlugin;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
/** The ids the plugin's tests gave the two letters, and when they were written and read. */
const ONE = "000010" + "01".repeat(13);
const TWO = "000020" + "02".repeat(13);
const THEN_MS = 1_700_000_000_000;
const READ_MS = 1_704_067_200_000;
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = <T>() => {
    const items: Live<T>[] = [];
    return { items, onItem: (item: Live<T>) => void items.push(item) };
};
/** The plugin's own word on every answer: nothing pushes it a new letter. */
const says = (at: number, answer: string, more: Partial<LiveItem> = {}) => lib.opened[at].onItem({ block: 0, pending: false, followed: false, answer: fixture(answer), ...more });

beforeEach(() => {
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "bob", reason: "" };
    plugin = livePlugin(made as never);
});

describe("the page's prepared queries", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        plugin.watchInbox(() => {});
        plugin.watchSent(() => {});
        plugin.watchLetter(ONE, () => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual(["inbox.request", "sent.request", "letter.request"].map((name) => [...fixture(name)]));
    });

    it("read the inbox from the plugin's answer: each row, how many could not be opened, and when it was read", () => {
        const { items, onItem } = heard();
        plugin.watchInbox(onItem);
        says(0, "inbox.answer");
        expect(items).toEqual([
            {
                pending: false,
                followed: false,
                data: {
                    letters: [{ id: ONE, from: "alice", to: "bob", subject: "One", first_line: "The first line of One.", time_ms: THEN_MS, in_reply_to: "", unread: true, pending: false }],
                    unopened: 1,
                    read_ms: READ_MS,
                },
            },
        ]);
    });

    it("read the letters sent, and one letter with its text; null for a letter that is not held", () => {
        const sent = heard();
        plugin.watchSent(sent.onItem);
        says(0, "sent.answer");
        expect(sent.items).toEqual([
            {
                pending: false,
                followed: false,
                data: {
                    letters: [{ id: TWO, from: "bob", to: "alice", subject: "Two", first_line: "The body of Two.", time_ms: THEN_MS + 60_000, in_reply_to: "", unread: false, pending: false }],
                    read_ms: READ_MS,
                },
            },
        ]);
        const one = heard();
        plugin.watchLetter(ONE, one.onItem);
        says(1, "letter.answer");
        says(1, "letter.none.answer");
        expect(one.items).toEqual([
            {
                pending: false,
                followed: false,
                data: { row: { id: ONE, from: "alice", to: "bob", subject: "One", first_line: "The first line of One.", time_ms: THEN_MS, in_reply_to: "", unread: true, pending: false }, body: "The first line of One.\nIts second line." },
            },
            { pending: false, followed: false, data: null },
        ]);
    });

    it("hand on whether the plugin's answer is followed and whether a letter is being sent, as the plugin said it", () => {
        const { items, onItem } = heard();
        plugin.watchSent(onItem);
        says(0, "sent.answer");
        says(0, "sent.answer", { followed: true });
        says(0, "sent.answer", { pending: true });
        expect(items.map((item) => [item.followed, item.pending, item.data !== undefined])).toEqual([
            [false, false, true],
            [true, false, true],
            [false, true, true],
        ]);
    });

    it("say why in the plugin's words: nobody signed in; a locked device; an answer that is none; a query that ended", () => {
        const { items, onItem } = heard();
        plugin.watchInbox(onItem);
        says(0, "inbox.nobody.answer");
        says(0, "inbox.locked.answer");
        lib.opened[0].onItem({ block: 0, pending: false, followed: false, answer: new Uint8Array([9, 9, 9]) });
        lib.opened[0].onEnd?.("the session ended");
        lib.opened[0].onEnd?.();
        // (A field that failed is null in the answer: that is not "not read yet".)
        expect(items[0]).toEqual({ pending: false, followed: false, error: "not-signed-in" });
        expect(items[1]).toEqual({ pending: false, followed: false, error: "vault-locked" });
        expect(items[2].data).toBeUndefined();
        expect(items[2].error).toBeTruthy();
        expect(items[3]).toEqual({ pending: false, followed: false, error: "the session ended" });
        expect(items[4]).toEqual({ pending: false, followed: false, error: "It ended." });
    });
});

describe("an answer with no data and no reason", () => {
    it("is said as one that could not be read, not as data", () => {
        const { items, onItem } = heard();
        plugin.watchInbox(onItem);
        // (An answer by its framing: data, of no bytes, and no field's error after it.)
        lib.opened[0].onItem({ block: 0, pending: false, followed: false, answer: new Uint8Array([0, 0, 0, 0, 0]) });
        expect(items).toEqual([{ pending: false, followed: false, error: "It could not be read." }]);
    });
});

describe("a watch follows who is signed in", () => {
    it("nothing is open for nobody; it opens at sign-in, and is opened anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = plugin.watchInbox(() => {});
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "", reason: "" });
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "bob", reason: "" });
        expect(lib.opened.length).toBe(1);
        // (The same account said again: the watch stays.)
        setState({ status: "stale", user: "bob", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "carol", reason: "" });
        expect([lib.opened.length, lib.opened[0].stopped, lib.opened[1].stopped]).toEqual([2, true, false]);
        // The plugin was started again, the account the same: what was said is void.
        setState({ status: "live", user: "carol", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        stop();
        expect(lib.opened[2].stopped).toBe(true);
        setState({ status: "live", user: "dave", reason: "" });
        expect(lib.opened.length).toBe(3);
    });
});

describe("what the person does is a call of the plugin", () => {
    it("with the plugin's own names, and nothing else is called", async () => {
        await plugin.call("send", { to: "alice", subject: "Hi", body: "text", in_reply_to: "" });
        await plugin.call("mark_read", { id: ONE });
        await plugin.call("check", {});
        expect(lib.calls).toEqual([
            ["send", { to: "alice", subject: "Hi", body: "text", in_reply_to: "" }],
            ["mark_read", { id: ONE }],
            ["check", {}],
        ]);
    });
});
