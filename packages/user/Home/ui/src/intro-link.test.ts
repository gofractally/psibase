// The account's connection to a provider's introducer (./intro-link.ts), over a made-up socket: what is said on it
// is the real packed records (./intro-wire.ts).
import { describe, expect, it } from "vitest";

import { IDLE_MS, RESULT_WAIT_MS, RETRY_MS, type Delivery, type SocketLike, introLink } from "./intro-link";
import { introCodec, resolvedIntroCodec } from "./intro-codec";
import { KIND, type IntroCodec, type Request } from "./intro-wire";
import * as psio from "../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";

const settle = async () => {
    for (let i = 0; i < 12; ++i) await Promise.resolve();
};
// The node's side of the wire, for the test: the same records, the other way round.
const { record, optional, list, bytes, u8, u32, u64 } = psio;
const IntroRequest = record("IntroRequest", { present: optional(list(u64)), send: optional(record("IntroSend", { id: u32, to: u64, app: u64, kind: u8, data: bytes, instance: optional(u64) })) });
const IntroMessage = record("IntroMessage", {
    hello: optional(record("IntroHello", { account: u64, instance: u64 })),
    result: optional(record("IntroResult", { id: u32, status: u8 })),
    delivery: optional(record("IntroDelivery", { from: u64, app: u64, kind: u8, data: bytes, instance: u64 })),
});
const hello = (account: string) => IntroMessage.encodeChecked({ hello: { account: accountNumber(account), instance: 0xabcn }, result: null, delivery: null });
const result = (id: number, status: number) => IntroMessage.encodeChecked({ hello: null, result: { id, status }, delivery: null });
const deliver = (from: string, app: string, data: Uint8Array) => IntroMessage.encodeChecked({ hello: null, result: null, delivery: { from: accountNumber(from), app: accountNumber(app), kind: 0, data, instance: 0xdefn } });

const setup = (as = "alice", codec: IntroCodec = introCodec) => {
    let now = 0;
    let timers: { at: number; run(): void }[] = [];
    const opened: { url: string; socket: SocketLike; said: ReturnType<typeof IntroRequest.decode>[]; closed: boolean }[] = [];
    const tickets: number[] = [];
    const got: Delivery[] = [];
    let refuse = false;
    const link = introLink({
        as,
        ticket: async () => {
            tickets.push(now);
            if (refuse) throw new Error("no");
            return { ticket: `t${tickets.length}`, socket: "wss://x-intro.net.example/socket" };
        },
        open: (url) => {
            const entry = { url, said: [] as ReturnType<typeof IntroRequest.decode>[], closed: false, socket: undefined as unknown as SocketLike };
            entry.socket = { binaryType: "", send: (data) => void entry.said.push(IntroRequest.decode(data)), close: () => void (entry.closed = true), onopen: null, onmessage: null, onclose: null, onerror: null };
            opened.push(entry);
            return entry.socket;
        },
        codec: async () => codec,
        delivery: (d) => got.push(d),
        later: (run, ms) => {
            const timer = { at: now + ms, run };
            timers.push(timer);
            return () => void (timers = timers.filter((t) => t !== timer));
        },
    });
    return {
        link,
        opened,
        tickets,
        got,
        refuse: (on: boolean) => void (refuse = on),
        pass: (ms: number) => {
            now += ms;
            const due = timers.filter((t) => t.at <= now);
            timers = timers.filter((t) => t.at > now);
            for (const t of due) t.run();
        },
        node: (n: number, data: Uint8Array) => opened[n].socket.onmessage?.({ data: data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) }),
    };
};
const app = (name: string) => accountNumber(name);

describe("the dock's connection to the introducer", () => {
    it("is not made until there is something to be present for; then: a ticket, one socket, the labels after the node's hello", async () => {
        const t = setup();
        await settle();
        expect(t.tickets).toEqual([]);
        t.link.labels(["chat"]);
        await settle();
        expect(t.opened.map((o) => o.url)).toEqual(["wss://x-intro.net.example/socket?ticket=t1"]);
        expect(t.opened[0].said).toEqual([]);
        t.node(0, hello("alice"));
        expect(t.opened[0].said).toEqual([{ present: [app("chat")], send: null }]);
        // The same set again says nothing; another set is said whole.
        t.link.labels(["chat"]);
        t.link.labels(["mailapp", "chat"]);
        expect(t.opened[0].said.slice(1)).toEqual([{ present: [app("chat"), app("mailapp")], send: null }]);
    });

    it("resolves a long identity and peer before delivering queued messages in order", async () => {
        const as = "abcdefghijklmnopqrstuvwx";
        const sender = "123456789012345678901234";
        // (The connection's lookup is handed the NUMBERS it wants named, and answers one spelling for each.)
        const t = setup(as, resolvedIntroCodec(async (ids) => ids.map((id) => (id === accountNumber(as) ? as : sender))));
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello(as));
        t.node(0, deliver(sender, "chat", new Uint8Array([1])));
        t.node(0, deliver("bob", "chat", new Uint8Array([2])));
        await settle();
        expect(t.got.map((value) => value.from)).toEqual([sender, "bob"]);
    });

    it("THE NAMES COULD NOT BE ASKED: the connection is dropped in the words \"the account names could not be loaded\", what waits on it is refused with them, and it is opened again after the first wait", async () => {
        const as = "abcdefghijklmnopqrstuvwx";
        const t = setup(as, resolvedIntroCodec(async () => Promise.reject(new Error("it was not answered in the time it was given"))));
        t.link.labels(["chat"]);
        let refused = "";
        t.link.send("bob", "chat", KIND.blob, new Uint8Array(1)).catch((why: Error) => void (refused = why.message));
        await settle();
        t.node(0, hello(as));
        await settle();
        expect([refused, t.opened.map((one) => one.closed)]).toEqual(["the account names could not be loaded", [true]]);
        t.pass(RETRY_MS[0]);
        await settle();
        expect(t.opened.map((one) => one.closed)).toEqual([true, false]);
    });

    it("A NUMBER NO NAME IS REGISTERED FOR (a null entry) IS NEVER A SENDER'S NAME: what it sent is not delivered, and the connection is dropped in the same words", async () => {
        const as = "abcdefghijklmnopqrstuvwx";
        const sender = "123456789012345678901234";
        const t = setup(as, resolvedIntroCodec(async (ids) => ids.map((id) => (id === accountNumber(as) ? as : null))));
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello(as));
        await settle();
        let refused = "";
        t.link.send("bob", "chat", KIND.blob, new Uint8Array(1)).catch((why: Error) => void (refused = why.message));
        t.node(0, deliver(sender, "chat", new Uint8Array([1])));
        await settle();
        expect([t.got, refused, t.opened.map((one) => one.closed)]).toEqual([[], "the account names could not be loaded", [true]]);
    });

    it("closes a socket the node took for another account, and says nothing on it", async () => {
        const t = setup("alice");
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello("mallory"));
        expect(t.opened[0].closed).toBe(true);
        expect(t.opened[0].said).toEqual([]);
    });

    it("passes a blob and resolves with the node's word for it; what arrives is handed on as the node named it", async () => {
        const t = setup();
        t.link.labels(["chat"]);
        const sent = t.link.send("bob", "chat", KIND.blob, new Uint8Array([1, 2]));
        await settle();
        t.node(0, hello("alice"));
        const said = t.opened[0].said;
        expect(said[1]).toEqual({ present: null, send: { id: 1, to: app("bob"), app: app("chat"), kind: 0, data: new Uint8Array([1, 2]), instance: null } });
        t.node(0, result(1, 0));
        expect(await sent).toBe("accepted");
        const limited = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        t.node(0, result(2, 3));
        expect(await limited).toBe("rate");
        t.node(0, deliver("bob", "chat", new Uint8Array([9])));
        expect(t.got).toEqual([{ type: "delivery", from: "bob", app: "chat", kind: 0, data: new Uint8Array([9]), instance: "0000000000000def" }]);
    });

    // FAULT: "frozen" left out of `STATUS` (intro-wire.ts): the number has no name, and the send resolves with "unknown".
    it("THE NODE ANSWERS A SEND WITH STATUS 6 (the owner of the account froze it: it sends nothing): the send resolves with that word, \"frozen\"", async () => {
        const t = setup();
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello("alice"));
        const sent = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        t.node(0, result(1, 6));
        expect(await sent).toBe("frozen");
    });

    it("rejects what waits when the node does not answer or the connection drops, and opens it again while there are labels", async () => {
        const t = setup();
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello("alice"));
        const silent = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        t.pass(RESULT_WAIT_MS);
        await expect(silent).rejects.toThrow("did not answer");
        const cut = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        t.opened[0].socket.onclose?.({});
        await expect(cut).rejects.toThrow("closed");
        expect(t.opened).toHaveLength(1);
        t.pass(RETRY_MS[0]);
        await settle();
        expect(t.opened).toHaveLength(2);
        t.node(1, hello("alice"));
        expect(t.opened[1].said).toEqual([{ present: [app("chat")], send: null }]);
    });

    it("with no ticket nothing is opened, what waits is rejected, and it tries again later only while there are labels", async () => {
        const t = setup();
        t.refuse(true);
        const sent = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        await expect(sent).rejects.toThrow("no ticket");
        expect(t.opened).toEqual([]);
        t.pass(60_000);
        await settle();
        expect(t.tickets).toHaveLength(1);
        t.link.labels(["chat"]);
        await settle();
        t.pass(RETRY_MS[0]);
        await settle();
        expect(t.tickets.length).toBeGreaterThanOrEqual(3);
    });

    it("a connection with nothing to be present for goes a while after its last send; close ends everything", async () => {
        const t = setup();
        const sent = t.link.send("bob", "chat", KIND.blob, new Uint8Array(1));
        await settle();
        t.node(0, hello("alice"));
        t.node(0, result(1, 0));
        await sent;
        expect(t.opened[0].closed).toBe(false);
        t.pass(IDLE_MS);
        expect(t.opened[0].closed).toBe(true);
        t.link.labels(["chat"]);
        await settle();
        t.node(1, hello("alice"));
        t.link.close();
        expect(t.opened[1].closed).toBe(true);
        await expect(t.link.send("bob", "chat", KIND.blob, new Uint8Array(1))).rejects.toThrow("closed");
    });

    it("counts what it costs", async () => {
        const t = setup();
        t.link.labels(["chat"]);
        await settle();
        t.node(0, hello("alice"));
        const request: Request = { present: ["chat"] };
        expect(t.link.cost).toMatchObject({ opened: 1, messagesOut: 1, messagesIn: 1, sent: introCodec.pack(request).length });
    });
});
