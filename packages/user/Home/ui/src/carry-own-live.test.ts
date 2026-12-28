// THE DOCK'S OWN LIVE QUERY (carry.ts `live`): opened on the dock's channel to an app's plugin as that app's own view
// opens one, the query and every answer as BYTES; over when it is stopped, when the supervisor ends it, when what came
// is no answer, when its channel's host is another session's, and when the dock closes its channels. Nothing in it
// runs on a clock. And an event's record reaches whoever listens (`on`).
import { afterEach, describe, expect, it, vi } from "vitest";

import { LIVE_ITEM_MAX_BYTES, LIVE_QUERY_MAX_BYTES, type LiveItem, MESSAGE, REQUEST, carrier } from "./carry";

const made = (who: string | null = "alice1", more: Partial<Parameters<typeof carrier>[0]> = {}) => {
    const posted: Record<string, unknown>[] = [];
    const told: unknown[] = [];
    const unasked = new Set<string>();
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message }),
        who: () => who,
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: (app) => !unasked.has(app),
        device: () => undefined,
        ...more,
    });
    return { carry, posted, told, unasked };
};
const back = (channel: string, payload: object) => ({ type: MESSAGE, channel, payload });
const state = (session: number, user = "alice1") => ({ kind: "state", state: { user, status: session ? "live" : "starting", session } });
const QUERY = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);
/** What a query's two handlers were told, in order. */
const heard = () => {
    const items: LiveItem[] = [];
    const ends: (string | undefined)[] = [];
    return { items, ends, onItem: (item: LiveItem) => void items.push(item), onEnd: (reason?: string) => void ends.push(reason) };
};
/** Lets what was put off until "after this call has returned" run. */
const turn = () => Promise.resolve().then(() => undefined);
const idOf = (posted: Record<string, unknown>[], n = 0) => posted.filter((m) => m.action === "live")[n].id as number;

afterEach(() => void vi.useRealTimers());

describe("the dock's own live query of an app's plugin", () => {
    it("opens the dock's channel as that app's view, as `ask` does and once, and sends the query's bytes as they came", async () => {
        const { carry, posted } = made();
        const a = heard();
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock/profiles", action: "open", view: "profiles" },
            { type: REQUEST, channel: "dock/profiles", action: "live", id: posted[1].id, query: QUERY },
        ]);
        // (The same bytes, not a copy or a text of them.)
        expect(posted[1].query).toBe(QUERY);
        // A question and a second query on the same channel: no second open, and no id used twice.
        const asked = carry.ask("profiles", "provider", { account: "bob22" }).catch(() => undefined);
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        expect(posted.filter((m) => m.action === "open")).toHaveLength(1);
        expect(new Set(posted.slice(1).map((m) => m.id)).size).toBe(3);
        // (The dock's own plugin: no view is named, as for its questions.)
        carry.live("home", QUERY, a.onItem, a.onEnd);
        expect(posted.find((m) => m.channel === "dock/home")).toEqual({ type: REQUEST, channel: "dock/home", action: "open", packed: true });
        carry.forgetOwn();
        await asked;
    });

    it("an answer reaches `onItem` with its block, its two marks and ITS BYTES UNTOUCHED; no page is told anything", () => {
        const { carry, posted, told } = made();
        const a = heard();
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        const answer = new Uint8Array([1, 0xff, 0, 0x80]);
        carry.back(back("dock/profiles", { kind: "live", id: idOf(posted), block: 7, pending: true, followed: false, answer, more: "not handed on" }));
        expect(a.items).toEqual([{ block: 7, pending: true, followed: false, answer }]);
        expect(a.items[0].answer).toBe(answer);
        expect(Object.keys(a.items[0]).sort()).toEqual(["answer", "block", "followed", "pending"]);
        // At the size itself it is still an answer.
        const most = new Uint8Array(LIVE_ITEM_MAX_BYTES);
        carry.back(back("dock/profiles", { kind: "live", id: idOf(posted), block: 8, pending: false, followed: true, answer: most }));
        expect([a.items[1].block, a.items[1].pending, a.items[1].followed, a.items[1].answer === most]).toEqual([8, false, true, true]);
        // An answer with an id nobody opened, or on a channel that is not the dock's own: handed to nobody.
        carry.back(back("dock/profiles", { kind: "live", id: 999, block: 9, pending: false, followed: true, answer }));
        carry.back(back("profiles:1:c1", { kind: "live", id: idOf(posted), block: 9, pending: false, followed: true, answer }));
        expect(a.items).toHaveLength(2);
        expect([a.ends, told]).toEqual([[], []]);
        carry.forgetOwn();
    });

    it("what is not an answer of one ends the query: its opener is told once, in words, the supervisor is told `live-stop`, and nothing more is handed on", () => {
        const bad: object[] = [
            { answer: "00ff80" },
            { answer: new Uint8Array(LIVE_ITEM_MAX_BYTES + 1) },
            { answer: [0, 255] },
            { answer: QUERY, block: "7" },
            { answer: QUERY, block: -1 },
            { answer: QUERY, pending: "no" },
            { answer: QUERY, followed: undefined },
        ];
        for (const [n, more] of bad.entries()) {
            const { carry, posted } = made();
            const a = heard();
            carry.live("profiles", QUERY, a.onItem, a.onEnd);
            const id = idOf(posted);
            carry.back(back("dock/profiles", { kind: "live", id, block: 7, pending: false, followed: true, ...more }));
            expect(a.items, `the form numbered ${n}`).toEqual([]);
            expect(a.ends).toEqual(["what came for the live query is not an answer of one (or is more than 8 MiB)"]);
            expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock/profiles", action: "live-stop", id });
            // A good answer after it, and the supervisor's own end of it: the query is over, and nobody is told again.
            carry.back(back("dock/profiles", { kind: "live", id, block: 8, pending: false, followed: true, answer: QUERY }));
            carry.back(back("dock/profiles", { kind: "live-end", id, message: "stopped" }));
            expect([a.items.length, a.ends.length]).toEqual([0, 1]);
        }
    });

    it("`stop()` tells the supervisor `live-stop`, once; nothing arrives after it and its end is not told", () => {
        const { carry, posted } = made();
        const a = heard();
        const b = heard();
        const stop = carry.live("profiles", QUERY, a.onItem, a.onEnd);
        carry.live("profiles", QUERY, b.onItem, b.onEnd);
        const [first, second] = [idOf(posted, 0), idOf(posted, 1)];
        stop();
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock/profiles", action: "live-stop", id: first });
        stop();
        expect(posted.filter((m) => m.action === "live-stop")).toHaveLength(1);
        // An answer that was on its way, and the supervisor's end of it: not handed on.
        carry.back(back("dock/profiles", { kind: "live", id: first, block: 7, pending: false, followed: true, answer: QUERY }));
        carry.back(back("dock/profiles", { kind: "live-end", id: first }));
        expect([a.items, a.ends]).toEqual([[], []]);
        // The other query on the same channel is still open.
        carry.back(back("dock/profiles", { kind: "live", id: second, block: 7, pending: false, followed: true, answer: QUERY }));
        expect(b.items).toHaveLength(1);
        carry.forgetOwn();
        // (The channel is closed: a stop after that sends nothing.)
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock/profiles", action: "close" });
    });

    it("the supervisor ends it (`live-end`): the opener is told once, with the words where there are some; no `live-stop` is sent and nothing is asked again", () => {
        const { carry, posted } = made();
        const a = heard();
        const b = heard();
        const stop = carry.live("profiles", QUERY, a.onItem, a.onEnd);
        carry.live("profiles", QUERY, b.onItem, b.onEnd);
        const sent = posted.length;
        carry.back(back("dock/profiles", { kind: "live-end", id: idOf(posted, 0), message: "profiles has no client plugin" }));
        carry.back(back("dock/profiles", { kind: "live-end", id: idOf(posted, 0), message: "again" }));
        carry.back(back("dock/profiles", { kind: "live-end", id: idOf(posted, 1) }));
        expect([a.ends, b.ends]).toEqual([["profiles has no client plugin"], [undefined]]);
        stop();
        expect(posted).toHaveLength(sent);
    });

    it("AN ACCOUNT CHANGE (the dock closes its channels) ends every open query, each exactly once, after its channel is closed", () => {
        const { carry, posted } = made();
        const a = heard();
        const b = heard();
        const c = heard();
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        carry.live("profiles", QUERY, b.onItem, b.onEnd);
        // (A query's end may open it again: by then every channel of the account before is closed.)
        const atEnd: unknown[] = [];
        carry.live("vserver", QUERY, c.onItem, (reason) => {
            c.onEnd(reason);
            atEnd.push(posted.filter((m) => m.action === "close").map((m) => m.channel));
        });
        const stopped = heard();
        carry.live("tokens", QUERY, stopped.onItem, stopped.onEnd)();
        const ids = [idOf(posted, 0), idOf(posted, 1)];
        carry.forgetOwn();
        expect([a.ends, b.ends, c.ends]).toEqual([["the account changed"], ["the account changed"], ["the account changed"]]);
        expect(atEnd).toEqual([["dock/profiles", "dock/vserver", "dock/tokens"]]);
        // (One stopped before: its end is not told.)
        expect(stopped.ends).toEqual([]);
        // Again, and what the supervisor still had on its way: nobody is told a second time, and nothing is handed on.
        carry.forgetOwn();
        carry.back(back("dock/profiles", { kind: "live-end", id: ids[0], message: "the session ended" }));
        carry.back(back("dock/profiles", { kind: "live", id: ids[1], block: 7, pending: false, followed: true, answer: QUERY }));
        expect([a.ends.length, b.ends.length, c.ends.length, b.items.length]).toEqual([1, 1, 1, 0]);
        // (Nothing was told the supervisor for them but the close of each channel.)
        expect(posted.filter((m) => m.action === "live-stop").map((m) => m.channel)).toEqual(["dock/tokens"]);
    });

    it("A ROLE CHANGE (the channel's host becomes another session's) ends every query of that channel exactly once; one opened again in between stays open", () => {
        const { carry, posted } = made();
        const a = heard();
        const b = heard();
        const other = heard();
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        carry.live("vserver", QUERY, other.onItem, other.onEnd);
        // The first state of all: nothing was open under another session.
        carry.back(back("dock/profiles", state(4)));
        carry.back(back("dock/profiles", state(4)));
        expect(a.ends).toEqual([]);
        // The channel is moved to another host: "starting" (no session), then that host's own number.
        carry.back(back("dock/profiles", state(0)));
        expect(a.ends).toEqual(["the session ended"]);
        // (Opened again at its end, as the layer above does: the next host serves it.)
        carry.live("profiles", QUERY, b.onItem, b.onEnd);
        carry.back(back("dock/profiles", state(9)));
        expect([a.ends.length, b.ends]).toEqual([1, []]);
        carry.back(back("dock/profiles", { kind: "live", id: idOf(posted, 2), block: 3, pending: false, followed: true, answer: QUERY }));
        expect(b.items).toHaveLength(1);
        // A host that says another number straight away (no "starting" between): over as well.
        carry.back(back("dock/profiles", state(10)));
        expect(b.ends).toEqual(["the session ended"]);
        // The one that was over already is told nothing more, and what still comes under its number reaches nobody.
        carry.back(back("dock/profiles", { kind: "live", id: idOf(posted, 0), block: 4, pending: false, followed: true, answer: QUERY }));
        carry.back(back("dock/profiles", { kind: "live-end", id: idOf(posted, 0), message: "late" }));
        expect([a.ends, a.items]).toEqual([["the session ended"], []]);
        // The other app's channel heard none of it.
        expect(other.ends).toEqual([]);
        // (The host that is over let go of them itself: the supervisor is told nothing for them.)
        expect(posted.filter((m) => m.action === "live-stop")).toEqual([]);
        carry.forgetOwn();
    });

    it("THE HOST SAYS IT IS NOT LIVE (`stale`, `not live`): every query of THAT channel is over at once, each told once with the host's own reason, and the supervisor is told `live-stop` for each; none waits for an answer nobody gives", () => {
        for (const [status, reason, told] of [
            ["stale", "the connection to the node was lost", "the connection to the node was lost"],
            ["not live", "", "the host is not live"],
            ["stale", "tokens has no client plugin", "tokens has no client plugin"],
        ]) {
            const { carry, posted } = made();
            const a = heard();
            const b = heard();
            const other = heard();
            carry.live("profiles", QUERY, a.onItem, a.onEnd);
            carry.live("profiles", QUERY, b.onItem, b.onEnd);
            carry.live("vserver", QUERY, other.onItem, other.onEnd);
            const ids = [idOf(posted, 0), idOf(posted, 1)];
            carry.back(back("dock/profiles", state(4)));
            expect(a.ends).toEqual([]);
            carry.back(back("dock/profiles", { kind: "state", state: { user: "alice1", status, reason, session: 4 } }));
            expect([a.ends, b.ends, other.ends]).toEqual([[told], [told], []]);
            expect(posted.filter((m) => m.action === "live-stop")).toEqual(ids.map((id) => ({ type: REQUEST, channel: "dock/profiles", action: "live-stop", id })));
            // Said again, and what the host still had on its way: nobody is told twice, and nothing is handed on.
            carry.back(back("dock/profiles", { kind: "state", state: { user: "alice1", status, reason, session: 4 } }));
            carry.back(back("dock/profiles", { kind: "live", id: ids[0], block: 7, pending: false, followed: true, answer: QUERY }));
            expect([a.ends.length, b.ends.length, a.items.length]).toEqual([1, 1, 0]);
            // One opened again (the person's "Try again", or the host saying it is live) is a query like any other.
            const again = heard();
            carry.live("profiles", QUERY, again.onItem, again.onEnd);
            carry.back(back("dock/profiles", state(4)));
            carry.back(back("dock/profiles", { kind: "live", id: idOf(posted, 3), block: 8, pending: false, followed: true, answer: QUERY }));
            expect([again.items.length, again.ends]).toEqual([1, []]);
            carry.forgetOwn();
        }
    });

    it("THE HOST'S STATE IS HANDED ON AS IT IS SAID, with the app whose channel it was said on: the dock's own channels only, and only what is a state", () => {
        const states: string[] = [];
        const { carry, posted } = made("alice1", { hostState: (app, status, session) => void states.push(`${app} ${status}${session === undefined ? "" : ` ${session}`}`) });
        const a = heard();
        // (The page's own host says its state on the dock's channel to its OWN plugin: opened by listening, once, with nothing asked and no view named.)
        carry.listen("home");
        carry.listen("home");
        expect(posted).toEqual([{ type: REQUEST, channel: "dock/home", action: "open", packed: true }]);
        carry.live("vserver", QUERY, a.onItem, a.onEnd);
        carry.back(back("dock/home", state(0)));
        carry.back(back("dock/home", state(4)));
        carry.back(back("dock/vserver", { kind: "state", state: { user: "alice1", status: "stale", reason: "vserver's plugin could not start" } }));
        carry.back(back("dock/home", { kind: "state", state: { user: "alice1", status: "not live", session: 4 } }));
        // (No state: an answer, a state with no word, and a state on a channel that is not the dock's own.)
        carry.back(back("dock/home", { kind: "live-end", id: 999, message: "stale" }));
        carry.back(back("dock/home", { kind: "state", state: { user: "alice1", status: 7 } }));
        carry.back(back("home:1:c1", { kind: "state", state: { user: "alice1", status: "stale" } }));
        // (With the host's own number, where the state names one.)
        expect(states).toEqual(["home starting 0", "home live 4", "vserver stale", "home not live 4"]);
        carry.forgetOwn();
    });

    it("for nobody, of an app the dock does not ask, or with what is not a query's bytes: nothing is sent, and the end is told once the call has returned", async () => {
        const words = `a live query is bytes, at most ${LIVE_QUERY_MAX_BYTES} of them`;
        const nobody = made(null);
        const { carry, posted, unasked } = made();
        unasked.add("vserver");
        const cases: [() => () => void, string][] = [
            [() => nobody.carry.live("profiles", QUERY, n.onItem, n.onEnd), "not asked"],
            [() => carry.live("vserver", QUERY, n.onItem, n.onEnd), "not asked"],
            [() => carry.live("NOT AN APP", QUERY, n.onItem, n.onEnd), "not asked"],
            [() => carry.live("profiles", "00ff80" as unknown as Uint8Array, n.onItem, n.onEnd), words],
            [() => carry.live("profiles", [0, 255] as unknown as Uint8Array, n.onItem, n.onEnd), words],
            [() => carry.live("profiles", new Uint8Array(LIVE_QUERY_MAX_BYTES + 1), n.onItem, n.onEnd), words],
        ];
        let n = heard();
        for (const [open, why] of cases) {
            n = heard();
            open();
            // (Not inside the call: whoever opened it holds its stop first.)
            expect(n.ends).toEqual([]);
            await turn();
            expect(n.ends, why).toEqual([why]);
        }
        expect([posted, nobody.posted]).toEqual([[], []]);
        // One that was stopped before it was told is told nothing.
        n = heard();
        cases[0][0]()();
        await turn();
        expect(n.ends).toEqual([]);
        // At the size itself it is a query.
        carry.live("profiles", new Uint8Array(LIVE_QUERY_MAX_BYTES), n.onItem, n.onEnd);
        expect(posted.map((m) => m.action)).toEqual(["open", "live"]);
        carry.forgetOwn();
    });

    it("NOTHING IN IT RUNS ON A CLOCK: no time limit, and nothing is asked again however long no answer comes", () => {
        vi.useFakeTimers();
        const { carry, posted } = made();
        const a = heard();
        carry.live("profiles", QUERY, a.onItem, a.onEnd);
        expect(vi.getTimerCount()).toBe(0);
        vi.advanceTimersByTime(24 * 3600 * 1000);
        expect(posted.map((m) => m.action)).toEqual(["open", "live"]);
        expect(a.ends).toEqual([]);
        // (Still open: an answer a day later is handed on.)
        carry.back(back("dock/profiles", { kind: "live", id: idOf(posted), block: 7, pending: false, followed: true, answer: QUERY }));
        expect(a.items).toHaveLength(1);
        carry.forgetOwn();
    });
});

describe("an event of an app's plugin on the dock's channel", () => {
    it("ITS RECORD reaches the handler beside the block; a handler that takes only the block is called as before", () => {
        const { carry } = made();
        const got: unknown[][] = [];
        let plain = 0;
        carry.on("tokens", "balance_changed", (block, record) => void got.push([block, record]));
        carry.on("tokens", "balance_changed", () => void plain++);
        carry.listen("tokens");
        const line = { token: { id: 1, precision: 4, label: "PSI" }, amount: "40.0000" };
        carry.back(back("dock/tokens", { kind: "event", name: "balance_changed", json: JSON.stringify(line), session: 1, block: 6759 }));
        carry.back(back("dock/tokens", { kind: "event", name: "balance_changed", json: "null", session: 1 }));
        // What the host carries that is no record: none is handed on, and the event is still heard.
        carry.back(back("dock/tokens", { kind: "event", name: "balance_changed", json: "{not json", session: 1, block: 6760 }));
        carry.back(back("dock/tokens", { kind: "event", name: "balance_changed", session: 1 }));
        expect(got).toEqual([
            [6759, line],
            [undefined, null],
            [6760, undefined],
            [undefined, undefined],
        ]);
        expect(plain).toBe(4);
        carry.forgetOwn();
    });
});
