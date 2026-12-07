// THE FLOOR OF A PAGE VIEW, AND WHAT AN ANSWER BELOW IT IS
// (gofractally/psibase#2425).
//
// A query says the block it wants to be answered at or after (the request
// header `Psibase-At-Least-Block: N`). A node that honours it waits for N,
// for a bounded time, and answers with whatever it then has; a node that
// does not know the header answers at once. Either way the answer says its
// real block (`Psibase-Block`), and what to do with one below N is decided
// HERE, by one function. The header is a request to wait and never a
// condition: nothing in this file can leave a page unable to load. The
// worst case is one read that takes about a block interval longer.
//
// THE FLOOR is the N the host sends: the highest block a page view has
// been shown something of. It rises with
//   1. the block of every UI event the host delivers while the page is open;
//   2. the block the user's own transaction is in;
//   3. the stamp of every answer already used for the page (a read never
//      goes back to an older block).
// It belongs to the PAGE VIEW (host.ts keeps one per attached page), not to
// the host, which in a shared worker outlives a page: a new page view starts
// with no floor and takes the node's head from its first answer.
//
// AN ANSWER BELOW THE FLOOR (`judge`):
//   - at or above it, or with no stamp at all (a node without the headers):
//     used;
//   - short by `NEAR_BLOCKS` or fewer (the node's wait ran out, or it did
//     not wait): what is held is kept and the node is asked again, a bounded
//     number of times (`askAgain`); then the answer is used as it is and the
//     floor comes DOWN to it, so that the next read does not wait again;
//   - short by more (the chain the page knew is gone, or another node
//     answered): the floor is DROPPED, the answer is used, and the plugins
//     are told that what they hold is to be read again.
// The floor is also dropped on the event socket's reset notice and when the
// chain's id is seen to be another.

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

/** At most one "read again" is told to the plugins in this long: two nodes far apart answering in turn must not make a loop of it. */
export const REREAD_EVERY_MS = 10_000;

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

/**
 * What a plugin's own `at_least` adds to the floor the host holds. A
 * plugin's number beyond what the node can be waited for (more than
 * `NEAR_BLOCKS` above its answer) is not the host's knowledge of the chain:
 * it is not asked for again and drops nothing.
 */
export const wanted = (held: number, explicit: number, stamp: number): number =>
    explicit > held && stamp > 0 && explicit - stamp > NEAR_BLOCKS ? held : Math.max(held, explicit);
