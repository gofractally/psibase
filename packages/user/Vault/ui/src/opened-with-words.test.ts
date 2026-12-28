// What the vault's own pages say of what opens a vault (opened-with-words.ts; gofractally/psibase#3314): on a road
// where the account's secret key is asked for nothing says "passkey", and a vault opened with a passkey reads what it
// read before, word for word.
import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { type ChainSaid, backupFileWords, enterNotOpened, enterNotRead, notMadeWords, ownUnlockSays, signUpWords, unlockWords, vaultPageWords } from "./opened-with-words";

const page = vaultPageWords;
const unlock = unlockWords;
/** The network the pages are of, as they name it to a person. */
const NET = "net.test";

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
    [
        "what is said under the same form where the vault that is kept here is opened with its backup file",
        (k) => page(k).openNote,
        "You will then be asked for your account's secret key, which opens the vault from now on. Give the file and its password on this page only.",
        "You will then be asked for your account's passkey, which opens the vault from now on. Give the file and its password on this page only.",
    ],
    ["what the page's list says unlocks the keys", (k) => page(k).openedWith, "secret key", "passkey"],
    [
        "what the page's list says of a vault whose passkey or key is lost",
        (k) => page(k).lost,
        "A vault lives in the browser it was made in. If the secret key is lost and there is no backup file, the vault cannot be opened, even after the account is recovered. Save a backup file, or write down an app's recovery phrase, before trusting it with anything you cannot afford to lose.",
        "A vault lives in the browser it was made in. If the passkey is lost and there is no backup file, the vault cannot be opened, even after the account is recovered. Save a backup file, or write down an app's recovery phrase, before trusting it with anything you cannot afford to lose.",
    ],
    ["the unlock's first moment, under \"Opening your vault\"", (k) => unlock(k).opening("kay"), "Confirm with the secret key for kay.", "Confirm with the passkey for kay."],
    ["the unlock's button to ask again", (k) => unlock(k).again, "Use your secret key", "Use your passkey"],
    ["the unlock, where nothing was used", (k) => unlock(k).opens("kay"), "Your secret key for kay opens it.", "Your passkey for kay opens it."],
    ["the unlock, where what was used is another account's: its heading", (k) => unlock(k).notTheAccounts, "Not this account's secret key", "Not this account's passkey"],
    ["the unlock, where what was used is another account's", (k) => unlock(k).notTheAccountsDetail("kay"), "That secret key is not kay's.", "That passkey is not kay's."],
    [
        "the unlock, where what was used does not open this vault, and the vault's backup file opens it here",
        (k) => unlock(k).notOpened("kay", true),
        "That secret key does not open kay's vault in this browser.",
        "kay's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.",
    ],
    [
        "the unlock, where what was used does not open this vault, and nothing here can be checked against a backup file",
        (k) => unlock(k).notOpened("kay", false),
        "That secret key does not open kay's vault in this browser.",
        "kay's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file in another browser.",
    ],
    ["the way on from there to the vault's page, where the file is given", (k) => unlock(k).openWithFile, "Open it with its backup file", "Open it with its backup file"],
    [
        "the unlock, where the vault is open and took nothing of what was used",
        (k) => unlock(k).notAdded,
        "This secret key could not be added to the vault. Use the secret key again.",
        "This passkey could not be added to the vault. Use the passkey again.",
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
    it("A PASSKEY, AND THE KEYS WERE READ: the record names a signing key that the passkey does not make, and only that is said. Nothing of whose the passkey is, and nothing of how the account's keys were set", () => {
        expect(notMadeWords(false, true, "kay")).toEqual({ title: "Not a key this passkey makes", detail: "The signing key kay has on the network is not one this passkey makes. Sign in to kay the way it was set up." });
    });
    it("a passkey, and the keys were not read: the test was what the passkey says of itself, and it does not say the account", () => {
        expect(notMadeWords(false, false, "kay")).toEqual({ title: "Not this account's passkey", detail: "That passkey is not kay's." });
    });
});

describe("what the vault's own unlock says where it did not open the vault, by what became of it", () => {
    const UNCHECKED = "alice's keys could not be read from the network just now, so the vault was not opened.";
    // (`checkable`, the fourth word handed in: the vault's record has what a backup file is checked against, so the file
    // opens the vault here. `open`, the last: the vault is open here at the page's look after the answer. `file` in the
    // answer: the file is offered as the way on.)
    const LOCKED = false;
    const OPEN = true;
    it.each(["created", "restored", "unlocked"] as const)("the vault was %s: nothing is said", (outcome) => {
        expect([ownUnlockSays({ outcome }, false, "alice", true, OPEN, NET), ownUnlockSays({ outcome }, true, "alice", true, OPEN, NET)]).toEqual([undefined, undefined]);
    });
    it("WHAT WAS USED OPENS NOTHING OF A LOCKED VAULT, AND THE VAULT'S BACKUP FILE OPENS IT HERE: a passkey is told of the earlier passkey and that the file opens the vault, and THE FILE IS OFFERED, not another try; a typed key is told it does not open the vault and may be typed again, with no file offered", () => {
        expect([ownUnlockSays({ outcome: "wrong-passkey" }, false, "alice", true, LOCKED, NET), ownUnlockSays({ outcome: "wrong-passkey" }, true, "alice", true, LOCKED, NET)]).toEqual([
            { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.", again: false, file: true },
            { title: "The vault was not opened", detail: "That secret key does not open alice's vault in this browser.", again: true, file: false },
        ]);
    });
    it("THE SAME, AND THE VAULT'S RECORD HAS NOTHING A FILE CAN BE CHECKED AGAINST: what would be refused IS NOT OFFERED. The passkey is told the road that works, in another browser; the typed key as ever", () => {
        expect([ownUnlockSays({ outcome: "wrong-passkey" }, false, "alice", false, LOCKED, NET), ownUnlockSays({ outcome: "wrong-passkey" }, true, "alice", false, LOCKED, NET)]).toEqual([
            { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file in another browser.", again: false, file: false },
            { title: "The vault was not opened", detail: "That secret key does not open alice's vault in this browser.", again: true, file: false },
        ]);
    });
    it("THE VAULT TOOK NOTHING OF WHAT WAS USED AND IS OPEN AT THE PAGE'S LOOK, whatever the vault's record has: NO FILE IS OFFERED and nothing is said of an earlier passkey. The screen is the one the page gives a failure it does not know, its title and the next try at once, with the one sentence that names no cause", () => {
        const passkey = { title: "The vault was not opened", detail: "This passkey could not be added to the vault. Use the passkey again.", again: true, file: false };
        const key = { title: "The vault was not opened", detail: "This secret key could not be added to the vault. Use the secret key again.", again: true, file: false };
        expect([true, false].map((checkable) => [ownUnlockSays({ outcome: "wrong-passkey" }, false, "alice", checkable, OPEN, NET), ownUnlockSays({ outcome: "wrong-passkey" }, true, "alice", checkable, OPEN, NET)])).toEqual([
            [passkey, key],
            [passkey, key],
        ]);
    });
    it("THE ACCOUNT'S KEYS WERE READ AND WHAT WAS USED DOES NOT MAKE THEM: a passkey is told that the account's signing key is not one it makes, a typed key that it is not the account's; another may be used; no file is offered", () => {
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: true }, false, "alice", true, OPEN, NET), ownUnlockSays({ outcome: "not-its-passkey", read: true }, true, "alice", true, OPEN, NET)]).toEqual([
            { title: "Not a key this passkey makes", detail: "The signing key alice has on the network is not one this passkey makes. Sign in to alice the way it was set up.", again: true, file: false },
            { title: "Not this account's secret key", detail: "That secret key is not alice's.", again: true, file: false },
        ]);
    });
    it.each([
        ["an open vault", OPEN],
        ["a vault that is not open", LOCKED],
    ])("THE ACCOUNT'S RECORD WAS READ AND NAMES NO KEY FOR THE NAME, %s: that is said, of a passkey and of a typed key alike, and nothing of what was used. NO OTHER TRY, which would be told the same, and no file", (_what, open) => {
        const said = { title: "No key controls alice", detail: "There is no account named alice that a key controls.", again: false, file: false };
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: true, none: true }, false, "alice", true, open, NET), ownUnlockSays({ outcome: "not-its-passkey", read: true, none: true }, true, "alice", true, open, NET)]).toEqual([said, said]);
    });
    it("A SECRET WAS HELD FROM THE BACKUP FILE AND THE KEYS COULD NOT BE READ: a passkey that does not say the account is not the account's; a typed key could not be checked; no file is offered", () => {
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: false }, false, "alice", true, LOCKED, NET), ownUnlockSays({ outcome: "not-its-passkey", read: false }, true, "alice", true, LOCKED, NET)]).toEqual([
            { title: "Not this account's passkey", detail: "That passkey is not alice's.", again: true, file: false },
            { title: "This secret key could not be checked", detail: UNCHECKED, again: true, file: false },
        ]);
    });
    it("AN OPEN VAULT AND THE KEYS COULD NOT BE READ: whatever was used could not be checked, and it is not said to be another account's; it may be tried again; no file is offered", () => {
        expect([ownUnlockSays({ outcome: "not-checked" }, false, "alice", true, OPEN, NET), ownUnlockSays({ outcome: "not-checked" }, true, "alice", true, OPEN, NET)]).toEqual([
            { title: "This passkey could not be checked", detail: UNCHECKED, again: true, file: false },
            { title: "This secret key could not be checked", detail: UNCHECKED, again: true, file: false },
        ]);
    });

    // THE NODE REFUSED THE READ: it does not know this browser. That is not "could not be read just now": asking again
    // asks the same and is refused the same. The page says what is so, and its one way on is signing in.
    const NOT_SIGNED_IN = "This browser is not signed in to net.test, so alice cannot be checked with the network. Sign in to alice first.";
    it.each([
        ["an open vault", OPEN],
        ["a vault that is not open", LOCKED],
    ])("THE NODE REFUSED THE READ OF THE ACCOUNT'S KEYS, %s: under the title of what could not be checked, that this browser is not signed in to the network; THE ONE WAY ON IS SIGNING IN, no other try and no file", (_what, open) => {
        expect([ownUnlockSays({ outcome: "refused" }, false, "alice", true, open, NET), ownUnlockSays({ outcome: "refused" }, true, "alice", true, open, NET)]).toEqual([
            { title: "This passkey could not be checked", detail: NOT_SIGNED_IN, again: false, file: false, signIn: true },
            { title: "This secret key could not be checked", detail: NOT_SIGNED_IN, again: false, file: false, signIn: true },
        ]);
    });
    it("WHAT WAS USED WAS NOT TAKEN FOR THE ACCOUNT'S AND THE NODE REFUSED THE READ: a typed key, of which nothing is known then, is told that this browser is not signed in, with signing in as the one way on; a passkey is told what it is told where the keys could not be read", () => {
        expect([ownUnlockSays({ outcome: "not-its-passkey", read: false, refused: true }, true, "alice", true, LOCKED, NET), ownUnlockSays({ outcome: "not-its-passkey", read: false, refused: true }, false, "alice", true, LOCKED, NET)]).toEqual([
            { title: "This secret key could not be checked", detail: NOT_SIGNED_IN, again: false, file: false, signIn: true },
            { title: "Not this account's passkey", detail: "That passkey is not alice's.", again: true, file: false },
        ]);
    });
});

describe("what the page on the way into an app says where the vault took nothing of the passkey", () => {
    // (`checkable`, the fourth word handed in, and `file` in the answer: as for the vault's own unlock, above. `KEPT`,
    // the last: a vault of the account is kept in this browser at the page's look after the answer.)
    const NOT_CHECKED = { title: "Could not check the account", detail: "Could not ask the network which keys alice has now. Try again.", again: true, file: false };
    const NOT_SIGNED_IN = { title: "Could not check the account", detail: "This browser is not signed in to net.test, so alice cannot be checked with the network. Go back and sign in again.", again: false, file: false };
    const OPENS_IT = { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.", again: false };
    const ELSEWHERE = { title: "The vault was not opened", detail: "alice's vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file in another browser.", again: false };
    const NO_KEY_RECORD = { title: "No key controls alice", detail: "There is no account named alice that a key controls.", file: false };
    const DID_NOT_WORK = { title: "That did not work", detail: "This passkey could not be added to the vault. Use the passkey again.", again: true, file: false };
    const KEPT = true;
    const NONE_KEPT = false;
    const LOCKED: [string, ChainSaid][] = [
        ["the chain unread", "unread"],
        ["the chain read, with the account's keys", "keys"],
    ];
    it("AN OPEN VAULT, THE CHAIN UNREAD: the account could not be checked, and that may be tried again; no file is offered, whatever the vault's record has", () => {
        expect([enterNotOpened("alice", "unread", true, true, NET, KEPT), enterNotOpened("alice", "unread", true, false, NET, KEPT)]).toEqual([NOT_CHECKED, NOT_CHECKED]);
    });
    it("AN OPEN VAULT, THE NODE REFUSED THE READ: under the same title, that this browser is not signed in to the network. NO RETRY (it would ask the same and be refused the same) and no file, whatever the vault's record has: the page's way back is the way on", () => {
        expect([enterNotOpened("alice", "refused", true, true, NET, KEPT), enterNotOpened("alice", "refused", true, false, NET, KEPT)]).toEqual([NOT_SIGNED_IN, NOT_SIGNED_IN]);
    });
    it.each(LOCKED)("A LOCKED VAULT, %s, AND THE VAULT'S BACKUP FILE OPENS IT HERE: the passkey opens none of the vault's wrappers, no other try mends that, and THE FILE IS OFFERED", (_what, chain) => {
        expect(enterNotOpened("alice", chain, false, true, NET, KEPT)).toEqual({ ...OPENS_IT, file: true });
    });
    it.each(LOCKED)("a locked vault, %s, and the vault's record has nothing a file can be checked against: the road that works is said, in another browser, and NOTHING IS OFFERED", (_what, chain) => {
        expect(enterNotOpened("alice", chain, false, false, NET, KEPT)).toEqual({ ...ELSEWHERE, file: false });
    });
    it("A LOCKED VAULT, THE NODE REFUSED THE READ: as where the chain is unread. The passkey opens none of the vault's wrappers whatever the network would have said, and the file is offered exactly where it would be taken", () => {
        expect([enterNotOpened("alice", "refused", false, true, NET, KEPT), enterNotOpened("alice", "refused", false, false, NET, KEPT)]).toEqual([
            { ...OPENS_IT, file: true },
            { ...ELSEWHERE, file: false },
        ]);
    });
    it("AN OPEN VAULT, THE CHAIN READ WITH THE ACCOUNT'S KEYS, that took nothing of the passkey all the same, whatever the vault's record has: NO FILE IS OFFERED (the vault's own page gives the form to a locked vault only) and nothing is said of an earlier passkey. The screen is the one the page gives a failure it does not know, its title and its retry, with the one sentence that names no cause", () => {
        expect([enterNotOpened("alice", "keys", true, true, NET, KEPT), enterNotOpened("alice", "keys", true, false, NET, KEPT)]).toEqual([DID_NOT_WORK, DID_NOT_WORK]);
    });
    it("THE CHAIN READ, AND NO KEY RECORD FOR THE NAME, A LOCKED VAULT: that is said, and nothing of the passkey. Nothing is said of an earlier passkey, THE FILE IS NOT OFFERED, whatever the vault's record has, and no other try", () => {
        expect([enterNotOpened("alice", "none", false, true, NET, KEPT), enterNotOpened("alice", "none", false, false, NET, KEPT)]).toEqual([
            { ...NO_KEY_RECORD, again: false },
            { ...NO_KEY_RECORD, again: false },
        ]);
    });
    it("THE CHAIN READ, AND NO KEY RECORD FOR THE NAME, AN OPEN VAULT: that is said (it is not said that the account could not be checked: it was), and the page's retry stays; no file is offered, whatever the vault's record has", () => {
        expect([enterNotOpened("alice", "none", true, true, NET, KEPT), enterNotOpened("alice", "none", true, false, NET, KEPT)]).toEqual([
            { ...NO_KEY_RECORD, again: true },
            { ...NO_KEY_RECORD, again: true },
        ]);
    });

    // NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER, and none was made of the passkey: nothing is open, and there is
    // nothing a backup file could be checked against.
    it("NO VAULT IS KEPT HERE, THE CHAIN UNREAD: the account could not be checked, and that may be tried again. Nothing is said of a vault made with an earlier passkey, for none is kept, and no file is offered", () => {
        expect(enterNotOpened("alice", "unread", false, false, NET, NONE_KEPT)).toEqual(NOT_CHECKED);
    });
    it("NO VAULT IS KEPT HERE, THE NODE REFUSED THE READ: that this browser is not signed in to the network; no retry and no file", () => {
        expect(enterNotOpened("alice", "refused", false, false, NET, NONE_KEPT)).toEqual(NOT_SIGNED_IN);
    });
    it("NO VAULT IS KEPT HERE, THE CHAIN READ, AND NO KEY RECORD FOR THE NAME: that is said, with no other try and no file", () => {
        expect(enterNotOpened("alice", "none", false, false, NET, NONE_KEPT)).toEqual({ ...NO_KEY_RECORD, again: false });
    });
    it("NO VAULT IS KEPT HERE, THE CHAIN READ WITH THE ACCOUNT'S KEYS, and nothing was made of the passkey all the same: as at an open vault that took nothing, the screen the page gives a failure it does not know, with its retry. Nothing is said of a vault made with an earlier passkey", () => {
        expect(enterNotOpened("alice", "keys", false, false, NET, NONE_KEPT)).toEqual(DID_NOT_WORK);
    });
});

describe("what the page on the way into an app says where it cannot go on without the account's record and did not read it", () => {
    it("THE NETWORK COULD NOT BE ASKED: the account could not be checked, and that may be tried again", () => {
        expect(enterNotRead("alice", "unread", NET)).toEqual({ title: "Could not check the account", detail: "Could not ask the network which keys alice has now. Try again.", again: true });
    });
    it("THE NODE REFUSED THE READ: under the same title, that this browser is not signed in to the network, and NO RETRY: the page's way back is the way on", () => {
        expect(enterNotRead("alice", "refused", NET)).toEqual({
            title: "Could not check the account",
            detail: "This browser is not signed in to net.test, so alice cannot be checked with the network. Go back and sign in again.",
            again: false,
        });
    });
});

describe("the vault's own page gives a backup file a form, and offers it for a locked vault only where it would be taken", () => {
    it.each([
        ["a vault opened with a passkey", false],
        ["a vault opened with the account's secret key", true],
    ])('THE BUTTON AT "Locked", %s: its words where the vault\'s record has what a file is checked against, and NO WORDS, and so no button, where it has not', (_what, k) => {
        expect([page(k).openWithFile(true), page(k).openWithFile(false)]).toEqual(["Open with a backup file…", ""]);
    });
    it.each([
        ["a vault opened with a passkey", false],
        ["a vault opened with the account's secret key", true],
    ])("THE FORM'S NOTE AND ITS BUTTON, %s: where a vault of the account is kept here the file opens it, and the button says so; where none is, the file brings one back", (_what, k) => {
        expect([page(k).fileForm(true), page(k).fileForm(false)]).toEqual([
            { note: page(k).openNote, act: "Open the vault" },
            { note: page(k).restoreNote, act: "Restore the vault" },
        ]);
    });
    it("THE SENTENCE OF THE PAGE'S LIST THAT THE SCRIPT SETS (index.html `lost`) IS ON THE SCREEN BEFORE THE SCRIPT HAS RUN: the page's file has it word for word as it is said of a passkey, so that the script, which sets it again, changes nothing a person was reading", () => {
        const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
        expect(/<li id="lost">([^<]*)<\/li>/.exec(html)?.[1]).toBe(page(false).lost);
    });
    it("THE WORD OF THAT LIST FOR WHAT UNLOCKS THE KEYS, WHICH THE SCRIPT SETS TOO (index.html `opened-with`), IS ON THE SCREEN BEFORE THE SCRIPT HAS RUN: the page's file has it as it is said of a passkey", () => {
        const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
        expect(/<span id="opened-with">([^<]*)<\/span>/.exec(html)?.[1]).toBe(page(false).openedWith);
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

describe("what the vault says while an account is being made", () => {
    it("ONCE IN: a recovery partner and a backup file, and which of the two brings back what if the passkey is lost", () => {
        expect(signUpWords.onceIn).toBe(
            "Once you are in, choose a recovery partner and save a backup file of your vault. If the passkey is ever lost, the partner brings back the account, and only the file brings back the vault.",
        );
    });
});
