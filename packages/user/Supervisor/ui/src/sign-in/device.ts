// The accounts this browser can use, and the calls into the supervisor's
// plugins that hold their active keys.
//
// What is kept here is public: account names and the sequence values their
// keys were derived with. The active private keys are in the vault's key
// store; owner keys are nowhere.
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { takeUpArrivals } from "../arrived-list";
import { type AuthRecord, RECORD_PATH, RECORD_TYPE, type RecordKey, recordOf, recordRequest } from "../../../../Vault/ui/src/auth-record";
import { requestsOf, requestsRequest } from "../auth-requests";
// (../generated/** is not in the checkout: `yarn queries` makes it (../../prepare-queries.mjs), and `yarn test`, `yarn typecheck` and `yarn build` run that first.)
import { authServicesQuery } from "../generated/accounts/auth-services.pql";
import { askChainId } from "../host/chain-id";
import { DOCK_APP, SUPERVISOR_APP } from "../host/origin";
import { keyStandsIn } from "../host/sign-out";
import { nodeOwn } from "./node-own";
import { forgetKeyStands, forgetLeft, forgetSignedOut, notedSignedOut } from "../left-list";
import { type SignsInBy, type WayBack, openedBy, signsInBy } from "../opened-by";
import { markSigned, seesOwnPage } from "../signed-mark";
import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";

import { adopting, bringing, loggingIn } from "./adopt-tries";
import { DEVICE_KEY, markedSignedOut } from "./device-mark";
import { bytesToHex, hexToBytes } from "./key-format";
import { forgets } from "./key-stands";
import { type RemoveDoors } from "./remove-here";
import {
    type ListedAccount,
    type ListStore,
    fetchList,
    updateList,
    withAccount,
} from "./account-list";
import {
    type AccountKeys,
    type PasskeyLabel,
    type PasskeyNotes,
    accountKeys,
    adoptInVault,
    chooseOtherWay,
    dropBroughtInVault,
    forgetVaultKey,
    keepBroughtInVault,
    leaveWayToVault,
    noteFor,
    notesOnChain,
    openVault,
    pressedAgainst,
    type Unlocked,
    fromB64Url,
    relabelPasskey,
} from "./passkey";

// ------------------------------------------------------- this browser
// (The record's name, and the one reading of the mark "signed out of the dock", are in a module the page's first step
// can read without this one: device-mark.ts.)

/** `held` is false while this browser knows the account but has no key for it. */
export interface DeviceEntry extends ListedAccount {
    held?: boolean;
    /**
     * The person signed out of the dock as this account (host/sign-out.ts): it stays listed, the vault has forgotten
     * its signing key in this browser, and the way back is its passkey ("Log in as <name>"). Taken away when the
     * account is logged in to again (`markSignedOut`). Not `held === false`: nothing of the account changed anywhere.
     * WHILE IT IS THERE THE ACCOUNT IS NOT IN (`inHere`), whatever `held` says.
     */
    signedOut?: boolean;
    /**
     * "imported": the signing key was brought in from a key file, not made
     * by the passkey. It is kept in this browser only, and the passkey can
     * neither restore it elsewhere nor act as the account's owner.
     */
    source?: "imported";
    /**
     * The passkey that opened this account on this browser (its credential
     * id, base64url): each account has a passkey of its own, and this is
     * the one to ask for when the account is signed in to or changed here.
     */
    credentialId?: string;
    /**
     * THE ID IS NO PASSKEY'S: the account was opened here with its SECRET KEY typed in a passkey's place, and the id
     * is what the vault has stand in for one. Such an account signs in here with its key, on the vault's page
     * (`chooseWayFor`), and no device is asked for a passkey of that id (`credentialFor`). Written with the id and
     * read in one place each: ../opened-by.ts.
     */
    byKey?: true;
    /**
     * The account's signing key was sealed for a terminal from this browser
     * (on the vault's page): when (seconds since 1970), and which signing key it
     * was (its sequence value). Whether it arrived this browser does not
     * know. If it did, the terminal can act as the account until that key
     * is replaced, so this is said where the key is replaced.
     */
    terminal?: { at: number; activeSeq: string };
}

export interface DeviceAccounts {
    accounts: DeviceEntry[];
    /** The account this browser acts as, if any. */
    current?: string;
    /** The name the visitor chose to be shown by; optional. */
    displayName?: string;
    /** The account name chosen when the passkey was made, not yet created. */
    pendingName?: string;
    /**
     * Base64url credential id of the passkey that was made for
     * `pendingName` in the sign-up now in progress. Such a passkey opens
     * nothing yet, so it is the only kind that may be thrown away if the
     * sign-up is abandoned: one that was reused (carried over from before
     * a chain was started again), or that is an account's, never is.
     */
    pendingMade?: string;
    /** Base64url user id of the passkey, for telling the password manager. */
    userId?: string;
    /**
     * This browser's passkey was last used on a chain that has since been
     * started again. The passkey is not about any chain and still works, so
     * it is kept and used for the next sign-up instead of making another.
     */
    carriedPasskey?: boolean;
    /**
     * The passkey's notes for other chains (`name@chain`), as last read
     * from it, so that writing this chain's accounts does not lose them.
     */
    notedElsewhere?: string[];
    /**
     * Which account each app was entered as: an account name, or "" for a
     * guest. An app sees only the account chosen for it, so a visitor can
     * keep the accounts they use elsewhere to themselves.
     */
    apps?: Record<string, string>;
    /**
     * The accounts whose key the vault did not say it forgot when they signed out of the dock (gofractally/
     * psibase#3400): names, listed above or not. Read by `keyStandsAccounts` only, which takes nothing on trust of
     * what is found here; written by `markKeyStands` and by the frame that did the sign-out (../host/sign-out.ts).
     */
    keyStands?: unknown;
}

/**
 * The id (hex) of the chain this browser's sign-in data belongs to; set by
 * the sign-in page before anything else is read.
 */
export const NETWORK_KEY = "psibase.network.v1";

/**
 * THE RECORD AS IT IS STORED, FOR WHOEVER WRITES IT: the account in front (`current`) is the one the record stores
 * where that account is listed, and NOBODY otherwise. Every function here that writes the record back starts from
 * this one, so that nobody is put in front by a write that was about something else.
 */
const storedDevice = (): DeviceAccounts => {
    // (Accounts made on the vault's own page, which came by none of these pages: arrived-list.ts.)
    if (window.top === window) takeUpArrivals();
    try {
        const parsed = JSON.parse(
            window.localStorage.getItem(DEVICE_KEY) ?? "{}",
        ) as Partial<DeviceAccounts>;
        const accounts = Array.isArray(parsed.accounts) ? parsed.accounts : [];
        const current = accounts.some((a) => a.name === parsed.current) ? parsed.current : undefined;
        return { ...parsed, accounts, current };
    } catch {
        return { accounts: [] };
    }
};

/**
 * THE RECORD FOR ITS READERS. Where it stores nobody in front who is listed, `current` is A GUESS here: the first
 * account, for a page that has to select or name one (the accounts' page, the foot). It says nothing of who is
 * signed in (`signedInAs` reads what is stored), AND IT IS NEVER WRITTEN BACK: what is read here is not handed to
 * `saveDevice` (`storedDevice` is). Written back, the guess became the account in front: once the one in front was
 * removed from this browser, the next write of the record, whatever it was about, put the next account in the list
 * there, and the dock was entered as it with no log-in and no switch.
 */
export const loadDevice = (): DeviceAccounts => {
    const device = storedDevice();
    return device.current === undefined && device.accounts.length ? { ...device, current: device.accounts[0]?.name } : device;
};

/**
 * THE BROWSER'S MARK FOLLOWS THE SIGN-IN PAGES' RECORD, AND NO COPY OF IT (../signed-mark.ts, its header;
 * gofractally/psibase#3415). `listed`: the record just written lists an account. Only a document that sees the
 * sign-in pages' own storage says so to the browser (`seesOwnPage`: a page at the top, or a frame that finds their
 * mark). A frame kept apart has written a copy of its own under the record's name, which says nothing of what the
 * pages know: after a return it lists no account, and the mark was deleted by it. The one rule for both writers below.
 */
const markByRecord = (listed: boolean): void => {
    if (seesOwnPage()) markSigned(listed);
};

/** Writes the record. Handed what `storedDevice` answered with the writer's own change, never what `loadDevice` did. */
const saveDevice = (device: DeviceAccounts) => {
    window.localStorage.setItem(DEVICE_KEY, JSON.stringify(device));
    // What a frame of this origin can see under any app's page (signed-mark.ts).
    markByRecord(device.accounts.length > 0);
};

/**
 * THE ENTRY OF AN ACCOUNT IS WRITTEN ANEW, from the facts in `entry`. Every road that brings an account's key to this
 * browser writes through here: a log-in with its passkey or with its secret key typed (`claimByName`), a key file
 * (account.ts `importAccount`), a recovery and a new account (account.ts `settle`), the passkey's list
 * (`syncAccounts`), a signing key replaced on the accounts' page (manage.ts `rotateActive`).
 *
 * AN ENTRY WRITTEN ANEW HAS NO MARK "signed out of the dock" (`signedOut`); and WRITTEN AS HELD, THE NOTE OF THE
 * ACCOUNT'S SIGN-OUT IS DROPPED WITH IT (../left-list.ts `forgetSignedOut`; gofractally/psibase#3409). The key was
 * brought in after the sign-out, whichever road brought it: a sign-in page that was open before the sign-out never
 * took the note up, and the next page to start would mark the account again, and refuse it at every door (`inHere`)
 * although its key was just brought in. Written as NOT held, nothing logged the account in, and the note stays.
 * (Every road that writes an entry as held hands the chain's facts alone: a name and two numbers. One road hands the
 * entry it found, whole, and writes it as not held: manage.ts `dropHeld`, for an account that was frozen. What that
 * entry carried, its mark too, stays with it.)
 */
export const rememberOnDevice = (
    entry: ListedAccount,
    makeCurrent: boolean,
    held = true,
    source?: "imported",
) => {
    const device = storedDevice();
    // The account's passkey is known from when it was last used here; the
    // facts in `entry` come from the chain and say nothing of it. Nor do
    // they say that a terminal was handed the signing key, which stays
    // noted while that key is the account's.
    const before = device.accounts.find((a) => a.name === entry.name);
    const terminal = before?.terminal?.activeSeq === entry.activeSeq ? before.terminal : undefined;
    saveDevice({
        ...device,
        accounts: withAccount(
            device.accounts,
            // (What opened the account here, AND WHICH KIND OF ID THAT IS, go on together as they were noted.)
            openedBy(
                {
                    ...(terminal ? { terminal } : {}),
                    ...entry,
                    held,
                    ...(source ? { source } : {}),
                } as DeviceEntry,
                before?.credentialId ?? "",
                signsInBy(before) === "key",
            ),
        ),
        // WHO IS IN FRONT: this account where the caller says so (a log-in). Else whoever the record stores; and
        // with nobody stored, this account ONLY WHERE THE BROWSER LISTED NONE (the first account brought to it, as
        // ever). A browser that lists accounts and has nobody in front keeps nobody there through this write.
        current: makeCurrent ? entry.name : (device.current ?? (device.accounts.length === 0 ? entry.name : undefined)),
        // The name chosen with the passkey is spoken for once it is an
        // account, and the passkey made for it is then that account's.
        pendingName: device.pendingName === entry.name ? undefined : device.pendingName,
        pendingMade: device.pendingName === entry.name ? undefined : device.pendingMade,
    });
    if (held) forgetSignedOut(entry.name);
};

export const setCurrent = (name: string | undefined) =>
    saveDevice({ ...storedDevice(), current: name });

/** The record with `name`'s entry marked as signed out, or with the mark taken away; no other entry is touched. */
export const withSignedOut = (device: DeviceAccounts, name: string, out: boolean): DeviceAccounts => ({
    ...device,
    accounts: device.accounts.map((entry) => {
        if (entry.name !== name) return entry;
        const { signedOut: _was, ...rest } = entry;
        return out ? { ...rest, signedOut: true } : rest;
    }),
});

/**
 * Whether two texts name ONE ACCOUNT, by its number: a name that is stored hashed is written two ways (its spelling,
 * and the text of its number), and what was noted of an account elsewhere may be in the other one than this
 * browser's record. What names no account (the empty name of an app that was left) is nobody, and equals nothing.
 */
export const sameAccount = (a: unknown, b: unknown): boolean => {
    if (typeof a !== "string" || typeof b !== "string") return false;
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};

/**
 * THE ACCOUNTS WHOSE KEY THE VAULT DID NOT SAY IT FORGOT WHEN THEY SIGNED OUT OF THE DOCK (gofractally/psibase#3400):
 * who the record's list `keyStands` names. NAMES BESIDE `accounts`, NOT A MARK ON AN ENTRY (../host/sign-out.ts
 * `keyStandsWith`, by which the frame that did the sign-out writes the same list): an entry is made anew from the
 * chain's facts (`rememberOnDevice`) and leaves by roads that ask the vault nothing (`dropFromDevice`), and the key
 * stands whatever became of the entry. So an account is named here whether this browser lists it or not.
 */
export const keyStandsAccounts = (): string[] => keyStandsIn(loadDevice().keyStands);

/**
 * `name`'s key stands in the vault although it signed out of the dock (true: a sign-in page took the frame's note up,
 * ../left-list.ts `takeUpLeft`), or stands so no longer (false): the vault said it forgot the key, or a key of the
 * account was stored here since and the key there is that one. The record's part, and nothing else of the record
 * changes. BY THE ACCOUNT'S NUMBER (`sameAccount`): the note may write a hashed name the other way than the list
 * does. AND NO LONGER STANDING, AN OLDER NOTE OF IT IS DROPPED TOO (../left-list.ts `forgetKeyStands`), as
 * `forgetSignedOut` is for the other mark: a page that never took the note up has no name to remove, and the next
 * page to start would take the note up and have the vault forget the key that is there now. (What is no account's
 * name is not written, and takes no name out.)
 */
export const markKeyStands = (name: string, stands: boolean) => {
    if (!stands) forgetKeyStands(name);
    else if (!isAccountName(name)) return;
    const device = storedDevice();
    const was = keyStandsIn(device.keyStands);
    const others = was.filter((each) => !sameAccount(each, name));
    const now = stands ? [...others, name] : others;
    if (now.length === was.length && now.every((each, at) => each === was[at])) return;
    const { keyStands: _was, ...rest } = device;
    saveDevice({ ...rest, ...(now.length ? { keyStands: now } : {}) });
};

/**
 * `name` signed out of the dock (true), or was logged in to again with its passkey (false). The record's part: nothing
 * if the account is not on this browser. AND LOGGED IN TO AGAIN, IT IS NO LONGER NOTED AS SIGNED OUT, whatever the
 * record said of it (a page that was open before the sign-out, kept apart from the frame that did it, never took
 * the note up and has no mark to remove): ../left-list.ts `forgetSignedOut` says what an older note would do.
 * NOR IS IT ANY LONGER ONE WHOSE KEY THE VAULT DID NOT SAY IT FORGOT (`markKeyStands`): the key the vault keeps for it
 * now is the one this log-in put there, and a forget asked for after it would sign the account out again.
 */
export const markSignedOut = (name: string, out: boolean) => {
    if (!out) forgetSignedOut(name);
    if (!out) markKeyStands(name, false);
    const device = storedDevice();
    const entry = device.accounts.find((a) => sameAccount(a.name, name));
    if (!entry || !!entry.signedOut === out) return;
    saveDevice(withSignedOut(device, entry.name, out));
};

/** Whether this browser's record marks `name` as signed out of the dock: its passkey is the way back. False where it is not listed. (By the one reading of the mark: device-mark.ts.) */
export const signedOutHere = (name: string): boolean => markedSignedOut(loadDevice().accounts, name);

/** The accounts this browser's record marks as signed out of the dock. */
export const signedOutAccounts = (): string[] =>
    loadDevice()
        .accounts.filter((a) => a.signedOut === true)
        .map((a) => a.name);

/**
 * WHETHER `name` IS IN ON THIS BROWSER: this browser's record has it with a key that is held, AND THE DOCK HAS NOT
 * SIGNED IT OUT (gofractally/psibase#3409). An account the dock signed out stays listed, and its entry may still say
 * `held`: the vault was asked to forget its key and the record of that is the mark, nothing else. IT IS IN AGAIN ONLY
 * BY ITS OWN LOG-IN ON THE SIGN-IN PAGE (its passkey, its secret key typed, or its key file), which writes its entry
 * anew (`rememberOnDevice`). No other road admits it, and none opens on the vault's word.
 *
 * THE ONE RULE OF EVERY DOOR THAT ADMITS AN ACCOUNT BY THE RECORD ALONE: who this browser is signed in as
 * (`signedInAs`), the switching page (switch.ts), and the accounts' own entering (account.ts `enter`). False for a
 * name that is not listed.
 *
 * AND THE DOCK'S WORD IS READ WHERE THIS RECORD COULD NOT BE WRITTEN: THE NOTE OF THE SIGN-OUT (../left-list.ts
 * `notedSignedOut`). The frame that signs an account out may keep its record apart from this one; it notes the
 * account, and a sign-in page marks this record from the note as it starts. Until one starts the record does not know:
 * the switching page, which takes no note up and enters an app by itself, and a sign-in page that was open before the
 * sign-out, would admit the account by it. So an account the note names is not in. The note is read and left: taking
 * it up stays the sign-in page's. The account's own log-in drops it with the mark (`rememberOnDevice`).
 */
export const inHere = (name: string): boolean => loadDevice().accounts.some((a) => a.name === name && a.held !== false && a.signedOut !== true) && !notedSignedOut(name);

/**
 * THIS BROWSER'S ACCOUNTS AS THE CHOOSER DRAWS THEM (account.ts `showChooser`): each entry as the record has it, AND
 * AS ONE SIGNED OUT ALSO WHERE THE NOTE OF ITS SIGN-OUT NAMES IT (../left-list.ts `notedSignedOut`), which is the
 * dock's word where this record could not be written (`inHere`). A row then says what its press does: on a page that
 * takes no note up (one in the dock's frame; one that was open before the sign-out) the row read "Continue as <name>"
 * while its press was the account's log-in. BY THE TWO WORDS OF A SIGN-OUT, the record's mark or the note, and not by
 * whether the account is in: one listed with no key here, of which neither says anything, keeps its own row. Nothing
 * is written, and the note is left.
 */
export const accountsAsDrawn = (): DeviceEntry[] => loadDevice().accounts.map((a) => (a.signedOut !== true && notedSignedOut(a.name) ? { ...a, signedOut: true } : a));

/**
 * Notes which passkey opened `name` here. Nothing if the account is not on this browser.
 * `byKey`: THE VAULT'S WORD of what was just used (passkey.ts `Unlocked.byKey`): no passkey, but the account's secret
 * key typed in one's place, whose id only stands in for a passkey's. The kind is noted with the id (../opened-by.ts):
 * a key marks the account as one that signs in here with its key, and a passkey that opens it later takes the mark
 * away.
 */
export const noteCredential = (name: string, credentialId: string, byKey: boolean) => {
    const device = storedDevice();
    if (!device.accounts.some((a) => a.name === name)) return;
    saveDevice({
        ...device,
        accounts: device.accounts.map((a) => (a.name === name ? openedBy(a, credentialId, byKey) : a)),
    });
};

/**
 * HOW `name` SIGNS IN ON THIS BROWSER, by its record here: with its secret key (`key`), with a passkey this browser
 * knows (`passkey`), or neither is known here (`unknown`: not listed, or listed with nothing noted of what opened it).
 */
export const signsInHere = (name: string): SignsInBy => signsInBy(loadDevice().accounts.find((a) => a.name === name));

/**
 * THE WAY BACK IN TO `name` ON THIS BROWSER, by its record here (../opened-by.ts `WayBack`): ITS KEY FILE where the
 * key this browser keeps for it was brought in from one (`source: "imported"`), whatever id is noted beside it: that
 * key is made by no passkey and by no secret key typed in one's place. For every other account, how it signs in here
 * (`signsInHere`).
 */
export const wayBackHere = (name: string): WayBack => {
    const entry = loadDevice().accounts.find((a) => a.name === name);
    return entry?.source === "imported" ? "key-file" : signsInBy(entry);
};

/**
 * Whether what was just used is what this browser's record says opened `name` here: the same id, of the same kind.
 * For an account that signs in here with its secret key this is "the same key was typed again": the vault gives one
 * key one id (Vault passkey/secret-key.ts).
 */
export const openedHereBy = (name: string, used: { credentialId: string; byKey: boolean }): boolean => {
    const entry = loadDevice().accounts.find((a) => a.name === name);
    return !!entry?.credentialId && entry.credentialId === used.credentialId && (signsInBy(entry) === "key") === used.byKey;
};

/**
 * THE WAY OF A LOG-IN THAT NAMES NO WAY ITSELF ("Log in" with a name typed; "Continue as <name>" where the vault
 * holds no key for the account; an owner action): the account's SECRET KEY, asked for on the vault's page in place of
 * the passkey, where this browser's record says the account signs in here with its key; the passkey for every other
 * account, as ever. A press that does name its way ("Other options", a row of the chooser) says it itself
 * (passkey.ts `chooseOtherWay`). Either way the other one stays a press away on the vault's page.
 *
 * For every other account NOTHING is said of the way (passkey.ts `leaveWayToVault`): the vault's page asks as its own
 * record of the account says, a passkey unless the vault itself was last opened with the key.
 *
 * AND IT ANSWERS THE ACCOUNT'S WAY BACK IN (`wayBackHere`; gofractally/psibase#3409). A LOG-IN reads the answer: for
 * an account whose key was brought in from a key file (`key-file`) it opens the accounts' form for one, with the name
 * filled in, and makes no visit to the vault's page, where such an account would be asked for a passkey it does not
 * have (main.ts `askPasskey`, and the first screen's "Log in"). What is no log-in does not read it and goes to the
 * vault's page as before, with nothing said of the way: an owner action's passkey (main.ts `unlock`), and the page
 * that shows a signing key (manage.ts `exportKey`).
 */
export const chooseWayFor = (name: string): WayBack => {
    if (signsInHere(name) === "key") chooseOtherWay();
    else leaveWayToVault();
    return wayBackHere(name);
};

/**
 * A ROW'S PRESS FOR A PASSKEY, said to the vault's page only where it goes against this browser's record of `name`:
 * the row of an account that signs in here with its key, pressed after the chooser's "Use a passkey". The vault's
 * page then asks for a passkey although its own record says the key (passkey.ts `pressedAgainst`). On the row of any
 * other account a passkey is what is asked anyway, and nothing is said.
 */
export const settleWayFor = (name: string): void => pressedAgainst(signsInHere(name));

/**
 * The same word for a visit to the vault's page that this page makes by an address of its own (its unlock, `do=vault`):
 * `params` with `other=1` where `name` signs in here with its secret key, and as they are for every other account.
 */
export const withWayFor = (name: string, params: Record<string, string>): Record<string, string> => (signsInHere(name) === "key" ? { ...params, other: "1" } : params);

/**
 * WHAT A `step=vault` LINK TO THIS PAGE IS SENT ON TO THE VAULT'S UNLOCK WITH (main.ts `begin`): the account and the
 * way back, as its address has them, and this page's own word of the way (`withWayFor`). NOTHING ELSE OF THE ADDRESS
 * GOES ON: whatever else the vault's unlock reads in its own address is the vault's own pages' to say.
 */
export const vaultStepSentOn = (query: URLSearchParams): Record<string, string> => {
    const to: Record<string, string> = { do: "vault" };
    for (const name of ["account", "return"]) {
        const value = query.get(name);
        if (value) to[name] = value;
    }
    return withWayFor(query.get("account") ?? "", to);
};

/**
 * Notes that the signing key of `name` (the one with this sequence value)
 * was sealed for a terminal at `at` (seconds since 1970), as the vault says
 * it was (passkey.ts `terminalNote`). Nothing if the account is not on this
 * browser.
 */
export const noteTerminal = (name: string, activeSeq: string, at: number) => {
    const device = storedDevice();
    const before = device.accounts.find((a) => a.name === name);
    if (!before) return;
    if (before.terminal?.at === at && before.terminal.activeSeq === activeSeq) return;
    const terminal = { at, activeSeq };
    saveDevice({
        ...device,
        accounts: device.accounts.map((a) => (a.name === name ? { ...a, terminal } : a)),
    });
};

/**
 * The passkey that opened `name` on this browser, if it is known. NOTHING FOR AN ACCOUNT THAT SIGNS IN HERE WITH ITS
 * SECRET KEY: the id its record holds stands in for a passkey's, and a device asked for a passkey of that id has
 * none to offer (gofractally/psibase#3310).
 */
export const credentialFor = (name: string): Uint8Array | undefined => {
    const entry = loadDevice().accounts.find((a) => a.name === name);
    const id = signsInBy(entry) === "passkey" ? entry?.credentialId : undefined;
    try {
        return id ? fromB64Url(id) : undefined;
    } catch {
        return undefined;
    }
};

export const dropFromDevice = (name: string) => {
    const device = storedDevice();
    saveDevice({
        ...device,
        accounts: device.accounts.filter((a) => a.name !== name),
        current: device.current === name ? undefined : device.current,
    });
};

export const clearDevice = () => {
    window.localStorage.removeItem(DEVICE_KEY);
    markByRecord(false);
};

/**
 * What is left of this browser's sign-in data when its chain is replaced
 * by another: that it has a passkey, and the name its holder went by, as a
 * suggestion for the account to create. No accounts.
 */
export const carryPasskey = (name?: string) =>
    saveDevice({ accounts: [], carriedPasskey: true, ...(name ? { pendingName: name } : {}) });

export const dropPendingName = () => {
    const { pendingName: _dropped, pendingMade: _made, ...rest } = storedDevice();
    saveDevice(rest);
};

/**
 * Notes the name a sign-up is for and, if a passkey was made for it just
 * now, which one (see `pendingMade`).
 */
export const notePending = (name: string, madeCredentialId?: string) =>
    saveDevice({ ...storedDevice(), pendingName: name, pendingMade: madeCredentialId });

/**
 * The choice made for `app`: an account this browser can sign in as, "" for
 * a guest, or undefined when the visitor has not chosen yet.
 */
export const choiceFor = (app: string): string | undefined => {
    const device = loadDevice();
    const choice = device.apps?.[app];
    if (choice === undefined || choice === "") return choice;
    const entry = device.accounts.find((a) => a.name === choice);
    return entry && entry.held !== false ? choice : undefined;
};

/**
 * The apps that are entered without asking which account: the dock, the
 * network's own page, and no other. With no account of its own yet, it is
 * entered as the current user: someone signed in on this browser who opens
 * it is not asked who they are. Any other app is entered as an account only
 * after the visitor chose one for it.
 */
const ENTERED_AS_CURRENT_USER: ReadonlySet<string> = new Set([
    // The dock (gofractally/psibase#2444, an experiment): the network's own page, and the one that shows who
    // is signed in for every app it runs. Why the rule is there: an app must not learn of an account the visitor
    // uses elsewhere without the visitor's word. The dock is not an app author's code, so it learns nothing the
    // network's own pages do not already hold.
    DOCK_APP,
]);

/**
 * The account this browser is signed in as: the one last signed in or
 * switched to, if it is still an account this browser holds the key of.
 * Unlike `loadDevice().current` it is never a guess (the first account).
 *
 * NOBODY WHERE THE DOCK SIGNED THAT ACCOUNT OUT (`inHere`; gofractally/psibase#3409): the dock, which is entered
 * as this account while none is chosen for it (`accountFor`), is then entered as nobody, and the sign-in page
 * shows the accounts. Never the next account in the list.
 */
export const signedInAs = (): string | undefined => {
    try {
        const { current } = JSON.parse(
            window.localStorage.getItem(DEVICE_KEY) ?? "{}",
        ) as Partial<DeviceAccounts>;
        return typeof current === "string" && inHere(current)
            ? current
            : undefined;
    } catch {
        return undefined;
    }
};

/**
 * The account `app` is entered as: the one chosen for it, so that an app
 * sees only that account. Different apps may be different accounts, and
 * an app keeps its account until it is switched there
 * (gofractally/psibase#2328): entering another app as somebody else does
 * not change it. The dock, while no account has been chosen for it, is
 * entered as who this browser is signed in as. "" for a guest (logged out
 * of that app), undefined: the visitor is to choose.
 */
export const accountFor = (app: string): string | undefined => {
    const choice = choiceFor(app);
    if (choice !== undefined || !ENTERED_AS_CURRENT_USER.has(app)) return choice;
    return signedInAs();
};

/**
 * The apps this browser's record says are entered as `account`: for the dock's sign-out, which is the person's and
 * leaves each of them (host/sign-out.ts; ../left-list.ts `takeUpLeft`). None for no account.
 */
export const appsEnteredAs = (account: string): string[] => {
    const apps = loadDevice().apps ?? {};
    // (By the account's number, `sameAccount`: the note may spell it the other way than the record does.)
    return Object.keys(apps).filter((app) => sameAccount(apps[app], account));
};

/**
 * The choice made for `app` is recorded: `account`, or that the visitor left it (nothing given).
 *
 * NO ACCOUNT IS RECORDED FOR ONE OF THE NODE'S OWN SERVICES (node-own.ts; gofractally/psibase#3386): no account is
 * entered into one. THAT ONE WAS LEFT IS RECORDED AS FOR ANY APP: a browser that entered one before that was refused
 * has the choice in its record, and leaving it is what takes it out.
 */
export const rememberChoice = (app: string, account: string | undefined) => {
    if (account && nodeOwn(app)) return;
    const device = storedDevice();
    saveDevice({ ...device, apps: { ...device.apps, [app]: account ?? "" } });
};

/** The accounts this browser holds a signing key for. */
export const heldAccounts = (): string[] =>
    loadDevice()
        .accounts.filter((a) => a.held !== false)
        .map((a) => a.name);

/** Keeps what a passkey prompt told us about the passkey and its holder. */
export const notePasskey = (details: {
    userId?: string;
    displayName?: string;
    pendingName?: string;
}) => {
    const device = storedDevice();
    saveDevice({
        ...device,
        userId: details.userId ?? device.userId,
        displayName: details.displayName ?? device.displayName,
        pendingName: details.pendingName ?? device.pendingName,
    });
};

/**
 * What the passkey should carry: the accounts this browser knows of, plus
 * `adding` when an account is about to be created or brought back.
 */
export const notesToWrite = (adding?: string): PasskeyNotes | undefined => {
    const device = loadDevice();
    // Every name is noted with its chain. Without knowing which chain this
    // is, nothing is written: the notes stay as they are, and the node's
    // list records the account instead.
    const chain = window.localStorage.getItem(NETWORK_KEY);
    if (!chain) return undefined;
    const here = [...device.accounts.map((a) => a.name), ...(adding ? [adding] : [])];
    return {
        displayName: device.displayName,
        // What the passkey carries for other chains is written back
        // untouched; a write replaces the whole of the notes.
        accounts: [...here.map((name) => noteFor(name, chain)), ...(device.notedElsewhere ?? [])],
    };
};

/** How the passkey should read in the password manager. */
export const passkeyLabel = (): PasskeyLabel | undefined => {
    const device = loadDevice();
    const first = device.current ?? device.accounts[0]?.name ?? device.pendingName;
    if (!first) return undefined;
    // The account name and nothing else: a password manager offers this
    // text for the username field, so anything added to it (a count of
    // further accounts was, once) gets typed in as if it were a name
    // (gofractally/psibase#2316).
    return { name: first, displayName: device.displayName || first };
};

/**
 * Whether this passkey controls `name` on the chain now, whatever any list
 * says; if it does, the account is brought to this browser. This is the
 * test that decides a sign-in by name: the lists of names a passkey or the
 * node carries are only hints for which names to try.
 */
export const claimByName = async (
    net: Network,
    unlocked: Unlocked,
    name: string,
): Promise<"held" | "not-usable" | "not-ours"> => {
    const found = await keysFor(net, unlocked, name);
    if (!found) return "not-ours";
    const entry = { name, ownerSeq: found.keys.owner.seq, activeSeq: found.keys.active.seq };
    if (found.record.state !== "normal") {
        rememberOnDevice(entry, false, false);
        noteCredential(name, unlocked.credentialId, unlocked.byKey);
        return "not-usable";
    }
    await adoptFromVault("supervisor", unlocked, name, found.keys);
    rememberOnDevice(entry, false);
    // (With which kind of id it is, as the vault said of what was used: a passkey's, or a typed secret key's stand-in.)
    noteCredential(name, unlocked.credentialId, unlocked.byKey);
    // The same use of the passkey opens the account's vault.
    await openVault(unlocked, name);
    return "held";
};

/** An account's two key numbers as the network names them now: its key record's, or those of the keys a passkey derives on it. */
export interface KeysNow {
    owner: { seq: unknown };
    active: { seq: unknown };
}

/**
 * THE ONE MEANING OF "REPLACED" ON THESE PAGES (gofractally/psibase#3369): the two numbers this browser's record has
 * for an account (`made`: the ones the key it holds was derived with) are not the two the account's key record names
 * now (`now`). EITHER number: the signing key is derived from both. Compared as text: they are u64 values written as
 * decimal text, and one that was kept as a number reads as its text.
 *
 * Every place that decides it asks this function: the accounts' check before they are offered (`recheckDevice`), the
 * passkey's list (`syncAccounts`), and the page an app sent the visitor straight back to (`keptKeyReplaced`).
 *
 * It answers for a key that was MADE from the two numbers. Whether an entry's key is such a one is `numbersSpeakFor`,
 * which the accounts' check and the page an app sent the visitor back to ask first.
 */
export const keysReplaced = (made: Pick<ListedAccount, "ownerSeq" | "activeSeq">, now: KeysNow): boolean =>
    String(now.owner.seq) !== String(made.ownerSeq) || String(now.active.seq) !== String(made.activeSeq);

/**
 * WHETHER THIS BROWSER'S TWO NUMBERS SPEAK FOR THE KEY IT KEEPS FOR `entry`. They do where the key was MADE from them:
 * the passkey derives an account's key from both. They do not for a key that was BROUGHT IN (`source: "imported"`, a
 * key pasted from a key file): the entry's numbers are the key record's as they were at the import, and the key is
 * the pasted one whatever the record names since. After a change of the account's owner key it still signs, under
 * numbers that are no longer the record's.
 *
 * AN ACCOUNT OPENED HERE WITH ITS SECRET KEY TYPED IN A PASSKEY'S PLACE (`byKey`, ../opened-by.ts) IS NOT SUCH A ONE:
 * the typed key is the seed a passkey's answer is made into, and the account's keys are made of it and the two
 * numbers exactly as from a passkey (Vault passkey/secret-key.ts). Its numbers speak, and it is told that its keys
 * were replaced as any other is, in the words for its key (once-more.ts `replacedWords`).
 *
 * THE ONE PLACE THAT SAYS SO, asked before `keysReplaced` by the accounts' check (`recheckDevice`) and by the page an
 * app sent the visitor straight back to (`keptKeyReplaced`). Where the numbers do not speak, these pages cannot say
 * "replaced", and do not.
 */
export const numbersSpeakFor = (entry: Pick<DeviceEntry, "source">): boolean => entry.source !== "imported";

/**
 * WHETHER THE KEY THE VAULT KEEPS FOR `account` IS ONE THE ACCOUNT NO LONGER HAS (once-more.ts). The vault's frame
 * says only THAT it keeps a key of the account (`vault`), never which; what this browser's own record (`accounts`)
 * has for the account are the numbers that key was made with, and `now` is the account's key record as read now.
 *
 * True only where all of them speak: the vault keeps a key, this browser's record has the account with a key made
 * from its numbers (`numbersSpeakFor`), the key record was read, and `keysReplaced`. Anything else is not "replaced":
 * the vault keeps nothing or could not be asked, the record has no such account or has it with a key that was
 * brought in, or the network could not say (`now` undefined: the read failed, or there is no key record).
 */
export const keptKeyReplaced = (
    vault: boolean | undefined,
    accounts: readonly Pick<DeviceEntry, "name" | "ownerSeq" | "activeSeq" | "source">[],
    account: string,
    now: KeysNow | undefined,
): boolean => {
    const made = accounts.find((a) => a.name === account);
    return vault === true && !!made && numbersSpeakFor(made) && !!now && keysReplaced(made, now);
};

/**
 * WHETHER A KEY OF THE ACCOUNT IS KEPT ON THIS DEVICE (gofractally/psibase#3411), out of what the vault's frame under
 * the sign-in page says it keeps (`frame`: yes, no, or nothing said).
 *
 * THE FRAME'S YES IS A YES ANYWHERE. ITS NO IS THE DEVICE'S NO ONLY WHERE IT SEES THE VAULT'S OWN STORAGE. In a
 * browser that keeps a framed page's storage apart (`apart`; Safari) the frame speaks for itself alone, and once the
 * browser ended it keeps nothing: its "no" is then every return's, and by it a device signed out from another one was
 * never told so. There this page's own record speaks in the frame's place (`held`: `recordSaysHeld`): an account it
 * has with a key held is kept on the device. Where the record does not hold it, the frame's answer stands.
 *
 * WHAT THIS LOOSENS: there, "kept" can be said of a device whose vault in truth keeps no key of the account any more
 * (its storage was cleared). `keptKeyReplaced` then still says "replaced" only where the record's numbers are no
 * longer the network's, and the sentence it leads to stays true: the keys were replaced, and this browser cannot
 * sign as the account.
 */
export const keyKeptOnDevice = (frame: boolean | undefined, apart: boolean, held: boolean): boolean | undefined => (frame === true || (apart && held) ? true : frame);

/**
 * WHETHER THIS PAGE'S RECORD HOLDS A KEY OF `account`, for `keyKeptOnDevice`: it has the account, not marked as not
 * held, AND NOT AS SIGNED OUT OF. An account the person signed out of the dock as stays listed and still says held
 * (`signedOut`: nothing of the account changed), and the vault has forgotten its key: no kept key.
 */
export const recordSaysHeld = (accounts: readonly Pick<DeviceEntry, "name" | "held" | "signedOut">[], account: string): boolean =>
    accounts.some((a) => a.name === account && a.held !== false && a.signedOut !== true);

/** What `keptKeyOf` is handed of the page. */
export interface KeptKeyDoors {
    /** What the vault's frame under this page says it keeps of the account (passkey.ts `vaultKeepsKey`): yes, no, or nothing said. */
    frameKeeps(account: string): Promise<boolean | undefined>;
    /** The account's key record as the network names it now (`fetchRecord`). */
    keysNow(account: string): Promise<KeysNow | undefined>;
}

/**
 * WHAT IS KEPT HERE FOR `account`, AND WHETHER IT IS A KEY THE ACCOUNT NO LONGER HAS (main.ts `keptKey`).
 * `vault`: the frame's own answer, as it gave it. `replaced`: `keptKeyReplaced`, of what is kept ON THE DEVICE
 * (`keyKeptOnDevice`). `apart`: the frame does not see the vault's own storage; the caller says so only for the rule
 * that asks it of the device (quiet-entry.ts rule 7), and false leaves everything by the frame's answer alone.
 * The account's key record is read only where a key is kept on the device and this browser's record has the
 * account; where it cannot be read, nothing is said of "replaced". A frame that cannot be asked at all is the
 * caller's failure.
 */
export const keptKeyOf = async (account: string, apart: boolean, does: KeptKeyDoors): Promise<{ vault: boolean | undefined; replaced: boolean }> => {
    const vault = await does.frameKeeps(account);
    const accounts = loadDevice().accounts;
    const kept = keyKeptOnDevice(vault, apart, recordSaysHeld(accounts, account));
    const now = kept === true && accounts.some((a) => a.name === account) ? await does.keysNow(account).catch(() => undefined) : undefined;
    return { vault, replaced: keptKeyReplaced(kept, accounts, account, now) };
};

/**
 * Checks the accounts this browser lists against the chain without the
 * passkey: one that is gone is dropped, and one whose keys were replaced
 * since is marked as not held, so it is not offered as a way in.
 */
export const recheckDevice = async (net: Network) => {
    for (const entry of loadDevice().accounts) {
        const record = await fetchRecord(net.siblingOrigin("auth-sig"), entry.name, net.token).catch(
            () => "unknown" as const,
        );
        if (record === "unknown") continue; // Could not ask; leave it.
        if (!record) {
            dropFromDevice(entry.name);
            continue;
        }
        // (A key that was brought in is not made from the entry's numbers: nothing is said of it here. `numbersSpeakFor`.)
        if (!numbersSpeakFor(entry) || entry.held === false) continue;
        if (keysReplaced(entry, record)) {
            rememberOnDevice(
                { name: entry.name, ownerSeq: entry.ownerSeq, activeSeq: entry.activeSeq },
                false,
                false,
            );
        }
    }
};

// ------------------------------------- the record kept up with the key
//
// THE RECORD'S TWO NUMBERS ARE THE ONES THE KEY KEPT HERE WAS MADE WITH, and "replaced" is said where they are no
// longer the network's (`keysReplaced`). So every road that brings this device the account's present key, or changes
// the key from here, leaves the record with the network's numbers (gofractally/psibase#3411). The passkey's own roads
// on these pages did (`claimByName`, `syncAccounts`, the sign-up, the recovery). Two roads did not, and are here.

/**
 * THE KEY KEPT HERE FOR `account` PROVED TO BE ITS PRESENT ONE, by a road that is not this page's own passkey log-in:
 * the record is told. It names the two numbers the network names (`now`), and the key is held.
 *
 * NOTHING where the record has not the account (this is no road onto the list), where its key was brought in from a
 * key file (`numbersSpeakFor`: the numbers say nothing of such a key), where the network did not say, or where the
 * record says so already.
 *
 * THE TWO NUMBERS AND `held`, AND NOTHING ELSE. THE ENTRY IS NOT BUILT ANEW (`rememberOnDevice` builds one, for a
 * log-in by the account's own key, and that drops what the entry said before). Above all THE MARK OF A SIGN-OUT IS
 * KEPT AS IT IS FOUND (`signedOut`): an account the dock signed out is not logged in to again by this write, and
 * who may make this login for such an account is not decided here. What opened the account here, a terminal's note
 * (which names its own key's number, and is read against the network's where it is said) and the entry's place in
 * the list stay too. AND NOBODY IS PUT IN FRONT BY IT: the write starts from the record as it is stored
 * (`storedDevice`), as every writer here does.
 */
export const rememberPresentKey = (account: string, now: KeysNow | undefined): void => {
    const device = storedDevice();
    const before = device.accounts.find((a) => a.name === account);
    if (!before || !now || !numbersSpeakFor(before)) return;
    if (before.held !== false && !keysReplaced(before, now)) return;
    const told = { ...before, ownerSeq: String(now.owner.seq), activeSeq: String(now.active.seq), held: true };
    saveDevice({ ...device, accounts: device.accounts.map((entry) => (entry === before ? told : entry)) });
};

/** What `loginProvingKey` is handed of the page. */
export interface OwedLogin {
    /** The account's key record as the network names it now (`fetchRecord`). */
    keysNow(account: string): Promise<KeysNow | undefined>;
    /** The token host:auth keeps for the app and the account at this moment (`tokenFor`). Nothing: none is kept. */
    keptToken(): Promise<string | undefined>;
    /** The app's login is made as the account (`loginFor`): signed by the key the vault's frame under this page keeps, WHERE NO TOKEN IS KEPT FOR IT. */
    login(): Promise<void>;
}

/**
 * THE LOGIN THAT WAS OWED IS MADE (main.ts `resumeHandOver`; gofractally/psibase#3252), AND THE RECORD IS TOLD WHAT IT
 * PROVED (gofractally/psibase#3418). FOR THAT LOGIN ALONE: no other login is to be handed to this function.
 *
 * The vault's own page derived the account's key with its passkey and handed it to the vault's frame under this page;
 * no passkey was used on this page, so nothing here wrote the record. It kept the numbers from before: after a key
 * change on another device, the numbers of a key this device no longer holds. The accounts' check then marked the
 * account as not held (`recheckDevice`), and the screen for replaced keys was shown on a device that holds the present
 * key.
 *
 * A LOGIN THE NETWORK TOOK, SIGNED BY THE KEY KEPT HERE, PROVES THAT KEY IS THE ACCOUNT'S PRESENT ONE: it is signed
 * for the key the network names, and the node checks the signature. So the two numbers are read BEFORE the login is
 * made (a key change after it is then not taken for the key that signed), and written only AFTER it was made.
 *
 * NOT EVERY LOGIN IS SIGNED. host:login makes one from the token host:auth keeps for the app and the account wherever
 * the node still takes it, and then NO KEY SIGNS (Host plugin login/src/kept_token.rs `login`, lines 88 to 99). A LOGIN
 * MADE FROM A KEPT TOKEN PROVES NOTHING OF THE KEY IN THE FRAME. The owed login is signed anew, by three things read
 * (the lines are this commit's):
 * - It is owed only where the first try failed for want of the key (enter.ts `owesLogin`). Those words are said in one
 *   place, where the vault answers a request to sign with "no key" (supervisor.ts `sign`), and a login comes there
 *   only by its one signature (Transact plugin query-auth/src/lib.rs 134-135; AuthSig plugin src/lib.rs 109-124; Host
 *   plugin crypto/src/lib.rs 91-98). Both ways `loginFor` has into host:login go by that one rule (login/src/adopt.rs
 *   79-106; adopt-tries.ts `loggingIn`).
 * - The rule signs only where no kept token was taken: none was kept, or the node refused the one kept, and host:auth
 *   then dropped its row (auth/src/cookie.rs `set_session`, 131-136; auth/src/lib.rs 103-105). So the first try left
 *   NO token kept.
 * - That row has one writer, a login the node took (cookie.rs 127-130), which the host's own plugins alone may ask
 *   for (auth/src/lib.rs 141-144) and host:login alone does (login/src/session.rs 31-33).
 * So when the visitor is back the row is empty still and the login is signed by the key that was just placed, UNLESS
 * ANOTHER DOCUMENT that shares this host's storage (another tab on these pages) logged the same account in to the same
 * app meanwhile.
 *
 * THEREFORE THE RULE: the token kept is asked for LAST, just before the login (`keptToken`), and THE RECORD IS TOLD
 * ONLY WHERE NONE WAS KEPT. Where one was kept, or it could not be asked for, the login is made all the same and the
 * record stands: nothing proves that a key signed. (One that was kept and is then refused is signed anew as well; the
 * page cannot tell the two apart, and keeps to the safe side.)
 *
 * NOT CLOSED, AND NOT BY CONSTRUCTION: a token another document keeps between this page's read and the plugin's own
 * read is still taken for none. That is one call wide, where it was as wide as the visit to the vault's own page.
 * Closing it whole needs host:login to say how it logged in, which it does not (not built).
 * WHAT IT WOULD COST A PERSON, and only where the key the vault's page handed over is besides not the account's
 * present one: the record says the key is held when it is not. Nothing says "replaced"; the next thing they sign
 * fails for want of the key, and the account's passkey puts it right.
 *
 * A login that fails proves nothing: its failure is the caller's and the record stands. A network that does not say
 * its numbers stops no login, and the record stands. (No later login tells it: the ones that follow are signed by the
 * key now kept, or made from the token this one left, and none of them is owed.)
 */
export const loginProvingKey = async (account: string, does: OwedLogin): Promise<void> => {
    const now = await does.keysNow(account).catch(() => undefined);
    const noneKept = await does.keptToken().then(
        (token) => token === undefined,
        () => false,
    );
    await does.login();
    if (noneKept) rememberPresentKey(account, now);
};

/** What `replaceKeyHere` is handed of the page. */
export interface KeyChange {
    /** The network takes the new key: over once the transaction is in a block. */
    push(): Promise<unknown>;
    /** Queries can trail the transaction by a block: the wait before the vault's frame is asked. */
    settled(): Promise<unknown>;
    /** The vault's frame under this page takes the new key (`adoptFromVault`). */
    adopt(): Promise<unknown>;
}

/**
 * THE ACCOUNT'S SIGNING KEY IS REPLACED FROM THIS BROWSER (manage.ts `rotateActive`, "Sign out other devices").
 * `entry`: the account with the numbers of the new key.
 *
 * THE RECORD IS TOLD AS SOON AS THE NETWORK TOOK THE NEW KEY, before the wait and before the vault's frame takes the
 * key. It was told last: a tab that was put away in the wait, or a frame that did not take the key, left the network
 * with the new key and the record with the old numbers, and these pages then said the keys were replaced ON ANOTHER
 * DEVICE of a change made on this one.
 * WHERE THE FRAME THEN DOES NOT TAKE THE KEY the failure is the caller's, and the record names the network's numbers
 * with the key from before still in the frame. A login as the account then fails for want of the key and nothing
 * says "replaced": the pressed road asks for the account's passkey, which derives the present key and has the frame
 * take it (`claimByName`). The same remedy as that sentence's, without the sentence.
 * Where the network does not take the new key, nothing is written.
 */
export const replaceKeyHere = async (entry: ListedAccount, does: KeyChange): Promise<void> => {
    await does.push();
    rememberOnDevice(entry, false);
    await does.settled();
    await does.adopt();
};

/** Brings the password manager's label up to date, where the browser can. */
export const refreshPasskeyLabel = async () => {
    const device = loadDevice();
    const label = passkeyLabel();
    if (device.userId && label) await relabelPasskey(device.userId, label);
};

// ------------------------------------------------------------ plugins

type Call = { service: string; plugin: string; intf: string; method: string; params: unknown[] };

export const callPlugin = async (call: Call, returnPath = "/"): Promise<unknown> => {
    const { getSupervisor } = await import("@psibase/common-lib");
    // This page says what it is doing itself: the strip common-lib would
    // draw over it is turned off.
    return getSupervisor({ progress: false }).functionCall(call, { enabled: false, returnPath });
};

const loginAdmin = (method: string, ...params: unknown[]): Call => ({
    service: "host",
    plugin: "login",
    intf: "admin",
    method,
    params,
});

/**
 * THE FORGETS THIS PAGE ASKS OF THE VAULT FOR AN ACCOUNT, AND WHAT WAITS FOR THEM (key-stands.ts; gofractally/
 * psibase#3400): ONE for the document, so that a key stored through either door below waits for a forget of that
 * account asked anywhere on the page (the start's own retry, "Try again", "Sign out of this browser"), and names the
 * account no longer once it is stored.
 */
export const keyForgets = forgets({
    forget: (account) => forgetVaultKey(account),
    unmark: (account) => markKeyStands(account, false),
    warn: (...said) => console.warn(...said),
});

/**
 * Signs an account in to `app` with a key the visitor brought as a key
 * file (imported-key.ts). The key is theirs and was pasted into this page;
 * the vault keeps it from then on and signs with it.
 *
 * THE VAULT IS HANDED THE KEY WITH THE ACCOUNT'S NAME FIRST, AND THE PLUGINS ARE TOLD AFTER (adopt-tries.ts `bringing`;
 * gofractally/psibase#3409). `host:crypto` hands the vault the same key once the plugins have checked the name and
 * the key, and names nobody: kept by that alone, the key was nobody's to the vault, and stayed when the account was
 * signed out of this browser. Where the plugins refuse the account, the vault takes the name off again.
 *
 * ONE OF THE TWO DOORS BY WHICH THESE PAGES STORE AN ACCOUNT'S KEY (`keyForgets.storing`; gofractally/psibase#3400):
 * begun only once no forget of the account asked on this page is on its way; stored, the account is no longer named
 * as one whose key the vault did not say it forgot. A store that fails leaves the name.
 */
export const adoptFor = (app: string, account: string, activePem: string) =>
    keyForgets.storing(account, () =>
        bringing({
            keep: () => keepBroughtInVault(account, activePem),
            adopt: () => adopting(() => callPlugin(loginAdmin("adoptAccountFor", app, account, activePem)), true),
            drop: (publicKey) => dropBroughtInVault(account, publicKey),
            warn: (e) => console.warn(`sign-in: the vault did not take ${account}'s name off the key the plugins refused:`, e),
        }),
    );

/**
 * Signs an account in to `app` with its passkey. The vault derives the
 * account's active key and keeps it in its own key store (passkey.ts
 * `adoptInVault`); the plugins are told the account is to be used here,
 * and sign its login with that key, in the vault.
 *
 * THE OTHER DOOR (`keyForgets.storing`, as `adoptFor`): a log-in with the passkey, a recovery, a new account, the
 * passkey's list and a signing key replaced all store here.
 */
export const adoptFromVault = (
    app: string,
    unlocked: Unlocked,
    account: string,
    keys: Pick<AccountKeys, "owner" | "active">,
): Promise<void> =>
    keyForgets.storing(account, async () => {
        await adoptInVault(unlocked, account, keys.owner.seq, keys.active.seq);
        await adopting(() => callPlugin(loginAdmin("adoptVaultAccountFor", app, account)), true);
    });

/**
 * Logs an account in to `app`. One this browser lists that the plugins here have not met is told to them on the
 * way, and where the vault's frame here holds no key for it that is the answer at once (adopt-tries.ts `loggingIn`):
 * a round nobody pressed for goes on to the vault's own page, a pressed one asks for the passkey.
 *
 * THE LOG-IN MADE, THE NOTE THAT THE APP WAS LEFT IS DROPPED (../left-list.ts `forgetLeft`; gofractally/psibase#3409).
 * That note stands until the app's session was ended, which may be a later page's doing, and this log-in is newer
 * than it: the next sign-in page would take the app up, leave it in the record and end the session just made, a
 * log-out nobody asked for. A log-in that was not made drops nothing.
 */
export const loginFor = async (app: string, account: string) => {
    const made = await loggingIn({
        login: () => callPlugin(loginAdmin("loginFor", app, account)),
        adopt: () => callPlugin(loginAdmin("adoptVaultAccountFor", app, account)),
    });
    forgetLeft(app);
    return made;
};
/**
 * The session `account` has for `app` on this browser, as `loginFor` left
 * it (host:auth keeps it, and gives it to the supervisor's own pages and
 * to no app): for the switching page, which posts it to the app's host.
 */
export const tokenFor = async (app: string, account: string): Promise<string | undefined> => {
    const token = await callPlugin({ service: "host", plugin: "auth", intf: "api", method: "getActiveQueryToken", params: [app, account] });
    return typeof token === "string" && token ? token : undefined;
};
/** The accounts `app` has been entered as on this browser. */
export const connectedAccounts = async (app: string): Promise<string[]> => {
    const list = await callPlugin(loginAdmin("getConnectedAccounts", app));
    return Array.isArray(list) ? list.filter((a): a is string => typeof a === "string") : [];
};
export const logoutFor = (app: string) =>
    callPlugin(loginAdmin("logoutFor", app));
/**
 * Who this page's key store has `app` entered as; nobody: undefined. READ FROM THE KEY STORE'S OWN RECORD of that app
 * (what host:accounts `get-current-user` answers for it), without the plugins (host/session-reader.ts): a page that
 * starts does not load them to hear that nobody is. Rejects where the record gives no answer, which is not "nobody".
 */
export const enteredAppAs = async (app: string): Promise<string | undefined> => {
    const [{ readSession }, { browserEnv }] = await Promise.all([import("../host/session-reader"), import("../host/token-reader")]);
    // (Asked of the node itself, never out of the browser's cache: the record is read under what this says.)
    const read = await readSession(app, await askChainId(), browserEnv());
    if (!read.ok) throw new Error(`who ${app === SUPERVISOR_APP ? "this host" : `the app ${app}`} is entered as could not be read: ${read.why}`);
    return read.session.user ?? undefined;
};
/**
 * Who this page's key store has THIS HOST entered as (the supervisor's own: the account a page here brought to the
 * browser last, `adoptFromVault("supervisor", ...)`); nobody: undefined. Rejects as `enteredAppAs` does.
 */
export const enteredHereAs = (): Promise<string | undefined> => enteredAppAs(SUPERVISOR_APP);
export const forgetAccount = (account: string) =>
    callPlugin(loginAdmin("forgetAccount", account));
/**
 * What "Remove from this browser" and "Sign out of this browser" ask of this browser (remove-here.ts): the plugins
 * forget the account; where they did not, they are asked where a sign-in of it is still kept; and only an account
 * that was forgotten leaves this browser's list.
 */
export const removeDoors: RemoveDoors = {
    forget: forgetAccount,
    // (This host's own beside the apps of the record: a page here brought the account to this browser as it.)
    entered: (account) => [...appsEnteredAs(account), SUPERVISOR_APP],
    kept: tokenFor,
    drop: dropFromDevice,
    warn: (...said) => console.warn(...said),
};

// ----------------------------------------------------- chain records

export interface ChainKey {
    /** The key: a key of the record, as the hex of its DER bytes. */
    key: string;
    seq: bigint;
    /**
     * What the record answered beside the key for the checker the chain holds with it, AS IT CAME: the hash of
     * that checker's code. A claim's verifier is made of it in one place, ../stored-checker.ts; nothing here
     * reads it.
     */
    checker?: unknown;
}

export interface ChainRecord {
    account: string;
    owner: ChainKey;
    active: ChainKey;
    partner?: string;
    state: "normal" | "paused" | "frozen";
    stateUntil?: Date;
    pauseSeconds: number;
    freezeSeconds: number;
    pending?: {
        kind: "ownerKeys" | "partner" | "delays";
        owner?: ChainKey;
        partner?: string;
        pauseSeconds?: number;
        freezeSeconds?: number;
    };
    /** The recovery requests that wait, by their ids: these pages say how many there are and nothing of them. */
    recoveryRequests: { id: number }[];
}

// THE RECORD IS READ FROM THE SERVICE'S PACKED ANSWER (the Vault page's auth-record.ts: a prepared query, where
// `checker` is bytes and a key its DER bytes), and so are the recovery requests that wait, which are no member of the
// record: a second prepared query beside it (../auth-requests.ts), by their ids alone. Nothing is asked of the
// service as text.

// A public key however the node writes it (PEM or hex DER), as the hex of
// its compressed point, so that two spellings of one key compare equal.
const pointOf = (key: string): string => {
    const der = key.includes("BEGIN")
        ? Uint8Array.from(
              atob(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, "")),
              (c) => c.charCodeAt(0),
          )
        : hexToBytes(key);
    // The point is the tail of the SubjectPublicKeyInfo: 33 bytes
    // compressed, 65 uncompressed.
    const tail = der.length >= 65 + 23 ? der.subarray(-65) : der.subarray(-33);
    // Either curve: the same bytes are normalised the same way on both
    // sides of a comparison.
    for (const curve of [secp256k1, p256]) {
        try {
            return curve.ProjectivePoint.fromHex(bytesToHex(tail)).toHex(true);
        } catch {
            // Not a point of this curve.
        }
    }
    return bytesToHex(der);
};

export const sameKey = (a: string, b: string) => pointOf(a) === pointOf(b);

/** A key of the record: its DER bytes as hex, and beside it what the record answered for its checker, as it came. */
const chainKey = (raw: RecordKey): ChainKey => ({ key: bytesToHex(raw.key), seq: raw.seq, checker: raw.checker });
const nameOf = (account: { value: bigint } | null): string | undefined => (account && account.value !== 0n ? accountName(account.value) : undefined);

/**
 * The record as these pages use it, from the service's packed answer (a time is seconds) and the requests that wait.
 * (The requests are always given: a record whose requests were not read is not a record with none.)
 */
export const toRecord = (raw: AuthRecord, recoveryRequests: ChainRecord["recoveryRequests"]): ChainRecord => ({
    account: accountName(raw.account.value),
    owner: chainKey(raw.owner),
    active: chainKey(raw.active),
    partner: nameOf(raw.partner),
    state: String(raw.state) as ChainRecord["state"],
    stateUntil: raw.stateUntil === null ? undefined : new Date(Number(raw.stateUntil) * 1000),
    pauseSeconds: raw.pauseSeconds,
    freezeSeconds: raw.freezeSeconds,
    pending: raw.pending
        ? {
              kind: raw.pending.kind as NonNullable<ChainRecord["pending"]>["kind"],
              owner: raw.pending.owner ? chainKey(raw.pending.owner) : undefined,
              partner: nameOf(raw.pending.partner),
              pauseSeconds: raw.pending.pauseSeconds ?? undefined,
              freezeSeconds: raw.pending.freezeSeconds ?? undefined,
          }
        : undefined,
    recoveryRequests,
});

/**
 * The account's record as of the current block, or nothing if there is no such key-controlled account. Two
 * questions, asked together, each a prepared query at the service's `/pql`: the record, and the recovery requests
 * that wait. A question the node did not answer, or answered with what is no answer, throws: that is never "no
 * account", and never "no request waits".
 */
export const fetchRecord = async (
    authOrigin: string,
    name: string,
    token?: string,
): Promise<ChainRecord | undefined> => {
    const who: Record<string, string> = token ? { Authorization: `Bearer ${token}` } : {};
    /** One prepared question, asked: the bytes of the service's answer. */
    const asked = async (request: Uint8Array): Promise<Uint8Array> => {
        const res = await fetch(`${authOrigin}${RECORD_PATH}`, { method: "POST", headers: { "Content-Type": RECORD_TYPE, ...who }, body: request as BodyInit });
        if (!res.ok) throw new Error("Could not read the account.");
        return new Uint8Array(await res.arrayBuffer());
    };
    const [record, requests] = await Promise.all([asked(recordRequest(name)).then(recordOf), asked(requestsRequest(name)).then(requestsOf)]);
    if (!record) return undefined;
    // (The two were answered apart. A record whose requests were answered "no record" is not a record with none.)
    if (requests === null) throw new Error("Could not read the account.");
    return toRecord(record, requests);
};

/**
 * Which of `names` are accounts at all, whatever controls them, in the order asked (`Accounts::getAccounts`): ONE
 * prepared query at the accounts service's `/pql` (../queries/accounts/auth-services.graphql), answered for each name
 * in its place, and with nothing in the place of a name that is no account's. What is not the service's answer to
 * THESE names is an error (the node did not answer, the service refused, the query was prepared for other
 * definitions, a field failed, the bytes are no answer, or the list has another length than was asked): "no such
 * account" is never said on a failed read.
 */
export const accountsExist = async (accountsOrigin: string, names: string[], token?: string): Promise<boolean[]> => {
    // (A name is text; this query takes each as its bytes.)
    const text = new TextEncoder();
    const res = await fetch(`${accountsOrigin}${RECORD_PATH}`, {
        method: "POST",
        headers: { "Content-Type": RECORD_TYPE, ...(token ? { Authorization: `Bearer ${token}` } : {}) },
        body: authServicesQuery.request({ accountNames: names.map((name) => text.encode(name)) }) as BodyInit,
        cache: "no-store",
    });
    if (!res.ok) throw new Error("Could not read the account.");
    const answer = new Uint8Array(await res.arrayBuffer());
    const listed = (() => {
        try {
            const read = authServicesQuery.read(answer);
            return read.kind === "data" && read.data !== null && read.errors.length === 0 ? read.data.getAccounts : undefined;
        } catch {
            return undefined;
        }
    })();
    if (!listed || listed.length !== names.length) throw new Error("Could not read the account.");
    return listed.map((one) => one !== null);
};

/** Whether `name` is an account at all, whatever controls it: `accountsExist`, asked for the one name. */
export const accountExists = async (accountsOrigin: string, name: string, token?: string): Promise<boolean> => (await accountsExist(accountsOrigin, [name], token))[0];

// ------------------------------------------------- passkey -> accounts

export interface Network {
    siblingOrigin: (service: string) => string;
    /** The guest session token, for requests the node wants identified. */
    token: string;
}

export const listStore = (net: Network, unlocked: Unlocked): ListStore => ({
    origin: net.siblingOrigin("x-signup"),
    unlocked,
    token: net.token,
});

/**
 * The keys of `name` under this passkey, derived with the sequence values the
 * chain holds, or nothing if the account's owner key is not one this passkey
 * produces (it belongs to another passkey, or does not exist).
 */
export const keysFor = async (
    net: Network,
    unlocked: Unlocked,
    name: string,
): Promise<{ keys: AccountKeys; record: ChainRecord; ownsIt: boolean } | undefined> => {
    const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token);
    if (!record) return undefined;
    const keys = await accountKeys(unlocked, name, record.owner.seq, record.active.seq);
    if (sameKey(keys.owner.key, record.owner.key)) {
        return { keys, record, ownsIt: true };
    }
    // The owner key is someone else's (a key file kept offline, say), but
    // the account's signing key is this passkey's: its owner gave this
    // passkey the right to sign, and nothing more.
    if (sameKey(keys.active.key, record.active.key)) {
        return { keys, record, ownsIt: false };
    }
    return undefined;
};

/**
 * The signing key this passkey would hold for `name` if the account's owner
 * installed it: the next unused sequence value, under the owner sequence
 * the chain has.
 */
export const signingKeyOffer = async (
    net: Network,
    unlocked: Unlocked,
    name: string,
): Promise<{ key: string; seq: string } | undefined> => {
    const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token);
    if (!record) return undefined;
    const seq = record.active.seq + 1n;
    return (await accountKeys(unlocked, name, record.owner.seq, seq)).active;
};

/**
 * Makes sure the account will be found from the passkey alone. The passkey
 * itself is the first place (it was written in the prompt that `unlocked`
 * came from, if the passkey can carry notes); the node's encrypted list is
 * used when it is not.
 */
export const recordAccount = async (
    net: Network,
    unlocked: Unlocked,
    entry: ListedAccount,
) => {
    if (unlocked.notesWritten) return;
    await updateList(listStore(net, unlocked), (accounts) =>
        withAccount(accounts, entry),
    );
};

/**
 * Brings this browser up to date with the passkey's account list: every
 * listed account whose key this browser does not hold yet has its active key
 * derived and put in the supervisor's key store. Returns the names usable
 * here afterwards.
 */
export const syncAccounts = async (
    net: Network,
    unlocked: Unlocked,
): Promise<string[]> => {
    // Names come from the passkey's own notes and from the node's list.
    // Both are asked: an account made without a passkey prompt is in the
    // list only, and one made where the node could not be reached is in the
    // notes only. Neither is believed: each name is offered only if this
    // passkey derives its key on the chain now (`keysFor`). Sequence values
    // always come from the chain.
    const noted = notesOnChain(unlocked.notes, unlocked.chainId);
    const carried = noted.names;
    if (unlocked.notes) saveDevice({ ...storedDevice(), notedElsewhere: noted.elsewhere });
    const listed = await fetchList(listStore(net, unlocked))
        .then((list) => list.accounts.map((a) => a.name))
        .catch(() => [] as string[]);
    const names = [...new Set([...carried, ...listed])];
    notePasskey({ userId: unlocked.userId, displayName: unlocked.notes?.displayName });
    const device = loadDevice();
    for (const entry of names.map((name) => ({ name }))) {
        const found = await keysFor(net, unlocked, entry.name).catch(() => undefined);
        if (!found) continue; // No longer this passkey's account.
        const here = device.accounts.find((a) => a.name === entry.name);
        const upToDate = here && here.held !== false && !keysReplaced(here, found.keys);
        if (!upToDate) {
            if (found.record.state !== "normal") {
                // A paused or frozen account cannot sign in; keep its name
                // so it can be managed.
                rememberOnDevice(
                    { name: entry.name, ownerSeq: found.keys.owner.seq, activeSeq: found.keys.active.seq },
                    false,
                    false,
                );
                continue;
            }
            // Signed in to the supervisor only: no app learns of an account
            // until the visitor chooses it for that app.
            await adoptFromVault("supervisor", unlocked, entry.name, found.keys);
            rememberOnDevice(
                { name: entry.name, ownerSeq: found.keys.owner.seq, activeSeq: found.keys.active.seq },
                false,
            );
        }
    }
    // An account this browser remembers that is no longer on the network (or
    // is no longer this passkey's) is dropped, so it is not offered.
    for (const entry of loadDevice().accounts) {
        if (entry.source === "imported") {
            // Its key is not the passkey's; it stays for as long as the
            // account exists.
            const record = await fetchRecord(
                net.siblingOrigin("auth-sig"),
                entry.name,
                net.token,
            ).catch(() => "unknown" as const);
            if (!record) dropFromDevice(entry.name);
            continue;
        }
        const still = await keysFor(net, unlocked, entry.name).catch(() => "unknown" as const);
        if (still === "unknown") continue; // Could not ask; leave it.
        if (!still) dropFromDevice(entry.name);
    }
    return loadDevice().accounts.map((a) => a.name);
};
