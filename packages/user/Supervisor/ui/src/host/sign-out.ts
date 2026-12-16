// AN APP'S OWN "LOG OUT", done by the supervisor's frame under the app's
// page (gofractally/psibase#2390).
//
// The page asks by a message (`sign-out`, common-lib's `account.signOut()`);
// the frame reads the app from the ORIGIN of the window that posted and
// acts for that app and no other. Nothing is navigated, so no address
// exists that logs anyone out: a visit to the sign-in page's log-out
// address, which any site can cause, only asks (sign-in/main.ts).
//
// WHAT IS DONE, in this order:
//   1. the key store's part, as the sign-in page had it done
//      (`host:accounts` logout for the app): the user's token for the app
//      is retired at the node, the app's host is told to drop its session
//      cookie, the record of who the app is entered as is removed;
//   2. the vault's frame under the app's page is told the app was left
//      (`ks/left`): what it keeps there that carries the account's vault
//      secret is deleted (the dock's grant, in a browser that keeps the
//      vault's storage apart under the dock's page);
//   3. the sign-in pages' record that the visitor LEFT this app, so that
//      the app is not entered again by itself: written directly where this
//      frame sees that record, noted in a cookie of this host where it is
//      kept apart from it (../left-list.ts);
//   4. no note is left of an arrival at this app, nor (the dock) of the
//      account that signed out (../arrived-list.ts `forgetArrival`): the
//      next sign-in page would take it up as an account that has just
//      arrived, and enter the app as it with no sign-in.
// True only when all were done. Anything else: false, and the page visits
// the sign-in page, which asks the visitor and does it there.
//
// THE DOCK'S "SIGN OUT" IS THE PERSON'S (`home.<network>`, under whose page every other app's runs): the account
// that leaves is told to the vault with step 2, which then forgets that account's signing key in this browser and
// makes every copy of it kept elsewhere stop standing (Vault keystore.ts `ks/left` with `account`, frame.ts). Nobody
// gets back in as it without its passkey. The account stays LISTED on the sign-in page, marked as signed out
// (`signedOut`, sign-in/device.ts): the way back is "Log in as <name>" and one use of the passkey. Another account
// of this browser is not touched, and neither is what the account kept on this device (plugins' tables). Another
// app's "Log out" leaves that app and forgets nothing.
import { DOCK_APP, serviceFromOrigin } from "./origin";

/** The sign-in pages' record of accounts (sign-in/device.ts). */
const DEVICE_RECORD = "psibase.accounts.v1";

export type SignOutDoors = {
    /** The key store's part, for the app of `origin`. Rejects if it was not done. Answers the account the app was entered as, where it knew one. */
    logout(origin: string): Promise<string | undefined | void>;
    /** The vault's frame here is told `app` was left, and (the dock only) as which account. Rejects if it did not say it was done. */
    left(app: string, account?: string): Promise<void>;
    /** The sign-in pages' record, as this frame sees it; null: it does not (kept apart, or none was ever made). */
    record(): string | null;
    /** Writes the sign-in pages' record. */
    write(record: string): void;
    /** Notes the app, and (the dock only) the account that signed out, where the sign-in pages will find them (left-list.ts). */
    note(app: string, account?: string): void;
    /** Drops what is noted of an arrival at the app, and (the dock only) of the account that signed out (arrived-list.ts). */
    arrived(app: string, account?: string): void;
};

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

/**
 * The record with `app` marked as left ("": the visitor logged out of it; device.ts `rememberChoice`) and, given
 * `account`, that account's entry marked as signed out (it stays listed; nothing else of it changes, and no other
 * account's entry is touched). Undefined: not a record.
 */
export const leftIn = (record: string, app: string, account?: string): string | undefined => {
    try {
        const device = JSON.parse(record) as { apps?: Record<string, string>; accounts?: unknown } | null;
        if (typeof device !== "object" || device === null || Array.isArray(device)) return undefined;
        const accounts =
            account !== undefined && Array.isArray(device.accounts)
                ? { accounts: device.accounts.map((entry) => (typeof entry === "object" && entry !== null && (entry as { name?: unknown }).name === account ? { ...entry, signedOut: true } : entry)) }
                : {};
        return JSON.stringify({ ...device, ...accounts, apps: { ...(typeof device.apps === "object" && device.apps !== null ? device.apps : {}), [app]: "" } });
    } catch {
        return undefined;
    }
};

/** Who the record says `app` is entered as; nothing where it says nobody, or is not a record. */
export const enteredAsIn = (record: string, app: string): string | undefined => {
    try {
        const name = (JSON.parse(record) as { apps?: Record<string, unknown> } | null)?.apps?.[app];
        return typeof name === "string" && ACCOUNT.test(name) ? name : undefined;
    } catch {
        return undefined;
    }
};

export const signOutOf = async (origin: string, doors: SignOutDoors, mine: string = window.origin): Promise<boolean> => {
    const app = serviceFromOrigin(origin, mine);
    if (!app) return false;
    try {
        // (Read before the key store's part, which may be what removes it: who the sign-in pages say the app is entered as.)
        const before = doors.record();
        const recorded = before === null ? undefined : enteredAsIn(before, app);
        const said = await doors.logout(origin);
        // THE ACCOUNT THAT LEAVES, for the dock and no other app: the key store's word, else the sign-in pages'.
        const account = app === DOCK_APP ? (typeof said === "string" && ACCOUNT.test(said) ? said : recorded) : undefined;
        await doors.left(app, account);
        const record = doors.record();
        const left = record === null ? undefined : leftIn(record, app, account);
        // (Never a record made here where there is none: a frame that is kept apart tells that it is by having none.)
        if (left !== undefined) doors.write(left);
        else doors.note(app, account);
        doors.arrived(app, account);
        return true;
    } catch (e) {
        console.warn("client host: the app was not logged out here:", e);
        return false;
    }
};

/** The doors of a document of the supervisor's origin. */
export const browserDoors = (logout: (origin: string) => Promise<string | undefined | void>, left: (app: string, account?: string) => Promise<void>, note: (app: string, account?: string) => void, arrived: (app: string, account?: string) => void): SignOutDoors => ({
    logout,
    left,
    record: () => window.localStorage.getItem(DEVICE_RECORD),
    write: (record) => window.localStorage.setItem(DEVICE_RECORD, record),
    note,
    arrived,
});

/**
 * The key store's part, and then the app host's session cookie whatever the
 * key store knew: an app that was entered without this frame's store
 * hearing of it (a sign-up that arrived by another frame) has a session
 * all the same, and "Log out" ends it. The node takes this from the
 * supervisor's origin and no other (`/common/set-host-cookie`).
 */
export const endSession = async (origin: string, supervisor: { hostSignOut(origin: string): Promise<string | undefined | void> }): Promise<string | undefined> => {
    const was = await supervisor.hostSignOut(origin);
    await dropHostSession(origin);
    return typeof was === "string" ? was : undefined;
};

/**
 * The vault's frame under this page is told `app` was left (Vault keystore.ts `ks/left`), and with `account` that the
 * person signed out as it. Rejects unless it answers that it was done: for an account, that it forgot THAT account.
 */
export const vaultLeft = async (app: string, vault: (request: { op: "ks/left"; app: string; account?: string }) => Promise<{ ok: boolean; value?: unknown }>, account?: string): Promise<void> => {
    const answer = await vault({ op: "ks/left", app, ...(account === undefined ? {} : { account }) });
    const value = answer.value as { dropped?: unknown; forgot?: unknown } | undefined;
    if (!answer.ok || typeof value?.dropped !== "number") throw new Error("the vault did not say what it keeps for the app was deleted");
    if (account !== undefined && value.forgot !== account) throw new Error("the vault did not say it forgot the account's key");
};

/** What is noted where the sign-in pages' record cannot be written: the app, and the account that signed out of the dock. */
export const notes = (left: (app: string) => void, signedOut: (account: string) => void) => (app: string, account?: string): void => {
    left(app);
    if (account !== undefined) signedOut(account);
};

/** The app host at `origin` is told to drop its session cookie. Rejects if it kept it. */
export const dropHostSession = async (origin: string): Promise<void> => {
    const cleared = await fetch(`${origin}/common/set-host-cookie`, {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: "SESSION", value: "", maxAge: 0, httpOnly: true }),
    });
    if (!cleared.ok) throw new Error(`the app's host kept its session (${cleared.status})`);
};
