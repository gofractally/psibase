// A PLACE FILES ARE KEPT, as one interface: the chain (every node), a host,
// this device. The Files page lists, copies and moves between any two of
// them through this and nothing else; Mail and Chat can use it the same way.
//
// A file is known everywhere by the content id of its PLAIN bytes (`cid`:
// ./cid.ts). A place may keep other bytes (a host keeps them sealed, the
// chain may keep them compressed); what `get` hands out is the file.

export type StoreKind = "chain" | "host" | "device";

export type FileInfo = {
    /** `folder/name`: no leading `/`. */
    path: string;
    size: number;
    /** The content id of the file's plain bytes; "" where the place has not been asked to compute it. */
    cid: string;
    /** Kept so that the place itself cannot read it. */
    sealed: boolean;
    /** When it was put there (milliseconds); 0: not known. */
    time: number;
};

export type Usage = {
    /** Bytes kept there for this account. */
    bytes: number;
    files: number;
    /** The most it may hold; 0: no bound is known. */
    quota: number;
    /** A line of plain words about what it costs; "": nothing to say. */
    price: string;
};

/** A file's bytes, in order, in pieces of any size. */
export type Bytes = AsyncIterable<Uint8Array>;

export type PutOptions = {
    /** A host: keep it so the host cannot read it (the default). Elsewhere ignored. */
    sealed?: boolean;
    /** Bytes written so far, of the file's size. */
    onProgress?: (done: number) => void;
    /** The content id the bytes must have: a `put` that ends with another id fails and keeps nothing. */
    expect?: string;
    /** A host: a put of the same file that was cut off, to go on from (what `onPart` last said). */
    resume?: PutResume;
    /**
     * A host: told BEFORE each part is stored, with what to keep to go on after a cut. With it, a put that is cut
     * off keeps the parts it stored (they are the caller's to continue or to abandon).
     */
    onPart?: (state: PutResume) => void;
};

/**
 * A put at a host, as far as it got: the file's sealed key (hex; "": unsealed) and its parts' content ids in order.
 * The parts are of the bytes as stored, so going on stores only what is missing: no part is sent twice.
 */
export type PutResume = { sealedKey: string; parts: string[] };

export interface Store {
    /** Unique among the stores of a page: "chain", "device", "host:<domain>". */
    readonly id: string;
    readonly kind: StoreKind;
    /** What the person sees: "local", the network's name, a host's domain. */
    readonly name: string;
    /** Every file under `prefix` ("" all), in the order of their paths. */
    list(prefix?: string): Promise<FileInfo[]>;
    /** One file, or null: it is not there. An ordinary answer. */
    stat(path: string): Promise<FileInfo | null>;
    /** The file's bytes, each piece checked against what the place recorded. Fails if the file is not there. */
    get(path: string): Bytes;
    /** Puts a file of `size` bytes at `path`, in place of what is there. Answers what is now there. */
    put(path: string, size: number, bytes: Bytes, options?: PutOptions): Promise<FileInfo>;
    delete(path: string): Promise<void>;
    /** The content id of everything kept here (a host: the root it holds, signed by both); "": none. */
    root(): Promise<string>;
    stats(): Promise<Usage>;
}

/** A state a place can be in that is not a failure of the person's: the page says it in plain words. */
export class StoreState extends Error {
    constructor(
        /** "no-roots" | "not-verified" | "catching-up" | "not-set-up" | "no-vault" | "not-approved" | "not-a-host" | "over-quota" | "changed" | "declined" (the person did not approve it) | "went-back" (the host answers an older root, or none, than this device has seen) */
        readonly state: string,
        message: string,
    ) {
        super(message);
    }
}

/** All the bytes of a small file. */
export const collect = async (bytes: Bytes): Promise<Uint8Array> => {
    const pieces: Uint8Array[] = [];
    let size = 0;
    for await (const piece of bytes) {
        pieces.push(piece);
        size += piece.length;
    }
    const out = new Uint8Array(size);
    let at = 0;
    for (const piece of pieces) {
        out.set(piece, at);
        at += piece.length;
    }
    return out;
};

/** Bytes that are all here, as pieces of at most `piece` bytes. */
export async function* pieces(bytes: Uint8Array, piece = 1048576): Bytes {
    for (let at = 0; at < bytes.length; at += piece) yield bytes.subarray(at, Math.min(at + piece, bytes.length));
}

/** The same bytes in pieces of exactly `size` (the last one shorter). */
export async function* rechunk(bytes: Bytes, size: number): Bytes {
    let held = new Uint8Array(size);
    let have = 0;
    for await (const piece of bytes) {
        let at = 0;
        while (at < piece.length) {
            const take = Math.min(size - have, piece.length - at);
            held.set(piece.subarray(at, at + take), have);
            have += take;
            at += take;
            if (have === size) {
                yield held;
                held = new Uint8Array(size);
                have = 0;
            }
        }
    }
    if (have > 0) yield held.subarray(0, have);
}

export const validPath = (path: string): boolean =>
    path.length > 0 && path.length <= 1024 && path.split("/").every((name) => name !== "" && name !== "." && name !== "..");
