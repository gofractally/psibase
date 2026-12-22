import { useEffect, useMemo, useState } from "react";

import { batchQuery } from "@/generated/batch.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { type EthCall, batchCall, refusalOf } from "@/lib/plugin";
import { SETTLED, signedText } from "@/lib/words";

import { Account, Address, CallToSend, CoinAmount, Failed, Hex } from "./ui";

/** A batch as the bridge says it among its batches: `sums` is what it pays, coin by coin. */
export type BatchRow = { nonce: bigint; status: number; gathered: number; sums: readonly { coin: { label: string; places: number }; total: bigint }[]; block: string };
/** One of the vault's signers. */
export type Signer = { index: number; provider: string; address: string };

/**
 * One batch: what it pays (coin by coin in all, then each payment with its
 * coin, written with the coin's own places), whose signatures are gathered, and, once two
 * are, the call that executes it on the vault. The call is the plugin's
 * (`batch_call`), asked for when the batch's own answer says there is one
 * and again when it says another; nothing here sends it.
 */
export const BatchSheet = ({ nonce, row, signers, onClose }: { nonce: bigint; row: BatchRow | undefined; signers: readonly Signer[]; onClose: () => void }) => {
    const { plugin, account } = useSession();
    const variables = useMemo(() => ({ nonce }), [nonce]);
    const detail = useLiveQuery(plugin, "batch", batchQuery, variables, null);
    const batch = detail.data?.batch;
    const settled = row?.status === SETTLED;
    // (The call there is to send: none before two signatures, none once the batch is settled.)
    const toSend = settled ? "" : (batch?.call ?? "");
    const [said, setSaid] = useState<{ of: string; call?: EthCall; refusal?: string }>();
    useEffect(() => {
        if (!toSend) return;
        let shown = true;
        batchCall(plugin, account ?? null, nonce).then(
            (call) => shown && setSaid({ of: toSend, call }),
            (error) => shown && setSaid({ of: toSend, refusal: refusalOf(error) }),
        );
        return () => {
            shown = false;
        };
    }, [plugin, account, nonce, toSend]);
    const call = toSend && said?.of === toSend ? said : undefined;
    return (
        <div className="sheet" role="region" aria-label={`Batch ${nonce}`} data-testid="batch">
            <h3>Batch {`${nonce}`}</h3>
            {detail.error && <Failed words={detail.error} onRead={detail.retry} />}
            {!detail.data && !detail.error && (
                <p className="quiet" aria-busy="true">
                    Reading the batch…
                </p>
            )}
            {detail.data && !batch && !detail.error && <p className="quiet">There is no such batch.</p>}
            {batch && (
                <>
                    {row && (
                        <div className="kv">
                            <span>Signatures</span>
                            <b data-testid="batch-signed">{settled ? "settled" : signedText(row.gathered, signers.length)}</b>
                        </div>
                    )}
                    {settled && row?.block && (
                        <p className="quiet" data-testid="batch-settled">
                            Its execution is proven in the Ethereum block <Hex hex={row.block} />
                        </p>
                    )}
                    <h4>Pays</h4>
                    {row && row.sums.length > 1 && (
                        <p className="quiet" data-testid="batch-sums">
                            In all:{" "}
                            {row.sums.map((sum, at) => (
                                <span key={sum.coin.label}>
                                    {at > 0 && ", "}
                                    <CoinAmount units={sum.total} places={sum.coin.places} /> {sum.coin.label}
                                </span>
                            ))}
                        </p>
                    )}
                    <ul className="list" data-testid="batch-payments">
                        {batch.payments.map((payment, at) => (
                            <li key={at}>
                                <span>
                                    <CoinAmount units={payment.amount} places={payment.coin.places} /> {payment.coin.label}
                                </span>
                                <small>
                                    to <Address digits={payment.address} />
                                </small>
                            </li>
                        ))}
                    </ul>
                    <h4>Signers</h4>
                    <ul className="list" data-testid="batch-signers">
                        {signers.map((signer) => (
                            <li key={signer.index}>
                                <span>
                                    <Account name={signer.provider} />
                                </span>
                                <small>{row && row.gathered & (1 << signer.index) ? "gathered" : batch.published[signer.index] ? "published" : "not yet"}</small>
                            </li>
                        ))}
                    </ul>
                    {!settled && <p className="quiet">Which signatures are published is as of when this was opened.</p>}
                    {toSend && (
                        <>
                            <h4>The call to the vault</h4>
                            {call?.call && <CallToSend call={call.call} />}
                            {call?.refusal && (
                                <p className="note bad" role="alert">
                                    {call.refusal}
                                </p>
                            )}
                        </>
                    )}
                </>
            )}
            <div className="bar">
                <button type="button" className="b q" onClick={onClose}>
                    Close
                </button>
            </div>
        </div>
    );
};
