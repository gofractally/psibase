// THE HEADER OF A TRANSACTION THIS PACKAGE MAKES FOR A HEAD AND SENDS AT ONCE, stated in this one place for the three
// that call it. Two sign: the host's own sender (./host/publish-roots.ts `sendAlone`) and the sign-in pages' one loop
// (./sign-in/owner-tx.ts `pushClaimedToBlock`). By that loop go both of the pages' senders that sign: an owner's
// actions (`pushSignedToBlock` in the same file) and the first transaction of an account that no key record names
// yet (./sign-in/activation-tx.ts `pushActivation`). One sends with no claim and signs nothing: a plugin's
// `push-pre-approved` (./plugin/roles-push.ts `packUnsigned`).
//
// It is the chain's plain kind, which the shared library calls hash mode (common-lib tapos.ts; doc/consensus/claims.md,
// section 2): no flag, so the header's first member is A TIME, and the chain takes the transaction only in a block
// whose time is before that time and at most ten seconds before it. The time is counted from the head the
// transaction is signed for, never from this computer's clock. It carries no sequence of any account.
// (It imports one constant of the shared library's module that imports nothing, and the head's type: the sign-in
// pages take it with them.)
import { HASH_SIGN_AHEAD_SECONDS, type Tapos } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import type { SigningHead } from "@psibase/common-lib/tapos";

/**
 * The header, as a packer takes it, of a transaction made now for `head` and sent at once: it expires
 * `HASH_SIGN_AHEAD_SECONDS` after the head's time, has no flag, names the block the head names, and states
 * `claimBudget`, the budget for the proofs of its signatures (0 for a transaction with no claim). THE BUDGET IS THE
 * CALLER'S TO WORK OUT, before this. Where the chain's limit gives none, each caller that signs throws before this
 * is reached and signs nothing, and each in the shared library's one sentence for that (common-lib refusal.ts
 * `limitDoesNotCover`): the sign-in pages' loop as the library's `budgetFor` throws it, the host's own sender with
 * its own words around it.
 */
export const hashHeader = (head: SigningHead, claimBudget: number): Tapos => ({
    expiration: head.headTime + BigInt(HASH_SIGN_AHEAD_SECONDS),
    flags: 0,
    refBlockIndex: head.refBlockIndex,
    claimBudget,
});
