// The page's live query against WHAT THE PLUGIN SAYS: the request bytes the page's prepared query makes are the
// very bytes the plugin's own test makes for the same text, and the answers read and DRAWN here are bytes the plugin
// wrote in that test (src/fixtures, kept by client-plugin/tests/page_queries.rs). The node's library is answered here.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Live, Mine } from "./hooks";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const calls: [string, unknown][] = [];
    return { opened, stateHandlers, sessionHandlers, calls, state: { status: "live", user: "alice", reason: "" }, refuses: undefined as string | undefined };
});
vi.mock("@psibase/common-lib", () => ({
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
        call: async (method: string, args: unknown) => {
            lib.calls.push([method, args]);
            if (lib.refuses !== undefined) throw new Error(lib.refuses);
            return "ab".repeat(32);
        },
    }),
}));

import { hooks } from "./hooks-live";
import { retry, watchMine as watchLive } from "./plugin-live";
import { fixture, page as mounted, settled } from "./testing";

// (Every watch a test opens is closed after it: `retry` asks every open watch again, and none of another test's is.)
const stops: (() => void)[] = [];
const watchMine = (onItem: (item: Live<Mine>) => void) => {
    const stop = watchLive(onItem);
    stops.push(stop);
    return stop;
};
const page = (...args: Parameters<typeof mounted>) => {
    const p = mounted(...args);
    stops.push(p.stop);
    return p;
};
afterEach(() => {
    for (const stop of stops.splice(0)) stop();
});

const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = () => {
    const items: Live<Mine>[] = [];
    return { items, onItem: (item: Live<Mine>) => void items.push(item) };
};
/** The plugin answers the open query with the recorded answer `name`. */
const says = (name: string, marks: Partial<LiveItem> = {}, at = lib.opened.length - 1) => lib.opened[at].onItem({ block: 41, pending: false, followed: true, answer: fixture(`${name}.answer`), ...marks });

/**
 * What alice has in the plugin's recorded answer (`mine.answer`): her own 3 and 5 (5 on offer to bob), 8 that carol
 * made; on offer to her, 9 (bob's own) and 11, which she made herself and bob offers back (its issuer is not who
 * offers it); carol's NFTs accepted at once.
 */
const ALICE: Mine = {
    account: "alice",
    owned: [
        { id: 3, issuer: "alice", offeredTo: "" },
        { id: 5, issuer: "alice", offeredTo: "bob" },
        { id: 8, issuer: "carol", offeredTo: "" },
    ],
    incoming: [
        { id: 9, issuer: "bob", from: "bob" },
        { id: 11, issuer: "alice", from: "bob" },
    ],
    autoAccept: ["carol"],
    more: false,
};

beforeEach(() => {
    document.body.innerHTML = "";
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
    lib.refuses = undefined;
});

describe("the page's prepared query", () => {
    it("asks in the plugin's own bytes: what the build prepared is what the plugin's test prepares from the same text", () => {
        watchMine(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("mine.request")]]);
    });

    it("reads what the account has from the plugin's answer", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        says("mine");
        expect(items).toEqual([{ pending: false, followed: true, data: ALICE }]);
    });

    it("hands on what the plugin says beside its answer: not confirmed yet, not followed", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        // alice gave #3 to carol: the answer the plugin gave at once, marked.
        says("mine.given", { pending: true });
        says("mine.given");
        says("mine", { followed: false });
        expect(items.map((item) => [item.pending, item.followed, item.data?.owned[0]])).toEqual([
            [true, true, { id: 3, issuer: "alice", offeredTo: "carol" }],
            [false, true, { id: 3, issuer: "alice", offeredTo: "carol" }],
            [false, false, { id: 3, issuer: "alice", offeredTo: "" }],
        ]);
    });

    it("reads an account with nothing, and a list the service cut", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        says("mine.empty");
        says("mine.more");
        expect(items[0].data).toEqual({ account: "alice", owned: [], incoming: [], autoAccept: [], more: false });
        expect([items[1].data?.more, items[1].data?.owned.map((nft) => nft.id), items[1].data?.incoming.map((nft) => nft.id)]).toEqual([true, [3, 5], [9, 11]]);
    });

    it("says in words what failed: nobody signed in; an answer that is none; a page older than its plugin; a refusal; an end", () => {
        const { items, onItem } = heard();
        watchMine(onItem);
        says("mine.nobody");
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        // (The plugin's schema is another than the one the page was built against: one byte says so.)
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([2]) });
        lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([1, ...new TextEncoder().encode("the query is too deep")]) });
        lib.opened[0].onEnd?.("the session ended");
        expect(items[0]).toEqual({ pending: false, followed: true, error: "Sign in first." });
        expect(items[1].data).toBeUndefined();
        expect(items[1].error).toBeTruthy();
        expect(items[2]).toEqual({ pending: false, followed: true, error: "Nifty was updated. Reload this page." });
        expect(items[3]).toEqual({ pending: false, followed: true, error: "the query is too deep" });
        expect(items[4]).toEqual({ pending: false, followed: false, error: "the session ended" });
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
        // Asked for again by the person (after an answer that could not be read): opened anew, once.
        retry();
        expect([lib.opened.length, lib.opened[2].stopped]).toEqual([4, true]);
        stop();
        expect(lib.opened[3].stopped).toBe(true);
        setState({ status: "live", user: "carol", reason: "" });
        retry();
        expect(lib.opened.length).toBe(4);
    });
});

describe("what the person does is a call of the plugin", () => {
    it("each intent by its name, with its arguments by theirs", async () => {
        await hooks.mint();
        await hooks.give(3, "carol", "for you");
        await hooks.take(9, "");
        await hooks.takeBack(5, "");
        await hooks.burn(3);
        await hooks.setAutoAccept("bob", true);
        await hooks.setAutoAccept("carol", false);
        expect(lib.calls).toEqual([
            ["mint", {}],
            ["give", { id: 3, to: "carol", memo: "for you" }],
            ["take", { id: 9, memo: "" }],
            ["take_back", { id: 5, memo: "" }],
            ["burn", { id: 3 }],
            ["set_auto_accept", { issuer: "bob", on: true }],
            ["set_auto_accept", { issuer: "carol", on: false }],
        ]);
    });

    it("a refusal is the plugin's own words", async () => {
        lib.refuses = "carol is you: an NFT is offered to another account";
        await expect(hooks.give(3, "carol", "")).rejects.toThrow("carol is you: an NFT is offered to another account");
    });

    it("says what the session says", () => {
        lib.state = { status: "stale", user: "alice", reason: "" };
        expect(hooks.session()).toEqual({ ready: true, user: "alice", notice: "What is shown may be behind: the connection is being made again." });
        lib.state = { status: "not live", user: "alice", reason: "the node has no room" };
        expect(hooks.session()).toEqual({ ready: true, user: "alice", notice: "What is shown is not being kept current: the node has no room." });
        lib.state = { status: "starting", user: "", reason: "" };
        expect(hooks.session()).toEqual({ ready: false, user: "", notice: "" });
        lib.state = { status: "live", user: "", reason: "" };
        expect(hooks.session()).toEqual({ ready: true, user: "", notice: "" });
    });
});

describe("the page, drawn from the plugin's recorded answers", () => {
    it("draws nothing of an account until the plugin has answered, then what the answer says", () => {
        const p = page(hooks);
        expect([p.words("who"), p.words("state"), p.seen("lists")]).toEqual(["@alice", "…", false]);
        says("mine");
        expect(p.seen("state")).toBe(false);
        expect(p.owned().map((r) => [r.words, r.buttons])).toEqual([
            ["#3 by @alice", ["Give", "Burn"]],
            ["#5 by @alice offered to @bob", ["Take back"]],
            ["#8 by @carol", ["Give", "Burn"]],
        ]);
        expect(p.incoming().map((r) => [r.words, r.buttons])).toEqual([
            ["#9 by @bob from @bob", ["Accept"]],
            ["#11 by @alice from @bob", ["Accept"]],
        ]);
        expect(p.issuers().map((r) => [r.words, r.buttons])).toEqual([["@carol", ["Stop"]]]);
        expect([p.words("yours-count"), p.words("offered-count"), p.words("auto-count")]).toEqual(["3", "2", "1"]);
        expect([p.seen("pending"), p.seen("not-live"), p.seen("more")]).toEqual([false, false, false]);
    });

    it("draws the plugin's marks: Pending while the answer is not confirmed, Not live while it is not followed, and that the lists are cut", () => {
        const p = page(hooks);
        says("mine.given", { pending: true });
        expect([p.nft(3).words, p.nft(3).buttons, p.seen("pending"), p.seen("not-live")]).toEqual(["#3 by @alice offered to @carol", ["Take back"], true, false]);
        says("mine.given");
        expect([p.nft(3).words, p.seen("pending")]).toEqual(["#3 by @alice offered to @carol", false]);
        says("mine", { followed: false });
        expect([p.nft(3).words, p.seen("pending"), p.seen("not-live"), p.seen("more")]).toEqual(["#3 by @alice", false, true, false]);
        says("mine.more");
        expect([p.owned().map((r) => r.words), p.seen("not-live"), p.words("more")]).toEqual([["#3 by @alice", "#5 by @alice offered to @bob"], false, "Lists are cut at 1000."]);
    });

    it("draws an account with nothing, and nobody's as a line", () => {
        const p = page(hooks);
        says("mine.empty");
        expect([p.words("owned"), p.words("incoming"), p.words("issuers"), p.words("yours-count")]).toEqual(["None", "None", "None", "0"]);
        // (The plugin's answer to a query nobody may ask: said, with the way to ask again.)
        says("mine.nobody");
        expect([p.words("state"), p.seen("lists"), p.can("retry")]).toEqual(["Sign in first.", false, true]);
        p.press("retry");
        expect([lib.opened.length, lib.opened[0].stopped]).toEqual([2, true]);
        says("mine");
        expect([p.seen("state"), p.owned().length]).toEqual([false, 3]);
    });

    it("a press on the drawn page is one call of the plugin, and its refusal is said beside what was pressed", async () => {
        const p = page(hooks);
        says("mine");
        p.press("accept", p.nft(11, true).row);
        await settled();
        expect(lib.calls).toEqual([["take", { id: 11, memo: "" }]]);
        expect(p.all("said")).toEqual([]);
        lib.refuses = "bob is no account";
        p.press("give", p.nft(8).row);
        p.type("give-to", "bob");
        p.type("give-memo", "for you");
        p.press("give-send");
        await settled();
        expect(lib.calls[1]).toEqual(["give", { id: 8, to: "bob", memo: "for you" }]);
        expect(p.owned().map((r) => r.said)).toEqual(["", "", "bob is no account"]);
        // (Nothing was read again for any of it: the one query is the one that was opened.)
        expect(lib.opened.length).toBe(1);
    });

    it("nobody signed in: no query is open, and the page says so in one line", () => {
        lib.state = { status: "live", user: "", reason: "" };
        const p = page(hooks);
        expect([lib.opened.length, p.words("who"), p.words("state"), p.seen("lists")]).toEqual([0, "Not signed in", "Sign in to see your NFTs.", false]);
        setState({ status: "live", user: "alice", reason: "" });
        expect([lib.opened.length, p.words("who"), p.words("state")]).toEqual([1, "@alice", "…"]);
        says("mine");
        expect(p.owned().length).toBe(3);
    });
});
