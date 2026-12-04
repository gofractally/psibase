// An app's own "Log out", done by the supervisor's frame under the app's page
// (host/sign-out.ts; gofractally/psibase#2390).
import { describe, expect, it } from "vitest";

import { leftIn, signOutOf } from "./sign-out";

const NET = "https://tokens2.net.test";
const MINE = "https://supervisor.net.test";

const doors = (record: string | null, logout: (origin: string) => Promise<void> = async () => undefined) => {
    const done = { logout: [] as string[], written: [] as string[], noted: [] as string[] };
    return {
        done,
        doors: {
            logout: async (origin: string) => {
                done.logout.push(origin);
                await logout(origin);
            },
            record: () => record,
            write: (r: string) => void done.written.push(r),
            note: (app: string) => void done.noted.push(app),
        },
    };
};

describe("the frame's sign-out", () => {
    it("is for the app of the origin that asked: the key store's part, then the sign-in pages' record that the app was left", async () => {
        const { done, doors: d } = doors(JSON.stringify({ current: "alice", accounts: [{ name: "alice" }], apps: { tokens2: "alice", btcwallet: "alice" } }));
        expect(await signOutOf(NET, d, MINE)).toBe(true);
        expect(done.logout).toEqual([NET]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ current: "alice", accounts: [{ name: "alice" }], apps: { tokens2: "", btcwallet: "alice" } }]);
        expect(done.noted).toEqual([]);
    });

    it("where the sign-in pages' record is not seen (kept apart): no record is made here, and the app is noted for the sign-in pages", async () => {
        const { done, doors: d } = doors(null);
        expect(await signOutOf(NET, d, MINE)).toBe(true);
        expect(done.written).toEqual([]);
        expect(done.noted).toEqual(["tokens2"]);
    });

    it("a record that is not one is not written over: the app is noted", async () => {
        for (const bad of ["", "not json", "[]", "null", "7"]) {
            const { done, doors: d } = doors(bad);
            expect(await signOutOf(NET, d, MINE)).toBe(true);
            expect(done.written).toEqual([]);
            expect(done.noted).toEqual(["tokens2"]);
        }
    });

    it("not done where the key store's part failed: nothing is recorded, and the page is told so", async () => {
        const { done, doors: d } = doors("{}", async () => {
            throw new Error("no");
        });
        expect(await signOutOf(NET, d, MINE)).toBe(false);
        expect(done.written).toEqual([]);
        expect(done.noted).toEqual([]);
    });

    it("nothing for an origin that is no app's", async () => {
        const { done, doors: d } = doors("{}");
        expect(await signOutOf("null", d, MINE)).toBe(false);
        expect(await signOutOf("not an origin", d, MINE)).toBe(false);
        expect(await signOutOf("https://tokens2.other.test", d, MINE)).toBe(false);
        expect(await signOutOf("http://tokens2.net.test", d, MINE)).toBe(false);
        expect(done.logout).toEqual([]);
    });

    it("marks only the one app, and keeps the rest of the record", () => {
        expect(JSON.parse(leftIn(JSON.stringify({ current: "a", apps: { x: "a" }, other: 1 }), "y")!)).toEqual({ current: "a", apps: { x: "a", y: "" }, other: 1 });
        expect(JSON.parse(leftIn("{}", "y")!)).toEqual({ apps: { y: "" } });
    });
});
