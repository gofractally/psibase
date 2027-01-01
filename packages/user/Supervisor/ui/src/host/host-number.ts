// THE NUMBER OF A HOST: what every page it serves reads as its `session` (host.ts `stateFor`; common-lib
// client-plugin.ts, SESSIONS), what the dock is told with everything a host says to it, and what a channel that
// shows a stored action is held to (host.ts `Channel.session`, `attach`).
import type { Channel, Payload } from "./host";

/**
 * A NEW HOST'S NUMBER, FROM THE BROWSER'S RANDOM SOURCE AND NOT FROM THE CLOCK. Whoever reads it asks only whether
 * two of them are the same host's (nothing orders them), and a ticket's number is one host's: two hosts made in one
 * millisecond (an account's and a role's, or one made again at once) share the clock's. A whole number a message
 * carries as it is (53 bits), and never 0, which a page reads as "no session yet".
 */
export const hostNumber = (): number => {
    const words = new Uint32Array(2);
    let number = 0;
    while (number === 0) {
        crypto.getRandomValues(words);
        number = (words[0] & 0x1fffff) * 2 ** 32 + words[1];
    }
    return number;
};

/** A host's number as a message says it: a whole number from 1 on that a number holds exactly. Undefined: anything else. */
export const hostNumberOf = (said: unknown): number | undefined => (typeof said === "number" && Number.isSafeInteger(said) && said > 0 ? said : undefined);

/** What a call is answered (in the code `session-ended`), and a channel told, where the host it was on is over for it. */
export const SESSION_ENDED = "the session ended";

/**
 * `channel` IS TOLD THAT ITS SESSION ENDED, by whoever finds that it is on no host any more and will be put on none:
 * stale, with nothing of any host in it (no account, no number).
 */
export const tellSessionEnded = (channel: Pick<Channel, "app" | "send">) =>
    channel.send({ kind: "state", state: { status: "stale", reason: SESSION_ENDED, user: "", service: channel.app, session: 0 } });

/** Whether `payload` is that state, whoever sent it: known by the words the teller writes (`SESSION_ENDED`). */
export const saysSessionEnded = (payload: Payload): boolean => payload.kind === "state" && payload.state.reason === SESSION_ENDED;
