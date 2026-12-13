// CONTENT IDS: the id of a byte string or of a stream of bytes, as the
// chain's own Files (the `ipfs` service) and the IPFS tools compute it.
// IPFS profile unixfs-v1-2025: CID version 1, sha2-256, raw leaves; a file
// of at most 1,048,576 bytes is one raw chunk, and a larger one is a
// balanced dag-pb UnixFS tree, 1,024 links a node, over chunks of exactly
// that size. Written as text: `b`, then base32 in lower case, no padding
// (59 characters).
//
// The id of a file's PLAIN bytes is what says two copies are the same
// file, wherever they are kept; and it is the handle Files gives the same
// bytes. ONE IMPLEMENTATION for every page and for the supervisor: nothing
// else in the tree computes one in TypeScript.
//
// It needs `crypto.subtle` (a page, a worker, Node) and nothing else.

export const CHUNK = 1048576;
export const LINKS = 1024;
const RAW = 0x55;
const DAG_PB = 0x70;

export const sha256 = async (bytes: Uint8Array): Promise<Uint8Array> =>
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource));

/** The 36 bytes of a content id. */
export const cidBytes = (codec: number, digest: Uint8Array): Uint8Array => {
    const out = new Uint8Array(36);
    out.set([1, codec, 0x12, 32]);
    out.set(digest, 4);
    return out;
};

const ALPHABET = "abcdefghijklmnopqrstuvwxyz234567";

/** A content id as text: `b`, then base32 in lower case, no padding. */
export const cidText = (cid: Uint8Array): string => {
    let out = "b";
    let bits = 0;
    let value = 0;
    for (const byte of cid) {
        value = (value << 8) | byte;
        bits += 8;
        while (bits >= 5) {
            out += ALPHABET[(value >>> (bits - 5)) & 31];
            bits -= 5;
        }
    }
    if (bits > 0) out += ALPHABET[(value << (5 - bits)) & 31];
    return out;
};

/** The 36 bytes of a content id written as text; null: it is not one. */
export const cidFromText = (text: string): Uint8Array | null => {
    if (text.length !== 59 || text[0] !== "b") return null;
    const out = new Uint8Array(36);
    let bits = 0;
    let value = 0;
    let at = 0;
    for (let i = 1; i < text.length; i++) {
        const digit = ALPHABET.indexOf(text[i]);
        if (digit < 0) return null;
        value = (value << 5) | digit;
        bits += 5;
        if (bits >= 8) {
            if (at >= 36) return null;
            out[at++] = (value >>> (bits - 8)) & 255;
            bits -= 8;
        }
    }
    if (at !== 36 || out[0] !== 1 || (out[1] !== RAW && out[1] !== DAG_PB) || out[2] !== 0x12 || out[3] !== 32) return null;
    // Only the one way of writing it: what it is written back as.
    return cidText(out) === text ? out : null;
};

/** The id of one block of bytes as it is (a chunk). */
export const rawCid = async (bytes: Uint8Array): Promise<Uint8Array> =>
    cidBytes(RAW, await sha256(bytes));

type Link = { cid: Uint8Array; size: number; tsize: number };

const varint = (out: number[], value: number) => {
    // (Sizes pass 2^31: no bit operators.)
    while (value >= 0x80) {
        out.push((value % 0x80) | 0x80);
        value = Math.floor(value / 0x80);
    }
    out.push(value);
};

/** A UnixFS file node over `links`, as the tools write it (core/src/lib.rs `file_node`). */
const fileNode = (links: Link[]): Uint8Array => {
    const out: number[] = [];
    for (const link of links) {
        const body: number[] = [0x0a, 36, ...link.cid, 0x12, 0x00, 0x18];
        varint(body, link.tsize);
        out.push(0x12);
        varint(out, body.length);
        for (const b of body) out.push(b);
    }
    const data: number[] = [0x08, 0x02, 0x18];
    varint(data, links.reduce((sum, link) => sum + link.size, 0));
    for (const link of links) {
        data.push(0x20);
        varint(data, link.size);
    }
    out.push(0x0a);
    varint(out, data.length);
    for (const b of data) out.push(b);
    return Uint8Array.from(out);
};

/**
 * The content id of a file, from its bytes in any pieces, in order. Keeps
 * one chunk and the links, never the file.
 */
export class FileId {
    private held: Uint8Array[] = [];
    private heldBytes = 0;
    private leaves: Link[] = [];
    size = 0;

    async add(bytes: Uint8Array): Promise<void> {
        this.size += bytes.length;
        let at = 0;
        while (at < bytes.length) {
            const take = Math.min(CHUNK - this.heldBytes, bytes.length - at);
            this.held.push(bytes.subarray(at, at + take));
            this.heldBytes += take;
            at += take;
            // A full chunk is closed only when more follows: the last one may be full.
            if (this.heldBytes === CHUNK && at < bytes.length) await this.close();
        }
    }

    private async close(): Promise<void> {
        const chunk = new Uint8Array(this.heldBytes);
        let at = 0;
        for (const piece of this.held) {
            chunk.set(piece, at);
            at += piece.length;
        }
        this.leaves.push({ cid: await rawCid(chunk), size: chunk.length, tsize: chunk.length });
        this.held = [];
        this.heldBytes = 0;
    }

    /** The id, as text. Nothing more may be added. */
    async finish(): Promise<string> {
        if (this.heldBytes > 0 || this.leaves.length === 0) await this.close();
        let level = this.leaves;
        while (level.length > 1) {
            const above: Link[] = [];
            for (let at = 0; at < level.length; at += LINKS) {
                const links = level.slice(at, at + LINKS);
                const node = fileNode(links);
                above.push({
                    cid: cidBytes(DAG_PB, await sha256(node)),
                    size: links.reduce((sum, link) => sum + link.size, 0),
                    tsize: node.length + links.reduce((sum, link) => sum + link.tsize, 0),
                });
            }
            level = above;
        }
        return cidText(level[0].cid);
    }
}

/**
 * THE TOP BLOCK OF A FILE KEPT UNSEALED IN `parts` (its chunks, in order, each `CHUNK` long but the last): the
 * block a host reads the file's parts from when anyone asks for the file by its id. null: the file is one part
 * (that part is the file, and its id the file's), or has more parts than one top block names.
 */
export const fileTop = async (parts: Uint8Array[], size: number): Promise<{ cid: Uint8Array; block: Uint8Array } | null> => {
    if (parts.length < 2 || parts.length > LINKS) return null;
    const sizes = parts.map((_, i) => (i < parts.length - 1 ? CHUNK : size - CHUNK * (parts.length - 1)));
    const block = fileNode(parts.map((cid, i) => ({ cid, size: sizes[i], tsize: sizes[i] })));
    return { cid: cidBytes(DAG_PB, await sha256(block)), block };
};

/** The content id of bytes that are all here. */
export const fileCid = async (bytes: Uint8Array): Promise<string> => {
    const id = new FileId();
    await id.add(bytes);
    return id.finish();
};
