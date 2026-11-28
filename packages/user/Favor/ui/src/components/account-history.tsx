import { useAssetMap } from "@/hooks/use-assets";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useActivity } from "@/hooks/use-favor-data";
import {
    describeEvent,
    eventKey,
    formatWhen,
    isAlertEvent,
    kindLabel,
} from "@/lib/activity";

import { cn } from "@shared/lib/utils";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

export function AccountHistoryDialog({
    open,
    onOpenChange,
    counterparty,
    assetId,
    viewer,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    counterparty: string;
    assetId: number;
    viewer: string;
}) {
    const { symbolOf, precisionOf } = useAssetMap();
    const { label } = useFavorContacts("/accounts");
    const { data: events = [], isLoading, isError } = useActivity(
        counterparty,
        assetId,
        open,
    );

    const symbol = symbolOf(assetId);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>History</DialogTitle>
                    <DialogDescription>
                        Activity with{" "}
                        <span className="text-foreground font-medium">
                            {label(counterparty)}
                        </span>
                        {label(counterparty) !== counterparty
                            ? ` (${counterparty})`
                            : ""}{" "}
                        in {symbol}
                    </DialogDescription>
                </DialogHeader>

                <div className="min-h-0 flex-1 overflow-y-auto">
                    {isLoading ? (
                        <p className="text-muted-foreground text-sm">
                            Loading history…
                        </p>
                    ) : isError ? (
                        <p className="text-destructive text-sm">
                            Could not load history. Reinstall Favor if events
                            indexes are missing (call init again).
                        </p>
                    ) : events.length === 0 ? (
                        <p className="text-muted-foreground text-sm">
                            No recorded activity yet for this pair and asset.
                        </p>
                    ) : (
                        <ul className="divide-border divide-y rounded-lg border">
                            {events.map((e, i) => {
                                const { title, detail } = describeEvent(
                                    e,
                                    viewer,
                                    symbolOf,
                                    precisionOf,
                                    label,
                                );
                                const alert = isAlertEvent(e);
                                return (
                                    <li
                                        key={`${eventKey(e)}-${i}`}
                                        className={cn(
                                            "px-3 py-3",
                                            alert &&
                                                "border-l-destructive bg-destructive/5 border-l-4",
                                        )}
                                    >
                                        <div className="flex items-start justify-between gap-3">
                                            <div className="min-w-0 space-y-0.5">
                                                <p
                                                    className={cn(
                                                        "text-sm font-medium leading-snug",
                                                        alert &&
                                                            "text-destructive",
                                                    )}
                                                >
                                                    {title}
                                                </p>
                                                <p
                                                    className={cn(
                                                        "text-xs",
                                                        alert
                                                            ? "text-destructive/80"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {detail}
                                                </p>
                                            </div>
                                            <div className="shrink-0 text-right">
                                                <span
                                                    className={cn(
                                                        "rounded px-1.5 py-0.5 text-[10px] font-medium tracking-wide uppercase",
                                                        alert
                                                            ? "bg-destructive text-white"
                                                            : "bg-muted text-muted-foreground",
                                                    )}
                                                >
                                                    {kindLabel(e.kind)}
                                                </span>
                                                {e.blockTime ? (
                                                    <p className="text-muted-foreground mt-1 text-[10px] tabular-nums">
                                                        {formatWhen(e.blockTime)}
                                                    </p>
                                                ) : null}
                                            </div>
                                        </div>
                                    </li>
                                );
                            })}
                        </ul>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}
