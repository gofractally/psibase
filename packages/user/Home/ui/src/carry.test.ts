// The dock's carrier (carry.ts): what it carries between an app's page and the one supervisor, whose word names
// the app, and what the supervisor tells the dock itself.
import { describe, expect, it } from "vitest";

import { type Asked, MESSAGE, REQUEST, carrier } from "./carry";

const made = (who: string | null = "alice") => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: Record<string, unknown> }[] = [];
    const presented: Asked[] = [];
    const dismissed: string[] = [];
    const unserved = new Set<string>();
    const changes: number[] = [];
    const carry = carrier({
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message: message as Record<string, unknown> }),
        who: () => who,
        present: (asked) => void presented.push(asked),
        dismiss: (app, request) => void dismissed.push(`${app} ${request}`),
        serves: (app) => !unserved.has(app),
        changed: () => void changes.push(1),
    });
    return { carry, posted, told, presented, dismissed, unserved, changes };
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

describe("the network's terminal page in the dock", () => {
    it("its frame, and no other, names the app a channel speaks for, and the channel says it is the terminal page's", () => {
        const { carry, posted } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(4, "cli", ask("open", {}, "own"));
        expect(posted).toEqual([
            { type: REQUEST, channel: "cli:4:c1", action: "open", view: "tokens", terminal: true },
            { type: REQUEST, channel: "cli:4:own", action: "open", view: "cli", terminal: true },
        ]);
        // What is not an app's name is not passed on.
        for (const view of ["Tokens", "tokens/view", "", 7, null]) carry.from(4, "cli", ask("open", { view }, `x${String(view)}`));
        expect(posted).toHaveLength(2);
        // Any other app's frame that names a view is carried as itself, with no mark.
        carry.from(5, "exchange", ask("open", { view: "tokens", terminal: true }));
        expect(posted[2]).toEqual({ type: REQUEST, channel: "exchange:5:c1", action: "open", view: "exchange" });
    });
    it("its three own requests are carried for it, and for no other app's page", () => {
        const { carry, posted } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(4, "cli", ask("view-module", { id: 7 }));
        carry.from(4, "cli", ask("views", { id: 8, apps: ["tokens", "symbol", 3] }));
        carry.from(4, "cli", ask("host-answer", { id: 9, ok: true, json: "[]" }));
        expect(posted.slice(1)).toEqual([
            { type: REQUEST, channel: "cli:4:c1", action: "view-module", id: 7 },
            { type: REQUEST, channel: "cli:4:c1", action: "views", id: 8, apps: ["tokens", "symbol"] },
            { type: REQUEST, channel: "cli:4:c1", action: "host-answer", id: 9, ok: true, json: "[]" },
        ]);
        carry.from(5, "exchange", ask("open"));
        const before = posted.length;
        for (const action of ["view-module", "views", "host-answer"]) carry.from(5, "exchange", ask(action, { id: 1, apps: [], ok: true, json: "" }));
        expect(posted).toHaveLength(before);
    });
    it("is handed back a screen's file, which apps have one, the host's question and a view to bring forward; an app's page is handed none of them", () => {
        const { carry, told } = made();
        carry.from(4, "cli", ask("open", { view: "tokens" }));
        carry.from(5, "exchange", ask("open"));
        for (const kind of ["view-module", "views", "host-ask", "present"]) {
            carry.back(back("cli:4:c1", { kind, id: 1 }));
            carry.back(back("exchange:5:c1", { kind, id: 1 }));
        }
        expect(told.map((t) => `${t.page} ${(t.message.payload as { kind: string }).kind}`)).toEqual(["4 view-module", "4 views", "4 host-ask", "4 present"]);
    });
    it("no approval page is put up for it: the supervisor sends none on its channels, and one that came is dropped", () => {
        const { carry, presented, dismissed } = made();
        carry.from(4, "cli", ask("open", { view: "nft" }));
        carry.back(back("cli:4:c1", { kind: "dock-present", app: "tokens", request: "abc" }));
        carry.back(back("cli:4:c1", { kind: "dock-dismiss", app: "tokens", request: "abc" }));
        expect(presented).toEqual([]);
        expect(dismissed).toEqual([]);
    });
});

describe("CONTAINMENT: the dock speaks only for an app it shows and the supervisor says is entered", () => {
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
    it("whether an app is entered is THE SUPERVISOR'S answer, asked on the dock's own channel: yes only when it says so", async () => {
        const d = made();
        const yes = d.carry.entered("tokens");
        const no = d.carry.entered("symbol");
        const asked = d.posted.filter((m) => m.action === "entered");
        expect(asked.map((m) => [m.channel, m.app])).toEqual([["dock", "tokens"], ["dock", "symbol"]]);
        expect(d.posted[0]).toMatchObject({ channel: "dock", action: "open" });
        d.carry.back(back("dock", { kind: "entered", id: asked[0].id, app: "tokens", entered: true }));
        d.carry.back(back("dock", { kind: "entered", id: asked[1].id, app: "symbol", entered: false }));
        expect(await yes).toBe(true);
        expect(await no).toBe(false);
        // A name that is not an app's is not asked about.
        expect(await d.carry.entered("Not An App")).toBe(false);
    });
    it("an answer that is not `true`, or for a question nobody asked, is no", async () => {
        const d = made();
        const asked = d.carry.entered("tokens");
        const id = d.posted.find((m) => m.action === "entered")!.id;
        d.carry.back(back("dock", { kind: "entered", id: 999, app: "tokens", entered: true }));
        d.carry.back(back("dock", { kind: "entered", id, app: "tokens", entered: "yes" }));
        expect(await asked).toBe(false);
    });
});

describe("A CHANGE OF ACCOUNT under the frames", () => {
    it("the supervisor says somebody else than the dock shows: the page is not told, and the dock is told to start again", () => {
        const d = made();
        d.carry.from(1, "tokens", ask("open"));
        const channel = d.posted.find((m) => m.action === "open")!.channel as string;
        d.carry.back(back(channel, { kind: "state", state: { status: "live", reason: "", user: "bob", service: "tokens", session: 2 } }));
        expect(d.told).toEqual([]);
        expect(d.changes).toEqual([1]);
        // The same account, or nobody yet (starting): passed on as ever.
        d.carry.back(back(channel, { kind: "state", state: { status: "live", reason: "", user: "alice", service: "tokens", session: 2 } }));
        d.carry.back(back(channel, { kind: "state", state: { status: "starting", reason: "", user: "", service: "tokens", session: 0 } }));
        expect(d.told.length).toBe(2);
        expect(d.changes).toEqual([1]);
    });
});
