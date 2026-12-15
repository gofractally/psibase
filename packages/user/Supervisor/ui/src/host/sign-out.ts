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
//      kept apart from it (../left-list.ts).
// True only when all were done. Anything else: false, and the page visits
// the sign-in page, which asks the visitor and does it there.
import { serviceFromOrigin } from "./origin";

/** The sign-in pages' record of accounts (sign-in/device.ts). */
const DEVICE_RECORD = "psibase.accounts.v1";

export type SignOutDoors = {
    /** The key store's part, for the app of `origin`. Rejects if it was not done. */
    logout(origin: string): Promise<void>;
    /** The vault's frame here is told `app` was left. Rejects if it did not say it was done. */
    left(app: string): Promise<void>;
    /** The sign-in pages' record, as this frame sees it; null: it does not (kept apart, or none was ever made). */
    record(): string | null;
    /** Writes the sign-in pages' record. */
    write(record: string): void;
    /** Notes the app where the sign-in pages will find it (left-list.ts). */
    note(app: string): void;
};

/** The record with `app` marked as left ("": the visitor logged out of it; device.ts `rememberChoice`). Undefined: not a record. */
export const leftIn = (record: string, app: string): string | undefined => {
    try {
        const device = JSON.parse(record) as { apps?: Record<string, string> } | null;
        if (typeof device !== "object" || device === null || Array.isArray(device)) return undefined;
        return JSON.stringify({ ...device, apps: { ...(typeof device.apps === "object" && device.apps !== null ? device.apps : {}), [app]: "" } });
    } catch {
        return undefined;
    }
};

export const signOutOf = async (origin: string, doors: SignOutDoors, mine: string = window.origin): Promise<boolean> => {
    const app = serviceFromOrigin(origin, mine);
    if (!app) return false;
    try {
        await doors.logout(origin);
        await doors.left(app);
        const record = doors.record();
        const left = record === null ? undefined : leftIn(record, app);
        // (Never a record made here where there is none: a frame that is kept apart tells that it is by having none.)
        if (left !== undefined) doors.write(left);
        else doors.note(app);
        return true;
    } catch (e) {
        console.warn("client host: the app was not logged out here:", e);
        return false;
    }
};

/** The doors of a document of the supervisor's origin. */
export const browserDoors = (logout: (origin: string) => Promise<void>, left: (app: string) => Promise<void>, note: (app: string) => void): SignOutDoors => ({
    logout,
    left,
    record: () => window.localStorage.getItem(DEVICE_RECORD),
    write: (record) => window.localStorage.setItem(DEVICE_RECORD, record),
    note,
});

/**
 * The key store's part, and then the app host's session cookie whatever the
 * key store knew: an app that was entered without this frame's store
 * hearing of it (a sign-up that arrived by another frame) has a session
 * all the same, and "Log out" ends it. The node takes this from the
 * supervisor's origin and no other (`/common/set-host-cookie`).
 */
export const endSession = async (origin: string, supervisor: { hostSignOut(origin: string): Promise<void> }): Promise<void> => {
    await supervisor.hostSignOut(origin);
    await dropHostSession(origin);
};

/** The vault's frame under this page is told `app` was left (Vault keystore.ts `ks/left`). Rejects unless it answers that it was done. */
export const vaultLeft = async (app: string, vault: (request: { op: "ks/left"; app: string }) => Promise<{ ok: boolean; value?: unknown }>): Promise<void> => {
    const answer = await vault({ op: "ks/left", app });
    if (!answer.ok || typeof (answer.value as { dropped?: unknown } | undefined)?.dropped !== "number") throw new Error("the vault did not say what it keeps for the app was deleted");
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
