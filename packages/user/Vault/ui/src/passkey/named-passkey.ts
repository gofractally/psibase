// WHICH PASSKEY THE DEVICE IS ASKED FOR BY ITS ID on the pages that open an account's vault (page.ts `do=export`,
// `do=vault`; enter/passkey-visit.ts): the one this vault was made with, where it was made with one alone.
//
// NONE WHERE THE KEY IS ASKED FOR (way-asked.ts), AND NONE WHERE THIS VAULT'S RECORD SAYS IT IS OPENED WITH THE
// ACCOUNT'S SECRET KEY (store.ts `byKey`), whatever was asked: the id such a vault is kept under only stands in for a
// passkey's (secret-key.ts `standInId`), and no device has a passkey of that id to offer. A visitor who presses for
// a passkey all the same is offered whichever passkeys the device has for this network (gofractally/psibase#3310,
// #3314).
import { opensByKey } from "../store";
import type { Asked, Marked } from "./way-asked";

export const namedPasskey = (record: (Marked & { wrappers: readonly { credentialId: Uint8Array }[] }) | undefined, asked: Asked | undefined): Uint8Array | undefined =>
    asked !== "passkey" || opensByKey(record) || record?.wrappers.length !== 1 ? undefined : record.wrappers[0].credentialId;
