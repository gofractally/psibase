// Files kept AT A HOST (`x-files`; packages/local/XFiles/XFILES.md).
//
// Who the host is, every signature and every key are the client plugin's
// (`HostKeys`: ../../../client-plugin/api/src/hosts.rs); every request goes
// through the one seam (./seam.ts). This file moves bytes: it cuts a file
// into parts, seals each with the file's own content key, stores them by
// content id, and keeps the account's list of files there as one sealed
// block whose id is the account's signed root.
import { CHUNK, FileId, cidFromText, cidText, rawCid } from "./cid";
import { NotAllowed, type HostAnswer, type Seam } from "./seam";
import { type Bytes, type FileInfo, type PutOptions, type Store, StoreState, type Usage, rechunk, validPath } from "./types";

/** A file of the account's tree at a host (`HostFile` of the plugin). */
export type HostFile = {
    path: string;
    size: number;
    cid: string;
    /** Empty: stored unsealed. */
    sealedKey: Uint8Array;
    parts: Uint8Array[];
    time: number;
};

export type Opening = { state: string; why: string; host: string; body: Uint8Array; expires: number };
export type Seen = { state: string; why: string; root: Uint8Array; sequence: number; bytes: number; files: number; hostBytes: number };

/** The client plugin's hosts module, with bytes as bytes. */
export interface HostKeys {
    hello(domain: string): Promise<Uint8Array>;
    open(domain: string, answer: Uint8Array): Promise<Opening>;
    root(domain: string, last: Uint8Array, root: Uint8Array, bytes: number, files: number): Promise<Uint8Array>;
    seen(domain: string, sent: Uint8Array, ack: Uint8Array): Promise<Seen>;
    /** null: the account has no key roots. */
    sealKeys(count: number): Promise<{ key: Uint8Array; sealed: Uint8Array }[] | null>;
    openKeys(sealed: Uint8Array[]): Promise<Uint8Array[]>;
    treeSeal(files: HostFile[]): Promise<Uint8Array | null>;
    treeOpen(block: Uint8Array): Promise<HostFile[] | null>;
}

/** What the host says it keeps and charges (`Stats`). Prices are the host's row on chain, in the token's smallest unit. */
export type HostStats = {
    bytes: number;
    blocks: number;
    files: number;
    storagePrice: string;
    netPrice: string;
    cpuPrice: string;
    creditLimit: string;
    bytesIn: number;
    bytesOut: number;
    requests: number;
    /** The most bytes the host keeps for the account. */
    quota: number;
};

const NONE = new Uint8Array();
/** A sealed part's plain bytes: a block is at most 1 MiB, and sealing adds 16. */
export const SEALED_PART = CHUNK - 16;
const PART_LABEL = new TextEncoder().encode("x-files.part.v1");

const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
const num = (value: unknown): number => (typeof value === "string" ? Number(value) : typeof value === "number" ? value : 0);

const partNonce = (index: number): Uint8Array => {
    const nonce = new Uint8Array(12);
    new DataView(nonce.buffer).setUint32(8, index);
    return nonce;
};

const aesKey = (key: Uint8Array) => crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, ["encrypt", "decrypt"]);

/** A host's answer that is not "done": a state the page words, or a failure. */
const refusal = (domain: string, answer: HostAnswer, doing: string): Error => {
    if (answer.status === 503 && answer.state) return new StoreState(answer.state, text(answer.body));
    if (answer.status === 507) return new StoreState("over-quota", text(answer.body));
    if (answer.status === 403 && text(answer.body).includes("no key roots")) return new StoreState("no-roots", text(answer.body));
    return new Error(`${domain}, ${doing}: ${answer.status} ${text(answer.body).slice(0, 200)}`);
};

export class HostStore implements Store {
    readonly id: string;
    readonly kind = "host" as const;
    readonly name: string;
    /** The host's account, once verified. */
    account = "";

    private token = "";
    private expires = 0;
    private files: HostFile[] | null = null;
    private lastAck: Uint8Array = NONE;
    private rootCid: Uint8Array = NONE;

    constructor(
        readonly domain: string,
        private seam: Seam,
        private keys: HostKeys,
        private now: () => number = () => Date.now(),
    ) {
        this.id = `host:${domain}`;
        this.name = domain;
    }

    /**
     * IS THIS THE HOST THE CHAIN SAYS, and a session with it. Always before
     * anything is sent: on first contact and for each new session. The key
     * is the one on chain, read by the plugin through the person's own node.
     */
    async connect(): Promise<void> {
        if (this.token && this.now() < this.expires - 60_000) return;
        this.token = "";
        const hello = await this.keys.hello(this.domain);
        const answer = await this.seam.ask(this.domain, { method: "POST", path: "/challenge", body: hello });
        if (answer.status !== 200) {
            if (answer.status === 503 && answer.state) throw new StoreState(answer.state, text(answer.body));
            throw new StoreState("not-verified", `the node at ${this.domain} did not answer the question (${answer.status})`);
        }
        const opening = await this.keys.open(this.domain, answer.body);
        if (opening.state !== "ok") {
            this.seam.forget(this.domain);
            throw new StoreState(opening.state, opening.why);
        }
        this.account = opening.host;
        this.seam.markVerified(this.domain);
        const session = await this.seam.send(this.domain, { method: "POST", path: "/session", body: opening.body, json: true });
        if (session.status !== 200) throw refusal(this.domain, session, "opening a session");
        const got = JSON.parse(text(session.body)) as { token: string; expires_ms: number | string };
        this.token = got.token.toLowerCase();
        this.expires = num(got.expires_ms);
    }

    private async call(method: "GET" | "POST", path: string, body?: Uint8Array, json = false): Promise<HostAnswer> {
        await this.connect();
        let answer = await this.seam.send(this.domain, { method, path, body, token: this.token, json });
        if (answer.status === 401) {
            // The session ended at the host: verify again, once.
            this.token = "";
            await this.connect();
            answer = await this.seam.send(this.domain, { method, path, body, token: this.token, json });
        }
        return answer;
    }

    /** The account's files here, from the root the host holds: signed by the account, countersigned by the host's key on chain. */
    private async tree(): Promise<HostFile[]> {
        if (this.files) return this.files;
        const answer = await this.call("GET", "/root");
        if (answer.status === 404) {
            this.lastAck = NONE;
            this.rootCid = NONE;
            return (this.files = []);
        }
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the root");
        const seen = await this.keys.seen(this.domain, NONE, answer.body);
        if (seen.state !== "ok") throw new StoreState("not-verified", `${this.domain} answered a root that does not check: ${seen.why}`);
        this.lastAck = answer.body;
        this.rootCid = seen.root;
        if (seen.root.length === 0) return (this.files = []);
        const block = await this.block(seen.root);
        const files = await this.keys.treeOpen(block);
        if (!files) throw new StoreState("not-verified", `${this.domain} holds a list of files that is not this account's`);
        return (this.files = files);
    }

    /** A block by its id, checked to be the bytes the id names. */
    private async block(cid: Uint8Array): Promise<Uint8Array> {
        const answer = await this.call("GET", `/block/${cidText(cid)}`);
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading a part");
        const is = await rawCid(answer.body);
        if (is.length !== cid.length || is.some((b, i) => b !== cid[i])) throw new Error(`${this.domain} answered bytes that are not the part that was asked for`);
        return answer.body;
    }

    private async store(block: Uint8Array): Promise<Uint8Array> {
        const cid = await rawCid(block);
        const answer = await this.call("POST", `/block/${cidText(cid)}`, block);
        if (answer.status !== 200 && answer.status !== 201) throw refusal(this.domain, answer, "storing a part");
        return cid;
    }

    private async drop(cids: Uint8Array[]): Promise<void> {
        // What the new list no longer names. A part that stays (a host that did not answer) costs space, never a file.
        for (const cid of cids) await this.call("POST", `/delete/${cidText(cid)}`).catch(() => undefined);
    }

    /** Stores the new list and moves the root to it: one signed update, checked. */
    private async commit(files: HostFile[], dropped: Uint8Array[]): Promise<void> {
        const sorted = [...files].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
        const block = await this.keys.treeSeal(sorted);
        if (!block) throw new StoreState("no-roots", "this account has published no key roots");
        const cid = await this.store(block);
        const update = await this.keys.root(this.domain, this.lastAck, cid, sorted.reduce((sum, f) => sum + f.size, 0), sorted.length);
        const answer = await this.call("POST", "/root", update);
        if (answer.status === 409) {
            // The root moved elsewhere (another device): what is here is read again; the caller tries again.
            this.files = null;
            await this.drop([cid]);
            throw new StoreState("changed", "your files at this host changed on another device: try again");
        }
        if (answer.status !== 200) throw refusal(this.domain, answer, "updating the root");
        const seen = await this.keys.seen(this.domain, update, answer.body);
        if (seen.state !== "ok") throw new StoreState("not-verified", `${this.domain} did not confirm the update: ${seen.why}`);
        const old = this.rootCid;
        this.lastAck = answer.body;
        this.rootCid = cid;
        this.files = sorted;
        const kept = new Set(sorted.flatMap((f) => f.parts.map(cidText)));
        kept.add(cidText(cid));
        await this.drop([...dropped, ...(old.length ? [old] : [])].filter((c) => !kept.has(cidText(c))));
    }

    private info(file: HostFile): FileInfo {
        return { path: file.path, size: file.size, cid: file.cid, sealed: file.sealedKey.length > 0, time: file.time };
    }

    async list(prefix = ""): Promise<FileInfo[]> {
        return (await this.tree()).filter((f) => f.path.startsWith(prefix)).map((f) => this.info(f));
    }

    async stat(path: string): Promise<FileInfo | null> {
        const file = (await this.tree()).find((f) => f.path === path);
        return file ? this.info(file) : null;
    }

    async *get(path: string): Bytes {
        const file = (await this.tree()).find((f) => f.path === path);
        if (!file) throw new Error(`${path} is not at ${this.domain}`);
        let key: CryptoKey | null = null;
        if (file.sealedKey.length) {
            const [opened] = await this.keys.openKeys([file.sealedKey]);
            if (!opened || opened.length !== 32) throw new StoreState("no-vault", `${path} was sealed for another key than this device's`);
            key = await aesKey(opened);
        }
        for (let index = 0; index < file.parts.length; index++) {
            const block = await this.block(file.parts[index]);
            yield key
                ? new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: partNonce(index) as BufferSource, additionalData: PART_LABEL as BufferSource }, key, block as BufferSource))
                : block;
        }
    }

    async put(path: string, size: number, bytes: Bytes, options: PutOptions = {}): Promise<FileInfo> {
        if (!validPath(path)) throw new Error("not a path");
        const files = await this.tree();
        const sealed = options.sealed ?? true;
        let sealedKey: Uint8Array = NONE;
        let key: CryptoKey | null = null;
        if (sealed) {
            // A fresh key for every put: a key never seals two different files.
            const made = await this.keys.sealKeys(1);
            if (!made) throw new StoreState("no-roots", "this account has published no key roots");
            sealedKey = made[0].sealed;
            key = await aesKey(made[0].key);
        }
        const id = new FileId();
        const parts: Uint8Array[] = [];
        let done = 0;
        try {
            let index = 0;
            for await (const piece of rechunk(bytes, sealed ? SEALED_PART : CHUNK)) {
                await id.add(piece);
                const block = key
                    ? new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: partNonce(index) as BufferSource, additionalData: PART_LABEL as BufferSource }, key, piece as BufferSource))
                    : piece;
                parts.push(await this.store(block));
                index++;
                done += piece.length;
                options.onProgress?.(done);
            }
            const cid = await id.finish();
            if (done !== size) throw new Error(`${path}: ${done} bytes came, not ${size}`);
            if (options.expect && options.expect !== cid) throw new Error(`${path}: what came is not the file (its content id differs)`);
            const file: HostFile = { path, size, cid, sealedKey, parts, time: this.now() };
            const old = files.find((f) => f.path === path);
            await this.commit([...files.filter((f) => f.path !== path), file], old ? old.parts : []);
            return this.info(file);
        } catch (error) {
            // Nothing of a put that did not finish is kept (unless another file names the same part).
            const kept = new Set((this.files ?? files).flatMap((f) => f.parts.map(cidText)));
            await this.drop(parts.filter((c) => !kept.has(cidText(c)))).catch(() => undefined);
            throw error;
        }
    }

    async delete(path: string): Promise<void> {
        const files = await this.tree();
        const file = files.find((f) => f.path === path);
        if (!file) return;
        await this.commit(
            files.filter((f) => f.path !== path),
            file.parts,
        );
    }

    async root(): Promise<string> {
        await this.tree();
        return this.rootCid.length ? cidText(this.rootCid) : "";
    }

    /** What the host itself says it keeps for the account, and its prices. */
    async hostStats(): Promise<HostStats> {
        const answer = await this.call("GET", "/stats", undefined, true);
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the numbers");
        const s = JSON.parse(text(answer.body)) as Record<string, unknown>;
        return {
            bytes: num(s.bytes),
            blocks: num(s.blocks),
            files: num(s.files),
            storagePrice: String(s.storage_price ?? "0"),
            netPrice: String(s.net_price ?? "0"),
            cpuPrice: String(s.cpu_price ?? "0"),
            creditLimit: String(s.credit_limit ?? "0"),
            bytesIn: num(s.bytes_in),
            bytesOut: num(s.bytes_out),
            requests: num(s.requests),
            quota: num(s.quota),
        };
    }

    async stats(): Promise<Usage> {
        const s = await this.hostStats();
        const files = await this.tree();
        return { bytes: s.bytes, files: files.length, quota: s.quota, price: s.storagePrice };
    }
}

export { NotAllowed, cidFromText };
