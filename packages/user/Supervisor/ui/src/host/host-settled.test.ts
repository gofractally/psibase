// @vitest-environment node
// THE CALLS UNDER WAY IN A HOST (host.ts `underWay`, `settled`): a call a plugin was given is under way until the
// plugin answers it, WHETHER ITS PAGE IS STILL THERE OR NOT, and so is a write to a plugin's tables until the store
// has it. Whoever ends a host nobody is on waits for `settled` (remote.ts `lastGone`; remote-last-gone.test.ts).
// The broker here is a stand-in (the real one: live-wasm.test.ts).
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome, Outside } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { tableWire } from "./table-wire";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 0));
const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });

const made = () => {
    /** The writes the store was given and has not kept yet. */
    const writes: (() => void)[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 7,
        now: () => 1000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
        tables: { apply: () => new Promise<boolean>((kept) => writes.push(() => kept(true))) },
    } as unknown as HostDeps);
    let last = 40;
    const cancelled: number[] = [];
    const broker = {
        call: () => none({ request: ++last }),
        live: () => none({ request: ++last }),
        cancel: (_app: string, request: number) => (cancelled.push(request), none()),
        hostReply: () => none(),
        tableReply: () => none(),
        listen: () => undefined,
    };
    const inner = host as unknown as { broker: unknown; plugins: Map<string, Promise<boolean>>; channels: Set<Channel>; process(outcome: Outcome): void };
    inner.broker = broker;
    const page = (app: string) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, send: (payload) => void got.push(payload) });
        inner.plugins.set(app, Promise.resolve(true));
        inner.channels.add(channel);
        return { channel, got };
    };
    /** The plugin answers the call `request`; with `keeps`: and has the host keep something in its tables with that. */
    const answers = (request: number, app: string, keeps = false) => {
        const reply: Outside = { to: `${app}/view`, from: app, inReplyTo: request, method: "ok", json: "null", live: null } as Outside;
        // (A table call is one packed record and no JSON: broker.ts `HostCall.packed`.)
        const write = { id: 900 + request, from: app, app, origin: app, root: request, method: "table_apply", json: "", packed: tableWire.apply.encode({ writes: [] }), notification: false } as unknown as HostCall;
        inner.process(none({ outside: [reply], hostCalls: keeps ? [write] : [] }));
    };
    /** Whether `settled()` has resolved, looked at after the turns a promise needs. */
    const watch = () => {
        let done = false;
        void host.settled().then(() => (done = true));
        return async () => (await turns(), done);
    };
    return { host, page, answers, watch, writes, cancelled, request: () => last };
};

describe("a host's calls under way (host.ts `settled`)", () => {
    it("with none, it is settled at once", async () => {
        const h = made();
        expect(await h.watch()()).toBe(true);
    });

    it("a call whose page went is still under way, until the plugin answers it; the page is told nothing", async () => {
        const h = made();
        const files = h.page("files");
        h.host.call(files.channel, 1, "put", "{}");
        await turns();
        const settled = h.watch();
        expect(await settled()).toBe(false);
        h.host.detach(files.channel);
        expect(await settled()).toBe(false);
        // (The call is not stopped at the plugin by its page going.)
        expect(h.cancelled).toEqual([]);
        h.answers(h.request(), "files");
        expect(await settled()).toBe(true);
        expect(files.got.filter((p) => p.kind === "reply")).toEqual([]);
    });

    it("waits for the last of two calls", async () => {
        const h = made();
        const files = h.page("files");
        h.host.call(files.channel, 1, "put", "{}");
        h.host.call(files.channel, 2, "put", "{}");
        await turns();
        const second = h.request();
        const settled = h.watch();
        h.answers(second - 1, "files");
        expect(await settled()).toBe(false);
        h.answers(second, "files");
        expect(await settled()).toBe(true);
    });

    it("what the plugin has kept in its tables with its answer is under way until the store has it", async () => {
        const h = made();
        const files = h.page("files");
        h.host.call(files.channel, 1, "put", "{}");
        await turns();
        h.host.detach(files.channel);
        const settled = h.watch();
        h.answers(h.request(), "files", true);
        expect(h.writes).toHaveLength(1);
        expect(await settled()).toBe(false);
        h.writes[0]();
        expect(await settled()).toBe(true);
    });

    it("a live query is not waited for: it is stopped when its page goes", async () => {
        const h = made();
        const board = h.page("board");
        h.host.live(board.channel, 3, new Uint8Array([1]));
        await turns();
        h.host.detach(board.channel);
        expect(h.cancelled).toEqual([h.request()]);
        expect(await h.watch()()).toBe(true);
    });

    it("a host that is ended is settled: nothing more is waited for", async () => {
        const h = made();
        const files = h.page("files");
        h.host.call(files.channel, 1, "put", "{}");
        await turns();
        const settled = h.watch();
        h.host.end();
        expect(await settled()).toBe(true);
    });
});
