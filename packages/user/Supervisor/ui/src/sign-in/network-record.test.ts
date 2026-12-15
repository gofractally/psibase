import { describe, expect, it } from "vitest";

import { settleNetwork } from "./network-record";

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
