// The apps a user installed on the home page. See home-page.ts for the
// whole.
//
// RULES enforced here:
//   - The list is the supervisor's own: it is kept in this origin's
//     localStorage, which no app's page can read or write, one list per
//     signed-in user.
//   - Only an account name can be installed, and not the service whose
//     events announce blocks.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { BLOCK_EVENT_SERVICE } from "./socket";

const STORAGE_KEY = "psibase.live-apps.installed.v1:";
/** What a user who never installed or removed anything has. */
const DEFAULT_APPS = ["tokens"];
/** The node allows a socket 64 subscriptions. */
const MAX_APPS = 32;

/**
 * An app that can be installed: an account name, and not the service
 * whose events announce blocks (a query to it would replace the socket's
 * block subscription).
 */
export const isAppName = (name: unknown): name is string =>
    typeof name === "string" &&
    appNamePattern.test(name) &&
    name !== BLOCK_EVENT_SERVICE;

export const installedApps = (user: string): string[] => {
    try {
        const kept = JSON.parse(localStorage.getItem(STORAGE_KEY + user) ?? "null");
        if (Array.isArray(kept))
            return [...new Set(kept.filter(isAppName))].slice(0, MAX_APPS);
    } catch {
        // Not a list: as if never written.
    }
    return [...DEFAULT_APPS];
};

const keep = (user: string, apps: string[]) => {
    localStorage.setItem(STORAGE_KEY + user, JSON.stringify(apps));
    return apps;
};

export const installApp = (user: string, app: string): string[] => {
    if (!isAppName(app)) throw new Error(`${app} cannot be installed`);
    const apps = installedApps(user);
    if (apps.includes(app)) return apps;
    if (apps.length >= MAX_APPS) throw new Error("Too many apps are installed");
    return keep(user, [...apps, app]);
};

export const removeApp = (user: string, app: string): string[] =>
    keep(
        user,
        installedApps(user).filter((installed) => installed !== app),
    );
