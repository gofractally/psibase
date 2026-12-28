// AN APP WHOSE SESSION IS TO BE ENDED IS FORGOTTEN ONLY ONCE ITS SESSION WAS ENDED (gofractally/psibase#3409).
//
// A sign-in page takes the notes up as it starts (`takeUpLeft`) and ends the sessions of the apps they name further
// on, once its plugins can be called (`endLeft`). Between the two the page may leave: back from the vault's own page
// with a round to go on with or to refuse, sent on to the vault's page, on a key round. The take-up removed the note,
// the list was the page's own, and a page that left early took it along: the apps were left in the record, their
// sessions stood, and no later page was told. So the take-up notes again every app it answers, those the record named
// for an account that signed out with the rest, and `endLeft` forgets each one as its host drops its session.
import { beforeEach, describe, expect, it } from "vitest";

import { endLeft, noteLeft, noteSignedOut, takeLeft, takeSignedOut, takeUpLeft } from "./left-list";

/** A record of which app is entered as whom, and the doors over it. */
const record = (apps: Record<string, string>) => {
    const marked: string[] = [];
    return {
        apps,
        marked,
        doors: {
            entered: (account: string) => Object.keys(apps).filter((app) => apps[app] === account),
            leave: (app: string) => void (apps[app] = ""),
            mark: (account: string) => void marked.push(account),
        },
    };
};
/** The hosts: `kept` are the apps whose host keeps its session. What each was told, in order. */
const hosts = (kept: string[] = []) => {
    const dropped: string[] = [];
    return {
        dropped,
        drop: async (app: string) => {
            dropped.push(app);
            if (kept.includes(app)) throw new Error("the app's host kept its session (503)");
        },
    };
};

beforeEach(() => {
    takeLeft();
    takeSignedOut();
});

describe("the apps a sign-in page takes up stay noted until their sessions were ended", () => {
    it("A PAGE THAT TAKES THEM UP AND LEAVES BEFORE IT ENDS THEM HANDS THEM TO THE NEXT PAGE: the app that was noted and those the record named for the account that signed out; the account is marked once", () => {
        noteLeft("home");
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice", tokens: "bob", files: "alice" });
        const first = takeUpLeft(r.doors);
        // (The first page left. The record no longer names an app as alice's: the note is what the next page has.)
        const next = takeUpLeft(r.doors);
        expect({ first, next, marked: r.marked, apps: r.apps }).toEqual({
            first: ["home", "chat", "files"],
            next: ["home", "chat", "files"],
            marked: ["alice"],
            apps: { home: "", chat: "", tokens: "bob", files: "" },
        });
    });

    it("THE PAGE THAT ENDS THEM FORGETS THEM (`endLeft`): each host is told once, and the next page takes nothing up", async () => {
        noteLeft("home");
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice" });
        const h = hosts();
        const standing = await endLeft(takeUpLeft(r.doors), h);
        expect({ standing, dropped: h.dropped, next: takeUpLeft(r.doors) }).toEqual({ standing: [], dropped: ["home", "chat"], next: [] });
    });

    it("ONE WHOSE HOST KEPT ITS SESSION STAYS NOTED, and only that one: the next page takes it up and tries again", async () => {
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice", files: "alice" });
        const standing = await endLeft(takeUpLeft(r.doors), hosts(["chat"]));
        expect({ standing, next: takeUpLeft(r.doors) }).toEqual({ standing: ["chat"], next: ["chat"] });
    });

    it("an app that is noted while the page ends the others (a \"Log out\" pressed in another tab meanwhile) is left for the next page", async () => {
        noteLeft("home");
        const r = record({ home: "alice", chat: "alice" });
        const apps = takeUpLeft(r.doors);
        noteLeft("chat");
        await endLeft(apps, hosts());
        expect(takeUpLeft(r.doors)).toEqual(["chat"]);
    });

    it("THE NOTE HOLDS SIXTEEN NAMES: of seventeen apps to be ended, the page that took them up has all seventeen, and a page after it that left early has the last sixteen", () => {
        noteSignedOut("alice");
        const names = Array.from({ length: 17 }, (_, i) => `app${String.fromCharCode(97 + i)}`);
        const r = record(Object.fromEntries(names.map((name) => [name, "alice"])));
        expect({ first: takeUpLeft(r.doors), next: takeUpLeft(r.doors) }).toEqual({ first: names, next: names.slice(1) });
    });
});
