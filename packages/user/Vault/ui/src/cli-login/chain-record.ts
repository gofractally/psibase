// What the chain says of an account, for the vault's page that signs a
// terminal in (page.ts): its state and its two keys with their sequence
// numbers. The same record Supervisor's sign-in page reads before it tests a
// passkey against an account (sign-in/device.ts `fetchRecord`), and the key
// auth-sig's plugin names for a claim.
//
// It is read through the vault's OWN host: `/proxy/auth-sig/graphql`. The
// vault's pages reach no other host, and this one is no exception. The node
// hands a proxied request to the other service as from nobody, so what
// comes back is what auth-sig answers anyone; and it takes a proxied
// request only from a browser it knows (the network-wide cookie a browser
// has once it is signed in to anything here), which is the browser this
// page is for. A browser the node does not know is answered 401.
import { idOfPublic, pemBody } from "../keystore-codec";
import { hexToBytes } from "../passkey/account-keys";

export interface ChainKey {
    /** The key as the node writes it: PEM, or the hex of its DER. */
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

const key = (raw: unknown): ChainKey => {
    const k = raw as { key?: unknown; seq?: unknown } | null;
    if (!k || typeof k.key !== "string" || !/^\d{1,20}$/.test(String(k.seq))) throw new Error("not an account's key");
    return { key: k.key, seq: BigInt(String(k.seq)) };
};

/** The record in the node's answer; nothing if there is no such account. Throws on anything else. */
export const recordOf = (answer: unknown): ChainRecord | undefined => {
    const reply = answer as { data?: { account?: unknown }; errors?: { message?: string }[] } | null;
    if (!reply || typeof reply !== "object") throw new Error("not an answer");
    if (reply.errors?.length) throw new Error(String(reply.errors[0].message ?? "the query failed"));
    // "No such account" is said in one way only: `account` is there and is
    // null. An answer with no `data`, or with no `account` in it (the query
    // answering nothing, as it would if it were ever closed to a reader
    // with no session), is not that: it is refused, as any other answer
    // that is not a record.
    const data = reply.data as { account?: unknown } | null | undefined;
    if (!data || typeof data !== "object" || !("account" in data)) throw new Error("not an answer about an account");
    const account = data.account as { state?: unknown; owner?: unknown; active?: unknown } | null | undefined;
    if (account === null) return undefined;
    if (typeof account !== "object") throw new Error("not an account's record");
    if (typeof account.state !== "string") throw new Error("not an account's record");
    return { state: account.state.toLowerCase(), owner: key(account.owner), active: key(account.active) };
};

/**
 * Reads the account's record, through this host. It gives a record, or
 * nothing for a name that is no account, ONLY from an answer that says so;
 * whatever else happens (the node refuses, fails or cannot be reached, the
 * answer is an error or is not a record) it throws, and the page that asked
 * hands nothing over (page.ts `sealFor`; e2e/cli-login.mjs holds each case).
 * There is no other way to a key from here: nothing falls back to the key
 * the vault keeps.
 */
export const readRecord = async (name: string): Promise<ChainRecord | undefined> => {
    const res = await fetch("/proxy/auth-sig/graphql", {
        method: "POST",
        headers: { "Content-Type": "application/graphql" },
        body: `{ account(name: ${JSON.stringify(name)}) { state owner { key seq } active { key seq } } }`,
    });
    if (res.status === 401) throw new NotSignedIn();
    if (!res.ok) throw new Error("the account could not be read");
    return recordOf(await res.json());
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

/** A public key however it is written (PEM, or the hex of its DER), as its curve and point. */
export const keyId = (key: string): string => idOfPublic(key.includes("BEGIN") ? pemBody(key) : hexToBytes(key));

/** Whether two public keys, each written its own way, are the same key. */
export const sameKey = (a: string, b: string): boolean => {
    try {
        return keyId(a) === keyId(b);
    } catch {
        return false;
    }
};
