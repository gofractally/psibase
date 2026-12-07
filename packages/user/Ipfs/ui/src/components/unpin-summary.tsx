import type { Cost } from "@/lib/plugin";

import { REFUND_NOTE, num, priceOf, sizeOf } from "@/lib/words";

export interface UnpinSummaryProps {
    name: string;
    kind: string;
    /** What the plugin estimates; none: not asked yet. */
    cost?: Cost;
    error?: string | null;
}

export const unpinTitle = (name: string) => `Unpin "${name}"?`;

/** Dialog 3, before an unpin: what leaves, the storage released, the estimated refund. */
export const UnpinSummary = ({ name, kind, cost, error }: UnpinSummaryProps) => {
    const least = cost && !cost.complete ? "at least " : "";
    const refund = cost ? priceOf(cost) : null;
    return (
        <div className="space-y-4 text-sm" data-testid="unpin-summary">
            <p>
                {kind === "folder"
                    ? `The folder "${name}" and everything in it leave your files.`
                    : `"${name}" leaves your files.`}{" "}
                Files that nobody else keeps are removed from the network.
            </p>
            {error ? (
                <p role="alert" className="text-destructive">{error}</p>
            ) : !cost ? (
                <p role="status" className="text-muted-foreground">Working out what comes back…</p>
            ) : (
                <>
                    <dl className="space-y-1">
                        <div className="flex items-baseline justify-between gap-4">
                            <dt className="text-muted-foreground">Storage released:</dt>
                            <dd className="font-medium tabular-nums">
                                {least}
                                {sizeOf(num(cost.bytes))}
                            </dd>
                        </div>
                        {refund && (
                            <div className="flex items-baseline justify-between gap-4">
                                <dt className="text-muted-foreground">Estimated refund:</dt>
                                <dd className="font-medium">{refund}</dd>
                            </div>
                        )}
                    </dl>
                    {refund && (
                        <p className="text-muted-foreground text-xs">
                            {REFUND_NOTE}
                        </p>
                    )}
                </>
            )}
        </div>
    );
};
