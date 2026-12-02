// @vitest-environment node
// The messages between a tab's frame and the host its user's tabs share, and
// the rule of who a transaction is signed for.
import { describe, expect, it } from "vitest";

import { type Channel, type ClientHost, type Payload, type SubmitRequest, pageThatAsked } from "./host";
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

type Services = Parameters<Parameters<typeof serveHost>[0]>[1];

/** A host that records and answers every call with its arguments. */
const fakeHost = (services: Services) => {
    const attached: Channel[] = [];
    const detached: Channel[] = [];
    let renewed = 0;
    const host = {
        attach: (c: Channel) => void attached.push(c),
        detach: (c: Channel) => void detached.push(c),
        call: (c: Channel, id: number, method: string, args: string) =>
            c.send({ kind: "reply", id, ok: true, json: JSON.stringify({ method, args, app: c.app }) }),
        renewed: () => void (renewed += 1),
        end: () => undefined,
    } as unknown as ClientHost;
    return { host, attached, detached, services, renewed: () => renewed };
};

const hello = (user: string, lock: string, chain = "c", token = "t"): Extract<ToHost, { t: "hello" }> => ({
    t: "hello",
    user,
    token,
    chain,
    siblingTemplate: "https://x-app-placeholder.example/",
    lock,
});
/** A transaction for the page the host knows as `channel`. */
const request = (channel: Channel): SubmitRequest => ({
    actions: [{ service: channel.app, method: "m", data: new Uint8Array([1]) }],
    confirm: false,
    app: channel.app,
    origin: channel.app,
    channel,
});

const setup = () => {
    const gone = new Map<string, () => void>();
    let made = 0;
    let fake!: ReturnType<typeof fakeHost>;
    let clock = 0;
    const connect = serveHost(
        async (_hello, services) => {
            made += 1;
            fake = fakeHost(services);
            return fake.host;
        },
        (lock, run) => void gone.set(lock, run),
        () => clock,
    );
    const frame = (
        greeting: Extract<ToHost, { t: "hello" }>,
        sign: (r: SubmitRequest) => Promise<{ id: string }> = async () => ({ id: "tx" }),
        renew: () => Promise<string | undefined> = async () => undefined,
    ) => {
        const ports = pair();
        connect(ports.host);
        const refused: string[] = [];
        const host = remoteHost(ports.frame, greeting, sign, renew, (r) => void refused.push(r));
        return { host, refused };
    };
    const page = (app: string) => {
        const got: Payload[] = [];
        return { channel: { app, send: (p: Payload) => void got.push(p) } as Channel, got };
    };
    /** The host's own channel object for the n-th page attached. */
    const hostChannel = (n: number) => fake.attached[n];
    return { frame, page, gone, made: () => made, fake: () => fake, hostChannel, tick: (ms: number) => (clock += ms) };
};

describe("who a transaction is signed for", () => {
    const channel = (app: string) => ({ app, send: () => undefined }) as Channel;
    it("is the one page of the app the broker names that has a call open", () => {
        const a = channel("tokens2");
        expect(pageThatAsked([channel("symbol"), a], "tokens2")).toBe(a);
        // The same page with two calls open is still one page.
        expect(pageThatAsked([a, a], "tokens2")).toBe(a);
    });
    it("is nobody when no page of that app asked: another app's call does not stand in for it", () => {
        // A tab of symbol has a call open and the broker says the transaction started at tokens2.
        expect(pageThatAsked([channel("symbol")], "tokens2")).toMatch(/no page of tokens2 asked/);
        expect(pageThatAsked([], "tokens2")).toMatch(/no page of tokens2 asked/);
    });
    it("is nobody when two pages of the app each have a call open", () => {
        expect(pageThatAsked([channel("tokens2"), channel("tokens2")], "tokens2")).toMatch(/more than one page/);
    });
});

describe("a shared host", () => {
    it("is made once for every frame of the user, and answers each page on its own channel", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const b = s.frame(hello("alice", "lock-b"));
        const pa = s.page("tokens2");
        const pb = s.page("symbol");
        a.host.attach(pa.channel);
        b.host.attach(pb.channel);
        a.host.call(pa.channel, 7, "balances", "{}");
        b.host.call(pb.channel, 7, "price", "{}");
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().attached.map((c) => c.app)).toEqual(["tokens2", "symbol"]);
        expect(pa.got).toEqual([{ kind: "reply", id: 7, ok: true, json: JSON.stringify({ method: "balances", args: "{}", app: "tokens2" }) }]);
        expect(JSON.parse((pb.got[0] as { json: string }).json).app).toBe("symbol");
    });

    it("refuses a frame of another account, and one of another chain: one user on one network per host", async () => {
        const s = setup();
        s.frame(hello("alice", "lock-a"));
        const bob = s.frame(hello("bob", "lock-b"));
        const elsewhere = s.frame(hello("alice", "lock-c", "another-chain"));
        const pb = s.page("tokens2");
        bob.host.attach(pb.channel);
        bob.host.call(pb.channel, 1, "balances", "{}");
        await turns();
        expect(bob.refused).toEqual(["this host is another account's"]);
        expect(elsewhere.refused).toEqual(["this host is another account's"]);
        expect(pb.got).toEqual([]);
        expect(s.fake().attached).toEqual([]);
    });

    it("has a transaction signed by the frame that owns the page that asked, though another frame has a page of the same app", async () => {
        const s = setup();
        const signed: string[] = [];
        const a = s.frame(hello("alice", "lock-a"), async () => (signed.push("a"), { id: "from-a" }));
        const b = s.frame(hello("alice", "lock-b"), async (r) => (signed.push(`b for its own page: ${r.channel === pb.channel}`), { id: "from-b" }));
        const pa = s.page("tokens2");
        const pb = s.page("tokens2");
        a.host.attach(pa.channel);
        await turns();
        b.host.attach(pb.channel);
        await turns();
        expect(await s.fake().services.submit(request(s.hostChannel(1)))).toEqual({ id: "from-b" });
        expect(signed).toEqual(["b for its own page: true"]);
    });

    it("does not re-route: the asking page's frame closed between the call and the submit, and the other frame of that app does not sign", async () => {
        const s = setup();
        const signed: string[] = [];
        const a = s.frame(hello("alice", "lock-a"), async () => (signed.push("a"), { id: "from-a" }));
        const b = s.frame(hello("alice", "lock-b"), async () => (signed.push("b"), { id: "from-b" }));
        a.host.attach(s.page("tokens2").channel);
        await turns();
        b.host.attach(s.page("tokens2").channel);
        await turns();
        const asked = s.hostChannel(1); // b's page asked
        s.gone.get("lock-b")!();
        await expect(s.fake().services.submit(request(asked))).rejects.toThrow(/the page of tokens2 that asked for this is gone/);
        expect(signed).toEqual([]);
    });

    it("does not sign for a page that was never attached", async () => {
        const s = setup();
        s.frame(hello("alice", "lock-a")).host.attach(s.page("tokens2").channel);
        await turns();
        const stranger = { app: "tokens2", send: () => undefined } as Channel;
        await expect(s.fake().services.submit(request(stranger))).rejects.toThrow(/is gone/);
    });

    it("carries a refusal to sign back as the failure it is", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"), async () => {
            throw new Error("chain: insufficient balance");
        });
        a.host.attach(s.page("tokens2").channel);
        await turns();
        await expect(s.fake().services.submit(request(s.hostChannel(0)))).rejects.toThrow("chain: insufficient balance");
    });

    it("forgets a frame that is gone: its pages are detached and what it was signing has an unknown outcome", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"), () => new Promise(() => undefined));
        a.host.attach(s.page("tokens2").channel);
        await turns();
        const pending = s.fake().services.submit(request(s.hostChannel(0)));
        await turns();
        s.gone.get("lock-a")!();
        await expect(pending).rejects.toThrow(/unknown-outcome/);
        await turns();
        expect(s.fake().detached.map((c) => c.app)).toEqual(["tokens2"]);
    });

    it("detaches a page that closes and does not answer it afterwards", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const p = s.page("tokens2");
        a.host.attach(p.channel);
        await turns();
        a.host.detach(p.channel);
        a.host.call(p.channel, 1, "balances", "{}");
        await turns();
        expect(s.fake().detached.length).toBe(1);
        expect(p.got).toEqual([]);
    });

    it("has its token renewed by the frames when the node refuses it, and is made again as the new token", async () => {
        const s = setup();
        let asked = 0;
        const a = s.frame(hello("alice", "lock-a", "c", "old"), undefined, async () => (++asked, "new"));
        a.host.attach(s.page("tokens2").channel);
        await turns();
        expect(s.fake().services.token()).toBe("old");
        s.fake().services.refused();
        // A second refusal a moment later does not ask again.
        s.fake().services.refused();
        await turns();
        expect(asked).toBe(1);
        expect(s.fake().services.token()).toBe("new");
        expect(s.fake().renewed()).toBe(1);
        // The same token again changes nothing.
        s.tick(6000);
        s.fake().services.refused();
        await turns();
        expect(asked).toBe(2);
        expect(s.fake().renewed()).toBe(1);
    });
});
