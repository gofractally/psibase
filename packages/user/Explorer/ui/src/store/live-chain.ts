import type { BlockHeader, BlockRecord, ForkObservation } from "@/lib/types";

import { parseChainTime } from "@/lib/format";
import { fetchBlocks } from "@/lib/queries";

export type LiveStatus = "connecting" | "live" | "stalled" | "error";

/** One block of the live window: what its header says, and its size. */
export interface BlockPoint {
    blockNum: number;
    time: number;
    /** Seconds since the block before it. */
    interval: number | null;
    producer: string;
    /** Bytes of the block as the node stores it. */
    size: number;
    headerSize: number;
    /** The header has an event root: merkle events were emitted in this block. */
    hasEvents: boolean;
}

export interface ProducerStats {
    name: string;
    blocks: number;
    lastBlockNum: number;
    lastBlockTime: number;
    share: number;
}

export interface SizeStats {
    totalBytes: number;
    avgBytes: number;
    maxBytes: number;
    /** `null` when the window is empty. */
    largestBlock: BlockPoint | null;
    bytesPerSecond: number;
}

export interface ChainStats {
    windowBlocks: number;
    windowSeconds: number;
    avgInterval: number;
    medianInterval: number;
    maxInterval: number;
    sizes: SizeStats;
    producers: ProducerStats[];
    series: BlockPoint[];
    commitLag: number;
    term: number;
    /** Blocks of the window whose header has an event root. */
    eventBlocks: number;
}

export interface LiveChainState {
    blocks: BlockRecord[];
    head: BlockHeader | null;
    status: LiveStatus;
    error: string | null;
    lastBlockAt: number;
    lastPollAt: number;
    seeded: boolean;
    version: number;
    stats: ChainStats;
    /**
     * Blocks this page held that were replaced by others at the same height,
     * newest first. Only what this page saw since it was opened, from the
     * node it is connected to.
     */
    forks: ForkObservation[];
    /** When this page started watching. */
    watchingSince: number;
}

const WINDOW = 720; // blocks kept in memory (~12 min at 1 block/s)
const SEED = 300;
const POLL_MS = 1000;
const HIDDEN_POLL_MS = 5000;
const STALL_MS = 6000;
/** How far back the window is checked again when the chain no longer continues it. */
const FORK_RECHECK = 60;
const FORK_HISTORY = 100;

const ZERO_HASH = /^0+$/;

/** Whether a header's event root says merkle events were emitted in the block. */
export const hasEventRoot = (header: BlockHeader) =>
    !!header.eventMerkleRoot && !ZERO_HASH.test(header.eventMerkleRoot);

const median = (values: number[]) => {
    if (values.length === 0) return 0;
    const sorted = [...values].sort((a, b) => a - b);
    const mid = Math.floor(sorted.length / 2);
    return sorted.length % 2
        ? sorted[mid]
        : (sorted[mid - 1] + sorted[mid]) / 2;
};

const emptySizes = (): SizeStats => ({
    totalBytes: 0,
    avgBytes: 0,
    maxBytes: 0,
    largestBlock: null,
    bytesPerSecond: 0,
});

const emptyStats = (): ChainStats => ({
    windowBlocks: 0,
    windowSeconds: 0,
    avgInterval: 0,
    medianInterval: 0,
    maxInterval: 0,
    sizes: emptySizes(),
    producers: [],
    series: [],
    commitLag: 0,
    term: 0,
    eventBlocks: 0,
});

const computeStats = (blocks: BlockRecord[]): ChainStats => {
    if (blocks.length === 0) return emptyStats();

    const series: BlockPoint[] = [];
    const intervals: number[] = [];
    const producerMap = new Map<string, ProducerStats>();

    let prevTime: number | null = null;
    let totalBytes = 0;
    let largest: BlockPoint | null = null;
    let eventBlocks = 0;

    for (const block of blocks) {
        const time = parseChainTime(block.header.time).getTime();
        const interval =
            prevTime === null ? null : Math.max(0, (time - prevTime) / 1000);
        if (interval !== null) intervals.push(interval);
        prevTime = time;

        const point: BlockPoint = {
            blockNum: block.header.blockNum,
            time,
            interval,
            producer: block.header.producer,
            size: block.size,
            headerSize: block.headerSize,
            hasEvents: hasEventRoot(block.header),
        };
        series.push(point);
        totalBytes += point.size;
        if (!largest || point.size > largest.size) largest = point;
        if (point.hasEvents) eventBlocks++;

        const p = producerMap.get(block.header.producer) ?? {
            name: block.header.producer,
            blocks: 0,
            lastBlockNum: 0,
            lastBlockTime: 0,
            share: 0,
        };
        p.blocks++;
        p.lastBlockNum = block.header.blockNum;
        p.lastBlockTime = time;
        producerMap.set(block.header.producer, p);
    }

    const first = series[0].time;
    const last = series[series.length - 1].time;
    const windowSeconds = Math.max(1, (last - first) / 1000);
    const avgInterval =
        intervals.length > 0
            ? intervals.reduce((a, b) => a + b, 0) / intervals.length
            : 0;

    const producers = [...producerMap.values()]
        .map((p) => ({ ...p, share: p.blocks / blocks.length }))
        .sort((a, b) => b.blocks - a.blocks);

    const head = blocks[blocks.length - 1].header;

    return {
        windowBlocks: blocks.length,
        windowSeconds,
        avgInterval,
        medianInterval: median(intervals),
        maxInterval: intervals.length ? Math.max(...intervals) : 0,
        sizes: {
            totalBytes,
            avgBytes: totalBytes / blocks.length,
            maxBytes: largest?.size ?? 0,
            largestBlock: largest,
            bytesPerSecond: totalBytes / windowSeconds,
        },
        producers,
        series,
        commitLag: head.blockNum - head.commitNum,
        term: head.term,
        eventBlocks,
    };
};

type Listener = () => void;

const initialState = (): LiveChainState => ({
    blocks: [],
    head: null,
    status: "connecting",
    error: null,
    lastBlockAt: 0,
    lastPollAt: 0,
    seeded: false,
    version: 0,
    stats: emptyStats(),
    forks: [],
    watchingSince: Date.now(),
});

class LiveChainStore {
    private state: LiveChainState = initialState();
    private listeners = new Set<Listener>();
    private timer: ReturnType<typeof setTimeout> | null = null;
    private running = false;
    private inFlight = false;
    private generation = 0;
    /** The service caps pages by size, so the seed may cover fewer than SEED blocks. */
    private hasOlder = false;

    getState = () => this.state;

    subscribe = (listener: Listener) => {
        this.listeners.add(listener);
        if (!this.running) this.start();
        return () => {
            this.listeners.delete(listener);
        };
    };

    start() {
        if (this.running) return;
        this.running = true;
        document.addEventListener("visibilitychange", this.onVisibility);
        void this.tick();
    }

    stop() {
        this.running = false;
        document.removeEventListener("visibilitychange", this.onVisibility);
        if (this.timer) clearTimeout(this.timer);
        this.timer = null;
    }

    private onVisibility = () => {
        if (document.visibilityState === "visible") {
            if (this.timer) clearTimeout(this.timer);
            void this.tick();
        }
    };

    private emit(patch: Partial<LiveChainState>) {
        this.state = { ...this.state, ...patch, version: this.state.version + 1 };
        for (const l of this.listeners) l();
    }

    private schedule(immediate = false) {
        if (!this.running) return;
        if (this.timer) clearTimeout(this.timer);
        const delay = immediate
            ? 0
            : document.visibilityState === "hidden"
              ? HIDDEN_POLL_MS
              : POLL_MS;
        this.timer = setTimeout(() => void this.tick(), delay);
    }

    private async tick() {
        if (this.inFlight) return;
        this.inFlight = true;
        const generation = this.generation;
        let behind = false;
        try {
            behind = await this.poll(generation);
        } catch (err) {
            if (generation === this.generation) {
                this.emit({
                    status: "error",
                    error: err instanceof Error ? err.message : String(err),
                    lastPollAt: Date.now(),
                });
            }
        }
        try {
            await this.backfill(generation);
        } catch {
            // Not a connection problem; retried on the next tick
        }
        // A reset while this poll was in flight already started a new one
        if (generation !== this.generation) return;
        this.inFlight = false;
        this.schedule(behind);
    }

    /** Prepends older blocks until the window holds SEED blocks. */
    private async backfill(generation: number) {
        const { blocks } = this.state;
        if (
            generation !== this.generation ||
            !this.hasOlder ||
            blocks.length === 0 ||
            blocks.length >= SEED
        ) {
            return;
        }
        const connection = await fetchBlocks({
            lt: blocks[0].header.blockNum,
            last: SEED - blocks.length,
        });
        if (generation !== this.generation) return;
        this.hasOlder = connection.pageInfo.hasPreviousPage;
        const older = connection.edges.map((e) => e.node);
        if (older.length === 0) return;

        const merged = [...older, ...this.state.blocks].slice(-WINDOW);
        this.emit({ blocks: merged, stats: computeStats(merged) });
    }

    /**
     * The chain no longer continues the window: some of the blocks held here
     * were undone and others took their place. Reads the end of the window
     * again, notes which blocks were replaced, and returns the window as the
     * node has it now.
     */
    private async reconcile(
        generation: number,
        blocks: BlockRecord[],
    ): Promise<{ blocks: BlockRecord[]; forks: ForkObservation[] } | null> {
        const lastNum = blocks[blocks.length - 1].header.blockNum;
        const connection = await fetchBlocks({
            le: lastNum,
            last: Math.min(FORK_RECHECK, blocks.length),
        });
        if (generation !== this.generation) return null;
        const current = new Map(
            connection.edges.map((e) => [e.node.header.blockNum, e.node]),
        );
        const seenAt = Date.now();
        const forks: ForkObservation[] = [];
        const kept: BlockRecord[] = [];
        for (const held of blocks) {
            const now = current.get(held.header.blockNum);
            if (!now) {
                // Older than what was read again, or no longer on the chain
                if (held.header.blockNum < (connection.edges[0]?.node.header.blockNum ?? 0))
                    kept.push(held);
                continue;
            }
            if (now.id !== held.id) {
                forks.push({
                    blockNum: held.header.blockNum,
                    seenAt,
                    abandoned: [
                        {
                            id: held.id,
                            producer: held.header.producer,
                            time: held.header.time,
                        },
                    ],
                    adopted: {
                        id: now.id,
                        producer: now.header.producer,
                        time: now.header.time,
                    },
                });
            }
            kept.push(now);
        }
        return { blocks: kept, forks: forks.reverse() };
    }

    /** Returns whether more new blocks are waiting than one page could hold. */
    private async poll(generation: number): Promise<boolean> {
        const { seeded } = this.state;
        let { blocks, forks } = this.state;
        const lastNum = blocks.length
            ? blocks[blocks.length - 1].header.blockNum
            : null;
        const connection = await fetchBlocks(
            seeded && lastNum !== null
                ? { gt: lastNum, first: WINDOW }
                : { last: SEED },
        );
        if (generation !== this.generation) return false;
        if (!seeded) this.hasOlder = connection.pageInfo.hasPreviousPage;
        const incoming = connection.edges
            .map((e) => e.node)
            .filter((b) => lastNum === null || b.header.blockNum > lastNum);
        const now = Date.now();

        // The next block names the block before it. If that is not the last
        // block held here, the chain switched to another branch below it.
        if (
            incoming.length > 0 &&
            lastNum !== null &&
            incoming[0].header.blockNum === lastNum + 1 &&
            incoming[0].header.previous !== blocks[blocks.length - 1].id
        ) {
            const reconciled = await this.reconcile(generation, blocks);
            if (!reconciled) return false;
            blocks = reconciled.blocks;
            forks = [...reconciled.forks, ...forks].slice(0, FORK_HISTORY);
        }

        if (incoming.length > 0) {
            const merged = [...blocks, ...incoming].slice(-WINDOW);
            this.emit({
                blocks: merged,
                head: merged[merged.length - 1].header,
                status: "live",
                error: null,
                lastBlockAt: now,
                lastPollAt: now,
                seeded: true,
                stats: computeStats(merged),
                forks,
            });
        } else {
            const stalled =
                this.state.lastBlockAt > 0 &&
                now - this.state.lastBlockAt > STALL_MS;
            this.emit({
                status: stalled ? "stalled" : seeded ? "live" : "connecting",
                error: null,
                lastPollAt: now,
                seeded: true,
            });
        }
        return seeded && connection.pageInfo.hasNextPage;
    }
}

export const liveChain = new LiveChainStore();
