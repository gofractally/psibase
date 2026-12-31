import type {
    BlockRecord,
    Connection,
    ConsensusChanges,
    EventRootBlocks,
    TimeGaps,
} from "./types";

import {
    type PageOfBlocks,
    readBlock,
    readBlocks,
    readConsensusChanges,
    readMerkleEventBlocks,
    readTimeGaps,
} from "./block-log";
import { blockLog } from "./block-log-plugin";

// ---------------------------------------------------------------------------
// Explorer service (block log)
//
// The explorer service answers from block headers only: a block's number, id,
// time, producer, roots and size. It has no query for a transaction, an
// action or a count of either, for anybody.
// ---------------------------------------------------------------------------

export type BlockRangeArgs = PageOfBlocks;

export const fetchBlocks = (
    args: BlockRangeArgs,
): Promise<Connection<BlockRecord>> => readBlocks(blockLog(), args);

/** One block: its whole header (roots, an announced consensus) and its size. */
export const fetchBlock = (blockNum: number): Promise<BlockRecord | null> =>
    readBlock(blockLog(), blockNum);

/** How many blocks one look back through the headers covers. */
export const SCAN_BLOCKS = 5000;

export const fetchConsensusChanges = (
    before?: number,
): Promise<ConsensusChanges> =>
    readConsensusChanges(blockLog(), before, SCAN_BLOCKS);

export const fetchTimeGaps = (before?: number): Promise<TimeGaps> =>
    readTimeGaps(blockLog(), before, SCAN_BLOCKS);

export const fetchMerkleEventBlocks = (
    before?: number,
): Promise<EventRootBlocks> =>
    readMerkleEventBlocks(blockLog(), before, SCAN_BLOCKS);
