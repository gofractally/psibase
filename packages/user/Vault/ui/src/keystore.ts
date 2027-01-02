// The key store of the network's plugins, kept by the vault (gofractally/
// psibase#2334, sections 3 and 8).
//
// `host:crypto` signs for an account by naming its public key. The private
// keys it signs with are here, on the vault's origin, and are used here:
// what goes back is a signature. A key never leaves once it is in.
//
// Two kinds of key are kept, each under its public key:
//
// - AN ACCOUNT'S ACTIVE KEY, of an account that has a passkey. The vault
//   derives it from the passkey and puts it here itself; it was never
//   anywhere else. It is encrypted under a key OF ITS OWN that the browser
//   will not export (made for this one record, kept with it), not under one
//   made from the vault secret: it stays usable until the account is signed
//   out of this browser or its vault is locked by its holder, with no end in
//   time (decided 3 December). A vault that was locked refuses to sign as
//   the account until its passkey unlocks it.
// - A KEY A CALLER HANDED IN (`import-key`): an account's key from a key
//   file, a key a plugin made for an account it is creating. The caller had
//   the key and gave it to the vault to keep; from then on it is here and
//   signs here. It is encrypted under a key of this origin that the
//   browser will not export.
//
// A KEY A PERSON BROUGHT IN AT THE SIGN-IN PAGE FOR AN ACCOUNT (a key file) is
// of the second kind, AND ITS RECORD NAMES THAT ACCOUNT (`broughtFor`;
// gofractally/psibase#3409): the sign-in page hands it to the vault with the
// account's name before the plugins are told of it (passkey/ops.ts
// `pk/keep-brought`). Such a key goes when the account is signed out of this
// browser, as the account's own does. A key handed in with no name (by a
// plugin for an account it is creating, by a page that is not the sign-in
// page) is not reached by any sign-out: nothing says whose it is.
//
// Both sit in this origin's IndexedDB. Only requests the Supervisor's own
// `host` service forwards reach them (answer.ts); an app's requests for
// its own keys have no operation that names one of these.
import { isAppName, takeFor, takeOwnLogin } from "./transit";
import { bytesToHex } from "@noble/hashes/utils";

import { PsszError } from "../../../../../external/psio/js/src/pssz";
import { fixedBytes, record, u8 } from "../../../../../external/psio/js/src/types";

import { VaultError } from "./core";
import { accountNumber } from "./derive";
import { keyId, readRecord } from "./cli-login/chain-record";
import { DOCK_APP, leftDockAs } from "./enter/dock";
import { type Epochs, dockGrantWithoutSecret, dropFallen, dropGrant, dropSecretGrants, grantOf, grantSigning, heldFor, vaultSecretKept } from "./enter/kept";
import { believed } from "./enter/believed";
import { dropPending, pendingRequest, requestForNoKey } from "./enter/request";
import { isStatement } from "./enter/statement";
import { type Curve, type PrivateKey, idOfPrivate, idOfPublic, parsePkcs8, pemBody, signDigest } from "./keystore-codec";
import { type BytesField, KS_FIELDS, WireRefusal, bytesAs, childOf } from "./keystore-wire";
import { MAX_LABEL, childPublic, isLabel } from "./app-keys";
import { readOwnLogin } from "./passkey/own-login";
import { KeyRootError, MAX_CONTEXT, appNumber, appPublic, decodeXpub } from "./key-roots";
import { librariesOffered, moduleIsTheOneNamed, sealedRun, sealedRunAsked } from "./sealed/op";
import { dropRunner, prepareModule } from "./sealed/runner-client";
import { type AppKeyRef, MAX_APP_ITEMS, accountKeysOf, appDecap, appPubOf, keyAnswerOf, keyAnswerOpenedOf, keyAskOf, appSign, appXpubOf, chainId, checkToOpen, checkToSeal, openBytes, Portable, rootsOf, sealBytes, settingsKeyOf, withSealedRunKey } from "./session";
import * as store from "./store";

interface Kept {
    id: string;
    /** Set for an account's active key: whose vault it is kept under. */
    account?: string;
    /** And on which chain (hex id): the vault is that account's on that chain. */
    chain?: string;
    /** An account's active key: the key it is encrypted under, this record's own, not exportable. */
    key?: CryptoKey;
    /** The account's epoch when the key was kept (enter/epoch.ts), where the one who kept it could read it. */
    epoch?: number;
    /**
     * The account's passkey does not open the vault this browser has for it
     * (the account was recovered with a new passkey: its vault here was made
     * with the one before). The key is the account's all the same, and is
     * not held back by that vault's lock, which this passkey cannot undo.
     */
    apart?: boolean;
    /**
     * THE ACCOUNTS THIS KEY WAS BROUGHT IN FOR at the sign-in page (a key file; `keepBroughtKey`), each with that
     * account's epoch as it stood then. NOT `account`: that field says the key was derived from the account's passkey
     * and is sealed under a key of the record's own, and the vault answers by it whether it keeps the account's own
     * key (`keepsAccountKey`, `accountKeyPublicId`, `signAsAccount`). A list, because one key may be the active key
     * of several accounts, and the vault signs by public key: it cannot tell for whom. THE KEY GOES WHEN ANY OF THEM
     * LEAVES THIS BROWSER (`forgetAccountKey`), and signs nothing once any of their epochs has moved (`signWithKept`,
     * `forgetStaleKeys`).
     */
    broughtFor?: Brought[];
    iv: Uint8Array;
    data: Uint8Array;
}

/** One account a key was brought in for, and that account's epoch when it was (enter/epoch.ts). */
interface Brought {
    account: string;
    /** (Always written: `pk/keep-brought` keeps nothing where the epoch cannot be. One that is missing counts as behind.) */
    epoch?: number;
}

/** The accounts a record's key was brought in for; none for a key handed in with no name, and for an account's own that nobody brought in. */
const broughtOf = (kept: Kept | undefined): Brought[] => (Array.isArray(kept?.broughtFor) ? kept.broughtFor.filter((b) => typeof b?.account === "string") : []);

/** Whether a key record is one `forgetAccountKey` takes away for `account`: the account's own, or one brought in for it. */
const keptFor = (kept: Kept | undefined, account: string): kept is Kept => kept?.account === account || broughtOf(kept).some((b) => b.account === account);

const recordId = (publicId: string) => `key:${publicId}`;

// THE PLAIN DATA OF A KEPT KEY IS ONE PACKED RECORD, written and read by the format library's own types: the curve
// as a number and the secret, 32 bytes. The secret is bytes from the key to the sealing and back: at no moment is it
// text. THE LABEL THE SEALING IS BOUND TO NAMES THIS FORM (`bound`), and there is one form: what was sealed under
// another label does not open (`opened`).
// WHEN THE RECORD'S FORM NEXT CHANGES, the form's number is a plain member of the record, read before `decrypt`, and a
// record of another form stays and is answered `no-key`.
const KeptKey = record("KeptKey", { curve: u8, secret: fixedBytes(32) }, { fixed: true });
/** A curve as the record writes it: the numbers a carried key has for them (enter/transport.ts). */
const CURVE_NUMBER: Record<Curve, number> = { k1: 1, r1: 2 };
const curveNumbered = (n: number): Curve | undefined => (Object.keys(CURVE_NUMBER) as Curve[]).find((curve) => CURVE_NUMBER[curve] === n);

const bound = (id: string) => new TextEncoder().encode(`psibase/vault/keystore/v2\n${id}`);

/**
 * Whether two sealings are one and the same: each sealing has a nonce of its own (`seal`), and the nonces are compared
 * byte for byte. (A nonce that is no bytes, which no build writes, is the same only as the very value it is.)
 */
const sameNonce = (a: unknown, b: unknown): boolean => (a instanceof Uint8Array && b instanceof Uint8Array ? a.length === b.length && a.every((byte, at) => byte === b[at]) : a === b);

const seal = async (key: CryptoKey, id: string, secret: PrivateKey): Promise<Pick<Kept, "iv" | "data">> => {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = KeptKey.encodeChecked({ curve: CURVE_NUMBER[secret.curve], secret: secret.secret });
    try {
        const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound(id) }, key, plain as BufferSource);
        return { iv, data: new Uint8Array(data) };
    } finally {
        plain.fill(0);
    }
};

/**
 * The key a record holds, or what the record says of itself in a key's place. It asks nothing of the store.
 *
 * - `not-a-key`, in the two cases the record itself decides: THE BROWSER REFUSES TO OPEN IT (the `OperationError` of
 *   `decrypt`: sealed under another key or another label, or changed since), or THE FORMAT'S READER REFUSES ITS PLAIN
 *   DATA (a `PsszError` of the kind `bytes`: anything but the record `seal` writes).
 * - `unknown-curve`: the record opens and reads, and names a curve this build does not know.
 *
 * WHATEVER ELSE IS THROWN, by the browser or by the reader, IS THE CALL'S OWN FAILURE: it is thrown on as it is.
 */
const unseal = async (key: CryptoKey, kept: Kept): Promise<PrivateKey | "not-a-key" | "unknown-curve"> => {
    let plain: Uint8Array;
    try {
        plain = new Uint8Array(
            await crypto.subtle.decrypt(
                { name: "AES-GCM", iv: kept.iv as BufferSource, additionalData: bound(kept.id) },
                key,
                kept.data as BufferSource,
            ),
        );
    } catch (e) {
        if ((e as { name?: unknown } | null)?.name === "OperationError") return "not-a-key";
        throw e;
    }
    try {
        let read: ReturnType<typeof KeptKey.decode>;
        try {
            // (The secret that is read out is an array of its own, not a window onto `plain`: the wipe below leaves it whole.)
            read = KeptKey.decode(plain);
        } catch (e) {
            if (e instanceof PsszError && e.kind === "bytes") return "not-a-key";
            throw e;
        }
        const named = curveNumbered(read.curve);
        if (named) return { curve: named, secret: read.secret };
        read.secret.fill(0);
        return "unknown-curve";
    } finally {
        plain.fill(0);
    }
};

/** This origin's own key for what callers hand in: made once, never exportable. */
const originKey = async (): Promise<CryptoKey> => {
    const kept = await store.getRecord<{ id: string; key: CryptoKey }>("keystore-key");
    if (kept) return kept.key;
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    // Another page of this origin may have made one in the same moment:
    // whichever was kept first is the one.
    await store.addRecord({ id: "keystore-key", key });
    return (await store.getRecord<{ id: string; key: CryptoKey }>("keystore-key"))!.key;
};

/**
 * THE ONE PLACE A KEPT RECORD IS OPENED: the key it holds (the caller wipes it), or nothing, and every reader then
 * answers as it does where no key is kept. Nothing, in the two cases `unseal` names:
 *
 * - THE RECORD SAYS ITSELF THAT IT IS NO KEY (the browser refuses to open it, or the format's reader refuses its plain
 *   data). IT IS REMOVED AT THAT MOMENT: a record that can never be read would otherwise stand in the way of every
 *   signature for its key, and what brings the key back is what brings back one that was never kept (the account's
 *   passkey, the key file). REMOVED ONLY WHERE IT IS STILL THE ONE THAT DID NOT OPEN: the opening waits for the
 *   browser, so the removal reads the record under the id again, in its own transaction (store.ts `changeRecord`),
 *   and takes it out where its sealing is the one that was read (`sameNonce`). One that was written under the id
 *   meanwhile is another record and stays. THE CALL IS ANSWERED BY THE RECORD IT READ all the same (nothing): the
 *   opening reads no record a second time, and the next call finds the one that is there.
 * - THE RECORD OPENS AND READS, AND NAMES A CURVE THIS BUILD DOES NOT KNOW: IT STAYS IN THE STORE. A record that
 *   another build of the vault wrote is not this build's to remove.
 *
 * WHATEVER ELSE IS THROWN IS THE CALL'S OWN FAILURE: it goes up as it is, and nothing is removed for it. So with the
 * store: the origin's key is read from it before the opening, and the removal is the store's own.
 */
const opened = async (kept: Kept): Promise<PrivateKey | undefined> => {
    const key = kept.key ?? (await originKey());
    const held = await unseal(key, kept);
    if (held === "not-a-key") await store.changeRecord<Kept>(kept.id, (now) => (now && sameNonce(now.iv, kept.iv) ? { remove: true } : undefined));
    return typeof held === "string" ? undefined : held;
};

/** Whether `account`'s vault here was locked by its holder: there is one, and it is not unlocked. */
const lockedByHolder = async (account: string, chain: string): Promise<boolean> => {
    const id = store.vaultId(chain, account);
    if (!(await store.load(id))) return false;
    const v = await store.recall(id);
    v?.fill(0);
    return !v;
};

/**
 * Keeps an account's active key, which the vault has just derived from the
 * account's passkey, under a key of its own that cannot be exported.
 */
export const keepAccountKey = async (account: string, secret: PrivateKey, epoch?: number, apart = false): Promise<void> => {
    const id = recordId(idOfPrivate(secret));
    // An account has one active key: one that was kept for it before (its
    // key was replaced since) signs nothing any more, and goes. EACH IS LOOKED AT WITH NO WRITE FIRST, AND AGAIN INSIDE
    // THE ONE TRANSACTION THAT REMOVES IT (store.ts `changeRecord`): what goes is a record that is the account's own
    // at the removal, and one that was written under the id for another since the look is left as it is.
    const own = (kept: Kept | undefined) => kept?.account === account;
    for (const other of await store.idsWith("key:")) {
        if (other !== id && own(await store.getRecord<Kept>(other))) await store.changeRecord<Kept>(other, (now) => (own(now) ? { remove: true } : undefined));
    }
    const chain = bytesToHex(await chainId());
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const sealed = await seal(key, id, secret);
    // (The same key was brought in for OTHER accounts, at the sign-in page: they stay named, so that the key still
    // goes when one of them leaves this browser. THE NAMES ARE READ IN THE TRANSACTION THAT WRITES THE RECORD, once
    // the key is sealed: one that went while it was being sealed is not written again. store.ts `changeRecord`.)
    await store.changeRecord<Kept>(id, (now) => {
        const broughtFor = broughtOf(now).filter((b) => b.account !== account);
        return {
            put: {
                id,
                account,
                chain,
                key,
                ...(epoch === undefined ? {} : { epoch }),
                ...(apart ? { apart } : {}),
                ...(broughtFor.length ? { broughtFor } : {}),
                ...sealed,
            } satisfies Kept,
        };
    });
};

/**
 * Forgets EVERY key record kept for `account`, whichever key it is: when the
 * account is signed out of this browser. (By account, not by public key: the
 * key kept here may be one from before the account's signing key was
 * replaced, which nobody else can name.)
 *
 * AND EVERY KEY THAT WAS BROUGHT IN FOR THE ACCOUNT at the sign-in page (a key file; `broughtFor`,
 * gofractally/psibase#3409), whoever else it was brought in for too: the vault signs by public key and cannot keep
 * a key for one account and not for another. This one place serves every way an account leaves: the dock's "Sign
 * out" (`ks/left`), the sign-in page's (passkey/ops.ts `pk/forget-account`), and the vault's own pages where the
 * account's key here is no longer its key.
 *
 * THE NETWORK IS NOT ASKED WHICH CHAIN THIS IS. It was, to spare a record kept
 * under the same name for another chain, and with no network that question
 * fails: nothing was deleted, and somebody leaving a shared machine off-line
 * left their key in it. The sparing kept nothing worth keeping:
 * `keepAccountKey` deletes every other record of the name whatever its chain,
 * and a record that names another chain (the host was moved to a new one) is
 * still a key this store signs with (`signWithKept` asks no chain): it goes
 * with the rest. A key a caller handed in WITH NO NAME names no account and stays.
 *
 * EACH RECORD IS LOOKED AT WITH NO WRITE FIRST, AND AGAIN INSIDE THE ONE TRANSACTION THAT REMOVES IT (store.ts
 * `changeRecord`): what goes is what is the account's AT THE REMOVAL (`keptFor`), and a record that is not the
 * account's any more, or names it no more, is left as it is. No sealing is compared: a sign-out removes what is the
 * account's at that moment, whichever record that is.
 *
 * EACH KEY RECORD IS TRIED WHATEVER BECAME OF THE OTHERS, its look and its removal: one that the store fails at stays,
 * the rest of the account's go, and this fails with the first failure once all were tried. WHERE THE LISTING OF THE
 * RECORDS ITSELF FAILS, NONE IS TRIED, and this fails with that failure.
 */
export const forgetAccountKey = async (account: string): Promise<void> => {
    const failures: unknown[] = [];
    const forget = async (id: string) => {
        if (keptFor(await store.getRecord<Kept>(id), account)) await store.changeRecord<Kept>(id, (now) => (keptFor(now, account) ? { remove: true } : undefined));
    };
    for (const id of await store.idsWith("key:")) await forget(id).catch((e: unknown) => void failures.push(e));
    if (failures.length) throw failures[0];
};

/**
 * WHETHER THE KEY KEPT UNDER `publicId` IS STILL HERE FOR `account`, as the store reads now: the one record under the
 * key's id, asked what `forgetAccountKey` asks of it (`keptFor`). For who tells a person what became of a key after
 * `forgetAccountKey` failed (passkey/ops.ts `closedAsSignedOut`). A store that fails at the read fails this.
 */
export const stillKeptFor = async (account: string, publicId: string): Promise<boolean> => keptFor(await store.getRecord<Kept>(recordId(publicId)), account);

/**
 * THE KEYS KEPT HERE FOR `account` AS THEY ARE NOW, FOR AN UNLOCK THAT BEGINS WHERE THE ACCOUNT HAS NO VAULT HERE
 * (store.ts `Begun.beside`; gofractally/psibase#3462). An account signed in from a key file has a key here and no
 * vault, so no count of locks tells an unlock of its that the account was signed out since. But either sign-out
 * takes its kept keys away (`signedOutHere`, `forgetAccountKey`), and they lie in the store the vault is made in: the
 * making reads them again in its own transaction and makes nothing where one of them is gone or is another now.
 *
 * `ids`: every record `forgetAccountKey` would take away now. `stand`: whether each, read again, is still there, still
 * for the account, and sealed as it was (each sealing has a nonce of its own: the same key brought in again after a
 * sign-out is another record under the same id). A key that is kept only SINCE does not count against the making.
 *
 * WHAT ELSE MOVES ONE: a key of the account kept anew meanwhile for another reason (signed in again in another tab,
 * the same key file brought in again, a key found replaced and taken away). The making then gives up once, and the
 * passkey used again makes the vault.
 */
export const keptKeysThen = async (account: string): Promise<store.Beside> => {
    const then: { id: string; iv: Uint8Array }[] = [];
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (keptFor(kept, account)) then.push({ id, iv: kept.iv });
    }
    return {
        ids: then.map((was) => was.id),
        stand: (now) =>
            then.every((was, i) => {
                const kept = now[i] as Kept | undefined;
                return keptFor(kept, account) && sameNonce(kept.iv, was.iv);
            }),
    };
};

/**
 * THE ONE REQUEST A FRAME KEEPS WAITING FOR AN ACCOUNT'S SIGNING KEY TO BE CARRIED TO IT: a record beside the vaults,
 * under this id, which says whose key it waits for (`account`). Made, answered and dropped by the passkey operations
 * (passkey/ops.ts `pk/key-begin`, `pk/key-finish`, `pk/key-drop`), which say all else that it holds. NAMED HERE
 * because a sign-out of this place takes it out (`signedOutHere`), in the worker as in a page: this script reads of
 * it whose it is, and nothing else.
 */
export const KEY_REQUEST = "signer-key";

/**
 * THE ACCOUNT IS SIGNED OUT IN THIS PLACE. BY FOUR, AND BY NOTHING ELSE. The two sign-outs: the dock's "Sign out" as
 * an account (`leftDockHere`: the frame's worker at `ks/left`, or the frame's page where its worker failed) and the
 * sign-in page's (passkey/ops.ts `pk/forget-account`). AND THE TWO THAT FIND THE ACCOUNT WAS SIGNED OUT MEANWHILE, in
 * a place whose storage that sign-out did not reach, and close this place as the sign-out would have closed it: an
 * unlock that finds the account's epoch moved since it began (passkey/ops.ts `givesUpSignedOut`; gofractally/
 * psibase#3462), which opened or kept something here meanwhile; and a keep with no unlock behind it, of a key a
 * person brought in or of a key carried to this place, that finds the epoch moved between its look at it and its
 * write (passkey/ops.ts `closedAsSignedOut`).
 *
 * THREE THINGS, and the account's passkey is what brings each back: its signing key kept here goes
 * (`forgetAccountKey`), every grant kept here for it goes (enter/kept.ts), and ITS VAULT HERE IS LOCKED
 * (gofractally/psibase#3453; #2334, section 8: signing out clears the cache). Another account's are not touched.
 *
 * THE LOCK: every vault kept here under the account's name, whatever chain it was made for, as its key goes whatever
 * chain that names (`forgetAccountKey`). The network is not asked which chain this is: somebody leaving a shared
 * machine off-line leaves no vault open in it. NOT ITS HOLDER'S LOCK (store.ts `lock`): the passkey that signs the
 * account in again is what opens it. The vault's record keeps all it holds, and a passkey that opens none of its
 * wrappers is handed nothing of it (session.ts `openWith`). ITS COUNT OF LOCKS GOES UP, ALSO WHERE THE VAULT WAS LOCKED
 * ALREADY: an unlock that another tab began before this sign-out does not land after it (store.ts `lock`, `remember`;
 * gofractally/psibase#3462).
 *
 * ONLY WHAT THIS PLACE'S STORAGE HOLDS. A frame whose storage the browser keeps apart finds no vault here and locks
 * none: the vault's own storage is then closed by the first page of the vault that starts (`forgetStaleKeys`).
 *
 * NOT INSIDE `forgetAccountKey`: its other callers take away a key that is no longer the account's, and sign nobody out.
 *
 * A FOURTH, which the passkey does not bring back: a vault's secret that is held here from its backup file, waiting
 * for the passkey, is held no longer (store.ts `dropRestoresOf`; gofractally/psibase#3461). The file brings it back.
 *
 * A FIFTH: THE REQUEST THAT WAITS HERE FOR THE ACCOUNT'S SIGNING KEY TO BE CARRIED TO THIS PLACE (`KEY_REQUEST`) waits
 * no longer. A page of the vault that was opened with it before the sign-out may still be showing its question, and
 * nothing it seals after this is opened here. A request that waits for ANOTHER account stays. Read and taken out in
 * one transaction (store.ts `changeRecord`): the record that goes is one that names the account at that moment.
 * ONLY WHERE THIS PLACE'S STORAGE HOLDS IT, as the rest: the request lies in the storage of the frame under the sign-in
 * pages, and where the browser keeps storage apart the dock's sign-out does not reach that record. The account's epoch
 * and the request's ten minutes end it there.
 *
 * EACH OF THEM IS TRIED WHATEVER BECAME OF THE OTHERS, one after the other. A store that fails at one of them
 * does not leave the others undone: a key that could not be deleted still has its vault locked (it then signs nothing:
 * `signWithKept`) and its grants dropped, and a vault that could not be locked still has its key deleted. AND EACH
 * VAULT UNDER THE NAME IS TRIED whatever became of the lock of another. The sign-out fails once all were tried, with
 * the first failure.
 */
export const signedOutHere = async (account: string): Promise<void> => {
    const failures: unknown[] = [];
    const tried = (step: () => Promise<unknown>) => step().catch((e: unknown) => void failures.push(e));
    await tried(() => forgetAccountKey(account));
    await tried(() => dropGrant(account));
    await tried(async () => {
        for (const id of await store.vaultIdsOf(account)) await tried(() => store.lock(id, false));
    });
    // AND WHAT IS HELD FROM A BACKUP FILE FOR A VAULT OF THE ACCOUNT'S, waiting for its passkey (session.ts
    // `restoreVault`; gofractally/psibase#3461), is held no longer: whoever gave the file has left.
    await tried(() => store.dropRestoresOf(account));
    // AND THE REQUEST THAT WAITS HERE FOR THE ACCOUNT'S SIGNING KEY (the fifth, above). The last of them.
    await tried(() => store.changeRecord<{ id: string; account?: unknown }>(KEY_REQUEST, (now) => (now?.account === account ? { remove: true } : undefined)));
    if (failures.length) throw failures[0];
};

/**
 * THE DOCK'S SIGN-OUT AS `account`: what it takes away from this place's storage. THE ONE ROAD OF BOTH WHO DO IT:
 * the frame's worker (`ks/left` for the dock, with the account), and the frame's page itself where its worker failed
 * (frame.ts). The account is signed out of this place (`signedOutHere`); AND THE DOCK'S GRANTS KEPT HERE THAT CARRY A
 * VAULT SECRET GO, WHOEVER'S (enter/kept.ts `dropSecretGrants`: records of the same kind as the account's own grant,
 * deleted unopened, each whatever became of the others). NOT WHERE THIS IS THE VAULT'S OWN STORAGE, which keeps no
 * grant: no grant is looked at there for what it carries. The account's own first: Supervisor goes on with its
 * sign-out at the answer, and that may take the page away before both are done.
 *
 * EACH IS TRIED WHATEVER BECAME OF THE OTHER, and it fails with the first failure once both were tried. Else it
 * answers HOW MANY GRANTS WENT FOR THE VAULT SECRET THEY CARRY: the account's own grant went with its sign-out,
 * before them, and is not counted.
 *
 * ONE THING STANDS BEFORE THIS ROAD WHERE THE WORKER TAKES IT, AND NOT WHERE THE PAGE DOES: under an app's pages the
 * worker drops, before any request, every grant kept here that no longer stands (`keyStoreOp`; enter/kept.ts
 * `dropFallen`). THE ACCOUNT'S OWN IS AMONG THEM WHERE THE BROWSER KEPT THE RAISE OF ITS EPOCH: the frame's page raises
 * it before the worker is told and does not look at what the raise answers (frame.ts), so where the browser took no
 * new write the worker is handed the epochs as they were, the grant stands to it as it did, and it goes by this
 * road's own drop (`signedOutHere`). A store that fails there does not keep the worker from this road: the request
 * fails with that failure, the first, once this road ended.
 *
 * NOTHING IS ASKED OF THE NODE HERE. What this sign-out asks of it (to end what is in transit at this host: transit.ts
 * `endInTransit`; gofractally/psibase#3641) the frame's page asks as the request comes, before its worker is told and
 * before it takes this road itself (frame.ts): one request, a document's, whichever of the two then does this.
 */
export const leftDockHere = async (account: string): Promise<number> => {
    const failures: unknown[] = [];
    const tried = <T>(step: () => Promise<T>) => step().catch((e: unknown) => void failures.push(e));
    await tried(() => signedOutHere(account));
    const dropped = await tried(async () => ((await store.seesOwnPage()) ? 0 : dropSecretGrants(DOCK_APP)));
    if (failures.length) throw failures[0];
    return dropped ?? 0;
};

/**
 * WHETHER A SIGNING KEY KEPT AT THE EPOCH `keptAt` STILL STANDS, the account's present epoch being `now`
 * (enter/epoch.ts: raised when the account is signed out of this browser, when its vault is locked by its holder,
 * when keys of it are destroyed). ONLY WHILE THE EPOCH IS THE ONE THE KEY WAS KEPT AT. A key kept at any other number
 * does not stand, under the epoch or above it: every key's number is one that was read from the epoch's cookie, so a
 * number that is not the cookie's now is one of an epoch the account has no longer. (A raise left the epoch above it;
 * or the cookie went and the epoch was begun anew, enter/epoch.ts: above it by the device's clock, and under it where
 * that clock was set back.) NOR, both: a key kept with NO epoch (the cookie could not be written when it was kept:
 * nothing says it was kept since the account last left), and an epoch that CANNOT BE READ NOW (no cookie: "missing
 * counts as behind", epoch.ts). Each costs one use of the passkey and gives nothing away. (BEHIND is said in this
 * package of whatever does not stand by this question, on whichever side of the epoch its number is.)
 *
 * THE SAME IS ASKED OF A VAULT THAT IS OPEN, by the epoch its opening was stamped with (store.ts `Cache.epoch`;
 * `forgetStaleKeys`), and of a key record in a place whose storage is kept apart (`behindHere`): there is no second
 * rule.
 */
export const keptStands = (keptAt: number | undefined, now: number | undefined): boolean => keptAt !== undefined && now === keptAt;

/** Whom a key record fell for (`fallenOf`): the accounts to name; and `own`, where it is that account's own key and its vault is to be locked. */
interface Fallen {
    accounts: string[];
    own?: string;
}

/**
 * WHETHER A KEY RECORD NO LONGER STANDS, AS A PAGE OF THE VAULT JUDGES IT WHEN IT STARTS (`forgetStaleKeys`), and for
 * whom it fell; nothing where it stands, where none is under the id, and where it is not looked at. A KEY THAT WAS
 * BROUGHT IN (`broughtFor`) is asked first, of each account it names by the epoch it was brought in at: it fell for
 * every one of them that no longer stands, and no vault is locked for it. OTHERWISE AN ACCOUNT'S OWN KEY ON THIS CHAIN,
 * by the epoch it was kept at. It asks nothing of the store: it is the one test for the record a removal reads in
 * its own transaction.
 */
const fallenOf = (kept: Kept | undefined, chain: string, epochs: Epochs): Fallen | undefined => {
    const brought = broughtOf(kept).filter((b) => !keptStands(b.epoch, epochs[b.account]));
    if (brought.length) return { accounts: brought.map((b) => b.account) };
    if (typeof kept?.account !== "string" || kept.chain !== chain) return undefined;
    return keptStands(kept.epoch, epochs[kept.account]) ? undefined : { accounts: [kept.account], own: kept.account };
};

/**
 * LOCKS EVERY VAULT THAT IS OPEN HERE AND WAS OPENED AT AN EPOCH THAT NO LONGER STANDS, FORGETS EVERY ACCOUNT'S SIGNING
 * KEY KEPT HERE THAT NO LONGER STANDS, AND LOCKS THAT ACCOUNT'S VAULT HERE: the passkey is what brings each back. ONE
 * QUESTION FOR BOTH (`keptStands`, by `epochs`: each account's present epoch as the caller read it). The accounts
 * whose vault was locked or whose key went, each named once.
 *
 * THE VAULTS FIRST, BY THEIR STAMPS ALONE (store.ts `lockOpenedBefore`; gofractally/psibase#3475), whatever chain each
 * was made for and WHETHER OR NOT A KEY IS KEPT BESIDE IT: an account whose vault was opened by the vault's own unlock
 * has no key here, and nothing but the stamp of its opening says here that the account was signed out where this
 * storage is not reached. That part asks nothing of the network, and it is done whatever becomes of the keys' part
 * after it: a sign-out's lock does not wait for the network. A vault with no stamp (open since before one was kept)
 * does not stand, as a key with none does not; nor does one whose account's epoch is not read now (its cookie is
 * gone). THEN THE KEYS: a key that fell locks its account's vault as before, whatever that vault's stamp says; where
 * the vault was locked a moment ago for its stamp, that lock finds it locked and only its count goes up once more
 * (store.ts `lock`).
 *
 * FOR EVERY PAGE OF THE VAULT, AS IT STARTS (own-page.ts), and for the page that hands an account's keys on, at the
 * moment it does (enter/page.ts). Why every page (gofractally/psibase#3190): where a browser keeps the vault's frames
 * apart (Safari), the frame that is told "the account signed out" does not see this storage. It raises the account's
 * epoch, which is all that crosses, and the key lay here, sealed and of use to no page, until the one page that
 * looked at the epoch was next opened FOR THAT ACCOUNT. Now it goes when any page of the vault is next opened.
 *
 * Only the keys of accounts on this chain: a key a caller handed in (it names no account) and a key kept for another
 * chain are not looked at. Where no key is kept the chain is not asked which it is; where one is and the chain does
 * not answer, the keys' part ends there with that failure, the vaults' part done.
 *
 * A KEY THAT WAS BROUGHT IN FOR AN ACCOUNT at the sign-in page (`broughtFor`) is asked the same of each account it
 * names, by the epoch it was brought in at: where ONE of them no longer stands the record goes, and that account is
 * named. No vault is locked for it: the key was not made from a vault's passkey, and a record that is another
 * account's own key too goes without that account having left.
 */
export const forgetStaleKeys = async (epochs: Epochs): Promise<string[]> => {
    const gone = [...new Set(await store.lockOpenedBefore((account, openedAt) => keptStands(openedAt, epochs[account])))];
    const ids = await store.idsWith("key:");
    if (!ids.length) return gone;
    const chain = bytesToHex(await chainId());
    for (const id of ids) {
        // EACH RECORD IS LOOKED AT WITH NO WRITE FIRST, AND AGAIN INSIDE THE ONE TRANSACTION THAT REMOVES IT (store.ts
        // `changeRecord`), by the same test: one that was written anew under the id since the look is judged by ITS
        // stamp, and stays where it stands. What follows the removal (the names, the vault's lock) follows what was
        // judged there.
        if (!fallenOf(await store.getRecord<Kept>(id), chain, epochs)) continue;
        const judged: { fell?: Fallen } = {};
        await store.changeRecord<Kept>(id, (now) => {
            judged.fell = fallenOf(now, chain, epochs);
            return judged.fell ? { remove: true } : undefined;
        });
        const { fell } = judged;
        if (!fell) continue;
        if (fell.own !== undefined) await store.lock(store.vaultId(chain, fell.own), false);
        for (const account of fell.accounts) if (!gone.includes(account)) gone.push(account);
    }
    return gone;
};

/**
 * Whether a signing key is kept here for `account` on this chain THAT STILL
 * STANDS (`keptStands`, by `epochs`: the accounts' present epochs as the one
 * who asks reads them for this call). Nothing is opened to say so, and which
 * key it is is not said.
 *
 * NOT FOR A RECORD THAT IS HERE AND SIGNS NOTHING ANY MORE. A frame of the
 * vault that is kept apart is not reached by a sign-out another frame is
 * told of: the account's epoch is raised, and the key's record stays in its
 * storage until something asks it to sign (`signWithKept` deletes it then).
 * Asked meanwhile, this said "kept": the sign-in page ended an app's session
 * for a login that could not be signed, and said that the passkey is not
 * needed again where the passkey was the only way. A key that is behind is
 * not kept; nor is one that was kept with no epoch, nor any while the
 * account's epoch cannot be read, as everywhere `keptStands` is asked.
 * (Nothing is forgotten here: `forgetStaleKeys` and the signer do that. And
 * a frame that is kept apart still signs with a key it kept with no epoch,
 * `signWithKept`: said here as not kept, which costs a request for the key
 * to be carried, or one use of the passkey, and gives nothing away.)
 */
export const keepsAccountKey = async (account: string, epochs: Epochs): Promise<boolean> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account === account && kept.chain === chain && keptStands(kept.epoch, epochs[account])) return true;
    }
    return false;
};

/**
 * The signing key kept here for `account` on this chain, read out: FOR TWO
 * READERS ONLY, each the vault's own page giving it to a frame of the
 * vault's own, sealed to that frame, in the one visit on the way into an
 * app (enter/page.ts): THE GRANT for the vault's frame under the app's pages
 * (enter/make-grant.ts), and THE CARRIED KEY for the vault's frame under the
 * sign-in pages, which signs the account's sign-in to an app
 * (passkey/ops.ts `sealKeyForSignIn`; gofractally/psibase#3252). Nothing
 * else reads a kept key out; what hands one to anything outside the vault
 * derives it again from the passkey. The caller wipes it. Nothing if none
 * is kept, or the account's vault was locked by its holder.
 *
 * ONLY A KEY THAT STANDS AT THE MOMENT IT IS READ OUT (`keptStands`, by
 * `epochs`: the accounts' present epochs as the caller reads them FOR THIS
 * CALL, not as an earlier step of its page found them), AND WITH THE EPOCH
 * IT WAS KEPT AT, which is the epoch its reader hands it on at. The page
 * that hands keys on looks at what it keeps as it starts and may then show
 * a question for as long as the visitor lets it: the account may have been
 * signed out of this browser in another tab meanwhile, which raises its
 * epoch and nothing else in this storage. A key from before that is not
 * read out here; and one that is read out a moment before such a raise goes
 * on at the epoch it was kept at, which is behind for the frame that gets
 * it. (Nothing is forgotten here: `forgetStaleKeys` is that.)
 */
export const signingKeyForGrant = async (account: string, epochs: Epochs): Promise<{ key: PrivateKey; keptAt: number } | undefined> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account !== account || kept.chain !== chain || !kept.key) continue;
        if (kept.epoch === undefined || !keptStands(kept.epoch, epochs[account])) return undefined;
        if (await lockedByHolder(account, chain)) return undefined;
        // (Nothing for a record that is no key, or of a curve this build does not know: `opened`.)
        const key = await opened(kept);
        if (key) return { key, keptAt: kept.epoch };
    }
    return undefined;
};

/** The signing key kept here for `account` on this chain, by the name of its public key (keystore-codec.ts); nothing if none is kept. */
export const accountKeyPublicId = async (account: string): Promise<string | undefined> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account === account && kept.chain === chain) return id.slice("key:".length);
    }
    return undefined;
};

/**
 * A signature by the signing key kept here for `account` on this chain over
 * `digest`: FOR THE STATEMENT THAT AN APP IS ENTERED AS THE ACCOUNT ONLY
 * (passkey/ops.ts `pk/enter-as`), whose bytes the vault's own code composes;
 * no caller hands this a digest of its own making. Nothing if no key is
 * kept for the account, or its vault here was locked by its holder.
 */
export const signAsAccount = async (account: string, digest: Uint8Array): Promise<Uint8Array | undefined> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account !== account || kept.chain !== chain || !kept.key) continue;
        if (!kept.apart && (await lockedByHolder(account, chain))) return undefined;
        // (Nothing for a record that is no key, or of a curve this build does not know: `opened`.)
        const secret = await opened(kept);
        if (!secret) continue;
        try {
            return signDigest(secret, digest);
        } finally {
            secret.secret.fill(0);
        }
    }
    return undefined;
};

/**
 * HOW THE SENTENCE OF A KEEP BEGINS WHERE SOMETHING THIS BROWSER KEEPS CHANGED WHILE THE KEY WAS BEING KEPT; what
 * became of the key ends it. IT NAMES NEITHER THE KEY NOR AN ACCOUNT, because what changed is not the same thing on
 * the keep's two roads:
 * - THE RECORD UNDER THE KEY'S ID was written or removed while the key was being sealed (`keepSealed`): by a keep of
 *   the same key for this account or for another, by the plugins' hand-in, by a sign-out, or by whatever else writes
 *   or removes a key's record.
 * - THE ACCOUNT'S EPOCH was another number right after a key file's key was written than it was before (passkey/ops.ts
 *   `pk/keep-brought`); the record under the key's id changed there only as that keep took it out again.
 * Both are kept by this browser (its storage; a cookie of the vault's host), and the opening is so of each.
 */
export const KEPT_CHANGED = "What this browser keeps changed while the key was being kept";
/**
 * What a keep ends with where its key was not kept by it: on the first road, where this keep wrote nothing; and on the
 * second where the key was written and taken out again (where it was not, or that could not be read, the sentence
 * ends otherwise: passkey/ops.ts `KEY_NOT_OUT`). IT SPEAKS OF THIS KEEP ONLY ("this time"): not of whether anything
 * was written, and not of a record another keep left under the same id. These words may be shown.
 */
export const KEPT_MEANWHILE = `${KEPT_CHANGED}, and the key was not kept this time. Try again.`;
export class KeptMeanwhile extends Error {
    constructor() {
        super(KEPT_MEANWHILE);
    }
}

/**
 * WHERE THE VAULT IS HANDED THE SECRET ITSELF, WHAT IT KEEPS IS SEALED FROM THAT SECRET (`keepGivenKey`,
 * `keepBroughtKey`). `membersOf`: from the record under the id, all that the record written goes on saying besides
 * its sealed data. `secret` is sealed anew, under the record's own key where it has one and under this origin's where
 * it has none (as `opened` reads it). Whatever sealed data was kept under the id is written over and is not asked
 * whether it opens: the key signs from this moment.
 *
 * THE RECORD IS WRITTEN ONLY WHERE THE ONE UNDER THE ID IS STILL THE ONE THE KEY WAS SEALED FOR. A sealing waits for
 * the browser, and no transaction waits with it: the record is read, the key is sealed, and THE WRITE'S OWN
 * TRANSACTION READS THE RECORD AGAIN (store.ts `changeRecord`). Still that one (none then and none now, or the same
 * sealing, by its nonce): written, with its members made from the record as it is AT THE WRITE, so that a name taken
 * off it meanwhile stays off (`dropBroughtKey`). Gone since, there only since, or sealed anew since: NOTHING IS
 * WRITTEN, and the keep fails (`KeptMeanwhile`). So a record that was removed while the key was being sealed (its
 * account was signed out: `forgetAccountKey`) is not written again; the same keep asked again begins from what is
 * there then.
 */
const keepSealed = async (id: string, secret: PrivateKey, membersOf: (there: Kept | undefined) => Omit<Kept, "iv" | "data">): Promise<void> => {
    const read = await store.getRecord<Kept>(id);
    const sealed = await seal(membersOf(read).key ?? (await originKey()), id, secret);
    const asRead = (now: Kept | undefined) => (read === undefined || now === undefined ? read === now : sameNonce(read.iv, now.iv));
    const written = await store.changeRecord<Kept>(id, (now) => (asRead(now) ? { put: { ...membersOf(now), ...sealed } } : undefined));
    if (!written) throw new KeptMeanwhile();
};

/** Keeps a key a caller handed in. Returns the name it is kept under. */
export const keepGivenKey = async (pem: string): Promise<string> => {
    const secret = parsePkcs8(pemBody(pem));
    try {
        const publicId = idOfPrivate(secret);
        const id = recordId(publicId);
        await keepSealed(id, secret, (there) => {
            // An account's own key that is already here under its vault keeps all its record says: whose it is, the
            // record's own key, its epoch.
            if (there?.account) return there;
            // (And a key the sign-in page brought in for an account, which the plugins hand in once they have checked
            // the name and the key, KEEPS THE ACCOUNTS IT NAMES: written over without them, no sign-out would reach it.)
            const broughtFor = broughtOf(there);
            return { id, ...(broughtFor.length ? { broughtFor } : {}) };
        });
        return publicId;
    } finally {
        secret.secret.fill(0);
    }
};

/** What was handed in to be kept is not a private key the vault keeps. IT SAYS NOTHING OF WHAT IT WAS: these words may be shown. */
export class NotAKey extends Error {
    constructor() {
        super("not a private key the vault keeps");
    }
}

/**
 * KEEPS A KEY A PERSON BROUGHT IN AT THE SIGN-IN PAGE FOR `account` (a key file), UNDER THAT ACCOUNT'S NAME, with the
 * account's epoch as it is now (gofractally/psibase#3409). Returns the name it is kept under.
 *
 * Why the name: every rule that forgets a key asks its record whose it is. Handed in by the plugins alone
 * (`keepGivenKey`), the pasted key named nobody, no sign-out reached it, and it signed the next login of the account
 * that had just signed out.
 *
 * A key that is here already keeps what it has and gains the name: one the plugins handed in before, one brought in
 * for another account (it then names both, and goes when either leaves), an account's own key derived from its
 * passkey (still that account's own, under the record's own key). Brought in again for the same account, the
 * account is named once, at the epoch it has now. Where the key is that very account's own already, nothing is
 * added: its record is forgotten by that name. IN EACH CASE THE KEY IS SEALED ANEW FROM THE ONE BROUGHT IN, and
 * written only where the record under its id is still the one it was sealed for (`keepSealed`).
 */
export const keepBroughtKey = async (account: string, pem: string, epoch: number): Promise<string> => {
    let secret: PrivateKey;
    try {
        secret = parsePkcs8(pemBody(pem));
    } catch {
        // (Whatever its readers said of the text, none of it goes on: the text is a private key's, or was meant as one.)
        throw new NotAKey();
    }
    try {
        const publicId = idOfPrivate(secret);
        const id = recordId(publicId);
        await keepSealed(id, secret, (there) => {
            const broughtFor = [...broughtOf(there).filter((b) => b.account !== account), { account, epoch }];
            // (The account's own record gains nothing. Another account's own record keeps all it says, its own key
            // too, and gains the name. Anything else says whom it was brought in for and is sealed under this origin's
            // key, as a key that is handed in is.)
            return there?.account === account ? there : there?.key ? { ...there, broughtFor } : { id, broughtFor };
        });
        return publicId;
    } finally {
        secret.secret.fill(0);
    }
};

/**
 * `account` comes off the key kept under `publicId` again: the plugins refused the account the key was brought in
 * for (the sign-in page asks, passkey/ops.ts `pk/drop-brought`). A record that then names nobody and is no
 * account's own is deleted: the person holds that key and nobody is signed in by it. Nothing is done where the key
 * is not kept or was not brought in for that account: a key that was handed in with no name is not this one's to
 * take.
 *
 * THE RECORD IS READ AND WRITTEN IN ONE TRANSACTION (store.ts `changeRecord`): what is written, or removed, is the
 * record as it is at that moment, and one that went before it is not written again.
 */
export const dropBroughtKey = async (account: string, publicId: string): Promise<void> => {
    await store.changeRecord<Kept>(recordId(publicId), (there) => {
        const named = broughtOf(there);
        if (!there || !named.some((b) => b.account === account)) return undefined;
        const broughtFor = named.filter((b) => b.account !== account);
        const { broughtFor: _was, ...rest } = there;
        if (broughtFor.length) return { put: { ...rest, broughtFor } };
        return there.account ? { put: rest } : { remove: true };
    });
};

export const forgetKey = async (publicKeyDer: Uint8Array): Promise<void> => {
    await store.deleteRecord(recordId(idOfPublic(publicKeyDer)));
};

/**
 * WHETHER A KEY RECORD IS BEHIND IN A PLACE WHOSE STORAGE IS KEPT APART (`signWithKept`), `partition` being the
 * accounts' present epochs there. It asks nothing of the store: it is the one test for the record the signing reads
 * and for the record its removal reads again.
 *
 * - AN ACCOUNT'S OWN SIGNING KEY KEPT BEFORE THE ACCOUNT WAS SIGNED OUT of this browser (its epoch is not the one the
 *   key was kept at, or cannot be read: `keptStands`): the passkey is what brings it back. A copy kept apart is one
 *   the page that signed the account out could not reach; in the vault's own storage that page deleted the key itself
 *   (enter/page.ts has the same rule). (One kept with no epoch is not judged here.)
 * - THE SAME OF A KEY THAT WAS BROUGHT IN FOR AN ACCOUNT at the sign-in page (`broughtFor`): once the epoch of ANY
 *   account it names is not the one it was brought in at, or cannot be read. The key is asked for again. (An entry
 *   with no epoch is behind: none is written so.)
 */
const behindHere = (kept: Kept | undefined, partition: Epochs): boolean =>
    !!kept &&
    ((!!kept.account && kept.epoch !== undefined && !keptStands(kept.epoch, partition[kept.account])) ||
        broughtOf(kept).some((b) => !keptStands(b.epoch, partition[b.account])));

/**
 * Signs a digest with the key kept for a public key. `transient`: a key the
 * caller handed in for the transaction it is making now (`import-key-
 * transient`); it comes with the request, signs, and is kept nowhere.
 */
export const signWithKept = async (
    publicKeyDer: Uint8Array,
    digest: Uint8Array,
    transient?: string,
    /** Where this is not the vault's own storage: the accounts' present epochs, for the grants kept here. */
    partition?: Epochs,
): Promise<Uint8Array> => {
    const publicId = idOfPublic(publicKeyDer);
    let secret: PrivateKey | undefined;
    try {
        if (transient !== undefined) {
            secret = parsePkcs8(pemBody(transient));
            if (idOfPrivate(secret) !== publicId) throw new VaultError("invalid-input", "that is not the key that was handed in");
        } else {
            let kept = await store.getRecord<Kept>(recordId(publicId));
            // A RECORD THAT IS BEHIND (`behindHere`) signs nothing and goes; asked where this is not the vault's own
            // storage. THE REMOVAL IS ONE TRANSACTION THAT READS THE RECORD AGAIN AND JUDGES IT AS IT IS THEN, by the
            // same test (store.ts `changeRecord`): one that was written anew under the id since the reading above is
            // judged by ITS stamp, and stays where it stands. THIS CALL IS ANSWERED BY THE RECORD IT READ all the same,
            // as where no key is kept: it reads no record a second time, and the next call finds the one that is there.
            if (partition && behindHere(kept, partition)) {
                await store.changeRecord<Kept>(recordId(publicId), (now) => (behindHere(now, partition) ? { remove: true } : undefined));
                kept = undefined;
            }
            // (The record says which vault: nothing is asked of the network to sign.)
            if (kept?.account && kept.chain && !kept.apart && (await lockedByHolder(kept.account, kept.chain)))
                throw new VaultError("locked", `${kept.account}'s vault is locked. Its passkey unlocks it.`, { account: kept.account });
            // A RECORD THAT IS NO KEY, OR OF A CURVE THIS BUILD DOES NOT KNOW, GIVES NOTHING (`opened`): what follows is
            // what follows where none is kept.
            secret = kept && (await opened(kept));
            if (!secret && partition) {
                // Under an app's pages, in a browser that keeps this
                // origin's storage apart: the account's signing key is in
                // the grant the vault's own page placed here, if it still
                // stands (enter/kept.ts).
                const grant = await grantSigning(publicId, partition);
                if (grant) {
                    secret = grant.signingKey;
                    grant.serviceSecret.fill(0);
                    grant.portable?.fill(0);
                    return signDigest(secret, digest);
                }
            }
            // (`partition`: the one who asked can have the visitor taken to
            // where the key is placed here, which is not this frame's to do.)
            // With a REQUEST of this frame for the vault's own page to
            // answer (enter/request.ts), so that the way there starts from
            // the page the visitor is on.
            if (!secret) {
                const request = partition ? await requestForNoKey() : undefined;
                throw new VaultError("no-key", `no key is kept for the public key ${publicId}`, {
                    publicKey: publicId,
                    ...(partition ? { partition: true, ...(request ? { request } : {}) } : {}),
                });
            }
        }
        return signDigest(secret, digest);
    } finally {
        secret?.secret.fill(0);
    }
};

/**
 * What the Supervisor's `host` service asks of the key store.
 *
 * BYTES TRAVEL AS BYTES: a digest, a public key, a signature, a sealed block, each is a Uint8Array in the request
 * and in the answer, and the number of a child key is a bigint. Which members those are, and of which sizes, is the
 * table of keystore-wire.ts (`KS_FIELDS`); they are read by its reader, which REFUSES text where bytes belong and
 * converts nothing. Text by nature stays text: names, labels, a PEM key, the signed statement.
 */
export type KeyStoreOp =
    | { op: "ks/sign"; digest: Uint8Array; publicKey: Uint8Array; transient?: string }
    /**
     * Which accounts' keys the vault's own page placed HERE for `app`, under
     * an app's pages in a browser that keeps this origin's storage apart
     * (`partition: true`): Supervisor's frame there, which is kept apart
     * from the sign-in pages too, learns from it who the app was entered
     * as. Where this is the vault's own storage: `partition: false` and no
     * accounts (Supervisor has its own record there). Names only, the one
     * placed last first, and when that was. Grants of several accounts stay
     * side by side: entering the app as another account drops nobody's, and
     * going back to one that is here places nothing anew, it is noted as
     * placed at that moment on the account's own signed word (enter/kept.ts
     * `enteredAs`). A grant goes when its epoch is behind or a newer one for
     * the same account takes its place.
     */
    | { op: "ks/held"; app: string }
    /**
     * `app`, whose pages this frame is under, is entered as an account NOW,
     * on the word of a STATEMENT signed with that account's own key (enter/
     * statement.ts), handed over by Supervisor's frame beside this one. It
     * is the statement an entering page hands the vault's frame there
     * (enter/frame.ts `enter/finish`), come another way: Supervisor's
     * switching page, in a window of its own, posts it to Supervisor's frame
     * under the app's page (gofractally/psibase#2390), so that the app's
     * page does not load again. Nothing of who brought it is believed. It is
     * checked exactly as there (enter/believed.ts: this partition's pending
     * request, the app, the time, the node's one-use word that it is the
     * last answer made, the grant's own signing key), and the pending
     * request is used up whatever comes of it. `believed: true`: the grant
     * of the account it names is now the one placed last (`ks/held`). Where
     * this is the vault's own storage there is nothing to tell.
     */
    | { op: "ks/entered"; app: string; statement: string }
    /**
     * AN APP'S DATA, SEALED AND OPENED HERE (session.ts, "an app's data,
     * sealed"): `data` in, the sealed bytes out, and back (bytes both ways).
     * The key is `app`'s own for `account` and never leaves this origin;
     * what is sealed is bound to the account, the app and `name`. WHICH APP
     * is the caller's word, and the caller is Supervisor's `host` alone
     * (answer.ts): it names the app FROM THE ORIGIN OF THE PAGE THAT ASKED,
     * never from what the page says. Under an app's pages (a browser that
     * keeps storage apart) this frame holds that one app's grant, and a
     * request that names another app is refused. Neither asks the person
     * anything: a vault that is locked answers `locked`.
     */
    | { op: "ks/seal"; account: string; app: string; name: string; data: Uint8Array }
    | { op: "ks/open"; account: string; app: string; name: string; sealed: Uint8Array }
    /**
     * A NEW ACCOUNT ARRIVES AT `app` from the vault's own page (gofractally/
     * psibase#2390): the page signed the account's sign-in for the app with
     * the account's own key and left it with the node for this app
     * (transit.ts `login`). It is taken, once, and given to Supervisor's
     * frame, which exchanges it for the session. `account`: whose it is, as
     * the vault's page wrote it beside it. Nothing if none waits. It is good
     * for one sign-in, to this app, for five minutes, and Supervisor's
     * origin is the only one this frame answers.
     */
    | { op: "ks/arrived"; app: string }
    /**
     * THE ACCOUNT'S KEY ROOTS AND ITS KEY IN AN APP (key-roots.ts; README, "Key roots"). NOTHING HERE ANSWERS A
     * PRIVATE KEY, of a root or of an app: the answers are public keys, a KDF's output for one sealed box, and
     * signatures. Bytes throughout. WHICH APP is the caller's word and the caller is Supervisor's `host` alone
     * (answer.ts): it names the app of the plugin that asked, as it loaded it, never from what a plugin says.
     * Nobody is asked anything: a locked vault answers `locked`; one whose passkey has not been used here since
     * the vault secret came from it, `locked` with `passkey: true`.
     *
     * WHERE: only where this frame works on the vault's own storage. NO GRANT CARRIES A ROOT OR AN APP'S KEY (the
     * published root and one app's private key give the root), so under an app's pages in a browser that keeps
     * this origin's storage apart there is nothing to do these with: `ks/roots`, `ks/app-decap` and `ks/app-sign`
     * answer `not-here` with `partition: true` there, whatever grant is kept.
     *
     * - `ks/roots`: the account's two PUBLIC roots, 65 bytes each, as `key-roots` holds them.
     * - `ks/app-public`: the public keys in `app` of ANY account, from roots the caller read from the directory.
     *   Public arithmetic, checked: no secret is used, so it is answered anywhere. `roots: null` is the directory's
     *   "no roots": refused with `no-roots`; no other key is ever answered in a root's place.
     * - `ks/app-decap`: for each one-time key of a box sealed to the account's key in `app`, the box's secret,
     *   bound to the item's `context` (the app's message type and schema version, at most 256 bytes).
     * - `ks/app-sign`: for each digest, a signature under the account's signing key in `app`, bound to `context`.
     * `expected`: the app's public key the caller derived from the chain's row; if this device's passkey makes
     * another (a second passkey), `expected-public-key-mismatch`. At most 256 items a call.
     */
    | { op: "ks/roots"; account: string }
    | { op: "ks/app-public"; account: string; app: string; roots: { enc: Uint8Array; sig: Uint8Array } | null }
    | { op: "ks/app-decap"; account: string; app: string; expected?: Uint8Array; key?: KeyRefSaid; items: { eph: Uint8Array; context: Uint8Array }[] }
    /**
     * EACH APP'S KEYS FROM ITS OWN EXTENSION OF THE MASTER (app-keys.ts; packages/user/KeyRoots/APP-KEYS-DESIGN.md).
     * As above: the caller is Supervisor's `host` alone and names the app by its own stamp; nothing answered is a
     * private key, an extension or the master; only where the vault's own storage is.
     *
     * - `ks/account-keys`: what the platform publishes for the account, once: its first-contact extended public key.
     * - `ks/app-pub`: the 33-byte public key of the account's plain key in `app` under `label`.
     * - `ks/app-xpub`: the 65-byte extended public key of the account's extended key in `app` under `label`.
     * - `ks/child-public`: a child's public key from ANY published extended key. Public arithmetic: no secret, anywhere.
     * - `ks/app-decap` with `key`: which of the account's keys in `app` the boxes were sealed to (session.ts
     *   `AppKeyRef`; none: the form before this one, the `enc` root's child).
     */
    | { op: "ks/account-keys"; account: string }
    /**
     * A NEW ACCOUNT'S TWO PUBLIC KEYS, while its vault here carries the mark of that making (store.ts `madeKeys`):
     * `owner` and `active`, each the SubjectPublicKeyInfo bytes the chain would hold, at sequence 0. Neither member
     * where no such vault is here: the account's own vault, none, or a frame's own storage under an app's pages.
     * Public keys only; no passkey is asked for and nothing is opened.
     */
    | { op: "ks/made-keys"; account: string }
    /**
     * THE ASK (ask.ts; the design's 6C), bytes throughout. `ks/key-ask`: the 49 bytes to put beside a message to `to`
     * in `app` (`firstContact`: `to`'s row, as the host read it; `nonce`: 16 fresh random bytes of the host's).
     * `ks/key-answer`: the vault's own key in `app` under `enc`, of `kind` (1 plain, 2 extended), sealed for the one
     * who asked: to put beside the person's own reply. `ks/key-answer-open`: what `from`'s answer says, or
     * `opened: false`. Every value in and out is public; nothing of the caller's is sealed or signed.
     */
    | { op: "ks/key-ask"; account: string; to: string; firstContact: Uint8Array; app: string; nonce: Uint8Array }
    | { op: "ks/key-answer"; account: string; app: string; kind: number; ask: Uint8Array }
    | { op: "ks/key-answer-open"; account: string; from: string; firstContact: Uint8Array; app: string; answer: Uint8Array }
    | { op: "ks/app-pub"; account: string; app: string; label: string }
    | { op: "ks/app-xpub"; account: string; app: string; label: string }
    | { op: "ks/child-public"; xpub: Uint8Array; child: bigint }
    | { op: "ks/app-sign"; account: string; app: string; expected?: Uint8Array; items: { digest: Uint8Array; context: Uint8Array }[] }
    /** Safety: the key that opens and seals is the account's in `app` for `hash` alone, so no other app and no other bytes read what a module sealed (README, "Sealed runs"). */
    | { op: "ks/sealed-run"; account: string; app: string; hash: Uint8Array; module?: Uint8Array; libraries?: Uint8Array[]; method: string; records: Uint8Array[]; args: Uint8Array }
    /** A key the caller holds, to be kept from now on. */
    /**
     * The app was logged out under whose pages this frame is: the grants kept there that carry the vault secret are
     * deleted. `account`, FOR THE DOCK ONLY: the person signed out of the dock as that account, and what this storage
     * keeps that signs as it goes too (its kept signing key, its grants): the passkey is what brings them back.
     * (The frame's page raises the account's epoch as it passes this on, frame.ts: copies kept elsewhere stop standing.)
     */
    | { op: "ks/left"; app: string; account?: string }
    | { op: "ks/import"; privateKey: string }
    | { op: "ks/delete"; publicKey: Uint8Array };

/** A key of the account's in an app, as a request names it: `child` is a number from 1 to 2^64 - 1, a bigint. */
export type KeyRefSaid = { kind: "plain"; label: string } | { kind: "child"; label: string; child: bigint } | { kind: "first-contact" };

/** Every member the table of keystore-wire.ts names in a request is a member of that request here: a name written wrongly there does not compile. */
type FieldsFit = {
    [Op in keyof typeof KS_FIELDS]: Op extends KeyStoreOp["op"]
        ? (typeof KS_FIELDS)[Op] extends { request: infer R }
            ? keyof R extends keyof Extract<KeyStoreOp, { op: Op }>
                ? true
                : `${Op}: the table names a member this request does not have`
            : true
        : `${Op}: the table names an operation the key store does not have`;
};
type MustBeTrue<T extends true> = T;
export type KeyStoreFieldsFit = MustBeTrue<FieldsFit[keyof FieldsFit]>;

/** The settings key comes from the passkey, and this vault has not been opened with it since that was so. */
const noPortable = (account: string) =>
    new VaultError("locked", `the passkey of ${account} has to be used once in this browser before its settings key can be made`, { account, passkey: true });

/**
 * The key `app`'s data of `account` is sealed under: made here, used here and wiped by the caller; it is handed to
 * nobody. From P, the vault secret from the passkey (session.ts `settingsKeyOf`).
 */
const appKey = async (account: string, app: string, direct: boolean, epochs: Epochs): Promise<Uint8Array> => {
    appOf(app);
    const chain = await chainId();
    if (direct) {
        // (Of the account's OWN vault, as everything that makes a key for an app: store.ts `recallOwn`.)
        const v = await store.recallOwn(store.vaultId(bytesToHex(chain), account));
        if (!v) throw new VaultError("locked", "the vault is locked", { account });
        const key = await settingsKeyOf(account, app, v).finally(() => v.fill(0));
        if (!key) throw noPortable(account);
        return key;
    }
    const grant = await grantOf(bytesToHex(chain), account, epochs);
    grant?.signingKey.secret.fill(0);
    grant?.serviceSecret.fill(0);
    grant?.portable?.fill(0);
    if (!grant || grant.app !== app) {
        grant?.settingsKey.fill(0);
        // UNDER THE DOCK'S PAGES every app is used (an app's page is a frame of the dock's, and asks through it), and
        // the dock's grant carries P for exactly that (`vaultForRoots`: an app's keys are made from it there). The
        // app's settings key is made from the same P, as the vault's own storage makes it: the same key, to the byte.
        // Under any other app's pages the frame holds that ONE app's grant, with no P in it: another app's data is
        // not that place's to seal or open.
        const p = await vaultSecretKept(bytesToHex(chain), account, epochs, chainKeyOf).catch(() => undefined);
        if (!p) throw new VaultError("no-key", "no key of this account is kept under this app's pages in this browser", { partition: true });
        const held = Portable.from(p);
        p.fill(0);
        const key = await settingsKeyOf(account, app, held).finally(() => held.fill(0));
        if (!key) throw noPortable(account);
        return key;
    }
    // (A grant made while P was not in the vault carries no settings key: 32 zero bytes. enter/make-grant.ts.)
    if (grant.settingsKey.every((b) => b === 0)) throw noPortable(account);
    return grant.settingsKey;
};

/** How long the chain's word on an account's signing key is taken as its present one: a minute. */
const CHAIN_KEY_MS = 60_000;
const chainKeys = new Map<string, { id: string | undefined; at: number }>();
/**
 * The account's present signing key, by the name of its public key, as the chain says it (read through this host,
 * cli-login/chain-record.ts; asked again after a minute). It throws where the chain cannot be asked.
 */
const chainKeyOf = async (account: string): Promise<string | undefined> => {
    const known = chainKeys.get(account);
    if (known && Date.now() - known.at < CHAIN_KEY_MS) return known.id;
    const record = await readRecord(account);
    const id = record ? keyId(record.active.key) : undefined;
    chainKeys.set(account, { id, at: Date.now() });
    return id;
};

/**
 * What the account's key roots and its keys in every app are made from, for the functions of session.ts that take a
 * vault: V of `account`'s own vault where the vault's own storage is (store.ts `recallOwn`: of a vault that carries
 * the mark of a new account's making, nothing); under the DOCK's pages in a browser that keeps
 * that storage apart, P ITSELF from the dock's grant (enter/grant.ts, version 2; enter/kept.ts `vaultSecretKept`
 * says when that grant stands). Under any other app's pages there is nothing to make one from. The caller wipes it.
 */
const vaultForRoots = async (account: string, direct: boolean, epochs: Epochs): Promise<Uint8Array> => {
    if (accountNumber(account) === 0n) throw new VaultError("invalid-input", "the account is not named");
    if (!direct) {
        const apart = (why: string) => new VaultError("not-here", why, { account, partition: true });
        let p: Uint8Array | undefined;
        const chain = bytesToHex(await chainId());
        // The dock's grant is here and has no P in it (placed before one was carried, or from a vault P was not in):
        // said as that, so that whoever asked can tell the person the one thing that mends it (the dock entered again).
        if (await dockGrantWithoutSecret(chain, account, epochs))
            throw new VaultError("no-secret", "the keys placed for this page are from before the account's key roots could be used here: sign out of it and sign in again", { account, partition: true });
        try {
            p = await vaultSecretKept(chain, account, epochs, chainKeyOf);
        } catch {
            throw apart("the account's present signing key could not be read from the chain, and the account's key roots are not used until it is");
        }
        // (No other grant carries a root, an app's key or what makes one.)
        if (!p) throw apart("the account's key roots are used only where the vault's own storage is, which this browser keeps apart from this page");
        const held = Portable.from(p);
        p.fill(0);
        return held;
    }
    const v = await store.recallOwn(store.vaultId(bytesToHex(await chainId()), account));
    if (!v) throw new VaultError("locked", "the vault is locked", { account });
    return v;
};

/** The table of keystore-wire.ts: which member of which request is bytes, and of which sizes. */
const F = KS_FIELDS;
/** What keystore-wire.ts refuses of a request (text where bytes belong, another size) is the caller's input, said as that. */
const strictly = <T>(read: () => T): T => {
    try {
        return read();
    } catch (e) {
        throw e instanceof WireRefusal ? new VaultError("invalid-input", e.message) : e;
    }
};
/**
 * A member that is bytes, AS BYTES: a new array of exactly its size, held to the size the table says. Text is
 * refused in words and never converted (no hex is read at this door); so is an ArrayBuffer, and whatever else is no
 * Uint8Array.
 */
export const bytesOf = (field: BytesField, value: unknown): Uint8Array => strictly(() => bytesAs(field, value));
const contextOf = (field: BytesField, value: unknown): Uint8Array => {
    const context = bytesOf(field, value);
    if (context.length > MAX_CONTEXT) throw new VaultError("invalid-input", `a context is at most ${MAX_CONTEXT} bytes`);
    return context;
};
const itemsOf = <T>(items: unknown, each: (item: Record<string, unknown>) => T): T[] => {
    if (!Array.isArray(items) || items.length === 0 || items.length > MAX_APP_ITEMS) throw new VaultError("invalid-input", `1 to ${MAX_APP_ITEMS} items at once`);
    return items.map((item) => each((item ?? {}) as Record<string, unknown>));
};
/**
 * AN APP IS AN ACCOUNT'S NAME AND NOTHING ELSE, checked before the vault is opened by every operation that takes
 * one. So no key is ever derived for a label that is not an app: the platform's own labels (`psibase/...`, the
 * coordinator's among them) are no account's name and can never be asked for here.
 */
const appOf = (value: unknown): string => {
    if (!isAppName(value) || accountNumber(value) === 0n) throw new VaultError("invalid-input", "the app is not an account's name");
    return value;
};
const labelOf = (value: unknown): string => {
    if (!isLabel(value)) throw new VaultError("invalid-input", `a label is 1 to ${MAX_LABEL} of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit`);
    return value;
};
/** A child's selector: a number from 1 to 2^64 - 1, as a bigint. Its decimal text and a plain number are refused in words. */
const selectorOf = (value: unknown): bigint => strictly(() => childOf(value));
const keyRefOf = (value: unknown): AppKeyRef => {
    if (value === undefined) return { kind: "root" };
    const said = (value ?? {}) as Record<string, unknown>;
    switch (said.kind) {
        case "plain":
            return { kind: "plain", label: labelOf(said.label) };
        case "child":
            return { kind: "child", label: labelOf(said.label), child: selectorOf(said.child) };
        case "first-contact":
            return { kind: "first-contact" };
        default:
            throw new VaultError("invalid-input", "a key is the app's plain key, a child of its extended key, or its first-contact key");
    }
};
/** What key-roots.ts refuses is the caller's input (a point that is not one), said as that. */
const asVault = (e: unknown): never => {
    if (e instanceof VaultError) throw e;
    if (e instanceof KeyRootError) throw new VaultError("invalid-input", e.message, { reason: e.code });
    throw e;
};

export const keyStoreOp = async (request: KeyStoreOp, epochs: Epochs = {}): Promise<unknown> => {
    // Whether this is the vault's own storage, or a frame's own under an app's pages (place.ts).
    const direct = await store.seesOwnPage();
    // (Under an app's pages: whatever is kept here and no longer stands goes now, whatever is asked.)
    // A STORE THAT FAILS THERE ENDS THE REQUEST, BUT FOR ONE: THE DOCK'S SIGN-OUT AS AN ACCOUNT (enter/dock.ts
    // `leftDockAs`, the rule the frame's page raises the account's epoch by before this worker is told: frame.ts).
    // WHERE THE BROWSER KEPT THAT RAISE the account's own grant is then among what no longer stands, and the store may
    // fail right at it; where it did not, that grant stands here as it did and goes by the sign-out's own road
    // (`signedOutHere`). That sign-out takes its road all the same (`ks/left`, below), and fails with this failure,
    // the first, once its road ended.
    const failures: unknown[] = [];
    if (!direct)
        await dropFallen(epochs).catch((e: unknown) => {
            if (!leftDockAs(request)) throw e;
            failures.push(e);
        });
    switch (request.op) {
        case "ks/sign": {
            // (Read and held to their sizes before any key is looked up.)
            const digest = bytesOf(F["ks/sign"].request.digest, request.digest);
            const publicKey = bytesOf(F["ks/sign"].request.publicKey, request.publicKey);
            return { signature: await signWithKept(publicKey, digest, request.transient, direct ? undefined : epochs) };
        }
        case "ks/held": {
            if (direct) return { partition: false, accounts: [], at: 0 };
            const held = await heldFor(String(request.app), epochs);
            // `accounts`: the one whose keys were placed last is first; `at`: when that was.
            return { partition: true, accounts: held.map((h) => h.account), at: held[0]?.at ?? 0 };
        }
        case "ks/left": {
            // The app's own "Log out" under its pages: what is kept there that carries the vault secret goes (enter/kept.ts).
            const app = appOf(request.app);
            dropRunner();
            // THE PERSON SIGNED OUT OF THE DOCK as `account`: nobody gets back in as it from this browser without its
            // passkey. Its signing key kept here goes, and every grant kept here for it, and its vault here is
            // locked; and the dock's grants that carry the vault secret go as at its Log out that names nobody
            // (`leftDockHere`, THE ONE ROAD OF THIS SIGN-OUT: the frame's page takes it too, where this worker
            // failed). Another account's key and vault are not touched, and another app's "Log out" forgets nothing:
            // it leaves that app, not the person. THE NODE IS ASKED NOTHING HERE: the frame's page asked it to end
            // what is in transit at this host before this worker was told (frame.ts).
            // (Under an app's pages, what no longer stands goes before this, as before every request: `dropFallen`
            // above, the account's own grant among it where the browser kept the raise of its epoch. A STORE THAT
            // FAILS THERE DOES NOT KEEP THIS SIGN-OUT FROM ITS ROAD: each part of it is tried all the same, and the
            // request then fails with the first failure of them all, that one. The node is asked by then.)
            // (WHETHER IT IS THAT SIGN-OUT: the dock's, with AN ACCOUNT'S NAME by the one shared rule for one
            // (`leftDockAs`; shared-ui account-form.ts). Not an app's name, which was asked here: an account's name
            // may begin with a digit, and such an account's key was never forgotten.)
            if (leftDockAs(request)) {
                const dropped = await leftDockHere(request.account).catch((e: unknown) => void failures.push(e));
                if (failures.length) throw failures[0];
                return { dropped, forgot: request.account };
            }
            const account = request.account;
            const dropped = direct ? 0 : await dropSecretGrants(app);
            if (account === undefined || app !== DOCK_APP) return { dropped };
            // (The dock's Log out that names what is no account's name: done as one that names nobody, and refused.)
            throw new VaultError("invalid-input", "the account is not an account's name");
        }
        case "ks/entered": {
            if (direct) return { believed: false, partition: false };
            const value = typeof request.statement === "string" ? request.statement : "";
            const pending = await pendingRequest();
            if (!pending || !isStatement(value)) return { believed: false, partition: true };
            const ok = await believed(String(request.app), pending, value, epochs).catch(() => false);
            // One use, believed or not: the next round makes a request of its own.
            await dropPending();
            return { believed: ok, partition: true };
        }
        case "ks/arrived": {
            // (An app's, by the app's name: never the supervisor's own, whatever is asked.)
            if (!isAppName(request.app)) return {};
            const waiting = await takeFor("login", request.app);
            const dot = waiting?.indexOf(".") ?? -1;
            if (!waiting || dot < 1) return {};
            const account = waiting.slice(0, dot);
            // The passkey's guest login for the supervisor, left with it: taken with it, and only for the same account.
            // WITH THE ID OF WHAT OPENED THE ACCOUNT AND WHICH KIND OF ID IT IS (`byKey`: it stands in for a passkey's,
            // the account's secret key was typed). A text of any other shape is refused whole: passkey/own-login.ts.
            return { account, login: waiting.slice(dot + 1), ...readOwnLogin(await takeOwnLogin(), account) };
        }
        case "ks/seal":
        case "ks/open": {
            const account = String(request.account);
            const app = appOf(request.app);
            // (Read as bytes, then held to the name's rule and to the most that is sealed or opened at once, BEFORE THE
            // APP'S KEY IS MADE: what is refused for its name or its size has no key made for it, and the vault is not
            // read for it. session.ts `checkToSeal`, `checkToOpen`.)
            const bytes = request.op === "ks/seal" ? bytesOf(F["ks/seal"].request.data, request.data) : bytesOf(F["ks/open"].request.sealed, request.sealed);
            if (request.op === "ks/seal") checkToSeal(request.name, bytes);
            else checkToOpen(request.name, bytes);
            const key = await appKey(account, app, direct, epochs);
            try {
                if (request.op === "ks/seal") return { sealed: await sealBytes(key, account, app, request.name, bytes) };
                return { data: await openBytes(key, account, app, request.name, bytes) };
            } catch (e) {
                throw e instanceof VaultError ? e : new VaultError("invalid-input", e instanceof Error ? e.message : "not sealed data");
            } finally {
                key.fill(0);
            }
        }
        case "ks/roots": {
            const account = String(request.account);
            const v = await vaultForRoots(account, direct, epochs);
            const roots = await rootsOf(account, v).finally(() => v.fill(0));
            if (!roots) throw noPortable(account);
            return { enc: roots.enc, sig: roots.sig };
        }
        case "ks/app-public": {
            appOf(request.app);
            if (accountNumber(String(request.account)) === 0n) throw new VaultError("invalid-input", "the account is not named");
            // The directory's "no roots". NOTHING ELSE IS A ROOT: not the account's signing key, not a key of the caller's.
            if (request.roots === null || request.roots === undefined) throw new VaultError("no-roots", `${String(request.account)} has published no key roots: nothing can be sealed to it`, { account: String(request.account) });
            // (Both read as bytes of their size before either is used.)
            const fields = F["ks/app-public"].request.roots.of;
            const enc = bytesOf(fields.enc, request.roots.enc);
            const sig = bytesOf(fields.sig, request.roots.sig);
            try {
                const app = appNumber(request.app);
                return { enc: appPublic(decodeXpub(enc), app), sig: appPublic(decodeXpub(sig), app) };
            } catch (e) {
                return asVault(e);
            }
        }
        case "ks/app-decap":
        case "ks/app-sign": {
            const account = String(request.account);
            const app = appOf(request.app);
            const expected = request.expected === undefined ? undefined : bytesOf(F[request.op].request.expected, request.expected);
            // (Read and bounded before the vault is opened.)
            const box = F["ks/app-decap"].request.items.of.of;
            const signed = F["ks/app-sign"].request.items.of.of;
            const decap = request.op === "ks/app-decap" ? itemsOf(request.items, (item) => ({ eph: bytesOf(box.eph, item.eph), context: contextOf(box.context, item.context) })) : undefined;
            const sign = request.op === "ks/app-sign" ? itemsOf(request.items, (item) => ({ digest: bytesOf(signed.digest, item.digest), context: contextOf(signed.context, item.context) })) : undefined;
            const key = decap ? keyRefOf(request.op === "ks/app-decap" ? request.key : undefined) : undefined;
            const v = await vaultForRoots(account, direct, epochs);
            try {
                const out = decap ? await appDecap(account, app, v, decap, expected, key) : await appSign(account, app, v, sign!, expected);
                if (!out) throw noPortable(account);
                return decap ? { secrets: out } : { signatures: out };
            } catch (e) {
                return asVault(e);
            } finally {
                v.fill(0);
            }
        }
        case "ks/sealed-run": {
            const account = String(request.account);
            const app = appOf(request.app);
            const asked = sealedRunAsked(request);
            await moduleIsTheOneNamed(asked);
            const v = await vaultForRoots(account, direct, epochs).catch((e: unknown) => {
                if (e instanceof VaultError && e.code === "locked") dropRunner();
                throw e;
            });
            try {
                await prepareModule(bytesToHex(asked.hash), asked.module, await librariesOffered(asked));
                const out = await withSealedRunKey(account, app, v, asked.hash, (key) => sealedRun(key, asked));
                if (!out) throw noPortable(account);
                return out;
            } finally {
                v.fill(0);
            }
        }
        case "ks/account-keys": {
            const account = String(request.account);
            const v = await vaultForRoots(account, direct, epochs);
            const keys = await accountKeysOf(account, v).finally(() => v.fill(0));
            if (!keys) throw noPortable(account);
            return { firstContact: keys.firstContact };
        }
        case "ks/made-keys": {
            // (The vault's own storage only: a frame's own storage under an app's pages holds no vault.)
            const keys = direct ? await store.madeKeys(store.vaultId(bytesToHex(await chainId()), String(request.account))) : undefined;
            return keys ? { owner: keys.owner, active: keys.active } : {};
        }
        case "ks/key-ask":
        case "ks/key-answer":
        case "ks/key-answer-open": {
            const account = String(request.account);
            const app = appOf(request.app);
            // (Read and bounded before the vault is opened.)
            const other = request.op === "ks/key-ask" ? request.to : request.op === "ks/key-answer-open" ? request.from : undefined;
            if (request.op !== "ks/key-answer" && (typeof other !== "string" || accountNumber(other) === 0n)) throw new VaultError("invalid-input", "the other account is not named");
            const first = request.op === "ks/key-answer" ? undefined : bytesOf(F[request.op].request.firstContact, request.firstContact);
            const nonce = request.op === "ks/key-ask" ? bytesOf(F["ks/key-ask"].request.nonce, request.nonce) : undefined;
            const asked = request.op === "ks/key-answer" ? bytesOf(F["ks/key-answer"].request.ask, request.ask) : undefined;
            if (request.op === "ks/key-answer" && request.kind !== 1 && request.kind !== 2) throw new VaultError("invalid-input", "a key is plain (1) or extended (2)");
            // (66 or 98 bytes: the table says so, and the reader holds it.)
            const answered = request.op === "ks/key-answer-open" ? bytesOf(F["ks/key-answer-open"].request.answer, request.answer) : undefined;
            const v = await vaultForRoots(account, direct, epochs);
            try {
                if (request.op === "ks/key-ask") {
                    const out = await keyAskOf(account, v, other as string, first!, app, nonce!);
                    if (!out) throw noPortable(account);
                    return { ask: out };
                }
                if (request.op === "ks/key-answer") {
                    const out = await keyAnswerOf(account, v, app, request.kind as 1 | 2, asked!);
                    if (!out) throw noPortable(account);
                    return { answer: out };
                }
                const out = await keyAnswerOpenedOf(account, v, other as string, first!, app, answered!);
                if (out === undefined) throw noPortable(account);
                return out ? { opened: true, kind: out.kind, key: out.key } : { opened: false };
            } catch (e) {
                return asVault(e);
            } finally {
                v.fill(0);
            }
        }
        case "ks/app-pub":
        case "ks/app-xpub": {
            const account = String(request.account);
            const app = appOf(request.app);
            // (Read and bounded before the vault is opened.)
            const label = labelOf(request.label);
            const v = await vaultForRoots(account, direct, epochs);
            try {
                const out = request.op === "ks/app-pub" ? await appPubOf(account, app, v, label) : await appXpubOf(account, app, v, label);
                if (!out) throw noPortable(account);
                return { key: out };
            } catch (e) {
                return asVault(e);
            } finally {
                v.fill(0);
            }
        }
        case "ks/child-public": {
            // (Both read before either is used.)
            const xpub = bytesOf(F["ks/child-public"].request.xpub, request.xpub);
            const child = selectorOf(request.child);
            try {
                return { key: childPublic(decodeXpub(xpub), child) };
            } catch (e) {
                return asVault(e);
            }
        }
        case "ks/import":
            return { publicKey: await keepGivenKey(request.privateKey) };
        case "ks/delete":
            await forgetKey(bytesOf(F["ks/delete"].request.publicKey, request.publicKey));
            return {};
        default:
            throw new VaultError("invalid-input", "unknown operation");
    }
};
