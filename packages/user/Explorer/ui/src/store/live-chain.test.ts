import { describe, expect, it } from "vitest";

import { UPDATED } from "../lib/block-log";
import { LIVE_STATUS } from "../lib/live-status";
import { fixture, hex, idOf, playedClock, playedPlugin } from "../test/played";
import { ENDED, LOST, LiveChainStore, STALL_MS } from "./live-chain";

const OPENED_AT = 1_700_000_055_000;

const watching = (openedAt = OPENED_AT) => {
    const played = playedPlugin();
    const time = playedClock(openedAt);
    const store = new LiveChainStore(() => played.plugin, time.clock);
    let changes = 0;
    store.subscribe(() => void changes++);
    const shown = () => LIVE_STATUS[store.getState().status].label;
    return { ...played, ...time, store, shown, changes: () => changes };
};

describe("the newest blocks, from the plugin's live answers", () => {
    it("opens one live query and shows each answer; nothing else is asked", () => {
        const { store, opened, calls, item, shown, advance } = watching();
        expect(opened.length).toBe(1);
        expect(hex(opened[0].query)).toBe(hex(fixture("recent.request")));
        expect(shown()).toBe("Connecting");

        opened[0].onItem(item("recent.unread.answer", 0));
        expect(shown()).toBe("Connecting");
        expect(store.getState().blocks).toEqual([]);

        advance(1000);
        opened[0].onItem(item("recent.answer", 11));
        const first = store.getState();
        expect(shown()).toBe("Live");
        expect(first.blocks.length).toBe(10);
        expect(first.head?.blockNum).toBe(11);
        expect(first.head?.producer).toBe("bob");
        expect(first.blocks[9].id).toBe(idOf(11, "A0"));
        expect(first.updatedAt).toBe(OPENED_AT + 1000);
        expect(first.stats.windowBlocks).toBe(10);
        expect(first.stats.avgInterval).toBe(1);
        expect(first.stats.commitLag).toBe(1);
        expect(
            first.stats.producers.map((producer) => [
                producer.name,
                producer.blocks,
            ]),
        ).toEqual([
            ["alice", 5],
            ["bob", 5],
        ]);

        advance(1000);
        opened[0].onItem(item("recent.next.answer", 12));
        expect(store.getState().head?.blockNum).toBe(12);
        expect(store.getState().blocks.length).toBe(11);
        expect(store.getState().updatedAt).toBe(OPENED_AT + 2000);
        expect(shown()).toBe("Live");
        expect(opened.length).toBe(1);
        expect(calls.length).toBe(0);
    });

    it("says No new blocks six seconds after the last block, by its one deadline, and Live again at the next block", () => {
        const { opened, calls, item, shown, advance, armed, changes } =
            watching();
        opened[0].onItem(item("recent.answer", 11));
        expect(shown()).toBe("Live");
        expect(armed()).toBe(1);

        advance(STALL_MS - 1);
        expect(shown()).toBe("Live");
        const before = changes();
        advance(1);
        expect(shown()).toBe("No new blocks");
        expect(changes()).toBe(before + 1);
        expect(armed()).toBe(0);

        advance(60 * STALL_MS);
        expect(shown()).toBe("No new blocks");
        expect(changes()).toBe(before + 1);
        expect(opened.length).toBe(1);
        expect(calls.length).toBe(0);

        opened[0].onItem(item("recent.next.answer", 12));
        expect(shown()).toBe("Live");
        expect(armed()).toBe(1);
        advance(STALL_MS - 1);
        opened[0].onItem(item("recent.fork.answer", 13));
        advance(STALL_MS - 1);
        expect(shown()).toBe("Live");
        expect(armed()).toBe(1);
        advance(1);
        expect(shown()).toBe("No new blocks");
    });

    it("an answer that brings no new block does not put the deadline off", () => {
        const { opened, item, shown, advance } = watching();
        opened[0].onItem(item("recent.fork.answer", 13));
        advance(STALL_MS - 1);
        opened[0].onItem(item("recent.failed.answer", 13));
        expect(shown()).toBe("Disconnected");
        advance(1);
        opened[0].onItem(item("recent.fork.answer", 13));
        expect(shown()).toBe("No new blocks");
    });

    it("shows the blocks that were replaced since this page was opened, and none from before", () => {
        const { store, opened, item } = watching();
        opened[0].onItem(item("recent.fork.answer", 13));
        const { forks, blocks } = store.getState();
        expect(blocks.map((block) => block.id).slice(-3)).toEqual([
            idOf(11, "B0"),
            idOf(12, "B0"),
            idOf(13, "B0"),
        ]);
        expect(forks).toEqual([
            {
                blockNum: 12,
                seenAt: 1_700_000_060_000,
                abandoned: [
                    {
                        id: idOf(12, "A0"),
                        producer: "alice",
                        time: "2023-11-14T22:13:32Z",
                    },
                ],
                adopted: {
                    id: idOf(12, "B0"),
                    producer: "carol",
                    time: "2023-11-14T22:13:32Z",
                },
            },
            {
                blockNum: 11,
                seenAt: 1_700_000_060_000,
                abandoned: [
                    {
                        id: idOf(11, "A0"),
                        producer: "bob",
                        time: "2023-11-14T22:13:31Z",
                    },
                ],
                adopted: {
                    id: idOf(11, "B0"),
                    producer: "carol",
                    time: "2023-11-14T22:13:31Z",
                },
            },
        ]);
        expect(store.getState().watchingSince).toBe(OPENED_AT);

        const later = watching(1_700_000_060_001);
        later.opened[0].onItem(later.item("recent.fork.answer", 13));
        expect(later.store.getState().forks).toEqual([]);
        expect(later.store.getState().blocks.length).toBe(12);
    });

    it("says Disconnected with the reason where the block log could not be read, and Live when it is read again", () => {
        const { store, opened, item, shown } = watching();
        opened[0].onItem(item("recent.fork.answer", 13));
        opened[0].onItem(item("recent.failed.answer", 13));
        expect(shown()).toBe("Disconnected");
        expect(store.getState().error).toBe("the node is not answering");
        expect(store.getState().blocks.length).toBe(12);

        opened[0].onItem(item("recent.fork.answer", 13));
        expect(shown()).toBe("Live");
        expect(store.getState().error).toBeNull();
    });

    it("says Disconnected while the host has lost the node, in the host's words", () => {
        const { store, opened, item, shown, told, changes } = watching();
        opened[0].onItem(item("recent.answer", 11));
        const before = changes();
        told.state?.({ status: "live", reason: "" });
        expect(changes()).toBe(before);

        told.state?.({ status: "not live", reason: "the node is away" });
        expect(shown()).toBe("Disconnected");
        expect(store.getState().error).toBe("the node is away");
        told.state?.({ status: "stale", reason: "" });
        expect(store.getState().error).toBe(LOST);

        told.state?.({ status: "live", reason: "" });
        expect(shown()).toBe("Live");
        expect(store.getState().error).toBeNull();
    });

    it("says why where the live query ended or the page was built for other definitions, and opens it anew at a new session", () => {
        const { store, opened, item, shown, told } = watching();
        opened[0].onItem(item("recent.answer", 11));
        opened[0].onEnd?.("the plugin was stopped");
        expect(shown()).toBe("Disconnected");
        expect(store.getState().error).toBe("the plugin was stopped");
        opened[0].onEnd?.();
        expect(store.getState().error).toBe(ENDED);

        told.session?.();
        expect(opened.length).toBe(2);
        expect(opened[0].stopped).toBe(true);
        opened[1].onItem(item("recent.next.answer", 12));
        expect(shown()).toBe("Live");
        expect(store.getState().error).toBeNull();

        opened[1].onItem({
            block: 12,
            pending: false,
            followed: true,
            answer: new Uint8Array([2]),
        });
        expect(shown()).toBe("Disconnected");
        expect(store.getState().error).toBe(UPDATED);
    });

    it("lets go of the live query and of its deadline when it is stopped", () => {
        const { store, opened, item, armed, told } = watching();
        opened[0].onItem(item("recent.answer", 11));
        expect(armed()).toBe(1);
        store.stop();
        expect(opened[0].stopped).toBe(true);
        expect(armed()).toBe(0);
        expect([told.state, told.session]).toEqual([undefined, undefined]);
    });
});
