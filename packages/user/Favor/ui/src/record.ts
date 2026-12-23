// What the plugin gave, as the page holds it. The plugin names a unit by
// its code and gives an amount as a whole number of the unit's smallest
// steps, which in a page's JSON is a number or, beyond what a number holds
// exactly, its digits as text (plugin.ts). Here every amount is a BigInt,
// and each record carries what an amount of its unit is written with (the
// unit's letters and its places, from the plugin's `units()`), so that a
// screen needs nothing else to say a figure. This is the one place the
// plugin's records are read; nothing is worked out here.
import { steps } from "./goodwill.mjs";
import type * as plugin from "./plugin";

/** What a figure is written with: the unit's code, its letters and its decimal places. */
export type Counted = { unit: number; letters: string; places: number };

export type Tie = Counted & {
    peer: string;
    shown_to_you: bigint;
    shown_by_you: bigint;
    you_extend: bigint;
    they_extend: bigint;
    can_flow_to_you: bigint;
    can_flow_to_them: bigint;
    your_fee_ppm: number;
    their_fee_ppm: number;
    your_forwarding: boolean;
    their_forwarding: boolean;
};

export type Entry = Counted & {
    id: bigint;
    /** One of seven numbers (words.ts, `KIND`). */
    kind: number;
    peer: string;
    amount: bigint;
    from: string;
    to: string;
    received: bigint;
    sent: bigint;
    earned: bigint;
    memo: string;
    time: number;
};

export type Request = Counted & {
    /** Its name, as hex digits in lower case: how the page shows one and hands it back. */
    hash: string;
    /** 0: any amount. */
    amount: bigint;
    expires_at: number;
    from: string;
    /** As hex digits in lower case; null: this device does not have it. */
    secret: string | null;
};

/**
 * What an amount of the unit `code` is written with, among the plugin's `units`. A code the plugin's own units do
 * not have is written by its number, in whole steps: no letters and no places are made up for it.
 */
export const counted = (units: ReadonlyMap<number, plugin.Unit>, code: number): Counted => {
    const unit = units.get(code);
    return unit ? { unit: code, letters: unit.letters, places: unit.places } : { unit: code, letters: `#${code}`, places: 0 };
};

export const tieOf = (tie: plugin.Tie, unit: Counted): Tie => ({
    ...unit,
    peer: tie.peer,
    shown_to_you: steps(tie.shown_to_you),
    shown_by_you: steps(tie.shown_by_you),
    you_extend: steps(tie.you_extend),
    they_extend: steps(tie.they_extend),
    can_flow_to_you: steps(tie.can_flow_to_you),
    can_flow_to_them: steps(tie.can_flow_to_them),
    your_fee_ppm: tie.your_fee_ppm,
    their_fee_ppm: tie.their_fee_ppm,
    your_forwarding: tie.your_forwarding,
    their_forwarding: tie.their_forwarding,
});

export const entryOf = (entry: plugin.Entry, unit: Counted): Entry => ({
    ...unit,
    id: steps(entry.id),
    kind: entry.kind,
    peer: entry.peer,
    amount: steps(entry.amount),
    from: entry.from,
    to: entry.to,
    received: steps(entry.received),
    sent: steps(entry.sent),
    earned: steps(entry.earned),
    memo: entry.memo,
    time: entry.time,
});

export const requestOf = (request: plugin.Request, unit: Counted): Request => ({
    ...unit,
    hash: request.hash.toLowerCase(),
    amount: steps(request.amount),
    expires_at: request.expires_at,
    from: request.from,
    secret: request.secret === null ? null : request.secret.toLowerCase(),
});
