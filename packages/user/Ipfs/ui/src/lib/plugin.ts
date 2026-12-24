// The file store's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page is a VIEW of it: every action of the page is
// one of these methods, and what is listed is read again when the plugin
// says it changed. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";
import type { ChainMethods, Connection, Download, Page, Upload } from "@psibase/host-stores";

export { PAGE, TIER, all, type Connection, type Download, type Entry, type Opened, type Page, type Tier, type Upload, type Wanted } from "@psibase/host-stores";

export type Cost = {
    bytes: number | string;
    billed: boolean;
    /** In the smallest unit of the billing token, in decimal digits. */
    amount: string;
    complete: boolean;
};

export type TreeFile = { path: string; handle: string; encoding: string };

/**
 * A line of the "Apps" list (`AppFolder` of ../../client-plugin/api/src/apps.rs):
 * an app that keeps files for the user under `apps/<app>/`, or may.
 */
export type AppFolder = {
    app: string;
    /** The app may write now. */
    granted: boolean;
    /** Bytes; 0 where not granted. */
    quota: number | string;
    /** The bytes of everything in the app's folder. */
    used: number | string;
    /** The quota is the network's default for a bundled app, not one the user gave. */
    by_default: boolean;
    /** The user ended the network's default for this app. */
    ended: boolean;
    tier: number;
};

/** An app's question, waiting for the user (`GrantRequest` of the same file). */
export type GrantRequest = {
    id: string;
    /** Who asks. */
    app: string;
    /** The app whose page started it. */
    origin: string;
    /** What the app asked for. The user may give another number. */
    bytes: number | string;
    tier: number;
    /** What the app's folder holds now. */
    used: number | string;
    /**
     * The person is ADDING the app in the app store, and this is the one question of that: yes adds the app with
     * exactly `bytes`, no adds nothing. No other amount is given here.
     */
    adding: boolean;
};

/** What the network's store uses of the plugin is `ChainMethods` (@psibase/host-stores); the rest is the page's. */
export type Methods = ChainMethods & {
    make_folder: { args: { path: string }; result: string };
    move_to: { args: { from: string; to: string }; result: string };
    copy_to: { args: { from: string; to: string }; result: string };
    publish: { args: { files: TreeFile[]; path: string }; result: string };
    estimate_upload: { args: { uploads: string[] }; result: Cost };
    estimate_unpin: { args: { path: string }; result: Cost | null };
    upload: { args: { id: string }; result: Upload | null };
    uploads: { args: { page: Page }; result: Connection<Upload> };
    download_open_id: { args: { handle: string }; result: Download | null };
    // ---- an app's folder in the user's files (interface `ipfs.apps`) ----
    app_folders: { args: Record<string, never>; result: AppFolder[] };
    app_set_quota: { args: { app: string; quota: number }; result: string };
    app_end: { args: { app: string; delete: boolean }; result: string };
    grant_request: { args: { id: string }; result: GrantRequest | null };
    grant_answer: { args: { id: string; quota: number; allow: boolean }; result: null };
};

export type Events = {
    folder_changed: { account: string; path: string };
    upload_changed: { id: string };
    /** A grant or an app's folder changed: list again. */
    apps_changed: Record<string, never>;
};

/**
 * What the page has of the plugin: `clientPlugin<Methods, Events>()` of
 * common-lib is one; the tests give another.
 */
export interface FilesPlugin {
    call<K extends keyof Methods>(
        method: K,
        args: Methods[K]["args"],
    ): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(
        event: K,
        handler: (args: Events[K]) => void,
    ): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}
