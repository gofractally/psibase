// What the app's first page shows for each answer of what it watches and for what it was asked to make
// (welcome-core.ts): the state of the page, the rows, who runs each, their counts, and how much of the welcome is
// drawn.
//
// (Every check is `expect.soft`: a test goes on after one that fails, so that a fault shows every check it breaks.)
import { describe, expect, it } from "vitest";

import type { Draft, Group, Invite, Waiting } from "./hooks";
import { type Known, LOADING, type Making, type Page, after, answered, isMaking, makingRow, pageOf, removed, rowOf, runsOf, runsWords, started, waitsOf, welcomeOf } from "./welcome-core";

const ME = "alice1";
const waiting = (id: number, flags: Partial<Waiting> = {}): Waiting => ({ id, proposer: "bob2", reason: "", approvals: 1, needed: 2, yours: false, ready: false, sendable: false, ...flags });
const group = (account: string, more: Partial<Group> = {}): Group => ({ account, pending: false, people: [ME, "bob2", "carol3"], invited: [], needed: 2, approvers: 3, waiting: [], ...more });
/** An account only the person runs. */
const alone = (account: string, more: Partial<Group> = {}): Group => group(account, { people: [ME], needed: 1, approvers: 1, ...more });
const invite = (account: string): Invite => ({ account, by: "bob2", people: ["bob2", "dave4"], needed: 2, approvers: 2, pending: "" });
const read = <T>(data: T, live = true): Known<T> => ({ at: "read", data, live });
const UNREAD = { at: "unread", why: "The network did not answer." } as const;
const draft = (name: string, people: string[] = [ME]): Draft => ({ name, people, needed: people.length > 1 ? 2 : 1 });
const onItsWay = (name: string, people?: string[]): Making => ({ draft: draft(name, people), refused: null });
const refused = (name: string, why = "The name is already taken."): Making => ({ draft: draft(name), refused: why });
const names = (list: Making[]) => list.map((one) => `${one.draft.name}${one.refused === null ? "" : " (refused)"}`);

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

describe("who runs an account", () => {
    it("is said as the person where only they run it: never as a number of approvals", () => {
        expect.soft(runsOf(alone("savings2"), ME)).toEqual({ by: "you", invited: 0 });
        expect.soft(runsWords(runsOf(alone("savings2"), ME))).toBe("Only you");
    });

    it("says how many the person asked in who have not accepted, while they still run it alone", () => {
        expect.soft(runsOf(alone("bakery5", { invited: ["bob2", "carol3"] }), ME)).toEqual({ by: "you", invited: 2 });
        expect.soft(runsWords({ by: "you", invited: 2 })).toBe("You · 2 invited");
    });

    it("is said as that person where one other runs it alone and the person only looks", () => {
        expect.soft(runsOf(alone("solo3", { people: ["bob2"] }), ME)).toEqual({ by: "one", who: "bob2" });
        expect.soft(runsWords({ by: "one", who: "bob2" })).toBe("Only @bob2");
    });

    it("is N of M where several run it", () => {
        expect.soft(runsOf(group("book-club9", { needed: 3, approvers: 5 }), ME)).toEqual({ by: "some", needed: 3, of: 5 });
        expect.soft(runsWords({ by: "some", needed: 3, of: 5 })).toBe("3 of 5");
    });

    it("is not said where its people are not shown to the person", () => {
        expect.soft(runsOf(group("hidden4", { people: [], needed: 0, approvers: 0 }), ME)).toEqual({ by: "unknown" });
        expect.soft(runsWords({ by: "unknown" })).toBe("");
    });

    it("is the same whichever kind the account is underneath", () => {
        const light = rowOf(alone("savings2", { kind: "one-owner" }), ME);
        expect.soft(rowOf(alone("savings2", { kind: "shared" }), ME)).toEqual(light);
        expect.soft(rowOf(alone("savings2"), ME)).toEqual(light);
        expect.soft(light.runs).toEqual({ by: "you", invited: 0 });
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
            ME,
        );
        expect.soft([row.toApprove, row.toSend]).toEqual([2, 1]);
        expect.soft(waitsOf(row)).toEqual([
            { kind: "approve", words: "2 to approve" },
            { kind: "send", words: "1 to send" },
        ]);
    });

    it("says nothing where nothing waits for the person", () => {
        const row = rowOf(group("garden2", { waiting: [waiting(11), waiting(12, { ready: true })] }), ME);
        expect.soft([row.toApprove, row.toSend]).toEqual([0, 0]);
        expect.soft(waitsOf(row)).toEqual([]);
        expect.soft(waitsOf(rowOf(group("garden2", { waiting: [waiting(13, { ready: true, sendable: true })] }), ME))).toEqual([{ kind: "send", words: "1 to send" }]);
    });

    it("leads to what waits for the person, and to the account's people where nothing does", () => {
        expect.soft(rowOf(group("team7", { waiting: [waiting(7, { yours: true })] }), ME).tab).toBe("waiting");
        expect.soft(rowOf(group("team7", { waiting: [waiting(9, { ready: true, sendable: true })] }), ME).tab).toBe("waiting");
        expect.soft(rowOf(group("team7", { waiting: [waiting(11), waiting(10, { ready: true })] }), ME).tab).toBe("people");
        expect.soft(rowOf(group("team7"), ME).tab).toBe("people");
    });

    it("has the account, who runs it, and whether it is made or being made", () => {
        expect.soft(rowOf(group("book-club9", { needed: 3, approvers: 5 }), ME)).toMatchObject({ account: "book-club9", runs: { by: "some", needed: 3, of: 5 }, state: "made", why: "" });
        expect.soft(rowOf(group("book-club9", { pending: true, people: [], needed: 0, approvers: 0 }), ME)).toMatchObject({ account: "book-club9", runs: { by: "unknown" }, state: "making" });
    });

    it("of an account the page was asked to make says who will run it, as the made one will", () => {
        expect.soft(makingRow(onItsWay("trip-fund8"), ME)).toEqual({ account: "trip-fund8", state: "making", why: "", runs: { by: "you", invited: 0 }, toApprove: 0, toSend: 0, tab: "people" });
        expect.soft(makingRow(onItsWay("our-team12", [ME, "bob2", "carol3"]), ME).runs).toEqual({ by: "you", invited: 2 });
    });

    it("of one the network refused says so, with why", () => {
        expect.soft(makingRow(refused("cafe-club6", "The name cafe-club6 is already taken."), ME)).toMatchObject({ account: "cafe-club6", state: "refused", why: "The name cafe-club6 is already taken." });
    });
});

describe("what the page was asked to make", () => {
    it("is on its way from the press, after those asked before", () => {
        const list = started([onItsWay("trip-fund8")], draft("gift-box-3"));
        expect.soft(names(list)).toEqual(["trip-fund8", "gift-box-3"]);
        expect.soft([isMaking(list, "gift-box-3"), isMaking(list, "trip-fund8"), isMaking(list, "other-one1")]).toEqual([true, true, false]);
    });

    it("is gone from the page's own once the network has it, and no other with it", () => {
        expect.soft(names(answered([onItsWay("trip-fund8"), onItsWay("gift-box-3")], "trip-fund8", null))).toEqual(["gift-box-3"]);
    });

    it("stays where it is when the network refuses it, saying why", () => {
        const list = answered([onItsWay("trip-fund8"), onItsWay("cafe-club6"), onItsWay("gift-box-3")], "cafe-club6", "The name cafe-club6 is already taken.");
        expect.soft(names(list)).toEqual(["trip-fund8", "cafe-club6 (refused)", "gift-box-3"]);
        expect.soft(list[1].refused).toBe("The name cafe-club6 is already taken.");
        expect.soft(isMaking(list, "cafe-club6")).toBe(false);
    });

    it("leaves a refused one as it is when an answer comes for another of its name", () => {
        const list = answered([refused("cafe-club6", "first"), onItsWay("trip-fund8")], "cafe-club6", "second");
        expect.soft(list[0].refused).toBe("first");
    });

    it("takes the place of the refused one it is sent again for, under another name too", () => {
        const before = [onItsWay("trip-fund8"), refused("cafe-club6"), onItsWay("gift-box-3")];
        expect.soft(names(started(before, draft("cafe-club7"), "cafe-club6"))).toEqual(["trip-fund8", "cafe-club7", "gift-box-3"]);
        // (Asked anew from an empty form under the refused one's own name: one row a name.)
        expect.soft(names(started(before, draft("cafe-club6")))).toEqual(["trip-fund8", "cafe-club6", "gift-box-3"]);
        expect.soft(names(started([refused("cafe-club6"), refused("cafe-club7")], draft("cafe-club7"), "cafe-club6"))).toEqual(["cafe-club7"]);
    });

    it("is taken off by the person only where it was refused", () => {
        const list = [onItsWay("trip-fund8"), refused("cafe-club6")];
        expect.soft(names(removed(list, "cafe-club6"))).toEqual(["trip-fund8"]);
        expect.soft(names(removed(list, "trip-fund8"))).toEqual(["trip-fund8", "cafe-club6 (refused)"]);
    });
});

describe("the page", () => {
    const groups = [group("team7"), group("garden2"), group("book-club9")];

    it("is loading until both have answered", () => {
        expect.soft(pageOf(LOADING, LOADING, [], ME)).toEqual({ at: "loading", rows: [] });
        expect.soft(pageOf(read(groups), LOADING, [], ME)).toEqual({ at: "loading", rows: [] });
        expect.soft(pageOf(LOADING, read([invite("bakery5")]), [], ME)).toEqual({ at: "loading", rows: [] });
    });

    it("is unread where either could not be read, and never none", () => {
        expect.soft(pageOf(UNREAD, read<Invite[]>([]), [], ME)).toEqual({ at: "unread", rows: [] });
        expect.soft(pageOf(read<Group[]>([]), UNREAD, [], ME)).toEqual({ at: "unread", rows: [] });
        expect.soft(pageOf(read(groups), UNREAD, [], ME)).toEqual({ at: "unread", rows: [] });
        expect.soft(pageOf(UNREAD, LOADING, [], ME)).toEqual({ at: "unread", rows: [] });
        expect.soft(pageOf(LOADING, UNREAD, [], ME)).toEqual({ at: "unread", rows: [] });
    });

    it("is none only where both were read, both are empty, and nothing was asked to be made", () => {
        expect.soft(pageOf(read<Group[]>([]), read<Invite[]>([]), [], ME)).toEqual({ at: "none" });
        expect.soft(pageOf(read<Group[]>([]), read([invite("bakery5")]), [], ME).at).toBe("some");
        expect.soft(pageOf(read([group("team7")]), read<Invite[]>([]), [], ME).at).toBe("some");
        expect.soft(pageOf(read<Group[]>([]), read<Invite[]>([]), [onItsWay("trip-fund8")], ME).at).toBe("some");
        expect.soft(pageOf(read<Group[]>([]), read<Invite[]>([]), [refused("cafe-club6")], ME).at).toBe("some");
    });

    it("has the accounts in the order they were handed over, and the invitations", () => {
        const page = pageOf(read(groups), read([invite("bakery5")]), [], ME);
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        // (team7, garden2, book-club9: neither the alphabet's order nor its reverse.)
        expect.soft(page.rows.map((row) => row.account)).toEqual(["team7", "garden2", "book-club9"]);
        expect.soft(page.invites.map((one) => one.account)).toEqual(["bakery5"]);
    });

    it("has a row for each account it was asked to make, at once and each in its own state, before those handed over", () => {
        const page = pageOf(read([alone("savings2"), group("team7")]), read<Invite[]>([]), [onItsWay("trip-fund8"), refused("cafe-club6", "The name cafe-club6 is already taken."), onItsWay("gift-box-3")], ME);
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        expect.soft(page.rows.map((row) => [row.account, row.state])).toEqual([
            ["trip-fund8", "making"],
            ["cafe-club6", "refused"],
            ["gift-box-3", "making"],
            ["savings2", "made"],
            ["team7", "made"],
        ]);
        expect.soft(page.rows[1].why).toBe("The name cafe-club6 is already taken.");
    });

    it("has one row for an account that is being made, the page's own, also where the list names it as being made", () => {
        const handed = group("trip-fund8", { pending: true, people: [], needed: 0, approvers: 0 });
        const page = pageOf(read([alone("savings2"), handed]), read<Invite[]>([]), [onItsWay("trip-fund8")], ME);
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        expect.soft(page.rows.map((row) => [row.account, row.state])).toEqual([
            ["trip-fund8", "making"],
            ["savings2", "made"],
        ]);
        // (The page's own says who will run it; the list's does not know yet.)
        expect.soft(page.rows[0].runs).toEqual({ by: "you", invited: 0 });
    });

    it("draws an account as handed over once the network has it, and no longer as being made", () => {
        const page = pageOf(read([alone("savings2"), alone("trip-fund8")]), read<Invite[]>([]), [onItsWay("trip-fund8")], ME);
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        expect.soft(page.rows.map((row) => [row.account, row.state])).toEqual([
            ["savings2", "made"],
            ["trip-fund8", "made"],
        ]);
    });

    it("keeps as being made what somebody started elsewhere, where it was handed over", () => {
        const page = pageOf(read([group("elsewhere5", { pending: true, people: [], needed: 0, approvers: 0 }), alone("savings2")]), read<Invite[]>([]), [], ME);
        if (page.at !== "some") throw new Error(`the page is ${page.at}`);
        expect.soft(page.rows.map((row) => [row.account, row.state])).toEqual([
            ["elsewhere5", "making"],
            ["savings2", "made"],
        ]);
    });

    it("has what it was asked to make as rows also where the list is not known", () => {
        const asked = [onItsWay("trip-fund8"), refused("cafe-club6")];
        const states = (page: Page) => (page.at === "none" ? [] : page.rows.map((row) => [row.account, row.state]));
        const unread = pageOf(UNREAD, read<Invite[]>([]), asked, ME);
        expect.soft(unread.at).toBe("unread");
        expect.soft(states(unread)).toEqual([
            ["trip-fund8", "making"],
            ["cafe-club6", "refused"],
        ]);
        const loading = pageOf(LOADING, LOADING, asked, ME);
        expect.soft(loading.at).toBe("loading");
        expect.soft(states(loading)).toEqual([
            ["trip-fund8", "making"],
            ["cafe-club6", "refused"],
        ]);
    });

    it("is live only where both are", () => {
        const live = (shared: boolean, invites: boolean) => {
            const page = pageOf(read(groups, shared), read<Invite[]>([], invites), [], ME);
            return page.at === "some" && page.live;
        };
        expect.soft([live(true, true), live(false, true), live(true, false)]).toEqual([true, false, false]);
    });
});

describe("the welcome", () => {
    const some = (rows: Group[], invites: Invite[]): Page => ({ at: "some", rows: rows.map((one) => rowOf(one, ME)), invites, live: true });

    it("is whole where the person has no account here, invited or not", () => {
        expect.soft(welcomeOf({ at: "none" })).toBe("whole");
        expect.soft(welcomeOf(some([], [invite("bakery5")]))).toBe("whole");
    });

    it("is a slim strip where they have one, where one is being made, and while that is not known", () => {
        expect.soft(welcomeOf(some([group("team7")], []))).toBe("slim");
        expect.soft(welcomeOf(some([group("team7")], [invite("bakery5")]))).toBe("slim");
        expect.soft(welcomeOf({ at: "some", rows: [makingRow(onItsWay("trip-fund8"), ME)], invites: [], live: true })).toBe("slim");
        expect.soft(welcomeOf({ at: "loading", rows: [] })).toBe("slim");
        expect.soft(welcomeOf({ at: "unread", rows: [] })).toBe("slim");
    });
});
