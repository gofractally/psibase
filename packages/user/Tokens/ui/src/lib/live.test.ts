// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// client-plugin/tests/page_queries.rs). The wallet's plugin is played here.
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type Opened = { query: Uint8Array; onItem: (item: Item) => void; onEnd?: (error?: string) => void; stopped: boolean };
const lib = vi.hoisted(() => ({
    opened: [] as { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[],
    sessions: new Set<() => void>(),
    unreachable: undefined as string | undefined,
}));
// (The node's library, which a page is given by its host: nothing of it is used here.)
vi.mock("@psibase/common-lib", () => ({ account: {}, clientPlugin: () => ({}) }));
vi.mock("./plugin", () => ({
    walletPlugin: () => {
        if (lib.unreachable) throw new Error(lib.unreachable);
        return {
            live: (query: Uint8Array, onItem: (item: Item) => void, onEnd?: (error?: string) => void) => {
                const one: Opened = { query, onItem, onEnd, stopped: false };
                lib.opened.push(one);
                return () => void (one.stopped = true);
            },
            onSession: (handler: () => void) => {
                lib.sessions.add(handler);
                return () => void lib.sessions.delete(handler);
            },
        };
    },
}));

import { figuresQuery } from "../generated/figures.pql";
import { groupsQuery } from "../generated/groups.pql";
import { ownNamesQuery } from "../generated/ownNames.pql";
import { tokenListQuery } from "../generated/tokenList.pql";
import { tokenWordsQuery } from "../generated/tokenWords.pql";
import { tokensQuery } from "../generated/tokens.pql";
import { walletQuery } from "../generated/wallet.pql";
import { figuresOfAnswer } from "../hooks/use-groups";
import { tokenOfAnswer, walletOfAnswer } from "../hooks/use-live-wallet";
import { zTokenWords } from "../hooks/use-token-words";
import { rowsOf, zGroups } from "./groups";
import { LINGER_MS, watchLive, written } from "./live";
import { firstShown, tokensOf, zTokenList } from "./token-list";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
const item = (name: string, block = 41): Item => ({ block, pending: false, followed: true, answer: fixture(name) });

/** The wallet's query, watched as `user`; `told` counts what the watcher was told. */
const watchWallet = (user: string) => {
    const seen = { told: 0 };
    const watch = watchLive("wallet", walletQuery, {}, user, () => void seen.told++);
    stops.push(watch.stop);
    return { ...watch, seen };
};
/** Whatever a test left watched is let go of after it (a test that fails says so of itself alone). */
const stops: (() => void)[] = [];
afterEach(() => {
    for (const stop of stops.splice(0)) stop();
    // (And what lingers is let go of: each test starts with nothing open.)
    vi.advanceTimersByTime(LINGER_MS + 1);
    vi.useRealTimers();
});

beforeEach(() => {
    vi.useFakeTimers();
    lib.opened.length = 0;
    lib.sessions.clear();
    lib.unreachable = undefined;
});

describe("the wallet's live query", () => {
    it("asks with the bytes the plugin's own test made for the page's query file", () => {
        const watch = watchWallet("alice");
        expect(lib.opened).toHaveLength(1);
        expect(hex(lib.opened[0].query)).toBe(hex(fixture("wallet.request")));
        watch.stop();
    });

    // The fault this catches: a page that shows nothing until the wallet's
    // lists have come (it could not say "Connecting"), or that keeps the
    // first answer when the next one comes.
    it("shows each answer as it comes: connecting first, then the wallet", () => {
        const watch = watchWallet("alice");
        expect(watch.read().data).toBeUndefined();
        lib.opened[0].onItem({ ...item("wallet.starting.answer", 0), followed: false });
        const starting = walletOfAnswer("alice", watch.read().data!, 0);
        expect(starting).toEqual({ state: "starting", wallet: null });

        lib.opened[0].onItem(item("wallet.answer"));
        expect(watch.seen.told).toBe(2);
        const { state, wallet } = walletOfAnswer("alice", watch.read().data!, watch.read().block);
        expect(state).toBe("live");
        expect(wallet!.block).toBe(41);
        expect(wallet!.balances).toEqual([
            { tokenId: 1, amount: "100.0000", heldForMe: "2.5000", heldForOthers: "0.0000", state: "ask", frozen: false, accepted: true },
        ]);
        // (A tag past 2^53, exact: never through a float.)
        expect(wallet!.pending).toEqual([
            { tokenId: 1, creditor: "bob", debitor: "alice", amount: "2.5000", memo: "for you", tag: "18000000000000000001", frozen: false, settling: false },
        ]);
        expect(wallet!.tokens.map((token) => [token.id, token.label, token.precision, token.icon])).toEqual([[1, "psi", 4, ""]]);
        expect(watch.read().followed).toBe(true);
        watch.stop();
    });

    // The fault this catches: a page drawn for one account showing what the
    // plugin answered as another (the account was changed in another tab).
    it("shows nobody an answer that names another account", () => {
        const watch = watchWallet("bob");
        lib.opened[0].onItem(item("wallet.answer"));
        expect(watch.read().data).toBeUndefined();
        expect(watch.read().error).toBeUndefined();
        watch.stop();
    });

    // The fault this catches: a query that ended (the plugin stopped, the
    // supervisor could not carry it) leaving the page with nothing to show
    // and nothing to press.
    it("says why a query ended, and retry opens it anew", () => {
        const watch = watchWallet("alice");
        lib.opened[0].onEnd!("the plugin stopped");
        expect(watch.read()).toMatchObject({ data: undefined, error: "the plugin stopped" });
        watch.retry();
        expect(lib.opened).toHaveLength(2);
        expect(watch.read().error).toBeUndefined();
        lib.opened[1].onItem(item("wallet.answer"));
        expect(watch.read().data?.user).toBe("alice");
        watch.stop();
    });

    it("says why when the plugin cannot be reached at all, and retry asks again", () => {
        lib.unreachable = "the supervisor could not be reached";
        const watch = watchWallet("alice");
        expect(lib.opened).toHaveLength(0);
        expect(watch.read().error).toBe("the supervisor could not be reached");
        lib.unreachable = undefined;
        watch.retry();
        expect(lib.opened).toHaveLength(1);
        expect(watch.read().error).toBeUndefined();
        watch.stop();
    });

    // The fault this catches: after the plugin was started again (or the
    // account changed) the page keeping a query nobody answers any more.
    it("is opened anew by itself when the session it was asked of is over", () => {
        const watch = watchWallet("alice");
        lib.opened[0].onItem(item("wallet.answer"));
        lib.opened[0].onEnd!("the session ended (another account, or the plugin was started again)");
        for (const session of [...lib.sessions]) session();
        expect(lib.opened).toHaveLength(2);
        expect(watch.read()).toMatchObject({ data: undefined, error: undefined });
        lib.opened[1].onItem(item("wallet.answer", 50));
        expect(watch.read().block).toBe(50);
        watch.stop();
        vi.advanceTimersByTime(LINGER_MS);
        expect(lib.sessions.size).toBe(0);
    });

    // The fault this catches: every component that shows the wallet opening
    // a query of its own; a query closed the moment a person leaves a place
    // (coming back, they would be shown nothing until it is answered anew:
    // found by the phone walk, where the list of issued tokens was empty for
    // a moment); or a query that is never let go of.
    it("is one open query for all who watch it, kept current for a while after the last has gone, then let go of", () => {
        const [a, b] = [watchWallet("alice"), watchWallet("alice")];
        expect(lib.opened).toHaveLength(1);
        lib.opened[0].onItem(item("wallet.answer"));
        expect([a.seen.told, b.seen.told]).toEqual([1, 1]);
        a.stop();
        b.stop();
        expect(lib.opened[0].stopped).toBe(false);
        // Back before long: the same query, and what it answered meanwhile is there at once.
        vi.advanceTimersByTime(LINGER_MS - 1000);
        lib.opened[0].onItem(item("wallet.answer", 60));
        const c = watchWallet("alice");
        expect(lib.opened).toHaveLength(1);
        expect(c.read().block).toBe(60);
        // (Watched again, it is not let go of when the first wait would have ended.)
        vi.advanceTimersByTime(2000);
        expect(lib.opened[0].stopped).toBe(false);
        c.stop();
        vi.advanceTimersByTime(LINGER_MS);
        expect(lib.opened[0].stopped).toBe(true);
        // (Watched after that: asked again.)
        watchWallet("alice");
        expect(lib.opened).toHaveLength(2);
    });

    it("says that an answer is not one, in words", () => {
        const watch = watchWallet("alice");
        lib.opened[0].onItem({ block: 1, pending: false, followed: true, answer: fixture("wallet.answer").subarray(0, 40) });
        expect(watch.read().data).toBeUndefined();
        expect(watch.read().error).toBeTruthy();
        watch.stop();
    });
});

describe("the wallet of an answer", () => {
    // The fault this catches: the node's refusal of the wallet's own query
    // shown as a wallet that is still connecting, with nothing said.
    it("says why where a list failed, and has no wallet then", () => {
        const read = walletQuery.read(fixture("wallet.starting.answer"));
        if (read.kind !== "data" || !read.data) throw new Error("not data");
        expect(walletOfAnswer("alice", { ...read.data, liveness: { state: "failed" } }, 0, "the node refused the query (400)")).toEqual({
            state: "failed",
            wallet: null,
            failed: "the node refused the query (400)",
        });
    });
});

describe("several tokens in one query", () => {
    // The fault this catches: a miss dropped from the list, so that every
    // later token is taken for another's.
    it("answers in the order asked, null where there is no such token", () => {
        expect(hex(tokensQuery.request({ ids: [9, 1, 8] }))).toBe(hex(fixture("tokens.request")));
        const read = tokensQuery.read(fixture("tokens.answer"));
        if (read.kind !== "data" || !read.data?.tokens) throw new Error("not data");
        expect(read.data.tokens.map((token) => (token === null ? null : tokenOfAnswer(token).label))).toEqual([null, "psi", "carol.gold"]);
    });
});

describe("the token list, of an answer", () => {
    // The fault this catches: the list's own members (a connection's) read
    // as a record of the plugin's, so that no token is listed at all (found
    // by the walk: "Your tokens could not be listed").
    it("is the user's tokens with their figures", () => {
        expect(hex(figuresQuery.request({}))).toBe(hex(fixture("figures.request")));
        const read = figuresQuery.read(fixture("figures.answer"));
        if (read.kind !== "data" || !read.data?.figures) throw new Error("not data");
        const { rows, more } = figuresOfAnswer(read.data.figures);
        expect(more).toBe(false);
        expect(rows.map((row) => [row.token.id, row.token_name, row.figures[0].figure])).toEqual([[1, "psi", "100.0000"]]);
    });
});

describe("the person's own list of their tokens, of an answer", () => {
    const listOf = (name: string) => {
        const read = tokenListQuery.read(fixture(name));
        if (read.kind !== "data" || !read.data?.tokenList) throw new Error("not data");
        return zTokenList.parse(written(read.data.tokenList));
    };

    // The fault this catches: the page's query asking otherwise than the
    // plugin's own test did for the same file (a member the plugin does
    // not have, the search not sent), or an answer's records not read as
    // the plugin's.
    it("is the tokens as the plugin lists them: one list, by their numbers, no line of zeros", () => {
        expect(hex(tokenListQuery.request({ search: "" }))).toBe(hex(fixture("tokenList.request")));
        const list = listOf("tokenList.answer");
        expect([list.by_issuer, list.searchable, list.more, list.no_match, list.searched]).toEqual([false, false, false, "", false]);
        expect(list.groups.map((group) => [group.issuer, group.folded])).toEqual([["", false]]);
        expect(tokensOf(list).map((row) => [row.token.id, row.token_name, row.own_name, row.route])).toEqual([
            [1, "psi", "", "/token/1"],
            [5, "psi.b2612201530", "", "/token/5"],
            [7, "bob.gold", "", "/token/7"],
        ]);
        // (A balance: "Yours" alone. What psi keeps for the user: "Held for you" alone.)
        expect(tokensOf(list).map((row) => row.figures.map((figure) => [figure.id, figure.figure]))).toEqual([
            [["yours", "98.0000"]],
            [["held-for-you", "90,000.0000"]],
            [["yours", "1.2500"]],
        ]);
        expect(firstShown(list)?.token.id).toBe(1);
    });

    // The fault this catches: the list drawn in an order or under names
    // of the page's own once the person arranged it (the plugin's answer
    // is the order, the names and the groups).
    it("is as the person arranged it: gold first, by issuer, the bond under the name they gave it", () => {
        const list = listOf("tokenList.arranged.answer");
        expect(list.by_issuer).toBe(true);
        expect(list.groups.map((group) => [group.issuer, group.folded, group.tokens.map((row) => row.token.id)])).toEqual([
            ["bob", false, [7]],
            ["psi", false, [1, 5]],
        ]);
        expect(tokensOf(list).map((row) => [row.own_name, row.token_name])).toEqual([
            ["", "bob.gold"],
            ["", "psi"],
            ["Roof fund", "psi.b2612201530"],
        ]);
        expect(firstShown(list)?.token.id).toBe(7);
    });

    // The fault this catches: a row's words read from a member the
    // plugin does not write (no issuer's words on any row), or words on a
    // row the plugin shows none for (the bond psi keeps for the person,
    // which they did not accept: client-plugin/tests/display.rs keeps the
    // file).
    it("has in each row what its issuer says of the token, where the plugin shows it", () => {
        const list = listOf("tokenList.said.answer");
        expect(tokensOf(list).map((row) => [row.token.id, row.token_name, row.display_name, row.description])).toEqual([
            [1, "psi", "Psi", "The network's token"],
            [2, "carol.tin", "", ""],
            [4, "carol.pool", "Tin and psi", "A share of the pool"],
            [5, "psi.b2612201550", "", ""],
            [6, "carol.gone", "", ""],
            [9, "bob.pts", "", ""],
        ]);
    });

    // The fault this catches: the page's query asking otherwise than the
    // plugin's own test did for the same file, or the answer's records
    // not read as the plugin's.
    it("has what the issuers say of the tokens asked about, in the order asked", () => {
        expect(hex(tokenWordsQuery.request({ tokens: [1, 4, 3, 9] }))).toBe(hex(fixture("tokenWords.request")));
        const read = tokenWordsQuery.read(fixture("tokenWords.answer"));
        if (read.kind !== "data" || !read.data?.tokenWords) throw new Error("not data");
        expect(read.data.tokenWords.map((words) => zTokenWords.parse(words))).toEqual([
            { token: 1, displayName: "Psi", description: "The network's token" },
            { token: 4, displayName: "Tin and psi", description: "A share of the pool" },
            { token: 3, displayName: "Alice's own", description: "" },
            { token: 9, displayName: "", description: "" },
        ]);
    });

    it("has the person's own names for the tokens asked about, in the order asked", () => {
        expect(hex(ownNamesQuery.request({ tokens: [5, 1] }))).toBe(hex(fixture("ownNames.request")));
        const read = ownNamesQuery.read(fixture("ownNames.answer"));
        if (read.kind !== "data") throw new Error("not data");
        expect(read.data?.ownNames).toEqual(["Roof fund", ""]);
    });
});

describe("a token's groups, of an answer", () => {
    // The fault this catches: an answer's records not read as the plugin's
    // (a member named otherwise, a 64-bit tag through a float), so that a
    // row is not drawn, or its draft goes back to the plugin as another one.
    it("are the plugin's records as the page reads them, and a row's draft goes back as it came", () => {
        expect(hex(groupsQuery.request({ token: 1, rows: 100 }))).toBe(hex(fixture("groups.request")));
        const read = groupsQuery.read(fixture("groups.answer"));
        if (read.kind !== "data" || !read.data?.groups) throw new Error("not data");
        const groups = zGroups.parse({ ...(written(read.data.groups) as object), block: 77 });
        expect([groups.title, groups.accepted, groups.yours.total, groups.held_for_you.total, groups.held_by_you.total]).toEqual([
            "psi",
            true,
            "100.0000",
            "17.5000",
            "2.0000",
        ]);
        expect(rowsOf(groups).map((row) => [row.what, row.party, row.amount])).toEqual([
            ["balance", "", "100.0000"],
            ["waiting", "bob", "5.0000"],
            ["holding", "exchange", "12.5000"],
            ["holding", "carol", "2.0000"],
        ]);
        const claim = groups.held_for_you.rows[0].actions[0];
        expect(claim.label).toBe("Claim");
        // What `form` and `place` are handed: every member of the plugin's
        // record, named as the plugin names it, the tag exact.
        expect(Object.keys(claim.draft).sort()).toEqual(
            ["account", "amount", "beneficiary", "days", "each", "fixed", "from", "from_now_on", "kind", "memo", "name", "option", "other", "require_ack", "second", "tag", "to", "token", "token_text", "total", "type_text"].sort(),
        );
        expect(claim.draft).toMatchObject({ token: 1, account: "bob", tag: "18000000000000000001" });
        expect(groups.held_for_you.rows[0].address).toEqual({ trustee: "bob", beneficiary: "alice", kind: 1, tag: "18000000000000000001", name: "" });
    });
});

describe("a record of an answer as the plugin writes one", () => {
    it("names members in snake case and writes a 64-bit number exactly", () => {
        expect(written({ tokenName: "psi", heldForYou: [{ waitingTag: 18000000000000000001n, kind: 16n }], icon: new Uint8Array([1]) })).toEqual({
            token_name: "psi",
            held_for_you: [{ waiting_tag: "18000000000000000001", kind: 16 }],
            icon: new Uint8Array([1]),
        });
    });
});
