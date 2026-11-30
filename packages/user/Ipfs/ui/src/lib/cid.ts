// The content id of a file, as the IPFS tools give it with
// `--cid-version=1 --raw-leaves --chunker=size-1048576`: the file is cut into
// parts of 1 MiB; a file of one part is that part's id, and a larger file's
// id is that of a small node listing its parts. Nothing here is specific to
// this network: the same bytes get the same id anywhere.

export const PART_SIZE = 1 << 20;

const RAW = 0x55;
const DAG_PB = 0x70;

const varint = (n: number): number[] => {
    const out: number[] = [];
    while (n >= 0x80) {
        out.push((n % 0x80) | 0x80);
        n = Math.floor(n / 0x80);
    }
    out.push(n);
    return out;
};

const ALPHABET = "abcdefghijklmnopqrstuvwxyz234567";

const base32 = (bytes: Uint8Array): string => {
    let out = "";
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

const sha256 = async (data: BufferSource): Promise<Uint8Array> =>
    new Uint8Array(await crypto.subtle.digest("SHA-256", data));

const cidBytes = (codec: number, digest: Uint8Array): number[] => [
    1,
    codec,
    0x12,
    0x20,
    ...digest,
];

const cidText = (codec: number, digest: Uint8Array): string =>
    "b" + base32(new Uint8Array(cidBytes(codec, digest)));

export interface FileId {
    cid: string;
    /** The node listing the parts, for a file of more than one part. */
    root?: Uint8Array;
    parts: number;
}

/** Works out a file's content id, reading it one part at a time. */
export const idOfFile = async (
    file: Blob,
    progress?: (done: number) => void,
): Promise<FileId> => {
    if (file.size <= PART_SIZE) {
        const digest = await sha256(await file.arrayBuffer());
        progress?.(file.size);
        return { cid: cidText(RAW, digest), parts: 1 };
    }
    const links: number[] = [];
    const sizes: number[] = [];
    let parts = 0;
    for (let at = 0; at < file.size; at += PART_SIZE) {
        const part = file.slice(at, at + PART_SIZE);
        const digest = await sha256(await part.arrayBuffer());
        const id = cidBytes(RAW, digest);
        // PBLink { Hash = 1, Name = 2 (empty), Tsize = 3 }
        const link = [
            0x0a,
            ...varint(id.length),
            ...id,
            0x12,
            0x00,
            0x18,
            ...varint(part.size),
        ];
        links.push(0x12, ...varint(link.length), ...link);
        sizes.push(0x20, ...varint(part.size));
        ++parts;
        progress?.(Math.min(at + PART_SIZE, file.size));
    }
    // UnixFS Data { Type = file (2), filesize, blocksizes }
    const fs = [0x08, 0x02, 0x18, ...varint(file.size), ...sizes];
    const root = new Uint8Array([...links, 0x0a, ...varint(fs.length), ...fs]);
    return { cid: cidText(DAG_PB, await sha256(root)), root, parts };
};

/** Whether `text` looks like a content id of a file (checked fully by the plugin). */
export const looksLikeCid = (text: string): boolean =>
    /^baf(kre|ybe)i[a-z2-7]{52}$/.test(text);
