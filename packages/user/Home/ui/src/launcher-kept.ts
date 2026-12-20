// HOME · THE LAUNCHER, what is kept of it: the layout, as one of the account's settings (desk.ts `HomeSettings`, kept
// as every setting of the dock's is: common-lib settings.ts, a sealed file of the account's own with a copy on the
// device). Only the ORDER is kept: pages of apps and folders. Nothing of a device's screen is.
import { type Layout, appsOf, normalize, removeApp } from "./launcher-layout";

/** The most apps a kept layout names: more than an account has, and a bound on what is taken from a file. */
export const MAX_KEPT_APPS = 1024;

/**
 * A LAYOUT OUT OF WHAT WAS KEPT (the settings file, or the device's copy of it), or undefined where what was kept is
 * not one: the key is then left to its default, "never arranged". What is taken is a layout the model itself would
 * make (`normalize`), naming only what can be an app's account (`isApp`).
 */
export function keptLayout(value: unknown, isApp: (name: unknown) => name is string): Layout | undefined {
    if (!value || typeof value !== "object" || !Array.isArray((value as { pages?: unknown }).pages)) return undefined;
    let layout = normalize(value);
    for (const app of appsOf(layout)) if (!isApp(app)) layout = removeApp(layout, app);
    return appsOf(layout).length > MAX_KEPT_APPS ? undefined : layout;
}
