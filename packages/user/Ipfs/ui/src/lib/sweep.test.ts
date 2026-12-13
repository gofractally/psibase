// The page's sweep: which hosts, how often, and where "last swept" is kept.
import { describe, expect, it } from "vitest";

import { SWEEP_EVERY_MS } from "@psibase/host-stores";

import { type Kept, readSwept, sweepPass, sweptKey } from "./sweep";

const device = (): Kept & { held: Record<string, string>; writes: number } => {
    const held: Record<string, string> = {};
    const kept = { held, writes: 0, getItem: (key: string) => held[key] ?? null, setItem: (key: string, value: string) => void ((held[key] = value), kept.writes++) };
    return kept;
};
const T0 = 1_800_000_000_000;

describe("the page's sweep", () => {
    it("sweeps each of the account's hosts once, and not again within a day", async () => {
        const kept = device();
        const asked: string[] = [];
        let now = T0;
        const pass = { account: "alice", domains: async () => ["a.example", "b.example"], sweep: async (domain: string) => (asked.push(domain), domain === "a.example" ? 3 : 0), kept, now: () => now };
        expect(await sweepPass(pass)).toEqual([{ domain: "a.example", state: "swept", dropped: 3 }, { domain: "b.example", state: "swept", dropped: 0 }]);
        expect(readSwept(kept, "alice")).toEqual({ "a.example": T0, "b.example": T0 });
        now = T0 + SWEEP_EVERY_MS - 1;
        expect((await sweepPass(pass)).map((s) => s.state)).toEqual(["not-due", "not-due"]);
        expect(asked).toEqual(["a.example", "b.example"]);
        now = T0 + SWEEP_EVERY_MS;
        expect((await sweepPass(pass)).map((s) => s.state)).toEqual(["swept", "swept"]);
        expect(asked.length).toBe(4);
    });
    it("keeps when it swept on the device, per account, and nowhere else", async () => {
        const kept = device();
        await sweepPass({ account: "alice", domains: async () => ["a.example"], sweep: async () => 0, kept, now: () => T0 });
        expect(Object.keys(kept.held)).toEqual([sweptKey("alice")]);
        // Another account on the same device has swept nothing.
        expect(readSwept(kept, "bob")).toEqual({});
        expect((await sweepPass({ account: "bob", domains: async () => ["a.example"], sweep: async () => 0, kept, now: () => T0 + 1 }))[0].state).toBe("swept");
        // A pass in which nothing is due writes nothing.
        const writes = kept.writes;
        await sweepPass({ account: "alice", domains: async () => ["a.example"], sweep: async () => 0, kept, now: () => T0 + 5 });
        expect(kept.writes).toBe(writes);
    });
    it("leaves a host that refuses for the next time, and goes on to the others", async () => {
        const kept = device();
        const sweep = async (domain: string) => {
            if (domain === "outside.example") throw new Error("not approved for this app");
            return 1;
        };
        const done = await sweepPass({ account: "alice", domains: async () => ["outside.example", "a.example"], sweep, kept, now: () => T0 });
        expect(done).toEqual([{ domain: "outside.example", state: "left", why: "not approved for this app" }, { domain: "a.example", state: "swept", dropped: 1 }]);
        expect(readSwept(kept, "alice")).toEqual({ "a.example": T0 });
    });
    it("forgets a host that left the list, takes no nonsense from the device, and survives a device that keeps nothing", async () => {
        const kept = device();
        kept.held[sweptKey("alice")] = JSON.stringify({ "gone.example": T0, "a.example": T0, "x.example": "soon", "y.example": -1 });
        expect(readSwept(kept, "alice")).toEqual({ "gone.example": T0, "a.example": T0 });
        await sweepPass({ account: "alice", domains: async () => ["a.example"], sweep: async () => 0, kept, now: () => T0 + 1 });
        expect(readSwept(kept, "alice")).toEqual({ "a.example": T0 });
        kept.held[sweptKey("alice")] = "not json";
        expect(readSwept(kept, "alice")).toEqual({});
        // A clock that went back: due.
        kept.held[sweptKey("alice")] = JSON.stringify({ "a.example": T0 + 10 });
        expect((await sweepPass({ account: "alice", domains: async () => ["a.example"], sweep: async () => 0, kept, now: () => T0 }))[0].state).toBe("swept");
        const none: Kept = { getItem: () => { throw new Error("no storage"); }, setItem: () => { throw new Error("no storage"); } };
        expect((await sweepPass({ account: "alice", domains: async () => ["a.example"], sweep: async () => 2, kept: none, now: () => T0 }))[0]).toEqual({ domain: "a.example", state: "swept", dropped: 2 });
        // The list could not be read: nothing is done.
        expect(await sweepPass({ account: "alice", domains: async () => { throw new Error("offline"); }, sweep: async () => 9, kept, now: () => T0 })).toEqual([]);
    });
});
