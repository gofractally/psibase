import { describe, expect, it, vi } from "vitest";

import { MAX_SDP, type PeerPort, fingerprintOf, fitted, startCarriers } from "@/carriers";
import type { MailPlugin } from "@/plugin";

const FP = Array.from({ length: 32 }, (_, i) => i.toString(16).padStart(2, "0")).join(":");

const played = () => {
    const calls: [string, unknown][] = [];
    const heard = new Map<string, (args: unknown) => void>();
    const plugin = {
        call: (method: string, args: unknown) => (calls.push([method, args]), Promise.resolve(null)),
        on: (event: string, handler: (args: unknown) => void) => (heard.set(event, handler), () => heard.delete(event)),
    } as unknown as MailPlugin;
    return { plugin, calls, heard };
};
const port = (more: Partial<PeerPort> = {}) => {
    let arrive: (message: { from: string; instance: string; data: Uint8Array }) => void = () => undefined;
    const peer: PeerPort = { present: () => Promise.resolve(), onMessage: (handler) => ((arrive = handler), () => undefined), send: () => Promise.resolve(), iceServers: () => Promise.resolve({ stun: [], turn: [] }), ...more };
    return { peer, arrive: (m: { from: string; instance: string; data: Uint8Array }) => arrive(m) };
};
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the page's side of direct delivery", () => {
    it("reads the SHA-256 fingerprint of a description, and none where two differ", () => {
        expect(fingerprintOf(`v=0\r\na=fingerprint:sha-256 ${FP.toUpperCase()}\r\n`)).toBe(FP.replace(/:/g, ""));
        expect(fingerprintOf(`a=fingerprint:sha-256 ${FP}\r\na=fingerprint:sha-256 ff${FP.slice(2)}\r\n`)).toBeNull();
        expect(fingerprintOf("a=fingerprint:sha-1 00:11\r\n")).toBeNull();
        expect(fingerprintOf(undefined)).toBeNull();
    });

    it("leaves candidates out of a description that is too large, and keeps one of every kind", () => {
        const host = Array.from({ length: 200 }, (_, i) => `a=candidate:${i} 1 udp 2122260223 192.168.${i % 250}.${i % 250} 5${String(i).padStart(4, "0")} typ host generation 0`);
        const sdp = ["v=0", `a=fingerprint:sha-256 ${FP}`, ...host, "a=candidate:900 1 udp 1 203.0.113.7 50000 typ relay raddr 0.0.0.0 rport 0", "a=end-of-candidates", ""].join("\r\n");
        const cut = fitted(sdp);
        expect(new TextEncoder().encode(cut).length).toBeLessThanOrEqual(MAX_SDP);
        expect(cut).toContain("typ relay");
        expect(cut).toContain("a=candidate:0 ");
        expect(fingerprintOf(cut)).toBe(FP.replace(/:/g, ""));
        expect(fitted("v=0\r\n")).toBe("v=0\r\n");
    });

    it("in the dock: says the introducer is up, hands over what arrives with who sent it, and sends what the plugin says", async () => {
        const { plugin, calls, heard } = played();
        const sent: unknown[] = [];
        const { peer, arrive } = port({ send: (account, bytes, instance) => (sent.push([account, [...bytes], instance]), Promise.resolve()) });
        const stop = startCarriers(plugin, { peer, every: () => () => undefined, onLeave: () => () => undefined });
        await settle();
        expect(calls).toContainEqual(["intro_state", { up: true }]);
        arrive({ from: "alice", instance: "i7", data: new Uint8Array([1, 255]) });
        expect(calls).toContainEqual(["peer_in", { from: "alice", instance: "i7", bytes: "01ff" }]);
        heard.get("peer_send")!({ to: "bob", instance: "", bytes: "0a0b" });
        expect(sent).toEqual([["bob", [10, 11], undefined]]);
        stop();
        expect(heard.size).toBe(0);
    });

    it("an account the dock cannot reach is said to be away, so that the message goes by the mailbox", async () => {
        const { plugin, calls, heard } = played();
        const { peer } = port({ send: () => Promise.reject(Object.assign(new Error("away"), { code: "unreachable" })) });
        startCarriers(plugin, { peer, every: () => () => undefined, onLeave: () => () => undefined });
        await settle();
        heard.get("peer_send")!({ to: "bob", instance: "", bytes: "00" });
        await settle();
        expect(calls).toContainEqual(["presence", { accounts: [{ account: "bob", online: false }] }]);
    });

    it("outside the dock: the plugin is told there is no introducer, and a connection it asks for fails at once", async () => {
        const { plugin, calls, heard } = played();
        const { peer } = port({ present: () => Promise.reject(Object.assign(new Error("no dock"), { code: "not-in-dock" })) });
        const make = vi.fn(() => {
            throw new Error("none");
        });
        startCarriers(plugin, { peer, make, every: () => () => undefined, onLeave: () => () => undefined });
        await settle();
        expect(calls).toContainEqual(["intro_state", { up: false }]);
        heard.get("rtc_offer")!({ cid: "c1", account: "bob", device: "00" });
        await settle();
        expect(calls).toContainEqual(["rtc_failed", { cid: "c1" }]);
    });
});
