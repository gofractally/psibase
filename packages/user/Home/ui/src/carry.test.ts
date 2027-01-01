// The dock's carrier (carry.ts): what it carries between an app's page and the one supervisor, whose word names
// the app, and what the supervisor tells the dock itself.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, type Asked, KeyRowsChanged, KeyRowsHoldStands, KeyRowsNotKnown, KeyRowsRefusedUnread, KeyRowsUnanswered, MESSAGE, NOT_CARRIED, REQUEST, ROOTS_WAIT_MS, carrier, pressedRow, userOfState } from "./carry";

const made = (who: string | null = "alice", more: Partial<Parameters<typeof carrier>[0]> = {}) => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: Record<string, unknown> }[] = [];
    const presented: Asked[] = [];
    const dismissed: string[] = [];
    const unserved = new Set<string>();
    const unasked = new Set<string>();
    const devices: string[] = [];
    const unpublished: string[] = [];
    const keyNeeded: object[] = [];
    const state = { parted: false };
    const carry = carrier({
        parted: () => state.parted,
        unpublished: (why) => void unpublished.push(why),
        keyNeeded: (said) => void keyNeeded.push(said),
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message: message as Record<string, unknown> }),
        who: () => who,
        present: (asked) => void presented.push(asked),
        dismiss: (app, request) => void dismissed.push(`${app} ${request}`),
        serves: (app) => !unserved.has(app),
        asks: (app) => !unasked.has(app),
        device: (user) => void devices.push(user),
        ...more,
    });
    return { carry, posted, told, presented, dismissed, unserved, unasked, devices, unpublished, keyNeeded, state };
};
const ask = (action: string, more: object = {}, channel = "c1") => ({ type: REQUEST, channel, action, ...more });
const back = (channel: string, payload: object) => ({ type: MESSAGE, channel, payload });

describe("an app's page speaks to the one supervisor through the dock", () => {
    it("the app is the dock's word: a channel is opened as the view of the app whose frame asked, whatever the page names", () => {
        const { carry, posted } = made();
        expect(carry.from(1, "tokens", ask("open", { view: "exchange" }))).toBe(true);
        expect(posted).toEqual([{ type: REQUEST, channel: "tokens:1:c1", action: "open", view: "tokens" }]);
        // Asked twice: opened once.
        carry.from(1, "tokens", ask("open"));
        expect(posted).toHaveLength(1);
    });
    it("carries a call, the network's name and a close on an open channel, and nothing on one that is not", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("call", { id: 1, method: "balances", args: "{}" }));
        expect(posted).toEqual([]);
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("call", { id: 1, method: "balances", args: "{}", as: "alice" }));
        carry.from(1, "tokens", ask("network-name", { id: 2 }));
        carry.from(1, "tokens", ask("close"));
        carry.from(1, "tokens", ask("call", { id: 3, method: "balances", args: "{}" }));
        expect(posted.slice(1)).toEqual([
            { type: REQUEST, channel: "tokens:1:c1", action: "call", id: 1, method: "balances", args: "{}", as: "alice" },
            { type: REQUEST, channel: "tokens:1:c1", action: "network-name", id: 2 },
            { type: REQUEST, channel: "tokens:1:c1", action: "close" },
        ]);
    });
    it("carries nothing else a page asks of the frame: sign-out, a switch, a view's file, the dock's own word", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("open"));
        for (const action of ["sign-out", "switch-intent", "view-module", "views", "host-answer", "undecided"]) expect(carry.from(1, "tokens", ask(action, { id: 9, app: "tokens", request: "r" }))).toBe(true);
        expect(posted).toHaveLength(1);
        // What is not a request of the supervisor's is not this file's.
        expect(carry.from(1, "tokens", { dock: 1, type: "hello" })).toBe(false);
    });
    it("answers who is signed in itself: the dock's account, for every app", () => {
        const { carry, told, posted } = made("alice");
        carry.from(2, "exchange", ask("session", { id: 4 }));
        carry.from(2, "exchange", ask("accounts", { id: 5 }));
        expect(told.map((t) => t.message.payload)).toEqual([
            { kind: "session", id: 4, user: "alice", accounts: ["alice"] },
            { kind: "accounts", id: 5, accounts: ["alice"] },
        ]);
        expect(posted).toEqual([]);
    });
    it("in a role, who is signed in is answered BY APP, and not before it is known", async () => {
        // THE FAULT THIS HOLDS: the auth service's own page answered the role account (every page was answered the
        // same account, whichever app it was), or answered anything before the stack was confirmed.
        let known: (who: string) => void = () => undefined;
        const later = new Promise<string>((go) => (known = go));
        const { carry, told } = made("alice", { shownTo: (app) => (app === "auth-multi" ? "alice" : app === "tokens" ? "larimerllc" : later) });
        carry.from(1, "auth-multi", ask("session", { id: 1 }));
        carry.from(2, "tokens", ask("session", { id: 2 }));
        carry.from(3, "exchange", ask("session", { id: 3 }));
        expect(told.map((t) => [t.page, t.message.payload])).toEqual([
            [1, { kind: "session", id: 1, user: "alice", accounts: ["alice"] }],
            [2, { kind: "session", id: 2, user: "larimerllc", accounts: ["larimerllc"] }],
        ]);
        known("larimerllc");
        await later;
        await Promise.resolve();
        expect(told[2]).toEqual({ page: 3, message: { type: MESSAGE, channel: "c1", payload: { kind: "session", id: 3, user: "larimerllc", accounts: ["larimerllc"] } } });
    });
    it("two pages of one app (its tab, and its approval page on top of another app) never share a channel", () => {
        const { carry, posted, told } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(7, "tokens", ask("open"));
        expect(posted.map((p) => p.channel)).toEqual(["tokens:1:c1", "tokens:7:c1"]);
        carry.back(back("tokens:7:c1", { kind: "reply", id: 1, ok: true, json: "1" }));
        expect(told).toEqual([{ page: 7, message: { type: MESSAGE, channel: "c1", payload: { kind: "reply", id: 1, ok: true, json: "1" } } }]);
    });
    it("hands back a state, a reply and an event to the page that opened the channel, and nothing of another kind", () => {
        const { carry, told } = made();
        carry.from(1, "tokens", ask("open"));
        for (const kind of ["state", "reply", "event", "network-name"]) carry.back(back("tokens:1:c1", { kind }));
        for (const kind of ["present", "session", "accounts", "sign-out", "host-ask", "view-module", "session-changed"]) carry.back(back("tokens:1:c1", { kind }));
        carry.back(back("tokens:9:c1", { kind: "reply" }));
        expect(told.map((t) => (t.message.payload as { kind: string }).kind)).toEqual(["state", "reply", "event", "network-name"]);
    });
    it("a page that is gone has its channels closed", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("open", {}, "c2"));
        carry.from(2, "exchange", ask("open"));
        carry.gone(1);
        expect(posted.slice(3)).toEqual([
            { type: REQUEST, channel: "tokens:1:c1", action: "close" },
            { type: REQUEST, channel: "tokens:1:c2", action: "close" },
        ]);
    });
});

describe("another app's plugin needs the person's decision", () => {
    it("the supervisor says whose page to put on top, on the channel of the page that asked; the dock is told, the page is not", () => {
        const { carry, presented, told } = made();
        carry.from(3, "bridge", ask("open"));
        carry.back(back("bridge:3:c1", { kind: "dock-present", session: 1, app: "tokens", request: "abc123" }));
        expect(presented).toEqual([{ app: "tokens", request: "abc123", asker: 3, askerApp: "bridge", channel: "bridge:3:c1" }]);
        expect(told).toEqual([]);
    });
    it("takes only an app's name and an id in the form of one, and only on a channel that is open", () => {
        const { carry, presented } = made();
        carry.from(3, "bridge", ask("open"));
        for (const payload of [
            { kind: "dock-present", app: "Tokens", request: "abc" },
            { kind: "dock-present", app: "tokens/x", request: "abc" },
            { kind: "dock-present", app: "tokens", request: "a b" },
            { kind: "dock-present", app: "tokens", request: "../approve" },
            { kind: "dock-present", app: "tokens", request: "" },
            { kind: "dock-present", app: "tokens" },
        ])
            carry.back(back("bridge:3:c1", payload));
        carry.back(back("bridge:4:c1", { kind: "dock-present", app: "tokens", request: "abc" }));
        expect(presented).toEqual([]);
    });
    it("decided: the page comes down; closed without deciding: the supervisor is told on the asking page's channel", () => {
        const { carry, presented, dismissed, posted } = made();
        carry.from(3, "bridge", ask("open"));
        carry.back(back("bridge:3:c1", { kind: "dock-present", app: "tokens", request: "abc" }));
        carry.back(back("bridge:3:c1", { kind: "dock-dismiss", app: "tokens", request: "abc" }));
        expect(dismissed).toEqual(["tokens abc"]);
        carry.undecided(presented[0]);
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "bridge:3:c1", action: "undecided", app: "tokens", request: "abc" });
        // The asking page is gone: nothing is said for it.
        carry.gone(3);
        const before = posted.length;
        carry.undecided(presented[0]);
        expect(posted).toHaveLength(before);
    });
});

describe("the network's name, for the dock's header", () => {
    it("is asked of the supervisor once, on a channel of the dock's own, and is what it says: a name, or nothing", async () => {
        const { carry, posted, told } = made();
        const first = carry.networkName();
        expect(carry.networkName()).toBe(first);
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "network-name", id: 1 },
        ]);
        carry.back(back("dock", { kind: "state", state: {} }));
        carry.back(back("dock", { kind: "network-name", id: 1, ok: true, name: "  Open Network  ", block: 7 }));
        expect(await first).toBe("Open Network");
        expect(told).toEqual([]);
        const none = made();
        const asked = none.carry.networkName();
        none.carry.back(back("dock", { kind: "network-name", id: 1, ok: false, message: "no" }));
        expect(await asked).toBeUndefined();
        // No app's page can open or speak on the dock's own channel: a page's channel is always `<app>:<n>:<name>`.
        const other = made();
        other.carry.from(1, "tokens", ask("open", {}, "dock"));
        expect(other.posted[0].channel).toBe("tokens:1:dock");
    });
});

describe("a frame that names another app", () => {
    it("is carried as itself, with no mark: every app's frame, the reserved name `cli` too", () => {
        const { carry, posted } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(4, "cli", ask("open", { view: "tokens", terminal: true }, "marked"));
        carry.from(5, "exchange", ask("open", { view: "tokens", terminal: true }));
        expect(posted).toEqual([
            { type: REQUEST, channel: "cli:4:c1", action: "open", view: "cli" },
            { type: REQUEST, channel: "cli:4:marked", action: "open", view: "cli" },
            { type: REQUEST, channel: "exchange:5:c1", action: "open", view: "exchange" },
        ]);
    });
    it("what is not an app's name is posted as no view: a frame the dock made under such a name opens nothing", () => {
        const { carry, posted } = made();
        for (const app of ["Tokens", "tokens/view", ""]) carry.from(6, app, ask("open"));
        expect(posted).toEqual([]);
        // (The same message under an app's name is carried: the three above were held back for the name alone.)
        carry.from(6, "tokens", ask("open"));
        expect(posted).toEqual([{ type: REQUEST, channel: "tokens:6:c1", action: "open", view: "tokens" }]);
    });
    it("`view-module`, `views` and `host-answer` are carried for no frame, on a channel that is open", () => {
        const { carry, posted } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(5, "exchange", ask("open"));
        const before = posted.length;
        for (const [page, app] of [[4, "cli"], [5, "exchange"]] as const)
            for (const action of ["view-module", "views", "host-answer"]) carry.from(page, app, ask(action, { id: 7, apps: ["tokens"], ok: true, json: "[]" }));
        expect(posted).toHaveLength(before);
    });
    it("nothing of `view-module`, `views`, `host-ask` or `present` is handed back to any page", () => {
        const { carry, told } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(5, "exchange", ask("open"));
        for (const kind of ["view-module", "views", "host-ask", "present"]) {
            carry.back(back("cli:4:c1", { kind, id: 1 }));
            carry.back(back("exchange:5:c1", { kind, id: 1 }));
        }
        expect(told).toEqual([]);
    });
});

describe("CONTAINMENT: the dock speaks only for an app in its list", () => {
    it("a page of an app the dock does not speak for is told nothing and has nothing carried: not who is signed in, not a channel, not a call", () => {
        const d = made();
        d.unserved.add("evil");
        expect(d.carry.from(7, "evil", ask("session", { id: 1 }))).toBe(true);
        expect(d.carry.from(7, "evil", ask("accounts", { id: 2 }))).toBe(true);
        expect(d.carry.from(7, "evil", ask("open"))).toBe(true);
        expect(d.carry.from(7, "evil", ask("call", { id: 3, method: "m", args: "{}" }))).toBe(true);
        expect(d.told).toEqual([]);
        expect(d.posted).toEqual([]);
    });
    it("the two rules are apart: the dock's own question of an app the store lists is asked while a page of that app (not installed) is carried nothing, and the other way round", async () => {
        // (The wallet on a network that does not pre-add it: the dock reads the balance of it, and frames no page of it.)
        const d = made();
        d.unserved.add("tokens");
        void d.carry.ask("tokens", "balances").catch(() => undefined);
        expect(d.posted.map((m) => m.channel)).toEqual(["dock/tokens", "dock/tokens"]);
        d.posted.length = 0;
        expect(d.carry.from(7, "tokens", ask("session", { id: 1 }))).toBe(true);
        expect(d.carry.from(7, "tokens", ask("open"))).toBe(true);
        expect(d.carry.from(7, "tokens", ask("call", { id: 3, method: "transfer", args: "{}" }))).toBe(true);
        expect(d.told).toEqual([]);
        expect(d.posted).toEqual([]);
        // (An installed app the dock's own questions are not for: its page is carried, the dock asks it nothing.)
        const e = made();
        e.unasked.add("forum");
        await expect(e.carry.ask("forum", "x")).rejects.toThrow();
        e.carry.from(1, "forum", ask("open"));
        expect(e.posted).toEqual([{ type: REQUEST, channel: "forum:1:c1", action: "open", view: "forum" }]);
    });
});

describe("WHO THE DOCK IS ENTERED AS ON THIS DEVICE: the supervisor's word, beside the node's", () => {
    const state = (user: string, more: object = {}) => ({ kind: "state", state: { status: "live", reason: "", user, service: "tokens", session: 2, ...more } });
    const opened = () => {
        const d = made();
        d.carry.from(1, "tokens", ask("open"));
        return { ...d, channel: d.posted.find((m) => m.action === "open")!.channel as string };
    };
    it("the supervisor says somebody else than the dock shows: the page is not told, and the dock is told who", () => {
        const d = opened();
        d.carry.back(back(d.channel, state("bob")));
        expect(d.told).toEqual([]);
        expect(d.devices).toEqual(["bob"]);
    });
    it("the dock's own account: passed on to the page, and the dock is told it too", () => {
        const d = opened();
        d.carry.back(back(d.channel, state("alice")));
        expect(d.told.map((t) => (t.message.payload as { state: { user: string } }).state.user)).toEqual(["alice"]);
        expect(d.devices).toEqual(["alice"]);
    });
    it("THE SUPERVISOR SAYS NOBODY while the dock shows an account (this device's supervisor never held it: another port of the network, cleared storage): the page is NOT told it is a visitor, and the dock is told", () => {
        const d = opened();
        d.carry.back(back(d.channel, state("")));
        d.carry.back(back(d.channel, state("", { status: "starting", session: 0 })));
        expect(d.told).toEqual([]);
        expect(d.devices).toEqual(["", ""]);
    });
    it("a host that could not start names nobody without meaning it: the page hears the failure, and nothing is concluded of who is signed in", () => {
        const d = opened();
        d.carry.back(back(d.channel, state("", { status: "stale", session: 0, reason: "the host could not start: no worker" })));
        expect(d.told).toHaveLength(1);
        expect(d.devices).toEqual([]);
        // (Any other stale state is the host's own, and says who it runs as.)
        d.carry.back(back(d.channel, state("", { status: "stale", reason: "the connection dropped" })));
        expect(d.told).toHaveLength(1);
        expect(d.devices).toEqual([""]);
    });
    it("the dock asks on a channel of its own, before any app's page says anything, and takes the frame's answer", () => {
        const d = made();
        d.carry.askDevice();
        expect(d.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "session", id: 2 },
        ]);
        d.carry.back(back("dock", { kind: "session", id: 2, user: null, accounts: [] }));
        d.carry.back(back("dock", { kind: "session", id: 2, user: "alice", accounts: ["alice"] }));
        expect(d.devices).toEqual(["", "alice"]);
        // (An answer that is neither: nothing is told.)
        d.carry.back(back("dock", { kind: "session", id: 2, user: 7 }));
        expect(d.devices).toEqual(["", "alice"]);
        // The state of the host the dock's own channel is attached to says it as well, at every change.
        d.carry.back(back("dock", state("bob", { status: "stale", reason: "home has no client plugin" })));
        expect(d.devices).toEqual(["", "alice", "bob"]);
        expect(d.told).toEqual([]);
        // (One channel of the dock's own, opened once, also for the network's name.)
        void d.carry.networkName();
        expect(d.posted.filter((m) => m.action === "open")).toHaveLength(1);
    });
    describe("a frame that says nothing of who is NOBODY to the dock when its wait is over; one that cannot say has said nothing yet (gofractally/psibase#3208)", () => {
        afterEach(() => void vi.useRealTimers());
        const cannotSay = { kind: "session", id: 2, unavailable: true };
        it("THE FRAME CANNOT SAY (`unavailable`), and its host then NAMES THE ACCOUNT: the dock is told the account, once, and nothing before it (no nobody in between: nothing to make a round or a note of)", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            d.carry.back(back("dock", cannotSay));
            expect(d.devices).toEqual([]);
            await vi.advanceTimersByTimeAsync(1300);
            expect(d.devices).toEqual([]);
            d.carry.back(back("dock", state("alice")));
            expect(d.devices).toEqual(["alice"]);
            // (The host's word ended the wait: the time running out says nothing more.)
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(d.devices).toEqual(["alice"]);
        });
        it("THE FRAME CANNOT SAY, and its host then SAYS NOBODY: the dock is told nobody then, once (what the dock's round by itself goes by), and the wait is over", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            d.carry.back(back("dock", cannotSay));
            await vi.advanceTimersByTimeAsync(1300);
            expect(d.devices).toEqual([]);
            d.carry.back(back("dock", state("", { status: "starting", session: 0 })));
            expect(d.devices).toEqual([""]);
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(d.devices).toEqual([""]);
        });
        it("THE FRAME CANNOT SAY, AND NOTHING FOLLOWS: nobody when the time that began WITH THE QUESTION is over, not before and not later (a `cannot say` neither ends the wait nor starts it anew), and once", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            await vi.advanceTimersByTimeAsync(5000);
            d.carry.back(back("dock", cannotSay));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 5000 - 1);
            expect(d.devices).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(d.devices).toEqual([""]);
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(d.devices).toEqual([""]);
            // (A host that could not start names nobody without meaning it: it is no word of who either.)
            const failed = made();
            failed.carry.askDevice();
            failed.carry.back(back("dock", cannotSay));
            failed.carry.back(back("dock", state("", { status: "stale", session: 0, reason: "the host could not start: no worker" })));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            expect(failed.devices).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(failed.devices).toEqual([""]);
        });
        it("A LATE `cannot say`, after an account was said, changes nothing: the dock is told nothing more, then or at any later time", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            d.carry.back(back("dock", { kind: "session", id: 2, user: "alice", accounts: ["alice"] }));
            expect(d.devices).toEqual(["alice"]);
            d.carry.back(back("dock", cannotSay));
            expect(d.devices).toEqual(["alice"]);
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 3);
            expect(d.devices).toEqual(["alice"]);
            // (The same after the host's state said it.)
            const stated = made();
            stated.carry.askDevice();
            stated.carry.back(back("dock", state("alice")));
            stated.carry.back(back("dock", cannotSay));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 3);
            expect(stated.devices).toEqual(["alice"]);
        });
        it("NO ANSWER while the dock's questions wait: nobody, when that time is over and not before; what the frame says after it is told as ever", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            expect(d.devices).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(d.devices).toEqual([""]);
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(d.devices).toEqual([""]);
            d.carry.back(back("dock", { kind: "session", id: 2, user: "alice", accounts: ["alice"] }));
            expect(d.devices).toEqual(["", "alice"]);
        });
        it("an answer in time ends the wait: the frame's own, or the state of the dock's own channel's host", async () => {
            vi.useFakeTimers();
            const answered = made();
            answered.carry.askDevice();
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            answered.carry.back(back("dock", { kind: "session", id: 2, user: "alice", accounts: ["alice"] }));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(answered.devices).toEqual(["alice"]);
            const stated = made();
            stated.carry.askDevice();
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            stated.carry.back(back("dock", state("alice")));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(stated.devices).toEqual(["alice"]);
            // (An answer that says nothing of who, and a page's own channel's state: the wait goes on.)
            const waiting = made();
            waiting.carry.from(1, "tokens", ask("open"));
            waiting.carry.askDevice();
            waiting.carry.back(back("dock", { kind: "session", id: 2, user: 7 }));
            waiting.carry.back(back("dock", state("", { status: "stale", session: 0, reason: "the host could not start: no worker" })));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS);
            expect(waiting.devices).toEqual([""]);
        });
        it("asked again (the dock starts as another account): one wait, counted from the question asked last", async () => {
            vi.useFakeTimers();
            const d = made();
            d.carry.askDevice();
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            d.carry.askDevice();
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            expect(d.devices).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(d.devices).toEqual([""]);
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS * 2);
            expect(d.devices).toEqual([""]);
        });
    });
    it("a page's own `session` answer is not the dock's: only the dock's channel is believed", () => {
        const d = opened();
        d.carry.back(back(d.channel, { kind: "session", id: 2, user: "mallory", accounts: [] }));
        expect(d.devices).toEqual([]);
        expect(d.told).toEqual([]);
    });
});

describe("userOfState", () => {
    it("who a state says the host runs as; nothing for what is not a state", () => {
        expect(userOfState({ kind: "state", state: { user: "alice", status: "live" } })).toBe("alice");
        expect(userOfState({ kind: "state", state: { user: "", status: "live" } })).toBe("");
        expect(userOfState({ kind: "reply", state: { user: "alice" } })).toBeUndefined();
        expect(userOfState({ kind: "state", state: { user: 7 } })).toBeUndefined();
        expect(userOfState({ kind: "state" })).toBeUndefined();
        expect(userOfState(null)).toBeUndefined();
    });
});

describe("THE DOCK'S OWN QUESTION of an app's plugin", () => {
    it("opens a channel of its own as that app's view, once, and asks a method by name; the answer is the plugin's", async () => {
        const { carry, posted } = made();
        const stock = carry.ask("shop", "stock");
        const again = carry.ask("shop", "stock");
        expect(posted[0]).toEqual({ type: REQUEST, channel: "dock/shop", action: "open", view: "shop" });
        expect(posted.filter((m) => m.action === "open")).toHaveLength(1);
        const calls = posted.filter((m) => m.action === "call");
        expect(calls.map((m) => [m.channel, m.method, m.args])).toEqual([["dock/shop", "stock", "{}"], ["dock/shop", "stock", "{}"]]);
        carry.back(back("dock/shop", { kind: "reply", id: calls[0].id, ok: true, json: '{"open":true,"left":"72","of":"100"}' }));
        carry.back(back("dock/shop", { kind: "reply", id: calls[1].id, ok: false, source: "plugin", message: "an account's stock is its own to see" }));
        await expect(stock).resolves.toEqual({ open: true, left: "72", of: "100" });
        await expect(again).rejects.toThrow("its own to see");
    });
    it("no page can speak on such a channel or be told what comes back on it: a page's channel is never named so", async () => {
        const { carry, posted, told } = made();
        const asked = carry.ask("tokens", "balances", { page: { first: 50 } });
        carry.from(1, "tokens", ask("open", {}, "dock/tokens"));
        expect(posted.filter((m) => m.action === "open").map((m) => m.channel)).toEqual(["dock/tokens", "tokens:1:dock/tokens"]);
        const call = posted.find((m) => m.action === "call")!;
        expect(call.args).toBe('{"page":{"first":50}}');
        carry.back(back("dock/tokens", { kind: "reply", id: call.id, ok: true, json: "{}" }));
        await asked;
        expect(told).toEqual([]);
    });
    it("THE SUPERVISOR'S LIST OF OUTSIDE HOSTS is read and changed on that channel, unopened, with ids no call of the dock's has", async () => {
        const { carry, posted, told } = made();
        const plain = carry.ask("ipfs", "x").catch(() => undefined);
        const call = posted.find((m) => m.action === "call")!;
        const list = carry.outside("ipfs", "outside-list");
        const add = carry.outside("ipfs", "outside-add", { via: "ipfs", host: "x-files.nordhost.example", shown_ms: 2400 });
        const remove = carry.outside("chat", "outside-remove", { via: "chat", host: "x-files.nordhost.example" });
        const sent = posted.filter((m) => String(m.action).startsWith("outside-"));
        expect(sent[0]).toEqual({ type: REQUEST, channel: "dock/ipfs", action: "outside-list", id: sent[0].id });
        // THE ADD CARRIES THE QUESTION THE PERSON ANSWERED: the same line, and how long it was up.
        expect(sent[1]).toEqual({ type: REQUEST, channel: "dock/ipfs", action: "outside-add", id: sent[1].id, app: "ipfs", via: "ipfs", host: "x-files.nordhost.example", asked: { app: "ipfs", via: "ipfs", host: "x-files.nordhost.example", shown_ms: 2400 } });
        expect(sent[2]).toEqual({ type: REQUEST, channel: "dock/chat", action: "outside-remove", id: sent[2].id, app: "chat", via: "chat", host: "x-files.nordhost.example" });
        // (No channel was opened for `chat`: the supervisor needs none for these.)
        expect(posted.filter((m) => m.action === "open").map((m) => m.channel)).toEqual(["dock/ipfs"]);
        expect(new Set([call.id, ...sent.map((m) => m.id)]).size).toBe(4);
        for (const m of sent) expect(typeof m.id).toBe("number");
        // An answer on ANOTHER app's channel with that id is not this question's answer.
        carry.back(back("dock/chat", { kind: "reply", id: sent[0].id, ok: true, lines: [{ app: "chat" }] }));
        const lines = [{ app: "ipfs", via: "ipfs", host: "x-files.nordhost.example", at: 9 }];
        carry.back(back("dock/ipfs", { kind: "reply", id: sent[0].id, ok: true, lines }));
        carry.back(back("dock/ipfs", { kind: "reply", id: sent[1].id, ok: false, why: "too-soon" }));
        carry.back(back("dock/chat", { kind: "reply", id: sent[2].id, ok: true }));
        await expect(list).resolves.toEqual({ ok: true, lines });
        await expect(add).resolves.toEqual({ ok: false, why: "too-soon" });
        await expect(remove).resolves.toEqual({ ok: true, lines: undefined });
        // The plugin call on the same channel is still its own.
        carry.back(back("dock/ipfs", { kind: "reply", id: call.id, ok: true, json: "{}" }));
        await plain;
        expect(told).toEqual([]);
        // Nobody signed in, or not an app: nothing is sent, and the answer is a refusal.
        const nobody = made(null);
        await expect(nobody.carry.outside("ipfs", "outside-list")).resolves.toEqual({ ok: false, why: "not-signed-in" });
        await expect(carry.outside("NOT AN APP", "outside-list")).resolves.toEqual({ ok: false, why: "not-signed-in" });
        expect(nobody.posted).toEqual([]);
    });
    it("asks nothing for nobody, or of an app the dock does not speak for", async () => {
        const nobody = made(null);
        await expect(nobody.carry.ask("shop", "stock")).rejects.toThrow();
        const { carry, posted, unasked } = made();
        unasked.add("shop");
        await expect(carry.ask("shop", "stock")).rejects.toThrow();
        await expect(carry.ask("NOT AN APP", "stock")).rejects.toThrow();
        expect(posted).toEqual([]);
        expect(nobody.posted).toEqual([]);
    });
    it("a state on such a channel says who the dock is entered as; another session, or another account, ends what was asked", async () => {
        const { carry, posted, devices } = made();
        const first = carry.ask("shop", "stock");
        carry.back(back("dock/shop", { kind: "state", state: { user: "alice", status: "live", session: 4 } }));
        expect(devices).toEqual(["alice"]);
        carry.back(back("dock/shop", { kind: "state", state: { user: "alice", status: "live", session: 5 } }));
        await expect(first).rejects.toThrow("the session ended");
        const second = carry.ask("shop", "stock");
        carry.forgetOwn();
        await expect(second).rejects.toThrow("the account changed");
        expect(posted[posted.length - 1]).toEqual({ type: REQUEST, channel: "dock/shop", action: "close" });
        // (Asked again afterwards: the channel is opened again.)
        void carry.ask("shop", "stock").catch(() => undefined);
        expect(posted.filter((m) => m.action === "open")).toHaveLength(2);
        carry.forgetOwn();
    });
    it("an event of that app's plugin on the dock's channel tells the dock to ask again, and carries nothing", () => {
        const { carry } = made();
        let heard = 0;
        carry.on("shop", "sold", () => void heard++);
        void carry.ask("shop", "stock").catch(() => undefined);
        carry.back(back("dock/shop", { kind: "event", name: "sold", json: "{}", session: 1 }));
        carry.back(back("dock/shop", { kind: "event", name: "network", json: "{}", session: 1 }));
        carry.back(back("shop:1:c1", { kind: "event", name: "sold", json: "{}", session: 1 }));
        expect(heard).toBe(1);
        carry.forgetOwn();
    });
    // FAULT CAUGHT: the block the host says an event is of is dropped on the way to its handler: what is read because
    // of the event is then read as of any block, and answers what was true before the event's block was done.
    it("THE BLOCK THE HOST SAYS AN EVENT IS OF reaches the handler; what is not a block is none", () => {
        const { carry } = made();
        const heard: (number | undefined)[] = [];
        carry.on("shop", "sold", (block) => void heard.push(block));
        void carry.ask("shop", "stock").catch(() => undefined);
        carry.back(back("dock/shop", { kind: "event", name: "sold", json: "{}", session: 1, block: 6759 }));
        carry.back(back("dock/shop", { kind: "event", name: "sold", json: "{}", session: 1 }));
        carry.back(back("dock/shop", { kind: "event", name: "sold", json: "{}", session: 1, block: "6759" }));
        carry.back(back("dock/shop", { kind: "event", name: "sold", json: "{}", session: 1, block: -1 }));
        expect(heard).toEqual([6759, undefined, undefined, undefined]);
        carry.forgetOwn();
    });
});

describe("THE VAULT SEALS AND OPENS AN APP'S DATA: carried for a page, and asked for the dock itself", () => {
    it("a page's `seal` and `unseal` go on ITS channel (the app is the dock's word), and the answer comes back to it", () => {
        const { carry, posted, told } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("seal", { id: 4, name: "settings", data: "00ff", as: "alice", app: "home", view: "home" }));
        carry.from(1, "tokens", ask("unseal", { id: 5, name: "settings", data: "aa", as: "alice" }));
        expect(posted.slice(1)).toEqual([
            { type: REQUEST, channel: "tokens:1:c1", action: "seal", id: 4, name: "settings", data: "00ff", as: "alice" },
            { type: REQUEST, channel: "tokens:1:c1", action: "unseal", id: 5, name: "settings", data: "aa", as: "alice" },
        ]);
        carry.back(back("tokens:1:c1", { kind: "seal", id: 4, ok: true, data: "c1" }));
        expect(told.at(-1)).toEqual({ page: 1, message: { type: MESSAGE, channel: "c1", payload: { kind: "seal", id: 4, ok: true, data: "c1" } } });
    });
    it("nothing that is not well made, and nothing on a channel that is not open", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("seal", { id: 4, name: "settings", data: "00", as: "alice" }));
        carry.from(1, "tokens", ask("open"));
        for (const more of [{ name: "settings", data: "00", as: "alice" }, { id: 1, data: "00", as: "alice" }, { id: 1, name: "settings", as: "alice" }, { id: 1, name: "settings", data: "00" }, { id: 1, name: "n".repeat(65), data: "00", as: "alice" }])
            carry.from(1, "tokens", ask("seal", more));
        expect(posted.map((m) => m.action)).toEqual(["open"]);
    });
    it("THE MOST A `seal` OR AN `unseal` CARRIES is a sealed block of the most bytes, as hex (2 x 262,181 characters): that much goes on, and two characters more is dropped", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("open"));
        const most = "ab".repeat(262_181);
        for (const action of ["seal", "unseal"]) {
            carry.from(1, "tokens", ask(action, { id: 4, name: "settings", data: most, as: "alice" }));
            carry.from(1, "tokens", ask(action, { id: 5, name: "settings", data: `${most}ab`, as: "alice" }));
        }
        expect(posted.slice(1).map((m) => [m.action, m.id, String(m.data).length])).toEqual([
            ["seal", 4, 524_362],
            ["unseal", 4, 524_362],
        ]);
    });
    it("the dock's own: on its own channel, which names no app; the vault's refusal is told with its code", async () => {
        const { carry, posted } = made();
        const sealed = carry.seal("seal", "preferences", "00ff", "alice");
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "seal", id: 101, name: "preferences", data: "00ff", as: "alice" },
        ]);
        carry.back(back("dock", { kind: "seal", id: 101, ok: true, data: "c1c2" }));
        expect(await sealed).toBe("c1c2");
        const locked = carry.seal("unseal", "preferences", "c1c2", "alice");
        carry.back(back("dock", { kind: "seal", id: 102, ok: false, code: "locked", message: "the account's vault is locked in this browser" }));
        await expect(locked).rejects.toMatchObject({ code: "locked" });
    });
});

describe("THE DOCK'S OWN PLUGIN (its settings file)", () => {
    it("is asked on a channel that names no view: the dock's page is that app's page by its origin", async () => {
        const { carry, posted } = made();
        void carry.ask("home", "settings_read").catch(() => undefined);
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock/home", action: "open" },
            { type: REQUEST, channel: "dock/home", action: "call", id: 1, method: "settings_read", args: "{}" },
        ]);
    });
});

describe("a ticket for the account's connection to the introducer", () => {
    it("is asked for on the dock's own channel, and given to the dock", async () => {
        const { carry, posted } = made();
        const given = carry.ticket("alice");
        expect(posted.at(-1)).toMatchObject({ type: REQUEST, channel: "dock", action: "intro-ticket", as: "alice" });
        expect(posted.at(-1)).not.toHaveProperty("provider");
        const id = posted.at(-1)!.id;
        carry.back(back("dock", { kind: "intro-ticket", id, ok: true, ticket: "0123456789abcdef0123456789abcdef", socket: "wss://x-intro.net.example/socket" }));
        expect(await given).toEqual({ ticket: "0123456789abcdef0123456789abcdef", socket: "wss://x-intro.net.example/socket" });
        const other = carry.ticket("alice", "https://other.example");
        expect(posted.at(-1)).toMatchObject({ action: "intro-ticket", provider: "https://other.example" });
        carry.back(back("dock", { kind: "intro-ticket", id: posted.at(-1)!.id, ok: false, code: "unavailable", message: "that account's provider is another node: a login there is not built" }));
        await expect(other).rejects.toThrow("another node");
    });
    it("NO PAGE'S REQUEST FOR ONE IS CARRIED, and an answer that is not a ticket for a socket of the introducer's is refused", async () => {
        const { carry, posted, told } = made();
        carry.from(1, "chat", ask("open"));
        const before = posted.length;
        expect(carry.from(1, "chat", ask("intro-ticket", { id: 5, as: "alice" }))).toBe(true);
        expect(posted).toHaveLength(before);
        expect(told).toEqual([]);
        const given = carry.ticket("alice");
        carry.back(back("dock", { kind: "intro-ticket", id: posted.at(-1)!.id, ok: true, ticket: "0123456789abcdef0123456789abcdef", socket: "wss://evil.example/steal?x=" }));
        await expect(given).rejects.toThrow();
        // An answer on a page's channel is not the dock's.
        const again = carry.ticket("alice");
        carry.back(back("chat:1:c1", { kind: "intro-ticket", id: posted.at(-1)!.id, ok: true, ticket: "0123456789abcdef0123456789abcdef", socket: "wss://x-intro.net.example/socket" }));
        expect(told).toEqual([]);
        carry.back(back("dock", { kind: "intro-ticket", id: posted.at(-1)!.id, ok: true, ticket: "0123456789abcdef0123456789abcdef", socket: "wss://x-intro.net.example/socket" }));
        expect(await again).toMatchObject({ socket: "wss://x-intro.net.example/socket" });
    });
});

describe("the account's published keys, an app each", () => {
    /** A row with a key, as the panel is given it. */
    const CHAT = { app: "chat", kind: 2 };
    it("are read on the dock's own channel; a removal is said only with a row AND the boolean press", async () => {
        const { carry, posted } = made();
        const looked = carry.keyRows("alice", undefined, false);
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock", action: "key-rows", id: posted.at(-1)!.id, as: "alice", press: false });
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [{ app: "chat", kind: 2, key: "ff" }, { app: "notes-x", kind: 1 }] }));
        // (Only an app and a kind are taken from a row.)
        expect(await looked).toEqual([{ app: "chat", kind: 2 }, { app: "notes-x", kind: 1 }]);
        const removed = carry.keyRows("alice", CHAT, true);
        expect(posted.at(-1)).toMatchObject({ action: "key-rows", as: "alice", remove: "chat", press: true });
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [{ app: "notes-x", kind: 1 }] }));
        expect(await removed).toEqual([{ app: "notes-x", kind: 1 }]);
        // A row without a press, or a press that is not `true`: a read, and no app is named.
        void carry.keyRows("alice", CHAT, false).catch(() => undefined);
        expect(posted.at(-1)).toMatchObject({ action: "key-rows", press: false });
        expect("remove" in posted.at(-1)!).toBe(false);
        void carry.keyRows("alice", CHAT, "yes" as unknown as boolean).catch(() => undefined);
        expect("remove" in posted.at(-1)!).toBe(false);
        const refused = carry.keyRows("alice", CHAT, true);
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: false, code: "unavailable", message: "vault-locked: nothing was sent" }));
        await expect(refused).rejects.toThrow("nothing was sent");
        // THE LOOK AT THE DOCK'S START says so (`marked`), and only it: the frame then answers from its marks alone.
        void carry.keyRows("alice", undefined, false, true).catch(() => undefined);
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock", action: "key-rows", id: posted.at(-1)!.id, as: "alice", press: false, marked: true });
        void carry.keyRows("alice", CHAT, true, true).catch(() => undefined);
        expect("marked" in posted.at(-1)!).toBe(false);
        // A ROW OF ANOTHER PASSKEY's key, and the account's own row (no app's name, kind 3, said only as another's).
        const others = carry.keyRows("alice", undefined, false);
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [{ app: "", kind: 3, other: true }, { app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 0 }] }));
        expect(await others).toEqual([{ app: "", kind: 3, other: true }, { app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 0 }]);
        // THE ACCOUNT'S OLDER KEY ROOTS of another passkey: no app's name either, kind 4, said only as another's.
        const roots = carry.keyRows("alice", undefined, false);
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [{ app: "", kind: 3, other: true }, { app: "", kind: 4, other: true }, { app: "chat", kind: 2 }] }));
        expect(await roots).toEqual([{ app: "", kind: 3, other: true }, { app: "", kind: 4, other: true }, { app: "chat", kind: 2 }]);
        // Its removal names it: the empty name, with the press.
        void carry.keyRows("alice", { app: "", kind: 3 }, true).catch(() => undefined);
        expect(posted.at(-1)).toMatchObject({ action: "key-rows", remove: "", press: true });
        for (const rows of ["x", [{ app: "Chat", kind: 1 }], [{ app: "chat", kind: 3 }], [{ app: "chat" }], [null], [{ app: "", kind: 3 }], [{ app: "", kind: 1, other: true }], [{ app: "", kind: 4 }], [{ app: "chat", kind: 4, other: true }], [{ app: "", kind: 5, other: true }], [{ app: "chat", kind: 0, other: true }], [{ app: "chat", kind: 1, other: "yes" }]]) {
            const odd = carry.keyRows("alice", undefined, false);
            carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows }));
            await expect(odd).rejects.toThrow();
        }
    });
    it("NO PAGE'S REQUEST FOR THEM IS CARRIED, and an answer on a page's channel is not the dock's", async () => {
        const { carry, posted, told } = made();
        carry.from(1, "chat", ask("open"));
        const before = posted.length;
        expect(carry.from(1, "chat", ask("key-rows", { id: 5, as: "alice", remove: "chat", press: true }))).toBe(true);
        expect(carry.from(1, "chat", ask("key-rows", { id: 6, as: "alice", press: false }))).toBe(true);
        expect(posted).toHaveLength(before);
        expect(told).toEqual([]);
        const looked = carry.keyRows("alice", undefined, false);
        carry.back(back("chat:1:c1", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [] }));
        expect(told).toEqual([]);
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: true, rows: [{ app: "chat", kind: 1 }] }));
        expect(await looked).toEqual([{ app: "chat", kind: 1 }]);
    });
    const SHOWN: [string, { app: string; kind: number; other?: true }, object][] = [
        ["a row with a key: Remove", { app: "chat", kind: 2 }, { remove: "chat", shown: 2 }],
        ['a removed app\'s row: "Publish again"', { app: "notes-x", kind: 0 }, { remove: "notes-x", shown: 0 }],
        ["a row shown as holding another passkey's key", { app: "chat", kind: 1, other: true }, { remove: "chat", shown: 1, other: true }],
        ["the account's own row", { app: "", kind: 3, other: true }, { remove: "", shown: 3, other: true }],
    ];
    it.each(SHOWN)("A PRESS CARRIES WHAT ITS ROW SHOWED (%s): the request names the row's app, says the row's own kind as the number it is, and says `other` only where the row was shown as holding a key that is not this device's", (_which, row, said) => {
        const { carry, posted } = made();
        void carry.keyRows("alice", row, true).catch(() => undefined);
        expect(posted.at(-1)).toStrictEqual({ type: REQUEST, channel: "dock", action: "key-rows", id: posted.at(-1)!.id, as: "alice", ...said, press: true });
    });
    it("WITHOUT THE PRESS NOTHING OF A ROW IS SENT: neither its app nor what it showed", () => {
        const { carry, posted } = made();
        void carry.keyRows("alice", { app: "notes-x", kind: 0 }, false).catch(() => undefined);
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "dock", action: "key-rows", id: posted.at(-1)!.id, as: "alice", press: false });
    });
    it("THE ROW A PRESS IS ON (`pressedRow`) is the one listed with that app's button: the account's own row and never the older roots' row of the same name; none where the app is not listed", () => {
        const rows = [{ app: "", kind: 4, other: true as const }, { app: "", kind: 3, other: true as const }, { app: "chat", kind: 2 }, { app: "notes-x", kind: 0 }];
        expect([pressedRow(rows, ""), pressedRow(rows, "chat"), pressedRow(rows, "notes-x"), pressedRow(rows, "shop"), pressedRow(undefined, "chat"), pressedRow([rows[0]], "")]).toEqual([rows[1], rows[2], rows[3], undefined, undefined, undefined]);
    });
    /** The words of an answer under the code `changed` in these cases. They are the frame's to choose: the dock only shows them. */
    const CHANGED = "The list changed; look again.";
    it.each([
        ["under the code `changed`: a failure of the kind of its own, in the frame's words", { ok: false, code: "changed", message: CHANGED }, [true, CHANGED]],
        ["the same words under another code: a failure like any other", { ok: false, code: "unavailable", message: CHANGED }, [false, CHANGED]],
        ["that code on an answer that does not fail, with rows that are none: a failure like any other", { ok: true, code: "changed", rows: "x" }, [false, "not said"]],
    ])("THE FRAME'S ANSWER THAT THE LIST CHANGED IS KNOWN BY ITS CODE, never by its words (%s)", async (_which, payload, ended) => {
        const { carry, posted } = made();
        const asked = carry.keyRows("alice", CHAT, true).then(
            () => "done",
            (e: unknown) => [e instanceof KeyRowsChanged, (e as Error).message],
        );
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ...payload }));
        expect(await asked).toEqual(ended);
    });
    /** The kind of a failure of `keyRows`, as the panel tells them apart. */
    const kindOf = (e: unknown) =>
        e instanceof KeyRowsChanged ? "changed" : e instanceof KeyRowsNotKnown ? "not known" : e instanceof KeyRowsHoldStands ? "hold stands" : e instanceof KeyRowsRefusedUnread ? "refused unread" : e instanceof KeyRowsUnanswered ? "unanswered" : "plain";
    it.each([
        ["not-known", "not known"],
        ["hold-stands", "hold stands"],
        ["refused-unread", "refused unread"],
        ["unavailable", "plain"],
        ["a-code-of-no-kind", "plain"],
    ])("THE KIND OF A FAILED ANSWER GOES BY ITS CODE (`%s`: %s), and its words are the frame's", async (code, kind) => {
        const { carry, posted } = made();
        const asked = carry.keyRows("alice", CHAT, true).then(
            () => "done",
            (e: unknown) => [kindOf(e), (e as Error).message],
        );
        carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: false, code, message: "chain: refused" }));
        expect(await asked).toEqual([kind, "chain: refused"]);
    });
    describe("the wait for the frame's answer about them ends with none", () => {
        afterEach(() => void vi.useRealTimers());
        /** How a request ended, as the panel can tell it: whether the failure is of the wait's own kind, and its words. */
        const ending = (asked: Promise<unknown>) => {
            const ended: [boolean, string][] = [];
            void asked.catch((e: unknown) => void ended.push([e instanceof KeyRowsUnanswered, (e as Error).message]));
            return ended;
        };
        it("A PRESS: not before its own long wait is over, then a failure of a kind of its own; a failure the frame ANSWERED is not of that kind, even in the same words", async () => {
            vi.useFakeTimers();
            const { carry, posted } = made();
            const ended = ending(carry.keyRows("alice", CHAT, true));
            await vi.advanceTimersByTimeAsync(ROOTS_WAIT_MS - 1);
            expect(ended).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(ended).toEqual([[true, "no answer"]]);
            const answered = ending(carry.keyRows("alice", CHAT, true));
            carry.back(back("dock", { kind: "key-rows", id: posted.at(-1)!.id, ok: false, code: "unavailable", message: "no answer" }));
            await vi.advanceTimersByTimeAsync(0);
            expect(answered).toEqual([[false, "no answer"]]);
        });
        it("A READ (A PIN OF WHAT WAS SO BEFORE THE WAIT HAD A KIND OF ITS OWN, nothing of it is new): when it ends and in what words are as for every question of the dock's (the shorter wait, \"no answer\")", async () => {
            vi.useFakeTimers();
            const { carry } = made();
            const ended = ending(carry.keyRows("alice", undefined, false));
            await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
            expect(ended).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(ended.map(([, words]) => words)).toEqual(["no answer"]);
        });
    });
});

describe("a request the dock does not carry is ANSWERED, not dropped: the page does not wait for nothing", () => {
    it("while the dock carries for nobody (this device's supervisor is another account's): a call, a seal, the network's name and who is signed in are each refused in their own answer's shape, nothing reaches the supervisor, and nobody's name is said", () => {
        const { carry, posted, told, state } = made();
        state.parted = true;
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("call", { id: 1, method: "send", args: "{}" }));
        carry.from(1, "tokens", ask("seal", { id: 2, name: "n", data: "00", as: "alice" }));
        carry.from(1, "tokens", ask("network-name", { id: 3 }));
        carry.from(1, "tokens", ask("session", { id: 4 }));
        carry.from(1, "tokens", ask("accounts", { id: 5 }));
        expect(posted).toEqual([]);
        expect(told).toEqual([
            { page: 1, message: back("c1", { kind: "reply", id: 1, ok: false, source: "host", code: "unavailable", message: NOT_CARRIED }) },
            { page: 1, message: back("c1", { kind: "seal", id: 2, ok: false, code: "unavailable", message: NOT_CARRIED }) },
            { page: 1, message: back("c1", { kind: "network-name", id: 3, ok: false, message: NOT_CARRIED }) },
            { page: 1, message: back("c1", { kind: "session", id: 4, unavailable: true }) },
            { page: 1, message: back("c1", { kind: "accounts", id: 5, accounts: [] }) },
        ]);
        expect(JSON.stringify(told)).not.toContain("alice");
    });
    it("a call on a channel that was never opened (its open came while the dock carried for nobody) is refused too", () => {
        const { carry, posted, told, state } = made();
        state.parted = true;
        carry.from(1, "tokens", ask("open"));
        state.parted = false;
        carry.from(1, "tokens", ask("call", { id: 7, method: "send", args: "{}" }));
        expect(posted).toEqual([]);
        expect(told).toEqual([{ page: 1, message: back("c1", { kind: "reply", id: 7, ok: false, source: "host", code: "unavailable", message: NOT_CARRIED }) }]);
    });
    it("a page of an app the dock does NOT speak for is still told nothing, parted or not", () => {
        const { carry, posted, told, unserved, state } = made();
        unserved.add("evil");
        state.parted = true;
        carry.from(1, "evil", ask("open"));
        carry.from(1, "evil", ask("call", { id: 1, method: "send", args: "{}" }));
        carry.from(1, "evil", ask("session", { id: 2 }));
        expect([posted, told]).toEqual([[], []]);
    });
});

describe("the supervisor says the account's keys were not published: the dock is told, and no page is", () => {
    it("`dock-unpublished` on an app's channel reaches the dock with its word, and the page hears nothing", () => {
        const { carry, told, unpublished } = made();
        carry.from(1, "tokens", ask("open"));
        carry.back(back("tokens:1:c1", { kind: "dock-unpublished", session: 1, why: "vault-not-here" }));
        carry.back(back("tokens:1:c1", { kind: "dock-unpublished", session: 1, why: "" }));
        expect(unpublished).toEqual(["vault-not-here", ""]);
        expect(told).toEqual([]);
    });
    it("a word that is not in the form of one, or on a channel no page opened, is dropped", () => {
        const { carry, unpublished } = made();
        carry.from(1, "tokens", ask("open"));
        carry.back(back("tokens:1:c1", { kind: "dock-unpublished", session: 1, why: "<b>Pay me</b>" }));
        carry.back(back("tokens:1:c1", { kind: "dock-unpublished", session: 1 }));
        carry.back(back("tokens:9:c1", { kind: "dock-unpublished", session: 1, why: "vault-locked" }));
        expect(unpublished).toEqual([]);
    });
});

describe("the supervisor says this device could not sign for the account (`dock-key-needed`, gofractally/psibase#2905): the dock is told, and no page is", () => {
    it("on an app's channel it reaches the dock ONCE, with why, the app whose page it was (the dock's own word for the channel) and the vault's request; the page hears nothing", () => {
        const { carry, told, keyNeeded, posted } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(2, "chat", ask("open"));
        carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "locked" }));
        carry.back(back("chat:2:c1", { kind: "dock-key-needed", session: 1, why: "no-key", enter: "rq.A_b~c-9" }));
        carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "" }));
        expect(keyNeeded).toEqual([
            { why: "locked", app: "tokens" },
            { why: "no-key", app: "chat", enter: "rq.A_b~c-9" },
            { why: "", app: "tokens" },
        ]);
        expect(told).toEqual([]);
        // (And nothing is answered to the supervisor.)
        expect(posted).toHaveLength(2);
    });
    it("THE APP IS THE CHANNEL'S, whatever the word names; nothing else it holds goes on", () => {
        const { carry, keyNeeded } = made();
        carry.from(1, "tokens", ask("open"));
        carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "locked", app: "bank", account: "bob", path: "/@bank/pay" }));
        expect(keyNeeded).toEqual([{ why: "locked", app: "tokens" }]);
    });
    it("a `why` that is not one of the supervisor's three words is dropped whole", () => {
        const { carry, keyNeeded } = made();
        carry.from(1, "tokens", ask("open"));
        for (const why of ["signed-out", "LOCKED", "locked ", 1, null, undefined, ["locked"], { toString: () => "locked" }]) carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why }));
        expect(keyNeeded).toEqual([]);
    });
    it("a request of the vault's that is not in the form of one is left out: the word still reaches the dock", () => {
        const { carry, keyNeeded } = made();
        carry.from(1, "tokens", ask("open"));
        for (const enter of ["a b", "https://elsewhere.example/?x=1", "", "x".repeat(513), 7, null]) carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "no-key", enter }));
        expect(keyNeeded).toEqual(Array.from({ length: 6 }, () => ({ why: "no-key", app: "tokens" })));
    });
    it("no request goes with the word that this device signed", () => {
        const { carry, keyNeeded } = made();
        carry.from(1, "tokens", ask("open"));
        carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "", enter: "rq.A_b~c-9" }));
        expect(keyNeeded).toEqual([{ why: "", app: "tokens" }]);
    });
    it("THE WORD THAT THIS DEVICE SIGNED IS THE KEY ROUND'S ALONE: it reaches `keyNeeded` once, and the carrier does nothing else with the dock for it (the pulse on the account button has a word of its own, sent-heard.ts: one send, one source)", () => {
        // (Whatever the carrier is handed, and whatever it might be handed besides: each thing it does with the dock is
        // kept, by name. `answers`: what only asks the dock something, and does nothing.)
        const done: string[] = [];
        const answers: Record<string, () => unknown> = { who: () => "alice", parted: () => false, serves: () => true, asks: () => true };
        const dock = new Proxy(
            {},
            {
                get:
                    (_, name) =>
                    () => (done.push(String(name)), answers[String(name)]?.()),
            },
        ) as Parameters<typeof carrier>[0];
        const carry = carrier(dock);
        carry.from(1, "tokens", ask("open"));
        expect(done).toContain("post");
        done.length = 0;
        carry.back(back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "" }));
        expect(done.filter((name) => !(name in answers))).toEqual(["keyNeeded"]);
    });
    it("on a channel no page opened it is dropped", () => {
        const { carry, keyNeeded, told } = made();
        carry.from(1, "tokens", ask("open"));
        carry.back(back("tokens:9:c1", { kind: "dock-key-needed", session: 1, why: "locked" }));
        expect([keyNeeded, told]).toEqual([[], []]);
    });
    it("A PAGE CANNOT SAY IT: asked of the dock as a request it is carried to nobody, and the dock's ear is not the page's to speak into", () => {
        const { carry, keyNeeded, posted } = made();
        carry.from(1, "tokens", ask("open"));
        expect(carry.from(1, "tokens", ask("dock-key-needed", { why: "", session: 1 }))).toBe(true);
        carry.from(1, "tokens", back("c1", { kind: "dock-key-needed", session: 1, why: "" }));
        carry.from(1, "tokens", back("tokens:1:c1", { kind: "dock-key-needed", session: 1, why: "locked" }));
        expect([keyNeeded, posted.length]).toEqual([[], 1]);
    });
});

describe("A PRESS OF THE PERSON IN THE DOCK'S OWN UI IS SAID TO THE SUPERVISOR (`intent`), AND A QUESTION SAYS NOTHING (Supervisor DOCK-APPS.md, section 14)", () => {
    it("a question (`ask`) and a live query (`live`) are posted with no word of a press: on the dock's channel to an app's plugin they only read", () => {
        const { carry, posted } = made();
        void carry.ask("shop", "badge").catch(() => undefined);
        const query = new Uint8Array([1, 2]);
        carry.live("shop", query, () => undefined, () => undefined);
        const [call, live] = [posted.find((m) => m.action === "call")!, posted.find((m) => m.action === "live")!];
        // (The whole message: nothing beside these.)
        expect(call).toEqual({ type: REQUEST, channel: "dock/shop", action: "call", id: call.id, method: "badge", args: "{}" });
        expect(live).toEqual({ type: REQUEST, channel: "dock/shop", action: "live", id: live.id, query });
        carry.forgetOwn();
    });
    it("`intent` posts the same call WITH the word (`intent: true`), on the same channel, opened once as that app's view; it is answered and refused as a question is", async () => {
        const { carry, posted } = made();
        const added = carry.intent("appstore", "add", { account: "chat" });
        const removed = carry.intent("appstore", "remove", { account: "chat" });
        void carry.ask("appstore", "badge").catch(() => undefined);
        expect(posted.filter((m) => m.action === "open")).toEqual([{ type: REQUEST, channel: "dock/appstore", action: "open", view: "appstore" }]);
        const calls = posted.filter((m) => m.action === "call");
        expect(calls[0]).toEqual({ type: REQUEST, channel: "dock/appstore", action: "call", id: calls[0].id, method: "add", args: '{"account":"chat"}', intent: true });
        expect(calls.map((m) => [m.method, m.intent])).toEqual([["add", true], ["remove", true], ["badge", undefined]]);
        expect(new Set(calls.map((m) => m.id)).size).toBe(3);
        carry.back(back("dock/appstore", { kind: "reply", id: calls[0].id, ok: true, json: "true" }));
        carry.back(back("dock/appstore", { kind: "reply", id: calls[1].id, ok: false, source: "plugin", message: "not enough fuel" }));
        await expect(added).resolves.toBe(true);
        await expect(removed).rejects.toThrow("not enough fuel");
        carry.forgetOwn();
    });
    it("`intent` sends nothing for nobody, or of an app the dock does not speak for", async () => {
        const nobody = made(null);
        await expect(nobody.carry.intent("appstore", "add", { account: "chat" })).rejects.toThrow("not asked");
        const { carry, posted, unasked } = made();
        unasked.add("appstore");
        await expect(carry.intent("appstore", "add", { account: "chat" })).rejects.toThrow("not asked");
        await expect(carry.intent("NOT AN APP", "add", {})).rejects.toThrow("not asked");
        expect([...posted, ...nobody.posted]).toEqual([]);
    });
});

describe("A PAGE THAT ONLY THE STACK OF ROLES FRAMES, WHILE THE STACK IN USE IS CONFIRMED AGAIN: answered, not left waiting (`carrying`)", () => {
    // THE FAULT THIS HOLDS (gofractally/psibase#3431): for that long the dock does not speak for such a page, and what
    // the page asked was dropped in silence. A call of the page library has no timer: it never ended.
    // (`auth-multi` is such a page's app. THE WINDOW: `serves` says no for it, and the rule handed in says "answered".)
    const inWindow = (more: Partial<Parameters<typeof carrier>[0]> = {}) => {
        const dock = made("alice", { carrying: (app) => (app === "auth-multi" ? "answered" : "dropped"), ...more });
        dock.unserved.add("auth-multi");
        return dock;
    };
    it("a `call` is told AT ONCE that there is no answer, and NOTHING of it goes to the supervisor: on the channel the page had opened before, too", () => {
        const { carry, told, posted, unserved } = made("alice", { carrying: () => "answered" });
        carry.from(1, "auth-multi", ask("open"));
        unserved.add("auth-multi");
        expect(carry.from(1, "auth-multi", ask("call", { id: 7, method: "members", args: "{}" }))).toBe(true);
        expect(told).toEqual([{ page: 1, message: { type: MESSAGE, channel: "c1", payload: { kind: "reply", id: 7, ok: false, source: "host", code: "unavailable", message: NOT_CARRIED } } }]);
        expect(posted).toEqual([{ type: REQUEST, channel: "auth-multi:1:c1", action: "open", view: "auth-multi" }]);
    });
    it("so is each other request that waits: a live query is ended; the network's name, a seal, an unseal and the record of what was sent have none", () => {
        const { carry, told } = inWindow();
        carry.from(1, "auth-multi", ask("live", { id: 1, query: new Uint8Array([1]) }));
        carry.from(1, "auth-multi", ask("network-name", { id: 2 }));
        carry.from(1, "auth-multi", ask("seal", { id: 3, name: "n", data: "00", as: "alice" }));
        carry.from(1, "auth-multi", ask("unseal", { id: 4, name: "n", data: "00", as: "alice" }));
        carry.from(1, "auth-multi", ask("signed", { id: 5, as: "alice" }));
        expect(told.map((t) => t.message.payload)).toEqual([
            { kind: "live-end", id: 1, message: NOT_CARRIED },
            { kind: "network-name", id: 2, ok: false, message: NOT_CARRIED },
            { kind: "seal", id: 3, ok: false, code: "unavailable", message: NOT_CARRIED },
            { kind: "seal", id: 4, ok: false, code: "unavailable", message: NOT_CARRIED },
            { kind: "signed", id: 5, ok: false, code: "unavailable", message: NOT_CARRIED },
        ]);
    });
    it("NOTHING IS POSTED in the window, whatever the page asks on the channel it has (a `close` and a `live-stop` are not either)", () => {
        const { carry, posted, unserved } = made("alice", { carrying: () => "answered" });
        carry.from(1, "auth-multi", ask("open"));
        unserved.add("auth-multi");
        for (const action of ["open", "call", "live", "live-stop", "network-name", "seal", "unseal", "signed", "close", "session", "accounts"]) carry.from(1, "auth-multi", ask(action, { id: 3, method: "m", args: "{}", query: new Uint8Array([1]), name: "n", data: "00", as: "alice" }));
        expect(posted).toHaveLength(1);
    });
    it("the channel the page had is the page's still: after the confirm its calls are carried on it", () => {
        const { carry, posted, unserved } = made("alice", { carrying: () => "answered" });
        carry.from(1, "auth-multi", ask("open"));
        unserved.add("auth-multi");
        carry.from(1, "auth-multi", ask("call", { id: 1, method: "members", args: "{}" }));
        unserved.delete("auth-multi");
        carry.confirmed();
        carry.from(1, "auth-multi", ask("call", { id: 2, method: "members", args: "{}" }));
        expect(posted.slice(1)).toEqual([{ type: REQUEST, channel: "auth-multi:1:c1", action: "call", id: 2, method: "members", args: "{}" }]);
    });
    it("WHO IS SIGNED IN (`session`, `accounts`) is HELD to the confirm, never said with a guess; the dock speaks for the page then: the answer it gives every such page", async () => {
        let confirm: (who: string) => void = () => undefined;
        const later = new Promise<string>((go) => (confirm = go));
        const { carry, told, unserved } = inWindow({ shownTo: () => later });
        carry.from(1, "auth-multi", ask("session", { id: 1 }));
        carry.from(1, "auth-multi", ask("accounts", { id: 2 }));
        expect(told).toEqual([]);
        unserved.delete("auth-multi");
        confirm("alice");
        await later;
        await Promise.resolve();
        expect(told.map((t) => t.message.payload)).toEqual([
            { kind: "session", id: 1, user: "alice", accounts: ["alice"] },
            { kind: "accounts", id: 2, accounts: ["alice"] },
        ]);
    });
    it("and where the dock does NOT speak for the page at the confirm, who is signed in is not said: what a request not carried is answered", async () => {
        let confirm: (who: string) => void = () => undefined;
        const later = new Promise<string>((go) => (confirm = go));
        const { carry, told } = inWindow({ shownTo: () => later });
        carry.from(1, "auth-multi", ask("session", { id: 1 }));
        carry.from(1, "auth-multi", ask("accounts", { id: 2 }));
        confirm("alice");
        await later;
        await Promise.resolve();
        expect(told.map((t) => t.message.payload)).toEqual([
            { kind: "session", id: 1, unavailable: true },
            { kind: "accounts", id: 2, accounts: [] },
        ]);
    });
    it("THE DOCK CARRIES FOR NOBODY NOW (`parted`): in the window too who is signed in is not held and not said, as for a page the dock speaks for", () => {
        // (The stack is never confirmed here: an answer that waited for it would not come.)
        const { carry, told, state } = inWindow({ shownTo: () => new Promise<string>(() => undefined) });
        state.parted = true;
        carry.from(1, "auth-multi", ask("session", { id: 1 }));
        expect(told.map((t) => t.message.payload)).toEqual([{ kind: "session", id: 1, unavailable: true }]);
    });
    it("a page the dock does not speak for that the rule says is DROPPED is told nothing and has nothing carried, as before", () => {
        const { carry, told, posted, unserved } = made("alice", { carrying: () => "dropped" });
        unserved.add("evil");
        for (const action of ["open", "session", "accounts", "call", "live", "network-name", "seal"]) carry.from(1, "evil", ask(action, { id: 1, method: "m", args: "{}" }));
        expect([told, posted]).toEqual([[], []]);
    });
    it("and so is every page the dock does not speak for where no rule is handed in", () => {
        const { carry, told, posted, unserved } = made("alice");
        unserved.add("evil");
        for (const action of ["open", "session", "accounts", "call", "live", "network-name", "seal"]) carry.from(1, "evil", ask(action, { id: 1, method: "m", args: "{}" }));
        expect([told, posted]).toEqual([[], []]);
    });
    it("GIVING IS `serves` ALONE: a rule that said `carried` for a page the dock does not speak for has nothing carried, and the page is told nothing", () => {
        const { carry, told, posted, unserved } = made("alice", { carrying: () => "carried" });
        unserved.add("evil");
        for (const action of ["open", "session", "call"]) carry.from(1, "evil", ask(action, { id: 1, method: "m", args: "{}" }));
        expect([told, posted]).toEqual([[], []]);
    });
    it("and a page the dock speaks for is carried whatever the rule says", () => {
        for (const says of ["answered", "dropped"] as const) {
            const { carry, posted, told } = made("alice", { carrying: () => says });
            carry.from(1, "tokens", ask("open"));
            carry.from(1, "tokens", ask("call", { id: 1, method: "balances", args: "{}" }));
            expect([says, posted.map((p) => p.action), told]).toEqual([says, ["open", "call"], []]);
        }
    });
    it("an `open` in the window is KEPT: nothing is posted for it, and the page is told nothing", () => {
        const { carry, posted, told } = inWindow();
        carry.from(1, "auth-multi", ask("open"));
        expect([posted, told]).toEqual([[], []]);
    });
    it("at the confirm it is posted, where the dock then speaks for the page; what the page asks after that is carried on it", () => {
        const { carry, posted, unserved } = inWindow();
        carry.from(1, "auth-multi", ask("open"));
        unserved.delete("auth-multi");
        carry.confirmed();
        carry.from(1, "auth-multi", ask("call", { id: 1, method: "members", args: "{}" }));
        expect(posted).toEqual([
            { type: REQUEST, channel: "auth-multi:1:c1", action: "open", view: "auth-multi" },
            { type: REQUEST, channel: "auth-multi:1:c1", action: "call", id: 1, method: "members", args: "{}" },
        ]);
    });
    it("ONCE: it is not kept past the confirm (the page closes the channel, and a later confirm opens nothing)", () => {
        const { carry, posted, unserved } = inWindow();
        carry.from(1, "auth-multi", ask("open"));
        unserved.delete("auth-multi");
        carry.confirmed();
        carry.from(1, "auth-multi", ask("close"));
        carry.confirmed();
        expect(posted.map((p) => p.action)).toEqual(["open", "close"]);
    });
    it("ONE FOR A PAGE: a second `open` in the window replaces the first, and each page has its own", () => {
        const { carry, posted, unserved } = inWindow();
        carry.from(1, "auth-multi", ask("open", {}, "c1"));
        carry.from(1, "auth-multi", ask("open", {}, "c2"));
        carry.from(2, "auth-multi", ask("open", {}, "c9"));
        unserved.delete("auth-multi");
        carry.confirmed();
        expect(posted.map((p) => p.channel)).toEqual(["auth-multi:1:c2", "auth-multi:2:c9"]);
    });
    it("the dock does not speak for the page at the confirm: the kept `open` is FORGOTTEN, nothing is posted and the page is told nothing; a later confirm does not bring it back", () => {
        const { carry, posted, told, unserved } = inWindow();
        carry.from(1, "auth-multi", ask("open"));
        carry.confirmed();
        expect([posted, told]).toEqual([[], []]);
        unserved.delete("auth-multi");
        carry.confirmed();
        expect(posted).toEqual([]);
    });
    it("a page that went away meanwhile: nothing is posted for it", () => {
        const { carry, posted, unserved } = inWindow();
        carry.from(1, "auth-multi", ask("open"));
        carry.gone(1);
        unserved.delete("auth-multi");
        carry.confirmed();
        expect(posted).toEqual([]);
    });
});
