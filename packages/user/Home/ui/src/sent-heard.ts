// THE SUPERVISOR'S FRAME SAYS THAT A TRANSACTION IS HANDED TO THE NETWORK (`TRANSACTION_SENT`; Supervisor
// ui/src/host/sent-word.ts, said at the one seam every push of that origin passes). What the dock reads of it.
//
// WHAT IS CHECKED: the message's type, and that it comes from the supervisor's own origin as the browser reports it
// (`event.origin`, which no sender can set). NOTHING OF THE SOURCE. A frame of the supervisor's posts the word only to
// its own top window, so a word that arrives is of a frame of this tab; it names no app and is not answered, so where
// that frame stands under the dock decides nothing. A page of an app cannot say it: its origin is its own.
//
// WHAT IS READ: `background`, which is so only for the literal `true`. The word holds no account, no app and
// nothing of the transaction, and nothing else of it is read.
//
// NOTHING IS ANSWERED, to anybody. What the dock draws for it is its own, by its own rule (sent-pulse.ts).
//
// The message's members are handed in, so that it is tested without a browser.

/** The word's type. The supervisor's frame writes the same text on its side (Supervisor ui/src/host/sent-word.ts). */
export const SENT_WORD = "TRANSACTION_SENT";

/** A message as a listener is handed it: the two members of a `MessageEvent` that are read. */
export type SentEvent = { data: unknown; origin: string };

/**
 * The word, heard: whether it is of a background send. Undefined: the message is not the word, or it is not from
 * `supervisor`, the supervisor's own origin.
 */
export const sentHeard = (event: SentEvent, supervisor: string): { background: boolean } | undefined => {
    const m = event.data as { type?: unknown; background?: unknown } | null;
    if (!m || typeof m !== "object" || m.type !== SENT_WORD || event.origin !== supervisor) return undefined;
    return { background: m.background === true };
};

/**
 * The dock's listener for it, whole: the word, heard, is handed to the pulse, which decides by its own rule whether
 * anything is drawn; any other message is nothing. (`supervisor` is asked at each message: the origin is the page's
 * own to say.)
 */
export const sentListener =
    (supervisor: () => string, pulse: { sent(background: boolean): void }) =>
    (event: SentEvent): void => {
        const heard = sentHeard(event, supervisor());
        if (heard) pulse.sent(heard.background);
    };
