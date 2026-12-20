// AN APP'S BADGE, READ: how many things wait for the person in an app, and what the app would tell them now.
//
// Every app's client plugin says it in ONE form (rust/psibase_client_plugin/src/badge.rs says what each member
// means), and Home reads that form and nothing that is one app's alone:
//
//     badge() -> { count, notices: [{ id, title, text, path, at }] }     asked once
//     badge_changed({ badge })                                            the WHOLE new value, at every change
//
// This file is the reading side:
//   - `readBadge(value, { notAfter })`: what a plugin said, held to the form. IT TRUSTS NOTHING. A value that is not
//     the form in every member is refused WHOLE, and the app then has no badge. ONE THING IS NOT A REFUSAL: a notice
//     whose `at` is later than `notAfter` is HELD BACK (left out of what is given, the rest of the value standing)
//     until the chain's time has reached it.
//   - `followBadge(channel, options, show)`: Home's part for ONE app's channel: listen, ask once, follow the event,
//     and say which notices are new.
//   - `mergeNotices(apps)`: several apps' notices as one list.
//   - `placeOf(appOrigin, path)`: the address a press on a notice opens, or none.
// NOTHING HERE READS A CLOCK, STARTS A TIMER OR ASKS A SECOND TIME. The time that counts is the chain's, and the
// caller says it (`notAfter`).
//
// (A stand-in for Home, for an app's own tests: badge-stand-in.ts.)
import type { ClientPlugin } from "./client-plugin.ts";

/** The method's name: no arguments, the result a badge. */
export const BADGE_METHOD = "badge";
/** The event's name: `badge_changed({ badge })`. */
export const BADGE_CHANGED = "badge_changed";
/** How many notices a badge carries, at most. */
export const BADGE_NOTICES_MAX = 8;
/** How long a notice's title is, and its text, at most: in characters (code points, not UTF-16 units). */
export const BADGE_LINE_MAX = 80;
/** How long a notice's path is, at most: in bytes (of UTF-8). */
export const BADGE_PATH_MAX = 256;

/**
 * One thing an app would tell the person now. `id`: the app's own order of its notices (a later one is greater),
 * held exactly. `title`, `text`: PLAIN TEXT, to be shown as text and never as markup. `path`: a place inside the
 * app's own address (`placeOf`). `at`: the time, in seconds, of what the notice is about.
 */
export type BadgeNotice = { id: bigint; title: string; text: string; path: string; at: number };
/** An app's badge. `count`: how many things wait for the person (0: no badge). `notices`: newest first. */
export type Badge = { count: number; notices: BadgeNotice[] };
/**
 * Why a value was refused: the member that is not the form's. "not-after": the CALLER named no time (its `notAfter`
 * is no number), so no notice can be told to be in time. For a developer: a person is shown nothing of it.
 */
export type BadgeRefusal = "not-a-badge" | "count" | "notices" | "too-many" | "id" | "same-id" | "title" | "text" | "path" | "at" | "not-after";
/**
 * What was read. `held`: how many of the app's notices were HELD BACK, their `at` being later than `notAfter` (they
 * are not in `badge.notices`). For a caller's own log: a person is shown nothing of it.
 */
export type BadgeRead = { ok: true; badge: Badge; held: number } | { ok: false; why: BadgeRefusal };

const U32_MAX = 0xffff_ffff;
const U64_MAX = (1n << 64n) - 1n;

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const isU32 = (value: unknown): value is number => typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= U32_MAX;
/** Half of a surrogate pair by itself: text no plugin can say (its text is Unicode scalar values). */
const isHalf = (codePoint: number) => codePoint >= 0xd800 && codePoint <= 0xdfff;

/** A title or a text: at most `BADGE_LINE_MAX` characters, counted in code points. */
const isLine = (value: unknown): value is string => {
    // (A code point is at most two UTF-16 units: what is longer than twice the limit is not counted through.)
    if (typeof value !== "string" || value.length > 2 * BADGE_LINE_MAX) return false;
    let characters = 0;
    for (const character of value) {
        if (isHalf(character.codePointAt(0)!)) return false;
        ++characters;
    }
    return characters <= BADGE_LINE_MAX;
};

/**
 * Whether `path` is a place inside an app's own address: empty (the app's front), or beginning with ONE "/", with no
 * "\" anywhere and no control character (U+0000 to U+001F, U+007F to U+009F), and at most `BADGE_PATH_MAX` bytes.
 *
 * A press opens the path against the app's address. "https://x", "//x" and "/\x" would each take the press out of
 * the app (a browser reads "\" as "/", and drops a tab or a line end before it reads the rest), so none of them is a
 * path. THE SAME RULE as the plugin's side holds a path to (`path_allowed`, badge.rs): keep the two the same.
 */
export const badgePathAllowed = (path: string): boolean => {
    if (path === "") return true;
    if (path[0] !== "/" || path[1] === "/") return false;
    let bytes = 0;
    for (const character of path) {
        const c = character.codePointAt(0)!;
        if (c === 0x5c || c <= 0x1f || (c >= 0x7f && c <= 0x9f) || isHalf(c)) return false;
        bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    }
    return bytes <= BADGE_PATH_MAX;
};

/**
 * A notice's id, held exactly. It is a 64-bit number, which a page's number does not hold: a page is handed it as a
 * number while it is at most 2^53 - 1 and as DIGITS IN TEXT beyond that (psio's `IJson`). Either is taken, for any
 * size it can be exact in; a number beyond 2^53 - 1 has already lost what it was, and is not an id.
 */
const readId = (value: unknown): bigint | undefined => {
    if (typeof value === "number") return Number.isSafeInteger(value) && value >= 0 ? BigInt(value) : undefined;
    if (typeof value !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(value)) return undefined;
    const id = BigInt(value);
    return id <= U64_MAX ? id : undefined;
};

const newestFirst = (a: bigint, b: bigint) => (a < b ? 1 : a > b ? -1 : 0);

/**
 * WHAT A PLUGIN SAID ITS BADGE IS (the result of `badge`, or the `badge` of a `badge_changed`), held to the form.
 * `notAfter`: the time, in seconds, of the newest block the caller knows. This reads no clock.
 *
 * It trusts nothing, and what it refuses it refuses WHOLE:
 *   - `count` is a whole number of 32 bits;
 *   - at most `BADGE_NOTICES_MAX` notices (more: refused, not cut);
 *   - a title and a text are text of at most `BADGE_LINE_MAX` characters (over: refused, not cut);
 *   - a path is a place inside the app (`badgePathAllowed`);
 *   - an id is a 64-bit number, as a number or as digits in text, and no two notices have the same;
 *   - `at` is a whole number of 32 bits;
 *   - `notAfter` is a number, where there is a notice to place in time (a caller that names no time is given none).
 * ONE THING IS NOT A REFUSAL. A notice whose `at` is LATER THAN `notAfter` is HELD BACK: it is left out of what is
 * given, `held` counts it, and the rest of the value stands. (For an item that is not on the chain `at` is its
 * author's word: one letter stamped with a time that has not come must not take the person's whole badge away. And
 * no app puts itself at the top of everybody's list by naming such a time: the notice is not listed until the chain's
 * time has reached it. Whether a plugin's `at` is a block's time or its author's word is the plugin's business: both
 * are read alike.) A held notice is held to the form like any other, and counts among the eight and among the ids.
 * `count` is the app's own: a held notice does not change it.
 * What it gives is the form's members and nothing else a plugin put beside them, the notices newest first by id.
 */
export const readBadge = (value: unknown, { notAfter }: { notAfter: number }): BadgeRead => {
    const refused = (why: BadgeRefusal): BadgeRead => ({ ok: false, why });
    if (!isRecord(value)) return refused("not-a-badge");
    const { count, notices: said } = value;
    if (!isU32(count)) return refused("count");
    if (!Array.isArray(said)) return refused("notices");
    if (said.length > BADGE_NOTICES_MAX) return refused("too-many");
    if (said.length && (typeof notAfter !== "number" || Number.isNaN(notAfter))) return refused("not-after");
    const all: BadgeNotice[] = [];
    for (const one of said as unknown[]) {
        if (!isRecord(one)) return refused("notices");
        const id = readId(one.id);
        if (id === undefined) return refused("id");
        const { title, text, path, at } = one;
        if (!isLine(title)) return refused("title");
        if (!isLine(text)) return refused("text");
        if (typeof path !== "string" || !badgePathAllowed(path)) return refused("path");
        if (!isU32(at)) return refused("at");
        all.push({ id, title, text, path, at });
    }
    all.sort((a, b) => newestFirst(a.id, b.id));
    if (all.some((notice, i) => i > 0 && notice.id === all[i - 1].id)) return refused("same-id");
    const notices = all.filter((notice) => notice.at <= notAfter);
    return { ok: true, badge: { count, notices }, held: all.length - notices.length };
};

/**
 * WHAT THE FOLLOWER NEEDS OF AN APP'S CHANNEL: the four of a page's own `clientPlugin()` (client-plugin.ts), or of
 * whatever carries an app's channel for Home. `state().user`: who the channel runs as now. `onSession`: told when
 * the session it was talking to is over (another account, or the plugin was started again).
 */
export interface BadgeChannel {
    call(method: "badge"): Promise<unknown>;
    on(event: "badge_changed", handler: (args: unknown) => void): () => void;
    state(): { user: string };
    onSession(handler: () => void): () => void;
}
type Fits<Channel extends BadgeChannel> = Channel;
/** (Held by the compiler: a page's own `clientPlugin()` is a channel the follower takes.) */
export type BadgeChannelOfAPage = Fits<ClientPlugin>;

/** What a person is shown of ONE app's badge, after a step of the follower. */
export type BadgePicture = {
    /** The count on the app's icon; 0: none. */
    count: number;
    /** The app's notices, newest first: those whose time has come (`readBadge`). */
    notices: BadgeNotice[];
    /** Those of them that are NEW at this step (above the mark as it was), newest first: to be announced, once, now. */
    announced: BadgeNotice[];
    /**
     * Shown up to here, after this step: to be kept for the account, the app and the chain, and given to the next
     * follower. -1n: a first answer had no notices. Undefined: nothing was read yet.
     */
    mark: bigint | undefined;
    /** Set when the app said something that was refused: which member is not the form's. It has no badge then. */
    refused?: BadgeRefusal;
};

export type BadgeFollower = {
    /**
     * What the app last said is read AGAIN, as of the `notAfter` of now: for the caller to call when it learns of a
     * newer block. (A notice that was held back is given once its time has come: announced if its id is above the
     * mark, shown without announcing if not. Nothing is asked of the app.)
     */
    again(): void;
    /** Nothing more is followed, shown or announced. */
    stop(): void;
};

/**
 * HOME'S PART FOR ONE APP'S CHANNEL, for the account `account`. It LISTENS for `badge_changed` first, then asks
 * `badge` ONCE, then follows the event: no timer, no second ask, no clock. `show` is handed the picture at every
 * step.
 *   - An app with no `badge` method has no badge, silently: nothing is shown, logged or asked again.
 *   - ANY FAILURE OF THE ASK IS "NO BADGE YET", NOT THE END. (A plugin refuses to answer right after its account
 *     changed, until it has read the new account's data, and says nothing meanwhile.) Nothing is shown, logged or
 *     asked again; the follower keeps listening, and the next `badge_changed` for the account is its first value,
 *     read exactly as a first answer is (with no mark from before, it sets the mark and announces nothing).
 *   - `notAfter()`: the time, in seconds, of the newest block the caller knows, asked for at each value (`readBadge`).
 *     A value that is refused is no badge: count 0, no notices, and `refused` says why.
 *   - A notice the reader HELD BACK (its `at` is later than `notAfter()`) is not there for a person: not listed, not
 *     announced, and the mark does not move for it. The count is the app's own and stands. The picture says nothing
 *     of it. When `again` is called and the time has reached it, it is a notice like any other.
 *   - NEVER ANOTHER ACCOUNT'S: a value (an answer or an event) that arrives while the channel does not run as
 *     `account` is dropped, and when the channel's account changes the picture is emptied.
 *   - `mark`: "shown up to here", as an earlier follower left it for this account, app and chain; none on a device
 *     that never read this app's badge. The notices ABOVE it are the new ones: they are handed to `show` as
 *     `announced`, once, and the mark moves up to the newest of them. A FIRST value with no mark SETS the mark and
 *     ANNOUNCES NOTHING (what was there before the device first looked is not news); where it has no notices, or
 *     none but held ones, the mark is set below every id. An id that is not above the mark is never announced.
 *   - When the channel's session is over and the account is the same (the plugin was started again), what was read
 *     is void: the picture is emptied and `badge` is asked once of the new session.
 */
export const followBadge = (channel: BadgeChannel, options: { account: string; mark?: bigint; notAfter: () => number }, show: (picture: BadgePicture) => void): BadgeFollower => {
    const { account, notAfter } = options;
    let mark = options.mark;
    let stopped = false;
    /** Which ask is the open one: an earlier one's answer is of a session that is over. */
    let asks = 0;
    /** What the app last said, as it came. */
    let heard: { value: unknown } | undefined;

    const mine = () => !stopped && channel.state().user === account;
    const read = () => {
        if (!heard) return;
        const got = readBadge(heard.value, { notAfter: notAfter() });
        if (!got.ok) return show({ count: 0, notices: [], announced: [], mark, refused: got.why });
        const { count, notices } = got.badge;
        let announced: BadgeNotice[] = [];
        if (mark === undefined) mark = notices.length ? notices[0].id : -1n;
        else {
            const shown = mark;
            announced = notices.filter((notice) => notice.id > shown);
            if (announced.length) mark = announced[0].id;
        }
        show({ count, notices, announced, mark });
    };
    const take = (value: unknown) => {
        heard = { value };
        read();
    };
    const ask = () => {
        const asked = ++asks;
        channel.call(BADGE_METHOD).then(
            (value) => {
                if (asked === asks && mine()) take(value);
            },
            // (No `badge` method, or a plugin that cannot answer yet: no badge yet. Silently; the event is followed
            // all the same, and what it says first is the first value.)
            () => undefined,
        );
    };

    const offEvent = channel.on(BADGE_CHANGED, (args) => {
        if (mine()) take(isRecord(args) ? args.badge : undefined);
    });
    const offSession = channel.onSession(() => {
        heard = undefined;
        show({ count: 0, notices: [], announced: [], mark });
        if (mine()) ask();
    });
    ask();

    return {
        again: () => {
            if (mine()) read();
        },
        stop: () => {
            stopped = true;
            offEvent();
            offSession();
        },
    };
};

/** A notice in the one list of every app's: with the app it is of. */
export type AppNotice = BadgeNotice & { app: string };

/**
 * SEVERAL APPS' NOTICES AS ONE LIST, newest first: by `at`, then by the app's name, then by `id`, each from the
 * greatest down. (`id` is one app's own order: between two apps only the time says which is newer.)
 */
export const mergeNotices = (apps: readonly { app: string; notices: readonly BadgeNotice[] }[]): AppNotice[] =>
    apps
        .flatMap(({ app, notices }) => notices.map((notice) => ({ ...notice, app })))
        .sort((a, b) => b.at - a.at || (a.app < b.app ? 1 : a.app > b.app ? -1 : 0) || newestFirst(a.id, b.id));

/**
 * THE ADDRESS A PRESS ON A NOTICE OPENS: `path` read against the app's own address, as a browser reads it. `appOrigin`
 * is the app's origin as `location.origin` gives one ("https://chat.example.org"). NULL UNLESS THE ADDRESS IS AT
 * EXACTLY THAT ORIGIN: whatever a path is, a press never leaves the app. (It is the second guard: `readBadge` has
 * already refused a path that is not a place inside the app. This one asks the browser's own reading.)
 */
export const placeOf = (appOrigin: string, path: string): string | null => {
    try {
        const place = new URL(path, appOrigin);
        return place.origin === appOrigin ? place.href : null;
    } catch {
        return null;
    }
};
