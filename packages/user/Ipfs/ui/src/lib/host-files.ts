// A HOST'S FILES, as the page reaches them: the calls of the plugin's
// `ipfs.hosts` interface (packages/local/XFiles/client/api/src/lib.rs).
//
// THE PAGE'S OWN CONFIRM IS THE ONLY THING BETWEEN A PRESS AND A LOSS.
// The plugin asks its own page nothing ("the person's own app acting on
// its own service asks nothing", client-plugins.md). So the three calls
// that lose something or cost the person money are made ONLY from here,
// each after `confirm` answered yes to a question that names the file:
//   - a file put, or copied, where one is kept already (it is replaced);
//   - a file removed;
//   - a file or a folder made public (the person pays for the reads by people who are not signed in).
// Nothing else in the page has these methods: `HostsPlugin` is not the
// page's `FilesPlugin`, and what this module gives out (`HostFiles`) has
// no call that skips the question.
import { fromHex, toHex } from "@psibase/host-stores";

export type HostFile = {
    path: string;
    size: number | string;
    cid: string;
    /** Hex; empty: stored unsealed (the host's operator could read it). */
    sealed_key: string;
    parts: string[];
    time_ms: number | string;
    /** 0 the owner alone, 1 anyone, 2 anyone signed in at the host, 3 `readers`. */
    read: number;
    readers: string[];
};
export type Put = { cid: string; parts: number };
/** One of the hosts the account chose (the registry's list of the account, in its order), with a domain it claims. */
export type MyHost = { account: string; name: string; domain: string };
/** What is stored: bytes at hand, or a file of the person's device, read a part at a time. */
export type Bytes = Uint8Array | Blob;
export const READ = { ALONE: 0, PUBLIC: 1, SIGNED_IN: 2, LIST: 3 } as const;

type Calls = {
    mine: { args: Record<string, never>; result: MyHost[] };
    files: { args: { domain: string }; result: HostFile[] };
    put_begin: { args: { domain: string; path: string; size: number; sealed: boolean }; result: { upload: number | string; part_size: number; have: number } };
    put_part: { args: { upload: number | string; index: number; bytes: string }; result: boolean };
    put_end: { args: { upload: number | string }; result: Put };
    put_abort: { args: { upload: number | string }; result: null };
    get_part: { args: { domain: string; path: string; index: number }; result: string };
    remove: { args: { domain: string; path: string }; result: null };
    copy: { args: { domain: string; file: HostFile }; result: Put };
    share: { args: { domain: string; path: string; read: number; readers: string[] }; result: number };
};
/** The plugin, as far as a host's files go. */
export interface HostsPlugin {
    call<K extends keyof Calls>(method: K, args: Calls[K]["args"]): Promise<Calls[K]["result"]>;
}

/** What the person is asked before something is lost or costs them: drawn by the page (`ConfirmSheet`). */
export type Question =
    | { kind: "replace"; domain: string; path: string; size: number; newer: number }
    | { kind: "remove"; domain: string; path: string; size: number }
    | { kind: "public"; domain: string; path: string; size: number; /** How many files, for a folder. */ files?: number };
/** Shows the question and answers with the person's press: true only for the button that does it. */
export type Confirm = (question: Question) => Promise<boolean>;

/** The person said no (or closed the question): nothing was sent. */
export class NotConfirmed extends Error {
    constructor() {
        super("not confirmed");
        this.name = "NotConfirmed";
    }
}

export const isUnder = (file: string, path: string) => file === path || file.startsWith(`${path}/`);

export interface HostFiles {
    list(): Promise<HostFile[]>;
    /** Stores `bytes` at `path`. Asked first if a file is kept there. `sent`: how many bytes the plugin has taken. */
    put(path: string, bytes: Bytes, sealed: boolean, sent?: (bytes: number) => void): Promise<Put>;
    part(path: string, index: number): Promise<string>;
    /** Asked first, always. */
    remove(path: string): Promise<void>;
    /** Names under `file.path` a file the host keeps already. Asked first if a file is kept there. */
    copy(file: HostFile): Promise<Put>;
    /** Asked first if `read` is public. */
    share(path: string, read: number, readers: string[]): Promise<number>;
}

const lengthOf = (bytes: Bytes) => (bytes instanceof Uint8Array ? bytes.length : bytes.size);
const partOf = async (bytes: Bytes, from: number, to: number) =>
    bytes instanceof Uint8Array ? bytes.subarray(from, to) : new Uint8Array(await bytes.slice(from, to).arrayBuffer());

/** The hosts the signed-in account chose: read by the plugin from the registry on the person's own node. */
export const myHosts = (plugin: HostsPlugin) => plugin.call("mine", {});

/** A file's bytes, part by part (each checked by the plugin, and opened where sealed). */
export const readFile = async (store: Pick<HostFiles, "part">, file: HostFile, got?: (parts: number) => void): Promise<Uint8Array[]> => {
    const parts: Uint8Array[] = [];
    for (let index = 0; index < file.parts.length; index++) {
        parts.push(fromHex(await store.part(file.path, index)));
        got?.(index + 1);
    }
    return parts;
};

/** Who the host hands the file to, in the list's words. */
export const whoReads = (file: Pick<HostFile, "read" | "readers">): string =>
    file.read === READ.PUBLIC
        ? "Public"
        : file.read === READ.SIGNED_IN
          ? "Anyone signed in"
          : file.read === READ.LIST && file.readers.length > 0
            ? file.readers.map((reader) => `@${reader}`).join(", ")
            : "Only you";

/** The accounts typed into "People you name": lower case, no "@", each once, in the order typed. */
export const readersOf = (typed: string): string[] => [...new Set(typed.split(/[\s,]+/).map((name) => name.replace(/^@/, "").toLowerCase()).filter((name) => name))];

/** The folders the files are in (every folder on the way to each), sorted. */
export const foldersOf = (files: Pick<HostFile, "path">[]): string[] => {
    const folders = new Set<string>();
    for (const { path } of files) {
        const names = path.split("/");
        for (let depth = 1; depth < names.length; depth++) folders.add(names.slice(0, depth).join("/"));
    }
    return [...folders].sort();
};

export const hostFiles = (plugin: HostsPlugin, domain: string, confirm: Confirm): HostFiles => {
    const list = () => plugin.call("files", { domain });
    const sure = async (question: Question) => {
        if ((await confirm(question)) !== true) throw new NotConfirmed();
    };
    const replacing = async (path: string, newer: number) => {
        const there = (await list()).find((f) => f.path === path);
        if (there) await sure({ kind: "replace", domain, path, size: Number(there.size), newer });
    };
    return {
        list,
        put: async (path, bytes, sealed, sent) => {
            const size = lengthOf(bytes);
            await replacing(path, size);
            const begun = await plugin.call("put_begin", { domain, path, size, sealed });
            try {
                for (let index = 0, from = 0; from < size || index === 0; index++, from += begun.part_size) {
                    await plugin.call("put_part", { upload: begun.upload, index, bytes: toHex(await partOf(bytes, from, from + begun.part_size)) });
                    sent?.(Math.min(size, from + begun.part_size));
                    if (size === 0) break;
                }
                return await plugin.call("put_end", { upload: begun.upload });
            } catch (e) {
                await plugin.call("put_abort", { upload: begun.upload }).catch(() => undefined);
                throw e;
            }
        },
        part: (path, index) => plugin.call("get_part", { domain, path, index }),
        remove: async (path) => {
            const there = (await list()).find((f) => f.path === path);
            if (!there) return;
            await sure({ kind: "remove", domain, path, size: Number(there.size) });
            await plugin.call("remove", { domain, path });
        },
        copy: async (file) => {
            await replacing(file.path, Number(file.size));
            return plugin.call("copy", { domain, file });
        },
        share: async (path, read, readers) => {
            if (read === READ.PUBLIC) {
                const under = (await list()).filter((f) => isUnder(f.path, path));
                const one = under.length === 1 && under[0].path === path;
                await sure({ kind: "public", domain, path, size: under.reduce((n, f) => n + Number(f.size), 0), ...(one ? {} : { files: under.length }) });
            }
            return plugin.call("share", { domain, path, read, readers });
        },
    };
};
