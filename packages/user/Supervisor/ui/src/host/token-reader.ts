// The DIRECT READER: who an app is entered as and that user's query token,
// read from the legacy key store's own sealed records with WebCrypto, so
// that a page which only uses the host of client plugins does not load the
// legacy plugin loader (about fifty files) to learn them.
//
// It answers exactly what `Supervisor.hostIdentity` (../supervisor.ts)
// answers when someone is signed in, or it answers NOTHING (`undefined`)
// and the caller asks `hostIdentity`. The legacy path stays the authority:
// this file is a second reader of its records and nothing else.
//
// RULES (gofractally/psibase#2315; each has a test in token-reader.test.ts)
//   1. READ-ONLY IN FACT. Nothing here writes, deletes or re-seals: no
//      `setItem`, no `removeItem`, no IndexedDB `readwrite` transaction, no
//      object store made (a database that does not exist yet is not made:
//      the open is aborted), no cookie SET, no request to the node. The client
//      key is read under the legacy writer's Web Lock (`CLIENT_KEY_LOCK`)
//      in SHARED mode: `loadClientKey` takes it exclusively while it may be
//      generating and storing the key, so that a reader of the same
//      IndexedDB does not see the store between "no key" and "key stored".
//      On WEBKIT the key is in a cookie of this origin
//      (../device-storage.ts): it is read from the document's cookie text
//      under the same lock, and IndexedDB is not opened. There the lock is
//      no promise about the cookie text, which is the browser's to show: a
//      cookie that was just set may not show in it yet. A reader that sees
//      no cookie has no answer (rule 2), and what it sees at its next call
//      is what it goes by. The cookie is renewed by the legacy path
//      whenever that runs, never here.
//   2. FAILS CLOSED. Anything unexpected is "no answer": no lock manager, a
//      WebKit browser with no document or without the key's cookie (a cookie
//      that is gone says nothing about what was sealed: never "nobody"),
//      no database or store or another version of it, no key or a key that
//      is not 32 bytes, a record that is missing, is not base64, is too
//      short or does not open (AES-GCM refuses a wrong key, a changed byte
//      and a record moved to another name), a user that is not the one the
//      caller expects, a token that is not text of a token's form, names
//      another account or has expired. Never a partial answer (a user without a token) and
//      never a remembered one: every call reads everything again.
//   3. ONE STATEMENT OF THE FORMAT: the constants below, each naming the
//      file and the item it mirrors (by name: line numbers rot). Each of
//      those has a comment that points back here.
//   4. NOTHING OUTLIVES THE CALL. The derived keys are NON-EXTRACTABLE
//      `CryptoKey`s held in locals; the client key's bytes are zeroed when
//      the keys are derived; the token is returned to the caller and is not
//      kept, logged or put on any object here. This module has no state.
//   5. THE SAME ANSWER AND THE SAME CHECKS as `hostIdentity`; see
//      `readIdentity` below, where they are set side by side.
//
// WHERE THE RECORDS ARE is behind an interface (./hostdb-rows.ts,
// `RecordSource`). On this line it is the supervisor origin's localStorage
// (`localRows`: exactly the reads this file always made), and everything
// above holds as written. The team's PR #2134 moves the records to the node
// (gofractally/psibase#2376); the same readers then read through the node's
// source, which differs in three stated ways: a record's name has no chain
// id (`plainName`), a row is raw bytes (not base64 text), and a record that
// is NOT FOUND is no longer evidence of anything unless the node positively
// says it holds nothing (`readRows`; session-reader.ts states the rule).
// That path is exercised by tests against a fake node (hostdb-fake.ts) and
// is NOT used on this line: `browserEnv` names no source, so it is
// localStorage. With the node as the source rule 1's "no request to the
// node" becomes "one kind of request, the read": the reader still mints no
// device, writes no row and sets no cookie itself.
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountNumber, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type RecordSource, type Row, localRows } from "./hostdb-rows";

// ---------------------------------------------------------------------
// THE FORMAT (mirrors of the legacy writer; change both or neither)

/** HKDF-SHA256 info of the HMAC key. Mirrors `HMAC_INFO`, packages/user/Host/plugin/db/src/crypto.rs. */
export const HMAC_INFO = "host:db hmac-sha256";
/** HKDF-SHA256 info of the AES-256-GCM key. Mirrors `AES_INFO`, packages/user/Host/plugin/db/src/crypto.rs. */
export const AES_INFO = "host:db aes-256-gcm";
// The HKDF has NO salt (`Hkdf::<Sha256>::new(None, client_key)`, crypto.rs),
// which RFC 5869 defines as a salt of zeros: WebCrypto's empty salt.

/** Bytes of the client key (`loadClientKey`, ../client-key.ts: 32 random bytes, base64url without padding). */
const CLIENT_KEY_BYTES = 32;
/** The item the client key is kept under. Mirrors `CLIENT_KEY_NAME`, ../client-key.ts. */
const CLIENT_KEY_NAME = "HOSTDB-KEY";
/** The Web Lock the legacy path writes the client key under. Mirrors `CLIENT_KEY_LOCK`, ../client-key.ts. */
const CLIENT_KEY_LOCK = "hostdb-client-key";
/** Where the client key is, outside WebKit. Mirrors `IDB_NAME`, `IDB_STORE` and the version `1`, ../device-storage.ts. */
const KEY_DB = "supervisor";
const KEY_DB_VERSION = 1;
const KEY_STORE = "device-storage";

/**
 * A record's plaintext name. Mirrors packages/user/Host/plugin/db/src/bucket.rs:
 * `Bucket::new` builds "{chain_id}:{mode}:{service_account}:{identifier}"
 * and `get_key` appends ":{key}". The chain id is the text
 * `/common/chainid` answers (UPPERCASE hex); the mode of a non-transactional
 * database is "non-trx"; the service account is the plugin's service,
 * `host` for both plugins read here.
 */
export const recordName = (chain: string, bucket: string, key: string) => `${chain}:${bareName(bucket, key)}`;
export const MODE_NON_TRANSACTIONAL = "non-trx";
export const PLUGIN_SERVICE = "host";
/**
 * The same WITHOUT the chain id: a record's plaintext name once the records are on the node. The
 * team's PR #2134 drops the chain id there (`Bucket::new` builds "{mode}:{service}:{identifier}" on
 * their main): a node is of one chain. Not on this line yet.
 */
export const bareName = (bucket: string, key: string) => `${MODE_NON_TRANSACTIONAL}:${PLUGIN_SERVICE}:${bucket}:${key}`;
/** A record's plaintext name as `source` has it: with the chain id in this browser's storage, without it on the node. */
export const plainName = (source: Pick<RecordSource, "kind">, chain: string, bucket: string, key: string) =>
    source.kind === "local" ? recordName(chain, bucket, key) : bareName(bucket, key);
/** Who each app is entered as: key = the app, value = the account's name as UTF-8. Mirrors `logged_in_user_table`, packages/user/Host/plugin/accounts/src/db/apps_table.rs. */
export const LOGGED_IN_USER_BUCKET = "logged_in_user";
/**
 * The accounts connected to each app: key = the app, value = `psio::to_pssz` of the record
 * `ConnectedAccounts { accounts: Vec<String> }` (read by ./session-reader.ts, which states that
 * record's bytes). Mirrors `connected_accounts_table` and `ConnectedAccounts`,
 * packages/user/Host/plugin/accounts/src/db/apps_table.rs.
 */
export const CONNECTED_ACCOUNTS_BUCKET = "connected_accounts";
/** A user's query tokens: key = the app, value = `psio::to_pssz(&String)`, which for a String alone is its UTF-8 bytes with nothing before them. Mirrors `bucket_id`, packages/user/Host/plugin/auth/src/lib.rs. */
export const queryTokensBucket = (user: string) => `query_tokens-${user}`;
// Both are `StorageDuration::Persistent`: the supervisor origin's
// localStorage (`getStorage`, ../plugin/plugin-host.ts). There, an item's
// NAME is the lowercase hex of HMAC-SHA256(hmac key, plaintext name)
// (`hmac_storage_key`, crypto.rs) and its VALUE is standard base64
// (`dbSet`, plugin-host.ts) of nonce || ciphertext || tag (`encrypt`,
// packages/user/Aes/plugin/src/aead.rs), AES-256-GCM with the item's
// name (the hex text) as the associated data (`EncryptedStore::get`,
// packages/user/Host/plugin/db/src/encrypted.rs).
// (On the node, after #2134, the name and the sealing are the same and the
// value is the sealed bytes themselves, not base64 text: ./hostdb-rows.ts.)
export const NONCE_BYTES = 12;
export const TAG_BYTES = 16;

/** A token's form: three base64url parts. Its middle part is JSON whose `sub` is the account (RTransact's login token). */
const TOKEN_FORM = /^[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/;
const EXPIRY_MARGIN_SECS = 30;
/**
 * A token's `exp` in its ONE form: a JSON number, whole seconds. The node writes the token with psio's `to_ijson`
 * (libraries/psibase/common/include/psibase/jwt.hpp `encodeJWT`; RTransact's LoginTokenData.exp is a 64-bit integer),
 * which writes an integer JavaScript holds exactly as a bare number, and seconds since the epoch always are one. Text
 * of digits is not an `exp`: no second form is read.
 */
const expOf = (exp: unknown): number | undefined => (typeof exp === "number" && Number.isSafeInteger(exp) ? exp : undefined);
/** An account's name as the chain writes one (`account_number_from_str`, rust/psibase_names/src/account_number.rs: 1 to 24 of a-z, 0-9 and single hyphens inside). */
export const ACCOUNT_FORM = accountNamePattern;

// ---------------------------------------------------------------------

/** What the reader touches. Only what is read is in the types: there is no way to write through them. */
export type ReaderEnv = {
    /** The supervisor origin's persistent storage: read by name, nothing else. */
    local: { getItem(name: string): string | null };
    /**
     * Where the sealed records are, if not `local` (./hostdb-rows.ts). Absent on this line, always:
     * the records are `local`'s items. Named by tests of the node's source, and by the change that
     * brings the team's PR #2134 here.
     */
    rows?: RecordSource;
    /**
     * Only with the node as the source: the legacy path's own LIGHT START for a device that has no
     * client key or that the node does not know (401): make the key, mint the device, by the legacy
     * path's own modules under their own locks, and nothing else of it (no plugin loader). Run at
     * most once in a read, which is then tried once more. Absent: such a device gets no answer.
     * This file makes no key and mints nothing itself.
     */
    start?: () => Promise<void>;
    idb: Pick<IDBFactory, "open">;
    locks: { request(name: string, options: { mode: "shared" }, run: () => Promise<unknown>): Promise<unknown> } | undefined;
    subtle: SubtleCrypto;
    userAgent: string;
    /** This document's cookie text, where there is a document: where the client key is on WebKit. Only read. */
    cookie?: () => string;
    now?: () => number;
};

export type Identity = { user: string; token: string };
/** An answer, or why there is none (for the caller's fallback and for tests; a reason never holds a secret). */
export type Read = { ok: true; identity: Identity } | { ok: false; why: string };

const no = (why: string): { ok: false; why: string } => ({ ok: false, why });

// As device-storage.ts's `isWebKit`: there the client key is in a cookie.
// Telling a browser by its user agent is acceptable HERE only because every
// miss fails closed: a WebKit browser not recognized finds no key in
// IndexedDB (no database, or no key in it) and gets no answer; another
// browser taken for WebKit gets no answer either. In both cases the caller
// asks `Supervisor.hostIdentity`. Nothing may come to rest on this test
// that would answer wrongly when it misses.
const isWebKit = (userAgent: string) =>
    userAgent.includes("AppleWebKit") && !["Chrome/", "Chromium/", "Edg/"].some((token) => userAgent.includes(token));

/** The value of the cookie `name` in a document's cookie text, if it is there exactly once. */
const cookieValue = (cookies: string, name: string): string | undefined => {
    const found = cookies
        .split(";")
        .map((part) => part.trim())
        .filter((part) => part.startsWith(`${name}=`));
    return found.length === 1 ? found[0].slice(name.length + 1) : undefined;
};

const bytesOf = (binary: string) => Uint8Array.from(binary, (c) => c.charCodeAt(0));
/** Base64url without padding (of exactly `length` bytes, if given), or undefined. */
const fromBase64Url = (text: unknown, length?: number): Uint8Array | undefined => {
    if (typeof text !== "string" || !/^[A-Za-z0-9_-]*$/.test(text)) return undefined;
    try {
        const bytes = bytesOf(atob(text.replace(/-/g, "+").replace(/_/g, "/")));
        return length === undefined || bytes.length === length ? bytes : undefined;
    } catch {
        return undefined;
    }
};
const hex = (bytes: ArrayBuffer) => Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, "0")).join("");

/** The client key's stored text, read and nothing more: a database or a store that is not there is not made. */
/** There is no key store on this device: the legacy path has never run here. */
const NO_KEY_STORE = Symbol("no key store");
const storedClientKey = (idb: Pick<IDBFactory, "open">): Promise<unknown> =>
    new Promise((resolve, reject) => {
        // No version: the database is opened as it is.
        const open = idb.open(KEY_DB);
        let made = false;
        open.onupgradeneeded = () => {
            // It did not exist. It is the legacy path's to make: this open is undone.
            made = true;
            open.transaction?.abort();
        };
        open.onerror = (event) => {
            event.preventDefault?.();
            if (made) resolve(NO_KEY_STORE);
            else reject(new Error("the key store could not be opened"));
        };
        open.onblocked = () => reject(new Error("the key store is being changed"));
        open.onsuccess = () => {
            const db = open.result;
            try {
                // (An upgrade that was not undone: never taken for a store.)
                if (made) throw new Error("the key store was being made");
                if (db.version !== KEY_DB_VERSION) throw new Error("the key store is of another version");
                if (!db.objectStoreNames.contains(KEY_STORE)) throw new Error("the key store has no such store");
                const tx = db.transaction(KEY_STORE, "readonly");
                const get = tx.objectStore(KEY_STORE).get(CLIENT_KEY_NAME);
                tx.oncomplete = () => {
                    db.close();
                    resolve(get.result);
                };
                tx.onabort = tx.onerror = () => {
                    db.close();
                    reject(new Error("the key store could not be read"));
                };
            } catch (e) {
                db.close();
                reject(e);
            }
        };
    });

/** The sealed store, opened for reading: names and records, by the keys derived from the device's client key. */
export type Store = {
    /** The stored name of a record's plaintext name. */
    nameOf(plain: string): Promise<string>;
    /** A record's plaintext, from its sealed bytes; undefined if they are not a record that opens under `name`. */
    open(name: string, sealed: Uint8Array): Promise<Uint8Array | undefined>;
    utf8(bytes: Uint8Array): string | undefined;
};
/**
 * `neverWritten`: this device has no key store, or a key store of the
 * expected form with no client key in it. The legacy path seals every
 * record under that key, so it has sealed nothing a reader could open: a
 * caller that reads "is there a record" may answer "there is none" (the
 * session reader does). A caller that needs a record has no answer.
 */
export type Opened = { ok: true; store: Store } | { ok: false; why: string; neverWritten?: true };

/** The keys, under the writer's lock (shared), non-extractable; nothing of them outlives the caller's use of `store`. */
export const openStore = async (env: ReaderEnv): Promise<Opened> => {
    if (!env.locks?.request) return no("no lock manager");
    // The client key, under the writer's lock, shared.
    let stored: unknown;
    if (isWebKit(env.userAgent)) {
        // WEBKIT: the key is in a cookie of this origin (device-storage.ts `HostCookieStorage`), which a document of
        // this origin reads as it reads its storage. It is READ here and nothing else: the cookie is renewed by the
        // legacy path whenever that runs (`loadClientKey`), never by this reader. A browser where it cannot be read
        // (a worker, no cookie) has NO ANSWER, and not "nobody": a cookie that is not there says nothing about what
        // was sealed (a browser may have dropped it), so the caller asks as it did before this reader read it.
        const cookie = env.cookie;
        if (!cookie) return no("the client key is not in IndexedDB on this browser");
        await env.locks.request(CLIENT_KEY_LOCK, { mode: "shared" }, async () => {
            stored = cookieValue(cookie(), `__Host-${CLIENT_KEY_NAME}`);
        });
        if (stored === undefined) return no("the client key is not in this browser's cookie");
    } else {
        await env.locks.request(CLIENT_KEY_LOCK, { mode: "shared" }, async () => {
            stored = await storedClientKey(env.idb);
        });
        if (stored === NO_KEY_STORE) return { ...no("there is no key store yet"), neverWritten: true };
        if (stored === undefined) return { ...no("no client key"), neverWritten: true };
    }
    const clientKey = fromBase64Url(stored, CLIENT_KEY_BYTES);
    stored = undefined;
    if (!clientKey) return no("the client key is not 32 bytes of base64url");

    // Both keys non-extractable; the bytes they came from are zeroed.
    const text = new TextEncoder();
    const derive = async (info: string, algorithm: AesKeyGenParams | HmacKeyGenParams, usage: KeyUsage) =>
        env.subtle.deriveKey(
            { name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: text.encode(info) },
            base,
            algorithm,
            false,
            [usage],
        );
    let base: CryptoKey;
    let hmacKey: CryptoKey;
    let aesKey: CryptoKey;
    try {
        base = await env.subtle.importKey("raw", clientKey as BufferSource, "HKDF", false, ["deriveKey"]);
        hmacKey = await derive(HMAC_INFO, { name: "HMAC", hash: "SHA-256", length: 256 }, "sign");
        aesKey = await derive(AES_INFO, { name: "AES-GCM", length: 256 }, "decrypt");
    } finally {
        clientKey.fill(0);
    }

    const nameOf = async (plain: string) => hex(await env.subtle.sign("HMAC", hmacKey, text.encode(plain)));
    /** A record's plaintext, from its sealed bytes; undefined if they are not a record that opens under `name`. */
    const open = async (name: string, sealed: Uint8Array): Promise<Uint8Array | undefined> => {
        if (sealed.length < NONCE_BYTES + TAG_BYTES) return undefined;
        try {
            return new Uint8Array(
                await env.subtle.decrypt(
                    { name: "AES-GCM", iv: sealed.subarray(0, NONCE_BYTES) as BufferSource, additionalData: text.encode(name), tagLength: TAG_BYTES * 8 },
                    aesKey,
                    sealed.subarray(NONCE_BYTES) as BufferSource,
                ),
            );
        } catch {
            return undefined;
        }
    };
    const utf8 = (bytes: Uint8Array): string | undefined => {
        try {
            return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
        } catch {
            return undefined;
        }
    };

    return { ok: true, store: { nameOf, open, utf8 } };
};

/** The source of the sealed records for `env`: the one it names, else this browser's localStorage. */
export const sourceOf = (env: ReaderEnv): RecordSource => env.rows ?? localRows(env.local);

/** The store opened and the rows of some records read in ONE read of the source; or why not. */
export type RowsOpened =
    | { ok: true; store: Store; source: RecordSource; names: string[]; rows: Row[]; device: "known" | "new" | "local" | "unknown" }
    /** `neverWritten`: only with this browser's storage as the source (see `Opened`). */
    | { ok: false; why: string; neverWritten?: true };

/**
 * Opens the store and reads the records `plain` names (given the source, so
 * that a name is the source's form of it): the stored names first, then ALL
 * the rows in one read of the source (one synchronous step in localStorage,
 * one request to the node).
 *
 * With the node as the source and a light start given (`env.start`): a
 * device with no client key, or one the node answers 401 to, is started
 * once and read once more. A device with no client key is otherwise NO
 * ANSWER there (`neverWritten` is not said): no name can be derived, so the
 * node cannot be asked, and "the legacy path sealed nothing in this
 * browser" says nothing about what a node holds.
 */
export const readRows = async (env: ReaderEnv, plain: (source: RecordSource) => string[]): Promise<RowsOpened> => {
    const source = sourceOf(env);
    const attempt = async (): Promise<RowsOpened & { startable?: boolean }> => {
        const opened = await openStore(env);
        if (!opened.ok) return source.kind === "local" ? opened : { ok: false, why: opened.why, startable: opened.neverWritten === true };
        const names: string[] = [];
        for (const name of plain(source)) names.push(await opened.store.nameOf(name));
        const read = await source.read(names);
        if (!read.ok) return { ok: false, why: read.why, startable: source.kind === "node" && read.status === 401 };
        if (read.rows.length !== names.length) return no("the source did not answer for each record");
        return { ok: true, store: opened.store, source, names, rows: read.rows, device: read.device };
    };
    let got = await attempt();
    if (!got.ok && got.startable && env.start) {
        await env.start();
        got = await attempt();
    }
    if (got.ok) return got;
    return got.neverWritten ? { ok: false, why: got.why, neverWritten: true } : no(got.why);
};

/**
 * Is a token's subject the account `user`? The node writes the subject as the text of the account's NUMBER
 * (RTransact's LoginTokenData.sub is an AccountNumber). For a name whose number holds no spelling that text is
 * "#" and 13 characters, not the name the person is entered as, so the two are compared as numbers, by the coder
 * the host packs transactions with. A subaccount of the user, a text that is no account and a subject that is not
 * text are each another account's.
 */
const namesAccount = (subject: unknown, user: string): boolean => {
    if (typeof subject !== "string") return false;
    const number = accountNumber(user);
    return number !== 0n && accountNumberFromString(subject) === number;
};

/** The token in a `query_tokens` record's plaintext, if it is a token whose subject is `user`; or why not. */
export const tokenOf = (bytes: Uint8Array, user: string, utf8: Store["utf8"], now: number): { token: string } | { why: string } => {
    const token = utf8(bytes);
    if (token === undefined || !TOKEN_FORM.test(token)) return { why: "the record of the token is not a token" };
    let claims: { sub?: unknown; exp?: unknown } | undefined;
    try {
        const body = fromBase64Url(token.split(".")[1]);
        claims = JSON.parse((body && utf8(body)) ?? "");
    } catch {
        return { why: "the token cannot be read" };
    }
    if (!namesAccount(claims?.sub, user)) return { why: "the token is another account's" };
    const exp = expOf(claims?.exp);
    if (exp === undefined) return { why: "the token has no readable exp" };
    if (exp - EXPIRY_MARGIN_SECS <= now / 1000) return { why: "the token has expired" };
    return { token };
};

/**
 * Who `app` is entered as in the legacy key store and their query token for
 * it, if `expectedUser` is who that is. `chain` is the chain id as
 * `/common/chainid` gives it.
 *
 * `hostIdentity(origin)` and this, step by step:
 *   hostIdentity                                   here
 *   the app is the service of the page's origin    the caller passes that app (the frame reads it from the origin
 *     (`serviceFromOrigin`)                          of the window that posted)
 *   user = host:accounts get-current-user          the record `logged_in_user`[app], opened and read as UTF-8
 *     = `logged_in_user`[app]                        (malformed: no answer; legacy traps)
 *   nobody: { user: undefined, token: undefined }  no record: no answer (the caller asks hostIdentity)
 *   token = host:auth get-active-query-token       the record `query_tokens-<user>`[app], opened and read as
 *     (app, user) = `query_tokens-<user>`[app],      UTF-8 (malformed: no answer; legacy traps)
 *     from_pssz::<String>
 *   a user with no token: { user, undefined }      no answer
 *   check-caller: host or supervisor only          this file is the supervisor's and is given to no plugin
 *   host:db opens a record with the client key     the same keys, derived the same way, from the same item
 *     (AES-GCM, the record's name as AAD); a
 *     record that does not open traps              no answer
 *   (frame.ts then requires user === the user      required here too (`expectedUser`), and the token must have
 *     the host was started for)                      a token's form and name that user as its subject
 *   returns { user, token }                        returns { user, token }
 */
export const readIdentity = async (app: string, expectedUser: string, chain: string, env: ReaderEnv): Promise<Read> => {
    try {
        // (The chain id is part of a name only in this browser's storage.)
        if (!app || !expectedUser || (!chain && sourceOf(env).kind === "local")) return no("nothing to read for");
        // The two names first, then BOTH records in one read: in localStorage
        // one synchronous step (the legacy writer changes them in one turn of
        // its own, so what is read is one state of the store, not half of
        // two); on the node one request.
        const read = await readRows(env, (source) => [
            plainName(source, chain, LOGGED_IN_USER_BUCKET, app),
            plainName(source, chain, queryTokensBucket(expectedUser), app),
        ]);
        if (!read.ok) return no(read.why);
        const { open, utf8 } = read.store;
        const [userName, tokenName] = read.names;
        const [userRow, tokenRow] = read.rows;
        // A token is wanted, not "is there one": a record not found and a record the source did not
        // answer for are both no answer here, whatever the source.
        if (userRow.state !== "held") return no(userRow.state === "absent" ? "no record of who the app is entered as" : `who the app is entered as was not answered: ${userRow.why}`);
        if (tokenRow.state !== "held") return no(tokenRow.state === "absent" ? "no record of a token" : `the token was not answered: ${tokenRow.why}`);

        const userBytes = await open(userName, userRow.sealed);
        if (!userBytes) return no("the record of who the app is entered as does not open");
        const user = utf8(userBytes);
        if (user === undefined || !ACCOUNT_FORM.test(user)) return no("the record of who the app is entered as is not an account's name");
        if (user !== expectedUser) return no("the app is entered as another account");

        const tokenBytes = await open(tokenName, tokenRow.sealed);
        if (!tokenBytes) return no("the record of the token does not open");
        const token = tokenOf(tokenBytes, user, utf8, (env.now ?? Date.now)());
        if ("why" in token) return no(token.why);

        return { ok: true, identity: { user, token: token.token } };
    } catch (e) {
        return no(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};

/** This document's storage, as the reader's environment. */
export const browserEnv = (): ReaderEnv => ({
    local: { getItem: (name) => window.localStorage.getItem(name) },
    idb: window.indexedDB,
    locks: navigator.locks as ReaderEnv["locks"],
    subtle: crypto.subtle,
    userAgent: navigator.userAgent,
    cookie: () => document.cookie,
});
