// Shared fixtures for the tests: the demo account on each network, the BDK
// module loaded from the installed package, and an in-memory Bitcoin network
// that answers HTTP the way an Esplora server does. BDK's own Esplora client
// talks to it through `fetch`, so the tests exercise the real sync.
import { schnorr, secp256k1 } from "@noble/curves/secp256k1.js";
import { ripemd160 } from "@noble/hashes/legacy.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { hex } from "@scure/base";
import { Transaction } from "@scure/btc-signer";

import { mockKeys } from "../keys-mock";
import {
    type Account,
    type AccountType,
    accountFromXpub,
    accountPath,
} from "./accounts";
import { type Bdk, instantiateBdk } from "./bdk";
import { NETWORKS, type NetworkId } from "./networks";

export const mockAccount = async (
    type: AccountType,
    network: NetworkId = "testnet4",
): Promise<Account> => {
    const net = NETWORKS[network];
    return accountFromXpub(
        type,
        net,
        await mockKeys.xpub(accountPath(type, net)),
    );
};

export const mockAccounts = async (network: NetworkId = "testnet4") => ({
    segwit: await mockAccount("segwit", network),
    taproot: await mockAccount("taproot", network),
});

/** The library, from the package's own .wasm file (Node only). */
export const testBdk = (): Promise<Bdk> =>
    instantiateBdk(async () => {
        const { readFile } = await import("node:fs/promises");
        const { createRequire } = await import("node:module");
        return readFile(
            createRequire(import.meta.url).resolve(
                "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.wasm",
            ),
        );
    });

const PARSE = {
    allowUnknownOutputs: true,
    allowUnknownInputs: true,
    disableScriptCheck: true,
} as const;

export const TESTNET4_GENESIS =
    "00000000da84f2bafbbc53dee25a72ae507ff4914b867c565be350b0da8bf043";

const sha256d = (bytes: Uint8Array) => sha256(sha256(bytes));
const reversedHex = (bytes: Uint8Array) => hex.encode(bytes.slice().reverse());

interface Out {
    script: Uint8Array;
    value: bigint;
}

interface ChainTx {
    txid: string;
    /** As broadcast, witnesses included. */
    raw: Uint8Array;
    tx: Transaction;
    height?: number;
}

/**
 * A pretend Bitcoin network behind Esplora's REST API. Transactions are real
 * ones (their ids are the hashes of their bytes, as BDK computes them);
 * blocks are only a height and a made-up hash.
 */
export class FakeEsplora {
    readonly base = "https://esplora.test/api";
    tip = 1000;
    /** Every request answered: "GET /path". */
    requests: string[] = [];
    maxInFlight = 0;
    /** Raw transactions POSTed to /tx, hex. */
    broadcasts: string[] = [];
    /** When set, a broadcast is accepted but not yet shown to anyone. */
    indexing = true;
    /** When set, every request fails as a server that is down does. */
    down = false;
    private inFlight = 0;
    private txs = new Map<string, ChainTx>();
    /** Coins from outside the network's history, which fund the first payments. */
    private outside = new Map<string, Out>();
    private forks = new Map<number, number>();
    private seq = 1;

    blockHash(height: number) {
        // BDK starts every wallet's chain at the network's real first block
        // and looks for where the server's chain agrees with it.
        if (height === 0) return TESTNET4_GENESIS;
        return hex.encode(
            sha256(new TextEncoder().encode(`block ${height} fork ${this.forks.get(height) ?? 0}`)),
        );
    }

    private blockTime(height: number) {
        return 1_700_000_000 + height * 600;
    }

    /**
     * A payment from someone else to `outputs`: confirmed at `height`, or in
     * the mempool without one. Gives its txid.
     */
    fund(outputs: Out[], opts: { height?: number; sequence?: number } = {}): string {
        const from = hex.encode(sha256(new TextEncoder().encode(`outside ${this.seq++}`)));
        const total = outputs.reduce((s, o) => s + o.value, 0n);
        this.outside.set(`${from}:0`, {
            script: hex.decode("0014" + "ab".repeat(20)),
            value: total + 500n,
        });
        const tx = new Transaction({ version: 2, ...PARSE });
        tx.addInput({ txid: from, index: 0, sequence: opts.sequence ?? 0xfffffffd });
        for (const o of outputs) tx.addOutput({ script: o.script, amount: o.value });
        return this.add(tx.unsignedTx, opts.height);
    }

    private add(raw: Uint8Array, height?: number): string {
        const tx = Transaction.fromRaw(raw, PARSE);
        const txid = reversedHex(sha256d(tx.unsignedTx));
        this.txs.set(txid, { txid, raw, tx, height });
        if (height !== undefined && height > this.tip) this.tip = height;
        return txid;
    }

    private inputsOf(t: ChainTx) {
        return Array.from({ length: t.tx.inputsLength }, (_, i) => {
            const input = t.tx.getInput(i);
            return { ...input, ref: `${hex.encode(input.txid!)}:${input.index}` };
        });
    }

    /** The coin at "txid:vout", if the network has it. */
    prevout(ref: string): Out | undefined {
        const [txid, vout] = ref.split(":");
        const prev = this.txs.get(txid);
        if (!prev) return this.outside.get(ref);
        const out = prev.tx.getOutput(Number(vout));
        return { script: out.script!, value: out.amount! };
    }

    /**
     * What a node does with a transaction handed to it: it joins the mempool,
     * and takes the place of any unconfirmed transaction spending the same
     * coins (with whatever was built on that one).
     */
    accept(rawHex: string): string {
        const raw = hex.decode(rawHex);
        const tx = Transaction.fromRaw(raw, PARSE);
        const txid = reversedHex(sha256d(tx.unsignedTx));
        const spends = new Set(this.inputsOf({ txid, raw, tx }).map((i) => i.ref));
        for (const ref of spends)
            if (!this.prevout(ref)) throw new Error("bad-txns-inputs-missingorspent");
        for (const other of [...this.txs.values()]) {
            if (other.txid === txid) continue;
            if (!this.inputsOf(other).some((i) => spends.has(i.ref))) continue;
            if (other.height !== undefined) throw new Error("bad-txns-inputs-missingorspent");
            this.drop(other.txid);
        }
        return this.add(raw);
    }

    /** Mine a mempool transaction, in a new block unless a height is given. */
    confirm(txid: string, height = this.tip + 1) {
        this.txs.get(txid)!.height = height;
        if (height > this.tip) this.tip = height;
    }

    /** A transaction leaves the mempool, with everything that spends it. */
    drop(txid: string) {
        this.txs.delete(txid);
        for (const other of [...this.txs.values()])
            if (this.inputsOf(other).some((i) => i.ref.startsWith(`${txid}:`)))
                this.drop(other.txid);
    }

    /** The blocks from `height` up are replaced; what they held is unconfirmed again. */
    reorg(height: number) {
        for (let h = height; h <= this.tip; h++)
            this.forks.set(h, (this.forks.get(h) ?? 0) + 1);
        for (const t of this.txs.values())
            if (t.height !== undefined && t.height >= height) t.height = undefined;
    }

    has(txid: string) {
        return this.txs.has(txid);
    }

    private status(t: ChainTx) {
        return t.height === undefined
            ? { confirmed: false }
            : {
                  confirmed: true,
                  block_height: t.height,
                  block_hash: this.blockHash(t.height),
                  block_time: this.blockTime(t.height),
              };
    }

    private json(t: ChainTx) {
        const inputs = this.inputsOf(t);
        const outputs = Array.from({ length: t.tx.outputsLength }, (_, i) => t.tx.getOutput(i));
        const spent = inputs.reduce((s, i) => s + (this.prevout(i.ref)?.value ?? 0n), 0n);
        const created = outputs.reduce((s, o) => s + o.amount!, 0n);
        const base = t.tx.unsignedTx.length;
        return {
            txid: t.txid,
            version: t.tx.version,
            locktime: t.tx.lockTime,
            vin: inputs.map((i) => {
                const prev = this.prevout(i.ref);
                return {
                    txid: hex.encode(i.txid!),
                    vout: i.index,
                    prevout: prev && {
                        scriptpubkey: hex.encode(prev.script),
                        value: Number(prev.value),
                    },
                    scriptsig: hex.encode(i.finalScriptSig ?? new Uint8Array(0)),
                    witness: (i.finalScriptWitness ?? []).map((w) => hex.encode(w)),
                    sequence: i.sequence,
                    is_coinbase: false,
                };
            }),
            vout: outputs.map((o) => ({
                scriptpubkey: hex.encode(o.script!),
                value: Number(o.amount),
            })),
            size: t.raw.length,
            weight: base * 3 + t.raw.length,
            fee: Number(spent - created),
            status: this.status(t),
        };
    }

    private touching(scriptHash: string) {
        const is = (script?: Uint8Array) =>
            script !== undefined && hex.encode(sha256(script)) === scriptHash;
        return [...this.txs.values()].filter(
            (t) =>
                Array.from({ length: t.tx.outputsLength }, (_, i) => t.tx.getOutput(i)).some(
                    (o) => is(o.script),
                ) || this.inputsOf(t).some((i) => is(this.prevout(i.ref)?.script)),
        );
    }

    private route(method: string, path: string, body: string): { status: number; body: string } {
        const text = (body: string | number) => ({ status: 200, body: String(body) });
        const json = (value: unknown) => ({ status: 200, body: JSON.stringify(value) });
        const missing = { status: 404, body: "not found" };
        let m: RegExpExecArray | null;

        if (method === "POST" && path === "/tx") {
            this.broadcasts.push(body);
            try {
                if (this.indexing) return text(this.accept(body));
                const tx = Transaction.fromRaw(hex.decode(body), PARSE);
                return text(reversedHex(sha256d(tx.unsignedTx)));
            } catch (e) {
                return {
                    status: 400,
                    body: `sendrawtransaction RPC error: {"code":-25,"message":"${(e as Error).message}"}`,
                };
            }
        }
        if (path === "/fee-estimates") return json({ "1": 20, "3": 10, "6": 4.2 });
        if (path === "/blocks/tip/height") return text(this.tip);
        if (path === "/blocks/tip/hash") return text(this.blockHash(this.tip));
        if ((m = /^\/block-height\/(\d+)$/.exec(path)))
            return Number(m[1]) <= this.tip ? text(this.blockHash(Number(m[1]))) : missing;
        if ((m = /^\/blocks(?:\/(\d+))?$/.exec(path))) {
            const from = m[1] === undefined ? this.tip : Math.min(Number(m[1]), this.tip);
            return json(
                Array.from({ length: Math.min(10, from + 1) }, (_, i) => {
                    const height = from - i;
                    return {
                        id: this.blockHash(height),
                        height,
                        version: 0x20000000,
                        timestamp: this.blockTime(height),
                        mediantime: this.blockTime(height),
                        tx_count: 1,
                        size: 300,
                        weight: 1200,
                        merkle_root: hex.encode(sha256(new TextEncoder().encode(`merkle ${height}`))),
                        previousblockhash: height > 0 ? this.blockHash(height - 1) : null,
                        nonce: 0,
                        bits: 0x1d00ffff,
                        difficulty: 1,
                    };
                }),
            );
        }
        if ((m = /^\/scripthash\/([0-9a-f]{64})\/txs(?:\/(mempool)|\/chain(?:\/([0-9a-f]{64}))?)?$/.exec(path))) {
            const all = this.touching(m[1]);
            const mempool = all.filter((t) => t.height === undefined);
            const confirmed = all
                .filter((t) => t.height !== undefined)
                .sort((a, b) => b.height! - a.height! || a.txid.localeCompare(b.txid));
            if (m[2]) return json(mempool.map((t) => this.json(t)));
            const after = m[3] ? confirmed.findIndex((t) => t.txid === m![3]) + 1 : 0;
            const page = confirmed.slice(after, after + 25);
            const whole = path.endsWith("/txs");
            return json([...(whole ? mempool : []), ...page].map((t) => this.json(t)));
        }
        if ((m = /^\/tx\/([0-9a-f]{64})(\/status)?$/.exec(path))) {
            const t = this.txs.get(m[1]);
            if (!t) return missing;
            return json(m[2] ? this.status(t) : this.json(t));
        }
        return missing;
    }

    /** Stands in for the global `fetch`; anything not under `base` is refused. */
    fetch = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
        const request = input instanceof Request ? input : new Request(input, init);
        if (!request.url.startsWith(`${this.base}/`))
            throw new TypeError(`fetch failed: ${request.url} is not this network`);
        const path = request.url.slice(this.base.length);
        const body = request.method === "POST" ? await request.text() : "";
        this.requests.push(`${request.method} ${path}`);
        this.inFlight++;
        this.maxInFlight = Math.max(this.maxInFlight, this.inFlight);
        await new Promise((r) => setTimeout(r, 0));
        this.inFlight--;
        if (this.down) throw new TypeError("fetch failed");
        const answer = this.route(request.method, path, body);
        const response = new Response(answer.body, { status: answer.status });
        // A response that came over the network says where from, and the
        // library's HTTP client reads it.
        Object.defineProperty(response, "url", { value: request.url });
        return response;
    };
}

// ---- The sighash algorithms written out from BIP143 and BIP341, sharing
// ---- nothing with the code under test but the hash functions. ----

const cat = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
        out.set(p, at);
        at += p.length;
    }
    return out;
};
const u32 = (n: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, n, true);
    return b;
};
const u64 = (n: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, n, true);
    return b;
};
const varBytes = (b: Uint8Array) => cat(Uint8Array.of(b.length), b);
const tagged = (tag: string, msg: Uint8Array) => {
    const t = sha256(new TextEncoder().encode(tag));
    return sha256(cat(t, t, msg));
};

/** A transaction's parts, with the coin each input spends. */
export interface SpendFacts {
    version: number;
    lockTime: number;
    inputs: { txid: string; vout: number; sequence: number; script: Uint8Array; value: bigint; witness: Uint8Array[] }[];
    outputs: { script: Uint8Array; amount: bigint }[];
}

const outpoint = (i: { txid: string; vout: number }) =>
    cat(hex.decode(i.txid).reverse(), u32(i.vout));
const txOut = (o: { script: Uint8Array; amount: bigint }) =>
    cat(u64(o.amount), varBytes(o.script));

/** BIP143, SIGHASH_ALL, for a P2WPKH input whose key is `publicKey`. */
export const bip143 = (tx: SpendFacts, idx: number, publicKey: Uint8Array) => {
    const input = tx.inputs[idx];
    const scriptCode = cat(
        hex.decode("76a914"),
        ripemd160(sha256(publicKey)),
        hex.decode("88ac"),
    );
    return sha256d(
        cat(
            u32(tx.version),
            sha256d(cat(...tx.inputs.map(outpoint))),
            sha256d(cat(...tx.inputs.map((i) => u32(i.sequence)))),
            outpoint(input),
            varBytes(scriptCode),
            u64(input.value),
            u32(input.sequence),
            sha256d(cat(...tx.outputs.map(txOut))),
            u32(tx.lockTime),
            u32(1),
        ),
    );
};

/** BIP341, key path, SIGHASH_DEFAULT. */
export const bip341 = (tx: SpendFacts, idx: number) =>
    tagged(
        "TapSighash",
        cat(
            Uint8Array.of(0), // epoch
            Uint8Array.of(0), // SIGHASH_DEFAULT
            u32(tx.version),
            u32(tx.lockTime),
            sha256(cat(...tx.inputs.map(outpoint))),
            sha256(cat(...tx.inputs.map((i) => u64(i.value)))),
            sha256(cat(...tx.inputs.map((i) => varBytes(i.script)))),
            sha256(cat(...tx.inputs.map((i) => u32(i.sequence)))),
            sha256(cat(...tx.outputs.map(txOut))),
            Uint8Array.of(0), // key path, no annex
            u32(idx),
        ),
    );

/** A signed transaction's parts; the coins it spends are the network's. */
export const spendFacts = (rawHex: string, chain: FakeEsplora): SpendFacts => {
    const tx = Transaction.fromRaw(hex.decode(rawHex), PARSE);
    return {
        version: tx.version,
        lockTime: tx.lockTime,
        inputs: Array.from({ length: tx.inputsLength }, (_, i) => {
            const input = tx.getInput(i);
            const txid = hex.encode(input.txid!);
            const coin = chain.prevout(`${txid}:${input.index}`);
            if (!coin) throw new Error(`input ${i} spends a coin the network does not have`);
            return {
                txid,
                vout: input.index!,
                sequence: input.sequence!,
                script: coin.script,
                value: coin.value,
                witness: input.finalScriptWitness ?? [],
            };
        }),
        outputs: Array.from({ length: tx.outputsLength }, (_, i) => {
            const o = tx.getOutput(i);
            return { script: o.script!, amount: o.amount! };
        }),
    };
};

/**
 * Whether every input of a signed transaction carries a valid signature for
 * the coin it spends, as a node would check a P2WPKH or P2TR key spend.
 */
export const witnessesValid = (rawHex: string, chain: FakeEsplora): boolean => {
    const tx = spendFacts(rawHex, chain);
    return tx.inputs.every((input, idx) => {
        const program = input.script.subarray(2);
        if (input.script[0] === 0x51) {
            const [signature, ...more] = input.witness;
            return (
                more.length === 0 &&
                signature?.length === 64 &&
                schnorr.verify(signature, bip341(tx, idx), program)
            );
        }
        const [signature, publicKey, ...more] = input.witness;
        if (more.length > 0 || !signature || !publicKey) return false;
        if (hex.encode(ripemd160(sha256(publicKey))) !== hex.encode(program)) return false;
        if (signature[signature.length - 1] !== 1) return false;
        return secp256k1.verify(
            secp256k1.Signature.fromBytes(signature.subarray(0, -1), "der").toBytes("compact"),
            bip143(tx, idx, publicKey),
            publicKey,
            { lowS: true, prehash: false, format: "compact" },
        );
    });
};
