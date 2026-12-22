// WHAT THE DOCK KEEPS AS AN ACCOUNT'S SETTINGS, AS THE PAGE DECLARES IT: the record `HomeSettings` of
// packages/user/Home/client-plugin/api/src/settings.rs, declared again with psio's typed definitions. ONE
// DEFINITION, IN RUST, which says what each member means and why each bound is what it is. This file mirrors it,
// and is held to it by the two files that crate's test writes beside it (./settings-record.test.ts reads both):
// `settings-vectors.txt` (records as text and as bytes) and `settings.schema.json` (psio's schema of the record).
//
// No byte is laid out here: psio's JavaScript packs and unpacks. `homeSettings` is the only way between the kept
// plain bytes and the record (`get`, `set`: common-lib settings-record.ts, which holds the rules of every settings
// record).
//
// IN HOME'S OWN FOLDER, beside the two other records the dock mirrors from Rust (./intro-codec.ts,
// ./peer-schema-codec.ts): the record is the dock's and nobody else's, and its Rust declaration is in Home's
// client plugin. (A file of its own, as they are: psio is most of what this weighs.)
//
// AS A VALUE (what psio's `decode` gives and its `encodeChecked` takes): a member that is not set is `null`; a look
// is its number (`APPEARANCE`); AN APP IS ITS ACCOUNT'S NUMBER, `{ value: <u64 as a bigint> }`; a map from apps is
// a `Map` whose keys are such objects, in the ascending order of the apps' NUMBERS (which is not the order of their
// names) when it was read, and in any order when it is written. A `Map` finds a key by identity, so an app is
// looked up in one by going through its entries and comparing the numbers. What stands in a place of a page is
// `{ type: "App", value: <app> }` or `{ type: "Folder", value: <folder> }`.
//
// A LOOK IS ONE OF THE THREE, here as in Rust: `homeSettings` refuses a record whose look names no case, read or
// to be written, in the words Rust's record has for it (`lookHeld`, below, says why that is this file's to say).
import * as psio from "../../../../../external/psio/js/src/types";

import { accountName, accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { settingsRecord } from "../../../CommonApi/common/packages/common-lib/src/settings-record";

const { bool, custom, enumeration, field, list, map, optional, rawString, record, u8, u32, u64, variant } = psio;

/** THE CAP: the most bytes the record takes, and the largest cap whose header and offsets are two bytes. The folder and the launcher inside it declare the same. */
export const HOME_SETTINGS_MOST = 65_535;
/** The version of what the members mean that this build knows. */
export const HOME_SETTINGS_V = 1;
/** "Apps" is ONE number wherever a member is app by app: the apps of a map, and the apps of a folder. */
export const APPS_MAX = 1024;
/** The most domains an app has refused, and the most bytes of one. */
export const DOMAINS_MAX = 16;
export const DOMAIN_BYTES_MAX = 253;
/** The most pages of the home screen, and the most places of a page. */
export const PAGES_MAX = 1024;
export const PLACES_MAX = 1024;
/** The most BYTES of a folder's name (the page cuts a name at 30 characters; a character is at most 4 bytes). */
export const FOLDER_NAME_BYTES_MAX = 120;

/** An app: its account's number, 8 bytes. In text it is the account's own text (a name, or `#` and 13 characters where the number has no spelling). */
export const AccountNumber = custom("AccountNumber", record("AccountNumber", { value: u64 }, { fixed: true }), {
    toText: (account) => accountName(account.value),
    fromText: (text) => {
        const value = accountNumberFromString(text);
        if (value === 0n) throw new Error("not the text of an account");
        return { value };
    },
});
export type AccountNumber = psio.Infer<typeof AccountNumber>;

/** How things look. The numbers are the record's and do not change. A FOURTH NEEDS A NEW `v`. */
export const APPEARANCE = { Dark: 0, Auto: 1, Light: 2 } as const;
export const Appearance = enumeration(u8, APPEARANCE);

/** A folder of apps on a page of the home screen: the number the view keys it by, what the person called it, and its apps in order. */
export const Folder = record(
    "Folder",
    {
        id: u32,
        name: field(rawString, { utf8: true, max: FOLDER_NAME_BYTES_MAX }),
        apps: field(list(AccountNumber), { max: APPS_MAX }),
    },
    { maxDynamicData: HOME_SETTINGS_MOST },
);

/** What stands in one place of a page: an app, or a folder of apps. A THIRD NEEDS A NEW `v`. */
export const Slot = variant({ App: AccountNumber, Folder });

/** The home screen as the person arranged it: pages, each an ordered list of what stands on it. */
export const Launcher = record(
    "Launcher",
    {
        pages: field(list(list(Slot)), { max: PAGES_MAX, element: { max: PLACES_MAX } }),
    },
    { maxDynamicData: HOME_SETTINGS_MOST },
);

/** The dock's settings of one account: `v` first, then members that are all optional, in the order of the Rust record. */
export const HomeRecord = record(
    "HomeSettings",
    {
        v: u8,
        appearance: optional(Appearance),
        reach: field(optional(map(AccountNumber, bool)), { max: APPS_MAX }),
        media: field(optional(map(AccountNumber, bool)), { max: APPS_MAX }),
        asks: field(optional(map(AccountNumber, bool)), { max: APPS_MAX }),
        hosts_refused: field(optional(map(AccountNumber, list(rawString))), { max: APPS_MAX, values: { max: DOMAINS_MAX, element: { utf8: true, max: DOMAIN_BYTES_MAX } } }),
        launcher: optional(Launcher),
    },
    { maxDynamicData: HOME_SETTINGS_MOST },
);
export type HomeRecord = psio.Infer<typeof HomeRecord>;

/** The record with nothing set: of the version this build knows, so that it is one that can be written. */
export const noHomeSettings = (): HomeRecord => ({ v: HOME_SETTINGS_V, appearance: null, reach: null, media: null, asks: null, hosts_refused: null, launcher: null });

/** What psio's typed layer says of a number that names no case of an enum (Rust's record refuses the dock's bytes with it). */
export const NO_SUCH_CASE = "pssz: value is not an enumerator";
const LOOKS: readonly number[] = Object.values(APPEARANCE);
/**
 * A LOOK IS ONE OF THE THREE: a record whose `appearance` is a number that names no case is no record, as it is none
 * to the Rust record (the terminal, the dock's plugin).
 *
 * On the wire an enum is its number, any number of its width, and that is deliberate (external/psio/docs/pssz-spec.md,
 * 4.5): psio's reader is right to take it. Refusing a number that names no case is the TYPED LAYER's, and psio's
 * JavaScript has no way yet for a typed record to declare an enum closed (gofractally/psio issue 35, "JavaScript: a
 * typed record cannot declare an enum closed"). Until it has, the record says it here. THIS CHECK GOES when psio's
 * JavaScript can declare the enum closed: `Appearance` is then declared so, and psio refuses by itself.
 */
export const lookHeld = (record: { readonly appearance: number | null }): string | undefined => (record.appearance === null || LOOKS.includes(record.appearance) ? undefined : NO_SUCH_CASE);

/** THE ONE WAY between the dock's kept plain bytes and its record. */
export const homeSettings = settingsRecord(psio, HomeRecord, HOME_SETTINGS_V, lookHeld);
