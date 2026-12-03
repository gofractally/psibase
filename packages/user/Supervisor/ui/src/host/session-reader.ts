// THE SESSION READER: who an app is entered as and which accounts are
// connected to it, read from the legacy key store's own sealed records, so
// that a page which only uses the host of client plugins can draw its
// account menu without the legacy plugin loader.
//
// It is the direct reader (./token-reader.ts) once more, over two records,
// and it is bound by that file's rules, which are not repeated here:
// READ-ONLY IN FACT (nothing is written, deleted, re-sealed or REPAIRED: a
// record this file cannot read stays exactly as it is), the writer's Web
// Lock in shared mode, keys non-extractable, NOTHING OUTLIVES THE CALL
// (every call reads everything again; there is no state in this module),
// and it FAILS CLOSED: anything unexpected is no answer (`ok: false`), which
// the frame tells the page as `unavailable`, and the page then asks the
// legacy supervisor. The format's constants are that file's; the one thing
// stated here is the bytes of the record `ConnectedAccounts`.
//
// WHAT IT ANSWERS, beside the legacy calls a page would make:
//   legacy                                         here
//   host:accounts get-current-user                 the record `logged_in_user`[app], opened, UTF-8, an
//     = `logged_in_user`[app], or none               account's name; no record: `user: null`
//                                                    (malformed: no answer; legacy traps)
//   host:accounts get-connected-accounts           the record `connected_accounts`[app], opened and read as
//     = `connected_accounts`[app] as                 that record; no record: `[]` (legacy: unwrap_or_default);
//     ConnectedAccounts, or an empty list            the names in the order stored, each an account's name
//                                                    (malformed, or a layout with more in it: no answer)
//   a device the legacy path never ran on          the same: nobody and no accounts. The legacy path would
//     (no key store, or none with a key): it         answer from an empty store; this file finds no key and
//     makes a key and finds no record                MAKES NONE.
//   WebKit                                         the same records, with the client key read from the cookie
//                                                    the legacy path keeps it in there (token-reader.ts, WEBKIT);
//                                                    a cookie this document does not see: no answer, never "nobody"
// No token is read here and none is returned.
import { ACCOUNT_FORM, CONNECTED_ACCOUNTS_BUCKET, LOGGED_IN_USER_BUCKET, type ReaderEnv, openStore, recordName } from "./token-reader";

/**
 * The bytes of `ConnectedAccounts { accounts: Vec<String> }` as
 * `psio::to_pssz` writes it (packages/user/Host/plugin/accounts/src/db/apps_table.rs;
 * external/psio/docs/pssz-spec.md 5.1.1 and 5.3.2). Little-endian, 4-byte
 * words (nothing in it is bounded):
 *
 *   u32 fixed_size = 4          the size of the record's fixed region
 *   u32 offset     = 4          of `accounts`, from the start of the fixed region: right after it
 *   the list, to the end:       nothing for an empty list; else one u32 per name, its offset from the
 *                               start of the list (the first is 4 x count), then the names' UTF-8,
 *                               each ending where the next begins (the last at the end)
 *
 * Verified against records written by the real legacy path
 * (session-reader.fixture.json): one name is 04000000 04000000 04000000
 * then the name; two names of 8 bytes are 04000000 04000000 08000000
 * 10000000 then both.
 *
 * Read STRICTLY: a record with another fixed size (a writer that added a
 * member), an offset that is not exactly where this layout puts it, a
 * table that is not ascending or points outside, a name that is not UTF-8
 * of an account's form: all are `undefined`, never a partial list.
 */
const WORD = 4;
const RECORD_FIXED_SIZE = WORD;
/** More names than this is not a record this file reads (a bound on what a malformed record can make it do). */
const MOST_ACCOUNTS = 1024;

export const connectedAccountsOf = (bytes: Uint8Array): string[] | undefined => {
    if (bytes.length < 2 * WORD) return undefined;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (view.getUint32(0, true) !== RECORD_FIXED_SIZE) return undefined;
    if (view.getUint32(WORD, true) !== RECORD_FIXED_SIZE) return undefined;
    const list = bytes.subarray(2 * WORD);
    if (list.length === 0) return [];
    if (list.length < WORD) return undefined;
    const table = view.getUint32(2 * WORD, true);
    if (table === 0 || table % WORD !== 0 || table > list.length) return undefined;
    const count = table / WORD;
    if (count > MOST_ACCOUNTS) return undefined;
    const names: string[] = [];
    const decoder = new TextDecoder("utf-8", { fatal: true });
    let start = table;
    for (let i = 0; i < count; ++i) {
        if (view.getUint32(2 * WORD + i * WORD, true) !== start) return undefined;
        const end = i + 1 < count ? view.getUint32(2 * WORD + (i + 1) * WORD, true) : list.length;
        if (end < start || end > list.length) return undefined;
        let name: string;
        try {
            name = decoder.decode(list.subarray(start, end));
        } catch {
            return undefined;
        }
        if (!ACCOUNT_FORM.test(name)) return undefined;
        names.push(name);
        start = end;
    }
    return names;
};

export type Session = {
    /** Who the app is entered as; null: nobody. */
    user: string | null;
    /** The accounts connected to the app, in the order stored. */
    accounts: string[];
};
/**
 * `names`: the stored names of the two records (what a `storage` event says
 * changed). They are no secret (they are the items' names in localStorage)
 * and open nothing. Absent while the device has no client key.
 */
export type SessionRead =
    | { ok: true; session: Session; names: { user: string; accounts: string } | undefined }
    | { ok: false; why: string };

const no = (why: string): SessionRead => ({ ok: false, why });

/**
 * `app`'s session as the legacy key store has it NOW. `chain` is the chain
 * id as `/common/chainid` gives it. The app is the caller's to establish
 * (the frame reads it from the origin of the window that posted): nothing
 * of one app is answered for another, because the app is in each record's
 * name and the name is what the record is sealed to.
 */
export const readSession = async (app: string, chain: string, env: ReaderEnv): Promise<SessionRead> => {
    try {
        if (!app || !chain) return no("nothing to read for");
        const opened = await openStore(env);
        if (!opened.ok) {
            // The legacy path has sealed nothing on this device: nobody, and no accounts.
            if (opened.neverWritten) return { ok: true, session: { user: null, accounts: [] }, names: undefined };
            return no(opened.why);
        }
        const { nameOf, open, utf8 } = opened.store;

        // The two names first, then BOTH items in one synchronous step: the
        // legacy writer changes them in one turn of its own, so what is read
        // is one state of the store, not half of two.
        const names = {
            user: await nameOf(recordName(chain, LOGGED_IN_USER_BUCKET, app)),
            accounts: await nameOf(recordName(chain, CONNECTED_ACCOUNTS_BUCKET, app)),
        };
        const userValue = env.local.getItem(names.user);
        const accountsValue = env.local.getItem(names.accounts);

        let user: string | null = null;
        if (userValue !== null) {
            const bytes = await open(names.user, userValue);
            if (!bytes) return no("the record of who the app is entered as does not open");
            const name = utf8(bytes);
            if (name === undefined || !ACCOUNT_FORM.test(name)) return no("the record of who the app is entered as is not an account's name");
            user = name;
        }
        let accounts: string[] = [];
        if (accountsValue !== null) {
            const bytes = await open(names.accounts, accountsValue);
            if (!bytes) return no("the record of the connected accounts does not open");
            const list = connectedAccountsOf(bytes);
            if (!list) return no("the record of the connected accounts is of another layout");
            accounts = list;
        }
        return { ok: true, session: { user, accounts }, names };
    } catch (e) {
        return no(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};
