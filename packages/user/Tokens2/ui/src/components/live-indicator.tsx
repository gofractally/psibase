import type { Liveness } from "@/lib/plugin";

import { cn } from "@shared/lib/utils";

/**
 * Whether the wallet on screen is being kept current, as the plugin says
 * it: its one or two words, with what that means and its whole line (the
 * block and when the node was last heard from, as of when it said so)
 * behind them. Before the plugin has said anything it is still being
 * reached.
 */
export const LiveIndicator = ({ liveness }: { liveness: Liveness | null }) => {
    const state = liveness?.state ?? "starting";
    return (
        <span
            role="status"
            title={liveness ? `${liveness.title}\n${liveness.text}` : undefined}
            data-state={state}
            className="text-muted-foreground flex items-center gap-1.5 text-xs"
        >
            <span
                className={cn(
                    "size-2 rounded-full",
                    state === "live"
                        ? "bg-emerald-500"
                        : state === "snapshot" || state === "silent"
                          ? "bg-amber-500"
                          : "animate-pulse bg-amber-500",
                )}
            />
            {liveness?.label ?? "Connecting"}
        </span>
    );
};
