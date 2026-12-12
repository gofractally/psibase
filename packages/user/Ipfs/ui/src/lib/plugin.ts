// The file store's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page is a VIEW of it: every action of the page is
// one of these methods, and what is listed is read again when the plugin
// says it changed. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";

export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};
export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; endCursor?: string | null };
    block: number;
};

/** An entry of the open folder. */
export type Entry = {
    name: string;
    /** "file" or "folder" */
    kind: string;
    /** A file's STORED size (of a file stored compressed: its compressed bytes). */
    size: number | string;
    content_type: string;
    /** The content id: shown only by "Copy link by content". */
    handle: string;
    /** "" or "br": the file is stored compressed, and `size` is of what is stored. */
    encoding: string;
};

/** The folder that is open. */
export type Opened = {
    account: string;
    path: string;
    found: boolean;
    mine: boolean;
    site: boolean;
    id: string;
    block: number;
};

export type Upload = {
    id: string;
    path: string;
    size: number | string;
    tier: number;
    /** "hashing" | "ready" | "sending" | "done" */
    state: string;
    hashed: number | string;
    stored: number | string;
    handle: string;
    error: string;
    /** Once hashed: "" stored as it is, "br" stored compressed. */
    encoding: string;
    /** Once hashed: the bytes that are stored; `stored` counts towards this. */
    stored_size: number | string;
};

/** `held`: the plugin holds these bytes (a file stored compressed): `upload_send` is given none. */
export type Wanted = { done: boolean; offset: number | string; length: number; held: boolean };

export type Cost = {
    bytes: number | string;
    billed: boolean;
    /** In the smallest unit of the billing token, in decimal digits. */
    amount: string;
    complete: boolean;
};

export type Download = {
    id: string;
    handle: string;
    size: number | string;
    chunks: number;
    content_type: string;
    /** "br": the chunks are asked for in order, and each answer is the file's own bytes (decompressed). */
    encoding: string;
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

/** Where a file's bytes are kept (`tier::*`). */
export const TIER = {
    /** "for contracts": where a contract can read it. */
    contracts: 0,
    /** "for pages and apps": on every node, read by no contract. */
    pages: 1,
} as const;
export type Tier = (typeof TIER)[keyof typeof TIER];

/** Bytes cross to the plugin as hex text. */
type Bytes = string;

export type Methods = {
    open_folder: { args: { account: string; path: string }; result: Opened };
    folder: { args: Record<string, never>; result: Opened };
    entries: { args: { page: Page }; result: Connection<Entry> };
    make_folder: { args: { path: string }; result: string };
    move_to: { args: { from: string; to: string }; result: string };
    copy_to: { args: { from: string; to: string }; result: string };
    unpin: { args: { path: string }; result: string };
    publish: { args: { files: TreeFile[]; path: string }; result: string };
    estimate_upload: { args: { uploads: string[] }; result: Cost };
    estimate_unpin: { args: { path: string }; result: Cost | null };
    upload_begin: {
        args: { path: string; size: number; tier: number; name: string };
        result: string;
    };
    upload_hash: { args: { id: string; bytes: Bytes }; result: Upload };
    upload_next: { args: { id: string }; result: Wanted };
    upload_send: {
        args: { id: string; offset: number; bytes: Bytes };
        result: Upload;
    };
    upload_cancel: { args: { id: string }; result: null };
    upload: { args: { id: string }; result: Upload | null };
    uploads: { args: { page: Page }; result: Connection<Upload> };
    download_open: {
        args: { account: string; path: string };
        result: Download | null;
    };
    download_open_id: { args: { handle: string }; result: Download | null };
    download_chunk: { args: { id: string; index: number }; result: Bytes };
    download_close: { args: { id: string }; result: null };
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

export const PAGE: Page = { first: 500, after: null, last: null, before: null };

/** Every edge of a connection, a page at a time. */
export const all = async <T>(
    read: (page: Page) => Promise<Connection<T>>,
): Promise<T[]> => {
    const out: T[] = [];
    let page = PAGE;
    // (A folder holds at most 5,825 entries: 12 pages.)
    for (let i = 0; i < 64; i++) {
        const got = await read(page);
        out.push(...got.edges.map((edge) => edge.node));
        const last = got.edges[got.edges.length - 1];
        if (!got.pageInfo.hasNextPage || !last) break;
        page = { ...PAGE, after: got.pageInfo.endCursor ?? last.cursor };
    }
    return out;
};
