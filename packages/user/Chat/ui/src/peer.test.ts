// The page between the plugin and `dock.peer` (./peer.ts): it carries bytes both ways and says when a knock went.
import { describe, expect, it, vi } from "vitest";

import { EARLY_AGAIN_MS, startPeer } from "@/peer";
import type { ChatPlugin } from "@/plugin";

const settle = async () => {
    for (let i = 0; i < 10; ++i) await Promise.resolve();
};

const made = (more: { inDock?: boolean; sendFails?: string; closed?: { is: boolean } } = {}) => {
    const calls: { method: string; args: unknown }[] = [];
    const handlers = new Map<string, ((args: never) => void)[]>();
    let knocks = [{ to: "dave", instance: "", bytes: "0a0b" }];
    const plugin = {
        call: async (method: string, args: unknown) => {
            calls.push({ method, args });
            if (method === "peer_in" && more.closed?.is) throw new Error("Chat is not open on this device (what stands in the way is `status().keys`)");
            if (method === "knocks_out") return knocks;
            if (method === "knock_sent") knocks = [];
            return null;
        },
        on: (event: string, handler: (args: never) => void) => {
            handlers.set(event, [...(handlers.get(event) ?? []), handler]);
            return () => handlers.set(event, (handlers.get(event) ?? []).filter((h) => h !== handler));
        },
    } as unknown as ChatPlugin;
    const emit = (event: string, args: object) => (handlers.get(event) ?? []).forEach((h) => h(args as never));
    const sent: { account: string; bytes: number[]; instance?: string }[] = [];
    const called: { account: string; bytes: number[]; end(): void; reply(from: string, instance: string, data: number[]): void }[] = [];
    let hear: ((m: { from: string; instance: string; data: Uint8Array }) => void) | undefined;
    const refuse = () => Promise.reject(Object.assign(new Error("not in the dock"), { code: "not-in-dock" }));
    const port = {
        present: () => (more.inDock === false ? refuse() : Promise.resolve()),
        onMessage: (handler: typeof hear) => {
            hear = handler;
            return () => void (hear = undefined);
        },
        send: async (account: string, bytes: Uint8Array, instance?: string) => {
            if (more.sendFails) throw Object.assign(new Error(more.sendFails), { code: more.sendFails });
            sent.push({ account, bytes: [...bytes], instance });
        },
        call: (account: string, bytes: Uint8Array, options?: { onReply?(reply: { from: string; instance: string; data: Uint8Array }): void }) => {
            let end: () => void = () => undefined;
            const replies = more.inDock === false ? refuse() : new Promise<unknown[]>((resolve) => (end = () => resolve([])));
            called.push({ account, bytes: [...bytes], end, reply: (from, instance, data) => options?.onReply?.({ from, instance, data: new Uint8Array(data) }) });
            return { replies, close: end };
        },
    };
    const stop = startPeer(plugin, port);
    return { calls, emit, sent, called, stop, arrive: (from: string, instance: string, data: number[]) => hear?.({ from, instance, data: new Uint8Array(data) }) };
};

describe("Chat and the peer introducer", () => {
    it("hands what arrives to the plugin with the account and the instance the dock named", async () => {
        const t = made();
        await settle();
        t.arrive("alice", "00000000000000a1", [1, 2, 255]);
        expect(t.calls.at(-1)).toEqual({ method: "peer_in", args: { from: "alice", instance: "00000000000000a1", bytes: "0102ff" } });
    });

    it("what arrives before Chat is open (a page the dock loaded behind) waits, and is handed again, once, when the plugin says Chat is open", async () => {
        const closed = { is: true };
        const t = made({ closed });
        await settle();
        t.arrive("alice", "00000000000000a1", [7]);
        t.arrive("alice", "00000000000000a1", [8]);
        await settle();
        const before = t.calls.filter((c) => c.method === "peer_in").length;
        expect(before).toBe(2);
        // The plugin speaks while Chat is still being opened: handed again, refused again, AND STILL KEPT.
        t.emit("status", {});
        await settle();
        expect(t.calls.filter((c) => c.method === "peer_in")).toHaveLength(4);
        // Chat is open when the plugin says so: handed again, in the order they came, and taken; nothing is handed after that.
        closed.is = false;
        t.emit("status", {});
        await settle();
        expect(t.calls.filter((c) => c.method === "peer_in").map((c) => (c.args as { bytes: string }).bytes)).toEqual(["07", "08", "07", "08", "07", "08"]);
        t.emit("status", {});
        await settle();
        expect(t.calls.filter((c) => c.method === "peer_in")).toHaveLength(6);
        t.stop();
    });

    it("a blob that came before Chat was open is tried again shortly, whether or not the plugin says anything", async () => {
        vi.useFakeTimers();
        try {
            const closed = { is: true };
            const t = made({ closed });
            await settle();
            t.arrive("alice", "00000000000000a1", [9]);
            await settle();
            closed.is = false;
            await vi.advanceTimersByTimeAsync(EARLY_AGAIN_MS + 10);
            await settle();
            expect(t.calls.filter((c) => c.method === "peer_in")).toHaveLength(2);
            await vi.advanceTimersByTimeAsync(5 * EARLY_AGAIN_MS);
            expect(t.calls.filter((c) => c.method === "peer_in")).toHaveLength(2);
            t.stop();
        } finally {
            vi.useRealTimers();
        }
    });

    it("sends what the plugin asks: to one instance, or to all of them", async () => {
        const t = made();
        await settle();
        t.emit("peer_send", { to: "alice", instance: "00000000000000a1", bytes: "0c" });
        t.emit("peer_send", { to: "alice", instance: "", bytes: "0d" });
        expect(t.sent).toEqual([
            { account: "alice", bytes: [12], instance: "00000000000000a1" },
            { account: "alice", bytes: [13], instance: undefined },
        ]);
    });

    it("tells the plugin that an account is not here when the dock cannot reach it, and nothing for any other refusal", async () => {
        for (const [code, told] of [["unreachable", true], ["no-instance", true], ["rate", false], ["too-large", false]] as const) {
            const t = made({ sendFails: code });
            await settle();
            t.emit("peer_send", { to: "alice", instance: "", bytes: "0d" });
            await settle();
            expect(t.calls.filter((c) => c.method === "presence")).toEqual(told ? [{ method: "presence", args: { accounts: [{ account: "alice", online: false }] } }] : []);
        }
    });

    it("knocks once at an account a message waits for: as a call, whose replies go to the plugin, and says so when the dock took it", async () => {
        const t = made();
        await settle();
        expect(t.called.map((c) => [c.account, c.bytes])).toEqual([["dave", [10, 11]]]);
        // Asked again while it is on its way: not sent twice.
        t.emit("knock_wanted", {});
        t.emit("status", {});
        await settle();
        expect(t.called).toHaveLength(1);
        // A welcome from one of dave's instances: the plugin's.
        t.called[0].reply("dave", "00000000000000d1", [7]);
        expect(t.calls.at(-1)).toEqual({ method: "peer_in", args: { from: "dave", instance: "00000000000000d1", bytes: "07" } });
        expect(t.calls.some((c) => c.method === "knock_sent")).toBe(false);
        t.called[0].end();
        await settle();
        expect(t.calls.filter((c) => c.method === "knock_sent")).toEqual([{ method: "knock_sent", args: { to: "dave" } }]);
        // The plugin has none to send now.
        t.emit("knock_wanted", {});
        await settle();
        expect(t.called).toHaveLength(1);
    });

    it("outside the dock nothing is sent and the knock stays wanted", async () => {
        const t = made({ inDock: false });
        await settle();
        expect(t.called).toEqual([]);
        expect(t.calls.some((c) => c.method === "knock_sent")).toBe(false);
    });

    it("stops", async () => {
        const t = made();
        await settle();
        t.stop();
        t.arrive("alice", "00000000000000a1", [1]);
        t.emit("peer_send", { to: "alice", instance: "", bytes: "0d" });
        expect(t.calls.some((c) => c.method === "peer_in")).toBe(false);
        expect(t.sent).toEqual([]);
    });
});
