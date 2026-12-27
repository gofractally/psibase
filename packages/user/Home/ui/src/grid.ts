// THE ACCOUNT'S OWN LIST OF APPS.
//
// WHICH APPS ARE ON A PERSON'S HOME SCREEN IS ONE OF THE ACCOUNT'S OWN SETTINGS (`HomeSettings.apps`, desk.ts): a
// list of app names in the one settings document the dock keeps in the account's own files, sealed by the vault
// with the dock's key for that account, with a copy on this device for the first picture (common-lib `settings.ts`).
// No service keeps the list, so no service and no other app can read which apps a person has, and nothing but the
// person's own press on the dock's own page changes it.
//
// This file is what the dock makes of that list. Nothing in it asks anything, and nothing in it draws: who reads
// and writes the settings, and who is told, is main.ts.
import { MAX_APPS, type Named } from "./desk";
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
 * WHAT IS KNOWN OF THE LIST.
 * "copy": the account's settings file has not been read since the dock started as the account. The list is this
 *         device's copy: it is drawn, and NO APP IS FRAMED FROM IT (arrive.ts `waitsForList`).
 * "known": the reading has ended, WHATEVER IT FOUND: the file was read, or there is none, or it could not be read
 *         now (the vault is locked, the node is away) and this device's copy stands. A frame waits no longer.
 */
export type ListState = "copy" | "known";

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
    /** What is known of the list changed (its apps, or that it is known): whoever draws it or goes by it looks again. */
    changed(): void;
};

/**
 * THE LIST AS THE DOCK GOES BY IT, for one account's settings at a time (`clear`: other settings, another account,
 * a role entered or left).
 */
export const gridList = (d: ListDoings) => {
    /** The first reading of the file of the settings in use has ended. */
    let ended = false;
    /** Which settings are in use, counted: a reading of settings that are no longer in use ends nothing. */
    let turn = 0;
    const names = (): string[] => [...(d.chosen() ?? [])];
    /** The list as whoever goes by it last had it (a name holds no space). */
    let had = "";
    const now = () => names().join(" ");
    return {
        /** The apps of the home screen, by account name, in order. */
        names,
        /** Whether `app` is one of the account's apps. */
        has: (app: string): boolean => names().includes(app),
        state: (): ListState => (ended ? "known" : "copy"),
        /** Whether there is a list to draw: the list is known, or this device has a copy of one the account chose. (Else nothing is known yet, and nothing is drawn as "no apps".) */
        drawn: (): boolean => ended || d.chosen() !== undefined,
        /**
         * THE FIRST READING OF THE FILE OF THE SETTINGS IN USE (common-lib `settings.ts` `load`). The list is known
         * when it ENDS, whether it says the file was read (true), says that it was not (false), or fails: a file that
         * cannot be read now never holds an app's page back for good.
         */
        loaded(first: Promise<boolean>): void {
            const mine = turn;
            const end = () => {
                if (mine !== turn || ended) return;
                ended = true;
                had = now();
                d.changed();
            };
            void first.then(end, end);
        },
        /**
         * THE SETTINGS IN USE SAID SOMETHING (a choice made here; what their file held): whoever goes by the list is
         * told only where the list is another than they had. A setting that is not the list changes nothing of it.
         */
        said(): void {
            const list = now();
            if (list === had) return;
            had = list;
            d.changed();
        },
        /**
         * OTHER SETTINGS ARE IN USE FROM HERE ON. `known`: their file was read before (or they have none): their
         * list is known at once. Else nothing is known of it but this device's copy, until `loaded` ends. Nobody is
         * told: whoever put other settings in use takes the list as it is now.
         */
        clear(known = false): void {
            ended = known;
            turn++;
            had = now();
        },
    };
};
export type GridList = ReturnType<typeof gridList>;
