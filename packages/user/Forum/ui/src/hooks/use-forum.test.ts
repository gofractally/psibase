import { describe, expect, it } from "vitest";

import type { ForumPlugin } from "@/plugin";

import { sharingReads } from "./use-forum";

/** A plugin that counts what it is asked and answers when told to. */
const fake = () => {
    const asked: { method: string; args: unknown; answer: (value: unknown) => void }[] = [];
    const handlers = new Map<string, Set<(args: unknown) => void>>();
    const plugin = {
        call: (method: string, args: unknown) => new Promise((answer) => asked.push({ method, args, answer })),
        on: (event: string, handler: (args: unknown) => void) => {
            if (!handlers.has(event)) handlers.set(event, new Set());
            handlers.get(event)!.add(handler);
            return () => handlers.get(event)!.delete(handler);
        },
        state: () => ({ status: "live", reason: "", user: "alice", service: "forum", session: 1 }),
        onState: () => () => undefined,
        onSession: () => () => undefined,
    } as unknown as ForumPlugin;
    const tell = (event: string) => handlers.get(event)?.forEach((h) => h({ community: 1, topic: 0 }));
    return { plugin, asked, tell };
};

const page = { first: 30, after: null, last: null, before: null };

describe("a read that is asked twice at once", () => {
    it("is one request, answered to both", async () => {
        const { plugin, asked } = fake();
        const shared = sharingReads(plugin);
        const a = shared.call("my_communities", { page });
        const b = shared.call("my_communities", { page });
        expect(asked.length).toBe(1);
        asked[0].answer("mine");
        expect(await a).toBe("mine");
        expect(await b).toBe("mine");
        // Answered: the next one is asked anew.
        void shared.call("my_communities", { page });
        expect(asked.length).toBe(2);
    });

    it("is not shared with other arguments, and never for a command or a read of the device", () => {
        const { plugin, asked } = fake();
        const shared = sharingReads(plugin);
        void shared.call("my_communities", { page });
        void shared.call("my_communities", { page: { ...page, first: 24 } });
        void shared.call("join", { community: 1 });
        void shared.call("join", { community: 1 });
        void shared.call("draft", { community: 1, topic: 0 });
        void shared.call("draft", { community: 1, topic: 0 });
        expect(asked.length).toBe(6);
    });

    it("is asked anew after an event: the answer on its way may be old", () => {
        const { plugin, asked, tell } = fake();
        const shared = sharingReads(plugin);
        void shared.call("topics", { community: 1, category: 0, page });
        tell("changed");
        void shared.call("topics", { community: 1, category: 0, page });
        expect(asked.length).toBe(2);
    });
});

describe("a read asked ahead", () => {
    const posts = { community: 1, topic: 2, page: { ...page, first: 20 } };

    it("is given to the one who asks next, also after it was answered, and only once", async () => {
        const { plugin, asked } = fake();
        const shared = sharingReads(plugin);
        const early = shared.ahead("posts", posts);
        asked[0].answer("posts");
        await early;
        expect(await shared.call("posts", posts)).toBe("posts");
        expect(asked.length).toBe(1);
        void shared.call("posts", posts);
        expect(asked.length).toBe(2);
    });

    it("is dropped by an event", async () => {
        const { plugin, asked, tell } = fake();
        const shared = sharingReads(plugin);
        const early = shared.ahead("posts", posts);
        asked[0].answer("old");
        await early;
        tell("changed");
        void shared.call("posts", posts);
        expect(asked.length).toBe(2);
    });
});
