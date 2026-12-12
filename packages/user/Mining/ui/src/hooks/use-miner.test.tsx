// @vitest-environment happy-dom
//
// STOP, at the page's state (gofractally/psibase#2506): what the person
// pressed is what happens. After Stop no thread is left, nothing asks the
// chain again (no new commitment, no `note`), no timer of the miner is
// left, a proof found by a batch that was already running is not sent,
// and Start works again. The same when the page is hidden (unless the
// person chose to keep mining), and when the session ends.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeDrawn, FakeWorker, fakePlugin } from "@/test/fakes";

import { useMiner } from "./use-miner";

type Shown = ReturnType<typeof useMiner>;

let root: Root | undefined;
/** What the hook answered at its last render. */
let m: Shown;

const mount = async (plugin: ReturnType<typeof fakePlugin>["plugin"]) => {
    const Page = () => {
        m = useMiner(plugin);
        return null;
    };
    root = createRoot(document.createElement("div"));
    await act(async () => root!.render(<Page />));
};
/** Time passes, and everything that was waiting on it runs. */
const pass = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
const press = (what: () => unknown) => act(async () => void (await what()));
const hide = (hidden: boolean) =>
    act(async () => {
        Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
        document.dispatchEvent(new Event("visibilitychange"));
        await vi.advanceTimersByTimeAsync(0);
    });
/** The browser says whether the page is drawn: false when the dock has another app in front. */
const drawn = (is: boolean) =>
    act(async () => {
        FakeDrawn.say(is);
        await vi.advanceTimersByTimeAsync(0);
    });
/** Every thread says it is loaded, as a real one does. */
const ready = () => act(async () => FakeWorker.alive().forEach((w) => w.say({ kind: "ready" })));
const proof = () => new Uint8Array(80).fill(7);

beforeEach(() => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    FakeWorker.reset();
    vi.stubGlobal("Worker", FakeWorker);
    FakeDrawn.reset();
    vi.stubGlobal("IntersectionObserver", FakeDrawn);
    Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date", "performance"] });
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = undefined;
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("before the press", () => {
    it("runs nothing: no thread, no call of the plugin, no timer", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await pass(10_000);
        expect(FakeWorker.made).toHaveLength(0);
        expect(fake.calls).toEqual([]);
        expect(vi.getTimerCount()).toBe(0);
    });
});

describe("Stop", () => {
    it("ends every thread at once and leaves no timer of the miner", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(8));
        await press(m.start);
        await ready();
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive()).toHaveLength(8);
        await pass(7000);
        await press(m.stop);
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(m.phase).toBe("idle");
        expect(m.rate).toBe(0);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("asks the chain nothing afterwards: no new commitment, no note, no thread", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await pass(7000);
        await press(m.stop);
        const asked = fake.calls.length;
        const made = FakeWorker.made.length;
        await pass(120_000);
        expect(fake.calls.length).toBe(asked);
        expect(FakeWorker.made.length).toBe(made);
        expect(FakeWorker.alive()).toHaveLength(0);
    });

    it("does not send a proof found by a batch that was already running", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(2));
        await press(m.start);
        await ready();
        const [first, second] = FakeWorker.made;
        await act(async () => first!.say({ kind: "found", id: 1, header: proof() }));
        expect(fake.count("submit")).toBe(1);
        await press(m.stop);
        // The second thread's batch ends with a proof after Stop was pressed.
        await act(async () => {
            second!.say({ kind: "hashes", id: 1, count: 5_000_000 });
            second!.say({ kind: "found", id: 1, header: proof() });
        });
        await pass(10_000);
        expect(fake.count("submit")).toBe(1);
        expect(m.found).toHaveLength(1);
        expect(m.total).toBe(0);
    });

    it("pressed while Start is still reading the work: nothing starts when the work arrives", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        fake.holdWork();
        await press(() => void m.start());
        expect(m.phase).toBe("starting");
        await press(m.stop);
        expect(m.phase).toBe("idle");
        await act(async () => fake.letWork());
        await pass(10_000);
        expect(FakeWorker.made).toHaveLength(0);
        expect(m.phase).toBe("idle");
        expect(vi.getTimerCount()).toBe(0);
    });

    it("pressed while the chain is being asked for the newest block: the answer starts nothing", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        fake.holdWork();
        await pass(3000); // the reading of the work is now in flight
        expect(fake.count("work")).toBe(2);
        await press(m.stop);
        const made = FakeWorker.made.length;
        await act(async () => fake.letWork());
        await pass(10_000);
        expect(FakeWorker.made.length).toBe(made);
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(fake.count("collect")).toBe(0);
        expect(m.phase).toBe("idle");
    });

    it("then Start: mining goes on, on fresh work", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(4));
        await press(m.start);
        await ready();
        await press(m.stop);
        await pass(30_000);
        await press(m.start);
        await ready();
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive()).toHaveLength(4);
        // Its threads hash for the work read at the second press, and are counted.
        expect(FakeWorker.alive()[0]!.given.at(-1)!.id).toBe(2);
        await act(async () => FakeWorker.alive()[0]!.say({ kind: "hashes", id: 2, count: 1000 }));
        expect(m.total).toBe(1000);
        await act(async () => FakeWorker.alive()[0]!.say({ kind: "found", id: 2, header: proof() }));
        expect(fake.count("submit")).toBe(1);
    });
});

describe("proofs found faster than they can be sent (a faucet's target, many threads)", () => {
    const numbered = (n: number) => new Uint8Array(80).fill(n);
    const sent = (fake: ReturnType<typeof fakePlugin>) => fake.calls.filter((c) => c.method === "submit").map((c) => parseInt((c.args as { header: string }).header.slice(0, 2), 16));
    const find = (n: number) => act(async () => FakeWorker.alive()[0]!.say({ kind: "found", id: 1, header: numbered(n) }));

    it("are sent one at a time, in the order found", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        fake.holdSubmit();
        for (const n of [1, 2, 3]) await find(n);
        expect(sent(fake)).toEqual([1]);
        await act(async () => void fake.letSubmit());
        expect(sent(fake)).toEqual([1, 2]);
        await act(async () => void fake.letSubmit());
        await act(async () => void fake.letSubmit());
        expect(sent(fake)).toEqual([1, 2, 3]);
        expect(m.found).toHaveLength(3);
    });

    it("Stop: those not yet sent are dropped, and the one being sent is the last", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        fake.holdSubmit();
        for (const n of [1, 2, 3, 4, 5]) await find(n);
        await press(m.stop);
        while (fake.letSubmit()) await pass(0);
        await pass(60_000);
        expect(sent(fake)).toEqual([1]);
        // The one that was sent is shown.
        expect(m.found).toHaveLength(1);
    });

    it("hidden: those not yet sent are dropped as well", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        fake.holdSubmit();
        for (const n of [1, 2, 3]) await find(n);
        await hide(true);
        while (fake.letSubmit()) await pass(0);
        await pass(10_000);
        expect(sent(fake)).toEqual([1]);
    });

    it("at most 16 wait: of more, the oldest, which go stale first, are dropped", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        fake.holdSubmit();
        for (let n = 1; n <= 40; n++) await find(n);
        while (fake.letSubmit()) await pass(0);
        // The one that was being sent, and the 16 newest.
        expect(sent(fake)).toEqual([1, ...Array.from({ length: 16 }, (_, i) => 25 + i)]);
    });
});

describe("the page is hidden", () => {
    it("pauses: no thread, no new commitment, no note; a proof of a batch that was running is dropped", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(2));
        await press(m.start);
        await ready();
        const [, running] = FakeWorker.made;
        await hide(true);
        expect(m.phase).toBe("paused");
        expect(FakeWorker.alive()).toHaveLength(0);
        await act(async () => running!.say({ kind: "found", id: 1, header: proof() }));
        const work = fake.count("work");
        await pass(120_000);
        expect(fake.count("work")).toBe(work);
        expect(fake.count("submit")).toBe(0);
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(m.rate).toBe(0);
    });

    it("and seen again: the work is read anew and the threads start", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(2));
        await press(m.start);
        await ready();
        await hide(true);
        await pass(60_000);
        const work = fake.count("work");
        await hide(false);
        await ready();
        expect(m.phase).toBe("mining");
        expect(fake.count("work")).toBe(work + 1);
        expect(FakeWorker.alive()).toHaveLength(2);
        expect(FakeWorker.alive()[0]!.given.at(-1)!.id).toBe(2);
    });

    it("Stop pressed while paused is a stop: seeing the page again starts nothing", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await hide(true);
        await press(m.stop);
        expect(vi.getTimerCount()).toBe(0);
        await hide(false);
        await pass(10_000);
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(m.phase).toBe("idle");
    });

    it("keeps mining when the person chose that", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setKeepGoing(true));
        await press(m.start);
        await ready();
        await hide(true);
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive().length).toBeGreaterThan(0);
        const work = fake.count("work");
        await pass(3000);
        expect(fake.count("work")).toBe(work + 1);
    });
});

describe("in the dock, another app is brought to the front (the page's frame is kept, and not drawn)", () => {
    it("pauses as a hidden page does: no thread, the work not read, proofs in line dropped", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(4));
        await press(m.start);
        await ready();
        const [running] = FakeWorker.made;
        await drawn(false);
        expect(m.phase).toBe("paused");
        expect(FakeWorker.alive()).toHaveLength(0);
        await act(async () => running!.say({ kind: "found", id: 1, header: proof() }));
        const work = fake.count("work");
        await pass(120_000);
        expect(fake.count("work")).toBe(work);
        expect(fake.count("submit")).toBe(0);
        expect(FakeWorker.alive()).toHaveLength(0);
    });

    it("and brought back: the work is read anew and the threads start", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setThreads(4));
        await press(m.start);
        await ready();
        await drawn(false);
        await pass(60_000);
        await drawn(true);
        await ready();
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive()).toHaveLength(4);
        expect(FakeWorker.alive()[0]!.given.at(-1)!.id).toBe(2);
    });

    it("stays paused while either holds: brought back in a tab that is hidden", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await drawn(false);
        await hide(true);
        await drawn(true);
        expect(m.phase).toBe("paused");
        expect(FakeWorker.alive()).toHaveLength(0);
        await hide(false);
        await ready();
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive().length).toBeGreaterThan(0);
    });

    it("keeps mining when the person chose that", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await act(async () => m.setKeepGoing(true));
        await press(m.start);
        await ready();
        await drawn(false);
        expect(m.phase).toBe("mining");
        expect(FakeWorker.alive().length).toBeGreaterThan(0);
    });

    it("Stop is still a stop: brought back, nothing starts", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await drawn(false);
        await press(m.stop);
        await drawn(true);
        await pass(10_000);
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(m.phase).toBe("idle");
        expect(vi.getTimerCount()).toBe(0);
    });
});

describe("the session ends (signed out, or another account)", () => {
    it("stops as Stop does, and what was found is shown no more", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await act(async () => FakeWorker.alive()[0]!.say({ kind: "found", id: 1, header: proof() }));
        const late = FakeWorker.alive()[0]!;
        await act(async () => fake.endSession());
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(m.phase).toBe("idle");
        expect(m.found).toEqual([]);
        expect(vi.getTimerCount()).toBe(0);
        const asked = fake.calls.length;
        await act(async () => late.say({ kind: "found", id: 1, header: proof() }));
        await pass(60_000);
        expect(fake.calls.length).toBe(asked);
    });
});

describe("the page goes away", () => {
    it("ends every thread and every timer with it", async () => {
        const fake = fakePlugin();
        await mount(fake.plugin);
        await press(m.start);
        await ready();
        await act(async () => root!.unmount());
        root = undefined;
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(vi.getTimerCount()).toBe(0);
    });
});
