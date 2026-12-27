// HOW A PRESS THAT DID NOT DO ITS WORK IS SAID. What comes back is a text. Where the plugin library names what
// kind of failure it is, the text begins with that kind (`kind: text`; rust/psibase_client_plugin, `kind` and
// `failure_parts`, which this reads as that does). THE PAGE NEVER WRITES SUCH A TEXT AS IT CAME: it is written for
// a log, with ids, accounts and amounts in it. Two kinds only are sentences written for a person, and are said as
// they are (through the page's own table of the exchange's refusals, `view.ts`): what the chain refused, in the
// service's words (`chain`), and what a plugin said in its own (`plugin`: every text that names no kind).
// Every other kind has its own few words here, fixed. The text as it came is kept beside them (`raw`) for one
// place: the "Details" of the status, closed until it is pressed.

/** The kinds the library names (its `kind::ALL`), and `plugin` for a text that names none. */
export const KINDS = [
    "declined", "chain", "unknown-outcome", "instance-ended", "not-signed-in", "host", "needs-user", "no-place", "lost", "too-slow", "reset",
    "refused", "key-replaced", "out-of-fuel", "not-allowed", "vault-locked", "vault-apart", "other-passkey",
] as const; // prettier-ignore
export type Kind = (typeof KINDS)[number] | "plugin";

/** What the library says where no answer came in time: the outcome is not known. */
const TIMEOUT = "timed out";

/** The kind of a failure's text, and the text without it. (A wallet's "no" comes from the exchange's plugin as the bare word.) */
export function kindOf(refused: string): { kind: Kind; text: string } {
    if (refused === TIMEOUT) return { kind: "unknown-outcome", text: refused };
    if (refused === "declined") return { kind: "declined", text: "" };
    const at = refused.indexOf(": "), kind = at < 0 ? undefined : KINDS.find((k) => k === refused.slice(0, at)); // prettier-ignore
    return kind ? { kind, text: refused.slice(at + 2) } : { kind: "plugin", text: refused };
}

import type { PoolEntry, Quote, Undecided } from "../hooks";

/**
 * THE ONE NAME, ON THE WHOLE PAGE, OF THE PLACE WHERE THE PERSON CHANGES WHAT THIS APP MAY DO (the host's settings,
 * under Apps): its questions blocked or allowed, and what it sends without asking. Plain words wherever they stand: the
 * page has no address of the host's to open.
 */
export const SETTINGS_APPS = "Settings › Apps";

/**
 * HOW THE WALLET'S QUESTION ENDED WITHOUT AN ANSWER, where Home says it (`hooks.ts`, a receipt's `undecided`): the
 * person closed it; another question was up; the person has blocked this app's questions (which the host's settings,
 * under Apps, undo); it could not be shown.
 */
const UNDECIDED: Record<Undecided, string> = {
    closed: "Not approved",
    busy: "The wallet was asking something else. Try again",
    blocked: `Blocked. Allow it in ${SETTINGS_APPS}`,
    "cannot-show": "The wallet's question could not be shown",
};
/** The words for a question that ended undecided. How it ended not said: one plain line, and nothing of the text that came. */
export const undecidedWords = (how?: Undecided | null): string => (how && UNDECIDED[how]) || "The wallet's question was not answered";

/** The fixed words of every kind whose text is not a person's sentence, and is not the wallet's question. */
const FIXED: Record<Exclude<Kind, "plugin" | "chain" | "needs-user">, string> = {
    declined: "Declined",
    "unknown-outcome": "No answer came. Check before trying again",
    "instance-ended": "Interrupted. Try again",
    "not-signed-in": "Sign in",
    host: "Could not be sent",
    "no-place": "The network is busy",
    lost: "Connection lost",
    "too-slow": "Connection too slow",
    reset: "Out of date. Try again",
    refused: "Not available now",
    "key-replaced": "Sign in again",
    "out-of-fuel": "Out of fuel",
    "not-allowed": "Not allowed",
    "vault-locked": "Locked. Unlock with your passkey",
    "vault-apart": "Not available on this page",
    "other-passkey": "Another passkey is needed",
};

/**
 * What the page says of a failure. `text`: its words. `calm`: nothing went wrong, the person (or nobody) said no:
 * said as a reason is, not as an error. `raw`: the text as it came, for "Details" alone; null: there is no more to
 * it than the words.
 */
export type Said = { text: string; calm: boolean; raw: string | null };

/** `sentence`: how a person's sentence (the service's, a plugin's) is said: the page's table of the exchange's refusals. */
export function failureSaid(refused: string, how: Undecided | null | undefined, sentence: (text: string) => string): Said {
    const { kind, text } = kindOf(refused);
    if (kind === "plugin" || kind === "chain") return { text: sentence(text), calm: false, raw: null };
    if (kind === "needs-user") return { text: undecidedWords(how), calm: true, raw: refused };
    return { text: FIXED[kind], calm: kind === "declined", raw: text ? refused : null };
}
/**
 * A READING THAT COULD NOT BE HAD (what an order would do, `Quote.unread`): said as a press that failed is, by the
 * kind of what failed the read, where it names one of the kinds that have their own few words. NOBODY PRESSED, AND
 * NOTHING WAS SENT: what names no kind, a kind whose text is a sentence for a press (`chain`, the wallet's question
 * and its no) and a kind whose words speak of what a press sent (`host`: "Could not be sent"; `unknown-outcome`:
 * "Check before trying again") say only that the reading is not to be had.
 * NEVER THE TEXT AS IT CAME, which is the words of a query's failure: that is behind "Details", as a press's is.
 */
export const NOT_READ = "not read";
const OF_A_PRESS: readonly Kind[] = ["declined", "host", "unknown-outcome"];
export function unreadSaid(why: string): Said {
    const { kind } = kindOf(why);
    const own = kind !== "plugin" && kind !== "chain" && kind !== "needs-user" && !OF_A_PRESS.includes(kind);
    return { text: own ? FIXED[kind] : "Not available now", calm: false, raw: why || null };
}
/** What an order would do, where that could not be read: every figure nought, the refusal that says so, and what failed the read as it came. */
export const unreadQuote = (why: string): Quote => ({ base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: 0n, minimum: 0n, least_take: 0n, reach: null, refused: NOT_READ, unread: why, surcharge: 0n, refusal: null, margin: null });
/** What entering a pool would do, where that could not be read: every figure nought, the refusal that says so, and what failed the read as it came. */
export const unreadEntry = (why: string): PoolEntry => {
    const none = { base: 0n, quote: 0n }, one = { quote: 1n, base: 1n }; // prettier-ignore
    return { shares: 0n, sold: none, bought: none, fee: 0n, paid_in: none, returned: none, price_before: one, price_after: one, levels: 0, whole: false, refused: NOT_READ, unread: why };
};
/** A press that broke off in the page itself (no receipt came): no text of it is shown but behind "Details". */
export const brokeOff = (error: unknown): Said => ({ text: "Something went wrong", calm: false, raw: error instanceof Error ? error.message : String(error) });
