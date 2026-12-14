// THE BLOCK A READ IS ASKED AT OR AFTER, AND WHAT AN ANSWER BELOW IT IS: the one rule (gofractally/psibase#2425),
// for the Supervisor's host (its floor.ts says the whole of it, and keeps what is the host's alone) and for a page's
// own reads (read-floor.ts). A query says the block it wants (`Psibase-At-Least-Block: N`); a node that honours it
// waits for N for a bounded time; the answer says its real block (`Psibase-Block`), and `judge` says what one below
// N is. The header is a request to wait and never a condition.
// (The file alone, with no import: it is loaded where there is no page.)

/** The reply header: the block the node answered as of. */
export const BLOCK_STAMP = "Psibase-Block";
/** The request header: the block the answer should be of, or later (decimal). The node's contract; do not rename. */
export const AT_LEAST_BLOCK = "Psibase-At-Least-Block";
/** The reply header of an answer the node parked: for how many milliseconds. */
export const WAITED = "Psibase-Waited";

/**
 * How far below the floor an answer may be and still be "the node is a
 * moment behind": the same 3 blocks beyond which the node does not wait for
 * a block (gofractally/psibase#2425, "Too far").
 */
export const NEAR_BLOCKS = 3;

/**
 * Asking again after an answer that was short. In all about one block
 * interval of the client's own waiting, never a loop without end:
 *   - `times`, `ms`: an answer the node did NOT wait for (it does not know
 *     the header, there is no session, or its list is full): up to 3 more
 *     asks, 350 ms apart;
 *   - `afterWait`: an answer the node parked and gave when its own wait (a
 *     block interval and 500 ms) ran out: 1 more ask, at once: the node's
 *     wait is the pause.
 */
export const ASK_AGAIN = { times: 3, ms: 350, afterWait: 1 };

/** A block number is a u32; anything else is no block. */
export const blockNumber = (n: unknown): number => (typeof n === "number" && Number.isSafeInteger(n) && n > 0 && n <= 0xffff_ffff ? n : 0);

export type Verdict =
    /** At the floor or above, or the node said no block: the answer is used. */
    | "use"
    /** A little below: what is held is kept, and the node is asked again (bounded). */
    | "again"
    /** Far below: the floor is dropped, the answer is used, state is read again. */
    | "far";

/** What an answer stamped `stamp` (0: no stamp) is to a floor of `floor` (0: none). */
export const judge = (floor: number, stamp: number): Verdict => {
    if (!floor || !stamp || stamp >= floor) return "use";
    return floor - stamp <= NEAR_BLOCKS ? "again" : "far";
};

/**
 * Whether an answer that was short is asked for once more, and after how
 * long: `asked` is how often it was asked again already, `waited` whether
 * the node parked the last one. Undefined: no more; the answer is used.
 */
export const askAgain = (asked: number, waited: boolean): number | undefined => {
    if (waited) return asked < ASK_AGAIN.afterWait ? 0 : undefined;
    return asked < ASK_AGAIN.times ? ASK_AGAIN.ms : undefined;
};
