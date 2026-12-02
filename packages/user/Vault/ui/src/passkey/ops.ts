// What the vault does with a passkey for Supervisor's sign-in page
// (gofractally/psibase#2334, section 8; the requests are in wire.ts).
//
// Each request names a handle: what a passkey unlocked, kept here (held.ts).
// The root is read from it, used for the one thing asked, and wiped. What
// goes back is a public key, a signature, ciphertext or a yes: never a
// private key. The account's active key, which signs its transactions, is
// put in the vault's key store from here (`adopt`).
import { forgetAccountKey, keepAccountKey, keepsAccountKey } from "../keystore";
import { openWith } from "../session";
import { type TerminalRecord, getRecord, terminalNoteId } from "../store";
import {
    accountNumber,
    activeSecret,
    bytesToHex,
    hexToBytes,
    listKey,
    listLocator,
    ownerSecret,
    publicKeyHex,
    signDigest,
    signText,
    vaultWrapKey,
} from "./account-keys";
import { worksWithPassword } from "./hints";
import { hold, release, take } from "./held";
import { fromB64Url } from "./labels";
import { openList, sealList } from "./list";
import {
    Cancelled,
    Unsupported,
    type Unlocked,
    canDiscardPasskey,
    canLookUpSilently,
    discardPasskey,
    fetchChainId,
    onPasskeyWithoutSecret,
    readPasskey,
    relabelPasskey,
    unlockWith,
} from "./passkey";
import { type Adopted, type Capabilities, type Described, GUEST_TEXTS, type KeySpec, type PasskeyOp, type TerminalNote } from "./wire";

/** A refusal with a name Supervisor's page can act on. */
export class PasskeyError extends Error {
    constructor(
        public code: "cancelled" | "needs-page" | "unsupported" | "gone" | "invalid-input",
        message: string,
    ) {
        super(message);
    }
}

type Held = NonNullable<Awaited<ReturnType<typeof take>>>;

const held = async (handle: string): Promise<Held> => {
    const kept = await take(handle);
    if (!kept) throw new PasskeyError("gone", "The passkey has to be used again.");
    return kept;
};

const seq = (text: string): bigint => {
    if (typeof text !== "string" || !/^\d{1,20}$/.test(text)) throw new PasskeyError("invalid-input", "not a sequence number");
    return BigInt(text);
};

const numberOf = (account: string): bigint => {
    const n = accountNumber(account);
    if (n === 0n) throw new PasskeyError("invalid-input", `${account} is not a valid account name.`);
    return n;
};

/** The account's two public keys under what `kept` holds. */
const publicKeys = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): { owner: KeySpec; active: KeySpec } => {
    const n = numberOf(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, ownerSeq);
    const active = activeSecret(kept.chainId, owner, n, activeSeq);
    try {
        return {
            owner: { key: publicKeyHex(owner), seq: ownerSeq.toString() },
            active: { key: publicKeyHex(active), seq: activeSeq.toString() },
        };
    } finally {
        owner.fill(0);
        active.fill(0);
    }
};

export const describe = (handle: string, kept: Held): Described => ({
    handle,
    chainId: bytesToHex(kept.chainId),
    guestPublicKey: kept.guest.publicKey,
    credentialId: kept.credentialId,
    userId: kept.userId,
    notes: kept.notes,
    notesWritten: kept.notesWritten,
    passwordUsed: kept.facts.passwordUsed,
    made: kept.facts.made ? { account: kept.facts.made, ...publicKeys(kept, kept.facts.made, 0n, 0n) } : undefined,
});

/** Keeps what a passkey just unlocked, and says what Supervisor may know of it. */
export const holdAndDescribe = async (
    unlocked: Unlocked,
    facts: { passwordUsed?: boolean; made?: string } = {},
): Promise<Described> => {
    try {
        const handle = await hold(unlocked, facts);
        const kept = await held(handle);
        try {
            return describe(handle, kept);
        } finally {
            kept.wipe();
        }
    } finally {
        unlocked.wipe();
    }
};

/**
 * Opens (or makes) `account`'s vault with what its passkey unlocked. The
 * wrap key is made, used and wiped here.
 */
export const openVaultWith = async (kept: Unlocked, account: string, fresh: boolean, forNewAccount = false) => {
    const key = vaultWrapKey(kept.chainId, kept.root, numberOf(account));
    try {
        return await openWith(account, key, fromB64Url(kept.credentialId), fresh, forNewAccount);
    } finally {
        key.fill(0);
    }
};

/** The account's active private key under what `kept` holds: used here, and wiped by the caller. */
export const activeKeyOf = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): Uint8Array => {
    const n = numberOf(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, ownerSeq);
    try {
        return activeSecret(kept.chainId, owner, n, activeSeq);
    } finally {
        owner.fill(0);
    }
};

/**
 * The account is signed in on this browser: its vault is opened (or made)
 * with its passkey, and its active key, derived here, is put in the
 * vault's key store, where the plugins have it sign the account's
 * transactions. The key is never anywhere but this origin.
 */
export const adopt = async (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): Promise<Adopted> => {
    let vault: Adopted["vault"];
    try {
        vault = await openVaultWith(kept, account, false);
    } catch (e) {
        if (!(e instanceof Error && e.message === "wrong-passkey")) throw e;
        vault = "wrong-passkey";
    }
    const active = activeKeyOf(kept, account, ownerSeq, activeSeq);
    try {
        await keepAccountKey(account, { curve: "k1", secret: active });
    } finally {
        active.fill(0);
    }
    return { ...publicKeys(kept, account, ownerSeq, activeSeq), vault };
};

/** Whether this frame may use a passkey at all; undefined where the browser does not say. */
const allowedHere = (): boolean | undefined => {
    const policy = (document as unknown as { featurePolicy?: { allowsFeature(name: string): boolean } }).featurePolicy;
    try {
        return policy ? policy.allowsFeature("publickey-credentials-get") : undefined;
    } catch {
        return undefined;
    }
};

/** A passkey used inside the frame. What a frame cannot do is `needs-page`. */
const getInFrame = async (credentialId: string | undefined, silent: boolean): Promise<Described> => {
    if (!window.PublicKeyCredential || !navigator.credentials)
        throw new PasskeyError("unsupported", "Signing in here uses a passkey, and this browser doesn't offer them.");
    const id = credentialId ? fromB64Url(credentialId) : undefined;
    const allowed = allowedHere();
    // A passkey that works with a password needs the vault's page for it.
    if (allowed === false || (id && worksWithPassword(id)))
        throw new PasskeyError("needs-page", "The passkey is used on the vault's page.");
    onPasskeyWithoutSecret(() => {
        throw new PasskeyError("needs-page", "This passkey works with a password, which is asked for on the vault's page.");
    });
    const began = Date.now();
    try {
        return await holdAndDescribe(await unlockWith(await readPasskey(id, silent)));
    } catch (e) {
        if (e instanceof PasskeyError) throw e;
        if (e instanceof Cancelled) {
            // Where the browser does not say whether a frame may ask, a
            // refusal that came at once was the browser's, not the
            // visitor's.
            if (!silent && allowed === undefined && Date.now() - began < 400)
                throw new PasskeyError("needs-page", "The passkey is used on the vault's page.");
            throw new PasskeyError("cancelled", "No passkey was used.");
        }
        if (e instanceof Unsupported) throw new PasskeyError("unsupported", e.message);
        throw e;
    }
};

export const passkeyOp = async (request: PasskeyOp): Promise<unknown> => {
    switch (request.op) {
        case "pk/capabilities": {
            const supported = !!window.PublicKeyCredential && !!navigator.credentials;
            return {
                supported,
                silent: supported && (await canLookUpSilently()),
                discard: supported && canDiscardPasskey(),
            } satisfies Capabilities;
        }
        case "pk/get":
            return getInFrame(request.credentialId, request.silent === true);
        case "pk/release":
            await release(request.handle);
            return {};
        case "pk/relabel":
            await relabelPasskey(request.userId, request.label);
            return {};
        case "pk/discard":
            await discardPasskey(request.credentialId);
            return {};
        case "pk/keeps-account-key":
            return { kept: await keepsAccountKey(String(request.account)) };
        case "pk/forget-account":
            await forgetAccountKey(String(request.account));
            return {};
        case "pk/terminal": {
            const note = await getRecord<TerminalRecord>(terminalNoteId(bytesToHex(await fetchChainId()), String(request.account)));
            return (note ? { at: note.at, publicKey: note.publicKey } : {}) satisfies TerminalNote;
        }
    }
    const kept = await held(request.handle);
    try {
        switch (request.op) {
            case "pk/describe":
                return describe(request.handle, kept);
            case "pk/sign-guest":
                if (typeof request.text !== "string" || !GUEST_TEXTS.some((start) => request.text.startsWith(start)))
                    throw new PasskeyError("invalid-input", "not a text the guest key signs");
                return { signature: signText(request.text, kept.guest.secret) };
            case "pk/account-keys":
                return publicKeys(kept, request.account, seq(request.ownerSeq), seq(request.activeSeq));
            case "pk/sign-owner": {
                const digest = hexToBytes(request.digest);
                if (digest.length !== 32) throw new PasskeyError("invalid-input", "a digest is 32 bytes");
                const owner = ownerSecret(kept.chainId, kept.root, numberOf(request.account), seq(request.ownerSeq));
                try {
                    return { signature: signDigest(digest, owner) };
                } finally {
                    owner.fill(0);
                }
            }
            case "pk/adopt":
                // (Awaited here: what `kept` holds is wiped when this returns.)
                return await adopt(kept, request.account, seq(request.ownerSeq), seq(request.activeSeq));
            case "pk/list-locator":
                return { locator: bytesToHex(listLocator(kept.chainId, kept.root)) };
            case "pk/list-open": {
                const key = listKey(kept.chainId, kept.root);
                try {
                    return { accounts: await openList(key, hexToBytes(request.blob)) };
                } finally {
                    key.fill(0);
                }
            }
            case "pk/list-seal": {
                const key = listKey(kept.chainId, kept.root);
                try {
                    return { blob: bytesToHex(await sealList(key, request.accounts)) };
                } finally {
                    key.fill(0);
                }
            }
            case "pk/open-vault":
                try {
                    return { outcome: await openVaultWith(kept, request.account, false) };
                } catch (e) {
                    if (e instanceof Error && e.message === "wrong-passkey") return { outcome: "wrong-passkey" };
                    throw e;
                }
            default:
                throw new PasskeyError("invalid-input", "unknown operation");
        }
    } finally {
        kept.wipe();
    }
};
