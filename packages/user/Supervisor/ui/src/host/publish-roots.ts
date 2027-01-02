// THE ACCOUNT'S OWN PUBLISHED KEYS, FOR THE DOCK'S PANEL: the rows, and THE PERSON'S REMOVE
// (packages/user/Vault/README.md, "Key roots"; packages/user/KeyRoots).
//
// NOTHING IS PUBLISHED FROM HERE. The account's keys (its two older key
// roots, its first-contact key, its one key in an app) are published by
// THE HOST, at the end of a transaction the person is making anyway
// (./publications.ts, which ./consent.ts holds to a pinned shape). There
// is no press that publishes and no transaction of its own for it.
//
// WHAT IS SENT FROM HERE is a REMOVE the person pressed in the dock's
// account panel (packages/user/Home): the dock's page sends this frame one
// request (`key-rows`, with `remove` and `press` true), which `rootsWhose`
// below takes from the dock's own channel and from no other page. No
// page's load, no timer and no app makes it.
// THE PRESS CARRIES WHAT ITS ROW SHOWED (`shown`: the row's own kind), and
// an app's row that is in another state by then is not touched: the list
// the person pressed in can be older than the chain (`keyRowsAsked`).
// THE PRESS IS THE DOCK'S WORD: this frame cannot see a press made in the
// page above it. The dock is the platform's own page, at its own origin,
// and sends the request only from a press the browser says the person
// made (Home main.ts, `isTrusted`).
//
// The transaction is made HERE, by this origin's own code: one action of
// `key-roots` (`removeAppKey`, `removeAccount`), sent by the account alone
// and signed by its vault. No page, plugin or message supplies a byte of
// it. EVERY OTHER WAY to send an action of `key-roots` stays closed: the
// service is on the denylist of ./consent.ts.
// (These two modules of the shared library, from their source: they import nothing, and the frame takes nothing else with them. Of the library's entry `./tapos`, the head's type alone.)
import { limitDoesNotCover } from "../../../../CommonApi/common/packages/common-lib/src/refusal";
import { signatureBudget, whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import type { SigningHead } from "@psibase/common-lib/tapos";
import { hashHeader } from "../hash-header";
import { failure } from "./failure";
import type { AppKeySaid } from "./app-keys";
import { DOCK_APP } from "./origin";
import { OpenHeldUp } from "./tables";
import { storedChecker } from "../stored-checker";
import { bytesExactly, isBytes } from "../../../../Vault/ui/src/keystore-wire";
import { accountNumber, numbered, packSignedTransaction, packTransaction, sentBy } from "./transaction";
import * as psio from "../../../../../../external/psio/js/src/index";

/** The service that holds the roots. */
export const KEY_ROOTS = "key-roots";
/**
 * THE NETWORK HAS NO KEY DIRECTORY (the node has no such service: its host answered the read of the rows 404). How
 * `rows` says so; the dock that is told it shows no key rows and asks for none while its page lives (Home's main.ts
 * reads this word at the start of the refusal). Nothing is asked to find it out: it is the answer to the one read
 * the panel makes on any chain, and the dock's look at its start reads the frame's marks only (`marked`).
 */
export const NO_DIRECTORY = "no-directory";

/** One of the account's own published keys, an app each (`key-roots`' `AppKey` row): 1 a plain key, 2 an extended one. */
/** `kind` 0: NO ROW, and the person's remove holds: this device keeps a mark of it (`hold`), and while that mark is there the host adds no row of the app's to a transaction (./publications.ts). */
/**
 * `other`: THE ROW HOLDS A KEY THIS DEVICE'S PASSKEY DOES NOT MAKE (the host learnt it when it would have published,
 * ./publications.ts): what is sealed to it cannot be opened here. THE ACCOUNT'S OWN ROW is listed only then, as the
 * app `ACCOUNT_ROW` with `kind` `KIND_ACCOUNT`.
 */
export type KeyRow = { app: string; kind: number; other?: true };
/** The account's own row (its first-contact key) among the rows: no app's name. */
export const ACCOUNT_ROW = "";
export const KIND_ACCOUNT = 3;
/**
 * THE ACCOUNT'S TWO OLDER KEY ROOTS among the rows, listed ONLY where the chain holds a pair this device's passkey
 * does not make (`other`): no app's name either, told from the account's own row by its kind. It has no removal:
 * the directory never removes roots, and this origin sends no replacement of them.
 */
export const KIND_ROOTS = 4;
/** `key-roots::removeAppKey`'s argument, as the service reads it. */
const RemoveArgs = psio.record("removeAppKey", { app: psio.u64 });
/** `key-roots::removeAccount`'s arguments: none. */
const NoArgs = psio.record("removeAccount", {});
export const packRemoveAccount = (): Uint8Array => NoArgs.encodeChecked({});

export type RootsDoors = {
    /** The chain's id, hex. */
    chain: string;
    /**
     * The vault's frame beside this one, asked as Supervisor's own `host` FOR THE ACCOUNT'S PUBLIC KEYS AS IT MAKES
     * THEM NOW, to be compared with the chain's: the keys of its answer are bytes, as the vault answered them
     * (../vault-client.ts), and the chain's hex is made bytes where it is read.
     */
    vault(request: { op: "ks/account-keys"; account: string } | { op: "ks/roots"; account: string } | { op: "ks/app-pub" | "ks/app-xpub"; account: string; app: string; label: string }): Promise<AppKeySaid>;
    /**
     * The vault's frame beside this one, asked as Supervisor's own `host` TO SIGN: the digest and the key are bytes
     * and the message carries them as they are (../vault-client.ts); the `signature` of its answer is 64 bytes.
     */
    sign(request: { op: "ks/sign"; digest: Uint8Array; publicKey: Uint8Array }): Promise<AppKeySaid>;
    /** The account's OWN published keys, an app each (`key-roots`' `myAppKeys`, asked with the account's token). Throws where they cannot be read. */
    rows(account: string): Promise<KeyRow[]>;
    /**
     * The key the account signs with, as the chain has it: the key (DER, the record's bytes), and WHAT THE ACCOUNT'S
     * RECORD ANSWERED BESIDE IT for the checker the chain holds with that key, as it came (gofractally/psibase#3275;
     * a record that gave none: none here, and no other takes its place). ../stored-checker.ts makes the claim's
     * verifier of it.
     */
    activeKey(account: string): Promise<{ checker: unknown; der: Uint8Array }>;
    /** The chain's head as a signer needs it (`GET /common/tapos/head`: the node's packed `SigningHead`), asked of the node now. Throws where it gave none. */
    head(): Promise<SigningHead>;
    /**
     * Sends the signed transaction and waits for its block. Throws with the node's reason where THE NODE REFUSED it
     * (it answered that the transaction did not apply and will not), and throws `OutcomeUnknown` where nothing
     * answered says either that it applied or that it will not.
     */
    push(signed: Uint8Array): Promise<void>;
    /** Whether the account has its own row (`key-roots`' `Account`: the first-contact key). Throws where that cannot be read. */
    accountRow(account: string): Promise<boolean>;
    /** The apps whose row the host marked as holding a key this device's passkey does not make (`ACCOUNT_ROW`: the account's own). */
    others(account: string): Promise<string[]>;
    /**
     * WHETHER THE ROW THE CHAIN HOLDS NOW for `app` (`ACCOUNT_ROW`: the account's own) HOLDS THE KEY THIS DEVICE'S
     * VAULT MAKES: read from the chain and asked of the vault at this moment, not remembered. Undefined where it
     * cannot be told (no row, a vault that does not say, a directory that does not answer).
     */
    mine(account: string, app: string): Promise<boolean | undefined>;
    /** Whether the host marked the account's OLDER KEY ROOTS as a pair this device's passkey does not make (./publications.ts `ROOTS_MARK_KEY`). */
    rootsMarked(account: string): Promise<boolean>;
    /**
     * WHETHER THE PAIR OF OLDER KEY ROOTS THE CHAIN HOLDS NOW IS THE ONE THIS DEVICE'S VAULT MAKES: read and asked at
     * this moment, as `mine` is. Undefined where it cannot be told (no pair, a vault that does not say, no answer).
     */
    rootsMine(account: string): Promise<boolean | undefined>;
    /**
     * THE HOLD of a row the person removed (the host's mark `removed`, ./publications.ts): `hold` writes it, `release`
     * takes it away (and with it whatever this device believed of the row), `held` says the apps that have it.
     */
    hold(account: string, app: string): Promise<void>;
    release(account: string, app: string): Promise<void>;
    held(account: string): Promise<string[]>;
    /**
     * THE MARK OF ONE NAMED APP, READ BY THE APP'S OWN KEY: `removed` (the person's hold), `other` (the host marked its
     * row as holding a key this device's passkey does not make), or neither. ONE ROW, whatever the two lists show: they
     * are one page, and an app they do not reach is answered here as any other.
     */
    markFor(account: string, app: string): Promise<"removed" | "other" | undefined>;
    /** Milliseconds. */
    now(): number;
};

/**
 * THE ROW A `key-rows` REQUEST NAMES, AND WHAT IT SHOWED when the person pressed it: `app` (`ACCOUNT_ROW`: the
 * account's own) and `shown`, THE ROW'S OWN `kind` AS THE DOCK'S PANEL WAS GIVEN IT (0: no row, held; any other: a
 * row with a key). `shown` undefined: the request said nothing of it, or what is no number.
 * `other`: THE ROW WAS SHOWN AS HOLDING A KEY THIS DEVICE'S PASSKEY DOES NOT MAKE (the row's own `other`).
 */
export type PressedRow = { app: string; shown: number | undefined; other: boolean };
export type RootsWhose = { ok: true; account: string; press: boolean; row: PressedRow | undefined } | { ok: false; code: "refused" | "another-account"; message: string };
/**
 * Whose keys a `key-rows` request is about, whether it carries the person's press and which row it names, or why it
 * is not taken. `sessionApp`: the app of the origin that posted; `channel`: what this frame made the channel as;
 * `user`: whom the channel's host runs as. ONLY THE DOCK'S OWN CHANNEL (not an app's page at its own address, not an
 * app's page the dock shows), only for the account it runs as; and a `press` that is not the boolean `true`
 * is no press. THE ROW: `remove` where it is text (else none is named), with `shown` where it is a number (else
 * nothing is said of what the row showed: no text and no truth value is read as a kind), and `other` only where it
 * is the boolean `true`.
 */
export const rootsWhose = (sessionApp: string, channel: { app: string; shell?: string }, user: string | undefined, request: { as: unknown; press?: unknown; remove?: unknown; shown?: unknown; other?: unknown }): RootsWhose => {
    if (sessionApp !== DOCK_APP || channel.app !== DOCK_APP || channel.shell !== undefined)
        return { ok: false, code: "refused", message: "only the dock's own panel asks about an account's published keys" };
    if (!user || typeof request.as !== "string" || request.as !== user) return { ok: false, code: "another-account", message: "this page is not signed in as that account" };
    const row = typeof request.remove === "string" ? { app: request.remove, shown: typeof request.shown === "number" ? request.shown : undefined, other: request.other === true } : undefined;
    return { ok: true, account: user, press: request.press === true, row };
};

/**
 * THE NODE REFUSED THE PUSH: what the doors' `push` threw where it is no `OutcomeUnknown`, whole. `sendAlone` answers
 * it and does not throw it, so that no caller takes it for a failure from before the push: it is the one failure
 * after which the row is looked for before anything is undone (`thereAfter`).
 */
class Refused {
    constructor(readonly failed: unknown) {}
}
/**
 * ONE TRANSACTION OF ONE ACTION of `key-roots`, sent by `account` alone: what THE PERSON'S PRESS in the dock's panel
 * asked for, and nothing else calls this. Hash mode (signed by the vault and sent at once). True: it was sent and is
 * in a block. False: the vault did not sign (it keeps no key for the one the chain has), and nothing was sent.
 * `Refused`: the node refused the push. Throws where the chain could not be read and where the vault answered what is
 * no signature (its answer was not understood): nothing was sent then. Throws `OutcomeUnknown` where the push left
 * for the node and nothing answered says what became of it.
 * THE PUSH IS THE ONE STEP AFTER WHICH SOMETHING MAY HAVE LEFT FOR THE NODE: every failure before it has sent
 * nothing. Of the push's own failures, `OutcomeUnknown` is the one after which the transaction may still apply
 * (it lives the 8 seconds said below); every other is the node's refusal, which speaks for the request it answers
 * (./publish-roots-doors.ts `pushSaid` says where that is the transaction's own outcome).
 *
 * THE ORDER (doc/consensus/claims.md, section 8): the press came first; the chain's head is read here, once; the
 * transaction is built for it (the block its header names, 8 seconds of life from the head's time, the budget for
 * its one signature); the vault signs the hash for that head's block and the transaction's id; the push. The vault
 * asks the person nothing to sign: it signs or it does not.
 */
const sendAlone = async (account: string, method: string, data: Uint8Array, doors: RootsDoors): Promise<boolean | Refused> => {
    const [key, head] = await Promise.all([doors.activeKey(account), doors.head()]);
    // (The claim's checker is the one the record holds beside the key. A record that gave none: nothing is signed.)
    const checker = storedChecker(key.checker);
    if (checker === undefined || !isBytes(key.der) || key.der.length === 0) throw new Error(failure("host", "the account's key could not be read"));
    // (A budget of 0 with a claim is refused by every node: where the chain's limit gives none, nothing is signed.)
    const claimBudget = signatureBudget(head.claimGasLimit, head.claimGasSetup, 1);
    if (claimBudget === null) throw new Error(failure("host", `${limitDoesNotCover(1)}: nothing was signed`));
    const transaction = packTransaction(
        // (The three names this file holds itself, numbered once, here: ./transaction.ts `numbered`, `sentBy`.)
        sentBy(account, [numbered({ service: KEY_ROOTS, method, data })]),
        // (The header of a transaction signed and sent at once: this package's one statement of it, ../hash-header.ts.)
        hashHeader(head, claimBudget),
        [{ verifier: checker, data: key.der }],
    );
    const { signedHash } = await whatAKeySigns(transaction, head);
    // (The digest and the key are held here as bytes and are handed on as bytes: no text is made of them.)
    const signed = await doors.sign({ op: "ks/sign", digest: signedHash, publicKey: key.der });
    // THE VAULT DID NOT SIGN: the caller says so, in its own words and under its own code.
    if (!signed.ok) return false;
    let signature: Uint8Array;
    try {
        // (Exactly 64 bytes, read by what the value is: text, or another size, is no signature and is not made one.)
        signature = bytesExactly((signed.value as { signature?: unknown } | null | undefined)?.signature, 64, "the signature");
    } catch (e) {
        // THE VAULT ANSWERED, AND WHAT IT ANSWERED IS NO SIGNATURE: another failure than a vault that did not sign
        // (no passkey mends it), said as the other roads that have the vault sign say it (../supervisor.ts).
        throw new Error(failure("host", `the vault's answer was not understood (${(e as Error).message}): nothing was sent. Load the page again.`));
    }
    try {
        await doors.push(packSignedTransaction(transaction, [signature]));
    } catch (e) {
        if (e instanceof OutcomeUnknown) throw e;
        return new Refused(e);
    }
    return true;
};
/**
 * AFTER THE NODE REFUSED A REMOVE: ONE READ OF WHETHER THE ROW IS STILL THERE, before anything is undone or said for
 * the refusal. The refusal speaks for the request it answers, and says nothing of an earlier arrival of the same
 * bytes: a second arrival after the transaction's time is refused as expired also where the first applied
 * (./publish-roots-doors.ts `pushSaid`). This frame sends the bytes once; the read is here so that nothing between
 * it and the node makes a refused Remove of one that applied.
 * `there`: the read of that row. TRUE, THE ROW IS THERE: the caller goes on as for a refusal. FALSE, THE ROW IS GONE
 * (by this Remove or by another device's): the caller goes on as after a Remove that applied. THE READ FAILS: this
 * throws `RefusedUnread` in the refusal's own words, the read's failure its cause; nothing is undone, and the dock
 * is told under a code of its own (`keyRowsFailed`).
 */
const thereAfter = async (refused: Refused, there: () => Promise<boolean>): Promise<boolean> => {
    try {
        return await there();
    } catch (cause) {
        throw new RefusedUnread(refused.failed, cause);
    }
};

/** The packed argument of `removeAppKey`; undefined: `app` is not an account's name. */
export const packRemove = (app: string): Uint8Array | undefined => {
    const number = accountNumber(app);
    return number === undefined ? undefined : RemoveArgs.encodeChecked({ app: number });
};

/**
 * THIS DEVICE'S MARK OF THE PRESSED ROW COULD NOT BE READ OR CHANGED, AND NOTHING WAS SENT: the press fails in this
 * sentence of the host's, whichever of the marks' doors failed and whatever its words were:
 *   "what this device remembers of that key could not be read or changed just now: nothing was sent."
 * WHAT A PERSON CAN DO IS SAID ONLY FOR THE CAUSE IT IS TRUE OF. Where the store's open is held up by another
 * connection (./tables.ts `OpenHeldUp`: told by its kind, never by its words) the three steps follow the sentence:
 *   "Close the other tabs of this network, load this page again, then press again."
 * FOR EVERY OTHER CAUSE (the open's own error, a read or a write that aborts) THE SENTENCE STANDS ALONE: the steps
 * are the held-up open's, and the store tells no other cause by its kind.
 * (The dock's panel puts a few words of its own before it and cuts the line at 200 characters: the longer form
 * passes that cut whole.) The door's failure is its `cause`: the store's own words, which go to the console
 * (`keyRowsFailed`) and not to the person.
 */
const UNKEPT = "what this device remembers of that key could not be read or changed just now: nothing was sent.";
const UNKEPT_STEPS = "Close the other tabs of this network, load this page again, then press again.";
const unkept = (cause: unknown) => new Error(failure("host", cause instanceof OpenHeldUp ? `${UNKEPT} ${UNKEPT_STEPS}` : UNKEPT), { cause });
/** What `door` answers; where it fails, `unkept` in its place. ONLY FOR A DOOR ASKED BEFORE ANYTHING IS SENT: the sentence says that nothing was. */
const beforeSending = async <T>(door: () => Promise<T>): Promise<T> => {
    try {
        return await door();
    } catch (e) {
        throw unkept(e);
    }
};
/**
 * A MARK THAT COULD NOT BE TAKEN AWAY AFTER ITS ROW'S REMOVE WAS SENT AND APPLIED: the press does not fail for it
 * (the row is gone, and the rows answered after it say so). The store's words go to the console.
 * WHAT THE MARK THAT STAYS DOES. It lapses a day after it was written (./publications.ts `markOf`), and until
 * then the host goes by it: the app's `app_publish` is answered "another passkey's key" and no row of this
 * device's is added to a transaction, though the row is gone and the sentence under it said the key may then be
 * published. THE DOCK'S LISTS READ THE MARK WITH NO LAPSE (`others`, ./publications.ts `isOtherMark`): a row that
 * is on the chain for the app while the mark is there is listed as another passkey's key.
 */
const unlifted = (e: unknown) => console.debug("client host: a published key was removed, and this device's mark of it could not be taken away:", e);
/**
 * THE PRESSED ROW IS NOT IN THE STATE ITS PRESS SAYS IT SHOWED: NOTHING IS SENT, NOTHING IS SIGNED AND NO HOLD IS
 * WRITTEN, and the press fails in this one sentence. (What `keyRowsAsked` does before it throws this: it reads the
 * chain's rows and this device's mark of the app; where that mark says the row holds another passkey's key it asks
 * the vault for the key it makes, which is no signature, and reads the chain's row for the key in it; and where the
 * press showed the row as another passkey's key, a mark it finds stale by that it takes away.) The person
 * reads it as it is: it has no kind word before it, and the dock's panel puts none there (the dock knows this
 * failure by the answer's code, `keyRowsFailed`, never by these words).
 */
export class ListChanged extends Error {
    constructor() {
        super("The list changed; look again.");
    }
}
/**
 * A PUSH WHOSE OUTCOME IS NOT KNOWN: the signed transaction left for the node, or may have, and nothing answered
 * says that it applied or that it will not (no answer at all; an answer that could not be read; an answer of
 * something on the way; the node's status 500 where it is not a service's refusal in the node's refusal object; the
 * node's own word that it stopped waiting). The transaction lives 8 seconds (`sendAlone`)
 * and MAY STILL APPLY. The doors' `push` throws this for it, and a plain failure for what the node refused. The
 * dock knows it by the answer's code (`keyRowsFailed`), never by its words.
 */
export class OutcomeUnknown extends Error {}
/**
 * THE NODE REFUSED A REMOVE, AND THE READ OF ITS ROW THAT FOLLOWS A REFUSAL FAILED (`thereAfter`): whether the key
 * was removed is not known, and nothing was undone (an own key's hold stays, a wrong key's mark stays). IT IS NO
 * `OutcomeUnknown`: of that one the transaction may still apply, and here the node answered; where its answer is an
 * expiry nothing can apply any more, and the row is gone or it is there. Its words are what the node refused with;
 * the read's failure is its cause. The dock is told under a code of its own (`keyRowsFailed`), by which its panel
 * says so without "may still happen".
 */
export class RefusedUnread extends Error {
    constructor(refused: unknown, cause: unknown) {
        super(String((refused as Error)?.message ?? refused), { cause });
    }
}
/**
 * THE REMOVE FAILED WITH THE ROW AS IT WAS (nothing left for the node; or the node refused, and the row read after
 * the refusal is still there), AND THE HOLD THIS PRESS WROTE COULD NOT BE TAKEN BACK: the key
 * is as it was, and this device keeps the app from publishing it. Its words are what the send failed with; the
 * store's failure is its cause. The dock is told under a code of its own (`keyRowsFailed`), by which its panel says
 * the state after those words.
 */
export class HoldStands extends Error {
    constructor(failed: unknown, cause: unknown) {
        super(String((failed as Error)?.message ?? failed), { cause });
    }
}
/**
 * WHAT THE DOCK IS TOLD of a `key-rows` request that failed (./frame.ts): the failure's words, cut at 200
 * characters, under a code. `changed`: the press was refused because the list changed (`ListChanged`).
 * `not-known`: a Remove left for the node and its outcome is not known (`OutcomeUnknown`). `hold-stands`: a Remove
 * failed with the row as it was, and this press's own hold could not be taken back (`HoldStands`).
 * `refused-unread`: the node refused a Remove, and its row could not then be read (`RefusedUnread`).
 * `unavailable`: every other failure. THE CODE GOES BY THE FAILURE'S KIND, never by its words. A failure that
 * carries another as its cause (`unkept`, `HoldStands`, `RefusedUnread`) has that one written to the console.
 */
export const keyRowsFailed = (e: unknown): { code: "changed" | "not-known" | "hold-stands" | "refused-unread" | "unavailable"; message: string } => {
    if (e instanceof Error && e.cause !== undefined) console.debug("client host: the press on a published key failed, and what it failed with:", e.cause);
    const code = e instanceof ListChanged ? "changed" : e instanceof OutcomeUnknown ? "not-known" : e instanceof HoldStands ? "hold-stands" : e instanceof RefusedUnread ? "refused-unread" : "unavailable";
    return { code, message: String((e as Error)?.message ?? e).slice(0, 200) };
};

/**
 * THE ACCOUNT'S OWN PUBLISHED KEYS, for the dock's panel (the `key-rows` request): the rows as the chain has them.
 * `row` WITH THE PERSON'S PRESS, where the row showed a key: that app's row is removed first, by one transaction of
 * the account's (`removeAppKey`), AND HELD (the app does not publish it again from this device); the rows are read
 * again, and a held app with no row is listed with `kind` 0. The press on such an app (its row showed `kind` 0)
 * LIFTS THE HOLD and sends nothing.
 * WHAT TAKES A HOLD AWAY: that press ("Publish again"); and the taking back of a hold that the very press wrote,
 * where its Remove failed and the row is known to be as it was (nothing left for the node; or the node refused, and
 * the row, read after the refusal, is still there). Nothing else here does: a hold that stood before the press
 * stays, and so do the hold of a Remove whose outcome is not known and the hold of a Remove the node refused whose
 * row is gone or could not be read.
 * Without a press nothing is sent and nothing changes, whatever is named. THE VAULT SIGNS FOR A REMOVE AND FOR
 * NOTHING ELSE; where a mark says a row holds another passkey's key it is asked for the key it makes, to tell whose
 * key the row holds. (A key published again from the same passkey is the same key: removing makes no new one.)
 *
 * THE PRESS IS DONE ONLY WHILE THE APP'S ROW IS IN THE STATE IT SHOWED (`row.shown`): the list the person pressed in
 * can be older than the chain (another device published the row again, or removed it), and the same button would
 * then do the other thing. A row shown with a key (`shown` not 0) is removed only while the chain has a row for the
 * app; a hold is lifted (`shown` 0) only while the chain has no row and this device holds. IN EVERY OTHER STATE
 * it throws `ListChanged`, and NOTHING IS SENT, NOTHING IS SIGNED AND NO HOLD IS WRITTEN.
 * WHAT IS READ FOR THAT, all of it before a hold is written, anything is signed or anything is sent: the chain's
 * rows, once, for whether the app has a row; then this device's mark of the app, by its own key, with a row and
 * with none alike; and, where the mark says the row holds another passkey's key, WHOSE KEY THE ROW HOLDS: the vault
 * is asked for the key it makes (it signs nothing for that), and the chain's row is read a second time, for the key
 * in it. What is then done goes by what these said: the rows are not read again before the send.
 * ONE THING IS CHANGED BEFORE A REFUSAL: at the press on a row shown as another passkey's key, a mark found stale
 * is taken away (below).
 * A PRESS THAT SAYS NOTHING OF WHAT ITS ROW SHOWED is not done either, whatever the state is: before anything is
 * read it fails in a sentence of its own, a plain failure (the list did not change: it is no `ListChanged`).
 * WHOSE KEY THE ROW WAS SHOWN AS HOLDING (`row.other`) IS COMPARED AS WELL. A row shown as another passkey's key is
 * removed (and not held) only while it holds one: where no mark says so any more the press is refused; where the
 * mark is stale (the row holds this device's key) THE MARK IS TAKEN AWAY and the press is refused; where it cannot
 * be told whose key it is, the press fails in a sentence of its own and nothing is removed. A row shown as this
 * device's own that holds another passkey's key is refused where the list would now show it so (a row past the
 * lists' one page of marks is never shown so, and its Remove is a wrong key's: removed, not held).
 * THE ACCOUNT'S OWN ROW is not compared: its one button removes a key that is not this device's or removes nothing,
 * whatever the list was when it was pressed. (A press on it that says nothing of what was shown is refused as any.)
 *
 * Throws where the rows could not be read, this device's mark of the pressed row could not be read or changed
 * before anything was sent (`unkept`: the host's sentence for it, followed by what to do only where the store's
 * open is held up; nothing is sent then), the vault did not sign
 * (`vault-locked`), its answer was not understood, or the chain refused and the row is still there;
 * `OutcomeUnknown` where a Remove left for the node and its outcome is not known, and `RefusedUnread` where the
 * node refused a Remove and its row could not then be read (each of an app's own key, of a wrong key and of the
 * account's own row alike: no mark is written or taken away after it); and `HoldStands` where the Remove of this
 * device's own key failed with the row as it was and the hold this press wrote could not be taken back.
 * A REMOVE THE NODE REFUSED IS FOLLOWED BY ONE READ OF ITS ROW (`thereAfter`: the rows for an app's row, `accountRow`
 * for the account's own), and WHERE THE ROW IS GONE THE PRESS DOES NOT FAIL: the rows are answered as after a Remove
 * that applied (an own key's hold stays; a wrong key's mark is taken away).
 * A MARK THAT CANNOT BE TAKEN AWAY ONCE ITS ROW'S REMOVE WAS SENT AND APPLIED is no failure of the press: the rows
 * are answered as they are read after it (`unlifted`).
 */
export const keyRowsAsked = async (account: string, row: PressedRow | undefined, press: boolean, doors: RootsDoors, marked = false): Promise<KeyRow[]> => {
    if (accountNumber(account) === undefined) throw new Error(failure("host", "not an account"));
    // (A press is the boolean and a row: one without the other only reads.)
    const pressed = press === true ? row : undefined;
    const others = () => doors.others(account).catch(() => [] as string[]);
    // THE DOCK'S LOOK AT ITS START (`marked`): for its notice of a key that is not this device's, and that is known
    // only from a mark this device wrote. No mark: no rows, and NOTHING IS ASKED OF THE NODE (a network with no key
    // directory is never asked for one by a dock that merely started).
    if (marked && !pressed && (await others()).length === 0 && !(await doors.rootsMarked(account).catch(() => false))) return [];
    const unsigned = () => new Error(failure("vault-locked", "this device's vault could not sign for the account just now: nothing was sent"));
    // A MARK IS THIS DEVICE'S MEMORY AND CAN BE STALE (the wrong key was removed elsewhere and this device's
    // published since). So "it is a wrong key" is the mark AND what the chain and the vault say NOW: only a row
    // known not to hold this device's key is removed as one. Where that cannot be told, it is not.
    // THE MARK OF AN APP THAT IS NAMED IS READ BY ITS OWN KEY (`markFor`), at the press on its row and at the press
    // on a removed app below, never looked up in a list: the lists are one page, and what a Remove does to an app
    // does not turn on them. (The list is asked on one road only, and only for whether the press is refused: below.)
    // AN APP'S MARK THAT CANNOT BE READ IS NOT "NO MARK": THE PRESS ON AN APP'S ROW FAILS THEN (`unkept`), before
    // anything is written or sent. (Taken for none, the Remove of a row that holds another passkey's key was
    // made as that of this device's own key, and held.) What the chain and the vault say now is another matter:
    // where THAT cannot be told the row is not removed as a wrong one, as said above.
    // The press on THE ACCOUNT'S OWN ROW, below, does not read its mark so: it looks for it in the list (`others`),
    // where a read that fails is an empty list, so at an unread mark that press removes nothing, sends nothing and
    // does not fail for it, and the rows answered show the account's own row only where the list could be read by then.
    /** WHOSE KEY A ROW HOLDS COULD NOT BE TOLD AT THE PRESS (the vault or the chain did not say), on a row shown as holding another passkey's key: nothing is removed, and this is the one sentence for it. */
    const untold = () => new Error(failure("host", "whether that key is this device's could not be told just now: nothing was removed"));
    // A PRESS THAT SAYS NOTHING OF WHAT ITS ROW SHOWED is not done, whichever row it names and whatever the state is:
    // there is one convention, and no second road for a page that says none (Home's dock says it with every press;
    // a page that says none is another build's). Nothing is read before this.
    // IT FAILS IN A SENTENCE OF ITS OWN, A PLAIN FAILURE, and not as `ListChanged`: the list did not change, and
    // looking again shows the same. The dock's panel puts its few words before the sentence as before any failure,
    // and the sentence passes the panel's cut whole after them.
    if (pressed && pressed.shown === undefined) throw new Error(failure("host", "nothing was done, because this page did not say what the list showed when the button was pressed. Load this page again."));
    if (pressed?.app === ACCOUNT_ROW) {
        // THE ACCOUNT'S OWN ROW goes only where it holds a key this device's passkey does not make, and it is there.
        // NO HOLD: the person removed a WRONG key. The mark is taken away, so that the host reads the row again
        // and may add this device's key to a transaction the person makes later (./publications.ts says which).
        if ((await others()).includes(ACCOUNT_ROW) && (await doors.accountRow(account))) {
            const mine = await doors.mine(account, ACCOUNT_ROW).catch(() => undefined);
            if (mine === false) {
                const sent = await sendAlone(account, "removeAccount", packRemoveAccount(), doors);
                if (sent === false) throw unsigned();
                // THE NODE REFUSED: THE ACCOUNT'S OWN ROW IS LOOKED FOR, by the read that said above that it is
                // there (`accountRow`). THERE: the press fails with the refusal, and the mark stays. GONE: as after
                // a Remove that applied. NOT READ: `RefusedUnread`, and the mark stays (`thereAfter`).
                if (sent !== true && (await thereAfter(sent, () => doors.accountRow(account)))) throw sent.failed;
                await doors.release(account, ACCOUNT_ROW).catch(unlifted);
            } else if (mine === true) {
                // (The mark was stale: the row holds this device's key. Nothing is removed; the mark goes.)
                await beforeSending(() => doors.release(account, ACCOUNT_ROW));
            } else throw untold();
        }
    } else if (pressed) {
        const remove = pressed.app;
        const data = packRemove(remove);
        if (!data) throw new Error(failure("host", "not an app"));
        // THE LOOK AT THE ROWS that says whether the app has a row, and that the press then goes by (the rows are
        // not read again before the send; whose key a row holds is another read of the chain, `mine` below).
        // A ROW WAS SHOWN (`shown` not 0) AND THERE IS NONE, or NONE WAS SHOWN AND THERE IS ONE: the list changed,
        // and nothing is read further, written or sent.
        const listed = () => doors.rows(account).then((rows) => rows.some((row) => row.app === remove));
        const there = await listed();
        if (there !== (pressed.shown !== 0)) throw new ListChanged();
        if (there) {
            // THE APP'S MARK, BY ITS OWN KEY; and, where it says the row holds another passkey's key, WHAT THE CHAIN
            // AND THE VAULT SAY NOW (the vault is asked for the key it makes; it is asked to sign nothing).
            const mark = await beforeSending(() => doors.markFor(account, remove));
            const mine = mark === "other" ? await doors.mine(account, remove).catch(() => undefined) : undefined;
            const wrong = mark === "other" && mine === false;
            // WHOSE KEY THE ROW WAS SHOWN AS HOLDING IS COMPARED TOO, and THE PRESS IS REFUSED WHERE THE LIST WOULD
            // NOW SHOW THE ROW AS THE OTHER THING. The sentence says "look again", so it is said only where looking
            // again shows something else; and the list says "another passkey's key" by the mark alone, for the
            // marks of its one page (`others`).
            if (pressed.other) {
                // SHOWN AS ANOTHER PASSKEY'S KEY, and no mark says so by now: the list shows an ordinary row.
                if (mark !== "other") throw new ListChanged();
                // WHOSE KEY IT IS CANNOT BE TOLD: nothing is removed. (Removed then, it would be removed as this
                // device's own and held, under a row that said the app may publish this device's key.)
                if (mine === undefined) throw untold();
                // THE MARK IS STALE (the row holds this device's key): IT IS TAKEN AWAY, and the press is refused.
                // With the mark left, the list read again is the same and the sentence untrue. Nothing is sent and
                // no hold is written; the rows answered after it show an ordinary row. (The account's own row's
                // stale mark goes the same way, above.)
                if (mine) {
                    await beforeSending(() => doors.release(account, remove));
                    throw new ListChanged();
                }
            } else if (wrong && (await beforeSending(() => doors.others(account))).includes(remove)) {
                // SHOWN AS THIS DEVICE'S OWN, AND IT HOLDS ANOTHER PASSKEY'S KEY, which the list now shows: refused.
                // (A row past the lists' one page of marks is never shown so: its Remove goes on, as a wrong key's.)
                throw new ListChanged();
            }
            if (wrong) {
                // A WRONG KEY REMOVED DOES NOT HOLD: the mark is taken away, and the app may then publish this
                // device's key: its plugin asks, and the row may ride a transaction the person makes there
                // (./publications.ts says which).
                const sent = await sendAlone(account, "removeAppKey", data, doors);
                if (sent === false) throw unsigned();
                // THE NODE REFUSED: THE APP'S ROW IS LOOKED FOR among the rows, read again. THERE: the press fails
                // with the refusal, and the mark stays. GONE: as after a Remove that applied. NOT READ:
                // `RefusedUnread`, and the mark stays (`thereAfter`).
                if (sent !== true && (await thereAfter(sent, listed))) throw sent.failed;
                await doors.release(account, remove).catch(unlifted);
            } else {
                // THE REMOVE OF THIS DEVICE'S OWN KEY HOLDS: while the mark is there the app's plugin is answered
                // `removed` and no row of the app's is added to a transaction (./publications.ts). THE HOLD IS
                // WRITTEN FIRST, so that a frame closed while the transaction is out leaves the row held, never
                // removed and free to come back.
                // IT IS TAKEN BACK ONLY WHERE THE ROW IS KNOWN TO BE AS IT WAS: nothing left for the node (the vault
                // did not sign; a failure from before the push), or THE NODE REFUSED AND THE ROW, READ AFTER THE
                // REFUSAL, IS STILL THERE. AND ONLY WHERE THIS PRESS WROTE IT: a hold that stood before the press
                // (the mark read above says so; its row came back by another device) is the person's earlier Remove
                // and stays, whatever the send does.
                // THE NODE REFUSED, AND THE ROW IS GONE (by this Remove or by another device's): THE HOLD STAYS,
                // which is what a Remove leaves, and the rows are answered as after a Remove that applied. Taken
                // back there, the app would publish the key again over a Remove that applied.
                // THE NODE REFUSED, AND THE ROWS COULD NOT BE READ: the hold stays, and the press fails as
                // `RefusedUnread` (`thereAfter`). A failure from before the push sent nothing, and no row is read
                // for it.
                // AN OUTCOME THAT IS NOT KNOWN (`OutcomeUnknown`) LEAVES THE HOLD: the transaction may still apply,
                // and with the hold gone the app would publish the key again over a Remove that did.
                // THE TAKING BACK THAT FAILS IS SAID (`HoldStands`): the key is as it was, and the app is kept
                // from publishing it here until the person presses Remove again.
                const stood = mark === "removed";
                await beforeSending(() => doors.hold(account, remove));
                const takenBack = async (failed: unknown): Promise<unknown> => {
                    if (stood) return failed;
                    return doors.release(account, remove).then(
                        () => failed,
                        (cause: unknown) => new HoldStands(failed, cause),
                    );
                };
                const sent = await sendAlone(account, "removeAppKey", data, doors).catch(async (e: unknown) => {
                    throw e instanceof OutcomeUnknown ? e : await takenBack(e);
                });
                if (sent === false) throw await takenBack(unsigned());
                if (sent !== true && (await thereAfter(sent, listed))) throw await takenBack(sent.failed);
            }
        } else {
            // THE PRESS ON A REMOVED APP ("Publish again"), which showed no row and a hold. NO ROW AND NO HOLD (it
            // was lifted elsewhere on this device, or the mark is another by now): the list changed too.
            if ((await beforeSending(() => doors.markFor(account, remove))) !== "removed") throw new ListChanged();
            // The hold is lifted and nothing is sent. The app may then publish the key again: its plugin asks, and
            // the row may ride a transaction the person makes there (./publications.ts says which).
            await beforeSending(() => doors.release(account, remove));
        }
    }
    const rows = await doors.rows(account);
    const held = await doors.held(account).catch(() => [] as string[]);
    const other = await others();
    // (A mark is this device's memory: the account's row is listed only while the chain still has one.)
    const own = other.includes(ACCOUNT_ROW) && (await doors.accountRow(account).catch(() => false)) ? [{ app: ACCOUNT_ROW, kind: KIND_ACCOUNT, other: true as const }] : [];
    // THE OLDER KEY ROOTS OF ANOTHER PASSKEY ARE SHOWN, and here is the only place they are: `set` from none does
    // nothing over them and no transaction fails for them, so nothing else would ever tell the person. The mark AND
    // what the chain and the vault say now, as for every wrong row (a mark alone can be stale).
    const roots =
        (await doors.rootsMarked(account).catch(() => false)) && (await doors.rootsMine(account).catch(() => undefined)) === false ? [{ app: ACCOUNT_ROW, kind: KIND_ROOTS, other: true as const }] : [];
    return [...own, ...roots, ...rows.map((row) => (other.includes(row.app) ? { ...row, other: true as const } : row)), ...held.filter((app) => !rows.some((row) => row.app === app)).map((app) => ({ app, kind: 0 }))];
};
