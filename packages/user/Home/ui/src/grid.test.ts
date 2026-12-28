// THE ACCOUNT'S OWN LIST OF APPS (grid.ts): the home screen made of it, a list with an app and without one, what is
// known of the list while the settings in use are read, the network's starting grid for an account that has no list
// of its own, and what is in front once a role is entered or left.
import { describe, expect, it } from "vitest";

import { openSettings } from "../../../CommonApi/common/packages/common-lib/src/settings";
import { mayFrame, waitsForList } from "./arrive";
import { HOME_SETTINGS, type HomeSettings, MAX_APPS, cleanSettings, frameAllow, mayReachClosed } from "./desk";
import { START_KEY, added, arranged, fileSeen, frontAfter, gridList, gridOf, knownAtOnce, listWith, listWithout, mayChange, removed, startCopy, watchedFile } from "./grid";
import { appsOf, reconcile } from "./launcher-layout";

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

/**
 * A list over settings the test holds: what they hold of the list now (`chosen`), the network's starting grid as this
 * device kept it (`kept`), how often it was kept anew (`keeps`), and how often whoever goes by the list was told.
 */
const over = (chosen?: string[], kept?: string[]) => {
    const held = { chosen, kept, keeps: 0, told: 0 };
    const list = gridList({ chosen: () => held.chosen, kept: () => held.kept, keep: (names) => void ((held.kept = [...names]), held.keeps++), changed: () => void held.told++ });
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
    it("THERE IS A LIST TO DRAW where this device has a copy of one the account chose, were it emptied; with none, nothing is known yet, and the end of the reading alone draws no 'no apps'", async () => {
        const [none, emptied] = [over(), over([])];
        expect([none.list.drawn(), emptied.list.drawn()]).toEqual([false, true]);
        none.list.loaded(Promise.resolve(false));
        await settled();
        expect([none.list.drawn(), none.list.state(), none.held.told]).toEqual([false, "copy", 0]);
    });
});

describe("an account that never added or removed an app has the network's starting grid (gridList, started)", () => {
    /** A list whose settings hold none of the account's own, their file's first reading ended. `kept`: the starting grid as this device kept it. */
    const never = async (kept?: string[]) => {
        const made = over(undefined, kept);
        made.list.loaded(Promise.resolve(false));
        await settled();
        return made;
    };
    it("ONCE THE CHAIN HAS ANSWERED, its answer is the list, in its order: known, and whoever goes by it is told", async () => {
        const { held, list } = await never();
        list.started(["chat", "forum"]);
        expect([list.names(), list.state(), list.drawn(), held.told]).toEqual([["chat", "forum"], "known", true, 1]);
    });
    it("an answer of no app is an answer: the list is known, and is drawn as none", async () => {
        const { list } = await never();
        list.started([]);
        expect([list.names(), list.state(), list.drawn()]).toEqual([[], "known", true]);
    });
    it("THE ACCOUNT'S OWN LIST, where it has one, is the list whatever the chain answered", async () => {
        const { held, list } = await never();
        list.started(["chat", "forum"]);
        held.chosen = ["shop"];
        expect([list.names(), list.has("chat")]).toEqual([["shop"], false]);
    });
    it("the answer is wanted only where the settings hold no list of the account's own, and only until the chain has answered", async () => {
        const [mine, none] = [over(["notes"]), over()];
        const before = [mine.list.wantsStart(), none.list.wantsStart()];
        none.list.started(["chat"]);
        expect([before, none.list.wantsStart()]).toEqual([[false, true], false]);
    });
    it("the answer came before the reading ended: nothing is known, and no app is framed, until it has ended", async () => {
        const { held, list } = over();
        list.started(["chat"]);
        const before = list.state();
        list.loaded(Promise.resolve(true));
        await settled();
        expect([before, list.state(), held.told]).toEqual(["copy", "known", 2]);
    });
    it("THE ANSWER IS THE NETWORK'S: other settings put in use that hold no list (a role entered) have it at once", async () => {
        const { list } = await never();
        list.started(["chat"]);
        list.clear(true);
        expect([list.names(), list.state()]).toEqual([["chat"], "known"]);
    });
    it("COULD NOT BE ASKED: nothing is put in and nothing is kept; the list says that it could not be asked, and whoever goes by it is told", async () => {
        const { held, list } = await never();
        list.unasked();
        expect([list.names(), held.kept, list.state(), held.told]).toEqual([[], undefined, "unasked", 1]);
    });
    it("and it is still wanted: asked again by the person's press, and at the next load", async () => {
        const { list } = await never();
        list.unasked();
        expect(list.wantsStart()).toBe(true);
    });
    it("asked again: 'could not be asked' is no longer the last word, and the answer then is the list", async () => {
        const { list } = await never();
        list.unasked();
        list.asking();
        const meanwhile = list.state();
        list.started(["chat"]);
        expect([meanwhile, list.state(), list.names()]).toEqual(["copy", "known", ["chat"]]);
    });
    it("other settings put in use: 'could not be asked' was said of the asking before, and is not theirs", async () => {
        const { list } = await never();
        list.unasked();
        list.clear(true);
        expect(list.state()).toBe("copy");
    });
    it("a failure after the chain has answered takes nothing back", async () => {
        const { list } = await never();
        list.started(["chat"]);
        list.unasked();
        expect([list.state(), list.names()]).toEqual(["known", ["chat"]]);
    });
});

describe("this device's copy of the network's starting grid (gridList, startCopy): for the first picture, and no frame", () => {
    /** A list whose settings hold none of the account's own, their file's first reading ended, on a device that kept a starting grid. */
    const kept = async () => {
        const made = over(undefined, ["chat", "forum"]);
        made.list.loaded(Promise.resolve(true));
        await settled();
        return made;
    };
    it("WHILE THE CHAIN HAS NOT ANSWERED the copy is drawn", async () => {
        const { list } = await kept();
        expect([list.drawn(), list.names()]).toEqual([true, ["chat", "forum"]]);
    });
    it("AND NO APP ON IT IS FRAMED: the list is a copy, and a frame waits", async () => {
        const { list } = await kept();
        expect([list.state(), waitsForList("chat", list.state() === "known")]).toEqual(["copy", true]);
    });
    it("nor where the chain could not be asked: the copy stays drawn, nothing is concluded, and a frame still waits", async () => {
        const { list } = await kept();
        list.unasked();
        expect([list.names(), list.state(), waitsForList("chat", list.state() === "known")]).toEqual([["chat", "forum"], "unasked", true]);
    });
    it("THE ANSWER DIFFERS: the home screen follows the answer, and a frame waits no longer", async () => {
        const { list } = await kept();
        list.started(["chat", "shop"]);
        expect([list.names(), list.has("forum"), waitsForList("shop", list.state() === "known")]).toEqual([["chat", "shop"], false, false]);
    });
    it("AND THE COPY IS REPLACED by it", async () => {
        const { held, list } = await kept();
        list.started(["chat", "shop"]);
        expect([held.kept, held.keeps]).toEqual([["chat", "shop"], 1]);
    });
    it("the same answer as the copy is not kept again", async () => {
        const { held, list } = await kept();
        list.started(["chat", "forum"]);
        expect([held.keeps, list.state()]).toEqual([0, "known"]);
    });
    it("a device that could not keep the answer goes by the answer all the same, not by what it kept before", () => {
        const list = gridList({ chosen: () => undefined, kept: () => ["chat", "forum"], keep: () => undefined, changed: () => undefined });
        list.started(["chat", "shop"]);
        expect(list.names()).toEqual(["chat", "shop"]);
    });
    /** What a browser keeps, for the test: text by name. */
    const device = () => {
        const kept = new Map<string, string>();
        return { kept, getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, text: string) => void kept.set(key, text) };
    };
    it("IT IS THE NETWORK'S, NOT AN ACCOUNT'S: one copy, under one name that holds nothing of any account, whoever was signed in when it was kept", () => {
        const storage = device();
        startCopy(storage).write(["chat", "forum"]);
        startCopy(storage).write(["chat", "shop"]);
        expect([[...storage.kept.keys()], startCopy(storage).read()]).toEqual([[START_KEY], ["chat", "shop"]]);
    });
    it("names only: what is kept is the list of names and nothing else", () => {
        const storage = device();
        startCopy(storage).write(["chat", "forum"]);
        expect(storage.kept.get(START_KEY)).toBe('["chat","forum"]');
    });
    it("read strictly: none kept, what cannot be read, a name that is no app's, what is no name, or more than the list's cap is no copy; a name kept twice is read once", () => {
        const read = (text: string | undefined) => {
            const storage = device();
            if (text !== undefined) storage.kept.set(START_KEY, text);
            return startCopy(storage).read();
        };
        const over = JSON.stringify(Array.from({ length: MAX_APPS + 1 }, (_, i) => `app${i}`));
        expect([read(undefined), read("{"), read('["chat","Not An App"]'), read('["chat",7]'), read(over)]).toEqual([undefined, undefined, undefined, undefined, undefined]);
        expect(read('["chat","forum","chat"]')).toEqual(["chat", "forum"]);
    });
    it("a device that has no room keeps none, and nothing fails for it", () => {
        const full = { getItem: () => null, setItem: () => void (() => { throw new Error("no room"); })() };
        expect(() => startCopy(full).write(["chat"])).not.toThrow();
    });
});

describe("the settings' file could not be read, and this device has no copy (gridList over the settings themselves)", () => {
    /** The account's settings as the dock opens them: a file that cannot be opened now (the vault is locked), and nothing kept on this device. */
    const locked = () =>
        openSettings<HomeSettings>({
            account: "alice1",
            app: "home",
            name: "preferences",
            defaults: HOME_SETTINGS,
            clean: cleanSettings,
            cache: { read: () => null, write: () => undefined },
            seal: { seal: async () => Promise.reject(new Error("the vault is locked")), open: async () => Promise.reject(new Error("the vault is locked")) },
            // (The file holds the list the person made on another device, with an app they added there: "shop".)
            store: { read: async () => new TextEncoder().encode("sealed: chat, forum, shop"), write: async () => undefined },
        });
    const started = async () => {
        const settings = locked();
        const list = gridList({ chosen: () => settings.get().apps, kept: () => undefined, keep: () => undefined, changed: () => undefined });
        const read = settings.load();
        list.loaded(read);
        list.started(["chat", "forum"]);
        await settled();
        return { list, read: await read };
    };
    it("THE FIRST READING SETTLES FALSE: the home screen is the network's starting grid, and it is known", async () => {
        const { list, read } = await started();
        expect([read, list.names(), list.state()]).toEqual([false, ["chat", "forum"], "known"]);
    });
    it("AN APP THE PERSON ADDED ON ANOTHER DEVICE IS NOT FRAMED: it is not in what this device knows (it fails closed)", async () => {
        const { list } = await started();
        expect(mayFrame({ app: "shop", inDock: list.has("shop") })).toBe(false);
    });
    it("an app of the starting grid is", async () => {
        const { list } = await started();
        expect(mayFrame({ app: "chat", inDock: list.has("chat") })).toBe(true);
    });
});

describe("arranging the home screen writes no list (arranged)", () => {
    /** Settings kept on this device alone, over what the test holds: as an account's are while no file is written. */
    const settingsOver = (kept: { text: string | null }) =>
        openSettings<HomeSettings>({ account: "alice1", app: "home", name: "preferences", defaults: HOME_SETTINGS, clean: cleanSettings, cache: { read: () => kept.text, write: (text) => void (kept.text = text) } });
    /** The home screen at a load: the list over the settings, once the chain has answered the starting grid; the arrangement kept, held to that list. */
    const load = (kept: { text: string | null }, start: string[]) => {
        const settings = settingsOver(kept);
        const list = gridList({ chosen: () => settings.get().apps, kept: () => undefined, keep: () => undefined, changed: () => undefined });
        list.clear(true);
        list.started(start);
        const layout = settings.get().launcher;
        return { settings, names: list.names(), shown: layout ? appsOf(reconcile(layout, list.names())) : list.names() };
    };
    it("A PERSON WHO ONLY MOVED ICONS, THEN THE NETWORK GAINS AN APP THE PRODUCERS SPEAK FOR: it is on the home screen at the next load", () => {
        const kept = { text: null as string | null };
        const first = load(kept, ["chat", "forum"]);
        // (The person puts Forum before Chat, and is done arranging.)
        first.settings.set(arranged({ pages: [["forum", "chat"]] }));
        const next = load(kept, ["chat", "forum", "shop"]);
        expect([next.names, next.shown]).toEqual([["chat", "forum", "shop"], ["forum", "chat", "shop"]]);
    });
    it("what is written is the arrangement", () => {
        const kept = { text: null as string | null };
        load(kept, ["chat", "forum"]).settings.set(arranged({ pages: [["forum", "chat"]] }));
        expect(load(kept, ["chat", "forum"]).settings.get().launcher).toEqual({ pages: [["forum", "chat"]] });
    });
    it("THE FIRST 'Add' WRITES THE ACCOUNT'S OWN LIST, the starting grid as it then is with the one change; from then on an app the network gains is not put on it", () => {
        const kept = { text: null as string | null };
        const first = load(kept, ["chat", "forum"]);
        first.settings.set({ apps: listWith(first.names, "notes") });
        expect(load(kept, ["chat", "forum", "shop"]).names).toEqual(["chat", "forum", "notes"]);
    });
});

describe('what "Add" writes: the account\'s own list, and nothing else (added)', () => {
    it("the list with the app at its end is the one key written: no other setting goes with an add", () => {
        expect(added(["notes", "chat"], "shop")).toEqual({ apps: ["notes", "chat", "shop"] });
    });
});

describe('what "Remove" writes: the list without the app, and nothing the account gave that app is left (removed)', () => {
    const NAMES = ["notes", "chat", "forum"];
    it("the list without the app; a setting that does not name the app is not written", () => {
        expect(removed({ reach: { notes: true }, media: { notes: true }, asks: { notes: false } }, NAMES, "chat")).toEqual({ apps: ["notes", "forum"] });
    });
    it('"MAY REACH YOU WHEN CLOSED" GOES WITH THE APP: its entry is taken out, and another app\'s stays', () => {
        expect(removed({ reach: { chat: true, notes: true } }, NAMES, "chat").reach).toEqual({ notes: true });
    });
    it("THE CAMERA AND MICROPHONE GO WITH IT", () => {
        expect(removed({ media: { chat: true, notes: true } }, NAMES, "chat").media).toEqual({ notes: true });
    });
    it("and its block from asking for approvals, in the same write", () => {
        expect(removed({ asks: { chat: false, notes: false } }, NAMES, "chat").asks).toEqual({ notes: false });
    });
    it("what goes is the app's entry, whatever it says: one that says no goes too", () => {
        expect(removed({ reach: { chat: false } }, NAMES, "chat").reach).toEqual({});
    });
    it("ONLY AN ENTRY OF THE SETTING'S OWN: a name every object carries by itself is no entry, and no key is written for it", () => {
        expect(removed({ reach: { notes: true } }, [...NAMES, "constructor"], "constructor")).toEqual({ apps: NAMES });
    });
    it("REMOVED AND ADDED AGAIN, THE APP STARTS AS ANY APP DOES: the dock is present for it no longer while it is closed, and its frame may not ask for the camera", () => {
        // (The account's settings on this device, over what the test holds; read anew at the end, as a load reads them.)
        const kept = { text: null as string | null };
        const open = () => openSettings<HomeSettings>({ account: "alice1", app: "home", name: "preferences", defaults: HOME_SETTINGS, clean: cleanSettings, cache: { read: () => kept.text, write: (text) => void (kept.text = text) } });
        const settings = open();
        settings.set({ apps: NAMES, reach: { chat: true, notes: true }, media: { chat: true } });
        // (The home screen's "Remove", then an "Add" of the same app: the two writes as the dock makes them.)
        settings.set(removed(settings.get(), settings.get().apps ?? [], "chat"));
        settings.set({ apps: listWith(settings.get().apps ?? [], "chat") });
        const now = open().get();
        expect((now.apps ?? []).map((app) => [app, mayReachClosed(now, app)])).toEqual([["notes", true], ["forum", false], ["chat", false]]);
        expect(frameAllow(now, "chat")).toBe("clipboard-write");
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

describe('whether "Add" and "Remove" are offered (mayChange)', () => {
    /** The page's own host is connected; the list is known; this device has no list of the account's own; the settings have a file; and this device has not seen what it holds. */
    const FIRST = { down: false, state: "known" as const, own: false, remote: true, fileRead: false };
    it("A FIRST LIST WHILE THE ACCOUNT'S FILE COULD NOT BE READ: not offered (the file may hold a list made on another device)", () => {
        expect(mayChange(FIRST)).toBe(false);
    });
    it("the file was read, which 'there is no file yet' is too: offered", () => {
        expect(mayChange({ ...FIRST, fileRead: true })).toBe(true);
    });
    it("this device has a list of the account's own: offered, the file read or not", () => {
        expect(mayChange({ ...FIRST, own: true })).toBe(true);
    });
    it("settings that have no file (a role's, on this device only): offered", () => {
        expect(mayChange({ ...FIRST, remote: false })).toBe(true);
    });
    it("never on a copy of the list", () => {
        expect(mayChange({ ...FIRST, state: "copy", own: true, fileRead: true })).toBe(false);
    });
    it("nor where the chain could not be asked for the starting grid", () => {
        expect(mayChange({ ...FIRST, state: "unasked", fileRead: true })).toBe(false);
    });
    it("WITH NO NETWORK (the page's own host is not connected): not offered, a list of the account's own here and its file read", () => {
        expect(mayChange({ ...FIRST, down: true, own: true, fileRead: true })).toBe(false);
    });
    it("nor for settings that have no file (a role's): with no network not offered either", () => {
        expect(mayChange({ ...FIRST, down: true, remote: false })).toBe(false);
    });
});

describe("whether this device has seen what the account's file holds, by one reading (watchedFile, fileSeen; the settings module itself does the reading)", () => {
    /** A settings document as the file holds it, for a vault that seals nothing here: its text. */
    const sealed = (values: object, at = 5) => new TextEncoder().encode(JSON.stringify({ v: 1, at, values }));
    /**
     * The account's settings as the dock opens them, over a file, a vault and a device's copy the case gives, their
     * calls watched. `read()`: one reading by the settings module itself, and what the watch says it came to.
     */
    const settingsOver = (given: { file: () => Promise<Uint8Array | null>; open?: (bytes: Uint8Array) => Promise<Uint8Array>; write?: () => Promise<void>; copy?: object }) => {
        const watch = watchedFile();
        const kept = { text: given.copy ? JSON.stringify(given.copy) : null };
        const settings = openSettings<HomeSettings>({
            account: "alice1",
            app: "home",
            name: "preferences",
            defaults: HOME_SETTINGS,
            clean: cleanSettings,
            cache: { read: () => kept.text, write: (text) => void (kept.text = text) },
            seal: watch.sealing({ seal: async (plain) => plain, open: (bytes) => (given.open ?? (async (same: Uint8Array) => same))(bytes) }),
            store: watch.filing({ read: () => given.file(), write: () => (given.write ?? (async () => undefined))() }),
            // (No write is made by a clock in a test: only the reading's own.)
            later: () => 0,
            cancel: () => undefined,
        });
        const read = async () => {
            watch.begin();
            const came = watch.ended(await settings.load().then((done) => (done ? ("read" as const) : ("not" as const)), () => "failed" as const));
            return { came, seen: fileSeen(came) };
        };
        return { given, settings, read };
    };
    const away = () => Promise.reject(new Error("no answer"));
    it("THERE IS NO FILE YET: read, and seen (there is nothing in it this device does not know)", async () => {
        expect(await settingsOver({ file: async () => null }).read()).toEqual({ came: { ended: "read", bytes: false, opening: false }, seen: true });
    });
    it("the file was opened: read, and seen", async () => {
        expect(await settingsOver({ file: async () => sealed({ apps: ["chat"] }) }).read()).toEqual({ came: { ended: "read", bytes: true, opening: true }, seen: true });
    });
    it("THE VAULT IS LOCKED: the bytes came and could not be opened: NOT seen", async () => {
        expect(await settingsOver({ file: async () => sealed({ apps: ["chat"] }), open: away }).read()).toEqual({ came: { ended: "not", bytes: true, opening: true }, seen: false });
    });
    it("THE STORE COULD NOT BE REACHED: NOT seen", async () => {
        expect(await settingsOver({ file: away }).read()).toEqual({ came: { ended: "not", bytes: false, opening: false }, seen: false });
    });
    it("THE VERY FILE THIS DEVICE'S COPY WAS LAST MADE EQUAL TO, and a change made here that cannot be written now: the reading says 'not', and the file is seen all the same (nothing in it is new)", async () => {
        const over = settingsOver({ file: async () => sealed({ apps: ["chat"] }) });
        await over.read();
        over.settings.set({ appearance: "dark" });
        over.given.write = away;
        expect(await over.read()).toEqual({ came: { ended: "not", bytes: true, opening: false }, seen: true });
    });
    it("no file yet, settings on this device from before there was one, and they cannot be written: the reading FAILS, after it has read: seen", async () => {
        expect(await settingsOver({ file: async () => null, write: away, copy: { v: 1, at: 1, values: { appearance: "dark" } } }).read()).toEqual({ came: { ended: "failed", bytes: false, opening: false }, seen: true });
    });
    it("ONLY THE READING BEGUN LAST IS NOTED: bytes handed to a later question of the store, which is not its own, are not taken for its", async () => {
        const watch = watchedFile();
        const answers: (() => Promise<Uint8Array | null>)[] = [away, async () => sealed({})];
        const store = watch.filing({ read: () => answers.shift()!(), write: async () => undefined });
        watch.begin();
        await store.read().catch(() => undefined);
        await store.read();
        expect(watch.ended("not")).toEqual({ ended: "not", bytes: false, opening: false });
    });
    it("and the vault asked to open other bytes than that reading's was not asked to open its", async () => {
        const watch = watchedFile();
        const seal = watch.sealing({ seal: async (plain) => plain, open: async (bytes) => bytes });
        const store = watch.filing({ read: async () => sealed({}), write: async () => undefined });
        watch.begin();
        const mine = await store.read();
        await seal.open(sealed({ apps: ["shop"] }));
        const before = watch.ended("not").opening;
        await seal.open(mine!);
        expect([before, watch.ended("not").opening]).toEqual([false, true]);
    });
});
