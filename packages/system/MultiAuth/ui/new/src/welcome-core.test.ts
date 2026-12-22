// What the app's first page shows for each answer of what it watches (welcome-core.ts): the state of the page, the
// rows and their counts, and how much of the welcome is drawn.
//
// (Every check is `expect.soft`: a test goes on after one that fails, so that a fault shows every check it breaks.)
import { describe, expect, it } from "vitest";

import type { Group, Invite, Waiting } from "./hooks";
import { type Known, LOADING, type Page, after, pageOf, rowOf, waitsOf, welcomeOf } from "./welcome-core";

const waiting = (id: number, flags: Partial<Waiting> = {}): Waiting => ({ id, proposer: "bob2", reason: "", approvals: 1, needed: 2, yours: false, ready: false, sendable: false, ...flags });
const group = (account: string, more: Partial<Group> = {}): Group => ({ account, pending: false, people: ["alice1", "bob2", "carol3"], invited: [], needed: 2, approvers: 3, waiting: [], ...more });
const invite = (account: string): Invite => ({ account, by: "bob2", people: ["bob2", "dave4"], needed: 2, approvers: 2, pending: "" });
const read = <T>(data: T, live = true): Known<T> => ({ at: "read", data, live });
const UNREAD = { at: "unread", why: "The network did not answer." } as const;

describe("what is known after an answer", () => {
    it("is what the answer holds, live as the answer says", () => {
        expect.soft(after(LOADING, { pending: false, followed: true, data: ["team7"] })).toEqual({ at: "read", data: ["team7"], live: true });
        expect.soft(after(LOADING, { pending: false, followed: false, data: ["team7"] })).toEqual({ at: "read", data: ["team7"], live: false });
        // (A later answer takes the place of the one before.)
        expect.soft(after(read(["team7"]), { pending: false, followed: true, data: [] })).toEqual({ at: "read", data: [], live: true });
    });

    it("is unread, with the reason, where the first answer could not be read", () => {
        expect.soft(after(LOADING, { pending: false, followed: false, error: "The network did not answer." })).toEqual(UNREAD);
        expect.soft(after<string[]>(UNREAD, { pending: false, followed: false })).toEqual({ at: "unread", why: "" });
    });

    it("keeps the last answer that could be read, no longer live", () => {
        expect.soft(after(read(["team7"]), { pending: false, followed: true, error: "The network did not answer." })).toEqual({ at: "read", data: ["team7"], live: false });
    });
});

describe("a row", () => {
    it("counts what is the person's to approve and what is theirs to send, each once, and nothing that waits for others", () => {
        const row = rowOf(
            group("team7", {
                waiting: [
                    waiting(7, { yours: true }),
                    waiting(8, { yours: true }),
                    // (Ready, and still approvable by the person: it is to be sent, not to be approved.)
                    waiting(9, { yours: true, ready: true, sendable: true }),
                    // (Ready, and somebody else's to send.)
                    waiting(10, { ready: true }),
                    // (The person approved it already: it waits for the others.)
                    waiting(11),
                ],
            }),
        );
        expect.soft([row.toApprove, row.toSend]).toEqual([2, 1]);
        expect.soft(waitsOf(row)).toEqual([
            { kind: "approve", words: "2 to approve" },
            { kind: "send", words: "1 to send" },
        ]);
    });

    it("says nothing where nothing waits for the person", () => {
        const row = rowOf(group("garden2", { waiting: [waiting(11), waiting(12, { ready: true })] }));
        expect.soft([row.toApprove, row.toSend]).toEqual([0, 0]);
        expect.soft(waitsOf(row)).toEqual([]);
        expect.soft(waitsOf(rowOf(group("garden2", { waiting: [waiting(13, { ready: true, sendable: true })] })))).toEqual([{ kind: "send", words: "1 to send" }]);
    });

    it("leads to what waits for the person, and to the account's people where nothing does", () => {
        expect.soft(rowOf(group("team7", { waiting: [waiting(7, { yours: true })] })).tab).toBe("waiting");
        expect.soft(rowOf(group("team7", { waiting: [waiting(9, { ready: true, sendable: true })] })).tab).toBe("waiting");
        expect.soft(rowOf(group("team7", { waiting: [waiting(11), waiting(10, { ready: true })] })).tab).toBe("people");
        expect.soft(rowOf(group("team7")).tab).toBe("people");
    });

    it("has the account, its N of M, and whether it is being made", () => {
        expect.soft(rowOf(group("book-club9", { needed: 3, approvers: 5 }))).toMatchObject({ account: "book-club9", needed: 3, of: 5, making: false });
        expect.soft(rowOf(group("book-club9", { pending: true, needed: 0, approvers: 0 }))).toMatchObject({ account: "book-club9", needed: 0, of: 0, making: true });
    });
});

describe("the page", () => {
    const groups = [group("team7"), group("garden2"), group("book-club9")];

    it("is loading until both have answered", () => {
        expect.soft(pageOf(LOADING, LOADING)).toEqual({ at: "loading" });
        expect.soft(pageOf(read(groups), LOADING)).toEqual({ at: "loading" });
        expect.soft(pageOf(LOADING, read([invite("bakery5")]))).toEqual({ at: "loading" });
    });

    it("is unread where either could not be read, and never in none", () => {
        expect.soft(pageOf(UNREAD, read<Invite[]>([]))).toEqual({ at: "unread" });
        expect.soft(pageOf(read<Group[]>([]), UNREAD)).toEqual({ at: "unread" });
        expect.soft(pageOf(read(groups), UNREAD)).toEqual({ at: "unread" });
        expect.soft(pageOf(UNREAD, LOADING)).toEqual({ at: "unread" });
        expect.soft(pageOf(LOADING, UNREAD)).toEqual({ at: "unread" });
    });

    it("is in none only where both were read and both are empty", () => {
        expect.soft(pageOf(read<Group[]>([]), read<Invite[]>([]))).toEqual({ at: "none" });
        expect.soft(pageOf(read<Group[]>([]), read([invite("bakery5")])).at).toBe("some");
        expect.soft(pageOf(read([group("team7")]), read<Invite[]>([])).at).toBe("some");
    });

    it("has the accounts in the order they were handed over, and the invitations", () => {
        const page = pageOf(read(groups), read([invite("bakery5")]));
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        // (team7, garden2, book-club9: neither the alphabet's order nor its reverse.)
        expect.soft(page.rows.map((row) => row.account)).toEqual(["team7", "garden2", "book-club9"]);
        expect.soft(page.invites.map((one) => one.account)).toEqual(["bakery5"]);
    });

    it("is live only where both are", () => {
        const live = (shared: boolean, invites: boolean) => {
            const page = pageOf(read(groups, shared), read<Invite[]>([], invites));
            return page.at === "some" && page.live;
        };
        expect.soft([live(true, true), live(false, true), live(true, false)]).toEqual([true, false, false]);
    });
});

describe("the welcome", () => {
    const some = (rows: Group[], invites: Invite[]): Page => ({ at: "some", rows: rows.map(rowOf), invites, live: true });

    it("is whole where the person is in no shared account, invited or not", () => {
        expect.soft(welcomeOf({ at: "none" })).toBe("whole");
        expect.soft(welcomeOf(some([], [invite("bakery5")]))).toBe("whole");
    });

    it("is a slim strip where they are in one, and while that is not known", () => {
        expect.soft(welcomeOf(some([group("team7")], []))).toBe("slim");
        expect.soft(welcomeOf(some([group("team7")], [invite("bakery5")]))).toBe("slim");
        expect.soft(welcomeOf({ at: "loading" })).toBe("slim");
        expect.soft(welcomeOf({ at: "unread" })).toBe("slim");
    });
});
