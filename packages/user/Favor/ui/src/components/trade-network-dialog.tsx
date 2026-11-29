import { Link } from "react-router-dom";

import { useAssetMap } from "@/hooks/use-assets";
import { useCreditLines, useObligations } from "@/hooks/use-favor-data";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { accountHref } from "@/lib/account-groups";
import { formatMoney, humanToRaw } from "@/lib/amount";
import { hasLine, tokenBuyFillers, twoWayFillers } from "@/lib/fillers";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

export type TradeLeg =
    | { kind: "favor"; assetId: number; symbol: string }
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
    const { user, label } = useFavorContacts("/trade");
    const { data: lines = [], isLoading, isError } = useCreditLines();
    const { data: obligations = [] } = useObligations();
    const { precisionOf } = useAssetMap();
    const left = pair?.left;
    const right = pair?.right;
    const byName = (a: Row, b: Row) => a.name.localeCompare(b.name);

    let settleRows: Row[] = [];
    let openRows: Row[] = [];
    let summary = "";
    let settleTitle = "Can settle a debt";
    let settleHint = "Their debt is rebooked at your rate. No credit line needed.";
    let openHint =
        "Your line to them in one asset, and their line to you in the other.";
    let showOpen = false;

    if (pair && user && left?.kind === "favor" && right?.kind === "favor") {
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
                    ? `Nobody can fill this yet. It needs someone who owes you, or is owed by you, in ${left.symbol} or ${right.symbol}. Or a pair of credit lines: yours to them in one asset and theirs to you in the other.`
                    : `Anyone with a debt to or from you in either asset can settle it at your rate. A new trade also needs your line to them in one asset and theirs to you in the other.`;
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
            settleTitle = "Can settle now";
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
                        (o) =>
                            o !== user &&
                            hasLine(lines, o, user, toAssetId),
                    )
                    .map((account) => ({
                        account,
                        name: label(account),
                        detail: `${fromSymbol} → ${sym(toAssetId)}`,
                    }))
                    .sort(byName);
                openHint = `Your ${fromSymbol} line to them and their ${sym(toAssetId)} line to you.`;
            }
            settleHint = "Their debt is rebooked at your rate. No credit line needed.";
            summary =
                settleRows.length > 0
                    ? `${posterIsCreditor ? "People who owe you" : "People you owe"} ${fromSymbol} can settle it in ${sym(toAssetId)} right now. No credit line is needed for that.${showOpen && openRows.length > 0 ? " Others with the right lines can also open a new trade, up to the budget." : ""}`
                    : `${posterIsCreditor ? "Nobody owes you" : "You owe nobody"} ${fromSymbol} right now, so there is no debt to settle.${showOpen && openRows.length > 0 ? " Others with the right lines can still open a new trade." : ""}`;
        }
    } else if (pair && user && pair.tokenSide) {
        const iou = left?.kind === "favor" ? left : right;
        if (iou?.kind === "favor") {
            if (pair.tokenSide === "sell") {
                summary =
                    "Anyone with the tokens in their wallet can fill this. No credit line is needed.";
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
                        ? `Nobody can fill this yet. It needs someone you have given a ${iou.symbol} credit line, or someone you owe ${iou.symbol}.`
                        : `These accounts can draw on your ${iou.symbol} line, or unwind ${iou.symbol} you owe them, and receive your tokens.`;
            }
        }
    }

    return (
        <Dialog open={pair !== null} onOpenChange={onOpenChange}>
            <DialogContent className="flex max-h-[90dvh] w-[calc(100vw-1.5rem)] flex-col overflow-y-auto sm:max-w-lg">
                <DialogHeader className="pr-8">
                    <DialogTitle>
                        {left && right
                            ? `${left.symbol} / ${right.symbol}`
                            : "Who can fill"}
                    </DialogTitle>
                    <DialogDescription>
                        {isLoading
                            ? "Loading credit lines."
                            : isError
                              ? "Couldn't load your credit lines."
                              : summary}
                    </DialogDescription>
                </DialogHeader>
                {isLoading || isError ? null : (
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
