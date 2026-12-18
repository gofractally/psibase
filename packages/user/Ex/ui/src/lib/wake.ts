// THE PAGE'S ONE KIND OF WAKE-UP: one call at a time a hook gave (an
// order's expiry, a notice's end). It reads nothing and repeats nothing: one
// call when the time has come, none before.
//
// A browser keeps a timer's delay in 32 bits: a delay over 2^31 - 1 ms (24.8
// days) FIRES AT ONCE. So a far time is waited for in pieces. Each piece is
// at most `LONGEST`; a piece that ends before the time sets the next piece
// and calls nothing.
import type { Time } from "../hooks";

/** The longest single wait, in milliseconds: 24 days, under the 2^31 - 1 a timer holds. */
export const LONGEST = 24 * 86_400_000;
/** How long after the time the call is made, in milliseconds: the time has then passed on the clock asked. */
export const AFTER = 200;

/**
 * Calls `call` ONCE, `AFTER` ms after `at` (seconds, on the clock `now` reads). Returns the stop.
 * A time already past is called after `AFTER` ms.
 */
export function wakeAt(at: Time, now: () => Time, call: () => void): () => void {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const set = () => {
        const left = Math.max(0, (at - now()) * 1000) + AFTER;
        // (a piece that ends before the time only sets the next one)
        timer = left > LONGEST ? setTimeout(set, LONGEST) : setTimeout(call, left);
    };
    set();
    return () => clearTimeout(timer);
}
