import { Route } from "lucide-react";
import { useLocalStorage } from "usehooks-ts";

import { Button } from "@shared/shadcn/ui/button";
import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

const SNOOZE_KEY = "favor.forward-banner.snoozedUntil";
const SNOOZE_MS = 3 * 24 * 60 * 60 * 1000;

/**
 * Shown on the accounts page while forwarding is off for the shown currency.
 * "Not now" hides it for that currency for a few days; it comes back after.
 */
export function ForwardBanner({
    assetId,
    symbol,
    pending,
    onEnable,
    onCustomize,
}: {
    assetId: number;
    symbol: string;
    pending: boolean;
    onEnable: () => void;
    onCustomize: () => void;
}) {
    const [snoozedUntil, setSnoozedUntil] = useLocalStorage<
        Record<string, number>
    >(SNOOZE_KEY, {});
    const until = snoozedUntil[String(assetId)] ?? 0;
    if (Date.now() < until) return null;

    return (
        <Alert variant="warning" className="items-center">
            <Route />
            <AlertTitle className="line-clamp-none">
                Forwarding is off{symbol ? ` for ${symbol}` : ""}
            </AlertTitle>
            <AlertDescription variant="warning">
                <p>
                    Friends cannot pay through you until you turn it on. It
                    starts with no fee, and you can change the terms any time.
                </p>
                <div className="mt-2 flex flex-wrap gap-2">
                    <Button
                        type="button"
                        size="sm"
                        className="min-h-11 sm:min-h-8"
                        disabled={pending}
                        onClick={onEnable}
                    >
                        {pending ? "Turning on…" : "Turn on forwarding"}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="min-h-11 sm:min-h-8"
                        onClick={onCustomize}
                    >
                        Set terms
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        className="min-h-11 sm:min-h-8"
                        onClick={() =>
                            setSnoozedUntil({
                                ...snoozedUntil,
                                [String(assetId)]: Date.now() + SNOOZE_MS,
                            })
                        }
                    >
                        Not now
                    </Button>
                </div>
            </AlertDescription>
        </Alert>
    );
}
