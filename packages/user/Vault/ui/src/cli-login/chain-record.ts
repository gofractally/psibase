// What the chain says of an account, for the vault's pages (the page that
// signs a terminal in, page.ts; the way into an app, ../enter/page.ts; the
// vault's own unlock, ../passkey/page.ts; the dock's grant, ../keystore.ts):
// its state and its two keys with their sequence numbers. The same record
// Supervisor's sign-in page reads before it tests a passkey against an
// account (sign-in/device.ts `fetchRecord`), asked with the same prepared
// query and read by the same reader (../auth-record.ts). Nothing here makes
// a request's bytes or reads an answer's: both are that file's.
//
// It is read through the vault's OWN host: `/proxy/auth-sig/pql`, the
// address the auth service takes a prepared query at. The vault's pages
// reach no other host, and this one is no exception. The node hands a
// proxied request to the other service as from nobody, so what comes back
// is what auth-sig answers anyone; and it takes a proxied request only from
// a browser it knows (the network-wide cookie a browser has once it is
// signed in to anything here), which is the browser this page is for. A
// browser the node does not know is answered 401.
import { AUTH_SERVICE, type AuthRecord, RECORD_PATH, RECORD_TYPE, type RecordKey, recordOf, recordRequest } from "../auth-record";
import { idOfPublic } from "../keystore-codec";
import { bytesToHex, hexToBytes } from "../passkey/account-keys";

export interface ChainKey {
    /** The key: the hex of its DER bytes. */
    key: string;
    seq: bigint;
}

export interface ChainRecord {
    /** "normal", or what stops the account being used ("paused", "frozen"). */
    state: string;
    owner: ChainKey;
    active: ChainKey;
}

/** The node does not know this browser: it is not signed in to anything here. */
export class NotSignedIn extends Error {}

/** Where this host hands a prepared query on to the auth service: the one address under `/proxy/` it answers at. */
const PROXIED = `/proxy/${AUTH_SERVICE}${RECORD_PATH}`;

const chainKey = (raw: RecordKey): ChainKey => ({ key: bytesToHex(raw.key), seq: raw.seq });
/** The record as these pages use it, from the service's packed answer (../auth-record.ts `recordOf`). */
const toRecord = (raw: AuthRecord): ChainRecord => ({ state: String(raw.state), owner: chainKey(raw.owner), active: chainKey(raw.active) });

/**
 * Reads the account's record, through this host. It gives a record, or
 * nothing for a name the service holds no record of, ONLY from an answer
 * that says so; whatever else happens (the node refuses, fails or cannot be
 * reached; the service refuses the question, or its record has another form
 * than this page was built for; the bytes are no answer) it throws, and the
 * page that asked hands nothing over (page.ts `sealFor`;
 * ./chain-record.test.ts holds each way on the service's own bytes).
 * There is no other way to a key from here: nothing falls back to the key
 * the vault keeps.
 */
export const readRecord = async (name: string): Promise<ChainRecord | undefined> => {
    const res = await fetch(PROXIED, { method: "POST", headers: { "Content-Type": RECORD_TYPE }, body: recordRequest(name) as BodyInit });
    if (res.status === 401) throw new NotSignedIn();
    if (!res.ok) throw new Error("the account could not be read");
    const record = recordOf(new Uint8Array(await res.arrayBuffer()));
    return record === null ? undefined : toRecord(record);
};

/**
 * WHICH WAY A READ FAILED, for a page that says what became of it. The node REFUSED it, not knowing this browser
 * (`NotSignedIn`): asking again asks the same and is refused the same, and signing in is what mends it. Or it COULD
 * NOT BE ASKED (the node failed or was not reached, or what came back is no answer about an account): asking again may
 * do.
 */
export type Failed = "refused" | "unread";

/**
 * HOW A READ OF AN ACCOUNT'S RECORD ENDED (`read`: `readRecord`'s answer, or a caller's own reader's). `chain`: the
 * record; nothing where the chain has no key record for the name, and nothing where the read failed. `failed`: there
 * only where it failed, and which way. It never throws.
 */
export const readEnded = <R>(read: Promise<R | undefined>): Promise<{ chain: R | undefined; failed?: Failed }> =>
    read.then(
        (chain) => ({ chain }),
        (e: unknown): { chain: undefined; failed: Failed } => ({ chain: undefined, failed: e instanceof NotSignedIn ? "refused" : "unread" }),
    );

/** A public key (the hex of its DER bytes, its point compressed or not), as its curve and point. */
export const keyId = (key: string): string => idOfPublic(hexToBytes(key));

/** Whether two public keys, each written its own way, are the same key. */
export const sameKey = (a: string, b: string): boolean => {
    try {
        return keyId(a) === keyId(b);
    } catch {
        return false;
    }
};
