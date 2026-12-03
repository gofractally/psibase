// A PUSH THAT SAYS WHICH BLOCK IT MUST BE TRIED AT OR AFTER (`?after=N`,
// gofractally/psibase#2368), as the browser host uses it.
//
// A receipt names the block its transaction is IN while that block is still
// being produced, and the node tries the next transaction against its last
// HEAD: a transaction that depends on the one before, sent at once, is
// refused for a state that does not have it yet. The host's own answer is
// to wait until it has seen the node's head at the session's floor
// (host.ts `reachedFloor`). The node's is better: a push that says
// `after=<floor>` is HELD, untried, until the node's head is at that block,
// and tried then. So the host sends at once and the node does the waiting,
// to the moment.
//
// The node holds within bounds, and says so in words when it does not
// (RTransact.cpp, every such text begins "Not tried:" and NOTHING of the
// transaction was looked at):
//   409  more than 2 blocks above its head, or its head did not get there
//        in 3 s, or it did not get to it in time
//   401  the push carried no account's session
//   413  the transaction is over 64 KiB (held ones only)
//   429  it already holds 4 of this account's
//   503  it holds as much as it holds at all
// What the host does with each is `notTried` below. A held slot is a
// convenience, never a requirement: without one the host waits itself.
//
// WHO SAYS `after`: the host, from its own floor (the block of the session's
// last applied transaction, the node's own word). Never a plugin: it is not
// in a plugin's request, the broker carries none, and an address that
// already says one is refused at the door (supervisor.ts `checkOutgoing`).
import { failure } from "./failure";

/** How every answer of the node to a push it did not try begins (RTransact.cpp `notTried...`). */
export const NOT_TRIED = "Not tried:";
/**
 * The kind of the failure that says: the node would not HOLD this push (and
 * did not try it), so the host waits for the floor itself and sends it then.
 * It is said by the frame that signs to the host and by nobody else; it
 * never reaches a plugin.
 */
export const NOT_HELD = "not-held";

/** A block number a push may name: 1 to 2^32 - 1. Anything else: 0 (no `after`). */
export const afterBlock = (value: unknown): number =>
    typeof value === "number" && Number.isSafeInteger(value) && value > 0 && value <= 0xffff_ffff ? value : 0;

/**
 * What the node answered a push that said `after`, if it is one of its
 * "Not tried" answers: the status and the node's words. Undefined: it is
 * any other answer (the transaction was tried, or the answer is not about
 * holding), which goes the way every push's answer goes.
 */
export const notTriedAnswer = (status: number, body: Uint8Array | string | null | undefined): { status: number; text: string } | undefined => {
    if (status === 200 || body === null || body === undefined) return undefined;
    let text: string;
    try {
        text = typeof body === "string" ? body : new TextDecoder().decode(body);
    } catch {
        return undefined;
    }
    return text.startsWith(NOT_TRIED) ? { status, text: text.slice(0, 400).trim() } : undefined;
};

/**
 * The failure a "Not tried" answer becomes, as text with a kind.
 *   409: the transaction was NOT tried and is NOT sent again: said in words.
 *   any other (401, 413, 429, 503): the node did not hold it; the host waits
 *   for the floor itself and sends it then (`NOT_HELD`).
 */
export const notTried = (answer: { status: number; text: string }): string =>
    answer.status === 409
        ? failure("host", `the node did not try this transaction: nothing was applied, and it was not sent again. The node said: ${answer.text}`)
        : failure(NOT_HELD, `${answer.status}: ${answer.text}`);

/** Whether a failure says the node would not hold the push (and did not try it). */
export const notHeld = (e: unknown): boolean => String((e as Error)?.message ?? e).startsWith(`${NOT_HELD}: `);
