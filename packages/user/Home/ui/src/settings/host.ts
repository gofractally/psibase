// WHAT THE SETTINGS FRAME ASKS OF THE DOCK ITSELF (src/main.ts): the account, its settings as the dock holds them,
// the dock's list of apps, and the few things only the dock can do. main.ts binds it once (`settingsUi.bind`); the
// real hooks (real.ts) and the frame's mount (mount.ts) read it. Nothing here draws and nothing here is data of its own.
import type { HomeSettings } from "../desk";

export type SettingsHost = {
    /** The signed-in account; undefined: nobody. */
    who(): string | undefined;
    /** The network's name as people read it. */
    network(): string;
    /** The account's settings (common-lib settings.ts): a copy on the device at once, the account's sealed file behind it. undefined: nobody is signed in. */
    settings(): { get(): HomeSettings; set(patch: Partial<HomeSettings>): void } | undefined;
    /** Whether the settings on this page are the account's file's, with nothing here unwritten. */
    synced(): boolean;
    /** The person chose how things look: kept, and told to every app's page. */
    choose(appearance: "dark" | "auto" | "light"): void;
    /** The account's apps, as the dock lists them. */
    apps(): { app: string; name: string; about?: string }[];
    /** An app's picture as the dock has it; undefined: a letter is drawn. */
    iconOf(app: string): string | undefined;
    /** The apps whose page asked to be present for the account while closed (the introducer). */
    seen(): string[];
    /** A grant changed: the dock is present for an app, or not, from now. */
    granted(): void;
    /** Forgets where each app was, for this account on this device. */
    forgetPlaces(): void;
    /** The app in front; undefined: the dock's own page. */
    active(): string | undefined;
    /** Whether the stage is the person's to use (false: the dock's own note stands over all of it). */
    usable(): boolean;
    /** Brings the dock's own page in front. */
    showDesktop(): void;
    /** The dock's rows that install the network on this device (src/pwa.ts). */
    installRows(): Node[];
    /** Opens the list in which favourite apps are starred. */
    favourites(): void;
};

let bound: SettingsHost | undefined;
export const bindHost = (host: SettingsHost) => void (bound = host);
export const settingsHost = (): SettingsHost | undefined => bound;
