import { Link } from "react-router-dom";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { QueryError } from "@/components/query-error";

import { useAssetMap } from "@/hooks/use-assets";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useCreditLines, useObligations } from "@/hooks/use-tally-data";
import { accountHref } from "@/lib/account-groups";
import { formatMoney, humanToRaw } from "@/lib/amount";
import { hasLine, tokenBuyFillers, twoWayFillers } from "@/lib/fillers";

export type TradeLeg =
    | { kind: "tally"; assetId: number; symbol: string }
    | { kind: "token"; tokenId: number; symbol: string };

/**
 * One order to look at. Say which kind it is, because who can fill it
 * depends on that:
 * - `twoWay`: a two-way rate between two IOUs.
 * - `settle`: a one-sided IOU order. Anyone with that debt can fill it by
 *   rebooking it, with no credit line. Unless it is rebook-only, it can also
 *   open a new trade.
 * - `tokenSide`: an IOU traded for tokens. `buy` means you buy the IOU.
 */
export type TradePair = {
    left: TradeLeg;
    right: TradeLeg;
    twoWay?: boolean;
    settle?: {
        fromAssetId: number;
        posterIsCreditor: boolean;
        /** Settles debt only. It can never open a new trade. */
        rebookOnly: boolean;
    };
    tokenSide?: "buy" | "sell";
};

type Row = { account: string; name: string; detail: string };

function RowList({ rows }: { rows: Row[] }) {
    return (
        <ul className="space-y-1">
            {rows.map((row) => (
                <li key={row.account}>
                    <Link
                        to={accountHref(row.account)}
                        className="hover:bg-muted flex items-baseline justify-between gap-3 rounded-md px-2 py-1.5"
                    >
                        <span className="font-medium">{row.name}</span>
                        <span className="text-muted-foreground text-right text-sm">
                            {row.detail}
                        </span>
                    </Link>
                </li>
            ))}
        </ul>
    );
}

function Section({
    title,
    hint,
    rows,
}: {
    title: string;
    hint: string;
    rows: Row[];
}) {
    if (rows.length === 0) return null;
    return (
        <section className="space-y-1">
            <h2 className="text-sm font-medium">{title}</h2>
            <p className="text-muted-foreground text-sm">{hint}</p>
            <RowList rows={rows} />
        </section>
    );
}

export function TradeNetworkDialog({
    pair,
    onOpenChange,
}: {
    pair: TradePair | null;
    onOpenChange: (open: boolean) => void;
}) {
    const { user, label } = useTallyContacts("/trade");
    const credit = useCreditLines();
    const balances = useObligations();
    const currencies = useAssetMap();
    const { data: lines = [] } = credit;
    const { data: obligations = [] } = balances;
    const { precisionOf } = currencies;
    const queries = [credit, balances, currencies];
    const isLoading = queries.some((q) => q.isPending);
    const failed = queries.filter((q) => q.isError);
    const left = pair?.left;
    const right = pair?.right;
    const byName = (a: Row, b: Row) => a.name.localeCompare(b.name);

    let settleRows: Row[] = [];
    let openRows: Row[] = [];
    let summary = "";
    let settleTitle = "Can convert a balance";
    let settleHint =
        "Existing debts change currency at your rate. No credit line needed.";
    let openHint =
        "Your line to them in one asset, and their line to you in the other.";
    let showOpen = false;

    if (pair && user && left?.kind === "tally" && right?.kind === "tally") {
        const a = left.assetId;
        const b = right.assetId;
        const sym = (id: number) => (id === a ? left.symbol : right.symbol);

        if (pair.twoWay) {
            const fillers = twoWayFillers(lines, obligations, user, a, b);
            showOpen = true;
            settleRows = fillers
                .filter((f) => f.debtAssets.length > 0)
                .map((f) => ({
                    account: f.account,
                    name: label(f.account),
                    detail: `debt in ${f.debtAssets.map(sym).join(" and ")}`,
                }))
                .sort(byName);
            openRows = fillers
                .filter((f) => f.opens.length > 0)
                .map((f) => ({
                    account: f.account,
                    name: label(f.account),
                    detail: f.opens
                        .map(([from, to]) => `${sym(from)} → ${sym(to)}`)
                        .join(", "),
                }))
                .sort(byName);
            summary =
                settleRows.length + openRows.length === 0
                    ? `Nobody can fill this yet: it needs a debt between you in ${left.symbol} or ${right.symbol}, or a matching pair of credit lines.`
                    : "Anyone with a debt to or from you in either currency can convert it at your rate.";
        } else if (pair.settle) {
            const { fromAssetId, posterIsCreditor, rebookOnly } = pair.settle;
            const toAssetId = fromAssetId === a ? b : a;
            const precision = precisionOf(fromAssetId);
            const fromSymbol = sym(fromAssetId);
            const sums = new Map<string, bigint>();
            for (const row of obligations) {
                if (row.assetId !== fromAssetId) continue;
                const owedToYou = row.creditor === user;
                const youOwe = row.debtor === user;
                if (posterIsCreditor ? !owedToYou : !youOwe) continue;
                const other = owedToYou ? row.debtor : row.creditor;
                sums.set(
                    other,
                    (sums.get(other) ?? 0n) +
                        humanToRaw(row.amount || "0", precision),
                );
            }
            settleTitle = "Can convert now";
            settleRows = [...sums]
                .filter(([, raw]) => raw > 0n)
                .map(([account, raw]) => ({
                    account,
                    name: label(account),
                    detail: `${posterIsCreditor ? "owes you" : "you owe"} ${formatMoney(raw, precision, fromSymbol)}`,
                }))
                .sort(byName);

            // Only a creditor-side order that is not rebook-only opens trades.
            showOpen = posterIsCreditor && !rebookOnly;
            if (showOpen) {
                const others = new Set<string>();
                for (const l of lines) {
                    if (l.assetId === fromAssetId && l.creditor === user) {
                        others.add(l.debtor);
                    }
                }
                openRows = [...others]
                    .filter(
                        (o) => o !== user && hasLine(lines, o, user, toAssetId),
                    )
                    .map((account) => ({
                        account,
                        name: label(account),
                        detail: `${fromSymbol} → ${sym(toAssetId)}`,
                    }))
                    .sort(byName);
                openHint = `Your ${fromSymbol} line to them and their ${sym(toAssetId)} line to you.`;
            }

            summary =
                settleRows.length > 0
                    ? `${posterIsCreditor ? "People who owe you" : "People you owe"} ${fromSymbol} can convert it into ${sym(toAssetId)}.${showOpen && openRows.length > 0 ? " Others can open a new trade." : ""}`
                    : `${posterIsCreditor ? "Nobody owes you" : "You owe nobody"} ${fromSymbol} right now, so there is no debt to convert.${showOpen && openRows.length > 0 ? " Others can still open a new trade." : ""}`;
        }
    } else if (pair && user && pair.tokenSide) {
        const iou = left?.kind === "tally" ? left : right;
        if (iou?.kind === "tally") {
            if (pair.tokenSide === "sell") {
                summary =
                    "Anyone with the tokens in their wallet can fill this.";
            } else {
                const accounts = tokenBuyFillers(
                    lines,
                    obligations,
                    user,
                    iou.assetId,
                );
                settleTitle = "Can fill";
                settleHint = `Accounts you've given a ${iou.symbol} line, or that you owe ${iou.symbol}.`;
                settleRows = accounts
                    .map((account) => ({
                        account,
                        name: label(account),
                        detail: "",
                    }))
                    .sort(byName);
                summary =
                    accounts.length === 0
                        ? `Nobody can fill this yet: it needs someone you gave a ${iou.symbol} credit line or owe ${iou.symbol}.`
                        : `These accounts can draw on your ${iou.symbol} line, or unwind ${iou.symbol} you owe them, and receive your tokens.`;
            }
        }
    }

    return (
        <Dialog open={pair !== null} onOpenChange={onOpenChange}>
            <DialogContent className="flex w-[calc(100vw-1.5rem)] flex-col overflow-y-auto sm:max-w-lg">
                <DialogHeader className="pr-8">
                    <DialogTitle>
                        {left && right
                            ? `${left.symbol} / ${right.symbol}`
                            : "Who can fill"}
                    </DialogTitle>
                    <DialogDescription>
                        {failed.length
                            ? "Who can use this offer"
                            : isLoading
                              ? "Loading balances and credit lines…"
                              : summary}
                    </DialogDescription>
                </DialogHeader>
                {failed.length ? (
                    <QueryError
                        what="your balances and credit lines"
                        onRetry={() => {
                            for (const query of failed) void query.refetch();
                        }}
                    />
                ) : isLoading ? null : (
                    <div className="space-y-4">
                        <Section
                            title={settleTitle}
                            hint={settleHint}
                            rows={settleRows}
                        />
                        {showOpen ? (
                            <Section
                                title="Could open a new trade"
                                hint={openHint}
                                rows={openRows}
                            />
                        ) : null}
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
