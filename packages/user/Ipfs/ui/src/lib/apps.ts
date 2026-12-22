// An app's folder in the user's files (`@<user>/apps/<app>/…`): what the
// "Apps" list of the file manager says and asks of the client plugin
// (../../client-plugin/api/src/apps.rs, "for the Files app's own view"),
// and the amounts a person may give an app. The approval page
// (../approve.ts) uses the same amounts.
import type { AppFolder, FilesPlugin } from "./plugin";
import { num, sizeOf } from "./words";

/** The least an app can be given: 1 KiB. */
export const MIN_QUOTA = 1024;
/** The most: 1 TiB. */
export const MAX_QUOTA = 2 ** 40;
/** What "Allow again" gives where no earlier amount is known: 64 KiB. */
export const DEFAULT_QUOTA = 64 * 1024;

export const UNITS = { KB: 1024, MB: 1024 * 1024 } as const;
export type Unit = keyof typeof UNITS;
export const isUnit = (text: string): text is Unit => text === "KB" || text === "MB";

/** Why a number of bytes cannot be an app's quota; none: it can. */
export const quotaFault = (bytes: number): string | null => {
    if (!Number.isFinite(bytes) || !Number.isInteger(bytes)) return "Give an amount in whole numbers.";
    if (bytes < MIN_QUOTA) return "The least an app can be given is 1 KB.";
    if (bytes > MAX_QUOTA) return "The most an app can be given is 1 TB.";
    return null;
};

/** What a person typed as an amount, in bytes; or why it is not one. */
export const quotaOf = (typed: string, unit: Unit): { bytes: number } | { fault: string } => {
    const text = typed.trim();
    if (text === "") return { fault: "Give an amount." };
    if (!/^\d+$/.test(text)) return { fault: "Give an amount in whole numbers." };
    const bytes = Number(text) * UNITS[unit];
    const fault = quotaFault(bytes);
    return fault ? { fault } : { bytes };
};

/**
 * A number of bytes as an amount to put in the form: whole MB where it is
 * that, otherwise KB, rounded UP (the form never shows less than was
 * asked) and never under 1 KB.
 */
export const amountOf = (bytes: number): { amount: string; unit: Unit } => {
    const within = Math.min(Math.max(Number.isFinite(bytes) ? bytes : 0, MIN_QUOTA), MAX_QUOTA);
    return within >= UNITS.MB && within % UNITS.MB === 0
        ? { amount: String(within / UNITS.MB), unit: "MB" }
        : { amount: String(Math.ceil(within / UNITS.KB)), unit: "KB" };
};

/** The rows in the order they are shown: by the app's name. */
export const sorted = (folders: AppFolder[]): AppFolder[] =>
    [...folders].sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0));

/** "12.0 KB of 64.0 KB used", or what is left of an app that may not write. */
export const usageOf = (folder: AppFolder): string => {
    const used = num(folder.used);
    if (folder.granted) return `${sizeOf(used)} of ${sizeOf(num(folder.quota))} used`;
    return used > 0 ? `${sizeOf(used)} kept` : "Nothing kept";
};

/** What is said under an app's name; none: nothing needs saying. */
export const noteOf = (folder: AppFolder): string | null => {
    if (folder.granted)
        return folder.by_default ? "Given by the network for its settings. You can stop it like any other." : null;
    if (folder.ended)
        return num(folder.used) > 0
            ? "Stopped by you. Its files are still in your files; it stores nothing more until you allow it again."
            : "Stopped by you. It stores nothing for you until you allow it again.";
    return num(folder.used) > 0
        ? "Not allowed to store more. Its files are still in your files."
        : "Not allowed to store files for you.";
};

/**
 * What "Allow again" gives: the amount the app had when this page last saw
 * it allowed (a stopped app's quota is 0 in the list), else 64 KB; never
 * less than what its folder holds already, within the bounds.
 */
export const againQuota = (folder: AppFolder, before?: number): number => {
    const had = num(folder.quota) > 0 ? num(folder.quota) : (before ?? 0);
    const wanted = Math.max(had > 0 ? had : DEFAULT_QUOTA, num(folder.used), MIN_QUOTA);
    return Math.min(wanted, MAX_QUOTA);
};

export const deleteTitle = (app: string) => `Stop ${app} and delete its files?`;

// ---- the plugin ----

export const appFolders = async (plugin: FilesPlugin): Promise<AppFolder[]> =>
    sorted(await plugin.call("app_folders", {}));

/** Gives `app` a quota, or changes it. Refused here, before the plugin, where the amount is out of bounds. */
export const setQuota = (plugin: FilesPlugin, app: string, quota: number): Promise<string> => {
    const fault = quotaFault(quota);
    if (fault) return Promise.reject(new Error(fault));
    return plugin.call("app_set_quota", { app, quota });
};

/** Ends `app`'s grant; with `remove`, its files go in the same transaction. */
export const endApp = (plugin: FilesPlugin, app: string, remove: boolean): Promise<string> =>
    plugin.call("app_end", { app, delete: remove });
