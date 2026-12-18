// A HOST NO FRAME IS ON ENDS (remote.ts `lastGone`): when the last frame that was on it is gone (it let the host go
// because the account in front changed, or the frame itself is gone), the host is ended, with every plugin instance
// it started, and whoever runs it is told (a shared worker closes itself). While another frame is on it, it stays.
import { describe, expect, it } from "vitest";

import type { ClientHost } from "./host";
import { type ToHost, memoryPorts, serveHost } from "./remote";

const hello = (user: string, lock: string): Extract<ToHost, { t: "hello" }> => ({ t: "hello", user, token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock });
const turns = async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
};

const setup = () => {
    const gone = new Map<string, () => void>();
    let made = 0;
    let ended = 0;
    let empty = 0;
    const connect = serveHost(
        async () => {
            made += 1;
            return { attach: () => undefined, detach: () => undefined, notBelow: () => undefined, renewed: () => undefined, end: () => void (ended += 1) } as unknown as ClientHost;
        },
        (lock, run) => void gone.set(lock, run),
        undefined,
        undefined,
        () => void (empty += 1),
    );
    /** A frame connects and says who it is. */
    const frame = async (lock: string) => {
        const ports = memoryPorts();
        connect(ports.host);
        ports.frame.onMessage(() => undefined);
        ports.frame.post(hello("ann", lock));
        ports.frame.post({ t: "attach", ch: "1", app: "tokens" });
        await turns();
        return ports;
    };
    return { frame, connect, gone, made: () => made, ended: () => ended, empty: () => empty };
};

describe("a host no frame is on", () => {
    it("ends, and says so, when its last frame is gone; not before", async () => {
        const s = setup();
        await s.frame("lock-a");
        await s.frame("lock-b");
        expect(s.made()).toBe(1);
        s.gone.get("lock-a")!();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        s.gone.get("lock-b")!();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });

    it("does not end under a frame that has connected and not yet said who it is", async () => {
        const s = setup();
        await s.frame("lock-a");
        const arriving = memoryPorts();
        s.connect(arriving.host);
        s.gone.get("lock-a")!();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([0, 0]);
        // It says who it is, is served by the same host, and is the last to go.
        arriving.frame.onMessage(() => undefined);
        arriving.frame.post(hello("ann", "lock-b"));
        await turns();
        expect(s.made()).toBe(1);
        s.gone.get("lock-b")!();
        await turns();
        expect([s.ended(), s.empty()]).toEqual([1, 1]);
    });
});
