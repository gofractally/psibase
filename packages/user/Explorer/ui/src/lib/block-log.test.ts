import { describe, expect, it } from "vitest";

import { blockQuery } from "../generated/block.pql";
import { blocksQuery } from "../generated/blocks.pql";
import { consensusChangesQuery } from "../generated/consensusChanges.pql";
import { merkleEventBlocksQuery } from "../generated/merkleEventBlocks.pql";
import { recentQuery } from "../generated/recent.pql";
import { timeGapsQuery } from "../generated/timeGaps.pql";
import { fixture, hex, idOf, playedPlugin } from "../test/played";
import {
    UPDATED,
    readBlock,
    readBlocks,
    readConsensusChanges,
    readMerkleEventBlocks,
    readTimeGaps,
    recentOf,
    recentRequest,
    recordOf,
} from "./block-log";

const walk = { before: 12, maxBlocks: 5000 };
const scanned = { first: 2, last: 11, hasOlder: false };
const announced = {
    data: { bft: [{ name: "alice" }, { name: "bob" }, { name: "carol" }] },
    services: [
        {
            codeNum: "verify-sig",
            codeHash: "05".repeat(32),
            vmType: 0,
            vmVersion: 0,
        },
    ],
    wasmConfig: {
        numExecutionMemories: 32,
        vmOptions: {
            max_mutable_global_bytes: 1024,
            max_pages: 512,
            max_table_elements: 8192,
            max_stack_bytes: 1048576,
        },
    },
};

describe("the page's prepared queries and the plugin's own bytes", () => {
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(recentRequest())).toBe(hex(fixture("recent.request")));
        expect(hex(recentQuery.request({}))).toBe(
            hex(fixture("recent.request")),
        );
        expect(hex(blocksQuery.request({ lt: 8, last: 3 }))).toBe(
            hex(fixture("blocks.request")),
        );
        expect(hex(blockQuery.request({ blockNum: 6 }))).toBe(
            hex(fixture("block.request")),
        );
        expect(hex(consensusChangesQuery.request(walk))).toBe(
            hex(fixture("consensusChanges.request")),
        );
        expect(hex(timeGapsQuery.request(walk))).toBe(
            hex(fixture("timeGaps.request")),
        );
        expect(hex(merkleEventBlocksQuery.request(walk))).toBe(
            hex(fixture("merkleEventBlocks.request")),
        );
    });

    it("reads the newest blocks as the records the views draw: ids in capital hex, times as the chain writes them", () => {
        const recent = recentOf(fixture("recent.answer"));
        expect(recent.read).toBe(true);
        const blocks = recent.blocks.map(recordOf);
        expect(blocks.map((block) => block.header.blockNum)).toEqual([
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
        ]);
        expect(blocks[9]).toEqual({
            id: idOf(11, "A0"),
            header: {
                previous: idOf(10, "A0"),
                blockNum: 11,
                time: "2023-11-14T22:13:31Z",
                producer: "bob",
                term: 1,
                commitNum: 10,
                eventMerkleRoot: "00".repeat(32),
            },
            size: 311,
            headerSize: 190,
        });
        expect(recentOf(fixture("recent.unread.answer"))).toEqual({
            read: false,
            failure: "",
            blocks: [],
            forks: [],
        });
    });
});

describe("the block log's pages and walks, read through the plugin", () => {
    it("asks for a page with the page's own request and gives the views a connection", async () => {
        const { plugin, calls, opened } = playedPlugin([
            fixture("blocks.answer"),
        ]);
        const page = await readBlocks(plugin, { lt: 8, last: 3 });
        expect(calls.map(hex)).toEqual([hex(fixture("blocks.request"))]);
        expect(page.edges.map((edge) => edge.node.header.blockNum)).toEqual([
            5, 6, 7,
        ]);
        expect(page.edges[0].node.id).toBe(idOf(5, "A0"));
        expect(page.edges[0].node.header.time).toBe("2023-11-14T22:13:25Z");
        expect(page.pageInfo.hasPreviousPage).toBe(true);
        expect(page.pageInfo.hasNextPage).toBe(false);
        expect(opened.length).toBe(0);
    });

    it("gives one block its whole header, and null where the log has no block of that number", async () => {
        const { plugin, calls } = playedPlugin([
            fixture("block.answer"),
            fixture("block.none.answer"),
        ]);
        const block = await readBlock(plugin, 6);
        expect(hex(calls[0])).toBe(hex(fixture("block.request")));
        expect(block?.id).toBe(idOf(6, "A0"));
        expect(block?.header).toEqual({
            previous: idOf(5, "A0"),
            blockNum: 6,
            time: "2023-11-14T22:13:26Z",
            producer: "alice",
            term: 1,
            commitNum: 5,
            eventMerkleRoot: "00".repeat(32),
            consensusState: "07".repeat(32),
            trxHash: "08".repeat(32),
            previousDelta: { id: "09".repeat(32), size: 5000000000 },
            newConsensus: announced,
        });
        expect([block?.size, block?.headerSize]).toEqual([306, 190]);
        expect(await readBlock(plugin, 999)).toBeNull();
    });

    it("gives the walks their records", async () => {
        const { plugin, calls } = playedPlugin([
            fixture("consensusChanges.answer"),
            fixture("timeGaps.answer"),
            fixture("merkleEventBlocks.answer"),
        ]);
        const changes = await readConsensusChanges(plugin, 12, 5000);
        expect(changes.scanned).toEqual(scanned);
        expect(changes.changes).toEqual([
            {
                blockNum: 9,
                id: idOf(9, "A0"),
                time: "2023-11-14T22:13:29Z",
                producer: "bob",
                term: 2,
                commitNum: 8,
                kind: "term",
                previousTerm: 1,
                consensusState: "07".repeat(32),
                newConsensus: null,
            },
            {
                blockNum: 5,
                id: idOf(5, "A0"),
                time: "2023-11-14T22:13:25Z",
                producer: "bob",
                term: 1,
                commitNum: 4,
                kind: "announced",
                previousTerm: null,
                consensusState: "06".repeat(32),
                newConsensus: announced,
            },
        ]);
        expect(await readTimeGaps(plugin, 12, 5000)).toEqual({
            gaps: [
                {
                    blockNum: 8,
                    time: "2023-11-14T22:13:31Z",
                    producer: "alice",
                    previousTime: "2023-11-14T22:13:27Z",
                    previousProducer: "bob",
                    gapMs: 4000,
                    missedBlocks: 3,
                },
            ],
            total: 1,
            usualIntervalMs: 1000,
            longestMs: 4000,
            scanned,
        });
        expect(await readMerkleEventBlocks(plugin, 12, 5000)).toEqual({
            blocks: [
                {
                    blockNum: 7,
                    id: idOf(7, "A0"),
                    time: "2023-11-14T22:13:27Z",
                    producer: "bob",
                    eventMerkleRoot: "03".repeat(32),
                },
            ],
            scanned,
        });
        expect(calls.map(hex)).toEqual([
            hex(fixture("consensusChanges.request")),
            hex(fixture("timeGaps.request")),
            hex(fixture("merkleEventBlocks.request")),
        ]);
    });

    it("fails in words where the plugin failed, refused, or answers a page built for other definitions", async () => {
        const reason = new TextEncoder().encode("the query is too deep");
        const { plugin } = playedPlugin([
            new Uint8Array([2]),
            new Uint8Array([1, ...reason]),
        ]);
        await expect(readBlock(plugin, 6)).rejects.toThrow(UPDATED);
        await expect(readBlock(plugin, 6)).rejects.toThrow(
            "the query is too deep",
        );
        await expect(readTimeGaps(plugin, 12, 5000)).rejects.toThrow(
            "the node is not answering",
        );
    });
});
