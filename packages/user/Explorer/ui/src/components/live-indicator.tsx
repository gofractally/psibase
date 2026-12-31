import { Link } from "react-router-dom";

import { formatNumber } from "@/lib/format";
import { LIVE_STATUS } from "@/lib/live-status";
import { useHead, useLiveStatus } from "@/store/use-live-chain";

import { cn } from "@shared/lib/utils";
import {
    Tooltip,
    TooltipContent,
    TooltipTrigger,
} from "@shared/shadcn/ui/tooltip";

export const StatusDot = ({ className }: { className?: string }) => {
    const status = useLiveStatus();
    const s = LIVE_STATUS[status];
    return (
        <span className={cn("relative inline-flex size-2.5", className)}>
            {s.pulse && (
                <span
                    className={cn(
                        "absolute inline-flex h-full w-full animate-ping rounded-full",
                        s.ring,
                    )}
                />
            )}
            <span
                className={cn(
                    "relative inline-flex size-2.5 rounded-full",
                    s.color,
                )}
            />
        </span>
    );
};

export const LiveIndicator = ({ className }: { className?: string }) => {
    const status = useLiveStatus();
    const head = useHead();
    const s = LIVE_STATUS[status];
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <Link
                    to={head ? `/blocks/${head.blockNum}` : "/blocks"}
                    className={cn(
                        "bg-card/60 hover:bg-accent flex items-center gap-2.5 rounded-full border px-3 py-1.5 text-xs transition-colors",
                        className,
                    )}
                >
                    <StatusDot />
                    <span className="text-muted-foreground hidden sm:inline">
                        {s.label}
                    </span>
                    {head && (
                        <span className="font-mono tabular-nums">
                            #{formatNumber(head.blockNum)}
                        </span>
                    )}
                </Link>
            </TooltipTrigger>
            <TooltipContent>
                {head
                    ? `Head block ${formatNumber(head.blockNum)} · produced by ${head.producer}`
                    : "Waiting for blocks"}
            </TooltipContent>
        </Tooltip>
    );
};
