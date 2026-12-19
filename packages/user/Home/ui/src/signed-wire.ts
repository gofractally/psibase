// HOME · THE RECORD OF WHAT THIS BROWSER SENT, WHAT THE SUPERVISOR'S FRAME SAYS OF IT, HELD TO ITS SHAPE (Supervisor
// SIGNED-LOG.md, "For Home"). The frame's messages are read here and nowhere else: the question it puts when an app's
// page reads the record and its end, the notice of a transaction applied as the person that this browser did not
// send, the list of the apps that have a line, and the frame's word on an answer or a switch. WHAT IS NOT IN THE SHAPE
// THE CONTRACT GIVES IS NOT READ: undefined, and whoever asked (carry.ts) drops it and says so in the log.
//
// NO TEXT OF AN APP'S IS IN ANY OF THEM: an app is its account's name, and nothing else of it is read.
//
// Nothing here touches the page, and nothing runs on a clock.
import type { SignedAsked, SignedElsewhere, SignedLine, SignedOver, SignedSaid, SignedWhy } from "./hooks";

/** The most apps a list is read for: more than any account has. */
export const LINES_MAX = 256;

const APP = /^[a-z][a-z0-9-]{0,17}$/;
/** A transaction's id: 64 hex digits. */
const ID = /^[0-9a-f]{64}$/i;
const isCount = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
type Said = { kind?: unknown; session?: unknown; ask?: unknown; app?: unknown; account?: unknown; id?: unknown; block?: unknown; at?: unknown } | null | undefined;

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

/**
 * `dock-signed-elsewhere`: a transaction applied as an account that this browser did not send. Read where it names the
 * host, an account, the transaction's id (64 hex digits: said here in small letters, so that an id is one id however it
 * was written), the block and the moment it was heard of.
 */
export const elsewhereOf = (payload: unknown): SignedElsewhere | undefined => {
    const said = payload as Said;
    if (said?.kind !== "dock-signed-elsewhere" || !isCount(said.session) || typeof said.account !== "string" || !APP.test(said.account) || typeof said.id !== "string" || !ID.test(said.id) || !isCount(said.block) || typeof said.at !== "number" || !Number.isFinite(said.at)) return undefined;
    return { kind: "dock-signed-elsewhere", session: said.session, account: said.account, id: said.id.toLowerCase(), block: said.block, at: said.at };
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
