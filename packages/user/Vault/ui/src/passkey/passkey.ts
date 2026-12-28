// The passkey, and what is derived from it for the length of one action.
//
// Only the vault's origin may use the passkey: it is made for this host
// (gofractally/psibase#2334, section 8). Its answer, the seed and the root
// derived from it and every owner key exist in memory while one action is
// carried out and are wiped afterwards. Between pages the root is kept only
// as held.ts says, under a key the browser will not export.
import {
    guestSecret,
    prfInput,
    publicKeyHex,
    rootOfSeed,
    seedOf,
} from "./account-keys";

import { chainId } from "../session";
import type { NoPrfEvidence } from "./fallback";
import {
    type PasskeyLabel,
    type PasskeyNotes,
    fromB64Url,
    noteFor,
    notesOnChain,
    toB64Url,
    userIdFor,
    accountOfUserId,
} from "./labels";
import { standInId } from "./secret-key";

export {
    type PasskeyLabel,
    type PasskeyNotes,
    fromB64Url,
    noteFor,
    notesOnChain,
    toB64Url,
    userIdFor,
    accountOfUserId,
};

export class Unsupported extends Error {}

// What to do with a passkey that signs but gives no secret (no PRF). The
// page installs this; without it such a passkey is refused. What it gives
// is the passkey's password: this network's seed itself (fallback.ts).
let noPrf: ((evidence: NoPrfEvidence) => Promise<Uint8Array>) | undefined;
export const onPasskeyWithoutSecret = (handler: typeof noPrf) => {
    noPrf = handler;
};
export class Cancelled extends Error {}

type ExtensionResults = {
    prf?: { enabled?: boolean; results?: PrfOutputs };
    largeBlob?: { supported?: boolean; blob?: ArrayBuffer; written?: boolean };
};

/** What a passkey answered to the input it was asked (`prfExtension`). */
type PrfOutputs = { first?: BufferSource; second?: BufferSource };

const bytesOf = (out: BufferSource): Uint8Array => (out instanceof ArrayBuffer ? new Uint8Array(out.slice(0)) : new Uint8Array(out.buffer.slice(out.byteOffset, out.byteOffset + out.byteLength)));

/**
 * THE PASSKEY'S ANSWER to the one input it is asked: 32 bytes, a copy of them. No network is in it: each network's
 * seed is made of it where the network is known (`unlockWith`; account-keys.ts `seedOf`). Nothing, where the passkey
 * gave no such answer (it gives no secret at all, or gives one only when it is used and not when it is made: the
 * callers' cases). Only `first` is read: whatever else a device reports is not looked at.
 */
export const passkeyAnswer = (results: PrfOutputs | undefined): Uint8Array | undefined => {
    if (!results?.first) return undefined;
    const first = bytesOf(results.first);
    if (first.length === 32) return first;
    first.fill(0);
    return undefined;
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
    /** 32 bytes: what `secretIs` says they are. Wiped when the root is made of them (`unlockWith`). */
    secret: Uint8Array;
    /**
     * WHAT `secret` IS. `"answer"`: a passkey's answer (`passkeyAnswer`), of which each network has a seed of its
     * own. `"seed"`: this network's seed itself, which is what a secret key typed in place of a passkey holds
     * (secret-key.ts) and what a passkey's password holds (fallback.ts).
     */
    secretIs: "answer" | "seed";
    /** The passkey's fixed user id, which the password manager knows it by. */
    userId?: Uint8Array;
    /** What the passkey carries, if it carries anything. */
    notes?: PasskeyNotes;
    /** True when `write` was stored in the passkey by this use. */
    notesWritten?: boolean;
}

/** The one input asked of the passkey. */
const prfExtension = () => ({ prf: { eval: { first: prfInput() } } });

/**
 * Uses a passkey this visitor already has. With `write` (and a known
 * passkey) the notes are replaced in the same prompt; otherwise they are read.
 */
export const readPasskey = async (
    credentialId?: Uint8Array,
    immediate = false,
    write?: PasskeyNotes,
    /** Ends the request where the page stops waiting for it (the visitor chose another way: page.ts `obtain`). */
    signal?: AbortSignal,
): Promise<PrfResult> => {
    const writing = !!write && !!credentialId;
    const credential = (await credentialRequest(() =>
        navigator.credentials
        .get({
            // "immediate": show the chooser only if this device already has
            // a passkey for this site; otherwise fail at once, with no dialog.
            ...(immediate ? { uiMode: "immediate" } : {}),
            ...(signal ? { signal } : {}),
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
    const own = passkeyAnswer(ext.prf?.results);
    const response = credential.response as AuthenticatorAssertionResponse;
    let secret: Uint8Array;
    let secretIs: PrfResult["secretIs"] = "answer";
    if (own) {
        secret = own;
    } else if (noPrf) {
        secret = await noPrf({ credentialId: new Uint8Array(credential.rawId) });
        secretIs = "seed";
    } else {
        throw new Unsupported(
            "That passkey can't produce the secret this network derives your keys from.",
        );
    }
    const handle = response.userHandle;
    return {
        credentialId: new Uint8Array(credential.rawId),
        secret,
        secretIs,
        userId: handle && handle.byteLength ? new Uint8Array(handle) : undefined,
        notes: writing ? undefined : decodeNotes(ext.largeBlob?.blob),
        notesWritten: writing ? ext.largeBlob?.written === true : undefined,
    };
};

/** Creates a new passkey, then reads its secret. */
export const createPasskey = async (
    rootName: string,
    label: PasskeyLabel,
    onSecondTouch: () => void,
    /** `userIdFor` the account; random where the account is not known. */
    userId: Uint8Array = randomBytes(16),
    /** As `readPasskey`'s. */
    signal?: AbortSignal,
): Promise<PrfResult> => {
    const credential = (await credentialRequest(() =>
        navigator.credentials
        .create({
            ...(signal ? { signal } : {}),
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
    const own = passkeyAnswer(ext.prf?.results);
    if (own) return { credentialId, secret: own, secretIs: "answer", userId };
    if (ext.prf?.enabled === false || !ext.prf) {
        if (!noPrf) {
            throw new Unsupported(
                "This device made a passkey, but it can't produce the secret this network derives your keys from.",
            );
        }
        try {
            const secret = await noPrf({ credentialId, made: { label: label.name } });
            return { credentialId, secret, secretIs: "seed", userId };
        } catch (e) {
            // No password was kept for this passkey, so nothing could
            // ever be opened with it. Leaving it in the password manager
            // would have the next sign-in ask for a key that was never made.
            await discardPasskey(toB64Url(credentialId));
            throw e;
        }
    }
    // Some devices only release the secret when the passkey is used, not when
    // it is created. That takes one more confirmation.
    onSecondTouch();
    return { ...(await readPasskey(credentialId, false, undefined, signal)), userId };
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

/** The chain's id: asked of this host once for the page (session.ts). */
export const fetchChainId = async (): Promise<Uint8Array> => {
    const id = await chainId().catch(() => {
        throw new Error("Could not reach the network.");
    });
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
    /**
     * WHAT WAS GIVEN WAS THE ACCOUNT'S SECRET KEY, TYPED IN A PASSKEY'S PLACE, and no passkey: `credentialId` is then
     * what stands in for a passkey's (secret-key.ts `standInId`). SAID WHERE THE SEED STILL IS (`unlockWith`), and
     * kept with the root from then on (held.ts): the root is one way from the seed, so nothing that holds the root
     * can work this out again. Absent: a passkey, also one that gives no secret and works with a password. One
     * writer (`unlockWith`), one reader (ops.ts `openedByKey`).
     */
    byKey?: true;
    /** Base64url user id of the passkey, when the browser reported it. */
    userId?: string;
    /** What the passkey carried when it was read. */
    notes?: PasskeyNotes;
    /** True when this use stored new notes in the passkey. */
    notesWritten?: boolean;
    wipe(): void;
}

/**
 * WHAT A USE OF A PASSKEY, OR A SECRET KEY TYPED IN ITS PLACE, UNLOCKS (secret-key.ts `inPlaceOfPasskey` makes `prf`
 * of a typed key). The seed is this network's seed of the passkey's answer, or what the typed key or the password
 * holds, which IS the seed; the root is the seed's root here, and everything after is one way. The 32 bytes given
 * and the seed are wiped here.
 *
 * WHICH OF THE TWO IT WAS is said here too (`byKey`), the one moment it can be: a typed key's id is the stand-in
 * made of that very seed (secret-key.ts `standInId`), and no passkey's id is that. A passkey's password holds a
 * seed too, under the passkey's own id: a passkey.
 */
export const unlockWith = async (prf: PrfResult): Promise<Unlocked> => {
    const chainId = await fetchChainId();
    const seed = prf.secretIs === "seed" ? prf.secret.slice() : seedOf(chainId, prf.secret);
    prf.secret.fill(0);
    let root: Uint8Array;
    let byKey: boolean;
    try {
        byKey = prf.secretIs === "seed" && toB64Url(standInId(seed)) === toB64Url(prf.credentialId);
        root = rootOfSeed(chainId, seed);
    } finally {
        seed.fill(0);
    }
    const secret = guestSecret(chainId, root);
    return {
        chainId,
        root,
        guest: { publicKey: publicKeyHex(secret), secret },
        credentialId: toB64Url(prf.credentialId),
        ...(byKey ? { byKey: true as const } : {}),
        userId: prf.userId ? toB64Url(prf.userId) : undefined,
        notes: prf.notes,
        notesWritten: prf.notesWritten,
        wipe: () => {
            root.fill(0);
            secret.fill(0);
        },
    };
};
