import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { relayQuery } from "../generated/relay.pql";
import type { LiveItem, LivePlugin } from "./bridge-plugin";
import { watchLive } from "./live";
import { blockProofText, headersKept, provableRange, provableText, shortId } from "./relay";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

describe("the relay's headers", () => {
    it("a proof may name the blocks from the trusted one to the newest that is deep enough", () => {
        expect(provableRange({ first: 11, height: 26, required: 2 })).toEqual({ from: 11, to: 25 });
        expect(provableText({ first: 11, height: 26, required: 2 })).toBe("Blocks 11 to 25");
        // One confirmation: the newest block itself.
        expect(provableRange({ first: 11, height: 26, required: 1 })).toEqual({ from: 11, to: 26 });
        expect(provableText({ first: 11, height: 12, required: 2 })).toBe("Block 11");
        // The trusted block alone is not deep enough yet.
        expect(provableRange({ first: 11, height: 11, required: 2 })).toBeUndefined();
        expect(provableText({ first: 11, height: 11, required: 6 })).toBe("None yet");
        expect(provableText({ first: 900000, height: 901234, required: 6 })).toBe("Blocks 900,000 to 901,229");
    });

    it("counts every header from the trusted block on", () => {
        expect(headersKept({ first: 11, height: 26 })).toBe(16);
        expect(headersKept({ first: 11, height: 11 })).toBe(1);
        expect(headersKept({ first: 0, height: 0 })).toBe(1);
    });

    it("says of a block whether a proof may name it, or how long it still waits", () => {
        const relay = { first: 11, required: 6 };
        expect(blockProofText({ height: 20, confirmations: 6, provable: true }, relay)).toBe("Proof may name it");
        expect(blockProofText({ height: 25, confirmations: 1, provable: false }, relay)).toBe("5 more blocks");
        expect(blockProofText({ height: 21, confirmations: 5, provable: false }, relay)).toBe("1 more block");
        expect(blockProofText({ height: 10, confirmations: 16, provable: false }, relay)).toBe("Before the trusted block");
    });

    it("writes a block's hash by its end, where two differ", () => {
        const id = "00000000000000000001a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f7";
        expect(shortId(id)).toBe("000000…b3c4d5e6f7");
        expect(shortId("abc")).toBe("abc");
    });
});

// What the plugin answers the Relay screen's query, as its own tests kept
// it (client-plugin/tests/page_queries.rs): the real prepared query, and a
// plugin that hands on the fixture's bytes.
describe("what the plugin answers the Relay screen's query", () => {
    const open = () => {
        let hand: ((item: LiveItem) => void) | undefined;
        const plugin = {
            live: (_query: Uint8Array, onItem: (item: LiveItem) => void) => {
                hand = onItem;
                return () => undefined;
            },
            onSession: () => () => undefined,
        } as unknown as LivePlugin;
        const watch = watchLive(plugin, "relay", relayQuery, {}, null, () => undefined, 0);
        return { watch, say: (name: string) => hand?.({ block: 44, pending: false, followed: true, answer: fixture(name) }) };
    };

    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared.
    it("the page asks in the bytes the plugin was asked in", () => {
        expect(hex(relayQuery.request({}))).toBe(hex(fixture("relay.request")));
    });

    // THE FAULT THIS CATCHES: a wait for the relay's app drawn as a failure, or as a relay with no blocks.
    it("nothing to show, and no failure, until the relay's app has answered", () => {
        const { watch, say } = open();
        say("relay.waiting.answer");
        expect([watch.read().data?.relay, watch.read().error]).toEqual([null, undefined]);
    });

    // THE FAULT THIS CATCHES: a block's standing read from another field (every block drawn as one a proof may
    // name), or the list in another order than the relay's.
    it("the relay's blocks, newest first, each with whether a proof may name it", () => {
        const { watch, say } = open();
        say("relay.answer");
        const relay = watch.read().data?.relay;
        if (!relay) throw new Error("no relay in the answer");
        expect([relay.current, relay.network, relay.height, relay.required, relay.first]).toEqual([true, "regtest", 14, 2, 11]);
        expect(relay.blocks.map((b) => [b.height, b.confirmations, b.provable])).toEqual([
            [14, 1, false],
            [13, 2, true],
            [12, 3, true],
            [11, 4, true],
        ]);
        expect(provableText(relay)).toBe("Blocks 11 to 13");
        expect(blockProofText(relay.blocks[0], relay)).toBe("1 more block");
    });

    // THE FAULT THIS CATCHES: a relay whose app stopped answering drawn as a relay that is waiting, for good.
    it("a relay whose app stopped answering is a failure in words", () => {
        const { watch, say } = open();
        say("relay.failed.answer");
        expect(watch.read().data?.relay).toBeNull();
        expect(watch.read().error).toContain("stopped answering");
    });
});
