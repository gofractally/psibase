// WHAT THE VAULT'S OWN PAGES SAY OF WHAT OPENS A VAULT: "passkey", or "secret key" where the vault's record says the
// account's secret key opened it last (store.ts `byKey`) or a key was just typed (gofractally/psibase#3314). On a
// road where the key is asked for, nothing says "passkey". One place for the sentences, so that both kinds read the
// same but for that one thing; a vault opened with a passkey reads what it read before.
//
// AND WHAT THEY SAY OF A VAULT'S BACKUP FILE that is given on the vault's own page: each refusal of a file
// (`backupFileWords`). One place for those sentences too.

/** What opens the vault, as a person calls it. */
export const openedWith = (byKey: boolean) => (byKey ? "secret key" : "passkey");

/** The vault's own page (page.ts, index.html). */
export const vaultPageWords = (byKey: boolean) => {
    const it = openedWith(byKey);
    return {
        openedWith: it,
        locked: {
            lede: `Use your ${it} to unlock the vault. Apps you use can then ask it for signatures until it locks again.`,
            act: `Unlock with your ${it}`,
        },
        destroy: (service: string, seed: string) =>
            `${service} asks to destroy its keys "${seed}". Everything they control is lost for good in this vault. A backup file saved before now still holds them. You will be asked for your ${it}.`,
        take: (service: string) =>
            `${service} asks to use keys you already have. You will be asked for your ${it}, and then for their recovery phrase. It is kept in this vault; ${service} does not receive it.`,
        takeAct: `Continue with your ${it}`,
        show: (service: string, seed: string) =>
            `${service} asks to show you the recovery phrase of its keys "${seed}". It is shown on this page only; ${service} does not receive it. You will be asked for your ${it}.`,
        destroyAgain: `Your ${it} was used. Press the button again to destroy these keys: that is never done without your press on this page.`,
        backupNote: `At least 12 characters. The file opens with this password alone, without your ${it}: choose one nobody could guess, and keep the file where others cannot get it.`,
        /** Under the form a vault is brought back with, from its backup file. */
        restoreNote: `You will then be asked for your account's ${it}, which unlocks the restored vault from now on.`,
    };
};

/**
 * WHAT IS SAID OF A BACKUP FILE THAT IS GIVEN ON THE VAULT'S OWN PAGE (page.ts; session.ts `restoreVault`), to bring a
 * vault back or to open the one that is kept here. Each fault has a sentence of its own, and none says what another
 * fault would: the file's own form is never the password's to tell. Only the person at the vault's page reads them.
 */
export const backupFileWords = {
    /** No file was chosen. */
    choose: "Choose the backup file.",
    /** What was chosen is not a backup file of a vault, by its size, its text or its kind. */
    notAFile: "That is not a vault backup file.",
    /** A backup file whose own form is at fault (session.ts `formOf`). */
    unreadable: "This backup was made in a way this version cannot read.",
    otherNetwork: "That backup is of a vault on another network.",
    /** `of`: the account the file names. */
    otherAccount: (of: string, account: string) => `That backup is of ${of}'s vault, not ${account}'s.`,
    wrongPassword: "The password does not open that backup.",
    /** What the password opened is not a vault's secret. */
    damaged: "That backup is damaged.",
    /** A vault of the account is kept here, and the file is of another vault of the same account (another browser's). */
    otherVault: (account: string) => `That backup is of another vault of ${account}'s. Nothing was changed.`,
    /** The vault kept here has nothing a file can be checked against (store.ts `VaultRecord.check`). */
    notCheckable: "This vault cannot be checked against a backup file here. Nothing was changed. The file can restore it in another browser.",
};

/** The vault's unlock on the passkey page (passkey/page.ts `openVault`). */
export const unlockWords = (byKey: boolean) => {
    const it = openedWith(byKey);
    return {
        /** Under "Opening your vault", from the page's first moment until what opens it is asked for. */
        opening: (account: string) => `Confirm with the ${it} for ${account}.`,
        again: `Use your ${it}`,
        opens: (account: string) => `Your ${it} for ${account} opens it.`,
        notTheAccounts: `Not this account's ${it}`,
        notTheAccountsDetail: (account: string) => `That ${it} is not ${account}'s.`,
        // (A typed key that opens nothing was most likely another key: it is typed again. A passkey that opens
        // nothing is the account's later one, and typing does not mend that.)
        notOpened: (account: string) =>
            byKey
                ? `That secret key does not open ${account}'s vault in this browser.`
                : `${account}'s vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.`,
        notSent: (host: string) => `What you were doing on ${host} was not sent, because the vault was locked. Go back and do it again: your ${it} will not be asked for.`,
    };
};

/**
 * NOTHING IS KNOWN OF WHOSE IT IS: the account's keys could not be read from the network, and what was used is taken
 * for the account's only by the key the network names. Said of a typed key wherever that is so, and of a passkey at
 * an open vault, where what the passkey says of itself decides nothing (passkey/ops.ts `openOwnWith`).
 */
export const notCheckedWords = (byKey: boolean, account: string): { title: string; detail: string } => ({
    title: `This ${openedWith(byKey)} could not be checked`,
    detail: `${account}'s keys could not be read from the network just now, so the vault was not opened.`,
});

/**
 * WHY NO VAULT WAS MADE HERE FOR THE ACCOUNT from what was just used (passkey/page.ts `openVault`, where this browser
 * keeps no vault of the account and what was used was not taken for the account's: passkey/whose.ts). `byKey`: a
 * secret key was typed. `recordRead`: the account's keys were read from the network.
 *
 * A TYPED KEY SAYS NOTHING OF WHOSE IT IS: the one test of it is the key the network has for the account. Where that
 * could not be read, nothing is known of the key, and the page does not say it is another account's: it says that it
 * could not be checked. Where it was read, the key is not the account's, and that is said. A passkey says whose it
 * is either way, and its words are the same either way.
 */
export const notMadeWords = (byKey: boolean, recordRead: boolean, account: string): { title: string; detail: string } =>
    byKey && !recordRead ? notCheckedWords(byKey, account) : { title: unlockWords(byKey).notTheAccounts, detail: unlockWords(byKey).notTheAccountsDetail(account) };

/**
 * WHAT THE VAULT'S OWN UNLOCK SAYS WHERE IT DID NOT OPEN THE VAULT (passkey/page.ts `openVault`), by what became of
 * it (passkey/ops.ts `OwnOutcome`); nothing where the vault was made, restored or opened. `again`: whether the next
 * try is offered at once. (A typed key that opens nothing may be typed again; a passkey that opens nothing is not
 * mended by another try.)
 */
export const ownUnlockSays = (
    opened: { outcome: "created" | "restored" | "unlocked" | "wrong-passkey" | "not-checked" } | { outcome: "not-its-passkey"; read: boolean },
    byKey: boolean,
    account: string,
): { title: string; detail: string; again: boolean } | undefined => {
    if (opened.outcome === "wrong-passkey") return { title: "The vault was not opened", detail: unlockWords(byKey).notOpened(account), again: byKey };
    if (opened.outcome === "not-checked") return { ...notCheckedWords(byKey, account), again: true };
    if (opened.outcome === "not-its-passkey") return { ...notMadeWords(byKey, opened.read, account), again: true };
    return undefined;
};

/** The page on the way into an app could not ask the network which keys the account has (enter/page.ts). */
export const couldNotCheckAccount = (account: string): { title: string; detail: string } => ({
    title: "Could not check the account",
    detail: `Could not ask the network which keys ${account} has now. Try again.`,
});

/**
 * WHAT THE PAGE ON THE WAY INTO AN APP SAYS WHERE THE VAULT TOOK NOTHING OF THE PASSKEY (enter/page.ts; passkey/ops.ts
 * `adopt` answered `"wrong-passkey"`). `chainRead`: the page read the account's record from the chain. `open`: the
 * vault is open here. AN OPEN VAULT, THE CHAIN UNREAD: the vault gives a passkey nothing on its own word, and nothing
 * is known of whose this one is; the account could not be checked, and that may be tried again. Else the vault is
 * locked and the passkey opens none of its wrappers.
 */
export const enterNotOpened = (account: string, chainRead: boolean, open: boolean): { title: string; detail: string; again: boolean } =>
    open && !chainRead ? { ...couldNotCheckAccount(account), again: true } : { title: "The vault was not opened", detail: unlockWords(false).notOpened(account), again: false };
