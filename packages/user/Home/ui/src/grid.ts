// THE ACCOUNT'S OWN LIST OF APPS.
//
// WHICH APPS ARE ON A PERSON'S HOME SCREEN IS ONE OF THE ACCOUNT'S OWN SETTINGS (`HomeSettings.apps`, desk.ts): a
// list of app names in the one settings document the dock keeps in the account's own files, sealed by the vault
// with the dock's key for that account, with a copy on this device for the first picture (common-lib `settings.ts`).
// No service keeps the list, so no service and no other app can read which apps a person has, and nothing but the
// person's own press on the dock's own page changes it.
//
// AN ACCOUNT THAT NEVER ADDED OR REMOVED AN APP HAS THE NETWORK'S STARTING GRID: the apps the chain says the
// producers speak for (roles-hooks.ts `startingGrid`), the same for every account of the network. NOTHING IS WRITTEN
// FOR IT: it is asked of the chain at each load, until the account's first "Add" or "Remove" writes its own list
// (the starting grid as it then is, with that one change). From then on the list is the account's alone: an app the
// network gains later is not put on it. ARRANGING THE HOME SCREEN WRITES NO LIST (`arranged`).
//
// This file is what the dock makes of that list. Nothing in it asks anything, and nothing in it draws: who reads
// and writes the settings, who asks the chain, and who is told, is main.ts.
import { type HomeSettings, MAX_APPS, type Named, isApp } from "./desk";
import type { DockApp } from "./store";

/**
 * THE HOME SCREEN'S APPS, from the list's names, in the list's order, each once. An app is shown by what the dock
 * calls it where it knows a name (`called`), and BY ITS ACCOUNT'S OWN NAME where it knows none: an app the person
 * added is never left out for want of a name.
 */
export const gridOf = (names: readonly string[], called: (app: string) => DockApp | Named | undefined): DockApp[] => [...new Set(names)].map((app) => called(app) ?? { app, name: app, about: "" });

/** The list with `app` at its end. One it already has stays where it is, and a list that is full takes no more. */
export const listWith = (names: readonly string[], app: string): string[] => (names.includes(app) || names.length >= MAX_APPS ? [...names] : [...names, app]);
/** The list without `app`. */
export const listWithout = (names: readonly string[], app: string): string[] => names.filter((one) => one !== app);

/**
 * WHAT "Add" WRITES, in its one write: THE ACCOUNT'S OWN LIST with `app` at its end, AND NOTHING ELSE. No other
 * setting goes with it: an app is given nothing by being added (not "may reach you when closed", not the camera and
 * microphone), nothing is recorded about it, and nobody is asked.
 */
export const added = (names: readonly string[], app: string): Partial<HomeSettings> => ({ apps: listWith(names, app) });

/** What the account's settings hold app by app that goes with an app (`removed`). */
type Given = { [K in "reach" | "media" | "asks"]?: Record<string, boolean> | undefined };
/** A setting without `app`'s entry, where it has one of its own (a name every object carries by itself is no entry); undefined: it names the app nowhere. */
const less = (of: Record<string, boolean> | undefined, app: string): Record<string, boolean> | undefined =>
    of && Object.prototype.hasOwnProperty.call(of, app) ? Object.fromEntries(Object.entries(of).filter(([name]) => name !== app)) : undefined;
/**
 * WHAT "Remove" WRITES, in its one write: the list without `app`, AND NOTHING THE ACCOUNT GAVE THAT APP IS LEFT. Its
 * entries of "may reach you when closed" (`reach`), of the camera and microphone (`media`) and its block from asking
 * for approvals (`asks`) go with it: an app the person adds again starts as any app does. Neither switch is shown
 * for an app that is not on the list, so an entry left behind could be seen and taken back nowhere, and would hold
 * again, with no word of the person's, the moment the app is on the list again.
 * A SETTING THAT DOES NOT NAME THE APP IS NOT WRITTEN: what is written here holds over what the account's file has,
 * key by key, when the file is next read (common-lib settings.ts), and a key that did not change is left the file's.
 * NOT TAKEN: what the person refused the app (`hostsRefused`: it grants nothing, and Settings shows it for any app);
 * and what the supervisor keeps for the app on this device, which is not the dock's.
 */
export const removed = (now: Given | undefined, names: readonly string[], app: string): Partial<HomeSettings> => {
    const reach = less(now?.reach, app);
    const media = less(now?.media, app);
    const asks = less(now?.asks, app);
    return { apps: listWithout(names, app), ...(reach ? { reach } : {}), ...(media ? { media } : {}), ...(asks ? { asks } : {}) };
};

/**
 * WHAT ARRANGING THE HOME SCREEN WRITES: the arrangement, and NOTHING OF THE LIST. An account whose person only moved
 * icons has still never added or removed an app: it goes on with the network's starting grid, and has an app the
 * network gains later on its home screen at the next load.
 */
export const arranged = (layout: NonNullable<HomeSettings["launcher"]>): Partial<HomeSettings> => ({ launcher: layout });

/** Where this device keeps the network's starting grid (`startCopy`). The name says nothing of any account. */
export const START_KEY = "home.grid.start.v1";
/**
 * THIS DEVICE'S COPY OF THE NETWORK'S STARTING GRID, names only: what the chain answered the last time it was asked
 * here, for the first picture of an account that never added or removed an app.
 * IT IS THE NETWORK'S, NOT AN ACCOUNT'S: ONE copy, under a name that holds nothing of the person (the starting grid
 * is the same for every account), so it says nothing of who used this browser and signing out has nothing of it to
 * remove. NO APP IS FRAMED FROM IT (`gridList`: the list is not known until the chain has answered).
 * Read strictly: what is not a list of app names, of at most the list's cap, is no copy.
 */
export const startCopy = (storage: Pick<Storage, "getItem" | "setItem">): { read(): string[] | undefined; write(names: readonly string[]): void } => ({
    read: () => {
        try {
            const kept: unknown = JSON.parse(storage.getItem(START_KEY) ?? "null");
            return Array.isArray(kept) && kept.length <= MAX_APPS && kept.every(isApp) ? [...new Set(kept)] : undefined;
        } catch {
            return undefined;
        }
    },
    write: (names) => {
        try {
            storage.setItem(START_KEY, JSON.stringify(names));
        } catch {
            // (No room on this device: there is no copy, and the next load draws the home screen when the chain has answered.)
        }
    },
});

/**
 * WHAT IS KNOWN OF THE LIST.
 * "copy": the account's settings file has not been read since the dock started as the account, or the account never
 *         added or removed an app and THE CHAIN HAS NOT ANSWERED THE STARTING GRID. The list is this device's copy
 *         (of the account's own list; else of the network's starting grid): it is drawn, and NO APP IS FRAMED FROM
 *         IT (arrive.ts `waitsForList`).
 * "known": the reading has ended, WHATEVER IT FOUND: the file was read, or there is none, or it could not be read
 *         now (the vault is locked, the node is away) and this device's copy of the account's own list stands; and,
 *         where the account has no list of its own, the chain has answered the starting grid. A frame waits no longer.
 * "unasked": the reading has ended, the account has no list of its own, and THE CHAIN COULD NOT BE ASKED for the
 *         starting grid. Nothing is concluded from that: what this device kept of it stays drawn, no app is framed,
 *         nothing is taken away, and the dock says that it could not be asked, with the press that asks again.
 */
export type ListState = "copy" | "known" | "unasked";
/** The short reason where the account's apps could not be loaded, as a person would say it (the home screen's place, and the row "Add an app"). */
export const CANT_APPS = "Can't load your apps";

/**
 * WHETHER "Add" AND "Remove" ARE OFFERED. The page's own host is connected (`down` false: the press writes one of
 * the account's settings, through the dock's own plugin, and no other app's host has a say in it); the list is
 * known; AND, WHERE THE PRESS WOULD WRITE THE ACCOUNT'S FIRST LIST (`own` false: this device has no list of the
 * account's own), ONLY WHERE THIS DEVICE HAS SEEN WHAT THE ACCOUNT'S FILE HOLDS (`fileRead`: it was read, which
 * "there is no file yet" is too), or the settings have no file at all (`remote` false: a role's, on this device
 * only).
 * WHY: a first list is written whole (the starting grid as it is, with the one change), and a change made on this
 * device is kept over what the file holds when the file is next read. A file that could not be read now (the vault
 * is locked, the node is away) may hold a list the person made on another device, which this device never saw:
 * one press here would take that whole list's place, in the file too, and no word would be said.
 */
export const mayChange = (of: { down: boolean; state: ListState; own: boolean; remote: boolean; fileRead: boolean }): boolean => !of.down && of.state === "known" && (of.own || !of.remote || of.fileRead);

/**
 * WHAT ONE READING OF THE SETTINGS' FILE CAME TO (common-lib settings.ts `load`), as the dock can tell from outside
 * that module: how the reading ended, and what it asked of the store and of the vault on its way (`watchedFile`).
 */
export type FileReading = {
    /** `load` answered that the file was read ("read"), answered that it was not ("not"), or failed ("failed"). */
    ended: "read" | "not" | "failed";
    /** The store handed the reading the file's bytes (not "there is none", and not a failure). */
    bytes: boolean;
    /** The vault was asked to open those bytes. */
    opening: boolean;
};
/**
 * WHETHER THIS DEVICE HAS SEEN WHAT THE ACCOUNT'S FILE HOLDS, by its last reading:
 *  - "read": yes. The file was opened; or there is none yet; or it is the very file this device's copy was last
 *    made equal to.
 *  - "failed": yes. That module fails a reading only AFTER it has read the file, where the write of this device's
 *    own changes that follows could not be made.
 *  - "not": no (the store could not be reached; the vault is locked; the file is not ours). EXCEPT WHERE THE STORE
 *    HANDED THE BYTES AND THE VAULT WAS NEVER ASKED TO OPEN THEM: they are the very file this device's copy was last
 *    made equal to, nothing in it is new to this device, and what could not be done was the write that follows.
 */
export const fileSeen = (reading: FileReading): boolean => reading.ended !== "not" || (reading.bytes && !reading.opening);

/** The vault's two calls and the file's two, as the settings module takes them (common-lib settings.ts `SettingsSeal`, `SettingsFile`). */
type Sealing = { seal(plain: Uint8Array): Promise<Uint8Array>; open(sealed: Uint8Array): Promise<Uint8Array> };
type Filing = { read(): Promise<Uint8Array | null>; write(bytes: Uint8Array): Promise<void> };
/**
 * THE VAULT'S AND THE FILE'S CALLS, WATCHED for `fileSeen`: handed to the settings module in place of the calls
 * themselves (`sealing`, `filing`), they pass everything on unchanged and note what ONE reading asked. `begin()` is
 * called right before that reading's `load()`: the module's first act in a reading is to ask the store for the file,
 * so the next such call is that reading's, and only the bytes it was handed count as its own when the vault is asked
 * to open some (another reading under way at the same time, the module's own before a write, is not taken for it).
 */
export const watchedFile = () => {
    type Noted = { bytes: Uint8Array | null | undefined; opening: boolean };
    /** The reading begun last; and it again until its question of the store is put. */
    let mine: Noted | undefined;
    let next: Noted | undefined;
    return {
        sealing: (seal: Sealing): Sealing => ({
            seal: (plain) => seal.seal(plain),
            open: (sealed) => {
                if (mine && mine.bytes === sealed) mine.opening = true;
                return seal.open(sealed);
            },
        }),
        filing: (store: Filing): Filing => ({
            read: async () => {
                const asked = next;
                next = undefined;
                const bytes = await store.read();
                if (asked) asked.bytes = bytes;
                return bytes;
            },
            write: (bytes) => store.write(bytes),
        }),
        begin(): void {
            mine = next = { bytes: undefined, opening: false };
        },
        /** How the reading begun last ended, with what it asked. */
        ended(how: FileReading["ended"]): FileReading {
            return { ended: how, bytes: !!mine?.bytes, opening: !!mine?.opening };
        },
    };
};

/**
 * WHETHER THE LIST OF SETTINGS THAT ARE PUT IN USE IS KNOWN AT ONCE, with no reading of their file first.
 *  - Settings that have no file (a role's: they are on this device only): yes.
 *  - Settings whose file was read since the dock started as the account (`readBefore`): yes.
 *  - A ROLE WAS ENTERED OR LEFT (`switched`: the dock had shown the account's apps already) AND THIS DEVICE HAS THE
 *    LIST (`has`): yes. The home screen and the app in front come from this device's copy at once; the file is read
 *    after, and the home screen follows what it says where that differs.
 *  - Else no: WHEN THE DOCK STARTS AS AN ACCOUNT NO APP IS FRAMED FROM A COPY, and a device that has no list waits.
 */
export const knownAtOnce = (of: { remote: boolean; readBefore: boolean; switched: boolean; has: boolean }): boolean => !of.remote || of.readBefore || (of.switched && of.has);

/**
 * WHAT IS IN FRONT ONCE ANOTHER ACCOUNT IS IN USE (a role entered or left; every frame was unloaded for it).
 * `was`: the app that was in front, where it was, and whether it was one of the apps of the list that was in use.
 * `now`: the list now in use; the app that was put down the last time this account was left (`left`); and where
 * each app was on this account's own desk.
 *  - THE APP THAT WAS IN FRONT STAYS IN FRONT, at the place it was, as the account now in use;
 *  - UNLESS IT WAS ONE OF THE LIST'S APPS AND THE LIST NOW IN USE LACKS IT: an app a person added as themselves is
 *    not opened in a role that does not have it. It is PUT DOWN (`put`: remembered for the account that was left);
 *  - then, and where nothing was in front, the app that was put down for this account is in front again, at the
 *    place its own desk kept, with no press, where its list still has it;
 *  - else the home screen (`front` undefined).
 */
export const frontAfter = (
    was: { app: string; at: string | undefined; listed: boolean } | undefined,
    now: { has(app: string): boolean; left: string | undefined; place(app: string): string | undefined },
): { front: { app: string; at: string | undefined } | undefined; put: string | undefined } => {
    if (was && (!was.listed || now.has(was.app))) return { front: { app: was.app, at: was.at }, put: undefined };
    const back = now.left !== undefined && now.has(now.left) ? { app: now.left, at: now.place(now.left) } : undefined;
    return { front: back, put: was?.app };
};

/** What the list is made of, handed over so that it is tested without a page. */
export type ListDoings = {
    /** The list the settings in use hold now (this device's copy until their file is read). Undefined: the account never added or removed an app. */
    chosen(): readonly string[] | undefined;
    /** The network's starting grid as this device kept it (`startCopy`). Undefined: it kept none. */
    kept(): readonly string[] | undefined;
    /** The chain answered another starting grid than this device kept: the answer is kept in its place. */
    keep(names: readonly string[]): void;
    /** What is known of the list changed (its apps, or what is known of them): whoever draws it or goes by it looks again. */
    changed(): void;
};

/**
 * THE LIST AS THE DOCK GOES BY IT, for one account's settings at a time (`clear`: other settings, another account,
 * a role entered or left). THE ACCOUNT'S OWN LIST where it has one; else THE NETWORK'S STARTING GRID, as the chain
 * answered it since this page was loaded (`started`); and until it has answered, as this device kept it (`kept`),
 * which is drawn and frames nothing.
 */
export const gridList = (d: ListDoings) => {
    /** The first reading of the file of the settings in use has ended. */
    let ended = false;
    /** Which settings are in use, counted: a reading of settings that are no longer in use ends nothing. */
    let turn = 0;
    /** The network's starting grid, as the chain answered it since this page was loaded. The network's: it stays when other settings are put in use. */
    let start: readonly string[] | undefined;
    /** The chain could not be asked for it, the last time it was asked for the settings in use. */
    let cant = false;
    const from = (): readonly string[] | undefined => d.chosen() ?? start ?? d.kept();
    const names = (): string[] => [...(from() ?? [])];
    const state = (): ListState => (!ended ? "copy" : d.chosen() !== undefined || start !== undefined ? "known" : cant ? "unasked" : "copy");
    const now = () => `${state()} ${names().join(" ")}`;
    /** The list, and what is known of it, as whoever goes by it last had them (a name holds no space). At first: nothing known, and no app. */
    let had = "copy ";
    /** Whoever goes by the list is told, only where its apps or what is known of them is another than they had. */
    const tell = () => {
        const is = now();
        if (is === had) return;
        had = is;
        d.changed();
    };
    return {
        /** The apps of the home screen, by account name, in order. */
        names,
        /** Whether `app` is one of the account's apps. */
        has: (app: string): boolean => names().includes(app),
        state,
        /** Whether there is a list to draw: the list is known, or this device has a copy (of the account's own list, or of the network's starting grid). (Else nothing is known yet, and nothing is drawn as "no apps".) */
        drawn: (): boolean => state() === "known" || from() !== undefined,
        /** Whether the starting grid is wanted of the chain: the settings in use hold no list of the account's own, and the chain has not answered since this page was loaded. */
        wantsStart: (): boolean => d.chosen() === undefined && start === undefined,
        /**
         * THE FIRST READING OF THE FILE OF THE SETTINGS IN USE (common-lib `settings.ts` `load`). It has ENDED whether
         * it says the file was read (true), says that it was not (false), or fails: a file that cannot be read now
         * never holds an app's page back for good. The list is known then, where the account has one of its own;
         * else when the chain has answered the starting grid.
         */
        loaded(first: Promise<boolean>): void {
            const mine = turn;
            const end = () => {
                if (mine !== turn) return;
                ended = true;
                tell();
            };
            void first.then(end, end);
        },
        /**
         * THE CHAIN ANSWERED THE STARTING GRID (roles-hooks.ts `startingGrid`), which may be "no app". It is the
         * list of every account that has none of its own, from here on; and where it is another than this device
         * kept, the copy is replaced by it.
         */
        started(answer: readonly string[]): void {
            start = [...answer];
            if (start.join(" ") !== d.kept()?.join(" ")) d.keep(start);
            tell();
        },
        /**
         * THE CHAIN COULD NOT BE ASKED FOR IT: nothing is put in, nothing is kept, and it is asked again (`asking`;
         * and at the next load). (An answer it gave before stands: a later failure takes nothing back.)
         */
        unasked(): void {
            cant = true;
            tell();
        },
        /** It is being asked for again: "could not be asked" is no longer the last word. */
        asking(): void {
            cant = false;
            tell();
        },
        /**
         * THE SETTINGS IN USE SAID SOMETHING (a choice made here; what their file held): whoever goes by the list is
         * told only where the list is another than they had. A setting that is not the list changes nothing of it.
         */
        said: tell,
        /**
         * OTHER SETTINGS ARE IN USE FROM HERE ON. `known`: their file was read before (or they have none): their
         * list is known at once (where they hold none of the account's own: once the chain has answered the starting
         * grid). Else nothing is known of it but this device's copy, until `loaded` ends. Nobody is told: whoever
         * put other settings in use takes the list as it is now.
         */
        clear(known = false): void {
            ended = known;
            turn++;
            cant = false;
            had = now();
        },
    };
};
export type GridList = ReturnType<typeof gridList>;
