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
    const account = reply.data?.account as { state?: unknown; owner?: unknown; active?: unknown } | null | undefined;
    if (account === null || account === undefined) return undefined;
    if (typeof account.state !== "string") throw new Error("not an account's record");
    return { state: account.state.toLowerCase(), owner: key(account.owner), active: key(account.active) };
};

/** Reads the account's record, through this host. */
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
