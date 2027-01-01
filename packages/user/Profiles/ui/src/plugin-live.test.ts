// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes the page's prepared queries make are the
// very bytes the plugin's own tests make for the same text, and the answers read here are bytes the plugin wrote in
// those tests (src/fixtures, kept by client-plugin/tests/page_queries.rs). The node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Live } from "./hooks";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const calls: [string, unknown][] = [];
    return { opened, stateHandlers, sessionHandlers, calls, state: { status: "live", user: "alice", reason: "" } };
});
vi.mock("@psibase/common-lib", () => ({
    account: { links: { home: () => "https://x/" } },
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
        onPresent: () => () => {},
        live: (query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) => {
            const one = { query, onItem, onEnd, stopped: false };
            lib.opened.push(one);
            return () => void (one.stopped = true);
        },
        call: async (method: string, args: unknown) => void lib.calls.push([method, args]),
    }),
}));

import { hooks } from "./hooks-live";
import { watchDecisions, watchMine, watchRequest } from "./plugin-live";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const REQUEST_ID = new TextDecoder().decode(fixture("request.id"));
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
/**
 * What a browser makes of a picture's address on this app's host: the path the node is asked for, as the node reads
 * it; what follows `?`; and what the browser keeps to itself and never sends (from `#` on).
 */
const asked = (src: string | undefined) => {
    const url = new URL(src ?? "", "https://profiles.example");
    return { path: decodeURIComponent(url.pathname), version: url.search, kept: url.hash };
};
const heard = <T>() => {
    const items: Live<T>[] = [];
    return { items, onItem: (item: Live<T>) => void items.push(item) };
};

beforeEach(() => {
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
});

describe("the page's prepared queries", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        watchMine(() => {});
        watchDecisions(() => {});
        watchRequest(REQUEST_ID, () => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("me.request")], [...fixture("decisions.request")], [...fixture("request.request")]]);
    });

    it("read the person's own profile from the plugin's answer", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: fixture("me.answer") });
        expect(items).toEqual([
            { pending: false, followed: true, data: { account: "alice", displayName: "Alice", bio: "of the host", picture: "", pictureBlock: 0, unsavedPicture: null, provider: "https://node.example" } },
        ]);
    });

    it("hand on whether the plugin's answer is followed, as the plugin said it", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        lib.opened[0].onItem({ block: 41, pending: false, followed: false, answer: fixture("me.answer") });
        lib.opened[0].onItem({ block: 42, pending: false, followed: true, answer: fixture("me.answer") });
        lib.opened[0].onItem({ block: 43, pending: false, followed: false, answer: new Uint8Array([9, 9, 9]) });
        expect(items.map((item) => [item.followed, item.data !== undefined])).toEqual([
            [false, true],
            [true, true],
            [false, false],
        ]);
    });

    it("read what is not confirmed yet as marked so, the picture just chosen as its bytes", () => {
        const { items, onItem } = heard<{ displayName: string; unsavedPicture: { contentType: string; image: Uint8Array } | null }>();
        watchMine(onItem as never);
        lib.opened[0].onItem({ block: 41, pending: true, followed: true, answer: fixture("me.unconfirmed.answer") });
        expect(items[0].pending).toBe(true);
        expect(items[0].data?.displayName).toBe("Alice L.");
        const picture = items[0].data!.unsavedPicture!;
        expect(picture.image).toBeInstanceOf(Uint8Array);
        expect([picture.contentType, [...picture.image]]).toEqual(["image/png", [0, 255, 128, 7]]);
    });

    it("read the apps allowed and said no to, with the day of each, and an app that asks with its reason", () => {
        const { items, onItem } = heard();
        watchDecisions(onItem);
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: fixture("decisions.answer") });
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: fixture("decisions.asking.answer") });
        expect(items[0]).toEqual({ pending: false, followed: true, data: { permissions: [{ app: "chat", since: 1_700_000_000 }], declined: [{ app: "forum", since: 1_700_000_000 }], requests: [] } });
        expect(items[1].data).toMatchObject({
            requests: [{ id: REQUEST_ID, app: "shop", origin: "shop", account: "", why: "to show who you trade with", askedAt: 1_700_000_000 }],
        });
    });

    it("read one request by its id", () => {
        const { items, onItem } = heard();
        watchRequest(REQUEST_ID, onItem);
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: fixture("request.answer") });
        expect(items).toEqual([{ pending: false, followed: true, data: { id: REQUEST_ID, app: "shop", origin: "shop", account: "", why: "to show who you trade with", askedAt: 1_700_000_000 } }]);
    });

    it("say in words what failed: nobody signed in; an answer that is none", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: fixture("me.nobody.answer") });
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        lib.opened[0].onEnd?.("the session ended");
        expect(items[0]).toEqual({ pending: false, followed: true, error: "Sign in first." });
        expect(items[1].data).toBeUndefined();
        expect(items[1].error).toBeTruthy();
        expect(items[2]).toEqual({ pending: false, followed: false, error: "the session ended" });
    });
});

describe("a watch follows who is signed in", () => {
    it("nothing is open for nobody; it opens at sign-in, and is opened anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = watchMine(() => {});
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
        // The plugin was started again, the account the same: what was read is void.
        setState({ status: "live", user: "bob", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        stop();
        expect(lib.opened[2].stopped).toBe(true);
        setState({ status: "live", user: "carol", reason: "" });
        expect(lib.opened.length).toBe(3);
    });
});

describe("what the person does is a call of the plugin", () => {
    it("a picture goes as its bytes, each as it is", async () => {
        await hooks.setPicture({ contentType: "image/jpeg", image: new Uint8Array([0, 255, 128, 7]) });
        await hooks.save({ words: { displayName: "A", bio: "b" }, provider: null });
        await hooks.save({ words: null, provider: "https://x.example" });
        await hooks.removePicture();
        await hooks.answerRequest("r1", false);
        expect(lib.calls).toEqual([
            ["set_picture", { image: new Uint8Array([0, 255, 128, 7]), content_type: "image/jpeg" }],
            ["save", { profile: { display_name: "A", bio: "b" }, provider: null }],
            ["save", { profile: null, provider: "https://x.example" }],
            ["remove_picture", {}],
            ["answer_request", { id: "r1", allow: false }],
        ]);
        // (Bytes, as the call takes them: not a list of numbers and not text.)
        expect((lib.calls[0][1] as { image: unknown }).image).toBeInstanceOf(Uint8Array);
    });

    it("a picture's address is another when the picture is", () => {
        expect([hooks.pictureSrc("/avatar/alice", 42), hooks.pictureSrc("/avatar/alice", 0)]).toEqual(["/avatar/alice?v=42", "/avatar/alice"]);
    });

    // An account whose name does not fit an account number is written as the text of its number, `#` and thirteen
    // characters (gofractally/psibase#2718), and that text is how the plugin's answer names where its picture is.
    it("the picture of an account whose name is hashed is asked for whole: the node is asked for that account's path", () => {
        expect(asked(hooks.pictureSrc("/avatar/#lahl5g6q6hxia", 42))).toEqual({ path: "/avatar/#lahl5g6q6hxia", version: "?v=42", kept: "" });
        expect(asked(hooks.pictureSrc("/avatar/#lahl5g6q6hxia", 0))).toEqual({ path: "/avatar/#lahl5g6q6hxia", version: "", kept: "" });
        // (Another such account has an address of its own; a name that reads back has the address it had.)
        expect(asked(hooks.pictureSrc("/avatar/#ofv5wkvollsqa", 42)).path).toBe("/avatar/#ofv5wkvollsqa");
        expect(hooks.pictureSrc("/avatar/tkaghnhqw", 42)).toBe("/avatar/tkaghnhqw?v=42");
    });

    it("a `?` in a part of the path is asked for as part of it: it begins no query, and the block is the address's one query", () => {
        expect(asked(hooks.pictureSrc("/avatar/a?b", 42))).toEqual({ path: "/avatar/a?b", version: "?v=42", kept: "" });
    });

    it.each([
        ["two slashes at its start, which begin a host", "//host/x"],
        ["an address with a scheme", "https://evil.example/x"],
    ])("text that is no path of a picture (%s) has no address", (_what, picture) => {
        expect(hooks.pictureSrc(picture, 42)).toBeUndefined();
    });

    it("says what the session says", () => {
        lib.state = { status: "stale", user: "alice", reason: "" };
        expect(hooks.session()).toEqual({ ready: true, user: "alice", notice: "What is shown may be behind: the connection is being made again." });
        lib.state = { status: "starting", user: "", reason: "" };
        expect(hooks.session()).toEqual({ ready: false, user: "", notice: "" });
    });

    // The host's state "not live" comes with its reason in words, or with none. The host's sentences for a hold have
    // a colon of their own, so the page puts a reason in brackets after its own words, and says its own words alone
    // where the host gives none.
    it("WHILE THE HOST SAYS THAT IT IS NOT LIVE: what is shown is not being kept current, with the host's reason in brackets: each of the host's two sentences for a hold as it is; and with nothing after it where the host gives no reason (an empty one, or none at all)", () => {
        const said = (state: State) => {
            lib.state = state;
            return hooks.session().notice;
        };
        expect([
            said({ status: "not live", user: "alice", reason: "updates are on hold: act here after a short wait" }),
            said({ status: "not live", user: "alice", reason: "updates are on hold: they were asked for again and again with no action here in between; act here after a short wait" }),
            said({ status: "not live", user: "alice", reason: "" }),
            said({ status: "not live", user: "alice" } as State),
        ]).toEqual([
            "What is shown is not being kept current (updates are on hold: act here after a short wait).",
            "What is shown is not being kept current (updates are on hold: they were asked for again and again with no action here in between; act here after a short wait).",
            "What is shown is not being kept current.",
            "What is shown is not being kept current.",
        ]);
    });
});
