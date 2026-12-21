// THE SUPERVISOR'S LIST OF OUTSIDE HOSTS AS SETTINGS SHOWS IT (main.ts `hostRows`: "May contact these hosts").
//
// The list is the supervisor's (Supervisor OUTSIDE-HOSTS.md): the dock keeps none of its own, and no app is ever
// answered from what is here. This is what the dock last KNEW of it, for drawing, and the rule of when that changes:
//
//   - IT IS READ when Settings draws its section and nothing was read yet for this account and this number of apps
//     (`linesWanted`): one question to the supervisor for each app.
//   - A LINE THE DOCK ITSELF WROTE OR TOOK BACK IS IN IT AT ONCE: "Allow" in the bar or on the sheet, once the
//     supervisor said it wrote the line (`linesWith`), and "Remove" in Settings, once it said the line is gone
//     (`linesWithout`). Settings is drawn from what was written, with no read between and nothing on a clock.
//   - A READ THAT WAS ON ITS WAY while the dock wrote is not taken, since it may be from before the write, and is
//     made again (`linesRead`).
//
// WHAT ANOTHER TAB OF THE SAME PERSON WROTE is not in it until the next read here: the supervisor's list tells
// nobody that it changed (its store has no word for that, unlike the background switches'), and nothing looks
// again by itself.
//
// (This file imports nothing but a type: hosts-lines.faults.mjs runs its tests beside copies of it.)
import type { OutsideLine } from "./hosts-core";

export type Lines = {
    /** The account the lines are of ("": nothing was read yet). */
    as: string;
    /** How many apps the dock had when the list was last asked for. */
    apps: number;
    /** By the dock's order of its apps, then the plugin, then the host: as a read brings them. */
    lines: OutsideLine[];
    /** How many lines the dock wrote or took back since the account's first read: a read that began at another count is not taken. */
    wrote: number;
};
export const NO_LINES: Lines = { as: "", apps: -1, lines: [], wrote: 0 };

/** Whether the list has to be read before Settings draws it for `who`, who has `apps` apps. */
export const linesWanted = (kept: Lines, who: string, apps: number): boolean => kept.as !== who || kept.apps !== apps;

/** A read begins. What was read for the same account stays in sight meanwhile; another account's does not. */
export const linesAsked = (kept: Lines, who: string, apps: number): Lines => (kept.as === who ? { ...kept, apps } : { as: who, apps, lines: [], wrote: 0 });

/**
 * A read's answer (`asked`: the list as `linesAsked` left it when that read began). Taken, unless the account
 * changed meanwhile (dropped) or the dock wrote or took back a line meanwhile (`again`: the read is to be made again).
 */
export const linesRead = (kept: Lines, asked: Lines, lines: OutsideLine[]): { kept: Lines; again: boolean } => {
    if (kept.as !== asked.as) return { kept, again: false };
    if (kept.wrote !== asked.wrote) return { kept, again: true };
    return { kept: { ...kept, lines }, again: false };
};

const same = (a: { app: string; via: string; host: string }, b: { app: string; via: string; host: string }) => a.app === b.app && a.via === b.via && a.host === b.host;

/**
 * The supervisor wrote `line` for `who` at the dock's asking. `order`: the dock's apps, as a read asks for them.
 * Nothing changes for an account the list was not read for: its first read brings the line.
 */
export const linesWith = (kept: Lines, who: string, line: OutsideLine, order: string[]): Lines => {
    if (kept.as !== who) return kept;
    const lines = kept.lines.some((l) => same(l, line)) ? kept.lines : [...kept.lines, line];
    const at = (app: string) => (order.includes(app) ? order.indexOf(app) : order.length);
    const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
    return { ...kept, lines: [...lines].sort((a, b) => at(a.app) - at(b.app) || byText(a.app, b.app) || byText(a.via, b.via) || byText(a.host, b.host)), wrote: kept.wrote + 1 };
};

/** The supervisor took `line` off `who`'s list at the dock's asking: exactly that app, plugin and host. */
export const linesWithout = (kept: Lines, who: string, line: { app: string; via: string; host: string }): Lines =>
    kept.as === who ? { ...kept, lines: kept.lines.filter((l) => !same(l, line)), wrote: kept.wrote + 1 } : kept;
