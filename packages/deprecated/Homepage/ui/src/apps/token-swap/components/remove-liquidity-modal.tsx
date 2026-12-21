import { Loader2, Minus } from "lucide-react";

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

import { usePools } from "../hooks/use-pools";
import { useQuoteRemoveLiquidity } from "../hooks/use-quote-remove-liquidity";
import { useRemoveLiquidity } from "../hooks/use-remove-liquidity";
import { useToken } from "../hooks/use-token";
import { AmountSummary } from "./amount-summary";

export const RemoveLiquidityModal = ({
    show,
    openChange,
    amount,
    onSuccess,
}: {
    show: boolean;
    openChange: (show: boolean) => void;
    amount?: TokenAmount;
    onSuccess?: () => void;
}) => {
    const { data: pools } = usePools(4000);
    const focusedPool = (pools || []).find(
        (pool) => pool.id == amount?.tokenId,
    );

    const { data: outputs } = useQuoteRemoveLiquidity(
        !!focusedPool,
        focusedPool,
        amount?.amount,
    );
    const { mutateAsync: removeLiquidity, isPending } = useRemoveLiquidity();

    const [firstWithdrawal, secondWithdrawal] = outputs || [];

    const { data: firstWithdrawalSymbol } = useToken(firstWithdrawal?.tokenId);
    const { data: secondWithdrawalSymbol } = useToken(
        secondWithdrawal?.tokenId,
    );

    const trigger = async () => {
        if (!amount || !firstWithdrawal || !secondWithdrawal) return;
        await removeLiquidity([amount, firstWithdrawal, secondWithdrawal]);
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
                        Confirm Liquidity removal
                    </AlertDialogTitle>
                    <AlertDialogDescription className="text-muted-foreground">
                        Please review the details before confirming your
                        liquidity withdrawal.
                    </AlertDialogDescription>
                </AlertDialogHeader>

                <div className="mt-3 space-y-4">
                    <AmountSummary
                        amount={firstWithdrawal?.amount ?? ""}
                        tokenId={firstWithdrawal?.tokenId}
                        iconHash={firstWithdrawalSymbol?.iconHash}
                        label="Minimum withdrawal #1"
                        title={
                            firstWithdrawalSymbol?.symbol ||
                            `ID: ${firstWithdrawal?.tokenId}`
                        }
                    />

                    <div className="flex justify-center">
                        <Minus className="text-muted-foreground" />
                    </div>

                    <AmountSummary
                        amount={secondWithdrawal?.amount ?? ""}
                        tokenId={secondWithdrawal?.tokenId}
                        iconHash={secondWithdrawalSymbol?.iconHash}
                        label="Minimum withdrawal #2"
                        title={
                            secondWithdrawalSymbol?.symbol ||
                            `ID: ${secondWithdrawal?.tokenId}`
                        }
                    />
                </div>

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
                        disabled={
                            isPending || !firstWithdrawal || !secondWithdrawal
                        }
                        className="order-1 sm:order-2"
                    >
                        {isPending ? (
                            <div className="flex items-center gap-2">
                                <Loader2 className="size-4 animate-spin" />
                                Removing...
                            </div>
                        ) : (
                            "Remove Liquidity"
                        )}
                    </Button>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
};
