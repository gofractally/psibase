import { Loader2, Plus } from "lucide-react";

import { homepage, usePluginFunctionQuery } from "@shared/lib/plugins";
import { TokenAmount } from "@shared/lib/plugins/token-swap";
import {
    AlertDialog,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@shared/shadcn/ui/alert-dialog";
import { Button } from "@shared/shadcn/ui/button";

import { useAddLiquidity } from "../hooks/use-add-liquidity";
import { usePools } from "../hooks/use-pools";
import { useToken } from "../hooks/use-token";
import { AmountSummary } from "./amount-summary";

export const AddLiquidityModal = ({
    show,
    openChange,
    poolId,
    firstDeposit,
    secondDeposit,
    onSuccess,
}: {
    show: boolean;
    openChange: (show: boolean) => void;
    poolId?: number;
    firstDeposit?: TokenAmount;
    secondDeposit?: TokenAmount;
    onSuccess?: () => void;
}) => {
    const { mutateAsync: addLiquidity, isPending } = useAddLiquidity();

    const { data: firstDepositToken } = useToken(firstDeposit?.tokenId);

    const { data: secondDepositToken } = useToken(secondDeposit?.tokenId);

    const { data: pools } = usePools();
    const pool = pools?.find((p) => p.id === poolId);
    const { data: minLp } = usePluginFunctionQuery(
        homepage.dex.liquidity.quoteLp,
        [pool!, firstDeposit!, secondDeposit!],
        { enabled: !!(show && pool && firstDeposit && secondDeposit) },
    );

    const trigger = async () => {
        if (!pool || !firstDeposit || !secondDeposit || !minLp) return;
        await addLiquidity([pool.id, firstDeposit, secondDeposit, minLp]);
        if (onSuccess) {
            onSuccess();
        }
        openChange(false);
    };

    return (
        <AlertDialog open={show}>
            <AlertDialogContent className="max-w-md">
                <AlertDialogHeader className="text-center">
                    <AlertDialogTitle className="text-lg font-semibold tracking-tight">
                        Add Liquidity
                    </AlertDialogTitle>
                    <AlertDialogDescription className="text-muted-foreground">
                        Please review the details before confirming your
                        liquidity contribution.
                    </AlertDialogDescription>
                </AlertDialogHeader>

                <div className="mt-3 space-y-4">
                    {/* From Account */}
                    <AmountSummary
                        amount={Number(firstDeposit?.amount).toString() || ""}
                        tokenId={firstDeposit?.tokenId}
                        iconHash={firstDepositToken?.iconHash}
                        label="Deposit #1"
                        title={
                            firstDepositToken?.symbol ||
                            `ID: ${firstDeposit?.tokenId}`
                        }
                    />

                    <div className="flex justify-center">
                        <Plus className="text-muted-foreground" />
                    </div>

                    {/* To Account */}
                    <AmountSummary
                        amount={Number(secondDeposit?.amount).toString() ?? ""}
                        tokenId={secondDeposit?.tokenId}
                        iconHash={secondDepositToken?.iconHash}
                        label="Deposit #2"
                        title={
                            secondDepositToken?.symbol ||
                            `ID: ${secondDeposit?.tokenId}`
                        }
                    />
                </div>

                <p>Minimum LP tokens: {minLp ?? "—"}</p>
                <AlertDialogFooter className="mt-6 flex-col gap-3 sm:flex-row">
                    <AlertDialogCancel
                        onClick={() => {
                            openChange(false);
                        }}
                        className="order-2 w-full sm:order-1 sm:w-auto"
                    >
                        Cancel
                    </AlertDialogCancel>
                    <Button
                        type="button"
                        onClick={() => {
                            trigger();
                        }}
                        disabled={isPending || !minLp}
                        className="order-1 sm:order-2"
                    >
                        {isPending ? (
                            <div className="flex items-center gap-2">
                                <Loader2 className="size-4 animate-spin" />
                                Depositing...
                            </div>
                        ) : (
                            "Deposit"
                        )}
                    </Button>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
};
