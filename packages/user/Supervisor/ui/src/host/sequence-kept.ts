// THE LAST SEQUENCE THIS BROWSER SIGNED FOR AN ACCOUNT in a transaction the host made itself (./host-makes.ts).
//
// Kept in the supervisor's origin, one key for an account, so every page's supervisor frame of this network reads
// the same number and two tabs do not sign the same sequence one after the other. What the number is used for is
// the maker's rule (`Tapos::sequence_after_kept`): one the chain could not hold is not believed there.
//
// (The Transact plugin keeps its own, for a transaction a page's old plugin makes. Where the two sign for one
// account within a second the node refuses the second for its sequence, and it is signed again above the chain's.)
const KEY = "host:tx-sequence:";

/** The last sequence kept for `account`; null: none. */
export const keptSequence = (account: string, storage: Storage = localStorage): number | null => {
    const kept = Number(storage.getItem(KEY + account) ?? "");
    return Number.isInteger(kept) && kept > 0 && kept <= 0xffff_ffff ? kept : null;
};

/** `sequence` was signed for `account`: it is what is kept now (also where it is below a number that was not believed). */
export const keepSequence = (account: string, sequence: number, storage: Storage = localStorage): void => storage.setItem(KEY + account, String(sequence));

/** The chain's last sequence of `account` was read, after a refusal: what is kept is not below it, and is not lowered. */
export const raiseSequence = (account: string, last: number, storage: Storage = localStorage): void => {
    if (last > (keptSequence(account, storage) ?? 0)) keepSequence(account, last, storage);
};
