// THE ACCOUNT'S OWN LIST OF APPS (grid.ts): the home screen made of it, a list with an app and without one, what is
// known of the list while the settings in use are read, and what is in front once a role is entered or left.
import { describe, expect, it } from "vitest";

import { MAX_APPS } from "./desk";
import { frontAfter, gridList, gridOf, knownAtOnce, listWith, listWithout } from "./grid";

/** What the dock calls two apps. */
const CALLED: Record<string, { app: string; name: string; about: string }> = {
    notes: { app: "notes", name: "Notebook", about: "Your notes." },
    chat: { app: "chat", name: "Chat", about: "" },
};
const called = (app: string) => CALLED[app];

describe("the home screen's apps, from the list (gridOf)", () => {
    it("in the list's order, each app as the dock calls it", () => {
        expect(gridOf(["notes", "chat"], called)).toEqual([CALLED.notes, CALLED.chat]);
    });
    it("AN APP THE DOCK KNOWS NO NAME FOR IS SHOWN BY ITS ACCOUNT'S NAME: it is never left out", () => {
        expect(gridOf(["notes", "shop"], called)).toEqual([CALLED.notes, { app: "shop", name: "shop", about: "" }]);
    });
    it("a name the list holds twice is one app, where it first stands", () => {
        expect(gridOf(["notes", "chat", "notes"], called).map((app) => app.app)).toEqual(["notes", "chat"]);
    });
});

describe("the list with an app, and without one (listWith, listWithout)", () => {
    it("an app added stands at the end", () => {
        expect(listWith(["notes", "chat"], "forum")).toEqual(["notes", "chat", "forum"]);
    });
    it("one the list has already stays where it is, once", () => {
        expect(listWith(["notes", "chat"], "notes")).toEqual(["notes", "chat"]);
    });
    it("a list that is full takes no more", () => {
        const full = Array.from({ length: MAX_APPS }, (_, i) => `app${i}`);
        expect(listWith(full, "forum")).toEqual(full);
    });
    it("an app removed is gone, and the others keep their order", () => {
        expect(listWithout(["notes", "chat", "forum"], "chat")).toEqual(["notes", "forum"]);
    });
});

/** A list over settings the test holds: what they hold of the list now, and how often whoever goes by it was told. */
const over = (chosen?: string[]) => {
    const held = { chosen, told: 0 };
    const list = gridList({ chosen: () => held.chosen, changed: () => void held.told++ });
    return { held, list };
};
/** Every promise callback that is due has run. */
const settled = async () => {
    for (let i = 0; i < 4; ++i) await Promise.resolve();
};

describe("what is known of the account's list while its settings are read (gridList)", () => {
    it("the list is what the settings in use hold now; settings that hold none have no app", () => {
        const { held, list } = over(["notes", "chat"]);
        const first = [list.names(), list.has("chat"), list.has("forum")];
        held.chosen = undefined;
        expect([first, list.names(), list.has("chat")]).toEqual([[["notes", "chat"], true, false], [], false]);
    });
    it("UNTIL THE FIRST READING OF THE FILE ENDS the list is this device's copy, and nobody is told", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(new Promise(() => undefined));
        await settled();
        expect([list.state(), held.told]).toEqual(["copy", 0]);
    });
    it("it is known when the reading ends having read the file, and whoever goes by it is told", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(Promise.resolve(true));
        await settled();
        expect([list.state(), held.told]).toEqual(["known", 1]);
    });
    it("AND WHEN IT ENDS HAVING NOT READ IT (the vault is locked; there is no file to go by): this device's copy stands, and is the list", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(Promise.resolve(false));
        await settled();
        expect([list.state(), list.names(), held.told]).toEqual(["known", ["notes"], 1]);
    });
    it("and when the reading fails", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(Promise.reject(new Error("the node is away")));
        await settled();
        expect([list.state(), held.told]).toEqual(["known", 1]);
    });
    it("a second reading that ends tells nobody again: the list was known", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(Promise.resolve(true));
        await settled();
        list.loaded(Promise.resolve(true));
        await settled();
        expect(held.told).toBe(1);
    });
    it("OTHER SETTINGS ARE IN USE (another account; a role entered or left): their list is this device's copy again, and nobody is told", async () => {
        const { held, list } = over(["notes"]);
        list.loaded(Promise.resolve(true));
        await settled();
        list.clear();
        expect([list.state(), held.told]).toEqual(["copy", 1]);
    });
    it("a reading of the settings that were in use before ends nothing for these", async () => {
        const { held, list } = over(["notes"]);
        let end!: (read: boolean) => void;
        list.loaded(new Promise<boolean>((go) => void (end = go)));
        list.clear();
        end(true);
        await settled();
        expect([list.state(), held.told]).toEqual(["copy", 0]);
    });
    it("settings whose file was read before, or that have none, are known at once; nobody is told", () => {
        const { held, list } = over(["notes"]);
        list.clear(true);
        expect([list.state(), held.told]).toEqual(["known", 0]);
    });
    it("THERE IS A LIST TO DRAW where this device has a copy of one the account chose, were it emptied; with none, nothing is known yet, until the list is", async () => {
        const [none, emptied] = [over(), over([])];
        expect([none.list.drawn(), emptied.list.drawn()]).toEqual([false, true]);
        none.list.loaded(Promise.resolve(false));
        await settled();
        expect(none.list.drawn()).toBe(true);
    });
});

describe("the settings in use said something (gridList, said)", () => {
    /** A list whose settings were just put in use, holding one app. */
    const inUse = () => {
        const made = over(["notes"]);
        made.list.clear();
        return made;
    };
    it("a setting that is not the list: nobody who goes by the list is told", () => {
        const { held, list } = inUse();
        list.said();
        expect(held.told).toBe(0);
    });
    it("THE LIST IS ANOTHER (an app added or removed, here or as the file said): told, once", () => {
        const { held, list } = inUse();
        held.chosen = ["notes", "forum"];
        list.said();
        list.said();
        expect(held.told).toBe(1);
    });
    it("the same apps in another order are another list", () => {
        const { held, list } = inUse();
        held.chosen = ["forum", "notes"];
        list.said();
        held.chosen = ["notes", "forum"];
        list.said();
        expect(held.told).toBe(2);
    });
});

describe("whether the list of settings put in use is known at once (knownAtOnce)", () => {
    /** Settings with a file, never read since the dock started, put in use when the dock starts, on a device that has no list. */
    const START = { remote: true, readBefore: false, switched: false, has: false };
    it("settings that have no file (a role's) are all there is: at once", () => {
        expect(knownAtOnce({ ...START, remote: false })).toBe(true);
    });
    it("settings whose file was read since the dock started as the account: at once", () => {
        expect(knownAtOnce({ ...START, readBefore: true })).toBe(true);
    });
    it("A ROLE WAS ENTERED OR LEFT AND THIS DEVICE HAS THE LIST: at once, with no wait for the file's reading", () => {
        expect(knownAtOnce({ ...START, switched: true, has: true })).toBe(true);
    });
    it("WHEN THE DOCK STARTS AS AN ACCOUNT the device's list is a copy, and nothing is framed from it: not at once", () => {
        expect(knownAtOnce({ ...START, has: true })).toBe(false);
    });
    it("a role entered or left on a device that has no list: it waits for the file", () => {
        expect(knownAtOnce({ ...START, switched: true })).toBe(false);
    });
});

describe("what is in front once a role is entered or left (frontAfter)", () => {
    /** The account now in use: its list, the app put down for it when it was last left, and where its own desk kept each app. */
    const PLACES: Record<string, string | undefined> = { shop: "/cart", notes: "/today" };
    const now = (list: string[], left?: string) => ({ has: (app: string) => list.includes(app), left, place: (app: string) => PLACES[app] });
    it("the app in front stays in front, where it was, where the account now in use has it too", () => {
        expect(frontAfter({ app: "notes", at: "/tomorrow", listed: true }, now(["notes"]))).toEqual({ front: { app: "notes", at: "/tomorrow" }, put: undefined });
    });
    it("AN APP THE ACCOUNT NOW IN USE HAS NOT IS NOT IN FRONT: the home screen, and it is put down for the account that was left", () => {
        expect(frontAfter({ app: "shop", at: "/cart", listed: true }, now(["notes"]))).toEqual({ front: undefined, put: "shop" });
    });
    it("THE ACCOUNT IT WAS PUT DOWN FOR IS IN USE AGAIN: it is in front again, at the place that account's desk kept", () => {
        expect(frontAfter(undefined, now(["shop", "notes"], "shop"))).toEqual({ front: { app: "shop", at: "/cart" }, put: undefined });
    });
    it("but not where that account's list has it no longer (removed meanwhile): the home screen", () => {
        expect(frontAfter(undefined, now(["notes"], "shop"))).toEqual({ front: undefined, put: undefined });
    });
    it("a page that is not an app of a list (the store's own, the account's keys) stays in front whatever the list", () => {
        expect(frontAfter({ app: "appstore", at: "/", listed: false }, now([]))).toEqual({ front: { app: "appstore", at: "/" }, put: undefined });
    });
    it("one app put down and another in front again in the same step: both are kept", () => {
        expect(frontAfter({ app: "forum", at: "/", listed: true }, now(["shop"], "shop"))).toEqual({ front: { app: "shop", at: "/cart" }, put: "forum" });
    });
});
