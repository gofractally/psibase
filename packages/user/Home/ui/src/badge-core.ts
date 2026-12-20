// HOME · THE APPS' BADGES, the part that needs no page and no plugin: how a count is written on an icon, how long ago a
// notice is said to be, what a device keeps of what was shown and seen, and the switch of each app.
//
// What an app says is read by the pages' library and by nothing here (common-lib badge.ts: `readBadge`, `followBadge`,
// `mergeNotices`, `placeOf`). Who follows which app, and what a person is shown of it: badges.ts.
//
// NOTHING HERE READS A CLOCK: a notice's time is counted against the chain's time, which the caller hands in.

/** The most a count is written as it is; more is written as this with a "+". */
export const COUNT_MOST = 999;

/** A count as an icon carries it: nothing for none, the number up to `COUNT_MOST`, and "999+" beyond. */
export const countText = (count: number): string => (!Number.isSafeInteger(count) || count <= 0 ? "" : count > COUNT_MOST ? `${COUNT_MOST}+` : String(count));

/** The count on an item of the home screen: an app's own, and for a folder THE SUM of its apps'. */
export const countOn = (item: string | { apps: readonly string[] }, counts: Readonly<Record<string, number>>): number => {
    // (Only a whole number above none counts: whatever else stands under an app's name, an object's own members too, is no count.)
    const of = (app: string) => (Number.isSafeInteger(counts[app]) && counts[app] > 0 ? counts[app] : 0);
    return typeof item === "string" ? of(item) : item.apps.reduce((sum, app) => sum + of(app), 0);
};

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/**
 * HOW LONG AGO, as a phone's list of notifications says it: "now" under a minute, then whole minutes ("2m"), whole
 * hours ("1h"), whole days ("3d"). `at` and `now` are the chain's times, in seconds: when the notice is of, and the
 * newest block the page was told of.
 */
export const agoOf = (at: number, now: number): string => {
    const ago = now - at;
    if (!(ago >= MINUTE)) return "now";
    if (ago < HOUR) return `${Math.floor(ago / MINUTE)}m`;
    if (ago < DAY) return `${Math.floor(ago / HOUR)}h`;
    return `${Math.floor(ago / DAY)}d`;
};

/**
 * WHAT A DEVICE KEEPS OF ONE APP'S BADGE, for one account on one chain. `shown`: the follower's own mark, "announced
 * up to here" (common-lib badge.ts `BadgePicture.mark`; -1: its first answer had no notices). `seen`: the newest
 * notice that was listed when the person last had the list of alerts open. Neither: the device never read this app.
 */
export type Marks = { shown?: bigint; seen?: bigint };

/** How many of an app's notices the person has not seen: those above the mark; with no mark, all of them. */
export const unseenOf = (notices: readonly { id: bigint }[], seen: bigint | undefined): number => (seen === undefined ? notices.length : notices.filter((notice) => notice.id > seen).length);

/** Where the marks are kept on a device. */
export const MARKS_KEY = "home.badges.v1";
/** The most apps one account's marks are kept for. */
export const MARKS_MOST = 512;
const U64_MAX = (1n << 64n) - 1n;
/** A mark as it is kept: digits in text (a 64-bit number, which a page's number does not hold), or "-1". */
const markOf = (kept: unknown): bigint | undefined => {
    if (typeof kept !== "string" || !/^(-1|0|[1-9][0-9]{0,19})$/.test(kept)) return undefined;
    const mark = BigInt(kept);
    return mark <= U64_MAX ? mark : undefined;
};
const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const parsed = (text: string | null): Record<string, unknown> => {
    try {
        const kept: unknown = JSON.parse(text ?? "null");
        return isRecord(kept) ? kept : {};
    } catch {
        return {};
    }
};

/**
 * THE MARKS A DEVICE KEEPS, read from its text for ONE ACCOUNT ON ONE CHAIN: by app. `chain` and `account` are the
 * caller's own words for the two (the account's NUMBER, in digits: two spellings of one account are one account).
 * What is not in the form is left out, and the app then counts as never read.
 */
export const marksOf = (text: string | null, chain: string, account: string, isApp: (name: string) => boolean): Map<string, Marks> => {
    const ofChain = parsed(text)[chain];
    const ofAccount = isRecord(ofChain) ? ofChain[account] : undefined;
    const marks = new Map<string, Marks>();
    if (!isRecord(ofAccount)) return marks;
    for (const [app, kept] of Object.entries(ofAccount)) {
        if (marks.size >= MARKS_MOST || !isApp(app) || !isRecord(kept)) continue;
        const [shown, seen] = [markOf(kept.shown), markOf(kept.seen)];
        // (The person has seen no notice that never was: a mark below every id is the follower's alone.)
        if (shown !== undefined || (seen !== undefined && seen >= 0n)) marks.set(app, { ...(shown !== undefined ? { shown } : {}), ...(seen !== undefined && seen >= 0n ? { seen } : {}) });
    }
    return marks;
};

/**
 * THE TEXT TO KEEP once `marks` are this account's on this chain: what was kept for every other account and chain
 * stays as it was; this account's are these and no others.
 */
export const withMarks = (text: string | null, chain: string, account: string, marks: ReadonlyMap<string, Marks>): string => {
    const all = parsed(text);
    const ofChain = isRecord(all[chain]) ? { ...(all[chain] as Record<string, unknown>) } : {};
    const mine = Object.fromEntries([...marks].slice(0, MARKS_MOST).map(([app, { shown, seen }]) => [app, { ...(shown !== undefined ? { shown: String(shown) } : {}), ...(seen !== undefined ? { seen: String(seen) } : {}) }]));
    if (Object.keys(mine).length) ofChain[account] = mine;
    else delete ofChain[account];
    if (Object.keys(ofChain).length) all[chain] = ofChain;
    else delete all[chain];
    return JSON.stringify(all);
};

/**
 * THE SWITCH OF EACH APP (Home's settings, "Notifications"): whether Home follows the app's badge. Off: Home asks the
 * app nothing, and shows no count and no alert of it. The account's word, app by app. AN APP THAT IS NOT NAMED IS
 * FOLLOWED (on from the start), so only what the person switched off is kept: `{ [app]: false }`.
 */
export type BadgeSwitches = Readonly<Record<string, boolean>>;
/** The most apps the switches name. */
export const SWITCHES_MOST = 512;

/** Whether Home follows `app`'s badge. */
export const followsBadge = (switches: BadgeSwitches | undefined, app: string): boolean => switches?.[app] !== false;

/** The apps of `apps` whose badge Home follows, in their order. */
export const followedOf = (apps: readonly string[], switches: BadgeSwitches | undefined): string[] => apps.filter((app) => followsBadge(switches, app));

/** The switches once `app`'s is turned: on is no entry at all, off is its one entry. Every other app's is as it was. */
export const badgeTurned = (switches: BadgeSwitches | undefined, app: string, on: boolean): Record<string, boolean> => {
    const others = Object.fromEntries(Object.entries(switches ?? {}).filter(([name, value]) => name !== app && value === false));
    return on ? others : { ...others, [app]: false };
};

/** The switches as they are taken from where they are kept: the apps switched off and nothing else; what is not in the form is left out (the app is then followed). */
export const switchesOf = (kept: unknown, isApp: (name: string) => boolean): Record<string, boolean> =>
    isRecord(kept)
        ? Object.fromEntries(
              Object.entries(kept)
                  .filter(([app, value]) => isApp(app) && value === false)
                  .slice(0, SWITCHES_MOST)
                  .map(([app]) => [app, false]),
          )
        : {};
