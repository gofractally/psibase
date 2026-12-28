// WHAT THIS PAGE'S OWN SIGNING IS GIVEN OF THE CHAIN (doc/consensus/claims.md, section 8; gofractally/psibase#3275).
//
// The page signs one thing by itself: the sign-in of a new account (signup.ts). It packs its transaction with the
// shared library's module (common-lib transaction-bytes.ts), which asks no node; what is asked of the node is THE
// SIGNING HEAD and WHICH CODE CHECKS A KEY NOW, and both are asked by the signing function itself, once, when
// everything else is in hand: the passkey was used long before, and nothing a person waits on comes after they are
// read. So each is HANDED IN AS A FUNCTION (`AskHead`, `AskCheckers`), never as a value read earlier, and nothing of
// either is kept for the next signing.
//
// THE KEY THIS PAGE SIGNS WITH IS ONE NO AUTH SERVICE HAS STORED YET (a new account's key, proven for the first
// time): its claim names the code that the default checker ACCOUNT of the key's type holds now, by the hash of that
// code, all 32 bytes (`claimChecker`), as this page's own host answers it. That hash has nothing to do with how the
// key was made: the label of a key's type in the derivation (account-keys.ts `TYPE_LABEL`) is a number, for good,
// and is another type than the 32 bytes here, so neither can be handed where the other is wanted.
// (These modules of the shared library, from their sources: none imports anything of a page. The head and its
// reader come from the library's entry `./tapos`: the reader is the format library's, which that entry brings.)
//
// THE READER OF A HEAD IS NOT PART OF THIS PAGE'S SCRIPT. Of everything the page does, only a sign-up that goes into
// an app reads a head here, and the entry that brings the reader (the format library with it) is larger than all the
// rest of the script together. So the entry is a file of its own, ASKED FOR WHEN SUCH A SIGN-UP STARTS (`headReader`,
// handed to the early check `cannotSignHere`, before any passkey is asked for), and only its type is named where
// this module stands. Every other visit to the page never loads it.
import { type Checker, cannotCheckHere, checkerOf, fetchCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { signatureBudget } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { type VerifiedKeyType, verifierForKeyType } from "../../../../CommonApi/common/packages/common-lib/src/verifier";
import type { SigningHead } from "@psibase/common-lib/tapos";
import { accountNumber } from "./account-keys";

export type { Checker, SigningHead };

/** What reads a head from the bytes the node answers: the shared library's `readSigningHead`. */
export type ReadHead = (packed: Uint8Array) => SigningHead;

/** Asks for the reader of a head. */
export type AskReader = () => Promise<ReadHead>;

let asked: Promise<ReadHead> | undefined;

/**
 * The reader of a head: the shared library's entry `./tapos`, a file of this page's own that is asked for at the
 * first asking here and NEVER AGAIN. Every asking is answered with that one asking's outcome, its failure too: the
 * early check starts it, and a signing that follows waits for the same one, so no signing can meet a file that did
 * not come once a passkey was made.
 */
export const headReader: AskReader = () => (asked ??= import("@psibase/common-lib/tapos").then((entry) => entry.readSigningHead));

/** Asks the node for its signing head, now. */
export type AskHead = () => Promise<SigningHead>;

/**
 * The node's signing head, asked of this page's own host and never answered from a cache: packed bytes, 67 today.
 * The reader is had first (`headReader`: the one asking for it, which the early check started), then the node is
 * asked.
 */
export const askHead: AskHead = async () => {
    const read = await headReader();
    const reply = await fetch("/common/tapos/head", { cache: "no-store" });
    if (!reply.ok) throw new Error(`the network did not say where its chain is (${reply.status})`);
    return read(new Uint8Array(await reply.arrayBuffer()));
};

/** Asks the host which code checks a key, now. */
export type AskCheckers = () => Promise<Checker[]>;

/**
 * Which code checks a key now, asked of this page's own host and never answered from a cache (common-lib
 * checkers.ts `fetchCheckers`): the host's list, as it is at this asking. Throws in the library's words where the
 * host did not answer one.
 */
export const askCheckers: AskCheckers = () => fetchCheckers();

/** What is said where the budget's function gives nothing: nothing is signed then, and never with a budget of 0. */
export const LIMIT_TOO_SMALL = "the chain's limit for proofs does not cover one signature";

/** The budget of a transaction with one claim, a signature, under the head's pair; throws `LIMIT_TOO_SMALL` where the chain's limit does not cover it. */
export const oneSignatureBudget = (head: Pick<SigningHead, "claimGasLimit" | "claimGasSetup">): number => {
    const budget = signatureBudget(head.claimGasLimit, head.claimGasSetup, 1);
    if (budget === null) throw new Error(LIMIT_TOO_SMALL);
    return budget;
};

/** `name` as an account's number; throws for a name that is none: nothing is signed then. */
export const accountOf = (name: string): bigint => {
    const account = accountNumber(name);
    if (account === 0n) throw new Error(`${name} is not an account's name`);
    return account;
};

/**
 * The 32 bytes by which a claim names the checker of a key of `type` THAT NO AUTH SERVICE HAS STORED: the hash of
 * the code the type's default checker account holds, whole, in `checkers`, the host's list read for this signing.
 * Throws (the library's `NO_CHECKER`) where the list has no entry for that account: this chain cannot check that type
 * of key, nothing is signed, and nothing stands in for the hash (not the account's number, not another entry's).
 */
export const claimChecker = (checkers: readonly Checker[], type: VerifiedKeyType): Uint8Array => checkerOf(checkers, accountOf(verifierForKeyType(type))).codeHash;

/** The type of an account's keys as this page makes them (account-keys.ts): what each of its signings names the checker of. */
export const ACCOUNT_KEY: VerifiedKeyType = "secp256k1";

/**
 * THE EARLY CHECK, before a passkey is made for a new account: can this network check an account's key AT ALL? A
 * passkey made for a name takes the place of the one a passkey manager keeps for that name, so none is made where
 * the first signing could never be. Nothing where this host's list has the entry of the key type's checker account;
 * else why not, as the code the person's sentence goes by: `network-cannot` (the host has no such list, or the list
 * has no entry: pressing again does not mend it) or `no-answer` (the list was not answered as it should be).
 *
 * A CHECK ONLY. It answers no hash and keeps none: each signing reads the list again by itself (`claimChecker`).
 *
 * WITH `reader` (a road that signs on this page: the reader of a head, `headReader`): the reader is asked for here,
 * with the list, and the check waits for it. Where it did not come the answer is `no-answer`, as for a list that
 * was not answered; a list that says the key cannot be checked at all keeps its own code, whatever the reader did.
 * A road that hands none (`noNewPasskey`) signs nothing here, and no reader is asked for.
 */
export const cannotSignHere = async (checkers: AskCheckers, reader?: AskReader): Promise<"network-cannot" | "no-answer" | undefined> => {
    // (Asked for before the list is waited on, so that the two are on their way together; its failure is taken here.)
    const came = reader?.().then(
        () => undefined,
        () => "no-answer" as const,
    );
    try {
        claimChecker(await checkers(), ACCOUNT_KEY);
    } catch (e) {
        return cannotCheckHere(e) ? "network-cannot" : "no-answer";
    }
    return came;
};

/**
 * THE SIGN-IN PAGE'S ROAD (`do=create`): what the visitor is sent back with INSTEAD of a passkey being made, or
 * nothing. Only a NEW account's passkey (`isNew`) is held to the early check: no passkey and no vault is made for an
 * account whose key this network could never check. The code goes back as `pk_error`, as it is, with no words of
 * this page's: the sign-in page has the sentence (Supervisor ui sign-in/passkey.ts `takeReturn`).
 */
export const noNewPasskey = async (isNew: boolean, checkers: AskCheckers): Promise<{ pk_error: "network-cannot" | "no-answer" } | undefined> => {
    if (!isNew) return undefined;
    const cannot = await cannotSignHere(checkers);
    return cannot && { pk_error: cannot };
};
