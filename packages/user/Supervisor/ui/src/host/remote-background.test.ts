// @vitest-environment node
// SENDING IN THE BACKGROUND across the port between a tab's frame and the host its user's tabs share (remote.ts;
// ../../../BACKGROUND-SEND.md): the frame's word that a channel is a page of its app reaches the host, the dock's
// answer to an app's question reaches the host for the page it was put on, the mark of a background
// transaction reaches the frame that signs, a failure comes back with whether the signed transaction had left for the
// node, and the host's word that an app sent one reaches the frame's channel for that page and no other.
import { describe, expect, it } from "vitest";

import type { Channel, ClientHost, Payload, SubmitRequest, Submitted } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { byNumber, channelOf, numberNamed } from "../test/named";

/** Two ends that deliver to each other in order, a turn later (as ports do). */
const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const host: Port<ToHost, FromHost> = { post: (m) => void Promise.resolve().then(() => toFrame?.(m)), onMessage: (h) => (toHost = h) };
    const frame: Port<FromHost, ToHost> = { post: (m) => void Promise.resolve().then(() => toHost?.(m)), onMessage: (h) => (toFrame = h) };
    return { host, frame };
};
/** Waits for `there`, a turn at a time (nothing here waits on a clock: the ports deliver in turns). */
const until = async <T>(there: () => T | undefined): Promise<T> => {
    for (let turn = 0; turn < 10_000; ++turn) {
        const found = there();
        if (found !== undefined) return found;
        await Promise.resolve();
    }
    throw new Error("it did not come");
};

const setup = (sign: (r: SubmitRequest) => Promise<Submitted> = async () => ({})) => {
    const attached: Channel[] = [];
    const answered: [Channel, number, string][] = [];
    let services!: Parameters<Parameters<typeof serveHost>[0]>[1];
    const connect = serveHost(
        async (_hello, given) => {
            services = given;
            return {
                attach: (c: Channel) => void attached.push(c),
                detach: () => undefined,
                backgroundAnswered: (c: Channel, ask: number, answer: string) => void answered.push([c, ask, answer]),
                end: () => undefined,
            } as unknown as ClientHost;
        },
        () => undefined,
        { now: () => 0, setTimeout: () => undefined },
    );
    const ports = pair();
    connect(ports.host);
    const refused: string[] = [];
    const host = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a" }, sign, async () => undefined, (r) => void refused.push(r));
    /** What each of the frame's channels was sent by the host. */
    const got = new Map<Channel, Payload[]>();
    const channel = (app: string, rest: Partial<Channel> = {}): Channel => {
        const made: Channel = channelOf({ app, send: (payload: Payload) => void got.get(made)!.push(payload), ...rest });
        got.set(made, []);
        return made;
    };
    return { host, port: ports.frame, attached, answered, channel, got, services: () => services };
};

describe("a channel that is a page of its app (the frame's word)", () => {
    it("is that at the host too; a channel that is not, is not", async () => {
        const s = setup();
        s.host.attach(s.channel("ex", { shell: "home", page: true }));
        s.host.attach(s.channel("ex", { shell: "home" }));
        s.host.attach(s.channel("ex", { page: true }));
        await until(() => (s.attached.length === 3 ? true : undefined));
        expect(s.attached.map((c) => [c.app, c.shell, c.page])).toEqual([["ex", "home", true], ["ex", "home", undefined], ["ex", undefined, true]]);
    });

    it("only `true` says so", async () => {
        const s = setup();
        s.host.attach(s.channel("first"));
        await until(() => s.attached[0]);
        s.port.post({ t: "attach", ch: "raw-1", app: "ex", page: "yes" as never });
        s.port.post({ t: "attach", ch: "raw-2", app: "ex", page: 1 as never });
        s.port.post({ t: "attach", ch: "raw-3", app: "ex", page: true });
        await until(() => (s.attached.length === 4 ? true : undefined));
        expect(s.attached.slice(1).map((c) => c.page)).toEqual([undefined, undefined, true]);
    });
});

describe("the dock's answer to an app's question", () => {
    it("reaches the host for the page it was put on: the host's own channel for it, the question's number, the answer", async () => {
        const s = setup();
        const other = s.channel("chat", { shell: "home", page: true });
        const asked = s.channel("ex", { shell: "home", page: true });
        s.host.attach(other);
        s.host.attach(asked);
        s.host.backgroundAnswered(asked, 4, "allow");
        s.host.backgroundAnswered(other, 5, "not-now");
        s.host.backgroundAnswered(asked, 6, "undecided");
        await until(() => (s.answered.length === 3 ? true : undefined));
        expect(s.answered).toEqual([
            [s.attached[1], 4, "allow"],
            [s.attached[0], 5, "not-now"],
            [s.attached[1], 6, "undecided"],
        ]);
    });

    it("for a channel the frame does not have, with no number, or with anything but one of the three answers: not passed on", async () => {
        const s = setup();
        const asked = s.channel("ex", { shell: "home", page: true });
        s.host.attach(asked);
        // (A channel this frame end never attached is not sent at all.)
        s.host.backgroundAnswered(s.channel("ex"), 1, "allow");
        await until(() => s.attached[0]);
        s.port.post({ t: "attach", ch: "raw", app: "ex", page: true });
        s.port.post({ t: "background-answer", ch: "nobody's", ask: 2, answer: "allow" });
        s.port.post({ t: "background-answer", ch: "raw", ask: "3" as never, answer: "allow" });
        s.port.post({ t: "background-answer", ch: "raw", ask: 4, answer: "yes" });
        s.port.post({ t: "background-answer", ch: "raw", ask: 5, answer: "not-now" });
        await until(() => s.answered[0]);
        expect(s.answered).toEqual([[s.attached[1], 5, "not-now"]]);
    });
});

describe("a transaction sent in the background", () => {
    it("reaches the frame that has the page it is signed through with its mark; a page's own has none", async () => {
        const signed: SubmitRequest[] = [];
        const s = setup(async (r) => (signed.push(r), { block: 7 }));
        const page = s.channel("ex", { shell: "home", page: true });
        s.host.attach(page);
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "ex", method: "cancel", data: new Uint8Array([1]) })], confirm: false, app: "ex", origin: "ex", under: numberNamed("ex"), channel: at };
        expect(await s.services().submit({ ...request, background: { words: "cancel order 7 at its time" } })).toMatchObject({ block: 7 });
        expect(await s.services().submit({ ...request, under: undefined })).toMatchObject({ block: 7 });
        expect(signed.map((r) => [r.channel === page, r.background])).toEqual([[true, { words: "cancel order 7 at its time" }], [true, undefined]]);
    });

    it("A FAILURE COMES BACK WITH WHETHER THE SIGNED TRANSACTION HAD LEFT FOR THE NODE: the mark of where it was signed crosses the port with the failure's text, and a failure without the mark comes back without it", async () => {
        const REFUSED = 'host: no page asked for this transaction: "Background transactions" is not switched on for ex as alice on this device';
        const fates: unknown[] = [Object.assign(new Error("chain: the order is gone"), { sent: true }), new Error(REFUSED)];
        const s = setup(async () => {
            throw fates.shift();
        });
        s.host.attach(s.channel("ex", { shell: "home", page: true }));
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "ex", method: "cancel", data: new Uint8Array([1]) })], confirm: false, app: "ex", origin: "ex", under: numberNamed("ex"), background: { words: "cancel order 7 at its time" }, channel: at };
        const failedWith = () => s.services().submit(request).then(() => undefined, (e: Error & { sent?: unknown }) => [e.message, e.sent]);
        expect(await failedWith()).toEqual(["chain: the order is gone", true]);
        expect(await failedWith()).toEqual([REFUSED, undefined]);
    });

    it("THE HOST'S WORD THAT THE APP SENT ONE reaches the frame's channel for the page it says it on, as it is, and no other channel of that frame", async () => {
        const s = setup();
        const [other, page] = [s.channel("chat", { shell: "home", page: true }), s.channel("ex", { shell: "home", page: true })];
        s.host.attach(other);
        s.host.attach(page);
        await until(() => (s.attached.length === 2 ? true : undefined));
        const acted: Payload = { kind: "dock-background-acted", session: 3, app: "ex", at: 1_800_000_000_000, fuel: "", applied: false, words: "cancel order 7 at its time" };
        s.attached[1].send(acted);
        await until(() => s.got.get(page)![0]);
        expect([s.got.get(page), s.got.get(other)!.filter((p) => p.kind === "dock-background-acted")]).toEqual([[acted], []]);
    });
});
