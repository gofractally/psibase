/**
 * WHICH NETWORK THIS BROWSER'S SIGN-IN DATA BELONGS TO, AND WHEN IT IS FORGOTTEN.
 *
 * The sign-in page records the chain's id the first time it runs in a copy of this browser's storage, and compares
 * it at every load. What the browser remembered is forgotten ONLY WHEN A DIFFERENT CHAIN IS RECORDED: the node was
 * started again on a new chain at the same address.
 *
 * NO RECORD IS NOT ANOTHER NETWORK. A copy of the storage in which this page never ran has none: a browser that keeps
 * storage per top-level page (Safari) gives the sign-in page framed in Home ("Account & keys") Home's copy, where the
 * record was never written, while the person's on-device tables (contacts, a wallet's approvals) are in that very
 * copy. The id is then recorded and nothing is forgotten. Nothing of another chain can be read as this chain's
 * through it: the host's on-device rows are filed under the chain's id (host/storage-keys.ts), and an account the
 * device record names is checked against the chain before it is offered (`verifyRemembered`).
 */
export type NetworkRecord = Pick<Storage, "getItem" | "setItem">;

/**
 * Records `id` under `key`; `forget` is called (and waited for) before that, only where another id was recorded.
 * Answers whether the network changed.
 */
export const settleNetwork = async (store: NetworkRecord, key: string, id: string, forget: () => Promise<void> | void): Promise<boolean> => {
    const known = store.getItem(key);
    if (known === id) return false;
    const changed = known !== null;
    if (changed) await forget();
    store.setItem(key, id);
    return changed;
};
