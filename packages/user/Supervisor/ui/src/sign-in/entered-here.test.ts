// WHO THE SIGN-IN PAGES' KEY STORE HAS THIS HOST ENTERED AS (device.ts `enteredHereAs`): read from the key store's own
// record of the app `supervisor`, under the network's chain id, without a plugin. A sign-in page goes by it to end
// this host's session where it is a signed-out account's (../left-list.ts `endOwn`), so "it could not be read" must
// never come out as "nobody", nor as anybody.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { enteredAppAs, enteredHereAs } from "./device";

const reader = vi.hoisted(() => ({ read: vi.fn() }));
vi.mock("../host/session-reader", () => ({ readSession: reader.read }));

const CHAIN = "0A1B2C3D4E5F60718293A4B5C6D7E8F900112233445566778899AABBCCDDEEFF";

describe("who this host is entered as, for a sign-in page", () => {
    const asked: string[] = [];
    /** What each request said of the browser's cache. */
    const cache: (RequestCache | undefined)[] = [];
    let chain: { ok: boolean; status: number };
    beforeEach(() => {
        asked.length = 0;
        cache.length = 0;
        reader.read.mockReset();
        chain = { ok: true, status: 200 };
        vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
            asked.push(url);
            cache.push(init?.cache);
            return { ...chain, json: async () => CHAIN };
        });
    });

    it("is the account in the key store's record of the app `supervisor`, read under the chain id the node gives here", async () => {
        reader.read.mockResolvedValue({ ok: true, session: { user: "alice", accounts: ["alice", "bob"] }, names: undefined });
        expect(await enteredHereAs()).toBe("alice");
        expect(asked).toEqual(["/common/chainid"]);
        // THE NODE'S ANSWER, NOW: never one the browser kept from before (host/chain-id.ts).
        // FAULT (a request that leaves the cache mode to the browser, as it was): red here, undefined.
        expect(cache).toEqual(["no-store"]);
        expect(reader.read).toHaveBeenCalledTimes(1);
        expect(reader.read.mock.calls[0].slice(0, 2)).toEqual(["supervisor", CHAIN]);
        // (This document's own storage is what is read.)
        expect(reader.read.mock.calls[0][2].local.getItem("no such item")).toBeNull();
    });

    it("nobody, where the record says nobody is (whatever accounts are connected to it)", async () => {
        reader.read.mockResolvedValue({ ok: true, session: { user: null, accounts: ["alice"] }, names: undefined });
        expect(await enteredHereAs()).toBeUndefined();
    });

    it("NO ANSWER IS NOT NOBODY: a record that could not be read is said as that", async () => {
        reader.read.mockResolvedValue({ ok: false, why: "the record of who the app is entered as does not open" });
        await expect(enteredHereAs()).rejects.toThrow(/does not open/);
    });

    it("the chain id could not be read: said as that, and no record is read under another name", async () => {
        chain = { ok: false, status: 503 };
        await expect(enteredHereAs()).rejects.toThrow(/chain id could not be read \(503\)/);
        expect(reader.read).not.toHaveBeenCalled();
    });

    it("AND WHO ANOTHER APP IS ENTERED AS (`enteredAppAs`): the account in the record of THAT app, read the same way", async () => {
        reader.read.mockResolvedValue({ ok: true, session: { user: "bob", accounts: ["bob"] }, names: undefined });
        expect(await enteredAppAs("wallet")).toBe("bob");
        expect(reader.read.mock.calls.map((call) => call.slice(0, 2))).toEqual([["wallet", CHAIN]]);
    });

    it("no answer is not nobody there either: said as that, with the app's name", async () => {
        reader.read.mockResolvedValue({ ok: false, why: "the record of who the app is entered as does not open" });
        await expect(enteredAppAs("wallet")).rejects.toThrow("who the app wallet is entered as could not be read: the record of who the app is entered as does not open");
    });
});
