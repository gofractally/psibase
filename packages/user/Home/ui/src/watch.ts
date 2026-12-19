// WHAT A WATCH IS USED WITH (hooks.ts `Watch`): the small things the dock's own code needs of one where it wants a
// single answer, reads the answer its own way, or has the answer already. Nothing here asks anything, and nothing
// runs on a clock.
import type { Watch } from "./hooks";

/** Why a read of one moment fails where what it asked for changed under it (another account, another session) before it was answered. */
export const NO_LONGER_ASKED = "what was asked for changed before it was answered";

/**
 * THE FIRST ANSWER OF A WATCH, for a read made at the moment of an action: the watch is opened, the first thing it
 * hands is the promise's, and it is stopped. Where it could not be read the promise fails with the reason, in the
 * hooks' own words (so that whoever asks can tell one reason from another, as before). WHERE THE WATCH SAYS THAT IT
 * HOLDS NO LONGER before it has answered (the account changed under the question) the promise fails too: the answer
 * that follows is another moment's, and is not taken for this one's.
 */
export const asked = <T>(watch: Watch<T>): Promise<T> =>
    new Promise<T>((resolve, reject) => {
        let over = false;
        /** Whether the call that opened the watch has returned: only then is there a stop to call. */
        let opened = false;
        const stop = watch((now) => {
            if (over) return;
            over = true;
            if (opened) stop();
            if (now.error) reject(new Error(now.error.reason));
            else if (now.data === undefined) reject(new Error(NO_LONGER_ASKED));
            else resolve(now.data);
        });
        opened = true;
        // (It answered inside the call that opened it: stopped now that there is a stop.)
        if (over) stop();
    });

/** A watch seen through `read`: each answer is handed on as `read` makes of it; a failure, and "on its way", as they came. */
export const mapped =
    <T, U>(watch: Watch<T>, read: (data: T) => U): Watch<U> =>
    (onItem) =>
        watch((now) => onItem({ pending: now.pending, followed: now.followed, ...(now.data === undefined ? {} : { data: read(now.data) }), ...(now.error ? { error: now.error } : {}) }));

/** A watch of what is known without asking: that one answer, at once, and nothing after. */
export const known =
    <T>(data: T): Watch<T> =>
    (onItem) => {
        onItem({ pending: false, followed: false, data });
        return () => undefined;
    };
