// The account's passkey, as Supervisor's sign-in page uses it (gofractally/
// psibase#2334, section 8).
//
// The passkey is the vault's: it is made for the vault's host, and its
// secret, the root made from it, the guest key and an account's owner key
// exist only on the vault's origin. This page never has them. It has a
// HANDLE for what a passkey unlocked, and asks the vault, by that handle,
// for public keys, for signatures, and for the vault to be opened (the
// requests are in Vault passkey/wire.ts).
//
// A passkey is used in the vault's frame where the browser lets a frame use
// one, and otherwise on the vault's own page, which the visitor is sent to
// and comes back from with the handle (`resume`). A passkey is always MADE
// on the vault's page: browsers want the visitor's own click for that.
//
// No private key made from a passkey comes to this origin. The account's
// active key, which signs its transactions, is kept in the vault's key
// store, where the plugins have it sign (`adoptInVault`).
import { siblingUrl } from "@psibase/common-lib";

import {
    type PasskeyLabel,
    type PasskeyNotes,
    accountOfUserId,
    fromB64Url,
    noteFor,
    notesOnChain,
    toB64Url,
} from "../../../../Vault/ui/src/passkey/labels";
import {
    type Adopted,
    type Capabilities,
    type Described,
    type KeySpec,
    type ListedAccount,
    PASSKEY_PAGE,
    type PasskeyOp,
    type TerminalNote,
} from "../../../../Vault/ui/src/passkey/wire";
import { notesOf } from "../host/signed-log";
import { forgetAskerLeft } from "../left-list";
import type { SignsInBy } from "../opened-by";
import { shareVaultFrame, vaultRequest, warmVault } from "../vault-client";
import { bytesToHex, hexToBytes } from "./key-format";
import { leave, topAddress } from "./in-dock";
import { personChoseBy } from "./person-chose";
import { noteMark } from "./quiet-entry";

export {
    type PasskeyLabel,
    type PasskeyNotes,
    accountOfUserId,
    fromB64Url,
    noteFor,
    notesOnChain,
    toB64Url,
};

// The supervisor this page frames (for the plugins it calls) asks the vault
// through this page's frame of it: one frame for the page, not two.
shareVaultFrame();

/**
 * A log-in is under way on this page (the visitor is back from the vault's
 * page with a passkey used): the vault's frame, which it is certain to
 * need for what the passkey unlocked and for the login's signature, is
 * started now, alongside the rest, instead of when it is first asked for.
 */
export const warmForLogIn = (): void => warmVault();

/**
 * A new account exists and the passkey's session is the browser's: the
 * account is about to be logged in through the plugins, and the supervisor
 * and the plugins it will call are started alongside what comes before
 * that. Only there. The supervisor asks the network as whoever is signed
 * in, and sends the visitor to sign in when nobody is: at a log-in the
 * session is not kept until the passkey is known to be the account's, so
 * nothing is started before that.
 */
export const warmSupervisor = (): void => {
    void import("@psibase/common-lib").then(({ getSupervisor }) =>
        // (This page says what it is doing itself: no strip.)
        getSupervisor({ progress: false })
            .preLoadPlugins([
                { service: "host", plugin: "login" },
                { service: "auth-sig", plugin: "plugin" },
                { service: "transact", plugin: "plugin" },
            ])
            .catch(() => undefined),
    );
};

/**
 * Whether the vault sealed this account's signing key for a terminal (on
 * its own page, Vault cli-login/page.ts), when, and which key it was by its
 * public key. Nothing if it did not, or the vault could not be asked.
 */
export const terminalNote = (account: string): Promise<TerminalNote> =>
    ask<TerminalNote>({ op: "pk/terminal", account }).catch(() => ({}));

/**
 * Whether the vault's frame in this page keeps a signing key for the account
 * THAT STILL STANDS: one kept since the account last left this browser, by
 * the account's epoch as the frame reads it now (Vault ui keystore.ts
 * `keepsAccountKey`). A key from before that signs nothing, and is not said
 * to be kept. (When a transaction found no key the network takes and the
 * vault does keep one, the one it keeps is from before the account's key was
 * replaced.) Undefined if the vault could not be asked.
 */
export const vaultKeepsKey = (account: string): Promise<boolean | undefined> =>
    ask<{ kept?: boolean }>({ op: "pk/keeps-account-key", account }).then(
        (answer) => answer.kept === true,
        () => undefined,
    );

/**
 * The account is signed out of this browser: the vault forgets the signing
 * key it kept for it, whichever key that is (the plugins can only name the
 * key the chain has now, and the one kept may be older).
 * REJECTS WHERE THE VAULT DID NOT FORGET IT: it refused, or gave no answer within its bound (../vault-client.ts).
 * The sign-out then says that the key is still in this browser (remove-here.ts). Once this was a warning to the
 * console, and the page went on to its signed-out screen.
 */
export const forgetVaultKey = (account: string): Promise<void> => ask<unknown>({ op: "pk/forget-account", account }).then(() => undefined);

/**
 * A KEY THE PERSON BROUGHT AS A KEY FILE IS HANDED TO THE VAULT WITH THE NAME OF THE ACCOUNT IT IS FOR
 * (gofractally/psibase#3409; Vault ui passkey/ops.ts `pk/keep-brought`): the vault keeps it under that name, so that
 * it goes when the account is signed out of this browser. The plugins hand the vault the same key afterwards and name
 * nobody; kept by them alone, no sign-out reached it. The name the vault keeps the key under, as it answers it.
 * REJECTS, IN THE VAULT'S OWN WORDS, where the vault did not keep it (the browser does not keep what the vault has to
 * remember about the account; the frame gave no answer): the plugins are then not told (adopt-tries.ts `bringing`).
 */
export const keepBroughtInVault = (account: string, privateKey: string): Promise<string> =>
    ask<{ publicKey?: unknown }>({ op: "pk/keep-brought", account, privateKey }).then((answer) => {
        if (typeof answer.publicKey !== "string") throw new Error("The vault did not say which key it kept.");
        return answer.publicKey;
    });

/** The plugins refused the account that key was brought in for: the vault takes the account's name off it again, and deletes a key that then names nobody (`pk/drop-brought`). */
export const dropBroughtInVault = (account: string, publicKey: string): Promise<void> => ask<unknown>({ op: "pk/drop-brought", account, publicKey }).then(() => undefined);

/**
 * Whether the vault's frame in this page sees the vault's own storage, BY THE FRAME'S OWN WORD (`pk/place`, Vault ui
 * passkey/ops.ts). `false`, kept apart, ONLY WHERE THE FRAME ANSWERS AND DOES NOT SAY "shared": the visitor then goes
 * through the vault's own page on the way into an app (main.ts `submitSession`).
 * WHERE THE FRAME CANNOT BE ASKED IT IS TAKEN FOR SHARED, the ordinary road: it did not load or answer within its bound
 * (../vault-client.ts answers "unavailable" then), or it refused (this page is itself in a frame, where the vault
 * answers no `pk/` request: Vault ui frame.ts). So a frame that was only slow sends nobody to the vault's own page for
 * nothing, and "this browser keeps apps from seeing it" is said only on the frame's word (key-again.ts `refreshed`).
 * What that costs where storage IS kept apart and the frame gave no answer: that round places no keys for the app's
 * pages. (vault-shares-storage.test.ts.)
 */
export const vaultSharesStorage = (): Promise<boolean> =>
    ask<{ shared?: boolean }>({ op: "pk/place" }).then(
        (answer) => answer.shared === true,
        () => true,
    );

/**
 * Whether the vault's frame in `app`'s entering page has left its one-time key with the node (gofractally/
 * psibase#2390): asked of the vault's frame here, which reads the vault's own slot. False where it cannot be asked.
 */
export const vaultHoldsRequestFor = (app: string): Promise<boolean> =>
    ask<{ waits?: boolean }>({ op: "pk/otk-waits", app }).then(
        (said) => said.waits === true,
        () => false,
    );

/**
 * The visitor CHOSE `account` for `app` on this page, just now: the vault's own page takes it as the visitor's choice
 * and does not ask again (gofractally/psibase#2334, section 2a). NOT EXPORTED: the page says a choice by `personChose`
 * below and by nothing else, so that no place of a choice can tell the vault and leave the rest of the door out.
 */
const tellVaultChosen = (app: string, account: string): Promise<void> =>
    ask<unknown>({ op: "pk/chosen", app, account }).then(
        () => undefined,
        (e) => console.warn("The vault was not told of the choice:", e),
    );

/**
 * THE PERSON CHOSE `account` FOR `app` ON THIS PAGE, just now, by their own doing: a log-in they pressed for, an
 * account they made, recovered or brought in, a row they pressed. Only ever called from such a doing. THE PAGE'S ONE
 * DOOR FOR IT (./person-chose.ts, which says why; gofractally/psibase#3452): the standing note that the dock was left
 * is dropped where the rule says so (../left-list.ts `forgetAskerLeft`; ../host/entered-as.ts `askerEnteredByPerson`),
 * at once, and then the vault's own page is told. `quiet`: whether the round is a quiet one, as the page reads it
 * (main.ts `isQuiet`): asked when the door is passed.
 */
export const personChose = (app: string, account: string, quiet: () => boolean): Promise<void> => personChoseBy({ drop: forgetAskerLeft, tell: tellVaultChosen, quiet })(app, account);

/**
 * This page GOES ON BY ITSELF into `app` as `account`, and ITS OWN RECORD
 * has the app entered as that account (quiet-entry.ts `leavesNote`: a round
 * nobody pressed for, or the dock's own round that came with the vault's
 * request). Never called for a choice made on this page: that is
 * `personChose`. The vault's own page gives
 * the app's pages again what they were given before, where its own records
 * say the same (gofractally/psibase#3208, Vault enter/again.ts). Where the
 * vault could not be told, its page asks as ever. Answers the mark of the
 * vault's note, for the address of that one visit (quiet-entry.ts
 * `noteMark`); nothing where it was not told.
 */
export const tellVaultEntered = (app: string, account: string): Promise<string | undefined> =>
    ask<unknown>({ op: "pk/entered", app, account }).then(noteMark, (e) => {
        console.warn("The vault was not told that the app is entered as the account:", e);
        return undefined;
    });

/**
 * On the way into `app` as `account`, where the vault's frame under the
 * app's pages says (in `request`, which this page hands on unread) that it
 * already holds the account's keys: the vault's frame here signs, with the
 * key it keeps for the account's logins, a statement that the app is
 * entered as the account now. It goes where a sealed grant goes, and the
 * vault's own page is not visited. Nothing where there is nothing to state
 * or the vault could not be asked: the visitor goes by the vault's page.
 */
export const vaultEnterAs = (app: string, account: string, request: string): Promise<string | undefined> =>
    ask<{ statement?: unknown }>({ op: "pk/enter-as", app, account, request }).then(
        (answer) => (typeof answer.statement === "string" ? answer.statement : undefined),
        () => undefined,
    );

/**
 * On the way to the vault's own page, into an app as `account`
 * (gofractally/psibase#3252): where the vault's frame in this page is kept
 * apart and keeps no signing key for the account (the account was made on
 * the vault's own page, which this page is not on the way to), a request of
 * that frame's for the key to be carried to it. This page hands it on
 * unread, in the address of the vault's page (enter.ts `signer`). Nothing
 * where the frame shares the vault's storage, keeps a key, or could not be
 * asked: the visit is then as it always was.
 * `refused`: THE ACCOUNT'S LOGIN WAS JUST REFUSED FOR WANT OF THE KEY (main.ts
 * `enterApp`, and nowhere else). The frame is told so with this request: a
 * key it keeps is then not the one the network takes, and does not hold its
 * request back.
 */
export const vaultKeyRequest = (account: string, refused = false): Promise<string | undefined> =>
    ask<{ request?: unknown }>({ op: "pk/key-begin", account, ...(refused ? { refused: true } : {}) }).then(
        (answer) => (typeof answer.request === "string" ? answer.request : undefined),
        () => undefined,
    );

/**
 * Back from the vault's own page with what it sealed for the vault's frame
 * in this page (`sealed`: the fragment's `vk`, enter.ts `carriedKeyText`):
 * handed to the frame, which alone can open it, and nowhere else. Whether
 * the frame now keeps the account's signing key from it. False where it
 * does not, whatever the reason: the passkey is then the way, as before.
 */
export const vaultKeyFinish = (account: string, sealed: string): Promise<boolean> =>
    ask<{ kept?: unknown }>({ op: "pk/key-finish", account, sealed }).then(
        (answer) => answer.kept === true,
        () => false,
    );

/**
 * Back from the vault's own page with nothing for the vault's frame in this page to open, or back in a tab that has
 * no record of the round: the request that frame keeps waiting (`vaultKeyRequest`) is dropped. It does not outlive
 * the round it was made for. (Where the frame cannot be asked, nothing is done: what waits there opens nothing
 * without what a vault's page seals to it.)
 */
export const vaultKeyDrop = (): Promise<void> =>
    ask<unknown>({ op: "pk/key-drop" }).then(
        () => undefined,
        () => undefined,
    );

export class Unsupported extends Error {}
export class Cancelled extends Error {}
/** What was kept for the passkey is gone (ten minutes, or released): it is asked for again. */
export class Gone extends Error {}

/** How long a person may take over a passkey prompt. */
const PROMPT_MS = 5 * 60 * 1000;

const ask = async <T>(request: PasskeyOp, waitMs?: number): Promise<T> => {
    // "supervisor": the vault takes these from Supervisor's own page only.
    const answer = await vaultRequest("supervisor", "supervisor", request, waitMs);
    if (answer.ok) return answer.value as T;
    const message = answer.message ?? "The vault did not answer.";
    if (answer.code === "cancelled") throw new Cancelled(message);
    if (answer.code === "unsupported") throw new Unsupported(message);
    if (answer.code === "gone") throw new Gone(message);
    if (answer.code === "needs-page") throw new NeedsPage();
    if (answer.code === "not-kept") throw new NotKept();
    throw new Error(message);
};

class NeedsPage extends Error {}

/**
 * The vault's frame could not leave the vault's page its word of what is
 * asked (it looked, and the word was not there): the visitor stays on this
 * page and is told, instead of being sent to a page that would do nothing
 * for them. What they pressed is still there to press again.
 */
export class NotKept extends Error {
    constructor() {
        super(NOT_KEPT_WORDS);
    }
}
/**
 * The vault's frame in this page did not answer when it was asked to begin a visit to the vault's page (it did not
 * load, or a file of it could not be had): nothing was started, and the visitor is told.
 */
export class VaultSilent extends Error {
    constructor() {
        super(VAULT_SILENT_WORDS);
    }
}
export const VAULT_SILENT_WORDS = "The vault did not answer, so nothing was started. Reload this page and try again.";
/** How long the frame has to begin a visit: it reads and writes a few small things, and asks nothing of a person. */
export const HOP_BEGIN_MS = 10_000;
export const NOT_KEPT_WORDS =
    "This browser did not keep what the vault needs to continue, so nothing was started. Try again. If it happens again, check that this browser allows cookies for this site, or use another browser.";

// ----------------------------------------------------- what was unlocked

/**
 * What a passkey prompt unlocked, as this page holds it: a handle, and
 * what is public about it. Call wipe() as soon as the action that needed
 * it is finished; the vault then forgets it.
 */
export interface Unlocked {
    handle: string;
    chainId: Uint8Array;
    guest: {
        publicKey: string;
        /** Signs a guest login or an account-list write, in the vault. */
        sign(text: string): Promise<string>;
    };
    /** Base64url id of the passkey that was used. */
    credentialId: string;
    /**
     * WHICH KIND OF ID THAT IS, by the vault's word (Vault passkey/wire.ts `Described.byKey`). True: no passkey was
     * used; the account's secret key was typed in one's place on the vault's page, and the id stands in for a
     * passkey's. It is noted with the id (device.ts `noteCredential`), and never as "the passkey this browser uses".
     */
    byKey: boolean;
    /** Base64url user id of the passkey, when the browser reported it. */
    userId?: string;
    /** What the passkey carried when it was read. */
    notes?: PasskeyNotes;
    /** True when this use stored new notes in the passkey. */
    notesWritten?: boolean;
    /** The passkey gives no secret and was used with its password. */
    passwordUsed?: boolean;
    /** Set when the passkey was just made for a new account: its public keys. */
    made?: { account: string; owner: KeySpec; active: KeySpec };
    /** Set by `keep`: wipe() then leaves it for a later page. */
    kept?: boolean;
    wipe(): void;
}

const unlockedFrom = (d: Described): Unlocked => {
    const unlocked: Unlocked = {
        handle: d.handle,
        chainId: hexToBytes(d.chainId),
        guest: {
            publicKey: d.guestPublicKey,
            sign: async (text) =>
                (await ask<{ signature: string }>({ op: "pk/sign-guest", handle: d.handle, text })).signature,
        },
        credentialId: d.credentialId,
        byKey: d.byKey === true,
        userId: d.userId,
        notes: d.notes,
        notesWritten: d.notesWritten,
        passwordUsed: d.passwordUsed,
        made: d.made,
        wipe: () => {
            if (!unlocked.kept) void ask({ op: "pk/release", handle: d.handle }).catch(() => undefined);
        },
    };
    return unlocked;
};

/** What the vault still keeps under `handle`, or nothing. */
export const unlockedByHandle = async (handle: string): Promise<Unlocked | undefined> => {
    try {
        const unlocked = unlockedFrom(await ask<Described>({ op: "pk/describe", handle }));
        noteHandle(handle);
        return unlocked;
    } catch {
        return undefined;
    }
};

// The handle of what a passkey last unlocked for this tab, for ten minutes
// (as long as the vault keeps it): the vault's own page on the way into an
// app is given it (main.ts `submitSession`), so that in a browser where
// that page does not share this page's frame's storage it finds what the
// passkey unlocked a moment ago in its own, and does not ask for the
// passkey a second time. A handle means nothing outside the vault.
const LAST_HANDLE_KEY = "psibase.sign-in.last-handle.v1";
const noteHandle = (handle: string) => {
    try {
        window.sessionStorage.setItem(LAST_HANDLE_KEY, JSON.stringify({ handle, at: Date.now() }));
    } catch {
        // No storage: the vault's page asks for the passkey itself.
    }
};
export const lastHandle = (): string | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(LAST_HANDLE_KEY) ?? "null") as { handle?: unknown; at?: unknown } | null;
        return kept && typeof kept.handle === "string" && typeof kept.at === "number" && Date.now() - kept.at < 10 * 60 * 1000 ? kept.handle : undefined;
    } catch {
        return undefined;
    }
};

export const releaseHandle = (handle: string) =>
    ask({ op: "pk/release", handle }).then(
        () => undefined,
        () => undefined,
    );

// ------------------------------------------------- the vault's own page

const HOP_KEY = "psibase.sign-in.passkey-hop.v1";

/** What the page was doing when it sent the visitor to the vault's page. */
export type Resume =
    /**
     * `renewed`: the log-in was pressed on the screen that says the account's keys were replaced (once-more.ts). It
     * is the tab's own word, kept with the rest for the way to the vault's page and back.
     * `pressed`: the log-in was A PERSON'S PRESS ON THIS PAGE (once-more.ts `pressedLogIn`): only after such a log-in
     * is the vault's own page told that the account is their choice for the app. The tab's own word, kept as
     * `renewed` is; a log-in the page asks for by itself leaves it out.
     */
    | { kind: "signin"; name: string; renewed?: true; pressed?: true }
    | { kind: "takeover"; name: string; intent: "recover" | "import" }
    /** A first account: the name was chosen, and the passkey is made for it (signup.ts). */
    | { kind: "signup"; name: string }
    /**
     * An enrollment's round (enroll-round.ts): the passkey and the vault are made for the new name; `word` names the
     * round. `app`: the app the round was begun for, as the note this tab took named it. It crosses the visit here,
     * in the tab's own record, and in no address.
     */
    | { kind: "enroll"; name: string; word: string; app: string }
    /**
     * A new account's first transaction (activate-round.ts): the vault no longer held what the passkey unlocked, and
     * the passkey is used once more for the name. `word` names the round; `digest` is of the app, the method and the
     * arguments the address carried when the visitor was sent.
     */
    | { kind: "activate"; name: string; word: string; digest: string }
    /**
     * An owner action on a step of this page. `action` says which, where
     * the step can carry it on by itself when the visitor is back.
     */
    | { kind: "unlock"; action?: Carried };

/** What the visitor chose before they were sent to the vault's page for their passkey. */
export interface Carried {
    what: string;
    account: string;
    arg?: string;
}

interface Hop {
    state: string;
    resume: Resume;
}

// THE VISITOR CHOSE "OTHER OPTIONS" ON THIS PAGE: the vault's page is told so with the address it is sent
// (`other=1`), and asks there for the account's secret key in place of the passkey, at once, with no passkey
// asked for first (Vault passkey/secret-key.ts). The key itself is typed on the vault's page and nowhere else;
// this page has no field for it. The choice is this page load's: it is not kept.
//
// WITHOUT A PRESS, FOR AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY: this browser's record says the account was
// opened here with its key and no passkey (device.ts `chooseWayFor`), and the same word goes with the address. The
// vault's page then never asks the device for a passkey the account does not have (gofractally/psibase#3310).
//
// THE WORD HAS THREE VALUES (gofractally/psibase#3314), and the vault's page reads it so (Vault passkey/way-asked.ts):
//
//   other=1   the SECRET KEY: by this browser's record of the account, or by a press ("Other options"; a row of the
//             chooser that says "with a secret key").
//   other=0   a PASSKEY, BECAUSE THE PERSON PRESSED FOR ONE AGAINST THIS BROWSER'S RECORD: the row of an account that
//             signs in here with its key, after the chooser's "Use a passkey". Only that press sends it
//             (`pressedAgainst`). Without it the vault's page, which knows by itself that the account is opened with
//             its key, would ask for the key again.
//   nothing   neither was said: the vault's own record of the account decides which is asked first.
let way: "key" | "passkey" | undefined;
/** A PRESS that says its way: the secret key (`chosen`), or a passkey. */
export const chooseOtherWay = (chosen = true): void => {
    way = chosen ? "key" : "passkey";
};
/** NOTHING IS SAID of the way: the vault's page asks as its own record of the account says. */
export const leaveWayToVault = (): void => {
    way = undefined;
};
/**
 * A press for a passkey is said to the vault's page only where it goes AGAINST `record`, this browser's record of the
 * account pressed: on any other account's row a passkey is what would be asked anyway, and nothing is said.
 */
export const pressedAgainst = (record: SignsInBy): void => {
    if (way === "passkey" && record !== "key") way = undefined;
};
/** Whether the next visit to the vault's page asks for the secret key in place of the passkey. */
export const otherWayChosen = (): boolean => way === "key";
/** The word as it goes with the address. */
const wayWord = (): { other?: "1" | "0" } => (way === "key" ? { other: "1" } : way === "passkey" ? { other: "0" } : {});

/**
 * Sends the visitor to the vault's page and never returns. What the page
 * was doing is kept for this tab, under a value the return must carry: a
 * link from elsewhere cannot make this page carry anything on.
 */
const toVaultPage = async (params: Record<string, string>, resume: Resume): Promise<never> => {
    // Where the vault's frame in this page does not share the storage of
    // the vault's own page (a browser that keeps a framed origin's storage
    // apart), what the passkey unlocks there is carried back sealed to the
    // frame: it gives a one-time request to pass on, unread (`to`).
    const state = bytesToHex(crypto.getRandomValues(new Uint8Array(16)));
    // (From the dock's frame: the vault sends the visitor back to this page in a tab of its own. in-dock.ts.)
    const back = topAddress();
    for (const name of ["pk", "pk_error", "pk_cause", "pk_message"]) back.searchParams.delete(name);
    back.searchParams.set("pk_state", state);
    params = { ...params, ...wayWord(), return: back.href };
    // (And the vault's own page is told, by its frame here, the very address the visitor is sent to, every parameter
    // of it: it makes or uses a passkey for that address and never on an address alone, nor for one that differs
    // from it in anything. Vault passkey/intent.ts. The frame adds `to` to what it notes, as it is added here.)
    // (The vault's page does nothing for a visitor its frame here left no word for. So where the frame did not leave
    // it, whatever the reason (the browser did not keep it; the frame did not answer at all), the visitor is NOT
    // sent: they stay on this page, which says so, and what they pressed is there to press again.)
    const carry = await ask<{ request?: string }>({ op: "pk/hop-begin", intent: { params } }, HOP_BEGIN_MS).catch((e) => {
        if (e instanceof NotKept) throw e;
        console.warn("The vault's frame did not begin the visit to its page:", e);
        throw new VaultSilent();
    });
    if (typeof carry.request === "string") params = { ...params, to: carry.request };
    window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state, resume } satisfies Hop));
    // (In place of this page: the vault's page has its own way back, and Back from the app is not to land here.)
    leave(`${siblingUrl(null, "vault", null)}${PASSKEY_PAGE}?${new URLSearchParams(params)}`, true);
    return new Promise<never>(() => undefined);
};

export interface Returned {
    resume: Resume;
    unlocked?: Unlocked;
    /** Why there is nothing unlocked: Cancelled, Unsupported or another error. */
    error?: Error;
    /**
     * Beside a failure: the one word the vault's page says of why it made no passkey for a NEW name, where it says one
     * (`pk_cause`; Vault ui passkey/page.ts `create`), as it came. Read by an enrollment's round alone.
     */
    cause?: string;
}

/**
 * At page load: whether the visitor has just come back from the vault's
 * page, and with what. The marks are taken out of the address.
 */
export const takeReturn = async (): Promise<Returned | undefined> => {
    const here = new URL(window.location.href);
    const state = here.searchParams.get("pk_state");
    const handle = here.searchParams.get("pk");
    const error = here.searchParams.get("pk_error");
    // (An address with none of the vault's marks is left as it is.)
    if (!state && !handle && error === null && !here.searchParams.has("pk_message")) return undefined;
    const message = here.searchParams.get("pk_message") ?? "";
    const cause = here.searchParams.get("pk_cause") ?? undefined;
    for (const name of ["pk", "pk_error", "pk_cause", "pk_message", "pk_state"]) here.searchParams.delete(name);
    // What the vault's page sealed for the vault's frame in this page, if
    // it had to (`toVaultPage`): the fragment is the vault's, passed on
    // unread and taken out of the address with the rest.
    // (ONE FIELD OF IT IS TAKEN, `pkg`. Any other goes out of the address with the rest and to nobody: the vault's
    // page of before could write a `vg` beside it, and a return that carries one is the return it is without it.)
    const fragment = new URLSearchParams(here.hash.slice(1));
    const sealed = fragment.get("pkg");
    here.hash = "";
    window.history.replaceState(window.history.state, "", here.href);
    if (!state) {
        // NOT SOMETHING THIS TAB ASKED FOR, and said with no state at all (the vault's page was reached by an address
        // this page did not write): the marks are out of the address, and what the handle names is given up now, not
        // when the vault's ten minutes have passed. What this tab did ask for, if anything, stays as it was.
        if (handle) void releaseHandle(handle);
        return undefined;
    }
    let hop: Hop | undefined;
    try {
        hop = JSON.parse(window.sessionStorage.getItem(HOP_KEY) ?? "null") as Hop;
    } catch {
        hop = undefined;
    }
    window.sessionStorage.removeItem(HOP_KEY);
    if (!hop || hop.state !== state) {
        // Not something this tab asked for.
        if (handle) void releaseHandle(handle);
        return undefined;
    }
    if (handle) {
        if (sealed) await ask<unknown>({ op: "pk/hop-finish", handle, sealed }).catch((e) => console.warn("What the passkey unlocked did not arrive:", e));
        const unlocked = await unlockedByHandle(handle);
        return unlocked ? { resume: hop.resume, unlocked } : { resume: hop.resume, error: new Error("The passkey has to be used again.") };
    }
    return {
        resume: hop.resume,
        ...(cause !== undefined ? { cause } : {}),
        error:
            error === "cancelled"
                ? new Cancelled()
                : error === "unsupported"
                  ? new Unsupported(message)
                  : new Error(error !== null && Object.hasOwn(NO_PASSKEY, error) ? NO_PASSKEY[error] : message || "Something went wrong. Try again."),
    };
};

/**
 * WHY THE VAULT'S PAGE MADE NO PASSKEY FOR A NEW ACCOUNT, by the code it comes back with (Vault ui passkey/signing.ts
 * `noNewPasskey`): this network cannot check the account's key at all, or did not answer whether it can. The
 * sentence is this page's own, by the code: no message the address carries stands in for it.
 */
const NO_PASSKEY: { [code: string]: string } = {
    "network-cannot": "This network cannot create accounts yet. No passkey was made.",
    "no-answer": "The network did not answer. No passkey was made: try again.",
};

// --------------------------------------------------------------- passkeys

let capabilities: Promise<Capabilities> | undefined;
const caps = () =>
    (capabilities ??= ask<Capabilities>({ op: "pk/capabilities" }).catch(() => {
        capabilities = undefined;
        // The vault could not be asked: its page will say what is wrong.
        return { supported: true, silent: false, discard: false };
    }));

/** Whether this browser has passkeys at all, as the vault's origin sees it. */
export const passkeysSupported = async () => (await caps()).supported;
/** Whether the browser can look for a passkey without showing a dialog. */
export const canLookUpSilently = async () => (await caps()).silent;
/** Whether the password manager can be told to drop a passkey. */
export const canDiscardPasskey = async () => (await caps()).discard;

/**
 * Makes a passkey for `account`, on the vault's page: this page is left,
 * and `resume` says what to carry on with when the visitor is back.
 * `isNew`: the account does not exist yet; the vault makes its vault and
 * says its public keys. `fresh`: a passkey to take an account over.
 *
 * NO APP IS NAMED TO THE VAULT'S PAGE, and it makes nothing for one on this
 * road. A change that ever names an app here must stand behind this page's
 * own gate on its destination (main.ts `begin`).
 */
export const makePasskey = (account: string, options: { isNew: boolean; fresh: boolean }, resume: Resume): Promise<never> =>
    toVaultPage(
        {
            do: "create",
            account,
            ...(options.isNew ? { new: "1" } : {}),
            ...(options.fresh ? { fresh: "1" } : {}),
        },
        resume,
    );

/**
 * Uses a passkey the visitor already has: `credentialId` if it is known,
 * otherwise whichever they pick. The visitor is sent to the vault's page,
 * which asks for it where they can see who asks, and this never returns
 * (`resume`). A request made from the vault's hidden frame is not used for
 * this: a browser may leave out of it the passkeys the device keeps (Chrome
 * then offers only a phone or a security key), and nothing on the page
 * shows what is being asked or lets it be given up.
 *
 * `silent`: only if the device has one, with no dialog, in the vault's
 * frame; never leaves the page.
 */
export const readPasskey = async (
    credentialId: Uint8Array | undefined,
    resume: Resume,
    silent = false,
    /** The account it is for, where that is known: the vault's page names it. */
    account?: string,
): Promise<Unlocked> => {
    const id = credentialId ? toB64Url(credentialId) : undefined;
    if (silent) {
        try {
            return unlockedFrom(
                await ask<Described>({ op: "pk/get", ...(id ? { credentialId: id } : {}), silent }, PROMPT_MS),
            );
        } catch (e) {
            if (e instanceof NeedsPage) throw new Cancelled();
            throw e;
        }
    }
    return toVaultPage(
        { do: "get", ...(id ? { credential: id } : {}), ...(account ? { account } : {}) },
        resume,
    );
};

/** Shows the passkey under `label` in the password manager. */
export const relabelPasskey = (userId: string, label: PasskeyLabel) =>
    ask({ op: "pk/relabel", userId, label }).then(
        () => undefined,
        (e) => console.warn("Could not rename the passkey", e),
    );

/** Tells the password manager this passkey is of no further use. */
export const discardPasskey = (credentialId: string) =>
    ask({ op: "pk/discard", credentialId }).then(
        () => undefined,
        (e) => console.warn("Could not remove the passkey", e),
    );

/**
 * The chain's id, 32 bytes, ASKED OF THE NODE ITSELF: never out of the browser's cache (`no-store`; host/chain-id.ts
 * says why), since a page forgets its session where this is another id than the last time (network-record.ts). The
 * page's notes of what it sends are told it, as the node wrote it (host/signed-log.ts `notesOf`).
 */
export const fetchChainId = async (): Promise<Uint8Array> => {
    const res = await fetch("/common/chainid", { cache: "no-store" });
    if (!res.ok) throw new Error("Could not reach the network.");
    const said = (await res.json()) as string;
    const id = hexToBytes(said);
    if (id.length !== 32) throw new Error("Unexpected network id.");
    notesOf(said);
    return id;
};

// ------------------------------------------------------- an account's keys

/** The keys of one account under a passkey: public, with what the vault does with the private ones. */
export interface AccountKeys {
    owner: KeySpec;
    active: KeySpec;
    /** Signs a transaction's digest with the owner key, in the vault; hex r || s, low-S. */
    signAsOwner(digest: Uint8Array): Promise<string>;
}

/**
 * FOR A NODE'S ADMIN PAGE THAT ASKED (handover-request.ts): both public keys of `name` at 0/0 under what `unlocked`
 * holds, and each key's signature over the request's digest. The vault builds the digest itself from the account
 * and the request's value `state`, and signs only where what was unlocked is the passkey of `session`, the guest key
 * this browser is signed in with (Vault passkey/handover-proof.ts). Always asked of the vault: nothing kept on this
 * page stands in for it.
 */
export const handoverKeys = (unlocked: Unlocked, name: string, state: string, session: string): Promise<{ owner: KeySpec; active: KeySpec; proof: { owner: string; active: string } }> =>
    ask({ op: "pk/handover-keys", handle: unlocked.handle, account: name, state, session });

/** Both public keys of `name` under what `unlocked` holds. */
export const accountKeys = async (
    unlocked: Unlocked,
    name: string,
    ownerSeq: bigint,
    activeSeq: bigint,
): Promise<AccountKeys> => {
    const made = unlocked.made;
    const keys =
        made && made.account === name && ownerSeq === 0n && activeSeq === 0n
            ? { owner: made.owner, active: made.active }
            : await ask<{ owner: KeySpec; active: KeySpec }>({
                  op: "pk/account-keys",
                  handle: unlocked.handle,
                  account: name,
                  ownerSeq: ownerSeq.toString(),
                  activeSeq: activeSeq.toString(),
              });
    return {
        ...keys,
        signAsOwner: async (digest) =>
            (
                await ask<{ signature: string }>({
                    op: "pk/sign-owner",
                    handle: unlocked.handle,
                    account: name,
                    ownerSeq: ownerSeq.toString(),
                    digest: bytesToHex(digest),
                })
            ).signature,
    };
};

/**
 * The account is to sign on this browser: the vault opens (or makes) its
 * vault with the passkey and puts the account's active key, which it
 * derives, in its own key store, where the plugins' `host:crypto` has it
 * sign. This page is told the public keys; the private key is never here.
 */
export const adoptInVault = (
    unlocked: Unlocked,
    name: string,
    ownerSeq: bigint | string,
    activeSeq: bigint | string,
): Promise<Adopted> =>
    ask<Adopted>({
        op: "pk/adopt",
        handle: unlocked.handle,
        account: name,
        ownerSeq: ownerSeq.toString(),
        activeSeq: activeSeq.toString(),
    });

/**
 * To the vault's page that shows an account's signing key to its holder,
 * after the passkey is used anew (Vault passkey/page.ts `do=export`). The
 * key is derived and shown there, and the visitor comes back to `back`.
 * The vault's frame here leaves the page its note first: that page shows a
 * key for the very address it is sent here, and for no address alone
 * (Vault passkey/intent.ts). Never returns.
 */
export const toExportKeyPage = async (name: string, ownerSeq: bigint | string, activeSeq: bigint | string, back: string): Promise<never> => {
    // (`other=1` where the way is the account's secret key, `chooseOtherWay`: that page would otherwise ask the device
    // for the passkey its vault was made with, by an id that, for a key account, stands in for one and is no device's.)
    const params = { do: "export", account: name, owner: ownerSeq.toString(), active: activeSeq.toString(), ...wayWord(), return: back };
    await ask<unknown>({ op: "pk/intend", params });
    leave(`${siblingUrl(null, "vault", null)}${PASSKEY_PAGE}?${new URLSearchParams(params)}`);
    return new Promise<never>(() => undefined);
};

// ---------------------------------------------- the passkey's account list

export const listLocator = async (unlocked: Unlocked) =>
    (await ask<{ locator: string }>({ op: "pk/list-locator", handle: unlocked.handle })).locator;
export const openList = async (unlocked: Unlocked, blobHex: string) =>
    (await ask<{ accounts: ListedAccount[] }>({ op: "pk/list-open", handle: unlocked.handle, blob: blobHex })).accounts;
export const sealList = async (unlocked: Unlocked, accounts: ListedAccount[]) =>
    (await ask<{ blob: string }>({ op: "pk/list-seal", handle: unlocked.handle, accounts })).blob;

// ---------------------------------------------------------------- the vault

/**
 * Opens (or makes) `account`'s vault with what its passkey unlocked. The
 * caller has checked that the passkey is the account's. Signing in never
 * fails for the vault's sake: what happened is returned.
 */
export const openVault = async (
    unlocked: Unlocked,
    account: string,
): Promise<"created" | "restored" | "unlocked" | "wrong-passkey" | "unavailable"> => {
    try {
        return (
            await ask<{ outcome: "created" | "restored" | "unlocked" | "wrong-passkey" }>({
                op: "pk/open-vault",
                handle: unlocked.handle,
                account,
            })
        ).outcome;
    } catch (e) {
        console.warn("The vault was not opened:", e);
        return "unavailable";
    }
};
