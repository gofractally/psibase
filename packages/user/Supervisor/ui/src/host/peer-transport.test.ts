import { afterEach, describe, expect, it, vi } from "vitest";
import { schemaCodec } from "../../../../Home/ui/src/peer-schema-codec";
import { createPeerTransport, peerTransportSchema, type PeerPort } from "./peer-transport";

const me = "0000000000000001";
const other = "0000000000000002";

function fakePort() {
    let deliver: Parameters<PeerPort["onMessage"]>[0] | undefined;
    return {
        present: vi.fn(async () => {}),
        instance: async () => me,
        onMessage: (fn: typeof deliver) => {
            deliver = fn;
            return () => (deliver = undefined);
        },
        send: vi.fn(async (_account: string, _bytes: Uint8Array, _instance?: string) => {}),
        absent: vi.fn(),
        deliver: (from: string, data: Uint8Array) => deliver?.({ from, instance: other, data }),
    };
}

afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("Supervisor peer transport", () => {
    it("is quiet until a permitted app has a named destination", async () => {
        vi.stubGlobal("RTCPeerConnection", class {});
        const port = fakePort();
        const pool = createPeerTransport({ port, user: "alice", allowed: (app, who) => app === "mail" && who === "bob", onMessage: vi.fn() });
        await pool.ready;
        expect(port.send).not.toHaveBeenCalled();
        await expect(pool.send("mail", "carol", new Uint8Array())).rejects.toThrow();
        await expect(pool.send("chat", "bob", new Uint8Array())).rejects.toThrow();
        await expect(pool.send("mail", "bob", new Uint8Array(2 * 1024 * 1024 + 1))).rejects.toThrow();
        expect(port.send).not.toHaveBeenCalled();
        pool.close();
        pool.close();
        expect(port.absent).toHaveBeenCalledOnce();
        await expect(pool.connect("mail", "bob")).rejects.toThrow();
    });

    it("deduplicates targeted offers, retries an offline recipient once and expires", async () => {
        vi.useFakeTimers();
        vi.stubGlobal("RTCPeerConnection", class {});
        const port = fakePort();
        const pool = createPeerTransport({ port, user: "alice", allowed: () => true, onMessage: vi.fn() });
        await pool.ready;
        const expected = Promise.allSettled([pool.connect("mail", "bob", other), pool.connect("mail", "bob", other)]);
        await vi.advanceTimersByTimeAsync(10);
        expect(port.send).toHaveBeenCalledTimes(1);
        const [to, bytes, instance] = port.send.mock.calls[0];
        expect([to, instance]).toEqual(["bob", other]);
        expect(schemaCodec.published(peerTransportSchema())).toMatchObject({ app: "supervisor", version: 1 });
        expect(schemaCodec.header(bytes)).toMatchObject({ app: "supervisor", type: "transport", version: 1, sealed: false });
        await vi.advanceTimersByTimeAsync(16000);
        expect((await expected).map((x) => x.status)).toEqual(["rejected", "rejected"]);
        expect(port.send).toHaveBeenCalledTimes(2);
        pool.close();
        expect(vi.getTimerCount()).toBe(0);
    });
});
describe("Supervisor peer lifecycle", () => {
    it("does not announce or leak identities when a blocked sender tries to wake the receiver", async () => {
        vi.useFakeTimers();
        vi.stubGlobal("RTCPeerConnection", class {});
        const port = fakePort();
        const authorize = vi.fn(async () => false);
        const pool = createPeerTransport({ port, user: "zoe", allowed: () => true, authorize, onMessage: vi.fn() });
        await pool.ready;
        const probe = pool.connect("mail", "bob").catch(() => null);
        await vi.advanceTimersByTimeAsync(1);
        const signal = port.send.mock.calls[0][1];
        port.deliver("alice", signal);
        port.deliver("bob", signal.slice(0, -1));
        await vi.advanceTimersByTimeAsync(10);
        expect(authorize).toHaveBeenCalledOnce();
        expect(authorize).toHaveBeenCalledWith("mail", "alice");
        expect(port.send).toHaveBeenCalledTimes(1);
        expect(pool.peers()).toEqual([]);
        pool.close();
        expect(await probe).toBeNull();
        expect(vi.getTimerCount()).toBe(0);
    });
    it("ends a stalled intro and cancels outstanding discovery when access changes", async () => {
        vi.useFakeTimers();
        vi.stubGlobal("RTCPeerConnection", class {});
        const port = fakePort();
        port.present.mockImplementationOnce(() => new Promise<void>(() => {}));
        let allowed = true;
        const opts = { port, user: "alice", allowed: () => allowed, onMessage: vi.fn() };
        const stalled = createPeerTransport(opts);
        const failure = stalled.ready.catch(() => false);
        await vi.advanceTimersByTimeAsync(15001);
        expect(await failure).toBe(false);
        expect(port.absent).toHaveBeenCalledOnce();
        const pool = createPeerTransport(opts);
        await pool.ready;
        const sending = pool.send("mail", "bob", new Uint8Array([1])).catch(() => false);
        await vi.advanceTimersByTimeAsync(1);
        allowed = false;
        pool.refresh();
        expect(await sending).toBe(false);
        expect(port.send).toHaveBeenCalledOnce();
        pool.close();
        expect(vi.getTimerCount()).toBe(0);
    });
});

describe("capacity shared across apps", () => {
    async function harness() {
        vi.useFakeTimers();
        vi.spyOn(performance, "now").mockImplementation(() => Date.now());
        const contacts = new Set<string>(),
            denied = new Set<string>();
        const connections: { open: () => void; close: () => void }[] = [];
        vi.stubGlobal(
            "RTCPeerConnection",
            class {
                iceGatheringState = "complete";
                localDescription?: RTCSessionDescriptionInit;
                createOffer() {
                    return { type: "offer", sdp: "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n" };
                }
                setLocalDescription(description: RTCSessionDescriptionInit) {
                    this.localDescription = description;
                }
                createDataChannel() {
                    const channel = { bufferedAmount: 0, readyState: "open", onopen: () => {}, onclose: () => {}, close: () => {} };
                    connections.push({ open: () => channel.onopen(), close: () => channel.onclose() });
                    return channel;
                }
                close() {}
            },
        );
        const port = fakePort();
        const pool = createPeerTransport({
            port,
            user: "alice",
            allowed: (_app, account) => !denied.has(account),
            contact: (_app, account) => contacts.has(account),
            onMessage: vi.fn(),
        });
        await pool.ready;
        // Ask the encoder for a normal HELLO. The injected accounts are on
        // the other end of the authenticated port, never chosen by an app.
        const probe = pool.connect("demo", "sample").catch(() => null);
        await vi.advanceTimersByTimeAsync(1);
        const hello = port.send.mock.calls[0]![1];
        await vi.advanceTimersByTimeAsync(15001);
        await probe;
        async function arrive(account: string, open = true) {
            const size = connections.length;
            port.deliver(account, hello);
            await vi.advanceTimersByTimeAsync(1);
            if (connections.length > size && open) connections.at(-1)!.open();
            return connections.length > size;
        }
        return { pool, arrive, connections, contacts, denied, port };
    }
    it("reserves four physical routes for contacts even during concurrent handshakes", async () => {
        const { pool, arrive, connections, contacts, denied, port } = await harness();
        for (let i = 0; i < 8; i++) expect(await arrive("guest" + i, false)).toBe(true);
        expect(await arrive("ninth")).toBe(false);
        expect(pool.peers()).toHaveLength(0);
        for (const route of connections) route.open();
        const signals = port.send.mock.calls.length;
        await expect(pool.connect("another", "ninth")).rejects.toThrow();
        expect(port.send.mock.calls).toHaveLength(signals);
        await expect(pool.connect("another", "guest0")).resolves.toMatchObject({ account: "guest0" });
        contacts.add("blocked");
        denied.add("blocked");
        expect(await arrive("blocked")).toBe(false);
        for (let i = 0; i < 4; i++) {
            contacts.add("friend" + i);
            expect(await arrive("friend" + i)).toBe(true);
        }
        expect(pool.peers()).toHaveLength(12);
        contacts.add("more");
        expect(await arrive("more")).toBe(false);
        pool.close();
        expect(vi.getTimerCount()).toBe(0);
    });
    it("recounts a changed contact list and closes revoked routes first", async () => {
        const { pool, arrive, contacts, denied } = await harness();
        contacts.add("friend");
        for (let i = 0; i < 8; i++) await arrive("guest" + i);
        await arrive("friend");
        expect(pool.peers()).toHaveLength(9);
        contacts.clear();
        pool.refresh();
        expect(pool.peers()).toHaveLength(8);
        denied.add("friend");
        pool.refresh();
        expect(pool.peers("friend")).toHaveLength(0);
        expect(await arrive("more")).toBe(true);
        pool.close();
    });
    it("only reclaims an idle public route on local demand and preserves active routes", async () => {
        const { pool, arrive } = await harness();
        for (let i = 0; i < 8; i++) await arrive("guest" + i);
        await vi.advanceTimersByTimeAsync(121000);
        await pool.connect("demo", "guest0");
        expect(await arrive("newguest")).toBe(false);
        const request = pool.connect("demo", "newguest");
        await vi.advanceTimersByTimeAsync(1);
        expect(await arrive("newguest")).toBe(true);
        await expect(request).resolves.toMatchObject({ account: "newguest" });
        expect(pool.peers()).toHaveLength(8);
        expect(pool.peers("guest0")).toHaveLength(1);
        expect(pool.peers("guest1")).toHaveLength(0);
        pool.close();
    });
});
