// @vitest-environment node
// A START REFUSED FOR WANT OF A WASM MEMORY (room.ts; gofractally/psibase#3153): room is asked for, and the start is
// tried again; for that kind of refusal only, a bounded number of times, and never by the clock.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ROOM_ROUNDS, makeOneMemory, refusedForRoom, startWithRoom } from "./room";

/** What Chromium throws where a start is refused a memory: its kind is what is read, its words are the engine's. */
const noRoom = () => new RangeError("WebAssembly.instantiate(): Out of memory: Cannot allocate Wasm memory for new instance");

/** A start that fails with each of `failures` in turn and then gives "started"; and a `makeRoom` that counts. */
const starts = (failures: unknown[]) => {
    let tried = 0;
    let asked = 0;
    const start = async () => {
        const failure = failures[tried++];
        if (failure !== undefined) throw failure;
        return "started";
    };
    const makeRoom = async () => void asked++;
    return { start, makeRoom, tried: () => tried, asked: () => asked };
};

afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
});

describe("a start that the engine refused for want of a Wasm memory", () => {
    it("has room asked for ONCE and is tried again: what the second try gives is what the start gives", async () => {
        const s = starts([noRoom()]);
        expect(await startWithRoom(s.start, s.makeRoom)).toBe("started");
        expect([s.tried(), s.asked()]).toEqual([2, 1]);
    });

    it("that goes at once asks nobody for anything", async () => {
        const s = starts([]);
        expect(await startWithRoom(s.start, s.makeRoom)).toBe("started");
        expect([s.tried(), s.asked()]).toEqual([1, 0]);
    });

    it("refused again after the first room (somebody else let a memory go in between, and nothing was collected) has room asked for a second time, and then goes", async () => {
        const s = starts([noRoom(), noRoom()]);
        expect(await startWithRoom(s.start, s.makeRoom)).toBe("started");
        expect([s.tried(), s.asked()]).toEqual([3, 2]);
    });

    it(`refused every time has room asked for ${ROOM_ROUNDS} times and no more, and fails with the engine's own refusal, as it came`, async () => {
        const last = noRoom();
        const s = starts([noRoom(), noRoom(), last, noRoom(), noRoom()]);
        await expect(startWithRoom(s.start, s.makeRoom)).rejects.toBe(last);
        expect(ROOM_ROUNDS).toBe(2);
        expect([s.tried(), s.asked()]).toEqual([ROOM_ROUNDS + 1, ROOM_ROUNDS]);
    });

    it("is not tried again where there is nobody to ask (a host in the page itself): the refusal, once", async () => {
        const refusal = noRoom();
        const s = starts([refusal]);
        await expect(startWithRoom(s.start)).rejects.toBe(refusal);
        expect(s.tried()).toBe(1);
    });

    it("is tried again even if room could not be asked for: the person is told of the refusal, never of the asking", async () => {
        const refusal = noRoom();
        const s = starts([noRoom(), noRoom(), refusal]);
        let asked = 0;
        const broken = async () => {
            asked++;
            throw new Error("the page is gone");
        };
        await expect(startWithRoom(s.start, broken)).rejects.toBe(refusal);
        expect([s.tried(), asked]).toEqual([3, 2]);
    });
});

describe("a start that failed for another reason", () => {
    const others: [string, () => unknown][] = [
        ["a module that does not link", () => new WebAssembly.LinkError("WebAssembly.instantiate(): Import #0 \"psi\" \"send\": function import requires a callable")],
        ["a module that trapped as it started", () => new WebAssembly.RuntimeError("unreachable")],
        ["a module that is not one", () => new WebAssembly.CompileError("expected magic word")],
        ["a file that could not be had", () => new Error("refused: the node did not give shop's client plugin (503)")],
        ["a refusal in the engine's WORDS only, of another kind", () => new Error("WebAssembly.instantiate(): Out of memory: Cannot allocate Wasm memory for new instance")],
        ["a wrong argument", () => new TypeError("WebAssembly.instantiate(): Argument 0 must be a buffer source")],
        ["something that is no error at all", () => "Out of memory"],
    ];
    for (const [what, make] of others)
        it(`(${what}) asks nobody for room and is not tried again: it fails as it came`, async () => {
            const failure = make();
            const s = starts([failure]);
            await expect(startWithRoom(s.start, s.makeRoom)).rejects.toBe(failure);
            expect([s.tried(), s.asked()]).toEqual([1, 0]);
        });

    it("AFTER room was made once is not followed by a second asking", async () => {
        const failure = new WebAssembly.LinkError("does not link");
        const s = starts([noRoom(), failure]);
        await expect(startWithRoom(s.start, s.makeRoom)).rejects.toBe(failure);
        expect([s.tried(), s.asked()]).toEqual([2, 1]);
    });

    it("the kind is all that is read", () => {
        expect(refusedForRoom(new RangeError("anything"))).toBe(true);
        expect(refusedForRoom(new Error("WebAssembly.Memory(): could not allocate memory"))).toBe(false);
        expect(refusedForRoom({ name: "RangeError", message: "Out of memory" })).toBe(false);
        expect(refusedForRoom(undefined)).toBe(false);
    });
});

describe("nothing is started by the clock", () => {
    it("the second try waits for the pages' answer, however long that takes, and comes with it and not before", async () => {
        vi.useFakeTimers();
        const timers = vi.spyOn(globalThis, "setTimeout");
        const intervals = vi.spyOn(globalThis, "setInterval");
        const s = starts([noRoom()]);
        let answer!: () => void;
        let asked = 0;
        const makeRoom = () => new Promise<void>((resolve) => (asked++, (answer = resolve)));
        const started = startWithRoom(s.start, makeRoom);
        await vi.advanceTimersByTimeAsync(0);
        expect([s.tried(), asked]).toEqual([1, 1]);
        // (An hour of nothing: no second try, and nobody asked a second time.)
        await vi.advanceTimersByTimeAsync(3_600_000);
        expect([s.tried(), asked]).toEqual([1, 1]);
        answer();
        expect(await started).toBe("started");
        expect([s.tried(), asked]).toEqual([2, 1]);
        expect(timers).not.toHaveBeenCalled();
        expect(intervals).not.toHaveBeenCalled();
    });

    it("a start that failed for good is not tried again later by itself", async () => {
        vi.useFakeTimers();
        const s = starts([noRoom(), noRoom(), noRoom(), noRoom()]);
        await expect(startWithRoom(s.start, s.makeRoom)).rejects.toBeInstanceOf(RangeError);
        await vi.advanceTimersByTimeAsync(3_600_000);
        expect([s.tried(), s.asked()]).toEqual([3, 2]);
    });
});

describe("what a page does when its host asks it for room", () => {
    it("makes ONE memory, of no page, and keeps nothing of it", () => {
        const made: unknown[] = [];
        const Real = WebAssembly.Memory;
        vi.spyOn(WebAssembly, "Memory").mockImplementation(function (this: unknown, descriptor: WebAssembly.MemoryDescriptor) {
            made.push(descriptor);
            return new Real(descriptor);
        } as never);
        expect(makeOneMemory()).toBeUndefined();
        expect(made).toEqual([{ initial: 0 }]);
    });

    it("a making the engine refuses even so (the tab is full of memories that ARE in use) is not an error of the page's: the host's start says what is wrong", () => {
        let tried = 0;
        vi.spyOn(WebAssembly, "Memory").mockImplementation(function () {
            tried++;
            throw new RangeError("WebAssembly.Memory(): could not allocate memory");
        } as never);
        expect(() => makeOneMemory()).not.toThrow();
        expect(tried).toBe(1);
    });
});
