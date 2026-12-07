// The user's own files, on the page's side: what the user chose in the
// browser's chooser, kept by a number of this page's own, and read in
// pieces when the host asks (Supervisor host.ts, FILES; the same rule as
// clpsi's chooser, rust/clpsi/src/files.rs).
//
// No path of the device is here: a browser gives a page a file's name, its
// size and its bytes, and for a file of a chosen folder where it is
// beneath that folder. Nothing else can be said to a plugin, so nothing
// else can be asked for.
import { fromHex, toHex } from "./module";

/** A chosen file as the host is told of it. */
export type Chosen = { key: number; name: string; path: string; size: number };
/** What a browser's chooser gives: the file, and where it is beneath a chosen folder (`webkitRelativePath`; empty for a file chosen itself). */
export type FromChooser = { name: string; size: number; webkitRelativePath?: string; slice(start: number, end: number): Blob };

/** The most bytes one read gives (psibase_client_plugin::host::MAX_READ). */
export const MAX_READ = 4 << 20;

export class Files {
    private last = 0;
    private chosen = new Map<number, { file: FromChooser; path: string }>();
    private kept = new Map<number, { name: string; parts: { offset: number; bytes: Uint8Array }[] }>();

    constructor(private download: (name: string, parts: Uint8Array[]) => void) {}

    /** What the user chose: each gets a number. */
    add(files: FromChooser[]): Chosen[] {
        return files.map((file) => {
            const key = ++this.last;
            const path = file.webkitRelativePath || file.name;
            this.chosen.set(key, { file, path });
            return { key, name: file.name, path, size: file.size };
        });
    }

    /** A file to be kept (the browser saves it as a download when it is whole). */
    keep(name: string): Chosen {
        const key = ++this.last;
        // Only a name: nothing of a path is taken from what an app proposes.
        const plain = name.replace(/[/\\]/g, "_").replace(/^\.+/, "") || "file";
        this.kept.set(key, { name: plain, parts: [] });
        return { key, name: plain, path: plain, size: 0 };
    }

    /** One request of the host's: the answer as JSON text. Rejects with why not. */
    async serve(method: string, args: { key?: unknown; offset?: unknown; length?: unknown; bytes?: unknown }): Promise<string> {
        const key = Number(args.key);
        const whole = (n: unknown) => (Number.isSafeInteger(n) && (n as number) >= 0 ? (n as number) : undefined);
        if (method === "file_info" || method === "read_file") {
            const entry = this.chosen.get(key);
            if (!entry) throw new Error("no such file was chosen");
            if (method === "file_info") return JSON.stringify({ name: entry.file.name, path: entry.path, size: entry.file.size });
            const offset = whole(args.offset);
            const length = whole(args.length);
            if (offset === undefined || length === undefined) throw new Error("where to read is not said");
            const end = Math.min(entry.file.size, offset + Math.min(length, MAX_READ));
            const bytes = offset >= end ? new Uint8Array(0) : new Uint8Array(await entry.file.slice(offset, end).arrayBuffer());
            return JSON.stringify(toHex(bytes));
        }
        const keeping = this.kept.get(key);
        if (!keeping) throw new Error("no such file was chosen");
        if (method === "write_file") {
            const offset = whole(args.offset);
            if (offset === undefined || typeof args.bytes !== "string") throw new Error("what to write is not said");
            const bytes = fromHex(args.bytes);
            if (bytes.length > MAX_READ) throw new Error("more than one write takes");
            keeping.parts.push({ offset, bytes });
            return "null";
        }
        if (method === "finish_file") {
            // Whole only if the pieces, in order, leave no gap.
            const parts = [...keeping.parts].sort((a, b) => a.offset - b.offset);
            let at = 0;
            for (const part of parts) {
                if (part.offset !== at) throw new Error("the file's pieces do not make a whole");
                at += part.bytes.length;
            }
            this.kept.delete(key);
            this.download(keeping.name, parts.map((p) => p.bytes));
            return "null";
        }
        throw new Error(`no such method: ${method}`);
    }
}
