import type { LiveStatus } from "@/hooks/use-live-wallet";

import { cn } from "@shared/lib/utils";

const TEXT: Record<LiveStatus, string> = {
    connecting: "Connecting",
    live: "Live",
    reconnecting: "Reconnecting",
    "not-live": "Not live",
};

const TITLE: Record<LiveStatus, string> = {
    connecting: "What you see may be out of date until the connection is back.",
    live: "Your wallet updates by itself as things happen.",
    reconnecting:
        "What you see may be out of date until the connection is back.",
    "not-live":
        "The network is busy and is not sending updates. What you see is read again about once a minute.",
};

/** Whether the wallet on screen is being kept current. */
export const LiveIndicator = ({ status }: { status: LiveStatus }) => (
    <span
        role="status"
        title={TITLE[status]}
        className="text-muted-foreground flex items-center gap-1.5 text-xs"
    >
        <span
            className={cn(
                "size-2 rounded-full",
                status === "live"
                    ? "bg-emerald-500"
                    : status === "not-live"
                      ? "bg-amber-500"
                      : "animate-pulse bg-amber-500",
            )}
        />
        {TEXT[status]}
    </span>
);
