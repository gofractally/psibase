// @vitest-environment node
// The record of the user's last transaction's block that outlives a host
// (floor-record.ts): what a frame writes when a receipt passes, what a frame
// states to a host it greets, and that `clearHostState()` removes it.
import { afterEach, describe, expect, it } from "vitest";

import { FLOOR_STATED_MS, freshFloor, hostFloorKey, recordFloor, statedBlock } from "./floor-record";
import { HOST_FLOOR_PREFIX, HOST_IDENTITY_KEY, clearHostState } from "./storage-keys";

/** A localStorage: the items by name. */
const storage = (items: Record<string, string> = {}) => {
    const map = new Map(Object.entries(items));
    return {
        map,
        getItem: (name: string) => map.get(name) ?? null,
        setItem: (name: string, value: string) => void map.set(name, String(value)),
        removeItem: (name: string) => void map.delete(name),
        key: (i: number) => [...map.keys()][i] ?? null,
        get length() {
            return map.size;
        },
    };
};
const CHAIN = "c0ffee";
const T = 1_800_000_000_000;

describe("the record a frame writes when a receipt passes", () => {
    it("is the block and the time, two numbers, under the chain and the user: nothing else", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379, floor: 379 }, T);
        expect([...s.map.keys()]).toEqual([`psibase-client-host-floor:${CHAIN}:alice`]);
        expect(hostFloorKey(CHAIN, "alice")).toBe(`${HOST_FLOOR_PREFIX}${CHAIN}:alice`);
        expect(JSON.parse(s.map.get(hostFloorKey(CHAIN, "alice"))!)).toEqual({ floor: 379, at: T });
    });
    it("takes the block to read from where the receipt names no block, as the host does", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 0, floor: 380 }, T);
        expect(freshFloor(s, CHAIN, "alice", T)).toBe(380);
    });
    it("is not written for a receipt that names no block at all, for nobody, or where there is no storage; a store that refuses is not an error", () => {
        const s = storage();
        for (const receipt of [{}, { block: 0, floor: 0 }, { block: NaN }, { block: -1, floor: 1.5 }, { block: "379" }, { block: 2 ** 32 }]) recordFloor(s, CHAIN, "alice", receipt, T);
        recordFloor(s, CHAIN, "", { block: 379 }, T);
        expect(s.map.size).toBe(0);
        recordFloor(undefined, CHAIN, "alice", { block: 379 }, T);
        const refusing = {
            getItem: () => {
                throw new Error("refused");
            },
            setItem: () => {
                throw new Error("refused");
            },
        };
        expect(() => recordFloor(refusing, CHAIN, "alice", { block: 379 }, T)).not.toThrow();
        expect(freshFloor(refusing, CHAIN, "alice", T)).toBeUndefined();
        expect(freshFloor(undefined, CHAIN, "alice", T)).toBeUndefined();
    });
    it("only rises while the record before it is young (two tabs' receipts out of order); an OLD higher number is not kept", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 381 }, T);
        recordFloor(s, CHAIN, "alice", { block: 380 }, T + 500);
        expect(JSON.parse(s.map.get(hostFloorKey(CHAIN, "alice"))!)).toEqual({ floor: 381, at: T + 500 });
        // (A network made again under the same id, long after: its blocks start over.)
        recordFloor(s, CHAIN, "alice", { block: 12 }, T + 500 + FLOOR_STATED_MS);
        expect(JSON.parse(s.map.get(hostFloorKey(CHAIN, "alice"))!)).toEqual({ floor: 12, at: T + 500 + FLOOR_STATED_MS });
    });
});

describe("what a frame states to the host it greets", () => {
    it("is the record's block while the record is young", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        expect(freshFloor(s, CHAIN, "alice", T)).toBe(379);
        expect(freshFloor(s, CHAIN, "alice", T + 800)).toBe(379);
        expect(freshFloor(s, CHAIN, "alice", T + FLOOR_STATED_MS - 1)).toBe(379);
    });
    it("AN OLD RECORD IS NOT STATED: about ten seconds after the receipt it is absent (a stale block would hold every read)", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        expect(FLOOR_STATED_MS).toBe(10_000);
        expect(freshFloor(s, CHAIN, "alice", T + FLOOR_STATED_MS)).toBeUndefined();
        expect(freshFloor(s, CHAIN, "alice", T + 3_600_000)).toBeUndefined();
    });
    it("a record from the FUTURE (the clock was set back) is not stated", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        expect(freshFloor(s, CHAIN, "alice", T - 1)).toBeUndefined();
    });
    it("is one user's on one network: another user, another chain and nobody are told nothing", () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        expect(freshFloor(s, CHAIN, "bob", T)).toBeUndefined();
        expect(freshFloor(s, "beef", "alice", T)).toBeUndefined();
        expect(freshFloor(s, CHAIN, "", T)).toBeUndefined();
    });
    it("GARBAGE IS ABSENT: anything but two whole numbers in range", () => {
        const at = T;
        for (const text of [
            "",
            "379",
            "null",
            "[379]",
            "{",
            "not json",
            JSON.stringify({ floor: 379 }),
            JSON.stringify({ at }),
            JSON.stringify({ floor: "379", at }),
            JSON.stringify({ floor: 379, at: String(at) }),
            JSON.stringify({ floor: 0, at }),
            JSON.stringify({ floor: -4, at }),
            JSON.stringify({ floor: 379.5, at }),
            JSON.stringify({ floor: 2 ** 32, at }),
            JSON.stringify({ floor: 1e300, at }),
            JSON.stringify({ floor: 379, at: 0 }),
            JSON.stringify({ floor: 379, at: -1 }),
            JSON.stringify({ floor: 379, at: at + 0.5 }),
            JSON.stringify({ floor: null, at }),
            JSON.stringify([{ floor: 379, at }]),
            `{"floor":379,"at":${at},"pad":"${"x".repeat(200)}"}`,
        ])
            expect(freshFloor(storage({ [hostFloorKey(CHAIN, "alice")]: text }), CHAIN, "alice", at), text).toBeUndefined();
        // (The largest block number there is, is one.)
        expect(freshFloor(storage({ [hostFloorKey(CHAIN, "alice")]: JSON.stringify({ floor: 2 ** 32 - 1, at }) }), CHAIN, "alice", at)).toBe(2 ** 32 - 1);
    });
    it("the host's own test of a stated block is the same", () => {
        for (const n of [0, -1, 1.5, NaN, Infinity, 2 ** 32, "379", null, undefined, {}, [379]]) expect(statedBlock(n), String(n)).toBe(0);
        expect(statedBlock(379)).toBe(379);
    });
});

describe("clearHostState()", () => {
    const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    afterEach(() => {
        if (before) Object.defineProperty(globalThis, "localStorage", before);
        else delete (globalThis as { localStorage?: unknown }).localStorage;
    });
    const withStorage = (s: ReturnType<typeof storage>) => Object.defineProperty(globalThis, "localStorage", { value: s, configurable: true, writable: true });

    it("removes every user's record on every network, and nothing that is not the host's", async () => {
        const s = storage({ "psibase.accounts.v1": "{}", [HOST_IDENTITY_KEY]: "old", unrelated: "1" });
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        recordFloor(s, CHAIN, "bob", { block: 12 }, T);
        recordFloor(s, "beef", "alice", { block: 5 }, T);
        withStorage(s);
        await clearHostState();
        expect([...s.map.keys()].sort()).toEqual(["psibase.accounts.v1", "unrelated"]);
        expect(freshFloor(s, CHAIN, "alice", T)).toBeUndefined();
    });
    it("with ONE app named it leaves them: they are no app's (and are ignored ten seconds after they were written)", async () => {
        const s = storage();
        recordFloor(s, CHAIN, "alice", { block: 379 }, T);
        withStorage(s);
        await clearHostState("profiles");
        expect(freshFloor(s, CHAIN, "alice", T)).toBe(379);
    });
});
