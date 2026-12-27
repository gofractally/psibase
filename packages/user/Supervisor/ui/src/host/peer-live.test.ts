import { afterEach, describe, expect, it, vi } from "vitest";
import { liveChannels } from "./peer-live";
import type { PeerAccess } from "./peer-service";

const app = "demo",
    instance = "2000000000000000",
    account = "bob";
const data = new Uint8Array([31, 41, 59]);
const peer = { app, account, instance };
function fixture() {
    let subscribed = true,
        approved = true;
    const events: Record<string, unknown>[] = [];
    const access: PeerAccess = { receive: true, presence: "online", receipts: false, notify: true };
    const outgoing: Uint8Array[] = [];
    const message = liveChannels({
        listening: () => subscribed,
        background: () => approved,
        current: () => access,
        grant: async () => (access.receive ? access : undefined),
        pack: (v) => v,
        post: (o) => events.push(o as Record<string, unknown>),
        transport: {
            ready: Promise.resolve(),
            connect: async () => ({ account, instance }),
            binding: () => ({ local: new Uint8Array(32).fill(1), remote: new Uint8Array(32).fill(2) }),
            peers: () => [],
            close() {},
            refresh() {},
            async send(a, to, bytes, device) {
                expect([a, to, device]).toEqual([app, account, instance]);
                outgoing.push(bytes);
            },
        },
    });
    return {
        events,
        message,
        outgoing,
        access,
        listen(value: boolean) {
            subscribed = value;
        },
        enable(value: boolean) {
            approved = value;
        },
        async packet(kind: string, call = "") {
            await message.command(app, { action: "send", kind, call, data, account });
            return outgoing.at(-1)!;
        },
        take: (wire: Uint8Array) => message.receive(app, account, instance, wire),
        received: () => events.filter((e) => e.op === "live-event").map((e) => e.event),
    };
}
afterEach(() => vi.useRealTimers());
describe("Supervisor app channels", () => {
    it("holds a bounded invitation for a closed app and delivers it once when the view attaches", async () => {
        const f = fixture(),
            wire = await f.packet("invite", "abc");
        f.listen(false);
        await f.take(wire);
        await f.take(wire);
        expect(f.events).toEqual([{ op: "ring", ...peer, call: "abc" }]);
        f.listen(true);
        f.message.resume(app);
        f.message.resume(app);
        expect(f.received()).toEqual([{ from: account, instance, kind: "invite", call: "abc", data }]);
        await f.packet("accept", "abc");
        expect(f.events.at(-1)?.op).toBe("ring-end");
        f.message.close();
    });
    it("lets Home decline only the exact pending call without launching the app", async () => {
        const f = fixture(),
            wire = await f.packet("invite", "abc");
        f.listen(false);
        await f.take(wire);
        f.message.decline(app, account, instance, "other");
        f.message.decline(app, "carol", instance, "abc");
        f.message.decline(app, account, "0000000000000001", "abc");
        expect(f.outgoing).toHaveLength(1);
        f.message.decline(app, account, instance, "abc");
        f.listen(true);
        f.message.resume(app);
        expect(f.received()).toEqual([]);
        expect(f.outgoing).toHaveLength(2);
        await f.take(f.outgoing[1]);
        expect(f.received()).toEqual([{ from: account, instance, kind: "decline", call: "abc", data: new Uint8Array() }]);
        f.message.close();
    });
    it("suppresses DND, expired and cancelled rings, even on reconnect", async () => {
        vi.useFakeTimers();
        const f = fixture(),
            wire = await f.packet("invite", "abc"),
            cancel = await f.packet("cancel", "abc");
        f.access.notify = false;
        await f.take(wire);
        expect(f.events).toEqual([]);
        f.access.notify = true;
        f.listen(false);
        f.enable(false);
        await f.take(wire);
        expect(f.events).toEqual([]);
        f.enable(true);
        await f.take(wire);
        await f.take(cancel);
        await f.take(wire);
        vi.advanceTimersByTime(41000);
        f.listen(true);
        f.message.resume(app);
        expect(f.events.map((e) => e.op)).toEqual(["ring", "ring-end", "ring", "ring-end"]);
        f.message.close();
    });
    it("checks receipts independently and releases direct media on revoked access", async () => {
        const f = fixture();
        await expect(f.packet("receipt")).rejects.toThrow();
        expect(f.outgoing).toHaveLength(0);
        f.access.receipts = true;
        const receipt = await f.packet("receipt");
        await f.take(receipt);
        f.access.receive = false;
        f.message.refresh();
        await f.take(receipt);
        expect(f.received()).toEqual([
            { from: account, instance, kind: "receipt", data, call: "" },
            { closed: true, account, instance },
        ]);
        await expect(f.message.command(app, { action: "connect", account })).rejects.toThrow();
        f.message.close();
    });
    it("does not expose stale application traffic to another listener or honor an unbound token", async () => {
        const f = fixture();
        await expect(f.packet("invite", "")).rejects.toThrow();
        await expect(f.packet("ask", "token")).rejects.toThrow();
        await expect(f.packet("invite", "bad/id")).rejects.toThrow();
        const payload = await f.packet("message");
        f.listen(false);
        await f.take(payload);
        f.listen(true);
        f.message.resume(app);
        expect(f.received()).toEqual([]);
        expect(f.events).toEqual([{ op: "notice", app, account, kind: "message" }]);
        f.message.close();
    });
});
