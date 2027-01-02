// WHAT A NEW ACCOUNT'S FIRST TRANSACTION IS TO CARRY FOR THE APP, AS ONE DIGEST.
//
// An app asks to have one action of its own sent first in a new account's first transaction (sign-in/activation-tx.ts):
// its service, the action's name and the action's packed arguments. The three go to the sign-in page in the address,
// and their digest goes in the note the frame under the dock leaves for that page (./enroll-note.ts). The sign-in
// page has the transaction signed only where what its address carries gives the digest of the note it took: an
// address names values, and has nothing signed for them by itself.
//
// ONE MAKER, for whoever writes the digest and whoever compares with it: the SHA-256 of the format library's record
// of the three, each as it was given (two texts and the bytes), as 64 hex letters.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

import * as psio from "../../../../../external/psio/js/src/index";

/** What the app asked to have sent: its service, the name of its action, and the action's packed arguments. */
export interface ActivationAsked {
    app: string;
    method: string;
    data: Uint8Array;
}

const Asked = psio.record("ActivationAsked", { app: psio.utf8, method: psio.utf8, data: psio.bytes });

export const activationDigest = (asked: ActivationAsked): string => bytesToHex(sha256(Asked.encodeChecked({ app: asked.app, method: asked.method, data: asked.data })));
