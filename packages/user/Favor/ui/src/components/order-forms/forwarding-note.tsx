import { CircleCheck, TriangleAlert } from "lucide-react";

import { DEFAULT_FORWARD } from "@/hooks/use-enable-forwarding";
import { useForwardOffers } from "@/hooks/use-favor-data";
import { useSetGlobalForwardOffer } from "@/hooks/use-favor-mutations";
import { liveGlobalForward } from "@/lib/account-groups";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";

/**
 * A two-way rate is also a rate for payments that pass through you, and a
 * payment can only pass through you while forwarding is on for the asset it
 * leaves you in. Say so, and offer to turn it on with no fee.
 */
export function ForwardingNote({
    assets,
}: {
    assets: { id: number | undefined; symbol: string | undefined }[];
}) {
    const { data: offers, isSuccess } = useForwardOffers();
    const setForward = useSetGlobalForwardOffer({ quiet: true });

    const chosen = assets.filter(
        (a): a is { id: number; symbol: string | undefined } =>
            a.id !== undefined,
    );
    if (!isSuccess || chosen.length < 2) return null;

    const nowSec = Math.floor(Date.now() / 1000);
    const off = chosen.filter((a) => !liveGlobalForward(offers, a.id, nowSec));
    const names = (list: typeof chosen) =>
        list.map((a) => a.symbol ?? `#${a.id}`).join(" and ");

    const enable = async () => {
        for (const asset of off) {
            await setForward.mutateAsync({
                assetId: asset.id,
                ...DEFAULT_FORWARD,
            });
        }
        toast.success(
            `Forwarding is on for ${names(off)}. Payments can pass through you.`,
        );
    };

    if (off.length === 0) {
        return (
            <p className="text-muted-foreground flex items-start gap-2 text-sm">
                <CircleCheck aria-hidden className="mt-0.5 size-4 shrink-0" />
                <span>
                    Forwarding is on, so people connected to you through someone
                    else can use this rate too, if every account between you
                    has forwarding on and the right credit lines.
                </span>
            </p>
        );
    }

    return (
        <div
            className={cn(
                "flex flex-col gap-2 text-sm text-amber-800 dark:text-amber-300",
            )}
        >
            <p className="flex items-start gap-2">
                <TriangleAlert
                    aria-hidden
                    className="mt-0.5 size-4 shrink-0"
                />
                <span>
                    Forwarding is off for {names(off)}. Until it's on, payments
                    can't pass through you in {off.length > 1 ? "them" : "it"},
                    so only people directly connected to you can use this rate.
                </span>
            </p>
            <Button
                type="button"
                variant="outline"
                size="sm"
                className="w-fit"
                disabled={setForward.isPending}
                onClick={() => void enable()}
            >
                {setForward.isPending
                    ? "Turning on…"
                    : `Turn on forwarding for ${names(off)}`}
            </Button>
        </div>
    );
}
