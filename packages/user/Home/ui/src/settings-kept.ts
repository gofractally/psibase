// HOW THE DOCK KEEPS AN ACCOUNT'S SETTINGS: its record (./settings-record.ts, the mirror of the Rust record) in the
// account's sealed file, written only over what was read (common-lib settings-open.ts), and THE RECORD AS THE PAGE
// GOES BY IT (desk.ts `HomeSettings`: a look by its word, apps by their names, the home screen as the launcher's own
// layout).
//
// TWO WAYS BETWEEN THE RECORD AND WHAT THE PAGE GOES BY:
//   - `viewOf(record)`: what the page shows and asks. An app that is no app by the dock's own word (an account with
//     no spelling, a sub-account) is not in it: the page has nothing to show for it.
//   - `changeOf(record, values)`: what a change of the page's is to the record: ONLY THE MEMBERS IT NAMES, and in a
//     map only the entries the page shows. An entry the page does not show stays as it is: the page never saw it,
//     so the page did not take it out.
//
// THE DEVICE'S COPY is one text in the browser's `localStorage`: the one store a page reads AT ONCE, before its
// first picture, and it keeps text and nothing else. So the copy's three byte values (the id the file was read at,
// the record as read, the record with what this page changed) are the members of a small record of the dock's own,
// kept as PSIO'S TEXT of it: psio writes each byte value as hex and reads it back. No byte and no text is laid out
// here. (A store that keeps bytes as bytes answers only later than the first picture.)
//
// A LOOK THAT WAS NEVER CHOSEN IS NONE: it shows as Auto and nothing is written for it.
import * as psio from "../../../../../external/psio/js/src/types";

import { accountName, accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import type { SettingsSeal } from "../../../CommonApi/common/packages/common-lib/src/settings";
import {
    type SettingsAnew,
    type SettingsCopy,
    type SettingsCopyStore,
    type SettingsNotice,
    type SettingsRecordStore,
    type SettingsState,
    openSettingsRecord,
    settingsAnewOffered,
} from "../../../CommonApi/common/packages/common-lib/src/settings-open";
import { type SettingsOutcome, settingsRefusedWords } from "../../../CommonApi/common/packages/common-lib/src/settings-record";
import { type HomeSettings, isApp } from "./desk";
import { type Item, type Layout, isFolder, normalize } from "./launcher-layout";
import { APPEARANCE, type AccountNumber, type HomeRecord, homeSettings, noHomeSettings } from "./settings-record";

const { bytes, optional, record, u8 } = psio;

type Look = NonNullable<HomeSettings["appearance"]>;
const WORD_OF_LOOK: Record<number, Look> = { [APPEARANCE.Dark]: "dark", [APPEARANCE.Auto]: "auto", [APPEARANCE.Light]: "light" };
const LOOK_OF_WORD: Record<Look, number> = { dark: APPEARANCE.Dark, auto: APPEARANCE.Auto, light: APPEARANCE.Light };

/** An app's name where the dock has a word for it; undefined: no app by the dock's word. */
const nameOf = (app: AccountNumber): string | undefined => {
    const name = accountName(app.value);
    return isApp(name) ? name : undefined;
};
const appOf = (name: string): AccountNumber | undefined => {
    const value = isApp(name) ? accountNumberFromString(name) : 0n;
    return value === 0n ? undefined : { value };
};
/** The entries of a map from apps that the page shows, by the apps' names. */
const shown = <V, W>(map: ReadonlyMap<AccountNumber, V>, each: (value: V) => W): Record<string, W> =>
    Object.fromEntries([...map].flatMap(([app, value]) => (nameOf(app) === undefined ? [] : [[nameOf(app), each(value)]])));

const FOLDER_ID = /^f:(\d+)$/;
/** The launcher's layout of the record's home screen: the model's own (launcher-layout.ts `normalize`), naming only what is an app by the dock's word. */
const layoutOf = (launcher: NonNullable<HomeRecord["launcher"]>): Layout =>
    normalize({
        pages: launcher.pages.map((page) =>
            page.flatMap((place): Item[] => {
                if (place.type === "App") return nameOf(place.value) === undefined ? [] : [nameOf(place.value) as string];
                return [{ id: `f:${place.value.id}`, name: place.value.name, apps: place.value.apps.flatMap((app) => nameOf(app) ?? []) }];
            }),
        ),
    });
const launcherOf = (layout: Layout): NonNullable<HomeRecord["launcher"]> => ({
    pages: layout.pages.map((page) =>
        page.flatMap((item): NonNullable<HomeRecord["launcher"]>["pages"][number] => {
            if (!isFolder(item)) return appOf(item) ? [{ type: "App", value: appOf(item) as AccountNumber }] : [];
            const id = FOLDER_ID.exec(item.id);
            return id ? [{ type: "Folder", value: { id: Number(id[1]), name: item.name, apps: item.apps.flatMap((app) => appOf(app) ?? []) } }] : [];
        }),
    ),
});

/** THE RECORD AS THE PAGE GOES BY IT. A member that is not set is absent. */
export const viewOf = (kept: HomeRecord): HomeSettings => ({
    ...(kept.appearance === null ? {} : { appearance: WORD_OF_LOOK[kept.appearance] }),
    ...(kept.reach ? { reach: shown(kept.reach, (flag) => flag) } : {}),
    ...(kept.media ? { media: shown(kept.media, (flag) => flag) } : {}),
    ...(kept.asks ? { asks: shown(kept.asks, (flag) => flag) } : {}),
    ...(kept.hosts_refused ? { hostsRefused: shown(kept.hosts_refused, (domains) => [...domains]) } : {}),
    ...(kept.launcher ? { launcher: layoutOf(kept.launcher) } : {}),
});

/** A map from apps with the page's entries in place of the ones the page shows; what the page does not show stays. `undefined`: the page sets none (what it does not show stays, or the member is none). */
const entries = <V>(now: ReadonlyMap<AccountNumber, V> | null, values: Record<string, V> | undefined): Map<AccountNumber, V> | null => {
    const unseen = [...(now ?? [])].filter(([app]) => nameOf(app) === undefined);
    if (values === undefined) return unseen.length ? new Map(unseen) : null;
    return new Map([...unseen, ...Object.entries(values).flatMap(([name, value]): [AccountNumber, V][] => (appOf(name) ? [[appOf(name) as AccountNumber, value]] : []))]);
};

/**
 * WHAT A CHANGE OF THE PAGE'S IS TO THE RECORD `kept`: the members `values` names and no other. (A key that is
 * there and `undefined` sets the member to none.)
 */
export const changeOf = (kept: HomeRecord, values: Partial<HomeSettings>): Partial<HomeRecord> => ({
    ...("appearance" in values ? { appearance: values.appearance === undefined ? null : LOOK_OF_WORD[values.appearance] } : {}),
    ...("reach" in values ? { reach: entries(kept.reach, values.reach) } : {}),
    ...("media" in values ? { media: entries(kept.media, values.media) } : {}),
    ...("asks" in values ? { asks: entries(kept.asks, values.asks) } : {}),
    ...("hostsRefused" in values ? { hosts_refused: entries(kept.hosts_refused, values.hostsRefused) } : {}),
    ...("launcher" in values ? { launcher: values.launcher === undefined ? null : launcherOf(values.launcher) } : {}),
});

// ---------------------------------------------------------------- the device's copy

/** The version of the copy's own record (not the settings record's `v`). */
const COPY_V = 1;
/** The device's copy as one record: the id the file was read at, its plain bytes, and the plain bytes of the record with this page's unwritten changes. */
const Copy = record("HomeSettingsCopy", { v: u8, id: optional(bytes), read: optional(bytes), mine: optional(bytes) });

/**
 * THE DEVICE'S COPY IN A STORE OF TEXTS (the browser's `localStorage`), under `key`: psio's text of the copy's record.
 * What is there and is no such text, or is of another version of the copy, is no copy.
 */
export const copyIn = (texts: Pick<Storage, "getItem" | "setItem">, key: string): SettingsCopyStore => ({
    read: () => {
        const text = texts.getItem(key);
        if (text === null) return null;
        try {
            const kept = Copy.jsonToValue(text);
            return kept.v === COPY_V ? { id: kept.id, read: kept.read, mine: kept.mine } : null;
        } catch {
            return null;
        }
    },
    write: (copy: SettingsCopy) => texts.setItem(key, Copy.valueToJson({ v: COPY_V, id: copy.id, read: copy.read, mine: copy.mine })),
});

// ---------------------------------------------------------------- the settings, opened

/** An account's settings as the dock's page has them. */
export interface HomeKept {
    /** What the page goes by now: at once, from the device's copy until the file is read. Nothing set where the file is no record of this build's. */
    get(): HomeSettings;
    /** A change of the person's: shown and kept on the device at once, written once after the last of a burst. Refused, and nothing is changed, where nothing may be written (`state`) or the record cannot hold it. */
    set(values: Partial<HomeSettings>): SettingsOutcome<HomeSettings>;
    /**
     * EVERY MEMBER TAKEN FROM ANOTHER ACCOUNT'S DEVICE COPY (the person's own, into a role's): the record as that
     * page has it, with what it has not written yet. Undefined, and nothing is changed: there is no such copy, or
     * what it holds is not this build's record to write (a later build's, no record).
     */
    copyFrom(other: SettingsCopyStore): SettingsOutcome<HomeSettings> | undefined;
    subscribe(fn: (now: HomeSettings) => void): () => void;
    watch(fn: () => void): () => void;
    load(): Promise<boolean>;
    flush(): Promise<void>;
    /** WHETHER THE PERSON MAY START WITH NEW SETTINGS: what the file holds is no record, and cannot be a later build's (common-lib settings-open.ts `settingsAnewOffered`). */
    readonly anewOffered: boolean;
    /** The person starts with new settings: ONE write, only over the file that was read as no record; where somebody wrote meanwhile nothing is written and what is there now is shown (`changed`). For a press of the person's, after Home's question (settings-anew.ts). */
    anew(): Promise<SettingsAnew>;
    readonly remote: boolean;
    readonly unwritten: boolean;
    readonly state: SettingsState;
    readonly notice: SettingsNotice | undefined;
}

const appKey = (app: AccountNumber) => app.value;

/** The dock's settings of one account, opened (common-lib settings-open.ts `openSettingsRecord`, which says how they are kept). */
export const openHomeSettings = (options: { copy: SettingsCopyStore; seal?: SettingsSeal; store?: SettingsRecordStore; debounceMs?: number; later?: (fn: () => void, ms: number) => unknown; cancel?: (timer: unknown) => void }): HomeKept => {
    const opened = openSettingsRecord<HomeRecord>({ record: homeSettings, none: noHomeSettings, entries: { reach: appKey, media: appKey, asks: appKey, hosts_refused: appKey }, ...options });
    /** (The page's view of a record is made once for a record.) */
    let seen: { of: HomeRecord; view: HomeSettings } | undefined;
    const view = (of: HomeRecord): HomeSettings => (seen?.of === of ? seen : (seen = { of, view: viewOf(of) })).view;
    const viewed = (set: SettingsOutcome<HomeRecord>): SettingsOutcome<HomeSettings> => (set.ok ? { ok: true, value: view(set.value) } : set);
    return {
        get: () => view(opened.get()),
        set: (values) => viewed(opened.set(changeOf(opened.get(), values))),
        copyFrom(other) {
            const from = other.read();
            const plain = from?.mine ?? from?.read;
            const got = plain ? homeSettings.get(plain) : undefined;
            const known = got?.ok ? got.value.known() : undefined;
            return known?.ok ? viewed(opened.set(known.value)) : undefined;
        },
        subscribe: (fn) => opened.subscribe((now) => fn(view(now))),
        watch: opened.watch,
        load: opened.load,
        flush: opened.flush,
        get anewOffered() {
            return settingsAnewOffered(opened.state);
        },
        anew: opened.anew,
        remote: opened.remote,
        get unwritten() {
            return opened.unwritten;
        },
        get state() {
            return opened.state;
        },
        get notice() {
            return opened.notice;
        },
    };
};

/**
 * WHY NOTHING OF THE SETTINGS CAN BE CHANGED NOW, as the terminal says it of the same file (rust/clpsi settings):
 * a sentence for the person, or undefined where they are this build's own to change.
 */
export const cannotChange = (state: SettingsState): string | undefined =>
    state.kind === "later"
        ? "A newer version wrote what your Files keep as Home's settings, and this version cannot change them without losing what it does not know."
        : state.kind === "refused"
          ? `What your Files keep as Home's settings is ${settingsRefusedWords(state.refused)}. It is left as it is: nothing is shown and nothing is written.`
          : undefined;

/**
 * WHERE NOTHING OF THE SETTINGS CAN BE CHANGED, WHAT STANDS IN PLACE OF EACH THING OF HOME'S OUTSIDE SETTINGS THAT
 * WOULD CHANGE THEM: one line that says why, and `go`, the press beside it that leads to Settings, General (where
 * the whole reason is, and what can be done about it). Undefined where they are this build's own to change.
 *   `arrange`   the home screen, where a long press would start arranging it
 *   `block`     the dock's bar, where it would offer to block an app that asked again at once: `said(who)`, then `then`
 *   `deny`      the question about a host for an app's files: its "Don't allow" answers this once and is not kept
 */
export const offWords = (state: SettingsState): { go: string; arrange: string; block: { said: (who: string) => string; then: string }; deny: string } | undefined => {
    const why = state.kind === "later" ? "a newer version wrote your settings" : state.kind === "refused" ? "your settings cannot be read" : undefined;
    if (why === undefined) return undefined;
    return {
        go: "Settings",
        arrange: `Arranging is off: ${why}.`,
        block: { said: (who) => `Blocking ${who} is off:`, then: `${why}.` },
        deny: `“Don't allow” will not be remembered: ${why}.`,
    };
};

/** WHAT BECAME OF A CHANGE THAT WAS NOT WRITTEN, as the terminal says it: a sentence for the person. */
export const notChanged = (notice: SettingsNotice): string =>
    notice.kind === "outrun"
        ? `Not changed: what your Files keep as Home's settings was changed from somewhere else each of the ${notice.writes} times this was written. Nothing was written: choose again.`
        : `Not changed: Home's settings could not be saved: ${settingsRefusedWords(notice.refused)}.`;
