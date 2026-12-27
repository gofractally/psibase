// @vitest-environment node
import { describe, expect, it, vi } from "vitest";
import { utf8 } from "../../../../../../external/psio/js/src/types";
import { CALL_BYTES_MAX } from "./beside";
import type { Outcome, Outside } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { DOCK_APP } from "./origin";
import { transferOfPayload } from "./remote";

const turn = () => new Promise((resolve) => setTimeout(resolve, 0));
const body = new Uint8Array([0, 255, 0, 128, 2]);
const outcome = (request: number, outside: Outside[] = []): Outcome =>
    ({ error: null, request, hostCalls: [], outside, log: [], nextDeadline: 0 });

function fixture() {
    const displayAccounts = vi.fn((_app: string, json: string) => json);
    const host = new ClientHost({
        user: "alice", chain: "test", session: 4, now: () => 800,
        setTimeout: () => undefined, clearTimeout: () => undefined,
        log: () => undefined, pql: { displayAccounts },
    } as unknown as HostDeps);
    const broker = {
        pageCall: vi.fn(() => outcome(7)),
        peerCall: vi.fn(),
        sharedChanged: vi.fn(),
        eventJson: vi.fn(() => '"old"'),
    };
    const inner = host as unknown as {
        broker: unknown;
        plugins: Map<string, Promise<boolean>>;
        channels: Set<Channel>;
        schemas: Map<string, Uint8Array>;
        apart: Map<Channel, string>;
        open: Map<number, { reads?: true }>;
        process(result: Outcome): void;
    };
    inner.broker = broker;
    inner.schemas.set("shop", body);
    inner.schemas.set("other", new Uint8Array([19]));
    function page(more: Partial<Channel> = {}) {
        const replies: Payload[] = [];
        const channel: Channel = {
            app: "shop", page: true,
            send: (p) => replies.push(structuredClone(p, { transfer: transferOfPayload(p) })),
            ...more,
        };
        inner.plugins.set(channel.app, Promise.resolve(true));
        inner.channels.add(channel);
        return { channel, replies };
    }
    function outside(more: Partial<Outside>) {
        inner.process(outcome(0, [{ from: "shop", to: "shop/view", method: "ok", json: "", inReplyTo: 7, ...more }]));
    }
    return { page, broker, host, outside, inner, displayAccounts };
}

describe("own-page PSSZ", () => {
    it("pins the running instance, transfers a schema copy, and keeps the original for another page", async () => {
        const f = fixture(), a = f.page(), b = f.page(), c = f.page({ app: "other" });
        f.host.schema(a.channel, 1);
        f.host.schema(b.channel, 2);
        f.host.schema(c.channel, 3);
        await turn();
        expect(a.replies[0]).toMatchObject({ ok: true, packed: body });
        expect(b.replies[0]).toMatchObject({ ok: true, packed: body });
        expect(c.replies[0]).toMatchObject({ ok: true, packed: new Uint8Array([19]) });
        expect(body.byteLength).toBe(5);
        f.inner.apart.set(a.channel, "updated");
        f.host.schema(a.channel, 4);
        f.host.call(a.channel, 5, "put", body);
        await turn();
        expect(a.replies.slice(1)).toMatchObject([{ ok: false, message: "updated" }, { ok: false, message: "updated" }]);
        expect(f.broker.pageCall).not.toHaveBeenCalled();
    });

    it("keeps the dock and read-only authority, and transfers only the bytes of the result", async () => {
        const f = fixture(), page = f.page({ shell: DOCK_APP });
        f.host.call(page.channel, 14, "put", body, undefined, true);
        await turn();
        expect(f.inner.open.get(7)?.reads).toBe(true);
        expect(f.broker.pageCall).toHaveBeenCalledWith("shop", "put", body, 800, true);
        const privateBytes = new Uint8Array([5, 255, 0, 10]);
        f.outside({ packed: privateBytes.subarray(1, 3) });
        expect(page.replies[0]).toEqual({ kind: "reply", ok: true, id: 14, packed: new Uint8Array([255, 0]), json: "" });
        const reply = page.replies[0];
        expect(reply.kind === "reply" && reply.ok && reply.packed?.buffer.byteLength).toBe(2);
        expect(privateBytes.length).toBe(4);
        expect(f.displayAccounts).not.toHaveBeenCalled();
    });

    it("keeps plugin errors binary until the text is needed, and refuses a downgraded answer", async () => {
        const f = fixture(), page = f.page();
        f.host.call(page.channel, 1, "get", body);
        await turn();
        f.outside({ method: "error", packed: utf8.encodeChecked("Not allowed") });
        expect(page.replies[0]).toMatchObject({ id: 1, ok: false, source: "plugin", message: "Not allowed" });
        f.host.call(page.channel, 2, "get", body);
        await turn();
        f.outside({ json: '"fallback"' });
        expect(page.replies[1]).toMatchObject({ id: 2, ok: false, source: "host" });
        expect(f.displayAccounts).not.toHaveBeenCalled();
    });

    it("fans binary events out only to same-app pages and projects only when a legacy page exists", () => {
        const f = fixture(), a = f.page({ packed: true }), b = f.page({ packed: true });
        const c = f.page({ app: "other", packed: true });
        const event = { method: "changed", inReplyTo: null, packed: body };
        f.outside(event);
        expect(a.replies[0]).toMatchObject({ kind: "event", name: "changed", packed: body });
        expect(b.replies[0]).toEqual(a.replies[0]);
        expect(c.replies).toEqual([]);
        expect(f.broker.eventJson).not.toHaveBeenCalled();
        expect(f.displayAccounts).not.toHaveBeenCalled();
        const legacy = f.page();
        f.outside(event);
        expect(f.broker.eventJson).toHaveBeenCalledTimes(1);
        expect(legacy.replies[0]).toMatchObject({ kind: "event", json: '"old"' });
        expect(legacy.replies[0]).not.toHaveProperty("packed");
        expect(a.replies[1]).toEqual(a.replies[0]);
        expect(body.length).toBe(5);
    });

    it("never routes page calls to internal callbacks and rejects ambiguous or detached calls", async () => {
        const f = fixture(), page = f.page();
        for (const name of ["peer_pending", "peer_next", "peer_receive", "peer_delivered", "peer_chunk", "shared_changed"])
            f.host.call(page.channel, 1, name, body);
        f.host.call(page.channel, 2, "ok", body, { marker: "0".repeat(32), bytes: [] });
        f.host.call(page.channel, 3, "ok", new Uint8Array(CALL_BYTES_MAX + 1));
        expect(page.replies).toHaveLength(8);
        expect(page.replies.every((p) => p.kind === "reply" && !p.ok)).toBe(true);
        const shell = f.page({ shell: DOCK_APP, terminal: true });
        const badge = f.page({ shell: DOCK_APP, page: false });
        for (const { channel, replies } of [shell, badge]) {
            f.host.schema(channel, 4);
            f.host.call(channel, 5, "put", body);
            expect(replies).toMatchObject([{ ok: false }, { ok: false }]);
        }
        f.host.call(page.channel, 6, "put", body);
        f.inner.channels.delete(page.channel);
        await turn();
        expect(f.broker.pageCall).not.toHaveBeenCalled();
        expect(f.broker.peerCall).not.toHaveBeenCalled();
        expect(f.broker.sharedChanged).not.toHaveBeenCalled();
    });
});
