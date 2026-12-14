import { CircleCheck, ExternalLink, Loader2 } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { broadcastTx } from "@/lib/bitcoin/esplora";
import { formatRate } from "@/lib/bitcoin/fees";
import { shorten } from "@/lib/bitcoin/format";
import { explorerTxUrl } from "@/lib/bitcoin/networks";
import {
    type Draft,
    type SignedTx,
    draftTotals,
    signDraft,
} from "@/lib/bitcoin/tx";
import { errorText } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";

import {
    AddressText,
    Amount,
    CopyButton,
    NetworkBadge,
    Notice,
    PrimaryButton,
    Row,
    Screen,
    SecondaryButton,
    Section,
} from "./ui";

/**
 * The last look before money moves: every output of the transaction with
 * its full address, the fee, and the total leaving the wallet. Confirming
 * signs through the keys and broadcasts.
 */
export const Review = ({
    draft,
    title = "Review payment",
    onBack,
    onSent,
}: {
    draft: Draft;
    title?: string;
    onBack: () => void;
    onSent: (signed: SignedTx) => void;
}) => {
    const { network, keys, source, addPending } = useWallet();
    const [busy, setBusy] = useState<"signing" | "sending" | null>(null);
    const [error, setError] = useState<string>();
    const totals = draftTotals(draft);
    const self = totals.sent === 0n;
    // A fee this large against the amount is usually a mistake worth a pause.
    const feeHeavy = !self && totals.fee * 4n > totals.sent;

    const confirm = async () => {
        setError(undefined);
        try {
            setBusy("signing");
            const signed = await signDraft(draft, keys);
            setBusy("sending");
            // In order: a payment may spend the transaction before it.
            for (const tx of signed.txs)
                await broadcastTx(source, tx.hex, tx.txid);
            addPending(signed, draft);
            onSent(signed);
        } catch (e) {
            setError(errorText(e, network));
        } finally {
            setBusy(null);
        }
    };

    return (
        <Screen
            title={title}
            aside={<NetworkBadge network={network} />}
            back={{ onClick: onBack, label: "Edit" }}
            lede={
                network.isTest
                    ? `This is a ${network.name} transaction. Test coins have no value.`
                    : "Bitcoin payments cannot be reversed. Check the address and amount."
            }
        >
            <div className="bg-card rounded-3xl border px-5 py-6 text-center">
                <p className="text-muted-foreground text-sm">
                    {self ? "Moving within your wallet" : "You are sending"}
                </p>
                <Amount
                    sats={
                        self
                            ? draft.outputs.reduce((s, o) => s + o.amount, 0n)
                            : totals.sent
                    }
                    network={network}
                    className="mt-1 block text-3xl font-semibold tracking-tight"
                />
            </div>

            <Section title="Outputs">
                <ol className="divide-y rounded-2xl border" data-testid="review-outputs">
                    {draft.outputs.map((o, i) => (
                        <li key={i} className="space-y-1.5 px-4 py-3.5">
                            <div className="flex items-baseline justify-between gap-3">
                                <span className="text-sm font-medium">
                                    {o.change
                                        ? o.change.chain === 1
                                            ? "Back to your wallet (change)"
                                            : "To your wallet"
                                        : "Recipient"}
                                </span>
                                <Amount
                                    sats={o.amount}
                                    network={network}
                                    className="font-medium"
                                />
                            </div>
                            <AddressText
                                address={o.address}
                                className="text-[13px] leading-relaxed"
                            />
                        </li>
                    ))}
                </ol>
            </Section>

            <div className="divide-y">
                <Row label="Network fee">
                    <Amount sats={totals.fee} network={network} />
                </Row>
                <Row label="Fee rate">
                    <span className="figures">
                        {formatRate(totals.feeRate)} sat/vB
                    </span>
                </Row>
                <Row label="Network">
                    <span className="inline-flex items-center gap-2">
                        {network.name}
                        <NetworkBadge network={network} />
                    </span>
                </Row>
                <Row label="Total leaving your wallet" strong>
                    <Amount sats={totals.total} network={network} />
                </Row>
            </div>

            {draft.steps.length > 1 && (
                <Notice tone="info">
                    This payment needs both your Standard and your Taproot
                    coins. They are first brought together in a transaction
                    of their own, so two transactions are sent and the fee
                    shown is for both.
                </Notice>
            )}
            {feeHeavy && (
                <Notice tone="warn">
                    The fee is more than a quarter of the amount you are
                    sending.
                </Notice>
            )}
            {error && (
                <Notice tone="error" title="The payment was not sent">
                    {error}
                </Notice>
            )}

            <div className="flex flex-col-reverse gap-3 sm:flex-row">
                <SecondaryButton
                    className="sm:flex-1"
                    onClick={onBack}
                    disabled={busy !== null}
                >
                    Back
                </SecondaryButton>
                <PrimaryButton
                    className="sm:flex-[2]"
                    onClick={() => void confirm()}
                    disabled={busy !== null}
                    data-testid="confirm-send"
                >
                    {busy && <Loader2 className="size-5 animate-spin" />}
                    {busy === "signing"
                        ? "Waiting for your vault…"
                        : busy === "sending"
                          ? "Sending…"
                          : "Confirm and send"}
                </PrimaryButton>
            </div>
        </Screen>
    );
};

/** After a broadcast: what was sent and where to follow it. */
export const Sent = ({
    signed,
    draft,
    title = "Payment sent",
}: {
    signed: SignedTx;
    draft: Draft;
    title?: string;
}) => {
    const { network } = useWallet();
    const totals = draftTotals(draft);
    return (
        <div
            className="mx-auto flex w-full max-w-xl flex-col items-center px-5 pb-12 pt-12 text-center"
            data-testid="sent"
        >
            <CircleCheck
                className="size-16 text-emerald-500"
                strokeWidth={1.5}
                aria-hidden
            />
            <h1 className="mt-4 text-2xl font-bold tracking-tight">{title}</h1>
            {totals.sent > 0n && (
                <Amount
                    sats={totals.sent}
                    network={network}
                    className="mt-2 text-xl font-medium"
                />
            )}
            <p className="text-muted-foreground mt-3 max-w-sm text-sm leading-relaxed">
                It is on its way to the network and shows as pending in your
                activity until it is confirmed in a block.
            </p>

            <div className="bg-card mt-8 w-full rounded-2xl border px-4 py-3 text-left">
                <p className="text-muted-foreground text-xs font-semibold uppercase tracking-wider">
                    Transaction ID
                </p>
                <div className="mt-1 flex items-center gap-2">
                    <span
                        className="min-w-0 flex-1 break-all font-mono text-[13px]"
                        title={signed.txid}
                    >
                        <span className="sm:hidden">
                            {shorten(signed.txid, 14, 14)}
                        </span>
                        <span className="hidden sm:inline">{signed.txid}</span>
                    </span>
                    <CopyButton
                        text={signed.txid}
                        label="Copy transaction ID"
                        iconOnly
                        variant="ghost"
                    />
                </div>
                {explorerTxUrl(network, signed.txid) && (
                <Button
                        asChild
                        variant="link"
                        className="mt-1 h-auto p-0 text-sm"
                    >
                        <a
                            href={explorerTxUrl(network, signed.txid)}
                            target="_blank"
                            rel="noreferrer noopener"
                        >
                            View on block explorer
                            <ExternalLink className="size-3.5" />
                        </a>
                    </Button>
                )}
            </div>

            <div className="mt-8 flex w-full flex-col gap-3 sm:flex-row">
                <SecondaryButton asChild className="sm:flex-1">
                    <Link to={`/tx/${signed.txid}`}>View details</Link>
                </SecondaryButton>
                <PrimaryButton asChild className="sm:flex-1">
                    <Link to="/">Done</Link>
                </PrimaryButton>
            </div>
        </div>
    );
};
