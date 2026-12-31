// @vitest-environment node
// ROOM FOR A WASM MEMORY, FROM A HOST IN A WORKER TO ITS PAGES (remote.ts `makeRoom`, `remoteHost`; room.ts;
// gofractally/psibase#3153). The memories in the way of a worker's start are those its PAGE dropped; only a making
// in the page's own context collects them. So the host asks every frame that is on it, each makes one memory of no
// page and says so, and the start that asked goes on when each has answered or is gone.
import { afterEach, describe, expect, it, vi } from "vitest";

import type { ClientHost } from "./host";
import { type FromHost, type Port, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";
import { channelOf } from "../test/named";

const turns = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
};
const hello = (lock: string): Extract<ToHost, { t: "hello" }> => ({ t: "hello", user: "bob", token: "t", chain: "c0ffee", siblingTemplate: "https://x-app-placeholder.example/", lock });

const setup = () => {
    let services!: { makeRoom(): Promise<void> };
    const gone = new Map<string, () => void>();
    const connect = serveHost(
        async (_hello, s) => {
            services = s;
            return { attach: () => undefined, detach: () => undefined, notBelow: () => undefined, renewed: () => undefined, settled: async () => undefined, end: async () => undefined } as unknown as ClientHost;
        },
        (lock, run) => void gone.set(lock, run),
        { now: () => 0, setTimeout: () => undefined },
    );
    /** A frame as the supervisor's own code makes it: it makes room with `room` when asked. */
    const frame = async (lock: string, room?: () => void) => {
        const ports = memoryPorts();
        connect(ports.host as Port<ToHost, FromHost>);
        const host = remoteHost(ports.frame, hello(lock), async () => ({}), async () => "t", () => undefined, undefined, undefined, room);
        host.attach(channelOf({ app: "notes", send: () => undefined }));
        await turns();
    };
    /** A frame whose end is the test's own: what the host asks of it is kept, and it answers when told to. */
    const bare = async (lock: string) => {
        const ports = memoryPorts();
        connect(ports.host as Port<ToHost, FromHost>);
        const asked: FromHost[] = [];
        ports.frame.onMessage((message) => void asked.push(message));
        ports.frame.post(hello(lock));
        ports.frame.post({ t: "attach", ch: "1", app: "notes" });
        await turns();
        return { asks: () => asked.flatMap((m) => (m.t === "make-room" ? [m.n] : [])), say: (message: ToHost) => ports.frame.post(message) };
    };
    return { services: () => services, frame, bare, gone };
};

/** Whether `work` has resolved by now. */
const settledBy = async (work: Promise<void>) => {
    let done = false;
    void work.then(() => (done = true));
    await turns();
    return done;
};

afterEach(() => vi.restoreAllMocks());

describe("a host in the worker that was refused a Wasm memory", () => {
    it("asks its frame ONCE, the frame makes room IN ITS OWN CONTEXT once and says so, and the host's start goes on then", async () => {
        const s = setup();
        let made = 0;
        await s.frame("a", () => void made++);
        expect(made).toBe(0);
        await s.services().makeRoom();
        expect(made).toBe(1);
        await s.services().makeRoom();
        expect(made).toBe(2);
    });

    it("asks EVERY frame that is on it (which of them shares its tab it cannot see), each once, and waits for each of them", async () => {
        const s = setup();
        const made: string[] = [];
        await s.frame("a", () => void made.push("a"));
        const slow = await s.bare("b");
        await s.frame("c", () => void made.push("c"));
        const room = s.services().makeRoom();
        expect(await settledBy(room)).toBe(false);
        expect(made).toEqual(["a", "c"]);
        expect(slow.asks().length).toBe(1);
        slow.say({ t: "room-made", n: slow.asks()[0] });
        expect(await settledBy(room)).toBe(true);
    });

    it("is not answered by an answer to ANOTHER asking, nor by one frame answering twice", async () => {
        const s = setup();
        const first = await s.bare("a");
        const second = await s.bare("b");
        const room = s.services().makeRoom();
        await turns();
        const n = first.asks()[0];
        expect(second.asks()).toEqual([n]);
        first.say({ t: "room-made", n: n + 1000 });
        second.say({ t: "room-made", n: n + 1000 });
        expect(await settledBy(room)).toBe(false);
        first.say({ t: "room-made", n });
        first.say({ t: "room-made", n });
        expect(await settledBy(room)).toBe(false);
        second.say({ t: "room-made", n });
        expect(await settledBy(room)).toBe(true);
    });

    it("a frame that GOES before it answered has answered: the start does not wait for a page that is no more", async () => {
        const s = setup();
        const stays = await s.bare("a");
        await s.bare("b");
        const room = s.services().makeRoom();
        await turns();
        stays.say({ t: "room-made", n: stays.asks()[0] });
        expect(await settledBy(room)).toBe(false);
        s.gone.get("b")!();
        expect(await settledBy(room)).toBe(true);
    });

    it("a frame that comes AFTER the asking is not waited for", async () => {
        const s = setup();
        const first = await s.bare("a");
        const room = s.services().makeRoom();
        await turns();
        const late = await s.bare("b");
        expect(late.asks()).toEqual([]);
        first.say({ t: "room-made", n: first.asks()[0] });
        expect(await settledBy(room)).toBe(true);
    });

    it("with NO frame on it there is nobody to ask: the start goes on at once", async () => {
        const s = setup();
        await s.bare("a");
        s.gone.get("a")!();
        await turns();
        expect(await settledBy(s.services().makeRoom())).toBe(true);
    });

    it("a frame that was given nothing of its own makes ONE memory of no page", async () => {
        const s = setup();
        const made: unknown[] = [];
        const Real = WebAssembly.Memory;
        vi.spyOn(WebAssembly, "Memory").mockImplementation(function (this: unknown, descriptor: WebAssembly.MemoryDescriptor) {
            made.push(descriptor);
            return new Real(descriptor);
        } as never);
        await s.frame("a");
        expect(made).toEqual([]);
        await s.services().makeRoom();
        expect(made).toEqual([{ initial: 0 }]);
    });
});
