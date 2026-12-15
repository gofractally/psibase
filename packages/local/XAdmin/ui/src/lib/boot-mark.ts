// THAT THIS TAB STARTED A BOOT, kept by the tab (its session storage) from
// the moment the boot starts until the person has been shown its end.
//
// The page that boots a chain can be drawn again or loaded again while the
// boot runs to its end on the node (an answer that never came, the admin
// pages taken away and given back, a reload). What it held in memory is
// gone then. With this, the page that comes back knows the person pressed
// Create here, and shows the boot's end (src/lib/boot-state.ts,
// `setupOnLoad`) instead of the dashboard with nothing said. Whether the
// boot DID run to its end is the node's to say, never this.
//
// It holds the names of the boot's packages and nothing else. Storage that
// cannot be used remembers nothing.
//
// Nothing here reads `window`: the page gives its storage
// (test/boot-told.test.mjs gives its own).

export interface BootMark {
    /** The packages of the boot, by name. */
    packages: string[];
}

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;

const KEY = "x-admin.boot-started";

export const bootMark = (store: Store | undefined) => ({
    set: (packages: string[]) => {
        try {
            store?.setItem(KEY, JSON.stringify({ packages }));
        } catch {
            // nothing is remembered
        }
    },
    get: (): BootMark | undefined => {
        try {
            const kept: unknown = JSON.parse(store?.getItem(KEY) ?? "null");
            const packages = typeof kept === "object" && kept !== null ? (kept as { packages?: unknown }).packages : undefined;
            if (!Array.isArray(packages) || !packages.every((name) => typeof name === "string")) return undefined;
            return { packages: packages as string[] };
        } catch {
            return undefined;
        }
    },
    clear: () => {
        try {
            store?.removeItem(KEY);
        } catch {
            // nothing was remembered
        }
    },
});

/** The tab's own. */
export const tabBootMark = () => bootMark(typeof sessionStorage === "undefined" ? undefined : sessionStorage);
