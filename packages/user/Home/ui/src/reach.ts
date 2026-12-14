/**
 * THE NETWORK DID NOT SAY WHO IS SIGNED IN (the node could not be asked: common-lib account.ts answers `undefined`
 * and concludes nothing). The dock concludes nothing either: it never falls to the visitor's page on no answer. It
 * asks again, each time after a longer wait, and once a few seconds have gone by without an answer it says one calm
 * line in its own page; the line goes when the answer comes.
 */

/** How long the dock waits for the first answer before it says anything. */
export const SAY_AFTER_MS = 4000;
/** The longest wait between two askings. */
export const LONGEST_WAIT_MS = 30000;
/** The wait before asking again, after `tries` askings went unanswered since the first: 2 s, 4 s, 8 s, … up to the longest. */
export const nextWait = (tries: number): number => Math.min(LONGEST_WAIT_MS, 2000 * 2 ** Math.max(0, tries));
/** The dock's line while the network does not answer. */
export const unreachedWords = (network: string): string => `Can't reach ${network}. Trying again…`;

export interface Timer {
    set(fn: () => void, ms: number): unknown;
    clear(handle: unknown): void;
}
const clock: Timer = { set: (fn, ms) => setTimeout(fn, ms), clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>) };

/**
 * Asks until there is an answer. `first`: the asking already on its way; `again`: asks anew. An answer of
 * `undefined` is no answer. `late(true)` once SAY_AFTER_MS have gone by with none, `late(false)` when it comes;
 * then `answer(it, retried)`, once (`retried`: it took more than the first asking).
 */
export const askUntilAnswered = <A>(
    ask: { first: Promise<A | undefined>; again: () => Promise<A | undefined> },
    on: { answer: (answer: A, retried: boolean) => void; late: (is: boolean) => void },
    timer: Timer = clock,
): void => {
    let done = false;
    let said = false;
    const saying = timer.set(() => {
        if (done) return;
        said = true;
        on.late(true);
    }, SAY_AFTER_MS);
    const take = (tries: number) => (answer: A | undefined) => {
        if (done) return;
        if (answer === undefined) return void timer.set(() => void ask.again().then(take(tries + 1), () => take(tries + 1)(undefined)), nextWait(tries));
        done = true;
        timer.clear(saying);
        if (said) on.late(false);
        on.answer(answer, tries > 0);
    };
    void ask.first.then(take(0), () => take(0)(undefined));
};
