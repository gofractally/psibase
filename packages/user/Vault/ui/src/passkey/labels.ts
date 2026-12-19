// What is said about a passkey that is not secret: how it is written in
// messages, the notes it carries, the label a password manager shows, and
// the account its user id names. Shared with Supervisor's sign-in page,
// which is told these things about a passkey and never its secret
// (gofractally/psibase#2334). Nothing here touches a key.

const randomBytes = (n: number) => crypto.getRandomValues(new Uint8Array(n));

export const toB64Url = (bytes: Uint8Array): string =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

export const fromB64Url = (text: string): Uint8Array => {
    const b64 = text.replace(/-/g, "+").replace(/_/g, "/");
    return Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
};

// ------------------------------------------------ what the passkey carries
//
// Besides the secret, a passkey can carry a small blob that travels with it
// to every device it syncs to (the largeBlob extension). The names of the
// accounts this passkey has been used with are kept there, so a new device
// needs nothing from any node to find them. Where the passkey's provider has
// no such blob, this browser's storage and then the node's encrypted list
// (account-list.ts) are used instead.
//
// The blob is only readable by this site after the passkey is confirmed. It
// can be written only while the passkey is being used, so it is written in
// the same prompt as the action that changes the list.

export interface PasskeyNotes {
    /** A name the holder chose to be shown by; optional. */
    displayName?: string;
    /**
     * The accounts this passkey has been used with, each written as
     * `name@chain`, where `chain` is the chain's id in hex. A name means
     * nothing without its chain: the same passkey is used on every chain
     * served under this site's name, a chain that is started again is
     * another chain, and one account may come to span several.
     */
    accounts: string[];
}

const hex = (bytes: Uint8Array) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** How an account on a chain is written in a passkey's notes. */
export const noteFor = (name: string, chainId: Uint8Array | string) =>
    `${name}@${typeof chainId === "string" ? chainId : hex(chainId)}`;

/**
 * Splits what a passkey carries into the account names noted for this
 * chain and the notes for other chains, which are kept as they are. An
 * entry that names no chain says nothing about this one and is not used.
 */
export const notesOnChain = (
    notes: PasskeyNotes | undefined,
    chainId: Uint8Array | string,
): { names: string[]; elsewhere: string[] } => {
    const suffix = noteFor("", chainId);
    const names: string[] = [];
    const elsewhere: string[] = [];
    for (const entry of notes?.accounts ?? []) {
        if (entry.endsWith(suffix)) names.push(entry.slice(0, -suffix.length));
        else if (/^[^@]+@[0-9a-f]+$/.test(entry)) elsewhere.push(entry);
    }
    return { names: names.filter((n) => n.length > 0), elsewhere };
};

/** How a passkey is shown in the password manager. */
export interface PasskeyLabel {
    name: string;
    displayName: string;
}

// A passkey is for one account, and says which: its user id, which comes
// back whenever the passkey is used, is the account's name and the chain it
// is on ("alice@<first 16 bytes of the chain id, hex>"). So a passkey chosen
// for the wrong name can be named, and one left over from a chain that was
// started again is recognisable as such.
//
// A provider keeps one passkey per user id, so making a passkey for a name
// that already has one REPLACES it. That is wanted when signing up (a name
// that is free has at most an abandoned passkey) and never when taking an
// account over: `fresh` gives that passkey a user id of its own, so the one
// that may still open the account is left alone.
// A WebAuthn user ID can hold 64 bytes: 24 + "@" + 32 + "/" + 6.
const CHAIN_PART = 32;
const USER_ID = new RegExp(`^((?=.{1,24}@)[a-z0-9]+(?:-[a-z0-9]+)*)@([0-9a-f]{${CHAIN_PART}})(/[A-Za-z0-9_-]{6})?$`);

export const userIdFor = (account: string, chainIdHex: string, fresh = false): Uint8Array =>
    new TextEncoder().encode(
        `${account}@${chainIdHex.slice(0, CHAIN_PART)}` +
            (fresh ? "/" + toB64Url(randomBytes(4)) : ""),
    );

/**
 * The account a passkey says it is for; whether that is on this chain
 * (`here`); and whether it is the passkey that was made for the name at
 * sign-up (`own`) rather than one made later to take the account over,
 * which has a user id of its own and may still be waiting for the
 * account's owner or recovery partner to give it the keys.
 *
 * What a passkey says is a label, never the test of whose it is: that is
 * whether it derives the account's key on the chain. In particular a
 * passkey carried over from before a chain was started again keeps its old
 * user id, so afterwards it says `name@<old chain>` while it opens `name`
 * on the new chain, and `here` is false for the account's real passkey.
 * Use this only to describe a passkey that failed that test.
 */
export const accountOfUserId = (
    userId: Uint8Array | string | undefined,
    chainIdHex: string,
): { account: string; here: boolean; own: boolean } | undefined => {
    if (!userId) return undefined;
    let text: string;
    try {
        text =
            typeof userId === "string"
                ? new TextDecoder().decode(fromB64Url(userId))
                : new TextDecoder().decode(userId);
    } catch {
        return undefined;
    }
    const found = USER_ID.exec(text);
    return found
        ? {
              account: found[1],
              here: found[2] === chainIdHex.slice(0, CHAIN_PART),
              own: found[3] === undefined,
          }
        : undefined;
};

