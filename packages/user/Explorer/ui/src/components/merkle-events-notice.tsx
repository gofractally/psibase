import { cn } from "@shared/lib/utils";

/**
 * What can and cannot be shown of merkle events today, in plain words.
 */
export const MerkleEventsNotice = ({
    className,
    reason,
}: {
    className?: string;
    /**
     * Why the list cannot be shown, if that is known; "listed": it can,
     * and a block's page shows it.
     */
    reason?: "no-service" | "not-connected" | "listed";
}) => (
    <div className={cn("text-muted-foreground text-xs leading-relaxed", className)}>
        <p>
            A merkle event is a message a service publishes so that it can be
            proved to another chain. These messages are public by design; if
            the parties want privacy they encrypt the message.
        </p>
        {reason === "listed" ? (
            <p className="mt-2">
                <span className="text-foreground font-medium">Shown:</span>{" "}
                the event root in a block's header, the one hash that covers
                every merkle event of that block, in order; and, on a
                block's page, the list of its merkle events: the service
                that published each one, its key, its message and the hash
                of its leaf, for as long as its proof is kept.
            </p>
        ) : (
            <>
                <p className="mt-2">
                    <span className="text-foreground font-medium">Shown today:</span>{" "}
                    the event root in a block's header. It is the one hash that covers
                    every merkle event of that block, in order.
                </p>
                <p className="mt-2">
                    <span className="text-foreground font-medium">Not available yet:</span>{" "}
                    the list of a block's merkle events (the service that published
                    each one, its type and its message) and a proof for a single
                    event.{" "}
                    {reason === "not-connected"
                        ? "This chain has the service that keeps them, but it did not answer Explorer."
                        : reason === "no-service"
                          ? "The service that keeps them is not installed on this chain."
                          : "They need the service that keeps them, which a chain may not have yet."}
                </p>
            </>
        )}
    </div>
);
