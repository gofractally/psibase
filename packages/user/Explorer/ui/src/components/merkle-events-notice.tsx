import { cn } from "@shared/lib/utils";

/**
 * What can and cannot be shown of merkle events today, in plain words.
 */
export const MerkleEventsNotice = ({ className }: { className?: string }) => (
    <div className={cn("text-muted-foreground text-xs leading-relaxed", className)}>
        <p>
            A merkle event is a message a service publishes so that it can be
            proved to another chain. These messages are public by design; if
            the parties want privacy they encrypt the message.
        </p>
        <p className="mt-2">
            <span className="text-foreground font-medium">Shown today:</span>{" "}
            the event root in a block's header. It is the one hash that covers
            every merkle event of that block, in order.
        </p>
        <p className="mt-2">
            <span className="text-foreground font-medium">Not available yet:</span>{" "}
            the list of a block's merkle events (the service that published
            each one, its type and its message) and a proof for a single
            event. The chain does not yet keep these in a form Explorer can
            read.
        </p>
    </div>
);
