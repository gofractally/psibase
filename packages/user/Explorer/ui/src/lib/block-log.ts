import type { PqlTypedQuery } from "psio/pql-runtime";

import { type BlockData, blockQuery } from "@/generated/block.pql";
import { type BlocksData, blocksQuery } from "@/generated/blocks.pql";
import {
    type ConsensusChangesData,
    consensusChangesQuery,
} from "@/generated/consensusChanges.pql";
import { merkleEventBlocksQuery } from "@/generated/merkleEventBlocks.pql";
import { type RecentData, recentQuery } from "@/generated/recent.pql";
import { timeGapsQuery } from "@/generated/timeGaps.pql";

import type {
    BlockRecord,
    Connection,
    Consensus,
    ConsensusChangeKind,
    ConsensusChanges,
    EventRootBlocks,
    ForkObservation,
    TimeGaps,
} from "./types";

export interface LiveAnswer {
    block: number;
    pending: boolean;
    followed: boolean;
    answer: Uint8Array;
}

export interface HostState {
    status: string;
    reason: string;
}

export interface BlockLog {
    call(method: "read", args: { query: Uint8Array }): Promise<Uint8Array>;
    live(
        query: Uint8Array,
        onItem: (item: LiveAnswer) => void,
        onEnd?: (error?: string) => void,
    ): () => void;
    onState(handler: (state: HostState) => void): () => void;
    onSession(handler: () => void): () => void;
}

export const UPDATED = "Explorer was updated. Reload this page.";
export const NO_ANSWER = "The block log gave no answer.";

export const dataOf = <V extends object, D>(
    query: PqlTypedQuery<V, D>,
    answer: Uint8Array,
): D => {
    const read = query.read(answer);
    if (read.kind === "otherDefinitions") throw new Error(UPDATED);
    if (read.kind === "refused") throw new Error(read.reason);
    if (read.errors[0]) throw new Error(read.errors[0].message);
    if (read.data === null) throw new Error(NO_ANSWER);
    return read.data;
};

const ask = async <V extends object, D>(
    plugin: BlockLog,
    query: PqlTypedQuery<V, D>,
    variables: V,
): Promise<D> =>
    dataOf(
        query,
        await plugin.call("read", { query: query.request(variables) }),
    );

export const hexOf = (bytes: Uint8Array) =>
    Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0"))
        .join("")
        .toUpperCase();

export const chainTimeOf = (seconds: number) =>
    new Date(seconds * 1000).toISOString().replace(".000Z", "Z");

type Listed = RecentData["recent"]["blocks"][number];
type Replaced = RecentData["recent"]["forks"][number];
type Whole = NonNullable<BlockData["block"]>;
type Announced = NonNullable<Whole["newConsensus"]>;

export const recordOf = (block: Listed): BlockRecord => ({
    id: hexOf(block.id),
    header: {
        previous: hexOf(block.previous),
        blockNum: block.blockNum,
        time: chainTimeOf(block.time),
        producer: block.producer,
        term: block.term,
        commitNum: block.commitNum,
        eventMerkleRoot: hexOf(block.eventMerkleRoot),
    },
    size: block.size,
    headerSize: block.headerSize,
});

const branchOf = (block: Replaced["adopted"]) => ({
    id: hexOf(block.id),
    producer: block.producer,
    time: chainTimeOf(block.time),
});

export const forkOf = (fork: Replaced): ForkObservation => ({
    blockNum: fork.blockNum,
    seenAt: Number(fork.seenAt),
    abandoned: fork.abandoned.map(branchOf),
    adopted: branchOf(fork.adopted),
});

const consensusOf = (announced: Announced): Consensus => {
    const producers = announced.producers.map((name) => ({ name }));
    return {
        data: announced.bft ? { bft: producers } : { cft: producers },
        services: announced.services.map((code) => ({
            codeNum: code.codeNum,
            codeHash: hexOf(code.codeHash),
            vmType: code.vmType,
            vmVersion: code.vmVersion,
        })),
        wasmConfig: {
            numExecutionMemories: announced.wasmConfig.numExecutionMemories,
            vmOptions: {
                max_mutable_global_bytes:
                    announced.wasmConfig.vmOptions.maxMutableGlobalBytes,
                max_pages: announced.wasmConfig.vmOptions.maxPages,
                max_table_elements:
                    announced.wasmConfig.vmOptions.maxTableElements,
                max_stack_bytes: announced.wasmConfig.vmOptions.maxStackBytes,
            },
        },
    };
};

export interface PageOfBlocks {
    gt?: number;
    lt?: number;
    first?: number;
    last?: number;
}

export const readBlocks = async (
    plugin: BlockLog,
    page: PageOfBlocks,
): Promise<Connection<BlockRecord>> => {
    const data: BlocksData = await ask(plugin, blocksQuery, {
        gt: page.gt,
        lt: page.lt,
        first: page.first,
        last: page.last,
    });
    if (!data.blocks) throw new Error(NO_ANSWER);
    return {
        edges: data.blocks.blocks.map((block) => ({
            node: recordOf(block),
            cursor: "",
        })),
        pageInfo: {
            hasPreviousPage: data.blocks.hasPreviousPage,
            hasNextPage: data.blocks.hasNextPage,
            startCursor: "",
            endCursor: "",
        },
    };
};

export const readBlock = async (
    plugin: BlockLog,
    blockNum: number,
): Promise<BlockRecord | null> => {
    const { block: whole } = await ask(plugin, blockQuery, { blockNum });
    if (!whole) return null;
    const listed = recordOf(whole.block);
    return {
        ...listed,
        header: {
            ...listed.header,
            consensusState: hexOf(whole.consensusState),
            trxHash: hexOf(whole.trxHash),
            previousDelta: whole.previousDelta && {
                id: hexOf(whole.previousDelta.id),
                size: Number(whole.previousDelta.size),
            },
            newConsensus: whole.newConsensus && consensusOf(whole.newConsensus),
        },
    };
};

const scannedOf = (
    scanned: NonNullable<ConsensusChangesData["consensusChanges"]>["scanned"],
) => ({
    first: scanned.first,
    last: scanned.last,
    hasOlder: scanned.hasOlder,
});

export const readConsensusChanges = async (
    plugin: BlockLog,
    before: number | undefined,
    maxBlocks: number,
): Promise<ConsensusChanges> => {
    const { consensusChanges: found } = await ask(
        plugin,
        consensusChangesQuery,
        { before, maxBlocks },
    );
    if (!found) throw new Error(NO_ANSWER);
    return {
        changes: found.changes.map((change) => ({
            blockNum: change.blockNum,
            id: hexOf(change.id),
            time: chainTimeOf(change.time),
            producer: change.producer,
            term: change.term,
            commitNum: change.commitNum,
            kind: change.kind as ConsensusChangeKind,
            previousTerm: change.previousTerm,
            consensusState: hexOf(change.consensusState),
            newConsensus:
                change.newConsensus && consensusOf(change.newConsensus),
        })),
        scanned: scannedOf(found.scanned),
    };
};

export const readTimeGaps = async (
    plugin: BlockLog,
    before: number | undefined,
    maxBlocks: number,
): Promise<TimeGaps> => {
    const { timeGaps: found } = await ask(plugin, timeGapsQuery, {
        before,
        maxBlocks,
    });
    if (!found) throw new Error(NO_ANSWER);
    return {
        gaps: found.gaps.map((gap) => ({
            blockNum: gap.blockNum,
            time: chainTimeOf(gap.time),
            producer: gap.producer,
            previousTime: chainTimeOf(gap.previousTime),
            previousProducer: gap.previousProducer,
            gapMs: gap.gapMs,
            missedBlocks: gap.missedBlocks,
        })),
        total: found.total,
        usualIntervalMs: found.usualIntervalMs,
        longestMs: found.longestMs,
        scanned: scannedOf(found.scanned),
    };
};

export const readMerkleEventBlocks = async (
    plugin: BlockLog,
    before: number | undefined,
    maxBlocks: number,
): Promise<EventRootBlocks> => {
    const { merkleEventBlocks: found } = await ask(
        plugin,
        merkleEventBlocksQuery,
        { before, maxBlocks },
    );
    if (!found) throw new Error(NO_ANSWER);
    return {
        blocks: found.blocks.map((block) => ({
            blockNum: block.blockNum,
            id: hexOf(block.id),
            time: chainTimeOf(block.time),
            producer: block.producer,
            eventMerkleRoot: hexOf(block.eventMerkleRoot),
        })),
        scanned: scannedOf(found.scanned),
    };
};

export const recentRequest = () => recentQuery.request({});

export const recentOf = (answer: Uint8Array) =>
    dataOf(recentQuery, answer).recent;
