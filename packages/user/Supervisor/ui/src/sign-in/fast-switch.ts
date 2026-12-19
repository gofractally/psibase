import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// "Don't ask again for <app>": the apps whose account is switched without
// the switching page's question (switch.ts, gofractally/psibase#2390).
//
// Kept PER APP, in this origin's localStorage: one record, keyed by the
// app. An app's trust is its own, so nothing here turns it on for every
// app; it is set only by the visitor ticking the box on the switching page
// for that app, and taken back there, on the sign-in page's manage step
// (manage.ts, "Fast account switching"), or by signing out of the browser.
// Both pages are top-level pages of the supervisor's, so this is the
// supervisor's own storage in every browser; no frame reads it.
const KEY = "psibase.switch.fast.v1";
const APP = appNamePattern;

const load = (): Record<string, true> => {
    try {
        const kept: unknown = JSON.parse(window.localStorage.getItem(KEY) ?? "{}");
        if (typeof kept !== "object" || kept === null) return {};
        return Object.fromEntries(
            Object.entries(kept)
                .filter(([app, on]) => APP.test(app) && on === true)
                .map(([app]) => [app, true as const]),
        );
    } catch {
        return {};
    }
};

/** The apps that switch without asking, by name. */
export const fastApps = (): string[] => Object.keys(load()).sort();

export const isFast = (app: string): boolean => load()[app] === true;

export const setFast = (app: string, on: boolean): void => {
    if (!APP.test(app)) return;
    const kept = load();
    if (on) kept[app] = true;
    else delete kept[app];
    try {
        if (Object.keys(kept).length) window.localStorage.setItem(KEY, JSON.stringify(kept));
        else window.localStorage.removeItem(KEY);
    } catch {
        // Not kept: the page asks the next time.
    }
};

/** Every app asks again. */
export const clearFast = (): void => {
    try {
        window.localStorage.removeItem(KEY);
    } catch {
        // Nothing was kept.
    }
};
