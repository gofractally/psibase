// The dock's carrier (carry.ts): what it carries between an app's page and the one supervisor, whose word names
// the app, and what the supervisor tells the dock itself.
import { describe, expect, it } from "vitest";

import { type Asked, MESSAGE, REQUEST, carrier } from "./carry";

const made = (who: string | null = "alice") => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: Record<string, unknown> }[] = [];
    const presented: Asked[] = [];
    const dismissed: string[] = [];
    const carry = carrier({
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message: message as Record<string, unknown> }),
        who: () => who,
        present: (asked) => void presented.push(asked),
        dismiss: (app, request) => void dismissed.push(`${app} ${request}`),
    });
    return { carry, posted, told, presented, dismissed };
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
