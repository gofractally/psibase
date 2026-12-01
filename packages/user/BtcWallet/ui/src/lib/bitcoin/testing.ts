// Shared fixtures for the tests: the demo account on each network and an
// in-memory chain that answers the way an Esplora server does.
import { hex } from "@scure/base";

import { mockKeys } from "../keys-mock";
import {
    type Account,
    type AccountType,
    accountFromXpub,
    accountPath,
} from "./accounts";
import {
    type ChainSource,
    CONFIRMED_PAGE,
    EsploraRejected,
    type EsploraTx,
} from "./esplora";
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

export const fakeTxid = (n: number) => n.toString(16).padStart(64, "0");

interface Out {
    address: string;
    script: Uint8Array;
    value: bigint;
}

export class FakeChain implements ChainSource {
    txs: EsploraTx[] = [];
    tip = 1000;
    requests = 0;
    inFlight = 0;
    maxInFlight = 0;
    broadcasts: string[] = [];
    private seq = 1;

    /** Add a transaction; `spends` are outputs of earlier ones, as txid:vout. */
    add(opts: {
        spends?: string[];
        outputs: Out[];
        height?: number;
        fee?: bigint;
        sequence?: number;
    }): string {
        const txid = fakeTxid(this.seq++);
        const vin = (opts.spends ?? []).map((ref) => {
            const [prevTxid, vout] = ref.split(":");
            const prev = this.txs.find((t) => t.txid === prevTxid)!;
            return {
                txid: prevTxid,
                vout: Number(vout),
                prevout: prev.vout[Number(vout)],
                sequence: opts.sequence ?? 0xfffffffd,
                is_coinbase: false,
            };
        });
        if (vin.length === 0)
            // Funded from outside the wallet.
            vin.push({
                txid: fakeTxid(0xffff00 + this.seq),
                vout: 0,
                prevout: {
                    scriptpubkey: "0014" + "ab".repeat(20),
                    scriptpubkey_address: "tb1qexternalfunder",
                    value: opts.outputs.reduce((s, o) => s + o.value, 0n) + 500n,
                },
                sequence: opts.sequence ?? 0xfffffffd,
                is_coinbase: false,
            });
        const inSum = vin.reduce((s, i) => s + i.prevout.value, 0n);
        const outSum = opts.outputs.reduce((s, o) => s + o.value, 0n);
        this.txs.push({
            txid,
            version: 2,
            locktime: 0,
            vin,
            vout: opts.outputs.map((o) => ({
                scriptpubkey: hex.encode(o.script),
                scriptpubkey_address: o.address,
                value: o.value,
            })),
            size: 200,
            weight: 560,
            fee: opts.fee ?? inSum - outSum,
            status:
                opts.height === undefined
                    ? { confirmed: false }
                    : {
                          confirmed: true,
                          block_height: opts.height,
                          block_time: 1_700_000_000 + opts.height * 600,
                      },
        });
        return txid;
    }

    private async answer<T>(fn: () => T): Promise<T> {
        this.requests++;
        this.inFlight++;
        this.maxInFlight = Math.max(this.maxInFlight, this.inFlight);
        await new Promise((r) => setTimeout(r, 0));
        this.inFlight--;
        return fn();
    }

    private touching(address: string) {
        return this.txs.filter(
            (t) =>
                t.vout.some((o) => o.scriptpubkey_address === address) ||
                t.vin.some((i) => i.prevout?.scriptpubkey_address === address),
        );
    }

    private confirmed(address: string) {
        return this.touching(address)
            .filter((t) => t.status.confirmed)
            .sort((a, b) => b.status.block_height! - a.status.block_height!);
    }

    addressStats(): never {
        throw new Error("not used");
    }
    addressTxs(address: string) {
        return this.answer(() => [
            ...this.touching(address).filter((t) => !t.status.confirmed),
            ...this.confirmed(address).slice(0, CONFIRMED_PAGE),
        ]);
    }
    addressTxsAfter(address: string, last: string) {
        return this.answer(() => {
            const all = this.confirmed(address);
            const at = all.findIndex((t) => t.txid === last);
            return all.slice(at + 1, at + 1 + CONFIRMED_PAGE);
        });
    }
    utxos(address: string) {
        return this.answer(() =>
            this.txs.flatMap((t) =>
                t.vout.flatMap((o, vout) =>
                    o.scriptpubkey_address === address &&
                    !this.txs.some((s) =>
                        s.vin.some((i) => i.txid === t.txid && i.vout === vout),
                    )
                        ? [{ txid: t.txid, vout, value: o.value, status: t.status }]
                        : [],
                ),
            ),
        );
    }
    tx(txid: string) {
        return this.answer(() => {
            const t = this.txs.find((x) => x.txid === txid);
            if (!t) throw new EsploraRejected(404, "Transaction not found");
            return t;
        });
    }
    txHex(): never {
        throw new Error("not used");
    }
    feeEstimates() {
        return this.answer(() => ({ "1": 20, "3": 10, "6": 4.2 }));
    }
    tipHeight() {
        return this.answer(() => this.tip);
    }
    broadcast(txHex: string) {
        return this.answer(() => {
            this.broadcasts.push(txHex);
            return fakeTxid(0xb0);
        });
    }
}
