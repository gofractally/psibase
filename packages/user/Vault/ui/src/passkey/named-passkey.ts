// WHICH PASSKEY THE DEVICE IS ASKED FOR BY ITS ID on the pages that open an account's vault (page.ts `do=export`,
// `do=vault`): the one this vault was made with, where it was made with one alone.
//
// NONE WHERE WHOEVER SENT THE VISITOR SAYS THE ACCOUNT'S SECRET KEY IS THE WAY (`other=1`). The sign-in page says that
// of an account that signs in there with its key (Supervisor sign-in/device.ts `withWayFor`, passkey.ts
// `toExportKeyPage`), and the id such a vault was made with only stands in for a passkey's (secret-key.ts
// `standInId`): no device has a passkey of that id to offer. The key is asked for first on that visit; a visitor who
// presses for a passkey all the same is offered whichever passkeys the device has for this network
// (gofractally/psibase#3310).
export const namedPasskey = (record: { wrappers: readonly { credentialId: Uint8Array }[] } | undefined, other: boolean): Uint8Array | undefined =>
    other || record?.wrappers.length !== 1 ? undefined : record.wrappers[0].credentialId;
