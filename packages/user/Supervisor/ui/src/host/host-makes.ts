// A CLIENT PLUGIN'S TRANSACTION, MADE BY THE HOST ITSELF.
//
// The host checked a list of actions (consent.ts `checkSubmit`). Here it makes the transaction of exactly that
// list for the head it reads, has the vault sign the 32 bytes that stand for it, and pushes the record. No plugin
// stands between the check and the signature: what is hashed is what was checked.
//
// ONE SIGNING, in this order:
//   1. the check answers (`check`);
//   2. the chain's head is read, once (`Signing`);
//   3. the maker (the psibase library's, ./maker.ts) makes the transaction of the checked actions, the account's
//      key claim (none for an account that signs with no key) and the checked evidence's claims: its header for
//      that head, with the account's next sequence, the budget its claims state, its id and what a key signs.
//      Where the library makes none (the chain's limit does not cover the claims) nothing is signed;
//   4. BEFORE THE VAULT IS ASKED the host reads those bytes back with its own reader (./transaction.ts): their
//      actions are the checked list, and the 32 bytes are the hash, for the head's block, of this transaction;
//   5. the vault signs the 32 bytes as they are. It is shown nothing else;
//   6. the maker packs the record that is pushed, and the host holds it to what was checked and to the head, claim
//      for claim and proof for proof (`whyNotSigned`, `whyNotForHead`: the comparison every client plugin's
//      transaction is held to where it leaves);
//   7. the push, which waits for the transaction's block; the node's answer is read by the maker.
//
// A REFUSAL OF THE SEQUENCE (another transaction of the account was signed elsewhere a moment ago) is signed again
// ONCE, as a new signing from step 1, above the account's last sequence as the chain holds it.
//
// WHO IS SERVED: an account that signs with one key its record holds, or with none. How the account signs is read
// from the chain by the caller; an account that signs another way does not come here.
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { Refusal } from "@psibase/common-lib";
import { signedElsewhereText } from "@psibase/common-lib/tapos";

import { type Checked, type KeyStoreSignature, sameActions, whyNotSigned } from "./consent";
import type { Maker } from "./maker";
import { type HeadAnswer, Signing, whyNoHead, whyNotForHead, whyNotSignedFor } from "./signing-head";
import { methodName } from "../method-number";
import type { PackedAction, PackedClaim } from "./transaction";

/** How the account signs, as the chain says it now. */
export type Signer =
    | {
          is: "key";
          /** The account's key: DER SubjectPublicKeyInfo, as its claim holds it. */
          key: Uint8Array;
          /** The hash of the code that checks it, as the account's record holds it beside the key. */
          verifier: Uint8Array;
      }
    | { is: "none" };

export type MakeDoors = {
    maker: Maker;
    /** That the app is still entered as the user, and THE CHECK: resolves to exactly what may be signed. */
    check: () => Promise<Checked>;
    /** Asks the node for its head: once for one signing. */
    readHead: () => HeadAnswer;
    /** The host's clock, in ms. */
    now: () => number;
    /** The last sequence this browser signed for the account by this road; null: none. */
    kept: () => number | null;
    /** `sequence` was signed: it is what is kept now. */
    keep: (sequence: number) => void;
    /** The account's last sequence was read after a refusal: what is kept is not below it. */
    raise: (last: number) => void;
    /** The Web Lock every transaction of this origin is made under. */
    locked: <T>(run: () => Promise<T>) => Promise<T>;
    /** The vault's signature over `digest`, as it is, by `key`. Throws where the vault did not sign. */
    sign: (digest: Uint8Array, key: Uint8Array) => Promise<Uint8Array>;
    /** Whether the app is still entered as the user: asked again where the bytes leave. */
    entered: () => boolean;
    /** Sends the record to the node, to be answered when its block is published: the node's status and its body as text. */
    push: (signed: Uint8Array) => Promise<{ status: number; body: string }>;
    /** The account's last sequence as the chain holds it now; undefined: it could not be read. */
    chainLast: () => Promise<number | undefined>;
    /** Told `publishingLine` of each transaction that is made, before the vault is asked. */
    publishing: (line: string) => void;
    /** Told that a transaction refused for its sequence is signed again. */
    again: () => void;
};

/**
 * What this frame's console is told of a transaction the host makes: the line the legacy `transact` plugin
 * writes of one it makes ("Publishing transaction (sequence N of account)", then the actions by name and the
 * count of claims), so that whoever reads the console for it (a developer, a walk) reads both; and that the host
 * made it.
 */
export const publishingLine = (user: string, sequence: number | null, actions: readonly PackedAction[], claims: number): string =>
    `Publishing transaction (${sequence === null ? "not sequenced" : `sequence ${sequence} of ${user}`}), made by the host: \n` +
    JSON.stringify({ actions: actions.map((a) => ({ sender: accountName(a.sender), service: accountName(a.service), method: methodName(a.method) })), claims }, null, 2);

const NOT_CHECKED = "the transaction about to be sent is not the one that was checked";

/**
 * Makes, signs and pushes the checked transaction of `user`. Resolves once the transaction is in a block, to the
 * node's reply (its body) and THE ID OF THE TRANSACTION THAT REPLY IS OF: the 32 bytes the maker gave for the one
 * that was pushed last. A transaction refused for its sequence is made again, and what is applied then is another
 * transaction with another id: the first one's is handed to nobody. Rejects with why not, as text with a kind
 * (`host`, `chain`, `not-signed-in`). A refusal of the node's is on the error as `refusal`.
 */
export const hostMakes = async (user: string, signer: Signer, doors: MakeDoors): Promise<{ reply: string; id: Uint8Array }> => {
    for (let again = false; ; again = true) {
        const { checked, made, head } = await doors.locked(async () => {
            const checked = await doors.check();
            const read = new Signing(doors.readHead, doors.now).head();
            if (read.is !== "head") throw new Error(`host: ${whyNoHead(read)}`);
            const own: PackedClaim[] = signer.is === "key" ? [{ verifier: signer.verifier, data: signer.key }] : [];
            const claims = [...own, ...checked.evidence.map((piece) => piece.claim)];
            let made;
            try {
                made = doors.maker.toSign(read.packed, checked.actions, claims, { kept: doors.kept() });
            } catch (e) {
                // (The library makes no transaction for this head and these claims, and says why: nothing to sign.)
                throw new Error(`host: ${(e as Error).message}: nothing was signed`);
            }
            const why = sameActions(made.packed, checked) ? whyNotSignedFor(made.packed, [made.signedHash], read.head, 0) : `${NOT_CHECKED}: its actions are not the checked actions`;
            if (why !== undefined) throw new Error(`host: ${why}`);
            // (Kept before the vault is asked, under the lock: another tab of this origin signs above it.)
            if (made.sequence !== null) doors.keep(made.sequence);
            doors.publishing(publishingLine(user, made.sequence, checked.actions, claims.length));
            return { checked, made, head: read.head };
        });
        const byVault: KeyStoreSignature[] = signer.is === "key" ? [{ key: signer.key, signature: await doors.sign(made.signedHash, signer.key), digest: made.signedHash }] : [];
        const signed = doors.maker.signed(made.packed, [...byVault.map((by) => by.signature), ...checked.evidence.map((piece) => piece.proof)]);
        // (No time is measured: the transaction is sequenced, and only a hash-mode one dies seconds after its head.)
        const why = whyNotSigned(signed, checked, byVault) ?? whyNotForHead(signed, byVault, head, 0);
        if (why !== undefined) throw new Error(`host: ${why}`);
        if (!doors.entered()) throw new Error(`not-signed-in: this app is no longer entered as ${user}`);
        const answer = await doors.push(signed);
        let judged;
        try {
            judged = doors.maker.answered(answer.status, answer.body);
        } catch (e) {
            throw new Error(`chain: ${(e as Error).message}`);
        }
        // (`made` is this round's: the transaction that was just pushed, and no earlier one.)
        if (judged.applied) return { reply: answer.body, id: made.id };
        if (judged.sequenceLast !== null) {
            doors.raise(Math.max(judged.sequenceLast, (await doors.chainLast()) ?? 0));
            if (!again) {
                doors.again();
                continue;
            }
            throw new Error(`chain: ${signedElsewhereText(user)}`);
        }
        const failed: Error & { refusal?: Refusal } = new Error(`chain: ${judged.words}`);
        if (judged.refusal) failed.refusal = judged.refusal;
        throw failed;
    }
};
