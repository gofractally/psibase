// What the screens show of a wallet: its balance, its coins, its history and
// the next fresh address. The facts come from BDK (coins.ts), which finds
// and follows the coins; this is their shape for the screens, and the
// wording of one transaction as received, sent or moved.
import type { AccountType, WalletAddress } from "./accounts";

/** The BIP44 look-ahead: this many unused addresses in a row end a search. */
export const GAP_LIMIT = 20;

export interface WalletUtxo {
    txid: string;
    vout: number;
    value: bigint;
    confirmed: boolean;
    /** The address that holds it, with the path that signs for it. */
    address: WalletAddress;
}

export interface WalletTxPart {
    /** Absent for scripts that have no address form. */
    address?: string;
    /** The scriptPubKey, hex; empty where it is not known. */
    script: string;
    value: bigint;
    /** Ours, and where in the wallet. */
    mine?: WalletAddress;
}

export type Direction = "received" | "sent" | "self";

export interface WalletTx {
    txid: string;
    direction: Direction;
    /**
     * The headline figure: what arrived (received), what went to others not
     * counting the fee (sent), or what was moved between our own addresses
     * (self).
     */
    amount: bigint;
    /** The effect on the wallet's balance, fee included; negative when spending. */
    net: bigint;
    fee: bigint;
    /** Whether the wallet paid the fee (it funded the inputs). */
    feePaidByUs: boolean;
    confirmed: boolean;
    height?: number;
    /** 0 while in the mempool. */
    confirmations: number;
    /** Block time, seconds; for a pending transaction, when it was first seen here. */
    time?: number;
    /** The other side: who was paid, or an address the coins came from. */
    counterparty?: string;
    /** Signals BIP125 replaceability: some input's sequence is below 0xfffffffe. */
    rbf: boolean;
    /** Another pending transaction of the wallet's spends one of its outputs. */
    spentByPending: boolean;
    vsize: number;
    inputs: (WalletTxPart & { txid: string; vout: number })[];
    outputs: WalletTxPart[];
}

export interface Balance {
    /** In confirmed coins. */
    confirmed: bigint;
    /** In coins still waiting for their first confirmation. */
    pending: bigint;
    total: bigint;
}

export interface ScanResult {
    /** The first receive index never used: the address to hand out next. */
    nextReceiveIndex: number;
    nextChangeIndex: number;
    /** The same two, for each kind of address; the two above are the first kind's. */
    next: Record<AccountType, { receive: number; change: number }>;
    utxos: WalletUtxo[];
    balance: Balance;
    /** Newest first, pending before confirmed. */
    history: WalletTx[];
    tipHeight: number;
}

/** One transaction as the chain data has it, before it is put into words. */
export interface TxFacts {
    txid: string;
    inputs: (WalletTxPart & { txid: string; vout: number })[];
    outputs: WalletTxPart[];
    /** Unknown when some input's coin is not known. */
    fee?: bigint;
    confirmed: boolean;
    height?: number;
    time?: number;
    rbf: boolean;
    spentByPending: boolean;
    vsize: number;
}

/** What one transaction did to the wallet. */
export const classifyTx = (tx: TxFacts, tipHeight: number): WalletTx => {
    const sum = (parts: WalletTxPart[]) =>
        parts.reduce((s, p) => s + p.value, 0n);
    const spent = sum(tx.inputs.filter((p) => p.mine));
    const gained = sum(tx.outputs.filter((p) => p.mine));
    const external = tx.outputs.filter((p) => !p.mine);
    const feePaidByUs = spent > 0n;

    let direction: Direction;
    let amount: bigint;
    let counterparty: string | undefined;
    if (!feePaidByUs) {
        direction = "received";
        amount = gained;
        counterparty = tx.inputs.find((p) => p.address)?.address;
    } else if (external.length === 0) {
        direction = "self";
        // What landed on receive addresses; a consolidation to change is 0.
        amount = sum(tx.outputs.filter((p) => p.mine?.chain === 0));
        counterparty = tx.outputs.find((p) => p.mine?.chain === 0)?.address;
    } else {
        direction = "sent";
        amount = sum(external);
        counterparty = external.find((p) => p.address)?.address;
    }

    const height = tx.confirmed ? tx.height : undefined;
    return {
        txid: tx.txid,
        direction,
        amount,
        net: gained - spent,
        fee: tx.fee ?? 0n,
        feePaidByUs,
        confirmed: tx.confirmed,
        height,
        confirmations:
            height !== undefined ? Math.max(1, tipHeight - height + 1) : 0,
        time: tx.time,
        counterparty,
        rbf: tx.rbf,
        spentByPending: tx.spentByPending,
        vsize: tx.vsize,
        inputs: tx.inputs,
        outputs: tx.outputs,
    };
};

export const byNewest = (a: WalletTx, b: WalletTx) =>
    a.confirmed !== b.confirmed
        ? a.confirmed
            ? 1
            : -1
        : (b.height ?? 0) - (a.height ?? 0) ||
          (b.time ?? 0) - (a.time ?? 0) ||
          a.txid.localeCompare(b.txid);
