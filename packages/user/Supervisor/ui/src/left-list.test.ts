// Apps the visitor logged out of, noted by the supervisor's frame for the
// sign-in pages where their records could not be written (left-list.ts).
import { beforeEach, describe, expect, it } from "vitest";

import { endLeft, endOwn, forgetLeft, namesIn, noteLeft, noteSignedOut, takeLeft, takeSignedOut, takeUpLeft } from "./left-list";

describe("the note of apps that were left", () => {
    beforeEach(() => void takeLeft());

    it("is taken once, each app once, in the order left", () => {
        noteLeft("tokens");
        noteLeft("btcwallet");
        noteLeft("tokens");
        expect(takeLeft()).toEqual(["btcwallet", "tokens"]);
        expect(takeLeft()).toEqual([]);
    });

    it("an app noted until its session was ended is dropped from it once it was, and no other is", () => {
        for (const app of ["chat", "files", "ex"]) noteLeft(app);
        forgetLeft("files");
        // (One that was never noted: nothing changes.)
        forgetLeft("tokens");
        expect(takeLeft()).toEqual(["chat", "ex"]);
        noteLeft("chat");
        forgetLeft("chat");
        expect(takeLeft()).toEqual([]);
    });

    it("holds only names of apps", () => {
        noteLeft("Not A Name");
        noteLeft("");
        expect(takeLeft()).toEqual([]);
        expect(namesIn("tokens.<script>.www..tokens.UPPER")).toEqual(["tokens", "www"]);
        expect(namesIn(undefined)).toEqual([]);
    });
});

describe("the note of accounts that signed out of the dock", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });

    it("is taken once, each account once, and is not the note of apps", () => {
        noteSignedOut("alice");
        noteSignedOut("bob");
        noteSignedOut("alice");
        noteLeft("home");
        expect(takeSignedOut()).toEqual(["bob", "alice"]);
        expect(takeSignedOut()).toEqual([]);
        expect(takeLeft()).toEqual(["home"]);
    });

    it("holds only names", () => {
        noteSignedOut("Not A Name");
        noteSignedOut("");
        expect(takeSignedOut()).toEqual([]);
    });
});

describe("what a sign-in page takes up of it into its own record", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });
    /** A record of which app is entered as whom, and the doors over it. */
    const record = (apps: Record<string, string>) => {
        const done = { marked: [] as string[], left: [] as string[] };
        return {
            apps,
            done,
            doors: {
                entered: (account: string) => Object.keys(apps).filter((app) => apps[app] === account),
                leave: (app: string) => void ((apps[app] = ""), done.left.push(app)),
                mark: (account: string) => void done.marked.push(account),
            },
        };
    };

    it("THE DOCK'S SIGN-OUT IS THE PERSON'S: every app the record says is entered as the account that signed out is left, and its session is among those the page ends; another account's app is not", () => {
        noteLeft("home");
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice", tokens: "bob", files: "alice", www: "" });
        expect(takeUpLeft(r.doors)).toEqual(["home", "chat", "files"]);
        expect(r.apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        expect(r.done.marked).toEqual(["alice"]);
        // Once: the notes are gone, and a second page takes nothing up.
        expect(takeUpLeft(r.doors)).toEqual([]);
        expect(r.done.marked).toEqual(["alice"]);
    });

    it("an app that was only left (its own \"Log out\"; or one the dock's sign-out could not end): that app, and nobody is marked", () => {
        noteLeft("chat");
        const r = record({ home: "alice", chat: "alice", files: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat"]);
        expect(r.apps).toEqual({ home: "alice", chat: "", files: "alice" });
        expect(r.done.marked).toEqual([]);
    });

    it("each app once, also where it was both noted and found in the record; nothing noted: nothing is done", () => {
        noteLeft("chat");
        noteSignedOut("alice");
        const r = record({ chat: "alice", files: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat", "files"]);
        // (Also where the record's answer still names an app that was noted.)
        noteLeft("chat");
        noteSignedOut("alice");
        expect(takeUpLeft({ entered: () => ["chat", "files"], leave: () => undefined, mark: () => undefined })).toEqual(["chat", "files"]);
        const idle = record({ chat: "alice" });
        expect(takeUpLeft(idle.doors)).toEqual([]);
        expect(idle.apps).toEqual({ chat: "alice" });
        expect(idle.done).toEqual({ marked: [], left: [] });
    });

    it("what the record names that is no app's name is not taken for one", () => {
        noteSignedOut("alice");
        const r = record({ "evil.example/x": "alice", chat: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat"]);
        expect(r.apps).toEqual({ "evil.example/x": "alice", chat: "" });
    });
});

describe("the sessions a sign-in page then ends (`endLeft`)", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });
    /** `kept`: the apps whose host keeps its session. `unknown`: those the page's key store does not know. */
    const world = (kept: string[] = [], unknown: string[] = []) => {
        const done = { logout: [] as string[], drop: [] as string[] };
        return {
            done,
            logout: async (app: string) => {
                done.logout.push(app);
                if (unknown.includes(app)) throw new Error("the key store knows no such app");
            },
            drop: async (app: string) => {
                done.drop.push(app);
                if (kept.includes(app)) throw new Error("the app's host kept its session (503)");
            },
        };
    };

    it("EACH APP'S HOST IS TOLD TO DROP ITS SESSION, after the page's key store's part for it, and also where the key store knew nothing of it", async () => {
        const w = world([], ["files"]);
        expect(await endLeft(["home", "chat", "files"], w)).toEqual([]);
        expect(w.done).toEqual({ logout: ["home", "chat", "files"], drop: ["home", "chat", "files"] });
        expect(takeLeft()).toEqual([]);
    });

    it("a page that cannot call the plugins (no session of its own) has the hosts drop theirs all the same", async () => {
        const w = world();
        expect(await endLeft(["chat", "files"], { drop: w.drop })).toEqual([]);
        expect(w.done).toEqual({ logout: [], drop: ["chat", "files"] });
    });

    it("ONE WHOSE HOST KEPT ITS SESSION IS NOT DROPPED FROM THE LIST: the others are ended, and that app is noted again for the next sign-in page", async () => {
        const w = world(["chat"]);
        expect(await endLeft(["home", "chat", "files"], w)).toEqual(["chat"]);
        expect(w.done.drop).toEqual(["home", "chat", "files"]);
        // (The next page takes it up as an app that was left, and tries again; then nothing is noted any more.)
        expect(takeLeft()).toEqual(["chat"]);
        expect(await endLeft(["chat"], world())).toEqual([]);
        expect(takeLeft()).toEqual([]);
    });
});

describe("this host's own session, where it is a signed-out account's (`endOwn`)", () => {
    /** `marked`: the accounts the record marks as signed out. `entered`: who the page's key store has this host entered as (an Error: it cannot be read). `fails`: the key store's part is not done. */
    const world = (marked: string[], entered: string | undefined | Error, fails = false) => {
        const done = { read: 0, logout: 0 };
        return {
            done,
            signedOut: () => marked,
            entered: async () => {
                ++done.read;
                if (entered instanceof Error) throw entered;
                return entered;
            },
            logout: async () => {
                ++done.logout;
                if (fails) throw new Error("the host did not answer");
            },
        };
    };

    it("ENTERED AS AN ACCOUNT THE RECORD MARKS AS SIGNED OUT: this host is logged out in the page's key store, once, and the account is answered", async () => {
        const w = world(["alice"], "alice");
        expect(await endOwn(w)).toBe("alice");
        expect(w.done).toEqual({ read: 1, logout: 1 });
    });

    it("whichever of the marked accounts it is, not the first alone", async () => {
        const w = world(["alice", "carol", "dave"], "dave");
        expect(await endOwn(w)).toBe("dave");
        expect(w.done.logout).toBe(1);
    });

    it("ENTERED AS AN ACCOUNT THAT IS NOT MARKED: that session is its own, and stands", async () => {
        const w = world(["alice"], "bob");
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 1, logout: 0 });
    });

    it("entered as nobody: nothing is logged out", async () => {
        const w = world(["alice"], undefined);
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 1, logout: 0 });
    });

    it("NOBODY IS MARKED: the key store is not even read, whoever this host is entered as", async () => {
        const w = world([], "alice");
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 0, logout: 0 });
    });

    it("IT COULD NOT BE ENDED: said, not swallowed (the page says so in its console, and the next page finds it again)", async () => {
        const w = world(["alice"], "alice", true);
        await expect(endOwn(w)).rejects.toThrow(/the host did not answer/);
        expect(w.done.logout).toBe(1);
    });

    it("WHO IT IS ENTERED AS COULD NOT BE READ: that is not nobody, and it is not a reason to log anybody out", async () => {
        const w = world(["alice"], new Error("the record does not open"));
        await expect(endOwn(w)).rejects.toThrow(/the record does not open/);
        expect(w.done.logout).toBe(0);
    });
});
