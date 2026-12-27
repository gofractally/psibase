// WHAT THE VAULT'S OWN PAGES SAY OF WHAT OPENS A VAULT: "passkey", or "secret key" where the vault's record says the
// account's secret key opened it last (store.ts `byKey`) or a key was just typed (gofractally/psibase#3314). On a
// road where the key is asked for, nothing says "passkey". One place for the sentences, so that both kinds read the
// same but for that one thing; a vault opened with a passkey reads what it read before.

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
    byKey && !recordRead
        ? { title: "This secret key could not be checked", detail: `${account}'s keys could not be read from the network just now, so the vault was not opened.` }
        : { title: unlockWords(byKey).notTheAccounts, detail: unlockWords(byKey).notTheAccountsDetail(account) };
