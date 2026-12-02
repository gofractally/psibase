// @vitest-environment node
// The messages between a tab's frame and the host its user's tabs share.
import { describe, expect, it } from "vitest";

import type { Channel, ClientHost, Payload, SubmitRequest } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";

/** Two ends that deliver to each other in order, a turn later (as ports do). */
const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const host: Port<ToHost, FromHost> = {
        post: (m) => void Promise.resolve().then(() => toFrame?.(m)),
        onMessage: (h) => (toHost = h),
    };
    const frame: Port<FromHost, ToHost> = {
        post: (m) => void Promise.resolve().then(() => toHost?.(m)),
        onMessage: (h) => (toFrame = h),
    };
    return { host, frame };
};
const turns = () => new Promise((r) => setTimeout(r, 5));

/** A host that records, answers every call with its arguments, and can be told to submit. */
const fakeHost = (submit: (r: SubmitRequest) => Promise<{ id: string }>) => {
    const attached: Channel[] = [];
    const detached: Channel[] = [];
    const host = {
        attach: (c: Channel) => void attached.push(c),
        detach: (c: Channel) => void detached.push(c),
        call: (c: Channel, id: number, method: string, args: string) =>
            c.send({ kind: "reply", id, ok: true, json: JSON.stringify({ method, args, app: c.app }) }),
        end: () => undefined,
    } as unknown as ClientHost;
    return { host, attached, detached, submit };
};

const hello = (user: string, lock: string): Extract<ToHost, { t: "hello" }> => ({
    t: "hello",
    user,
    token: "t",
    chain: "c",
    siblingTemplate: "https://x-app-placeholder.example/",
    lock,
});
const request = (origin: string): SubmitRequest => ({
    actions: [{ service: origin, method: "m", data: new Uint8Array([1]) }],
    confirm: false,
    app: origin,
    origin,
});

const setup = () => {
    const gone = new Map<string, () => void>();
    let made = 0;
    let fake!: ReturnType<typeof fakeHost>;
    const connect = serveHost(
        async (_hello, submit) => {
            made += 1;
            fake = fakeHost(submit);
            return fake.host;
        },
        (lock, run) => void gone.set(lock, run),
    );
    const frame = (user: string, lock: string, sign: (r: SubmitRequest) => Promise<{ id: string }> = async () => ({ id: "tx" })) => {
        const ports = pair();
        connect(ports.host);
        const refused: string[] = [];
        const host = remoteHost(ports.frame, hello(user, lock), sign, (r) => void refused.push(r));
        return { host, refused };
    };
    const channel = (app: string) => {
        const got: Payload[] = [];
        return { channel: { app, send: (p: Payload) => void got.push(p) } as Channel, got };
    };
    return { frame, channel, gone, made: () => made, fake: () => fake };
};

describe("a shared host", () => {
    it("is made once for every frame of the user, and answers each page on its own channel", async () => {
        const s = setup();
        const a = s.frame("alice", "lock-a");
        const b = s.frame("alice", "lock-b");
        const pa = s.channel("tokens2");
        const pb = s.channel("symbol");
        a.host.attach(pa.channel);
        b.host.attach(pb.channel);
        a.host.call(pa.channel, 7, "balances", "{}");
        b.host.call(pb.channel, 7, "price", "{}");
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().attached.map((c) => c.app)).toEqual(["tokens2", "symbol"]);
        expect(pa.got).toEqual([{ kind: "reply", id: 7, ok: true, json: JSON.stringify({ method: "balances", args: "{}", app: "tokens2" }) }]);
        expect(pb.got.length).toBe(1);
        expect(JSON.parse((pb.got[0] as { json: string }).json).app).toBe("symbol");
    });

    it("refuses a frame of another account: one user per host", async () => {
        const s = setup();
        s.frame("alice", "lock-a");
        const b = s.frame("bob", "lock-b");
        const pb = s.channel("tokens2");
        b.host.attach(pb.channel);
        b.host.call(pb.channel, 1, "balances", "{}");
        await turns();
        expect(b.refused).toEqual(["this host is another account's"]);
        expect(pb.got).toEqual([]);
        expect(s.fake().attached).toEqual([]);
    });

    it("has a transaction signed by a frame with a page of the app that started it, and by no other", async () => {
        const s = setup();
        const signed: string[] = [];
        const a = s.frame("alice", "lock-a", async (r) => (signed.push(`a:${r.origin}`), { id: "from-a" }));
        const b = s.frame("alice", "lock-b", async (r) => (signed.push(`b:${r.origin}`), { id: "from-b" }));
        a.host.attach(s.channel("symbol").channel);
        b.host.attach(s.channel("tokens2").channel);
        await turns();
        expect(await s.fake().submit(request("tokens2"))).toEqual({ id: "from-b" });
        expect(signed).toEqual(["b:tokens2"]);
        await expect(s.fake().submit(request("nft"))).rejects.toThrow(/no page of nft is open/);
    });

    it("carries a refusal to sign back as the failure it is", async () => {
        const s = setup();
        const a = s.frame("alice", "lock-a", async () => {
            throw new Error("chain: insufficient balance");
        });
        a.host.attach(s.channel("tokens2").channel);
        await turns();
        await expect(s.fake().submit(request("tokens2"))).rejects.toThrow("chain: insufficient balance");
    });

    it("forgets a frame that is gone: its pages are detached and what it was signing has an unknown outcome", async () => {
        const s = setup();
        const a = s.frame("alice", "lock-a", () => new Promise(() => undefined));
        const page = s.channel("tokens2");
        a.host.attach(page.channel);
        await turns();
        const pending = s.fake().submit(request("tokens2"));
        await turns();
        s.gone.get("lock-a")!();
        await expect(pending).rejects.toThrow(/unknown-outcome/);
        await turns();
        expect(s.fake().detached.map((c) => c.app)).toEqual(["tokens2"]);
        await expect(s.fake().submit(request("tokens2"))).rejects.toThrow(/no page of tokens2 is open/);
    });

    it("detaches a page that closes and does not answer it afterwards", async () => {
        const s = setup();
        const a = s.frame("alice", "lock-a");
        const page = s.channel("tokens2");
        a.host.attach(page.channel);
        await turns();
        a.host.detach(page.channel);
        a.host.call(page.channel, 1, "balances", "{}");
        await turns();
        expect(s.fake().detached.length).toBe(1);
        expect(page.got).toEqual([]);
    });
});
