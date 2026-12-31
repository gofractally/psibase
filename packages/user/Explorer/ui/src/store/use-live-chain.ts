import { useEffect, useState, useSyncExternalStore } from "react";

import { blockLog } from "@/lib/block-log-plugin";

import { type LiveChainState, LiveChainStore } from "./live-chain";

const liveChain = new LiveChainStore(blockLog);

export const useLiveChain = <T = LiveChainState>(
    selector: (state: LiveChainState) => T = (s) => s as unknown as T,
): T =>
    useSyncExternalStore(
        liveChain.subscribe,
        () => selector(liveChain.getState()),
        () => selector(liveChain.getState()),
    );

export const useHead = () => useLiveChain((s) => s.head);
export const useLiveStatus = () => useLiveChain((s) => s.status);
export const useChainStats = () => useLiveChain((s) => s.stats);
export const useRecentBlocks = () => useLiveChain((s) => s.blocks);
export const useObservedForks = () => useLiveChain((s) => s.forks);

export const REREAD_BLOCKS = 10;

export const useRereadWithChain = (
    reread: (options: { cancelRefetch: boolean }) => unknown,
    following: boolean,
) => {
    const step = useLiveChain((s) =>
        s.head ? Math.floor(s.head.blockNum / REREAD_BLOCKS) : 0,
    );
    useEffect(() => {
        if (following) void reread({ cancelRefetch: false });
    }, [step, following, reread]);
};

/** A ticking clock (1s) so relative timestamps stay fresh. */
export const useNow = (intervalMs = 1000) => {
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        const id = setInterval(() => setNow(Date.now()), intervalMs);
        return () => clearInterval(id);
    }, [intervalMs]);
    return now;
};
