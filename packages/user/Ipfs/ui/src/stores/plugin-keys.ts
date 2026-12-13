// The client plugin's hosts module (../../../client-plugin/api/src/hosts.rs)
// as the store library uses it. Between this page and its plugin a record is
// written as psio writes it in JSON, where bytes are hex: that is this one
// file's business. Everywhere else in the page, and between the page and a
// host, bytes are bytes.
import { fromHex, toHex } from "../lib/hex";
import type { HostFile, HostKeys, Opening, Seen } from "./host-store";

type Hex = string;
type N = number | string;
type WireFile = { path: string; size: N; cid: string; sealed_key: Hex; parts: Hex[]; time_ms: N };

export type HostMethods = {
    host_hello: { args: { domain: string }; result: { body: Hex } };
    host_open: { args: { domain: string; answer: Hex }; result: { state: string; why: string; host: string; body: Hex; expires_ms: N } };
    host_root: { args: { domain: string; last: Hex; root: Hex; bytes: number; files: number }; result: Hex };
    host_seen: { args: { domain: string; sent: Hex; ack: Hex }; result: { state: string; why: string; root: Hex; sequence: N; bytes: N; files: number; time_ms: N; host_time_ms: N; host_bytes: N } };
    seal_keys: { args: { count: number }; result: { key: Hex; sealed: Hex }[] | null };
    open_keys: { args: { sealed: Hex[] }; result: Hex[] };
    tree_seal: { args: { files: WireFile[] }; result: Hex | null };
    tree_open: { args: { block: Hex }; result: WireFile[] | null };
};

export interface HostsPlugin {
    call<K extends keyof HostMethods>(method: K, args: HostMethods[K]["args"]): Promise<HostMethods[K]["result"]>;
}

const num = (value: N): number => (typeof value === "string" ? Number(value) : value);
const bytes = (hex: Hex): Uint8Array => fromHex(hex.toLowerCase());

export const pluginKeys = (plugin: HostsPlugin): HostKeys => ({
    async hello(domain) {
        return bytes((await plugin.call("host_hello", { domain })).body);
    },
    async open(domain, answer): Promise<Opening> {
        const got = await plugin.call("host_open", { domain, answer: toHex(answer) });
        return { state: got.state, why: got.why, host: got.host, body: bytes(got.body), expires: num(got.expires_ms) };
    },
    async root(domain, last, root, size, files) {
        return bytes(await plugin.call("host_root", { domain, last: toHex(last), root: toHex(root), bytes: size, files }));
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
    async treeSeal(files) {
        const got = await plugin.call("tree_seal", {
            files: files.map((f) => ({ path: f.path, size: f.size, cid: f.cid, sealed_key: toHex(f.sealedKey), parts: f.parts.map(toHex), time_ms: f.time })),
        });
        return got === null ? null : bytes(got);
    },
    async treeOpen(block) {
        const got = await plugin.call("tree_open", { block: toHex(block) });
        return got && got.map((f): HostFile => ({ path: f.path, size: num(f.size), cid: f.cid, sealedKey: bytes(f.sealed_key), parts: f.parts.map(bytes), time: num(f.time_ms) }));
    },
});
