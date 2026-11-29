import type { LiveStatus } from "@/hooks/use-live-wallet";

import { cn } from "@shared/lib/utils";

const TEXT: Record<LiveStatus, string> = {
    connecting: "Connecting",
    live: "Live",
    reconnecting: "Reconnecting",
};

/** Whether the wallet on screen is being kept current. */
export const LiveIndicator = ({ status }: { status: LiveStatus }) => (
    <span
        role="status"
        title={
            status === "live"
                ? "Your wallet updates by itself as things happen."
                : "What you see may be out of date until the connection is back."
        }
        className="text-muted-foreground flex items-center gap-1.5 text-xs"
    >
        <span
            className={cn(
                "size-2 rounded-full",
                status === "live"
                    ? "bg-emerald-500"
                    : "animate-pulse bg-amber-500",
            )}
        />
        {TEXT[status]}
    </span>
);
