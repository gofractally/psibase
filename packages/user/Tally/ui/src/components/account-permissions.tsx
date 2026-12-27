import type { Asset, BookAuth, CreditLine } from "@/lib/graphql";

import { ChevronDown, Repeat2, Route } from "lucide-react";
import { useState } from "react";
import { useSearchParams } from "react-router-dom";

import { BookAuthDialog } from "@/components/book-auth-dialog";
import { BookExpenseDialog } from "@/components/book-expense-dialog";
import { SettlementSettings } from "@/components/circular-settlement";
import { EntryDialog } from "@/components/entry-dialog";
import { QueryError } from "@/components/query-error";
import { RoutingPolicyDialog } from "@/components/routing-policy-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useBookAuths } from "@/hooks/use-tally-data";
import {
    type CounterpartyRow,
    drawableRaw,
    liveBookAuth,
    spendableBookAuth,
} from "@/lib/account-groups";
import { formatMoney, humanToRaw } from "@/lib/amount";

import { Button } from "@shared/shadcn/ui/button";

type Editor =
    | { kind: "credit"; editing?: CreditLine; match?: CreditLine }
    | { kind: "allow"; existing?: BookAuth }
    | { kind: "expense"; auth: BookAuth }
    | { kind: "forward" | "settlement" };

export function AccountPermissions({
    user,
    account,
    label,
    asset,
    row,
}: {
    user: string;
    account: string;
    label: (name: string) => string;
    asset: Asset;
    row?: CounterpartyRow;
}) {
    const [params] = useSearchParams();
    const { assets, precisionOf } = useAssetMap();
    const auths = useBookAuths();
    const [editor, setEditor] = useState<Editor | null>(null);
    const close = () => setEditor(null);
    const dialog = {
        open: true,
        onOpenChange: (open: boolean) => {
            if (!open) close();
        },
    };
    const { id: assetId, symbol, precision } = asset;
    const display = label(account);
    const offered = row?.lineToThem;
    const received = row?.lineFromThem;
    const granted = liveBookAuth(auths.data ?? [], user, account, assetId);
    const usable = spendableBookAuth(auths.data ?? [], account, user, assetId);
    const money = (value: string) =>
        formatMoney(humanToRaw(value, precision), precision, symbol);
    const describeLine = (line: CreditLine, owed: bigint) => {
        const available = drawableRaw(line, owed, precision)!;
        return `${formatMoney(available, precision, symbol)} available of ${money(line.limit)}. ${line.depleteOnDebit ? "Repaying won’t restore used credit." : "Repaying restores credit."}`;
    };

    return (
        <>
            <details
                open={params.get("view") === "credit"}
                className="group rounded-xl border text-sm [overflow-wrap:anywhere]"
            >
                <summary className="hover:bg-muted/40 flex cursor-pointer list-none items-center justify-between gap-2 rounded-xl px-4 py-3 font-semibold [&::-webkit-details-marker]:hidden">
                    Credit & permissions
                    <ChevronDown
                        aria-hidden
                        className="size-4 transition-transform group-open:rotate-180"
                    />
                </summary>
                <div className="divide-y border-t px-4">
                    <div className="space-y-3 py-4">
                        {received && (
                            <div className="space-y-1">
                                <h3 className="font-medium">
                                    Your credit with {display}
                                </h3>
                                <p className="text-muted-foreground">
                                    {describeLine(received, row.youOwe)}
                                </p>
                            </div>
                        )}
                        <div className="space-y-1">
                            <h3 className="font-medium">Credit you offer</h3>
                            <p className="text-muted-foreground">
                                {offered
                                    ? describeLine(offered, row.owedToYou)
                                    : `Set how much ${display} can owe you in ${symbol}.`}
                            </p>
                        </div>
                        <div className="flex flex-wrap gap-2">
                            <Button
                                variant="outline"
                                onClick={() =>
                                    setEditor({
                                        kind: "credit",
                                        editing: offered,
                                    })
                                }
                            >
                                {offered ? "Edit credit" : "Offer credit"}
                            </Button>
                            {received && !offered && (
                                <Button
                                    variant="ghost"
                                    onClick={() =>
                                        setEditor({
                                            kind: "credit",
                                            match: received,
                                        })
                                    }
                                >
                                    Match their limit
                                </Button>
                            )}
                        </div>
                    </div>
                    <div className="space-y-3 py-4">
                        <h3 className="font-medium">Expense permissions</h3>
                        {auths.isError ? (
                            <QueryError
                                what="expense permissions"
                                onRetry={() => void auths.refetch()}
                            />
                        ) : auths.isPending ? (
                            <p role="status">Loading permissions…</p>
                        ) : (
                            <>
                                <p className="text-muted-foreground">
                                    {granted
                                        ? `${display} can record up to ${money(granted.remaining)} more in expenses you owe without asking first.`
                                        : `${display} needs your confirmation before recording an expense you owe.`}
                                </p>
                                <Button
                                    variant="outline"
                                    onClick={() =>
                                        setEditor({
                                            kind: "allow",
                                            existing: granted,
                                        })
                                    }
                                >
                                    {granted
                                        ? "Edit expense permission"
                                        : "Allow expenses"}
                                </Button>
                                {usable && (
                                    <>
                                        <p className="text-muted-foreground">
                                            You can record up to{" "}
                                            {money(usable.remaining)} more for
                                            expenses you covered for {display}.
                                        </p>
                                        <Button
                                            variant="outline"
                                            onClick={() =>
                                                setEditor({
                                                    kind: "expense",
                                                    auth: usable,
                                                })
                                            }
                                        >
                                            Record their share
                                        </Button>
                                    </>
                                )}
                            </>
                        )}
                    </div>
                    <div className="flex flex-wrap gap-2 py-3">
                        <Button
                            variant="outline"
                            onClick={() => setEditor({ kind: "settlement" })}
                        >
                            <Repeat2 /> Circular settlement
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() => setEditor({ kind: "forward" })}
                        >
                            <Route /> Payment forwarding
                        </Button>
                    </div>
                </div>
            </details>
            {editor?.kind === "credit" && (
                <EntryDialog
                    {...dialog}
                    mode="credit"
                    assets={assets}
                    precisionOf={precisionOf}
                    editing={editor.editing ?? null}
                    prefillDebtor={account}
                    assetId={assetId}
                    prefillLimit={editor.match?.limit}
                    prefillDeplete={editor.match?.depleteOnDebit}
                />
            )}
            {editor?.kind === "allow" && (
                <BookAuthDialog
                    {...dialog}
                    assets={assets}
                    precisionOf={precisionOf}
                    prefill={{ creditor: account, assetId }}
                    existing={editor.existing}
                />
            )}
            {editor?.kind === "expense" && (
                <BookExpenseDialog
                    {...dialog}
                    auth={editor.auth}
                    symbol={symbol}
                    precision={precision}
                />
            )}
            {editor?.kind === "settlement" && (
                <SettlementSettings
                    assetId={assetId}
                    symbol={symbol}
                    label={label}
                    specific={{ account, onClose: close }}
                />
            )}
            {editor?.kind === "forward" && (
                <RoutingPolicyDialog
                    asset={asset}
                    nextHop={account}
                    onClose={close}
                />
            )}
        </>
    );
}
