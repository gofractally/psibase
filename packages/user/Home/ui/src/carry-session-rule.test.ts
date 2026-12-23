// WHAT A STATE ENDS ON A CHANNEL OF THE DOCK'S OWN (carry.ts `sessionOver`): one rule for what the dock asked and for
// its live queries, the page library's (common-lib client-plugin.ts, SESSIONS). The real carrier, told states as a
// supervisor tells them.
//
// Why it is held here: a role is entered, and the dock's channel to an app's plugin moves to the role's host. The dock
// hears "starting" on no host (session 0), then that host's own number. A call made between the two is the next
// host's: the supervisor's frame keeps it for that host, which carries it out. The carrier ended it at that host's
// first number all the same, so a call with a press behind it was told "the session ended" and was done
// (gofractally/psibase#3183). The live queries had the first half of the rule and not the second.
import { afterEach, describe, expect, it } from "vitest";

import { type LiveItem, MESSAGE, REQUEST, carrier } from "./carry";
import { ACCOUNT_NOT_KNOWN, SESSION_ENDED } from "./roles-core";

const CHANNEL = "dock/shop";
const QUERY = new Uint8Array([1, 2, 3]);
/** What the dock does about a thing it was told, it does in its promises' turns. */
const turn = () => new Promise((r) => setTimeout(r, 0));
type Opened = { call: number; live: number; told?: string; items: LiveItem[]; ends: (string | undefined)[] };

const carriers: ReturnType<typeof carrier>[] = [];
// (What still waits when a test is over is let go of: nothing of it is left on a clock.)
afterEach(() => void carriers.splice(0).forEach((carry) => carry.forgetOwn()));

/** The dock's carrier, signed in as alice; `team` and `crew` are roles the dock itself entered. */
const made = () => {
    const posted: Record<string, unknown>[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: () => undefined,
        who: () => "alice",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        onStack: (account) => account === "team" || account === "crew",
    });
    carriers.push(carry);
    // (The channel is open before its host says anything: the dock has asked the shop's plugin something already.)
    void carry.ask("shop", "list").catch(() => undefined);
    const open: Record<string, Opened> = {};
    const last = (action: string) => posted.filter((m) => m.action === action).at(-1)!.id as number;
    return {
        carry,
        /** What the dock posted to the supervisor's frame on `channel`: each whole message. */
        postedOn: (channel: string) => posted.filter((m) => m.channel === channel),
        /** OPENED NOW, under a name: a call (with a press behind it, or one that reads), and a live query. */
        opens(name: string, how: "press" | "read" = "press") {
            const o: Opened = { call: 0, live: 0, items: [], ends: [] };
            void (how === "press" ? carry.intent("shop", "buy", {}) : carry.ask("shop", "buy", {})).then(
                (answer) => void (o.told = `answered ${JSON.stringify(answer)}`),
                (why: Error) => void (o.told = why.message),
            );
            o.call = last("call");
            carry.live(
                "shop",
                QUERY,
                (item) => void o.items.push(item),
                (reason) => void o.ends.push(reason),
            );
            o.live = last("live");
            open[name] = o;
        },
        /** The supervisor's word on the channel: the session's number (0: "starting", on no host yet) and the account its host is told. */
        async says(session: number, user = "alice") {
            carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "state", state: { status: session ? "live" : "starting", reason: "", user, service: "shop", session } } });
            await turn();
        },
        /** The supervisor's frame says the host the channel was being put on COULD NOT START, as it says it (Supervisor host/frame.ts `couldNotStart`). */
        async saysCouldNotStart(why: string) {
            carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "state", state: { status: "stale", reason: `the host could not start: ${why}`, user: "", service: "shop", session: 0 } } });
            await turn();
        },
        /** The frame's own answer to `name`'s call where the channel is on no host (frame.ts: `unavailable`). */
        async frameSaysUnavailable(name: string) {
            carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "reply", id: open[name].call, ok: false, source: "host", code: "unavailable", message: "the host could not start" } });
            await turn();
        },
        /** What `name`'s live query was ended with, each time. */
        endsOf: (name: string) => open[name].ends,
        /** The host that is there answers `name`'s call and its live query. */
        async answers(name: string) {
            carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "reply", id: open[name].call, ok: true, json: JSON.stringify({ done: name }) } });
            carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "live", id: open[name].live, block: 7, pending: false, followed: true, answer: QUERY } });
            await turn();
        },
        /** WHAT IS OVER, by name: the calls told "the session ended", and the live queries ended with those words (each told once). */
        over: () => ({
            asked: Object.keys(open).filter((name) => open[name].told === SESSION_ENDED),
            lives: Object.keys(open).filter((name) => open[name].ends.length === 1 && open[name].ends[0] === SESSION_ENDED),
        }),
        /** What `name` was told beyond that: its call's answer, and how many answers its live query had and how often it was ended. */
        of: (name: string) => ({ told: open[name].told, items: open[name].items.length, ended: open[name].ends.length }),
    };
};
const NOTHING = { asked: [], lives: [] };

describe("what a state ends on a channel of the dock's own: one rule for what was asked and for the live queries", () => {
    it("THE FIRST STATE ends nothing, a number or \"starting\"", async () => {
        for (const first of [41, 0]) {
            const h = made();
            // (A call that reads: one with a press behind it is not sent before the first state, below.)
            h.opens("before any state", "read");
            await h.says(first);
            expect(h.over()).toEqual(NOTHING);
            // (And both wait still: the host that comes answers them.)
            expect(h.of("before any state")).toEqual({ told: undefined, items: 0, ended: 0 });
            await h.answers("before any state");
            expect(h.of("before any state")).toEqual({ told: 'answered {"done":"before any state"}', items: 1, ended: 0 });
        }
    });

    it("ONE MOVE (a role entered): \"starting\" ends what the host before was asked; what is opened after it is the next host's, whose first number ends nothing, and that host answers it", async () => {
        const h = made();
        await h.says(41);
        h.opens("of the person's host");
        await h.says(0, "team");
        expect(h.over()).toEqual({ asked: ["of the person's host"], lives: ["of the person's host"] });
        h.opens("between");
        await h.says(42, "team");
        // (Nothing more is over, and nothing is told twice.)
        expect(h.over()).toEqual({ asked: ["of the person's host"], lives: ["of the person's host"] });
        expect(h.of("between")).toEqual({ told: undefined, items: 0, ended: 0 });
        await h.answers("between");
        expect(h.of("between")).toEqual({ told: 'answered {"done":"between"}', items: 1, ended: 0 });
    });

    it("TWO MOVES: each \"starting\" ends what the host before it was asked, and no more", async () => {
        const h = made();
        await h.says(41);
        h.opens("first host's");
        await h.says(0, "team");
        h.opens("between the first two");
        await h.says(42, "team");
        expect(h.over().asked).toEqual(["first host's"]);
        await h.says(0);
        expect(h.over()).toEqual({ asked: ["first host's", "between the first two"], lives: ["first host's", "between the first two"] });
        h.opens("between the last two");
        await h.says(43);
        await h.says(43);
        expect(h.over()).toEqual({ asked: ["first host's", "between the first two"], lives: ["first host's", "between the first two"] });
    });

    it("THE HOST OF ONE ACCOUNT IS STARTED AGAIN (\"starting\" as the account it was, then another number): \"starting\" ends what the host before was asked, and the next number nothing", async () => {
        const h = made();
        await h.says(41);
        h.opens("under 41");
        await h.says(0);
        expect(h.over()).toEqual({ asked: ["under 41"], lives: ["under 41"] });
        h.opens("between");
        await h.says(42);
        expect(h.over()).toEqual({ asked: ["under 41"], lives: ["under 41"] });
    });

    it("\"STARTING\" TWICE AS ONE ACCOUNT: the second ends nothing", async () => {
        const h = made();
        await h.says(41);
        await h.says(0, "team");
        h.opens("between");
        await h.says(0, "team");
        await h.says(42, "team");
        expect(h.over()).toEqual(NOTHING);
    });

    it("\"STARTING\" AS ONE ACCOUNT, THEN AS ANOTHER, before any number: what was opened in between was asked as the first, and is over; what is opened after is the last one's", async () => {
        const h = made();
        await h.says(41);
        await h.says(0, "team");
        h.opens("as the team");
        await h.says(0, "crew");
        expect(h.over()).toEqual({ asked: ["as the team"], lives: ["as the team"] });
        h.opens("as the crew");
        await h.says(43, "crew");
        expect(h.over()).toEqual({ asked: ["as the team"], lives: ["as the team"] });
    });

    it("A NUMBER, THEN THE SAME NUMBER: nothing is over", async () => {
        const h = made();
        await h.says(41);
        h.opens("under 41");
        await h.says(41);
        await h.says(41);
        expect(h.over()).toEqual(NOTHING);
    });

    it("A NUMBER, THEN ANOTHER with no \"starting\" between (the host was started again): over", async () => {
        const h = made();
        await h.says(41);
        h.opens("under 41");
        await h.says(42);
        expect(h.over()).toEqual({ asked: ["under 41"], lives: ["under 41"] });
    });

    it("THE ACCOUNT TOLD IS ANOTHER under the same number: over", async () => {
        const h = made();
        await h.says(41);
        h.opens("as alice");
        await h.says(41, "team");
        expect(h.over()).toEqual({ asked: ["as alice"], lives: ["as alice"] });
    });
});

describe("which account a call on a channel of the dock's own names (`as`): the one the channel was last told", () => {
    /** The calls posted on the dock's channel to the shop since the `from`th message on it: each whole message, without its id. */
    const calls = (h: ReturnType<typeof made>, from = 0) =>
        h
            .postedOn(CHANNEL)
            .slice(from)
            .filter((m) => m.action === "call")
            .map(({ id: _id, ...rest }) => rest);
    const read = (as?: string) => ({ type: REQUEST, channel: CHANNEL, action: "call", method: "buy", args: "{}", ...(as === undefined ? {} : { as }) });
    const press = (as: string) => ({ type: REQUEST, channel: CHANNEL, action: "call", method: "buy", args: "{}", intent: true, as });

    it("EVERY CALL NAMES IT, a read and a press alike: the person under their host's number, the role from \"starting\" as the role on, the person again once the role is left", async () => {
        const h = made();
        const says = async (session: number, user: string) => {
            const from = h.postedOn(CHANNEL).length;
            await h.says(session, user);
            h.opens(`a press at ${session} as ${user}`);
            h.opens(`a read at ${session} as ${user}`, "read");
            return calls(h, from);
        };
        expect(await says(41, "alice")).toEqual([press("alice"), read("alice")]);
        expect(await says(0, "team")).toEqual([press("team"), read("team")]);
        expect(await says(42, "team")).toEqual([press("team"), read("team")]);
        expect(await says(0, "alice")).toEqual([press("alice"), read("alice")]);
        expect(await says(43, "alice")).toEqual([press("alice"), read("alice")]);
    });

    it("BEFORE THE CHANNEL'S FIRST STATE no account can be named: A READ is posted unnamed and waits; A PRESS IS NOT POSTED and fails at once, in the carrier's own words; the channel is opened all the same, and once it is told an account the press is posted, named", async () => {
        const h = made();
        // (`made` has asked the shop's plugin something already: that read, and nothing else.)
        expect(calls(h)).toEqual([{ type: REQUEST, channel: CHANNEL, action: "call", method: "list", args: "{}" }]);
        h.opens("a read before any state", "read");
        h.opens("a press before any state");
        await turn();
        expect(h.of("a press before any state").told).toBe(ACCOUNT_NOT_KNOWN);
        expect(ACCOUNT_NOT_KNOWN).toMatch(/nothing was done$/);
        expect(h.of("a read before any state").told).toBeUndefined();
        expect(calls(h).slice(1)).toEqual([read()]);
        // A channel nothing was asked on yet: the press that is not sent opens it.
        const refused = h.carry.intent("mart", "buy", {}).then(() => "sent", (why: Error) => why.message); // prettier-ignore
        expect(await refused).toBe(ACCOUNT_NOT_KNOWN);
        expect(h.postedOn("dock/mart")).toEqual([{ type: REQUEST, channel: "dock/mart", action: "open", view: "mart" }]);
        h.carry.back({ type: MESSAGE, channel: "dock/mart", payload: { kind: "state", state: { status: "starting", reason: "", user: "alice", service: "mart", session: 51 } } });
        void h.carry.intent("mart", "buy", {}).catch(() => undefined);
        expect(h.postedOn("dock/mart").slice(1).map(({ id: _id, ...rest }) => rest)).toEqual([{ type: REQUEST, channel: "dock/mart", action: "call", method: "buy", args: "{}", intent: true, as: "alice" }]); // prettier-ignore
    });
});

describe("a press that says which account it is for (`intent(..., as)`: a change of an account's settings, written a moment later)", () => {
    const calls = (h: ReturnType<typeof made>, from = 0) =>
        h
            .postedOn(CHANNEL)
            .slice(from)
            .filter((m) => m.action === "call")
            .map(({ id: _id, ...rest }) => rest);
    const call = (as: string, more: object = {}) => ({ type: REQUEST, channel: CHANNEL, action: "call", method: "buy", args: "{}", ...more, as });
    const ended = (doing: Promise<unknown>) => doing.then((answer) => `answered ${JSON.stringify(answer)}`, (why: Error) => why.message); // prettier-ignore

    it("NAMES THAT ACCOUNT, not the one its channel was last told; a press that says none, and a read, name the channel's as before", async () => {
        const h = made();
        await h.says(41, "alice");
        // (The account in use is another by now: the channel is bob's.)
        await h.says(0, "bob");
        await h.says(42, "bob");
        const from = h.postedOn(CHANNEL).length;
        const forAlice = ended(h.carry.intent("shop", "buy", {}, "alice"));
        void h.carry.intent("shop", "buy", {}).catch(() => undefined);
        void h.carry.ask("shop", "buy", {}).catch(() => undefined);
        expect(calls(h, from)).toEqual([call("alice", { intent: true }), call("bob", { intent: true }), call("bob")]);
        // THE FRAME'S REFUSAL of the one that names alice on a channel that is bob's, in its own words, is what the press is told.
        const id = h.postedOn(CHANNEL).slice(from)[0].id;
        h.carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "reply", id, ok: false, source: "host", code: "another-account", message: "this app is entered as bob, not as alice: nothing was done" } });
        expect(await forAlice).toBe("this app is entered as bob, not as alice: nothing was done");
    });

    it("IS POSTED BEFORE THE CHANNEL'S FIRST STATE, named (there is an account to name); the first state ends it not, and the host that comes answers it", async () => {
        const h = made();
        const pressed = ended(h.carry.intent("shop", "buy", {}, "alice"));
        // (`made` asked one read before: the press is the second call, posted at once.)
        expect(calls(h).slice(1)).toEqual([call("alice", { intent: true })]);
        const id = h.postedOn(CHANNEL).at(-1)!.id;
        await h.says(0, "alice");
        await h.says(41, "alice");
        h.carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "reply", id, ok: true, json: JSON.stringify({ done: "for alice" }) } });
        expect(await pressed).toBe('answered {"done":"for alice"}');
        // (A press that says no account is still not sent before the first state: below, on a channel of its own.)
        expect(await ended(h.carry.intent("mart", "buy", {}))).toBe(ACCOUNT_NOT_KNOWN);
    });
});

describe("THE HOST A CHANNEL WAS BEING PUT ON COULD NOT START: the carrier ends nothing that was asked, and each call is told the frame's own answer", () => {
    it("what was asked since \"starting\" waits on, and is told \"the host could not start\" when the frame answers it; the account told last stands; the live queries are ended with the frame's reason, once", async () => {
        const h = made();
        await h.says(41);
        await h.says(0, "team");
        h.opens("as the team");
        await h.saysCouldNotStart("no room");
        // (Nothing that was asked is over by the carrier's doing.)
        expect(h.over()).toEqual(NOTHING);
        expect(h.of("as the team")).toEqual({ told: undefined, items: 0, ended: 1 });
        expect(h.endsOf("as the team")).toEqual(["the host could not start: no room"]);
        await h.frameSaysUnavailable("as the team");
        expect(h.of("as the team").told).toBe("the host could not start");
        // (The state named nobody without meaning it: what is asked next still names the team.)
        const from = h.postedOn(CHANNEL).length;
        h.opens("after it", "read");
        expect(h.postedOn(CHANNEL).slice(from).find((m) => m.action === "call")).toMatchObject({ method: "buy", as: "team" });
    });
});
