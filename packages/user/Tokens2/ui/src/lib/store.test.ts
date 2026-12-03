import type {
    AccountRow,
    BalanceLine,
    Home,
    Liveness,
    PluginHeld,
    PluginToken,
    WaitingRow,
    WalletPlugin,
} from "./plugin";

import { describe, expect, it } from "vitest";

import { WalletStore } from "./store";
import {
    listedBalances,
    noteTokens,
    spendable,
    stateOf,
    tokenName,
} from "./wallet";

const token = (id: number, symbol: string): PluginToken => ({
    id,
    precision: 4,
    symbol,
    unrecallable: false,
    issued: "100.0000",
    burned: "0.0000",
    max_issued: "1000.0000",
    icon_hash: "",
});
const live = (label: string): Liveness => ({
    state: label === "Live" ? "live" : "ended",
    label,
    title: "",
    text: label,
});
const home = (user: string, title = "1 token"): Home => ({
    user,
    title,
    waiting: "",
    banner: "",
    banner_memo: "",
    banner_hint: "",
    banner_token: 0,
    empty: user ? "" : "Sign in to see what you hold.",
    liveness: live("Live"),
    names: [],
});
const line = (t: PluginToken, amount: string, state: string): BalanceLine => ({
    token: t,
    amount,
    held_for_me: "0.0000",
    held_for_others: "0.0000",
    state,
});
/**
 * A page of a list as the plugin's tables answer it: `first` rows after
 * the cursor `after` (a row's cursor is its place). `nodeHasMore`: the
 * list goes on at the node past the table, which the table's last page
 * says with a cursor of the node's ("n:...").
 */
const page = <T>(
    nodes: T[],
    asked?: { first: number | null; after: string | null },
    nodeHasMore = false,
) => {
    const from = asked?.after ? Number(asked.after) + 1 : 0;
    const to = Math.min(nodes.length, from + (asked?.first ?? nodes.length));
    const ends = to === nodes.length;
    return {
        edges: nodes
            .slice(from, to)
            .map((node, at) => ({ node, cursor: String(from + at) })),
        pageInfo: {
            hasNextPage: !ends || nodeHasMore,
            endCursor: ends && nodeHasMore ? "n:0:" : String(to - 1),
        },
        block: 7,
    };
};

/** A stand-in for the plugin: answers what it is given, and says what was asked of it, in order. */
const standIn = () => {
    const asked: string[] = [];
    const handlers = new Map<string, ((args: unknown) => void)[]>();
    let session: (() => void) | undefined;
    const world = {
        home: home("alice"),
        accounts: [] as AccountRow[],
        waiting: [] as WaitingRow[],
        balances: [line(token(1, "cfe"), "5.0000", "ask")],
        held: [] as PluginHeld[],
        /** The user has more balances at the node than the tables hold. */
        moreBalancesAtNode: false,
        /** Set to hold the next `home` back until it is let go. */
        gate: undefined as Promise<void> | undefined,
    };
    type Asked = { page?: { first: number | null; after: string | null } };
    const answers: Record<string, (args: Asked) => unknown> = {
        home: () => world.home,
        accounts: ({ page: p }) => page(world.accounts, p),
        waiting_rows: ({ page: p }) => page(world.waiting, p),
        balances: ({ page: p }) =>
            page(world.balances, p, world.moreBalancesAtNode),
        held_for_me: ({ page: p }) => page(world.held, p),
    };
    /** Each page asked for after the first of a list: "balances after 99". */
    const pages: string[] = [];
    const plugin = {
        call: async (method: string, args: Asked = {}) => {
            if (args.page?.after)
                pages.push(`${method} after ${args.page.after}`);
            else asked.push(method);
            if (method === "home" && world.gate) await world.gate;
            return answers[method](args);
        },
        on: (event: string, handler: (args: unknown) => void) => {
            asked.push(`on ${event}`);
            handlers.set(event, [...(handlers.get(event) ?? []), handler]);
            return () => {};
        },
        onSession: (handler: () => void) => {
            asked.push("on session");
            session = handler;
            return () => {};
        },
    } as unknown as WalletPlugin;
    const emit = (event: string, args: unknown = {}) =>
        handlers.get(event)?.forEach((handler) => handler(args));
    return {
        plugin,
        asked,
        pages,
        world,
        emit,
        newSession: () => session?.(),
    };
};

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the wallet's store", () => {
    it("subscribes to every event it reads again for before it reads anything", async () => {
        const { plugin, asked } = standIn();
        new WalletStore(plugin).start();
        await settled();
        const firstRead = asked.findIndex((what) => !what.startsWith("on "));
        expect(asked.slice(0, firstRead).sort()).toEqual(
            [
                "on answered",
                "on balance_changed",
                "on escrow_changed",
                "on history_changed",
                "on liveness_changed",
                "on owned_changed",
                "on session",
                "on stale",
                "on synced",
                "on token_changed",
            ].sort(),
        );
        expect(asked.slice(firstRead).sort()).toEqual(
            [
                "accounts",
                "balances",
                "held_for_me",
                "home",
                "waiting_rows",
            ].sort(),
        );
    });

    it("reads the head of the first screen and nothing else while nobody is signed in", async () => {
        const { plugin, asked, world } = standIn();
        world.home = home("");
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        expect(asked.filter((what) => !what.startsWith("on "))).toEqual([
            "home",
        ]);
        expect(store.getState().view).toBeNull();
        expect(store.getState().home?.empty).toBe(
            "Sign in to see what you hold.",
        );
    });

    it("reads again when the plugin says something changed: once more for whatever came during a read, and never more than one read at a time", async () => {
        const { plugin, asked, world, emit } = standIn();
        const store = new WalletStore(plugin);
        let told = 0;
        store.subscribe(() => told++);
        store.start();
        await settled();
        expect(store.getState().home?.title).toBe("1 token");
        const reads = () => asked.filter((what) => what === "home").length;
        expect(reads()).toBe(1);

        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        emit("balance_changed");
        // Three more changes while that read is still out.
        emit("escrow_changed");
        emit("synced");
        emit("token_changed");
        expect(reads()).toBe(2);
        world.home = home("alice", "2 tokens");
        world.gate = undefined;
        letGo();
        await settled();
        // One read was out; one more was made for the three: not three.
        expect(reads()).toBe(3);
        expect(store.getState().home?.title).toBe("2 tokens");
        expect(told).toBeGreaterThanOrEqual(2);
    });

    it("takes the liveness as the plugin says it, and does not put an older one back over it", async () => {
        const { plugin, world, emit } = standIn();
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        emit("synced");
        emit("liveness_changed", { liveness: live("Reconnecting") });
        expect(store.getState().liveness?.label).toBe("Reconnecting");
        world.gate = undefined;
        letGo();
        await settled();
        // The read that was out was answered "Live" before that was said.
        expect(store.getState().liveness?.label).toBe("Reconnecting");
        expect(store.getState().home?.liveness.label).toBe("Reconnecting");
    });

    it("voids what it read when the session is another and reads again; the history and the owned tokens are NOT told (their lists are each account's own, and the pages of the account that was are still on screen)", async () => {
        const { plugin, world, emit, newSession } = standIn();
        const store = new WalletStore(plugin);
        let history = 0;
        let owned = 0;
        store.onHistory(() => history++);
        store.onOwned(() => owned++);
        store.start();
        await settled();
        expect(store.getState().view?.user).toBe("alice");
        expect(store.user()).toBe("alice");
        world.home = home("bob");
        newSession();
        expect(store.getState().view).toBeNull();
        // Nobody's, until the new session's first answer.
        expect(store.user()).toBeUndefined();
        expect([history, owned]).toEqual([0, 0]);
        await settled();
        expect(store.getState().view?.user).toBe("bob");
        expect(store.user()).toBe("bob");
        expect([history, owned]).toEqual([0, 0]);
        // What the plugin says changed is still told.
        emit("history_changed", { since: 1, moves: 1 });
        emit("owned_changed");
        expect([history, owned]).toEqual([1, 1]);
    });

    it("asked again, it answers only once a read begun after the question is answered, and for the session that is current then: not with the answer of a session that ended meanwhile", async () => {
        const { plugin, asked, world, newSession } = standIn();
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        const reads = () => asked.filter((what) => what === "home").length;
        expect(reads()).toBe(1);

        // Asked again: a read goes out, and until it is answered the
        // question is open.
        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        let answers = 0;
        void store.asked().then(() => answers++);
        expect(reads()).toBe(2);
        await settled();
        expect(answers).toBe(0);
        world.gate = undefined;
        letGo();
        await settled();
        expect(answers).toBe(1);
        expect(store.user()).toBe("alice");

        // Asked while a read is out: the answer is the NEXT read's.
        world.gate = new Promise((resolve) => (letGo = resolve));
        void store.asked().then(() => answers++);
        void store.asked().then(() => answers++);
        expect(reads()).toBe(3);
        world.gate = undefined;
        letGo();
        await settled();
        expect(reads()).toBe(4);
        expect(answers).toBe(3);

        // Asked, and the session ends before the answer: alice's answer
        // comes and is void; the question stays open until bob's.
        let letOld = () => {};
        world.gate = new Promise((resolve) => (letOld = resolve));
        void store.asked().then(() => answers++);
        let letNew = () => {};
        world.gate = new Promise((resolve) => (letNew = resolve));
        world.home = home("bob");
        newSession();
        expect(store.user()).toBeUndefined();
        letOld();
        await settled();
        expect(answers).toBe(3);
        expect(store.user()).toBeUndefined();
        world.gate = undefined;
        letNew();
        await settled();
        expect(answers).toBe(4);
        expect(store.user()).toBe("bob");

        // A read that fails has answered too: nothing waits for ever.
        world.gate = Promise.reject(new Error("the host is gone"));
        void store.asked().then(() => answers++);
        world.gate = undefined;
        await settled();
        expect(answers).toBe(5);
    });

    it("reads every list as far as the plugin's tables hold it, for the forms' checks too: past a hundred rows, and never on at the node", async () => {
        const { plugin, pages, world } = standIn();
        // 150 balances in the tables (they started with a hundred and
        // grew), and the node has more that the tables do not hold.
        world.balances = Array.from({ length: 150 }, (_, at) =>
            line(token(at + 1, ""), "1.0000", "ask"),
        );
        world.moreBalancesAtNode = true;
        world.held = Array.from({ length: 101 }, (_, at) => ({
            token_id: at + 1,
            token: "",
            custodian: "exchange",
            amount: "2.0000",
            kind: 16,
            tag: "",
            withdrawable: true,
            whole_only: false,
        }));
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        const forms = store.getState().view!.forms;
        // A token past the hundredth has its balance, and what is held.
        expect(forms.balances.length).toBe(150);
        expect(forms.balances.find((b) => b.tokenId === 150)?.amount).toBe(
            "1.0000",
        );
        expect(forms.heldForMe.length).toBe(101);
        // The second page of each was asked of the tables; the node's
        // cursor ("n:0:") was followed by nobody.
        expect(pages.sort()).toEqual([
            "balances after 99",
            "held_for_me after 99",
        ]);
    });

    it("stops at the node's cursor when the tables hold exactly a full page", async () => {
        const { plugin, pages, world } = standIn();
        world.balances = Array.from({ length: 100 }, (_, at) =>
            line(token(at + 1, ""), "1.0000", "ask"),
        );
        world.moreBalancesAtNode = true;
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        expect(store.getState().view!.forms.balances.length).toBe(100);
        expect(pages).toEqual([]);
    });

    it("keeps what it shows when a read fails, and reads again at the next change", async () => {
        const { plugin, world, emit } = standIn();
        const store = new WalletStore(plugin);
        store.start();
        await settled();
        const good = world.balances;
        world.balances = undefined as unknown as BalanceLine[];
        const warn = console.warn;
        console.warn = () => {};
        emit("synced");
        await settled();
        console.warn = warn;
        expect(store.getState().view?.user).toBe("alice");
        world.balances = good;
        world.home = home("alice", "3 tokens");
        emit("synced");
        await settled();
        expect(store.getState().home?.title).toBe("3 tokens");
    });

    it("gives the legacy write forms the raw rows in the shape they were written for", async () => {
        const { plugin, world } = standIn();
        world.balances = [
            line(token(1, "cfe"), "5.0000", "ask"),
            line(token(2, ""), "0.0000", "accept"),
            line(token(3, ""), "0.0000", "reject"),
            line(token(4, ""), "0.0000", "something new"),
        ];
        const store = new WalletStore(plugin, noteTokens);
        store.start();
        await settled();
        const forms = store.getState().view!.forms;
        expect(
            forms.tokens.map((t) => [t.id, t.maxIssued, t.iconHash]),
        ).toEqual([
            [1, "1000.0000", ""],
            [2, "1000.0000", ""],
            [3, "1000.0000", ""],
            [4, "1000.0000", ""],
        ]);
        // Those the user has some of, or chose to accept.
        expect(listedBalances(forms).map((b) => b.tokenId)).toEqual([1, 2]);
        expect(spendable(forms).map((b) => b.tokenId)).toEqual([1]);
        // A state this page does not know is the default: ask.
        expect([1, 2, 3, 4, 9].map((id) => stateOf(forms, id))).toEqual([
            "ask",
            "accept",
            "reject",
            "ask",
            "ask",
        ]);
        expect([tokenName(1), tokenName(2)]).toEqual(["CFE", "Token #2"]);
    });
});
