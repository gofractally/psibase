// WHAT THE VAULT'S OWN PAGES SAY OF WHAT OPENS A VAULT: "passkey", or "secret key" where the vault's record says the
// account's secret key opened it last (store.ts `byKey`) or a key was just typed (gofractally/psibase#3314). On a
// road where the key is asked for, nothing says "passkey". One place for the sentences, so that both kinds read the
// same but for that one thing; a vault opened with a passkey reads what it read before.
//
// AND WHAT THEY SAY OF A VAULT'S BACKUP FILE: where a locked vault that nothing at hand opens is offered its file
// (gofractally/psibase#3461: only where the file would be taken), the form the file is given on, and each refusal of
// a file (`backupFileWords`). A page chooses none of these sentences itself.

/** What opens the vault, as a person calls it. */
export const openedWith = (byKey: boolean) => (byKey ? "secret key" : "passkey");

/** The vault's own page (page.ts, index.html). */
export const vaultPageWords = (byKey: boolean) => {
    const it = openedWith(byKey);
    const restoreNote = `You will then be asked for your account's ${it}, which unlocks the restored vault from now on.`;
    const openNote = `You will then be asked for your account's ${it}, which opens the vault from now on. Give the file and its password on this page only.`;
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
        restoreNote,
        /** Under the same form where the vault that is kept here, locked, is opened with its backup file. */
        openNote,
        /**
         * THE FORM A BACKUP FILE IS GIVEN ON, its note and its button, by what the file does here. `kept`: a vault of
         * the account is kept in this browser, and the file opens it (gofractally/psibase#3461); where none is, the file
         * brings one back.
         */
        fileForm: (kept: boolean) => (kept ? { note: openNote, act: "Open the vault" } : { note: restoreNote, act: "Restore the vault" }),
        /**
         * THE BUTTON AT "Locked" THAT LEADS TO THAT FORM. `checkable`: the vault's record has what a backup file is
         * checked against (store.ts `hasCheck`). Where it has not, every file would be refused, and WHAT WOULD BE
         * REFUSED IS NOT OFFERED: no words, and so no button.
         */
        openWithFile: (checkable: boolean) => (checkable ? "Open with a backup file…" : ""),
        /** In the page's list: where a vault lives, and what is lost with what opens it. */
        lost: `A vault lives in the browser it was made in. If the ${it} is lost and there is no backup file, the vault cannot be opened, even after the account is recovered. Save a backup file, or write down an app's recovery phrase, before trusting it with anything you cannot afford to lose.`,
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

/** While an account is being made (passkey.html `wait`; passkey/page.ts `waiting`). Said of a passkey. */
export const signUpWords = {
    /** What to do once in, and which of the two brings back what if the passkey is lost. */
    onceIn: "Once you are in, choose a recovery partner and save a backup file of your vault. If the passkey is ever lost, the partner brings back the account, and only the file brings back the vault.",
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
        // nothing is the account's later one, and typing does not mend that: the vault's backup file does. `checkable`:
        // the vault's record has what a file is checked against (store.ts `hasCheck`), so the file opens the vault in
        // this browser. Where it has not, the sentence names the road that works, and none is offered here.)
        notOpened: (account: string, checkable: boolean) =>
            byKey
                ? `That secret key does not open ${account}'s vault in this browser.`
                : `${account}'s vault in this browser was made with an earlier passkey of the account. ${checkable ? "Its backup file opens it." : "It can be restored from its backup file in another browser."}`,
        /** The way on beside that sentence, where the file opens the vault here: to the vault's own page, where the file is given. */
        openWithFile: "Open it with its backup file",
        /**
         * THE VAULT IS OPEN HERE AND TOOK NOTHING OF WHAT WAS USED. It names no cause, for the page cannot tell the two
         * apart: the vault was opened in another tab since the answer, or the wrapper made for what was used did not
         * open (session.ts `openWith`).
         */
        notAdded: `This ${it} could not be added to the vault. Use the ${it} again.`,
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
 * THE NODE REFUSED TO BE ASKED ABOUT THE ACCOUNT, NOT KNOWING THIS BROWSER (cli-login/chain-record.ts `NotSignedIn`).
 * That is not "could not be read just now": asking again asks the same and is refused the same. What is so is said,
 * and the second sentence names the one control the page that says it then has: on the way into an app its way back
 * (`enter`); at the vault's own unlock the way to signing in (`unlock`; passkey/way-on.ts `toSignIn`). `network`: the
 * network as the pages name it.
 */
export const notSignedInWords = (network: string, account: string) => {
    const said = `This browser is not signed in to ${network}, so ${account} cannot be checked with the network.`;
    return { enter: `${said} Go back and sign in again.`, unlock: `${said} Sign in to ${account} first.` };
};

/**
 * THE ACCOUNT'S RECORD WAS READ AND NAMES NO KEY FOR THE NAME: the name is no account, or one that no key controls.
 * That is all the read knows, and all that is said: nothing of what was used. The words the sign-in page has for the
 * same answer. Said by both of the vault's pages that read the record.
 */
export const noKeyRecordWords = (account: string): { title: string; detail: string } => ({
    title: `No key controls ${account}`,
    detail: `There is no account named ${account} that a key controls.`,
});

/**
 * THE ACCOUNT'S RECORD WAS READ AND NAMES A SIGNING KEY THAT THE PASSKEY AT HAND DOES NOT MAKE. Only that is said:
 * the read cannot tell a passkey of another account from an account whose keys no passkey makes. One wording for
 * both of the vault's pages that read the record.
 */
export const notThisPasskeysKeyWords = (account: string): { title: string; detail: string } => ({
    title: "Not a key this passkey makes",
    detail: `The signing key ${account} has on the network is not one this passkey makes. Sign in to ${account} the way it was set up.`,
});

/**
 * WHY WHAT WAS JUST USED WAS NOT TAKEN FOR THE ACCOUNT'S at the vault's own unlock (passkey/page.ts `openVault`;
 * passkey/ops.ts `openOwnWith`, `"not-its-passkey"`). `byKey`: a secret key was typed. `recordRead`: the account's
 * keys were read from the network.
 *
 * A TYPED KEY SAYS NOTHING OF WHOSE IT IS: the one test of it is the key the network has for the account. Where that
 * could not be read, nothing is known of the key, and the page does not say it is another account's: it says that it
 * could not be checked. Where it was read, the key is not the account's, and that is said.
 *
 * A PASSKEY, THE KEYS READ: the record names a signing key that the passkey does not make, and that is said
 * (`notThisPasskeysKeyWords`). THE KEYS NOT READ: the test was what the passkey says of itself, which is the test
 * only where a secret is held from the vault's backup file, and it does not say the account.
 */
export const notMadeWords = (byKey: boolean, recordRead: boolean, account: string): { title: string; detail: string } => {
    if (byKey && !recordRead) return notCheckedWords(byKey, account);
    if (!byKey && recordRead) return notThisPasskeysKeyWords(account);
    return { title: unlockWords(byKey).notTheAccounts, detail: unlockWords(byKey).notTheAccountsDetail(account) };
};

/**
 * THE TITLE WHERE A VAULT WAS NOT OPENED, written here and nowhere else. The screens below take it; so do the passkey
 * page's screen for a failure it does not know (passkey/page.ts `openVault`) and the screen of the way into an app
 * where the vault is not open after the answer (enter/page.ts `ownCopy`).
 */
export const notOpenedTitle = "The vault was not opened";
/**
 * THE TITLE OF A FAILURE THE WAY INTO AN APP DOES NOT KNOW, written here and nowhere else. That page's own screen
 * takes it (enter/page.ts), and so does the open vault's screen there (`enterNotOpened`).
 */
export const didNotWorkTitle = "That did not work";

/**
 * WHAT THE VAULT'S OWN UNLOCK SAYS WHERE IT DID NOT OPEN THE VAULT (passkey/page.ts `openVault`), by what became of
 * it (passkey/ops.ts `OwnOutcome`); nothing where the vault was made, restored or opened. `again`: whether the next
 * try is offered at once. (A typed key that opens nothing may be typed again; a passkey that opens nothing is not
 * mended by another try.)
 *
 * `checkable`: the vault's record has what a backup file is checked against (store.ts `hasCheck`). `open`: the vault
 * is open here at the page's look AFTER the answer (it decides only where the answer is `"wrong-passkey"`). `file`: THE
 * VAULT'S BACKUP FILE IS OFFERED AS THE WAY ON (`unlockWords().openWithFile`): only where a passkey opened nothing of
 * the vault, the record has what a file is checked against, and the vault is locked at that look. What would be
 * refused is not offered, and the vault's own page gives the form to a locked vault only.
 *
 * THE VAULT TOOK NOTHING AND IS OPEN AT THE LOOK: nothing is said of an earlier passkey, which is not known of an open
 * vault, and no file is offered. The page shows it as it shows a failure it does not know, with its own title and the
 * next try at once (`unlockWords().notAdded`).
 *
 * THE NODE REFUSED THE READ OF THE ACCOUNT'S KEYS (`"refused"`; and `refused` beside `"not-its-passkey"` for a typed
 * key, of which nothing else is known then): under the title of what could not be checked, that this browser is not
 * signed in to `network` (`notSignedInWords`). `signIn`: THE ONE WAY ON IS SIGNING IN (passkey/way-on.ts `toSignIn`),
 * with no other try, which would be refused the same, no file and no way back beside it. Said on that answer alone.
 * (These titles name what was used. A refusal BEFORE anything was used is not said here: `ownUnlockNotAsked`.)
 *
 * THE RECORD WAS READ AND NAMES NO KEY FOR THE NAME (`none` beside `"not-its-passkey"`): that is said
 * (`noKeyRecordWords`), of a passkey and of a typed key alike, and nothing of what was used. NO OTHER TRY, which would
 * be told the same, and no file: the page's way back is what is left.
 */
export const ownUnlockSays = (
    opened: { outcome: "created" | "restored" | "unlocked" | "wrong-passkey" | "not-checked" | "refused" } | { outcome: "not-its-passkey"; read: boolean; refused?: true; none?: true },
    byKey: boolean,
    account: string,
    checkable: boolean,
    open: boolean,
    network: string,
): { title: string; detail: string; again: boolean; file: boolean; signIn?: true } | undefined => {
    if (opened.outcome === "wrong-passkey")
        return open
            ? { title: notOpenedTitle, detail: unlockWords(byKey).notAdded, again: true, file: false }
            : { title: notOpenedTitle, detail: unlockWords(byKey).notOpened(account, checkable), again: byKey, file: !byKey && checkable };
    if (opened.outcome === "refused" || (opened.outcome === "not-its-passkey" && byKey && opened.refused))
        return { title: notCheckedWords(byKey, account).title, detail: notSignedInWords(network, account).unlock, again: false, file: false, signIn: true };
    if (opened.outcome === "not-checked") return { ...notCheckedWords(byKey, account), again: true, file: false };
    if (opened.outcome === "not-its-passkey") return opened.none ? { ...noKeyRecordWords(account), again: false, file: false } : { ...notMadeWords(byKey, opened.read, account), again: true, file: false };
    return undefined;
};

/**
 * The page on the way into an app could not ask the network which keys the account has (enter/page.ts). THE TITLE IS
 * WRITTEN HERE AND NOWHERE ELSE: the vault's own unlock takes it where the node refuses before anything was used
 * (`ownUnlockNotAsked`).
 */
export const couldNotCheckAccount = (account: string): { title: string; detail: string } => ({
    title: "Could not check the account",
    detail: `Could not ask the network which keys ${account} has now. Try again.`,
});

/**
 * WHAT THE VAULT'S OWN UNLOCK SAYS WHERE THE NODE REFUSES TO BE ASKED ABOUT THE ACCOUNT BEFORE ANYTHING IS ASKED OF
 * THE PERSON (passkey/page.ts `openVault`; passkey/ops.ts `refusedFirst`). No passkey and no key was used, so the
 * title names neither: it is the one the page on the way into an app has for the same cause (`couldNotCheckAccount`),
 * and the same whichever of the two the visit asks for first. Under it, that this browser is not signed in to
 * `network`, and the unlock's one way on then, signing in (`notSignedInWords().unlock`). A refusal that comes AFTER a
 * passkey or a key was used is said under the unlock's own titles (`ownUnlockSays`).
 */
export const ownUnlockNotAsked = (account: string, network: string): { title: string; detail: string } => ({
    title: couldNotCheckAccount(account).title,
    detail: notSignedInWords(network, account).unlock,
});

/**
 * WHAT THE PAGE ON THE WAY INTO AN APP SAYS WHERE IT CANNOT GO ON WITHOUT THE ACCOUNT'S RECORD AND DID NOT READ IT
 * (enter/page.ts: a vault that carries the mark; no numbers of the account's keys to go on by), by which way the read
 * failed. IT COULD NOT BE ASKED: that, and it may be tried again (`again`). THE NODE REFUSED IT: under the same title,
 * that this browser is not signed in to `network` (`notSignedInWords`), and NO RETRY, which would be refused the same:
 * the page's way back is the way on.
 */
export const enterNotRead = (account: string, failed: "unread" | "refused", network: string): { title: string; detail: string; again: boolean } =>
    failed === "refused" ? { title: couldNotCheckAccount(account).title, detail: notSignedInWords(network, account).enter, again: false } : { ...couldNotCheckAccount(account), again: true };

/**
 * WHAT THE CHAIN SAID OF THE ACCOUNT TO THE PAGE ON THE WAY INTO AN APP, for the words that page chooses
 * (`enterNotOpened`): its record could not be read (`"unread"`); the node refused the read, not knowing this browser
 * (`"refused"`); it was read and names the account's keys (`"keys"`); it was read and the chain has no key record for
 * the name (`"none"`).
 */
export type ChainSaid = "unread" | "refused" | "keys" | "none";

/**
 * WHAT THE PAGE ON THE WAY INTO AN APP SAYS WHERE THE VAULT TOOK NOTHING OF THE PASSKEY (enter/page.ts; passkey/ops.ts
 * `adopt` answered `"wrong-passkey"`). `chain`: what the chain said of the account (`ChainSaid`). `open`: the vault is
 * open here at the page's look AFTER the answer. `checkable`: as for the vault's own unlock (`ownUnlockSays`). `kept`:
 * a vault of the account is kept in this browser at that look.
 *
 * THE CHAIN READ, AND NO KEY RECORD FOR THE NAME: the network was asked and answered, and it names no key that a
 * passkey could make. That is said (`noKeyRecordWords`), and nothing of the passkey, at a locked vault, at an open one
 * and where none is kept. Nothing is said of an earlier passkey of the account, and the vault's backup file is not
 * offered. At an open vault the page's retry stays; else nothing is offered. (The page says the same where it has no
 * numbers of the account's keys to go on by: enter/page.ts.)
 *
 * A LOCKED VAULT, else: the passkey opens none of its wrappers, and no other try mends that. The vault's backup file
 * is offered (`file`) exactly where the record has what a file is checked against.
 *
 * NO VAULT IS KEPT, else: none was made of the passkey, which is made only with a passkey that was found to be the
 * account's. Nothing is said of a vault made with an earlier passkey, for none is kept: what is said goes by what the
 * chain said, as at an open vault.
 *
 * NO FILE IS OFFERED OF A VAULT THAT IS OPEN, whatever was read: the vault's own page gives the form to a locked vault
 * only, and the way on would lead to a page with nothing to press for the file. Nor is anything said there of an
 * earlier passkey, which is not known of an open vault. THE CHAIN UNREAD: the vault gives a passkey nothing on its own
 * word, and nothing is known of whose this one is; the account could not be checked, and that may be tried again. THE
 * CHAIN READ, WITH THE ACCOUNT'S KEYS: the page shows it as it shows a failure it does not know, with that screen's
 * title and its retry (`unlockWords().notAdded`). THE NODE REFUSED THE READ: what the page says wherever it did not
 * read the record it needs (`enterNotRead`), and no retry. (At a locked vault a refused read is as an unread one: the
 * passkey opens none of the vault's wrappers whatever the network would have said.)
 */
export const enterNotOpened = (account: string, chain: ChainSaid, open: boolean, checkable: boolean, network: string, kept: boolean): { title: string; detail: string; again: boolean; file: boolean } => {
    if (chain === "none") return { ...noKeyRecordWords(account), again: open, file: false };
    if (kept && !open) return { title: notOpenedTitle, detail: unlockWords(false).notOpened(account, checkable), again: false, file: checkable };
    return chain === "keys" ? { title: didNotWorkTitle, detail: unlockWords(false).notAdded, again: true, file: false } : { ...enterNotRead(account, chain, network), file: false };
};
