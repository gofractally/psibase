// The wallet's coins, kept by BDK. One wallet on the screen is two BDK
// wallets, each made from public descriptors only: the SegWit account
// (wpkh, BIP84) and the Taproot account (tr, BIP86). BDK follows the chain
// for both (address discovery up to the gap limit, unconfirmed and replaced
// transactions, reorganisations), knows the coins and the balance, chooses
// the coins of a payment, works out its fee and change, and lays it out as
// an unsigned PSBT. This module opens the two, keeps their records between
// visits, merges what they know into the one balance and history the
// screens show, and turns "pay this much to this address" into BDK's terms.
//
// It never signs: no private key or seed exists on this page (tx.ts takes
// the PSBT to digests, the vault signs those).
//
// BDK (bdk-wasm 0.4.0) builds a transaction from one wallet's coins only.
// A payment is therefore made from one kind of address when that kind has
// enough, the kind in use first. Only when neither has enough alone are two
// transactions made: the other kind's coins are all moved to a change
// address of the kind in use, and the payment spends that together with the
// kind's own coins. Both are built by BDK, signed in one request to the
// vault, and broadcast one after the other.
import type {
    ChangeSet,
    EsploraClient,
    KeychainKind,
    Psbt,
    TxBuilder,
    Wallet,
} from "@bitcoindevkit/bdk-wallet-web";
import { sha256 } from "@noble/hashes/sha2.js";
import { base64, hex } from "@scure/base";
import { Address, OutScript, Transaction } from "@scure/btc-signer";

import type { Account, AccountType, Chain, WalletAddress } from "./accounts";
import type { Recipient } from "./address";
import type { Bdk } from "./bdk";
import { BDK_NETWORK, type AccountDescriptors, accountDescriptors } from "./descriptors";
import { EsploraUnavailable } from "./esplora";
import { type FeeRate, wholeRate } from "./fees";
import type { Network } from "./networks";
import {
    GAP_LIMIT,
    type ScanResult,
    type TxFacts,
    type WalletTx,
    type WalletTxPart,
    type WalletUtxo,
    byNewest,
    classifyTx,
} from "./scan";
import type { WalletStore } from "./store";
import {
    type Draft,
    type DraftOutput,
    type DraftStep,
    RBF_SEQUENCE,
    type SignedTx,
    SpendError,
} from "./tx";

const TYPES: AccountType[] = ["segwit", "taproot"];

/**
 * The look-ahead given to BDK's full scan. It stops after this many unused
 * addresses beyond the last used one, and looks at one more to know.
 */
const STOP_GAP = GAP_LIMIT;
/** Requests in flight at once; public servers refuse a burst. */
const PARALLEL = 3;
/** How often BDK's client tries again a request a server asked it to slow down on. */
const RETRIES = 3;
/**
 * Between these, only the addresses already given out are asked about. A
 * full search (the look-ahead of 20 on every chain) finds what was paid to
 * addresses further on, such as ones another copy of this wallet gave out.
 */
const FULL_SCAN_EVERY_MS = 10 * 60 * 1000;
/**
 * A server takes a moment to show a transaction it has just been given, and
 * a sync that does not find it there would take it for dropped. For this
 * long a payment this wallet broadcast stays in the wallet regardless.
 */
const JUST_SENT_MS = 5 * 60 * 1000;
const SYNC_TIMEOUT_MS = 3 * 60 * 1000;
const FULL_SCAN_TIMEOUT_MS = 15 * 60 * 1000;

/** A signed input's witness, in weight units: P2WPKH (a 72-byte signature and a key), P2TR (one signature). */
const WITNESS_WEIGHT: Record<AccountType, number> = {
    segwit: 1 + (1 + 72) + (1 + 33),
    taproot: 1 + (1 + 64),
};

interface Half {
    type: AccountType;
    account: Account;
    descriptors: AccountDescriptors;
    wallet: Wallet;
    /** Everything the wallet has ever staged: what is kept between visits. */
    record: ChangeSet;
    key: string;
    /** When every chain was last searched to the gap limit, ms; 0: never. */
    fullScanAt: number;
    dirty: boolean;
}

interface Stored {
    v: 1;
    fullScanAt: number;
    /** BDK's ChangeSet, as its own JSON. */
    changes: string;
}

interface ParsedTx {
    inputs: { txid: string; vout: number }[];
    outputs: { script: string; value: bigint }[];
    rbf: boolean;
    vsize: number;
}

export interface CoinsOptions {
    bdk: Bdk;
    network: Network;
    accounts: Record<AccountType, Account>;
    /** Where the wallets' records are kept; none: nothing is kept. */
    store?: WalletStore;
}

export interface SyncOptions {
    /** Search every chain to the gap limit now. */
    full?: boolean;
    /**
     * A receive index that has been shown to be paid to, per kind: it is
     * watched from now on even though nothing has arrived yet.
     */
    shown?: Partial<Record<AccountType, number>>;
    /**
     * Called as each of the two wallets is brought up to date: what it
     * found is in the next snapshot. BDK's bindings report nothing finer
     * (no count of addresses checked within a wallet).
     */
    onProgress?: (done: number, total: number) => void;
}

export interface PaymentParams {
    recipient: Recipient;
    /** Satoshis to send, or "max" to send everything and have no change. */
    amount: bigint | "max";
    feeRate: FeeRate;
    /** The kind of address in use: its coins are spent first and change returns to it. */
    changeType: AccountType;
}

const chainOf = (keychain: KeychainKind): Chain => (keychain === "external" ? 0 : 1);

const withTimeout = async <T>(work: Promise<T>, ms: number): Promise<T> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
        return await Promise.race([
            work,
            new Promise<never>((_, reject) => {
                timer = setTimeout(() => reject(new Error("The server took too long.")), ms);
            }),
        ]);
    } finally {
        clearTimeout(timer);
    }
};

export class Coins {
    private readonly bdk: Bdk;
    private readonly network: Network;
    private readonly store?: WalletStore;
    private readonly halves: Half[];
    private readonly clients = new Map<string, EsploraClient>();
    private queue: Promise<void> = Promise.resolve();

    /** Coins spent by transactions the wallets saw without the transactions that made them. */
    private readonly prevouts = new Map<string, { script: string; value: bigint }>();
    private readonly parsed = new Map<string, ParsedTx>();
    private readonly own = new Map<string, WalletAddress | null>();
    /** Payments this wallet broadcast a moment ago. */
    private justSent: { txid: string; raw: Uint8Array; at: number }[] = [];
    /** Copies of a wallet with a not-yet-made transfer applied, by that transfer. */
    private readonly scratch = new Map<string, Wallet>();

    private constructor(opts: CoinsOptions, halves: Half[]) {
        this.bdk = opts.bdk;
        this.network = opts.network;
        this.store = opts.store;
        this.halves = halves;
    }

    /**
     * Whether both kinds of address have been searched to the gap limit, now
     * or on an earlier visit. Until then a snapshot is what has been found
     * so far, and an empty one does not mean an empty wallet.
     */
    get searched(): boolean {
        return this.halves.every((h) => h.fullScanAt > 0);
    }

    /** The two wallets, from their records where there are any. */
    static async open(opts: CoinsOptions): Promise<Coins> {
        const { bdk, network, store } = opts;
        const halves: Half[] = [];
        const kept: string[] = [];
        for (const type of TYPES) {
            const account = opts.accounts[type];
            const descriptors = accountDescriptors(type, network, account.xpub);
            // Per network and per key: another seed, account or network
            // has another descriptor.
            const key = `${network.id}.${type}.${hex.encode(sha256(new TextEncoder().encode(descriptors.external))).slice(0, 24)}`;
            let half: Half | undefined;
            const text = await store?.get(key);
            if (text) {
                try {
                    const stored = JSON.parse(text) as Stored;
                    // BDK refuses a record made for other descriptors.
                    const wallet = bdk.Wallet.load(
                        bdk.ChangeSet.from_json(stored.changes),
                        descriptors.external,
                        descriptors.internal,
                    );
                    if (wallet.network !== BDK_NETWORK[network.id])
                        throw new Error("The record is another network's.");
                    half = {
                        type,
                        account,
                        descriptors,
                        wallet,
                        record: bdk.ChangeSet.from_json(stored.changes),
                        key,
                        fullScanAt: Number(stored.fullScanAt) || 0,
                        dirty: false,
                    };
                    kept.push(stored.changes);
                } catch {
                    // Unreadable: the wallet is found again from the servers.
                    half = undefined;
                }
            }
            if (!half) {
                const wallet = bdk.Wallet.create(
                    BDK_NETWORK[network.id],
                    descriptors.external,
                    descriptors.internal,
                );
                const record = wallet.take_staged();
                if (!record) throw new Error("The wallet could not be made.");
                half = { type, account, descriptors, wallet, record, key, fullScanAt: 0, dirty: true };
            }
            halves.push(half);
        }
        const coins = new Coins(opts, halves);
        for (const changes of kept) coins.notePrevouts(changes);
        return coins;
    }

    private half(type: AccountType) {
        return this.halves.find((h) => h.type === type)!;
    }

    // ---------------------------------------------------------- records

    /** Coins a transaction spends that are not outputs of a transaction the wallet holds. */
    private notePrevouts(changes: string) {
        try {
            const txouts = (
                JSON.parse(changes) as {
                    tx_graph?: { txouts?: Record<string, { value: number; script_pubkey: string }> };
                }
            ).tx_graph?.txouts;
            for (const [outpoint, out] of Object.entries(txouts ?? {}))
                this.prevouts.set(outpoint, {
                    script: out.script_pubkey,
                    value: BigInt(out.value),
                });
        } catch {
            // Shown without where the coins came from.
        }
    }

    /** Take what the wallet has staged into its record. */
    private absorb(half: Half) {
        const staged = half.wallet.take_staged();
        if (!staged || staged.is_empty()) return;
        this.notePrevouts(staged.to_json());
        half.record.merge(staged);
        half.dirty = true;
    }

    private async persist(half: Half) {
        this.absorb(half);
        if (!half.dirty || !this.store) return;
        half.dirty = false;
        const stored: Stored = {
            v: 1,
            fullScanAt: half.fullScanAt,
            changes: half.record.to_json(),
        };
        await this.store.set(half.key, JSON.stringify(stored));
    }

    /** The wallets changed: what was worked out from their old state is void. */
    private changed() {
        this.scratch.clear();
        for (const [script, address] of this.own) if (!address) this.own.delete(script);
    }

    // ------------------------------------------------------------- sync

    private firstUnused(wallet: Wallet, keychain: KeychainKind): number {
        const unused = wallet.list_unused_addresses(keychain).map((a) => a.index);
        return unused.length > 0 ? Math.min(...unused) : wallet.next_derivation_index(keychain);
    }

    /**
     * Bring both wallets up to date from the first endpoint that answers.
     * One wallet after the other, a few requests at a time.
     */
    sync(endpoints: string[], opts: SyncOptions = {}): Promise<void> {
        const run = this.queue.then(() => this.syncNow(endpoints, opts));
        this.queue = run.catch(() => undefined);
        return run;
    }

    private async syncNow(endpoints: string[], opts: SyncOptions) {
        for (const half of this.halves) {
            const { wallet } = half;
            // The address a person is looking at is watched, used or not.
            const first = this.firstUnused(wallet, "external");
            const shown = Math.min(
                Math.max(first, opts.shown?.[half.type] ?? 0),
                first + GAP_LIMIT - 1,
            );
            if (wallet.next_derivation_index("external") <= shown)
                wallet.reveal_addresses_to("external", shown);

            const startedAt = Date.now();
            const full =
                opts.full === true ||
                half.fullScanAt === 0 ||
                startedAt - half.fullScanAt > FULL_SCAN_EVERY_MS;
            let done = false;
            let failure: unknown;
            for (const base of endpoints) {
                let client = this.clients.get(base);
                if (!client)
                    this.clients.set(base, (client = new this.bdk.EsploraClient(base, RETRIES)));
                try {
                    // The request is used up by the call: a new one for each try.
                    const update = full
                        ? await withTimeout(
                              client.full_scan(wallet.start_full_scan(), STOP_GAP, PARALLEL),
                              FULL_SCAN_TIMEOUT_MS,
                          )
                        : await withTimeout(
                              client.sync(wallet.start_sync_with_revealed_spks(), PARALLEL),
                              SYNC_TIMEOUT_MS,
                          );
                    wallet.apply_update(update);
                    done = true;
                    break;
                } catch (e) {
                    failure = e;
                }
            }
            if (!done)
                throw new EsploraUnavailable(
                    "The Bitcoin data server could not be reached. Check your connection, or the endpoints in Settings.",
                    { cause: failure },
                );
            if (full) {
                half.fullScanAt = startedAt;
                half.dirty = true;
            }
            this.keepJustSent(half);
            this.changed();
            await this.persist(half);
            opts.onProgress?.(this.halves.indexOf(half) + 1, this.halves.length);
        }
    }

    /** Put back a payment of ours that the server has not shown yet. */
    private keepJustSent(half: Half) {
        const now = Date.now();
        this.justSent = this.justSent.filter((s) => now - s.at < JUST_SENT_MS);
        if (this.justSent.length === 0) return;
        const held = new Set(half.wallet.transactions().map((t) => t.txid.toString()));
        for (const sent of this.justSent) {
            if (held.has(sent.txid)) continue;
            half.wallet.apply_unconfirmed_txs([
                new this.bdk.UnconfirmedTx(
                    this.bdk.Transaction.from_bytes(sent.raw),
                    // Seen after the sync that missed it, which is timed to
                    // the second.
                    BigInt(Math.floor(now / 1000) + 1),
                ),
            ]);
        }
    }

    /**
     * Transactions this wallet has just broadcast: the wallets know them at
     * once, as unconfirmed. A fee bump takes the place of what it replaces.
     */
    async sent(signed: Pick<SignedTx, "txs">, draft?: Pick<Draft, "replaces">) {
        const now = Date.now();
        let seen = BigInt(Math.floor(now / 1000));
        if (draft?.replaces) {
            this.justSent = this.justSent.filter((s) => s.txid !== draft.replaces);
            // Of two transactions spending the same coins BDK takes the
            // one seen later, to the second: the replacement is the later.
            for (const { wallet } of this.halves) {
                const last = wallet.get_tx(this.bdk.Txid.from_string(draft.replaces))
                    ?.chain_position.last_seen;
                if (last !== undefined && last >= seen) seen = last + 1n;
            }
        }
        for (const { hex: rawHex, txid } of signed.txs) {
            const raw = hex.decode(rawHex);
            this.justSent.push({ txid, raw, at: now });
            for (const half of this.halves)
                half.wallet.apply_unconfirmed_txs([
                    new this.bdk.UnconfirmedTx(this.bdk.Transaction.from_bytes(raw), seen),
                ]);
        }
        this.changed();
        for (const half of this.halves) await this.persist(half);
    }

    // --------------------------------------------------- what is shown

    /** One of the wallet's addresses, by its scriptPubKey (hex). */
    private mine(scriptHex: string): WalletAddress | undefined {
        // The wallet's scripts are a v0 key hash or a v1 key.
        if (!/^(0014[0-9a-f]{40}|5120[0-9a-f]{64})$/.test(scriptHex)) return undefined;
        const known = this.own.get(scriptHex);
        if (known !== undefined) return known ?? undefined;
        let found: WalletAddress | null = null;
        for (const half of this.halves) {
            const at = half.wallet.derivation_of_spk(this.bdk.ScriptBuf.from_hex(scriptHex));
            if (!at) continue;
            found = half.account.address(chainOf(at[0]), at[1]);
            break;
        }
        this.own.set(scriptHex, found);
        return found ?? undefined;
    }

    private addressOf(scriptHex: string): string | undefined {
        try {
            return Address(this.network.address).encode(OutScript.decode(hex.decode(scriptHex)));
        } catch {
            return undefined;
        }
    }

    private part(script: string, value: bigint): WalletTxPart {
        return { address: this.addressOf(script), script, value, mine: this.mine(script) };
    }

    /** Everything the screens show, from both wallets as one. */
    snapshot(): ScanResult {
        for (const half of this.halves) this.absorb(half);

        // A transaction between the two kinds of address is in both wallets.
        const seen = new Map<string, { confirmed: boolean; height?: number; time?: number }>();
        for (const { wallet } of this.halves)
            for (const entry of wallet.transactions()) {
                const txid = entry.txid.toString();
                const at = entry.chain_position;
                const anchor = at.anchor;
                const confirmed = at.is_confirmed && anchor !== undefined;
                if (!seen.has(txid) || confirmed)
                    seen.set(
                        txid,
                        confirmed
                            ? {
                                  confirmed,
                                  height: anchor.block_id.height,
                                  time: Number(anchor.confirmation_time),
                              }
                            : {
                                  confirmed,
                                  time:
                                      at.first_seen !== undefined
                                          ? Number(at.first_seen)
                                          : undefined,
                              },
                    );
                if (this.parsed.has(txid)) continue;
                const tx = entry.tx;
                this.parsed.set(txid, {
                    inputs: tx.input.map((i) => {
                        const from = i.previous_output;
                        return { txid: from.txid.toString(), vout: from.vout };
                    }),
                    outputs: tx.output.map((o) => ({
                        script: o.script_pubkey.to_hex_string(),
                        value: o.value.to_sat(),
                    })),
                    rbf: tx.is_explicitly_rbf,
                    vsize: tx.vsize,
                });
            }

        const spentByPending = new Set<string>();
        for (const [txid, state] of seen)
            if (!state.confirmed)
                for (const i of this.parsed.get(txid)!.inputs)
                    spentByPending.add(`${i.txid}:${i.vout}`);

        const tipHeight = Math.max(...this.halves.map((h) => h.wallet.latest_checkpoint.height));
        const history = [...seen].map(([txid, state]) => {
            const tx = this.parsed.get(txid)!;
            let known = true;
            const inputs = tx.inputs.map((i) => {
                const coin =
                    this.parsed.get(i.txid)?.outputs[i.vout] ??
                    this.prevouts.get(`${i.txid}:${i.vout}`);
                if (!coin) known = false;
                return {
                    txid: i.txid,
                    vout: i.vout,
                    ...(coin ? this.part(coin.script, coin.value) : { script: "", value: 0n }),
                };
            });
            const outputs = tx.outputs.map((o) => this.part(o.script, o.value));
            const sum = (parts: WalletTxPart[]) => parts.reduce((s, p) => s + p.value, 0n);
            const facts: TxFacts = {
                txid,
                inputs,
                outputs,
                fee: known ? sum(inputs) - sum(outputs) : undefined,
                ...state,
                rbf: tx.rbf,
                spentByPending: outputs.some((_, vout) => spentByPending.has(`${txid}:${vout}`)),
                vsize: tx.vsize,
            };
            return classifyTx(facts, tipHeight);
        });

        const utxos = this.halves.flatMap((half) =>
            half.wallet.list_unspent().map((coin): WalletUtxo => {
                const txid = coin.outpoint.txid.toString();
                return {
                    txid,
                    vout: coin.outpoint.vout,
                    value: coin.txout.value.to_sat(),
                    confirmed: seen.get(txid)?.confirmed ?? false,
                    address: half.account.address(chainOf(coin.keychain), coin.derivation_index),
                };
            }),
        );

        let confirmed = 0n;
        let total = 0n;
        for (const { wallet } of this.halves) {
            const balance = wallet.balance;
            confirmed += balance.confirmed.to_sat();
            total += balance.total.to_sat();
        }

        const next = Object.fromEntries(
            this.halves.map((h) => [
                h.type,
                {
                    receive: this.firstUnused(h.wallet, "external"),
                    change: this.firstUnused(h.wallet, "internal"),
                },
            ]),
        ) as Record<AccountType, { receive: number; change: number }>;

        return {
            nextReceiveIndex: next[TYPES[0]].receive,
            nextChangeIndex: next[TYPES[0]].change,
            next,
            utxos,
            balance: { confirmed, pending: total - confirmed, total },
            history: history.sort(byNewest),
            tipHeight,
        };
    }

    // ----------------------------------------------------- payments

    /** A failure of BDK's transaction builder, in the wallet's terms. */
    private explain(e: unknown, recipientScript?: Uint8Array): unknown {
        const { BdkError, BdkErrorCode: code } = this.bdk;
        if (!(e instanceof BdkError)) return e;
        switch (e.code) {
            case code.InsufficientFunds: {
                const data = e.data as { needed?: number; available?: number } | undefined;
                return new SpendError("insufficient", {
                    needed: data?.needed !== undefined ? BigInt(data.needed) : undefined,
                    available:
                        data?.available !== undefined ? BigInt(data.available) : undefined,
                });
            }
            case code.OutputBelowDustLimit:
                return new SpendError("dust", {
                    dust: recipientScript
                        ? this.bdk.ScriptBuf.from_bytes(recipientScript).minimal_non_dust().to_sat()
                        : undefined,
                });
            case code.NoUtxosSelected:
                return new SpendError("no-funds");
            case code.FeeRateTooLow:
                // Told in sat per 1000 weight units; a virtual byte is four.
                return new SpendError("bump-too-low", {
                    rate: typeof e.data === "number" ? wholeRate(BigInt(e.data) * 4n) : undefined,
                });
            case code.FeeTooLow:
                return new SpendError("bump-too-low");
            case code.TransactionNotFound:
            case code.TransactionConfirmed:
            case code.IrreplaceableTransaction:
                return new SpendError("bump-unavailable");
            default:
                return new Error(e.message);
        }
    }

    /**
     * Have a wallet build a transaction, and give the wallet back the change
     * address it set aside: a draft is only a proposal until it is sent.
     */
    private build(wallet: Wallet, configure: (builder: TxBuilder) => TxBuilder): Psbt {
        const psbt = configure(wallet.build_tx()).finish();
        wallet.cancel_tx(psbt.unsigned_tx);
        return psbt;
    }

    private step(psbt: Psbt): { step: DraftStep; outputs: DraftOutput[] } {
        const text = psbt.toString();
        const tx = Transaction.fromPSBT(base64.decode(text));
        const signers = Array.from({ length: tx.inputsLength }, (_, i) => {
            const input = tx.getInput(i);
            const address = input.witnessUtxo && this.mine(hex.encode(input.witnessUtxo.script));
            if (!address) throw new Error("The payment's inputs are not all this wallet's.");
            if (input.sequence !== RBF_SEQUENCE)
                throw new Error("The payment does not signal that it can be replaced.");
            return address;
        });
        const weight =
            tx.unsignedTx.length * 4 +
            2 +
            signers.reduce((w, a) => w + WITNESS_WEIGHT[a.type], 0);
        const outputs = Array.from({ length: tx.outputsLength }, (_, i): DraftOutput => {
            const { script, amount } = tx.getOutput(i);
            if (!script || amount === undefined) throw new Error("The payment has an empty output.");
            const scriptHex = hex.encode(script);
            return {
                address: this.addressOf(scriptHex) ?? "",
                script,
                amount,
                change: this.mine(scriptHex),
            };
        });
        return {
            step: { psbt: text, signers, fee: psbt.fee().to_sat(), vsize: Math.ceil(weight / 4) },
            outputs,
        };
    }

    private draft(psbts: Psbt[], replaces?: string): Draft {
        const built = psbts.map((p) => this.step(p));
        const steps = built.map((b) => b.step);
        return {
            steps,
            outputs: built[built.length - 1].outputs,
            fee: steps.reduce((s, x) => s + x.fee, 0n),
            vsize: steps.reduce((s, x) => s + x.vsize, 0),
            replaces,
        };
    }

    private spendable(half: Half): bigint {
        return half.wallet.list_unspent().reduce((s, c) => s + c.txout.value.to_sat(), 0n);
    }

    /**
     * The payment as BDK builds it: coins chosen, fee and change worked
     * out, replaceable (BIP125). Throws SpendError when it cannot be made.
     */
    draftPayment(p: PaymentParams): Draft {
        const { bdk } = this;
        const first = this.half(p.changeType);
        const second = this.halves.find((h) => h !== first)!;
        const have = { first: this.spendable(first), second: this.spendable(second) };
        const available = have.first + have.second;
        if (available === 0n) throw new SpendError("no-funds");
        if (p.amount !== "max" && p.amount <= 0n) throw new SpendError("zero");

        const satPerVb = wholeRate(p.feeRate) / 1000n;
        const amount = p.amount;
        const to = () => bdk.ScriptBuf.from_bytes(p.recipient.script);
        const base = (b: TxBuilder) =>
            b.version(2).ordering(bdk.TxOrdering.Untouched).fee_rate(new bdk.FeeRate(satPerVb));
        const pay = (b: TxBuilder) =>
            amount === "max"
                ? base(b).drain_wallet().drain_to(to())
                : base(b).add_recipient(new bdk.Recipient(to(), bdk.Amount.from_sat(amount)));

        const alone = (half: Half) => () => this.draft([this.build(half.wallet, pay)]);
        // Both kinds' coins: the second kind's are moved to the first, and
        // the payment is made from there.
        const together = () => {
            const dest = first.account.address(1, this.firstUnused(first.wallet, "internal"));
            let move: Psbt;
            try {
                move = this.build(second.wallet, (b) =>
                    base(b).drain_wallet().drain_to(bdk.ScriptBuf.from_bytes(dest.script)),
                );
            } catch (e) {
                // The second kind's coins are not worth their own fee: the
                // first kind's are all there is to pay with.
                if (this.explain(e) instanceof SpendError) throw new SpendError("insufficient");
                throw e;
            }
            const moved = move.unsigned_tx;
            const txid = moved.compute_txid().toString();
            // On a copy of the first wallet: the real one learns of the
            // transfer only if it is broadcast.
            const id = `${first.type}:${txid}`;
            let copy = this.scratch.get(id);
            if (!copy) {
                this.absorb(first);
                copy = bdk.Wallet.load(
                    bdk.ChangeSet.from_json(first.record.to_json()),
                    first.descriptors.external,
                    first.descriptors.internal,
                );
                copy.apply_unconfirmed_txs([
                    new bdk.UnconfirmedTx(moved, BigInt(Math.floor(Date.now() / 1000))),
                ]);
                this.scratch.set(id, copy);
            }
            try {
                return this.draft([move, this.build(copy, pay)]);
            } catch (e) {
                const why = this.explain(e, p.recipient.script);
                // The transfer's fee is part of what the payment needs.
                if (why instanceof SpendError && why.figures.needed !== undefined)
                    throw new SpendError(why.code, {
                        ...why.figures,
                        needed: why.figures.needed + move.fee().to_sat(),
                    });
                throw why;
            }
        };

        const ways =
            amount === "max"
                ? [have.second === 0n ? alone(first) : have.first === 0n ? alone(second) : together]
                : [
                      ...(have.first > 0n ? [alone(first)] : []),
                      ...(have.second > 0n ? [alone(second)] : []),
                      ...(have.first > 0n && have.second > 0n ? [together] : []),
                  ];
        let needed: bigint | undefined;
        for (const way of ways) {
            try {
                return way();
            } catch (e) {
                const why = this.explain(e, p.recipient.script);
                if (!(why instanceof SpendError) || why.code !== "insufficient") throw why;
                needed = why.figures.needed ?? needed;
            }
        }
        // Sending everything: what there is does not cover the fee and the
        // smallest amount that may be sent.
        if (amount === "max")
            throw new SpendError("dust", { available, fee: needed });
        throw new SpendError("insufficient", {
            available,
            needed,
            fee: needed !== undefined ? needed - amount : undefined,
        });
    }

    /**
     * The same payment at a higher fee, built by BDK from the transaction
     * it replaces (BIP125): the same payees, the difference taken from the
     * change, or from more of the wallet's coins.
     */
    draftBump(tx: WalletTx, feeRate: FeeRate): Draft {
        const type = tx.inputs[0]?.mine?.type;
        if (tx.confirmed || !type || tx.inputs.some((i) => i.mine?.type !== type))
            throw new SpendError("bump-unavailable");
        const { bdk } = this;
        const half = this.half(type);
        try {
            const psbt = half.wallet
                .build_fee_bump(bdk.Txid.from_string(tx.txid))
                .ordering(bdk.TxOrdering.Untouched)
                .fee_rate(new bdk.FeeRate(wholeRate(feeRate) / 1000n))
                .finish();
            half.wallet.cancel_tx(psbt.unsigned_tx);
            return this.draft([psbt], tx.txid);
        } catch (e) {
            throw this.explain(e);
        }
    }
}
