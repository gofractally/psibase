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

// (THE RULE ITSELF, `judge` and `askAgain` with their numbers, is common-lib's floor.ts: a page's own reads keep it
// too, read-floor.ts. One rule, in one place.)
import { NEAR_BLOCKS } from "../../../../CommonApi/common/packages/common-lib/src/floor";

export { AT_LEAST_BLOCK, WAITED, NEAR_BLOCKS, ASK_AGAIN, BLOCK_STAMP, blockNumber, judge, askAgain, type Verdict } from "../../../../CommonApi/common/packages/common-lib/src/floor";

/** At most one "read again" is told to the plugins in this long: two nodes far apart answering in turn must not make a loop of it. */
export const REREAD_EVERY_MS = 10_000;

/**
 * What a plugin's own `at_least` adds to the floor the host holds. A
 * plugin's number beyond what the node can be waited for (more than
 * `NEAR_BLOCKS` above its answer) is not the host's knowledge of the chain:
 * it is not asked for again and drops nothing.
 */
export const wanted = (held: number, explicit: number, stamp: number): number =>
    explicit > held && stamp > 0 && explicit - stamp > NEAR_BLOCKS ? held : Math.max(held, explicit);
