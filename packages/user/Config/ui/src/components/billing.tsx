import { useMemo, useState } from "react";

import { useBillingToken } from "@/hooks/use-billing-token";
import { useSetEnableBilling } from "@/hooks/use-set-enable-billing";
import { useSetFeeReceiverAccount } from "@/hooks/use-set-fee-receiver-account";

import { useAppForm } from "@shared/components/form/app-form";
import { FieldAccountExisting } from "@shared/components/form/field-account-existing";
import { useBillingConfig } from "@shared/hooks/use-billing-config";
import { parseError } from "@shared/lib/parse-error-message";
import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";

import { FEES_PAID_TO_EXAMPLE } from "@/lib/quiet";

interface BillingFormData {
    tokenFeeReceiverAccount: { account: string };
}

export const Billing = () => {
    const { data: currentToken, isLoading: currentTokenLoading } =
        useBillingToken();
    const {
        mutateAsync: setFeeReceiverAccount,
        error: feeReceiverError,
        isError: feeReceiverIsError,
        reset: resetFeeReceiver,
    } = useSetFeeReceiverAccount();
    const {
        mutateAsync: setEnableBilling,
        error: enableBillingError,
        isError: enableBillingIsError,
        reset: resetEnableBilling,
    } = useSetEnableBilling();
    const { data: billingConfig, isLoading: billingConfigLoading } =
        useBillingConfig();

    const computedInitialValues = useMemo<BillingFormData>(() => {
        if (billingConfig) {
            return {
                tokenFeeReceiverAccount: {
                    account: billingConfig.feeReceiver || "",
                },
            };
        }
        return {
            tokenFeeReceiverAccount: { account: "" },
        };
    }, [billingConfig]);

    // The token resources are billed in: a token of the service on `tokens`,
    // named by its number. There is no token of the network's to default to.
    const [billingTokenId, setBillingTokenId] = useState("");
    const billingToken = /^[1-9][0-9]*$/.test(billingTokenId)
        ? Number(billingTokenId)
        : null;

    const billingForm = useAppForm({
        defaultValues: computedInitialValues,
        onSubmit: async (data: { value: BillingFormData }) => {
            resetFeeReceiver();
            if (billingToken === null) return;
            await setFeeReceiverAccount([
                data.value.tokenFeeReceiverAccount.account,
                billingToken,
            ]);
            billingForm.reset(data.value);
        },
    });

    const feeReceiverTxError =
        feeReceiverIsError && feeReceiverError
            ? parseError(feeReceiverError)
            : null;
    const enableBillingTxError =
        enableBillingIsError && enableBillingError
            ? parseError(enableBillingError)
            : null;

    const hasFeeReceiverAccount = useMemo(() => {
        return (
            billingConfig?.feeReceiver != null &&
            billingConfig.feeReceiver !== ""
        );
    }, [billingConfig?.feeReceiver]);

    const handleEnableBilling = async () => {
        resetEnableBilling();
        await setEnableBilling([]);
    };

    if (billingConfigLoading) {
        return (
            <div className="rounded-lg border p-4">
                <div className="mb-4">
                    <h3 className="text-base font-medium">Billing</h3>
                </div>
                <p className="text-muted-foreground text-sm">Loading...</p>
            </div>
        );
    }

    return (
        <div className="rounded-lg border p-4">
            <div className="mb-4">
                <h3 className="text-base font-medium">Billing</h3>
            </div>

            <div className="space-y-6">
                <div>
                    <Label>Billing token</Label>
                    <p className="mt-1 text-sm">
                        {currentTokenLoading
                            ? "Loading..."
                            : currentToken
                              ? currentToken.symbol
                                  ? `${currentToken.symbol.toUpperCase()} (id ${currentToken.id})`
                                  : `id ${currentToken.id}`
                              : "None"}
                    </p>
                </div>

                <form
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        billingForm.handleSubmit();
                    }}
                >
                    <div className="space-y-4">
                        {!hasFeeReceiverAccount && (
                            <div>
                                <Label htmlFor="billing-token-id">
                                    Billing token (id in tokens)
                                </Label>
                                <input
                                    id="billing-token-id"
                                    className="border-input mt-1 block w-40 rounded-md border bg-transparent px-3 py-1 text-sm"
                                    inputMode="numeric"
                                    value={billingTokenId}
                                    onChange={(e) =>
                                        setBillingTokenId(e.target.value.trim())
                                    }
                                    placeholder="Token id"
                                />
                            </div>
                        )}
                        <div>
                            <FieldAccountExisting
                                form={billingForm}
                                fields={{
                                    account: "tokenFeeReceiverAccount.account",
                                }}
                                label="Billing fees paid to:"
                                placeholder={FEES_PAID_TO_EXAMPLE}
                                disabled={hasFeeReceiverAccount}
                                description={undefined}
                                onValidate={undefined}
                            />
                            <billingForm.Subscribe selector={(state) => state}>
                                {(state) => {
                                    const account =
                                        state.values.tokenFeeReceiverAccount
                                            ?.account ?? "";
                                    const initial =
                                        computedInitialValues
                                            .tokenFeeReceiverAccount?.account ??
                                        "";
                                    const isSaveEnabled =
                                        account !== "" && account !== initial;
                                    return (
                                        <div className="mt-2">
                                            {feeReceiverTxError && (
                                                <p className="text-destructive mb-2 text-sm">
                                                    {feeReceiverTxError}
                                                </p>
                                            )}
                                            <Button
                                                type="submit"
                                                disabled={
                                                    billingToken === null ||
                                                    hasFeeReceiverAccount ||
                                                    !isSaveEnabled
                                                }
                                            >
                                                Save
                                            </Button>
                                        </div>
                                    );
                                }}
                            </billingForm.Subscribe>
                        </div>
                    </div>
                </form>

                {billingConfig?.enabled ? (
                    <div>
                        <Label>Billing</Label>
                        <p className="mt-1 text-sm">Enabled</p>
                    </div>
                ) : (
                    <div>
                        {enableBillingTxError && (
                            <p className="text-destructive mb-2 text-sm">
                                {enableBillingTxError}
                            </p>
                        )}
                        <Button
                            type="button"
                            disabled={!hasFeeReceiverAccount}
                            onClick={handleEnableBilling}
                        >
                            Enable billing
                        </Button>
                    </div>
                )}
            </div>
        </div>
    );
};
