// A READ THAT MUST NOT BE OLDER THAN AN EVENT (./floor.ts; gofractally/psibase#2425).
//
// The node sends an event when its transaction runs; what a query answers changes when the block is done. A read made
// BECAUSE of an event (the dock confirms a role again when an auth service says its members changed) therefore says
// the block it must be of or after, the block the event was passed on at: the node waits for that block, for a
// bounded time, and stamps its answer. An answer a little below is asked for again, a bounded number of times, at
// once (the node's own wait is the pause); then what came is used. No block: asked as ever, once.
import { AT_LEAST_BLOCK, ASK_AGAIN, blockNumber, judge } from "./floor";

/** The reply header: the block an answer is of. */
export const BLOCK_STAMP = "Psibase-Block";

/**
 * `ask` with the header that names `atLeast`, again while the answer is a little short of it (`stampOf`: the block
 * the answer says it is of; 0: none said). The last answer is what is used.
 */
export const readAtLeast = <R>(atLeast: number | undefined, ask: (headers: Record<string, string>) => R, stampOf: (answer: R) => number): R => {
    const floor = blockNumber(atLeast);
    if (!floor) return ask({});
    const headers = { [AT_LEAST_BLOCK]: String(floor) };
    let answer = ask(headers);
    for (let again = 0; again < ASK_AGAIN.times && judge(floor, blockNumber(stampOf(answer))) === "again"; again++) answer = ask(headers);
    return answer;
};
