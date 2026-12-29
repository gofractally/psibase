// THE ONE CHECK before a client plugin's transaction is signed for a page.
//
// `checkHostTransaction(packed, claims, stores)` is called wherever the
// transaction passes on its way to the key (the host: host.ts; the frame of
// the page that asked: frame.ts; the legacy supervisor before it starts the
// transaction: `Supervisor.hostSubmit`), each time with the PACKED
// TRANSACTION and the same labelled claims. It depends on nothing only the
// supervisor's frame has: its stores are behind `ConsentStores`, so that
// the check, the stores and the consent page can move to the origin that
// holds the key (the vault's) together.
//
// THE RULE. A transaction for a page of app `p` as user `u` is signed iff
//   - every action's SENDER is `u` (read from the bytes), there is at least
//     one action that is not fuel, and the key store has `p` entered as `u`;
//   - the FUEL prefix, if any, is exactly what FUEL below allows; and
//   - EXACTLY ONE of:
//     OWN        `confirm` false, no `under`: every non-fuel action's
//                service is `p`, or a service whose FRONT is `p` (below).
//     STANDING   `confirm` false, `under` = s (an app's name, not `p`):
//                every non-fuel action's service is s; s is not on the
//                DENYLIST; s is not the file store (its `under` is AN
//                APP'S FOLDER, below, and nothing else); and the key store
//                has s entered as `u` too (a kept grant needs its app's
//                session). `under` is the broker's word that s's OWN
//                plugin built every action and said, in the same call,
//                that a standing permission the user gave it covers them;
//                that word is the whole reason they are signed unasked
//                (WHOSE THE DECISION IS, below).
//     JOINED     `confirm` false, no `under`, `joined` = a list of
//                (service s, how) that is not empty (gofractally/
//                psibase#2463): a transaction SEVERAL APPS' PLUGINS BUILT.
//                Every non-fuel action's service is `p` or one of the
//                listed s (or a service whose FRONT is one of them); every
//                listed s has an action, is an app, is not `p`, is named
//                once, names no front (it is its front that joins), and is
//                not on the DENYLIST, except the ONE guarded service that
//                may join (`JOINABLE_GUARDED`: `accounts`); the key
//                store has every listed s entered as `u` too (the user
//                decided on s's own page as `u`). `how` is `once` or
//                `standing`, and both are signed alike; a `how` this code
//                does not know is refused. WHAT IS NOT CHECKED HERE,
//                because nothing here could check it: that s's plugin
//                really consulted the user's approval, or its own kept
//                permission, before it said so. `joined` is the broker's
//                word that s's OWN plugin added each of s's actions and
//                said, in the same call, that the user allowed it; for
//                `once` and for `standing` that word is the whole reason
//                the action is signed unasked.
//     CONFIRMED  `confirm` true: REFUSED. Nobody but the owning app asks
//                about its actions: there is no host-drawn question, and an
//                action another app's plugin added WITHOUT its word that
//                the user allowed it is not signed here.
//     BACKGROUND `confirm` false, `under` = `p` itself, no `joined`, no
//                evidence, AND the caller's mark `background` (the host's
//                word that NO PAGE ASKED for this transaction: `p`'s own
//                plugin sent it of its own accord by `submit_under`, with
//                words). Signed only if the person switched "Background
//                transactions" ON for `p` (`stores.background`, read
//                now, for `u`); NO FUEL PREFIX (`fuel` 0); every action's
//                service is `p` (or a service whose FRONT is `p`); `p` is
//                not on the DENYLIST; the words are plain and short; nothing
//                is published with it; and ONLY FROM A PAGE THE DOCK
//                CARRIES (`shell` = the dock), where the person is told of
//                it: never from the app's page at its own address. See
//                SENT IN THE BACKGROUND, below. Without the mark, `under`
//                = `p` is refused as it always was.
//   The branches are exclusive on the broker's fields: `under` with
//   `confirm` true, and `joined` with either, is refused, not resolved.
//
// SENT IN THE BACKGROUND (../../../BACKGROUND-SEND.md; the owner's ruling:
// "the user can authorize an app to do background transactions, off by
// default"). A transaction no page's open call accounts for was refused
// whole. Now ONE kind is signed with nobody pressing at that moment: the
// app's OWN service's actions, built by the app's OWN plugin, for an app
// whose switch the PERSON turned on. Whose word each part is:
//   - that no page asked, that a page of `p` is attached now, and which
//     page stands for it: the host's (host.ts), which sets `background`;
//   - that `p`'s own plugin built every action: the broker's `under` = `p`
//     (set for a `submit_under` nobody's view asked for), and the bytes;
//   - that the person allows it: THIS HOST'S OWN RECORD, the switch. Unlike
//     a standing permission (WHOSE THE DECISION IS, below) this is not the
//     plugin's to say: a plugin that sends with no page behind it is
//     exactly what the person is asked about, so the answer is kept where
//     no plugin writes (background-store.ts) and read here each time.
//   - that the person is TOLD of it: every one is told to the dock's top
//     page when the network has answered (host.ts `toldOf`), so one is
//     signed only where there is a dock to tell: the page is one the dock
//     carries (`shell` is the dock's, by the word of whoever read the
//     page's ORIGIN). From the app's page at its own address it is refused
//     (`notTold`): telling is a condition of sending.
// What it never carries: another service's action, a FUEL prefix (below),
// an account-control service's action, evidence, a joined service, a
// publication, a question.
//
// NO FUEL IN THE BACKGROUND (the owner's rules: "no app drains beyond the
// user limit", gofractally/psibase#2531, and "unasked signing needs
// pre-approval"). The switch allows the app's OWN actions. A refill is a
// transfer of the person's tokens, and nothing buys one while nobody is
// there: a background transaction runs on the fuel the account has. One the
// broker put a fuel prefix on (`fuel` > 0: a refill would be needed) is
// REFUSED whole, in the pinned shape or not, in words the plugin can show
// (`NEEDS_FUEL`: "it needs fuel: ..."), before the auto-fill setting or the
// switch is read. This changes when an app has a fuel budget of its own
// (#2531): the prefix is then held to that budget.
//
// WHOSE THE DECISION IS (the owner's ruling). A standing permission is the
// CLIENT PLUGIN's that keeps it: the plugin of s wrote it down when the
// user gave it, in its own saved rows, and the plugin of s decides, each
// time, whether it covers what is asked. It reads and writes those rows
// through this host (tables.ts), but the host keeps NO RECORD OF ITS OWN
// that a permission was given, and none is read here: a second copy of
// "there is a grant" outside the plugin would be a second place that
// decides, and one that knows nothing of the grant's terms. So STANDING and
// a JOINED `standing` are signed on the owning plugin's word, exactly as a
// JOINED `once` is. WHAT THIS CHECK STILL HOLDS, and holds for every
// branch, is everything that is not the plugin's to say: WHOSE plugin
// built which action (the broker's `under` and `joined`: a plugin speaks
// for its own service's actions, and those of a service it is the front
// of, and for no other); that s is entered as `u`; which services may be
// spoken for this way at all (the DENYLIST, FRONT, `JOINABLE_GUARDED`);
// and the pinned shapes (fuel, an app's folder, the publication suffix).
//
// A PAGE THAT NAMES THE APP IT SPEAKS FOR (`shell`; ./shell.ts says why the
// dock alone may). The frame that read the page's ORIGIN says, as `shell`,
// whose origin it is, where the page's channel is the view of another app.
// ONLY THE DOCK'S MARK IS TAKEN: a `shell` that is any other name is
// refused, whoever holds the name.
//
// THE DOCK (`shell` = `home`; ./shell.ts, gofractally/psibase#2444). For a
// page of the dock, `p` is the app whose page the dock runs in a frame and
// names by the window it made for it; the session is the dock's own, which
// is the ONE session for every app there. All four branches hold as for
// the app's own page (the app's page is what runs there): OWN, STANDING,
// JOINED and evidence, with every "entered as `u`" read of the dock's
// session. AN ACCOUNT-CONTROL SERVICE'S OWN PAGE THERE SENDS ITS OWN
// ACTIONS, as from its own address: the dock is implicitly trusted by this
// host; it is a router that testifies who sent what, and the page it names
// is the page that runs (the owner's ruling). THE ONE EXCEPTION IN THE
// DOCK: a page of `key-roots` is refused there as it was. Its actions are
// the host's own (the publication suffix, and the person's remove in the
// dock, ./publish-roots.ts), never a page's.
//
// EVIDENCE (a claim a verify service of the chain checks against a proof
// before any action runs; the plugin's `submit_with`) is carried by an OWN
// transaction and by a JOINED one, and by no other: with `under`, or with
// `confirm` true, a transaction that has evidence is refused, not asked
// about. (Beside a joined action nothing changes for a piece: it adds no
// action, it is its attacher's, and it is held to its attacher's own list;
// and the joined action is signed for its own plugin's word, which a piece
// neither gives nor takes.) Then, for
// every piece: it is within the contract's bounds (EVIDENCE BOUNDS below:
// the broker checked them, and they are checked here again from the bytes
// that will be signed); and its verify service is on THE HOST'S list for
// THE APP WHOSE PLUGIN ATTACHED IT (`by`; `stores.verifiers`: read from the
// chain with nothing the plugin said; ./verifiers.ts) and is not one of the
// chain's KEY VERIFIERS, whatever that list says. WHAT A PIECE NAMES is an
// account's literal name, or an app's name and `+255`: that app's VALIDATOR
// (gofractally/psibase#2954; the broker's `valid_verifier`), no other
// sub-account and no other spelling; and a validator is named only by ITS
// OWN app's plugin (`by`), whatever a list says, as the broker holds it
// (`anothers_validator`). The list's entry for it is that same text, the
// app's name and `+255`, and the two are compared as texts. `by` is the
// page's own app for the plugin's own `submit_with`; for a piece another
// app's plugin attached to the page's app's shared transaction (`tx_prove`)
// it is that plugin's app: it brings only what its own package's verify
// service or its own validator checks, into a transaction whose ACTIONS are
// still all the page's own app's (OWN, judged as ever), or the page's and
// joined services' (JOINED). A
// piece adds no action, so it changes nothing about whether the user is
// asked. No list (it could not be read, or this place
// has none): every evidence is refused. The claim and the proof are the
// plugin's bytes: nothing here reads them. THE PIECES ARE COPIED FIRST,
// before anything is awaited, and every test and every later use is of the
// copies: what the caller still holds can change nothing.
// What is then signed is the transaction with claims = the signer's key
// claim, then the evidence's claims in the plugin's order; and pushed with
// proofs = the signature, then the evidence's proofs (`whyNotSigned`). The
// signer's key claim is ALWAYS there in front of evidence: an account whose
// auth service asks for no key (auth-any) sends no evidence through the
// host, since its first piece would stand at claim 0, where the signer's
// claim is read.
//
// FUEL is the one case where another service's action is signed unasked.
// WHO BILLS IS THE CHAIN'S ANSWER, and no name written here: the account
// `transact`'s read `billingService` answers (./billing.ts), called `b`
// below. THE PLACE THAT CHECKS READS IT ITSELF (`stores.billing`): the host,
// the frame that signs and the key store's side each ask the chain with a
// request of their own and never take the name from whoever handed them the
// transaction, which is the party under check. The cost: one request more in
// each place, made only for a transaction that comes with a fuel prefix, and
// kept for the place's life once it is an answer.
// WHERE THIS PLACE HAS NO APP TO NAME (the chain says nobody bills; its own
// read gave no answer; it has no such reader) it cannot say what a refill
// is: NOTHING is taken as fuel, and the leading actions are judged by the
// branch's ordinary rule like any other action (so another service's action
// in front is refused as it is anywhere).
// Where it has: `fuel` leading actions (the broker's count of what it
// obtained from the billing app's plugin) are accepted only if they conform
// to the PINNED SHAPE, checked from the bytes alone:
//   exactly two actions, in this order, each sent by `u`:
//     1. tokens `transfer(token_id, from, to, amount, memo, data,
//        flags, terms)` with from = { u, u, kind 0, tag 0 } (the user's
//        own balance), to = { b, u, kind 31, tag 0 } (the user's
//        OWN fuel escrow), 0 < amount <= the capacity of the user's own
//        auto-fill setting on the chain, which must be ON (threshold
//        percent not 0), token_id = the network's billing token,
//        data empty, flags 0, terms 0 (nothing stated), the memo EXACTLY `FUEL_MEMO` (the
//        text the resource app's plugin writes: no text a page chose);
//     2. b `refresh_res()` with no arguments (the one byte 00
//        that packing no arguments gives);
//   and no other action of b later in the transaction.
// (The SHAPE is one: the method, the kind, the memo, the row of the
// auto-fill setting and the billing query are those of the billing service
// this was built with. Only the ACCOUNT is read: an app the chain names that
// builds its refill otherwise has none signed here.)
// THE SHAPE IS THE PROTECTION, and the only one. Nothing here compares the
// prefix with a copy "the host obtained": the host that checks (a worker,
// a frame, the key store's side) is handed the prefix inside the same
// request it checks, so such a comparison would compare the prefix with
// itself. That the broker obtained these actions from the billing app's
// plugin, and not from a plugin on the page's chain, is the BROKER's word
// (`fuel`); the check does not rest on it: whatever is marked as fuel must
// be these two actions with these arguments, whoever made them.
// Why that is safe: both actions move the user's own tokens to the user's
// own fuel and raise the user's own limits, by an amount the user's own
// setting on the chain bounds; nobody else gains, and a user who has not
// turned auto-fill on is never refilled.
//
// AN APP'S FOLDER IN THE USER'S FILES (`under` = the file store): the one
// case where another service's actions are signed unasked with nothing kept
// on this device, not even a row of a plugin's.
// THE GRANT IS ON THE CHAIN (the user's own `grant(app, quota)` to the file
// store, or the network's small default for a bundled app, which the user
// ends like any other; packages/user/Ipfs/service/src/apps.rs), and THE
// CHAIN CHECKS IT in the very transaction: `setAppPath` is refused with no
// grant and over the quota, and the transaction with it. So what is signed
// is held to a PINNED SHAPE, from the bytes alone, as fuel is:
//   every non-fuel action is the file store's;
//   the LAST is `setAppPath(app, path, id)` with app = `p`, THE PAGE'S OWN
//     APP (an app's page reaches its own folder and no other app's), or
//     `setAppPathIf(app, path, id, was)` with the same app: the same write,
//     which the chain refuses besides where the file is not what the writer
//     read (gofractally/psibase#3098): it writes nothing `setAppPath` could
//     not, and less;
//   before it at most `APP_FOLDER_CHUNK_ACTIONS` actions, each `putChunks`
//     (the file's bytes, stored in the same transaction: if the write is
//     refused nothing of it stays, and the quota bounds all an app can make
//     the user store).
// THIS IS ALL THAT `under` = THE FILE STORE SIGNS: its plugin keeps no
// standing permission of the other kind, so a transaction under it that is
// not in this shape is refused, whatever the plugin said. The file store
// need NOT be entered as `u`: nothing of the grant is its session's (a
// device that never opened Files writes too).
// That the file store's own plugin built the transaction is the broker's
// word (`under`); the check does not rest on it: whatever is signed this
// way is these actions, whoever made them, and the worst they do is write
// `p`'s own folder within the user's quota.
//
// A FRONT (policy, by service; the owner's ruling): a service that names a
// front has NO CLIENT PLUGIN OF ITS OWN, and no page: the front's plugin
// builds its actions. So wherever this check asks WHOSE an action is (OWN,
// STANDING, JOINED, the DENYLIST), an action of a service that names a
// front is judged as an action of its front (`ownerOf`). STEP 0 IS ONE
// HARD-CODED PAIR, `setcode` names `accounts` (`FRONT`): a value read from
// the chain replaces it later. What follows:
//   - on a page of `accounts`, accounts' actions and setcode's are OWN;
//   - for a page of `setcode` itself NOTHING is signed: it has no page;
//   - no other page has setcode's actions as its OWN, and `setcode` is
//     never a joined service nor named by `under`: `accounts` is.
//
// DENYLIST (policy, by service): the account-control services. Their
// actions are sent from their own apps' pages (OWN; at the app's own
// address or in the dock): never under a
// standing permission, never by confirmation (the broker hands no host a
// transaction to confirm that holds one: it refuses it where it leaves,
// `hand_to_driver` in rust/psibase_broker), and never as a joined
// service's, WITH ONE EXCEPTION (`JOINABLE_GUARDED`: another app has an
// account's code set by asking the accounts plugin, on the person's
// approval in accounts' own view, which that plugin may keep as an
// "always trust" of that app):
// `accounts`, and only it, may be a JOINED service on another app's page,
// `once` or `standing` as any joined service is (on its plugin's word: the
// "always trust" is a row of the accounts plugin's own, WHOSE THE DECISION
// IS, above), and its joined actions may be its own and those of the
// services it fronts (setcode's). Nothing is signed `under` it, as under
// any DENYLIST service. The broker's rule about a confirmation asks
// `guarded` of EVERY action's service, not of one name: a transaction to
// confirm may hold actions of several services. WHEN CONFIRMED IS BUILT
// HERE it must ask `denied` of every action's service likewise, on the
// bytes it is handed.
//
// NOTHING IS ADDED AFTER THE CHECK. The check answers the exact list of
// actions it allowed (`checked.actions`) and the exact evidence
// (`checked.evidence`); whoever signs compares the transaction it is about
// to send with them (`whyNotSigned`): action for action, claim for claim,
// proof for proof, byte for byte.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { checkerAccounts } from "../../../../CommonApi/common/packages/common-lib/src/verifier";
import { hashText } from "../stored-checker";
import type { OwnKeys } from "./app-keys";
import { NEEDS_FUEL, WORDS_MAX, notTold, switchOff, wordsFault } from "./background";
import type { WhoBills } from "./billing";
import { type NotEntered, failure, markNotEntered } from "./failure";
import { isShell } from "./shell";
import { KEY_EXTENDED, KEY_PLAIN, KEY_ROOTS_APP, PUBLISH_ACCOUNT, PUBLISH_APP_KEY, SET_ROOTS, packPublishAccount, packPublishAppKey, packSetRoots, type AutoFillKept, NO_ARGUMENTS, type PackedAction, type PackedClaim, accountNumber, actionsOf, claimsOf, methodNumber, packTransaction, setAppPathIfOf, setAppPathOf, signedOf, transferOf, autoFillRowOf } from "./transaction";

/**
 * One piece of evidence as the broker hands it on (`Submit.evidence`,
 * psibase_client_plugin::host::Evidence): the verify service by its name,
 * the claim, the proof; and `by`, the app whose plugin attached the piece
 * (`Submit.evidence_by`: the submitting plugin's own app for `submit_with`,
 * the attaching plugin's for `tx_prove`). `by` is the broker's word, as
 * `under` and `opener` are.
 */
export type Evidence = { verifyService: string; claim: Uint8Array; proof: Uint8Array; by: string };

// EVIDENCE BOUNDS: psibase_client_plugin::host `MAX_EVIDENCE`, `MAX_PROOF`,
// `MAX_PROOFS_TOTAL`, `MAX_CLAIM` (rust/psibase_client_plugin/src/host.rs,
// `evidence_out_of_bounds`), the same numbers. They are the client's
// because a node does not bill a proof to its sender
// (gofractally/psibase#2367).
/** The most pieces of evidence one transaction carries. */
export const MAX_EVIDENCE = 8;
/** The most bytes of one proof. */
export const MAX_PROOF = 1 << 20;
/** The most bytes of all the proofs of one transaction together. */
export const MAX_PROOFS_TOTAL = 1 << 20;
/** The most bytes of one claim (and it has at least one). */
export const MAX_CLAIM = 64;
// THE SIGNER'S BOUNDS: what the legacy `transact` plugin, which signs in the
// browser until signing is the vault's, takes in `add-evidence`
// (packages/system/Transact/plugin/shared/open_tx_table.rs, `add_evidence`):
// a proof of at most 262,144 bytes, and the claims AND proofs of one
// transaction together at most 1,048,576. Both are BELOW the contract's
// (one proof and all proofs together 1 MiB, the claims not counted), so the
// host that signs through that plugin refuses by these, in its own words,
// before the transaction is started (`signerOutOfBounds`,
// supervisor.ts `hostSubmit`). The plugin's other limits are not below the
// contract's (8 pieces; a claim of 65,536 bytes).
/** The most bytes of one proof the browser's signer takes. */
export const SIGNER_MAX_PROOF = 262144;
/** The most bytes of all the claims and proofs of one transaction's evidence the browser's signer takes. */
export const SIGNER_MAX_EVIDENCE_BYTES = 1048576;

/**
 * Why CHECKED evidence is more than the browser's signer takes; undefined:
 * it takes it. Of the checked copies (`Checked.evidence`), never of what a
 * caller handed in.
 */
export const signerOutOfBounds = (evidence: Checked["evidence"]): string | undefined => {
    let total = 0;
    for (const piece of evidence) {
        if (piece.proof.length > SIGNER_MAX_PROOF)
            return `a proof of ${piece.proof.length} bytes is more than this browser's key store signs with (${SIGNER_MAX_PROOF}) until signing is the vault's`;
        total += piece.claim.data.length + piece.proof.length;
    }
    if (total > SIGNER_MAX_EVIDENCE_BYTES)
        return `claims and proofs of ${total} bytes together are more than this browser's key store signs with (${SIGNER_MAX_EVIDENCE_BYTES}) until signing is the vault's`;
    return undefined;
};

/**
 * 32 ZERO BYTES, as a claim's verifier: they name NO code (the chain stores none under them), and nothing else names
 * none. What a check that read no hashes writes where a hash would stand. A copy for each asker: nobody's to change.
 */
export const noCode = (): Uint8Array => new Uint8Array(32);

/**
 * WHAT THE SIGNER IS HANDED FOR ONE PIECE OF CHECKED EVIDENCE: the Transact plugins' `claim` record
 * (gofractally/psibase#3275), `checker` THE 32 BYTES of the hash the check read for the piece's account, in the
 * order they stand in the claim, and `rawData` the claim's bytes. THE ONE PLACE OF THIS PACKAGE THAT BUILDS THAT
 * RECORD. Nothing is made here: the bytes the check read are handed on (a copy). No name is handed: the signer
 * packs the 32 bytes unchanged, and turns no name into a hash.
 */
export const signerClaim = (piece: Checked["evidence"][number]): { checker: Uint8Array; rawData: Uint8Array } => ({
    checker: Uint8Array.from(piece.claim.verifier),
    rawData: piece.claim.data,
});

/**
 * The chain's key verifiers BY NAME: the accounts that check the signatures
 * of accounts. READ FROM THE ONE TABLE (common-lib verifier.ts,
 * `checkerAccounts`: every key type's allowed checker accounts) and written
 * nowhere in this package; a type the table gains is here with it. No
 * evidence NAMES one, whatever a package lists. `verify-bls` is not among
 * them ON PURPOSE: it checks no account's key, and an app may prove a BLS
 * signature as evidence. NAMES ONLY: a claim's verifier is never compared
 * with these accounts' numbers. Which claim is a key's is known by the hash
 * it carries (`Checked.keyHashes`, ./key-ids.ts).
 */
export const KEY_VERIFIERS: readonly string[] = checkerAccounts();
const keyVerifier = (service: string) => KEY_VERIFIERS.includes(service);

/**
 * How an app's VALIDATOR is written after the app's name (gofractally/psibase#2954): an app folder's
 * validator (`"+255"` in its `psibase.json`) is the code of the app's sub-account 255, and a sub-account is its primary's name, `+` and
 * its number. The broker's `VALIDATOR_SUFFIX` (rust/psibase_broker/src/broker.rs), to the letter: `<app>+255` is the
 * text a plugin's piece names, and the text of the entry on the host's list (./verifiers.ts).
 */
export const VALIDATOR_SUFFIX = "+255";

/** Why evidence is out of bounds, in the contract's words; undefined: within them. */
export const evidenceOutOfBounds = (evidence: Evidence[]): string | undefined => {
    if (evidence.length > MAX_EVIDENCE) return `a transaction carries at most ${MAX_EVIDENCE} pieces of evidence`;
    let total = 0;
    for (const piece of evidence) {
        if (!(piece.claim instanceof Uint8Array) || !(piece.proof instanceof Uint8Array)) return "a claim and a proof are bytes";
        if (piece.claim.length === 0 || piece.claim.length > MAX_CLAIM) return `a claim is 1 to ${MAX_CLAIM} bytes`;
        if (piece.proof.length > MAX_PROOF) return `a proof is at most ${MAX_PROOF} bytes`;
        total += piece.proof.length;
    }
    if (total > MAX_PROOFS_TOTAL) return `the proofs of one transaction are at most ${MAX_PROOFS_TOTAL} bytes together`;
    return undefined;
};

/**
 * A service whose own plugin added actions to another app's transaction and said the user allowed them
 * (the broker's `HostCall::joined`; psibase_client_plugin::host::Allowed). `how` is `once` (a one-time approval
 * the plugin used up) or `standing` (a standing permission it counted against).
 */
export type Joined = { service: string; how: string };
/** The ways this host knows. Another is refused: a later way is not taken for one of these. */
export const ALLOWED_HOW = ["once", "standing"] as const;

/** What the caller knows of the transaction beside its bytes. Each is somebody's word; whose is said. */
export type Claims = {
    /** Who signs: who the host that asks is running as. */
    user: string;
    /** The page's app `p`: from the ORIGIN the browser recorded for the page that asked, never from a message. */
    page: string;
    /** The plugin that submitted (the broker's word). Not decided on; kept for the consent page. */
    opener: string;
    /** The broker's `under`: the service whose own plugin built the actions and said its standing permission covers them. */
    under: string | undefined;
    /** The broker's `fuel`: how many leading actions it obtained from the billing app's plugin. */
    fuel: number;
    /** The broker's `confirm`: the user is to be asked. */
    confirm: boolean;
    /**
     * The broker's `joined`: the services, other than the submitting plugin's own, whose plugins added actions
     * to this shared transaction and said the user allowed them. Absent or empty: none.
     */
    joined?: Joined[];
    /** The broker's `evidence`: what the plugin's `submit_with` carries, in its order. Absent: none. */
    evidence?: Evidence[];
    /**
     * Set only for a channel of THE DOCK'S (./shell.ts): the app of the page's ORIGIN, as the frame that recorded
     * the origin says it, where the channel is the view of another app. Only the dock's name is accepted. Absent:
     * the page's origin's app is `page`, as for every other page.
     */
    shell?: string;
    /**
     * Set only by the host (./host.ts), for a transaction NO PAGE ASKED FOR: the app's own plugin sent it of its
     * own accord by `submit_under`, and `words` is what it said it is sent under (the plugin's text). With it the
     * transaction is judged by BACKGROUND and by no other branch. Absent: a page asked.
     */
    background?: { words: string };
};

/**
 * The user's own auto-fill setting: what THIS DEVICE keeps (the resource app's row in the host's own tables), with
 * the billing token as the chain says it. `capacity` is the level the fuel is topped up to: the user's own on this
 * device, or the first fuel the account was given, read from the token service's history.
 */
export type AutoFill = { /** The billing token. */ token: number; /** In its smallest unit: an integer, never a decimal's text. */ capacity: bigint; thresholdPercent: number };
/** The setting as read now, or the sentence that says why there is none (the network was not reached; it does not bill; ...). */
export type AutoFillRead = { ok: true; setting: AutoFill } | { ok: false; why: string };

export type ConsentStores = {
    /** Who the key store has `app` entered as, read now; undefined: nobody, or it cannot be read. */
    enteredAs(app: string): Promise<string | undefined>;
    /**
     * WHO BILLS ON THIS NETWORK, as THIS PLACE read it from the chain with a request of its own (./billing.ts): an
     * app's name; null: the chain says nobody bills; undefined: no answer. Asked only when there is a fuel prefix.
     * Never what the place that handed the transaction on said: that place is the one under check. Where it names no
     * app, and in a place that has no such reader, nothing is taken as fuel: what leads the transaction is judged by
     * the branch's ordinary rule.
     */
    billing?(): Promise<WhoBills>;
    /**
     * The user's auto-fill setting with the billing app `app`, read from this device and the node now
     * (`readAutoFill`), or why there is none. Asked only when there is a fuel prefix and this place read who bills;
     * a place that has no such reader signs no refill.
     */
    autoFill?(user: string, app: string): Promise<AutoFillRead>;
    /**
     * The verify services `app`'s plugin may name in evidence, as the chain
     * says NOW (./verifiers.ts `readVerifiers`: nothing in it is the
     * plugin's word); undefined: it could not be read. Asked only when
     * there is evidence. A place that has no such reader refuses every
     * evidence.
     */
    verifiers?(app: string): Promise<string[] | undefined>;
    /**
     * THE USER'S OWN PUBLIC KEYS AS THEIR VAULT SAYS THEM NOW (hex): the account's first-contact key, and its plain
     * and extended keys in `app` under the label the published key is made with (./app-keys.ts `ownKeysOf`). undefined: the
     * vault could not be asked (locked, not on this device). Asked only for a transaction that ends in a publication
     * (the suffix, below); a place that has no such reader refuses every publication.
     */
    ownKeys?(user: string, app: string): Promise<OwnKeys | undefined>;
    /**
     * Whether `user` has "Background transactions" switched ON for `app` on this device, read NOW
     * (./background-store.ts): true only for a row that says on. Asked only for a BACKGROUND transaction; a place
     * that has no such reader sends nothing in the background.
     */
    background?(user: string, app: string): Promise<boolean>;
    /**
     * THE HASHES A KEY'S CLAIM OF `user` MAY CARRY, read NOW (./key-ids.ts `readKeyHashes`: the hashes the network's
     * list of key checkers holds, and the hashes the user's own record holds beside a key), each as its text: 64 hex
     * digits, small letters. Asked by every check that would answer yes, last but for the vault; one that throws
     * has not read them, and nothing is signed. A place that has no such reader answers a check without them, and
     * no transaction that carries a claim leaves by it (`whyNotSigned`).
     */
    keyHashes?(user: string): Promise<readonly string[]>;
    /**
     * THE HASH OF THE CODE `account` HOLDS NOW (./key-ids.ts `readCodeHash`), its 32 bytes: what the host writes
     * into the claim of a piece of evidence whose verify service the plugin NAMED. Throws, in words for the person,
     * where the account holds no code a claim could name or its code could not be read. Asked only for evidence
     * that has passed the rule by account, by every check that reads hashes (`keyHashes`), once for each account
     * named; such a place without this reader refuses every evidence.
     */
    codeHash?(account: string): Promise<Uint8Array>;
};
export type { OwnKeys };

export type Checked = {
    branch: "own" | "standing" | "joined" | "app-folder" | "background";
    /** Exactly what may be signed, in order. */
    actions: PackedAction[];
    /**
     * Exactly the evidence the transaction carries, in order: each claim as
     * it stands among the signed transaction's claims (after the signer's
     * key claim), and its proof as it stands among the pushed proofs (after
     * the signature). Empty: the transaction carries none.
     * The claim's `verifier`: THE HASH OF THE CODE THE VERIFY SERVICE HOLDS, as THIS check read it
     * (`ConsentStores.codeHash`; gofractally/psibase#3275): its 32 bytes, which only the host writes. Never the
     * account's number. In a place that reads no hashes (no `keyHashes`: it decides by the accounts alone, and
     * nothing that carries a claim leaves by it) 32 zero bytes stand there (`noCode`).
     */
    evidence: { /** The verify service by its ACCOUNT'S NAME, as the plugin named it and as it was checked. */ verifyService: string; claim: PackedClaim; proof: Uint8Array }[];
    /**
     * THE HASHES A KEY'S CLAIM MAY CARRY, as THIS check read them (`ConsentStores.keyHashes`;
     * gofractally/psibase#3275), each as its text: the 64 hex digits, in small letters, of a claim's verifier as
     * transaction.ts `claimsOf` reads it. What leaves is held to them (`whyNotSigned`): the key store's own claim
     * carries one, and no evidence does. They are this check's and no other's: the next round's check reads them
     * again. Absent: this place read none.
     */
    keyHashes?: readonly string[];
    /**
     * HOW MANY LEADING ACTIONS THIS CHECK PASSED AS A REFILL (the pinned shape, for the billing app this place read
     * from the chain). Absent: none; every action was judged by its branch's rule.
     */
    fuel?: number;
};
/**
 * `why`: the refusal's sentence, for a person. `notEntered`: set by the THREE refusals that say an app is not entered
 * as the account in this browser, and by no other: WHICH app's session was asked and is not the account's, WHICH
 * account, and which of the three it was (./failure.ts `NotEntered`). The same two names stand in the sentence;
 * nobody reads them out of it.
 */
export type CheckResult = { ok: true; checked: Checked } | { ok: false; why: string; notEntered?: NotEntered };

/** The wallet: with the billing app, which the chain names (./billing.ts), the only services a fuel prefix has actions of. */
export const WALLET_APP = "tokens";
/** The pinned list for the billing app `app`: (service, method), in the order they lead a transaction. */
const fuelShapeOf = (app: string) =>
    [
        { service: WALLET_APP, method: "transfer" },
        { service: app, method: "refresh_res" },
    ] as const;
/** The billing service's own kind for an account's fuel (rust/psibase/src/services/virtual_server.rs, `KIND_FUEL`: tokens's first free kind, 16, + 15). */
const KIND_FUEL = 31;
/**
 * The memo of a refill's transfer, exactly: what the resource app's client
 * plugin writes, its ONE constant `REFILL_MEMO`
 * (packages/system/VirtualServer/client-plugin/src/lib.rs, used by its
 * `top_up`; it points back here, and consent.test.ts reads that line and
 * requires the two to be the same text). So the one text in a fuel prefix
 * is nothing a page or another plugin could have chosen, and a rewording
 * of the plugin's memo fails a test before it refuses every refill.
 */
export const FUEL_MEMO = "Refilling resource buffer";

/** The file store: the one service whose grant for an app is on the chain (AN APP'S FOLDER, above). */
export const FILES_APP = "ipfs";
/** The most `putChunks` actions before the `setAppPath` of a write into an app's folder. */
export const APP_FOLDER_CHUNK_ACTIONS = 1;

/** Why `rest` is not a write into `page`'s own folder in the pinned shape; undefined: it is. From the bytes alone. */
const appFolderShape = (rest: PackedAction[], page: string): string | undefined => {
    const files = number(FILES_APP);
    const app = number(page);
    if (files === undefined || app === undefined) return "the file store or the page's app is not an account";
    if (rest.length < 1 || rest.length > APP_FOLDER_CHUNK_ACTIONS + 1) return `a write into an app's folder is at most ${APP_FOLDER_CHUNK_ACTIONS} putChunks and one setAppPath`;
    if (rest.some((a) => a.service !== files)) return "an action of another service is not a write into an app's folder";
    const last = rest[rest.length - 1];
    // The conditional form (`setAppPathIf`) is the same write, refused by the chain where the file changed: held to the same shape.
    const conditional = last.method === methodNumber("setAppPathIf");
    if (!conditional && last.method !== methodNumber("setAppPath")) return "a write into an app's folder ends in setAppPath";
    if (rest.slice(0, -1).some((a) => a.method !== methodNumber("putChunks"))) return "before setAppPath a write into an app's folder only stores the file's bytes";
    const write = conditional ? setAppPathIfOf(last.data) : setAppPathOf(last.data);
    if (!write) return "setAppPath's arguments are not a write into an app's folder";
    if (write.app !== app) return `a page of ${page} writes ${page}'s own folder, not another app's`;
    return undefined;
};

/**
 * The account-control services: see DENYLIST above. `auth-` is matched at the
 * name's beginning, so an account anybody creates as `auth-foo` is denied
 * STANDING too: the safe side (its own pages still send its own actions).
 */
// (`key-roots`: what an account's keys in every app are found by. Its actions are sent by this origin's own code
// only: the publication suffix below, which the host adds from the vault's own word, and the person's remove in the
// dock, ./publish-roots.ts; never for a page or a plugin.)
// (`setcode` is not named here: it names a front, `accounts`, and is on the list as its front is. `denied`, below.)
export const DENIED: ReadonlySet<string> = new Set(["accounts", "staged-tx", "packages", "transact", "key-roots"]);
/**
 * A FRONT, above: service -> the app whose client plugin builds its actions. THE STEP-0 SPECIAL CASE, said here only:
 * one hard-coded pair. A value the chain says (the service's own row naming its front) replaces this map later.
 */
export const FRONT: Readonly<Record<string, string>> = { setcode: "accounts" };
/** Whose an action of `service` is, for every rule of this check: its front's, or its own. */
export const ownerOf = (service: string): string => (Object.prototype.hasOwnProperty.call(FRONT, service) ? FRONT[service] : service);
/** Whether `service` names a front (so it has no client plugin and no page of its own). */
const fronted = (service: string) => ownerOf(service) !== service;
/** A service on the DENYLIST, judged as its front where it names one. */
/** The beginning of an account-control service's name that is matched (DENYLIST, above). */
export const DENIED_PREFIX = "auth-";
export const denied = (service: string) => ownerOf(service).startsWith(DENIED_PREFIX) || DENIED.has(ownerOf(service));
/** The DENYLIST services that may be a JOINED service on another app's page (DENYLIST, above): one, and no pattern. */
export const JOINABLE_GUARDED: ReadonlySet<string> = new Set(["accounts"]);

/** A psibase account's name in the form an app has (host.ts `validApp`, the broker's `valid_app`). */
const APP = appNamePattern;
const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name) && !name.startsWith("x-");

/**
 * The NUMBER of what a piece of evidence names as its verify service: an account's literal name; or an app's name
 * and exactly `+255`, that app's validator (the broker's `valid_verifier`). Undefined: neither. No other sub-account
 * of an app and no other spelling of this one (a leading zero, a space, upper case, a second `+`), and never the `#`
 * text of a number: what is signed for is what the piece says, to the letter.
 */
const verifierNumber = (name: string): bigint | undefined => {
    if (!name.endsWith(VALIDATOR_SUFFIX)) return accountNumber(name);
    return isApp(name.slice(0, -VALIDATOR_SUFFIX.length)) ? accountNumberFromString(name) || undefined : undefined;
};
/** Whether `service` (a `verifierNumber`) is a validator and NOT `app`'s own: by number, as every account is compared (the broker's `anothers_validator`). */
const anothersValidator = (service: bigint, app: string) => (service & 0xffn) !== 0n && service - (service & 0xffn) !== accountNumber(app);

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((x, i) => x === b[i]);
const no = (why: string, notEntered?: NotEntered): CheckResult => ({ ok: false, why, ...(notEntered ? { notEntered } : {}) });

const number = (name: string) => accountNumber(name);
/** `ownerOf` of an action as it is read from the bytes: by the service's number. */
const FRONT_NUMBERS = new Map(Object.entries(FRONT).map(([service, front]) => [accountNumber(service)!, accountNumber(front)!]));
const ownerNumber = (service: bigint) => FRONT_NUMBERS.get(service) ?? service;

// THE PUBLICATION SUFFIX (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6A). The owner's ruling: a key is
// published "with something the user is already doing", never by a transaction of its own that nobody asked for. So
// THE HOST (./host.ts, and nothing else) may add, AFTER the actions the plugins built, at most three actions of
// `key-roots`, each at most once and in this order: `set` (THE ACCOUNT'S TWO OLDER KEY ROOTS, created only: what
// signatures are still checked against until signing moves to the statement key, section 9A; it then goes away
// whole), `publishAccount` (the account's first-contact key, where it has none yet), then `publishAppKey` (the
// user's ONE key for THE PAGE'S APP). `key-roots` stays denied everywhere else, as the billing app and `tokens` do for fuel.
// NOTHING ELSE OF `key-roots` IS A SUFFIX: no other method, no `set` that is not the create-only one of the vault's
// own two roots (`expectVersion` 0, the one suite), no second one.
//
// NO COUNT IS CARRIED: a count would be the sender's word. The suffix is FOUND here, from the bytes: every action at
// the end of the transaction that is `key-roots`' `set`, `publishAccount` or `publishAppKey`. It is then held to a PINNED
// SHAPE, and not by reading its arguments: the one to three actions that may be there are BUILT here, from the page's
// app and the keys and roots THE USER'S OWN VAULT says now (`stores.ownKeys`), and the WHOLE bytes must be equal. So:
//   - a key or a root the vault does not make is never published, whoever added the action; and the vault is asked
//     for THE ACCOUNT THE TRANSACTION IS SIGNED AS and no other (`stores.ownKeys` answers for nobody else);
//   - an app's row is for the page's app and no other; one row, of one of the two kinds;
//   - what the check accepts is byte for byte what the service will read.
// The branches below read `rest`, which has neither the prefix nor the suffix: each keeps its rule as it was.
// Refused with a suffix: nothing else in the transaction; `confirm` (refused for everything).
// A page of `key-roots` itself has no suffix: its own actions are its own (OWN), whole.
const KEY_ROOTS_NUMBER = accountNumber(KEY_ROOTS_APP)!;
const sameBytes = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, i) => byte === b[i]);
const KEY_HEX = /^(?:[0-9a-f]{2})+$/;
const keyBytes = (hex: string | undefined, length: number): Uint8Array | undefined =>
    typeof hex === "string" && hex.length === length * 2 && KEY_HEX.test(hex) ? Uint8Array.from(hex.match(/../g)!, (b) => parseInt(b, 16)) : undefined;
/**
 * The same question of a transaction as it is handed on, by NAMES (./supervisor.ts, before its rounds): answered by
 * the one walk below, so that who asks the vault and who checks never read a suffix differently.
 */
export const publicationSuffixOf = (actions: readonly { service: string; method: string }[], page: string): number =>
    publicationSuffix(actions.map((a) => ({ service: accountNumber(a.service), method: methodNumber(a.method) })) as unknown as PackedAction[], page);
/** The methods a publication suffix has, IN THE ORDER THEY COME; each at most once. Nothing is added here without the rule above being written again. */
const SUFFIX_ORDER = [SET_ROOTS, PUBLISH_ACCOUNT, PUBLISH_APP_KEY] as const;
/** How many actions at the end of `actions` are a publication's, for a page of `page`. From the bytes alone. */
export const publicationSuffix = (actions: PackedAction[], page: string): number => {
    if (page === KEY_ROOTS_APP) return 0;
    const methods = SUFFIX_ORDER.map(methodNumber);
    let count = 0;
    while (count < actions.length && actions[actions.length - 1 - count].service === KEY_ROOTS_NUMBER && methods.includes(actions[actions.length - 1 - count].method)) ++count;
    return count;
};
/** The pinned shape of a publication suffix; a sentence if it does not conform. `own`: the vault's answer. */
const publicationShape = (suffix: PackedAction[], page: string, own: OwnKeys | undefined): string | undefined => {
    if (suffix.length > SUFFIX_ORDER.length) return "a publication is at most the account's older key roots, its first-contact key and one key of the page's app";
    // ONLY A LOCKED VAULT is cured by opening it. A vault this page cannot reach (kept apart by the browser, not on
    // this device, not answering) is a plain refusal: nobody is sent to unlock what unlocking does not help.
    if (own?.unsaid === "locked") return "vault-locked: your vault is locked on this device: open it with your passkey";
    if (!own || own.unsaid !== undefined) return "your vault could not say your keys on this device";
    const app = accountNumber(page);
    if (app === undefined) return "the page that asked is not an app's";
    const roots = suffix.filter((a) => a.method === methodNumber(SET_ROOTS));
    const account = suffix.filter((a) => a.method === methodNumber(PUBLISH_ACCOUNT));
    const key = suffix.filter((a) => a.method === methodNumber(PUBLISH_APP_KEY));
    if (roots.length > 1 || account.length > 1 || key.length > 1) return "a publication names a key once";
    // (Each at most once, so the order is one comparison: the suffix is what is there of the three, in their order,
    // AND NOTHING ELSE: an action that is none of the three is not passed over, whatever found it.)
    const ordered = [...roots, ...account, ...key];
    if (ordered.length !== suffix.length || ordered.some((a, i) => suffix[i] !== a)) return "a publication is the account's older key roots, then its first-contact key, then an app's key";
    if (roots.length === 1) {
        const [enc, sig] = [keyBytes(own.roots?.enc, 65), keyBytes(own.roots?.sig, 65)];
        if (!enc || !sig || !sameBytes(roots[0].data, packSetRoots(enc, sig))) return "the key roots in the publication are not the account's two as your vault makes them, published for the first time";
    }
    if (account.length === 1) {
        const first = keyBytes(own.firstContact, 65);
        if (!first || !sameBytes(account[0].data, packPublishAccount(first))) return "the first-contact key in the publication is not the one your vault makes";
    }
    if (key.length === 1) {
        const [plain, extended] = [keyBytes(own.plain, 33), keyBytes(own.extended, 65)];
        const expected = [plain && packPublishAppKey(app, KEY_PLAIN, plain), extended && packPublishAppKey(app, KEY_EXTENDED, extended)];
        if (!expected.some((data) => data && sameBytes(key[0].data, data))) return `the key in the publication is not your key in ${page} as your vault makes it`;
    }
    return undefined;
};

/**
 * The pinned shape of a fuel prefix for the billing app `app` (the chain's answer, as the place that checks read
 * it), from the bytes alone; a sentence if it does not conform. `read`: the user's auto-fill setting with `app`.
 */
const fuelShape = (prefix: PackedAction[], user: bigint, app: string, read: AutoFillRead): string | undefined => {
    const shape = fuelShapeOf(app);
    if (prefix.length !== shape.length) return `a fuel prefix is exactly ${shape.length} actions`;
    for (let i = 0; i < shape.length; ++i)
        if (prefix[i].service !== number(shape[i].service) || prefix[i].method !== methodNumber(shape[i].method))
            return `fuel action ${i + 1} is not ${shape[i].service}.${shape[i].method}`;
    if (!read.ok) return read.why;
    const bound = read.setting;
    if (!(bound.thresholdPercent > 0)) return "the user has not turned auto-fill on";
    const transfer = transferOf(prefix[0].data);
    if (!transfer) return "the fuel transfer's arguments are not a transfer's";
    const { from, to } = transfer;
    if (from.trustee !== user || from.beneficiary !== user || from.kind !== 0 || from.tag !== 0n) return "the fuel transfer is not from the user's own balance";
    if (to.trustee !== number(app) || to.beneficiary !== user || to.kind !== KIND_FUEL || to.tag !== 0n) return "the fuel transfer is not to the user's own fuel";
    if (transfer.token !== bound.token) return "the fuel transfer is not of the billing token";
    if (transfer.amount <= 0n || transfer.amount > bound.capacity) return "the fuel transfer is more than the user's auto-fill setting allows";
    if (transfer.data.length !== 0 || transfer.flags !== 0 || transfer.terms !== 0) return "the fuel transfer carries what a refill does not";
    if (transfer.memo !== FUEL_MEMO) return "the fuel transfer's memo is not a refill's";
    if (!same(prefix[1].data, NO_ARGUMENTS)) return "refresh_res has no arguments";
    return undefined;
};

/**
 * Whether `packed` (a packed `Transaction`) may be signed for the page
 * the claims name. See the rule at the top of this file. Anything
 * unexpected is a refusal; it never throws.
 */
export const checkHostTransaction = async (packed: Uint8Array, claims: Claims, stores: ConsentStores): Promise<CheckResult> => {
    try {
        const { user, page, under, fuel, confirm } = claims;
        // EVIDENCE IS COPIED FIRST, before the first await: every test below, and what is answered,
        // is of these copies. (A piece that is not a name and two byte strings is refused here.)
        const handed = claims.evidence ?? [];
        if (!Array.isArray(handed)) return no("the evidence is not a list");
        if (handed.length > MAX_EVIDENCE) return no(`evidence: a transaction carries at most ${MAX_EVIDENCE} pieces of evidence`);
        const evidence: Evidence[] = [];
        for (const piece of handed) {
            const verifyService: unknown = piece?.verifyService;
            if (typeof verifyService !== "string") return no("evidence: a verify service is not an account");
            if (!(piece.claim instanceof Uint8Array) || !(piece.proof instanceof Uint8Array)) return no("evidence: a claim and a proof are bytes");
            if (piece.proof.length > MAX_PROOF) return no(`evidence: a proof is at most ${MAX_PROOF} bytes`);
            // WHOSE the piece is: the app whose plugin attached it. Not said: refused, not guessed.
            const by: unknown = piece?.by;
            if (typeof by !== "string" || !isApp(by)) return no("evidence: who attached a piece is not said");
            evidence.push({ verifyService, claim: piece.claim.slice(), proof: piece.proof.slice(), by });
        }
        const sender = user ? accountNumber(user) : undefined;
        if (sender === undefined) return no("nobody is signed in");
        if (!isApp(page)) return no("the page that asked is not an app's");
        // THE DOCK'S MARK: the one name or none (./shell.ts). Whose session is checked follows from it.
        const shell = claims.shell;
        if (shell !== undefined && !isShell(shell)) return no("only the dock speaks for an app it names");
        if (shell !== undefined && page === shell) return no("the dock has no actions of its own");
        const session = shell ?? page;
        if (typeof confirm !== "boolean") return no("whether the user is asked is not said");
        if (under !== undefined && !isApp(under)) return no("what keeps the standing permission is not an app");
        // JOINED, copied before the first await as the evidence is: what is tested is what was handed in.
        const said: unknown = claims.joined ?? [];
        if (!Array.isArray(said)) return no("the joined services are not a list");
        const joined: Joined[] = [];
        for (const one of said) {
            const service: unknown = one?.service;
            const how: unknown = one?.how;
            if (typeof service !== "string" || !isApp(service)) return no("a joined service is not an app");
            if (typeof how !== "string" || !(ALLOWED_HOW as readonly string[]).includes(how)) return no(`how the user allowed ${service}'s actions is not a way this host knows`);
            if (joined.some((j) => j.service === service)) return no(`${service} is named twice among the joined services`);
            joined.push({ service, how });
        }
        // BACKGROUND's mark, copied before the first await as the rest is: a mark that is there is words.
        const marked: unknown = claims.background;
        if (marked !== undefined && (marked === null || typeof marked !== "object" || typeof (marked as { words?: unknown }).words !== "string"))
            return no("what a background transaction is sent under is not said");
        const background = marked === undefined ? undefined : { words: (marked as { words: string }).words };

        let actions: PackedAction[];
        try {
            actions = actionsOf(packed);
        } catch (e) {
            return no(`the transaction cannot be read: ${(e as Error).message}`);
        }
        if (actions.length === 0) return no("a transaction with no action");
        if (actions.some((a) => a.sender !== sender)) return no(`an action sent by another account is not signed as ${user}`);

        // FUEL: for what the actions ARE.
        // THE PUBLICATION SUFFIX, found from the bytes (above). What is between the prefix and it is what the plugins built.
        const published = publicationSuffix(actions, page);
        if (!Number.isInteger(fuel) || fuel < 0 || fuel + published >= actions.length)
            return no(published > 0 && Number.isInteger(fuel) && fuel >= 0 && fuel < actions.length ? "a publication rides a transaction the user is making: it is not sent alone" : "the fuel prefix is not a prefix of this transaction");
        const suffix = actions.slice(actions.length - published);
        // BACKGROUND IS ONE SHAPE of the broker's fields and no other: nobody is to be asked, the page's app's own
        // plugin built it (`under` is the page's app itself), alone, with no evidence. Said first, in its own
        // words: a transaction nobody asked for is never judged by a branch that is for a page's. (Its refusals
        // have no kind of their own: each is a `host` failure, as "no page asked for this transaction" is.)
        if (background) {
            if (confirm) return no("a transaction the person would be asked about is not sent in the background");
            if (joined.length > 0) return no("a transaction several apps' plugins built is not sent in the background");
            if (evidence.length > 0) return no("a transaction with evidence is not sent in the background");
            if (under !== page) return no(`only ${page}'s own plugin sends ${page}'s transactions in the background`);
            // AND IT BUYS NO FUEL: one the broker put a fuel prefix on is refused whole, in the pinned shape or not,
            // before anything is read for it (the auto-fill setting below, the switch). NO FUEL IN THE BACKGROUND, above.
            if (fuel > 0) return no(NEEDS_FUEL);
        }
        // WHO BILLS, AS THIS PLACE READS IT (FUEL, above): asked only for a transaction that comes with a prefix,
        // and of the chain by this place's own reader, never of whoever handed the transaction on. A reader that
        // throws gave no answer.
        let bills: WhoBills;
        if (fuel > 0 && stores.billing) {
            try {
                bills = await stores.billing();
            } catch {
                bills = undefined;
            }
        }
        // WHAT LEADS AS FUEL: the broker's count where this place has an app to hold the shape to; else NOTHING, and
        // the leading actions are in `rest`, judged by the branch like any other.
        const lead = fuel > 0 && isApp(bills) ? fuel : 0;
        const prefix = actions.slice(0, lead);
        const rest = actions.slice(lead, actions.length - published);
        if (lead > 0) {
            const app = bills as string;
            const setting: AutoFillRead = stores.autoFill ? await stores.autoFill(user, app) : { ok: false, why: "the user's auto-fill setting cannot be read here" };
            const wrong = fuelShape(prefix, sender, app, setting);
            if (wrong) return no(`fuel: ${wrong}`);
            if (rest.some((a) => a.service === number(app))) return no(`fuel: an action of ${app} follows the fuel prefix`);
        }

        // The branches, exclusive on the broker's fields.
        if (confirm && under !== undefined) return no("a transaction is under a standing permission or to be confirmed, not both");
        if (joined.length > 0 && (confirm || under !== undefined))
            return no("a transaction is allowed by the plugins that built it, or to be confirmed, or under a standing permission: one of them");
        // (Before the next line, and for good: when the consent page is built, evidence is still not asked about.)
        if (confirm && evidence.length > 0) return no("evidence: a transaction with evidence is the app's own, started in its own page: it is not asked about");
        // (The words are a contract with pages and tests. What they mean since gofractally/psibase#2463: an action
        // of another app is in it WITHOUT that app's plugin's word that the user allowed it. Nobody asks here.)
        if (confirm) return no("declined: this needs your confirmation, which this client cannot ask for yet");
        // (THE THREE REFUSALS OF THIS KIND, here and in JOINED and STANDING below, say beside their sentence WHOSE
        // SESSION WAS ASKED and for which account: `CheckResult.notEntered`. The sentences are as they were.)
        if ((await stores.enteredAs(session)) !== user) return no(`not-signed-in: ${session} is not entered as ${user} in this browser`, { app: session, account: user, why: "page" });
        // THE DOCK (`home`) is where an app's page RUNS: what an app's own page may have signed, its page in
        // the dock may (a standing permission, a transaction several apps' plugins built, evidence), under the
        // dock's one session for every app; an account-control service's own page too, as from its own address.
        // (NOT `key-roots` in the dock: its actions are this origin's own code's only, ./publish-roots.ts.)
        if (shell !== undefined && page === KEY_ROOTS_APP && denied(page)) return no(`an action of ${page} is sent from its own page only, not from the dock`);
        // A SERVICE THAT NAMES A FRONT HAS NO PAGE: nothing is signed for one, at any address.
        if (fronted(page)) return no(`${page} has no page of its own: the plugin of ${ownerOf(page)} builds its actions, and they are sent from a page of ${ownerOf(page)}`);
        // THE PUBLICATION SUFFIX: the pinned shape, with the keys the user's own vault says now.
        // THE VAULT IS ASKED LAST: only for a transaction every other rule of its branch has passed (`signed`).
        if (suffix.length > 0) {
            if (!stores.ownKeys) return no("publication: the vault cannot be asked here which keys are the user's");
            // (More than the three that can be there: refused before the vault is asked.)
            if (suffix.length > SUFFIX_ORDER.length) return no(`publication: ${publicationShape(suffix, page, {})}`);
        }
        /**
         * WHAT A YES IS ANSWERED WITH: the checked transaction, and THE HASHES A KEY'S CLAIM MAY CARRY as the network
         * and the sender's own record say them NOW (`stores.keyHashes`), which what leaves is held to. Read by every
         * check that answers yes; where they could not be read nothing is signed, in the reader's words.
         */
        const withKeyHashes = async (passed: Checked): Promise<CheckResult> => {
            // (What passed as a refill is said with the answer, `Checked.fuel`: whoever reads the answer knows which
            // of the checked actions led as fuel, by this place's own reading and no sender's count.)
            const checked: Checked = lead > 0 ? { ...passed, fuel: lead } : passed;
            if (!stores.keyHashes) return { ok: true, checked };
            const keyHashes = await keyHashesNow();
            return typeof keyHashes === "string" ? no(keyHashes) : { ok: true, checked: { ...checked, keyHashes } };
        };
        /**
         * THIS CHECK'S ONE READING of the hashes a key's claim may carry (`stores.keyHashes`, which the place has),
         * or why there is none: the list, or the refusal's sentence. ONE: the set no evidence may carry a hash of
         * (EVIDENCE, below) is the set the check answers with, which the door holds what leaves to. The next check
         * reads again.
         */
        let keyHashesRead: Promise<readonly string[] | string> | undefined;
        const keyHashesNow = () =>
            (keyHashesRead ??= (async (): Promise<readonly string[]> => [...(await stores.keyHashes!(user))])().catch((e: unknown) => `${(e as Error)?.message ?? e}: nothing is signed`));
        /** The branch's own rules passed: what is left is the hashes a key's claim may carry, and the suffix's shape, with the vault's answer. */
        const signed = async (checked: Checked): Promise<CheckResult> => {
            const read = await withKeyHashes(checked);
            if (!read.ok) return read;
            if (suffix.length > 0) {
                const wrong = publicationShape(suffix, page, await stores.ownKeys!(user, page));
                if (wrong) return no(/^vault-locked: /.test(wrong) ? wrong : `publication: ${wrong}`);
            }
            return read;
        };
        /** Whose session says that `app` is the user's here: the app's own; in the dock (the one mark there is), the dock's one session. */
        const sessionOf = (app: string) => (shell !== undefined ? session : app);

        // EVIDENCE, for the two branches that carry it: the bounds again, then whose word each verify service is.
        // Answers the checked pieces, or the words of the refusal.
        const checkedEvidence = async (): Promise<Checked["evidence"] | string> => {
            if (evidence.length === 0) return [];
            const out = evidenceOutOfBounds(evidence);
            if (out) return `evidence: ${out}`;
            const services = evidence.map((piece) => verifierNumber(piece.verifyService));
            if (services.some((s) => s === undefined)) return "evidence: a verify service is not an account";
            if (evidence.some((piece) => keyVerifier(piece.verifyService))) return "evidence: a key verifier checks signatures, not evidence";
            // WHOSE LIST: the app whose plugin ATTACHED the piece (`by`), which is the page's own app for
            // `submit_with` and may be another's for a piece attached to a shared transaction (`tx_prove`:
            // bridge's page, bridge's action, relay's plugin attaching relay's own package's verifier). The
            // ACTIONS are judged apart, by the branch. Each list is read once.
            const lists = new Map<string, string[] | undefined>();
            for (const [i, piece] of evidence.entries()) {
                // A VALIDATOR IS NAMED ONLY BY ITS OWN APP'S PLUGIN, whatever a list says: another app's is no app's to
                // name, though one package installed both. (Nothing is asked of the chain for it.)
                if (anothersValidator(services[i]!, piece.by)) return `evidence: ${piece.verifyService} is not a verify service of ${piece.by}'s`;
                if (!lists.has(piece.by)) {
                    const list = stores.verifiers ? await stores.verifiers(piece.by) : undefined;
                    lists.set(piece.by, Array.isArray(list) ? list : undefined);
                }
                const allowed = lists.get(piece.by);
                if (!allowed) return `evidence: the network could not be asked which verify services are ${piece.by}'s`;
                if (!allowed.includes(piece.verifyService)) return `evidence: ${piece.verifyService} is not a verify service of ${piece.by}'s`;
            }
            // THE HASH EACH CLAIM CARRIES, last: only for pieces the rule by account has passed.
            const hashes = await evidenceHashes();
            if (typeof hashes === "string") return hashes;
            // (The copies made at the top: what was checked, not what the caller can still change.)
            return evidence.map((piece, i) => ({
                verifyService: piece.verifyService,
                claim: { verifier: hashes[i]!, data: piece.claim },
                proof: piece.proof,
            }));
        };
        /**
         * THE HASH OF THE CODE EACH PIECE'S VERIFY SERVICE HOLDS NOW (gofractally/psibase#3275), in the pieces'
         * order, each piece with bytes of its own; or the words of the refusal. The plugin named an ACCOUNT and the
         * rule above decided by it; ONLY THE HOST WRITES THE HASH, which it reads here for this check
         * (`stores.codeHash`: each account once) and keeps nowhere.
         * EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS HASH: a piece whose account holds code with a hash a key's claim
         * could carry (this check's reading of `stores.keyHashes`: what the network's key checkers hold now, and
         * what the sender's own record holds beside a key) is refused, whatever the account is called. THE WHOLE
         * HASH decides: code whose hash only begins as a key checker's does is no key checker.
         * A PLACE THAT READS NO HASHES (no `keyHashes`) has decided by the accounts alone: its pieces carry 32 zero
         * bytes (`noCode`), never an account's number, and nothing that carries a claim leaves by its check
         * (`whyNotSigned`).
         */
        const evidenceHashes = async (): Promise<Uint8Array[] | string> => {
            if (!stores.keyHashes) return evidence.map(() => noCode());
            if (!stores.codeHash) return "evidence: which code a verify service holds cannot be read here";
            const keyHashes = await keyHashesNow();
            if (typeof keyHashes === "string") return keyHashes;
            const held = new Map<string, Uint8Array>();
            for (const { verifyService } of evidence) {
                if (held.has(verifyService)) continue;
                let hash: Uint8Array;
                try {
                    hash = Uint8Array.from(await stores.codeHash(verifyService));
                } catch (e) {
                    return `evidence: ${(e as Error)?.message ?? e}`;
                }
                if (keyHashes.includes(hashText(hash))) return `evidence: ${verifyService} holds code that checks a key: a key's checker checks signatures, not evidence`;
                held.set(verifyService, hash);
            }
            return evidence.map((piece) => Uint8Array.from(held.get(piece.verifyService)!));
        };

        // BACKGROUND: no page asked; the page's app's own plugin sent it by `submit_under` (SENT IN THE BACKGROUND,
        // above). Everything that is read from the bytes and the names first; THE SWITCH LAST, read now.
        if (background) {
            // ONLY FROM A PAGE THE DOCK CARRIES (the one mark there is): the dock is where the person is told of it (host.ts `toldOf`).
            if (shell === undefined) return no(notTold(page));
            if (denied(page)) return no(`an action of ${page} is sent from its own page with the person there, never in the background`);
            if (suffix.length > 0) return no("a publication rides a transaction the person is making, never one sent in the background");
            if (rest.some((a) => ownerNumber(a.service) !== number(page))) return no(`an action of another service is not sent in the background for ${page}`);
            const words = wordsFault(background.words, WORDS_MAX);
            if (words) return no(`the words a background transaction is sent under: ${words}`);
            if (!stores.background || (await stores.background(user, page)) !== true)
                return no(switchOff(page, user));
            return withKeyHashes({ branch: "background", actions, evidence: [] });
        }

        // JOINED: several apps' plugins built it, and each other app's plugin said the user allowed its actions.
        if (joined.length > 0) {
            if (joined.some((j) => j.service === page)) return no(`${page}'s own actions are its own page's: it is not a joined service there`);
            // (A service that names a front has no plugin that could have joined: its front joins, with its actions.)
            const front = joined.find((j) => fronted(j.service));
            if (front) return no(`${front.service} has no client plugin of its own: the plugin of ${ownerOf(front.service)} builds its actions, and it is ${ownerOf(front.service)} that joins`);
            const named = new Set([number(page), ...joined.map((j) => number(j.service))]);
            const stray = rest.find((a) => !named.has(ownerNumber(a.service)));
            if (stray) return no(`an action of a service that is neither ${page} nor one whose plugin said the user allowed it is not signed for a page of ${page}`);
            for (const j of joined) {
                if (!rest.some((a) => ownerNumber(a.service) === number(j.service))) return no(`${j.service} is said to have joined, and no action is its`);
                if (denied(j.service) && !JOINABLE_GUARDED.has(j.service)) return no(`an action of ${j.service} is sent from its own page only, never from another app's`);
            }
            // (`once` or `standing`: the plugin's word either way, WHOSE THE DECISION IS. No record of this host's is read.)
            for (const j of joined)
                if ((await stores.enteredAs(sessionOf(j.service))) !== user)
                    return no(`not-signed-in: ${j.service}, whose plugin allowed its action, is not entered as ${user} in this browser`, { app: sessionOf(j.service), account: user, why: "joined" });
            const pieces = await checkedEvidence();
            if (typeof pieces === "string") return no(pieces);
            return signed({ branch: "joined", actions, evidence: pieces });
        }

        if (under === undefined) {
            if (rest.some((a) => ownerNumber(a.service) !== number(page))) return no(`an action of another service is not signed for a page of ${page} unasked`);
            const pieces = await checkedEvidence();
            if (typeof pieces === "string") return no(pieces);
            return signed({ branch: "own", actions, evidence: pieces });
        }

        // No evidence under a standing permission: it is the app's own transaction's alone.
        if (evidence.length > 0) return no("evidence: a transaction with evidence is not signed under a standing permission");

        if (under === page) return no("a standing permission is another app's");
        // (The DENYLIST first: nothing is signed under an account-control service, or a service whose front is one, whatever the actions are.)
        if (denied(under)) return no(`an action of ${under} is never signed under a standing permission`);
        if (rest.some((a) => ownerNumber(a.service) !== number(under))) return no(`an action of another service is not signed under a standing permission of ${under}`);
        // AN APP'S FOLDER: the grant is on the chain and the chain checks it; the shape is the protection, and it is
        // ALL that is signed under the file store. (Nothing of it is kept on this device: not Files being entered
        // as the user in this browser, which a standing permission needs because its keeper's own session gave it.
        // Here the user's signature as themselves, for this app's own folder, is all there is, and a device that
        // never opened Files writes too.)
        if (under === FILES_APP) {
            const wrong = appFolderShape(rest, page);
            if (wrong) return no(`app-folder: ${wrong}`);
            return signed({ branch: "app-folder", actions, evidence: [] });
        }
        // STANDING: the plugin of `under` built these actions and said its permission covers them (the broker's
        // word). The decision is that plugin's, from its own saved rows; no record of this host's is read.
        if ((await stores.enteredAs(sessionOf(under))) !== user)
            return no(`not-signed-in: ${under}, which keeps the permission, is not entered as ${user} in this browser`, { app: sessionOf(under), account: user, why: "standing" });
        return signed({ branch: "standing", actions, evidence: [] });
    } catch (e) {
        return no(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};

/**
 * Whether the packed `Transaction` about to be sent has EXACTLY the
 * checked actions: as many, in order, each with the same sender, service,
 * method and bytes. Synchronous: it is called where the bytes leave.
 *
 * OUTSIDE THIS COMPARISON: the header, and the pushed `SignedTransaction`'s
 * claims and proofs. `whyNotSigned` below is the whole comparison, of the
 * signed transaction: use that where the bytes leave.
 */
export const sameActions = (packed: Uint8Array, checked: Checked): boolean => {
    let actions: PackedAction[];
    try {
        actions = actionsOf(packed);
    } catch {
        return false;
    }
    return (
        actions.length === checked.actions.length &&
        actions.every((a, i) => {
            const c = checked.actions[i];
            return a.sender === c.sender && a.service === c.service && a.method === c.method && same(a.data, c.data);
        })
    );
};

/**
 * One signature the key store made while a client plugin's transaction was
 * open: the key it was asked to sign with (the public key's bytes, as a key
 * claim carries them) and the signature it answered. In the browser every
 * signature of the legacy path passes the frame's own `sign`
 * (supervisor.ts), which records them. `digest`: the 32 bytes the key
 * store was asked to sign, as that `sign` handed them over: what a
 * transaction signed for a head is held to (signing-head.ts
 * `whyNotForHead`).
 */
export type KeyStoreSignature = { key: Uint8Array; signature: Uint8Array; digest?: Uint8Array };

const NOT_CHECKED = "the transaction about to be sent is not the one that was checked";
/** Why an account's own way of signing is not one the host signs with. */
const cannotUse = (how: string) =>
    `${NOT_CHECKED}: this account ${how}; the host signs for an account that signs with ONE key (auth-sig, auth-recover) or with none (auth-any), so this account cannot use an app's client plugin here`;

/**
 * Why the packed `SignedTransaction` about to be sent is NOT exactly what
 * was checked, in words for whoever asked; undefined: it is. It is exactly
 * that when ALL of these hold:
 *   - the bytes are one signed transaction in its one form, with no
 *     `subjectiveData` (transaction.ts `signedOf`: enforced there, on the
 *     outer record as on the inner);
 *   - its actions are the checked actions (`sameActions`);
 *   - claims = the key store's own claim, then exactly the checked
 *     evidence's claims, in order, each with the hash of code the check
 *     read for its verify service (never that account's number) and the
 *     same bytes. The key store's own is ONE claim of a key (its verifier
 *     is a hash the check read: `Checked.keyHashes`) whose bytes
 *     are THE KEY THE KEY STORE WAS ASKED TO SIGN WITH (`made`: exactly one
 *     signature was made for this transaction); or NONE, for an account
 *     whose auth service asks for no key (auth-any), and then the
 *     transaction has NO EVIDENCE either and no signature was made;
 *   - proofs = as many as the claims: first THE SIGNATURE THE KEY STORE
 *     ANSWERED, byte for byte, then exactly the checked evidence's proofs.
 * So a transaction that was checked with no evidence leaves with at most
 * one claim and one proof, the key store's, and nothing a plugin said is
 * among them; and evidence never stands at claim 0. No evidence carries
 * a hash a key's claim could carry (held here on what leaves).
 * AN ACCOUNT THAT SIGNS ANOTHER WAY (its auth plugin answers a claim whose
 * hash is not a key checker's, or more than one claim; or a
 * legacy plugin added a claim of its own) is refused here for EVERY client
 * plugin's transaction, and only here: after its signature was made (and
 * dropped: see supervisor.ts `checkOutgoing`). The words say so.
 * OUTSIDE THE COMPARISON, and why: WHICH key the user's account has (the
 * key store's and the chain's matter: this compares the claim with the key
 * that signed, not with a key read from the chain); and the header's
 * expiration or sequence (the signer's: the legacy `transact` plugin signs
 * a page's transaction sequenced, good for 120 blocks:
 * gofractally/psibase#2512).
 * HELD BESIDE THIS COMPARISON, where it is called (supervisor.ts
 * `checkOutgoing`), by signing-head.ts `whyNotForHead`: the block the
 * header names, its budget for the proofs, and the hash the signature is
 * over, each against the one head the signing read.
 * Synchronous: it is called where the bytes leave.
 */
export const whyNotSigned = (signed: Uint8Array, checked: Checked, made: readonly KeyStoreSignature[]): string | undefined => {
    try {
        let read: { transaction: Uint8Array; proofs: Uint8Array[] };
        let claims: PackedClaim[];
        try {
            read = signedOf(signed);
            claims = claimsOf(read.transaction);
        } catch (e) {
            return `${NOT_CHECKED}: ${(e as Error).message}`;
        }
        const { transaction, proofs } = read;
        if (!sameActions(transaction, checked)) return `${NOT_CHECKED}: its actions are not the checked actions`;
        const n = checked.evidence.length;
        // A KEY'S CLAIM IS KNOWN BY THE HASH IT CARRIES (gofractally/psibase#3275): its verifier, ALL 32 BYTES, is one
        // of the hashes the check read (`Checked.keyHashes`: what the network's key checkers hold now, and what the
        // sender's own record holds beside a key). By nothing else: not by a part of the hash, not by a checker
        // account's number, and not by a list of names. A check that read none lets nothing leave that carries a
        // claim.
        const keyHashes = checked.keyHashes;
        if (claims.length > 0 && keyHashes === undefined) return `${NOT_CHECKED}: which code checks a key was not read where it was checked`;
        const keyClaim = (c: PackedClaim) => keyHashes !== undefined && keyHashes.includes(hashText(c.verifier));
        // The key store's own: one claim of a key; or none, and then no evidence.
        const own = claims.length - n;
        if (own < 0) return `${NOT_CHECKED}: checked evidence is missing from it`;
        if (own > 1) return cannotUse(`signs with ${own} claims of its own`);
        if (own === 1 && !keyClaim(claims[0]))
            return cannotUse("signs with a claim that is not a key's (the code it names checks no key on this network now, and is none that this account's record holds beside a key)");
        if (own === 0 && n > 0)
            return `${NOT_CHECKED}: evidence: this account signs with no key, and evidence follows the signer's key claim: an account whose auth service asks for no key sends no evidence through the host`;
        if (proofs.length !== claims.length) return `${NOT_CHECKED}: it has ${claims.length} claim(s) and ${proofs.length} proof(s)`;
        // The claim is the key that signed, and the first proof is the signature that was made.
        if (made.length !== own) return `${NOT_CHECKED}: the key store made ${made.length} signature(s) for it, and its own claims are ${own}`;
        if (own === 1) {
            if (!same(claims[0].data, made[0].key)) return `${NOT_CHECKED}: its key claim is not the key the key store signed with`;
            if (!same(proofs[0], made[0].signature)) return `${NOT_CHECKED}: its first proof is not the signature the key store made`;
        }
        // (No evidence carries a hash a key's claim could carry. Held here, on what leaves, whatever was checked.)
        if (claims.slice(own).some(keyClaim)) return `${NOT_CHECKED}: a claim that a key's claim could be stands among the evidence`;
        // BY THE WHOLE HASH: each claim's verifier is, byte for byte, the hash the check read for the piece's account
        // (`Checked.evidence`), and not that account's number.
        const sameEvidence = checked.evidence.every(
            (piece, i) => same(claims[own + i].verifier, piece.claim.verifier) && same(claims[own + i].data, piece.claim.data) && same(proofs[own + i], piece.proof),
        );
        return sameEvidence ? undefined : `${NOT_CHECKED}: its evidence is not the checked evidence`;
    } catch (e) {
        return `${NOT_CHECKED}: ${(e as Error)?.message ?? e}`;
    }
};

/** Whether the packed `SignedTransaction` about to be sent is EXACTLY what was checked: see `whyNotSigned`. */
export const sameSigned = (signed: Uint8Array, checked: Checked, made: readonly KeyStoreSignature[]): boolean => whyNotSigned(signed, checked, made) === undefined;

/** Whether the network bills, and in which token: ONE query of the resource service. */
export const BILLING_QUERY = "query { getBillingConfig { enabled token } }";
/**
 * THE FIRST FUEL THE ACCOUNT WAS GIVEN: the oldest movement INTO the one address the resource service holds the
 * user's fuel at, in the token service's history log. The service takes no filter: the account's history of the
 * billing token is asked OLDEST FIRST, one page of 100 entries, and the first of them that is into that address is
 * taken (an account whose first fuel is not among its first 100 entries of the token has none here). The amount is
 * a whole number of the token's smallest unit, in decimal digits. It is what the top-up level is where the user
 * chose none on this device.
 */
export const FIRST_FUEL_QUERY = (user: string, token: number) =>
    `query { history(user: "${user}", tokenId: ${token}, first: 100) { edges { node { transfer { tokenId to amount } } } } }`;

const U64_MOST = 2n ** 64n - 1n;
/** An amount in the smallest unit from a string that is ALL DIGITS; anything else is undefined. */
export const wholeUnits = (written: unknown): bigint | undefined => {
    if (typeof written !== "string" || !/^(0|[1-9][0-9]*)$/.test(written) || written.length > 20) return undefined;
    const units = BigInt(written);
    return units <= U64_MOST ? units : undefined;
};

const COULD_NOT_ASK = "the network could not be asked for the user's auto-fill setting";
/** With nothing kept on the device: on, below 20 percent, up to the account's first fuel (the plugin's `AutoFill::default_setting`). */
const NOTHING_KEPT: AutoFillKept = { on: true, thresholdPercent: 20, topUp: 0n };
/**
 * The user's auto-fill setting, read now. THE SETTING IS THE DEVICE'S: `kept` answers the resource app's row in
 * the host's own tables for this user (lowercase hex; null: no row, and the defaults stand), which is where the
 * plugin itself reads it when it adds a refill. It is not asked of the plugin: the host reads the row. THE CHAIN
 * IS ASKED TWO THINGS, each of the service whose own it is, with the user's token (`ask` posts one GraphQL query
 * and answers the body's text; rejecting, or answering undefined, when the node did not answer): the billing token
 * (the billing app `app`: the chain's answer, as the place that asks read it, ./billing.ts), and, only where the
 * device keeps no level of the user's own, the account's first fuel (`tokens`).
 *
 * WHAT THE BOUND IS WORTH: a refill is a transfer from the user's own balance into the user's own fuel, and of no
 * more than the top-up level. The level is the user's word on this device. It was the user's word on the chain,
 * written by a transaction the host checked; it is now a row the resource app's own plugin writes when its own view
 * asks, so the resource app's plugin is trusted with it. What stays pinned whoever wrote it: whose balance, whose
 * fuel, which token, the memo, and nothing else in the prefix.
 *
 * Every amount is an INTEGER of the token's smallest unit: the row's, or a string that must be all digits. A
 * failure says what failed: a network that could not be asked is not a user who turned auto-fill off.
 */
export const readAutoFill = async (
    user: string,
    app: string,
    ask: (service: string, query: string) => Promise<string | undefined>,
    kept: () => Promise<string | null>,
): Promise<AutoFillRead> => {
    const no = (why: string): AutoFillRead => ({ ok: false, why });
    if (accountNumber(user) === undefined) return no(COULD_NOT_ASK);
    let setting: AutoFillKept | undefined;
    try {
        const row = await kept();
        setting = row === null ? NOTHING_KEPT : autoFillRowOf(row);
    } catch {
        return no("the auto-fill setting this device keeps could not be read");
    }
    if (!setting) return no("the auto-fill setting this device keeps is not one: it is not guessed");
    if (!setting.on) return no("the user has not turned auto-fill on");
    const asked = async (service: string, query: string): Promise<Record<string, any> | undefined> => {
        try {
            const text = await ask(service, query);
            const parsed = text === undefined ? undefined : JSON.parse(text);
            return parsed && typeof parsed === "object" && !parsed.errors && parsed.data && typeof parsed.data === "object" ? parsed.data : undefined;
        } catch {
            return undefined;
        }
    };
    const billing = await asked(app, BILLING_QUERY);
    if (!billing) return no(COULD_NOT_ASK);
    const config = billing.getBillingConfig;
    if (!config || config.enabled !== true) return no("the network does not bill: there is no fuel to refill");
    if (!Number.isInteger(config.token) || config.token <= 0) return no(COULD_NOT_ASK);
    if (setting.topUp > 0n) return { ok: true, setting: { token: config.token, capacity: setting.topUp, thresholdPercent: setting.thresholdPercent } };
    // No level of the user's own on this device: the account's first fuel, as the token service's history has it.
    const history = await asked(WALLET_APP, FIRST_FUEL_QUERY(user, config.token));
    const edges = history?.history?.edges;
    if (!Array.isArray(edges)) return no(COULD_NOT_ASK);
    // (The page is the account's oldest entries of the token: the FIRST of them that is into its fuel.)
    const intoFuel = (transfer: any): boolean => {
        const to = transfer?.to;
        // (Accounts by NUMBER: the service answers one as the text of its number, `#...` for a hashed name; the user is known by its spelling.)
        const is = (answered: unknown, account: bigint | undefined) => typeof answered === "string" && account !== undefined && accountNumberFromString(answered) === account;
        return !!transfer && transfer.tokenId === config.token && !!to && is(to.trustee, number(app)) && is(to.beneficiary, number(user)) && to.kind === KIND_FUEL && to.tag === "0";
    };
    const first = edges.map((edge: any) => edge?.node?.transfer).find(intoFuel);
    if (!first) return no("the network keeps no first fuel for this account, and no top-up level is chosen on this device: there is nothing to fill to");
    const capacity = wholeUnits(first.amount);
    if (capacity === undefined) return no("the account's first fuel is not a whole number of the billing token's smallest unit: it is not guessed");
    return { ok: true, setting: { token: config.token, capacity, thresholdPercent: setting.thresholdPercent } };
};

/**
 * THE CHECK for a transaction the host is about to hand on, as every place
 * that hands it on makes it: its actions packed as the transaction they
 * will be (the signer adds the tapos and the claims, which the check does
 * not read), with the claims the broker and the page's origin give. Rejects
 * with why it is not signed. A refusal because an app is not entered as the
 * account carries that as a MARK on the Error (./failure.ts `notEnteredOf`),
 * beside its sentence.
 */
export type HostTransaction = {
    actions: { service: string; method: string; data: Uint8Array }[];
    /** The broker's words: see `Claims`. */
    confirm: boolean;
    under: string | undefined;
    fuel: number;
    /** The broker's `joined`: see `Claims`. Absent: none. */
    joined?: Joined[];
    /** The plugin that submitted. */
    opener: string;
    /** The broker's `evidence` (the plugin's `submit_with`). Absent: none. */
    evidence?: Evidence[];
    /**
     * Set only by the frame of THE DOCK (./shell.ts), for the key store's side: the app the page's channel is
     * the view of. Whoever takes it checks that the page's origin is the dock's.
     */
    view?: string;
    /** See `Claims.background`: set by the host for a transaction no page asked for. Absent: a page asked. */
    background?: { words: string };
};
/** `shell`: see `Claims.shell`. */
export const checkSubmit = async (request: HostTransaction, page: string, user: string, stores: ConsentStores, shell?: string) => {
    let packed: Uint8Array;
    try {
        packed = packTransaction(request.actions.map((a) => ({ sender: user, ...a })));
    } catch (e) {
        throw new Error(failure("host", `the transaction cannot be packed: ${(e as Error).message}`));
    }
    const result = await checkHostTransaction(
        packed,
        {
            user,
            page,
            opener: request.opener,
            under: request.under,
            fuel: request.fuel,
            confirm: request.confirm,
            ...(request.joined?.length ? { joined: request.joined } : {}),
            evidence: request.evidence,
            ...(shell !== undefined ? { shell } : {}),
            ...(request.background !== undefined ? { background: request.background } : {}),
        },
        stores,
    );
    if (!result.ok) {
        const refusal = new Error(/^[a-z-]+: /.test(result.why) ? result.why : failure("host", result.why));
        throw result.notEntered ? markNotEntered(refusal, result.notEntered) : refusal;
    }
    return result.checked;
};

