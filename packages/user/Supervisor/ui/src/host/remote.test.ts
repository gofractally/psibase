// @vitest-environment node
// The messages between a tab's frame and the host its user's tabs share, and
// the rule of who a transaction is signed for.
import { describe, expect, it, vi } from "vitest";

import { type Channel, type ClientHost, type Payload, type SubmitRequest, type Submitted, pageThatAsked, validApp } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { byNumber, channelOf } from "../test/named";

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
/** A transaction's id as a frame that signed says it: 32 bytes (made up; each byte `fill`). */
const idOf = (fill: number) => new Uint8Array(32).fill(fill);

type Services = Parameters<Parameters<typeof serveHost>[0]>[1];

/** A host that records and answers every call with its arguments. */
const fakeHost = (services: Services) => {
    const attached: Channel[] = [];
    const detached: Channel[] = [];
    let renewed = 0;
    const order: string[] = [];
    const host = {
        attach: (c: Channel) => void (attached.push(c), order.push(`attach ${c.app}`)),
        detach: (c: Channel) => void detached.push(c),
        call: (c: Channel, id: number, method: string, args: string) =>
            (order.push(`call ${method}`), c.send({ kind: "reply", id, ok: true, json: JSON.stringify({ method, args, app: c.app }) })),
        networkName: (c: Channel, id: number) => c.send({ kind: "network-name", id, ok: true, name: `net of ${c.app}`, block: 7 }),
        renewed: () => void (renewed += 1),
        // (In the order things reached the host: a floor it is told, a page it is given, a call.)
        notBelow: (block: number) => void order.push(`floor ${block}`),
        pageSaw: (c: Channel, block: number) => void order.push(`saw ${c.app} ${block}`),
        end: () => undefined,
    } as unknown as ClientHost;
    return { host, attached, detached, services, renewed: () => renewed, order };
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
    actions: [byNumber({ service: channel.app, method: "m", data: new Uint8Array([1]) })],
    confirm: false,
    app: channel.app,
    origin: channel.app,
    under: undefined,
    channel,
});

const setup = (stillTaken?: Parameters<typeof serveHost>[3]) => {
    const gone = new Map<string, () => void>();
    let made = 0;
    let fake!: ReturnType<typeof fakeHost>;
    let clock = 0;
    const timers: { at: number; run(): void }[] = [];
    const connect = serveHost(
        async (_hello, services) => {
            made += 1;
            fake = fakeHost(services);
            return fake.host;
        },
        (lock, run) => void gone.set(lock, run),
        { now: () => clock, setTimeout: (run, ms) => void timers.push({ at: clock + ms, run }) },
        stillTaken,
    );
    const frame = (
        greeting: Extract<ToHost, { t: "hello" }>,
        sign: (r: SubmitRequest) => Promise<Submitted> = async () => ({}),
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
        return { channel: channelOf({ app, send: (p: Payload) => void got.push(p) }), got };
    };
    /** The host's own channel object for the n-th page attached. */
    const hostChannel = (n: number) => fake.attached[n];
    /** Time passes: the timers that are due run. */
    const tick = (ms: number) => {
        clock += ms;
        for (const timer of timers.splice(0).filter((t) => (t.at <= clock ? (t.run(), false) : true))) timers.push(timer);
    };
    return { frame, page, gone, made: () => made, fake: () => fake, hostChannel, tick };
};

describe("an app's name", () => {
    it("is an account's name: nothing that could read as a view's address, and the broker's rule", () => {
        for (const name of ["a/view", "tokens/view", "", "a/b", "Tokens", "tokens ", "-a", "a-", "1a", "a.b", "a".repeat(25), "a--b", "a+1", "x-events", "x-admin", "x-"])
            expect(validApp(name), name).toBe(false);
        for (const name of ["a", "tokens", "auth-sig", "x", "xa-b", "abcdefghij", "abcdefghijklmnopqrstuvwx", "common-api", "a-b-c"]) expect(validApp(name), name).toBe(true);
    });
});

describe("who a transaction is signed for", () => {
    const channel = (app: string) => channelOf({ app, send: () => undefined });
    const open = (...calls: [number, Channel][]) => new Map(calls.map(([n, c]) => [n, { channel: c }]));
    it("is the page whose own open call is at the root, also when another page of the app has a call open", () => {
        const [a, b] = [channel("tokens"), channel("tokens")];
        const calls = open([5, a], [9, b]);
        expect(pageThatAsked(calls, 9, "tokens")).toBe(b);
        expect(pageThatAsked(calls, 5, "tokens")).toBe(a);
    });
    it("is nobody when the call at the root is another app's page's: B's page starts a call whose transaction claims origin A", () => {
        const calls = open([5, channel("symbol")], [6, channel("tokens")]);
        expect(pageThatAsked(calls, 5, "tokens")).toMatch(/a page of symbol asked, and the transaction is said to start at tokens/);
    });
    it("is nobody when no page's call is at the root, or that call is no longer open", () => {
        const calls = open([6, channel("tokens")]);
        expect(pageThatAsked(calls, 0, "tokens")).toMatch(/no page asked/);
        expect(pageThatAsked(calls, 7, "tokens")).toMatch(/no longer open/);
    });
});

describe("a shared host", () => {
    it("is made once for every frame of the user, and answers each page on its own channel", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const b = s.frame(hello("alice", "lock-b"));
        const pa = s.page("tokens");
        const pb = s.page("symbol");
        a.host.attach(pa.channel);
        b.host.attach(pb.channel);
        a.host.call(pa.channel, 7, "balances", "{}");
        b.host.call(pb.channel, 7, "price", "{}");
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().attached.map((c) => c.app)).toEqual(["tokens", "symbol"]);
        expect(pa.got).toEqual([{ kind: "reply", id: 7, ok: true, json: JSON.stringify({ method: "balances", args: "{}", app: "tokens" }) }]);
        expect(JSON.parse((pb.got[0] as { json: string }).json).app).toBe("symbol");
    });

    it("refuses a frame of another account, and one of another chain: one user on one network per host", async () => {
        const s = setup();
        s.frame(hello("alice", "lock-a"));
        const bob = s.frame(hello("bob", "lock-b"));
        const elsewhere = s.frame(hello("alice", "lock-c", "another-chain"));
        const pb = s.page("tokens");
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
        // (What each frame says of the transaction it signed: its id, which tells the two apart.)
        const a = s.frame(hello("alice", "lock-a"), async () => (signed.push("a"), { id: idOf(0xa) }));
        const b = s.frame(hello("alice", "lock-b"), async (r) => (signed.push(`b for its own page: ${r.channel === pb.channel}`), { id: idOf(0xb) }));
        const pa = s.page("tokens");
        const pb = s.page("tokens");
        a.host.attach(pa.channel);
        await turns();
        b.host.attach(pb.channel);
        await turns();
        expect(await s.fake().services.submit(request(s.hostChannel(1)))).toEqual({ id: idOf(0xb) });
        expect(signed).toEqual(["b for its own page: true"]);
    });

    it("does not re-route: the asking page's frame closed between the call and the submit, and the other frame of that app does not sign", async () => {
        const s = setup();
        const signed: string[] = [];
        const a = s.frame(hello("alice", "lock-a"), async () => (signed.push("a"), { id: idOf(0xa) }));
        const b = s.frame(hello("alice", "lock-b"), async () => (signed.push("b"), { id: idOf(0xb) }));
        a.host.attach(s.page("tokens").channel);
        await turns();
        b.host.attach(s.page("tokens").channel);
        await turns();
        const asked = s.hostChannel(1); // b's page asked
        s.gone.get("lock-b")!();
        await expect(s.fake().services.submit(request(asked))).rejects.toThrow(/the page of tokens that asked for this is gone/);
        expect(signed).toEqual([]);
    });

    it("does not sign for a page that was never attached", async () => {
        const s = setup();
        s.frame(hello("alice", "lock-a")).host.attach(s.page("tokens").channel);
        await turns();
        const stranger = channelOf({ app: "tokens", send: () => undefined });
        await expect(s.fake().services.submit(request(stranger))).rejects.toThrow(/is gone/);
    });

    it("carries what the transaction's actions answered, and the transaction's id, from the frame that signed to the host that asked, with the block, bytes as bytes; where the frame said none there is none", async () => {
        const s = setup();
        const answers = [Uint8Array.of(7, 0, 0, 0), new Uint8Array(0)];
        const id = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
        let says: Submitted = { id, block: 9, floor: 9, answers };
        const a = s.frame(hello("alice", "lock-a"), async () => says);
        a.host.attach(s.page("tokens").channel);
        await turns();
        expect(await s.fake().services.submit(request(s.hostChannel(0)))).toEqual({ id, block: 9, floor: 9, answers });
        says = { block: 10, floor: 10 };
        expect(await s.fake().services.submit(request(s.hostChannel(0)))).toEqual({ block: 10, floor: 10 });
    });

    it("carries a refusal to sign back as the failure it is", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"), async () => {
            throw new Error("chain: insufficient balance");
        });
        a.host.attach(s.page("tokens").channel);
        await turns();
        await expect(s.fake().services.submit(request(s.hostChannel(0)))).rejects.toThrow("chain: insufficient balance");
    });

    it("forgets a frame that is gone: its pages are detached and what it was signing has an unknown outcome", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"), () => new Promise(() => undefined));
        a.host.attach(s.page("tokens").channel);
        await turns();
        const pending = s.fake().services.submit(request(s.hostChannel(0)));
        await turns();
        s.gone.get("lock-a")!();
        await expect(pending).rejects.toThrow(/unknown-outcome/);
        await turns();
        expect(s.fake().detached.map((c) => c.app)).toEqual(["tokens"]);
    });

    it("detaches a page that closes and does not answer it afterwards", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const p = s.page("tokens");
        a.host.attach(p.channel);
        await turns();
        a.host.detach(p.channel);
        a.host.call(p.channel, 1, "balances", "{}");
        await turns();
        expect(s.fake().detached.length).toBe(1);
        expect(p.got).toEqual([]);
    });

    it("asks the key store for the token only when it has none: the first frame is asked, a second tab is not", async () => {
        const s = setup();
        let asked = 0;
        const read = async () => (++asked, "from-the-key-store");
        const a = s.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, read);
        const pa = s.page("tokens");
        a.host.attach(pa.channel);
        a.host.call(pa.channel, 1, "balances", "{}");
        await turns();
        // The call waited for the token, then was answered by the host made with it.
        expect(asked).toBe(1);
        expect(s.fake().services.token()).toBe("from-the-key-store");
        expect(pa.got.map((p) => p.kind)).toEqual(["reply"]);
        // A second tab of the same user: served with what the host holds.
        const b = s.frame({ ...hello("alice", "lock-b"), token: undefined }, undefined, read);
        const pb = s.page("tokens");
        b.host.attach(pb.channel);
        b.host.call(pb.channel, 1, "balances", "{}");
        await turns();
        expect(asked).toBe(1);
        expect(s.made()).toBe(1);
        expect(pb.got.map((p) => p.kind)).toEqual(["reply"]);
    });

    it("takes a different token when the node refuses the one it has, and is made again as it says", async () => {
        const s = setup();
        let asked = 0;
        const a = s.frame(hello("alice", "lock-a", "c", "old"), undefined, async () => (++asked, "new"));
        a.host.attach(s.page("tokens").channel);
        await turns();
        expect(s.fake().services.token()).toBe("old");
        s.fake().services.refused();
        // A second refusal a moment later does not ask again.
        s.fake().services.refused();
        await turns();
        expect(asked).toBe(1);
        expect(s.fake().services.token()).toBe("new");
        expect(s.fake().renewed()).toBe(1);
        s.tick(3000);
        await turns();
        expect(s.made()).toBe(1);
    });

    it("ends the session when the key store only has the refused token: the pages are told to sign in, once, and nothing is asked again in a storm", async () => {
        const s = setup();
        let asked = 0;
        const a = s.frame(hello("alice", "lock-a", "c", "retired"), undefined, async () => (++asked, "retired"));
        const pa = s.page("tokens");
        a.host.attach(pa.channel);
        await turns();
        for (let i = 0; i < 20; ++i) s.fake().services.refused();
        await turns();
        expect(asked).toBe(1);
        s.tick(3000);
        await turns();
        const states = pa.got.filter((p) => p.kind === "state") as Extract<Payload, { kind: "state" }>[];
        expect(states.length).toBe(1);
        expect(states[0].state).toMatchObject({ status: "stale", user: "", session: 0 });
        expect(states[0].state.reason).toMatch(/^signed-out: /);
        // A call now is answered at once, as not signed in; nothing is made and nothing asked.
        a.host.call(pa.channel, 9, "balances", "{}");
        await turns();
        expect(pa.got[pa.got.length - 1]).toMatchObject({ kind: "reply", id: 9, ok: false, source: "host" });
        expect(s.made()).toBe(1);
        expect(asked).toBe(1);
    });

    it("recovers without a reload: after the session ended, a frame that states another token starts a new host that serves every page still attached", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a", "c", "retired"), undefined, async () => "retired");
        const pa = s.page("tokens");
        a.host.attach(pa.channel);
        await turns();
        s.fake().services.refused();
        await turns();
        s.tick(3000);
        await turns();
        expect(s.made()).toBe(1);
        // The retired token stated again changes nothing.
        s.frame(hello("alice", "lock-b", "c", "retired"));
        await turns();
        expect(s.made()).toBe(1);
        // Somebody signed in again in another tab.
        const c = s.frame(hello("alice", "lock-c", "c", "fresh"));
        const pc = s.page("symbol");
        c.host.attach(pc.channel);
        await turns();
        expect(s.made()).toBe(2);
        expect(s.fake().services.token()).toBe("fresh");
        // The first tab's page is attached to the new host, with no reload.
        expect(s.fake().attached.map((x) => x.app).sort()).toEqual(["symbol", "tokens"]);
        a.host.call(pa.channel, 10, "balances", "{}");
        await turns();
        expect(pa.got[pa.got.length - 1]).toMatchObject({ kind: "reply", id: 10, ok: true });
    });

    it("answers the network's name on the channel of the page that asked, and says why not once the session is over", async () => {
        const s = setup();
        const f = s.frame(hello("alice", "f1"));
        const [a, b] = [s.page("tokens"), s.page("symbol")];
        f.host.attach(a.channel);
        f.host.attach(b.channel);
        f.host.networkName(b.channel, 4);
        await turns();
        expect(b.got.filter((p) => p.kind === "network-name")).toEqual([{ kind: "network-name", id: 4, ok: true, name: "net of symbol", block: 7 }]);
        expect(a.got.some((p) => p.kind === "network-name")).toBe(false);
        // A page that is not attached is not answered.
        f.host.networkName(s.page("nft").channel, 5);
        await turns();
        // The node refuses the token and no frame states another: the session is over.
        s.fake().services.refused();
        await turns();
        s.tick(3000);
        await turns();
        f.host.networkName(a.channel, 6);
        await turns();
        const last = a.got.filter((p) => p.kind === "network-name").pop();
        expect(last).toMatchObject({ kind: "network-name", id: 6, ok: false });
        expect((last as { message: string }).message).toMatch(/^signed-out:/);
    });
    it("a frame that JOINS a host has the host's token checked with the node: one given up elsewhere (a switch of account and back) is replaced from the key store, and the call waits for it", async () => {
        // (The node answers a request with a token that was given up AS NOBODY, not with a refusal: `refused` never comes.)
        const checked: string[] = [];
        let taken: boolean | undefined = true;
        const s = setup(async (hello, token) => (checked.push(`${hello.user} ${token}`), taken));
        let store = "first";
        const read = async () => store;
        const a = s.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, read);
        const pa = s.page("vserver");
        a.host.attach(pa.channel);
        await turns();
        // (The first frame brought the token itself: nothing to check.)
        expect(checked).toEqual([]);
        expect(s.fake().services.token()).toBe("first");
        // Alice is switched away from and back to: her token was given up, the key store has a new one, her host lived on.
        store = "second";
        taken = false;
        s.tick(60_000);
        const b = s.frame({ ...hello("alice", "lock-b"), token: undefined }, undefined, read);
        const pb = s.page("vserver");
        b.host.attach(pb.channel);
        b.host.call(pb.channel, 1, "fuel", "{}");
        await turns();
        expect(checked).toEqual(["alice first"]);
        expect(s.fake().services.token()).toBe("second");
        expect(s.fake().renewed()).toBe(1);
        // The call was made after the token was replaced, by the same host, and answered.
        expect(s.made()).toBe(1);
        expect(s.fake().order.filter((o) => o.startsWith("call"))).toEqual(["call fuel"]);
        expect(pb.got.filter((p) => p.kind === "reply").length).toBe(1);
        // (And the session did not end when the wait for a token ran out.)
        s.tick(3000);
        await turns();
        expect(pb.got.filter((p) => p.kind === "state" && p.state.user === "").length).toBe(0);
    });

    it("a token the node still takes, or a node that could not be asked, changes nothing; and it is asked at most once in five seconds", async () => {
        for (const word of [true, undefined]) {
            let asked = 0, read = 0;
            const s = setup(async () => (++asked, word));
            const renew = async () => (++read, "t1");
            s.frame({ ...hello("alice", "l1"), token: undefined }, undefined, renew);
            await turns();
            const pages = [1, 2, 3].map((n) => {
                const f = s.frame({ ...hello("alice", `l${n + 1}`), token: undefined }, undefined, renew);
                const p = s.page("tokens");
                f.host.attach(p.channel);
                f.host.call(p.channel, n, "balances", "{}");
                return p;
            });
            await turns();
            expect(asked).toBe(1);
            expect(read).toBe(1);
            expect(s.fake().renewed()).toBe(0);
            expect(pages.map((p) => p.got.filter((g) => g.kind === "reply").length)).toEqual([1, 1, 1]);
            s.tick(5000);
            s.frame({ ...hello("alice", "l9"), token: undefined }, undefined, renew);
            await turns();
            expect(asked).toBe(2);
        }
    });

    it("a token given up with nothing else in the key store ends the session: the pages are told to sign in, and the call that waited is not made with it", async () => {
        const s = setup(async () => false);
        const read = async () => "only";
        const a = s.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, read);
        a.host.attach(s.page("tokens").channel);
        await turns();
        const b = s.frame({ ...hello("alice", "lock-b"), token: undefined }, undefined, read);
        const pb = s.page("tokens");
        b.host.attach(pb.channel);
        b.host.call(pb.channel, 1, "balances", "{}");
        await turns();
        expect(pb.got.filter((p) => p.kind === "reply").length).toBe(0);
        s.tick(3000);
        await turns();
        // (The call never reached the host with the token nobody takes.)
        expect(s.fake().order.filter((o) => o.startsWith("call"))).toEqual([]);
        expect(pb.got.some((p) => p.kind === "state" && p.state.user === "" && /^signed-out: /.test(p.state.reason ?? ""))).toBe(true);
    });

    it("a page attached after the session ended asks the frames once more: an account switched back to, by a frame that never left, is served again without a hello", async () => {
        const s = setup();
        let store: string | undefined = "old";
        const a = s.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, async () => store);
        const pa = s.page("tokens");
        a.host.attach(pa.channel);
        await turns();
        s.tick(10_000);
        // Switched away from, on a network that gates: the node refuses the token and the key store has no other.
        store = undefined;
        s.fake().services.refused();
        await turns();
        s.tick(3000);
        await turns();
        expect(pa.got.some((p) => p.kind === "state" && p.state.user === "")).toBe(true);
        // Switched back to: the key store has a new token; the same frame attaches a page and calls.
        store = "new";
        s.tick(60_000);
        const pb = s.page("vserver");
        a.host.attach(pb.channel);
        a.host.call(pb.channel, 1, "fuel", "{}");
        await turns();
        expect(s.made()).toBe(2);
        expect(s.fake().services.token()).toBe("new");
        expect(pb.got.filter((p) => p.kind === "reply").length).toBe(1);
        expect(pb.got.some((p) => p.kind === "state" && p.state.user === "")).toBe(false);
        // Still nobody: the page is told so, after the wait.
        const t = setup();
        const none = t.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, async () => undefined);
        t.tick(3000);
        await turns();
        t.tick(60_000);
        const pc = t.page("tokens");
        none.host.attach(pc.channel);
        await turns();
        expect(pc.got.length).toBe(0);
        t.tick(3000);
        await turns();
        expect(pc.got.some((p) => p.kind === "state" && p.state.user === "")).toBe(true);
    });

    it("ends the session when no frame can state a token at all", async () => {
        const s = setup();
        const a = s.frame({ ...hello("alice", "lock-a"), token: undefined }, undefined, async () => undefined);
        const pa = s.page("tokens");
        a.host.attach(pa.channel);
        a.host.call(pa.channel, 1, "balances", "{}");
        await turns();
        expect(s.made()).toBe(0);
        s.tick(3000);
        await turns();
        expect(pa.got.map((p) => p.kind)).toEqual(["state", "reply"]);
        expect(pa.got[1]).toMatchObject({ ok: false, source: "host" });
    });
});

describe("the floor a frame states in its hello (the block of the user's transaction of a moment ago, from the record the signing frame wrote)", () => {
    const stating = (user: string, lock: string, floor: unknown) => ({ ...hello(user, lock), floor }) as Extract<ToHost, { t: "hello" }>;
    it("a host STARTED with it is told before it is given a page or a call: its first read is already held", async () => {
        const s = setup();
        const a = s.frame(stating("alice", "lock-a", 379));
        const p = s.page("profiles");
        a.host.attach(p.channel);
        a.host.call(p.channel, 1, "my_profile", "{}");
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().order).toEqual(["floor 379", "attach profiles", "call my_profile"]);
    });
    it("a hello that states none (no record, or an old one) tells the host nothing", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const p = s.page("profiles");
        a.host.attach(p.channel);
        a.host.call(p.channel, 1, "my_profile", "{}");
        await turns();
        expect(s.fake().order).toEqual(["attach profiles", "call my_profile"]);
    });
    it("a frame that JOINS a live host is served by that same host (it holds the floor of its own receipts already); a higher block the frame states is taken, a lower one is not", async () => {
        const s = setup();
        const a = s.frame(stating("alice", "lock-a", 379));
        const pa = s.page("profiles");
        a.host.attach(pa.channel);
        await turns();
        // A second tab, a moment later, with the same record: the same host, told nothing new.
        const b = s.frame(stating("alice", "lock-b", 379));
        const pb = s.page("profiles");
        b.host.attach(pb.channel);
        b.host.call(pb.channel, 1, "my_profile", "{}");
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().order).toEqual(["floor 379", "attach profiles", "attach profiles", "call my_profile"]);
        // A third whose record is of a later transaction (signed in a host of the frame's own, say), and one of an earlier.
        s.frame(stating("alice", "lock-c", 385));
        s.frame(stating("alice", "lock-d", 380));
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().order.filter((line) => line.startsWith("floor"))).toEqual(["floor 379", "floor 385"]);
    });
    it("what is not a block number is not taken: the host is told nothing", async () => {
        const s = setup();
        for (const [i, floor] of [0, -5, 1.5, NaN, Infinity, 2 ** 32, "379", null, {}, [379]].entries()) s.frame(stating("alice", `lock-${i}`, floor));
        const a = s.frame(hello("alice", "lock-z"));
        const p = s.page("profiles");
        a.host.attach(p.channel);
        await turns();
        expect(s.made()).toBe(1);
        expect(s.fake().order).toEqual(["attach profiles"]);
    });
    it("a frame of ANOTHER account is refused before its floor is looked at", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a"));
        const p = s.page("profiles");
        a.host.attach(p.channel);
        await turns();
        const b = s.frame(stating("bob", "lock-b", 999));
        await turns();
        expect(b.refused).toHaveLength(1);
        expect(s.fake().order).toEqual(["attach profiles"]);
    });
    it("the host made AGAIN after the session ended (somebody signed in again) is told it before anything else, too", async () => {
        const s = setup();
        const a = s.frame({ ...stating("alice", "lock-a", 379), token: "retired" }, undefined, async () => "retired");
        const pa = s.page("profiles");
        a.host.attach(pa.channel);
        await turns();
        s.fake().services.refused();
        await turns();
        s.tick(3000);
        await turns();
        expect(s.made()).toBe(1);
        s.frame({ ...hello("alice", "lock-c"), token: "fresh" });
        await turns();
        expect(s.made()).toBe(2);
        expect(s.fake().order).toEqual(["floor 379", "attach profiles"]);
    });
});

describe("a frame says what it sent its page itself (the legacy relay of the page's own service's events): that page view's floor", () => {
    it("reaches the host for that page, as a block number, before the call the page makes because of it", async () => {
        const s = setup();
        const frame = s.frame(hello("alice", "lock-a"));
        const wallet = s.page("tokens");
        const other = s.page("profiles");
        frame.host.attach(wallet.channel);
        frame.host.attach(other.channel);
        await turns();
        frame.host.pageSaw(wallet.channel, 50);
        frame.host.call(wallet.channel, 1, "groups", "{}");
        await turns();
        expect(s.fake().order).toEqual(["attach tokens", "attach profiles", "saw tokens 50", "call groups"]);
    });
    it("anything but a block number, and a page the frame does not have, is nothing", async () => {
        const s = setup();
        const frame = s.frame(hello("alice", "lock-a"));
        const wallet = s.page("tokens");
        frame.host.attach(wallet.channel);
        await turns();
        for (const block of [0, -1, 1.5, NaN, 2 ** 32, "50" as unknown as number]) frame.host.pageSaw(wallet.channel, block);
        frame.host.pageSaw(s.page("tokens").channel, 50);
        await turns();
        expect(s.fake().order).toEqual(["attach tokens"]);
    });
});

describe("a call the frame says only reads (frame.ts `onlyReads`; host.ts `ClientHost.call`): the word crosses to the shared host with the call", () => {
    /** A frame with one page attached, and what the host behind the port was handed for each call and live query. */
    const withPage = async () => {
        const s = setup();
        const frame = s.frame(hello("alice", "lock-a"));
        const page = s.page("shop");
        frame.host.attach(page.channel);
        // (Until the host behind the port is made and has the page: waited for, not timed.)
        await vi.waitFor(() => expect(s.made() && s.fake().attached.length).toBe(1));
        const calls: { method: string; reads: unknown }[] = [];
        const lives: { id: number; reads: unknown }[] = [];
        const host = s.fake().host as unknown as { call(...given: unknown[]): void; live(...given: unknown[]): void };
        host.call = (_channel, _id, method, _args, _beside, reads) => void calls.push({ method: method as string, reads });
        host.live = (_channel, id, _query, reads) => void lives.push({ id: id as number, reads });
        return { frame, page, calls, lives };
    };
    it("a call: handed to the host as one that only reads when the frame said so, and with no word when it did not", async () => {
        const { frame, page, calls } = await withPage();
        frame.host.call(page.channel, 1, "badge", "{}", undefined, true);
        frame.host.call(page.channel, 2, "add", "{}");
        frame.host.call(page.channel, 3, "badge", "{}", undefined, true);
        await vi.waitFor(() =>
            expect(calls).toEqual([
                { method: "badge", reads: true },
                { method: "add", reads: undefined },
                { method: "badge", reads: true },
            ]),
        );
    });
    it("a live query: the same", async () => {
        const { frame, page, lives } = await withPage();
        frame.host.live(page.channel, 1, new Uint8Array([1]), true);
        frame.host.live(page.channel, 2, new Uint8Array([1]));
        await vi.waitFor(() =>
            expect(lives).toEqual([
                { id: 1, reads: true },
                { id: 2, reads: undefined },
            ]),
        );
    });
});

describe("a channel that shows one stored action (host.ts `Channel.ticket`): the frame's word for it crosses to the shared host with the channel", () => {
    /** A frame that attaches a channel of `shop` for each of `said`, and then a page the dock carries; the shared host's channels once that page is there. */
    const attached = async (said: Partial<Channel>[]) => {
        const s = setup();
        const frame = s.frame(hello("alice", "lock-a"));
        for (const more of [...said, { shell: "home", page: true }]) frame.host.attach(channelOf({ app: "shop", send: () => undefined, ...more }));
        // (Until the host behind the port is made and has the page, which was attached last: waited for, not timed.)
        await vi.waitFor(() => expect(s.made() && s.fake().attached.some((c) => c.page === true)).toBe(true));
        return s.fake().attached.map((c) => ({ app: c.app, shell: c.shell, page: c.page, ticket: c.ticket, session: c.session }));
    };
    const carried = { app: "shop", shell: "home", page: true, ticket: undefined, session: undefined };
    it("with the dock's mark, the host's channel has the ticket's number, whole, and the number of the host the ticket was said on, and is no page", async () => {
        expect(await attached([{ shell: "home", ticket: 7n, session: 31 }, { shell: "home", ticket: 18446744073709551615n, session: Number.MAX_SAFE_INTEGER }])).toEqual([
            { app: "shop", shell: "home", page: undefined, ticket: 7n, session: 31 },
            { app: "shop", shell: "home", page: undefined, ticket: 18446744073709551615n, session: Number.MAX_SAFE_INTEGER },
            carried,
        ]);
    });
    it("without the dock's mark, or with a number that is no ticket's, NO CHANNEL IS MADE: not one that shows, and not a page's", async () => {
        expect(await attached([{ ticket: 7n, session: 31 }, { shell: "home", ticket: 0n, session: 31 }, { shell: "home", ticket: 18446744073709551616n, session: 31 }])).toEqual([carried]);
    });
    it("with a page's mark beside the ticket, NO CHANNEL IS MADE either, with the dock's mark or without it: not one that shows, and not a page's", async () => {
        expect(await attached([{ shell: "home", page: true, ticket: 7n, session: 31 }, { page: true, ticket: 7n, session: 31 }])).toEqual([carried]);
    });
    it("with a ticket and NO SESSION, or with what is no host's number, NO CHANNEL IS MADE either: not one that shows, and not a page's", async () => {
        expect(await attached([undefined, 0, -3, 1.5, 2 ** 53, "31"].map((session) => ({ shell: "home", ticket: 7n, session: session as number | undefined })))).toEqual([carried]);
    });

    it("A HOST MADE WHILE SUCH A CHANNEL IS HERE IS NOT GIVEN IT: the session ended, somebody signed in again, and the host made then has the pages and not the channel that shows, which is told that its session ended", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a", "c", "retired"), undefined, async () => "retired");
        const [page, shows] = [s.page("shop"), s.page("shop")];
        const showing = { ...shows.channel, shell: "home", ticket: 7n, session: 31 };
        a.host.attach({ ...page.channel, shell: "home", page: true });
        a.host.attach(showing);
        await turns();
        const first = s.fake().attached.map((c) => c.ticket);
        // (The node refuses the token and the key store has no other: the session is over, and every channel is told.)
        s.fake().services.refused();
        await turns();
        s.tick(3000);
        await turns();
        // Somebody signed in again in another tab: a host is made again.
        s.frame(hello("alice", "lock-c", "c", "fresh"));
        await turns();
        const reasons = (got: Payload[]) => got.flatMap((p) => (p.kind === "state" ? [p.state.reason.replace(/^(signed-out): .*/, "$1")] : []));
        expect([s.made(), first, s.fake().attached.map((c) => ({ page: c.page, ticket: c.ticket })), reasons(page.got), reasons(shows.got)]).toEqual([
            2,
            [undefined, 7n],
            [{ page: true, ticket: undefined }],
            ["signed-out"],
            ["signed-out", "the session ended"],
        ]);
        expect(shows.got[shows.got.length - 1]).toEqual({ kind: "state", state: { status: "stale", reason: "the session ended", user: "", service: "shop", session: 0 } });
    });

    it("SUCH A CHANNEL THAT IS STILL HERE WHEN A SECOND HOST IS MADE is told NOTHING AFTER ITS SESSION ENDED: not `signed-out` when the session is over again (the page beside it is), and nothing when the next host is made", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "lock-a", "c", "retired"), undefined, async () => "retired");
        const [page, shows] = [s.page("shop"), s.page("shop")];
        a.host.attach({ ...page.channel, shell: "home", page: true });
        a.host.attach({ ...shows.channel, shell: "home", ticket: 7n, session: 31 });
        await turns();
        // Twice over: the node refuses the token, no frame has another, the session is over; then somebody signs in again and a host is made.
        for (const [lock, token] of [["lock-c", "fresh"], ["lock-d", "newer"]]) {
            s.tick(5000);
            s.fake().services.refused();
            await turns();
            s.tick(3000);
            await turns();
            s.frame(hello("alice", lock, "c", token));
            await turns();
        }
        /** EVERYTHING a channel was sent, in turn: a state by its reason, anything else by its kind. */
        const sent = (got: Payload[]) => got.map((p) => (p.kind === "state" ? p.state.reason.replace(/^(signed-out): .*/, "$1") : p.kind));
        expect([s.made(), sent(shows.got), sent(page.got)]).toEqual([3, ["signed-out", "the session ended"], ["signed-out", "signed-out"]]);
    });
});
