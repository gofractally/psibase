import { useStore } from "@tanstack/react-form";

import { Coins } from "lucide-react";

import { PageHeader } from "@/components/page-header";
import { useCashVault, useTokenPrecisionMap } from "@/hooks/use-favor-data";
import { useCashFund, useCashWithdraw } from "@/hooks/use-favor-mutations";
import { amountPlaceholder, displayAmount } from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";

import { Button } from "@shared/shadcn/ui/button";

function parseTokenId(raw: string): number | undefined {
    const n = Number(raw.trim());
    if (!Number.isInteger(n) || n <= 0) return undefined;
    return n;
}

/**
 * The tokens you hold inside Favor. An order that pays out tokens draws from
 * here, and so does filling an order that wants tokens. Rates are not listed
 * here: you fill an order from the account that posted it.
 */
export function TokensPage() {
    const { data: vault = [], isLoading } = useCashVault();
    const fund = useCashFund();
    const withdraw = useCashWithdraw();

    const form = useAppForm({
        defaultValues: { tokenId: "", amount: "" },
        onSubmit: async ({ value }) => {
            const tokenId = parseTokenId(value.tokenId);
            if (tokenId === undefined) return;
            await fund.mutateAsync({
                tokenId,
                amount: value.amount.trim(),
            });
            form.reset({ tokenId: value.tokenId, amount: "" });
        },
    });

    const typedRaw = useStore(form.store, (s) => s.values.tokenId);
    const typedId = parseTokenId(typedRaw);
    const { precision } = useTokenPrecisionMap([typedId ?? 0]);
    const typedPrecision = typedId !== undefined ? precision.get(typedId) : undefined;

    return (
        <div className="mx-auto w-full max-w-xl space-y-6">
            <PageHeader
                title="Tokens"
                description="Tokens you hold in Favor. Your token orders pay out of here, and so does filling an order that wants tokens."
            />

            <section className="space-y-3 rounded-xl border p-4">
                <h2 className="text-base font-semibold tracking-tight">
                    Add tokens
                </h2>
                <form
                    className="grid gap-3"
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        void form.handleSubmit();
                    }}
                >
                    <div className="grid gap-3 sm:grid-cols-2">
                        <form.AppField
                            name="tokenId"
                            children={(field) => (
                                <field.TextField
                                    label="Token number"
                                    inputMode="numeric"
                                    placeholder="e.g. 3"
                                />
                            )}
                        />
                        <form.AppField
                            name="amount"
                            validators={
                                typedPrecision === undefined
                                    ? undefined
                                    : {
                                          onChange: amountFieldValidator(
                                              typedPrecision,
                                              { allowEmpty: true },
                                          ),
                                          onSubmit: amountFieldValidator(
                                              typedPrecision,
                                              { allowZero: false },
                                          ),
                                      }
                            }
                            children={(field) => (
                                <field.TextField
                                    label="Amount"
                                    inputMode="decimal"
                                    placeholder={
                                        typedPrecision !== undefined
                                            ? amountPlaceholder(typedPrecision)
                                            : "0"
                                    }
                                />
                            )}
                        />
                    </div>
                    <form.Subscribe
                        selector={(s) => s.values}
                        children={(values) => (
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={["Add tokens", "Adding…"]}
                                    loading={fund.isPending}
                                    disabled={
                                        parseTokenId(values.tokenId) ===
                                            undefined || !values.amount.trim()
                                    }
                                />
                            </form.AppForm>
                        )}
                    />
                </form>
            </section>

            <section className="space-y-3">
                <h2 className="text-base font-semibold tracking-tight">
                    In your vault
                </h2>
                {isLoading ? (
                    <p className="text-muted-foreground text-sm">Loading…</p>
                ) : vault.length === 0 ? (
                    <div className="flex flex-col items-center gap-2 rounded-xl border border-dashed px-6 py-10 text-center">
                        <Coins
                            aria-hidden
                            className="text-muted-foreground size-6"
                        />
                        <p className="font-medium">No tokens yet</p>
                        <p className="text-muted-foreground max-w-sm text-sm">
                            Add tokens above before you post an order that
                            pays out tokens, or fill one that wants them.
                        </p>
                    </div>
                ) : (
                    <ul className="divide-y overflow-hidden rounded-xl border">
                        {vault.map((v) => (
                            <li
                                key={v.tokenId}
                                className="flex items-center gap-3 px-4 py-3"
                            >
                                <div className="min-w-0 flex-1">
                                    <p className="text-muted-foreground text-xs font-medium tracking-wide uppercase">
                                        Token
                                    </p>
                                    <p className="font-mono font-semibold">
                                        #{v.tokenId}
                                    </p>
                                </div>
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
