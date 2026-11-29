import { TriangleAlert } from "lucide-react";

import type { SwapReadiness } from "@/lib/swap-readiness";

import { Button } from "@shared/shadcn/ui/button";

/**
 * Said up front, once both IOUs are picked, because a swap that cannot find a
 * route gives no hint that the fix is a credit line you have not offered.
 * Renders nothing when your side is covered.
 */
export function SwapReadinessNote({
    readiness,
    fromSymbol,
    toSymbol,
    onOfferLine,
}: {
    readiness: SwapReadiness;
    fromSymbol: string;
    toSymbol: string;
    /** Opens the credit-line form for the asset you receive. */
    onOfferLine: () => void;
}) {
    if (readiness.canSend && readiness.canReceive) return null;
    return (
        <div
            role="status"
            className="flex flex-col gap-3 rounded-lg border border-amber-500/40 bg-amber-500/5 px-3 py-3 text-sm text-amber-900 dark:text-amber-200"
        >
            <div className="flex items-start gap-2">
                <TriangleAlert
                    aria-hidden
                    className="mt-0.5 size-4 shrink-0"
                />
                <div className="space-y-1">
                    {!readiness.canReceive ? (
                        <p>
                            To receive {toSymbol} from a swap, you need to have
                            offered someone a {toSymbol} credit line.
                        </p>
                    ) : null}
                    {!readiness.canSend ? (
                        <p>
                            To pay in {fromSymbol}, someone needs to have lined
                            you in {fromSymbol}, or owe you {fromSymbol}.
                        </p>
                    ) : null}
                </div>
            </div>
            {!readiness.canReceive ? (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="w-fit"
                    onClick={onOfferLine}
                >
                    Offer a {toSymbol} credit line
                </Button>
            ) : null}
        </div>
    );
}
