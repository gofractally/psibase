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
