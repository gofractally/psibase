// The note is counted on only when it is seen to be there (intent.ts `noteIntent`).
import { afterEach, describe, expect, it, vi } from "vitest";

import { NotKept, intended, noteIntent, readIntent, slotOf } from "./intent";

const asked: string[] = [];
/** A node as the vault's requests see it. `keeps`: whether what is left is there to be taken (the browser kept it). */
const node = (keeps: boolean, putStatus = 204) => {
    const kept = new Map<string, string>();
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { method: string; body?: string }) => {
            asked.push(`${init.method} ${url}`);
            if (init.method === "PUT") {
                if (keeps && putStatus === 204) kept.set(url, String(init.body));
                return { status: putStatus, ok: putStatus >= 200 && putStatus < 300, text: async () => "" };
            }
            const slot = url.replace(/\/take$/, "");
            const value = kept.get(slot);
            kept.delete(slot);
            return value === undefined ? { status: 404, ok: false, text: async () => "Nothing in transit" } : { status: 200, ok: true, text: async () => value };
        }),
    );
    return kept;
};
const params = { do: "get", account: "alice-name", return: "https://supervisor.net.test/sign-in.html?pk_state=0123" };
const slot = `/common/transit/intent/${slotOf(new URLSearchParams(params))}`;

afterEach(() => {
    asked.length = 0;
    vi.unstubAllGlobals();
});

describe("leaving the note", () => {
    it("is refused where the node says it took the note and the note is not there to be taken", async () => {
        node(false);
        await expect(noteIntent(params)).rejects.toBeInstanceOf(NotKept);
        // It was asked for back, and not left a second time.
        expect(asked).toEqual([`PUT ${slot}`, `POST ${slot}/take`]);
    });

    it("is refused where the node does not take it", async () => {
        node(true, 403);
        await expect(noteIntent(params)).rejects.toBeInstanceOf(NotKept);
    });

    it("where the note comes back as it was left, leaves it there for the page: one that stands for that address", async () => {
        const kept = node(true);
        await noteIntent(params);
        expect(asked).toEqual([`PUT ${slot}`, `POST ${slot}/take`, `PUT ${slot}`]);
        expect(intended(readIntent(kept.get(slot)), new URLSearchParams(params))).toBe(true);
    });

    it("is refused where what comes back is not what was left", async () => {
        const kept = node(true);
        const fetched = globalThis.fetch as unknown as (url: string, init: { method: string; body?: string }) => Promise<unknown>;
        vi.stubGlobal("fetch", async (url: string, init: { method: string; body?: string }) => {
            const reply = await fetched(url, init);
            // (Another note under the same name, left between the two requests.)
            if (init.method === "PUT" && asked.length === 1) kept.set(slot, "AAAA");
            return reply;
        });
        await expect(noteIntent(params)).rejects.toBeInstanceOf(NotKept);
    });

    it("asks nothing of the node for an address no note is made for", async () => {
        node(true);
        await noteIntent({ do: "vault", account: "alice-name" });
        expect(asked).toEqual([]);
    });
});
