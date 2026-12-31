import type { LiveStatus } from "@/store/live-chain";

export const LIVE_STATUS: Record<
    LiveStatus,
    { label: string; color: string; ring: string; pulse: boolean }
> = {
    connecting: {
        label: "Connecting",
        color: "bg-amber-400",
        ring: "bg-amber-400/40",
        pulse: true,
    },
    live: {
        label: "Live",
        color: "bg-emerald-500",
        ring: "bg-emerald-500/40",
        pulse: true,
    },
    stalled: {
        label: "No new blocks",
        color: "bg-amber-500",
        ring: "bg-amber-500/40",
        pulse: false,
    },
    error: {
        label: "Disconnected",
        color: "bg-rose-500",
        ring: "bg-rose-500/40",
        pulse: false,
    },
};
