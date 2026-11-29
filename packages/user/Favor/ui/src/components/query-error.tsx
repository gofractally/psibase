import { Button } from "@shared/shadcn/ui/button";

/**
 * A failed load, with a retry. Use it instead of an empty list, which would
 * look the same as "nothing here".
 */
export function QueryError({
    what,
    detail,
    onRetry,
}: {
    /** What failed to load, e.g. "your requests". */
    what: string;
    /** The underlying message, when it helps. */
    detail?: string;
    onRetry: () => void;
}) {
    return (
        <div
            role="alert"
            className="border-destructive/40 flex items-center justify-between gap-3 rounded-xl border p-4"
        >
            <div className="min-w-0 space-y-0.5">
                <p className="text-destructive text-sm">
                    Could not load {what}.
                </p>
                {detail ? (
                    <p className="text-muted-foreground text-xs break-words">
                        {detail}
                    </p>
                ) : null}
            </div>
            <Button type="button" size="sm" variant="outline" onClick={onRetry}>
                Retry
            </Button>
        </div>
    );
}
