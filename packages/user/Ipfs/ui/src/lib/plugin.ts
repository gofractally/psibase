// The file store's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page is a VIEW of it: every action of the page is
// one of these methods, and what is listed is read again when the plugin
// says it changed. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";
import type { ChainMethods, Connection, Download, Opened as StoreOpened, Page, Upload } from "@psibase/host-stores";

export { PAGE, TIER, all, type Connection, type Download, type Entry, type Page, type Tier, type Upload, type Wanted } from "@psibase/host-stores";

/**
 * The open folder (`Opened` of the plugin): what the network's store reads
 * of it (@psibase/host-stores), and the two ids of the account's website,
 * which this page alone reads. They are two things, read apart: what is
 * KEPT at `site`, and what the account's address SHOWS (what was
 * published). The page compares them and never takes one for the other.
 */
export type Opened = StoreOpened & {
    /** Where `site`: the content id of the folder kept at `/site` of the account's files. Empty otherwise. */
    site_kept: string;
    /** Where `site`: the content id of the folder the account's address shows; empty: it shows no pages. */
    site_shown: string;
};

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
};

/** What the network's store uses of the plugin is `ChainMethods` (@psibase/host-stores); the rest is the page's. */
export type Methods = Omit<ChainMethods, "open_folder" | "folder"> & {
    open_folder: { args: { account: string; path: string }; result: Opened };
    folder: { args: Record<string, never>; result: Opened };
    make_folder: { args: { path: string }; result: string };
    move_to: { args: { from: string; to: string }; result: string };
    copy_to: { args: { from: string; to: string }; result: string };
    publish: { args: { files: TreeFile[]; path: string }; result: string };
    /**
     * Publishes the signed-in account's website: its address shows the folder kept at `/site`. `folder` is the id
     * the banner was drawn from (`Opened.site_kept`); the plugin only compares it with what it reads itself.
     */
    publish_site: { args: { folder: string }; result: string };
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
    /**
     * The person pressed the one button shown where another app has to ask
     * them first (`askedOf` of ./words): the library goes to that app's page.
     */
    proceed(need: { hop: string }): void;
}
