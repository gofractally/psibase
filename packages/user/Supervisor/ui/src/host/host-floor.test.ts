// @vitest-environment node
// THE FLOOR OF A PAGE VIEW (gofractally/psibase#2425; floor.ts, host.ts):
// the block every request the host makes for a page carries as
// `Psibase-At-Least-Block`, what raises it, and what the host does with an
// answer below it. The node is PLAYED: one that does not know the header
// (it answers at once from its head, as every node did before #2425) and one
// that honours it as the issue says (it parks the request until the block
// is published or its wait runs out, and says `Psibase-Waited`).
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import type { SocketLike } from "./events";
import { ASK_AGAIN, NEAR_BLOCKS, REREAD_EVERY_MS, askAgain, judge, wanted } from "./floor";
import { FLOOR_STATED_MS } from "./floor-record";
import { type Channel, ClientHost, type HostDeps, type Payload, type Stamped, type SubmitRequest, type Submitted, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { appliedOf, handedOut } from "../test/handed-out";
import { channelOf } from "../test/named";

const turns = async (n = 6) => {
    for (let i = 0; i < n; ++i) await new Promise((r) => setTimeout(r, 0));
};
const text = (s: string) => new TextEncoder().encode(s);
const request = { content_type: "application/graphql", body: toHex(text("{ groups }")) };
const CHAIN = "c0ffee";

/**
 * The played node. Its state is one number per block ("groups as of block
 * N"), so that an answer's body says which block it was read at.
 *   - `honours` false: it does not know the header. Every query is answered
 *     at once from the published head.
 *   - `honours` true: the contract of #2425. Head at N or above: at once,
 *     no `Psibase-Waited`. Head below N by 3 or fewer, and a session:
 *     PARKED, answered when N is published (`publish`) or when its wait
 *     runs out (`waitRunsOut`), with `Psibase-Waited`. No session, or N
 *     more than 3 above the head: at once.
 */
const playedNode = (head: number, honours: boolean, session = true) => {
    const asked: { app: string; atLeast: number }[] = [];
    let parked: { atLeast: number; answer(waited: number): void }[] = [];
    const node = {
        head,
        asked,
        parkedNow: () => parked.length,
        answerAt: (block: number): Stamped => ({ body: text(`groups as of block ${block}`), block, id: "" }),
        publish(block: number) {
            node.head = block;
            const ready = parked.filter((p) => p.atLeast <= block);
            parked = parked.filter((p) => p.atLeast > block);
            ready.forEach((p) => p.answer(400));
        },
        waitRunsOut() {
            const all = parked;
            parked = [];
            all.forEach((p) => p.answer(1500));
        },
        read(app: string, atLeast: number | undefined): Promise<Stamped> {
            const n = atLeast ?? 0;
            asked.push({ app, atLeast: n });
            if (!honours || !session || n <= node.head || n > node.head + 3) return Promise.resolve(node.answerAt(node.head));
            return new Promise((resolve) => parked.push({ atLeast: n, answer: (waited) => resolve({ ...node.answerAt(node.head), waited }) }));
        },
    };
    return node;
};

type Fake = SocketLike & { sent: unknown[] };

const made = (node: ReturnType<typeof playedNode>, user = "alice", submitted: Submitted = { block: 0 }) => {
    const waits: number[] = [];
    const logs: string[] = [];
    const replies: { id: number; method: string; value: any }[] = [];
    const sockets: Fake[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const clock = { now: 1_000_000, chain: CHAIN, headStamps: 0 };
    /** `hold`: a pause does not end until the test lets it (`release`): the node's block is published meanwhile. */
    const pauses = { hold: false, held: [] as (() => void)[] };
    const release = () => pauses.held.splice(0).forEach((run) => run());
    const host = new ClientHost({
        user,
        chain: CHAIN,
        token: () => (user ? "the-token" : undefined),
        session: 1,
        subscribed: memorySubscribed(),
        broker: () => new Promise(() => undefined),
        loadPlugin: () => new Promise(() => undefined),
        read: (app: string, _type: string, _body: Uint8Array, atLeast?: number) => node.read(app, atLeast),
        stamped: (app: string, _type: string, _body: Uint8Array, atLeast?: number) =>
            node.read(app, atLeast).then((a) => ({ ...a, body: text(JSON.stringify({ data: { networkName: "net" } })) })),
        query: async () => {
            throw new Error("a plugin's read is not made unstamped");
        },
        submit: async (_request: SubmitRequest) => submitted,
        headStamp: async (chain?: (id: string) => void) => (++clock.headStamps, chain?.(clock.chain), node.head),
        enteredAs: async () => user,
        socket: {
            codec: { pack: (r: unknown) => r, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as unknown[], close: () => undefined } as unknown as Fake;
                fake.send = (data: unknown) => void fake.sent.push(data);
                sockets.push(fake);
                return fake;
            },
        },
        now: () => clock.now,
        // (No time passes by itself: what is waited is counted, and run a turn later.)
        setTimeout: (run: () => void, ms: number) => (waits.push(ms), pauses.hold && ms === ASK_AGAIN.ms ? pauses.held.push(run) : setTimeout(run, 0)),
        clearTimeout: () => undefined,
        log: (line: string) => void logs.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
    };
    inner.answer = (id, method, json) => void replies.push({ id, method, value: JSON.parse(json) });
    // (A transaction that was applied is answered by one packed `Applied`: noted as `applied`, with the members the record has.)
    inner.applied = (id, packed) => void replies.push({ id, method: "applied", value: appliedOf(packed) });
    let last = 100;
    // (A transaction is handed over as the broker hands one out, one packed record: ../test/handed-out.ts writes it from the arguments.)
    const call = (method: string, args: unknown, app = "tokens", root = 0) => {
        const id = ++last;
        inner.hostCall(handedOut({ id, from: app, app, origin: app, root, own: root !== 0, notification: false, confirm: false, method, json: JSON.stringify(args) }));
        return id;
    };
    const answerTo = async (id: number) => {
        for (let i = 0; i < 100 && !replies.some((a) => a.id === id && a.method !== "next"); ++i) await turns(1);
        return replies.find((a) => a.id === id && a.method !== "next");
    };
    /** A page view of `app`: what a page load attaches. With `shows`: the channel of a frame that shows one stored action of it, as the dock names it on this host. */
    const page = (app: string, shows: Partial<Channel> = {}) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, ...shows, send: (p) => void got.push(p) });
        host.attach(channel);
        return { channel, got };
    };
    /** The plugin of `app` subscribes; the socket is opened and answers at `block`. Gives the call's id and the subscription's number. */
    let subs = 0;
    const subscribe = async (app: string, block: number) => {
        const id = call("subscribe", { request }, app);
        const sub = ++subs;
        const socket = sockets[sockets.length - 1];
        if (subs === 1) socket.onopen!({});
        say({ type: "result", sub, block, status: 200, body: text("snapshot") });
        await turns(1);
        return { id, sub };
    };
    /** The node says something on the socket. */
    const say = (message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        sockets[sockets.length - 1].onmessage!({ data });
    };
    /** The node delivers `sub`'s events of `block` (as a node does when a transaction is applied: before the block is its head). */
    const event = (sub: number, block: number, bodies = [text("escrowChanged")]) => say({ type: "events", sub, block, bodies });
    const body = (reply: { value: any } | undefined) => new TextDecoder().decode(Uint8Array.from((reply!.value.body as string).match(/../g)!.map((b) => parseInt(b, 16))));
    return { pauses, release, host, inner, call, answerTo, page, subscribe, event, say, replies, waits, logs, sockets, clock, body, askedAgain: () => waits.filter((ms) => ms === ASK_AGAIN.ms).length };
};

describe("the rule (floor.ts)", () => {
    it("an answer at or above the floor is used; so is one with no stamp, and any answer where there is no floor", () => {
        expect(judge(50, 50)).toBe("use");
        expect(judge(50, 51)).toBe("use");
        expect(judge(50, 0)).toBe("use");
        expect(judge(0, 7)).toBe("use");
    });
    it(`an answer 1 to ${NEAR_BLOCKS} blocks below the floor is asked for again; one further below drops the floor`, () => {
        expect(NEAR_BLOCKS).toBe(3);
        expect(judge(50, 49)).toBe("again");
        expect(judge(50, 47)).toBe("again");
        expect(judge(50, 46)).toBe("far");
        expect(judge(50, 1)).toBe("far");
    });
    it("asking again is bounded: 3 more asks 350 ms apart after an answer the node did not wait for, 1 more at once after one it parked", () => {
        expect(ASK_AGAIN).toEqual({ times: 3, ms: 350, afterWait: 1 });
        expect([0, 1, 2, 3].map((asked) => askAgain(asked, false))).toEqual([350, 350, 350, undefined]);
        expect([0, 1].map((asked) => askAgain(asked, true))).toEqual([0, undefined]);
    });
    it("a plugin's own block counts beside the host's floor only while the node can be waited for it", () => {
        expect(wanted(40, 50, 49)).toBe(50);
        expect(wanted(40, 50, 47)).toBe(50);
        // More than 3 above what the node answers: not the host's knowledge of the chain; the host's floor alone is judged.
        expect(wanted(40, 50, 46)).toBe(40);
        expect(wanted(0, 9000, 46)).toBe(0);
        expect(wanted(60, 50, 46)).toBe(60);
    });
});

describe("a floor per page view", () => {
    it("a new page view has no floor: its first read names no block and takes the node's head; the next read names that head", async () => {
        const node = playedNode(41, false);
        const h = made(node);
        h.page("tokens");
        expect(h.body(await h.answerTo(h.call("read", { request })))).toBe("groups as of block 41");
        await h.answerTo(h.call("query", { request }));
        expect(node.asked).toEqual([
            { app: "tokens", atLeast: 0 },
            { app: "tokens", atLeast: 41 },
        ]);
        expect(h.waits).toEqual([]);
    });
    it("it rises with the stamp of every answer (a read never goes back), and is each page view's own", async () => {
        const node = playedNode(41, false);
        const h = made(node);
        h.page("tokens");
        await h.answerTo(h.call("read", { request }));
        node.head = 45;
        await h.answerTo(h.call("read", { request }));
        // Another app's page, opened now, in the same host: it was shown nothing yet.
        h.page("profiles");
        await h.answerTo(h.call("read", { request }, "profiles"));
        await h.answerTo(h.call("read", { request }));
        expect(node.asked.map((a) => `${a.app} ${a.atLeast}`)).toEqual(["tokens 0", "tokens 41", "profiles 0", "tokens 45"]);
    });
    it("it ends with the page view: the host outlives a page, the floor does not (a reload takes the node's head)", async () => {
        const node = playedNode(41, false);
        const h = made(node);
        const first = h.page("tokens");
        await h.answerTo(h.call("read", { request }));
        // The page is reloaded; the node behind the name is now one that is behind (or the chain was made again).
        h.host.detach(first.channel);
        node.head = 12;
        h.page("tokens");
        expect(h.body(await h.answerTo(h.call("read", { request })))).toBe("groups as of block 12");
        expect(node.asked[1]).toEqual({ app: "tokens", atLeast: 0 });
        expect(h.waits).toEqual([]);
    });
    it("it rises with the block of an event delivered while the page is open, for every page open then, and not for one opened after", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        h.page("tokens");
        h.page("exchange");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        h.page("profiles");
        await h.answerTo(h.call("read", { request }));
        await h.answerTo(h.call("read", { request }, "exchange"));
        await h.answerTo(h.call("read", { request }, "profiles"));
        expect(node.asked.map((a) => `${a.app} ${a.atLeast}`)).toEqual(["tokens 50", "exchange 50", "profiles 0"]);
    });
    it("a block's notice with no event of the service in it raises nothing", async () => {
        const node = playedNode(49, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50, []);
        await h.answerTo(h.call("read", { request }));
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 49 }]);
    });
    it("it rises with the block the user's own transaction is in: for the pages open, for a page opened in the next moments, and no longer after that", async () => {
        const node = playedNode(60, false);
        const h = made(node, "alice", { block: 60 });
        const wallet = h.page("tokens");
        h.inner.open.set(7, { channel: wallet.channel, id: 1 });
        await h.answerTo(h.call("submit", { actions: [{ service: "tokens", method: "credit", data: "0102" }] }, "tokens", 7));
        await h.answerTo(h.call("read", { request }));
        // The user goes to another app right after: that page's first read is not below the write.
        h.page("exchange");
        await h.answerTo(h.call("read", { request }, "exchange"));
        // A page opened long after takes the node's head.
        h.clock.now += FLOOR_STATED_MS;
        h.page("profiles");
        await h.answerTo(h.call("read", { request }, "profiles"));
        expect(node.asked.map((a) => `${a.app} ${a.atLeast}`)).toEqual(["tokens 60", "exchange 60", "profiles 0"]);
    });
    it("it rises with what the page's frame says it sent the page itself (the legacy relay of the page's own service's events): that page's alone", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        const wallet = h.page("tokens");
        h.page("exchange");
        // The page's live wallet heard an event of block 50 from the frame's own socket, before this host's socket said it.
        h.host.pageSaw(wallet.channel, 50);
        await h.answerTo(h.call("query", { request }));
        await h.answerTo(h.call("query", { request }, "exchange"));
        expect(node.asked.map((a) => `${a.app} ${a.atLeast}`)).toEqual(["tokens 50", "exchange 0"]);
    });
    it("a read a plugin makes for another app's page carries that page's floor (the page whose call is at the root)", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        const shop = h.page("exchange");
        await h.answerTo(h.call("read", { request }, "exchange"));
        h.inner.open.set(9, { channel: shop.channel, id: 1 });
        await h.answerTo(h.call("read", { request }, "tokens", 9));
        expect(node.asked[1]).toEqual({ app: "tokens", atLeast: 50 });
    });
    it("the host's own question for a page (the network's name) carries that page's floor and raises it", async () => {
        const node = playedNode(41, false);
        const h = made(node);
        const wallet = h.page("tokens");
        await h.answerTo(h.call("read", { request }));
        node.head = 44;
        h.host.networkName(wallet.channel, 1);
        await turns();
        await h.answerTo(h.call("read", { request }));
        expect(node.asked.map((a) => `${a.app} ${a.atLeast}`)).toEqual(["tokens 0", "branding 41", "tokens 44"]);
        expect(wallet.got.find((p) => p.kind === "network-name")).toMatchObject({ ok: true, name: "net", block: 44 });
    });
    it("A CHANNEL THAT SHOWS ONE STORED ACTION has a floor as a page view has, with no page of its app open: it rises with an answer used for its app, with the block of an event delivered, and with the block the user's own transaction is in", async () => {
        const node = playedNode(49, false);
        const h = made(node, "alice", { block: 60 });
        const wallet = h.page("tokens");
        h.page("exchange", { shell: "home", ticket: 7n, session: 1 });
        // Its app's subscription is answered as of block 49: what its app's plugin reads next is not below that.
        const { sub } = await h.subscribe("exchange", 49);
        await h.answerTo(h.call("read", { request }, "exchange"));
        // An event of block 50 is delivered, and the node publishes that block.
        h.event(sub, 50);
        node.head = 50;
        await h.answerTo(h.call("read", { request }, "exchange"));
        // The user's own transaction, made in another app's page, is in block 60. Long after, only the floors hold that.
        h.inner.open.set(7, { channel: wallet.channel, id: 1 });
        await h.answerTo(h.call("submit", { actions: [{ service: "tokens", method: "credit", data: "0102" }] }, "tokens", 7));
        h.clock.now += FLOOR_STATED_MS;
        node.head = 60;
        await h.answerTo(h.call("read", { request }, "exchange"));
        expect(node.asked.flatMap((a) => (a.app === "exchange" ? [a.atLeast] : []))).toEqual([49, 50, 60]);
    });
});

describe("THE WALLET'S CASE: an event of block N reaches the page while the node's head is N-1", () => {
    it("a node that does not know the header: the read the event causes is answered at N-1, kept from the plugin, asked again, and answered at N: the list updates with no reload", async () => {
        const node = playedNode(49, false);
        const h = made(node);
        h.pauses.hold = true;
        const wallet = h.page("tokens");
        const { id, sub } = await h.subscribe("tokens", 49);
        // Another account's transaction is applied in block 50: its event is sent now. The head is still 49.
        h.event(sub, 50);
        expect(h.replies.filter((r) => r.id === id).pop()).toMatchObject({ method: "next", value: { block: 50, answer: null } });
        // The plugin tells its view, the view asks for the groups again, the plugin reads (a plain `query`: no block of its own).
        const read = h.call("query", { request });
        await turns();
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 50 }]);
        // Answered as of 49: NOT given to the plugin (what the page shows is kept).
        expect(h.replies.some((r) => r.id === read)).toBe(false);
        // The block is published; the next ask is answered at 50 and that is what the plugin gets.
        node.publish(50);
        h.release();
        const got = await h.answerTo(read);
        expect(new TextDecoder().decode(Uint8Array.from((got!.value as string).match(/../g)!.map((b) => parseInt(b, 16))))).toBe("groups as of block 50");
        expect(node.asked.map((a) => a.atLeast)).toEqual([50, 50]);
        expect(h.askedAgain()).toBe(1);
        // Nothing told the page to reload or that anything was lost.
        expect(wallet.got.filter((p) => p.kind === "state" && p.state.status === "stale")).toEqual([]);
    });
    it("a node that honours the header: ONE request, parked until block N is published, answered at N with `Psibase-Waited`; nothing is asked again", async () => {
        const node = playedNode(49, true);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        const read = h.call("read", { request });
        await turns();
        expect(node.parkedNow()).toBe(1);
        expect(h.replies.some((r) => r.id === read)).toBe(false);
        node.publish(50);
        const got = await h.answerTo(read);
        expect(h.body(got)).toBe("groups as of block 50");
        expect(got!.value.block).toEqual({ number: 50, id: "" });
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 50 }]);
        expect(h.waits).toEqual([]);
    });
    it("`read_at` with the event's block (what the wallet's `groups` was changed to in 241f08fe1) behaves the same: the host's floor already says it", async () => {
        const node = playedNode(49, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        h.pauses.hold = true;
        const read = h.call("read_at", { request, at_least: 50 });
        await turns();
        node.publish(50);
        h.release();
        expect(h.body(await h.answerTo(read))).toBe("groups as of block 50");
        expect(node.asked.map((a) => a.atLeast)).toEqual([50, 50]);
    });
});

describe("an answer below the floor", () => {
    it("a node that does not know the header and does not get there: asked 3 more times, then the answer is given as it is and the floor comes down, so the next read does not wait", async () => {
        const node = playedNode(49, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        // Block 50 was never finished (its producer failed): the event was of a block that does not come.
        h.event(sub, 50);
        const got = await h.answerTo(h.call("read", { request }));
        expect(h.body(got)).toBe("groups as of block 49");
        expect(got!.value.block.number).toBe(49);
        expect(node.asked).toHaveLength(1 + ASK_AGAIN.times);
        expect(h.askedAgain()).toBe(ASK_AGAIN.times);
        // THE PAGE IS NOT LOCKED OUT: the next read is one request, for the block the node has.
        await h.answerTo(h.call("read", { request }));
        expect(node.asked).toHaveLength(2 + ASK_AGAIN.times);
        expect(node.asked[node.asked.length - 1].atLeast).toBe(49);
        expect(h.askedAgain()).toBe(ASK_AGAIN.times);
    });
    it("a node that honours the header and whose wait runs out: its answer says it waited and is short; asked ONCE more, at once; then taken as it is", async () => {
        const node = playedNode(49, true);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        const read = h.call("read", { request });
        await turns();
        node.waitRunsOut();
        await turns();
        expect(node.asked).toHaveLength(2);
        expect(h.replies.some((r) => r.id === read)).toBe(false);
        node.waitRunsOut();
        const got = await h.answerTo(read);
        expect(got!.value.block.number).toBe(49);
        expect(node.asked).toHaveLength(2);
        // (The node's own wait was the pause: the client added none.)
        expect(h.waits).toEqual([]);
    });
    it("no session: a node that honours the header does not park the request; the answer comes at once, is short, and is asked for again as from a node that ignores the header", async () => {
        const node = playedNode(49, true, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        h.pauses.hold = true;
        const read = h.call("read", { request });
        await turns(2);
        expect(node.parkedNow()).toBe(0);
        node.publish(50);
        h.release();
        expect(h.body(await h.answerTo(read))).toBe("groups as of block 50");
        expect(h.askedAgain()).toBeGreaterThan(0);
    });
    it("FAR below (more than 3 blocks): the floor is dropped, the answer is taken, and the plugins are told to read again (their subscription ends with the kind `reset`)", async () => {
        const node = playedNode(900, false);
        const h = made(node);
        h.page("tokens");
        const { id, sub } = await h.subscribe("tokens", 900);
        h.event(sub, 901);
        // The chain the page knew is gone: the node now answers from block 12.
        node.head = 12;
        const got = await h.answerTo(h.call("read", { request }));
        expect(h.body(got)).toBe("groups as of block 12");
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 901 }]);
        expect(h.waits).toEqual([]);
        const ended = h.replies.find((r) => r.id === id && r.method === "error");
        expect(String(ended?.value)).toMatch(/^reset: /);
        // The floor is now what was answered: the next read asks for 12, and is used.
        await h.answerTo(h.call("read", { request }));
        expect(node.asked[1]).toEqual({ app: "tokens", atLeast: 12 });
    });
    it(`two nodes far apart answering in turn do not make a loop: the plugins are told to read again at most once in ${REREAD_EVERY_MS / 1000} s; every answer is still taken`, async () => {
        const node = playedNode(900, false);
        const h = made(node);
        h.page("tokens");
        await h.subscribe("tokens", 900);
        const resets = () => h.replies.filter((r) => r.method === "error" && String(r.value).startsWith("reset: ")).length;
        for (const head of [12, 900, 12, 900, 12]) {
            node.head = head;
            const got = await h.answerTo(h.call("read", { request }));
            expect(got!.value.block.number).toBe(head);
            // (The plugin subscribes again when it is told, as a plugin does.)
            if (resets() && h.replies.filter((r) => r.method === "next").length < 2) await h.subscribe("tokens", head);
        }
        expect(resets()).toBe(1);
        expect(h.waits).toEqual([]);
    });
    it("a plugin's own block far above what the node has (its own mistake, or a number it kept from another chain) holds nothing and drops nothing", async () => {
        const node = playedNode(49, false);
        const h = made(node);
        h.page("tokens");
        const { id } = await h.subscribe("tokens", 49);
        const got = await h.answerTo(h.call("read_at", { request, at_least: 9000 }));
        expect(got!.value.block.number).toBe(49);
        expect(node.asked).toHaveLength(1);
        expect(h.replies.some((r) => r.id === id && r.method === "error")).toBe(false);
    });
    it("a node that says no block at all (no stamp): taken as it is", async () => {
        const node = playedNode(49, false);
        node.answerAt = () => ({ body: text("unstamped"), block: 0 });
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        expect(h.body(await h.answerTo(h.call("read", { request })))).toBe("unstamped");
        expect(node.asked).toHaveLength(1);
    });
});

describe("the floor is dropped", () => {
    it("on the event socket's reset notice: the next read names no block and its answer is taken, also of a lower block", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        h.page("tokens");
        const { id, sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        h.say({ type: "reset", block: 48 });
        // (The socket itself ends the subscription for it, as before.)
        expect(String(h.replies.find((r) => r.id === id && r.method === "error")?.value)).toMatch(/^reset: /);
        node.head = 48;
        const got = await h.answerTo(h.call("read", { request }));
        expect(got!.value.block.number).toBe(48);
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 0 }]);
        expect(h.waits.filter((ms) => ms === ASK_AGAIN.ms)).toEqual([]);
    });
    it("on a change of chain id, learned when the socket's connection was lost and speaks again", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        // The first connection did not ask for the chain's id.
        expect(h.clock.headStamps).toBe(0);
        // The node is restarted with another chain: the connection drops and is made again.
        h.sockets[0].onclose!({ code: 1006 });
        h.clock.chain = "decaf0";
        node.head = 3;
        await turns();
        const again = h.sockets[h.sockets.length - 1];
        expect(again).not.toBe(h.sockets[0]);
        again.onopen!({});
        h.say({ type: "subscribed" });
        await turns();
        expect(h.clock.headStamps).toBe(1);
        expect(h.logs.some((line) => line.startsWith("the floor is dropped: the node's chain is decaf0"))).toBe(true);
        const got = await h.answerTo(h.call("read", { request }));
        expect(got!.value.block.number).toBe(3);
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 0 }]);
    });
    it("the same chain id after a reconnect drops nothing", async () => {
        const node = playedNode(50, false);
        const h = made(node);
        h.page("tokens");
        const { sub } = await h.subscribe("tokens", 49);
        h.event(sub, 50);
        h.sockets[0].onclose!({ code: 1006 });
        await turns();
        h.sockets[h.sockets.length - 1].onopen!({});
        h.say({ type: "subscribed" });
        await turns();
        await h.answerTo(h.call("read", { request }));
        expect(node.asked).toEqual([{ app: "tokens", atLeast: 50 }]);
    });
});
