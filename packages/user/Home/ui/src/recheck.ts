// THE STACK IN USE IS CONFIRMED AGAIN BY THE SUPERVISOR'S FRAME: when the members of an account on it changed (an
// event of its auth service's plugin), and before each send in a role goes on. This file keeps WHICH ASKING IS UNDER
// WAY, and takes a send from its re-check on (`sendAfterRecheck`). The asking itself, and what the page draws after
// it, are main.ts's (`sayRole`), handed here as `RecheckAt`.
//
// AN ASKING THAT FAILED IS OVER, AS ONE THAT ENDED WELL IS. (The frame's "no" and "it could not be read" are answers:
// those end well, main.ts `sayRole`. A failure is what nobody wrote a road for: something in the asking, or in what
// the page does after it, threw.) Then:
//   - IT IS NOT KEPT as the asking under way. Kept, whatever waited on the asking under way was answered with that
//     one failure, for as long as the page lived;
//   - whoever waited on it is told that it failed, and A SEND THAT WAITED ON IT IS ENDED, IN WORDS
//     (`sendAfterRecheck`). The supervisor's frame holds its page's call until it is told the end (ten minutes at the
//     most): a send that was told none left the person's page waiting that long, for a reason nobody gave;
//   - where it left the stack in use NOT CONFIRMED, with nothing set to ask again, the stack is asked again by itself
//     (`later`). Until it is confirmed nothing an app sends goes out, and each send is told so.

/** What a send is ended with where its re-check failed. Nothing was signed, and nothing was handed on. */
export const NOT_CONFIRMED = "The account you act as could not be confirmed: nothing was sent, try again";

/** The page's own state, as an asking needs it. */
export type RecheckAt = {
    /** Somebody is signed in and acts as an account they entered. */
    inRole(): boolean;
    /** The frame has answered for the stack as it is now. */
    confirmed(): boolean;
    /** The stack could not be read at the last asking, and waits to be asked again. */
    unread(): boolean;
    /**
     * AN ASKING BEGINS. The page notes what it must know afterwards (who is signed in, the stack, the app in front)
     * and gives `ask`, the asking itself, and `after`, what it does once that has ended well. Undefined: nobody is
     * signed in, and nothing is asked.
     */
    begin(atLeast?: number): { ask(): Promise<void>; after(): void } | undefined;
    /** An asking failed and left the stack in use not confirmed: it is to be asked again by itself, after a wait. */
    later(atLeast?: number): void;
    /** An asking failed: said where a developer reads it. */
    failed(why: unknown): void;
};

/** The askings of one page: at most one is under way. */
export const rechecker = (at: RecheckAt) => {
    /** The asking under way. */
    let under: Promise<void> | undefined;
    /** THE ASKING ITSELF (`recheck`; and the asking again of a stack that could not be read). Fails where the asking, or what the page does after it, did. */
    const now = (atLeast?: number): Promise<void> => {
        const one = at.begin(atLeast);
        if (!one) return Promise.resolve();
        const over = () => {
            if (under === mine) under = undefined;
        };
        // (Asked as this is called, as ever; one that throws as it is made has failed as one that fails later has.)
        const mine: Promise<void> = new Promise<void>((asked) => asked(one.ask()))
            // HOWEVER IT ENDED it is no longer the asking under way: before the page does anything more.
            .finally(over)
            .then(() => one.after())
            .catch((why: unknown) => {
                at.failed(why);
                if (at.inRole() && !at.confirmed() && !under) at.later(atLeast);
                throw why;
            });
        return (under = mine);
    };
    /** With no asking to wait for: is one made? */
    const decide = (atLeast?: number): Promise<void> => {
        // (The stack waits to be asked again because it could not be read, and an event now asks: asked at once, at the event's block.)
        if (at.inRole() && !at.confirmed() && at.unread() && atLeast !== undefined) return now(atLeast);
        if (!at.inRole() || !at.confirmed()) return under ?? Promise.resolve();
        return now(atLeast);
    };
    /**
     * THE STACK IN USE IS CONFIRMED AGAIN (members changed: `atLeast`, the block the event is of; or a send is about
     * to go out). Resolves when the frame has answered; fails where the asking it waited on failed.
     */
    const recheck = (atLeast?: number): Promise<void> => {
        if (!under || atLeast === undefined) return decide(atLeast);
        // (A confirmation that is under way may have read before the event that now asks: this one follows it,
        // HOWEVER IT ENDED, and a newer one that began meanwhile; then it is asked for.)
        const waited = under;
        const next = () => (under && under !== waited ? recheck(atLeast) : decide(atLeast));
        return waited.then(next, next);
    };
    return { recheck, now };
};

/**
 * A SEND IN A ROLE, FROM ITS RE-CHECK ON (main.ts, the listener of `ROLES_SUBMIT`). The supervisor's frame has been
 * told that a role is in use, and holds its page's call until it is told the end. `recheck`: the stack confirmed
 * again; `stopped`: after it, the words the send is stopped with (roles-core.ts `sendAfterConfirm`), or null: it goes
 * on; `go`: it is handed on, and whoever takes it says the end; `back`: the way to answer the frame.
 *
 * THE RE-CHECK FAILED: THE SEND IS OVER. Nothing was handed on, and the frame is told the end, in words.
 */
export const sendAfterRecheck = async (at: { recheck(): Promise<void>; stopped(): string | null; go(): void; back(more: object): void }): Promise<void> => {
    const end = (words: string) => at.back({ role: true, done: true, ok: false, words });
    let stopped: string | null;
    try {
        await at.recheck();
        stopped = at.stopped();
    } catch {
        return end(NOT_CONFIRMED);
    }
    if (stopped) return end(stopped);
    at.go();
};
