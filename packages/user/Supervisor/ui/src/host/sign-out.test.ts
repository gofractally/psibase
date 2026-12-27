// An app's own "Log out", done by the supervisor's frame under the app's page
// (host/sign-out.ts; gofractally/psibase#2390).
import { describe, expect, it } from "vitest";

import { leftIn, signOutOf, vaultLeft } from "./sign-out";

const NET = "https://tokens.net.test";
const HOME = "https://home.net.test";
const MINE = "https://supervisor.net.test";

/** `seq`: what was done from the record's write on, in the order it was (the write, a note, the probe's note, the key's, an arrival's, a session's end). */
const doors = (record: string | null, logout: (origin: string) => Promise<void> = async () => undefined, left: (app: string) => Promise<void> = async () => undefined) => {
    const done = { logout: [] as string[], ended: [] as string[], left: [] as string[], order: [] as string[], written: [] as string[], noted: [] as string[], arrived: [] as string[], key: [] as string[], asker: [] as string[], seq: [] as string[] };
    return {
        done,
        doors: {
            logout: async (origin: string) => {
                done.logout.push(origin);
                done.order.push("logout");
                await logout(origin);
            },
            end: async (app: string, account: string) => void (done.seq.push("end"), done.ended.push(`${app}:${account}`)),
            settled: (app: string) => void done.ended.push(`settled ${app}`),
            left: async (app: string) => {
                done.left.push(app);
                done.order.push("left");
                await left(app);
            },
            record: () => record,
            write: (r: string) => void (done.seq.push("write"), done.written.push(r)),
            note: (app: string) => void (done.seq.push("note"), done.noted.push(app)),
            arrived: (app: string, account?: string) => void (done.seq.push("arrived"), done.arrived.push(`${app}:${account ?? ""}@${done.order.join(">")}`)),
            keyStands: (account: string, stands: boolean) => void (done.seq.push("key"), done.key.push(`${account}:${stands}`)),
            asker: (app: string) => void (done.seq.push("asker"), done.asker.push(app)),
        },
    };
};

describe("the frame's sign-out", () => {
    it("NO NOTE OF AN ARRIVAL AT THE APP IS LEFT, where the record is seen and where it is not: dropped after the key store's part and the vault's", async () => {
        for (const record of [JSON.stringify({ accounts: [{ name: "alice" }], apps: { tokens: "alice" } }), null]) {
            const { done, doors: d } = doors(record);
            expect(await signOutOf(NET, d, MINE)).toBe(true);
            expect(done.arrived).toEqual(["tokens:@logout>left"]);
        }
    });
    it("FROM THE DOCK the account that signed out is named with it", async () => {
        const { done, doors: d } = doors(JSON.stringify({ accounts: [{ name: "alice" }], apps: { home: "alice" } }));
        expect(await signOutOf("https://home.net.test", d, MINE)).toBe(true);
        expect(done.arrived).toEqual(["home:alice@logout>left"]);
    });
    it("IT IS DROPPED ALSO WHERE THE KEY STORE'S PART FAILED, at once (sign-out-arrival-note.test.ts has the rest)", async () => {
        const { done, doors: d } = doors(null, async () => Promise.reject(new Error("no")));
        expect(await signOutOf(NET, d, MINE)).toBe(false);
        expect(done.arrived).toEqual(["tokens:@logout"]);
    });
    it("is for the app of the origin that asked: the key store's part, then the sign-in pages' record that the app was left", async () => {
        const { done, doors: d } = doors(JSON.stringify({ current: "alice", accounts: [{ name: "alice" }], apps: { tokens: "alice", btcwallet: "alice" } }));
        expect(await signOutOf(NET, d, MINE)).toBe(true);
        expect(done.logout).toEqual([NET]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ current: "alice", accounts: [{ name: "alice" }], apps: { tokens: "", btcwallet: "alice" } }]);
        expect(done.noted).toEqual([]);
        // AND FOR NO OTHER: another app the record says is entered as the same account keeps its session. Only the dock's sign-out is the person's.
        expect(done.ended).toEqual([]);
    });

    it("where the sign-in pages' record is not seen (kept apart): no record is made here, and the app is noted for the sign-in pages", async () => {
        const { done, doors: d } = doors(null);
        expect(await signOutOf(NET, d, MINE)).toBe(true);
        expect(done.written).toEqual([]);
        expect(done.noted).toEqual(["tokens"]);
    });

    it("a record that is not one is not written over: the app is noted", async () => {
        for (const bad of ["", "not json", "[]", "null", "7"]) {
            const { done, doors: d } = doors(bad);
            expect(await signOutOf(NET, d, MINE)).toBe(true);
            expect(done.written).toEqual([]);
            expect(done.noted).toEqual(["tokens"]);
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

    it("THE VAULT'S FRAME IS TOLD THE APP WAS LEFT, after the key store's part and before anything is recorded", async () => {
        const { done, doors: d } = doors("{}");
        expect(await signOutOf(NET, d, MINE)).toBe(true);
        expect(done.left).toEqual(["tokens"]);
        expect(done.order).toEqual(["logout", "left"]);
        // (An app's own "Log out" names no account: nothing is said of anybody's key.)
        expect(done.key).toEqual([]);
    });

    // gofractally/psibase#3400. Once a vault's step that failed ended the sign-out there: the key store's part was done
    // (the app's token retired, its host's cookie dropped), and the record, the notes and the rest were skipped.
    it("THE VAULT DOES NOT SAY IT WAS DONE: THE REST IS DONE ALL THE SAME (the app is left in the record, the note of an arrival at it dropped), and the answer is NOT DONE", async () => {
        const record = { accounts: [{ name: "alice" }], apps: { tokens: "alice", chat: "alice" } };
        const failing = doors(JSON.stringify(record), undefined, async () => {
            throw new Error("no");
        });
        expect(await signOutOf(NET, failing.doors, MINE)).toBe(false);
        expect(failing.done.written.map((r) => JSON.parse(r))).toEqual([{ accounts: [{ name: "alice" }], apps: { tokens: "", chat: "alice" } }]);
        expect(failing.done.arrived).toEqual(["tokens:@logout>left"]);
        // (An app's own "Log out" is not the person's: NO ACCOUNT'S KEY IS NOTED.)
        expect(failing.done.key).toEqual([]);
    });

    it("THE SAME WHERE THE RECORD IS NOT SEEN (kept apart): the app is noted for the sign-in pages, as where the vault's step was done", async () => {
        const apart = doors(null, undefined, async () => {
            throw new Error("no");
        });
        await signOutOf(NET, apart.doors, MINE);
        expect(apart.done.noted).toEqual(["tokens"]);
    });

    it("the vault's frame is not told at all where the key store's part failed", async () => {
        const refused = doors("{}", async () => {
            throw new Error("no");
        });
        expect(await signOutOf(NET, refused.doors, MINE)).toBe(false);
        expect(refused.done.left).toEqual([]);
    });

    // gofractally/psibase#3405: THE DOCK'S SIGN-OUT SAYS, FOR THE SIGN-IN PROBE, THAT THE DOCK WAS LEFT (`SignOutDoors.asker`;
    // ../left-list.ts `noteAskerLeft`). The record that says so here is gone with the frame's storage; the note stands.
    const DOCK = JSON.stringify({ accounts: [{ name: "alice" }], apps: { home: "alice", chat: "alice" } });

    it("THE DOCK'S SIGN-OUT SAYS THAT THE DOCK WAS LEFT, by the dock's name", async () => {
        const { done, doors: d } = doors(DOCK);
        await signOutOf(HOME, d, MINE);
        expect(done.asker).toEqual(["home"]);
    });

    it("IT IS SAID DIRECTLY AFTER THE RECORD IS WRITTEN: before anything else is noted, and before any other app's session is ended", async () => {
        const { done, doors: d } = doors(DOCK);
        await signOutOf(HOME, d, MINE);
        const at = done.seq.indexOf("write");
        expect(done.seq.slice(at, at + 2)).toEqual(["write", "asker"]);
    });

    it("WITH NO RECORD IN THE FRAME AND NOBODY NAMED (kept apart, or a storage that is new) IT IS SAID ALL THE SAME", async () => {
        const { done, doors: d } = doors(null);
        await signOutOf(HOME, d, MINE);
        expect(done.asker).toEqual(["home"]);
    });

    it("WHERE THE VAULT'S STEP FAILED IT IS SAID ALL THE SAME: the dock's session is over by then", async () => {
        const { done, doors: d } = doors(DOCK, undefined, async () => {
            throw new Error("no");
        });
        await signOutOf(HOME, d, MINE);
        expect(done.asker).toEqual(["home"]);
    });

    it("another app's own \"Log out\" says nothing of the kind: only the dock asks the probe", async () => {
        const { done, doors: d } = doors(JSON.stringify({ accounts: [{ name: "alice" }], apps: { tokens: "alice" } }));
        await signOutOf(NET, d, MINE);
        expect(done.asker).toEqual([]);
    });

    it("WHERE THE KEY STORE'S PART FAILED NOTHING IS SAID: the dock's session stands, and the person is still entered", async () => {
        const { done, doors: d } = doors(DOCK, async () => {
            throw new Error("no");
        });
        await signOutOf(HOME, d, MINE);
        expect(done.asker).toEqual([]);
    });
    it("the vault is asked `ks/left` for the app, and only its own word that it was done counts", async () => {
        const asked: unknown[] = [];
        await vaultLeft("home", async (request) => (asked.push(request), { ok: true, value: { dropped: 1 } }));
        await vaultLeft("home", async () => ({ ok: true, value: { dropped: 0 } }));
        expect(asked).toEqual([{ op: "ks/left", app: "home" }]);
        await expect(vaultLeft("home", async () => ({ ok: false }))).rejects.toThrow();
        await expect(vaultLeft("home", async () => ({ ok: true, value: {} }))).rejects.toThrow();
        await expect(vaultLeft("home", async () => ({ ok: true }))).rejects.toThrow();
    });

    it("nothing for an origin that is no app's", async () => {
        const { done, doors: d } = doors("{}");
        expect(await signOutOf("null", d, MINE)).toBe(false);
        expect(await signOutOf("not an origin", d, MINE)).toBe(false);
        expect(await signOutOf("https://tokens.other.test", d, MINE)).toBe(false);
        expect(await signOutOf("http://tokens.net.test", d, MINE)).toBe(false);
        expect(done.logout).toEqual([]);
    });

    it("marks only the one app, and keeps the rest of the record", () => {
        expect(JSON.parse(leftIn(JSON.stringify({ current: "a", apps: { x: "a" }, other: 1 }), "y")!)).toEqual({ current: "a", apps: { x: "a", y: "" }, other: 1 });
        expect(JSON.parse(leftIn("{}", "y")!)).toEqual({ apps: { y: "" } });
    });

    // THE RECORD'S LIST OF ACCOUNTS WHOSE KEY THE VAULT DID NOT SAY IT FORGOT (`keyStands`, beside `accounts`): names, not
    // a mark on an entry, so that it stands whatever becomes of the entry.
    it("THE ACCOUNT WHOSE KEY STANDS is named in the record's list, once, last; it leaves the list where the vault's step was done; where nothing is said of the vault's step the list is as it was", () => {
        const record = { accounts: [{ name: "alice" }, { name: "bob" }], apps: { home: "alice" }, keyStands: ["bob"] };
        const after = (r: object, stands?: boolean) => JSON.parse(leftIn(JSON.stringify(r), "home", "alice", stands)!) as { keyStands?: unknown };
        expect(after(record, true).keyStands).toEqual(["bob", "alice"]);
        expect(after({ ...record, keyStands: ["alice", "bob"] }, true).keyStands).toEqual(["bob", "alice"]);
        expect(after({ ...record, keyStands: ["alice", "bob"] }, false).keyStands).toEqual(["bob"]);
        // (The last one leaves: no empty list is kept.)
        expect("keyStands" in after({ ...record, keyStands: ["alice"] }, false)).toBe(false);
        // (Nothing said: as it was, whatever it was.)
        expect(after(record).keyStands).toEqual(["bob"]);
        expect(after({ ...record, keyStands: "not a list" }).keyStands).toBe("not a list");
        // (An account that is not on the list of entries is named all the same: the list is not about entries.)
        expect(after({ apps: {} }, true).keyStands).toEqual(["alice"]);
    });

    it("what the list held that is no account's name is not carried on, and a list that is none counts as empty", () => {
        const after = (keyStands: unknown, stands: boolean) => (JSON.parse(leftIn(JSON.stringify({ apps: {}, keyStands }), "home", "alice", stands)!) as { keyStands?: unknown }).keyStands;
        expect(after(["bob", 7, "Not A Name", null, "1carol", "bob"], true)).toEqual(["bob", "1carol", "alice"]);
        expect(after("not a list", true)).toEqual(["alice"]);
    });

    it("an app's own \"Log out\" names no account, and says nothing of the list whatever it is told of the vault's step", () => {
        expect(JSON.parse(leftIn(JSON.stringify({ apps: {}, keyStands: ["bob"] }), "tokens", undefined, true)!)).toEqual({ apps: { tokens: "" }, keyStands: ["bob"] });
    });
});
