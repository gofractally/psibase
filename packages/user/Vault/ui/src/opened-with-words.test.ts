// What the vault's own pages say of what opens a vault (opened-with-words.ts; gofractally/psibase#3314): on a road
// where the account's secret key is asked for nothing says "passkey", and a vault opened with a passkey reads what it
// read before, word for word.
import { describe, expect, it } from "vitest";

import { backupFileWords, enterNotOpened, notMadeWords, ownUnlockSays, unlockWords, vaultPageWords } from "./opened-with-words";

const page = vaultPageWords;
const unlock = unlockWords;

/** What is said, for a vault opened with the key and for one opened with a passkey. */
const SAID: [string, (byKey: boolean) => string, string, string][] = [
    ["the locked vault's lede", (k) => page(k).locked.lede, "Use your secret key to unlock the vault. Apps you use can then ask it for signatures until it locks again.", "Use your passkey to unlock the vault. Apps you use can then ask it for signatures until it locks again."],
    ["the locked vault's button", (k) => page(k).locked.act, "Unlock with your secret key", "Unlock with your passkey"],
    [
        "an app asks to destroy keys",
        (k) => page(k).destroy("tokens", "main"),
        'tokens asks to destroy its keys "main". Everything they control is lost for good in this vault. A backup file saved before now still holds them. You will be asked for your secret key.',
        'tokens asks to destroy its keys "main". Everything they control is lost for good in this vault. A backup file saved before now still holds them. You will be asked for your passkey.',
    ],
    [
        "an app asks to bring a phrase in",
        (k) => page(k).take("tokens"),
        "tokens asks to use keys you already have. You will be asked for your secret key, and then for their recovery phrase. It is kept in this vault; tokens does not receive it.",
        "tokens asks to use keys you already have. You will be asked for your passkey, and then for their recovery phrase. It is kept in this vault; tokens does not receive it.",
    ],
    ["the button that brings a phrase in", (k) => page(k).takeAct, "Continue with your secret key", "Continue with your passkey"],
    [
        "an app asks to show a phrase",
        (k) => page(k).show("tokens", "main"),
        'tokens asks to show you the recovery phrase of its keys "main". It is shown on this page only; tokens does not receive it. You will be asked for your secret key.',
        'tokens asks to show you the recovery phrase of its keys "main". It is shown on this page only; tokens does not receive it. You will be asked for your passkey.',
    ],
    [
        "back on the page before keys are destroyed",
        (k) => page(k).destroyAgain,
        "Your secret key was used. Press the button again to destroy these keys: that is never done without your press on this page.",
        "Your passkey was used. Press the button again to destroy these keys: that is never done without your press on this page.",
    ],
    [
        "the backup file's password",
        (k) => page(k).backupNote,
        "At least 12 characters. The file opens with this password alone, without your secret key: choose one nobody could guess, and keep the file where others cannot get it.",
        "At least 12 characters. The file opens with this password alone, without your passkey: choose one nobody could guess, and keep the file where others cannot get it.",
    ],
    [
        "what is said under the form a vault is brought back with",
        (k) => page(k).restoreNote,
        "You will then be asked for your account's secret key, which unlocks the restored vault from now on.",
        "You will then be asked for your account's passkey, which unlocks the restored vault from now on.",
    ],
    ["what the page's list says unlocks the keys", (k) => page(k).openedWith, "secret key", "passkey"],
    ["the unlock's first moment, under \"Opening your vault\"", (k) => unlock(k).opening("kay"), "Confirm with the secret key for kay.", "Confirm with the passkey for kay."],
    ["the unlock's button to ask again", (k) => unlock(k).again, "Use your secret key", "Use your passkey"],
    ["the unlock, where nothing was used", (k) => unlock(k).opens("kay"), "Your secret key for kay opens it.", "Your passkey for kay opens it."],
    ["the unlock, where what was used is another account's: its heading", (k) => unlock(k).notTheAccounts, "Not this account's secret key", "Not this account's passkey"],
    ["the unlock, where what was used is another account's", (k) => unlock(k).notTheAccountsDetail("kay"), "That secret key is not kay's.", "That passkey is not kay's."],
    [
        "the unlock, where what was used does not open this vault",
        (k) => unlock(k).notOpened("kay"),
        "That secret key does not open kay's vault in this browser.",
        "kay's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.",
    ],
    [
        "the unlock that an app's page sent the person to",
        (k) => unlock(k).notSent("tokens.net.test"),
        "What you were doing on tokens.net.test was not sent, because the vault was locked. Go back and do it again: your secret key will not be asked for.",
        "What you were doing on tokens.net.test was not sent, because the vault was locked. Go back and do it again: your passkey will not be asked for.",
    ],
];

describe("what the vault's pages say of what opens a vault", () => {
    it.each(SAID)("%s, FOR A VAULT OPENED WITH THE ACCOUNT'S SECRET KEY: the key, and nothing of a passkey", (_what, say, key) => {
        expect(say(true)).toBe(key);
    });
    it.each(SAID)("%s, for a vault opened with a passkey: as before, word for word", (_what, say, _key, passkey) => {
        expect(say(false)).toBe(passkey);
    });
});

describe("why no vault was made here from what was just used (no vault of the account in this browser)", () => {
    const NOT_ITS_KEY = { title: "Not this account's secret key", detail: "That secret key is not kay's." };
    it("A TYPED KEY, AND THE ACCOUNT'S KEYS COULD NOT BE READ: it could not be checked, and it is not said to be another account's", () => {
        expect(notMadeWords(true, false, "kay")).toEqual({ title: "This secret key could not be checked", detail: "kay's keys could not be read from the network just now, so the vault was not opened." });
    });
    it("a typed key, and the keys were read: it is not the account's, and that is said", () => {
        expect(notMadeWords(true, true, "kay")).toEqual(NOT_ITS_KEY);
    });
    it.each([true, false])("a passkey says whose it is: its words are the same whether the keys were read (%s) or not", (read) => {
        expect(notMadeWords(false, read, "kay")).toEqual({ title: "Not this account's passkey", detail: "That passkey is not kay's." });
    });
});

describe("what the vault's own unlock says where it did not open the vault, by what became of it", () => {
    const UNCHECKED = "alice's keys could not be read from the network just now, so the vault was not opened.";
    it.each(["created", "restored", "unlocked"] as const)("the vault was %s: nothing is said", (outcome) => {
        expect([ownUnlockSays({ outcome }, false, "alice"), ownUnlockSays({ outcome }, true, "alice")]).toEqual([undefined, undefined]);
    });
    it("WHAT WAS USED OPENS NOTHING OF A LOCKED VAULT: a passkey is told of the earlier passkey and is not asked again; a typed key is told it does not open the vault, and may be typed again", () => {
        expect([ownUnlockSays({ outcome: "wrong-passkey" }, false, "alice"), ownUnlockSays({ outcome: "wrong-passkey" }, true, "alice")]).toEqual([
            { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.", again: false },
            { title: "The vault was not opened", detail: "That secret key does not open alice's vault in this browser.", again: true },
        ]);
    });
    it("THE ACCOUNT'S KEYS WERE READ AND WHAT WAS USED DOES NOT MAKE THEM: it is not the account's, and another may be used", () => {
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: true }, false, "alice"), ownUnlockSays({ outcome: "not-its-passkey", read: true }, true, "alice")]).toEqual([
            { title: "Not this account's passkey", detail: "That passkey is not alice's.", again: true },
            { title: "Not this account's secret key", detail: "That secret key is not alice's.", again: true },
        ]);
    });
    it("A SECRET WAS HELD FROM THE BACKUP FILE AND THE KEYS COULD NOT BE READ: a passkey that does not say the account is not the account's; a typed key could not be checked", () => {
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: false }, false, "alice"), ownUnlockSays({ outcome: "not-its-passkey", read: false }, true, "alice")]).toEqual([
            { title: "Not this account's passkey", detail: "That passkey is not alice's.", again: true },
            { title: "This secret key could not be checked", detail: UNCHECKED, again: true },
        ]);
    });
    it("AN OPEN VAULT AND THE KEYS COULD NOT BE READ: whatever was used could not be checked, and it is not said to be another account's; it may be tried again", () => {
        expect([ownUnlockSays({ outcome: "not-checked" }, false, "alice"), ownUnlockSays({ outcome: "not-checked" }, true, "alice")]).toEqual([
            { title: "This passkey could not be checked", detail: UNCHECKED, again: true },
            { title: "This secret key could not be checked", detail: UNCHECKED, again: true },
        ]);
    });
});

describe("what the page on the way into an app says where the vault took nothing of the passkey", () => {
    const EARLIER = { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.", again: false };
    it("AN OPEN VAULT, THE CHAIN UNREAD: the account could not be checked, and that may be tried again", () => {
        expect(enterNotOpened("alice", false, true)).toEqual({ title: "Could not check the account", detail: "Could not ask the network which keys alice has now. Try again.", again: true });
    });
    it.each([
        ["a locked vault, the chain unread", false, false],
        ["a locked vault, the chain read", true, false],
        ["an open vault, the chain read", true, true],
    ])("%s: the passkey opens none of the vault's wrappers, and no other try mends that", (_what, chainRead, open) => {
        expect(enterNotOpened("alice", chainRead, open)).toEqual(EARLIER);
    });
});

describe("what is said of a backup file that is given on the vault's own page: each fault in a sentence of its own", () => {
    it.each<[string, () => string, string]>([
        ["no file was chosen", () => backupFileWords.choose, "Choose the backup file."],
        ["what was chosen is no backup file of a vault", () => backupFileWords.notAFile, "That is not a vault backup file."],
        ["the file's own form is at fault", () => backupFileWords.unreadable, "This backup was made in a way this version cannot read."],
        ["the file is of a vault on another network", () => backupFileWords.otherNetwork, "That backup is of a vault on another network."],
        ["the file is of another account's vault", () => backupFileWords.otherAccount("bob", "alice"), "That backup is of bob's vault, not alice's."],
        ["the password does not open the file", () => backupFileWords.wrongPassword, "The password does not open that backup."],
        ["what the password opened is no vault's secret", () => backupFileWords.damaged, "That backup is damaged."],
        ["the file is of another vault of the same account, and one is kept here", () => backupFileWords.otherVault("alice"), "That backup is of another vault of alice's. Nothing was changed."],
        [
            "the vault kept here has nothing a file can be checked against",
            () => backupFileWords.notCheckable,
            "This vault cannot be checked against a backup file here. Nothing was changed. The file can restore it in another browser.",
        ],
    ])("%s", (_what, said, words) => {
        expect(said()).toBe(words);
    });
});
