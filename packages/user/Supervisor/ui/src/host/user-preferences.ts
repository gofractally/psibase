// AN ACCOUNT'S PREFERENCES, READ FOR A PAGE AT ITS OWN ADDRESS (decided 2026-12-10; ../../DOCK-APPS.md, "An app's
// settings").
//
// The user's preferences (how things look) are part of the dock's settings: the sealed file
// `@<account>/apps/home/preferences` of the account's own files, which holds the dock's settings RECORD (the typed
// packed record `HomeSettings` of packages/user/Home/client-plugin/api/src/settings.rs; the rules of every settings
// record are common-lib `settings-record.ts`). A page under the dock is told them by the dock, and every page of the
// network on a device where the dock has run reads them from the network's cookie (common-lib `preferences.ts`). A
// page opened AT ITS OWN ADDRESS ON A DEVICE WHERE THE DOCK HAS NOT RUN for this account has neither: THIS FRAME'S
// OWN PAGE LEARNS THEM as soon as the page under it is the account's (host-entry.ts `learn`: an app built with any
// library is then right from its next page), and a page built with this library also asks (`user-preferences`) and
// keeps the answer in the cookie itself.
//
// WHAT THIS FRAME DOES FOR THAT: fetches the file (anybody can: a user's files are public, and the file is
// ciphertext), has the vault's frame open it AS THE DOCK'S DATA of the account its host runs as, and answers ONLY
// THE PREFERENCES every page is told anyway: how things look. The rest of the dock's settings (what each app may
// do, the home screen) is the dock's and is told to nobody: THIS FRAME DOES NOT EVEN DECLARE IT (`DockSettings`,
// below, is the record's `v` and its look and no more). This is the one place the supervisor opens another app's
// sealed data than the asking page's, and it is fixed to that file and that member: no request names a file, an app
// or a key. NOTHING IS EVER WRITTEN HERE. NOBODY IS ASKED ANYTHING: a locked vault, or no file, is "not now".
//
// This file imports nothing of the browser: `preferencesIn` is pure, and `readPreferences` is given its doors.
import * as psio from "../../../../../../external/psio/js/src/types";

import { settingsRecord } from "../../../../CommonApi/common/packages/common-lib/src/settings-record";

import { DOCK_APP } from "./origin";

const { enumeration, optional, record, u8 } = psio;

/** The dock's settings file's name (Home ui/src/main.ts `takeSettings`; Home's client plugin `SETTINGS_FILE`). */
export const PREFERENCES_NAME = "preferences";
export const PREFERENCES_PATH = `/apps/${DOCK_APP}/${PREFERENCES_NAME}`;
/** The most of a file that is fetched for this: a settings file sealed (seal.ts `SEALED_CAP`). */
const MOST = 2 * 262_144 + 256;

/** How things look, by the number the dock's record has for each, as every page is told it (common-lib preferences.ts `Appearance`). The numbers are the record's and do not change. */
const LOOKS = { Dark: 0, Auto: 1, Light: 2 } as const;
const LOOK_WORDS: Readonly<Record<number, "dark" | "auto" | "light">> = { [LOOKS.Dark]: "dark", [LOOKS.Auto]: "auto", [LOOKS.Light]: "light" };
/**
 * THE DOCK'S SETTINGS RECORD AS FAR AS THIS FRAME READS IT: its `v` and how things look, which are its first two
 * members, under the record's own cap. A record grows at its end, so what stands after them (always something: the
 * dock's own members) is passed over without being read, and nothing here would have to change when the dock keeps
 * more. What a later `v` means is not known here: such a record is not read at all.
 */
const DockSettings = record("HomeSettings", { v: u8, appearance: optional(enumeration(u8, LOOKS)) }, { maxDynamicData: 65_535 });
/**
 * A LOOK IS ONE OF THE THREE, as it is to the dock and to its Rust record: a record whose look names no case is no
 * record. On the wire an enum is its number, any number of its width, and that is deliberate
 * (external/psio/docs/pssz-spec.md, 4.5): refusing one that names no case is the typed layer's, and psio's JavaScript
 * has no way yet for a typed record to declare an enum closed (gofractally/psio issue 35, "JavaScript: a typed record
 * cannot declare an enum closed"). THIS CHECK GOES when it has: the enum is then declared closed, above.
 */
const lookHeld = (settings: { readonly appearance: number | null }): string | undefined => (settings.appearance === null || settings.appearance in LOOK_WORDS ? undefined : "pssz: value is not an enumerator");
const dockSettings = settingsRecord(psio, DockSettings, 1, lookHeld);

/**
 * The preferences in the dock's settings record (`plain`: its bytes as the vault opened them). `{}`: the person
 * never chose how things look. Undefined: the bytes are no settings record this build reads (another version's,
 * too large, not a record, a look that is none of the three).
 */
export const preferencesIn = (plain: Uint8Array): Record<string, unknown> | undefined => {
    const got = dockSettings.get(plain);
    if (!got.ok) return undefined;
    const look = got.value.shown.appearance;
    return look === null ? {} : { appearance: LOOK_WORDS[look] };
};

export type PreferenceDoors = {
    /** The file's bytes (hex) from the account's files; null: there is none; undefined: it could not be fetched. */
    file(account: string, path: string, most: number): Promise<string | null | undefined>;
    /** The vault's frame opens the dock's data of `account`: the bytes (hex), or undefined (locked, not the account's, changed). */
    open(account: string, app: string, name: string, sealed: string): Promise<string | undefined>;
};

const HEX = /^(?:[0-9a-f]{2})*$/i;
/** The bytes the vault's frame said as hex (its own form for them); undefined: what it said is no bytes. */
const bytesOfHex = (hex: string): Uint8Array | undefined => {
    if (!HEX.test(hex)) return undefined;
    const bytes = new Uint8Array(hex.length / 2);
    for (let i = 0; i < bytes.length; ++i) bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return bytes;
};

/** `account`'s preferences as its files keep them. `{}`: it keeps none (no file yet, or no look chosen). Undefined: not to be had now. */
export const readPreferences = async (account: string, doors: PreferenceDoors): Promise<Record<string, unknown> | undefined> => {
    const sealed = await doors.file(account, PREFERENCES_PATH, MOST);
    if (sealed === null) return {};
    if (sealed === undefined) return undefined;
    const opened = await doors.open(account, DOCK_APP, PREFERENCES_NAME, sealed);
    const plain = opened === undefined ? undefined : bytesOfHex(opened);
    return plain === undefined ? undefined : preferencesIn(plain);
};
