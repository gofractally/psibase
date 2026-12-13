// The client plugin's hosts module (../../../client-plugin/api/src/hosts.rs)
// as the store library uses it. Between this page and its plugin a record is
// written as psio writes it in JSON, where bytes are hex: that is this one
// file's business. Everywhere else in the page, and between the page and a
// host, bytes are bytes.
import { fromHex, toHex } from "./hex";
import type { HostFile, HostKeys, Kept, Opening, Seen, Statement } from "./host-store";

type Hex = string;
type N = number | string;
type WireFile = { path: string; size: N; cid: string; sealed_key: Hex; parts: Hex[]; time_ms: N };
const wireFile = (f: HostFile): WireFile => ({ path: f.path, size: f.size, cid: f.cid, sealed_key: toHex(f.sealedKey), parts: f.parts.map(toHex), time_ms: f.time });

export type HostMethods = {
    host_listed: { args: { domain: string }; result: string[] };
    my_host_domains: { args: Record<string, never>; result: string[] };
    sweep_host: { args: { domain: string }; result: number };
    host_hello: { args: { domain: string }; result: { body: Hex } };
    host_open: { args: { domain: string; answer: Hex }; result: { state: string; why: string; host: string; body: Hex; expires_ms: N } };
    tree_root: { args: { domain: string; last: Hex; tree: Hex; files: WireFile[] }; result: { block: Hex; update: Hex } | null };
    drop_body: { args: { domain: string; last: Hex; tree: Hex; cids: Hex[] }; result: Hex };
    kept_blocks: { args: { list: Hex }; result: { blocks: { cid: Hex; size: number; read: number; readers: number; stored_ms: N; held: boolean }[]; more: boolean; now_ms: N } };
    host_seen: { args: { domain: string; sent: Hex; ack: Hex }; result: { state: string; why: string; root: Hex; sequence: N; bytes: N; files: number; time_ms: N; host_time_ms: N; host_bytes: N } };
    seal_keys: { args: { count: number }; result: { key: Hex; sealed: Hex }[] | null };
    open_keys: { args: { sealed: Hex[] }; result: Hex[] };
    tree_open: { args: { block: Hex }; result: WireFile[] | null };
    permit_body: { args: { domain: string; last: Hex; tree: Hex; path: string; read: number; readers: string[] }; result: Hex };
    host_statement: {
        args: { domain: string; body: Hex };
        result: { state: string; why: string; period: number; closed: boolean; bytes: N; blocks: number; byte_ms: N; bytes_in: N; bytes_out: N; public_out: N; relay_bytes: N; requests: N; storage_price: N; net_price: N; charge: N; root_sequence: N; grace: N; balance: N | null; unlimited: boolean; owed: N; digest: Hex };
    };
};

export interface HostsPlugin {
    call<K extends keyof HostMethods>(method: K, args: HostMethods[K]["args"]): Promise<HostMethods[K]["result"]>;
}

const num = (value: N): number => (typeof value === "string" ? Number(value) : value);
const bytes = (hex: Hex): Uint8Array => fromHex(hex.toLowerCase());

/** `app`: the app whose plugin this is (its `<app>.hosts` interface): the sessions are that app's. */
export const pluginKeys = (plugin: HostsPlugin, app: string): HostKeys => ({
    app,
    async hello(domain) {
        return bytes((await plugin.call("host_hello", { domain })).body);
    },
    async open(domain, answer): Promise<Opening> {
        const got = await plugin.call("host_open", { domain, answer: toHex(answer) });
        return { state: got.state, why: got.why, host: got.host, body: bytes(got.body), expires: num(got.expires_ms) };
    },
    async treeRoot(domain, last, tree, files) {
        const got = await plugin.call("tree_root", { domain, last: toHex(last), tree: toHex(tree), files: files.map(wireFile) });
        return got === null ? null : { block: bytes(got.block), update: bytes(got.update) };
    },
    async dropBody(domain, last, tree, cids) {
        return bytes(await plugin.call("drop_body", { domain, last: toHex(last), tree: toHex(tree), cids: cids.map(toHex) }));
    },
    async keptBlocks(list): Promise<Kept> {
        const got = await plugin.call("kept_blocks", { list: toHex(list) });
        return { blocks: got.blocks.map((b) => ({ cid: bytes(b.cid), size: b.size, read: b.read, readers: b.readers, storedMs: num(b.stored_ms), held: b.held })), more: got.more, nowMs: num(got.now_ms) };
    },
    async seen(domain, sent, ack): Promise<Seen> {
        const got = await plugin.call("host_seen", { domain, sent: toHex(sent), ack: toHex(ack) });
        return { state: got.state, why: got.why, root: bytes(got.root), sequence: num(got.sequence), bytes: num(got.bytes), files: got.files, hostBytes: num(got.host_bytes) };
    },
    async sealKeys(count) {
        const got = await plugin.call("seal_keys", { count });
        return got && got.map((k) => ({ key: bytes(k.key), sealed: bytes(k.sealed) }));
    },
    async openKeys(sealed) {
        return (await plugin.call("open_keys", { sealed: sealed.map(toHex) })).map(bytes);
    },
    async permitBody(domain, last, tree, path, read, readers) {
        return bytes(await plugin.call("permit_body", { domain, last: toHex(last), tree: toHex(tree), path, read, readers }));
    },
    async statement(domain, body): Promise<Statement> {
        const s = await plugin.call("host_statement", { domain, body: toHex(body) });
        return { state: s.state, why: s.why, period: s.period, closed: s.closed, bytes: num(s.bytes), blocks: s.blocks, byteMs: String(s.byte_ms), bytesIn: num(s.bytes_in), bytesOut: num(s.bytes_out), publicOut: num(s.public_out), relayBytes: num(s.relay_bytes), requests: num(s.requests), storagePrice: num(s.storage_price), netPrice: num(s.net_price), charge: num(s.charge), grace: num(s.grace), balance: s.balance === null || s.balance === undefined ? null : num(s.balance), unlimited: s.unlimited === true, owed: num(s.owed), digest: s.digest.toLowerCase(), rootSequence: num(s.root_sequence) };
    },
    async treeOpen(block) {
        const got = await plugin.call("tree_open", { block: toHex(block) });
        return got && got.map((f): HostFile => ({ path: f.path, size: num(f.size), cid: f.cid, sealedKey: bytes(f.sealed_key), parts: f.parts.map(bytes), time: num(f.time_ms) }));
    },
});
