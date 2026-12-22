// WHAT THE APP'S FIRST PAGE SHOWS, as plain functions (welcome.ts draws by them and decides nothing itself).
//
// The page watches two things (hooks.ts): the shared accounts the person is in (`watchShared`) and the shared
// accounts they are invited to (`invites.watch`). Each is NOT KNOWN YET, COULD NOT BE READ, or WAS READ, and the
// three never look alike:
//
//   loading   one of the two has not answered yet
//   unread    one of the two could not be read, and nothing of it was read before: "Not available", with Refresh.
//             NEVER DRAWN AS "IN NONE": that a list could not be read says nothing of what is in it.
//   none      both were read, and the person is in no shared account and invited to none: the welcome is the page
//   some      the invitations, then the person's shared accounts, one row each
//
// A ROW says the account, its "N of M", and WHAT WAITS THERE FOR THIS PERSON'S OWN PRESS, as counts: proposals that
// are theirs to approve, and proposals that have their approvals and are theirs to send. What waits for somebody
// else is not counted: the account's own page shows it. THE ROWS ARE IN THE ORDER THEY WERE HANDED OVER: nothing
// here sorts.
import type { Group, Invite, Live } from "./hooks";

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

/** One of the person's shared accounts, as its row says it. */
export type Row = {
    account: string;
    /** It is being made: the network has not confirmed it yet. Such a row leads nowhere. */
    making: boolean;
    /** "N of M". `of` 0: its people are not shown to the person, and no rule is drawn. */
    needed: number;
    of: number;
    /** Proposals that wait for the person's approval. */
    toApprove: number;
    /** Proposals that have their approvals and are the person's to send. */
    toSend: number;
    /** Where the row leads on the account's own page: to what waits for the person, where something does. */
    tab: "people" | "waiting";
};

export const rowOf = (group: Group): Row => {
    // (One that is ready is to be sent, whoever still could approve it: it is counted once.)
    const toSend = group.waiting.filter((one) => one.sendable).length;
    const toApprove = group.waiting.filter((one) => one.yours && !one.sendable).length;
    return { account: group.account, making: group.pending, needed: group.needed, of: group.approvers, toApprove, toSend, tab: toApprove + toSend > 0 ? "waiting" : "people" };
};

/** A row's counts in words, the person's approval first; none: nothing waits there for them. */
export const waitsOf = (row: Row): { kind: "approve" | "send"; words: string }[] => [
    ...(row.toApprove > 0 ? [{ kind: "approve" as const, words: `${row.toApprove} to approve` }] : []),
    ...(row.toSend > 0 ? [{ kind: "send" as const, words: `${row.toSend} to send` }] : []),
];

export type Page = { at: "loading" } | { at: "unread" } | { at: "none" } | { at: "some"; rows: Row[]; invites: Invite[]; live: boolean };

export const pageOf = (shared: Known<Group[]>, invites: Known<Invite[]>): Page => {
    if (shared.at === "unread" || invites.at === "unread") return { at: "unread" };
    if (shared.at === "loading" || invites.at === "loading") return { at: "loading" };
    if (!shared.data.length && !invites.data.length) return { at: "none" };
    return { at: "some", rows: shared.data.map(rowOf), invites: invites.data, live: shared.live && invites.live };
};

/**
 * HOW MUCH OF THE WELCOME IS DRAWN. Whole, where the person is known to be in no shared account (invited or not):
 * it is then what the page is for. A slim strip under the list otherwise, also while the list is not known.
 */
export const welcomeOf = (page: Page): "whole" | "slim" => (page.at === "none" || (page.at === "some" && !page.rows.length) ? "whole" : "slim");
