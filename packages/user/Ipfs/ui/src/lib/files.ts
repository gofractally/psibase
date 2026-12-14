// What the page does with the client plugin, step by step: each function
// here is one row of the tables in ../../MOCK.md ("What it calls"). The
// page decides nothing about files: it gives the plugin the bytes it asks
// for and the paths the user chose.
import { fromHex, toHex } from "@psibase/host-stores";
import {
    type Cost,
    type Entry,
    type FilesPlugin,
    type Opened,
    type Tier,
    type Upload,
    all,
} from "./plugin";
import { join, nameOf, num } from "./words";

/** A file the user picked or dropped: `name` is its path in what was picked ("a.txt", "site/css/a.css"). */
export type Picked = { file: Blob; name: string };

/** A file to upload: where it goes in the user's files. */
export type PlannedFile = { file: Blob; path: string };
/** A dropped folder: ONE `publish` at `path`, of files named by their place in it. */
export type PlannedTree = {
    name: string;
    path: string;
    files: PlannedFile[];
};
export type Plan = { files: PlannedFile[]; trees: PlannedTree[] };

/**
 * What picked or dropped things become in `folder`: a file goes to
 * `folder/<name>`; a folder becomes one publish, at `folder/<its name>`.
 */
export const planOf = (picked: Picked[], folder: string): Plan => {
    const plan: Plan = { files: [], trees: [] };
    for (const { file, name } of picked) {
        const names = name.split("/").filter((part) => part !== "");
        if (names.length <= 1) {
            plan.files.push({ file, path: join(folder, name) });
            continue;
        }
        const [top, ...rest] = names;
        let tree = plan.trees.find((t) => t.name === top);
        if (!tree) {
            tree = { name: top, path: join(folder, top), files: [] };
            plan.trees.push(tree);
        }
        tree.files.push({ file, path: rest.join("/") });
    }
    return plan;
};

/**
 * The same plan with its one folder put IN PLACE of `folder` (a site
 * switched in one step) and not inside it.
 */
export const inPlaceOf = (plan: Plan, folder: string): Plan => ({
    files: plan.files,
    trees: plan.trees.map((tree) => ({ ...tree, path: folder })),
});

/** Whether a plan can be put in place of the folder: it is one folder and nothing else. */
export const canReplace = (plan: Plan): boolean =>
    plan.trees.length === 1 && plan.files.length === 0;

/** An upload the page began: the file it reads the bytes from. */
export type Begun = {
    id: string;
    file: Blob;
    /** Where it goes; empty: it is a file of a tree, named by `publish`. */
    path: string;
    /** What the strip calls it. */
    name: string;
    size: number;
    /** The tree it belongs to (an index into the plan's trees), and its place there. */
    tree?: number;
    inTree?: string;
    /** Its content id, once hashed: what `publish` is given. */
    handle: string;
    /** Once hashed: "br" if it is stored compressed, and the bytes that are stored. */
    encoding?: string;
    stored?: number;
};

/** The bytes given to `upload_hash` at a time (it takes up to 4 MiB). */
const PIECE = 2 << 20;

const bytesOf = async (file: Blob, from: number, to: number) =>
    toHex(new Uint8Array(await file.slice(from, to).arrayBuffer()));

/** `upload_begin`, then `upload_hash` in pieces until the upload is `ready`. */
const read = async (
    plugin: FilesPlugin,
    begun: Begun,
    tier: Tier,
    stopped: () => boolean,
): Promise<void> => {
    begun.id = await plugin.call("upload_begin", {
        path: begun.path,
        size: begun.size,
        tier,
        // (For a file with no path: its ending says whether it is a kind that is compressed.)
        name: nameOf(begun.name),
    });
    // Given up while it was being begun: it is not left behind.
    if (stopped()) {
        await plugin.call("upload_cancel", { id: begun.id }).catch(() => undefined);
        begun.id = "";
        return;
    }
    let at = 0;
    do {
        if (stopped()) return;
        const to = Math.min(at + PIECE, begun.size);
        const upload = await plugin.call("upload_hash", {
            id: begun.id,
            bytes: await bytesOf(begun.file, at, to),
        });
        begun.handle = upload.handle;
        begun.encoding = upload.encoding;
        begun.stored = num(upload.stored_size);
        at = to;
    } while (at < begun.size);
};

/**
 * Reads every file of a plan once (dialog 2: "to know which parts the
 * network already has"). `begun` is filled as it goes, so that what was
 * begun can be cancelled if the user gives up meanwhile.
 */
export const prepare = async (
    plugin: FilesPlugin,
    plan: Plan,
    tier: Tier,
    begun: Begun[] = [],
    stopped: () => boolean = () => false,
    progress: (read: number) => void = () => {},
): Promise<Begun[]> => {
    const list: Begun[] = [
        ...plan.files.map(({ file, path }) => ({
            id: "",
            file,
            path,
            name: nameOf(path),
            size: file.size,
            handle: "",
        })),
        ...plan.trees.flatMap((tree, index) =>
            tree.files.map(({ file, path }) => ({
                id: "",
                file,
                path: "",
                name: `${tree.name}/${path}`,
                size: file.size,
                tree: index,
                inTree: path,
                handle: "",
            })),
        ),
    ];
    for (const one of list) {
        if (stopped()) break;
        begun.push(one);
        await read(plugin, one, tier, stopped);
        progress(begun.length);
    }
    return begun;
};

/** `estimate_upload`, for as many uploads as there are (it takes 64 at a time). */
export const estimate = async (
    plugin: FilesPlugin,
    ids: string[],
): Promise<Cost> => {
    const total: Cost = { bytes: 0, billed: false, amount: "0", complete: true };
    for (let at = 0; at < ids.length; at += 64) {
        const cost = await plugin.call("estimate_upload", {
            uploads: ids.slice(at, at + 64),
        });
        total.bytes = num(total.bytes) + num(cost.bytes);
        total.billed ||= cost.billed;
        total.amount = (BigInt(total.amount) + BigInt(cost.amount || "0")).toString();
    }
    return total;
};

/**
 * Sends a file: `upload_next` says which bytes, `upload_send` takes them,
 * until nothing more is wanted. Also how a failed upload is continued:
 * what was stored is not sent again.
 */
export const send = async (
    plugin: FilesPlugin,
    id: string,
    file: Blob,
    stopped: () => boolean = () => false,
): Promise<boolean> => {
    for (;;) {
        if (stopped()) return false;
        const wanted = await plugin.call("upload_next", { id });
        if (wanted.done) return true;
        const offset = num(wanted.offset);
        await plugin.call("upload_send", {
            id,
            offset,
            // A file stored compressed: the plugin holds the bytes it asked for.
            bytes: wanted.held ? "" : await bytesOf(file, offset, offset + wanted.length),
        });
    }
}

/** A dropped folder, once its files are stored: one `publish`. */
export const publish = (
    plugin: FilesPlugin,
    tree: PlannedTree,
    files: Begun[],
): Promise<string> =>
    plugin.call("publish", {
        files: files.map((file) => ({
            path: file.inTree ?? file.name,
            handle: file.handle,
            encoding: file.encoding ?? "",
        })),
        path: tree.path,
    });

export const cancel = async (plugin: FilesPlugin, ids: string[]) => {
    for (const id of ids)
        if (id) await plugin.call("upload_cancel", { id }).catch(() => undefined);
};

/** A file, part by part: `download_open`, each `download_chunk`, `download_close`. None: it is not there. */
export const download = async (
    plugin: FilesPlugin,
    account: string,
    path: string,
    progress: (got: number, of: number) => void = () => {},
): Promise<{ parts: Uint8Array[]; type: string } | null> => {
    const opened = await plugin.call("download_open", { account, path });
    if (!opened) return null;
    try {
        const parts: Uint8Array[] = [];
        let got = 0;
        for (let index = 0; index < opened.chunks; index++) {
            const part = fromHex(
                await plugin.call("download_chunk", { id: opened.id, index }),
            );
            parts.push(part);
            got += part.length;
            // (Of a file stored compressed the parts are the file's own bytes, more than was fetched: by chunks.)
            if (opened.encoding) progress(index + 1, opened.chunks);
            else progress(got, num(opened.size));
        }
        return { parts, type: opened.content_type };
    } finally {
        await plugin
            .call("download_close", { id: opened.id })
            .catch(() => undefined);
    }
};

/** The open folder's entries, in the order of their names. */
export const list = (plugin: FilesPlugin): Promise<Entry[]> =>
    all((page) => plugin.call("entries", { page }));

export const uploads = (plugin: FilesPlugin): Promise<Upload[]> =>
    all((page) => plugin.call("uploads", { page }));

export const open = (
    plugin: FilesPlugin,
    account: string,
    path: string,
): Promise<Opened> => plugin.call("open_folder", { account, path });

/** A name edited in place: a move within one folder. */
export const rename = (
    plugin: FilesPlugin,
    folder: string,
    from: string,
    to: string,
) => plugin.call("move_to", { from: join(folder, from), to: join(folder, to) });

/** A row dragged onto a folder, or "Move to…": the same name in the other folder. */
export const moveInto = (plugin: FilesPlugin, from: string, folder: string) =>
    plugin.call("move_to", { from, to: join(folder, nameOf(from)) });
