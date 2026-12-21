import type { CashVault } from "@/lib/graphql";

import { ArrowLeft, Vault } from "lucide-react";
import { Link } from "react-router-dom";

import { ClaimToWallet } from "@/components/amount-row";
import { PageHeader } from "@/components/page-header";
import { QueryError } from "@/components/query-error";

import { useConfirm } from "@/hooks/use-confirm";
import { useCashVault, usePendingTokenBalance } from "@/hooks/use-tally-data";
import { useCashWithdraw, useDebitTokens } from "@/hooks/use-tally-mutations";
import { displayAmount } from "@/lib/amount";
import { tokenLabel } from "@/lib/token";

import { Button } from "@shared/shadcn/ui/button";

export function TokensPage() {
    const vault = useCashVault();
    const withdraw = useCashWithdraw();
    const { confirm, confirmDialog } = useConfirm();
    // A full withdrawal removes the vault row, but the credit may still be pending.
    const tokenId = withdraw.isSuccess ? withdraw.variables.tokenId : undefined;
    const pending = usePendingTokenBalance(tokenId);
    const claim = useDebitTokens();

    const withdrawAll = async (entry: CashVault) => {
        const name = tokenLabel(entry.tokenId);
        const ok = await confirm({
            title: `Withdraw all ${displayAmount(entry.balance)} ${name}?`,
            description: `This won’t cancel your fixed offers. Offers that pay ${name} won’t fill until your vault has enough tokens again.`,
            confirmLabel: "Withdraw all",
            cancelLabel: "Keep in vault",
        });
        if (ok)
            withdraw.mutate({ tokenId: entry.tokenId, amount: entry.balance });
    };

    return (
        <div className="mx-auto w-full max-w-2xl space-y-5">
            <PageHeader
                title="Trading vault"
                action={
                    <Button
                        asChild
                        variant="outline"
                        className="min-h-11 sm:min-h-9"
                    >
                        <Link to="/trade">
                            <ArrowLeft aria-hidden /> Provide liquidity
                        </Link>
                    </Button>
                }
            />
            <div className="text-muted-foreground space-y-2 text-sm">
                <p>
                    Fixed offers pay tokens from this vault. You can add tokens
                    from your wallet when you post an offer that pays them out.
                    Tokens people pay into your offers also land here.
                </p>
                <p>Wallet balances and token pool reserves are separate.</p>
            </div>
            {vault.isError ? (
                <QueryError
                    what="your trading vault"
                    onRetry={() => void vault.refetch()}
                />
            ) : !vault.isSuccess ? (
                <p className="text-muted-foreground text-sm" role="status">
                    Loading vault…
                </p>
            ) : vault.data.length === 0 ? (
                <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed p-6 text-center">
                    <Vault
                        aria-hidden
                        className="text-muted-foreground size-6"
                    />
                    <p className="font-medium">Your trading vault is empty</p>
                    <Link
                        to="/trade"
                        className="text-sm underline underline-offset-4"
                    >
                        Manage fixed offers
                    </Link>
                </div>
            ) : (
                <ul className="divide-y rounded-xl border">
                    {vault.data.map((entry) => (
                        <li
                            key={entry.tokenId}
                            className="flex flex-wrap items-center justify-between gap-3 p-4"
                        >
                            <div className="min-w-0 [overflow-wrap:anywhere]">
                                <h2 className="font-medium">
                                    {tokenLabel(entry.tokenId)}
                                </h2>
                                <p className="font-mono text-lg tabular-nums">
                                    {displayAmount(entry.balance)}
                                </p>
                            </div>
                            <Button
                                type="button"
                                variant="outline"
                                className="min-h-10 sm:min-h-9"
                                disabled={withdraw.isPending || claim.isPending}
                                aria-label={`Withdraw all ${tokenLabel(entry.tokenId)}`}
                                onClick={() => void withdrawAll(entry)}
                            >
                                {withdraw.isPending &&
                                withdraw.variables.tokenId === entry.tokenId
                                    ? "Withdrawing…"
                                    : "Withdraw all"}
                            </Button>
                        </li>
                    ))}
                </ul>
            )}
            {tokenId !== undefined ? (
                pending.isError ? (
                    <QueryError
                        what="your pending balance"
                        onRetry={() => void pending.refetch()}
                    />
                ) : (
                    <ClaimToWallet
                        amount={pending.data}
                        tokenId={tokenId}
                        claiming={claim.isPending}
                        onClaim={(amount) => claim.mutate({ tokenId, amount })}
                    />
                )
            ) : null}
            {confirmDialog}
        </div>
    );
}
