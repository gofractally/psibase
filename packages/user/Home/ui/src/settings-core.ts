// SETTINGS, THE RULES (the frame is settings.ts; the dock binds it in main.ts).
//
// The owner's rule: settings open in a full frame of the dock's own, never in the account's drop-down. The frame is
// open while the dock's own address says so:
//
//   /#settings              Settings (wide: its first section; narrow: the list of sections)
//   /#settings/<section>    one section
//
// so that Back, Forward and a reload work as for an app. An address only SHOWS: nothing is changed by opening one,
// and a section nobody knows is the first one.
import { directAt } from "./direct-installs";
import { type RolePath, settingsSlot } from "./roles-core";
import { type Desk, deskOf, settingsKeyOf } from "./desk";

/** The sections, in the order they are listed: the address's word, the name a person reads, one line. */
export const SECTIONS = [
    { id: "general", name: "General", about: "Appearance, installing, where apps open" },
    { id: "apps", name: "Apps", about: "Add or share apps and manage permissions" },
    { id: "keys", name: "Published keys", about: "The keys others seal messages to you with" },
] as const;
export type SectionId = (typeof SECTIONS)[number]["id"];
const isSection = (word: string): word is SectionId => SECTIONS.some((s) => s.id === word);

/**
 * WHAT AN ADDRESS OF THE DOCK ASKS OF SETTINGS: nothing (undefined) unless it is the dock's own page with `#settings`
 * or `#settings/<word>`; `word` is "" for the bare form.
 */
export const settingsAt = (pathname: string, hash: string): { word: string } | undefined => {
    if (pathname !== "/") return undefined;
    if (directAt(hash)) return { word: "apps" };
    const m = /^#settings(?:\/([^/?#]*))?\/?$/.exec(hash);
    return m ? { word: m[1] ?? "" } : undefined;
};

/** The dock's address for Settings, or one section of it. */
export const settingsAddress = (section?: SectionId): string => `/#settings${section ? `/${section}` : ""}`;

/**
 * WHAT THE FRAME SHOWS for an address.
 * - IN A ROLE: that role's settings, one page ("role"), whatever section the address names: a person in a role is
 *   never shown their own settings as if they were the role's.
 * - A section the address names: that section. A word that names none: the first section.
 * - The bare address: the first section beside the list (wide); the list alone (narrow: a section is opened from it).
 * `list`: the list of sections is on the screen. `back`: a way back to the list is (narrow, in a section).
 */
export type Shown = { section: SectionId | "role" | undefined; list: boolean; back: boolean };
export const shownFor = (at: { word: string }, narrow: boolean, inRole: boolean): Shown => {
    if (inRole) return { section: "role", list: false, back: false };
    if (at.word === "") return narrow ? { section: undefined, list: true, back: false } : { section: SECTIONS[0].id, list: true, back: false };
    return { section: isSection(at.word) ? at.word : SECTIONS[0].id, list: !narrow, back: narrow };
};

/**
 * WHERE THE SETTINGS THE FRAME SHOWS AND CHANGES ARE KEPT ON THIS DEVICE: the one place the dock has always kept
 * them, for the person alone, and beside it one for the person in each role. The frame has no store of its own.
 */
export const settingsStoreFor = (person: string, path: RolePath): string => settingsKeyOf(settingsSlot(person, path));

/**
 * THIS DEVICE'S COPY OF THE SETTINGS OF ONE ACCOUNT IN USE (common-lib `SettingsCache`), BOUND WHEN THE SETTINGS ARE
 * OPENED to where that person keeps them as themselves or in that role, and to no other place afterwards. A change
 * that is kept when other settings are in use by then (a role was entered or left since) lands in the copy it was
 * made for: A WRITE NEVER CROSSES from a person's own settings into a role's, or back. (Among the settings is the
 * account's list of apps: an app added in a role is on that role's home screen and not on the person's.)
 */
export const settingsCopy = (storage: Pick<Storage, "getItem" | "setItem">, person: string, path: RolePath): { read(): string | null; write(text: string): void } => {
    const key = settingsStoreFor(person, path);
    return { read: () => storage.getItem(key), write: (text) => storage.setItem(key, text) };
};

/**
 * THE DESK IN USE (desk.ts `Desk`: which apps are open, and where each was): the person's own while they act as
 * themselves, and ONE APART FROM IT for each role, as the settings are. Entering a role changes nothing of what the
 * person has open as themselves: the role's list of apps is held against the role's desk, never against theirs.
 */
export const deskFor = (stored: Parameters<typeof deskOf>[0], person: string, path: RolePath): Desk => deskOf(stored, settingsSlot(person, path));
