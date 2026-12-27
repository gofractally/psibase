import { afterEach, describe, expect, it, vi } from "vitest";
import { bytes, fixedBytes, bool, list, optional, record, u8, utf8 } from "../../../../../../external/psio/js/src/types";
import { createPeerTransport, type PeerTransportOptions, type PeerPort } from "./peer-transport";
import { backgroundPeers, type PeerAccess, type PeerHost } from "./peer-service";
import { peerSession } from "./peer-session";

vi.mock("./peer-transport", () => ({ createPeerTransport: vi.fn() }));
const port = {} as PeerPort,
    instance = "0000000000000002";
const ok: PeerAccess = { receive: true, receipts: true, presence: "away", notify: true };
const frame = record("Delivery", { kind: u8, id: fixedBytes(32), receipt: bool, data: bytes });
const pending = list(utf8);
const none = optional(record("PeerPost", { id: fixedBytes(32), receipt: bool, data: bytes })).encodeChecked(null);
const packet = (kind: number, id = new Uint8Array(32), data = new Uint8Array()) => frame.encodeChecked({ kind, id, receipt: false, data });
const turn = () => new Promise((resolve) => setTimeout(resolve, 0));
const invoke = async (_app: string, method: string) => (method === "peer_pending" ? pending.encodeChecked([]) : none);
function fixture() {
    let options: PeerTransportOptions;
    const send = vi.fn(async (_app: string, _account: string, _data: Uint8Array, _instance?: string) => {});
    const close = vi.fn();
    const inUse = vi.fn((_app: string, _account: string) => true);
    vi.mocked(createPeerTransport).mockImplementation((o) => {
        options = o;
        return {
            ready: Promise.resolve(),
            send,
            peers: () => [],
            inUse,
            close,
            refresh: vi.fn(),
            connect: async (_app, account) => ({ account, instance }),
        };
    });
    const input = (data: Uint8Array) => options.onMessage({ from: "bob", app: "demo", instance, data });
    const access = vi.fn<PeerHost["access"]>(async () => ok);
    const broker = vi.fn<PeerHost["invoke"]>(invoke);
    const notice = vi.fn();
    const host = { user: "alice", port, access, invoke: broker, notice };
    return { host, access, broker, notice, send, input, close, inUse, link: () => options };
}
afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
});
describe("Supervisor background delivery", () => {
    it("fails closed on a permission refresh, including an outstanding read and a status probe", async () => {
        const f = fixture(),
            s = backgroundPeers(f.host);
        s.update(["demo"]);
        await s.status("demo", "bob");
        f.input(packet(5));
        await turn();
        expect(f.send.mock.calls.map((c) => frame.view(c[2]).get("kind"))).toEqual([5, 7]);
        const cid = new Uint8Array(36);
        cid.set([1, 85, 18, 32]);
        const read = s.fetch("demo", "bob", cid);
        await turn();
        expect(f.send).toHaveBeenCalledTimes(3);
        let finish!: (a: PeerAccess) => void;
        f.access.mockImplementation(
            () =>
                new Promise((r) => {
                    finish = r;
                }),
        );
        s.update(["demo"]);
        expect(f.link().allowed("demo", "bob")).toBe(false);
        const renew = f.link().authorize!("demo", "bob");
        f.input(packet(5));
        f.input(packet(1));
        f.input(packet(9));
        expect(await read).toBeUndefined();
        finish({ ...ok, receive: false });
        expect(await renew).toBe(false);
        await turn();
        expect(f.send).toHaveBeenCalledTimes(3);
        expect(f.broker.mock.calls.every((c) => c[1] === "peer_pending")).toBe(true);
        s.close();
    });
    it("checks body integrity, deduplicates notifications and only acknowledges committed rows", async () => {
        const f = fixture(),
            s = backgroundPeers(f.host);
        s.update(["demo"]);
        await f.link().authorize!("demo", "bob");
        const body = new Uint8Array([1, 2, 3]);
        const id = new Uint8Array(await crypto.subtle.digest("SHA-256", body));
        let count = 0;
        f.broker.mockImplementation(async (a, m) => (m === "peer_receive" ? bool.encodeChecked(++count === 1) : invoke(a, m)));
        f.input(packet(3, id, body));
        f.input(packet(1, id));
        f.input(packet(3, id, new Uint8Array([1])));
        await turn();
        expect(count).toBe(0);
        for (const i of [1, 2]) {
            f.input(packet(1, id));
            f.input(packet(3, id, body));
            await vi.waitFor(() => expect(count).toBe(i));
        }
        expect(f.notice.mock.calls).toEqual([["demo", "bob", "message"]]);
        expect(f.send.mock.calls.map((c) => frame.view(c[2]).get("kind"))).toEqual([2, 2, 4, 2, 4]);
        s.close();
    });
    it("does not strand an outbox when permission changes race its first read", async () => {
        const f = fixture(),
            s = backgroundPeers(f.host);
        let finish!: (a: PeerAccess) => void;
        f.access.mockImplementationOnce(
            () =>
                new Promise((r) => {
                    finish = r;
                }),
        );
        f.broker.mockImplementation(async (_a, m) => (m === "peer_pending" ? pending.encodeChecked(["bob"]) : none));
        s.update(["demo"]);
        await turn();
        s.update(["demo"]);
        await turn();
        finish(ok);
        await vi.waitFor(() => expect(f.broker.mock.calls.map((c) => c[1])).toContain("peer_next"));
        s.close();
    });
    it("only runs approved callbacks on the current unlocked account and network", async () => {
        vi.stubGlobal("RTCPeerConnection", class {});
        const f = fixture(),
            open = vi.fn(() => port);
        const session = peerSession({ user: "alice", chain: "a", open, post: vi.fn(), invoke: f.broker });
        const message = { op: "apps", user: "alice", chain: "a", apps: ["demo"] };
        session.command({ ...message, user: "bob" });
        session.command({ ...message, chain: "b" });
        session.active(true);
        expect(open).not.toHaveBeenCalled();
        session.active(false);
        session.command(message);
        expect(open).not.toHaveBeenCalled();
        session.active(true);
        await turn();
        expect(f.broker).toHaveBeenCalledTimes(1);
        session.command({ ...message, op: "flush", app: "other" });
        await turn();
        expect(f.broker).toHaveBeenCalledTimes(1);
        session.command({ ...message, op: "flush", app: "demo" });
        await turn();
        expect(f.broker).toHaveBeenCalledTimes(2);
        session.active(false);
        expect(f.close).toHaveBeenCalledOnce();
        session.command({ ...message, apps: [] });
        session.active(true);
        expect(open).toHaveBeenCalledOnce();
        session.close();
    });
});

describe("Foreground channels", () => {
    it("waits for unlock and rebinds a listener without opening a background outbox", async () => {
        vi.stubGlobal("RTCPeerConnection", class {});
        const f = fixture(),
            events: Record<string, unknown>[] = [];
        let serial = 0;
        const session = peerSession({
            user: "alice",
            chain: "chain",
            open() {
                const name = (++serial).toString().padStart(16, "0");
                return { ...port, instance: async () => name };
            },
            post: (e) => events.push(e as Record<string, unknown>),
            invoke: f.broker,
        });
        const m = { op: "live", action: "present", app: "demo", id: 1, user: "alice", chain: "chain" };
        session.command({ ...m, chain: "other" });
        session.command({ ...m, user: "carol" });
        expect(events).toHaveLength(0);
        session.command(m);
        await turn();
        expect(events).toHaveLength(0);
        session.active(true);
        await turn();
        expect(events).toMatchObject([{ op: "live-result", id: 1, value: "0000000000000001" }]);
        session.command({ op: "flush", user: "alice", chain: "chain", app: "demo" });
        session.active(false);
        session.active(true);
        await turn();
        expect(events.at(-1)).toMatchObject({ op: "live-event", event: { reset: true, instance: "0000000000000002" } });
        expect(f.broker).not.toHaveBeenCalled();
        session.command({ ...m, action: "absent", id: 2 });
        expect(f.close).toHaveBeenCalledTimes(2);
        session.command({ ...m, action: "send", account: "bob", kind: "data", data: new Uint8Array(), id: 3 });
        expect(events.at(-1)).toMatchObject({ op: "live-result", id: 3, error: "Peer unavailable" });
        session.close();
    });
});

describe("connection classes", () => {
    it("reserves capacity independently of permission to receive", async () => {
        const f = fixture(),
            s = backgroundPeers(f.host);
        s.update(["demo"]);
        await f.link().authorize!("demo", "bob");
        expect(f.link().contact!("demo", "bob")).toBe(false);
        f.access.mockResolvedValueOnce({ ...ok, contact: true });
        await f.link().authorize!("demo", "bob");
        expect(f.link().contact!("demo", "bob")).toBe(true);
        f.access.mockResolvedValueOnce({ ...ok, contact: true, receive: false });
        expect(await f.link().authorize!("demo", "bob")).toBe(false);
        expect(f.link().contact!("demo", "bob")).toBe(false);
        s.close();
    });
    it("does not fill the permission cache permanently by sampling offline accounts", async () => {
        const f = fixture(),
            s = backgroundPeers(f.host);
        s.update(["demo"]);
        f.inUse.mockImplementation((_app, peer) => peer === "guest0");
        for (let i = 0; i < 160; i++) expect(await f.link().authorize!("demo", "guest" + i)).toBe(true);
        f.access.mockResolvedValueOnce({ ...ok, contact: true });
        expect(await f.link().authorize!("demo", "bob")).toBe(true);
        expect(f.link().allowed("demo", "guest0")).toBe(true);
        expect(f.link().allowed("demo", "guest1")).toBe(false);
        expect(f.link().allowed("demo", "bob")).toBe(true);
        s.close();
    });
});
