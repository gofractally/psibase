// Unlocking, making and locking a vault: the steps shared by the vault's
// own page and its frame.
import { scryptAsync } from "@noble/hashes/scrypt";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";

import { ERASABLE, IMPORTED, Keys, VaultError, cleanPhrase } from "./core";
import { accountNumber, nameFault, portableWrapKey, serviceSecret, settingsKey, stateKey } from "./derive";
import { type AnswerKind, answer as answerAsk, answerSecret, ask as makeAsk, openAnswer } from "./ask";
import { type Whose, childPrivate, extendedPrivate, extensionOf, firstContactPrivate, masterFrom, plainPrivate, publicKeyOf } from "./app-keys";
import { type AppScope, type RootKind, type Xprv, appNumber, appPrivate, appPublic, decapsulate, encodeXpub, publicOf, rootPrivate, signFor } from "./key-roots";
import { backupFileWords } from "./opened-with-words";
import { sealedRunKey } from "./sealed/records";
import { MAX_SEAL, MAX_SEALED, SEAL_NONCE, SEAL_TAG, SEAL_VERSION, VaultEnvelope } from "./sealed-data";
import * as store from "./store";

/** The host of the network: this page's host without its first label. */
export const rootHost = () => location.host.slice(location.host.indexOf(".") + 1);

let chain: Promise<Uint8Array> | undefined;
/**
 * The network's id, asked of this host and KEPT ONCE IT WAS ANSWERED, for the document's life. Those who ask while
 * the question is on its way share it.
 *
 * A QUESTION THAT FAILED IS NOT KEPT (no network, a node that does not answer it, an answer that is no id): the next
 * call asks again. It was kept, and a page or frame of the vault's whose first question fell into a moment without
 * the network failed at everything that needs the id until it was loaded anew.
 *
 * IT IS ASKED OF THE NODE ITSELF, never out of the browser's cache (`no-store`): the vault files its keys by the
 * chain's id and labels a passkey with it, and an answer the browser kept from before would name a chain that may
 * no longer be the one at this address. For the same reason no page of the vault asks for it ahead with a
 * `<link rel="preload">`: that request is the browser's own, in its own cache mode whatever this one says, and a
 * browser either hands its answer to this request or asks twice. One asker, one mode; the cost is that the id is
 * asked when the script runs, not while the page is parsed.
 */
export const chainId = (): Promise<Uint8Array> => {
    if (chain) return chain;
    const asked = fetch("/common/chainid", { cache: "no-store" })
        .then((r) => {
            if (!r.ok) throw new Error("The network could not be asked which it is.");
            return r.json();
        })
        .then((hex: string) => hexToBytes(hex.toLowerCase()));
    chain = asked;
    // (Those who asked are told by `asked` itself; this only forgets it.)
    asked.catch(() => (chain = undefined));
    return asked;
};

export const idOf = async (account: string) => store.vaultId(bytesToHex(await chainId()), account);

export type State = "none" | "locked" | "unlocked";

/**
 * THE STATE OF THE ACCOUNT'S OWN VAULT, AS AN APP IS TOLD IT AND AS THE VAULT'S OWN PAGE DRAWS IT (store.ts `ownState`;
 * answer.ts, page.ts): a vault that carries the mark of a new account's making is nobody's yet, and is "none", open or
 * locked.
 */
export const ownStateOf = async (account: string): Promise<State> => store.ownState(await idOf(account));

/** The account's keys, if its vault is the account's own and unlocked in this browser (store.ts `recallOwn`). */
export const keysOf = async (account: string): Promise<Keys | undefined> => {
    const id = await idOf(account);
    const v = await store.recallOwn(id);
    if (!v) return undefined;
    const scope = { chainId: await chainId(), account };
    return keysFrom(v, scope, await store.readContents(id, stateKey(v, scope)));
};

const keysFrom = (v: Uint8Array, scope: { chainId: Uint8Array; account: string }, contents: store.Contents) =>
    new Keys(
        v,
        scope,
        new Map(Object.entries(contents.imported)),
        new Map(Object.entries(contents.erasable ?? {}).map(([k, e]) => [k, hexToBytes(e)])),
    );

/**
 * Makes one of a service's erasable sub-seeds: 32 random bytes, kept in
 * the vault's state. From then on they are something that must not be lost
 * while the keys under them are needed. The vault must be the account's
 * own (store.ts `recallOwn`), and unlocked.
 *
 * THE NAME IS HELD TO A SUB-SEED NAME'S ONE RULE, in its one sentence
 * (derive.ts `nameFault`: by its bytes), before the vault is looked at: a
 * request that names a key is read by the same rule (answer.ts `refOf`),
 * so a key can be asked for under every sub-seed that is made here.
 */
export const createErasable = async (account: string, service: string, name: string) => {
    if (!name.startsWith(ERASABLE)) throw new Error("That is not a name for an erasable sub-seed.");
    const fault = nameFault(name);
    if (fault !== undefined) throw new Error(fault);
    const id = await idOf(account);
    const v = await store.recallOwn(id);
    if (!v) throw new Error("the vault is locked");
    try {
        const key = stateKey(v, { chainId: await chainId(), account });
        const at = `${service}\n${name}`;
        // (Made on the state that is there when it is written: store.ts `editContents`. Of two that ask for the same
        // sub-seed in the same moment one makes it, and the other is told that it exists.)
        await store.editContents(id, key, (contents) => {
            contents.erasable ??= {};
            if (contents.erasable[at]) throw new Error("That sub-seed exists already.");
            contents.erasable[at] = bytesToHex(crypto.getRandomValues(new Uint8Array(32)));
        });
    } finally {
        v.fill(0);
    }
};

/**
 * Destroys one of a service's erasable sub-seeds, after the passkey: its
 * bytes are deleted from the vault's state, and with them every key under
 * it. This reaches the vault as it is kept here; a backup file saved
 * earlier still holds them.
 */
export const destroyErasable = async (account: string, service: string, name: string) => {
    const v = await secretByPasskey(account);
    try {
        const id = await idOf(account);
        const key = stateKey(v, { chainId: await chainId(), account });
        const at = `${service}\n${name}`;
        await store.editContents(id, key, (contents) => {
            if (!contents.erasable?.[at]) throw new Error("That sub-seed is already gone.");
            delete contents.erasable[at];
        });
    } finally {
        v.fill(0);
    }
};

export const lockVault = async (account: string) => store.lock(await idOf(account));

/** Thrown where the account's passkey has to be used first. */
export class NeedsPasskey extends Error {
    constructor() {
        super("Your passkey is needed for this.");
    }
}

/**
 * Opens the account's vault with a wrap key (gofractally/psibase#2334,
 * sections 2 and 8). The key is made from the account's passkey where the
 * passkey is used, which is on this origin (passkey/); it is never on any
 * other.
 *
 * - No vault yet: one is made, with a new secret (or the one just read
 *   from a backup file), wrapped under this key. For an account that
 *   exists, only where the caller found the passkey to be the account's
 *   (`foundOwn`), or, at the vault's own unlock, from what is held from the
 *   vault's backup file (`takesHeld`); for a new account, with the mark.
 *   An opening that says none of these makes no vault.
 * - A vault: it is unlocked if the key opens one of its wrappers. If it
 *   opens none the vault is left exactly as it is: it is never replaced
 *   because it would not open.
 * - A vault that carries the mark of a new account's making holds
 *   nothing (store.ts `VaultRecord.provisional`): where the key opens
 *   none of its wrappers and the caller found the passkey to be the
 *   account's (`foundOwn`), it is started again, as a first vault is
 *   made.
 *
 * `fresh`: the passkey was used just now for the vault's own page, which
 * may then do the one thing it asked for.
 */
export const openWith = async (
    account: string,
    key: Uint8Array,
    credentialId: Uint8Array,
    fresh: boolean,
    /**
     * The passkey was just made for an account that does not exist yet
     * (store.ts `provisional`). Otherwise the account exists; whether the
     * passkey was found to be its own is `foundOwn`'s to say.
     */
    forNewAccount = false,
    /**
     * Whether a vault a sign-up left here may be started again. Not where
     * the account may have come to exist since (passkey/page.ts `create`).
     */
    startAgain = forNewAccount,
    /**
     * P: the vault secret from this passkey (account-keys.ts
     * `vaultSecretOf`), made with the wrap key while the prompt was up.
     * A vault made here has it as its V; a vault that has another V keeps
     * it beside (the first one given, and no later one). The caller wipes
     * it. None (a caller from before 2026-12-10, a test): as it was, a V
     * made at random.
     */
    derived: Uint8Array | undefined,
    /**
     * WHAT WAS JUST USED WAS THE ACCOUNT'S SECRET KEY, typed in a passkey's place (passkey/ops.ts `openedByKey`),
     * and no passkey. Noted on the vault's record once it has made or opened the vault (store.ts `noteOpenedBy`):
     * while the vault is locked its pages then ask for the key, and name no passkey to the device.
     */
    byKey: boolean,
    /**
     * WHAT THIS UNLOCK READ WHERE IT BEGAN: where the person was asked for the passkey, or, where the passkey was
     * answered on another page, before what it unlocked was read from where it is held (passkey/ops.ts
     * `unlockBegins`). EVERY WRITE BELOW TO THE VAULT'S RECORD HOLDS ITSELF TO IT, inside its own transaction
     * (store.ts `Begun`): a lock since then, a sign-out's too, or a sign-up that made the vault anew, and the opening
     * gives up with `LockedMeanwhile`, the vault as the other left it (gofractally/psibase#3462). AND THE STAMP OF
     * THE OPENING (store.ts `Opens`): an opening is written with one or not at all.
     */
    began: store.Opens,
    /**
     * THIS IS THE VAULT'S OWN UNLOCK, AND THE PASSKEY PASSED THE TEST WHAT IS HELD IS TAKEN UNDER (passkey/ops.ts
     * `openOwnWith`; passkey/whose.ts `mayTakeHeld`): where the key opens no wrapper of a LOCKED vault, the vault's
     * secret that is held from its backup file (`restoreVault`) is taken. For every other caller it is not: what is
     * held stays where it is.
     *
     * AND WHERE NO VAULT IS KEPT, the vault is made from what is held; where nothing is held, nothing is made, unless
     * the passkey was found to be the account's (`foundOwn`).
     */
    takesHeld: boolean,
    /**
     * THE CALLER FOUND THE PASSKEY TO BE THE ACCOUNT'S BY THE KEY: it makes the signing key the chain names for the
     * account, the chain's record having been read (passkey/whose.ts `whoseIs`). Only then is a key that opens no
     * wrapper of an OPEN vault given one, and its use taken for the proof (`fresh`). For every other caller it is
     * not: at an open vault such a key opens nothing, as at a locked one, and the vault is left exactly as it is. A
     * key that opens a wrapper is the vault's own, whatever is said here.
     *
     * AND ONLY THEN IS A VAULT MADE WHERE NONE IS KEPT, for an account that exists (what is held from the vault's
     * backup file is taken into it, where something is held). What a passkey says of itself makes no vault: for
     * every other caller the key opens nothing there, but see `takesHeld`.
     *
     * AND ONLY THEN DOES A VAULT THAT CARRIES THE MARK BECOME THE ACCOUNT'S OWN (store.ts `VaultRecord.provisional`):
     * the mark goes in that opening, and no other opening that is not for a new account opens such a vault at all,
     * whatever its key opens.
     *
     * WHERE THE KEY OPENS NONE OF THAT VAULT'S WRAPPERS, THE VAULT IS STARTED AGAIN, open or locked alike: a vault's
     * secret is the account's own passkey's, and a vault that carries the mark holds nothing. Its record is replaced
     * by a vault made as a first one is made: this passkey's own secret (`derived`), the check value of it, its one
     * wrapper, no mark, and the count of the vault it replaces and one more (store.ts `create`, which is asked for
     * it and holds it to the count this unlock read). What is held from a backup file under the name is neither taken
     * nor ended by it. A VAULT WITHOUT THE MARK IS NEVER REPLACED.
     */
    foundOwn: boolean,
): Promise<"created" | "restored" | "unlocked"> => {
    const id = await idOf(account);
    const found = await store.load(id);
    // A vault left by a sign-up that was given up holds nothing and was
    // wrapped for a passkey that is gone: a new sign-up starts it again.
    const record = found?.provisional && forNewAccount && startAgain ? undefined : found;
    // A VAULT THAT CARRIES THE MARK IS NOBODY'S YET (store.ts `VaultRecord.provisional`). It is opened for the new
    // account it was made for (`forNewAccount`), or TOGETHER WITH THE MARK GOING, which is where the caller found
    // the passkey to be the account's by the key (`foundOwn`; the mark goes further down, `confirm`). FOR EVERY OTHER
    // OPENING THE KEY OPENS NOTHING, said before anything of the vault is read or written: that the key opens a
    // wrapper says only that it is the passkey the vault was made with, and nobody tested whose that is.
    if (record?.provisional && !forNewAccount && !foundOwn) throw new Error("wrong-passkey");
    let outcome: "created" | "restored" | "unlocked" = "unlocked";
    let v: Uint8Array | undefined;
    // THE COUNT EVERY WRITE BELOW IS HELD TO: the one this unlock read where it began; and, once it has made the
    // vault itself, the one that making wrote (over a vault a sign-up left it moves the count: store.ts `create`).
    let since = began.locks;
    try {
        for (const wrapper of record?.wrappers ?? []) {
            try {
                v = await store.unwrap(id, key, wrapper);
                break;
            } catch {
                // Not this wrapper's key.
            }
        }
        // A VAULT THAT CARRIES THE MARK, OF WHICH THE KEY OPENS NO WRAPPER, IS STARTED AGAIN (this opening is then one
        // whose caller found the passkey to be the account's: said above, where the record was read). It holds
        // nothing, and a vault's secret is the account's own passkey's: the vault is made below as a first one is
        // made, over the record that is there, open or locked. A vault without the mark is never replaced.
        const again = !!record?.provisional && !forNewAccount && !v;
        if (!record || again) {
            // WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT, ONE IS MADE FOR AN ACCOUNT THAT EXISTS ONLY WITH A
            // PASSKEY THAT WAS FOUND TO BE THE ACCOUNT'S (`foundOwn`), or, at the vault's own unlock, from what is held
            // from the vault's backup file (`takesHeld`). An opening that says neither makes nothing, AND LOOKS AT
            // NOTHING THAT IS HELD, so that it stays where it is for its minutes.
            // (A new account's vault is made with the mark, and is nobody's until the key says so.)
            const first = !record && !forNewAccount;
            // (Nor is anything that is held from a backup file taken where a vault is started again, and nothing of
            // it is ended: it stays where it is for its minutes.)
            const restoring = forNewAccount || again || (first && !foundOwn && !takesHeld) ? undefined : await store.takeRestore(id);
            // (Not found to be the account's, and nothing was taken: the key opens nothing, and nothing is made.)
            if (first && !foundOwn && !restoring) throw new Error("wrong-passkey");
            // V COMES FROM THE PASSKEY (2026-12-10): P. A backup file's V is the vault it was saved from, whatever
            // made that one.
            v = restoring?.v ?? (derived ? Uint8Array.from(derived) : crypto.getRandomValues(new Uint8Array(32)));
            // (Wrapped BEFORE the vault is made: the making reads and writes in one transaction, which waits for
            // nothing. It makes nothing where what this unlock read as it began no longer stands.)
            // THE CHECK VALUE OF V (gofractally/psibase#3461; store.ts `VaultRecord.check`) IS WRITTEN BY THE MAKING
            // ITSELF: sealed here, while V is at hand, and handed to the one write that makes the record. A vault's
            // record is never without it, however the making ends after that write.
            const checkKey = stateKey(v, { chainId: await chainId(), account });
            const check = await store.sealCheck(id, checkKey).finally(() => checkKey.fill(0));
            // (THE MAKING IS ASKED TO START A VAULT AGAIN only by a sign-up's opening and by the one above: a first
            // making that read no record is told there is a vault where a sign-up made one meanwhile. store.ts
            // `create`.)
            since = await store.create(id, await store.wrap(id, key, credentialId, v), check, restoring?.state, forNewAccount, !!derived && same(v, derived), began, forNewAccount || again);
            began.made?.(since);
            outcome = restoring ? "restored" : "created";
        } else {
            let fromFile = false;
            if (!v) {
                // THE KEY OPENS NO WRAPPER: the account's passkey was replaced (it was recovered with a new one), or
                // the key is not the account's at all. (Of a vault that is kept: one that carries the mark was started
                // again above, unless it is opened for the new account it was made for.)
                //
                // If the vault is unlocked here, V is at hand. WHERE THE CALLER FOUND THE PASSKEY TO BE THE ACCOUNT'S
                // (`foundOwn`), V is wrapped for the new passkey too, checked to open with it, and from now on the
                // new passkey opens the vault (section 10). Any other key opens nothing here: an open vault wraps its
                // secret for none but the account's passkey, and it is left open as it was.
                //
                // If the vault is locked, nothing here can read V, and the vault is left exactly as it is. UNLESS
                // THIS IS THE VAULT'S OWN UNLOCK AND THE VAULT'S SECRET IS HELD FROM ITS BACKUP FILE (`takesHeld`,
                // `restoreVault`; gofractally/psibase#3461): what is held is taken, and IT IS CHECKED HERE AGAIN
                // against the record's check value, whatever the form found. This is the one place a wrapper is
                // added: no caller can add one of a secret that was not checked here. One that is not this vault's,
                // and any where the record has no check: the vault is left exactly as it is.
                const open = await store.recall(id);
                if (open && !foundOwn) {
                    open.fill(0);
                    throw new Error("wrong-passkey");
                }
                const held = open || !takesHeld ? undefined : await store.takeRestore(id);
                const brought = open ?? held?.v;
                if (!brought) throw new Error("wrong-passkey");
                // (From here it is wiped with `v`, however this ends.)
                v = brought;
                fromFile = !open;
                if (fromFile) {
                    const checkKey = stateKey(v, { chainId: await chainId(), account });
                    try {
                        if (!(await store.opensCheck(id, checkKey, record.check))) throw new Error("wrong-passkey");
                    } finally {
                        checkKey.fill(0);
                    }
                }
                const added = await store.wrap(id, key, credentialId, brought);
                const again = await store.unwrap(id, key, added);
                if (again.length !== brought.length || again.some((b, i) => b !== brought[i])) throw new Error("wrong-passkey");
                again.fill(0);
                // (Added BESIDE the wrappers that are there, and only where the vault was not locked since this
                // unlock began. A secret from the file: only where the record still has the check it opened, inside
                // the write. store.ts `addWrapper`.)
                if (!(await store.addWrapper(id, added, since, fromFile ? record.check : undefined))) throw new Error("wrong-passkey");
            }
            // AN UNLOCK THAT HAD NO NEED OF IT ENDS WHAT IS HELD FROM A BACKUP FILE FOR THIS VAULT: the key at hand
            // opens the vault, and a secret that waits for a passkey has nothing left to wait for. (A key that opened
            // nothing has left by now, and what is held stays for its minutes.)
            if (!fromFile) await store.dropRestore(id).catch(() => undefined);
        }
        // A VAULT WHOSE V IS NOT P (made before 2026-12-10, or from a backup file of one) keeps P beside its V, the
        // first time the passkey is used here: everything that hung off V stays as it was, and what is to be the same
        // on every device (the settings key) comes from P. Kept once: a later passkey's P does not take its place.
        // (Keeping P never stops a vault from opening: if it cannot be kept now, it is at the passkey's next use. Nor
        // is it kept where the vault's count moved since this unlock began: the opening then ends further down.)
        if (derived) {
            try {
                if (same(v, derived)) await store.markRooted(id, since);
                else await store.keepPortable(id, portableWrapKey(v, { chainId: await chainId(), account }), derived, since);
            } catch {
                // Not kept this time.
            }
        }
        // A RECORD FROM BEFORE THE MAKING WROTE THE CHECK VALUE OF V (above) is given it at its next opening, while V
        // is at hand. Not a vault made just now: its record has it. Once, and never replaced: the write looks at the
        // record as it is then, and what this opening read of it is looked at here only to spare the sealing. (As
        // with P: keeping it never stops a vault from opening.)
        if (record && !record.check) {
            const checkKey = stateKey(v, { chainId: await chainId(), account });
            try {
                await store.keepCheck(id, checkKey, since);
            } catch {
                // Not kept this time.
            } finally {
                checkKey.fill(0);
            }
        }
        // (FROM HERE A COUNT THAT MOVED ENDS THE OPENING, `LockedMeanwhile`: the vault was locked since this unlock
        // began, or a sign-up made it anew and the record is another vault's.)
        // (THE MARK GOES HERE, of a record that carried it: this opening is then one whose caller found the passkey to
        // be the account's, as said where the record was read.)
        if (!forNewAccount) await store.confirm(id, since);
        // (Which kind of thing opened it, now that it did: a key that opened nothing leaves the record as it was.)
        await store.noteOpenedBy(id, byKey, since);
        // V IS KEPT, AND THE VAULT OPEN FROM HERE, ONLY WHERE IT WAS NOT LOCKED SINCE THIS UNLOCK BEGAN: where it was,
        // this fails with `LockedMeanwhile` and the vault stays locked. That the passkey was just used (`fresh`) is
        // said in the same write, and so is the account's epoch this opening is held to (`Opens.stamp`, asked for
        // here and not before: a key that opened nothing has left by now). WHERE THE ONE WHO OPENS THE VAULT HAS NO
        // EPOCH TO HOLD IT TO, the asking fails here in that one's own words, and no opening is written: the vault,
        // made a moment ago or there before, stays locked (passkey/ops.ts `openVaultWith`).
        await store.remember(id, v, since, fresh, began.stamp());
        return outcome;
    } finally {
        v?.fill(0);
    }
};

const same = (a: Uint8Array, b: Uint8Array) => {
    if (a.length !== b.length) return false;
    let diff = 0;
    for (let i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
    return diff === 0;
};

/**
 * THE SETTINGS KEY of `account` in `app`, given the vault's V (the caller's,
 * and the caller wipes it): from P, the vault secret from the passkey, so
 * that it is the same on every device that has the passkey. Undefined: this
 * vault's V is not P and the passkey has not been used in this browser since
 * 2026-12-10, so P is not here yet. NOTHING IS MADE FROM A V THAT IS NOT P:
 * a key that would change the next time the passkey is used is worse than
 * none.
 */
export const settingsKeyOf = async (account: string, app: string, v: Uint8Array): Promise<Uint8Array | undefined> => {
    const scope = { chainId: await chainId(), account };
    // (`v`: the vault's V, or P itself where the dock's grant carries it: `Portable`, below.)
    const p = await portableGiven(account, v, scope.chainId);
    if (!p) return undefined;
    const ps = serviceSecret(p, scope, app);
    p.fill(0);
    try {
        return settingsKey(ps, scope, app);
    } finally {
        ps.fill(0);
    }
};

// ------------------------------------------- the account's key roots
//
// THE ACCOUNT'S KEY ROOTS AND ITS KEY IN EVERY APP (key-roots.ts; README, "Key roots"). The two root private keys
// are made here from P each time they are needed, used and wiped; they are stored nowhere. NOTHING HERE RETURNS A
// PRIVATE KEY: what goes back is the two PUBLIC roots, a KDF's output for one sealed box, or a signature. No grant
// carries a root or an app's key, so all of this works only where the vault's own storage is (keystore.ts).
// From P and never from a V that is not P: undefined where P is not in this vault yet.

/**
 * P ITSELF, not a vault's V: what the frame under the dock's pages has where the browser keeps the vault's own
 * storage from it (the dock's grant carries it: enter/grant.ts, version 2; keystore.ts `vaultForRoots`). Every
 * function below that takes a vault's `v` takes this in its place, and makes from it what it makes from the P of a
 * vault: so what is answered under the dock is what the vault's own storage answers.
 */
export class Portable extends Uint8Array {}

/** P, given the vault's V or P itself. A copy: the caller wipes it. Undefined where P is not in this vault yet. */
const portableGiven = async (account: string, v: Uint8Array, chain: Uint8Array): Promise<Uint8Array | undefined> =>
    v instanceof Portable ? Uint8Array.from(v) : store.portableOf(await idOf(account), v, portableWrapKey(v, { chainId: chain, account }));

/** P of `account`'s vault, for the dock's grant and nothing else (enter/make-grant.ts). `v`: the caller's. The caller wipes what it gets. */
export const portableForDockGrant = async (account: string, v: Uint8Array): Promise<Uint8Array | undefined> => portableGiven(account, v, await chainId());

const withRoot = async <T>(account: string, v: Uint8Array, kind: RootKind, run: (root: Xprv) => T): Promise<T | undefined> => {
    const chain = await chainId();
    const p = await portableGiven(account, v, chain);
    if (!p) return undefined;
    let root: Xprv | undefined;
    try {
        root = rootPrivate(p, chain, account, kind);
        return run(root);
    } finally {
        p.fill(0);
        root?.key.fill(0);
        root?.chainCode.fill(0);
    }
};

/** The account's two PUBLIC roots, as the chain holds them (65 bytes each). `v`: the caller's, and the caller wipes it. */
export const rootsOf = async (account: string, v: Uint8Array): Promise<{ enc: Uint8Array; sig: Uint8Array } | undefined> => {
    const enc = await withRoot(account, v, "enc", (root) => encodeXpub(publicOf(root)));
    const sig = await withRoot(account, v, "sig", (root) => encodeXpub(publicOf(root)));
    return enc && sig ? { enc, sig } : undefined;
};

/** The most boxes opened, or digests signed, in one call. */
export const MAX_APP_ITEMS = 256;

const withAppKey = async <T>(account: string, app: string, v: Uint8Array, kind: RootKind, expected: Uint8Array | undefined, run: (secret: Uint8Array, scope: AppScope) => T): Promise<T | undefined> => {
    const scope: AppScope = { chainId: await chainId(), account: accountNumber(account), app: appNumber(app) };
    return withRoot(account, v, kind, (root) => {
        // What the caller made from the chain's row, if it says: this passkey's root must be the published one.
        if (expected && !same(appPublic(publicOf(root), scope.app), expected)) throw new VaultError("expected-public-key-mismatch", "this device's passkey is not the one the account's key roots were made with");
        const secret = appPrivate(root, scope.app);
        try {
            return run(secret, scope);
        } finally {
            secret.fill(0);
        }
    });
};

// ------------------------------- each app's keys, from its own extension
//
// EACH APP'S KEYS FROM ITS OWN PRIVATE EXTENSION OF THE MASTER (app-keys.ts; packages/user/KeyRoots/
// APP-KEYS-DESIGN.md). The master is made here from P each time it is needed, used and wiped, like the roots. WHAT
// GOES BACK: a public key, an extended public key, or a KDF's output for one sealed box. Never the master, an
// extension or a private key.

/** The generation of the app-keys master: 0. There is no other, and nothing stores or carries one. */
export const GENERATION = 0;

/**
 * WHICH KEY of the account in an app a box was sealed to:
 * - `plain`: the app's own key under a label (what it published; nobody can compute it from anything published);
 * - `child`: a child of the app's own extended key under a label;
 * - `first-contact`: the app's child of the account's first-contact key (for a box sealed before the account ever
 *   opened the app);
 * - `root`: the app's child of the account's `enc` key root. THE FORM BEFORE THIS ONE: it goes with the root.
 */
export type AppKeyRef = { kind: "root" } | { kind: "plain"; label: string } | { kind: "child"; label: string; child: bigint } | { kind: "first-contact" };

const withMaster = async <T>(account: string, v: Uint8Array, run: (m: Uint8Array, whose: Whose) => T): Promise<T | undefined> => {
    const chain = await chainId();
    const p = await portableGiven(account, v, chain);
    if (!p) return undefined;
    const whose: Whose = { chainId: chain, account: accountNumber(account) };
    let m: Uint8Array | undefined;
    try {
        m = masterFrom(p, whose, GENERATION);
        return run(m, whose);
    } finally {
        p.fill(0);
        m?.fill(0);
    }
};

const withExtension = <T>(account: string, app: string, v: Uint8Array, run: (e: Uint8Array, whose: Whose, app: bigint) => T): Promise<T | undefined> =>
    withMaster(account, v, (m, whose) => {
        const number = appNumber(app);
        const e = extensionOf(m, whose, number);
        try {
            return run(e, whose, number);
        } finally {
            e.fill(0);
        }
    });

/** Safety: the sealed-run key of `account` in `app` for one module's hash is made from P, handed to `run` and wiped when it is over. Undefined: P is not here yet. */
export const withSealedRunKey = async <T>(account: string, app: string, v: Uint8Array, moduleHash: Uint8Array, run: (key: Uint8Array) => Promise<T>): Promise<T | undefined> => {
    const chain = await chainId();
    const p = await portableGiven(account, v, chain);
    if (!p) return undefined;
    let key: Uint8Array | undefined;
    try {
        key = sealedRunKey(p, { chainId: chain, account }, app, moduleHash);
        p.fill(0);
        return await run(key);
    } finally {
        p.fill(0);
        key?.fill(0);
    }
};

/** What the platform publishes for the ACCOUNT, once: its first-contact extended public key (65 bytes). Undefined: P is not here yet. */
export const accountKeysOf = (account: string, v: Uint8Array): Promise<{ firstContact: Uint8Array } | undefined> =>
    withMaster(account, v, (m, whose) => {
        const first = firstContactPrivate(m, whose);
        try {
            return { firstContact: encodeXpub(publicOf(first)) };
        } finally {
            first.key.fill(0);
            first.chainCode.fill(0);
        }
    });

/**
 * THE ASK (ask.ts; the design's 6C). Each answers public values and nothing else; undefined: P is not here yet.
 * (`answer` uses the master only before its first wait: withMaster wipes it when the call returns.)
 */
export const keyAskOf = (account: string, v: Uint8Array, asked: string, firstContact: Uint8Array, app: string, nonce: Uint8Array): Promise<Uint8Array | undefined> =>
    withMaster(account, v, (m, whose) => makeAsk(m, whose, accountNumber(asked), firstContact, appNumber(app), nonce));
export const keyAnswerOf = async (account: string, v: Uint8Array, app: string, kind: AnswerKind, asked: Uint8Array): Promise<Uint8Array | undefined> => {
    const made = await withMaster(account, v, (m, whose) => ({ answer: answerAsk(m, whose, appNumber(app), kind, asked) }));
    return made ? made.answer : undefined;
};
/** `null`: not the asked account's answer to this account's ask about this app. */
export const keyAnswerOpenedOf = async (account: string, v: Uint8Array, asked: string, firstContact: Uint8Array, app: string, answered: Uint8Array): Promise<{ kind: AnswerKind; key: Uint8Array } | null | undefined> => {
    const under = await withMaster(account, v, (m, whose) => ({ secret: answerSecret(m, whose, accountNumber(asked), firstContact, appNumber(app), answered) }));
    if (!under) return undefined;
    return (await openAnswer(under.secret, answered)) ?? null;
};

/** THE PUBLIC KEY (33 bytes) of the account's plain key in `app` under `label`. Undefined: P is not here yet. */
export const appPubOf = (account: string, app: string, v: Uint8Array, label: string): Promise<Uint8Array | undefined> =>
    withExtension(account, app, v, (e, whose, number) => {
        const d = plainPrivate(e, whose, number, label);
        try {
            return publicKeyOf(d);
        } finally {
            d.fill(0);
        }
    });

/** THE EXTENDED PUBLIC KEY (65 bytes) of the account's extended key in `app` under `label`. Undefined: P is not here yet. */
export const appXpubOf = (account: string, app: string, v: Uint8Array, label: string): Promise<Uint8Array | undefined> =>
    withExtension(account, app, v, (e, whose, number) => {
        const x = extendedPrivate(e, whose, number, label);
        try {
            return encodeXpub(publicOf(x));
        } finally {
            x.key.fill(0);
            x.chainCode.fill(0);
        }
    });

/** The private key `key` names, of `account` in `app`: made, handed to `run`, wiped. */
const withKey = <T>(account: string, app: string, v: Uint8Array, key: Exclude<AppKeyRef, { kind: "root" }>, expected: Uint8Array | undefined, run: (secret: Uint8Array, scope: AppScope) => T): Promise<T | undefined> =>
    withMaster(account, v, (m, whose) => {
        const number = appNumber(app);
        let d: Uint8Array;
        if (key.kind === "first-contact") {
            const first = firstContactPrivate(m, whose);
            try {
                d = childPrivate(first, number);
            } finally {
                first.key.fill(0);
                first.chainCode.fill(0);
            }
        } else {
            const e = extensionOf(m, whose, number);
            try {
                if (key.kind === "plain") d = plainPrivate(e, whose, number, key.label);
                else {
                    const x = extendedPrivate(e, whose, number, key.label);
                    try {
                        d = childPrivate(x, key.child);
                    } finally {
                        x.key.fill(0);
                        x.chainCode.fill(0);
                    }
                }
            } finally {
                e.fill(0);
            }
        }
        try {
            // What the caller read from the chain's row, if it says: this passkey's key must be the published one.
            if (expected && !same(publicKeyOf(d), expected)) throw new VaultError("expected-public-key-mismatch", "this device's passkey is not the one the account's keys were made with");
            return run(d, { chainId: whose.chainId, account: whose.account, app: number });
        } finally {
            d.fill(0);
        }
    });

/**
 * FOR EACH ONE-TIME KEY, THE SECRET OF ITS BOX (a KDF's output, bound to the network, the account, `app` and the
 * item's context): what the app opens that one box with. Never the shared point and never a private key. `key`:
 * which of the account's keys in `app` the boxes were sealed to. Undefined: P is not in this vault yet.
 */
export const appDecap = (account: string, app: string, v: Uint8Array, items: { eph: Uint8Array; context: Uint8Array }[], expected?: Uint8Array, key: AppKeyRef = { kind: "root" }): Promise<Uint8Array[] | undefined> =>
    key.kind === "root"
        ? withAppKey(account, app, v, "enc", expected, (secret, scope) => items.map((item) => decapsulate(secret, scope, item.context, item.eph)))
        : withKey(account, app, v, key, expected, (secret, scope) => items.map((item) => decapsulate(secret, scope, item.context, item.eph)));

/** A SIGNATURE FOR EACH DIGEST under the account's signing key in `app`, for the item's context. Undefined: P is not here yet. */
export const appSign = (account: string, app: string, v: Uint8Array, items: { digest: Uint8Array; context: Uint8Array }[], expected?: Uint8Array): Promise<Uint8Array[] | undefined> =>
    withAppKey(account, app, v, "sig", expected, (secret, scope) => items.map((item) => signFor(secret, scope, item.context, item.digest)));

// ------------------------------------------------- an app's data, sealed
//
// ALL ENCRYPTION AND DECRYPTION IS DONE HERE AND THE RESULT PASSED BACK (the
// owner, 2026-12-10): an app sends bytes and is given the sealed bytes, sends
// sealed bytes and is given the bytes; the key (the app's settings key, from
// P) never leaves this origin. What is sealed is bound to the network, the
// account, the app and a name of the app's own (the additional data), so a
// file is good only where it was made for: another app's, another account's
// or another name's does not open. The sealed bytes are ONE PACKED RECORD
// (sealed-data.ts `VaultEnvelope`): a version, the nonce, the ciphertext with
// its tag. There is no other form, and none is read.

/** The most that is sealed in one call (settings, not files), and the most a sealed block is: sealed-data.ts. */
export { MAX_SEAL, MAX_SEALED };
const SEAL_NAME = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const sealAad = (chainHex: string, account: string, app: string, name: string) => utf8ToBytes(`psibase/vault/app-data/v1\n${chainHex}:${account}\n${app}\n${name}`);
const sealKey = (key: Uint8Array, use: KeyUsage) => crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, [use]);
const checkSeal = (name: string, bytes: Uint8Array, most: number) => {
    if (typeof name !== "string" || !SEAL_NAME.test(name)) throw new VaultError("invalid-input", "That is not a name for sealed data.");
    if (!(bytes instanceof Uint8Array) || bytes.length > most) throw new VaultError("invalid-input", "That is more than is sealed at once.");
};

/**
 * WHAT IS ASKED IS HELD TO THE NAME'S RULE AND TO THE MOST BEFORE A KEY IS MADE FOR IT: data to seal to `MAX_SEAL`
 * bytes, a block to open to `MAX_SEALED`. keystore.ts asks this of `ks/seal` and `ks/open` before it makes the app's
 * key, so what is refused for its name or its size has no key made for it. `sealBytes` and `openBytes` hold the same
 * rule for whoever calls them.
 */
export const checkToSeal = (name: string, plain: Uint8Array) => checkSeal(name, plain, MAX_SEAL);
export const checkToOpen = (name: string, sealed: Uint8Array) => checkSeal(name, sealed, MAX_SEALED);

/** `plain`, sealed under `key` (the app's settings key: the caller's, and the caller wipes it) for this account, app and name. */
export const sealBytes = async (key: Uint8Array, account: string, app: string, name: string, plain: Uint8Array): Promise<Uint8Array> => {
    checkSeal(name, plain, MAX_SEAL);
    const nonce = crypto.getRandomValues(new Uint8Array(SEAL_NONCE));
    const aad = sealAad(bytesToHex(await chainId()), account, app, name);
    const ciphertext = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad as BufferSource }, await sealKey(key, "encrypt"), plain as BufferSource));
    return VaultEnvelope.encodeChecked({ version: SEAL_VERSION, nonce, ciphertext });
};

/** What `sealBytes` sealed. Throws where it was not sealed under this key for this account, app and name, or was changed. */
export const openBytes = async (key: Uint8Array, account: string, app: string, name: string, sealed: Uint8Array): Promise<Uint8Array> => {
    checkSeal(name, sealed, MAX_SEALED);
    const notSealed = () => new Error("That is not sealed data of this vault's.");
    let block: { version: number; nonce: Uint8Array; ciphertext: Uint8Array };
    try {
        // (The record and nothing beside it: a member more than its three is refused, not passed over.)
        block = VaultEnvelope.decode(sealed, { rejectUnknown: true });
    } catch {
        // (In these words only: what the reader says of the bytes is not passed on.)
        throw notSealed();
    }
    if (block.version !== SEAL_VERSION || block.ciphertext.length < SEAL_TAG) throw notSealed();
    const aad = sealAad(bytesToHex(await chainId()), account, app, name);
    try {
        return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: block.nonce as BufferSource, additionalData: aad as BufferSource }, await sealKey(key, "decrypt"), block.ciphertext as BufferSource));
    } catch {
        throw new Error("That was not sealed for this app and account, or it was changed.");
    }
};

/** Whether the passkey was used just now for the vault's page. */
export const isProved = async (account: string) => store.isProved(await idOf(account));

/** V, for one action that the passkey was just used for. */
const secretByPasskey = async (account: string): Promise<Uint8Array> => {
    const id = await idOf(account);
    if (!(await store.takeProved(id))) throw new NeedsPasskey();
    const v = await store.recall(id);
    if (!v) throw new NeedsPasskey();
    return v;
};

/** The 24 words of one of a service's hierarchies, after the passkey. */
export const phraseByPasskey = async (account: string, service: string, seed: string) => {
    const v = await secretByPasskey(account);
    try {
        const scope = { chainId: await chainId(), account };
        const contents = await store.readContents(await idOf(account), stateKey(v, scope));
        return keysFrom(v, scope, contents).phrase(service, seed);
    } finally {
        v.fill(0);
    }
};

/**
 * Takes a BIP39 phrase in as one of a service's hierarchies, under a name
 * of the imported kind, after the passkey. A name is used once: an import
 * never replaces a phrase, and never changes a key the service already has.
 */
export const importPhrase = async (account: string, service: string, name: string, text: string) => {
    const phrase = cleanPhrase(text);
    if (!phrase) throw new Error("That is not a recovery phrase: check each word and their order.");
    if (!name.startsWith(IMPORTED) || name.length > 32) throw new Error("That is not a name for an imported phrase.");
    const id = await idOf(account);
    // (The vault's count of locks, read BEFORE its secret is: what is kept again below is kept only where the vault
    // was not locked since.)
    const since = store.locksOf(await store.load(id));
    const v = await secretByPasskey(account);
    try {
        const key = stateKey(v, { chainId: await chainId(), account });
        const at = `${service}\n${name}`;
        await store.editContents(id, key, (contents) => {
            if (contents.imported[at]) throw new Error("A phrase was already brought in under that name.");
            if (Object.entries(contents.imported).some(([k, p]) => k.startsWith(`${service}\n`) && p === phrase))
                throw new Error("That phrase was brought in before.");
            contents.imported[at] = phrase;
        });
        // Usable at once, as after any passkey prompt. NOT WHERE THE VAULT WAS LOCKED MEANWHILE (its account was
        // signed out in another tab while the phrase was being kept): the phrase is kept, and the vault stays locked.
        // (The same opening, kept again: held to the account's epoch as it was. store.ts `rememberAgain`.)
        await store.rememberAgain(id, v, since).catch((e: unknown) => {
            if (!(e instanceof store.LockedMeanwhile)) throw e;
        });
    } finally {
        v.fill(0);
    }
};

// ------------------------------------------------------------ backup file
//
// The whole vault, for the user to keep wherever they like (section 9): V
// under a key made from a password. It restores the vault with no passkey,
// so it is as strong as its password.
//
// The key is made with scrypt (N = 2^17, r = 8, p = 1: about 128 MB and a
// second or two). The specification names Argon2id, with its parameters
// still open; the file says which function and parameters made it, so
// another can be added without breaking this one.
//
// In the clear beside the sealed V: which network and account the vault is of (`chainId`, `account`: the file opens
// only for those two), and `byKey: true` where the vault was last opened with the account's secret key and no
// passkey (gofractally/psibase#3314). `byKey` is a HINT and nothing else: it is read as exactly `true` or as not
// there; it decides only which of the two is asked for first once the file is read; and what makes the restored
// vault this browser's is still the account's own key or passkey, checked as ever. A file without it is asked as a
// vault with no such word is: a passkey first, with the key one press away.

const BACKUP_KIND = "psibase-vault-backup";
const SCRYPT = { N: 2 ** 17, r: 8, p: 1 };
export const MIN_PASSWORD = 12;

interface BackupFile {
    kind: typeof BACKUP_KIND;
    version: 1;
    chainId: string;
    account: string;
    /** The vault was last opened with the account's secret key: a hint for which is asked first at the restore. */
    byKey?: true;
    kdf: { name: "scrypt"; N: number; r: number; p: number; salt: string };
    nonce: string;
    data: string;
    /** The vault's encrypted state, as it is kept: its key comes from V. */
    state?: { nonce: string; data: string };
}

const backupAad = (file: Pick<BackupFile, "chainId" | "account">) =>
    utf8ToBytes(`${BACKUP_KIND}/1\n${file.chainId}:${file.account}`);

/**
 * The key a password makes with these numbers and this salt. THE NUMBERS ARE THE CALLER'S TO HAVE CHECKED: the vault's
 * own (`SCRYPT`), or a file's after `formOf`.
 */
const passwordKey = async (password: string, numbers: typeof SCRYPT, salt: Uint8Array, usage: KeyUsage) => {
    const raw = await scryptAsync(utf8ToBytes(password.normalize("NFKC")), salt, { N: numbers.N, r: numbers.r, p: numbers.p, dkLen: 32 });
    return crypto.subtle.importKey("raw", raw as BufferSource, "AES-GCM", false, [usage]);
};

/**
 * What the reader says of a file whose own form is at fault: never the password's sentence. (Every sentence the reader
 * says of a file is one of opened-with-words.ts `backupFileWords`.)
 */
const UNREADABLE = backupFileWords.unreadable;
/**
 * THE MOST WORK A FILE MAY ASK OF THE HASHING: N times r, twice what the vault itself writes (`SCRYPT`: 2^20, about
 * 128 MB). The memory the hashing takes is 128 bytes times that: a file is text from outside, and one that names more
 * is not hashed at all.
 */
const MAX_WORK = 2 ** 21;

/**
 * The bytes a field of a file holds as hex; of `bytes` bytes exactly, where that is said. Anything else is a fault of
 * the file.
 */
const fileBytes = (text: unknown, bytes?: number): Uint8Array => {
    if (typeof text !== "string" || text.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(text)) throw new Error(UNREADABLE);
    if (bytes !== undefined && text.length !== 2 * bytes) throw new Error(UNREADABLE);
    return hexToBytes(text);
};

/**
 * THE FORM OF A BACKUP FILE, CHECKED WHOLE BEFORE ITS PASSWORD IS USED (gofractally/psibase#3461). A file is input
 * from outside: every fault of ITS OWN says the file's sentence here, by these lines, and nothing of a file reaches
 * the hashing or the opening unchecked.
 *   - the key function: scrypt, by name; its numbers whole and at least 1, N a power of two and at least 2 (what the
 *     hashing takes), none above what this version reads, and N times r within `MAX_WORK`;
 *   - the salt, the nonce (12 bytes) and the sealed bytes: hex;
 *   - the state, where the file has one: its nonce and its bytes, hex. (It lies outside what the password seals.)
 * What only the password can tell (sealed bytes that were changed or cut, a network or an account written into another
 * vault's file) is not a matter of form: such a file is well formed and does not open.
 */
const formOf = (file: BackupFile) => {
    const kdf: Partial<Record<keyof BackupFile["kdf"], unknown>> | null | undefined = file.kdf;
    if (typeof kdf !== "object" || kdf === null || kdf.name !== "scrypt") throw new Error(UNREADABLE);
    const whole = (n: unknown): n is number => typeof n === "number" && Number.isInteger(n) && n >= 1;
    const { N, r, p } = kdf;
    if (!whole(N) || !whole(r) || !whole(p)) throw new Error(UNREADABLE);
    if (N > 2 ** 20 || r > 16 || p > 4 || N * r > MAX_WORK) throw new Error(UNREADABLE);
    // (A power of two, at least 2. N is at most 2^20 here.)
    if (N < 2 || (N & (N - 1)) !== 0) throw new Error(UNREADABLE);
    const state: Partial<Record<"nonce" | "data", unknown>> | null | undefined = file.state;
    if (state !== undefined && (typeof state !== "object" || state === null)) throw new Error(UNREADABLE);
    return {
        numbers: { N, r, p },
        salt: fileBytes(kdf.salt),
        nonce: fileBytes(file.nonce, 12),
        data: fileBytes(file.data),
        state: state && { nonce: fileBytes(state.nonce), data: fileBytes(state.data) },
    };
};

/** The text of a backup file for the account's vault, after the passkey. */
export const backupFile = async (account: string, password: string): Promise<string> => {
    if (password.length < MIN_PASSWORD)
        throw new Error(`A backup's password is at least ${MIN_PASSWORD} characters.`);
    const v = await secretByPasskey(account);
    try {
        const head = { chainId: bytesToHex(await chainId()), account };
        const salt = crypto.getRandomValues(new Uint8Array(16));
        const kdf = { name: "scrypt" as const, ...SCRYPT, salt: bytesToHex(salt) };
        const nonce = crypto.getRandomValues(new Uint8Array(12));
        const data = await crypto.subtle.encrypt(
            { name: "AES-GCM", iv: nonce, additionalData: backupAad(head) as BufferSource },
            await passwordKey(password, SCRYPT, salt, "encrypt"),
            v as BufferSource,
        );
        const record = await store.load(await idOf(account));
        const file: BackupFile = {
            kind: BACKUP_KIND,
            version: 1,
            ...head,
            // (What the record says opened this vault last, for the restore's first question: store.ts `opensByKey`.)
            ...(store.opensByKey(record) ? { byKey: true as const } : {}),
            kdf,
            nonce: bytesToHex(nonce),
            data: bytesToHex(new Uint8Array(data)),
        };
        const kept = record?.state;
        if (kept) file.state = { nonce: bytesToHex(kept.nonce), data: bytesToHex(kept.data) };
        return JSON.stringify(file, null, 2) + "\n";
    } finally {
        v.fill(0);
    }
};

/**
 * WHAT A BACKUP FILE OF `account`'S VAULT HOLDS, opened with its password: the vault's secret (the caller wipes it),
 * the state as the file kept it, and the file's hint of what opened the vault last (exactly `true` or not there).
 *
 * IN THIS ORDER, each with a sentence of its own: what the file is (its kind and version); whose (this network, this
 * account); ITS FORM, WHOLE (`formOf`), before the password is used; and only then the password. The one catch below
 * is around the hashing and the opening alone: whatever fails there for a well-formed file is the password's to tell.
 */
const readBackup = async (account: string, text: string, password: string): Promise<{ v: Uint8Array; state?: store.VaultRecord["state"]; byKey: boolean }> => {
    let file: BackupFile;
    try {
        file = JSON.parse(text);
    } catch {
        throw new Error(backupFileWords.notAFile);
    }
    if (file?.kind !== BACKUP_KIND || file.version !== 1) throw new Error(backupFileWords.notAFile);
    const here = bytesToHex(await chainId());
    if (file.chainId !== here) throw new Error(backupFileWords.otherNetwork);
    if (file.account !== account) throw new Error(backupFileWords.otherAccount(file.account, account));
    const form = formOf(file);
    let v: Uint8Array;
    try {
        v = new Uint8Array(
            await crypto.subtle.decrypt(
                { name: "AES-GCM", iv: form.nonce as BufferSource, additionalData: backupAad(file) as BufferSource },
                await passwordKey(password, form.numbers, form.salt, "decrypt"),
                form.data as BufferSource,
            ),
        );
    } catch {
        throw new Error(backupFileWords.wrongPassword);
    }
    if (v.length !== 32) {
        v.fill(0);
        throw new Error(backupFileWords.damaged);
    }
    return { v, state: form.state ?? undefined, byKey: file.byKey === true };
};

/**
 * READS A VAULT FROM ITS BACKUP FILE AND HOLDS ITS SECRET UNTIL THE ACCOUNT'S PASSKEY IS USED, which then wraps it
 * (`openWith`): the same secret, and so the same keys.
 *
 * WHERE THE ACCOUNT HAS NO VAULT HERE, the vault is restored: what is held is the file's secret, its state, and its
 * hint of what opened the vault last.
 *
 * WHERE IT HAS ONE (gofractally/psibase#3461: a locked vault that no passkey at hand opens), THE FILE MUST BE THIS
 * VAULT'S OWN, which it is exactly where its secret opens the record's check value (store.ts `VaultRecord.check`).
 * "The same account on the same network" is not that: an account has two vaults with two secrets once a second
 * browser made one. A file of another vault is refused in words, and so is every file where the record has no check:
 * nothing is written and nothing is held. OF THE VAULT'S OWN FILE THE SECRET ALONE IS HELD: the record's own state
 * stands (what was destroyed since the file was saved stays destroyed), and so does its mark of what opens it. The
 * vault that exists is never replaced.
 */
export const restoreVault = async (account: string, text: string, password: string) => {
    const id = await idOf(account);
    const record = await store.load(id);
    // (Before the file is read: nothing a file holds can be checked against such a record. `hasCheck` is also what the
    // vault's pages ask before they offer the file for a locked vault: what is refused here is not offered there.)
    if (record && !store.hasCheck(record)) throw new Error(backupFileWords.notCheckable);
    const read = await readBackup(account, text, password);
    try {
        if (!record) {
            // (The file's hint goes with what is held to the unlock that follows.)
            await store.holdRestore(id, read.v, read.state, read.byKey);
            return;
        }
        const checkKey = stateKey(read.v, { chainId: await chainId(), account });
        try {
            if (!(await store.opensCheck(id, checkKey, record.check))) throw new Error(backupFileWords.otherVault(account));
        } finally {
            checkKey.fill(0);
        }
        await store.holdRestore(id, read.v);
    } finally {
        read.v.fill(0);
    }
};

/** A request, made through Supervisor, to show one of a service's phrases or to take one in. */
export const ticketFor = async (kind: "export" | "import" | "destroy", account: string, service: string, seed: string) =>
    store.putTicket({ kind, vault: await idOf(account), account, service, seed });
