import { describe, expect, it } from "vitest";

import { oneAtATime } from "./one-at-a-time";

/** A chain that answers a send only when the test says so. */
const setup = (late: (n: number) => boolean = () => false) => {
    const sent: number[] = [];
    const dropped: [number, string][] = [];
    const answers: (() => void)[] = [];
    let flying = 0;
    let most = 0;
    const line = oneAtATime<number>({
        send: (n) =>
            new Promise<void>((answered) => {
                sent.push(n);
                flying += 1;
                most = Math.max(most, flying);
                answers.push(() => {
                    flying -= 1;
                    answered();
                });
            }),
        late,
        dropped: (n, why) => void dropped.push([n, why]),
    });
    /** The chain answers the proof that is on its way; the turn that follows is taken before this resolves. */
    const answer = async () => {
        answers.shift()!();
        await new Promise((turned) => setTimeout(turned, 0));
    };
    return { line, sent, dropped, answer, most: () => most };
};

describe("proofs are sent one at a time, and no line forms", () => {
    // FAULT: every proof sent as it is found (what the page did): they queue behind each other in the browser's
    // sending, and the later ones reach the chain past the freshness limit and are refused.
    it("while one is on its way, the proofs found meanwhile are not sent; when the chain answers, only the newest of them is", async () => {
        const { line, sent, dropped, answer, most } = setup();
        line.found(1);
        line.found(2);
        line.found(3);
        line.found(4);
        expect(sent).toEqual([1]);
        expect(dropped).toEqual([
            [2, "replaced"],
            [3, "replaced"],
        ]);
        await answer();
        expect(sent).toEqual([1, 4]);
        await answer();
        expect(sent).toEqual([1, 4]);
        expect(most()).toBe(1);
        // Nothing waits any more: the next one found is sent at once.
        line.found(5);
        expect(sent).toEqual([1, 4, 5]);
    });

    // FAULT: a proof kept waiting so long that its block is old is sent all the same, and the person is shown the
    // chain's refusal for something the page chose to send late.
    it("a proof that is late when its turn comes is let go, not sent, and the turn passes on", async () => {
        let now = 0;
        const { line, sent, dropped, answer } = setup((n) => now - n > 10);
        line.found(1);
        line.found(2);
        now = 20;
        await answer();
        expect(sent).toEqual([1]);
        expect(dropped).toEqual([[2, "late"]]);
        // And one found late with nothing on its way is let go at once.
        line.found(3);
        expect(sent).toEqual([1]);
        expect(dropped).toEqual([
            [2, "late"],
            [3, "late"],
        ]);
        line.found(15);
        expect(sent).toEqual([1, 15]);
    });

    // FAULT: a send that fails leaves the line closed for good: nothing is ever sent again.
    it("a send that fails gives the turn on like one that succeeds", async () => {
        const sent: number[] = [];
        const line = oneAtATime<number>({
            send: async (n) => {
                sent.push(n);
                if (n === 1) throw new Error("refused");
            },
            late: () => false,
            dropped: () => undefined,
        });
        line.found(1);
        line.found(2);
        await new Promise((turned) => setTimeout(turned, 0));
        expect(sent).toEqual([1, 2]);
    });

    it("cleared, the proof that waited is not sent", async () => {
        const { line, sent, dropped, answer } = setup();
        line.found(1);
        line.found(2);
        line.clear();
        await answer();
        expect(sent).toEqual([1]);
        expect(dropped).toEqual([]);
    });
});
