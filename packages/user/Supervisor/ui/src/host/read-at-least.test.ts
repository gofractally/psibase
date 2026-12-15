// @vitest-environment node
import { describe, expect, it } from "vitest";

import { eventBlock } from "./host";
import { readAtLeast } from "./read-at-least";

/** A node that answers each ask with the next of `stamps` (the last one from then on), and notes the headers it was sent. */
const node = (stamps: number[]) => {
    const sent: Record<string, string>[] = [];
    const ask = (headers: Record<string, string>) => {
        sent.push(headers);
        return { block: stamps[Math.min(sent.length - 1, stamps.length - 1)] };
    };
    return { sent, ask };
};

describe("an event a page is sent", () => {
    // FAULT CAUGHT: an event is passed on without the block the page view has been shown (its floor): whoever reads
    // because of it cannot say which block the read must be of.
    it("carries the page view's floor as its block; none where there is none", () => {
        expect(eventBlock(6759)).toEqual({ block: 6759 });
        expect(eventBlock(0)).toEqual({});
        expect(eventBlock(undefined)).toEqual({});
    });
});

describe("a read made because of an event", () => {
    // FAULT CAUGHT: the read does not say the event's block: the node answers what was true before the block that
    // carried the event was done (a person taken out of an account is confirmed in it once more, and nothing is said).
    it("SAYS THE BLOCK IT MUST BE OF OR AFTER, and uses an answer that is", () => {
        const n = node([120]);
        expect(readAtLeast(120, n.ask, (a) => a.block)).toEqual({ block: 120 });
        expect(n.sent).toEqual([{ "Psibase-At-Least-Block": "120" }]);
    });

    // FAULT CAUGHT: an answer a little below the block is used as it is (the node's wait ran out, or it did not wait).
    it("ASKS AGAIN, at most three times more, while the answer is a little below the block; then uses what came", () => {
        const late = node([118, 119, 120, 121]);
        expect(readAtLeast(120, late.ask, (a) => a.block)).toEqual({ block: 120 });
        expect(late.sent.length).toBe(3);
        const never = node([119]);
        expect(readAtLeast(120, never.ask, (a) => a.block)).toEqual({ block: 119 });
        expect(never.sent.length).toBe(4);
        expect(never.sent.every((h) => h["Psibase-At-Least-Block"] === "120")).toBe(true);
    });

    // FAULT CAUGHT: every read is held to a block (each waits), or a node that stamps nothing, or one far behind, is asked without end.
    it("with no block is asked once, as ever; an answer with no stamp, or far below, is used at once", () => {
        const plain = node([50]);
        expect(readAtLeast(undefined, plain.ask, (a) => a.block)).toEqual({ block: 50 });
        expect(readAtLeast(0, plain.ask, (a) => a.block)).toEqual({ block: 50 });
        expect(plain.sent).toEqual([{}, {}]);
        const unstamped = node([0]);
        readAtLeast(120, unstamped.ask, (a) => a.block);
        expect(unstamped.sent.length).toBe(1);
        const far = node([20]);
        readAtLeast(120, far.ask, (a) => a.block);
        expect(far.sent.length).toBe(1);
    });
});
