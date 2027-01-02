// A NEW ACCOUNT'S FIRST TRANSACTION, ON THE SIGN-IN PAGE. (../enroll-note.ts says what an enrollment is, and what
// crosses between this page and this origin's frame under the dock's page; ./activation-tx.ts says what the
// transaction is.)
//
// A vault was made for a new name (./enroll-round.ts) and the name has become an account. The app that had it made
// asks the dock to have the account's first transaction sent: one action of the app's own, then the two that put the
// account under its passkey's keys. The dock sends the tab here with an address that names the round and carries what
// the app asked: `activate=<word>&account=<name>&service=<the app's service>&method=<its action>&data=<the action's
// packed arguments, in hex>`, the dock as the app, and the path of the dock to go back to. ALL THAT THE PAGE DOES FOR
// SUCH AN ADDRESS IS HERE.
//
//   THE TAB ARRIVES      the note the frame left is taken, once. Only where it is this round's (its word, its name,
//                        its path, and the address names the dock) AND ITS DIGEST IS THAT OF WHAT THE ADDRESS
//                        CARRIES (../activation-digest.ts) does anything go on. An address names values, and has
//                        nothing signed for them by itself, whoever wrote it.
//   THE PASSKEY'S KEYS   are asked of the vault under the handle this tab has of the passkey's last use
//                        (./passkey.ts `lastHandle`). WHERE THE VAULT HOLDS THAT NO MORE, THE PAGE ASKS FOR THE
//                        PASSKEY BY ITSELF, ONCE: the visitor goes to the vault's page and comes back here. The
//                        return goes on only for the round, the name and the digest the tab kept for the way
//                        (`Resume`, kind `activate`). Where the return brought nothing, or the visitor was not sent,
//                        or the vault holds nothing again, the page says one sentence with one press, and the press
//                        asks. Nothing was sent.
//   THE CHAIN IS READ    as the passkey's guest, before anything is signed: the auth service's record of the name.
//                          none         the transaction is signed with the owner key, in the vault, and sent;
//                          both keys    of this passkey, each the first of its kind: the account is under them
//                                       already, and nothing is signed;
//                          other keys   the round ends, cancelled, cause `other-keys`, and nothing is signed.
//   AFTER THE SEND       IN A BLOCK, or AN OUTCOME THAT IS NOT KNOWN (./push-reply.ts `NotKnown`): the entry.
//                        NOT APPLIED (the node refused it, or something failed before anything left, or it was
//                        turned down twice for its time): the words it was said in are set, bare, on the outcome
//                        that is kept as `made` for the round, and the tab goes back. What the passkey unlocked
//                        stays with the vault for its own time: the app may ask again.
//   THE ENTRY            is the page's own log-in by name (`enter`), which reads the record once. Where that shows
//                        a key of the passkey's and the account is in its normal state, the person is signed in as
//                        the new account, and the page enters the dock as after any log-in (main.ts
//                        `goToDestination`). Where it shows one and the account is paused or frozen, the log-in
//                        goes to the page's accounts, and the tab is not sent back. WHERE IT SHOWS NONE, OR WAS NOT
//                        READ, OR THE GUEST LOGIN WAS NOT MADE, NO NOTICE IS SHOWN: the tab goes back, with no words
//                        on the outcome, and what became of the round is the frame's to say when the dock next asks
//                        it. So too where anything else in the log-in fails. The page does not wait and does not
//                        read again.
//                        THE LOG-IN SAYS THAT THE ACCOUNT IS THE PERSON'S CHOICE FOR THE DOCK (passkey.ts
//                        `personChose`: an account they made) ONLY ON THIS PAGE'S OWN RECORD OF THE SIGN-UP
//                        (`madeHere`): the outcome kept for the round's word and name says a vault was made, for the
//                        app the address carries as its service, with the two keys the step has in hand: the vault's
//                        for the name, each the first of its kind. (The chain's record is not looked at for that: the
//                        log-in opens on its own read of it, where one key of the passkey's is enough.) With any
//                        other outcome, or none, the log-in goes on as one nobody pressed for: nothing is refused and
//                        nothing is said, and the vault's own page, where the entry goes by it, asks what it asks.
//
// THIS TAB'S NOTE OF A QUIET ROUND (./quiet.ts) IS ENDED WHERE THE STEP TAKES THE ROUND UP, on this page's own
// evidence of it: a note it took that is this round's, or this tab's record of its visit to the vault's page for this
// round. The log-in at the end of the step asks whether its round is a quiet one, and the tab's note of a round that
// the dock's page began by itself within the last minute would answer that for this one. NOT ENDED for an address
// that names a round and finds no note of it, nor for a return that is another's: the tab's note stays as it lies.
//
// THE STEP WRITES NO KEY AND NO APP. The outcome that says a vault was made, with the round's app and the new
// account's two keys, is the enrollment's step's to write (./enroll-round.ts). This step sets words on that outcome
// or takes them off (../enroll-note.ts `keepWords`: nothing is written where no such outcome is kept for the round),
// and ends the round as cancelled, which carries neither.
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import { type ActivationAsked, activationDigest } from "../activation-digest";
import { type ActivationNote, type EnrollOutcome, isWord } from "../enroll-note";
import { DOCK_APP } from "../host/origin";

import type { Activation } from "./activation-tx";
import { type ChainKey, type Network, sameKey } from "./device";
import { bytesToHex, hexToBytes } from "./key-format";
import { type AccountKeys, Gone, type Returned, type Unlocked } from "./passkey";
import { NotKnown } from "./push-reply";

/** The round an address names, and what it carries for the app: the app's service (`app`), its action and the action's packed arguments. */
export interface ActivateNamed extends ActivationAsked {
    word: string;
    name: string;
}

/**
 * The round the page's address names, where it names one whole: a word and a name, each what it is to be; a service
 * and an action, as texts; and the arguments as small hex letters, two for a byte. (Whether the service and the action
 * are the ones that were asked is the digest's to say: `activateStep`.)
 */
export const activateNamed = (query: URLSearchParams): ActivateNamed | undefined => {
    const word = query.get("activate");
    const name = query.get("account");
    const app = query.get("service");
    const method = query.get("method");
    const data = query.get("data");
    if (!isWord(word) || name === null || !isAccountName(name) || app === null || method === null || data === null || !/^(?:[0-9a-f]{2})*$/.test(data)) return undefined;
    return { word, name, app, method, data: hexToBytes(data) };
};

/** What the page says while the step is at work for `name`: its heading, and the line under it. */
export const finishingWords = (name: string): [heading: string, line: string] => ["One moment", `Finishing ${name}.`];

/** What the page says where the name's passkey is needed and the page does not have what it unlocks: one sentence, and its one press. */
export const passkeyNeededWords = (name: string): { said: string; press: string } => ({ said: `Your passkey is needed once more to finish ${name}.`, press: "Use passkey" });

/** What the page does the step with. */
export interface ActivateHands {
    /** The app and the path the page read from its address (destination.ts). */
    going: { app: string; path: string };
    /** The note, taken (../enroll-note.ts `takeActivationNote`). */
    note: () => ActivationNote | undefined;
    /** Ends this tab's note of a quiet round (./quiet.ts `QUIET_KEY`), as the page does where a quiet round is over. */
    endQuiet: () => void;
    /** What the vault still holds under the handle this tab has of the passkey's last use; nothing: it holds none (passkey.ts `lastHandle`, `unlockedByHandle`). */
    held: () => Promise<Unlocked | undefined>;
    /** Sends the visitor to the vault's page to use the name's passkey, with the round, the name and the digest kept for the way back: the page is left, and this does not answer. It rejects where the visitor was not sent. */
    ask: (named: ActivateNamed, digest: string) => Promise<unknown>;
    /** Shows that the page is at work for the name (`finishingWords`). */
    working: (name: string) => void;
    /** Shows the one sentence that the name's passkey is needed, with its one press (`passkeyNeededWords`); `press` is what the press does. */
    needsPasskey: (name: string, press: () => void) => void;
    /** The guest session of what the passkey unlocked, made with the node and kept: the network as that guest. */
    session: (unlocked: Unlocked) => Promise<Network>;
    /** Both public keys of the name under what the passkey unlocked, each the first of its kind, with the owner key's signing in the vault (passkey.ts `accountKeys`). */
    keys: (unlocked: Unlocked, name: string) => Promise<AccountKeys>;
    /** The auth service's record of the name's keys now; nothing: it holds none. It rejects where the record was not read (device.ts `fetchRecord`). */
    record: (net: Network, name: string) => Promise<{ owner: ChainKey; active: ChainKey } | undefined>;
    /** Signs the transaction and sends it (activation-tx.ts `pushActivation`). */
    send: (net: Network, what: Activation, keys: AccountKeys) => Promise<void>;
    /**
     * The page's own log-in by name, with what the passkey unlocked. FALSE WHERE THE LOG-IN ENDED FOR THE STEP TO SEND
     * THE TAB BACK, with no notice shown: its one read of the record did not show a key of the passkey's, or that read
     * or the guest login could not be made (in these, what the passkey unlocked was not given up), or something else
     * in it failed. True in every other end: the log-in went on as the page's own. `madeHere`: the account is one
     * the person made in this sign-up, by this page's own record of it (`madeHere` below); the log-in says their
     * choice only then.
     */
    enter: (unlocked: Unlocked, name: string, madeHere: boolean) => Promise<boolean>;
    /** The outcome kept for a word and a name, as its reader hands it on (../enroll-note.ts `outcomeOf`); nothing: none is kept for them. */
    outcome: (word: string, name: string) => EnrollOutcome<Uint8Array, string> | undefined;
    /** Keeps the round's outcome as cancelled (../enroll-note.ts `keepOutcome`): the one outcome this step writes whole. */
    keep: (outcome: { word: string; name: string; is: "cancelled"; cause: "other-keys" }) => void;
    /** Sets `words` on the outcome that is kept as made for the round, or takes them off where none are given (../enroll-note.ts `keepWords`). */
    keepWords: (word: string, name: string, words: string | undefined) => void;
    /** Sends the tab back to the app the address names, at its path. */
    home: () => Promise<void> | void;
}

/** Whether the record holds `key` as the first of its kind: the key a new account is put under. */
const holdsFirst = (held: ChainKey, key: AccountKeys["owner"]): boolean => held.seq === 0n && sameKey(held.key, key.key);

/**
 * WHETHER THE ACCOUNT IS ONE THE PERSON MADE IN THIS SIGN-UP, BY THIS PAGE'S OWN RECORD OF IT: `outcome`, what is kept
 * under the round's word. ALL OF THIS, AND NOTHING ELSE COUNTS:
 *   it says a vault was made, for this very word and name;
 *   the app it names is the service the address carries (`round.app`): the address is compared with the record, and
 *   is never read in its place;
 *   its two keys are the two the step has in hand, byte for byte: the vault's for the name under what the passkey
 *   unlocked, each the first of its kind (`keys`).
 * THE CHAIN'S RECORD IS NOT LOOKED AT HERE. The log-in opens the account on its own read of it, where one key of the
 * passkey's is enough, made with the numbers that record holds (device.ts `claimByName`, `keysFor`).
 */
const madeHere = (outcome: EnrollOutcome<Uint8Array, string> | undefined, round: ActivateNamed, keys: AccountKeys): boolean =>
    outcome?.is === "made" &&
    outcome.word === round.word &&
    outcome.name === round.name &&
    outcome.app === round.app &&
    bytesToHex(outcome.owner) === keys.owner.key &&
    bytesToHex(outcome.active) === keys.active.key;

/**
 * THE STEP ON THIS PAGE, for an address with `activate`. `named`: the round the address names and what it carries,
 * nothing where it names none whole. `back`: what the tab came back from the vault's page with, where it is back with
 * what it asked for there.
 */
export const activateStep = async (named: ActivateNamed | undefined, back: Returned | undefined, hands: ActivateHands): Promise<void> => {
    // (A round is the dock's: an address that names another app names no round.)
    const round = hands.going.app === DOCK_APP ? named : undefined;
    if (!round) {
        back?.unlocked?.wipe();
        return hands.home();
    }
    const digest = activationDigest(round);
    /** The page says that the name's passkey is needed; its press sends the visitor to the vault's page for it, and says the same again where they were not sent. */
    const needs = (): void =>
        hands.needsPasskey(round.name, () => {
            hands.ask(round, digest).catch(needs);
        });
    /** The visitor goes to the vault's page for the passkey, with no press. Where they were not sent, the page says what is needed. */
    const ask = (): Promise<void> => hands.ask(round, digest).then(() => undefined, needs);
    let unlocked: Unlocked | undefined;
    if (back) {
        // BACK FROM THE VAULT'S PAGE. Only what this tab asked for there FOR THIS ROUND AND THESE VALUES goes on; what
        // it asked for as anything else is given up.
        if (!(back.resume.kind === "activate" && back.resume.word === round.word && back.resume.name === round.name && back.resume.digest === digest)) {
            back.unlocked?.wipe();
            return hands.home();
        }
        // (The round is taken up, on this tab's own record of its visit there.)
        hands.endQuiet();
        // (It brought nothing: the person gave it up, or the passkey could not be used.)
        if (!back.unlocked) return needs();
        unlocked = back.unlocked;
    } else {
        const note = hands.note();
        if (!note || note.word !== round.word || note.name !== round.name || note.path !== hands.going.path || note.digest !== digest) return hands.home();
        // (The round is taken up, on the note this load took.)
        hands.endQuiet();
        unlocked = await hands.held();
        if (!unlocked) return ask();
    }
    hands.working(round.name);
    let ends: { is: "cancelled"; cause: "other-keys" } | { is: "made"; words: string } | undefined;
    let gone = false;
    let keys: AccountKeys | undefined;
    try {
        const net = await hands.session(unlocked);
        keys = await hands.keys(unlocked, round.name);
        const record = await hands.record(net, round.name);
        if (!record) {
            await hands.send(net, { name: round.name, app: round.app, method: round.method, data: round.data }, keys).catch((e: unknown) => {
                // (An outcome that is not known is no failure: the entry's read says which it was.)
                if (!(e instanceof NotKnown)) throw e;
            });
        } else if (!(holdsFirst(record.owner, keys.owner) && holdsFirst(record.active, keys.active))) ends = { is: "cancelled", cause: "other-keys" };
    } catch (e) {
        if (e instanceof Gone) gone = true;
        // (The words as they were said, bare: the node's own of a refusal, or this page's of what failed before anything left.)
        else ends = { is: "made", words: e instanceof Error ? e.message : String(e) };
    }
    // THE VAULT HOLDS WHAT THE PASSKEY UNLOCKED NO MORE (its time ran out, or it was released, while the page was at
    // work). The page asks by itself once for a round: not on a load that is itself the way back from the vault's page.
    if (gone) return back ? needs() : ask();
    if (ends) {
        if (ends.is === "cancelled") {
            // (Nothing more is done for the name with this passkey where the chain holds other keys: the vault is told to forget what it unlocked.)
            unlocked.wipe();
            hands.keep({ word: round.word, name: round.name, ...ends });
        } else hands.keepWords(round.word, round.name, ends.words);
        return hands.home();
    }
    // SENT, OR FOUND APPLIED. (No words on the outcome: what an earlier try of the round was answered is so no longer.)
    hands.keepWords(round.word, round.name, undefined);
    // (The keys are the vault's for the name by here: every way to this line has them.)
    const own = keys !== undefined && madeHere(hands.outcome(round.word, round.name), round, keys);
    if (!(await hands.enter(unlocked, round.name, own))) await hands.home();
};
