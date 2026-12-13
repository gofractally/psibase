// Files kept ON THE NETWORK ITSELF (the chain: every node has them, anyone
// can read them, storing them costs a transaction and storage). This is the
// store the Files page always had, behind the one interface: every step is
// the Files app's client plugin's (chain-plugin.ts).
//
// Two things differ from the other places and are said where they matter:
//  - what is here is PUBLIC. Nothing is sealed.
//  - a file may be stored compressed, and then the id the chain names it by
//    is of the stored bytes, not the file's: `cid` is "" for such a file
//    until it has been read (`get` hands out the file's own bytes).
import { FileId } from "@psibase/common-lib/cid";
import { type ChainPlugin, TIER, all } from "./chain-plugin";
import { fromHex, toHex } from "./hex";
import { type Bytes, type FileInfo, type PutOptions, type Store, type Usage, validPath } from "./types";

const num = (value: number | string): number => (typeof value === "string" ? Number(value) : value);
const PIECE = 2 << 20;

export class ChainStore implements Store {
    readonly id = "chain";
    readonly kind = "chain" as const;

    constructor(
        private plugin: ChainPlugin,
        /** The network's name, as the person sees it. */
        readonly name: string,
        private now: () => number = () => Date.now(),
    ) {}

    /**
     * The files of ONE folder (`prefix`: "" the top, or `folder/`), not of
     * the folders inside it: the chain is read a folder at a time. The
     * folder the page has open is opened again afterwards.
     */
    async list(prefix = ""): Promise<FileInfo[]> {
        const before = await this.plugin.call("folder", {});
        const folder = `/${prefix.replace(/\/$/, "")}`;
        try {
            const opened = await this.plugin.call("open_folder", { account: "", path: folder });
            if (!opened.found) return [];
            const entries = await all((page) => this.plugin.call("entries", { page }));
            return entries
                .filter((entry) => entry.kind === "file")
                .map((entry) => ({ path: `${prefix}${entry.name}`, size: entry.encoding ? 0 : num(entry.size), cid: entry.encoding ? "" : entry.handle, sealed: false, time: 0 }));
        } finally {
            if (before.account && (before.path !== folder || !before.mine)) await this.plugin.call("open_folder", { account: before.account, path: before.path }).catch(() => undefined);
        }
    }

    async stat(path: string): Promise<FileInfo | null> {
        const opened = await this.plugin.call("download_open", { account: "", path: `/${path}` });
        if (!opened) return null;
        await this.plugin.call("download_close", { id: opened.id }).catch(() => undefined);
        // (Stored compressed: the size and the id are of the stored bytes, so neither is said.)
        return { path, size: opened.encoding ? 0 : num(opened.size), cid: opened.encoding ? "" : opened.handle, sealed: false, time: 0 };
    }

    async *get(path: string): Bytes {
        const opened = await this.plugin.call("download_open", { account: "", path: `/${path}` });
        if (!opened) throw new Error(`${path} is not in your files on the network`);
        try {
            // (The plugin checks each chunk against the file's handle, and decompresses.)
            for (let index = 0; index < opened.chunks; index++) yield fromHex(await this.plugin.call("download_chunk", { id: opened.id, index }));
        } finally {
            await this.plugin.call("download_close", { id: opened.id }).catch(() => undefined);
        }
    }

    /**
     * The plugin asks for a file's bytes twice (to hash, then the parts the
     * network lacks, by position), so what comes is held here until it is
     * stored: a file for the chain is in memory once. Each two chunks are
     * one transaction of the person's.
     */
    async put(path: string, size: number, bytes: Bytes, options: PutOptions = {}): Promise<FileInfo> {
        if (!validPath(path)) throw new Error("not a path");
        const id = new FileId();
        const held: Uint8Array[] = [];
        for await (const piece of bytes) {
            await id.add(piece);
            held.push(piece.slice());
        }
        const cid = await id.finish();
        const file = new Blob(held as BlobPart[]);
        if (file.size !== size) throw new Error(`${path}: ${file.size} bytes came, not ${size}`);
        if (options.expect && options.expect !== cid) throw new Error(`${path}: what came is not the file (its content id differs)`);
        const piece = async (from: number, to: number) => toHex(new Uint8Array(await file.slice(from, to).arrayBuffer()));
        const upload = await this.plugin.call("upload_begin", { path: `/${path}`, size, tier: TIER.pages, name: path.split("/").pop() ?? path });
        try {
            let at = 0;
            do {
                const to = Math.min(at + PIECE, size);
                await this.plugin.call("upload_hash", { id: upload, bytes: await piece(at, to) });
                at = to;
            } while (at < size);
            for (;;) {
                const wanted = await this.plugin.call("upload_next", { id: upload });
                if (wanted.done) break;
                const offset = num(wanted.offset);
                const sent = await this.plugin.call("upload_send", { id: upload, offset, bytes: wanted.held ? "" : await piece(offset, offset + wanted.length) });
                options.onProgress?.(Math.min(size, num(sent.stored)));
            }
        } catch (error) {
            await this.plugin.call("upload_cancel", { id: upload }).catch(() => undefined);
            throw error;
        }
        options.onProgress?.(size);
        return { path, size, cid, sealed: false, time: this.now() };
    }

    async delete(path: string): Promise<void> {
        await this.plugin.call("unpin", { path: `/${path}` });
    }

    async root(): Promise<string> {
        const before = await this.plugin.call("folder", {});
        try {
            return (await this.plugin.call("open_folder", { account: "", path: "/" })).id;
        } finally {
            if (before.account && before.path !== "/") await this.plugin.call("open_folder", { account: before.account, path: before.path }).catch(() => undefined);
        }
    }

    async stats(): Promise<Usage> {
        // What the account's files on the network take is the service's to say; the page shows its own line for it.
        return { bytes: 0, files: 0, quota: 0, price: "" };
    }
}
