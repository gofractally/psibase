// The page between the plugin and `dock.peer` (./peer.ts): it carries bytes both ways and says when a knock went.
import { describe, expect, it } from "vitest";

import { startPeer } from "@/peer";
import type { ChatPlugin } from "@/plugin";
import { unanswered } from "@/test/unanswered";

const settle = async () => {
    for (let i = 0; i < 10; ++i) await Promise.resolve();
};

/** What the plugin refused and nobody heard, since the test began. */
const left = unanswered();

/** `locked`: the plugin answers as while the seed that is open is another account's (it takes what arrives, and fails everything else with `locked`). */
const made = (more: { inDock?: boolean; sendFails?: string; locked?: boolean } = {}) => {
    const calls: { method: string; args: unknown }[] = [];
    const handlers = new Map<string, ((args: never) => void)[]>();
    let knocks = [{ to: "dave", instance: "", bytes: "0a0b" }];
    const plugin = {
        call: async (method: string, args: unknown) => {
            calls.push({ method, args });
            if (more.locked && method !== "peer_in") throw new Error("locked");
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

    it("takes it quietly when the plugin answers `locked` to what is asked here without a press: no knock goes out, and no refusal is left unheard", async () => {
        const t = made({ locked: true, sendFails: "unreachable" });
        await settle();
        // (The knocks to send are asked for at the start, and whenever the plugin says they or its status changed.)
        t.emit("knock_wanted", {});
        t.emit("status", {});
        // (The dock could not reach an account: the plugin is told that it is not here, and refuses that too.)
        t.emit("peer_send", { to: "alice", instance: "", bytes: "0d" });
        await settle();
        expect(await left()).toEqual([]);
        expect(t.calls.map((c) => c.method)).toEqual(["knocks_out", "knocks_out", "knocks_out", "presence"]);
        expect(t.called).toEqual([]);
        // (What arrives is still handed to the plugin: a knock at this account is noted.)
        t.arrive("dave", "00000000000000a1", [7]);
        expect(t.calls.at(-1)).toEqual({ method: "peer_in", args: { from: "dave", instance: "00000000000000a1", bytes: "07" } });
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
