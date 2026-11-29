import { useCallback } from "react";

import { useSetGlobalForwardOffer } from "@/hooks/use-favor-mutations";

import { toast } from "@shared/shadcn/ui/sonner";

/**
 * What "turn forwarding on" means when the user has not chosen terms. No
 * fee, no expiry, and only people you already know as the next hop, the same
 * as the credit-line and invite flows.
 */
export const DEFAULT_FORWARD = {
    feeFixed: "0",
    feePercentPpm: 0,
    expiresAtSeconds: 0,
    allowUnknown: false,
} as const;

/** Shared with the nudge so turning it on replaces that toast. */
export const FORWARD_TOAST_ID = "favor-forward-nudge";

/**
 * One-click forwarding with the default terms, then a way to change them.
 * This overwrites any global offer for the currency, so callers should only
 * use it when none exists and open the full dialog otherwise.
 */
export function useEnableForwarding(onCustomize: (assetId: number) => void) {
    const setForward = useSetGlobalForwardOffer({ quiet: true });
    const { mutate } = setForward;

    const enable = useCallback(
        (assetId: number, symbol: string) => {
            mutate(
                { assetId, ...DEFAULT_FORWARD },
                {
                    onSuccess: () => {
                        toast.success(
                            `Forwarding is on for ${symbol}.`,
                            {
                                id: FORWARD_TOAST_ID,
                                action: {
                                    label: "Customize",
                                    onClick: () => onCustomize(assetId),
                                },
                            },
                        );
                    },
                },
            );
        },
        [mutate, onCustomize],
    );

    return { enable, isPending: setForward.isPending };
}
