// AN ACCOUNT'S PREFERENCES, READ FOR A PAGE AT ITS OWN ADDRESS (decided 2026-12-10; ../../DOCK-APPS.md, "An app's
// settings").
//
// The user's preferences (how things look) are part of the dock's settings: the sealed file
// `@<account>/apps/home/preferences` of the account's own files (common-lib `settings.ts`). A page under the dock
// is told them by the dock, and every page of the network on a device where the dock has run reads them from the
// network's cookie (common-lib `preferences.ts`). A page opened AT ITS OWN ADDRESS ON A DEVICE WHERE THE DOCK HAS
// NOT RUN for this account has neither: THIS FRAME'S OWN PAGE LEARNS THEM as soon as the page under it is the
// account's (host-entry.ts `learn`: an app built with any library is then right from its next page), and a page
// built with this library also asks (`user-preferences`) and keeps the answer in the cookie itself.
//
// WHAT THIS FRAME DOES FOR THAT: fetches the file (anybody can: a user's files are public, and the file is
// ciphertext), has the vault's frame open it AS THE DOCK'S DATA of the account its host runs as, and answers ONLY
// THE PREFERENCES every page is told anyway (`PREFERENCE_KEYS`): the rest of the dock's settings (its favourites)
// is the dock's and is told to nobody. This is the one place the supervisor opens another app's sealed data than
// the asking page's, and it is fixed to that file and those keys: no request names a file, an app or a key.
// NOBODY IS ASKED ANYTHING: a locked vault, or no file, is "not now".
//
// This file imports nothing of the browser: `preferencesIn` is pure, and `readPreferences` is given its doors.

import { DOCK_APP } from "./origin";

/** The dock's settings file's name (Home ui/src/main.ts `takeSettings`; common-lib `settingsPath`). */
export const PREFERENCES_NAME = "preferences";
export const PREFERENCES_PATH = `/apps/${DOCK_APP}/${PREFERENCES_NAME}`;
/** The keys of the dock's settings that are the user's preferences (common-lib preferences.ts `UserPreferences`). */
export const PREFERENCE_KEYS = ["appearance"] as const;
/** The most of a file that is fetched for this: a settings file sealed (seal.ts `SEALED_CAP`). */
const MOST = 2 * 262_144 + 256;

/** The preferences in an opened settings document (`{v:1, at, values}`), each key only if it is a short plain value; undefined: not such a document. */
export const preferencesIn = (text: string): Record<string, unknown> | undefined => {
    let said: { v?: unknown; values?: unknown } | null;
    try {
        said = JSON.parse(text);
    } catch {
        return undefined;
    }
    if (!said || said.v !== 1 || !said.values || typeof said.values !== "object" || Array.isArray(said.values)) return undefined;
    const out: Record<string, unknown> = {};
    for (const key of PREFERENCE_KEYS) {
        const value = (said.values as Record<string, unknown>)[key];
        if (typeof value === "string" && value.length <= 32) out[key] = value;
    }
    return out;
};

export type PreferenceDoors = {
    /** The file's bytes (hex) from the account's files; null: there is none; undefined: it could not be fetched. */
    file(account: string, path: string, most: number): Promise<string | null | undefined>;
    /** The vault's frame opens the dock's data of `account`: the bytes (hex), or undefined (locked, not the account's, changed). */
    open(account: string, app: string, name: string, sealed: string): Promise<string | undefined>;
};

const textOfHex = (hex: string) => {
    const bytes = new Uint8Array(hex.length / 2);
    for (let i = 0; i < bytes.length; ++i) bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return new TextDecoder().decode(bytes);
};

/** `account`'s preferences as its files keep them. `{}`: it keeps none (no file yet). Undefined: not to be had now. */
export const readPreferences = async (account: string, doors: PreferenceDoors): Promise<Record<string, unknown> | undefined> => {
    const sealed = await doors.file(account, PREFERENCES_PATH, MOST);
    if (sealed === null) return {};
    if (sealed === undefined) return undefined;
    const opened = await doors.open(account, DOCK_APP, PREFERENCES_NAME, sealed);
    return opened === undefined ? undefined : preferencesIn(textOfHex(opened));
};
