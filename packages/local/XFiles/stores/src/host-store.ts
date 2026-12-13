// Files kept AT A HOST (`x-files`; packages/local/XFiles/XFILES.md).
//
// Who the host is, every signature and every key are the client plugin's
// (`HostKeys`: ../../../client-plugin/api/src/hosts.rs); every request goes
// through the one seam (./seam.ts). This file moves bytes: it cuts a file
// into parts, seals each with the file's own content key, stores them by
// content id, and keeps the account's list of files there as one sealed
// block whose id is the account's signed root.
import { CHUNK, FileId, cidFromText, cidText, fileTop, rawCid } from "@psibase/common-lib/cid";
import { fromHex, toHex } from "./hex";
import { NotAllowed, type HostAnswer, type Seam } from "./seam";
import { type Bytes, type FileInfo, type PutOptions, type PutResume, type Store, StoreState, type Usage, rechunk, validPath } from "./types";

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

/** A block the host keeps for the account in the app, as the host lists it. */
export type KeptBlock = { cid: Uint8Array; size: number; read: number; readers: number; storedMs: number; held: boolean };
/** One page of that list; `nowMs` is the HOST's clock at the answer. */
export type Kept = { blocks: KeptBlock[]; more: boolean; nowMs: number };

/** A block is swept only when the account stored it MORE THAN this long ago, by the host's clock: 24 hours. */
export const SWEEP_AFTER_MS = 24 * 60 * 60 * 1000;
/** The most blocks one signed drop names (`xfiles_wire::LIST_PAGE`). */
const SWEEP_ORDER = 1000;
/** An app sweeps at a host at most this often. */
export const SWEEP_EVERY_MS = 24 * 60 * 60 * 1000;
/** Whether a sweep is due: `lastMs` is when this device last swept here (0: never), by its own clock. */
export const sweepDue = (lastMs: number, nowMs: number): boolean => lastMs === 0 || nowMs < lastMs || nowMs - lastMs >= SWEEP_EVERY_MS;

/**
 * THE BLOCKS A SWEEP DROPS (the same rule as `xfiles_wire::sweep::candidates`): what the host keeps, less what the
 * root names (`named`: ids as text), less blocks stored within the last 24 hours by the HOST's clock (a writer
 * stores a block first and names it afterwards) or with no time given, less blocks an outbox permission holds,
 * less blocks somebody else was let read (the app decides about those).
 */
export const sweepCandidates = (kept: KeptBlock[], named: Set<string>, nowMs: number): Uint8Array[] =>
    kept
        .filter((b) => !b.held && b.read === READ.list && b.readers === 0 && b.storedMs !== 0 && nowMs > b.storedMs && nowMs - b.storedMs > SWEEP_AFTER_MS && !named.has(cidText(b.cid)))
        .map((b) => b.cid);

/** The client plugin's hosts module, with bytes as bytes. */
export interface HostKeys {
    hello(domain: string): Promise<Uint8Array>;
    open(domain: string, answer: Uint8Array): Promise<Opening>;
    /**
     * The new list sealed, and the signed update that makes it the root. `last`: the host's last answer for the
     * root; `tree`: the block of the list it names. The plugin opens that list itself, and where a file that was
     * kept is no longer kept the person is asked BY THE CLIENT (not by this page) before anything is signed
     * (refused: an error whose text says "declined"). null: the account has no key roots.
     */
    treeRoot(domain: string, last: Uint8Array, tree: Uint8Array, files: HostFile[]): Promise<{ block: Uint8Array; update: Uint8Array } | null>;
    /** The account's signed order to drop blocks: signed only for blocks the list the host holds now does not name. */
    dropBody(domain: string, last: Uint8Array, tree: Uint8Array, cids: Uint8Array[]): Promise<Uint8Array>;
    /** One page of the host's list of the account's blocks (`GET /blocks`, the bytes as they came), read. */
    keptBlocks(list: Uint8Array): Promise<Kept>;
    /** `ack` empty: the host says there is no root (believed only where this device never saw one). */
    seen(domain: string, sent: Uint8Array, ack: Uint8Array): Promise<Seen>;
    /** null: the account has no key roots. */
    sealKeys(count: number): Promise<{ key: Uint8Array; sealed: Uint8Array }[] | null>;
    openKeys(sealed: Uint8Array[]): Promise<Uint8Array[]>;
    treeOpen(block: Uint8Array): Promise<HostFile[] | null>;
    /**
     * The account's signed order for who may read ONE file of the list the host holds now (`READ`; for a list,
     * which accounts). Public (the owner pays for every read) is asked of the person by the client first.
     */
    permitBody(domain: string, last: Uint8Array, tree: Uint8Array, path: string, read: number, readers: string[]): Promise<Uint8Array>;
    /** The app these keys are the account's in (the app of every session they open): "ipfs" for Files. */
    readonly app: string;
    /** A host's signed statement, checked against the host's key on chain. */
    statement(domain: string, body: Uint8Array): Promise<Statement>;
}

/**
 * What an account used at a host in a month, as the host signed it (`xfiles_wire::Statement`). `state` "ok": the
 * signature is the host's key on chain and the charge is what these numbers give at these prices.
 */
export type Statement = {
    state: string;
    why?: string;
    /** Year * 100 + month. */
    period: number;
    /** The month is over: these numbers do not change again. */
    closed: boolean;
    bytes: number;
    blocks: number;
    /** Byte-milliseconds stored in the month (a decimal: it passes 2^53). */
    byteMs: string;
    bytesIn: number;
    bytesOut: number;
    publicOut: number;
    relayBytes: number;
    requests: number;
    storagePrice: number;
    netPrice: number;
    charge: number;
    /** What the host lets an account run up before it must have paid (its credit limit on chain). */
    grace: number;
    /** What the account had paid in advance and not used. null: the host reads no deposits (not built). */
    balance: number | null;
    /** The node's administrator carries this account. */
    unlimited: boolean;
    /** All the account had used at the host that the host had not drawn for, when the statement was made. */
    owed: number;
    /** What the host's key signed (hex): the digest a claim on chain names (`hosts`: `drawn`). */
    digest: string;
    rootSequence: number;
};

/** A host's relay for calls, as `RTCPeerConnection` takes it, and when to ask again (`xfiles_wire::Ice`). */
export type Ice = { urls: string[]; username: string; credential: string; expiresMs: number; refreshMs: number };

/** What the host says it keeps and charges (`Stats`). Prices are the host's row on chain, in the token's smallest unit. */
/** What one of the account's apps keeps and has used at a host in the month `period` (`AccountUse`). */
export type AppUse = { app: string; bytes: number; blocks: number; period: number; bytesIn: number; bytesOut: number; publicOut: number; relayBytes: number; requests: number; charge: string };
/** The account at a host in every app; amounts are digits in the token's smallest unit. `left`: balance + grace - owed. */
export type AccountUse = { account: string; apps: AppUse[]; storagePrice: string; netPrice: string; quota: number; owed: string; grace: string; balance: string | null; unlimited: boolean; left: string };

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
    /** What this month costs so far, in this app, at the host's prices. */
    charge: string;
    /** All the account has used at the host, in every app and month, that the host has not drawn for. */
    owed: string;
    /** The account's deposit with this host on chain, now. null: deposits are not set up on this network. */
    balance: string | null;
    /**
     * WHAT IS LEFT before the host stops answering reads: `balance + grace - owed` (never below 0; it does not
     * matter where `unlimited`). The host's `creditLimit`, in its listing, is what it lets any account run up.
     */
    left: string;
    /** What THIS account may run up before paying: the host's `creditLimit`, or what the node's administrator set for it. */
    grace: string;
    /** The node's administrator carries this account: it is never refused for what it used (it is still counted). */
    unlimited: boolean;
    /** Bytes of the account's PUBLIC files read by anybody else: the account pays for them. */
    publicOut: number;
    /** Bytes the host's relay carried for the account. */
    relayBytes: number;
};

/**
 * WHO MAY READ A FILE AT A HOST. "public": anyone, with no sign-in, AND ITS OWNER PAYS FOR THEIR READS (a page says
 * so when the person chooses it). "signed-in": anyone signed in at the host; the reader pays. "list": the accounts
 * named and the owner (none named: the owner alone, which is how every file is stored); the reader pays.
 */
export type ReadLevel = "public" | "signed-in" | "list";
export const READ: Record<ReadLevel, number> = { public: 1, "signed-in": 2, list: 3 };

const NONE = new Uint8Array();
/** A sealed part's plain bytes: a block is at most 1 MiB, and sealing adds 16. */
export const SEALED_PART = CHUNK - 16;
const PART_LABEL = new TextEncoder().encode("x-files.part.v1");

const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
const max0 = (n: bigint) => (n < 0n ? 0n : n);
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
    // (over-allowance; and at the read door: sign-in, not-listed.)
    if ([429, 401, 404].includes(answer.status) && answer.state) return new StoreState(answer.state, text(answer.body));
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
    /** The block of the list the root names, as the host holds it: what the plugin opens to see what a change loses. */
    private treeBlock: Uint8Array = NONE;
    /** Blocks nothing names, not yet dropped (the root had moved when the order was made): tried again next time. */
    private waiting: Uint8Array[] = [];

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

    private async call(method: "GET" | "POST", path: string, body?: Uint8Array, json = false, range?: string): Promise<HostAnswer> {
        await this.connect();
        let answer = await this.seam.send(this.domain, { method, path, body, token: this.token, json, range });
        if (answer.status === 401) {
            // The session ended at the host: verify again, once.
            this.token = "";
            await this.connect();
            answer = await this.seam.send(this.domain, { method, path, body, token: this.token, json, range });
        }
        return answer;
    }

    /** The account's files here, from the root the host holds: signed by the account, countersigned by the host's key on chain. */
    private async tree(): Promise<HostFile[]> {
        if (this.files) return this.files;
        const answer = await this.call("GET", "/root");
        if (answer.status === 404) {
            // "You keep nothing here" is believed only where this device never saw a root from this host.
            const none = await this.keys.seen(this.domain, NONE, NONE);
            if (none.state !== "ok") throw new StoreState(none.state, none.why);
            this.lastAck = NONE;
            this.rootCid = NONE;
            this.treeBlock = NONE;
            return (this.files = []);
        }
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the root");
        const seen = await this.keys.seen(this.domain, NONE, answer.body);
        if (seen.state === "went-back") throw new StoreState("went-back", seen.why);
        if (seen.state !== "ok") throw new StoreState("not-verified", `${this.domain} answered a root that does not check: ${seen.why}`);
        this.lastAck = answer.body;
        this.rootCid = seen.root;
        this.treeBlock = NONE;
        if (seen.root.length === 0) return (this.files = []);
        const block = await this.block(seen.root);
        this.treeBlock = block;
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

    /** Whether the host holds a part (one byte of it is asked for). */
    private async has(cid: Uint8Array): Promise<boolean> {
        const answer = await this.call("GET", `/block/${cidText(cid)}`, undefined, false, "bytes=0-0");
        if (answer.status === 200 || answer.status === 206) return true;
        if (answer.status === 404) return false;
        throw refusal(this.domain, answer, "asking for a part");
    }

    /** A put that was cut off and will not be continued: the parts it stored that no file names are taken away. */
    async abandon(resume: PutResume): Promise<void> {
        const kept = new Set((await this.tree()).flatMap((f) => f.parts.map(cidText)));
        await this.drop(resume.parts.filter((c) => !kept.has(c)).flatMap((c) => cidFromText(c) ?? []));
    }

    /**
     * Blocks the list no longer names are dropped by the account's signed order, which the plugin makes only for
     * blocks the list THE HOST HOLDS NOW does not name, at that root. Where the root moved meanwhile (another
     * device) nothing is dropped: they wait, and are looked at again against the list read next. A block that
     * stays costs space, never a file.
     */
    private async drop(cids: Uint8Array[]): Promise<void> {
        const all = new Map([...this.waiting, ...cids].map((c) => [cidText(c), c]));
        this.waiting = [...all.values()];
        if (!this.files || all.size === 0) return;
        const named = new Set(this.files.flatMap((f) => [...f.parts.map(cidText), f.cid]));
        if (this.rootCid.length) named.add(cidText(this.rootCid));
        const unnamed = this.waiting.filter((c) => !named.has(cidText(c)));
        this.waiting = [];
        if (unnamed.length === 0) return;
        try {
            const answer = await this.call("POST", "/drop", await this.keys.dropBody(this.domain, this.lastAck, this.treeBlock, unnamed));
            if (answer.status === 409) {
                this.files = null;
                this.waiting = unnamed;
            }
        } catch {
            this.waiting = unnamed;
        }
    }

    /**
     * THE SWEEP OF BLOCKS NO ROOT NAMES. A device that went away between a root move and its drop (a closed tab,
     * a crash) leaves blocks here that the list does not name; they cost room and nothing else removes them.
     * Any device of the account finds them: the host's own list of what it keeps (by pages), less what the list
     * of files read just now names, less blocks stored within 24 hours by the host's clock, blocks an outbox
     * permission holds and blocks somebody else may read. They go by the account's ordinary signed drop, which
     * the plugin signs for no block the list names and the host takes only while the root is still that one.
     * How many blocks went; where the root moved meanwhile, what went before that (the next sweep finds the
     * rest). At open or when idle (`sweepDue`), never while a file is being stored from this device for longer
     * than 24 hours. THE HOST NEVER SWEEPS.
     */
    async sweep(): Promise<number> {
        this.files = null;
        const files = await this.tree();
        const named = new Set(files.flatMap((f) => [...f.parts.map(cidText), f.cid]));
        if (this.rootCid.length) named.add(cidText(this.rootCid));
        const kept: KeptBlock[] = [];
        let nowMs = 0;
        for (let after = ""; ; ) {
            const answer = await this.call("GET", `/blocks${after ? `?after=${after}` : ""}`);
            if (answer.status !== 200) throw new Error(`${this.domain} did not list what it keeps (${answer.status})`);
            const page = await this.keys.keptBlocks(answer.body);
            nowMs = page.nowMs;
            const before = kept.length;
            const seen = new Set(kept.map((b) => cidText(b.cid)));
            for (const block of page.blocks) if (!seen.has(cidText(block.cid))) kept.push(block);
            // (A page that names nothing new ends the list, whatever it says of more.)
            if (!page.more || kept.length === before) break;
            after = cidText(kept[kept.length - 1].cid);
        }
        const candidates = sweepCandidates(kept, named, nowMs);
        let gone = 0;
        for (let at = 0; at < candidates.length; at += SWEEP_ORDER) {
            const answer = await this.call("POST", "/drop", await this.keys.dropBody(this.domain, this.lastAck, this.treeBlock, candidates.slice(at, at + SWEEP_ORDER)));
            if (answer.status === 409) {
                this.files = null;
                break;
            }
            if (answer.status !== 200) throw new Error(`${this.domain} did not take the sweep (${answer.status})`);
            // (Each was in the host's list a moment ago, and the order was taken whole.)
            gone += Math.min(SWEEP_ORDER, candidates.length - at);
        }
        return gone;
    }

    /** Stores the new list and moves the root to it: one signed update, checked. */
    private async commit(files: HostFile[], dropped: Uint8Array[]): Promise<void> {
        const sorted = [...files].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
        // The plugin seals the list and signs for the block it made: this page names no root. Where the change stops
        // keeping a file, the person is asked by the client first.
        let made: { block: Uint8Array; update: Uint8Array } | null;
        try {
            made = await this.keys.treeRoot(this.domain, this.lastAck, this.treeBlock, sorted);
        } catch (error) {
            const said = error instanceof Error ? error.message : String(error);
            if (/\bstale\b/.test(said)) {
                // This device has seen a later root than the one this store read (another tab, another store).
                this.files = null;
                throw new StoreState("changed", "your files at this host changed: try again");
            }
            if (/\bdeclined\b/.test(said)) throw new StoreState("declined", "you did not approve it");
            throw error;
        }
        if (!made) throw new StoreState("no-roots", "this account has published no key roots");
        const { block, update } = made;
        const cid = await this.store(block);
        const answer = await this.call("POST", "/root", update);
        if (answer.status === 409) {
            // The root moved elsewhere (another device): what is here is read again; the caller tries again. (The
            // list just stored waits to be dropped until the root has been read again.)
            this.files = null;
            this.waiting.push(cid);
            throw new StoreState("changed", "your files at this host changed on another device: try again");
        }
        if (answer.status !== 200) throw refusal(this.domain, answer, "updating the root");
        const seen = await this.keys.seen(this.domain, update, answer.body);
        if (seen.state !== "ok") throw new StoreState("not-verified", `${this.domain} did not confirm the update: ${seen.why}`);
        const old = this.rootCid;
        this.lastAck = answer.body;
        this.rootCid = cid;
        this.treeBlock = block;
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
        // GOING ON after a cut (`options.resume`): the same key (opened by the vault from its box) and the parts
        // already named. The bytes are read from the start again (the file's id is of all of them) and sealed
        // again: the same key, part number and bytes give the same block, so a part the host holds is not sent.
        let known: string[] = [];
        const resume = options.resume;
        if (resume && sealed === (resume.sealedKey !== "")) {
            if (!sealed) known = resume.parts;
            else {
                const box = fromHex(resume.sealedKey);
                const [opened] = await this.keys.openKeys([box]).catch(() => [undefined]);
                if (opened && opened.length === 32) {
                    sealedKey = box;
                    key = await aesKey(opened);
                    known = resume.parts;
                }
            }
        }
        const recorded = [...known];
        const keep = (): PutResume => ({ sealedKey: sealedKey.length ? toHex(sealedKey) : "", parts: [...recorded] });
        // What came is not the file that was to be stored: nothing of it is kept, and nothing is gone on from.
        let wrong = false;
        if (sealed && !key) {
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
                const part = await rawCid(block);
                if (index < known.length) {
                    // THE FILE IS NOT THE ONE THAT WAS BEGUN: nothing more is sealed with that key (a key and a part
                    // number never seal two different contents). What was stored is taken away; the next put begins anew.
                    if (known[index] !== cidText(part)) wrong = true;
                    if (wrong) throw new StoreState("changed", `${path} changed since its upload began: it is begun again`);
                    if (!(await this.has(part))) await this.store(block);
                } else {
                    // Written down BEFORE it is stored: a part the host may hold is always one the record names.
                    recorded.push(cidText(part));
                    options.onPart?.(keep());
                    await this.store(block);
                }
                parts.push(part);
                index++;
                done += piece.length;
                options.onProgress?.(done);
            }
            const cid = await id.finish();
            wrong = done !== size || (!!options.expect && options.expect !== cid);
            if (done !== size) throw new Error(`${path}: ${done} bytes came, not ${size}`);
            if (options.expect && options.expect !== cid) throw new Error(`${path}: what came is not the file (its content id differs)`);
            const file: HostFile = { path, size, cid, sealedKey, parts, time: this.now() };
            await this.change(path, file);
            return this.info(file);
        } catch (error) {
            // CUT OFF while storing, and the caller keeps the record (`onPart`): the parts stay, to go on from.
            if (options.onPart && !wrong) throw error;
            // Otherwise nothing of a put that did not finish is kept (unless another file names the same part).
            const kept = new Set((this.files ?? files).flatMap((f) => f.parts.map(cidText)));
            await this.drop([...new Set([...recorded, ...parts.map(cidText)])].filter((c) => !kept.has(c)).flatMap((c) => cidFromText(c) ?? [])).catch(() => undefined);
            options.onPart?.({ sealedKey: "", parts: [] });
            throw error;
        }
    }

    async delete(path: string): Promise<void> {
        await this.change(path, null);
    }

    /**
     * ONE PATH BECOMES `file` (null: it is gone), WHATEVER ANOTHER DEVICE WROTE MEANWHILE. The change is applied
     * to the list as the host holds it; a root move that is refused because another device moved it first is
     * read again, the change applied to THAT list, and asked again (at most 6 times, after a short random wait).
     * So: per path, the last writer holds; every other path stays as its writer left it.
     */
    private change(path: string, file: HostFile | null): Promise<void> {
        // One change at a time in this store: two begun together would each start from the same list, and the
        // second would move the root past the first with the first's file missing from it.
        const mine = this.changing.then(() => this.changeNow(path, file));
        this.changing = mine.catch(() => undefined);
        return mine;
    }
    private changing: Promise<void> = Promise.resolve();

    private async changeNow(path: string, file: HostFile | null): Promise<void> {
        for (let attempt = 0; ; attempt++) {
            const files = await this.tree();
            const old = files.find((f) => f.path === path);
            if (!file && !old) return;
            try {
                // What the file's going drops: its parts, and (a file others could read) the block that named them.
                const top = old && old.parts.length > 1 ? cidFromText(old.cid) : null;
                await this.commit([...files.filter((f) => f.path !== path), ...(file ? [file] : [])], old ? [...old.parts, ...(top ? [top] : [])] : []);
                return;
            } catch (error) {
                if (!(error instanceof StoreState && error.state === "changed") || attempt >= 5) throw error;
                await new Promise((resolve) => setTimeout(resolve, 10 + Math.random() * 40 * (attempt + 1)));
            }
        }
    }

    /**
     * BYTES `from`..`to` (inclusive) OF ONE OF THE ACCOUNT'S OWN FILES, sealed or not: only the parts that hold
     * them are fetched and opened.
     */
    async read(path: string, from: number, to: number): Promise<Uint8Array> {
        const file = (await this.tree()).find((f) => f.path === path);
        if (!file) throw new Error(`${path} is not at ${this.domain}`);
        const last = Math.min(to, file.size - 1);
        if (!(from >= 0 && from <= last)) return new Uint8Array();
        // The size of a part is asked of the first (one byte of it): every part but the last is of that size,
        // whoever wrote the file (this library's sealed parts are 1 MiB; the Rust store's, from a plugin, less).
        const first = await this.call("GET", `/block/${cidText(file.parts[0])}`, undefined, false, "bytes=0-0");
        const whole = first.size ?? (first.status === 200 ? first.body.length : 0);
        if ((first.status !== 200 && first.status !== 206) || !whole) throw refusal(this.domain, first, "asking for a part");
        const unit = whole - (file.sealedKey.length ? 16 : 0);
        let key: CryptoKey | null = null;
        if (file.sealedKey.length) {
            const [opened] = await this.keys.openKeys([file.sealedKey]);
            if (!opened || opened.length !== 32) throw new StoreState("no-vault", `${path} was sealed for another key than this device's`);
            key = await aesKey(opened);
        }
        const out = new Uint8Array(last - from + 1);
        for (let index = Math.floor(from / unit); index <= Math.floor(last / unit); index++) {
            const block = await this.block(file.parts[index]);
            const plain = key ? new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: partNonce(index) as BufferSource, additionalData: PART_LABEL as BufferSource }, key, block as BufferSource)) : block;
            const start = index * unit;
            const piece = plain.subarray(Math.max(0, from - start), Math.min(plain.length, last - start + 1));
            out.set(piece, Math.max(start, from) - from);
        }
        return out;
    }

    async root(): Promise<string> {
        await this.tree();
        return this.rootCid.length ? cidText(this.rootCid) : "";
    }

    /**
     * WHO MAY READ THIS FILE (`ReadLevel`), from now on; `readers`: for "list", the accounts beside the owner (none:
     * the owner alone again). Only a file stored unsealed is opened to anybody else: a sealed one is bytes nobody
     * else can open. Returns the content id it is read by, at `/v1/read/<account>/<app>/<id>` of the host
     * (`readAddress`); a file of several parts is read in ranges. The permission is the file's top block's: its
     * parts need none of their own.
     */
    async permit(path: string, level: ReadLevel, readers: string[] = []): Promise<string> {
        const file = (await this.tree()).find((f) => f.path === path);
        if (!file) throw new Error(`${path} is not at ${this.domain}`);
        const alone = level === "list" && readers.length === 0;
        if (file.sealedKey.length && !alone) throw new StoreState("sealed", `${path} is sealed: store it unsealed to let others read it`);
        // (A sealed file was never anybody else's: there is nothing to take back.)
        if (file.sealedKey.length) return file.cid;
        let top = file.parts[0];
        if (file.parts.length > 1) {
            const made = await fileTop(file.parts, file.size);
            if (!made) throw new StoreState("too-large", `${path} has more parts than a file others read may have`);
            if (cidText(made.cid) !== file.cid) throw new Error(`${path}: its parts do not make the file it is listed as`);
            if (!alone) {
                const stored = await this.call("POST", `/block/${cidText(made.cid)}`, made.block);
                if (stored.status !== 200 && stored.status !== 201) throw refusal(this.domain, stored, "storing the file's top part");
            }
            top = made.cid;
        }
        if (!top) throw new Error(`${path} is empty`);
        const order = await this.keys.permitBody(this.domain, this.lastAck, this.treeBlock, path, READ[level], readers).catch((error: unknown) => {
            if (/\bdeclined\b/.test(error instanceof Error ? error.message : String(error))) throw new StoreState("declined", "you did not approve it");
            throw error;
        });
        const answer = await this.call("POST", "/permission", order, true);
        if (answer.status !== 200) throw refusal(this.domain, answer, "saying who may read the file");
        const set = num((JSON.parse(text(answer.body)) as { blocks?: unknown }).blocks);
        // (The owner alone again: the block that named the parts may be gone already. It stays while the file is
        // listed, and goes with the file.)
        if (!(alone && file.parts.length > 1) && set !== 1) throw new Error(`${this.domain} does not hold ${path}`);
        return file.cid;
    }

    /**
     * BYTES OF ANOTHER ACCOUNT'S FILE that its owner lets this account read (or anyone signed in), asked with this
     * account's own session: `from`..`to` (inclusive; none: to where the part they begin in ends). Answers the
     * bytes and the file's whole size; the reader asks again from where they ended. Refused: `StoreState`
     * "not-listed" (not there, or not for this account), "over-allowance".
     */
    async readOf(owner: string, cid: string, from = 0, to?: number): Promise<{ bytes: Uint8Array; size: number }> {
        const answer = await this.call("GET", `/read/${owner}/${this.keys.app}/${cid}`, undefined, false, `bytes=${from}-${to ?? ""}`);
        if (answer.status !== 206 && answer.status !== 200) throw refusal(this.domain, answer, "reading the file");
        return { bytes: answer.body, size: answer.size ?? answer.body.length };
    }

    /** The host's signed statement of a month (`period`: year * 100 + month; none: the present one), checked. */
    async statement(period?: number): Promise<Statement> {
        const answer = await this.call("GET", `/statement${period ? `?period=${period}` : ""}`);
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the statement");
        const checked = await this.keys.statement(this.domain, answer.body);
        if (checked.state !== "ok") throw new StoreState("not-verified", `${this.domain} answered a statement that does not check: ${checked.why ?? ""}`);
        return checked;
    }

    /** The months a statement can be asked for, the present one last. */
    async statements(): Promise<number[]> {
        const answer = await this.call("GET", "/statements", undefined, true);
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the months");
        return ((JSON.parse(text(answer.body)) as { periods?: unknown[] }).periods ?? []).map(num);
    }

    /**
     * THE HOST'S RELAY FOR CALLS, if it runs one (null: it does not). ONE SOURCE of such servers among any the
     * person configured: a caller adds these to its list, and asks again `refreshMs` before `expiresMs`.
     */
    async ice(): Promise<Ice | null> {
        const answer = await this.call("GET", "/ice", undefined, true);
        if (answer.status === 404) return null;
        if (answer.status !== 200) throw refusal(this.domain, answer, "asking for the relay");
        const got = JSON.parse(text(answer.body)) as Record<string, unknown>;
        return { urls: (got.urls as string[]) ?? [], username: String(got.username ?? ""), credential: String(got.credential ?? ""), expiresMs: num(got.expires_ms), refreshMs: num(got.refresh_ms) };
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
            charge: String(s.charge ?? "0"),
            balance: s.balance === null || s.balance === undefined ? null : String(s.balance),
            owed: String(s.owed ?? "0"),
            left: String(max0(BigInt(String(s.balance ?? "0")) + BigInt(String(s.grace ?? s.credit_limit ?? "0")) - BigInt(String(s.owed ?? "0")))),
            grace: String(s.grace ?? s.credit_limit ?? "0"),
            unlimited: s.unlimited === true,
            publicOut: num(s.public_out),
            relayBytes: num(s.relay_bytes),
        };
    }

    /**
     * THE ACCOUNT AT THIS HOST IN EVERY APP (`GET /v1/account`, feature "account"): what each of the account's apps
     * keeps and has used here this month, and the account's owed, grace and balance. Answered to this app's
     * session whichever app it is: for one page that shows all a person pays a host.
     */
    async accountUse(): Promise<AccountUse> {
        const answer = await this.call("GET", "/account", undefined, true);
        if (answer.status !== 200) throw refusal(this.domain, answer, "reading the account's numbers");
        const s = JSON.parse(text(answer.body)) as Record<string, unknown>;
        const digits = (v: unknown) => String(v ?? "0");
        const balance = s.balance === null || s.balance === undefined ? null : digits(s.balance);
        return {
            account: digits(s.account),
            apps: (Array.isArray(s.apps) ? (s.apps as Record<string, unknown>[]) : []).map((a) => ({
                app: digits(a.app),
                bytes: num(a.bytes),
                blocks: num(a.blocks),
                period: num(a.period),
                bytesIn: num(a.bytes_in),
                bytesOut: num(a.bytes_out),
                publicOut: num(a.public_out),
                relayBytes: num(a.relay_bytes),
                requests: num(a.requests),
                charge: digits(a.charge),
            })),
            storagePrice: digits(s.storage_price),
            netPrice: digits(s.net_price),
            quota: num(s.quota),
            owed: digits(s.owed),
            grace: digits(s.grace),
            balance,
            unlimited: s.unlimited === true,
            left: String(max0(BigInt(balance ?? "0") + BigInt(digits(s.grace)) - BigInt(digits(s.owed)))),
        };
    }

    async stats(): Promise<Usage> {
        const s = await this.hostStats();
        const files = await this.tree();
        return { bytes: s.bytes, files: files.length, quota: s.quota, price: s.storagePrice };
    }
}

export { NotAllowed, cidFromText };

/**
 * Where a file of `account`'s at a host is read by whoever its owner lets (`permit`): `type` is the content type to
 * show it as (a video's, an image's). A PUBLIC file plays from this address as it is (a `src`). One that is not
 * needs the reader's session with each request (`HostStore.readOf`): a plain `src` cannot carry it.
 */
export const readAddress = (domain: string, account: string, app: string, cid: string, type = ""): string =>
    `https://x-files.${domain}/v1/read/${account}/${app}/${cid}${type ? `?type=${encodeURIComponent(type)}` : ""}`;
