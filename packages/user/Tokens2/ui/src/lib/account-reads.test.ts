// An account's lists are never another account's: the history and the
// owned tokens are kept under the account's name, the plugin answers for
// whoever its host runs as NOW, and the account can change in the tab
// while the pages of the account that was are still on screen. Each test
// here changes the session around a read and holds that nothing of the
// new account (bob) is ever kept or shown under the old one's (alice's)
// name. The store is the real one, against a stand-in for the plugin;
// the query client is the real one.
import type { Home, WalletPlugin } from "./plugin";
import type { ActivityPage } from "@/hooks/use-activity";

import {
    InfiniteQueryObserver,
    QueryClient,
    QueryObserver,
} from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import {
    NotThisAccount,
    headReader,
    ownedReader,
    readAs,
    retryUnlessAnother,
} from "./account-reads";
import { WalletStore } from "./store";

const home = (user: string): Home => ({
    user,
    title: "1 token",
    waiting: "",
    banner: "",
    banner_memo: "",
    banner_hint: "",
    banner_token: 0,
    empty: "",
    liveness: { state: "live", label: "Live", title: "", text: "Live" },
    names: [],
});
const none = {
    edges: [],
    pageInfo: { hasNextPage: false, endCursor: "" },
    block: 7,
};

/** The plugin as one host after another runs it: it answers for `user`. */
const standIn = () => {
    const handlers = new Map<string, ((args: unknown) => void)[]>();
    let session: (() => void) | undefined;
    const world = {
        user: "alice",
        /** Set to hold the next list read back until it is let go. */
        gate: undefined as Promise<void> | undefined,
        lists: 0,
    };
    /** A list's answer says whose it is: that is what must never cross. */
    const list = async () => {
        world.lists++;
        if (world.gate) await world.gate;
        return `of ${world.user}`;
    };
    const plugin = {
        call: async (method: string) =>
            method === "home" ? home(world.user) : none,
        on: (event: string, handler: (args: unknown) => void) => {
            handlers.set(event, [...(handlers.get(event) ?? []), handler]);
            return () => {};
        },
        onSession: (handler: () => void) => {
            session = handler;
            return () => {};
        },
    } as unknown as WalletPlugin;
    return {
        plugin,
        world,
        list,
        emit: (event: string) =>
            handlers.get(event)?.forEach((handler) => handler({})),
        /** Another account signs in in this tab: the host is the new account's. */
        becomes: (user: string) => {
            world.user = user;
            session?.();
        },
    };
};

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

/** Everything the client ever held under a key, as text, as it changed. */
const everHeld = (client: QueryClient, key: readonly unknown[]) => {
    const seen: string[] = [];
    const look = () => {
        const data = client.getQueryData(key);
        if (data !== undefined) seen.push(JSON.stringify(data));
    };
    client.getQueryCache().subscribe(look);
    return seen;
};

const historyPage = (whose: string): ActivityPage => ({
    items: [{ cursor: whose, row: { title: whose } as never }],
    next: "",
});

/** The history list as the hook keeps it (hooks/use-activity.ts). */
const history = (
    client: QueryClient,
    store: WalletStore,
    user: string,
    list: () => Promise<string>,
) => {
    const key = ["activity", user, 0, false] as const;
    const read = async () => historyPage(await list());
    const observer = new InfiniteQueryObserver(client, {
        queryKey: key,
        queryFn: () => readAs(store, user, read),
        initialPageParam: "",
        getNextPageParam: () => undefined,
        staleTime: Infinity,
        gcTime: 0,
        retry: retryUnlessAnother,
    });
    const off = store.onHistory(headReader(store, client, key, user, read));
    return { key, observer, off };
};

/** The owned tokens as the hook keeps them (hooks/use-tokens.ts). */
const owned = (
    client: QueryClient,
    store: WalletStore,
    user: string,
    list: () => Promise<string>,
) => {
    const key = ["ownedTokens", user] as const;
    const observer = new QueryObserver(client, {
        queryKey: key,
        queryFn: () => readAs(store, user, list),
        retry: retryUnlessAnother,
    });
    const off = store.onOwned(ownedReader(store, client, key, user));
    return { key, observer, off };
};

const started = async () => {
    const world = standIn();
    const store = new WalletStore(world.plugin);
    store.start();
    await settled();
    expect(store.user()).toBe("alice");
    return { ...world, store, client: new QueryClient() };
};

describe("a list kept for one account is never answered for another", () => {
    it("the history: the account changes while alice's page is still on screen, and the page goes after it", async () => {
        const { store, client, list, becomes } = await started();
        const alice = history(client, store, "alice", list);
        const seen = everHeld(client, alice.key);
        const unsubscribe = alice.observer.subscribe(() => {});
        await settled();
        expect(JSON.stringify(client.getQueryData(alice.key))).toContain(
            "of alice",
        );
        const reads = () => seen.length;
        const before = reads();

        // Bob signs in in this tab. Alice's page is still mounted when
        // the store hears of it, and is taken down just after.
        becomes("bob");
        unsubscribe();
        alice.off();
        await settled();
        await settled();

        // Nothing was made under alice's name (her list went with her
        // page: it is kept no longer than it is shown), and nothing of
        // bob's was ever there.
        expect(client.getQueryData(alice.key)).toBeUndefined();
        expect(seen.slice(before).join()).not.toContain("of bob");
        expect(seen.join()).not.toContain("of bob");
    });

    it("the history: new entries are said, the first page is asked for again, and the account changes before the answer", async () => {
        const { store, client, list, world, emit, becomes } = await started();
        const alice = history(client, store, "alice", list);
        const seen = everHeld(client, alice.key);
        const unsubscribe = alice.observer.subscribe(() => {});
        await settled();
        const first = world.lists;

        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        emit("history_changed");
        await settled();
        expect(world.lists).toBe(first + 1);
        // The answer is still out; bob signs in; it comes back as bob's.
        becomes("bob");
        world.gate = undefined;
        letGo();
        await settled();
        await settled();

        expect(seen.join()).not.toContain("of bob");
        expect(JSON.stringify(client.getQueryData(alice.key))).toContain(
            "of alice",
        );
        // And with her page gone as well: nothing is made under her name.
        unsubscribe();
        alice.off();
        await settled();
        expect(client.getQueryData(alice.key)).toBeUndefined();
        expect(seen.join()).not.toContain("of bob");
    });

    it("the history: a read begun for alice's page after the account changed is not made, and one answered after it is not kept", async () => {
        const { store, client, list, world, becomes } = await started();
        const read = async () => historyPage(await list());
        // Answered after the change.
        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        const out = readAs(store, "alice", read);
        becomes("bob");
        world.gate = undefined;
        letGo();
        await expect(out).rejects.toBeInstanceOf(NotThisAccount);
        await settled();
        // Begun after the change: the plugin is not even asked.
        const asked = world.lists;
        await expect(readAs(store, "alice", read)).rejects.toBeInstanceOf(
            NotThisAccount,
        );
        expect(world.lists).toBe(asked);
        // It is not a failure to try again.
        expect(retryUnlessAnother(0, new NotThisAccount("alice"))).toBe(false);
        expect(retryUnlessAnother(0, new Error("the node"))).toBe(true);
        expect(client.getQueryData(["activity", "alice", 0, false])).toBe(
            undefined,
        );
    });

    it("the owned tokens: the account changes while alice's page is still on screen", async () => {
        const { store, client, list, world, becomes } = await started();
        const alice = owned(client, store, "alice", list);
        const seen = everHeld(client, alice.key);
        const shown: unknown[] = [];
        const unsubscribe = alice.observer.subscribe((result) =>
            shown.push(result.data),
        );
        await settled();
        expect(client.getQueryData(alice.key)).toBe("of alice");
        const asked = world.lists;

        becomes("bob");
        await settled();
        await settled();

        // Her list was not asked for again on bob's host, and holds hers.
        expect(world.lists).toBe(asked);
        expect(client.getQueryData(alice.key)).toBe("of alice");
        expect(seen.join()).not.toContain("of bob");
        expect(shown).not.toContain("of bob");
        unsubscribe();
        alice.off();
    });

    it("the owned tokens: they are said to have changed, are asked for again, and the account changes before the answer", async () => {
        const { store, client, list, world, emit, becomes } = await started();
        const alice = owned(client, store, "alice", list);
        const seen = everHeld(client, alice.key);
        const shown: unknown[] = [];
        const unsubscribe = alice.observer.subscribe((result) =>
            shown.push(result.data),
        );
        await settled();
        const asked = world.lists;

        let letGo = () => {};
        world.gate = new Promise((resolve) => (letGo = resolve));
        emit("owned_changed");
        await settled();
        expect(world.lists).toBe(asked + 1);
        becomes("bob");
        world.gate = undefined;
        letGo();
        await settled();
        await settled();

        expect(client.getQueryData(alice.key)).toBe("of alice");
        expect(seen.join()).not.toContain("of bob");
        expect(shown).not.toContain("of bob");
        // Nor is it asked for again and again: not a failure to retry.
        expect(world.lists).toBe(asked + 1);
        // Bob's own list, under his own name, is his.
        const bob = owned(client, store, "bob", list);
        const off = bob.observer.subscribe(() => {});
        await settled();
        expect(client.getQueryData(bob.key)).toBe("of bob");
        expect(client.getQueryData(alice.key)).toBe("of alice");
        off();
        bob.off();
        unsubscribe();
        alice.off();
    });
});
