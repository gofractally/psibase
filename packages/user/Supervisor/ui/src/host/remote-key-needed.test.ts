// @vitest-environment node
// "THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT" across the port between a tab's frame and the host its user's tabs
// share (remote.ts; gofractally/psibase#2905): the mark of the vault's refusal comes back from the frame that signs
// with the failure's text, in the form of one and not otherwise. (The host's word to the dock is a payload on the
// page's channel like any other: what carries those across is held where it always was.)
//
// (The two ends and the stand-in for the host are those of remote-background.test.ts.)
import { describe, expect, it } from "vitest";

import { keyNeededOf, markKeyNeeded } from "./failure";
import type { Channel, ClientHost, Payload, SubmitRequest, Submitted } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { byNumber, channelOf } from "../test/named";

/** Two ends that deliver to each other in order, a turn later (as ports do). What the host posts is also kept (`toFrameSeen`). */
const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const toFrameSeen: FromHost[] = [];
    const host: Port<ToHost, FromHost> = { post: (m) => (toFrameSeen.push(m), void Promise.resolve().then(() => toFrame?.(m))), onMessage: (h) => (toHost = h) };
    const frame: Port<FromHost, ToHost> = { post: (m) => void Promise.resolve().then(() => toHost?.(m)), onMessage: (h) => (toFrame = h) };
    return { host, frame, toFrameSeen };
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

const setup = (sign: (r: SubmitRequest) => Promise<Submitted>) => {
    const attached: Channel[] = [];
    let services!: Parameters<Parameters<typeof serveHost>[0]>[1];
    const connect = serveHost(
        async (_hello, given) => {
            services = given;
            return { attach: (c: Channel) => void attached.push(c), detach: () => undefined, end: () => undefined } as unknown as ClientHost;
        },
        () => undefined,
        { now: () => 0, setTimeout: () => undefined },
    );
    const ports = pair();
    connect(ports.host);
    const host = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a" }, sign, async () => undefined, () => undefined);
    const got = new Map<Channel, Payload[]>();
    const channel = (app: string, rest: Partial<Channel> = {}): Channel => {
        const made: Channel = channelOf({ app, send: (payload: Payload) => void got.get(made)!.push(payload), ...rest });
        got.set(made, []);
        return made;
    };
    return { host, port: ports.frame, toFrameSeen: ports.toFrameSeen, attached, channel, got, services: () => services };
};

const LOCKED = "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.";

describe("a submit the vault refused to sign, across the port", () => {
    it("THE MARK COMES BACK WITH THE FAILURE'S TEXT, why and the vault's request as they were; a failure without the mark comes back without it, whatever its text says", async () => {
        const fates: unknown[] = [markKeyNeeded(new Error(LOCKED), "locked"), markKeyNeeded(new Error("needs-user: no key"), "no-key", "rq.A_b~c-9"), new Error(LOCKED), Object.assign(new Error("x"), { keyNeeded: { why: "signed-out" } })];
        const s = setup(async () => {
            throw fates.shift();
        });
        s.host.attach(s.channel("tokens", { shell: "home", page: true }));
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "tokens", method: "send", data: new Uint8Array([1]) })], confirm: false, app: "tokens", origin: "tokens", under: undefined, channel: at };
        const failedWith = () => s.services().submit(request).then(() => undefined, (e: Error) => [e.message, keyNeededOf(e)]);
        expect(await failedWith()).toEqual([LOCKED, { why: "locked" }]);
        expect(await failedWith()).toEqual(["needs-user: no key", { why: "no-key", enter: "rq.A_b~c-9" }]);
        expect(await failedWith()).toEqual([LOCKED, undefined]);
        expect(await failedWith()).toEqual(["x", undefined]);
    });

    it("A MARK THAT IS NOT ONE, as a frame might post it, is none at the host: another word for why, and a request that is not in the form of one is left out", async () => {
        // (The frame's own signing never answers: what the host hears is posted here, as it came off a port.)
        const s = setup(() => new Promise(() => undefined));
        s.host.attach(s.channel("tokens", { shell: "home", page: true }));
        const at = await until(() => s.attached[0]);
        const request: SubmitRequest = { actions: [byNumber({ service: "tokens", method: "send", data: new Uint8Array([1]) })], confirm: false, app: "tokens", origin: "tokens", under: undefined, channel: at };
        const said = async (keyNeeded: unknown) => {
            const before = s.toFrameSeen.length;
            const failed = s.services().submit(request).then(() => undefined, (e: Error) => keyNeededOf(e));
            const asked = await until(() => s.toFrameSeen.slice(before).find((m): m is Extract<FromHost, { t: "submit" }> => m.t === "submit"));
            s.port.post({ t: "submitted", n: asked.n, ok: false, error: "refused", keyNeeded: keyNeeded as never });
            return failed;
        };
        expect(await said({ why: "locked" })).toEqual({ why: "locked" });
        expect(await said({ why: "signed-out" })).toBeUndefined();
        expect(await said("locked")).toBeUndefined();
        expect(await said({ why: "no-key", enter: "https://elsewhere.example/?x=1" })).toEqual({ why: "no-key" });
    });
});
