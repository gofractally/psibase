import type { BlockHeader, BlockRecord, ForkObservation } from "@/lib/types";

import {
    type BlockLog,
    type HostState,
    type LiveAnswer,
    forkOf,
    recentOf,
    recentRequest,
    recordOf,
} from "@/lib/block-log";
import { parseChainTime } from "@/lib/format";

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
    /** When the last answer came. */
    updatedAt: number;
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

/** How long after a block the chain is said to have no new blocks. */
export const STALL_MS = 6000;

export const ENDED = "Explorer stopped answering.";
export const LOST = "The connection to the node was lost.";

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

export interface Clock {
    now: () => number;
    setTimeout: (fire: () => void, ms: number) => unknown;
    clearTimeout: (timer: unknown) => void;
}

const deviceClock: Clock = {
    now: () => Date.now(),
    setTimeout: (fire, ms) => setTimeout(fire, ms),
    clearTimeout: (timer) =>
        clearTimeout(timer as ReturnType<typeof setTimeout>),
};

const initialState = (now: number): LiveChainState => ({
    blocks: [],
    head: null,
    status: "connecting",
    error: null,
    lastBlockAt: 0,
    updatedAt: 0,
    stats: emptyStats(),
    forks: [],
    watchingSince: now,
});

export class LiveChainStore {
    private state: LiveChainState;
    private listeners = new Set<Listener>();
    private stops: (() => void)[] | null = null;
    private stall: unknown = null;
    private connected = true;
    private lost = "";
    private failure: string | null = null;

    constructor(
        private readonly plugin: () => BlockLog,
        private readonly clock: Clock = deviceClock,
    ) {
        this.state = initialState(clock.now());
    }

    getState = () => this.state;

    subscribe = (listener: Listener) => {
        this.listeners.add(listener);
        if (!this.stops) this.start();
        return () => {
            this.listeners.delete(listener);
        };
    };

    start() {
        if (this.stops) return;
        const plugin = this.plugin();
        let stopLive = this.open(plugin);
        this.stops = [
            () => stopLive(),
            plugin.onSession(() => {
                stopLive();
                stopLive = this.open(plugin);
            }),
            plugin.onState(this.onState),
        ];
    }

    stop() {
        this.stops?.forEach((stop) => stop());
        this.stops = null;
        this.disarm();
    }

    private open(plugin: BlockLog) {
        return plugin.live(recentRequest(), this.onItem, (error) =>
            this.fail(error || ENDED),
        );
    }

    private emit(patch: Partial<LiveChainState>) {
        this.state = { ...this.state, ...patch };
        for (const l of this.listeners) l();
    }

    private disarm() {
        if (this.stall !== null) this.clock.clearTimeout(this.stall);
        this.stall = null;
    }

    private arm() {
        this.disarm();
        this.stall = this.clock.setTimeout(() => {
            this.stall = null;
            this.emit({ status: this.status() });
        }, STALL_MS);
    }

    private status(lastBlockAt = this.state.lastBlockAt): LiveStatus {
        if (this.failure !== null || !this.connected) return "error";
        if (lastBlockAt === 0) return "connecting";
        return this.clock.now() - lastBlockAt >= STALL_MS ? "stalled" : "live";
    }

    private said() {
        return this.failure ?? (this.connected ? null : this.lost || LOST);
    }

    private fail(error: string) {
        this.failure = error;
        this.emit({
            status: this.status(),
            error: this.said(),
            updatedAt: this.clock.now(),
        });
    }

    private onState = (state: HostState) => {
        const connected = state.status !== "stale" && state.status !== "not live";
        if (connected === this.connected && state.reason === this.lost) return;
        this.connected = connected;
        this.lost = state.reason;
        this.emit({ status: this.status(), error: this.said() });
    };

    private onItem = (item: LiveAnswer) => {
        const now = this.clock.now();
        let recent;
        try {
            recent = recentOf(item.answer);
        } catch (e) {
            return this.fail(e instanceof Error ? e.message : String(e));
        }
        this.failure = recent.failure || null;
        const { watchingSince } = this.state;
        const forks = recent.forks
            .map(forkOf)
            .filter((fork) => fork.seenAt >= watchingSince);
        if (!recent.read) {
            return this.emit({
                status: this.status(),
                error: this.said(),
                updatedAt: now,
                forks,
            });
        }
        const blocks = recent.blocks.map(recordOf);
        const newest = blocks[blocks.length - 1];
        const held = this.state.blocks[this.state.blocks.length - 1];
        const moved = !!newest && newest.id !== held?.id;
        if (moved) this.arm();
        const lastBlockAt = moved ? now : this.state.lastBlockAt;
        this.emit({
            blocks,
            head: newest?.header ?? null,
            lastBlockAt,
            status: this.status(lastBlockAt),
            error: this.said(),
            updatedAt: now,
            stats: computeStats(blocks),
            forks,
        });
    };
}
