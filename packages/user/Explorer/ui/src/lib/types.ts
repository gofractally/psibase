export interface Producer {
    name: string;
}

export interface ConsensusData {
    cft?: Producer[];
    bft?: Producer[];
}

export interface BlockHeaderAuthAccount {
    codeNum: string;
    codeHash: string;
    vmType: number;
    vmVersion: number;
}

export interface Consensus {
    data: ConsensusData;
    services: BlockHeaderAuthAccount[];
    wasmConfig: {
        numExecutionMemories: number;
        vmOptions: {
            max_mutable_global_bytes: number;
            max_pages: number;
            max_table_elements: number;
            max_stack_bytes: number;
        };
    };
}

export interface BlockHeader {
    previous: string;
    blockNum: number;
    time: string;
    producer: string;
    term: number;
    commitNum: number;
    consensusState?: string;
    /** The hash of the block's transactions and what their subjective calls returned, with the hash of its proofs. */
    trxHash?: string;
    eventMerkleRoot?: string;
    /** The state delta of the block before, where the header names one: its id and its size in bytes. */
    previousDelta?: { id: string; size: number | string } | null;
    newConsensus?: Consensus | null;
}

/** A block as Explorer shows it: its header and how large it is. Nothing of its body. */
export interface BlockRecord {
    id: string;
    header: BlockHeader;
    /** Bytes of the block as the node stores it. */
    size: number;
    /** How many of those bytes are the header. */
    headerSize: number;
}

export interface PageInfo {
    hasPreviousPage: boolean;
    hasNextPage: boolean;
    startCursor: string;
    endCursor: string;
}

export interface Connection<T> {
    edges: { node: T; cursor: string }[];
    pageInfo: PageInfo;
}

/** The blocks a query that walks back through headers looked at. */
export interface ScannedRange {
    first: number;
    last: number;
    /** The block log has blocks before `first`. */
    hasOlder: boolean;
}

export type ConsensusChangeKind = "announced" | "activated" | "term";

export interface ConsensusChange {
    blockNum: number;
    id: string;
    time: string;
    producer: string;
    term: number;
    commitNum: number;
    kind: ConsensusChangeKind;
    previousTerm: number | null;
    consensusState: string;
    newConsensus: Consensus | null;
}

export interface ConsensusChanges {
    /** Newest first. */
    changes: ConsensusChange[];
    scanned: ScannedRange;
}

export interface TimeGap {
    blockNum: number;
    time: string;
    producer: string;
    previousTime: string;
    previousProducer: string;
    gapMs: number;
    missedBlocks: number;
}

export interface TimeGaps {
    /** Newest first; the longest ones if there were too many to list. */
    gaps: TimeGap[];
    total: number;
    usualIntervalMs: number;
    longestMs: number;
    scanned: ScannedRange;
}

export interface EventRootBlock {
    blockNum: number;
    id: string;
    time: string;
    producer: string;
    eventMerkleRoot: string;
}

export interface EventRootBlocks {
    /** Newest first. */
    blocks: EventRootBlock[];
    scanned: ScannedRange;
}

/** A block this page saw at a height where it later saw another block. */
export interface ForkObservation {
    blockNum: number;
    seenAt: number;
    abandoned: { id: string; producer: string; time: string }[];
    adopted: { id: string; producer: string; time: string };
}

/** psibase numbers the genesis block 2; there is no block 1. */
export const GENESIS_BLOCK = 2;
