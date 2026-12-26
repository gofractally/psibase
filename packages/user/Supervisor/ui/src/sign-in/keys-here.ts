// WHAT THE MANAGE STEP, IN THE DOCK'S FRAME, READS OF ITS OWN STORAGE BEFORE IT ANSWERS THE DOCK (in-dock.ts
// `keysAnswer`, gofractally/psibase#3338). Three things, each read where the rest of the sign-in page reads it, so
// that what is answered is what the page would go on to find:
//
// - whether this frame's storage is the sign-in pages' own (../signed-mark.ts `seesOwnPage`: their mark is in it). A
//   browser that keeps a framed origin's storage apart shows this frame none of it;
// - the page's session (../guest-session.ts `loadGuestSession`): one that has run out, or will within the minute,
//   is none, in a browser that shares storage too. The dock's own session may be alive all the same: it is the
//   node's, at the dock's host, and says nothing about this one;
// - the list of this browser's accounts (device.ts `loadDevice`): a session with no account behind it is dropped by
//   the page, which then shows its first form.
//
// Read, never written. Apart from in-dock.ts because that file is loaded by the vault's-page road too (passkey.ts)
// and stays free of the records.
import { loadGuestSession } from "../guest-session";
import { seesOwnPage } from "../signed-mark";
import { loadDevice } from "./device";
import type { KeysFacts } from "./in-dock";

export const keysFacts = (): KeysFacts => ({
    ownStorage: seesOwnPage(),
    session: loadGuestSession() !== undefined,
    accounts: loadDevice().accounts.length > 0,
});
