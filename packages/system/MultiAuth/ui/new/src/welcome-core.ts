// WHAT THE APP'S FIRST PAGE SHOWS, as plain functions (welcome.ts draws by them and decides nothing itself).
//
// The page watches two things (hooks.ts): the accounts the person controls (`watchShared`: one that only they run
// is among them) and the accounts they are invited to (`invites.watch`). Each is NOT KNOWN YET, COULD NOT BE READ,
// or WAS READ, and the three never look alike. And it keeps one thing of its own: THE ACCOUNTS IT WAS ASKED TO MAKE
// that the network has not answered for yet, or refused (`Making`).
//
//   loading   one of the two has not answered yet
//   unread    one of the two could not be read, and nothing of it was read before: "Not available", with Refresh.
//             NEVER DRAWN AS "NONE": that a list could not be read says nothing of what is in it.
//   none      both were read, the person has no account here and is invited to none, and none is being made: the
//             welcome is the page
//   some      the invitations, then the person's accounts, one row each
// (Where the list is not known, what the page was asked to make is a row all the same.)
//
// A ROW says the account, WHO RUNS IT, and WHAT WAITS THERE FOR THIS PERSON'S OWN PRESS, as counts: proposals that
// are theirs to approve, and proposals that have their approvals and are theirs to send. What waits for somebody
// else is not counted: the account's own page shows it.
//
// WHO RUNS IT (`Runs`). An account one person runs is said as that person: "Only you". NEVER "1 of 1", and nothing
// of approving. Several people are "N of M". WHAT THE ACCOUNT IS UNDERNEATH (`Group.kind`) IS NOT READ HERE: an
// account one person runs reads the same whichever it is.
//
// A ROW IS MADE, BEING MADE, OR REFUSED. One that is being made leads nowhere yet. One the network refused says so
// in its own place, with why, and is never drawn as made.
//
// WHAT THE PAGE WAS ASKED TO MAKE COMES FIRST, in the order asked: it is what the person just did, and is in the
// window as they come back to the list. THEN THE ROWS IN THE ORDER THEY WERE HANDED OVER: nothing here sorts. (An
// account that is made is one of those from then on.)
import type { Draft, Group, Invite, Live } from "./hooks";

/** What is known of something watched. */
export type Known<T> = { at: "loading" } | { at: "unread"; why: string } | { at: "read"; data: T; live: boolean };

export const LOADING = { at: "loading" } as const;

/**
 * What is known after one more answer. An answer that could not be read leaves the last one that could, which is
 * then as of before (not live); where there was none, it is unread.
 */
export const after = <T>(before: Known<T>, item: Live<T>): Known<T> => {
    if (item.data !== undefined) return { at: "read", data: item.data, live: item.followed };
    if (before.at === "read") return { ...before, live: false };
    return { at: "unread", why: item.error ?? "" };
};

// ---------------------------------------------------------------- what the page was asked to make

/** An account the page was asked to make: on its way (`refused` null), or refused (why, in the network's words). */
export type Making = { draft: Draft; refused: string | null };

const onItsWay = (one: Making) => one.refused === null;

/** Whether `name` is on its way: it is not asked for a second time. */
export const isMaking = (list: Making[], name: string): boolean => list.some((one) => onItsWay(one) && one.draft.name === name);

/**
 * `list` with `draft` on its way. It takes the place of the refused one named `replaces` (the one it is sent again
 * in place of, with another name perhaps), or of a refused one of its own name; with neither it is the last. ONE
 * ROW A NAME: a refused one of the new name is gone either way.
 */
export const started = (list: Making[], draft: Draft, replaces = ""): Making[] => {
    const next: Making = { draft, refused: null };
    const refusedAt = (name: string) => list.findIndex((one) => !onItsWay(one) && one.draft.name === name);
    const at = replaces && refusedAt(replaces) >= 0 ? refusedAt(replaces) : refusedAt(draft.name);
    const stays = (one: Making, i: number) => i !== at && (onItsWay(one) || one.draft.name !== draft.name);
    return at < 0 ? [...list.filter(stays), next] : list.flatMap((one, i) => (i === at ? [next] : stays(one, i) ? [one] : []));
};

/**
 * `list` after the network answered for `name`: it has it (`refused` null: the page keeps nothing of it, the row
 * is the one handed over from now), or refused it (it stays where it is, saying why).
 */
export const answered = (list: Making[], name: string, refused: string | null): Making[] =>
    list.flatMap((one) => (!onItsWay(one) || one.draft.name !== name ? [one] : refused === null ? [] : [{ ...one, refused }]));

/** `list` without the refused one named `name`: the person took it off. One on its way is not theirs to take off. */
export const removed = (list: Making[], name: string): Making[] => list.filter((one) => onItsWay(one) || one.draft.name !== name);

// ---------------------------------------------------------------- a row

/** Who runs an account, as its row says it. */
export type Runs =
    /** The person, alone. `invited`: how many they asked in who have not accepted yet. */
    | { by: "you"; invited: number }
    /** One other person, alone (the person only looks). */
    | { by: "one"; who: string }
    /** Several: "N of M". */
    | { by: "some"; needed: number; of: number }
    /** Its people are not shown to the person: nothing is drawn. */
    | { by: "unknown" };

export const runsOf = (group: Pick<Group, "people" | "invited" | "needed" | "approvers">, me: string): Runs => {
    if (group.approvers > 1) return { by: "some", needed: group.needed, of: group.approvers };
    const one = group.approvers === 1 ? group.people[0] : undefined;
    if (!one) return { by: "unknown" };
    return one === me ? { by: "you", invited: group.invited.length } : { by: "one", who: one };
};

/** Who runs it, in words; "": nothing is said. One person is said as that person, never as "1 of 1". */
export const runsWords = (runs: Runs): string => {
    if (runs.by === "you") return runs.invited ? `You · ${runs.invited} invited` : "Only you";
    if (runs.by === "one") return `Only @${runs.who}`;
    return runs.by === "some" ? `${runs.needed} of ${runs.of}` : "";
};

/** One of the person's accounts, as its row says it. */
export type Row = {
    account: string;
    /** "making": the network has not confirmed it yet, and the row leads nowhere. "refused": it was not made. */
    state: "made" | "making" | "refused";
    /** Refused: why, in the network's words. */
    why: string;
    runs: Runs;
    /** Proposals that wait for the person's approval. */
    toApprove: number;
    /** Proposals that have their approvals and are the person's to send. */
    toSend: number;
    /** Where the row leads on the account's own page: to what waits for the person, where something does. */
    tab: "people" | "waiting";
};

export const rowOf = (group: Group, me: string): Row => {
    // (One that is ready is to be sent, whoever still could approve it: it is counted once.)
    const toSend = group.waiting.filter((one) => one.sendable).length;
    const toApprove = group.waiting.filter((one) => one.yours && !one.sendable).length;
    return { account: group.account, state: group.pending ? "making" : "made", why: "", runs: runsOf(group, me), toApprove, toSend, tab: toApprove + toSend > 0 ? "waiting" : "people" };
};

/** The row of an account the page was asked to make: it says who will run it as the made one will. */
export const makingRow = (one: Making, me: string): Row => ({
    account: one.draft.name,
    state: one.refused === null ? "making" : "refused",
    why: one.refused ?? "",
    // (Whoever makes it is in it at once and alone; the others are invited.)
    runs: { by: "you", invited: one.draft.people.filter((person) => person !== me).length },
    toApprove: 0,
    toSend: 0,
    tab: "people",
});

/** A row's counts in words, the person's approval first; none: nothing waits there for them. */
export const waitsOf = (row: Row): { kind: "approve" | "send"; words: string }[] => [
    ...(row.toApprove > 0 ? [{ kind: "approve" as const, words: `${row.toApprove} to approve` }] : []),
    ...(row.toSend > 0 ? [{ kind: "send" as const, words: `${row.toSend} to send` }] : []),
];

// ---------------------------------------------------------------- the page

/** `rows` where the list is not known: what the page was asked to make. */
export type Page = { at: "loading"; rows: Row[] } | { at: "unread"; rows: Row[] } | { at: "none" } | { at: "some"; rows: Row[]; invites: Invite[]; live: boolean };

export const pageOf = (shared: Known<Group[]>, invites: Known<Invite[]>, makings: Making[], me: string): Page => {
    const handed = shared.at === "read" ? shared.data : [];
    // (What the network has is drawn as handed over. Until then the row is the page's own: also where the list
    // already names it as being made.)
    const made = new Set(handed.filter((group) => !group.pending).map((group) => group.account));
    const asked = makings.filter((one) => !made.has(one.draft.name));
    const own = asked.map((one) => makingRow(one, me));
    if (shared.at === "unread" || invites.at === "unread") return { at: "unread", rows: own };
    if (shared.at === "loading" || invites.at === "loading") return { at: "loading", rows: own };
    const rows = [...own, ...handed.filter((group) => !asked.some((one) => one.draft.name === group.account)).map((group) => rowOf(group, me))];
    if (!rows.length && !invites.data.length) return { at: "none" };
    return { at: "some", rows, invites: invites.data, live: shared.live && invites.live };
};

/**
 * HOW MUCH OF THE WELCOME IS DRAWN. Whole, where the person is known to have no account here (invited or not): it
 * is then what the page is for. A slim strip under the list otherwise, also while the list is not known.
 */
export const welcomeOf = (page: Page): "whole" | "slim" => (page.at === "none" || (page.at === "some" && !page.rows.length) ? "whole" : "slim");
