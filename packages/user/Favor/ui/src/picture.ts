// The account's picture of Favor as the drawn screens take it (screens.tsx): the units, the ties and the history,
// typed as the plugin's live queries give them (client-plugin/api/schema.graphql). A unit is its code; an amount
// is a whole number of the unit's smallest steps, a bigint here. Nothing here asks anything of the plugin, and no
// text becomes a number here: what a person types is read in one place (draw.ts `typed`).
import { type Drawn, type Reach, halfOf, reach, written } from "./draw";

/** One of the built-in units, as the plugin's `units` gives it. */
export type Unit = { code: number; letters: string; name: string; places: number };

/** You and one other person, in one unit: the schema's `Tie`. */
export type Tie = Drawn & {
    peer: string;
    unit: number;
    canFlowToYou: bigint;
    canFlowToThem: bigint;
    /** What you keep of a favor you pass on to them, in millionths; and they of one they pass on to you. */
    yourFeePpm: number;
    theirFeePpm: number;
    yourForwarding: boolean;
    theirForwarding: boolean;
    /** It includes something you did here that the chain has not yet said. */
    pending: boolean;
};

/** Something that was recorded for you: the schema's `Entry`. */
export type Entry = {
    id: bigint;
    kind: number;
    unit: number;
    peer: string;
    amount: bigint;
    from: string;
    to: string;
    received: bigint;
    sent: bigint;
    earned: bigint;
    memo: string;
    time: number;
    pending: boolean;
};

/**
 * The kinds of an entry: the numbers of `favor_core::entry::Kind`, all seven. A number that is none of them is no
 * kind: the plugin's read fails on such an entry (`NO_SUCH_KIND`), so none reaches a page.
 */
export const KIND = { shownToYou: 1, shownByYou: 2, passedOn: 3, returnRecorded: 4, returned: 5, inviteShownToYou: 6, inviteShownByYou: 7 } as const;

/**
 * The unit of a code. A code the table does not have (a service newer than this page) is still drawn: by its
 * number, with no places, so that nothing recorded is hidden and no figure is made up.
 */
export const unitOf = (units: ReadonlyMap<number, Unit>, code: number): Unit => units.get(code) ?? { code, letters: `#${code}`, name: `unit ${code}`, places: 0 };

/** "30.00 USD": an amount with its unit's letters, by the one rule (draw.ts `written`). */
export const amountOf = (amount: bigint, unit: Pick<Unit, "letters" | "places">): string => `${written(amount, unit.places)} ${unit.letters}`;

/** What an empty ring or lane holds where no tie of the unit reaches either way: a hundred of the unit. */
export const hundredOf = (unit: Pick<Unit, "places">): bigint => 100n * 10n ** BigInt(unit.places);

const reaches = (ties: Tie[]): Reach[] => ties.map((tie) => reach(tie));

/** The ties of one unit: what the screen of people draws to one scale. */
export type Group = {
    unit: Unit;
    /** What half a ring stands for among these: the largest side of any of them (draw.ts `halfOf`). */
    half: bigint;
    /** By account. */
    ties: Tie[];
};

/**
 * The ties as the screen of people draws them: a group for each unit, by the unit's letters, the people of each
 * by account. A place on the screen is a person's own: it does not move when an amount does.
 */
export function groupsOf(ties: Tie[], units: ReadonlyMap<number, Unit>): Group[] {
    const by = new Map<number, Tie[]>();
    for (const tie of ties) by.set(tie.unit, [...(by.get(tie.unit) ?? []), tie]);
    return [...by.entries()]
        .map(([code, of]) => {
            const unit = unitOf(units, code);
            return { unit, half: halfOf(reaches(of), hundredOf(unit)), ties: [...of].sort((a, b) => a.peer.localeCompare(b.peer)) };
        })
        .sort((a, b) => a.unit.letters.localeCompare(b.unit.letters) || a.unit.code - b.unit.code);
}

/** One person's tie in one unit, with what its lane holds where it reaches neither way. */
export type With = { unit: Unit; tie: Tie; empty: bigint };

/**
 * One person's ties, a unit each, by the unit's letters. `empty`: what the largest side among ALL your ties of
 * that unit is (a hundred of the unit where there is none), so that an empty lane has the size your others suggest.
 */
export const tiesWith = (ties: Tie[], peer: string, units: ReadonlyMap<number, Unit>): With[] =>
    groupsOf(ties, units).flatMap(({ unit, half, ties: of }) => of.filter((tie) => tie.peer === peer).map((tie) => ({ unit, tie, empty: half })));

/** A tie that does not exist yet, between you and `peer` in a unit: what a first pull of the knob starts from. */
export const noTie = (peer: string, unit: number): Tie => ({
    peer,
    unit,
    shownToYou: 0n,
    shownByYou: 0n,
    youExtend: 0n,
    theyExtend: 0n,
    canFlowToYou: 0n,
    canFlowToThem: 0n,
    yourFeePpm: 0,
    theirFeePpm: 0,
    yourForwarding: true,
    theirForwarding: true,
    pending: false,
});

// ---- what you keep of a favor you pass on --------------------------------------------------------------------------

/** A whole of millionths: 100%. */
export const WHOLE_PPM = 1_000_000;

/** "1" of 10000 millionths, "0.25" of 2500: a part as a percentage, exactly, with no trailing zeros. */
export function percentOf(ppm: number): string {
    const digits = Math.trunc(ppm).toString().padStart(5, "0");
    const fraction = digits.slice(digits.length - 4).replace(/0+$/, "");
    return `${digits.slice(0, digits.length - 4)}${fraction ? `.${fraction}` : ""}`;
}

/** What a person typed as a percentage, in millionths; `null`: not a part between 0% and 100% with at most 4 places. */
export function ppmTyped(text: string): number | null {
    const m = /^(\d{1,3})(?:\.(\d{1,4}))?$/.exec(text.trim());
    if (!m) return null;
    const ppm = Number(m[1]) * 10_000 + Number((m[2] ?? "").padEnd(4, "0") || "0");
    return ppm > WHOLE_PPM ? null : ppm;
}

/** How favors between others pass through a tie, said for each side; nothing for a side that extends no good will. */
export function passingOf(tie: Tie): string[] {
    const keeps = (ppm: number) => (ppm ? `${percentOf(ppm)}% of each` : "nothing");
    const said: string[] = [];
    if (tie.youExtend > 0n)
        said.push(
            tie.yourForwarding
                ? `Favors between others may pass through you toward @${tie.peer}; you keep ${keeps(tie.yourFeePpm)}.`
                : `Favors between others do not pass through you toward @${tie.peer}.`,
        );
    if (tie.theyExtend > 0n)
        said.push(
            tie.theirForwarding
                ? `Favors between others may pass through @${tie.peer} toward you; they keep ${keeps(tie.theirFeePpm)}.`
                : `Favors between others do not pass through @${tie.peer} toward you.`,
        );
    return said;
}

// ---- the history, in favor words ------------------------------------------------------------------------------------

export type Told = {
    /** What happened. */
    title: string;
    /** A second line: who recorded it, by way of whom, what was kept. Empty: none. */
    detail: string;
    /** The favor's size, with its unit. */
    amount: string;
    /** "Invite" on an invite's entry; empty otherwise. */
    mark: string;
};

/** A history entry in favor words: the same things the terminal view's sentence says, in a title and a second line. */
export function told(entry: Entry, unit: Pick<Unit, "letters" | "places">): Told {
    const amount = amountOf(entry.amount, unit);
    const at = (name: string) => `@${name}`;
    switch (entry.kind) {
        case KIND.shownToYou: {
            // What went on from you is the favor and what those on the way kept of it.
            const kept = entry.sent > entry.received ? entry.sent - entry.received : 0n;
            const way = entry.to && entry.to !== entry.peer ? `, by way of ${at(entry.to)}` : "";
            return {
                title: `Favor ${at(entry.peer)} showed you`,
                detail: `Recorded by you${way}${kept > 0n ? `; ${amountOf(kept, unit)} was kept on the way: ${amountOf(entry.sent, unit)} is on your side` : ""}`,
                amount,
                mark: "",
            };
        }
        case KIND.shownByYou:
            return {
                title: `Favor you showed ${at(entry.peer)}`,
                detail: entry.from && entry.from !== entry.peer ? `Recorded by ${at(entry.peer)}, by way of ${at(entry.from)}` : `Recorded by ${at(entry.peer)}`,
                amount,
                mark: "",
            };
        case KIND.passedOn:
            return {
                title: `Favor passed on from ${at(entry.from)} to ${at(entry.to)}`,
                detail: entry.earned > 0n ? `It went by way of you; you kept ${amountOf(entry.earned, unit)}` : "It went by way of you; you kept nothing",
                amount,
                mark: "",
            };
        case KIND.returnRecorded:
            return { title: `${at(entry.peer)} returned a favor`, detail: "Recorded by you", amount, mark: "" };
        case KIND.returned:
            return { title: `You returned a favor to ${at(entry.peer)}`, detail: `Recorded by ${at(entry.peer)}`, amount, mark: "" };
        case KIND.inviteShownToYou:
            return { title: `Favor ${at(entry.peer)} showed you`, detail: "Your invitation: the fuel and the welcome gift your account began with", amount, mark: "Invite" };
        case KIND.inviteShownByYou:
            return { title: `Favor you showed ${at(entry.peer)}`, detail: "Your invitation to them: the fuel and the welcome gift their account began with", amount, mark: "Invite" };
        default:
            // Not told as some other kind, and not as a kind of its own: the plugin hands on no such entry, and one that is here is a fault.
            throw new Error(`An entry of no kind Favor has: ${entry.kind}`);
    }
}

/** The entries that are about `account`: the ones it is the other person of, and the favors between others that reached you from it or went on to it. */
export const historyWith = (history: Entry[], account: string): Entry[] => history.filter((entry) => entry.peer === account || entry.from === account || entry.to === account);

export type Mark = "invited-you" | "you-invited" | "";
export const MARK_WORDS: Record<Mark, string> = { "invited-you": "Invited you", "you-invited": "You invited", "": "" };

/** The invite marks the held history bears out: who invited you, and whom you invited. */
export function marksOf(history: Entry[]): Map<string, Mark> {
    const marks = new Map<string, Mark>();
    for (const entry of history) {
        if (entry.kind === KIND.inviteShownToYou) marks.set(entry.peer, "invited-you");
        else if (entry.kind === KIND.inviteShownByYou && !marks.has(entry.peer)) marks.set(entry.peer, "you-invited");
    }
    return marks;
}

// ---- the rest of the picture: requests, settings, and whether it follows the chain ------------------------------------

/**
 * A request you made: the schema's `Request`. Whoever holds its secret may record one favor you showed them
 * against it, once, until it runs out. `name` is 32 bytes; `secret` is 32 bytes where THIS DEVICE made the
 * request and still keeps it, and empty otherwise. `amount` 0: any amount. `from` empty: whoever holds the secret.
 */
export type Request = { name: Uint8Array; unit: number; amount: bigint; expiresAt: number; from: string; secret: Uint8Array; pending: boolean };

/**
 * The requests the chain lists: the schema's `Requests`. `chainTime`: the chain's own time they are as of, in
 * seconds since 1970 (0: not read yet). It is the chain's, never a clock of the device.
 */
export type Requests = { rows: Request[]; more: boolean; chainTime: number };

/** Your receiving setting, and whether the network can record favors: the schema's `Settings`. */
export type Settings = { requestOnly: boolean; routingReady: boolean; pending: boolean };

/** Why what is shown does not follow the chain by itself now: the schema's `NotFollowed`. Null while it does. */
export type NotFollowed = { kind: string; text: string };

/**
 * What a screen has of one field of the picture: no answer yet, the answer, or the words the field failed with
 * (the query stays open: a later answer takes the failure's place).
 */
export type Answer<T> = { state: "unknown" } | { state: "failed"; words: string } | { state: "known"; value: T };

/**
 * Whether a listed request has run out, as far as the picture says: ONLY where the chain's own time is past its
 * last moment (the terminal view's `runs_out`: `expires_at < chain_time`). Of a request the chain's time has not
 * passed, the picture does not say; a chain time of 0 is not known yet, and says it of none. No clock of the
 * device has any part in it.
 */
export const ranOut = (request: Pick<Request, "expiresAt">, chainTime: number): boolean => request.expiresAt < chainTime;

/** Bytes as a person reads them: hex digits, two a byte, in lower case. Only a view writes them so. */
export const hexOf = (bytes: ArrayLike<number>): string => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

/**
 * What a person typed or pasted as a request's secret: exactly 64 hex digits, in either case, are its 32 bytes;
 * spaces around it are dropped. `null`: nothing was typed. `"wrong"`: something was, and it is not a secret.
 * HERE, AND NOWHERE ELSE ON THE PAGE, A SECRET IS READ FROM TEXT.
 */
export function secretTyped(text: string): Uint8Array | null | "wrong" {
    const digits = text.trim();
    if (digits === "") return null;
    if (!/^[0-9a-fA-F]{64}$/.test(digits)) return "wrong";
    return Uint8Array.from({ length: 32 }, (_, at) => parseInt(digits.slice(2 * at, 2 * at + 2), 16));
}
