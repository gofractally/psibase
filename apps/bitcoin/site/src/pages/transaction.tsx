import { ExternalLink, Zap } from "lucide-react";
import { useMemo, useState } from "react";
import { useParams } from "react-router-dom";

import { DIRECTION, DirectionIcon, headline } from "@/components/activity";
import { Review, Sent } from "@/components/review";
import {
    AddressText,
    Amount,
    CopyButton,
    NetworkBadge,
    Notice,
    PrimaryButton,
    Row,
    Screen,
    Section,
} from "@/components/ui";

import { useWallet } from "@/hooks/use-wallet";
import {
    type FeeRate,
    MAX_FEE_RATE,
    formatRate,
    parseRate,
    rateOf,
} from "@/lib/bitcoin/fees";
import { explorerTxUrl } from "@/lib/bitcoin/networks";
import type { WalletTx, WalletTxPart } from "@/lib/bitcoin/scan";
import {
    type Draft,
    type SignedTx,
    canBump,
    minBumpRate,
} from "@/lib/bitcoin/tx";
import { confirmationsText, dateTime, errorText } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const Parts = ({ parts }: { parts: WalletTxPart[] }) => {
    const { network } = useWallet();
    return (
        <ul className="divide-y rounded-2xl border">
            {parts.map((p, i) => (
                <li key={i} className="space-y-1 px-4 py-3">
                    <div className="flex items-baseline justify-between gap-3">
                        <span
                            className={cn(
                                "rounded-md px-1.5 py-0.5 text-[11px] font-semibold",
                                p.mine
                                    ? "bg-[var(--net)]/15 text-[var(--net)]"
                                    : "bg-muted text-muted-foreground",
                            )}
                        >
                            {p.mine
                                ? p.mine.chain === 1
                                    ? "Yours (change)"
                                    : "Yours"
                                : "Not yours"}
                        </span>
                        <Amount sats={p.value} network={network} className="text-sm" />
                    </div>
                    {p.address ? (
                        <AddressText
                            address={p.address}
                            className="text-[13px] leading-relaxed"
                        />
                    ) : (
                        <span className="text-muted-foreground text-sm">
                            No address (data or non-standard output)
                        </span>
                    )}
                </li>
            ))}
        </ul>
    );
};

/**
 * Raising the fee of a payment that is still waiting: the same payment is
 * signed again at a higher rate and replaces the first (BIP125).
 */
const SpeedUp = ({
    tx,
    onReview,
}: {
    tx: WalletTx;
    onReview: (draft: Draft) => void;
}) => {
    const { network, fees, coins } = useWallet();
    const floor = minBumpRate(tx);
    const suggested = fees[0].rate > floor ? fees[0].rate : floor;
    const [open, setOpen] = useState(false);
    const [text, setText] = useState(formatRate(suggested));

    const result = useMemo((): { draft?: Draft; error?: string } => {
        const rate: FeeRate | null = parseRate(text);
        if (rate === null) return { error: "Enter a rate in sat/vB." };
        if (rate > MAX_FEE_RATE)
            return { error: "That rate is far too high to be intended." };
        if (rate < floor)
            return {
                error: `A replacement must pay at least ${formatRate(floor)} sat/vB.`,
            };
        if (!coins) return {};
        try {
            return { draft: coins.draftBump(tx, rate) };
        } catch (e) {
            return { error: errorText(e, network) };
        }
    }, [text, tx, floor, network, coins]);

    if (!open)
        return (
            <Button
                variant="outline"
                className="h-11 w-full rounded-2xl"
                onClick={() => setOpen(true)}
            >
                <Zap className="size-4" />
                Speed up
            </Button>
        );
    return (
        <div className="bg-card space-y-4 rounded-2xl border p-4">
            <div>
                <h2 className="font-semibold">Speed up this payment</h2>
                <p className="text-muted-foreground mt-1 text-sm leading-relaxed">
                    The payment is sent again with a higher fee, taken from
                    your change or, if that is not enough, from more of your
                    coins. The recipient gets the same amount. It is
                    paying {formatRate(rateOf(tx.fee, tx.vsize))} sat/vB now.
                </p>
            </div>
            <div className="space-y-1.5">
                <Label htmlFor="bump-rate">New fee rate (sat/vB)</Label>
                <Input
                    id="bump-rate"
                    inputMode="decimal"
                    autoComplete="off"
                    value={text}
                    onChange={(e) => setText(e.target.value)}
                    aria-invalid={result.error !== undefined}
                    aria-describedby="bump-help"
                    className="figures h-11 rounded-xl"
                />
                <p
                    id="bump-help"
                    aria-live="polite"
                    className={cn(
                        "min-h-5 text-sm",
                        result.error ? "text-destructive" : "text-muted-foreground",
                    )}
                >
                    {result.error ??
                        (result.draft && (
                            <>
                                New fee:{" "}
                                <Amount sats={result.draft.fee} network={network} />{" "}
                                (was <Amount sats={tx.fee} network={network} />)
                            </>
                        ))}
                </p>
            </div>
            <div className="flex gap-3">
                <Button
                    variant="secondary"
                    className="h-11 flex-1 rounded-2xl"
                    onClick={() => setOpen(false)}
                >
                    Cancel
                </Button>
                <PrimaryButton
                    className="h-11 flex-[2]"
                    disabled={!result.draft}
                    onClick={() => result.draft && onReview(result.draft)}
                >
                    Review
                </PrimaryButton>
            </div>
        </div>
    );
};

export const TransactionPage = () => {
    const { txid = "" } = useParams();
    const { network, scan, scanError, unit } = useWallet();
    const [bump, setBump] = useState<Draft>();
    const [bumped, setBumped] = useState<{ signed: SignedTx; draft: Draft }>();
    const tx = scan?.history.find((t) => t.txid === txid);

    if (bumped)
        return (
            <Sent
                signed={bumped.signed}
                draft={bumped.draft}
                title="Replacement sent"
            />
        );
    if (bump)
        return (
            <Review
                draft={bump}
                title="Review replacement"
                onBack={() => setBump(undefined)}
                onSent={(signed) => setBumped({ signed, draft: bump })}
            />
        );

    const explorer = /^[0-9a-f]{64}$/.test(txid) && explorerTxUrl(network, txid) ? (
        <Button asChild variant="link" className="h-auto p-0 text-sm">
            <a
                href={explorerTxUrl(network, txid)}
                target="_blank"
                rel="noreferrer noopener"
            >
                View on block explorer
                <ExternalLink className="size-3.5" />
            </a>
        </Button>
    ) : null;

    if (!tx)
        return (
            <Screen title="Transaction" aside={<NetworkBadge network={network} />}>
                {!scan && !scanError ? (
                    <div className="space-y-4" aria-busy>
                        <Skeleton className="h-28 w-full rounded-3xl" />
                        <Skeleton className="h-40 w-full rounded-2xl" />
                    </div>
                ) : (
                    <Notice
                        tone={scanError ? "error" : "info"}
                        title={
                            scanError
                                ? "Could not load your wallet"
                                : "Not in this account"
                        }
                        action={explorer}
                    >
                        {scanError
                            ? scanError.message
                            : `This transaction is not in the history of the account that is open on ${network.name}. It may belong to your other account type or another network, or have been replaced.`}
                    </Notice>
                )}
            </Screen>
        );

    const d = DIRECTION[tx.direction];
    return (
        <Screen title={d.label} aside={<NetworkBadge network={network} />}>
            <div className="bg-card flex flex-col items-center rounded-3xl border px-5 py-6 text-center">
                <DirectionIcon tx={tx} className="size-12" />
                <Amount
                    sats={headline(tx)}
                    network={network}
                    unit={unit}
                    sign
                    className={cn(
                        "mt-3 text-3xl font-semibold tracking-tight",
                        tx.direction === "received" &&
                            "text-emerald-600 dark:text-emerald-400",
                    )}
                />
                <p
                    className={cn(
                        "mt-2 rounded-full px-3 py-1 text-sm font-medium",
                        tx.confirmed
                            ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                            : "bg-amber-500/10 text-amber-700 dark:text-amber-300",
                    )}
                    data-testid="tx-status"
                >
                    {tx.confirmed
                        ? confirmationsText(tx.confirmations)
                        : "Pending · waiting for a block"}
                </p>
            </div>

            {canBump(tx) && <SpeedUp tx={tx} onReview={setBump} />}

            <div className="divide-y">
                {tx.direction === "sent" && (
                    <Row label="Amount sent">
                        <Amount sats={tx.amount} network={network} />
                    </Row>
                )}
                {tx.direction === "received" && (
                    <Row label="Amount received">
                        <Amount sats={tx.amount} network={network} />
                    </Row>
                )}
                <Row label={tx.feePaidByUs ? "Network fee (paid by you)" : "Network fee (paid by sender)"}>
                    <Amount sats={tx.fee} network={network} />
                    <span className="text-muted-foreground figures block text-xs">
                        {formatRate(rateOf(tx.fee, tx.vsize))} sat/vB
                    </span>
                </Row>
                {tx.feePaidByUs && (
                    <Row label="Effect on your balance" strong>
                        <Amount sats={tx.net} network={network} sign />
                    </Row>
                )}
                <Row label={tx.confirmed ? "Confirmed" : "First seen"}>
                    {tx.time ? dateTime(tx.time) : "Just now"}
                </Row>
                {tx.height !== undefined && (
                    <Row label="Block">
                        <span className="figures">
                            {tx.height.toLocaleString("en")}
                        </span>
                    </Row>
                )}
                {!tx.confirmed && (
                    <Row label="Replaceable (RBF)">{tx.rbf ? "Yes" : "No"}</Row>
                )}
            </div>

            <Section title="Transaction ID">
                <div className="flex items-start gap-2">
                    <span className="min-w-0 flex-1 break-all font-mono text-[13px] leading-relaxed">
                        {tx.txid}
                    </span>
                    <CopyButton
                        text={tx.txid}
                        label="Copy transaction ID"
                        iconOnly
                        variant="ghost"
                    />
                </div>
                <div className="mt-1">{explorer}</div>
            </Section>

            <Section title={`From · ${tx.inputs.length} input${tx.inputs.length === 1 ? "" : "s"}`}>
                <Parts parts={tx.inputs} />
            </Section>
            <Section title={`To · ${tx.outputs.length} output${tx.outputs.length === 1 ? "" : "s"}`}>
                <Parts parts={tx.outputs} />
            </Section>
        </Screen>
    );
};
