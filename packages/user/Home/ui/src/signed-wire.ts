// HOME · THE RECORD OF WHAT THIS BROWSER SENT, WHAT THE SUPERVISOR'S FRAME SAYS OF IT, HELD TO ITS SHAPE (Supervisor
// SIGNED-LOG.md, "For Home"). The frame's messages are read here and nowhere else: the question it puts when an app's
// page reads the record and its end, the notice of a transaction applied as the person that this browser did not
// send, the list of the apps that have a line, what the person was not told of, and the frame's word on an answer or a
// switch. WHAT IS NOT IN THE SHAPE THE CONTRACT GIVES IS NOT READ: undefined, and whoever asked (carry.ts) drops it and
// says so in the log.
//
// NO TEXT OF AN APP'S IS IN ANY OF THEM: an app is its account's name, and nothing else of it is read.
//
// Nothing here touches the page, and nothing runs on a clock.
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import type { SignedAsked, SignedElsewhere, SignedKeep, SignedKeepAsked, SignedKeepOver, SignedLine, SignedMissed, SignedOver, SignedRemoves, SignedRow, SignedSaid, SignedWhy } from "./hooks";

/** The most apps a list is read for: more than any account has. */
export const LINES_MAX = 256;
/** The most transactions one `signed-missed` lists (the supervisor's `MOST_MISSED`), and the most ids one `signed-told` names (its `MOST_TOLD`). */
export const MISSED_MAX = 50;
export const TOLD_MAX = 64;

/**
 * NAMES, BY THE TREE'S SHARED RULES (packages/shared-ui/lib/account-form.ts: no pattern is written beside them).
 * AN ACCOUNT'S NAME (`accountNamePattern`): of any length the chain takes, 1 to 24 of a-z and 0-9 with single hyphens
 * between them. AN APP is its account's name as an address spells one (`appNamePattern`): the same, and it begins
 * with a letter. A person's name is not held to an app's rule: it may begin with a digit.
 */
const APP = appNamePattern;
/** A transaction's id: 64 hex digits. */
const ID = /^[0-9a-f]{64}$/i;
/** A row's name in the record: hex digits, 8 to 64 of them (what the frame takes for one in a page's reading: Supervisor host/signed-reader.ts). */
const NAME = /^[0-9a-f]{8,64}$/;
const isCount = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
type Said = { kind?: unknown; session?: unknown; ask?: unknown; app?: unknown; account?: unknown; id?: unknown; block?: unknown; at?: unknown; name?: unknown } | null | undefined;
/** A transaction's id AS HOME SENDS ONE: 64 hex digits in small letters, and nothing else (the frame takes no other in `signed-told`). */
export const isSentId = (id: unknown): id is string => typeof id === "string" && /^[0-9a-f]{64}$/.test(id);

/** `dock-signed-ask`: the frame's number, the question's number, and the app. Whatever else the message holds is not read. */
export const signedAskedOf = (payload: unknown): SignedAsked | undefined => {
    const said = payload as Said;
    return said?.kind === "dock-signed-ask" && isCount(said.session) && isCount(said.ask) && typeof said.app === "string" && APP.test(said.app) ? { kind: "dock-signed-ask", session: said.session, ask: said.ask, app: said.app } : undefined;
};

/** `dock-signed-over`: which question is over. */
export const signedOverOf = (payload: unknown): SignedOver | undefined => {
    const said = payload as Said;
    return said?.kind === "dock-signed-over" && isCount(said.session) && isCount(said.ask) ? { kind: "dock-signed-over", session: said.session, ask: said.ask } : undefined;
};

/** The two settings as the frame says them: two whole numbers, 0 or more, and nothing else is read. */
const keepOf = (said: unknown): SignedKeep | undefined => {
    const two = said as { keepDays?: unknown; quota?: unknown } | null | undefined;
    return isCount(two?.keepDays) && isCount(two.quota) ? { keepDays: two.keepDays, quota: two.quota } : undefined;
};
/** What a change would take away today: three whole numbers, 0 or more. */
const removesOf = (said: unknown): SignedRemoves | undefined => {
    const three = said as { toPruned?: unknown; toRemembered?: unknown; bytes?: unknown } | null | undefined;
    return isCount(three?.toPruned) && isCount(three.toRemembered) && isCount(three.bytes) ? { toPruned: three.toPruned, toRemembered: three.toRemembered, bytes: three.bytes } : undefined;
};

/**
 * `dock-signed-keep`: the frame's number, the question's number, the app, whose settings they are, the settings that
 * hold, those asked for, and what they would take away today. A FIGURE THAT IS NOT A WHOLE NUMBER, 0 OR MORE, MAKES IT
 * NO QUESTION: a figure is never shown on a guess. Whatever else the message holds is not read (so nothing an app
 * wrote but the two numbers of `asked`; and never Home's own mark `again`, which the frame does not say).
 */
export const signedKeepAskedOf = (payload: unknown): SignedKeepAsked | undefined => {
    const said = payload as (Said & { was?: unknown; asked?: unknown; removes?: unknown }) | null | undefined;
    if (said?.kind !== "dock-signed-keep" || !isCount(said.session) || !isCount(said.ask) || typeof said.account !== "string" || !accountNamePattern.test(said.account) || typeof said.app !== "string" || !APP.test(said.app)) return undefined;
    const [was, asked, removes] = [keepOf(said.was), keepOf(said.asked), removesOf(said.removes)];
    return was && asked && removes ? { kind: "dock-signed-keep", session: said.session, ask: said.ask, app: said.app, account: said.account, was, asked, removes } : undefined;
};

/** `dock-signed-keep-over`: which of those questions is over. */
export const signedKeepOverOf = (payload: unknown): SignedKeepOver | undefined => {
    const said = payload as Said;
    return said?.kind === "dock-signed-keep-over" && isCount(said.session) && isCount(said.ask) ? { kind: "dock-signed-keep-over", session: said.session, ask: said.ask } : undefined;
};

/**
 * One transaction as the record has it: its id (64 hex digits: said here in small letters, so that an id is one id
 * however it was written), the block, and THE ROW'S PLACE, which is a moment (a whole number of ms) and a name. One
 * without a place in that shape is no row: a notice of before the place was said is not read a second way.
 */
const rowOf = (said: Said): SignedRow | undefined => {
    if (typeof said?.id !== "string" || !ID.test(said.id) || !isCount(said.block) || !isCount(said.at) || typeof said.name !== "string" || !NAME.test(said.name)) return undefined;
    return { id: said.id.toLowerCase(), block: said.block, at: said.at, name: said.name };
};

/**
 * `dock-signed-elsewhere`: a transaction applied as an account that this browser did not send. Read where it names the
 * host, an account, and the transaction with its row's place (`rowOf`). THE ACCOUNT IS READ BY THE ACCOUNT'S RULE, NOT AN
 * APP'S (`accountNamePattern`): the frame says the name whole, as Home's own page said it when it connected, and a name
 * too long to be spelled in its number comes as its 24 characters. Whose notice it is, is not this reader's to say
 * (carry.ts holds it to the account Home is entered as).
 */
export const elsewhereOf = (payload: unknown): SignedElsewhere | undefined => {
    const said = payload as Said;
    const row = said?.kind === "dock-signed-elsewhere" ? rowOf(said) : undefined;
    if (!row || !isCount(said?.session) || typeof said.account !== "string" || !accountNamePattern.test(said.account)) return undefined;
    return { kind: "dock-signed-elsewhere", session: said.session, account: said.account, ...row };
};

/**
 * The answer to `signed-missed`: the transactions the person was not told of, in the frame's own order (the newest
 * first), `MISSED_MAX` at the most, and whether there are others (`more`: true or false, and nothing else). A ROW THAT
 * IS NO ROW, OR MORE ROWS THAN THE FRAME LISTS, MAKES IT NO ANSWER: a count is never shown on a guess. Its refusal: the
 * frame's word; what is neither: `no-answer`.
 */
export const missedOf = (payload: unknown): SignedMissed => {
    const said = payload as { ok?: unknown; missed?: unknown; more?: unknown; why?: unknown } | null | undefined;
    if (said?.ok === false) return { ok: false, why: signedWhyOf(said.why) };
    if (said?.ok !== true || !Array.isArray(said.missed) || said.missed.length > MISSED_MAX || typeof said.more !== "boolean") return { ok: false, why: "no-answer" };
    const missed: SignedRow[] = [];
    for (const one of said.missed as Said[]) {
        const row = rowOf(one);
        if (!row) return { ok: false, why: "no-answer" };
        missed.push(row);
    }
    return { ok: true, missed, more: said.more };
};

/**
 * The apps of a `signed-list` answer: each an app's name, whether it may read the record, and when its line was
 * written; in the list's own order, one line for an app. Undefined: it is no list. A LINE THAT IS NOT A LINE MAKES IT
 * NO LIST: a switch is never shown on a guess.
 */
export const linesOf = (apps: unknown): SignedLine[] | undefined => {
    if (!Array.isArray(apps) || apps.length > LINES_MAX) return undefined;
    const lines: SignedLine[] = [];
    for (const one of apps as ({ app?: unknown; allowed?: unknown; at?: unknown } | null)[]) {
        if (typeof one?.app !== "string" || !APP.test(one.app) || typeof one.allowed !== "boolean" || lines.some((line) => line.app === one.app)) return undefined;
        lines.push({ app: one.app, allowed: one.allowed, at: typeof one.at === "number" && Number.isFinite(one.at) ? one.at : 0 });
    }
    return lines;
};

/** The supervisor's own words for why it refused. */
const WHYS: readonly SignedWhy[] = ["not-the-dock", "not-signed-in", "not-this-app", "not-a-line", "too-soon", "not-asked", "unavailable"];
/** A refusal's word as Home knows it: the supervisor's, or `refused` for one Home does not know. */
export const signedWhyOf = (why: unknown): SignedWhy => ((WHYS as readonly unknown[]).includes(why) ? (why as SignedWhy) : "refused");

/** The frame's word on an answer or a switch: done, or refused and why. What is neither is `no-answer`. */
export const signedSaidOf = (payload: unknown): SignedSaid => {
    const said = payload as { ok?: unknown; why?: unknown } | null | undefined;
    return said?.ok === true ? { ok: true } : said?.ok === false ? { ok: false, why: signedWhyOf(said.why) } : { ok: false, why: "no-answer" };
};
