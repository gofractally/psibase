// THE DOORS OF THE SUPERVISOR'S TWO FRAMES FOR A SIGN-OUT (sign-out.ts `signOutOf`). The frame with the plugins'
// host (../main.ts) and the host-only frame (../host-entry.ts) differ in three things only, and each gives those:
// how the key store's part is reached for the calling app (`logout`), how it is reached for another app the dock's
// sign-out ends (`end`), and how the vault's frame under the page is asked (`vault`).
//
// ALL THE REST IS THE SAME FOR BOTH AND IS WIRED HERE, ONCE, where a test runs it (sign-out-frame.test.ts):
// - the vault's frame is told the app was left, and (the dock only) as which account (`vaultLeft`);
// - the app, or the account that signed out of the dock, is noted for the sign-in pages (`notes`, over
//   ../left-list.ts `noteLeft` and `noteSignedOut`);
// - the note of an app whose session the dock's sign-out ended is dropped (../left-list.ts `forgetLeft`);
// - what is noted of an arrival at the app, and of the account's, is dropped (../arrived-list.ts `forgetArrival`);
// - the account whose key the vault did not say it forgot is noted as one whose key stands, and an older such note
//   of it is dropped where the vault did say so (`keyNotes`, over ../left-list.ts `noteKeyStands` and
//   `forgetKeyStands`; gofractally/psibase#3400);
// - the dock is noted as left for the sign-in probe (../left-list.ts `noteAskerLeft`; gofractally/psibase#3405).
//
// (Not in sign-out.ts itself: the two lists read this page's address as they load, and sign-out.ts is under tests
// that have no page.)
import { forgetArrival } from "../arrived-list";
import { forgetKeyStands, forgetLeft, noteAskerLeft, noteKeyStands, noteLeft, noteSignedOut } from "../left-list";

import { browserDoors, keyNotes, notes, type SignOutDoors, vaultLeft } from "./sign-out";

/** The doors of a frame of the supervisor's origin, given its three own. */
export const frameDoors = (logout: SignOutDoors["logout"], end: SignOutDoors["end"], vault: Parameters<typeof vaultLeft>[1]): SignOutDoors =>
    browserDoors(logout, end, forgetLeft, (app, account) => vaultLeft(app, vault, account), notes(noteLeft, noteSignedOut), forgetArrival, keyNotes(noteKeyStands, forgetKeyStands), noteAskerLeft);
