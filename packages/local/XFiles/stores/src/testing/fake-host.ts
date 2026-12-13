// A host and the client plugin's hosts module, played for the tests of the
// store library. THE CRYPTOGRAPHY IS NOT HERE (the plugin's own tests and
// x-files' hold that): a "signature" is a word, a "sealed" key is the key
// with a mark. What is real is everything the page's code decides: which
// requests leave and to whom, the parts and their ids, the list of files,
// the sequence of roots, what is cleaned up, what is refused.
import { cidFromText, cidText, rawCid } from "@psibase/common-lib/cid";
import type { HostFile, HostKeys, Kept, Opening, Seen, Statement } from "../host-store";
import type { HostAnswer, HostRequest, Transport } from "../seam";

const enc = (value: unknown) => new TextEncoder().encode(JSON.stringify(value));
const dec = <T>(bytes: Uint8Array) => JSON.parse(new TextDecoder().decode(bytes)) as T;
const hex = (bytes: Uint8Array) => [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16));
const words = (status: number, message: string, state = ""): HostAnswer => ({ status, state, body: new TextEncoder().encode(message) });

type RootRecord = { account: string; host: string; domain: string; root: string; sequence: number; bytes: number; files: number };

export class FakeHost {
    blocks = new Map<string, Uint8Array>();
    /** When each block was FIRST stored, by this host's clock; the blocks an outbox permission holds; the list's page. */
    stored = new Map<string, number>();
    held = new Set<string>();
    page = 1000;
    root: { record: RootRecord; countersigned: string } | null = null;
    tokens = new Map<string, number>();
    quota = 1 << 30;
    /** The blocks anyone may read. */
    /** Who may read a block that is not its owner's alone: the level (`READ`), and for a list its accounts. */
    permitted = new Map<string, { read: number; readers: string[] }>();
    /** When the last permission taken was signed: only a later one is taken. */
    lastPermit = 0;
    /** What its statement says is charged; the key it signs statements with, where that is not its own. */
    charge = 0;
    signsWith: string | null = null;
    /** Its relay's addresses, if it runs one. */
    relay: string[] | null = null;
    /** "": it answers. Else its `X-Files-State`. */
    state = "";
    /** The account it says it is, and the key it "signs" with. */
    constructor(
        readonly domain: string,
        public account: string,
        public key: string,
        public now: () => number = () => Date.now(),
    ) {}
    requests: string[] = [];
    private next = 1;

    get used() {
        return [...this.blocks.values()].reduce((sum, b) => sum + b.length, 0);
    }

    transport: Transport = async (domain: string, request: HostRequest): Promise<HostAnswer> => {
        if (domain !== this.domain) throw new Error(`nothing answers at ${domain}`);
        this.requests.push(`${request.method} ${request.path}`);
        if (request.path === "/ping") return words(200, "");
        if (this.state && ["/challenge", "/session", "/root"].includes(request.path) && request.method === "POST") return words(503, "this host is catching up with the network", this.state);
        if (request.path === "/challenge") {
            const asked = dec<{ nonce: string }>(request.body!);
            return { status: 200, state: "", body: enc({ account: this.account, domain: this.domain, nonce: asked.nonce, hostNonce: `h${this.next++}`, signedBy: this.key }) };
        }
        if (request.path === "/session") {
            const statement = dec<{ host: string; domain: string; account: string; expires: number; signedBy: string }>(request.body!);
            if (statement.host !== this.account || statement.domain !== this.domain) return words(403, "this statement is for another host");
            if (statement.account === "rootless") return words(403, "this account has published no key roots: it cannot use a host yet");
            const token = `aa${(this.next++).toString(16).padStart(6, "0")}`;
            this.tokens.set(token, statement.expires);
            return { status: 200, state: "", body: enc({ token: token.toUpperCase(), expires_ms: statement.expires }) };
        }
        const expires = this.tokens.get(request.token ?? "");
        if (!expires || expires <= this.now()) return words(401, "sign in to this host");
        const block = /^\/(block)\/(.+)$/.exec(request.path);
        if (block) {
            const cid = cidFromText(block[2]);
            if (!cid) return words(400, "not a content id");
            if (request.method === "GET") {
                const have = this.blocks.get(block[2]);
                return have ? { status: 200, state: "", body: have } : words(404, "");
            }
            // (A block is the bytes its id's digest names, whichever kind of block it is.)
            if (hex((await rawCid(request.body!)).subarray(4)) !== hex(cid.subarray(4))) return words(400, "the bytes are not the id's");
            if (this.blocks.has(block[2])) return words(200, "");
            if (this.used + request.body!.length > this.quota) return words(507, "over the quota this host gives an account");
            this.blocks.set(block[2], request.body!.slice());
            this.stored.set(block[2], this.now());
            return words(201, "");
        }
        if (request.path === "/root" && request.method === "GET") return this.root ? { status: 200, state: "", body: enc(this.root) } : words(404, "");
        if (request.path === "/root") {
            const update = dec<{ record: RootRecord }>(request.body!);
            if (update.record.sequence !== (this.root?.record.sequence ?? 0) + 1) return words(409, "not the next update: read the root again");
            if (update.record.root && !this.blocks.has(update.record.root)) return words(400, "the root is not stored");
            this.root = { record: update.record, countersigned: this.key };
            return { status: 200, state: "", body: enc(this.root) };
        }
        if (request.path === "/drop") {
            // Only the account's signed order, made at the root this host still holds: never "whatever is unnamed".
            const order = dec<{ drop?: { sequence: number; cids: string[] }; by?: string }>(request.body!);
            if (!order.drop || !order.by) return words(400, "not a signed drop");
            if (order.drop.sequence !== (this.root?.record.sequence ?? 0)) return words(409, "the root moved since this was signed: read it again");
            let blocks = 0;
            for (const cid of order.drop.cids) {
                if (this.blocks.delete(cid)) blocks++;
                this.stored.delete(cid);
            }
            return { status: 200, state: "", body: enc({ blocks }) };
        }
        if (request.path.split("?")[0] === "/blocks" && request.method === "GET") {
            // What this host keeps for the account, in the order of the ids, by pages; with its own clock.
            const after = /[?&]after=([a-z2-7]+)/.exec(request.path)?.[1] ?? "";
            const rest = [...this.blocks.keys()].sort().filter((cid) => cid > after);
            const blocks = rest.slice(0, this.page).map((cid) => {
                const let_ = this.permitted.get(cid);
                return { cid, size: this.blocks.get(cid)!.length, read: let_?.read ?? 3, readers: let_?.readers.length ?? 0, storedMs: this.stored.get(cid) ?? 0, held: this.held.has(cid) };
            });
            return { status: 200, state: "", body: enc({ blocks, more: rest.length > this.page, nowMs: this.now() }) };
        }
        if (request.path === "/permission") {
            // (Only the account's signed order: here, one that says who made it.)
            const ask = dec<{ sequence: number; time: number; cids: string[]; read: number; readers: string[]; by?: string }>(request.body!);
            if (!ask.by) return words(400, "not a signed permission");
            // Made at the root this host still holds, and later than the last one taken: one played again changes nothing.
            if (ask.sequence !== (this.root?.record.sequence ?? 0)) return words(409, "the root moved since this was signed: read it again");
            if (ask.time <= this.lastPermit) return words(409, "a permission signed later was already taken: sign again");
            this.lastPermit = ask.time;
            const mine = ask.cids.filter((cid) => this.blocks.has(cid));
            for (const cid of mine) {
                if (ask.read === 3 && ask.readers.length === 0) this.permitted.delete(cid);
                else this.permitted.set(cid, { read: ask.read, readers: ask.readers });
            }
            return { status: 200, state: "", body: enc({ blocks: mine.length }) };
        }
        if (request.path.startsWith("/statement?") || request.path === "/statement")
            return { status: 200, state: "", body: enc({ host: this.account, domain: this.domain, period: 202612, closed: false, bytes: this.used, blocks: this.blocks.size, charge: this.charge, signedBy: this.signsWith ?? this.key }) };
        if (request.path === "/statements") return { status: 200, state: "", body: enc({ periods: [202611, 202612] }) };
        if (request.path === "/ice") return this.relay ? { status: 200, state: "", body: enc({ urls: this.relay, username: "1800003600:alice.ipfs", credential: "word", expires_ms: this.now() + 3_600_000, refresh_ms: 600_000 }) } : words(404, "this host runs no relay", "no-relay");
        if (request.path === "/account")
            return { status: 200, state: "", body: enc({ account: "alice", apps: [{ app: "ipfs", bytes: String(this.used), blocks: this.blocks.size, period: 202612, bytes_in: 0, bytes_out: 0, public_out: 0, relay_bytes: 0, requests: this.requests.length, byte_ms: "0", charge: String(this.charge) }, { app: "chat", bytes: "0", blocks: 0, period: 202612, bytes_in: 0, bytes_out: 0, public_out: 0, relay_bytes: "4096", requests: 2, byte_ms: "0", charge: "1" }], storage_price: "8000", net_price: "200", quota: String(this.quota), owed: String(this.charge + 1), grace: "20000", balance: "500", unlimited: false, block: 9 }) };
        if (request.path === "/stats")
            return { status: 200, state: "", body: enc({ bytes: String(this.used), blocks: this.blocks.size, files: this.root?.record.files ?? 0, storage_price: "8000", net_price: "200", cpu_price: "4", credit_limit: "20000", bytes_in: 0, bytes_out: 0, requests: this.requests.length, quota: String(this.quota), charge: String(this.charge), balance: null, grace: "20000", owed: String(this.charge) }) };
        return words(404, "");
    };
}

/** The registry (the chain's word) and the person's keys, as the plugin has them. */
export class FakeKeys implements HostKeys {
    readonly app = "ipfs";
    /** domain -> the account and key the chain has for it. */
    registry = new Map<string, { account: string; key: string }>();
    user = "alice";
    rooted = true;
    private asked = new Map<string, string>();
    private verified = new Map<string, { account: string; key: string }>();
    private next = 1;
    signed: string[] = [];
    /** A clock for what is signed here: each permission is later than the one before. */
    signedAt = 0;
    now: () => number = () => Date.now();

    async hello(domain: string) {
        const nonce = `n${this.next++}`;
        this.asked.set(domain, nonce);
        return enc({ nonce, domain });
    }
    async open(domain: string, answer: Uint8Array): Promise<Opening> {
        const nonce = this.asked.get(domain);
        this.asked.delete(domain);
        const said = dec<{ account: string; domain: string; nonce: string; hostNonce: string; signedBy: string }>(answer);
        const row = this.registry.get(domain);
        const no = (why: string): Opening => ({ state: "not-verified", why, host: "", body: new Uint8Array(), expires: 0 });
        if (!nonce || said.nonce !== nonce) return no("the node did not answer this question");
        if (!row || row.account !== said.account) return no(`the Hosts registry does not list ${domain} for ${said.account}`);
        if (said.signedBy !== row.key) return no("the node at this domain does not hold the key this host published");
        if (!this.rooted) return { state: "no-roots", why: "this account has published no key roots", host: row.account, body: new Uint8Array(), expires: 0 };
        this.verified.set(domain, row);
        this.signed.push(`session ${row.account} ${domain}`);
        const expires = this.now() + 30 * 60 * 1000;
        return { state: "ok", why: "", host: row.account, body: enc({ host: row.account, domain, account: this.user, expires, signedBy: this.user }), expires };
    }
    private at(domain: string) {
        const at = this.verified.get(domain);
        if (!at) throw new Error("this host has not been verified in this session");
        return at;
    }
    private check(domain: string, ack: Uint8Array): { record: RootRecord; countersigned: string } | string {
        const at = this.at(domain);
        const got = dec<{ record: RootRecord; countersigned: string }>(ack);
        if (got.record.account !== this.user || got.record.host !== at.account || got.record.domain !== domain) return "the host answered with another account's root";
        if (got.countersigned !== at.key) return "the host's signature of the root is not by the key it published";
        return got;
    }
    /** What the client asked the person, and what they answer (true: yes). */
    questions: string[] = [];
    answer = true;
    /** The last update of each domain this device saw the host hold (what "went back" is told against). */
    remembered = new Map<string, number>();
    private current(domain: string, last: Uint8Array, tree: Uint8Array): { sequence: number; files: HostFile[] } {
        const before = this.remembered.get(domain) ?? 0;
        if (!last.length) {
            if (before > 0) throw new Error("stale: this device has seen a later root: read it again");
            return { sequence: 0, files: [] };
        }
        const got = this.check(domain, last);
        if (typeof got === "string") throw new Error(got);
        if (got.record.sequence < before) throw new Error("stale: this device has seen a later root: read it again");
        if (!got.record.root) return { sequence: got.record.sequence, files: [] };
        const files = this.openTree(tree);
        if (!files) throw new Error("this is not the list the root names");
        return { sequence: got.record.sequence, files };
    }
    async treeRoot(domain: string, last: Uint8Array, tree: Uint8Array, files: HostFile[]) {
        const at = this.at(domain);
        const { sequence, files: old } = this.current(domain, last, tree);
        const gone = old.filter((was) => was.size > 0 && !files.some((is) => is.cid === was.cid));
        if (gone.length) {
            this.questions.push(`${gone.every((was) => files.some((is) => is.path === was.path)) ? "Replace at" : "Delete from"} ${domain}? ${gone.map((f) => f.path).join(", ")}`);
            if (!this.answer) throw new Error("declined: you did not approve it");
        }
        if (!this.rooted) return null;
        const block = enc({ tree: this.user, files: files.map((f) => ({ ...f, sealedKey: hex(f.sealedKey), parts: f.parts.map(hex) })) });
        this.signed.push(`root ${sequence + 1} ${domain}`);
        const update = enc({ record: { account: this.user, host: at.account, domain, root: cidText(await rawCid(block)), sequence: sequence + 1, bytes: files.reduce((sum, f) => sum + f.size, 0), files: files.length } satisfies RootRecord });
        return { block, update };
    }
    async dropBody(domain: string, last: Uint8Array, tree: Uint8Array, cids: Uint8Array[]) {
        const { sequence, files } = this.current(domain, last, tree);
        const named = new Set(files.flatMap((f) => [...f.parts.map(cidText), f.cid]));
        if (cids.some((c) => named.has(cidText(c)))) throw new Error("a block the list of files names is not dropped: the file is deleted first");
        this.signed.push(`drop ${sequence} ${domain}`);
        return enc({ drop: { sequence, cids: cids.map(cidText) }, by: this.user });
    }
    async keptBlocks(list: Uint8Array): Promise<Kept> {
        const got = dec<{ blocks: { cid: string; size: number; read: number; readers: number; storedMs: number; held: boolean }[]; more: boolean; nowMs: number }>(list);
        return { ...got, blocks: got.blocks.map((b) => ({ ...b, cid: cidFromText(b.cid)! })) };
    }
    async seen(domain: string, sent: Uint8Array, ack: Uint8Array): Promise<Seen> {
        const no = (why: string, state = "not-verified"): Seen => ({ state, why, root: new Uint8Array(), sequence: 0, bytes: 0, files: 0, hostBytes: 0 });
        const before = this.remembered.get(domain) ?? 0;
        if (!ack.length && !sent.length) return before > 0 ? no(`${domain} says you keep nothing there, and this device has seen update ${before} from it`, "went-back") : { ...no("", "ok") };
        const got = this.check(domain, ack);
        if (typeof got === "string") return no(got);
        if (sent.length && JSON.stringify(dec<{ record: RootRecord }>(sent).record) !== JSON.stringify(got.record)) return no("the host answered for another update");
        if (got.record.sequence < before) return no(`${domain} answers update ${got.record.sequence}, and this device has seen update ${before} from it`, "went-back");
        this.remembered.set(domain, got.record.sequence);
        return { state: "ok", why: "", root: got.record.root ? cidFromText(got.record.root)! : new Uint8Array(), sequence: got.record.sequence, bytes: got.record.bytes, files: got.record.files, hostBytes: 0 };
    }
    async sealKeys(count: number) {
        if (!this.rooted) return null;
        return Array.from({ length: count }, () => {
            const key = crypto.getRandomValues(new Uint8Array(32));
            return { key, sealed: enc({ for: this.user, key: hex(key) }) };
        });
    }
    async openKeys(sealed: Uint8Array[]) {
        return sealed.map((box) => {
            try {
                const got = dec<{ for: string; key: string }>(box);
                return got.for === this.user ? unhex(got.key) : new Uint8Array();
            } catch {
                return new Uint8Array();
            }
        });
    }
    async permitBody(domain: string, last: Uint8Array, tree: Uint8Array, path: string, read: number, readers: string[]) {
        const { sequence, files } = this.current(domain, last, tree);
        const file = files.find((f) => f.path === path);
        if (!file) throw new Error(`${path} is not in your files at ${domain}`);
        if (read === 1) {
            this.questions.push(`Make ${path} public? YOU PAY ${this.at(domain).account} for every read by anybody`);
            if (!this.answer) throw new Error("declined: you did not approve it");
        }
        this.signed.push(`permit ${read} ${path}`);
        return enc({ sequence, time: ++this.signedAt, cids: [file.cid], read, readers, by: this.user });
    }
    async statement(domain: string, body: Uint8Array): Promise<Statement> {
        const said = dec<{ host: string; domain: string; period: number; closed: boolean; bytes: number; blocks: number; charge: number; signedBy: string }>(body);
        const at = this.verified.get(domain);
        const none = { period: 0, closed: false, bytes: 0, blocks: 0, byteMs: "0", bytesIn: 0, bytesOut: 0, publicOut: 0, relayBytes: 0, requests: 0, storagePrice: 0, netPrice: 0, charge: 0, grace: 0, balance: null, unlimited: false, owed: 0, digest: "", rootSequence: 0 };
        if (!at || said.host !== at.account || said.domain !== domain || said.signedBy !== at.key) return { ...none, state: "not-verified", why: "the statement is not signed by this host's key on chain" };
        return { ...none, state: "ok", period: said.period, closed: said.closed, bytes: said.bytes, blocks: said.blocks, charge: said.charge };
    }
    async treeOpen(block: Uint8Array) {
        return this.openTree(block);
    }
    private openTree(block: Uint8Array): HostFile[] | null {
        try {
            const got = dec<{ tree: string; files: (Omit<HostFile, "sealedKey" | "parts"> & { sealedKey: string; parts: string[] })[] }>(block);
            if (got.tree !== this.user) return null;
            return got.files.map((f) => ({ ...f, sealedKey: unhex(f.sealedKey), parts: f.parts.map(unhex) }));
        } catch {
            return null;
        }
    }
}
