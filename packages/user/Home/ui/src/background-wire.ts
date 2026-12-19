// HOME · BACKGROUND TRANSACTIONS, WHAT THE SUPERVISOR'S FRAME SAYS OF THEM, HELD TO ITS SHAPE (Supervisor
// BACKGROUND-SEND.md, "For Home"). The frame's messages are read here and nowhere else: the question an app's page
// asks and its end, the notice of a transaction an app sent, the list of the apps that asked, and the frame's word on
// an answer or a switch. WHAT IS NOT IN THE SHAPE THE CONTRACT GIVES IS NOT READ: undefined, and whoever asked
// (carry.ts) drops it and says so in the log.
//
// AN APP'S TEXT (its reason when it asks, its words for what it sent) IS PLAIN WORDS OR IT IS NOTHING: one line, with
// something to read in it, no control character and none that turns the direction of the text around, and no longer
// than the contract says. The supervisor holds it to the same rule (its host/background.ts `wordsFault`); it is held
// again here because Home shows it. Text that is not so is never cut to fit: it is not shown.
//
// Nothing here touches the page, and nothing runs on a clock.
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, BackgroundSaid, BackgroundWhy } from "./hooks";

/** The most characters of the reason an app gives when it asks, and of its words for a transaction it sent. */
export const REASON_MAX = 160;
export const WORDS_MAX = 120;
/** The most apps a list is read for: more than any account has. */
export const ROWS_MAX = 256;

/** An app is its account's name as an address spells one: the tree's shared rule for it (packages/shared-ui/lib/account-form.ts). */
const APP = appNamePattern;
/** What plain words have none of: the control characters, the line separators, and the marks that turn the direction of text around (first and last code point of each run). */
const NOT_PLAIN: readonly (readonly [number, number])[] = [
    [0x00, 0x1f],
    [0x7f, 0x9f],
    [0x200e, 0x200f],
    [0x2028, 0x202e],
    [0x2066, 0x2069],
];
/** `text`, if it is plain words of 1 to `most` characters; undefined: it is not, and none of it is shown. */
export const plainWords = (text: unknown, most: number): string | undefined => {
    if (typeof text !== "string" || text.trim() === "") return undefined;
    const characters = [...text];
    if (characters.length > most) return undefined;
    const plain = !characters.some((character) => {
        const point = character.codePointAt(0)!;
        return NOT_PLAIN.some(([first, last]) => point >= first && point <= last);
    });
    return plain ? text : undefined;
};

const isCount = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
type Said = { kind?: unknown; session?: unknown; ask?: unknown; app?: unknown; reason?: unknown; at?: unknown; fuel?: unknown; applied?: unknown; words?: unknown } | null | undefined;

/** `dock-background-ask`: the host's number, the question's number, the app, and its reason as plain words. */
export const askedOf = (payload: unknown): BackgroundAsked | undefined => {
    const said = payload as Said;
    if (said?.kind !== "dock-background-ask" || !isCount(said.session) || !isCount(said.ask) || typeof said.app !== "string" || !APP.test(said.app)) return undefined;
    const reason = plainWords(said.reason, REASON_MAX);
    return reason === undefined ? undefined : { kind: "dock-background-ask", session: said.session, ask: said.ask, app: said.app, reason };
};

/** `dock-background-over`: which question is over. */
export const overOf = (payload: unknown): BackgroundOver | undefined => {
    const said = payload as Said;
    return said?.kind === "dock-background-over" && isCount(said.session) && isCount(said.ask) ? { kind: "dock-background-over", session: said.session, ask: said.ask } : undefined;
};

/**
 * `dock-background-acted`: an app sent a transaction in the background. THE PERSON IS TOLD OF EVERY ONE: where the
 * message names the host, an app, a moment and whether it was applied, it is read, WHATEVER ITS FUEL AND WORDS ARE.
 * Its `fuel` is digits or it is not known (""); its `words` are the app's plain words of 1 to 120 characters or there
 * are none to show ("").
 */
export const actedOf = (payload: unknown): BackgroundActed | undefined => {
    const said = payload as Said;
    if (said?.kind !== "dock-background-acted" || !isCount(said.session) || typeof said.app !== "string" || !APP.test(said.app) || typeof said.at !== "number" || !Number.isFinite(said.at) || typeof said.applied !== "boolean") return undefined;
    return {
        kind: "dock-background-acted",
        session: said.session,
        app: said.app,
        at: said.at,
        fuel: typeof said.fuel === "string" && /^\d{1,40}$/.test(said.fuel) ? said.fuel : "",
        applied: said.applied,
        words: plainWords(said.words, WORDS_MAX) ?? "",
    };
};

/**
 * The apps of a `background-list` answer: each an app's name, its switch, its reason when it asked (plain words, or
 * none shown) and when the switch last changed; in the list's own order, one row for an app. Undefined: it is no list. A ROW THAT IS
 * NOT A ROW MAKES IT NO LIST: a switch is never shown on a guess.
 */
export const rowsOf = (apps: unknown): BackgroundRow[] | undefined => {
    if (!Array.isArray(apps) || apps.length > ROWS_MAX) return undefined;
    const rows: BackgroundRow[] = [];
    for (const one of apps as ({ app?: unknown; on?: unknown; reason?: unknown; at?: unknown } | null)[]) {
        if (typeof one?.app !== "string" || !APP.test(one.app) || typeof one.on !== "boolean" || rows.some((row) => row.app === one.app)) return undefined;
        rows.push({ app: one.app, on: one.on, reason: plainWords(one.reason, REASON_MAX) ?? "", at: typeof one.at === "number" && Number.isFinite(one.at) ? one.at : 0 });
    }
    return rows;
};

/** The supervisor's own words for why it refused. */
const WHYS: readonly BackgroundWhy[] = ["not-the-dock", "not-signed-in", "not-an-answer", "too-soon", "not-a-page", "not-an-app", "not-asked", "unavailable"];
/** A refusal's word as Home knows it: the supervisor's, or `refused` for one Home does not know. */
export const whyOf = (why: unknown): BackgroundWhy => (WHYS as readonly unknown[]).includes(why) ? (why as BackgroundWhy) : "refused";

/** The frame's word on an answer or a switch: done, or refused and why. What is neither is `no-answer`. */
export const saidOf = (payload: unknown): BackgroundSaid => {
    const said = payload as { ok?: unknown; why?: unknown } | null | undefined;
    return said?.ok === true ? { ok: true } : said?.ok === false ? { ok: false, why: whyOf(said.why) } : { ok: false, why: "no-answer" };
};
