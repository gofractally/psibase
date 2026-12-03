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
//      the open is aborted), no request to the node. THE COOKIE the client
//      key is in on WebKit is READ and nothing else: `ReaderEnv.cookie` is
//      a getter of `document.cookie`'s text, the type has no way to assign
//      it, and nothing under src/host asks the node's
//      `/common/set-host-cookie` (the only way that cookie is set, renewed
//      or deleted: `HostCookieStorage`, ../device-storage.ts, the legacy
//      path's). It is never written and never renewed here. Outside WebKit
//      the client key is read under the legacy writer's Web Lock
//      (`CLIENT_KEY_LOCK`) in SHARED mode: `loadClientKey` takes it
//      exclusively while it may be generating and storing the key, and a
//      reader must not see the store between "no key" and "key stored".
//      (On WebKit no lock is taken: see THE LOCK under WEBKIT.)
//   2. FAILS CLOSED. Anything unexpected is "no answer": outside WebKit no
//      lock manager, no database or store or another version of it; on
//      WebKit no document to read a cookie from, no cookie of the client
//      key's exact name, or MORE THAN ONE of that name (never "the first");
//      a key that is not base64url of exactly 32 bytes, a record that is
//      missing, is not base64, is too short or does not open (AES-GCM
//      refuses a wrong key, a changed byte and a record moved to another
//      name), a user that is not the one the caller expects, a token that
//      is not text of a token's form or names another account. Never a
//      partial answer (a user without a token) and never a remembered one:
//      every call reads everything again.
//   3. ONE STATEMENT OF THE FORMAT: the constants below, each naming the
//      file and the item it mirrors (by name: line numbers rot). Each of
//      those has a comment that points back here.
//   4. NOTHING OUTLIVES THE CALL. The derived keys are NON-EXTRACTABLE
//      `CryptoKey`s held in locals; the client key's bytes are zeroed when
//      the keys are derived (the TEXT they were decoded from, IndexedDB's
//      value or the cookie's, is a string: it cannot be zeroed, only let
//      go, and it is, before the first await after it is decoded); the
//      token is returned to the caller and is not kept, logged or put on
//      any object here. This module has no state.
//
//   5. THE SAME ANSWER AND THE SAME CHECKS as `hostIdentity`; see
//      `readIdentity` below, where they are set side by side.

//
// WEBKIT (Safari, every browser on iOS). There the legacy path keeps the
// client key in a COOKIE of the supervisor's origin (`HostCookieStorage`,
// ../device-storage.ts: `__Host-HOSTDB-KEY`, set by the node at
// `/common/set-host-cookie`, readable by script), because IndexedDB is
// kept per TOP-LEVEL page there.
//
// WHAT THIS REACHES ON SAFARI, AND WHAT IT DOES NOT. Checked on Safari
// itself (26.3.1; gofractally/psibase#2376): cookies are the ONLY thing at
// the supervisor's origin that is one for every app's page. localStorage,
// where the sealed records are, is per top-level ORIGIN there, exactly as
// IndexedDB is, and a frame's is not even the one the supervisor's own
// top-level pages (sign-in) have. So on Safari this reader gets the KEY
// under any app's page, and with it opens only the records that a
// supervisor frame under THIS SAME app's page wrote: never another app's,
// and not what a top-level sign-in page wrote. Where the records are not
// in this document's localStorage the reader finds none (for the session
// that reads as "nobody", which is also all the legacy path can say in
// that partition). (Playwright's WebKit build, which this was first run
// on, shares localStorage across top-level pages: there every step
// passes. That build is NOT Safari's behaviour and its runs are no
// evidence for Safari.) The records become reachable from every app's
// page only when they are where the cookie can lead to them: on the node
// (#2134, #2376). What stays true and is needed then too is how the key
// is read: the rules below.
// A cookie that is NOT SEEN is no answer, never "this device has no key":
// it may be absent, lapsed, or kept from a framed document (so it is under
// `*.localhost` names, where each host is a site of its own to WebKit:
// there the legacy path cannot read it either).
//
// THE NAME AND THE FORM. A part of `document.cookie` is the key's cookie
// exactly as `HostCookieStorage.get` finds it: trimmed, it starts with
// `__Host-HOSTDB-KEY=`. Its value must be base64url, without padding, of
// exactly 32 bytes. Two parts of that name are no answer (the legacy `get`
// would take the first; a reader does not choose).
//
// THE LOCK. The cookie read takes NO lock and needs none: the cookie is one
// value that the browser sets at once, so a reader sees a whole key or no
// cookie, never half of one. (The legacy writer's lock would not help here
// in any case: on WebKit a Web Lock holds only among documents under the
// same top-level page.)
//
// WHO READS. Only a DOCUMENT of the supervisor's origin can (a worker has
// no `document.cookie`: `env.cookie` is absent there and that is no
// answer). Where the host is in a SharedWorker the FRAME reads, as on every
// engine, and what crosses to the worker is the answer as before: the
// user's name in `hello`, the token in `token` (./remote.ts `ToHost`).
// Neither the cookie's text, nor the 32 bytes, nor a derived key is ever
// posted anywhere; the derived keys are locals of one call (rule 4).
//
// WHEN THE COOKIE IS GONE. It lives 400 days from the legacy path's last
// start (`loadClientKey` sets it again each time); this file never renews
// it, so somebody who for 400 days opens only pages that never start the
// legacy supervisor loses it, as does anybody whose browser clears the
// site's data. From then on, on that device:
//   - this reader has no answer: `session()` is told `unavailable` (never
//     nobody, never an account) and the frame enters the page as whoever
//     the sign-in pages' public record names (./entered-as.ts), as it did
//     on WebKit before this reader could read there;
//   - if that record names an account, the host asks for its token, this
//     reader has none, and the LEGACY supervisor is loaded for it
//     (../host-entry.ts). It finds no key, MAKES A NEW ONE and sets the
//     cookie. Every record sealed under the lost key is unreadable from
//     then on: the legacy path answers nobody, the page is told
//     `signed-out: ... sign in again`, `session()` answers nobody (true
//     now), and the user signs in again;
//   - if that record names nobody, NOTHING on a host-only page loads the
//     legacy path: the page is live as nobody and `session()` stays
//     `unavailable` until some page of this browser starts the legacy
//     supervisor (a page that uses `getSupervisor()`, as shared-ui's hooks
//     do when told `unavailable`; a transaction). A page that uses
//     `clientPlugin()` alone stays there. That is a hole, and what closes
//     it is not in this directory: a fallback for `session()` in
//     ../supervisor.ts (gofractally/psibase#2377).

// ---------------------------------------------------------------------
// THE FORMAT (mirrors of the legacy writer; change both or neither)

/** HKDF-SHA256 info of the HMAC key. Mirrors `HMAC_INFO`, packages/user/Host/plugin/db/src/crypto.rs. */
const HMAC_INFO = "host:db hmac-sha256";
/** HKDF-SHA256 info of the AES-256-GCM key. Mirrors `AES_INFO`, packages/user/Host/plugin/db/src/crypto.rs. */
const AES_INFO = "host:db aes-256-gcm";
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
/** Where the client key is on WebKit: this cookie's value. Mirrors `HostCookieStorage.get`, ../device-storage.ts. */
const KEY_COOKIE = `__Host-${CLIENT_KEY_NAME}=`;

/**
 * A record's plaintext name. Mirrors packages/user/Host/plugin/db/src/bucket.rs:
 * `Bucket::new` builds "{chain_id}:{mode}:{service_account}:{identifier}"
 * and `get_key` appends ":{key}". The chain id is the text
 * `/common/chainid` answers (UPPERCASE hex); the mode of a non-transactional
 * database is "non-trx"; the service account is the plugin's service,
 * `host` for both plugins read here.
 */
export const recordName = (chain: string, bucket: string, key: string) => `${chain}:${MODE_NON_TRANSACTIONAL}:${PLUGIN_SERVICE}:${bucket}:${key}`;
const MODE_NON_TRANSACTIONAL = "non-trx";
const PLUGIN_SERVICE = "host";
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
const queryTokensBucket = (user: string) => `query_tokens-${user}`;
// Both are `StorageDuration::Persistent`: the supervisor origin's
// localStorage (`getStorage`, ../plugin/plugin-host.ts). There, an item's
// NAME is the lowercase hex of HMAC-SHA256(hmac key, plaintext name)
// (`hmac_storage_key`, crypto.rs) and its VALUE is standard base64
// (`dbSet`, plugin-host.ts) of nonce || ciphertext || tag (`encrypt`,
// packages/user/Aes/plugin/src/aead.rs), AES-256-GCM with the item's
// name (the hex text) as the associated data (`EncryptedStore::get`,
// packages/user/Host/plugin/db/src/encrypted.rs).
const NONCE_BYTES = 12;
const TAG_BYTES = 16;

/** A token's form: three base64url parts. Its middle part is JSON whose `sub` is the account (RTransact's login token). */
const TOKEN_FORM = /^[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/;
/** An account's name as the chain writes one (`account_number_from_str`, rust/psibase_names/src/account_number.rs: 1 to 10 of a-z, 0-9 and single hyphens inside). */
export const ACCOUNT_FORM = /^(?=.{1,10}$)[a-z0-9]+(?:-[a-z0-9]+)*$/;

// ---------------------------------------------------------------------

/** What the reader touches. Only what is read is in the types: there is no way to write through them. */
export type ReaderEnv = {
    /** The supervisor origin's persistent storage: read by name, nothing else. */
    local: { getItem(name: string): string | null };
    idb: Pick<IDBFactory, "open">;
    /**
     * `document.cookie`'s text, READ (WebKit only: the client key is there). A getter and nothing else: no cookie
     * can be set, renewed or deleted through this type. Absent: there is no document (a worker).
     */
    cookie?: () => string;
    locks: { request(name: string, options: { mode: "shared" }, run: () => Promise<unknown>): Promise<unknown> } | undefined;
    subtle: SubtleCrypto;
    userAgent: string;
};

export type Identity = { user: string; token: string };
/** An answer, or why there is none (for the caller's fallback and for tests; a reason never holds a secret). */
export type Read = { ok: true; identity: Identity } | { ok: false; why: string };

const no = (why: string): { ok: false; why: string } => ({ ok: false, why });

// As device-storage.ts's `isWebKit`: there the client key is in a cookie.
// Telling a browser by its user agent is acceptable HERE only because every
// miss fails closed or reads what the legacy path itself wrote, and each
// has a test: a WebKit browser NOT RECOGNIZED is read as the others are
// and finds in IndexedDB only what the legacy path, using the SAME test,
// put there under this top-level page (no database where it never ran: no
// token, and for the session "nobody", which is what the legacy path would
// answer there too; a key in a cookie is not looked at); another browser
// TAKEN FOR WebKit finds no such cookie and gets no answer (a key in
// IndexedDB is not looked at). Where there is no answer the caller asks
// `Supervisor.hostIdentity`. Nothing may come to rest on this test that
// would answer wrongly when it misses.
const isWebKit = (userAgent: string) =>
    userAgent.includes("AppleWebKit") && !["Chrome/", "Chromium/", "Edg/"].some((token) => userAgent.includes(token));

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
/** Standard base64, or undefined. */
const fromBase64 = (text: string): Uint8Array | undefined => {
    if (!/^[A-Za-z0-9+/]*={0,2}$/.test(text) || text.length % 4 !== 0) return undefined;
    try {
        return bytesOf(atob(text));
    } catch {
        return undefined;
    }
};
const hex = (bytes: ArrayBuffer) => Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, "0")).join("");

/** More than one part of `document.cookie` has the client key's name. */
const MANY_COOKIES = Symbol("more than one cookie of the client key's name");
/**
 * The client key's text in the cookie. A part is the key's as `HostCookieStorage.get` tells it (trimmed, it starts
 * with the name and `=`); undefined: this document sees no such cookie; `MANY_COOKIES`: it sees two or more.
 */
const cookieClientKey = (cookies: string): string | undefined | typeof MANY_COOKIES => {
    const found = cookies
        .split(";")
        .map((part) => part.trim())
        .filter((part) => part.startsWith(KEY_COOKIE));
    return found.length > 1 ? MANY_COOKIES : found[0]?.slice(KEY_COOKIE.length);
};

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
    /** A record's plaintext, from its stored text; undefined if it is not a record that opens under `name`. */
    open(name: string, value: string): Promise<Uint8Array | undefined>;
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
    let stored: unknown;
    if (isWebKit(env.userAgent)) {
        // The cookie, with no lock (see THE LOCK above). Not seen is NOT "never written": see WEBKIT above.
        if (!env.cookie) return no("the client key is in a cookie on this browser, and there is no document to read it from");
        stored = cookieClientKey(env.cookie());
        if (stored === undefined) return no("this document sees no cookie with the client key");
        if (stored === MANY_COOKIES) return no("this document sees more than one cookie of the client key's name");
    } else {
        if (!env.locks?.request) return no("no lock manager");
        // The client key, under the writer's lock, shared.
        const locks = env.locks;
        await locks.request(CLIENT_KEY_LOCK, { mode: "shared" }, async () => {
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
    /** A record's plaintext, from its stored text; undefined if it is not a record that opens under `name`. */
    const open = async (name: string, value: string): Promise<Uint8Array | undefined> => {
        const sealed = fromBase64(value);
        if (!sealed || sealed.length < NONCE_BYTES + TAG_BYTES) return undefined;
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

/**
 * Who `app` is entered as in the legacy key store and their query token for
 * it, if `expectedUser` is who that is. `chain` is the chain id as
 * `/common/chainid` gives it.
 *
 * `hostIdentity(origin)` and this, step by step:
 *   hostIdentity                                   here
 *   the app is the service of the page's origin    the caller passes that app (the frame reads it from the origin
 *     (`serviceFromOrigin`); the network's own       of the window that posted). The alias is not applied: no
 *     name stands for "homepage"                     record is ever written under the network's name, so such a
 *                                                    page finds none and gets no answer here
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
        if (!app || !expectedUser || !chain) return no("nothing to read for");
        const opened = await openStore(env);
        if (!opened.ok) return no(opened.why);
        const { nameOf, open, utf8 } = opened.store;

        // The two names first, then BOTH items in one synchronous step: the
        // legacy writer changes them in one turn of its own, so what is read
        // is one state of the store, not half of two.
        const userName = await nameOf(recordName(chain, LOGGED_IN_USER_BUCKET, app));
        const tokenName = await nameOf(recordName(chain, queryTokensBucket(expectedUser), app));
        const userValue = env.local.getItem(userName);
        const tokenValue = env.local.getItem(tokenName);
        if (userValue === null) return no("no record of who the app is entered as");
        if (tokenValue === null) return no("no record of a token");

        const userBytes = await open(userName, userValue);
        if (!userBytes) return no("the record of who the app is entered as does not open");
        const user = utf8(userBytes);
        if (user === undefined || !ACCOUNT_FORM.test(user)) return no("the record of who the app is entered as is not an account's name");
        if (user !== expectedUser) return no("the app is entered as another account");

        const tokenBytes = await open(tokenName, tokenValue);
        if (!tokenBytes) return no("the record of the token does not open");
        const token = utf8(tokenBytes);
        if (token === undefined || !TOKEN_FORM.test(token)) return no("the record of the token is not a token");
        let subject: unknown;
        try {
            const body = fromBase64Url(token.split(".")[1]);
            subject = JSON.parse((body && utf8(body)) ?? "")?.sub;
        } catch {
            return no("the token cannot be read");
        }
        if (subject !== user) return no("the token is another account's");

        return { ok: true, identity: { user, token } };
    } catch (e) {
        return no(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};

/** This document's storage, as the reader's environment. */
export const browserEnv = (): ReaderEnv => ({
    local: { getItem: (name) => window.localStorage.getItem(name) },
    idb: window.indexedDB,
    cookie: () => document.cookie,
    locks: navigator.locks as ReaderEnv["locks"],
    subtle: crypto.subtle,
    userAgent: navigator.userAgent,
});
