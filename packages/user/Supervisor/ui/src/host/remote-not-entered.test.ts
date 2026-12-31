// @vitest-environment node
// "NOT ENTERED" across the port between a tab's frame and the host its user's tabs share (remote.ts).
//
// IN A BROWSER THE REFUSAL IS MADE ON THE FRAME'S SIDE: no host a browser makes can read the key store (host.ts
// `stores`: "only a document reads the key store"), so its own check takes the account as entered everywhere, and the
// check that refuses is the one the frame that signs makes again (frame.ts `sign`), or the key store's side after it.
// Its failure comes back to the host in the message `submitted`. So the MARK of the refusal (./failure.ts
// `markNotEntered`) is a member of that message, as the vault's refusal's is: posted only in the form of one, and
// made again on the host's side only in the form of one. Without it the host would hear a sentence and note nothing.
//
// (The two ends and the stand-in for the host are those of remote-key-needed.test.ts.)
import { describe, expect, it } from "vitest";

import { memoryBackground } from "./background-store";
import type { HostCall, Outcome } from "./broker";
import { type ConsentStores, type HostTransaction, checkSubmit } from "./consent";
import { type NotEntered, keyNeededOf, markKeyNeeded, markNotEntered, markSent, notEnteredOf, wasSent } from "./failure";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest, type Submitted } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { handedOut } from "../test/handed-out";
import { byNumber, channelOf } from "../test/named";

/** Two ends that deliver to each other in order, a turn later (as ports do). What each end posts is also kept. */
const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const toFrameSeen: FromHost[] = [];
    const toHostSeen: ToHost[] = [];
    const host: Port<ToHost, FromHost> = { post: (m) => (toFrameSeen.push(m), void Promise.resolve().then(() => toFrame?.(m))), onMessage: (h) => (toHost = h) };
    const frame: Port<FromHost, ToHost> = { post: (m) => (toHostSeen.push(m), void Promise.resolve().then(() => toHost?.(m))), onMessage: (h) => (toFrame = h) };
    return { host, frame, toFrameSeen, toHostSeen };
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

/** `host`: what stands where the host is, given what remote.ts hands a host (its `submit` goes to the frame that signs). */
const setup = (sign: (r: SubmitRequest) => Promise<Submitted>, host?: (attached: (c: Channel) => void) => Partial<ClientHost>) => {
    const attached: Channel[] = [];
    let services!: Parameters<Parameters<typeof serveHost>[0]>[1];
    const connect = serveHost(
        async (_hello, given) => {
            services = given;
            return { attach: (c: Channel) => void attached.push(c), detach: () => undefined, end: () => undefined, ...host?.((c) => void attached.push(c)) } as unknown as ClientHost;
        },
        () => undefined,
        { now: () => 0, setTimeout: () => undefined },
    );
    const ports = pair();
    connect(ports.host);
    const frame = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a" }, sign, async () => undefined, () => undefined);
    const got = new Map<Channel, Payload[]>();
    const channel = (app: string, rest: Partial<Channel> = {}): Channel => {
        const made: Channel = channelOf({ app, send: (payload: Payload) => void got.get(made)!.push(payload), ...rest });
        got.set(made, []);
        return made;
    };
    return { frame, port: ports.frame, toFrameSeen: ports.toFrameSeen, toHostSeen: ports.toHostSeen, attached, channel, got, services: () => services };
};

const JOINED = "not-signed-in: tokens, whose plugin allowed its action, is not entered as alice in this browser";
const MARK: NotEntered = { app: "tokens", account: "alice", why: "joined" };
/** What the frame posted of each submit that failed: the mark as the message carries it, or that it carries none. */
const marksPosted = (seen: ToHost[]) => seen.filter((m): m is Extract<ToHost, { t: "submitted"; ok: false }> => m.t === "submitted" && !m.ok).map((m) => ("notEntered" in m ? m.notEntered : "none"));

describe("a submit the check refused because an app is not entered as the account, across the port", () => {
    it("THE MARK COMES BACK WITH THE FAILURE'S TEXT, as it was; a failure without the mark comes back without it, whatever its text says; a mark that is not one is NOT POSTED; and the failure's other marks cross beside it as they did", async () => {
        const fates: unknown[] = [
            markNotEntered(new Error(JOINED), MARK),
            new Error(JOINED),
            Object.assign(new Error(JOINED), { notEntered: { app: "tokens", account: "alice", why: "signed-out" } }),
            markKeyNeeded(markSent(markNotEntered(new Error("x"), { app: "home", account: "alice", why: "page" })), "locked"),
        ];
        const s = setup(async () => {
            throw fates.shift();
        });
        s.frame.attach(s.channel("shop", { page: true }));
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "shop", method: "buy", data: new Uint8Array([1]) })], confirm: false, app: "shop", origin: "shop", under: undefined, channel: at };
        const failedWith = () => s.services().submit(request).then(() => undefined, (e: Error) => [e.message, notEnteredOf(e), keyNeededOf(e), wasSent(e)]);
        // What the host's side hears of each, in turn: the text, this mark, the vault's mark, whether it was sent.
        expect([await failedWith(), await failedWith(), await failedWith(), await failedWith()]).toEqual([
            [JOINED, MARK, undefined, false],
            [JOINED, undefined, undefined, false],
            [JOINED, undefined, undefined, false],
            ["x", { app: "home", account: "alice", why: "page" }, { why: "locked" }, true],
        ]);
        // What the frame put into its messages: the mark where the failure carried one in form, and no member otherwise.
        expect(marksPosted(s.toHostSeen)).toEqual([MARK, "none", "none", { app: "home", account: "alice", why: "page" }]);
    });

    it("A MARK THAT IS NOT ONE, as a frame might post it, is NONE AT THE HOST: the failure it makes carries no such member at all; and of one in form only the three members are made again", async () => {
        // (The frame's own signing never answers: what the host hears is posted here, as it came off a port.)
        const s = setup(() => new Promise(() => undefined));
        s.frame.attach(s.channel("shop", { page: true }));
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "shop", method: "buy", data: new Uint8Array([1]) })], confirm: false, app: "shop", origin: "shop", under: undefined, channel: at };
        const said = async (notEntered: unknown) => {
            const before = s.toFrameSeen.length;
            const failed = s.services().submit(request).then(() => undefined, (e: Error) => [e.message, "notEntered" in e ? (e as { notEntered?: unknown }).notEntered : "none"]);
            const asked = await until(() => s.toFrameSeen.slice(before).find((m): m is Extract<FromHost, { t: "submit" }> => m.t === "submit"));
            s.port.post({ t: "submitted", n: asked.n, ok: false, error: "refused", notEntered: notEntered as never });
            return failed;
        };
        expect([await said(MARK), await said({ ...MARK, enter: "https://elsewhere.example/?x=1" })]).toEqual([["refused", MARK], ["refused", MARK]]);
        for (const not of [{ ...MARK, why: "signed-out" }, { ...MARK, app: "https://elsewhere.example/" }, { ...MARK, account: "Alice" }, { app: "tokens", account: "alice" }, "tokens", ["tokens", "alice", "joined"], null])
            expect(await said(not), JSON.stringify(not)).toEqual(["refused", "none"]);
    });
});

describe("THE WHOLE WAY, as near to a browser as this folder's tests get", () => {
    // WHAT IS REAL HERE: the check as the frame that signs makes it (consent.ts `checkSubmit`, with a key store that
    // says the joined service is entered as nobody); both ends of the port (remote.ts: the post, the failure made
    // again, the page's answer on its way back); the host (host.ts: its own check, which takes the account as entered
    // everywhere as in a browser, the note, the answer).
    // WHAT STANDS IN: the broker (its host call and its outcome are records, as in host-key-needed.test.ts); the
    // frame's own `sign` around the check (frame.ts needs a window); the page (a channel that keeps what it is sent).
    it("the frame's check refuses for a joined service -> the post -> the failure made again at the host -> the page's call ends in an error -> THE PAGE'S REPLY is the host's: the code, the one sentence and the fields, and nothing of the plugin's words", async () => {
        const frameStores: ConsentStores = {
            enteredAs: async (app) => (app === "tokens" ? undefined : "alice"),
        };
        /** As frame.ts `sign` makes the check again, where the key is reached: the page's app from the page's channel, this side's own stores. */
        const sign = async (request: SubmitRequest): Promise<Submitted> => {
            const transaction: HostTransaction = { actions: request.actions, confirm: request.confirm, under: request.under, ...(request.joined?.length ? { joined: request.joined } : {}), opener: request.app };
            await checkSubmit(transaction, { name: request.channel.app, number: request.channel.number }, "alice", frameStores, request.channel.shell);
            return { block: 12, floor: 12 };
        };
        /** (The host is made after the two ends it signs through: where it is, once it is.) */
        const where: { host?: ClientHost } = {};
        const answers = new Map<number, { method: string; value: unknown }>();
        const s = setup(sign, (attached) => ({
            attach: (c: Channel) => {
                attached(c);
                (where.host as unknown as { channels: Set<Channel> }).channels.add(c);
            },
        }));
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            session: 3,
            // (As worker.ts and frame.ts give it: the frame that has the page signs. No `enteredAs`: a host cannot read the key store.)
            submit: (request: SubmitRequest) => s.services().submit(request),
            query: async () => {
                throw new Error("the node is asked nothing here");
            },
            headStamp: async () => 12,
            now: () => 1_800_000_000_000,
            setTimeout: () => undefined,
            clearTimeout: () => undefined,
            log: () => undefined,
            backgroundStore: memoryBackground(),
        } as unknown as HostDeps);
        where.host = host;
        const inner = host as unknown as {
            open: Map<number, { channel: Channel; id: number }>;
            hostCall(call: HostCall): void;
            answer(id: number, method: string, json: string): void;
            process(outcome: Outcome): void;
            pendingKeys: unknown;
        };
        inner.answer = (id, method, json) => void answers.set(id, { method, value: JSON.parse(json) as unknown });
        inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };

        // A page of `shop` at its own address, through its frame.
        const page = s.channel("shop", { page: true });
        s.frame.attach(page);
        const at = await until(() => s.attached[0]);
        // The page's call 7 is open at shop's plugin, which asks the host to send a transaction that the wallet's
        // plugin joined: shop's own action and the wallet's, with the wallet's word that the person allowed it.
        inner.open.set(7, { channel: at, id: 7 });
        const args = { actions: [{ service: "shop", method: "buy", data: "010203" }, { service: "tokens", method: "transfer", data: "0405" }], evidence: null, evidence_by: null };
        // (Handed over as the broker hands a transaction out, one packed record: ../test/handed-out.ts writes it.)
        inner.hostCall(handedOut({ id: 107, from: "shop", app: "shop", origin: "shop", root: 7, own: true, method: "submit", json: JSON.stringify(args), notification: false, confirm: false, joined: [{ service: "tokens", how: "once" }] }));
        // The plugin is told the check's sentence, as it always was.
        expect(await until(() => answers.get(107))).toEqual({ method: "error", value: JOINED });
        // (The host's own check let it through: it was handed to the frame, which refused it and posted the mark.)
        expect(marksPosted(s.toHostSeen)).toEqual([MARK]);
        // The plugin fails its page's call, in words of its own.
        inner.process({ error: null, request: 0, hostCalls: [], outside: [{ to: "shop/view", from: "shop", inReplyTo: 7, method: "error", json: JSON.stringify("shop: could not publish. Try again later.") }], log: [], nextDeadline: 0 } as unknown as Outcome);
        const replied = await until(() => (s.got.get(page)!.length > 0 ? s.got.get(page)! : undefined));
        expect(replied).toEqual([{ kind: "reply", id: 7, ok: false, source: "host", code: "not-entered", message: "Not sent. tokens is not signed in as alice in this browser.", notEntered: MARK }]);
    });
});
