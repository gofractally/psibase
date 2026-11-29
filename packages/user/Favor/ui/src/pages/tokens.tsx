import { Coins } from "lucide-react";

import { PageHeader } from "@/components/page-header";
import { useCashVault } from "@/hooks/use-favor-data";
import { useCashWithdraw } from "@/hooks/use-favor-mutations";
import { displayAmount } from "@/lib/amount";
import { tokenLabel } from "@/lib/token";

import { Button } from "@shared/shadcn/ui/button";

/**
 * The tokens held in your cash vault. You do not add to it here: tokens go in
 * when you post a rate that pays out tokens, and when someone sells tokens at
 * a rate you posted that buys them. You can take them back out at any time.
 * Rates are not listed here: you fill an order from the account that posted
 * it.
 */
export function TokensPage() {
    const { data: vault = [], isLoading } = useCashVault();
    const withdraw = useCashWithdraw();

    return (
        <div className="mx-auto w-full max-w-xl space-y-6">
            <PageHeader
                title="Tokens"
                description="Tokens held in your cash vault, which pays out the rates you post."
            />

            <section className="space-y-3">
                {isLoading ? (
                    <p className="text-muted-foreground text-sm">Loading…</p>
                ) : vault.length === 0 ? (
                    <div className="flex flex-col items-center gap-2 rounded-xl border border-dashed px-6 py-10 text-center">
                        <Coins
                            aria-hidden
                            className="text-muted-foreground size-6"
                        />
                        <p className="font-medium">Nothing in your vault</p>
                        <p className="text-muted-foreground max-w-sm text-sm">
                            Tokens go in when you post a rate that pays out
                            tokens, and when someone sells tokens at a rate you
                            posted that buys them.
                        </p>
                    </div>
                ) : (
                    <ul className="divide-y overflow-hidden rounded-xl border">
                        {vault.map((v) => (
                            <li
                                key={v.tokenId}
                                className="flex items-center gap-3 px-4 py-3"
                            >
                                <p className="min-w-0 flex-1 font-semibold">
                                    {tokenLabel(v.tokenId)}
                                </p>
                                <p className="font-mono text-lg font-semibold tabular-nums">
                                    {displayAmount(v.balance)}
                                </p>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={withdraw.isPending}
                                    onClick={() =>
                                        withdraw.mutate({
                                            tokenId: v.tokenId,
                                            amount: v.balance,
                                        })
                                    }
                                >
                                    Withdraw all
                                </Button>
                            </li>
                        ))}
                    </ul>
                )}
            </section>
        </div>
    );
}
