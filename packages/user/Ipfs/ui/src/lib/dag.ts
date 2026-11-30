// IPFS directories as this app reads and writes them: dag-pb nodes whose
// links are the entries by name, with a UnixFS record saying "directory".
// The node's file store holds the blocks; a home is the content id of one.
//
// Everything here is plain data in, plain data out. A change to a home is
// worked out as the new blocks to store and the new root; nothing is sent
// from here.

import { PART_SIZE } from "./cid";

const ALPHABET = "abcdefghijklmnopqrstuvwxyz234567";
const RAW = 0x55;
const DAG_PB = 0x70;

export const cidToBytes = (cid: string): Uint8Array => {
    const out: number[] = [];
    let acc = 0;
    let bits = 0;
    for (const c of cid.slice(1)) {
        const v = ALPHABET.indexOf(c);
        if (v < 0) throw new Error("not a content id: " + cid);
        acc = (acc << 5) | v;
        bits += 5;
        if (bits >= 8) {
            bits -= 8;
            out.push((acc >> bits) & 0xff);
            acc &= (1 << bits) - 1;
        }
    }
    return new Uint8Array(out);
};

const bytesToCid = (bytes: Uint8Array): string => {
    let out = "b";
    let acc = 0;
    let bits = 0;
    for (const b of bytes) {
        acc = (acc << 8) | b;
        bits += 8;
        while (bits >= 5) {
            bits -= 5;
            out += ALPHABET[(acc >> bits) & 31];
        }
        acc &= (1 << bits) - 1;
    }
    if (bits > 0) out += ALPHABET[(acc << (5 - bits)) & 31];
    return out;
};

/** Whether a content id names a node (a directory, or a file in parts). */
export const isNode = (cid: string) => cidToBytes(cid)[1] === DAG_PB;

const varint = (n: number): number[] => {
    const out: number[] = [];
    while (n >= 0x80) {
        out.push((n % 0x80) | 0x80);
        n = Math.floor(n / 0x80);
    }
    out.push(n);
    return out;
};

class Reader {
    at = 0;
    constructor(readonly bytes: Uint8Array) {}
    get done() {
        return this.at >= this.bytes.length;
    }
    varint(): number {
        let result = 0;
        let scale = 1;
        for (;;) {
            const b = this.bytes[this.at++];
            if (b === undefined) throw new Error("truncated block");
            result += (b & 0x7f) * scale;
            if (b < 0x80) return result;
            scale *= 0x80;
        }
    }
    field(): { number: number; value: number; bytes?: Uint8Array } {
        const key = this.varint();
        const wire = key & 7;
        const number = Math.floor(key / 8);
        if (wire === 0) return { number, value: this.varint() };
        if (wire !== 2) throw new Error("unexpected field in block");
        const length = this.varint();
        const bytes = this.bytes.subarray(this.at, this.at + length);
        this.at += length;
        return { number, value: 0, bytes };
    }
}

export interface Link {
    name: string;
    cid: string;
    /** Bytes of the block and everything under it */
    size: number;
}

export interface Node {
    kind: "directory" | "file" | "other";
    links: Link[];
    /** For a file: its length in bytes */
    fileSize?: number;
}

export const parseNode = (block: Uint8Array): Node => {
    const node: Node = { kind: "other", links: [] };
    const r = new Reader(block);
    const text = new TextDecoder();
    while (!r.done) {
        const f = r.field();
        if (f.number === 2 && f.bytes) {
            const link: Link = { name: "", cid: "", size: 0 };
            const lr = new Reader(f.bytes);
            while (!lr.done) {
                const lf = lr.field();
                if (lf.number === 1 && lf.bytes) link.cid = bytesToCid(lf.bytes);
                else if (lf.number === 2 && lf.bytes) link.name = text.decode(lf.bytes);
                else if (lf.number === 3) link.size = lf.value;
            }
            node.links.push(link);
        } else if (f.number === 1 && f.bytes) {
            const ur = new Reader(f.bytes);
            while (!ur.done) {
                const uf = ur.field();
                if (uf.number === 1)
                    node.kind = uf.value === 1 ? "directory" : uf.value === 2 ? "file" : "other";
                else if (uf.number === 3) node.fileSize = uf.value;
                else if (uf.number === 2 && uf.bytes && node.fileSize === undefined)
                    node.fileSize = uf.bytes.length;
            }
        }
    }
    return node;
};

const field = (number: number, bytes: number[] | Uint8Array): number[] => [
    ...varint(number * 8 + 2),
    ...varint(bytes.length),
    ...bytes,
];

const byName = (a: Link, b: Link) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);

/** The block of a directory with these entries. */
export const directoryBlock = (links: Link[]): Uint8Array => {
    const out: number[] = [];
    const text = new TextEncoder();
    for (const link of [...links].sort(byName)) {
        const inner = [
            ...field(1, cidToBytes(link.cid)),
            ...field(2, text.encode(link.name)),
            ...varint(3 * 8),
            ...varint(link.size),
        ];
        out.push(...field(2, inner));
    }
    out.push(...field(1, [0x08, 0x01]));
    return new Uint8Array(out);
};

const cidOfBlock = async (block: Uint8Array): Promise<string> => {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", block as BufferSource));
    return bytesToCid(new Uint8Array([1, DAG_PB, 0x12, 0x20, ...digest]));
};

/** The size a link to a file carries: its bytes, plus its list of parts if it has one. */
export const linkSizeOfFile = (bytes: number, root?: Uint8Array) =>
    bytes + (root ? root.length : 0);

export type Fetch = (cid: string) => Promise<Uint8Array>;

export interface Change {
    /** The new root's content id */
    root: string;
    /** Bytes of everything under it, its own block included */
    size: number;
    /** Directory blocks to store, the root first */
    blocks: { cid: string; bytes: Uint8Array }[];
}

/** The entries of the directory `cid`, or none for no directory. */
export const entriesOf = async (cid: string, fetch: Fetch): Promise<Link[]> => {
    if (!cid) return [];
    const node = parseNode(await fetch(cid));
    if (node.kind !== "directory") throw new Error("not a directory");
    return node.links;
};

/**
 * Applies `edit` to the entries of the directory at `path` under `root`
 * (creating directories on the way if they are missing) and rebuilds every
 * directory above it.
 */
export const editDirectory = async (
    root: string,
    path: string[],
    edit: (entries: Link[]) => Link[],
    fetch: Fetch,
): Promise<Change> => {
    const blocks: { cid: string; bytes: Uint8Array }[] = [];
    const rebuild = async (cid: string, rest: string[]): Promise<Link> => {
        let entries = await entriesOf(cid, fetch);
        if (rest.length === 0) {
            entries = edit(entries);
        } else {
            const [name, ...below] = rest;
            const existing = entries.find((e) => e.name === name);
            const child = await rebuild(existing?.cid ?? "", below);
            entries = [...entries.filter((e) => e.name !== name), { ...child, name: name! }];
        }
        const bytes = directoryBlock(entries);
        const newCid = await cidOfBlock(bytes);
        blocks.unshift({ cid: newCid, bytes });
        return {
            name: "",
            cid: newCid,
            size: bytes.length + entries.reduce((sum, e) => sum + e.size, 0),
        };
    };
    const top = await rebuild(root, path);
    return { root: top.cid, size: top.size, blocks };
};

/** A directory with nothing in it: its block and what a link to it carries. */
export const emptyDirectory = async (): Promise<{ link: Link; bytes: Uint8Array }> => {
    const bytes = directoryBlock([]);
    return { link: { name: "", cid: await cidOfBlock(bytes), size: bytes.length }, bytes };
};

export interface Difference {
    /** Path from the root, e.g. ["out", "a.txt"] */
    path: string[];
    change: "added" | "changed" | "removed";
    /** The file as it is in the newer tree (for "removed", as it was) */
    cid: string;
    size: number;
}

/**
 * The files that differ between two directories. Equal content ids are equal
 * trees, so only what changed is read.
 */
export const differences = async (
    before: string,
    after: string,
    fetch: Fetch,
    prefix: string[] = [],
): Promise<Difference[]> => {
    if (before === after) return [];
    const isDirectory = async (cid: string) =>
        !!cid && isNode(cid) && parseNode(await fetch(cid)).kind === "directory";
    const [old, now] = await Promise.all([
        (await isDirectory(before)) ? entriesOf(before, fetch) : [],
        (await isDirectory(after)) ? entriesOf(after, fetch) : [],
    ]);
    const out: Difference[] = [];
    for (const entry of now) {
        const was = old.find((e) => e.name === entry.name);
        if (was?.cid === entry.cid) continue;
        const path = [...prefix, entry.name];
        if (await isDirectory(entry.cid)) {
            out.push(...(await differences(was?.cid ?? "", entry.cid, fetch, path)));
        } else {
            out.push({ path, change: was ? "changed" : "added", cid: entry.cid, size: entry.size });
        }
    }
    for (const entry of old) {
        if (now.some((e) => e.name === entry.name)) continue;
        const path = [...prefix, entry.name];
        if (await isDirectory(entry.cid)) {
            const gone = await differences(entry.cid, "", fetch, path);
            out.push(...gone.map((d) => ({ ...d, change: "removed" as const })));
        } else {
            out.push({ path, change: "removed", cid: entry.cid, size: entry.size });
        }
    }
    return out;
};

/** Whether a file of this many bytes is one raw block. */
export const isSingleBlock = (bytes: number) => bytes <= PART_SIZE;
export { RAW };
