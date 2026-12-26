// People, from ties. The plugin gives one row for each person AND
// denomination; the page shows PEOPLE, each with every denomination they
// share with you, and never hides one behind a choice of denomination.
import type { Entry, Tie } from "./record";
import { KIND, isZero } from "./words";

export type Mark = "invited-you" | "you-invited" | "";
export const MARK_WORDS: Record<Mark, string> = { "invited-you": "Invited you", "you-invited": "You invited", "": "" };

export type PersonRow = {
    account: string;
    /** Their ties with you: one for each denomination, by denomination. */
    ties: Tie[];
    mark: Mark;
};

/** The invite marks the loaded history bears out: who invited you, and whom you invited. */
export const marksOf = (history: Entry[]): Map<string, Mark> => {
    const marks = new Map<string, Mark>();
    for (const entry of history) {
        if (entry.kind === KIND.INVITE_SHOWN_TO_YOU) marks.set(entry.peer, "invited-you");
        else if (entry.kind === KIND.INVITE_SHOWN_BY_YOU && !marks.has(entry.peer)) marks.set(entry.peer, "you-invited");
    }
    return marks;
};

/**
 * The ties as people: one row for each account, with all its denominations. Who invited you comes first, then the
 * people with something on record or good will either way, then the rest; by account within each.
 */
export const peopleOf = (ties: Tie[], history: Entry[] = []): PersonRow[] => {
    const marks = marksOf(history);
    const rows = new Map<string, PersonRow>();
    for (const tie of ties) {
        let row = rows.get(tie.peer);
        if (!row) rows.set(tie.peer, (row = { account: tie.peer, ties: [], mark: marks.get(tie.peer) ?? "" }));
        row.ties.push(tie);
    }
    const rank = (row: PersonRow) => (row.mark === "invited-you" ? 0 : row.ties.some(live) ? 1 : 2);
    return [...rows.values()]
        .map((row) => ({ ...row, ties: [...row.ties].sort((a, b) => a.letters.localeCompare(b.letters)) }))
        .sort((a, b) => rank(a) - rank(b) || a.account.localeCompare(b.account));
};

/** A tie with anything in it: a favor on record, or good will either way. */
export const live = (tie: Tie): boolean => ![tie.shown_to_you, tie.shown_by_you, tie.you_extend, tie.they_extend].every(isZero);

/**
 * The entries that are about `account`: the ones it is the other person of, and the favors between others that
 * reached you from it or went on to it.
 */
export const historyWith = (history: Entry[], account: string): Entry[] =>
    history.filter((entry) => entry.peer === account || entry.from === account || entry.to === account);

/** Every account a list of ties and entries names, once each, in the order met. */
export const accountsIn = (ties: Tie[], history: Entry[] = []): string[] => {
    const seen = new Set<string>();
    for (const tie of ties) seen.add(tie.peer);
    for (const entry of history) for (const name of [entry.peer, entry.from, entry.to]) if (name) seen.add(name);
    return [...seen];
};
