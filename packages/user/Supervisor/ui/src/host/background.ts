// SENDING IN THE BACKGROUND: the numbers and the one test of words that the
// host (host.ts), the check (consent.ts), the store (background-store.ts) and
// the dock's actions (background-dock.ts) share. ../../../BACKGROUND-SEND.md
// is the rule. This file imports nothing.

/** The most characters of the reason an app gives when it asks (`background_ask`). The same number as `psibase_client_plugin::host::BACKGROUND_REASON_MAX`. */
export const REASON_MAX = 160;
/** The most characters of the words a background transaction is sent under (`submit_under`'s `permission`). The same number as `psibase_client_plugin::host::BACKGROUND_WORDS_MAX`. */
export const WORDS_MAX = 120;
/** The longest wait one timer of a browser takes (2^31 - 1 ms, about 24.8 days): a later time is waited for in steps. */
export const TIMER_MAX_MS = 2 ** 31 - 1;
/** The latest time a wake is taken for, in seconds since 1970 (the year 2286): a number beyond it is not a time. */
export const WAKE_LATEST_S = 9_999_999_999;

/**
 * How a transaction NO PAGE ASKED FOR is refused when it is not sent in the background either: in the words it was
 * always refused in (host.ts `pageThatAsked`, the same text: host-background.test.ts holds them together), and then
 * WHICH CONDITION FAILED. One kind, `host`, whoever found the condition (the host, the check, the frame that signs):
 * a refusal that came with `host: ` is said without it.
 */
export const notInBackground = (why: string) => `host: no page asked for this transaction: ${why.replace(/^host: /, "")}`;

/** THE SETTING'S NAME, wherever a person reads it: the switch an app asks for, and the one Home's settings show (Home says the same: its `BACKGROUND_NAME`). */
export const SETTING_NAME = "Background transactions";

/** How it is said that the switch is not on: by the check where a transaction is signed (consent.ts) and by the host before it (host.ts), in the same words. */
export const switchOff = (app: string, user: string) => `"${SETTING_NAME}" is not switched on for ${app} as ${user} on this device`;

/**
 * How it is said that THE PERSON COULD NOT BE TOLD (../../../BACKGROUND-SEND.md, condition 14): every transaction sent
 * in the background is told to the person in Home when the network has answered, so one is signed only through a page
 * of the app THAT HOME CARRIES, on whose channel Home's top page is told. A page of the app at its own address has no
 * Home above it. Said by the host (host.ts), by the check (consent.ts) and by the frame that signs (frame.ts), in the
 * same words.
 */
export const notTold = (app: string) => `no page of ${app} is open in Home, where the person is told of each transaction sent in the background`;

/**
 * WHAT BECAME OF A BACKGROUND TRANSACTION THAT THIS HOST HANDED ON TO BE SIGNED AND DID NOT HEAR APPLIED, for the
 * telling (host.ts `toldOf`): whether it LEFT THIS BROWSER. `failed` is what the signing side rejected with.
 *   - it carries the mark `sent` (failure.ts `wasSent`): the key store's side saw the signed transaction leave for
 *     the node (supervisor.ts `hostSubmit`: a push passed its door) and it was not applied: the network refused it,
 *     the node could not be reached, or its answer could not be read;
 *   - its text is `unknown-outcome: `: whoever was signing it went away (remote.ts): it may have been sent, and no
 *     answer will come.
 * True for these: the person is told it was not applied. False for everything else, which is A REFUSAL WHERE IT IS
 * SIGNED, BEFORE ANYTHING WAS SENT (the check made again, the session, the vault, a plugin that failed while the
 * transaction was made: that one says `chain: ` too, and nothing left): nothing was done, and nothing is told.
 * THE TEXT OF A FAILURE DOES NOT SAY WHICH: only the mark does.
 */
export const leftThisBrowser = (failed: unknown): boolean => {
    // (The mark, read as failure.ts `wasSent` reads it: this file imports nothing.)
    if (typeof failed === "object" && failed !== null && (failed as { sent?: unknown }).sent === true) return true;
    return /^unknown-outcome: /.test(String((failed as { message?: unknown } | null)?.message ?? failed));
};

/**
 * How it is said that a background transaction would BUY FUEL (the broker put a fuel prefix on it): by the host before
 * anything is prepared (host.ts) and by the check (consent.ts), in the same words. The switch allows the app's own
 * actions; a refill is paid with the person's tokens, and nothing buys one while nobody is there. It runs on the fuel
 * the account has, until an app has a fuel budget of its own (gofractally/psibase#2531).
 */
export const NEEDS_FUEL = "it needs fuel: a refill is not bought in the background";

/** What plain words have none of: the control characters, the line separators, and the marks that turn the direction of text around (first and last code point of each run). */
const NOT_PLAIN: readonly (readonly [number, number])[] = [
    [0x00, 0x1f],
    [0x7f, 0x9f],
    [0x200e, 0x200f],
    [0x2028, 0x202e],
    [0x2066, 0x2069],
];
const plain = (text: string) =>
    ![...text].some((character) => {
        const point = character.codePointAt(0)!;
        return NOT_PLAIN.some(([first, last]) => point >= first && point <= last);
    });

/**
 * Why `text` is not PLAIN WORDS of 1 to `most` characters; undefined: it is. Plain: one line, with something
 * to read in it, no control character and none that turns the direction of the text around. What passes is
 * shown as text, never as markup; what does not is refused whole, never cut.
 */
export const wordsFault = (text: unknown, most: number): string | undefined => {
    if (typeof text !== "string" || text.trim() === "") return "no words";
    if ([...text].length > most) return `more than ${most} characters`;
    if (!plain(text)) return "not plain text (one line, no control characters)";
    return undefined;
};
