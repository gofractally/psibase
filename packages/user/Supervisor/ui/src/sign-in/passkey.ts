// The passkey, and what is derived from it for the length of one action.
//
// Only this page, on the supervisor origin, may use the passkey. Its secret,
// the root derived from it and every owner key exist in memory while one
// action is carried out and are wiped afterwards; none of them is stored.
import {
    guestSecret,
    hexToBytes,
    prfInput,
    publicKeyHex,
    rootFrom,
} from "./account-keys";

import type { Assertion, NoPrfEvidence } from "./fallback";

export class Unsupported extends Error {}

// What to do with a passkey that signs but gives no secret (no PRF). The
// page installs this; without it such a passkey is refused.
let noPrf: ((evidence: NoPrfEvidence) => Promise<Uint8Array>) | undefined;
export const onPasskeyWithoutSecret = (handler: typeof noPrf) => {
    noPrf = handler;
};
export class Cancelled extends Error {}

type ExtensionResults = {
    prf?: { enabled?: boolean; results?: { first?: ArrayBuffer } };
    largeBlob?: { supported?: boolean; blob?: ArrayBuffer; written?: boolean };
};

const randomBytes = (n: number) => crypto.getRandomValues(new Uint8Array(n));

// The browser allows one credential request at a time, and refuses a new one
// ("A request is already pending") while the dialog of the last is still
// closing or a password chooser is open. A real passkey provider is slower
// to let go than a test authenticator, so every request on this page goes
// through here: one after another, and tried again for a few seconds if the
// browser says it is still busy.
const isStillBusy = (e: unknown) =>
    e instanceof DOMException && /already pending/i.test(e.message);

export class Busy extends Error {
    constructor() {
        super("The browser is still finishing an earlier passkey request. Wait a moment and try again.");
    }
}

let lastRequest: Promise<unknown> = Promise.resolve();

export const credentialRequest = <T>(request: () => Promise<T>): Promise<T> => {
    const run = async (): Promise<T> => {
        for (let attempt = 0; ; attempt++) {
            try {
                return await request();
            } catch (e) {
                if (!isStillBusy(e)) throw e;
                if (attempt >= 6) throw new Busy();
                await new Promise((r) => setTimeout(r, 500));
            }
        }
    };
    const next = lastRequest.then(run, run);
    lastRequest = next.catch(() => undefined);
    return next;
};

const asCancelled = (e: unknown): never => {
    if (e instanceof DOMException && e.name === "NotAllowedError" && !isStillBusy(e)) {
        throw new Cancelled();
    }
    throw e;
};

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

export const encodeNotes = (notes: PasskeyNotes): Uint8Array =>
    new TextEncoder().encode(
        JSON.stringify({
            v: 1,
            ...(notes.displayName ? { displayName: notes.displayName } : {}),
            accounts: [...new Set(notes.accounts)],
        }),
    );

const decodeNotes = (blob: ArrayBuffer | undefined): PasskeyNotes | undefined => {
    if (!blob || blob.byteLength === 0) return undefined;
    try {
        const parsed = JSON.parse(new TextDecoder().decode(blob)) as {
            displayName?: unknown;
            accounts?: unknown;
        };
        return {
            displayName:
                typeof parsed.displayName === "string" ? parsed.displayName : undefined,
            accounts: Array.isArray(parsed.accounts)
                ? parsed.accounts.filter((a): a is string => typeof a === "string")
                : [],
        };
    } catch {
        return undefined;
    }
};

export interface PrfResult {
    credentialId: Uint8Array;
    secret: Uint8Array;
    /** The passkey's fixed user id, which the password manager knows it by. */
    userId?: Uint8Array;
    /** What the passkey carries, if it carries anything. */
    notes?: PasskeyNotes;
    /** True when `write` was stored in the passkey by this use. */
    notesWritten?: boolean;
}

const prfExtension = () => ({ prf: { eval: { first: prfInput() } } });

/**
 * Uses a passkey this visitor already has. With `write` (and a known
 * passkey) the notes are replaced in the same prompt; otherwise they are read.
 */
export const readPasskey = async (
    credentialId?: Uint8Array,
    immediate = false,
    write?: PasskeyNotes,
): Promise<PrfResult> => {
    const writing = !!write && !!credentialId;
    const credential = (await credentialRequest(() =>
        navigator.credentials
        .get({
            // "immediate": show the chooser only if this device already has
            // a passkey for this site; otherwise fail at once, with no dialog.
            ...(immediate ? { uiMode: "immediate" } : {}),
            publicKey: {
                challenge: randomBytes(32),
                userVerification: "required",
                allowCredentials: credentialId
                    ? [{ type: "public-key", id: credentialId }]
                    : [],
                extensions: {
                    ...prfExtension(),
                    largeBlob: writing ? { write: encodeNotes(write!) } : { read: true },
                },
            } as PublicKeyCredentialRequestOptions,
        } as CredentialRequestOptions)
        ).catch(asCancelled)) as PublicKeyCredential | null;
    if (!credential) throw new Cancelled();
    const ext = credential.getClientExtensionResults() as ExtensionResults;
    const first = ext.prf?.results?.first;
    const response = credential.response as AuthenticatorAssertionResponse;
    let secret: Uint8Array;
    if (first) {
        secret = new Uint8Array(first);
    } else if (noPrf) {
        const id = new Uint8Array(credential.rawId);
        secret = await noPrf({
            credentialId: id,
            assertion: assertionOf(response),
            again: () => signOnce(id),
        });
    } else {
        throw new Unsupported(
            "That passkey can't produce the secret this network derives your keys from.",
        );
    }
    const handle = response.userHandle;
    return {
        credentialId: new Uint8Array(credential.rawId),
        secret,
        userId: handle && handle.byteLength ? new Uint8Array(handle) : undefined,
        notes: writing ? undefined : decodeNotes(ext.largeBlob?.blob),
        notesWritten: writing ? ext.largeBlob?.written === true : undefined,
    };
};

const assertionOf = (r: AuthenticatorAssertionResponse): Assertion => ({
    authenticatorData: new Uint8Array(r.authenticatorData),
    clientDataJSON: new Uint8Array(r.clientDataJSON),
    signature: new Uint8Array(r.signature),
});

/** One more signature from a known passkey, with nothing asked of it. */
const signOnce = async (credentialId: Uint8Array): Promise<Assertion> => {
    const credential = (await credentialRequest(() =>
        navigator.credentials
        .get({
            publicKey: {
                challenge: randomBytes(32),
                userVerification: "required",
                allowCredentials: [{ type: "public-key", id: credentialId }],
            } as PublicKeyCredentialRequestOptions,
        })
        ).catch(asCancelled)) as PublicKeyCredential | null;
    if (!credential) throw new Cancelled();
    return assertionOf(credential.response as AuthenticatorAssertionResponse);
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
const CHAIN_PART = 32;
const USER_ID = new RegExp(`^([a-z][a-z0-9-]{0,17})@([0-9a-f]{${CHAIN_PART}})(/[0-9a-f]{8})?$`);

export const userIdFor = (account: string, chainIdHex: string, fresh = false): Uint8Array =>
    new TextEncoder().encode(
        `${account}@${chainIdHex.slice(0, CHAIN_PART)}` +
            (fresh ? "/" + Array.from(randomBytes(4), (b) => b.toString(16).padStart(2, "0")).join("") : ""),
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

/** Creates a new passkey, then reads its secret. */
export const createPasskey = async (
    rootName: string,
    label: PasskeyLabel,
    onSecondTouch: () => void,
    /** `userIdFor` the account; random where the account is not known. */
    userId: Uint8Array = randomBytes(16),
): Promise<PrfResult> => {
    const credential = (await credentialRequest(() =>
        navigator.credentials
        .create({
            publicKey: {
                rp: { name: rootName },
                user: {
                    id: userId,
                    name: label.name,
                    displayName: label.displayName,
                },
                challenge: randomBytes(32),
                pubKeyCredParams: [
                    { type: "public-key", alg: -7 },
                    { type: "public-key", alg: -257 },
                ],
                authenticatorSelection: {
                    residentKey: "required",
                    userVerification: "required",
                },
                extensions: {
                    ...prfExtension(),
                    largeBlob: { support: "preferred" },
                },
            } as PublicKeyCredentialCreationOptions,
        })
        ).catch(asCancelled)) as PublicKeyCredential | null;
    if (!credential) throw new Cancelled();

    const ext = credential.getClientExtensionResults() as ExtensionResults;
    const credentialId = new Uint8Array(credential.rawId);
    const first = ext.prf?.results?.first;
    if (first) return { credentialId, secret: new Uint8Array(first), userId };
    if (ext.prf?.enabled === false || !ext.prf) {
        if (!noPrf) {
            throw new Unsupported(
                "This device made a passkey, but it can't produce the secret this network derives your keys from.",
            );
        }
        const made = credential.response as AuthenticatorAttestationResponse;
        const spki = made.getPublicKey?.();
        try {
            const secret = await noPrf({
                credentialId,
                registration: {
                    publicKey: spki ? new Uint8Array(spki) : undefined,
                    algorithm: made.getPublicKeyAlgorithm?.(),
                    label: label.name,
                },
                again: () => signOnce(credentialId),
            });
            return { credentialId, secret, userId };
        } catch (e) {
            // No recovery key was kept for this passkey, so nothing could
            // ever be opened with it. Leaving it in the password manager
            // would have the next sign-in ask for a key that was never made.
            await discardPasskey(toB64Url(credentialId));
            throw e;
        }
    }
    // Some devices only release the secret when the passkey is used, not when
    // it is created. That takes one more confirmation.
    onSecondTouch();
    return { ...(await readPasskey(credentialId)), userId };
};

// ------------------------------------------------- the password manager
//
// Where the browser offers it, the password manager is told when a passkey's
// label changes and when a passkey is no longer of use. Where it does not,
// nothing happens: these are courtesies, not requirements.

type Signals = {
    signalCurrentUserDetails?: (o: {
        rpId: string;
        userId: string;
        name: string;
        displayName: string;
    }) => Promise<void>;
    signalUnknownCredential?: (o: { rpId: string; credentialId: string }) => Promise<void>;
};

const signals = () => window.PublicKeyCredential as unknown as Signals;

/** Shows the passkey under `label` in the password manager. */
export const relabelPasskey = async (userId: string, label: PasskeyLabel) => {
    try {
        await signals().signalCurrentUserDetails?.({
            rpId: window.location.hostname,
            userId,
            ...label,
        });
    } catch (e) {
        console.warn("Could not rename the passkey", e);
    }
};

/** Whether the password manager can be told to drop a passkey. */
export const canDiscardPasskey = () => !!signals().signalUnknownCredential;

/** Tells the password manager this passkey is of no further use. */
export const discardPasskey = async (credentialId: string) => {
    try {
        await signals().signalUnknownCredential?.({
            rpId: window.location.hostname,
            credentialId,
        });
    } catch (e) {
        console.warn("Could not remove the passkey", e);
    }
};

/** Whether the browser can look for a passkey without showing a dialog. */
export const canLookUpSilently = async (): Promise<boolean> => {
    try {
        const caps = await (
            PublicKeyCredential as unknown as {
                getClientCapabilities?: () => Promise<Record<string, boolean>>;
            }
        ).getClientCapabilities?.();
        return caps?.immediateGet === true;
    } catch {
        return false;
    }
};

export const fetchChainId = async (): Promise<Uint8Array> => {
    const res = await fetch("/common/chainid");
    if (!res.ok) throw new Error("Could not reach the network.");
    const id = hexToBytes((await res.json()) as string);
    if (id.length !== 32) throw new Error("Unexpected network id.");
    return id;
};

/**
 * What a passkey prompt unlocks: the root every key of this passkey is
 * derived from, and the guest key. Call wipe() as soon as the action that
 * needed it is finished.
 */
export interface Unlocked {
    chainId: Uint8Array;
    root: Uint8Array;
    guest: { publicKey: string; secret: Uint8Array };
    /** Base64url id of the passkey that was used. */
    credentialId: string;
    /** Base64url user id of the passkey, when the browser reported it. */
    userId?: string;
    /** What the passkey carried when it was read. */
    notes?: PasskeyNotes;
    /** True when this use stored new notes in the passkey. */
    notesWritten?: boolean;
    wipe(): void;
}

export const unlockWith = async (prf: PrfResult): Promise<Unlocked> => {
    const chainId = await fetchChainId();
    const root = rootFrom(chainId, prf.secret);
    prf.secret.fill(0);
    const secret = guestSecret(chainId, root);
    return {
        chainId,
        root,
        guest: { publicKey: publicKeyHex(secret), secret },
        credentialId: toB64Url(prf.credentialId),
        userId: prf.userId ? toB64Url(prf.userId) : undefined,
        notes: prf.notes,
        notesWritten: prf.notesWritten,
        wipe: () => {
            root.fill(0);
            secret.fill(0);
        },
    };
};
