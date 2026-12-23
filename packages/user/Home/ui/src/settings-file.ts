// AN ACCOUNT'S SETTINGS FILE AND ITS SEAL, AS THE ACCOUNT THE SETTINGS WERE OPENED FOR.
//
// The dock keeps an account's settings as an app's are kept (common-lib settings.ts): a file of the account's own,
// sealed by the vault. The settings write ONCE for a burst of changes, a moment after the last one (1.5 s), and
// nothing tells them that the account in use is another by then. So the vault's two calls and the file's write each
// NAME THE ACCOUNT THE SETTINGS WERE OPENED FOR, never "whoever is in use now":
//   - the supervisor's frame seals and opens only for the account its channel is entered as (Supervisor
//     host/seal.ts): asked as another, it refuses and the vault is asked nothing;
//   - it has a press carried out only by a host that runs as the account the press names (host/call-as.ts): on a
//     channel that is another account's by now it answers "nothing was done", and no host is handed the write.
// A write that fires after the account changed therefore stops at one of the two, the change stays marked unwritten
// in the device's copy of THAT account, and it is written when that account's settings are next opened and read
// (settings.ts `load`).
//
// IN A ROLE the dock's own two channels stay the person's (Supervisor host/acting.ts `toldAs`), so the person's
// settings, changed a moment before a role was entered, are sealed and written as the person all the same.
//
// (Kept apart from main.ts, which draws a document as it loads, so that it can be held to this by tests.)
import type { Carrier } from "./carry";
import type { Receipt } from "./hooks";

/** The settings file's name in the dock's folder of the account's files (Home client-plugin `SETTINGS_FILE`; Supervisor host/user-preferences.ts). */
export const SETTINGS_NAME = "preferences";

export const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromHex = (text: string) => {
    // (A plugin's answer writes bytes as hex in capitals; the vault's in small letters.)
    const hex = text.toLowerCase();
    if (hex.length % 2 || /[^0-9a-f]/.test(hex)) throw new Error("not bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};

/** What the settings' file and seal are reached through: the dock's page gives them (main.ts `takeSettings`). */
export type SettingsWays = {
    /** The dock's carrier, while the supervisor is the dock's account's; THROWS while it is not (main.ts `carrying`). */
    carrying(): Pick<Carrier, "seal">;
    /** The file's bytes as the dock's plugin has them; null: there is none yet (the dock's hooks, `settingsFile`). */
    read(): Promise<Uint8Array | null>;
    /** The file is written AS `as` (the dock's hooks, `writeSettings`). */
    write(bytes: Uint8Array, as: string): Promise<Receipt>;
    /** A change could not be sealed, or could not be written, now. */
    notWritten(): void;
    /** A write of the file got through. */
    written(): void;
};

/** The two things an account's settings are given (common-lib settings.ts `SettingsOptions`: `seal` and `store`). */
export type SettingsFileOf = { seal: { seal(plain: Uint8Array): Promise<Uint8Array>; open(sealed: Uint8Array): Promise<Uint8Array> }; store: { read(): Promise<Uint8Array | null>; write(bytes: Uint8Array): Promise<void> } };

/**
 * The seal and the file of `as`'s settings: every call of the vault's and every write names `as`, the account the
 * settings were opened for (see the top of this file).
 */
export const settingsFileOf = (as: string, ways: SettingsWays): SettingsFileOf => ({
    // THE VAULT'S TWO CALLS, through the one supervisor on the dock's own channel (carry.ts `seal`): the app is the
    // supervisor's word (the dock's origin), the account is this one, and no key comes here.
    seal: {
        seal: async (plain) => {
            try {
                return fromHex(await ways.carrying().seal("seal", SETTINGS_NAME, toHex(plain), as));
            } catch (e) {
                // NOT SEALED (the vault is locked, has no settings key until the passkey next opens it, or the
                // supervisor is another account's by now): as below.
                ways.notWritten();
                throw e;
            }
        },
        open: async (sealed) => fromHex(await ways.carrying().seal("unseal", SETTINGS_NAME, toHex(sealed), as)),
    },
    // THE FILE, `@<account>/apps/home/preferences` of the account's own files: the dock's client plugin asks the
    // Files app's for it (Home client-plugin; the dock's hooks). A write is one transaction from the account's fuel;
    // nobody is asked.
    store: {
        read: async () => {
            ways.carrying();
            return ways.read();
        },
        write: async (bytes) => {
            try {
                ways.carrying();
                const wrote = await ways.write(bytes, as);
                if (wrote.state !== "applied") throw new Error(wrote.refused ?? "not written");
            } catch (e) {
                // NOT WRITTEN (the folder was ended in Files, no fuel, the node is away, the supervisor is another
                // account's by now): the device's copy holds the change, the panel says where the settings are kept
                // now, and nobody is asked anything.
                ways.notWritten();
                throw e;
            }
            ways.written();
        },
    },
});
