// Files kept on THIS DEVICE, in the browser's own private storage for this
// site (the origin private file system). Nothing leaves the device, nobody
// else can read it, and another device does not have it. The browser may
// clear it when the device runs short of space unless it was asked to
// persist it; the page says so.
import { FileId } from "@psibase/common-lib/cid";
import { type Bytes, type FileInfo, type PutOptions, type Store, type Usage, validPath } from "./types";

/** The little of a directory this needs: the browser's, or one in memory for the tests. */
export interface Dir {
    read(name: string): Promise<Uint8Array | null>;
    /** Reads a file in pieces; null: it is not there. */
    stream(name: string): Promise<Bytes | null>;
    /** Writes a whole file from pieces, replacing what is there only when all of it was written. */
    write(name: string, bytes: Bytes): Promise<void>;
    remove(name: string): Promise<void>;
    /** Bytes used and the most allowed, as the browser estimates them; 0: not known. */
    estimate(): Promise<{ usage: number; quota: number }>;
}

type Index = Record<string, { size: number; cid: string; time: number; file: string }>;

const INDEX = "index.json";

export class DeviceStore implements Store {
    readonly id = "device";
    readonly kind = "device" as const;
    readonly name = "local";

    constructor(
        private dir: Dir,
        private now: () => number = () => Date.now(),
    ) {}

    // The list of what is here (path, size, content id): this device's own note, beside the files.
    private async index(): Promise<Index> {
        const bytes = await this.dir.read(INDEX);
        if (!bytes) return {};
        try {
            return JSON.parse(new TextDecoder().decode(bytes)) as Index;
        } catch {
            return {};
        }
    }
    private async save(index: Index): Promise<void> {
        const text = new TextEncoder().encode(JSON.stringify(index));
        await this.dir.write(
            INDEX,
            (async function* () {
                yield text;
            })(),
        );
    }

    async list(prefix = ""): Promise<FileInfo[]> {
        const index = await this.index();
        return Object.keys(index)
            .filter((path) => path.startsWith(prefix))
            .sort()
            .map((path) => ({ path, size: index[path].size, cid: index[path].cid, sealed: false, time: index[path].time }));
    }

    async stat(path: string): Promise<FileInfo | null> {
        const entry = (await this.index())[path];
        return entry ? { path, size: entry.size, cid: entry.cid, sealed: false, time: entry.time } : null;
    }

    async *get(path: string): Bytes {
        const entry = (await this.index())[path];
        const stream = entry && (await this.dir.stream(entry.file));
        if (!entry || !stream) throw new Error(`${path} is not on this device`);
        // What is read is checked: a file this device damaged is not handed out as the file.
        const id = new FileId();
        for await (const piece of stream) {
            await id.add(piece);
            yield piece;
        }
        if ((await id.finish()) !== entry.cid) throw new Error(`${path} on this device is not the file that was kept: it is damaged`);
    }

    async put(path: string, size: number, bytes: Bytes, options: PutOptions = {}): Promise<FileInfo> {
        if (!validPath(path)) throw new Error("not a path");
        const id = new FileId();
        let done = 0;
        // A file's bytes are kept under a name made here (never the person's path: no name can leave the folder).
        const file = `f-${this.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
        await this.dir.write(
            file,
            (async function* () {
                for await (const piece of bytes) {
                    await id.add(piece);
                    done += piece.length;
                    options.onProgress?.(done);
                    yield piece;
                }
            })(),
        );
        const cid = await id.finish();
        if (done !== size || (options.expect && options.expect !== cid)) {
            await this.dir.remove(file);
            throw new Error(done !== size ? `${path}: ${done} bytes came, not ${size}` : `${path}: what came is not the file (its content id differs)`);
        }
        const index = await this.index();
        const old = index[path];
        index[path] = { size, cid, time: this.now(), file };
        await this.save(index);
        if (old) await this.dir.remove(old.file);
        return { path, size, cid, sealed: false, time: index[path].time };
    }

    async delete(path: string): Promise<void> {
        const index = await this.index();
        const entry = index[path];
        if (!entry) return;
        delete index[path];
        await this.save(index);
        await this.dir.remove(entry.file);
    }

    async root(): Promise<string> {
        return "";
    }

    async stats(): Promise<Usage> {
        const index = await this.index();
        const files = Object.values(index);
        const { quota } = await this.dir.estimate();
        return { bytes: files.reduce((sum, f) => sum + f.size, 0), files: files.length, quota, price: "" };
    }
}

/** A directory in memory: the tests', and a browser without private storage has nothing else. */
export class MemoryDir implements Dir {
    files = new Map<string, Uint8Array>();
    async read(name: string) {
        return this.files.get(name) ?? null;
    }
    async stream(name: string): Promise<Bytes | null> {
        const bytes = this.files.get(name);
        if (!bytes) return null;
        return (async function* () {
            for (let at = 0; at < bytes.length; at += 1048576) yield bytes.subarray(at, at + 1048576);
        })();
    }
    async write(name: string, bytes: Bytes) {
        const parts: Uint8Array[] = [];
        let size = 0;
        for await (const piece of bytes) {
            parts.push(piece.slice());
            size += piece.length;
        }
        const out = new Uint8Array(size);
        let at = 0;
        for (const part of parts) {
            out.set(part, at);
            at += part.length;
        }
        this.files.set(name, out);
    }
    async remove(name: string) {
        this.files.delete(name);
    }
    async estimate() {
        return { usage: [...this.files.values()].reduce((sum, f) => sum + f.length, 0), quota: 0 };
    }
}

/** The browser's private storage for this site, in a folder of its own. */
export const browserDir = async (folder = "files"): Promise<Dir> => {
    const root = await navigator.storage.getDirectory();
    const dir = await root.getDirectoryHandle(folder, { create: true });
    const handle = async (name: string) => {
        try {
            return await dir.getFileHandle(name);
        } catch {
            return null;
        }
    };
    return {
        async read(name) {
            const h = await handle(name);
            return h ? new Uint8Array(await (await h.getFile()).arrayBuffer()) : null;
        },
        async stream(name) {
            const h = await handle(name);
            if (!h) return null;
            const file = await h.getFile();
            return (async function* () {
                for (let at = 0; at < file.size; at += 1048576) yield new Uint8Array(await file.slice(at, at + 1048576).arrayBuffer());
            })();
        },
        async write(name, bytes) {
            // Written beside, then put in place: a write that stops leaves what was there.
            const part = await dir.getFileHandle(`${name}.part`, { create: true });
            const out = await part.createWritable();
            try {
                for await (const piece of bytes) await out.write(piece as BufferSource);
                await out.close();
            } catch (error) {
                await out.abort().catch(() => undefined);
                await dir.removeEntry(`${name}.part`).catch(() => undefined);
                throw error;
            }
            const final = await dir.getFileHandle(name, { create: true });
            const into = await final.createWritable();
            const file = await part.getFile();
            for (let at = 0; at < file.size; at += 4194304) await into.write(await file.slice(at, at + 4194304).arrayBuffer());
            await into.close();
            await dir.removeEntry(`${name}.part`);
        },
        async remove(name) {
            await dir.removeEntry(name).catch(() => undefined);
        },
        async estimate() {
            const e = await navigator.storage.estimate();
            return { usage: e.usage ?? 0, quota: e.quota ?? 0 };
        },
    };
};
