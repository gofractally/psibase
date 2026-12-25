// THE PAGE HAS NO CLOCK. What keeps it current is the escrow's events; where the node sends none the page says
// "Not live" and reads again at the person's moment (the page comes to the front, they go to another place in
// it, they press Check) and never because time passed (gofractally/psibase#2858).
//
// Each case below fails on a timer the page had: asking a full node again after 30 to 60 s, connecting again
// after a pause, asking the head block every 300 ms after an event, every query again every 10 s (5 s for a
// ticket whose answer was refused), and react-query's own three tries of a read that failed.
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { OwnEvents } from "../../../../CommonApi/common/packages/common-lib/src/messaging/own-events";
import { type LiveState, asOf, oldestRead, startLive } from "./live";
import { READ, TICKET_READ } from "./reads";

// react-query decides that it is "on a server" (where it neither retries nor repeats) by whether there is a
// window when it is first loaded: it is given one, as in a browser, before it is.
vi.hoisted(() => {
    (globalThis as { window?: unknown }).window = { addEventListener() {}, removeEventListener() {} };
});

const TEN_MINUTES = 10 * 60 * 1000;

/** The supervisor's stream and the dock's word, as the page's module is given them. */
const page = () => {
    const streams: { send: (message: OwnEvents) => void; stopped: boolean }[] = [];
    const states: LiveState[] = [];
    const floors: number[] = [];
    const shown = new Set<() => void>();
    let reads = 0;
    const live = startLive({
        subscribe: (onMessage) => {
            const stream = { send: onMessage, stopped: false };
            streams.push(stream);
            return () => void (stream.stopped = true);
        },
        floor: (block) => void floors.push(block),
        read: () => void reads++,
        onState: (state) => void states.push(state),
        onShown: (handler) => {
            shown.add(handler);
            return () => void shown.delete(handler);
        },
    });
    return {
        live,
        streams,
        states,
        floors,
        shown,
        reads: () => reads,
        /** What the newest stream is told. */
        send: (message: OwnEvents) => streams[streams.length - 1]!.send(message),
        /** The page comes to the front. */
        front: () => [...shown].forEach((handler) => handler()),
        state: () => states[states.length - 1],
    };
};

/** Nothing is waiting to run, and ten minutes on nothing has been asked that was not asked before. */
const noClock = async (p: ReturnType<typeof page>) => {
    await vi.advanceTimersByTimeAsync(0);
    expect(vi.getTimerCount()).toBe(0);
    const before = { streams: p.streams.length, reads: p.reads() };
    await vi.advanceTimersByTimeAsync(TEN_MINUTES);
    expect({ streams: p.streams.length, reads: p.reads() }).toEqual(before);
    expect(vi.getTimerCount()).toBe(0);
};

beforeEach(() => void vi.useFakeTimers({ toFake: ["setTimeout", "setInterval", "clearTimeout", "clearInterval", "Date"] }));
afterEach(() => void vi.useRealTimers());

describe("the stream of the escrow's events", () => {
    it("is asked for once as the page is drawn, with no timer", async () => {
        const p = page();
        expect(p.streams.length).toBe(1);
        expect(p.reads()).toBe(0);
        await noClock(p);
    });

    it("live: the answer came; what the page read is read again once, at the answer's block or after", async () => {
        const p = page();
        p.send({ kind: "result", block: 40, status: 200, body: "{}" });
        expect(p.state()).toBe("live");
        expect(p.floors).toEqual([40]);
        expect(p.reads()).toBe(1);
        await noClock(p);
    });

    it("an event: read again at once at the event's block or after (the floor), the head block never asked for on a timer", async () => {
        const p = page();
        p.send({ kind: "result", block: 40, status: 200, body: "{}" });
        p.send({ kind: "events", block: 41, bodies: [new Uint8Array([1])] });
        expect(p.floors).toEqual([40, 41]);
        expect(p.reads()).toBe(2);
        await noClock(p);
    });

    it("a full node: not live, and the node is not asked again however long the page stays open", async () => {
        const p = page();
        p.send({ kind: "result", block: 40, status: 200, body: "{}" });
        p.send({ kind: "closed", full: true });
        expect(p.state()).toBe("not live");
        expect(p.streams.length).toBe(1);
        await noClock(p);
    });

    it("a refused connection: not live, and no pause after which it is made again", async () => {
        const p = page();
        p.send({ kind: "closed" });
        expect(p.state()).toBe("not live");
        await noClock(p);
        expect(p.streams.length).toBe(1);
    });

    it("a query the node refused: not live, not asked again by itself", async () => {
        const p = page();
        p.send({ kind: "result", block: 40, status: 500, body: "" });
        expect(p.state()).toBe("not live");
        expect(p.streams[0]!.stopped).toBe(true);
        expect(p.reads()).toBe(0);
        await noClock(p);
        expect(p.streams.length).toBe(1);
    });

    it("events were lost while live (a gap, a reset): asked for again at once, once, with no timer", async () => {
        for (const kind of ["gap", "reset"] as const) {
            const p = page();
            p.send({ kind: "result", block: 40, status: 200, body: "{}" });
            p.send({ kind, block: 41 });
            expect(p.streams.length).toBe(2);
            expect(p.streams[0]!.stopped).toBe(true);
            expect(vi.getTimerCount()).toBe(0);
            // Lost again before the new stream answered: that is not asked for a third time.
            p.send({ kind, block: 41 });
            expect(p.streams.length).toBe(2);
            expect(p.state()).toBe("not live");
            await noClock(p);
        }
    });
});

describe("read again at the person's moment, and at no other", () => {
    it("not live: the page comes to the front, or the person goes somewhere or presses Check: the stream is asked for and the page read", async () => {
        const p = page();
        p.send({ kind: "closed", full: true });
        await noClock(p);
        expect([p.streams.length, p.reads()]).toEqual([1, 0]);

        p.front();
        expect([p.streams.length, p.reads()]).toEqual([2, 1]);
        expect(p.state()).toBe("connecting");
        // (Asked for already: a second moment before the answer asks for nothing more.)
        p.front();
        expect([p.streams.length, p.reads()]).toEqual([2, 1]);

        p.send({ kind: "closed", full: true });
        expect(p.state()).toBe("not live");
        p.live.check();
        expect([p.streams.length, p.reads()]).toEqual([3, 2]);
        await noClock(p);
    });

    it("live: the events keep the page current, and coming to the front asks for nothing", async () => {
        const p = page();
        p.send({ kind: "result", block: 40, status: 200, body: "{}" });
        p.front();
        p.live.check();
        expect([p.streams.length, p.reads()]).toEqual([1, 1]);
    });

    it("stopped (another account, the page left): nothing more is asked, heard or said", async () => {
        const p = page();
        p.send({ kind: "closed" });
        p.live.stop();
        expect(p.shown.size).toBe(0);
        p.live.check();
        p.streams[0]!.send({ kind: "result", block: 40, status: 200, body: "{}" });
        expect([p.streams.length, p.reads()]).toEqual([1, 0]);
        expect(p.state()).toBe("not live");
        await noClock(p);
    });
});

describe("a read of the page (react-query, with the page's own options)", () => {
    const observed = async (options: object, queryFn: () => Promise<unknown>) => {
        const { QueryClient, QueryObserver } = await import("@tanstack/react-query");
        const client = new QueryClient();
        const observer = new QueryObserver(client, { queryKey: ["escrow", "alice", "x"], queryFn, ...options });
        const stop = observer.subscribe(() => {});
        return { observer, stop };
    };

    for (const [name, options] of [
        ["agents, tickets, what waits", READ],
        ["a ticket", TICKET_READ],
    ] as const) {
        it(`${name}: answered once, and not asked again while the page stays open`, async () => {
            const queryFn = vi.fn(async () => "answer");
            const { observer, stop } = await observed(options, queryFn);
            await vi.advanceTimersByTimeAsync(0);
            expect(observer.getCurrentResult().data).toBe("answer");
            expect(vi.getTimerCount()).toBe(0);
            await vi.advanceTimersByTimeAsync(TEN_MINUTES);
            expect(queryFn).toHaveBeenCalledTimes(1);
            stop();
        });

        it(`${name}: refused (a full node, an index being built): the error is shown and it is not tried again by itself`, async () => {
            const queryFn = vi.fn(async () => {
                throw new Error("refused");
            });
            const { observer, stop } = await observed(options, queryFn);
            await vi.advanceTimersByTimeAsync(0);
            expect(vi.getTimerCount()).toBe(0);
            expect(observer.getCurrentResult().error).toEqual(new Error("refused"));
            await vi.advanceTimersByTimeAsync(TEN_MINUTES);
            expect(queryFn).toHaveBeenCalledTimes(1);
            stop();
        });
    }
});

describe("as of when", () => {
    it("the time of the read, to the minute", () => {
        expect(asOf(Date.UTC(2026, 11, 20, 14, 5, 59), "en-GB", "UTC")).toBe("as of 14:05");
    });
    it("of several reads on the page, the oldest; none where nothing was read", () => {
        expect(oldestRead([3000, 0, 1000, 2000])).toBe(1000);
        expect(oldestRead([0])).toBeNull();
        expect(oldestRead([])).toBeNull();
    });
});

// What the cases above cannot see: a timer written straight into a page or a hook, past the two modules.
describe("the page's own source", () => {
    const src = path.resolve(__dirname, "..");
    const files = (fs.readdirSync(src, { recursive: true }) as string[])
        .filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file))
        .map((file) => ({ file: file.split(path.sep).join("/"), text: fs.readFileSync(path.join(src, file), "utf8") }));
    /** The words, without the comments that speak of them. */
    const code = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/.*$/gm, "$1");

    it("sets no timer and repeats nothing", () => {
        expect(files.length).toBeGreaterThan(10);
        const found = files.flatMap(({ file, text }) =>
            (code(text).match(/\b(setTimeout|setInterval|requestAnimationFrame|useInterval|useTimeout|refetchInterval: (?!false)|retry: (?!false)|retryDelay|dock\.every)\S*/g) ?? []).map((word) => `${file}: ${word}`),
        );
        expect(found).toEqual([]);
    });

    it("draws a clock in one place only: a ticket's deadlines, which ask the node nothing", () => {
        expect(files.filter(({ text }) => /useNowUnix/.test(code(text))).map(({ file }) => file)).toEqual(["components/ticket-card.tsx"]);
    });

    it("gives every read the page's options", () => {
        const hooks = code(files.find(({ file }) => file === "hooks/use-escrow.ts")!.text);
        const reads = hooks.match(/useQuery\(\{/g) ?? [];
        expect(reads.length).toBeGreaterThan(5);
        expect((hooks.match(/\.\.\.(READ|TICKET_READ),/g) ?? []).length).toBe(reads.length);
        // And reads nowhere else.
        expect(files.filter(({ file, text }) => file !== "hooks/use-escrow.ts" && /\buseQuery\(/.test(code(text))).map(({ file }) => file)).toEqual([]);
    });
});
