import { describe, expect, it, vi } from "vitest";
import { livePeers } from "./peer-live";
import { never } from "./peer-privacy";

const instance = "0123456789abcdef";
const body = Uint8Array.of(1, 4, 9);
const invite = { app: "chat", op: "ring", account: "bob", instance, call: "a_7" };
const event = { op: "live-event", app: "chat", event: { from: "bob", instance, kind: "message", data: body, call: "" } };
function make() {
    const posted: Record<string, unknown>[] = [];
    const received: Record<string, unknown>[] = [];
    const state = { user: "alice", ready: true, installed: true, visible: false, approved: false, notify: true, receive: true };
    const open = vi.fn(),
        hide = vi.fn();
    const ring = vi.fn((_app: string, _caller: string, _answer: (open: boolean) => void) => hide);
    const peers = livePeers({
        user: () => state.user,
        state: () => (!state.installed ? "denied" : state.ready ? "ready" : "waiting"),
        visible: () => state.visible,
        background: () => state.approved,
        permission: async () => ({ ...never, receive: state.receive, notify: state.notify }),
        open,
        ring,
        send(user, cmd) {
            if (user !== state.user) return false;
            posted.push(cmd);
            return true;
        },
    });
    let id = 0;
    const ask = (op: string, more: object = {}, page = 1) =>
        peers.message({ app: "chat", id: page }, { dock: 1, type: "peer-live", op, id: ++id, ...more }, (r) => received.push({ ...r }));
    const answer = (value: unknown, app = "chat", request = posted.at(-1)?.id) => peers.event({ op: "live-result", app, id: request, value });
    const start = () => {
        ask("present");
        answer(instance);
    };
    return { peers, ask, answer, start, posted, received, state, open, hide, ring };
}
describe("Home live peers", () => {
    it("lists successful subscriptions for the media switch without granting capture or leaking across users", () => {
        const { peers, ask, answer, state, start } = make();
        state.installed = false;
        ask("present");
        expect(peers.mediaApps()).toEqual([]);
        state.installed = true;
        ask("present");
        expect(peers.mediaApps()).toEqual([]);
        answer(instance);
        expect(peers.mediaApps()).toEqual(["chat"]);
        expect(state.approved).toBe(false);
        peers.gone(1);
        expect(peers.mediaApps()).toEqual(["chat"]);
        state.user = "bob";
        expect(peers.mediaApps()).toEqual([]);
        start();
        expect(peers.mediaApps()).toEqual(["chat"]);
        peers.reset();
        expect(peers.mediaApps()).toEqual([]);
    });

    it("binds all live commands to one installed frame, preserves bytes and separates foreground access", () => {
        const { peers, ask, answer, posted, received, state } = make();
        state.ready = false;
        ask("present", { app: "other", user: "carol", action: "send" });
        expect(posted).toHaveLength(0);
        state.ready = true;
        peers.refresh();
        expect(posted[0]).toEqual({ op: "live", app: "chat", id: expect.any(Number), action: "present" });
        answer(instance, "other");
        expect(received).toHaveLength(0);
        answer(instance);
        expect(received[0]).toEqual({ dock: 1, type: "peer-live-result", id: 1, value: instance });
        expect(peers.listening("chat")).toBe(true);
        expect(peers.listening("other")).toBe(false);
        ask("send", { app: "other", account: "bob", kind: "data", data: body, instance, action: "present" });
        expect(posted[1]).toEqual({
            op: "live",
            app: "chat",
            id: expect.any(Number),
            action: "send",
            account: "bob",
            kind: "data",
            instance,
            data: body,
        });
        answer(true);
        peers.event(event);
        expect(received.at(-1)).toEqual({ dock: 1, type: "peer-live-event", event: event.event });
        expect(state.approved).toBe(false);
    });
    it("does not pass old results, closed frame data or another user's events to the replacement page", () => {
        const { peers, ask, answer, start, state, posted, received } = make();
        start();
        ask("status", { account: "bob" });
        const oldId = posted.at(-1)?.id;
        peers.gone(1);
        expect(posted.at(-1)).toMatchObject({ app: "chat", action: "absent" });
        expect(peers.listening("chat")).toBe(false);
        ask("present", {}, 2);
        answer(instance);
        const n = received.length;
        answer("away", "chat", oldId);
        peers.event({ ...event, app: "other" });
        state.user = "carol";
        peers.event(event);
        expect(received).toHaveLength(n);
        expect(peers.listening("chat")).toBe(false);
    });
    it("updates a reconnected listener’s instance and only forwards bounded, typed results", () => {
        const { peers, ask, answer, start, received } = make();
        start();
        const update = { reset: true, instance: "aaaaaaaaaaaaaaaa" };
        peers.event({ ...event, event: update });
        expect(received.at(-1)?.event).toEqual(update);
        ask("present");
        expect(received.at(-1)?.value).toEqual(update.instance);
        const route = { instance, local: new Uint8Array(32), remote: new Uint8Array(32) };
        ask("connect", { account: "bob" });
        answer(route);
        expect(received.at(-1)?.value).toEqual(route);
        ask("connect", { account: "bob" });
        answer({ ...route, local: new Uint8Array(31) });
        expect(received.at(-1)?.error).toBeTruthy();
        const n = received.length;
        peers.event({ ...event, event: { ...event.event, kind: "invite", call: "" } });
        peers.event({ ...event, event: { ...event.event, from: "bad/account" } });
        peers.event({ ...event, event: { ...event.event, data: new Uint8Array(1048577) } });
        expect(received).toHaveLength(n);
    });
    it("withdraws a listener when the app is removed, including outstanding replies", () => {
        const { peers, ask, answer, start, state, posted, received } = make();
        start();
        ask("receipts", { account: "bob" });
        const id = posted.at(-1)?.id;
        state.installed = false;
        peers.refresh();
        expect(posted.at(-1)?.action).toBe("absent");
        expect(received.at(-1)?.error).toBeTruthy();
        state.installed = true;
        answer(true, "chat", id);
        expect(received.at(-1)?.error).toBeTruthy();
        expect(peers.listening("chat")).toBe(false);
    });
    it("rejects forged call control, invalid bytes, unknown operations and unregistered pages", () => {
        const { ask, start, posted, received } = make();
        start();
        for (const fields of [
            { kind: "invite" },
            { kind: "cancel", call: "/bad" },
            { kind: "receipt", data: "0" },
            { kind: "other" },
            { account: "" },
            { instance: "foo" },
            { data: new Uint8Array(1048577) },
        ])
            ask("send", { account: "bob", data: body, ...fields });
        ask("answer");
        ask("send", { account: "bob", kind: "data", data: body }, 3);
        expect(posted).toHaveLength(1);
        expect(received.slice(1).every((value) => !!value.error)).toBe(true);
        expect(received).toHaveLength(10);
    });
    it("makes decline a response to the authenticated invitation, and opens a call without answering it", async () => {
        const { peers, ring, state, posted, open } = make();
        state.approved = true;
        peers.event(invite);
        await Promise.resolve();
        expect(ring).toHaveBeenCalledWith("chat", "bob", expect.any(Function));
        ring.mock.calls[0][2](false);
        expect(posted).toEqual([{ ...invite, op: "decline" }]);
        expect(open).not.toHaveBeenCalled();
        peers.event({ ...invite, call: "next" });
        await Promise.resolve();
        ring.mock.calls[1][2](true);
        expect(open).toHaveBeenCalledWith("chat");
        expect(posted).toHaveLength(1);
    });
    it("silences visible calls, muted callers, closed unapproved apps and stale invitations", async () => {
        const { peers, ring, state } = make();
        peers.event(invite);
        await Promise.resolve();
        state.approved = true;
        state.visible = true;
        peers.event(invite);
        await Promise.resolve();
        state.visible = false;
        state.notify = false;
        peers.event(invite);
        await Promise.resolve();
        state.notify = true;
        state.receive = false;
        peers.event(invite);
        await Promise.resolve();
        state.receive = true;
        peers.event(invite);
        peers.event({ ...invite, op: "ring-end" });
        await Promise.resolve();
        expect(ring).not.toHaveBeenCalled();
    });
    it("alerts only once per current call, including after privacy refresh, and stops on mute", async () => {
        const { peers, ring, hide, state } = make();
        state.approved = true;
        peers.event(invite);
        peers.event(invite);
        await Promise.resolve();
        peers.refresh();
        await Promise.resolve();
        peers.event(invite);
        expect(ring).toHaveBeenCalledTimes(1);
        expect(hide).not.toHaveBeenCalled();
        state.notify = false;
        peers.refresh();
        await Promise.resolve();
        expect(hide).toHaveBeenCalledTimes(1);
        state.notify = true;
        peers.refresh();
        await Promise.resolve();
        expect(ring).toHaveBeenCalledTimes(1);
    });
    it("dismisses on cancellation, loss of access or logout and discards actions taken afterwards", async () => {
        const { peers, ring, state, posted, open, hide } = make();
        state.approved = true;
        for (const reason of ["cancel", "block", "logout"]) {
            state.receive = true;
            peers.event(invite);
            await Promise.resolve();
            if (reason === "cancel") peers.event({ ...invite, op: "ring-end" });
            if (reason === "block") {
                state.receive = false;
                peers.refresh();
                await Promise.resolve();
            }
            if (reason === "logout") peers.reset();
            ring.mock.calls.at(-1)![2](false);
        }
        expect(hide).toHaveBeenCalledTimes(3);
        expect(posted).toHaveLength(0);
        expect(open).not.toHaveBeenCalled();
    });
});
