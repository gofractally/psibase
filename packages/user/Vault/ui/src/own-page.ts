// WHAT EVERY PAGE OF THE VAULT DOES AS IT STARTS, before it reads anything that is kept here: it leaves the mark
// that says this is the vault's own storage (store.ts `markOwnPage`), it locks every vault that was opened before its
// account's present epoch, and it forgets every account's signing key that was kept before that account's present
// epoch, locking that account's vault (keystore.ts `forgetStaleKeys`).
//
// WHY HERE, AND IN EVERY PAGE (gofractally/psibase#3190). "Sign out" is done by a frame of the vault under the
// dock's page. Where the browser shares storage that frame deletes the key itself. Where it keeps the frame apart
// (Safari) the frame cannot reach this storage: it raises the account's epoch, a cookie, which is all that crosses.
// The key then stayed here, with the vault unlocked beside it, until the one page that compared the epoch (the page
// that hands an account's keys to an app) was next opened for that very account. No page used it meanwhile; it was
// there. Now the first page of the vault that is opened, for any account and for any purpose, removes it.
//
// AND A VAULT WITH NO KEY OF ITS ACCOUNT'S BESIDE IT (gofractally/psibase#3475): the vault's own unlock opens a vault
// and keeps no key, so no key's fall says here that the account was signed out since. An open vault is held to its
// account's epoch itself (store.ts `Cache.epoch`): the stamp of its opening says it, and the same first page locks it.
//
// A page is not stopped by a sweep that could not be made (the chain's id not read, the storage refused): no key is
// forgotten then, and the page that hands keys on makes the same comparison again at the moment it does. The vaults
// are looked over first and ask nothing of the network: they are locked with the chain's id unread.
//
// ONLY A PAGE THAT IS OPENED AS A PAGE: one of these documents loaded in a frame does neither (a frame's part is
// frame.ts and its worker: enter/kept.ts `dropFallenApart`).
import { epochs } from "./enter/epoch";
import { forgetStaleKeys } from "./keystore";
import { here } from "./place";
import { markOwnPage } from "./store";

export const ownPageStarts = async (): Promise<void> => {
    if (!here().own) return;
    await markOwnPage();
    await forgetStaleKeys(epochs()).catch((e) => console.warn("vault: the keys kept here could not be looked over:", e));
};
