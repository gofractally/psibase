import { TriangleAlert } from "lucide-react";

import { useRoutingReady } from "@/hooks/use-favor-data";
import { ROUTING_KEY_MESSAGE } from "@/lib/favor-errors";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

/**
 * Every payment and swap opens a sealed route, which needs a routing key on
 * the service. Without one nothing can be paid, so say so on every page
 * instead of only when a payment fails.
 */
export function RoutingKeyBanner() {
    const { data: ready, isSuccess } = useRoutingReady();
    if (!isSuccess || ready) return null;

    return (
        <Alert variant="destructive">
            <TriangleAlert />
            <AlertTitle className="line-clamp-none">
                Payments and swaps are off
            </AlertTitle>
            <AlertDescription>
                <p>{ROUTING_KEY_MESSAGE}</p>
            </AlertDescription>
        </Alert>
    );
}
