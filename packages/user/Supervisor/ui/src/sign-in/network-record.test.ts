import { describe, expect, it } from "vitest";

import type { HostKept } from "../host/storage-keys";
import { NEW_NETWORK_WORDS, idAsRecorded, networkOfLoad, openingNotice, settleNetwork, settleSwitch } from "./network-record";

const KEY = "psibase.network.v1";
const storeOf = (known?: string) => {
    const kept = new Map<string, string>(known === undefined ? [] : [[KEY, known]]);
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), kept };
};
const counted = () => {
    const forgot = { times: 0 };
    return { forgot, forget: async () => void (forgot.times += 1) };
};

describe("the network this browser's sign-in data belongs to", () => {
    it("NO RECORD (a copy of the storage the sign-in page never ran in): the id is recorded and NOTHING is forgotten", async () => {
        const store = storeOf();
        const { forgot, forget } = counted();
        expect(await settleNetwork(store, KEY, "aa11", forget)).toBe(false);
        expect(forgot.times).toBe(0);
        expect(store.kept.get(KEY)).toBe("aa11");
    });
    it("ANOTHER chain recorded: what was remembered is forgotten, once, before the new id is recorded", async () => {
        const store = storeOf("bb22");
        let recordedAtForget: string | undefined;
        let times = 0;
        expect(
            await settleNetwork(store, KEY, "aa11", async () => {
                times += 1;
                recordedAtForget = store.kept.get(KEY);
            }),
        ).toBe(true);
        expect(times).toBe(1);
        expect(recordedAtForget).toBe("bb22");
        expect(store.kept.get(KEY)).toBe("aa11");
    });
    it("THE SAME chain recorded: nothing is forgotten and nothing written", async () => {
        const store = storeOf("aa11");
        const { forgot, forget } = counted();
        let wrote = 0;
        expect(await settleNetwork({ getItem: store.getItem, setItem: () => void (wrote += 1) }, KEY, "aa11", forget)).toBe(false);
        expect(forgot.times).toBe(0);
        expect(wrote).toBe(0);
    });
});

/** A chain id: 32 bytes that begin with small numbers (a digit that needs its zero) and end with large ones (letters). */
const CHAIN = Uint8Array.from({ length: 32 }, (_, i) => (i < 16 ? i : 0xf0 + (i - 16)));
const CHAIN_WRITTEN = "000102030405060708090a0b0c0d0e0ff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff";
const OTHER_WRITTEN = "ab".repeat(32);

describe("the id's written form in the record", () => {
    it("64 small hex letters for the 32 bytes, each byte two letters", () => {
        // FAULT (a byte under 16 written with one letter): red here, 48 letters.
        // FAULT (written in capitals, as a node writes it): red here.
        expect(idAsRecorded(CHAIN)).toBe(CHAIN_WRITTEN);
        expect(idAsRecorded(CHAIN)).toMatch(/^[0-9a-f]{64}$/);
    });
    it("what is not 32 bytes is no chain id and has no written form", () => {
        // FAULT (any bytes are written): red at each.
        expect(() => idAsRecorded(CHAIN.slice(0, 31))).toThrow("Unexpected network id.");
        expect(() => idAsRecorded(new Uint8Array(33))).toThrow("Unexpected network id.");
        expect(() => idAsRecorded(new Uint8Array(0))).toThrow("Unexpected network id.");
    });
});

/** Each part of what the host keeps (host/storage-keys.ts `HostKept`), noting that it was removed. */
const parts = () => {
    const removed: string[] = [];
    const now = (name: string) => () => void removed.push(name);
    const later = (name: string) => async () => void removed.push(name);
    const kept: HostKept = { identity: now("identity"), floors: now("floors"), habits: later("habits"), outside: later("outside"), rows: later("rows"), signed: later("signed"), tables: later("tables") };
    return { kept, removed };
};
/** The switch's doors over a record, with every forgetting noted in order. */
const doorsOf = (known?: string, chainId: () => Promise<Uint8Array> = async () => CHAIN) => {
    const store = storeOf(known);
    const { kept, removed } = parts();
    return { store, removed, doors: { record: store, key: KEY, chainId, signIn: () => void removed.push("the sign-in pages' part"), kept } };
};

describe("the switch: what is forgotten where the network at this address is another chain now", () => {
    it("ANOTHER chain recorded: THE SESSION IS FORGOTTEN (the sign-in pages' part, then the host's own records) AND NOTHING THE APPS SAVED IS REMOVED: no row, no outside host or background switch, no line of the log of what was sent, no table", async () => {
        const { store, removed, doors } = doorsOf(OTHER_WRITTEN);
        expect(await settleSwitch(doors)).toBe(true);
        // FAULT (the switch erases what the apps saved too, as it did: both groups): red here, "rows", "outside", "signed" and "tables" follow.
        // FAULT (the host's session part is left out): red here, only the sign-in pages' part.
        expect(removed).toEqual(["the sign-in pages' part", "identity", "floors", "habits"]);
        // THE RECORD'S WRITER USES THE ONE WRITTEN FORM.
        // FAULT (the switch writes the id another way than `idAsRecorded`): red here.
        expect(store.kept.get(KEY)).toBe(CHAIN_WRITTEN);
    });
    it("THE SAME chain recorded, in the one written form: nothing is forgotten", async () => {
        const { removed, doors } = doorsOf(CHAIN_WRITTEN);
        // FAULT (the id compared in another form than the one recorded): red here, a change and a forgetting.
        expect(await settleSwitch(doors)).toBe(false);
        expect(removed).toEqual([]);
    });
    it("NO RECORD: the id is recorded and nothing is forgotten", async () => {
        const { store, removed, doors } = doorsOf();
        expect(await settleSwitch(doors)).toBe(false);
        // FAULT (the host's part is forgotten at every settling, changed or not): red here.
        expect(removed).toEqual([]);
        expect(store.kept.get(KEY)).toBe(CHAIN_WRITTEN);
    });
    it.each([
        ["the node does not answer", async () => Promise.reject(new Error("Could not reach the network."))],
        ["what the node said is not 32 bytes", async () => new Uint8Array(16)],
    ])("NO ID TO COMPARE (%s): nothing is forgotten and nothing recorded", async (_why, chainId) => {
        const { store, removed, doors } = doorsOf(OTHER_WRITTEN, chainId);
        // FAULT (an id that could not be had counts as another network): red here.
        expect(await settleSwitch(doors)).toBe(false);
        expect(removed).toEqual([]);
        // FAULT (whatever bytes came are recorded): red here, for the 16 bytes.
        expect(store.kept.get(KEY)).toBe(OTHER_WRITTEN);
    });
});

describe("the switch for one load of the page", () => {
    it("A LOAD THAT SETTLES IT TWICE (an arrival waited): the second settling finds this chain recorded, and the load still knows the network changed", async () => {
        const { removed, doors } = doorsOf(OTHER_WRITTEN);
        const network = networkOfLoad(doors);
        expect(network.changed).toBe(false);
        await network.settle();
        expect(network.changed).toBe(true);
        await network.settle();
        // FAULT (the later settling's answer written over the earlier one's, as it was): red here, false.
        expect(network.changed).toBe(true);
        // (Forgotten once, at the first.)
        expect(removed).toEqual(["the sign-in pages' part", "identity", "floors", "habits"]);
    });
    it("a load on the chain that was recorded never says so, however often it settles", async () => {
        const network = networkOfLoad(doorsOf(CHAIN_WRITTEN).doors);
        await network.settle();
        await network.settle();
        // FAULT (a load is taken as changed once it has settled): red here.
        expect(network.changed).toBe(false);
    });
});

describe("what the first screen says as it opens", () => {
    it("where this load found another chain, and nothing else is to be said: that the network is a new one, and what becomes of accounts and of the passkey", () => {
        // FAULT (the sentence of before: "started afresh ... sign up again below"): red here.
        expect(openingNotice(null, true)).toBe(
            "The network at this address is a new one since you were last here. Accounts of the one before are not on it. Your passkey still works: sign up below, and it is used for your account here.",
        );
        expect(NEW_NETWORK_WORDS).toBe(openingNotice(null, true));
    });
    it("on the chain that was recorded: nothing", () => {
        // FAULT (said at every opening): red here.
        expect(openingNotice(null, false)).toBeUndefined();
        expect(openingNotice("", false)).toBeUndefined();
    });
    it("what a step of this page left to be said once is said in its place, at most 600 letters of it", () => {
        // FAULT (the network's sentence said over what a step left): red here.
        expect(openingNotice("Your account was recovered.", true)).toBe("Your account was recovered.");
        expect(openingNotice("x".repeat(700), false)).toBe("x".repeat(600));
    });
});
