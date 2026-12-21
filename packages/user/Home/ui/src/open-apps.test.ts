// THE OPEN APPS (open-apps.ts): which apps the network's panel lists and in what order, and what a close takes away.
// The dock's own records are handed in as they are in main.ts; a frame here is anything that can leave the document.
import { describe, expect, it } from "vitest";

import { type Books, openApps } from "./open-apps";

const MAIL = "mail-box1";
const FORUM = "forum-hub2";
const WALLET = "wallet-app3";
const VIDEOS = "videos-app4";

type Frame = { app: string; remove(): void };

/** A dock with these apps' pages loaded, in this order, and everything it is told or asked noted in `did`. */
const dock = (loaded: string[] = []) => {
    const did: string[] = [];
    const books: Books<Frame, { path: string }> = { frames: new Map(), titles: new Map(), heights: new Map(), greeted: new Map(), silent: new Set(), slots: new Map(), left: new Set() };
    let front: string | undefined;
    /** A page of `app` is loaded: a frame, and everything the dock can hold of a page beside it. */
    const load = (app: string) => {
        books.frames.set(app, { app, remove: () => did.push(`out of the document: ${app}`) });
        books.titles.set(app, `${app} says`);
        books.heights.set(app, 600);
        books.greeted.set(app, 1);
        books.silent.add(app);
        books.slots.set(app, { path: "/" });
        books.left.add(app);
    };
    for (const app of loaded) load(app);
    const open = openApps<Frame, { path: string }>({
        books,
        forget: (frame) => did.push(`forgotten: ${frame.app}`),
        front: () => front,
        onTop: (app) => did.push(`what is on top goes: ${app}`),
        unkept: (app) => did.push(`the desk keeps nothing: ${app}`),
        home: () => {
            front = undefined;
            did.push("home");
        },
        draw: () => did.push("draw"),
    });
    return {
        open,
        books,
        did,
        load,
        /** `app` is brought to the front (undefined: the dock's own page), and the dock draws. */
        show: (app: string | undefined) => {
            front = app;
            open.seen(front);
        },
        front: () => front,
        /** Every record that still holds something of `app`. */
        held: (app: string) => (Object.entries(books) as [string, Map<string, unknown> | Set<string>][]).filter(([, record]) => record.has(app)).map(([name]) => name),
    };
};

describe("which apps are open, and in what order", () => {
    it("an app that was in front and has no frame is not listed", () => {
        const d = dock([MAIL]);
        d.show(FORUM);
        d.show(MAIL);
        expect(d.open.list()).toEqual([MAIL]);
    });
    it("an app that has a frame is listed though it was never in front", () => {
        const d = dock([MAIL, FORUM]);
        d.show(FORUM);
        expect(d.open.list()).toEqual([FORUM, MAIL]);
    });
    it("the one most recently in front is first, then the one before it, and so on", () => {
        const d = dock([MAIL, FORUM, WALLET]);
        d.show(MAIL);
        d.show(FORUM);
        d.show(WALLET);
        expect(d.open.list()).toEqual([WALLET, FORUM, MAIL]);
    });
    it("an app brought to the front again moves to the first place and stands there once", () => {
        const d = dock([MAIL, FORUM, WALLET]);
        d.show(MAIL);
        d.show(FORUM);
        d.show(WALLET);
        d.show(MAIL);
        expect(d.open.list()).toEqual([MAIL, WALLET, FORUM]);
    });
    it("the apps that were never in front come after those that were, in the order their frames were made", () => {
        const d = dock([MAIL, FORUM, WALLET, VIDEOS]);
        d.show(WALLET);
        expect(d.open.list()).toEqual([WALLET, MAIL, FORUM, VIDEOS]);
    });
    it("going to the dock's own page changes nothing of the order", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.show(FORUM);
        d.show(undefined);
        expect(d.open.list()).toEqual([FORUM, MAIL]);
    });
    it("being drawn again with the same app in front changes nothing", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.show(FORUM);
        d.open.seen(FORUM);
        expect(d.open.list()).toEqual([FORUM, MAIL]);
        d.open.seen(FORUM);
        expect(d.open.list()).toEqual([FORUM, MAIL]);
    });
    it("with no frame the list is empty", () => {
        const d = dock();
        d.show(MAIL);
        expect(d.open.list()).toEqual([]);
    });
    it("the account changed: the order of before is forgotten", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.show(FORUM);
        d.open.clear();
        // (The same apps loaded for the next account, none in front yet: the order the frames were made in.)
        expect(d.open.list()).toEqual([MAIL, FORUM]);
    });
});

describe("close", () => {
    it("the frame's page is forgotten, and then the frame leaves the document", () => {
        const d = dock([MAIL, FORUM]);
        d.show(FORUM);
        expect(d.open.close(MAIL)).toBe(true);
        expect(d.did.filter((what) => what.endsWith(`: ${MAIL}`) && (what.startsWith("forgotten") || what.startsWith("out of"))).join("; ")).toBe(`forgotten: ${MAIL}; out of the document: ${MAIL}`);
    });
    it("the closed app is no longer listed, and the others are as they were", () => {
        const d = dock([MAIL, FORUM, WALLET]);
        d.show(MAIL);
        d.show(FORUM);
        d.show(WALLET);
        d.open.close(FORUM);
        expect(d.open.list()).toEqual([WALLET, MAIL]);
    });
    for (const record of ["frames", "titles", "heights", "greeted", "silent", "slots", "left"] as const)
        it(`nothing of the closed app stays in the dock's record of ${record}`, () => {
            const d = dock([MAIL, FORUM]);
            d.show(FORUM);
            d.open.close(MAIL);
            expect(d.books[record].has(MAIL)).toBe(false);
        });
    it("every record of an app that was not closed is as it was", () => {
        const d = dock([MAIL, FORUM]);
        d.show(FORUM);
        d.open.close(MAIL);
        expect(d.held(FORUM)).toEqual(["frames", "titles", "heights", "greeted", "silent", "slots", "left"]);
        expect(d.did).not.toContain(`out of the document: ${FORUM}`);
    });
    it("what is on top of the stage for the app is taken down before its frame goes", () => {
        const d = dock([MAIL]);
        d.show(MAIL);
        d.open.close(MAIL);
        expect(d.did.indexOf(`what is on top goes: ${MAIL}`)).toBe(0);
        expect(d.did.indexOf(`forgotten: ${MAIL}`)).toBe(1);
    });
    it("the desk is told to keep nothing of it", () => {
        const d = dock([MAIL, FORUM]);
        d.show(FORUM);
        d.open.close(MAIL);
        expect(d.did).toContain(`the desk keeps nothing: ${MAIL}`);
        expect(d.did).not.toContain(`the desk keeps nothing: ${FORUM}`);
    });
    it("THE APP IN FRONT IS CLOSED: the home screen is shown", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.show(FORUM);
        d.open.close(FORUM);
        expect(d.front()).toBeUndefined();
        expect(d.did.at(-1)).toBe("home");
    });
    it("an app behind is closed: the app in front stays in front, and what the dock shows is drawn", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.show(FORUM);
        d.open.close(MAIL);
        expect(d.front()).toBe(FORUM);
        expect(d.did).not.toContain("home");
        expect(d.did.at(-1)).toBe("draw");
    });
    it("an app that is not open: nothing is done, and the answer says so", () => {
        const d = dock([MAIL]);
        d.show(MAIL);
        expect(d.open.close(FORUM)).toBe(false);
        expect(d.did).toEqual([]);
        expect(d.open.list()).toEqual([MAIL]);
    });
    it("OPENED AGAIN it is a new opening: loaded behind and not yet brought to the front, it stands after the apps that were in front since", () => {
        const d = dock([MAIL, FORUM]);
        d.show(FORUM);
        d.show(MAIL);
        d.open.close(MAIL);
        d.load(MAIL);
        expect(d.open.list()).toEqual([FORUM, MAIL]);
    });
});

describe("the frame of an app that left the account's list (main.ts `dropGone`) is taken away by the same function", () => {
    it("the frame and every record go; the stage, the desk and what is on top are the caller's", () => {
        const d = dock([MAIL, FORUM]);
        d.show(MAIL);
        d.open.drop(MAIL);
        expect(d.held(MAIL)).toEqual([]);
        expect(d.did).toEqual([`forgotten: ${MAIL}`, `out of the document: ${MAIL}`]);
        expect(d.open.list()).toEqual([FORUM]);
    });
    it("an app that has no frame: its other records go all the same, and nothing is taken out of the document", () => {
        const d = dock([MAIL]);
        d.books.titles.set(FORUM, "left behind");
        d.books.left.add(FORUM);
        d.open.drop(FORUM);
        expect(d.held(FORUM)).toEqual([]);
        expect(d.did).toEqual([]);
    });
});
