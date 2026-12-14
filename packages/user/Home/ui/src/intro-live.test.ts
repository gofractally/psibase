// The introducer (the node-local service x-intro, packages/local/XIntro) on a RUNNING node, over real sockets.
// Skipped unless INTRO_LIVE is set:
//
//   INTRO_LIVE=http://psichat.localhost:8380 INTRO_TOKENS='{"introa":"<token>","introb":"…",…}' yarn vitest run src/intro-live.test.ts
//
// (~/agents/app/forum-build/chat/intro-build/service-test.sh makes the accounts and their tokens and runs it.)
// The accounts: introa … introf, six that are nobody's. Each test spends from its own accounts' allowance.
// @vitest-environment node
import { describe, expect, it } from "vitest";

import { introCodec } from "./intro-codec";
import { type Message, type Request, KIND, MAX_BLOB } from "./intro-wire";

const live = process.env.INTRO_LIVE;
const tokens: Record<string, string> = JSON.parse(process.env.INTRO_TOKENS ?? "{}");
const root = live ? new URL(live) : new URL("http://none.invalid");
const http = `${root.protocol}//x-intro.${root.host}`;
const ws = `${root.protocol === "https:" ? "wss:" : "ws:"}//x-intro.${root.host}`;

const ticket = async (account: string) => {
    const reply = await fetch(`${http}/ticket`, { method: "POST", headers: { Authorization: `Bearer ${tokens[account]}` } });
    expect(reply.status).toBe(200);
    return ((await reply.json()) as { ticket: string }).ticket;
};

type Peer = { socket: WebSocket; got: Message[]; sent: number; received: number; say(request: Request): number; next(match: (m: Message) => boolean, ms?: number): Promise<Message | undefined>; closed: Promise<void>; close(): void };

const open = (url: string): Promise<Peer | undefined> =>
    new Promise((resolve) => {
        const socket = new WebSocket(url);
        socket.binaryType = "arraybuffer";
        const got: Message[] = [];
        const waiting = new Set<() => void>();
        let done: () => void = () => undefined;
        const closed = new Promise<void>((r) => (done = r));
        const peer: Peer = {
            socket,
            got,
            sent: 0,
            received: 0,
            say: (request) => {
                const packed = introCodec.pack(request);
                peer.sent += packed.length;
                socket.send(packed);
                return packed.length;
            },
            next: (match, ms = 1500) =>
                new Promise((found) => {
                    const look = () => {
                        const at = got.findIndex(match);
                        if (at < 0) return false;
                        found(got.splice(at, 1)[0]);
                        return true;
                    };
                    if (look()) return;
                    const again = () => {
                        if (look()) {
                            waiting.delete(again);
                            clearTimeout(timer);
                        }
                    };
                    waiting.add(again);
                    const timer = setTimeout(() => {
                        waiting.delete(again);
                        found(undefined);
                    }, ms);
                }),
            closed,
            close: () => socket.close(),
        };
        socket.onmessage = (event) => {
            peer.received += (event.data as ArrayBuffer).byteLength;
            got.push(introCodec.unpack(event.data as ArrayBuffer));
            for (const w of [...waiting]) w();
        };
        socket.onopen = () => resolve(peer);
        socket.onerror = () => resolve(undefined);
        socket.onclose = () => done();
    });

/** A socket of `account`, present for `apps`, its hello and the answer to `present` taken. */
const present = async (account: string, apps: string[]) => {
    const peer = (await open(`${ws}/socket?ticket=${await ticket(account)}`))!;
    expect(peer).toBeDefined();
    expect(await peer.next((m) => m.type === "hello")).toEqual({ type: "hello", account });
    peer.say({ present: apps });
    expect(await peer.next((m) => m.type === "result")).toEqual({ type: "result", id: 0, status: "accepted" });
    return peer;
};
const blob = (text: string) => new TextEncoder().encode(text);
const text = (m: Message | undefined) => (m?.type === "delivery" ? new TextDecoder().decode(m.data) : undefined);
const delivery = (m: Message) => m.type === "delivery";
const result = (id: number) => (m: Message) => m.type === "result" && m.id === id;

describe.skipIf(!live)("the introducer on a node", () => {
    it("opens no socket for nobody: no ticket, a made-up ticket, a ticket used once already, a cookie in place of the token", async () => {
        expect((await fetch(`${http}/ticket`, { method: "POST" })).status).toBe(401);
        expect((await fetch(`${http}/ticket`, { method: "POST", headers: { Authorization: "Bearer not-a-token" } })).status).toBe(401);
        // (A session cookie is what a browser adds to any page's request: it names nobody here.)
        expect((await fetch(`${http}/ticket`, { method: "POST", headers: { Cookie: `__Host-SESSION=${tokens.introa}` } })).status).toBe(401);
        expect(await open(`${ws}/socket`)).toBeUndefined();
        expect(await open(`${ws}/socket?ticket=${"0".repeat(32)}`)).toBeUndefined();
        const once = await ticket("introa");
        const first = await open(`${ws}/socket?ticket=${once}`);
        expect(first).toBeDefined();
        expect(await open(`${ws}/socket?ticket=${once}`)).toBeUndefined();
        first!.close();
    });

    it("passes a blob from (A, chat) to (B, chat) and B's answer back, named by the node", async () => {
        const a = await present("introa", ["chat"]);
        const b = await present("introb", ["chat"]);
        a.say({ send: { id: 7, to: "introb", app: "chat", kind: KIND.blob, data: blob("offer") } });
        expect(await a.next(result(7))).toEqual({ type: "result", id: 7, status: "accepted" });
        const at = await b.next(delivery);
        expect(at).toMatchObject({ type: "delivery", from: "introa", app: "chat", kind: KIND.blob });
        expect(text(at)).toBe("offer");
        b.say({ send: { id: 1, to: "introa", app: "chat", kind: KIND.blob, data: blob("answer") } });
        const back = await a.next(delivery);
        expect(back).toMatchObject({ from: "introb", app: "chat" });
        expect(text(back)).toBe("answer");
        a.close();
        b.close();
    });

    it("keeps an app's blobs to that app: (A, chat) never reaches (B, otherapp), and a socket sends only as a label it holds", async () => {
        const a = await present("introa", ["chat"]);
        const chat = await present("introb", ["chat"]);
        const other = await present("introb", ["otherapp"]);
        a.say({ send: { id: 1, to: "introb", app: "chat", kind: KIND.blob, data: blob("for chat") } });
        expect(text(await chat.next(delivery))).toBe("for chat");
        // A socket that is not present for `otherapp` says it sends as `otherapp`: refused, nothing passed on.
        a.say({ send: { id: 2, to: "introb", app: "otherapp", kind: KIND.blob, data: blob("forged") } });
        expect(await a.next(result(2))).toEqual({ type: "result", id: 2, status: "not-present" });
        expect(await other.next(delivery, 400)).toBeUndefined();
        expect(await chat.next(delivery, 100)).toBeUndefined();
        // Present for both: what it sends as `otherapp` goes to B's `otherapp` socket and not to B's `chat` socket.
        a.say({ present: ["chat", "otherapp"] });
        await a.next(result(0));
        a.say({ send: { id: 3, to: "introb", app: "otherapp", kind: KIND.blob, data: blob("for other") } });
        expect(text(await other.next(delivery))).toBe("for other");
        expect(await chat.next(delivery, 300)).toBeUndefined();
        // And a label given up is given up: no longer delivered to.
        other.say({ present: [] });
        await other.next(result(0));
        a.say({ send: { id: 4, to: "introb", app: "otherapp", kind: KIND.blob, data: blob("late") } });
        expect(await a.next(result(4))).toEqual({ type: "result", id: 4, status: "accepted" });
        expect(await other.next(delivery, 300)).toBeUndefined();
        for (const p of [a, chat, other]) p.close();
    });

    it("says the same to the sender whether (B, app) is there or not: presence is not the node's to tell", async () => {
        const a = await present("introc", ["chat", "otherapp"]);
        const b = await present("introd", ["chat"]);
        const before = a.received;
        a.say({ send: { id: 5, to: "introd", app: "chat", kind: KIND.blob, data: blob("x") } });
        const there = await a.next(result(5));
        const one = a.received - before;
        a.say({ send: { id: 5, to: "introd", app: "otherapp", kind: KIND.blob, data: blob("x") } });
        const notThere = await a.next(result(5));
        a.say({ send: { id: 5, to: "nobody", app: "chat", kind: KIND.blob, data: blob("x") } });
        const nobody = await a.next(result(5));
        expect(there).toEqual({ type: "result", id: 5, status: "accepted" });
        expect(notThere).toEqual(there);
        expect(nobody).toEqual(there);
        expect(a.received - before).toBe(3 * one);
        expect(text(await b.next(delivery))).toBe("x");
        expect(await b.next(delivery, 200)).toBeUndefined();
        a.close();
        b.close();
    });

    it("takes a blob of 4096 bytes and refuses one of 4097; takes 16 labels and refuses 17", async () => {
        const a = await present("introc", ["chat"]);
        const b = await present("introd", ["chat"]);
        a.say({ send: { id: 1, to: "introd", app: "chat", kind: KIND.blob, data: new Uint8Array(MAX_BLOB).fill(7) } });
        expect(await a.next(result(1))).toMatchObject({ status: "accepted" });
        const whole = await b.next(delivery);
        expect(whole?.type === "delivery" && whole.data.length).toBe(MAX_BLOB);
        a.say({ send: { id: 2, to: "introd", app: "chat", kind: KIND.blob, data: new Uint8Array(MAX_BLOB + 1) } });
        expect(await a.next(result(2))).toMatchObject({ status: "too-large" });
        a.say({ send: { id: 3, to: "introd", app: "chat", kind: KIND.blob, data: new Uint8Array(64 * 1024) } });
        expect(await a.next((m) => m.type === "result")).toMatchObject({ status: "too-large" });
        expect(await b.next(delivery, 300)).toBeUndefined();
        const labels = Array.from({ length: 17 }, (_, i) => `app${String.fromCharCode(97 + i)}`);
        a.say({ present: labels });
        expect(await a.next(result(0))).toMatchObject({ status: "invalid" });
        a.say({ present: labels.slice(0, 16) });
        expect(await a.next(result(0))).toMatchObject({ status: "accepted" });
        a.close();
        b.close();
    });

    it("holds a sender to its allowance: twenty at once, then two a second", async () => {
        // (Nothing was asked as this account for ten seconds: its allowance is whole. Opening took one unit: `present`.)
        const a = await present("introe", ["chat"]);
        const b = await present("introf", ["chat"]);
        for (let id = 1; id <= 30; ++id) a.say({ send: { id, to: "introf", app: "chat", kind: KIND.blob, data: blob(String(id)) } });
        const said: string[] = [];
        for (let id = 1; id <= 30; ++id) said.push(((await a.next(result(id))) as { status: string }).status);
        const taken = said.filter((s) => s === "accepted").length;
        expect(taken).toBeGreaterThanOrEqual(19);
        expect(taken).toBeLessThanOrEqual(21);
        expect(said.slice(taken).every((s) => s === "rate")).toBe(true);
        let delivered = 0;
        while (await b.next(delivery, 300)) ++delivered;
        expect(delivered).toBe(taken);
        await new Promise((r) => setTimeout(r, 1100));
        a.say({ send: { id: 100, to: "introf", app: "chat", kind: KIND.blob, data: blob("later") } });
        expect(await a.next(result(100))).toMatchObject({ status: "accepted" });
        a.close();
        b.close();
    });

    it("closes a socket that says anything but a packed request", async () => {
        const a = await present("introb", ["chat"]);
        a.socket.send("{\"present\":[\"chat\"]}");
        await a.closed;
        const b = await present("introb", ["chat"]);
        b.socket.send(new Uint8Array([1, 2, 3, 4, 5, 6, 7]));
        await b.closed;
        // (And what it was present for went with it: nothing is delivered to a closed socket, and the sender is told the same.)
        const c = await present("introa", ["chat"]);
        c.say({ send: { id: 9, to: "introb", app: "chat", kind: KIND.blob, data: blob("gone") } });
        expect(await c.next(result(9))).toMatchObject({ status: "accepted" });
        c.close();
    });

    it("holds an account to eight sockets", async () => {
        const held: Peer[] = [];
        for (let i = 0; i < 8; ++i) held.push((await open(`${ws}/socket?ticket=${await ticket("introa")}`))!);
        expect(held.every(Boolean)).toBe(true);
        expect(await open(`${ws}/socket?ticket=${await ticket("introa")}`)).toBeUndefined();
        held[0].close();
        await held[0].closed;
        await new Promise((r) => setTimeout(r, 300));
        const again = await open(`${ws}/socket?ticket=${await ticket("introa")}`);
        expect(again).toBeDefined();
        for (const p of [...held.slice(1), again!]) p.close();
    });

    it("costs this much on the socket", async () => {
        const a = await present("introc", ["chat"]);
        const b = await present("introd", ["chat"]);
        const data = new Uint8Array(1200).fill(1);
        const b0 = b.received;
        const a0 = a.received;
        const out = a.say({ send: { id: 1, to: "introd", app: "chat", kind: KIND.blob, data } });
        await a.next(result(1));
        await b.next(delivery);
        console.log(`one blob of ${data.length} bytes: ${out} bytes from the sender, ${a.received - a0} back to it (the result), ${b.received - b0} to the receiver; overhead ${out - data.length} + ${b.received - b0 - data.length} bytes; 3 messages on 2 sockets`);
        expect(out - data.length).toBeLessThan(64);
        a.close();
        b.close();
    });
});
