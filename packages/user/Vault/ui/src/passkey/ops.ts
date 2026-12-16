// What the vault does with a passkey for Supervisor's sign-in page
// (gofractally/psibase#2334, section 8; the requests are in wire.ts).
//
// Each request names a handle: what a passkey unlocked, kept here (held.ts).
// The root is read from it, used for the one thing asked, and wiped. What
// goes back is a public key, a signature, ciphertext or a yes: never a
// private key. The account's active key, which signs its transactions, is
// put in the vault's key store from here (`adopt`).
import { forgetAccountKey, keepAccountKey, keepsAccountKey, signAsAccount } from "../keystore";
import { openWith } from "../session";
import { noteChosen } from "../enter/chosen";
import { takeLoginFor } from "../enter/login";
import { presentEpoch, raiseEpoch } from "../enter/epoch";
import { dropGrant } from "../enter/kept";
import { digestOf, encodeStatement, statedBytes, transitOf } from "../enter/statement";
import { decodeRequest, encodeRequest, newRequestKey, openWith as openWith_, saysHeld } from "../enter/transport";
import { type TerminalRecord, deleteRecord, getRecord, putRecord, seesOwnPage, terminalNoteId } from "../store";
import { peekOtk, put as put_, take as take_ } from "../transit";
import { noteIntent } from "./intent";

/** Leaves the passkey page its note; says `not-kept`, as the sign-in page reads it, where the note is not there afterwards. */
const noted = async (params: Record<string, string>): Promise<void> => {
    try {
        await noteIntent(params);
    } catch (e) {
        console.warn("The vault's page was not told what is asked:", e);
        throw new PasskeyError("not-kept", "This browser did not keep what the vault needs to continue.");
    }
};

/** An address's parameters as a request names them: names to texts, and nothing else (`to` is this frame's own to add). */
const paramsOf = (given: unknown): Record<string, string> => {
    if (typeof given !== "object" || given === null || Array.isArray(given)) throw new PasskeyError("invalid-input", "not an address's parameters");
    const params: Record<string, string> = {};
    for (const [name, value] of Object.entries(given)) {
        if (typeof value !== "string") throw new PasskeyError("invalid-input", "not an address's parameters");
        if (name !== "to") params[name] = value;
    }
    return params;
};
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
    vaultSecretOf,
    vaultWrapKey,
} from "./account-keys";
import { HandoverProofRefused, handoverKeys } from "./handover-proof";
import { worksWithPassword } from "./hints";
import { hold, keepCarried, release, take } from "./held";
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
        public code: "cancelled" | "needs-page" | "unsupported" | "gone" | "invalid-input" | "not-kept",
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
export const publicKeys = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): { owner: KeySpec; active: KeySpec } => {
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
export const openVaultWith = async (kept: Unlocked, account: string, fresh: boolean, forNewAccount = false, startAgain = forNewAccount) => {
    const key = vaultWrapKey(kept.chainId, kept.root, numberOf(account));
    // (P: the vault's secret from this passkey. Made and wiped with the wrap key; session.ts says what it is for.)
    const derived = vaultSecretOf(kept.chainId, kept.root, numberOf(account));
    try {
        return await openWith(account, key, fromB64Url(kept.credentialId), fresh, forNewAccount, startAgain, derived);
    } finally {
        key.fill(0);
        derived.fill(0);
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
 * The account's active key under what `kept` holds, put in the vault's key
 * store. `apart`: the account's vault here was not opened by this passkey.
 */
export const keepActiveKey = async (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint, apart = false): Promise<void> => {
    const active = activeKeyOf(kept, account, ownerSeq, activeSeq);
    try {
        // (With the account's epoch as it is now, where that can be read:
        // a key kept before the account was signed out of this browser is
        // not one the vault's own page hands on: enter/page.ts.)
        let epoch: number | undefined;
        try {
            epoch = presentEpoch(account);
        } catch {
            epoch = undefined;
        }
        await keepAccountKey(account, { curve: "k1", secret: active }, epoch, apart);
    } finally {
        active.fill(0);
    }
};

/**
 * The account is signed in on this browser: its vault is opened (or made)
 * with its passkey, and its active key, derived here, is put in the
 * vault's key store, where the plugins have it sign the account's
 * transactions. The key is never anywhere but this origin.
 */
export const adopt = async (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): Promise<Adopted> => {
    let vault: Adopted["vault"] = "unlocked";
    // THE VAULT IS MADE AND OPENED IN THE VAULT'S OWN STORAGE ONLY. A frame
    // that does not see it (place.ts: under Supervisor's sign-in page, in a
    // browser that keeps this origin's storage apart) keeps the signing key
    // for the sign-in page's own transactions and nothing else: a vault
    // made there would be a second secret for the account. The vault's own
    // page does this step again, in its storage, on the way into the app
    // (enter/page.ts).
    if (await seesOwnPage()) {
        try {
            vault = await openVaultWith(kept, account, false);
        } catch (e) {
            if (!(e instanceof Error && e.message === "wrong-passkey")) throw e;
            vault = "wrong-passkey";
        }
    }
    await keepActiveKey(kept, account, ownerSeq, activeSeq, vault === "wrong-passkey");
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
    // Where this frame does not see the vault's own storage, the passkey is
    // used on the vault's page: what it unlocks has to be kept THERE, where
    // the account's vault is.
    if (!silent && !(await seesOwnPage())) throw new PasskeyError("needs-page", "The passkey is used on the vault's page.");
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

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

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
            await dropGrant(String(request.account));
            // Signed out of this browser: every copy of the account's keys
            // that a frame keeps under some app's pages stops standing
            // (enter/epoch.ts), and the vault's own page asks for the
            // passkey before it hands the account's keys on again.
            raiseEpoch(String(request.account));
            // And whatever is in transit for this host (transit.ts) goes
            // now, not when its two minutes are up: the node clears a
            // host's transit values where that host's session is ended.
            await fetch("/common/end-session", { method: "POST", credentials: "same-origin", cache: "no-store" }).catch(() => undefined);
            return {};
        case "pk/place":
            return { shared: await seesOwnPage() };
        case "pk/otk-waits":
            return { waits: (await peekOtk(String(request.app))) !== undefined };
        case "pk/chosen":
            await noteChosen(String(request.app), String(request.account));
            return {};
        case "pk/login-for": {
            // The account's sign-in to the app, which the vault's own page signed and left for the app
            // (enter/login.ts), taken for the sign-in page: it is gone from the node with this, whoever it was for.
            const login = await takeLoginFor(String(request.app), String(request.account));
            return login ? { login } : {};
        }
        case "pk/enter-as": {
            // Only where this frame keeps the account's signing key itself
            // (under the sign-in page, in a browser that keeps this
            // origin's storage apart), and only for a grant the frame under
            // the app's pages says it holds. What is signed is composed
            // here and nowhere else: the page names an app and an account
            // and hands the request on unread.
            const app = String(request.app);
            const account = String(request.account);
            if (!ACCOUNT.test(app) || !ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an app and an account");
            if (await seesOwnPage()) return {};
            const asked = decodeRequest(request.request);
            if (!asked || !(await saysHeld(asked, account))) return {};
            const stated = statedBytes({ chainId: await fetchChainId(), app, account, nonce: asked.nonce, time: Math.floor(Date.now() / 1000) });
            const signature = await signAsAccount(account, await digestOf(stated));
            if (!signature) return {};
            const statement = encodeStatement(stated, signature);
            // Its hash, left with the node for the frame that takes the
            // statement (enter/statement.ts): what was left there for an
            // earlier answer is gone with this.
            await put_("key", await transitOf(statement));
            // The note that the visitor pressed this account for this app
            // (enter/chosen.ts) was for the vault's own page, which this
            // entry does not go by: it is taken out, so that it is not
            // there for a later visit to that page that nobody pressed for.
            await take_("chosen");
            return { statement };
        }
        case "pk/hop-begin": {
            let answer: { request?: string } = {};
            if (!(await seesOwnPage())) {
                const made = await newRequestKey();
                await putRecord({ id: "pk-key", ...made, at: Date.now() });
                answer = { request: encodeRequest({ ...made, shared: false }) };
            }
            // (Said before the visitor is sent: the vault's own page does what it is asked for that very address and
            // for nothing else. intent.ts. With `to` as this frame adds it: the address the page will be opened with.)
            // NOT BELIEVED UNSEEN: where the note is not there to be taken (intent.ts `noteIntent`), the sign-in page
            // is told so and keeps the visitor; the vault's page would do nothing for them.
            if (request.intent) await noted({ ...paramsOf(request.intent.params), ...(answer.request ? { to: answer.request } : {}) });
            return answer;
        }
        case "pk/intend":
            await noted(paramsOf(request.params));
            return {};
        case "pk/hop-finish": {
            const pending = await getRecord<{ id: string; privateKey: CryptoKey; publicHalf: Uint8Array; nonce: Uint8Array }>("pk-key");
            const key = await take_("pk");
            if (!pending || !key) throw new PasskeyError("gone", "The passkey has to be used again.");
            await deleteRecord("pk-key");
            let bytes: Uint8Array;
            try {
                bytes = await openWith_(pending.privateKey, { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false }, "passkey", String(request.handle), {
                    message: String(request.sealed),
                    key,
                });
            } catch {
                throw new PasskeyError("gone", "The passkey has to be used again.");
            }
            try {
                await keepCarried(String(request.handle), bytes);
            } finally {
                bytes.fill(0);
            }
            return {};
        }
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
            case "pk/handover-keys":
                try {
                    return handoverKeys(kept, String(request.account), String(request.state), String(request.session));
                } catch (e) {
                    if (e instanceof HandoverProofRefused) throw new PasskeyError("invalid-input", e.message);
                    throw e;
                }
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
                // (Only in the vault's own storage: see `adopt`.)
                if (!(await seesOwnPage())) return { outcome: "unlocked" };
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
