// WHAT AN APP MAY SPEND OF THE PERSON'S FUEL, as Home's settings keep it (gofractally/psibase#2531): the shape, its
// defaults, and what is taken of a value read from anywhere. Pure: no page, no network.
//
//   spend: {
//     all:       { budget, per }            all apps together
//     ask_above: amount                     one transaction estimated above this always asks first
//     default:   { budget, per, rate? }     what an app has where it has no entry
//     apps:      { <app>: { budget, per, rate?, ask? } }
//   }
//
// An amount is PSI as decimal text, at most four places. `per` is seconds: an hour, a day or a week. `rate` is
// transactions a minute. `ask`: every transaction of that app is shown first, whatever its budget.
export type Amount = string;
export type Limit = { budget: Amount; per: number; rate?: number; ask?: boolean };
export type SpendSetting = { all: { budget: Amount; per: number }; ask_above: Amount; default: Limit; apps: Record<string, Limit> };

export const HOUR = 3600;
export const DAY = 86400;
export const WEEK = 604800;
export const PERIODS: readonly number[] = [HOUR, DAY, WEEK];
/** The most transactions a minute a limit names, and the most apps the setting names. */
export const MAX_RATE = 600;
export const MAX_SPEND_APPS = 64;

/** Until the person says otherwise: 1 PSI each 24 hours and 10 transactions a minute for an app, 5 PSI each 24 hours for all, and one transaction above 0.1 PSI asks. */
export const SPEND_DEFAULT: SpendSetting = { all: { budget: "5", per: DAY }, ask_above: "0.1", default: { budget: "1", per: DAY, rate: 10 }, apps: {} };

/** PSI as decimal text: digits, and at most four after the point. */
export const isAmount = (value: unknown): value is Amount => typeof value === "string" && /^\d{1,9}(\.\d{1,4})?$/.test(value);
const isPeriod = (value: unknown): value is number => typeof value === "number" && PERIODS.includes(value);
const isRate = (value: unknown): value is number => typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= MAX_RATE;
const record = (value: unknown): Record<string, unknown> | undefined => (value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined);

/**
 * WHY A LIMIT THE PERSON TYPED IS NOT TAKEN, in words for them; null: it is well made. A budget is above zero
 * (an app that is to send nothing without asking is "Always ask", not a budget of nothing).
 */
export const limitFault = (limit: { budget?: unknown; per?: unknown; rate?: unknown }): string | null =>
    !isAmount(limit.budget)
        ? "Type the budget as a number of PSI, with at most four places after the point."
        : !(Number(limit.budget) > 0)
          ? "Type a budget above zero."
          : !isPeriod(limit.per)
            ? "Choose an hour, a day or a week."
            : limit.rate !== undefined && !isRate(limit.rate)
              ? `Type a whole number of transactions a minute, from 1 to ${MAX_RATE}, or leave it empty.`
              : null;
export const amountFault = (amount: unknown): string | null => (isAmount(amount) && Number(amount) > 0 ? null : "Type a number of PSI above zero, with at most four places after the point.");

/** A limit read from anywhere: taken whole, or not at all. */
export const cleanLimit = (value: unknown, entry = false): Limit | undefined => {
    const read = record(value);
    if (!read || limitFault(read) !== null) return undefined;
    return { budget: read.budget as Amount, per: read.per as number, ...(read.rate !== undefined ? { rate: read.rate as number } : {}), ...(entry && read.ask === true ? { ask: true } : {}) };
};

/**
 * The setting read from anywhere: each part that is not well made falls to its default, an app's entry that is not
 * well made is left out (the app then has the default). undefined: there is no setting at all.
 */
export const cleanSpend = (value: unknown, isApp: (name: unknown) => name is string): SpendSetting | undefined => {
    const read = record(value);
    if (!read) return undefined;
    const all = record(read.all);
    const apps = Object.entries(record(read.apps) ?? {})
        .map(([app, limit]): [string, Limit | undefined] => [app, cleanLimit(limit, true)])
        .filter((entry): entry is [string, Limit] => isApp(entry[0]) && entry[1] !== undefined)
        .slice(0, MAX_SPEND_APPS);
    return {
        all: all && amountFault(all.budget) === null && isPeriod(all.per) ? { budget: all.budget as Amount, per: all.per } : SPEND_DEFAULT.all,
        ask_above: amountFault(read.ask_above) === null ? (read.ask_above as Amount) : SPEND_DEFAULT.ask_above,
        default: cleanLimit(read.default) ?? SPEND_DEFAULT.default,
        apps: Object.fromEntries(apps),
    };
};

/** The setting in force: the account's, or the defaults. */
export const spendOf = (settings: { spend?: SpendSetting } | undefined): SpendSetting => settings?.spend ?? SPEND_DEFAULT;
/** With one app's entry set, or taken away (null: the app has the default again). */
export const withLimit = (spend: SpendSetting, app: string, limit: Limit | null): SpendSetting => {
    const { [app]: _gone, ...rest } = spend.apps;
    return { ...spend, apps: limit ? { ...rest, [app]: limit } : rest };
};

/** HOW LONG THE LOG OF WHAT WAS SIGNED IS KEPT: days and entries, whichever comes first. */
export type ActivityKeep = { days: number; entries: number };
export const KEEP_DEFAULT: ActivityKeep = { days: 90, entries: 5000 };
export const cleanKeep = (value: unknown): ActivityKeep | undefined => {
    const read = record(value);
    const whole = (n: unknown, least: number, most: number): n is number => typeof n === "number" && Number.isInteger(n) && n >= least && n <= most;
    return read && whole(read.days, 1, 3650) && whole(read.entries, 100, 100000) ? { days: read.days, entries: read.entries } : undefined;
};
