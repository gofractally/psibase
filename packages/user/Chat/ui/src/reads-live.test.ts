// The page's live queries (./reads-live.ts) against WHAT THE PLUGIN SAYS:
// the request bytes the page's prepared queries make are the very bytes the
// plugin's own tests make from the same text, and the answers read here are
// bytes the plugin wrote in those tests (./fixtures, kept by
// ../../client-plugin/tests/page_queries.rs). Only `live` is answered by
// hand here.
//
// The plugin's sessions were played signed in with a name whose number gives
// the name back and with one whose number is a hash: both are read.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { isHashed, numberText } from "../../../Tokens/ui/e2e/names.mjs";
import { sameAccount } from "@/lib/account";
import type { ListPage, Live, Standing } from "@/reads";
import { ENDED, type LivePlugin, liveReads } from "@/reads-live";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));

type Item = Parameters<Parameters<LivePlugin["live"]>[1]>[0];
type Opened = { query: Uint8Array; onItem: (item: Item) => void; onEnd?: (error?: string) => void; stopped: boolean };

/** A plugin whose `live` a test answers by hand. */
const pluginOf = () => {
    const opened: Opened[] = [];
    const plugin: LivePlugin = {
        live: (query, onItem, onEnd) => {
            const one: Opened = { query, onItem, onEnd, stopped: false };
            opened.push(one);
            return () => void (one.stopped = true);
        },
    };
    return { opened, reads: liveReads(plugin) };
};
const heard = <T>() => {
    const said: Live<T>[] = [];
    return { said, tell: (now: Live<T>) => void said.push(now) };
};
const item = (answer: Uint8Array, more: Partial<Item> = {}): Item => ({ block: 0, pending: false, followed: true, answer, ...more });
const answered = <T>(data: T, more: Partial<Live<T>> = {}): Live<T> => ({ data, error: undefined, pending: false, followed: true, ...more });

/** The two accounts the plugin's sessions were signed in as (page_queries.rs `READABLE`, `HASHED`), as they are typed. */
const SIGNED_IN = [
    ["readable", "alice-4821"],
    ["hashed", "alexandra-longname-4821"],
] as const;

describe("the page's prepared queries", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        const { opened, reads } = pluginOf();
        reads.standing(() => undefined);
        reads.list("conversations", 50, null, () => undefined);
        reads.list("requests", 50, null, () => undefined);
        expect(opened.map((o) => [...o.query])).toEqual([[...fixture("standing.request")], [...fixture("conversations.request")], [...fixture("requests.request")]]);
    });

    it("say nothing yet of a list while the account's seed is not open: no answer, and no failure", () => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<ListPage>();
        reads.list("conversations", 50, null, tell);
        opened[0].onItem(item(fixture("conversations.locked.answer")));
        expect(said).toEqual([{ data: undefined, error: undefined, pending: false, followed: true }]);
    });

    it("say what each item says of itself: something is on its way, the node sends no events", () => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<Standing>();
        reads.standing(tell);
        opened[0].onItem(item(fixture("standing.readable.ready.answer"), { pending: true, followed: false }));
        expect(said[0]).toMatchObject({ pending: true, followed: false, error: undefined });
        expect(said[0].data?.status.unlocked).toBe(true);
    });

    it("say why in words when a query ends or its answer cannot be read, and tell nobody once it is closed", () => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<Standing>();
        const stop = reads.standing(tell);
        opened[0].onEnd!("this supervisor has no live queries");
        opened[0].onEnd!();
        // (An answer of the plugin's own, cut short.)
        opened[0].onItem(item(fixture("standing.readable.ready.answer").slice(0, 10)));
        expect(said.slice(0, 2)).toEqual([
            { data: undefined, error: "this supervisor has no live queries", pending: false, followed: false },
            { data: undefined, error: ENDED, pending: false, followed: false },
        ]);
        expect(said).toHaveLength(3);
        expect(said[2]).toEqual({ data: undefined, error: "the answer is not a pql response", pending: false, followed: false });
        expect(opened[0].stopped).toBe(false);
        stop();
        expect(opened[0].stopped).toBe(true);
        opened[0].onItem(item(fixture("standing.readable.ready.answer")));
        opened[0].onEnd!("the session ended");
        expect(said).toHaveLength(3);
    });

    it("say why when the plugin cannot be asked at all", () => {
        const { said, tell } = heard<Standing>();
        const stop = liveReads({
            live: () => {
                throw new Error("the page is not in the dock");
            },
        }).standing(tell);
        expect(said).toEqual([{ data: undefined, error: "the page is not in the dock", pending: false, followed: false }]);
        stop();
    });
});

describe.each(SIGNED_IN)("what the plugin answered an account with a %s name", (kind, user) => {
    it("is who is signed in as the name was typed, how the account stands, who knocked and the work that waits", () => {
        expect(isHashed(user)).toBe(kind === "hashed");
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<Standing>();
        reads.standing(tell);
        for (const scene of ["unopened", "knocked", "ready", "owing"]) opened[0].onItem(item(fixture(`standing.${kind}.${scene}.answer`)));
        const unopened = { user, unlocked: false, published: false, mismatch: false, key_version: 0, pending: 0 };
        const ready = { user, unlocked: true, published: true, mismatch: false, key_version: 1, pending: 0 };
        expect(said).toEqual([
            answered({ status: unopened, knocks: [] }),
            answered({ status: unopened, knocks: ["bobby-7302"] }),
            answered({ status: ready, knocks: [] }),
            answered({ status: { ...ready, pending: 1 }, knocks: [] }),
        ]);
    });

    it("is the list's lines as the page's records, the person's own account named by its number", () => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<ListPage>();
        reads.list("conversations", 50, null, tell);
        opened[0].onItem(item(fixture(`conversations.${kind}.answer`)));
        expect(said).toHaveLength(1);
        const page = said[0].data!;
        expect(page.rows.map((line) => ({ ...line, conv: line.conv.length }))).toEqual([
            { conv: 32, group: false, peer: "carol-5503", title: "carol-5503", last_text: "two", last_at_ms: 1_700_000_000_006, last_from: numberText(user), unread: 0, request: false, safety_changed: false, online: false, waiting: false, picture: null },
            { conv: 32, group: false, peer: "bobby-7302", title: "bobby-7302", last_text: "one", last_at_ms: 1_700_000_000_004, last_from: numberText(user), unread: 0, request: false, safety_changed: false, online: false, waiting: false, picture: null },
        ]);
        // (The plugin's word for the person is the account's number: the name itself only where it is readable.)
        expect(page.rows[0].last_from === user).toBe(kind === "readable");
        expect(sameAccount(page.rows[0].last_from!, user)).toBe(true);
        expect(sameAccount(page.rows[0].peer!, user)).toBe(false);
        expect(page.more).toBe(false);
        // Where the page ends: the place of its last line (the time it says, then the conversation), as it came.
        const last = page.rows[1];
        expect(page.next).toBe(Number(last.last_at_ms).toString(16).padStart(16, "0") + last.conv);
    });

    it("is the requests, from the other list", () => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<ListPage>();
        reads.list("requests", 50, null, tell);
        opened[0].onItem(item(fixture(`requests.${kind}.answer`)));
        expect(said[0].data!.rows.map((line) => ({ ...line, conv: line.conv.length }))).toEqual([
            { conv: 32, group: false, peer: "dana-6614", title: "dana-6614", last_text: "Hello, it is Dana", last_at_ms: 1_700_000_000_006, last_from: "dana-6614", unread: 1, request: true, safety_changed: false, online: false, waiting: false, picture: null },
        ]);
        expect(said[0].data!.more).toBe(false);
    });

    it("asks for the next page from the place the page before ended at, in the plugin's own bytes", () => {
        const { opened, reads } = pluginOf();
        const top = heard<ListPage>();
        reads.list("conversations", 1, null, top.tell);
        opened[0].onItem(item(fixture(`conversations.${kind}.top.answer`)));
        const first = top.said[0].data!;
        expect(first.rows.map((line) => line.peer)).toEqual(["carol-5503"]);
        expect(first.more).toBe(true);
        const rest = heard<ListPage>();
        reads.list("conversations", 1, first.next, rest.tell);
        expect([...opened[1].query]).toEqual([...fixture(`conversations.${kind}.after.request`)]);
        opened[1].onItem(item(fixture(`conversations.${kind}.after.answer`)));
        expect(rest.said[0].data!.rows.map((line) => line.peer)).toEqual(["bobby-7302"]);
        expect(rest.said[0].data!.more).toBe(false);
    });
});
