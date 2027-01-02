// What the vault does with a passkey for Supervisor's sign-in page
// (gofractally/psibase#2334, section 8; the requests are in wire.ts).
//
// Each request names a handle: what a passkey unlocked, kept here (held.ts).
// The root is read from it, used for the one thing asked, and wiped. What
// goes back is a public key, a signature, ciphertext or a yes: never a
// private key. The account's active key, which signs its transactions, is
// put in the vault's key store from here (`adopt`).
//
// THE ONE THING THAT IS CARRIED TO THIS FRAME FROM THE VAULT'S OWN PAGE
// besides what a passkey unlocked (gofractally/psibase#3252): the account's
// active key, sealed to a request this frame made for that account
// (`pk/key-begin`, `sealKeyForSignIn`, `pk/key-finish`). The sign-in page
// passes the request and the sealed text on, and can open neither. The
// request waits here until the visitor is back: it is used up by what was
// sealed to it (`pk/key-finish`), and dropped where nothing was
// (`pk/key-drop`) or the account is signed out (`pk/forget-account`).
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { KEPT_CHANGED, KEY_REQUEST, KeptMeanwhile, NotAKey, dropBroughtKey, keepAccountKey, keepBroughtKey, keepsAccountKey, keptKeysThen, keptStands, signAsAccount, signedOutHere, signingKeyForGrant, stillKeptFor } from "../keystore";
import { idOf, openWith } from "../session";
import { noteEntered } from "../enter/again";
import { noteChosen } from "../enter/chosen";
import { epochs, madeWhereNone, presentEpoch, raiseEpoch } from "../enter/epoch";
import { digestOf, encodeStatement, statedBytes, transitOf } from "../enter/statement";
import {
    CARRIED_KEY,
    type Request,
    decodeCarriedKey,
    decodeRequest,
    encodeCarriedKey,
    encodeRequest,
    newRequestKey,
    openWith as openWith_,
    saysHeld,
    sealFor,
} from "../enter/transport";
import { type ChainRecord, type Failed, readEnded } from "../cli-login/chain-record";
import { type Begun, LockedMeanwhile, type TerminalRecord, type VaultRecord, deleteRecord, getRecord, holdsRestore, load, locksOf, putRecord, recall, seesOwnPage, terminalNoteId } from "../store";
import { endInTransit, peekOtk, put as put_, take as take_ } from "../transit";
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
    publicKeyDer,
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
import { mayTakeHeld, whoseIs } from "./whose";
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

/** The account's two public keys under what `kept` holds, each as the chain holds a key: its SubjectPublicKeyInfo bytes. */
export const publicKeyBytes = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): { owner: Uint8Array; active: Uint8Array } => {
    const n = numberOf(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, ownerSeq);
    const active = activeSecret(kept.chainId, kept.root, n, ownerSeq, activeSeq);
    try {
        return { owner: publicKeyDer(owner), active: publicKeyDer(active) };
    } finally {
        owner.fill(0);
        active.fill(0);
    }
};

/** The account's two public keys under what `kept` holds. */
export const publicKeys = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): { owner: KeySpec; active: KeySpec } => {
    const { owner, active } = publicKeyBytes(kept, account, ownerSeq, activeSeq);
    return {
        owner: { key: bytesToHex(owner), seq: ownerSeq.toString() },
        active: { key: bytesToHex(active), seq: activeSeq.toString() },
    };
};

/**
 * WHETHER WHAT IS HELD WAS OPENED BY THE ACCOUNT'S SECRET KEY, TYPED IN A PASSKEY'S PLACE, and not by a passkey: its
 * id is then what stands in for a passkey's, which is made of the typed key itself (secret-key.ts `standInId`), and
 * no passkey's id is that. SAID WHERE THE KEY STILL WAS (passkey.ts `unlockWith`: a secret key holds the network's
 * seed, and the root is one way from it, so nothing that holds the root can work it out again), kept with the root
 * (held.ts), and read here and nowhere else. (A passkey that gives no secret and was used with its password holds a
 * seed that was typed too, under the passkey's own id: a passkey.)
 */
export const openedByKey = (kept: Pick<Unlocked, "byKey">): boolean => kept.byKey === true;

export const describe = (handle: string, kept: Held): Described => ({
    handle,
    chainId: bytesToHex(kept.chainId),
    guestPublicKey: kept.guest.publicKey,
    credentialId: kept.credentialId,
    byKey: openedByKey(kept),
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
 * WHAT AN UNLOCK READ WHERE IT BEGAN, and holds itself to until it has ended (gofractally/psibase#3462). What the
 * store holds every write to the vault's record to (store.ts `Begun`): a lock made IN THIS STORAGE moves it. AND THE
 * ACCOUNT'S EPOCH THEN (enter/epoch.ts), which is what a sign-out moves that does not reach this storage: both
 * sign-outs run in a frame of the vault, and where the browser keeps that frame's storage apart from this document's
 * they lock no vault and take away no key here (keystore.ts `signedOutHere`). The epoch is the one thing that
 * crosses, and it is what the vault judges a kept key by already (`keptStands`).
 */
export interface UnlockBegun extends Begun {
    /** The account's epoch as this document read it where the unlock began. None: it had none then. */
    epoch: number | undefined;
}

/**
 * WHETHER THE ACCOUNT WAS SIGNED OUT OF THIS BROWSER SINCE THE UNLOCK BEGAN, as far as its epoch says: the epoch is
 * not the one read then. (One that was there and cannot be read now counts as moved: missing is behind, as for a kept
 * key. One that was not there and is EVEN now did not move: it was begun meanwhile, `presentEpoch`, and no raise
 * came since, for a raise leaves an odd one whatever it found. enter/epoch.ts `madeWhereNone`.)
 *
 * ASKED right before the vault is opened or made and right after (`openVaultWith`), and before the account's signing
 * key is kept and right after (`keepActiveKey`). NOTHING IS ATOMIC ACROSS A COOKIE AND A DATABASE: the ask after a
 * write is what closes the moment between the ask before it and the write.
 *
 * IT ONLY READS, and so does the reading where an unlock begins: a page's address alone leaves no cookie for the name
 * in it, and no reading puts back a number that a sign-out is raising in that moment.
 */
const signedOutSince = (account: string, begun: UnlockBegun): boolean => {
    const now = epochs()[account];
    return now !== begun.epoch && !(begun.epoch === undefined && madeWhereNone(now));
};

/**
 * THE ACCOUNT WAS SIGNED OUT SINCE THIS UNLOCK BEGAN, AND THE UNLOCK HAS OPENED, MADE OR KEPT SOMETHING HERE: this
 * place is left as that sign-out leaves a place it reaches (keystore.ts `signedOutHere`: the account's keys and
 * grants here go, and its vault here is locked, by the sign-out's own lock), and the unlock gives up with the
 * sentence a lock in this storage has (store.ts `LockedMeanwhile`).
 *
 * A VAULT THAT WAS JUST MADE IS NOT TAKEN BACK (nothing takes a vault's record away): it stays, locked, with the one
 * wrapper of the passkey that made it, and that passkey opens it.
 *
 * THE PERSON READS WHY THE UNLOCK GAVE UP WHATEVER BECAME OF THE THREE: each is tried whatever became of the others
 * (`signedOutHere`), and a store that fails at one of them does not put its own words in the sentence's place. A key
 * that could not be taken away then still lies here, and does not stand: its stamp is the epoch the unlock read
 * where it began (`keepActiveKey`), which the sign-out has moved past.
 */
const givesUpSignedOut = async (account: string): Promise<never> => {
    await signedOutHere(account).catch((e: unknown) => console.warn(`vault: ${account} was signed out while its vault was being opened, and not all of it could be closed here:`, e));
    throw new LockedMeanwhile();
};

/**
 * THE SAME FOR A KEEP THAT HAS NO UNLOCK BEHIND IT (`pk/keep-brought`, `keepCarriedKey`), where the account's epoch
 * moved between the keep's look at it and its write: this place is left as that sign-out leaves a place it reaches
 * (keystore.ts `signedOutHere`), each part tried whatever became of the others. A store that fails here does not put
 * its own words in the keep's answer, and what is warned of names the account and no key.
 *
 * IT ANSWERS WHAT BECAME OF THE KEY'S RECORD (`KeyThen`), for the keep to say what is so:
 * - `taken-out`: all of it was closed; or a part failed, and the record under the key's id, read after the close
 *   ended (keystore.ts `stillKeptFor`), is there for the account no longer.
 * - `still-kept`: a part failed, and that read finds the record there for the account.
 * - `not-known`: a part failed, and that read failed too; or a part failed and no key was named (`publicId`: the
 *   key that was brought in; a carried key's keep names none and tells nobody a sentence of the vault's).
 *
 * THE READ'S FAILURE IS WARNED OF TOO, after the close's and as the close's is: it is in no sentence, and the console
 * is where `not-known` has its reason. It names the account and no key.
 *
 * A KEY THAT COULD NOT BE TAKEN AWAY THEN STILL LIES HERE with the stamp it was written with (a brought key's: the
 * epoch read before its keep; a carried key's: the epoch it was kept at in the vault's own storage). WHAT THE KEY
 * STORE DOES WITH IT AT A REQUEST TO SIGN DEPENDS ON WHOSE STORAGE THIS IS (keystore.ts `ks/sign`, `signWithKept`):
 * - IN A FRAME WHOSE STORAGE IS KEPT APART the key store is handed the accounts' epochs with the request and asks
 *   the record's stamp of them: where the account's epoch is not the stamp's very number, above it or under it, or
 *   cannot be read, the record is deleted and nothing is signed with it.
 * - IN THE VAULT'S OWN STORAGE (a frame that shares it) no stamp is asked at a request to sign: THE RECORD SIGNS BY
 *   ITS PUBLIC KEY UNTIL A PAGE OF THE VAULT STARTS, which takes away each record whose stamp no longer stands
 *   (keystore.ts `forgetStaleKeys`). An account's own key signs nothing there meanwhile where a vault of the account
 *   lies beside it and is locked; that lock is tried here whatever became of the key (`signedOutHere`).
 */
const closedAsSignedOut = async (account: string, publicId?: string): Promise<KeyThen> => {
    const closed = await signedOutHere(account).then(
        () => true,
        (e: unknown) => {
            console.warn(`vault: ${account} was signed out while a key was being kept for it, and not all of it could be closed here:`, e);
            return false;
        },
    );
    if (closed) return "taken-out";
    if (publicId === undefined) return "not-known";
    return stillKeptFor(account, publicId).then(
        (still) => (still ? "still-kept" : "taken-out"),
        (e: unknown) => {
            console.warn(`vault: it could not be read whether the key that was being kept for ${account} is still kept here:`, e);
            return "not-known";
        },
    );
};
/** What became of a key's record where its keep was closed as a sign-out closes a place (`closedAsSignedOut`). */
type KeyThen = "taken-out" | "still-kept" | "not-known";

/**
 * THE EPOCH AN UNLOCK STAMPS WHAT IT LEAVES HERE WITH: the account's signing key it keeps (`keepActiveKey`) and the
 * opening of the account's vault (`openVaultWith`; gofractally/psibase#3475). ONE RULE FOR BOTH, and both are judged by
 * the one question (keystore.ts `keptStands`).
 *
 * THE EPOCH READ WHERE THE UNLOCK BEGAN, NEVER ONE READ HERE: a raise that lands between an ask and the write after it
 * leaves a stamp that does not stand, whatever else becomes of the write. WHERE THE ACCOUNT HAD NONE THEN, the epoch it
 * was begun at since: the one the cookie has here where that is even, and the even number under it where it is odd.
 * (An odd one is a raise's, and a raise leaves the epoch above what it found: enter/epoch.ts `raiseEpoch`. The stamp
 * under it does not stand either.)
 *
 * THE COOKIE IS WRITTEN HERE, where a key is kept or an opening is written, and not where the unlock began: begun at
 * the clock where the account has none, and read back (`presentEpoch`). Only once a passkey opened or made the
 * account's vault or made its key: a page's address alone leaves no cookie for the name in it, nor does a passkey
 * that opened nothing (store.ts `Opens.stamp`).
 *
 * A BROWSER THAT DOES NOT KEEP THE COOKIE HAS NO EPOCH TO STAMP WITH: the answer is none. NO OPENING OF A VAULT IS
 * WRITTEN THEN (`openVaultWith` refuses, in words: `notKept`). A key is still kept with no stamp, and does not stand
 * at the next page's start (the vault's own page hands no such key on: enter/page.ts).
 */
const stampOf = (account: string, begun: UnlockBegun): number | undefined => {
    let now: number;
    try {
        now = presentEpoch(account);
    } catch {
        return undefined;
    }
    return begun.epoch ?? (madeWhereNone(now) ? now : now - 1);
};

/**
 * WHAT A PERSON IS TOLD WHERE THIS BROWSER DID NOT KEEP WHAT THE VAULT WROTE OF THE ACCOUNT (its epoch, a cookie:
 * enter/epoch.ts), and what follows from that as each case has it: a sign-out that did not reach the copies kept under
 * other pages, a key file's key that was not kept, a vault that was not opened. ONE PLACE, so that the same thing is
 * not said in two ways.
 */
const notKept = (account: string, then: string) => `This browser did not keep what the vault has to remember about ${account}${then}`;
/**
 * The same, for what was therefore not left here: `what` names it and what did not happen to it. An unlock's sentence
 * ends with this. A key file's keep says one thing more after it, by the place it is said at (`UNTIL_KEPT`,
 * `TRY_AGAIN`): each is added where the keep fails, and nothing of it is in this sentence.
 */
const notKeptSo = (account: string, what: "the key was not kept" | "the vault was not opened") => notKept(account, `, so ${what} here.`);

/**
 * HOW THE SENTENCE OF A KEY FILE'S KEEP GOES ON WHERE THE KEY WAS WRITTEN AND IS NOT KNOWN TO BE TAKEN OUT AGAIN
 * (`closedAsSignedOut` answered `still-kept` or `not-known`). The sentence begins as the keep's state has it and says
 * of the key what the store answered; `TRY_AGAIN` ends it. IT NAMES NO WAY TO TAKE THE KEY OUT: which page's start
 * takes such a record away depends on whose storage this is and on the account's epoch then (`closedAsSignedOut`),
 * and no one of them holds wherever this is said.
 */
const KEY_NOT_OUT = {
    "still-kept": ", and the key could not be taken out of this browser again: it is still kept here.",
    "not-known": ", and it could not be read whether the key was taken out of this browser again: it may still be kept here.",
} as const;
/**
 * WHAT ENDS EVERY SENTENCE A KEY FILE'S KEEP HAS AT ITS LOOK AFTER THE WRITE (`pk/keep-brought`), in both states
 * that look finds and whatever became of the key; and the sentence of a keep that wrote nothing because the record
 * under the key's id changed (keystore.ts `KEPT_MEANWHILE`). THE SAME KEY FILE BROUGHT IN AGAIN IS KEPT, its record
 * naming the account once, at the epoch that keep's first look finds (keystore.ts `keepBroughtKey`), whatever stamp it
 * named the account at before:
 * - WHERE THE ACCOUNT'S EPOCH WAS ANOTHER NUMBER after the write, at that number as it is then.
 * - WHERE IT COULD NOT BE READ after the write: the first look read it a moment before, so its cookie went since.
 *   The first look of the keep asked again begins the epoch anew, at the clock (enter/epoch.ts `presentEpoch`), and
 *   the key is kept at that epoch. THAT IS SO WHERE THE COOKIE ONLY WENT. Where the browser keeps no cookie of the
 *   vault's any more, the keep asked again ends at its first look, with the sentence that look has (`UNTIL_KEPT`). No
 *   code here tells the two apart: the place a sentence is said at does.
 * NOT SO WHERE THE RECORD UNDER THE KEY'S ID IS THE ACCOUNT'S OWN (the key file's key is the one its passkey made, kept
 * here already): that record gains nothing and keeps the stamp it had (`keepBroughtKey`). The keep then answers the
 * key's name all the same, and a stamp that is not the account's epoch stays so; a use of the account's passkey keeps
 * that key anew (`keepActiveKey`).
 */
const TRY_AGAIN = " Try again.";
/**
 * WHAT FOLLOWS THE SENTENCE OF A KEY FILE'S KEEP AT ITS FIRST LOOK (`pk/keep-brought`), where the account's epoch
 * could not be read back as the keep began: the browser did not keep the cookie that look wrote (it dropped the write
 * or refused it with an error), or does not show this document its cookies. Nothing was sealed and nothing written.
 * "Try again." IS NOT SAID THERE: the same key file brought in again ends at this look, with this sentence, for as
 * long as the browser keeps no such cookie. It names no setting of the browser and no place outside the page.
 * (One more thing ends at this look, and the sentence is said of it too: another document raised the account's epoch
 * between this look's write and its read back, two statements with no wait between them. The keep asked again is
 * kept there.)
 */
const UNTIL_KEPT = " It cannot be kept here until this browser does.";

/** The account's vault record as it is where an unlock of it begins, and what that unlock holds itself to. */
const begins = async (account: string): Promise<{ record: VaultRecord | undefined; begun: UnlockBegun }> => {
    // (The epoch FIRST: a sign-out that lands while the rest is read has moved it.)
    const epoch = epochs()[account];
    const record = await load(await idOf(account));
    // (Where there is a vault, its count of locks. Where there is none there is no count: then what else of the
    // account a sign-out takes away here, its kept keys, which the making reads again. keystore.ts `keptKeysThen`.)
    return { record, begun: { locks: locksOf(record), epoch, ...(record ? {} : { beside: await keptKeysThen(account) }) } };
};

/**
 * WHERE AN UNLOCK OF `account`'S VAULT BEGINS: what it reads there and holds itself to (`UnlockBegun`;
 * gofractally/psibase#3462). An unlock that was begun before a lock, a sign-out's too, must not land after it.
 *
 * CALLED BEFORE THE PERSON IS ASKED FOR THE PASSKEY where the question and the opening are in one document, so that a
 * sign-out made in another tab while the passkey sheet is open is seen (`beginUnlock` is this for the page that only
 * opens the vault). Where the passkey was answered on another page and what it unlocked is held: BEFORE WHAT IS HELD
 * IS READ (`passkeyOp`; enter/page.ts). A sign-out ends every hold (enter/epoch.ts, gofractally/psibase#3451): one
 * that came before this reading leaves nothing to take, and one that comes after it moves what is read here (the
 * count where it reaches this storage, the epoch wherever it is made).
 */
export const unlockBegins = async (account: string): Promise<UnlockBegun> => (await begins(account)).begun;

/**
 * THE SAME, FOR A PAGE THAT ASKS FOR THE PASSKEY AND THEN OPENS THE VAULT: `record` is the vault's record as it is now
 * (the page names the passkey to ask for by it), and `openOwn` opens the vault with what the passkey unlocked, held to
 * what was read here: the vault's own unlock, which alone reads the chain to tell whose the passkey is, and alone
 * takes a secret that is held from the vault's backup file (`openOwnWith`).
 *
 * `refusedFirst`: THE LOOK BEFORE THE PASSKEY IS ASKED FOR. Where this browser keeps no vault of the account and holds
 * nothing from the vault's backup file, a passkey makes a vault only by the chain's word, and nothing on the page
 * mends a read that the node refuses, not knowing this browser. So the node is asked once there, before anything is
 * asked of the person: whether it refused. IT DECIDES THAT ONE THING: the read that decides what is made is the one
 * after the passkey (`openOwnWith`), and what was answered here is not kept to stand in for it. Where a vault is kept
 * or a secret is held, the node is not asked first: the passkey may open the one or take the other whatever the node
 * would say.
 */
export const beginUnlock = async (account: string) => {
    const { record, begun } = await begins(account);
    return {
        record,
        refusedFirst: async (chainOf: () => Promise<ChainNames | undefined>): Promise<boolean> =>
            !record && !(await holdsRestore(await idOf(account))) && (await readEnded(chainOf())).failed === "refused",
        openOwn: (kept: Unlocked, fresh: boolean, chainOf: () => Promise<ChainNames | undefined>) => openOwnWith(kept, account, fresh, begun, chainOf),
    };
};

/**
 * Opens (or makes) `account`'s vault with what its passkey unlocked. The
 * wrap key is made, used and wiped here. `begun`: what this unlock read
 * where it began (`unlockBegins`); every caller reads it there.
 *
 * NOT WHERE THE ACCOUNT WAS SIGNED OUT SINCE THEN. A lock in this storage is seen by the writes themselves (store.ts
 * `Begun`). A sign-out that does not reach this storage is seen by the account's epoch, ASKED RIGHT BEFORE (moved:
 * nothing is opened and nothing is made) AND RIGHT AFTER (moved: what was just opened or made is locked,
 * `givesUpSignedOut`). Either way it fails with the one sentence (store.ts `LockedMeanwhile`).
 *
 * AND THE OPENING ITSELF IS HELD TO THAT EPOCH FROM THEN ON (`stampOf`; gofractally/psibase#3475): it is written with
 * the epoch read where the unlock began, and a sign-out that comes LATER and does not reach this storage is seen by
 * the first page of the vault that starts, which locks every open vault whose stamp no longer stands (keystore.ts
 * `forgetStaleKeys`). The stamp is what says so: a signing key of the account's own kept beside its vault says it
 * too, and the vault's own unlock keeps none.
 *
 * SO NO OPENING IS WRITTEN WHERE THERE IS NO EPOCH TO HOLD IT TO: in a browser that does not keep the epoch's cookie
 * this fails with the sentence that says so (`notKept`), at the moment the opening would be written (session.ts
 * `openWith`). What is not an opening is written by then: a vault that was to be made is made, one read from its backup
 * file is restored, and each is LEFT LOCKED; it opens at the next unlock once the browser keeps the cookie. (An opening
 * with no stamp would be locked by the very page the person comes back to, with no word of why.)
 *
 * `takesHeld`: said by the vault's own unlock alone, once the passkey passed the test what is held is taken under
 * (`openOwnWith`): a secret that is held from the vault's backup file is taken where the passkey opens no wrapper,
 * and where no vault is kept the vault is made from it (session.ts `openWith`).
 *
 * `foundOwn`: THE CALLER FOUND THE PASSKEY TO BE THE ACCOUNT'S BY THE KEY THE CHAIN NAMES, the chain's record having
 * been read. Only then does an OPEN vault give a passkey that opens no wrapper one of its own, and take its use for
 * the proof (session.ts `openWith`). Said by the vault's own unlock once it read the chain (`openOwnWith`), by the
 * page on the way into an app where it read the chain (`adopt`), and for the sign-in page (`FOUND_BY_SIGN_IN`). A
 * sign-up's passkey is never the account's: its making says nothing. AND ONLY WHERE IT IS SAID is a vault that
 * carries the mark of a new account's making opened by an opening that is not for a new account: it becomes the
 * account's own there, and everywhere else its record is left as it is (session.ts `openWith`).
 *
 * AND ONLY WHERE IT IS SAID IS A VAULT MADE WHERE THIS BROWSER KEEPS NONE, for an account that exists: an opening
 * that does not say it makes nothing there and fails as a key that opens nothing does (`"wrong-passkey"`), unless it
 * is the vault's own unlock taking what is held (`takesHeld`).
 */
export const openVaultWith = async (
    kept: Unlocked,
    account: string,
    fresh: boolean,
    begun: UnlockBegun,
    forNewAccount = false,
    startAgain = forNewAccount,
    takesHeld = false,
    foundOwn = false,
) => {
    if (signedOutSince(account, begun)) throw new LockedMeanwhile();
    const key = vaultWrapKey(kept.chainId, kept.root, numberOf(account));
    // (P: the vault's secret from this passkey. Made and wiped with the wrap key; session.ts says what it is for.)
    const derived = vaultSecretOf(kept.chainId, kept.root, numberOf(account));
    let outcome: Awaited<ReturnType<typeof openWith>>;
    try {
        // (And which kind of thing this is, for the vault's record: the account's secret key, typed, or a passkey. THE
        // OPENING IS STAMPED with the account's epoch as this unlock read it where it began, as a key it keeps is.)
        outcome = await openWith(
            account,
            key,
            fromB64Url(kept.credentialId),
            fresh,
            forNewAccount,
            startAgain,
            derived,
            openedByKey(kept),
            {
                ...begun,
                stamp: () => {
                    const stamp = stampOf(account, begun);
                    if (stamp === undefined) throw new Error(notKeptSo(account, "the vault was not opened"));
                    return stamp;
                },
            },
            takesHeld,
            foundOwn,
        );
    } finally {
        key.fill(0);
        derived.fill(0);
    }
    if (signedOutSince(account, begun)) return givesUpSignedOut(account);
    return outcome;
};

/** What the chain names as an account's keys, as the test of whose a passkey is reads it (whose.ts). */
type ChainNames = Pick<ChainRecord, "owner" | "active">;

/**
 * What became of the vault's own unlock (`openOwnWith`): the vault was made, restored or opened; or the passkey opens
 * nothing of it (`"wrong-passkey"`); or the vault had something to give a passkey that opens no wrapper (it is open,
 * or a secret is held from its backup file) and the passkey at hand is not the account's (`"not-its-passkey"`;
 * `read`: whether the chain's record of the account could be read); or the vault is open and the chain's record
 * could not be read, so that nothing is known of whose the passkey is (`"not-checked"`).
 *
 * A READ THAT THE NODE REFUSED, NOT KNOWING THIS BROWSER, IS TOLD APART FROM ONE THAT COULD NOT BE MADE
 * (cli-login/chain-record.ts `readEnded`): `"refused"` in the place of `"not-checked"`, and `refused` beside
 * `"not-its-passkey"` where the record was not read for that reason. Asking again does not mend a refusal, and the
 * page says so (opened-with-words.ts `ownUnlockSays`).
 *
 * AND A RECORD THAT WAS READ AND NAMES NO KEY FOR THE NAME IS TOLD APART FROM ONE THAT NAMES ANOTHER KEY: `none`
 * beside `"not-its-passkey"`. No passkey makes a key the chain does not name, and the page says that of the name, and
 * nothing of the passkey.
 *
 * WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT the chain is asked before anything is made, and each of these says
 * that nothing was made: `"not-its-passkey"` (the record read; `none` where it names no key), `"refused"`,
 * `"not-checked"`.
 */
export type OwnOutcome = { outcome: Awaited<ReturnType<typeof openWith>> | "wrong-passkey" } | { outcome: "not-its-passkey"; read: boolean; refused?: true; none?: true } | { outcome: "not-checked" | "refused" };

/**
 * `"not-its-passkey"`, with how the read of the account's record ended (`how`): it failed, and which way; it was read
 * and names no key for the name (`"none"`); or, nothing given, it was read and names the account's keys.
 */
const notItsPasskey = (how?: Failed | "none"): OwnOutcome => ({
    outcome: "not-its-passkey",
    read: how === undefined || how === "none",
    ...(how === "refused" ? { refused: true as const } : {}),
    ...(how === "none" ? { none: true as const } : {}),
});

/** Whether the vault is open in this storage. (What is read to tell is wiped.) */
const isOpen = async (id: string): Promise<boolean> => {
    const v = await recall(id);
    v?.fill(0);
    return v !== undefined;
};

/**
 * THE VAULT'S OWN UNLOCK (passkey/page.ts `openVault`): the vault is opened or made with what the passkey unlocked,
 * as `openVaultWith` does it. A passkey that opens a wrapper is the vault's own, and nothing more is asked (but see
 * the vault that carries the mark, further down). WHERE THE
 * PASSKEY OPENS NO WRAPPER OF A VAULT THAT IS KEPT HERE, the first try leaves the vault exactly as it is, and:
 *
 *   - THE VAULT IS OPEN: it gives this passkey a wrapper of its own, and takes its use for the proof, ONLY WHERE THE
 *     PASSKEY IS FOUND TO BE THE ACCOUNT'S BY THE KEY (whose.ts `whoseIs`: it makes the signing key the chain names
 *     for the account, the chain's record having been read). What the passkey says of itself decides nothing here: a
 *     passkey that says a name is made before any key of the account is set to it. The chain's record read, and not
 *     its key: `"not-its-passkey"`. The record could not be read: `"not-checked"`. Nothing is added and nothing is
 *     proved either way;
 *   - THE VAULT IS LOCKED AND ITS SECRET IS HELD FROM ITS BACKUP FILE (session.ts `restoreVault`;
 *     gofractally/psibase#3461): this unlock alone takes it, once the passkey passes the test what is held is taken
 *     under (whose.ts `mayTakeHeld`: it makes the key the chain names for the account, or it says the account).
 *     Whoever brought the file and its password has the vault's secret already; the test keeps another account's
 *     passkey off this vault. Not the account's: nothing is taken, the record is as it was, and what is held stays for
 *     its minutes. Then the opening again, which takes what is held, checks it against the record and adds this
 *     passkey's wrapper beside the ones that are there (session.ts `openWith`);
 *   - locked, and nothing held: the passkey opens nothing, as ever (`"wrong-passkey"`), and the chain is not asked.
 *
 * NO OTHER OPENING TAKES WHAT IS HELD AT A VAULT THAT IS KEPT: for the sign-in's (`adopt`) and the frame's
 * (`pk/open-vault`), a passkey that opens no wrapper of a locked vault opens nothing.
 *
 * WHERE NO VAULT OF THE ACCOUNT IS KEPT HERE, THE CHAIN IS ASKED BEFORE ANYTHING IS MADE, and a vault is made only
 * with a passkey that is found to be the account's by the key (session.ts `openWith`, `foundOwn`). What the passkey
 * says of itself makes none.
 *
 *   - the record names the key the passkey makes: the vault is made (from what is held from its backup file, where
 *     something is held);
 *   - the record names another key: `"not-its-passkey"`. It names no key for the name: the same, with `none`. The
 *     node refused the read: `"refused"`. It could not be read: `"not-checked"`. NOTHING IS MADE in any of them;
 *   - A SECRET IS HELD FROM THE VAULT'S BACKUP FILE, and the passkey passes the test what is held is taken under
 *     (`mayTakeHeld`, which a passkey that says the account passes whatever the read's answer): the vault is made
 *     from what is held. BUT NOT WHERE THE RECORD WAS READ AND NAMES NO KEY FOR THE NAME: nothing is made for such a
 *     name, and what is held stays for its minutes. A passkey that does not pass: `"not-its-passkey"`, with how the
 *     read ended, and what is held stays.
 *
 * A VAULT THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING (store.ts `VaultRecord.provisional`) IS OPENED HERE ONLY
 * TOGETHER WITH THE MARK GOING, and that is where the passkey is found to be the account's by the key. So at such a
 * vault THE CHAIN IS ASKED BEFORE ANYTHING IS OPENED, whatever the passkey opens: a passkey that opens its wrapper is
 * the one the vault was made with, which says nothing of whose the account is. The record could not be read:
 * `"not-checked"`. Read, and not its key, or the chain has no such account (`none`): `"not-its-passkey"`. Read, and
 * its key: the opening, which takes the mark off, and which starts the vault again where the passkey opens none of
 * its wrappers (session.ts `openWith`, `foundOwn`). The record is as it was in the first two. A vault with no mark
 * asks the chain nothing where its passkey opens a wrapper.
 *
 * `chainOf`: reads the account's record from the chain; where it fails, the record counts as not read.
 */
export const openOwnWith = async (kept: Unlocked, account: string, fresh: boolean, begun: UnlockBegun, chainOf: () => Promise<ChainNames | undefined>): Promise<OwnOutcome> => {
    const opens = (takesHeld: boolean, foundOwn: boolean): Promise<OwnOutcome> =>
        openVaultWith(kept, account, fresh, begun, false, false, takesHeld, foundOwn).then(
            (outcome) => ({ outcome }),
            (e: unknown) => {
                if (e instanceof Error && e.message === "wrong-passkey") return { outcome: "wrong-passkey" as const };
                throw e;
            },
        );
    /** The record could not be had: which way (`OwnOutcome`). */
    const notRead = (failed: Failed): OwnOutcome => ({ outcome: failed === "refused" ? "refused" : "not-checked" });
    const id = await idOf(account);
    const record = await load(id);
    if (record?.provisional) {
        const { chain, failed } = await readEnded(chainOf());
        if (failed) return notRead(failed);
        // (A chain that has no such account names no key: a label alone is never taken here.)
        if (!chain) return notItsPasskey("none");
        if (!whoseIs(kept, account, chain).its) return notItsPasskey();
        return opens(false, true);
    }
    if (!record) {
        // NO VAULT OF THE ACCOUNT IS KEPT HERE: the chain is asked before anything is made.
        const { chain, failed } = await readEnded(chainOf());
        // (Read, and no key record for the name: nothing is made for it, and what is held stays where it is.)
        if (!failed && !chain) return notItsPasskey("none");
        // (FOUND TO BE THE ACCOUNT'S BY THE KEY: the vault is made, from what is held where something is.)
        if (chain && whoseIs(kept, account, chain).its) return opens(false, true);
        if (mayTakeHeld(kept, account, chain)) {
            // (It says the account: what is held from the vault's backup file is taken, and the vault made from it.
            // Where nothing is held nothing is made, and the answer is the read's, below.)
            const taken = await opens(true, false);
            if (taken.outcome !== "wrong-passkey") return taken;
        } else if (await holdsRestore(id)) {
            // (Something is held, and the passkey is not one that takes it: what is held stays.)
            return notItsPasskey(failed);
        }
        return failed ? notRead(failed) : notItsPasskey();
    }
    const first = await opens(false, false);
    if (first.outcome !== "wrong-passkey") return first;
    const open = await isOpen(id);
    if (!open && !(await holdsRestore(id))) return first;
    const { chain, failed } = await readEnded(chainOf());
    if (open) {
        if (failed) return notRead(failed);
        // (A chain that has no such account names no key: a label alone is never taken here.)
        if (!chain) return notItsPasskey("none");
        if (!whoseIs(kept, account, chain).its) return notItsPasskey();
        return opens(false, true);
    }
    if (!mayTakeHeld(kept, account, chain)) return notItsPasskey(failed ?? (chain ? undefined : "none"));
    return opens(true, false);
};

/** The account's active private key under what `kept` holds: used here, and wiped by the caller. */
export const activeKeyOf = (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint): Uint8Array => {
    return activeSecret(kept.chainId, kept.root, numberOf(account), ownerSeq, activeSeq);
};

/**
 * The account's active key under what `kept` holds, put in the vault's key
 * store. `apart`: the account's vault here was not opened by this passkey.
 *
 * `begun`: what the unlock that keeps it read where it began (`unlockBegins`). EVERY KEY AN UNLOCK KEEPS IS HELD TO
 * THE ACCOUNT'S EPOCH AS IT READ THEN (gofractally/psibase#3462): a sign-out removes keys, and one made in a place
 * whose storage is kept apart from this one removes nothing here and raises the epoch.
 *   - ASKED BEFORE THE KEY IS KEPT: the epoch moved since the unlock began, and no key is kept.
 *   - THE KEY IS STAMPED WITH THE EPOCH READ THEN (`stampOf`: none then: the one it was begun at since), NEVER WITH
 *     ONE READ HERE: a raise that lands between this ask and the write leaves a key that does not stand (keystore.ts
 *     `keptStands`), whatever else becomes of it.
 *   - ASKED AGAIN RIGHT AFTER THE WRITE: the epoch moved meanwhile, and the key just kept is taken away again.
 * Where it moved, the unlock gives up (`givesUpSignedOut`: the vault it opened here is locked as well).
 */
export const keepActiveKey = async (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint, begun: UnlockBegun, apart = false): Promise<void> => {
    if (signedOutSince(account, begun)) return givesUpSignedOut(account);
    const active = activeKeyOf(kept, account, ownerSeq, activeSeq);
    try {
        await keepAccountKey(account, { curve: "k1", secret: active }, stampOf(account, begun), apart);
    } finally {
        active.fill(0);
    }
    if (signedOutSince(account, begun)) return givesUpSignedOut(account);
};

/**
 * The account is signed in on this browser: its vault is opened (or made)
 * with its passkey, and its active key, derived here, is put in the
 * vault's key store, where the plugins have it sign the account's
 * transactions. The key is never anywhere but this origin. `begun`: what
 * this unlock read where it began (`unlockBegins`): the opening and the
 * keeping are both held to it, and where the account was signed out since,
 * nothing of this is left here and it fails (`LockedMeanwhile`).
 *
 * `foundOwn`: WHETHER THE CALLER FOUND THE PASSKEY TO BE THE ACCOUNT'S BY THE KEY THE CHAIN NAMES, the chain's record
 * having been read (`openVaultWith`). Every caller says which: where it did not, an open vault gives a passkey that
 * opens no wrapper none, and the answer is `"wrong-passkey"` as at a locked vault.
 *
 * A KEY IS KEPT AS THE ACCOUNT'S ONLY WHERE THE PASSKEY WAS FOUND TO BE THE ACCOUNT'S OR IT OPENED THE VAULT HERE (it
 * opened one of the vault's wrappers, or the vault was made or restored with it). A passkey nobody tested leaves
 * nothing behind, at an open vault and at a locked one: no wrapper, and no key. NOR WHERE NO VAULT IS KEPT: none is
 * made of it (session.ts `openWith`), what is held from a backup file stays where it is, and no key is kept.
 */
export const adopt = async (kept: Unlocked, account: string, ownerSeq: bigint, activeSeq: bigint, begun: UnlockBegun, foundOwn: boolean): Promise<Adopted> => {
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
            // (Where the vault was locked since the unlock began, this fails and NO KEY IS KEPT below: the account
            // was signed out meanwhile.)
            vault = await openVaultWith(kept, account, false, begun, false, false, false, foundOwn);
        } catch (e) {
            if (!(e instanceof Error && e.message === "wrong-passkey")) throw e;
            vault = "wrong-passkey";
        }
    }
    // NO KEY OF A PASSKEY THAT NOBODY TESTED AND THAT OPENED NOTHING HERE: the key it makes is the account's by
    // nobody's word. (The account's epoch is asked as the keeping asks it: where the account was signed out since
    // this unlock began, the unlock gives up as it does on every other road.)
    if (vault === "wrong-passkey" && !foundOwn) {
        if (signedOutSince(account, begun)) return givesUpSignedOut(account);
        return { ...publicKeys(kept, account, ownerSeq, activeSeq), vault };
    }
    // (Here too where no vault was opened above: a frame kept apart looks at no vault's count, and its key is held
    // to the account's epoch alone.)
    await keepActiveKey(kept, account, ownerSeq, activeSeq, begun, vault === "wrong-passkey");
    return { ...publicKeys(kept, account, ownerSeq, activeSeq), vault };
};

/**
 * WHAT THE FRAME'S TWO OPENINGS SAY OF WHOSE THE PASSKEY IS (`pk/adopt`, `pk/open-vault`; `openVaultWith`'s
 * `foundOwn`): THE SIGN-IN PAGE FOUND IT TO BE THE ACCOUNT'S, BY THE KEY, BEFORE IT ASKED. That page asks for either
 * only where the passkey makes a key the chain has for the account: one it read in the account's record (Supervisor
 * ui sign-in/device.ts `keysFor`), or one the chain took from it a moment before (the account's making, a key's
 * replacing). And the frame takes these requests from that page's origin alone (../frame.ts). The frame reads no
 * chain itself.
 */
const FOUND_BY_SIGN_IN = true;

/**
 * How long the one request a frame keeps for an account's signing key to be carried to it is answered (`pk/key-begin`;
 * its id is the key store's to name too, ../keystore.ts `KEY_REQUEST`: a sign-out of this place takes the record
 * out): as long as the sign-in page keeps its own record of the visit it was made for.
 */
const KEY_REQUEST_MS = 10 * 60 * 1000;
type KeyRequest = { id: string; account: string; privateKey: CryptoKey; publicHalf: Uint8Array; nonce: Uint8Array; at: number };

/**
 * THE VAULT'S OWN PAGE HANDS THE ACCOUNT'S ACTIVE KEY TO THE VAULT'S FRAME UNDER THE SIGN-IN PAGES
 * (gofractally/psibase#3252), sealed to `request`: the one that frame made for the account (`pk/key-begin`), which
 * the sign-in page passed on unread. Answers the sealed text, for the address fragment back to the sign-in page; its
 * one-time key is left with the node for that frame, in a slot of its own (transit.ts `signer`).
 *
 * WHO CALLS THIS, AND WHEN: the page that hands an account's keys to an app (enter/page.ts), in the visit in which it
 * makes the app's grant and in no other. The person said yes there, or pressed the account for the app a moment ago.
 * It is read out for this, used and wiped. ONLY THE ACTIVE KEY: nothing a passkey unlocked is here to be sealed.
 *
 * ONLY A KEY THAT STANDS AS IT IS SEALED, AND AT THE EPOCH IT WAS KEPT AT (keystore.ts `signingKeyForGrant`, with the
 * epochs read here): that page looked at the key as it started and may have shown a question since, and the account
 * may have been signed out of this browser in another tab meanwhile. A key from before that is not sealed. And what
 * is sealed says the epoch the key was KEPT at, not the epoch as it reads at this line: a sign-out that lands
 * between the look and the seal leaves a text that is behind already, which the frame it is for refuses
 * (`keepCarriedKey`).
 *
 * ANYONE CAN WRITE A REQUEST (the page takes one from its address after a check of its form, and a page's own script
 * can make a key pair): what is sealed here is of use only to whoever holds that request's private half, and the
 * frame keeps the one it made in its own storage, where it cannot be read out.
 *
 * Nothing where no key that stands is kept here or the account's vault was locked by its holder, and nothing for a
 * request that says its frame shares this storage (that frame reads the key store itself).
 */
export const sealKeyForSignIn = async (request: Request, account: string): Promise<string | undefined> => {
    if (request.shared) return undefined;
    const kept = await signingKeyForGrant(account, epochs());
    if (!kept) return undefined;
    const key = kept.key;
    try {
        const plain = encodeCarriedKey({ chainId: await fetchChainId(), account, epoch: kept.keptAt, curve: key.curve, secret: key.secret });
        try {
            const sealed = await sealFor(request, CARRIED_KEY, account, plain);
            await put_("signer", sealed.key);
            return sealed.message;
        } finally {
            plain.fill(0);
        }
    } finally {
        key.secret.fill(0);
    }
};

/**
 * THE FRAME'S PART (`pk/key-finish`): what the vault's own page sealed for this frame's request is opened and the
 * account's active key kept here, as `adopt` keeps one, at the epoch it was handed on at. Whether it was kept.
 *
 * WHERE ITS EPOCH COMES FROM: no unlock is behind this keep. The stamp is the epoch the key was KEPT at in the
 * vault's own storage, which the vault's own page sealed in with it (`sealKeyForSignIn`), and it is kept here only
 * while that still stands by the account's epoch as it reads now (`keptStands`, below). ASKED BEFORE THE KEY IS KEPT
 * AND AGAIN RIGHT AFTER THE WRITE, as an unlock's keep asks (`keepActiveKey`): nothing is atomic across a cookie and a
 * database, and the ask after the write is what closes the moment between the ask before it and the write. Where the
 * stamp no longer stands then, the key just written is taken away again (`closedAsSignedOut`, which says what becomes
 * of one that could not be) and the answer is that it was not kept.
 *
 * NOT KEPT, and the passkey is the way as before: no request of this frame's waits, or it was made for another
 * account, or too long ago; the node has no one-time key for it; `sealed` is not what was sealed to it for this
 * account; it is of another chain; or THE ACCOUNT'S EPOCH HAS MOVED SINCE IT WAS SEALED (the account was signed out
 * of this browser meanwhile) or cannot be read here. The request and the one-time key are used once whatever follows.
 */
const keepCarriedKey = async (account: string, sealed: unknown): Promise<boolean> => {
    const pending = await getRecord<KeyRequest>(KEY_REQUEST);
    if (!pending) return false;
    await deleteRecord(KEY_REQUEST);
    const key = await take_("signer");
    if (pending.account !== account || !(Date.now() - pending.at < KEY_REQUEST_MS) || !key || typeof sealed !== "string") return false;
    let plain: Uint8Array;
    try {
        plain = await openWith_(pending.privateKey, { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false }, CARRIED_KEY, account, { message: sealed, key });
    } catch {
        return false;
    }
    let secret: Uint8Array | undefined;
    try {
        const carried = decodeCarriedKey(plain);
        secret = carried.secret;
        const chain = await fetchChainId();
        if (carried.account !== account || !carried.chainId.every((b, i) => b === chain[i])) return false;
        if (!keptStands(carried.epoch, epochs()[account])) return false;
        await keepAccountKey(account, { curve: carried.curve, secret }, carried.epoch);
        if (!keptStands(carried.epoch, epochs()[account])) {
            await closedAsSignedOut(account);
            return false;
        }
        return true;
    } catch (e) {
        console.warn("The account's signing key was not kept:", e instanceof Error ? e.message : "it could not be read");
        return false;
    } finally {
        plain.fill(0);
        secret?.fill(0);
    }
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

const ACCOUNT = accountNamePattern;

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
            // (By the account's epoch as it reads NOW: a key from before the account last left this browser is not kept.)
            return { kept: await keepsAccountKey(String(request.account), epochs()) };
        case "pk/forget-account": {
            const account = String(request.account);
            // THE ACCOUNT'S EPOCH IS RAISED FIRST, before anything kept here is taken away, as the dock's sign-out
            // raises it before its worker is told (../frame.ts). An unlock of the account that began before this
            // sign-out asks the epoch before and after each thing it writes (`signedOutSince`): with the raise
            // first, whatever such an unlock writes here from now on it takes away again itself, and whatever it
            // wrote before now is here for the steps below to take. RAISED LAST, AS IT WAS, an unlock whose passkey
            // was answered between those steps and the raise found nothing moved: where the account had no vault
            // here when it began (no count of locks tells then: ../store.ts `Begun`), it made the vault and kept
            // the account's signing key after both had been looked for, and the key signed until a page of the
            // vault next started (gofractally/psibase#3462).
            //
            // Signed out of this browser: every copy of the account's keys
            // that a frame keeps under some app's pages stops standing
            // (enter/epoch.ts), and the vault's own page asks for the
            // passkey before it hands the account's keys on again.
            // AND WHAT A PASSKEY UNLOCKED BEFORE NOW STOPS BEING HELD, in every place: the same raise removes
            // every hold's secret first (gofractally/psibase#3451).
            // WHETHER THE EPOCH MOVED AND THOSE SECRETS ARE GONE is read back from the browser (nothing is thrown
            // there). Where either is not so, something from before the sign-out stands on: that is a failure as the
            // others are, said in the one sentence the raise has, and handed on IN ITS OLD PLACE AMONG THEM, after
            // the store's: what the person reads where more than one step failed is as it was.
            const raised = raiseEpoch(account);
            // EACH STEP IS TRIED WHATEVER BECAME OF THOSE BEFORE IT, and the account is not answered to be
            // forgotten where one failed: the first failure is handed on once all were tried. A sign-out removes
            // keys, and the epoch is the one thing that crosses to the copies kept under other pages: a store that
            // fails at a step here must not leave those standing, nor leave the request or what is in transit.
            // The person's "Try again" does every step again, and each is safe to do twice: a key, a grant or a
            // request that is gone is not deleted again, a locked vault stays locked (its count of locks goes up
            // by one more: store.ts `lock`), the epoch goes up again, and the node ends a session that is ended
            // already.
            const failures: unknown[] = [];
            const tried = (step: () => Promise<unknown>) => step().catch((e: unknown) => void failures.push(e));
            // (The account's signing key and its grants kept here go, its vault here is locked, AND THE REQUEST THIS
            // FRAME KEEPS WAITING FOR THE ACCOUNT'S SIGNING KEY TO BE CARRIED TO IT (`pk/key-begin`) IS DROPPED, the
            // last of them: keystore.ts `signedOutHere`, the one place an account is signed out of a place.)
            await tried(() => signedOutHere(account));
            // (The raise, made first above: where the browser did not keep it, that is said here.)
            if (!raised) failures.push(new Error(notKept(account, ": copies of its keys under other pages still stand.")));
            // And whatever is in transit for this host goes now, not when each value's time is up (two minutes; five,
            // ten or thirty for the kinds kept one per app): the node clears a host's transit values where that
            // host's session is ended (../transit.ts `endInTransit`, the one request the dock's sign-out makes too).
            // (A node that cannot be reached fails nothing here, as before: an account is signed out of a browser
            // that is off-line too, and what is in transit then ends when its time is up.)
            await endInTransit();
            if (failures.length) throw failures[0];
            return {};
        }
        case "pk/keep-brought": {
            // A KEY THE PERSON BROUGHT AS A KEY FILE, for an account (gofractally/psibase#3409; wire.ts).
            const { account, privateKey } = request;
            if (typeof account !== "string" || !ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an account");
            // KEPT ONLY WITH THE ACCOUNT'S EPOCH. A key that names its account and no epoch has nothing to be judged
            // by: in a frame whose storage is kept apart it would sign on, out of reach of every sign-out. So where
            // the browser does not keep the epoch, nothing is kept, and the person is told now, in words the sign-in
            // page shows as they are (a failure with no code of this door's own goes by its message). THE SENTENCE
            // OF THIS LOOK ENDS BY SAYING THAT THE KEY CANNOT BE KEPT HERE UNTIL THE BROWSER KEEPS WHAT THE VAULT HAS
            // TO REMEMBER (`UNTIL_KEPT`), and not "Try again.": asked again in such a browser, the keep ends here.
            // WHERE ITS EPOCH COMES FROM: the account's epoch as it reads here, now. No unlock is behind this keep
            // (the key comes with this one request, and no question is asked between its reading and its keeping),
            // so there is no earlier reading to hold it to.
            let epoch: number;
            try {
                epoch = presentEpoch(account);
            } catch {
                throw new Error(notKeptSo(account, "the key was not kept") + UNTIL_KEPT);
            }
            // NO FAILURE'S WORDS HOLD ANY OF THE KEY: whatever is wrong with what was handed in (not text, no armor,
            // not base64, not a private key of a curve the vault signs with), ONE sentence says it. What the readers
            // of the key said of it is dropped where they are called (keystore.ts `NotAKey`).
            let publicKey: string;
            try {
                publicKey = await keepBroughtKey(account, privateKey, epoch);
            } catch (e) {
                if (e instanceof NotAKey) throw new PasskeyError("invalid-input", "That is not a private key the vault can keep.");
                throw e;
            }
            // THE ACCOUNT'S EPOCH IS ASKED AGAIN RIGHT AFTER THE WRITE, as an unlock's keep asks (`keepActiveKey`):
            // nothing is atomic across a cookie and a database, and the key was stamped with the epoch read above.
            // NO LONGER THAT ONE (`!==`: whether it is the epoch that was read, not whether a stamp stands, which is
            // `keptStands`' question): the key just written is taken away again, this place being left as a sign-out
            // leaves a place it reaches (`closedAsSignedOut`, which answers what became of the key's record and says
            // what becomes of a key that could not be taken away), and the keep fails. THE LOOK FINDS ONE OF TWO
            // STATES, AND EACH HAS ITS OWN OPENING:
            // - THE EPOCH CANNOT BE READ ANY MORE (its cookie is gone: missing counts as behind): the opening this
            //   keep has where the epoch cannot be read back as it begins, above (`notKept`).
            // - IT READS, AND IS ANOTHER NUMBER (the account was signed out of this browser between that reading and
            //   the write, or its cookie went and was written anew): the opening a keep has where something kept
            //   here changed under it (keystore.ts `KEPT_CHANGED`).
            // WHAT BECAME OF THE KEY GOES ON FROM THE OPENING. Taken out: the first state says that the key was not
            // kept here (`notKeptSo`), the second what a keep says whose key was not kept by it (keystore.ts
            // `KEPT_MEANWHILE`). Still kept here, or that could not be read: what is so of the key (`KEY_NOT_OUT`).
            // "Try again." ENDS EVERY ONE OF THE SIX (`TRY_AGAIN`, which says what the same key file brought in again
            // comes to). THE FIRST LOOK'S ENDING IS NOT SAID HERE (`UNTIL_KEPT`): at this look the epoch had been
            // read back a moment before.
            const epochNow = epochs()[account];
            if (epochNow !== epoch) {
                const then = await closedAsSignedOut(account, publicKey);
                if (epochNow === undefined) throw new Error((then === "taken-out" ? notKeptSo(account, "the key was not kept") : notKept(account, KEY_NOT_OUT[then])) + TRY_AGAIN);
                if (then === "taken-out") throw new KeptMeanwhile();
                throw new Error(KEPT_CHANGED + KEY_NOT_OUT[then] + TRY_AGAIN);
            }
            return { publicKey };
        }
        case "pk/drop-brought": {
            const { account, publicKey } = request;
            if (typeof account !== "string" || !ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an account");
            // (The name the vault answered: a curve and its compressed point. Anything else is refused unread.)
            if (typeof publicKey !== "string" || !/^(k1|r1):[0-9a-f]{66}$/.test(publicKey)) throw new PasskeyError("invalid-input", "not the name of a public key");
            await dropBroughtKey(account, publicKey);
            return {};
        }
        case "pk/place":
            return { shared: await seesOwnPage() };
        case "pk/otk-waits":
            return { waits: (await peekOtk(String(request.app))) !== undefined };
        case "pk/chosen":
            await noteChosen(String(request.app), String(request.account));
            return {};
        case "pk/entered":
            return { mark: await noteEntered(String(request.app), String(request.account)) };
        case "pk/enter-as": {
            // Only where this frame keeps the account's signing key itself
            // (under the sign-in page, in a browser that keeps this
            // origin's storage apart), and only for a grant the frame under
            // the app's pages says it holds. What is signed is composed
            // here and nowhere else: the page names an app and an account
            // and hands the request on unread.
            const app = String(request.app);
            const account = String(request.account);
            // (An app is an app's name, a letter first, as the statement itself holds it: enter/statement.ts `statedBytes`.)
            if (!appNamePattern.test(app) || !ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an app and an account");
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
        case "pk/key-begin": {
            const account = String(request.account);
            if (!ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an account");
            // ONLY WHERE THIS FRAME KEEPS ITS STORAGE APART AND HAS NO KEY OF THE ACCOUNT'S THAT STANDS. Where it sees
            // the vault's own storage the key store is that one; where it keeps a key that stands, that key signs.
            // (One from before the account last left this browser signs nothing: it does not hold the request back,
            // and what is carried here takes its place, `keepAccountKey`.)
            // NOR DOES A KEPT KEY HOLD IT BACK WHERE THE SIGN-IN PAGE SAYS THE ACCOUNT'S LOGIN WAS JUST REFUSED FOR WANT
            // OF THE KEY (`refused`, taken only as `true`): the key kept here stands by its epoch and is not the one
            // the network takes (it was replaced on another device, where no epoch of this browser moves). Nothing is
            // forgotten on that word. The vault's own page, which reads the chain, asks what it asks before the
            // passkey is used, and what it then seals to this request takes the old key's place.
            if ((await seesOwnPage()) || (request.refused !== true && (await keepsAccountKey(account, epochs())))) return {};
            const made = await newRequestKey();
            await putRecord({ id: KEY_REQUEST, account, ...made, at: Date.now() } satisfies KeyRequest);
            return { request: encodeRequest({ ...made, shared: false }) };
        }
        case "pk/key-finish": {
            const account = String(request.account);
            if (!ACCOUNT.test(account)) throw new PasskeyError("invalid-input", "not an account");
            return { kept: await keepCarriedKey(account, request.sealed) };
        }
        case "pk/key-drop":
            // THE WAITING REQUEST DOES NOT OUTLIVE ITS ROUND: its private half, the account's name and the time are
            // of no use once the visitor is back with nothing sealed to it, and are not left lying here.
            await deleteRecord(KEY_REQUEST);
            return {};
        case "pk/terminal": {
            const note = await getRecord<TerminalRecord>(terminalNoteId(bytesToHex(await fetchChainId()), String(request.account)));
            return (note ? { at: note.at, publicKey: note.publicKey } : {}) satisfies TerminalNote;
        }
    }
    // WHAT AN UNLOCK HOLDS ITSELF TO IS READ BEFORE WHAT THE PASSKEY UNLOCKED IS READ FROM WHERE IT IS HELD
    // (`unlockBegins`): a sign-out that lands right after the hold was read moves what is read here (the vault's
    // count where it reaches this storage, the account's epoch wherever it is made), and the opening and the
    // keeping below give up.
    const begun = request.op === "pk/adopt" || request.op === "pk/open-vault" ? await unlockBegins(String(request.account)) : undefined;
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
                return await adopt(kept, request.account, seq(request.ownerSeq), seq(request.activeSeq), begun!, FOUND_BY_SIGN_IN);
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
                    return { outcome: await openVaultWith(kept, request.account, false, begun!, false, false, false, FOUND_BY_SIGN_IN) };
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
