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
import type { ConvInfo } from "@/plugin";
import type { ListPage, Live, Standing, ThreadPage } from "@/reads";
import { ENDED, type LivePlugin, liveReads } from "@/reads-live";
import { unanswered } from "@/test/unanswered";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));

type Item = Parameters<Parameters<LivePlugin["live"]>[1]>[0];
type Opened = { query: Uint8Array; onItem: (item: Item) => void; onEnd?: (error?: string) => void; stopped: boolean };

/** A plugin whose `live` a test answers by hand, and whose `call` is written down (`refuses`: how it answers one). */
const pluginOf = (refuses?: () => Promise<unknown>) => {
    const opened: Opened[] = [];
    const called: [string, unknown][] = [];
    const plugin: LivePlugin = {
        live: (query, onItem, onEnd) => {
            const one: Opened = { query, onItem, onEnd, stopped: false };
            opened.push(one);
            return () => void (one.stopped = true);
        },
        call: (method, args) => {
            called.push([method, args]);
            return refuses ? refuses() : Promise.resolve(null);
        },
    };
    return { opened, called, reads: liveReads(plugin) };
};
/** What the plugin refused and nobody heard, since the test began. */
const left = unanswered();
const heard = <T>() => {
    const said: Live<T>[] = [];
    return { said, tell: (now: Live<T>) => void said.push(now) };
};
const item = (answer: Uint8Array, more: Partial<Item> = {}): Item => ({ block: 0, pending: false, followed: true, answer, ...more });
const answered = <T>(data: T, more: Partial<Live<T>> = {}): Live<T> => ({ data, error: undefined, pending: false, followed: true, ...more });

/** The id of no conversation, as the plugin's tests ask for one (page_queries.rs). */
const NOBODYS = "ab".repeat(16);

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
        reads.conversation(NOBODYS, () => undefined);
        expect(opened.map((o) => [...o.query])).toEqual([[...fixture("standing.request")], [...fixture("conversations.request")], [...fixture("requests.request")], [...fixture("conversation.none.request")]]);
    });

    it("say nothing yet of a conversation and of its thread while the account's seed is not open: no answer, and no failure", () => {
        const { opened, reads } = pluginOf();
        const info = heard<ConvInfo | null>();
        const lines = heard<ThreadPage>();
        reads.conversation(NOBODYS, info.tell);
        reads.messages(NOBODYS, 40, null, lines.tell);
        opened[0].onItem(item(fixture("conversation.locked.answer")));
        opened[1].onItem(item(fixture("messages.locked.answer")));
        expect(info.said).toEqual([{ data: undefined, error: undefined, pending: false, followed: true }]);
        expect(lines.said).toEqual([{ data: undefined, error: undefined, pending: false, followed: true }]);
    });

    it("say of a conversation the plugin has not that there is none, which is no failure; and of its thread that it has no line", () => {
        const { opened, reads } = pluginOf();
        const info = heard<ConvInfo | null>();
        const lines = heard<ThreadPage>();
        reads.conversation(NOBODYS, info.tell);
        reads.messages(NOBODYS, 40, null, lines.tell);
        opened[0].onItem(item(fixture("conversation.none.answer")));
        opened[1].onItem(item(fixture("messages.none.answer")));
        expect(info.said).toEqual([answered(null)]);
        expect(lines.said).toEqual([answered({ rows: [], more: false, next: null })]);
    });

    it("tell the plugin that the person opened Chat or came back to the list by its `refresh`: once each time it is said, and no query is opened for it", async () => {
        const { opened, called, reads } = pluginOf();
        reads.refresh();
        await left();
        expect(called).toEqual([["refresh", {}]]);
        reads.refresh();
        await left();
        expect(called).toEqual([["refresh", {}], ["refresh", {}]]);
        expect(opened).toEqual([]);
    });

    it.each([
        ["no seed is open", () => Promise.reject(new Error("locked: the chat seed has not been opened on this device yet"))],
        ["another account's seed is open", () => Promise.reject(new Error("locked"))],
        ["the plugin cannot be asked at all", () => { throw new Error("the page is not in the dock"); }],
    ] as const)("take it quietly when the plugin refuses that (%s): the refusal is heard, and nothing is said of it", async (_why, refuses) => {
        const { called, reads } = pluginOf(refuses);
        reads.refresh();
        expect(await left()).toEqual([]);
        expect(called).toEqual([["refresh", {}]]);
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

    it("tell on the plugin's words when it ends a query it cannot complete, of whatever kind, and open none again: that is the person's to do", () => {
        const STUCK = "Chat could not complete this answer: what it read for it was not what it lacked";
        const { opened, reads } = pluginOf();
        const info = heard<ConvInfo | null>();
        const lines = heard<ThreadPage>();
        const list = heard<ListPage>();
        reads.conversation(NOBODYS, info.tell);
        reads.messages(NOBODYS, 40, null, lines.tell);
        reads.list("requests", 50, null, list.tell);
        for (const one of opened) one.onEnd!(STUCK);
        for (const { said } of [info, lines, list]) expect(said).toEqual([{ data: undefined, error: STUCK, pending: false, followed: false }]);
        expect(opened).toHaveLength(3);
        expect(opened.map((one) => one.stopped)).toEqual([false, false, false]);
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
            call: () => Promise.resolve(null),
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

    /** What one of the conversation's answers says. */
    const infoOf = (scene: string) => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<ConvInfo | null>();
        reads.conversation(NOBODYS, tell);
        opened[0].onItem(item(fixture(`conversation.${kind}.${scene}`)));
        expect(said).toHaveLength(1);
        expect(said[0]).toMatchObject({ error: undefined, pending: false, followed: true });
        return said[0].data!;
    };
    /** What one of the thread's answers says. */
    const linesOf = (scene: string) => {
        const { opened, reads } = pluginOf();
        const { said, tell } = heard<ThreadPage>();
        reads.messages(NOBODYS, 40, null, tell);
        opened[0].onItem(item(fixture(`messages.${kind}.${scene}`)));
        expect(said).toHaveLength(1);
        return said[0].data!;
    };

    it("is a conversation of two as the page's record, asked for by its id in the plugin's own bytes; then with the name its opening brought, and a draft", () => {
        const info = infoOf("answer");
        const bobby = { account: "bobby-7302", name: "", nickname: "", avatar: "", online: false };
        const bare: ConvInfo = { conv: info.conv, group: false, title: "bobby-7302", admin: null, members: [bobby], request: false, safety_changed: false, draft: "", left: false, picture: null, direct: false };
        expect(info).toEqual(bare);
        expect(info.conv).toMatch(/^[0-9a-f]{32}$/);
        const { opened, reads } = pluginOf();
        reads.conversation(info.conv, () => undefined);
        expect([...opened[0].query]).toEqual([...fixture(`conversation.${kind}.request`)]);
        const named = { ...bobby, name: "Bobby Stone", avatar: "/avatar/bobby-7302" };
        expect(infoOf("named.answer")).toEqual({ ...bare, members: [named] });
        expect(infoOf("draft.answer")).toEqual({ ...bare, members: [named], draft: "see you at" });
        // The other account published another key: said, until the person acknowledges it.
        expect(infoOf("safety.answer")).toEqual({ ...bare, members: [named], draft: "see you at", safety_changed: true });
    });

    it("is a request: the conversation of somebody the person has not accepted", () => {
        const asked = infoOf("asked.answer");
        expect(asked).toEqual({ conv: asked.conv, group: false, title: "dana-6614", admin: null, members: [{ account: "dana-6614", name: "", nickname: "", avatar: "", online: false }], request: true, safety_changed: false, draft: "", left: false, picture: null, direct: false });
    });

    it("is the conversation with oneself, and a group: the person is named by the account's number, as a member and as the admin", () => {
        const notes = infoOf("self.answer");
        expect(notes).toMatchObject({ group: false, title: "Notes to self", admin: null });
        expect(notes.members.map((m) => m.account)).toEqual([numberText(user)]);
        expect(notes.members[0].account === user).toBe(kind === "readable");
        expect(sameAccount(notes.members[0].account, user)).toBe(true);
        const { opened, reads } = pluginOf();
        reads.conversation(notes.conv, () => undefined);
        expect([...opened[0].query]).toEqual([...fixture(`conversation.${kind}.self.request`)]);

        const garden = infoOf("group.answer");
        expect(garden).toMatchObject({ group: true, title: "Garden", admin: numberText(user), request: false, left: false, direct: false });
        // (A group's members stand in the order of their accounts' numbers, which is not the alphabet's: as a set.)
        expect(new Set(garden.members.map((m) => m.account))).toEqual(new Set([numberText(user), "bobby-7302", "carol-5503"]));
        expect(garden.members).toHaveLength(3);
        expect(garden.members.filter((m) => sameAccount(m.account, user))).toHaveLength(1);
        expect(sameAccount(garden.admin!, user)).toBe(true);
        expect(garden.members.find((m) => m.account === "bobby-7302")).toEqual({ account: "bobby-7302", name: "Bobby Stone", nickname: "", avatar: "/avatar/bobby-7302", online: false });
        expect(garden.picture).toBeNull();
        // With a picture (its hash); and after the person left: no member any more, and somebody else the admin.
        const pictured = infoOf("pictured.answer");
        expect(pictured.picture).toMatch(/^[0-9a-f]{64}$/);
        expect(pictured.left).toBe(false);
        const left = infoOf("left.answer");
        expect(left).toMatchObject({ group: true, left: true, admin: "bobby-7302", picture: pictured.picture });
        expect(left.members.some((m) => sameAccount(m.account, user))).toBe(false);
    });

    it("is a thread's lines as the page's records, each with its number, the oldest first; a line that was deleted keeps its number and is none", () => {
        const page = linesOf("answer");
        expect(page.rows.map((row) => row.n)).toEqual([0, 1, 2, 4]);
        const [one, two, three, five] = page.rows.map((row) => row.line);
        const plain = { kind: "text", reply_to: null, reply_preview: null, reactions: [], attachments: [], note: "" };
        expect(one).toEqual({ ...plain, id: one.id, from: numberText(user), mine: true, sent_ms: 1_700_000_000_004, text: "one", state: "sent" });
        expect(two).toEqual({ ...plain, id: two.id, from: "bobby-7302", mine: false, sent_ms: 1_700_000_000_004, text: "two", state: "sent", reply_to: one.id, reply_preview: "one", reactions: [{ emoji: "+1", by: [numberText(user)] }] });
        expect(three).toEqual({ ...plain, id: three.id, from: "bobby-7302", mine: false, sent_ms: 1_700_000_000_004, text: "three", state: "sent", attachments: [{ index: 0, name: "note.txt", mime: "text/plain", size: 8 }] });
        expect(five).toEqual({ ...plain, id: five.id, from: numberText(user), mine: true, sent_ms: 1_700_000_001_006, text: "five", state: "delivered" });
        expect(new Set(page.rows.map((row) => row.line.id)).size).toBe(4);
        for (const row of page.rows) expect(row.line.id).toMatch(/^[0-9a-f]{32}$/);
        // (Who reacted is the person, by the account's number.)
        expect(two.reactions[0].by.some((by) => sameAccount(by, user))).toBe(true);
        expect(sameAccount(two.from, user)).toBe(false);
        // The thread begins with this page.
        expect(page.more).toBe(false);
        expect(page.next).toBe(0);
    });

    it("asks for a thread from its end, and for the page before from the number a page begins at, in the plugin's own bytes", () => {
        const conv = infoOf("answer").conv;
        const { opened, reads } = pluginOf();
        reads.messages(conv, 40, null, () => undefined);
        expect([...opened[0].query]).toEqual([...fixture(`messages.${kind}.request`)]);
        // The two numbers at the thread's end hold one line (the other was deleted), and the thread goes on before them.
        const end = linesOf("end.answer");
        expect(end.rows.map((row) => [row.n, row.line.text])).toEqual([[4, "five"]]);
        expect(end.more).toBe(true);
        expect(end.next).toBe(3);
        const before = heard<ThreadPage>();
        reads.messages(conv, 2, end.next, before.tell);
        expect([...opened[1].query]).toEqual([...fixture(`messages.${kind}.before.request`)]);
        opened[1].onItem(item(fixture(`messages.${kind}.before.answer`)));
        expect(before.said[0].data!.rows.map((row) => [row.n, row.line.text])).toEqual([
            [1, "two"],
            [2, "three"],
        ]);
        expect(before.said[0].data!.more).toBe(true);
        expect(before.said[0].data!.next).toBe(1);
    });

    it("is a group's own line: what was done, to what, and by whom", () => {
        const page = linesOf("group.answer");
        expect(page.rows.map((row) => [row.n, row.line.kind, row.line.note, row.line.text, row.line.from, row.line.mine])).toEqual([[0, "group", "created", "Garden", numberText(user), true]]);
    });

    it("is a request's line without what is attached to it", () => {
        const page = linesOf("asked.answer");
        expect(page.rows.map((row) => [row.n, row.line.from, row.line.text, row.line.mine, row.line.attachments])).toEqual([[0, "dana-6614", "Hello, it is Dana", false, []]]);
    });
});
