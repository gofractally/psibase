// A HOST NO FRAME IS ON ENDS (remote.ts `lastGone`): when the last frame that was on it is gone (it let the host go
// because the account in front changed, or the frame itself is gone), the host is ended, with every plugin instance
// it started, and whoever runs it is told (a shared worker closes itself). While another frame is on it, it stays.
// THE FRAMES HERE LEAVE AS A FRAME DOES THAT LETS A HOST GO (frame.ts `shared`): they say `bye`, then give their lock
// up. A frame whose lock is freed with no word is another matter (remote-vanished.test.ts).
// NOT IN THE MIDDLE OF A CALL: it ends once the calls under way have settled (host.ts `settled`: host-settled.test.ts),
// and no later than `LAST_CALLS_MS` after the last frame went; a frame that comes meanwhile is served by it.
import { describe, expect, it } from "vitest";

import type { ClientHost } from "./host";
import { LAST_CALLS_MS, type ToHost, memoryPorts, serveHost } from "./remote";

const hello = (user: string, lock: string): Extract<ToHost, { t: "hello" }> => ({ t: "hello", user, token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock });
const turns = async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
};

const setup = () => {
    const gone = new Map<string, () => void>();
    let made = 0;
    let ended = 0;
    let empty = 0;
    /** The host's calls under way: `settled()` resolves when `settle` is called (at once while there are none). */
    let busy = false;
    let settle = () => undefined as void;
    let now = 0;
    const timers: { at: number; run: () => void }[] = [];
    const connect = serveHost(
        async () => {
            made += 1;
            return {
                attach: () => undefined,
                detach: () => undefined,
                notBelow: () => undefined,
                renewed: () => undefined,
                end: () => void (ended += 1),
                settled: () => (busy ? new Promise<void>((resolve) => (settle = resolve)) : Promise.resolve()),
            } as unknown as ClientHost;
        },
        (lock, run) => void gone.set(lock, run),
        { now: () => now, setTimeout: (run, ms) => void timers.push({ at: now + ms, run }) },
        undefined,
        () => void (empty += 1),
    );
    /** Time passes: every timer due by then is run. */
    const pass = (ms: number) => {
        now += ms;
        for (const timer of timers.splice(0)) {
            if (timer.at <= now) timer.run();
            else timers.push(timer);
        }
    };
    const said = new Map<string, (message: ToHost) => void>();
    /** A frame connects and says who it is. */
    const frame = async (lock: string) => {
        const ports = memoryPorts();
        connect(ports.host);
        ports.frame.onMessage(() => undefined);
        ports.frame.post(hello("ann", lock));
        ports.frame.post({ t: "attach", ch: "1", app: "tokens" });
        said.set(lock, ports.frame.post);
        await turns();
        return ports;
    };
    /** The frame that holds `lock` lets the host go: its word, then its lock. */
    const leave = async (lock: string) => {
        said.get(lock)!({ t: "bye" });
        await turns();
        gone.get(lock)!();
    };
    return { frame, connect, said, leave, made: () => made, ended: () => ended, empty: () => empty, busy: () => void (busy = true), settle: () => settle(), pass };
};

describe("a host no frame is on", () => {
    it("ends, and says so, when its last frame is gone; not before", async () => {
        const s = setup();
        await s.frame("lock-a");
        await s.frame("lock-b");
        expect(s.made()).toBe(1);
        await s.leave("lock-a");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        await s.leave("lock-b");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("does not end under a frame that has connected and not yet said who it is", async () => {
        const s = setup();
        await s.frame("lock-a");
        const arriving = memoryPorts();
        s.connect(arriving.host);
        await s.leave("lock-a");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        // It says who it is, is served by the same host, and is the last to go.
        arriving.frame.onMessage(() => undefined);
        arriving.frame.post(hello("ann", "lock-b"));
        s.said.set("lock-b", arriving.frame.post);
        await turns();
        expect(s.made()).toBe(1);
        await s.leave("lock-b");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });
});

describe("a host no frame is on, with a call under way", () => {
    it("does not end while the call is under way; it ends when the call has settled", async () => {
        const s = setup();
        await s.frame("lock-a");
        s.busy();
        await s.leave("lock-a");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        // (Time short of the bound changes nothing.)
        s.pass(LAST_CALLS_MS - 1);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        s.settle();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
        // (And once only: the bound that comes after finds it done.)
        s.pass(LAST_CALLS_MS);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("ends at the bound with the call still under way", async () => {
        const s = setup();
        await s.frame("lock-a");
        s.busy();
        await s.leave("lock-a");
        await turns();
        s.pass(LAST_CALLS_MS);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
        // (The call settling afterwards ends nothing twice.)
        s.settle();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("serves a frame that comes meanwhile, and does not end under it: not when the call settles, not at the bound", async () => {
        const s = setup();
        await s.frame("lock-a");
        s.busy();
        await s.leave("lock-a");
        await turns();
        await s.frame("lock-b");
        expect(s.made()).toBe(1);
        s.settle();
        await turns();
        s.pass(LAST_CALLS_MS);
        await turns();
        expect([s.ended(), s.empty(), s.made()]).toEqual([0, 0, 1]);
        // (When that frame goes it is asked anew, with a bound of its own.)
        await s.leave("lock-b");
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        s.pass(LAST_CALLS_MS - 1);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        s.pass(1);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("a frame that came and went again has the whole bound for what it began: the first frame's bound is void", async () => {
        const s = setup();
        await s.frame("lock-a");
        s.busy();
        await s.leave("lock-a");
        await turns();
        s.pass(LAST_CALLS_MS - 1);
        await s.frame("lock-b");
        await s.leave("lock-b");
        await turns();
        s.pass(1);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        s.pass(LAST_CALLS_MS - 1);
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("does not end, when the call settles or at the bound, under a frame that has connected and not yet said who it is", async () => {
        for (const how of ["settles", "bound"]) {
            const s = setup();
            await s.frame("lock-a");
            s.busy();
            await s.leave("lock-a");
            await turns();
            s.connect(memoryPorts().host);
            if (how === "settles") s.settle();
            else s.pass(LAST_CALLS_MS);
            await turns();
            expect([how, s.ended(), s.empty()]).toEqual([how, 0, 0]);
        }
    });
});
