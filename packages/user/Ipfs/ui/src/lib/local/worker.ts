/// <reference lib="webworker" />
// Runs WebAssembly (WASI preview 1) commands in the browser, over a file
// system kept in memory.
//
// The folder a command sees starts as an IPFS directory (the account's
// home), with the provider's tools mounted beside it, exactly as a job on a
// provider sees them. Nothing is fetched until a command asks for it: a
// directory is read when it is first listed or walked, a file when it is
// first opened. What a command writes stays here, in memory, until the page
// asks for it. Nothing is sent anywhere.
//
// This runs in a worker because a WASI command blocks: it expects each read
// to return the bytes. A worker may wait for a request; a page may not.

import { cidToBytes, parseNode } from "../dag";

interface Node {
    ino: number;
    kind: "dir" | "file" | "lazy";
    cid?: string;
    linked?: number;
    entries?: Map<string, Node>;
    data?: Uint8Array;
    size: number;
    /** Written by a command since the session began */
    dirty?: boolean;
    readOnly?: boolean;
}

let store = "";
let nextIno = 1;
let root: Node = { ino: nextIno++, kind: "dir", entries: new Map(), size: 0 };
let fetched = 0;
let requests = 0;

const get = (path: string): Uint8Array => {
    const xhr = new XMLHttpRequest();
    xhr.open("GET", store + path, false);
    xhr.responseType = "arraybuffer";
    xhr.send();
    if (xhr.status !== 200) throw new Error(`could not fetch ${path}: ${xhr.status}`);
    const bytes = new Uint8Array(xhr.response as ArrayBuffer);
    fetched += bytes.length;
    ++requests;
    return bytes;
};

const lazy = (cid: string, linked: number, readOnly: boolean): Node => ({
    ino: nextIno++,
    kind: "lazy",
    cid,
    linked,
    size: linked,
    readOnly,
});

/** Finds out what a not-yet-read entry is. */
const resolve = (node: Node): Node => {
    if (node.kind !== "lazy") return node;
    if (cidToBytes(node.cid!)[1] === 0x55) {
        node.kind = "file";
        return node;
    }
    const parsed = parseNode(get(`/block/${node.cid}`));
    if (parsed.kind === "directory") {
        node.kind = "dir";
        node.entries = new Map(
            parsed.links.map((l) => [l.name, lazy(l.cid, l.size, !!node.readOnly)]),
        );
    } else {
        node.kind = "file";
        node.size = parsed.fileSize ?? node.linked ?? 0;
    }
    return node;
};

const contents = (node: Node): Uint8Array => {
    if (!node.data) node.data = node.cid ? get(`/ipfs/${node.cid}`) : new Uint8Array(0);
    return node.data;
};

// --- WASI ------------------------------------------------------------------

const E = { OK: 0, BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOSYS: 52, NOTDIR: 54, NOTEMPTY: 55, ROFS: 69 };
const FILETYPE = { CHAR: 2, DIR: 3, FILE: 4 };

class Exit {
    constructor(readonly code: number) {}
}

interface Open {
    node: Node;
    pos: number;
    append?: boolean;
}

const run = (module: WebAssembly.Module, args: string[], env: string[], out: (text: string) => void) => {
    const fds: (Open | undefined)[] = [undefined, undefined, undefined, { node: root, pos: 0 }];
    // Set once the program is instantiated; it grows, so it is read anew each time.
    const linear: { memory?: WebAssembly.Memory } = {};
    const view = () => new DataView(linear.memory!.buffer);
    const bytes = () => new Uint8Array(linear.memory!.buffer);
    const text = new TextDecoder();
    const encoder = new TextEncoder();
    const str = (ptr: number, len: number) => text.decode(bytes().subarray(ptr, ptr + len));

    /** Walks `path` from `dir`. Returns the parent, the last name, and the node if it exists. */
    const walk = (dir: Node, path: string) => {
        const stack: Node[] = [dir];
        const parts = path.split("/").filter((p) => p && p !== ".");
        let name = "";
        for (let i = 0; i < parts.length; ++i) {
            const part = parts[i]!;
            const at = resolve(stack[stack.length - 1]!);
            if (at.kind !== "dir") return { error: E.NOTDIR };
            if (part === "..") {
                if (stack.length > 1) stack.pop();
                continue;
            }
            if (i === parts.length - 1) {
                name = part;
                break;
            }
            const next = at.entries!.get(part);
            if (!next) return { error: E.NOENT };
            stack.push(next);
        }
        const parent = resolve(stack[stack.length - 1]!);
        if (!name) return { parent, name, node: parent };
        if (parent.kind !== "dir") return { error: E.NOTDIR };
        const node = parent.entries!.get(name);
        return { parent, name, node: node ? resolve(node) : undefined };
    };

    const filestat = (node: Node, buf: number) => {
        const v = view();
        bytes().fill(0, buf, buf + 64);
        v.setBigUint64(buf, 1n, true);
        v.setBigUint64(buf + 8, BigInt(node.ino), true);
        v.setUint8(buf + 16, node.kind === "dir" ? FILETYPE.DIR : FILETYPE.FILE);
        v.setBigUint64(buf + 24, 1n, true);
        v.setBigUint64(buf + 32, BigInt(node.kind === "dir" ? 0 : node.size), true);
    };

    const write = (open: Open, data: Uint8Array, at: number) => {
        const node = open.node;
        const have = contents(node);
        const end = at + data.length;
        if (end > have.length) {
            const grown = new Uint8Array(Math.max(end, have.length * 2, 4096));
            grown.set(have.subarray(0, node.size));
            node.data = grown;
        }
        node.data!.set(data, at);
        node.size = Math.max(node.size, end);
        node.dirty = true;
        node.cid = undefined;
    };

    const iovs = (ptr: number, count: number) => {
        const v = view();
        const list: [number, number][] = [];
        for (let i = 0; i < count; ++i)
            list.push([v.getUint32(ptr + 8 * i, true), v.getUint32(ptr + 8 * i + 4, true)]);
        return list;
    };

    const read = (fd: number, iov: number, count: number, at: number | null, nread: number) => {
        const open = fds[fd];
        if (fd === 0) {
            view().setUint32(nread, 0, true);
            return E.OK;
        }
        if (!open) return E.BADF;
        if (open.node.kind === "dir") return E.ISDIR;
        const data = contents(open.node);
        let pos = at ?? open.pos;
        let total = 0;
        for (const [ptr, len] of iovs(iov, count)) {
            const n = Math.max(0, Math.min(len, open.node.size - pos));
            bytes().set(data.subarray(pos, pos + n), ptr);
            pos += n;
            total += n;
            if (n < len) break;
        }
        if (at === null) open.pos = pos;
        view().setUint32(nread, total, true);
        return E.OK;
    };

    const wasi: Record<string, (...a: never[]) => unknown> = {
        args_sizes_get: (count: number, size: number) => {
            view().setUint32(count, args.length, true);
            view().setUint32(size, args.reduce((n, a) => n + encoder.encode(a).length + 1, 0), true);
            return E.OK;
        },
        args_get: (argv: number, buf: number) => {
            for (const arg of args) {
                view().setUint32(argv, buf, true);
                argv += 4;
                const encoded = encoder.encode(arg);
                bytes().set(encoded, buf);
                bytes()[buf + encoded.length] = 0;
                buf += encoded.length + 1;
            }
            return E.OK;
        },
        environ_sizes_get: (count: number, size: number) => {
            view().setUint32(count, env.length, true);
            view().setUint32(size, env.reduce((n, a) => n + encoder.encode(a).length + 1, 0), true);
            return E.OK;
        },
        environ_get: (envp: number, buf: number) => {
            for (const item of env) {
                view().setUint32(envp, buf, true);
                envp += 4;
                const encoded = encoder.encode(item);
                bytes().set(encoded, buf);
                bytes()[buf + encoded.length] = 0;
                buf += encoded.length + 1;
            }
            return E.OK;
        },
        // As on a provider: the clock does not move and random bytes are fixed.
        clock_time_get: (_id: number, _precision: bigint, out: number) => {
            view().setBigUint64(out, 0n, true);
            return E.OK;
        },
        clock_res_get: (_id: number, out: number) => {
            view().setBigUint64(out, 1000n, true);
            return E.OK;
        },
        random_get: (buf: number, len: number) => {
            for (let i = 0; i < len; ++i) bytes()[buf + i] = (i * 131 + 7) & 0xff;
            return E.OK;
        },
        sched_yield: () => E.OK,
        poll_oneoff: () => E.NOSYS,
        proc_exit: (code: number) => {
            throw new Exit(code);
        },
        fd_prestat_get: (fd: number, buf: number) => {
            if (fd !== 3) return E.BADF;
            view().setUint8(buf, 0);
            view().setUint32(buf + 4, 1, true);
            return E.OK;
        },
        fd_prestat_dir_name: (fd: number, path: number) => {
            if (fd !== 3) return E.BADF;
            bytes()[path] = 0x2f;
            return E.OK;
        },
        fd_fdstat_get: (fd: number, buf: number) => {
            const open = fds[fd];
            if (fd > 2 && !open) return E.BADF;
            bytes().fill(0, buf, buf + 24);
            view().setUint8(buf, fd <= 2 ? FILETYPE.CHAR : open!.node.kind === "dir" ? FILETYPE.DIR : FILETYPE.FILE);
            view().setBigUint64(buf + 8, 0xffffffffffffffffn, true);
            view().setBigUint64(buf + 16, 0xffffffffffffffffn, true);
            return E.OK;
        },
        fd_fdstat_set_flags: () => E.OK,
        fd_advise: () => E.OK,
        fd_allocate: () => E.OK,
        fd_sync: () => E.OK,
        fd_datasync: () => E.OK,
        fd_close: (fd: number) => {
            if (fd < 4 || !fds[fd]) return fd <= 3 ? E.OK : E.BADF;
            fds[fd] = undefined;
            return E.OK;
        },
        fd_filestat_get: (fd: number, buf: number) => {
            const open = fds[fd];
            if (fd <= 2) {
                bytes().fill(0, buf, buf + 64);
                view().setUint8(buf + 16, FILETYPE.CHAR);
                return E.OK;
            }
            if (!open) return E.BADF;
            filestat(open.node, buf);
            return E.OK;
        },
        fd_filestat_set_size: (fd: number, size: bigint) => {
            const open = fds[fd];
            if (!open || open.node.kind !== "file") return E.BADF;
            if (open.node.readOnly) return E.ROFS;
            const want = Number(size);
            const data = contents(open.node);
            if (want > data.length) {
                const grown = new Uint8Array(want);
                grown.set(data.subarray(0, open.node.size));
                open.node.data = grown;
            } else {
                data.fill(0, want, open.node.size);
            }
            open.node.size = want;
            open.node.dirty = true;
            open.node.cid = undefined;
            return E.OK;
        },
        fd_read: (fd: number, iov: number, count: number, nread: number) => read(fd, iov, count, null, nread),
        fd_pread: (fd: number, iov: number, count: number, at: bigint, nread: number) =>
            read(fd, iov, count, Number(at), nread),
        fd_write: (fd: number, iov: number, count: number, nwritten: number) => {
            let total = 0;
            if (fd === 1 || fd === 2) {
                for (const [ptr, len] of iovs(iov, count)) {
                    out(text.decode(bytes().slice(ptr, ptr + len)));
                    total += len;
                }
            } else {
                const open = fds[fd];
                if (!open || open.node.kind !== "file") return E.BADF;
                if (open.node.readOnly) return E.ROFS;
                if (open.append) open.pos = open.node.size;
                for (const [ptr, len] of iovs(iov, count)) {
                    write(open, bytes().slice(ptr, ptr + len), open.pos);
                    open.pos += len;
                    total += len;
                }
            }
            view().setUint32(nwritten, total, true);
            return E.OK;
        },
        fd_pwrite: (fd: number, iov: number, count: number, at: bigint, nwritten: number) => {
            const open = fds[fd];
            if (!open || open.node.kind !== "file") return E.BADF;
            if (open.node.readOnly) return E.ROFS;
            let pos = Number(at);
            let total = 0;
            for (const [ptr, len] of iovs(iov, count)) {
                write(open, bytes().slice(ptr, ptr + len), pos);
                pos += len;
                total += len;
            }
            view().setUint32(nwritten, total, true);
            return E.OK;
        },
        fd_seek: (fd: number, offset: bigint, whence: number, result: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const base = whence === 0 ? 0 : whence === 1 ? open.pos : open.node.size;
            open.pos = Math.max(0, base + Number(offset));
            view().setBigUint64(result, BigInt(open.pos), true);
            return E.OK;
        },
        fd_tell: (fd: number, result: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            view().setBigUint64(result, BigInt(open.pos), true);
            return E.OK;
        },
        fd_readdir: (fd: number, buf: number, len: number, cookie: bigint, used: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const dir = resolve(open.node);
            if (dir.kind !== "dir") return E.NOTDIR;
            const names = [...dir.entries!.keys()].sort();
            let at = 0;
            for (let i = Number(cookie); i < names.length && at < len; ++i) {
                const name = encoder.encode(names[i]!);
                const child = resolve(dir.entries!.get(names[i]!)!);
                const header = new Uint8Array(24);
                const hv = new DataView(header.buffer);
                hv.setBigUint64(0, BigInt(i + 1), true);
                hv.setBigUint64(8, BigInt(child.ino), true);
                hv.setUint32(16, name.length, true);
                hv.setUint8(20, child.kind === "dir" ? FILETYPE.DIR : FILETYPE.FILE);
                const entry = new Uint8Array(24 + name.length);
                entry.set(header);
                entry.set(name, 24);
                const n = Math.min(entry.length, len - at);
                bytes().set(entry.subarray(0, n), buf + at);
                at += n;
            }
            view().setUint32(used, at, true);
            return E.OK;
        },
        path_filestat_get: (fd: number, _flags: number, path: number, pathLen: number, buf: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const found = walk(open.node, str(path, pathLen));
            if (found.error) return found.error;
            if (!found.node) return E.NOENT;
            filestat(found.node, buf);
            return E.OK;
        },
        path_open: (
            fd: number, _dirflags: number, path: number, pathLen: number, oflags: number,
            _rights: bigint, _inheriting: bigint, fdflags: number, result: number,
        ) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const found = walk(open.node, str(path, pathLen));
            if (found.error) return found.error;
            let node = found.node;
            if (!node) {
                if (!(oflags & 1)) return E.NOENT;
                if (found.parent!.readOnly) return E.ROFS;
                node = { ino: nextIno++, kind: "file", size: 0, data: new Uint8Array(0), dirty: true };
                found.parent!.entries!.set(found.name!, node);
            } else if (oflags & 4 && oflags & 1) {
                return E.EXIST;
            }
            if (oflags & 2 && node.kind !== "dir") return E.NOTDIR;
            if (oflags & 8 && node.kind === "file") {
                if (node.readOnly) return E.ROFS;
                node.data = new Uint8Array(0);
                node.size = 0;
                node.dirty = true;
                node.cid = undefined;
            }
            let slot = fds.indexOf(undefined, 4);
            if (slot < 0) slot = fds.length;
            fds[slot] = { node, pos: 0, append: !!(fdflags & 1) };
            view().setUint32(result, slot, true);
            return E.OK;
        },
        path_create_directory: (fd: number, path: number, pathLen: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const found = walk(open.node, str(path, pathLen));
            if (found.error) return found.error;
            if (found.node) return E.EXIST;
            if (found.parent!.readOnly) return E.ROFS;
            found.parent!.entries!.set(found.name!, {
                ino: nextIno++, kind: "dir", entries: new Map(), size: 0, dirty: true,
            });
            return E.OK;
        },
        path_unlink_file: (fd: number, path: number, pathLen: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const found = walk(open.node, str(path, pathLen));
            if (found.error) return found.error;
            if (!found.node) return E.NOENT;
            if (found.node.kind === "dir") return E.ISDIR;
            if (found.parent!.readOnly) return E.ROFS;
            found.parent!.entries!.delete(found.name!);
            return E.OK;
        },
        path_remove_directory: (fd: number, path: number, pathLen: number) => {
            const open = fds[fd];
            if (!open) return E.BADF;
            const found = walk(open.node, str(path, pathLen));
            if (found.error) return found.error;
            if (!found.node) return E.NOENT;
            if (found.node.kind !== "dir") return E.NOTDIR;
            if (found.node.entries!.size) return E.NOTEMPTY;
            if (found.parent!.readOnly) return E.ROFS;
            found.parent!.entries!.delete(found.name!);
            return E.OK;
        },
        path_rename: (fd: number, path: number, pathLen: number, toFd: number, to: number, toLen: number) => {
            const from = fds[fd];
            const dest = fds[toFd];
            if (!from || !dest) return E.BADF;
            const a = walk(from.node, str(path, pathLen));
            const b = walk(dest.node, str(to, toLen));
            if (a.error) return a.error;
            if (b.error) return b.error;
            if (!a.node) return E.NOENT;
            if (a.parent!.readOnly || b.parent!.readOnly) return E.ROFS;
            a.parent!.entries!.delete(a.name!);
            a.node.dirty = true;
            b.parent!.entries!.set(b.name!, a.node);
            return E.OK;
        },
        path_readlink: () => E.INVAL,
    };

    // Whatever else the program imports answers "not supported": a compiler
    // built for a host that can start other programs still loads.
    const imports: WebAssembly.Imports = {};
    for (const want of WebAssembly.Module.imports(module)) {
        if (want.kind !== "function") continue;
        const from = (imports[want.module] ??= {});
        from[want.name] =
            want.module === "wasi_snapshot_preview1" && wasi[want.name]
                ? (wasi[want.name] as never)
                : () => E.NOSYS;
    }
    const instance = new WebAssembly.Instance(module, imports);
    linear.memory = instance.exports.memory as WebAssembly.Memory;
    try {
        (instance.exports._start as () => void)();
        return 0;
    } catch (e) {
        if (e instanceof Exit) return e.code;
        throw e;
    }
};

// --- the session -----------------------------------------------------------

const modules = new Map<string, WebAssembly.Module>();

/** Every file a command wrote, by path. */
const written = (dir: Node, prefix: string, into: { path: string; size: number }[]) => {
    if (dir.kind !== "dir" || dir.readOnly) return;
    for (const [name, node] of dir.entries!) {
        const path = prefix ? `${prefix}/${name}` : name;
        if (node.kind === "dir") written(node, path, into);
        else if (node.kind === "file" && node.dirty) into.push({ path, size: node.size });
    }
};

const find = (path: string): Node | undefined => {
    let at: Node = root;
    for (const part of path.split("/").filter(Boolean)) {
        at = resolve(at);
        const next = at.kind === "dir" ? at.entries!.get(part) : undefined;
        if (!next) return undefined;
        at = next;
    }
    return resolve(at);
};

export type Request =
    | { type: "open"; id: number; store: string; home: string; mounts: { path: string; root: string }[] }
    | { type: "run"; id: number; program: { cid?: string; path?: string }; args: string[] }
    | { type: "read"; id: number; path: string };

export type Reply =
    | { id: number; type: "console"; text: string }
    | { id: number; type: "note"; text: string }
    | { id: number; type: "opened" }
    | { id: number; type: "ran"; exitCode: number; ms: number; loadMs: number; written: { path: string; size: number }[]; fetched: number; requests: number }
    | { id: number; type: "file"; bytes: Uint8Array }
    | { id: number; type: "error"; message: string };

const reply = (message: Reply, transfer: Transferable[] = []) =>
    (self as unknown as DedicatedWorkerGlobalScope).postMessage(message, transfer);

self.onmessage = async (event: MessageEvent<Request>) => {
    const request = event.data;
    try {
        if (request.type === "open") {
            store = request.store;
            nextIno = 1;
            root = request.home
                ? resolve(lazy(request.home, 0, false))
                : { ino: nextIno++, kind: "dir", entries: new Map(), size: 0 };
            for (const mount of request.mounts)
                root.entries!.set(mount.path.replace(/^\//, ""), lazy(mount.root, 0, true));
            reply({ id: request.id, type: "opened" });
        } else if (request.type === "run") {
            const key = request.program.cid ?? request.program.path!;
            const loading = performance.now();
            let module = request.program.cid ? modules.get(key) : undefined;
            if (!module) {
                let bytes: Uint8Array;
                if (request.program.cid) {
                    reply({ id: request.id, type: "note", text: "fetching the program" });
                    const res = await fetch(`${store}/ipfs/${request.program.cid}`);
                    if (!res.ok) throw new Error("the node does not have the program");
                    bytes = new Uint8Array(await res.arrayBuffer());
                } else {
                    const node = find(request.program.path!);
                    if (!node || node.kind !== "file") throw new Error(`no program at ${request.program.path}`);
                    bytes = contents(node).slice(0, node.size);
                }
                reply({ id: request.id, type: "note", text: `preparing the program (${(bytes.length / 1e6).toFixed(1)} MB)` });
                module = await WebAssembly.compile(bytes as BufferSource);
                if (request.program.cid) modules.set(key, module);
            }
            const loadMs = performance.now() - loading;
            fetched = 0;
            requests = 0;
            const started = performance.now();
            const exitCode = run(module, request.args, [], (text) =>
                reply({ id: request.id, type: "console", text }),
            );
            const list: { path: string; size: number }[] = [];
            written(root, "", list);
            reply({
                id: request.id, type: "ran", exitCode, ms: performance.now() - started, loadMs,
                written: list, fetched, requests,
            });
        } else {
            const node = find(request.path);
            if (!node || node.kind !== "file") throw new Error(`no file at ${request.path}`);
            const bytes = contents(node).slice(0, node.size);
            reply({ id: request.id, type: "file", bytes }, [bytes.buffer]);
        }
    } catch (e) {
        reply({ id: request.id, type: "error", message: e instanceof Error ? e.message : String(e) });
    }
};
