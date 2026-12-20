import { describe, expect, it } from "vitest";

import { MAX_BODY, MAX_SUBJECT, asOf, cleanTo, emptyDraft, fullTime, letterAt, listTime, replySubject, replyTo, sentWords, subjectOf, unreadCount, whyNot } from "@/lib";
import { KEY_CHANGED, NO_ACCOUNT, NO_KEY, SENT } from "@/plugin";
import { NOON, letter } from "@/test/fake-plugin";

describe("who a letter is for, as it is typed", () => {
    it("is made a name: nobody is told to fix how they wrote it", () => {
        expect(cleanTo("Alice")).toBe("alice");
        expect(cleanTo(" @Bob-9. ")).toBe("bob-9");
        expect(cleanTo("ALICE SMITH")).toBe("alicesmith");
        expect(cleanTo("a_b!c")).toBe("abc");
        expect(cleanTo("x".repeat(40))).toHaveLength(18);
        expect(cleanTo("")).toBe("");
    });
});

describe("a draft", () => {
    const draft = (more: object) => ({ ...emptyDraft(), to: "alice", subject: "Hi", body: "text", ...more });
    it("can be sent with somebody to send to and something to say", () => {
        expect(whyNot(draft({}), "bob")).toBe("");
        expect(whyNot(draft({ subject: "" }), "bob")).toBe("");
        expect(whyNot(draft({ body: "" }), "bob")).toBe("");
        expect(whyNot(draft({ subject: "s".repeat(MAX_SUBJECT) }), "bob")).toBe("");
        expect(whyNot(draft({ body: "b".repeat(MAX_BODY) }), "bob")).toBe("");
    });
    it("says in plain words why it cannot be sent yet", () => {
        expect(whyNot(draft({ to: "" }), "bob")).toMatch(/who the letter is for/);
        expect(whyNot(draft({ to: "bob" }), "bob")).toMatch(/somebody else/);
        expect(whyNot(draft({ subject: " ", body: "\n" }), "bob")).toMatch(/Write something/);
        expect(whyNot(draft({ subject: "s".repeat(MAX_SUBJECT + 1) }), "bob")).toMatch(/subject is too long/);
        expect(whyNot(draft({ body: "b".repeat(MAX_BODY + 1) }), "bob")).toMatch(/letter is too long/);
        // (The bounds are the plugin's, in bytes: a letter of fewer characters that is more bytes is too long too.)
        expect(whyNot(draft({ body: "é".repeat(MAX_BODY / 2 + 1) }), "bob")).toMatch(/too long/);
    });
});

describe("a reply", () => {
    it("goes to the writer, says Re: once, and names the letter it answers", () => {
        const from = letter(7, "alice", "Lunch on Friday", "Shall we?");
        expect(replyTo(from)).toEqual({ to: "alice", subject: "Re: Lunch on Friday", body: "", inReplyTo: from.id });
        expect(replySubject("Re: Lunch")).toBe("Re: Lunch");
        expect(replySubject("RE: Lunch")).toBe("RE: Lunch");
        expect(replySubject("")).toBe("Re: ");
    });
});

describe("what became of a send", () => {
    it("is said plainly, with no word of how it is done", () => {
        expect(sentWords("alice", SENT)).toBe("Sent to alice.");
        expect(sentWords("alice", NO_KEY)).toMatch(/^alice cannot get letters yet/);
        expect(sentWords("alice", NO_ACCOUNT)).toBe("Nobody here is called alice.");
        expect(sentWords("alice", KEY_CHANGED)).toMatch(/safety details have changed/);
        expect(sentWords("alice", 77)).toBe("The letter was not sent.");
        for (const state of [SENT, NO_KEY, NO_ACCOUNT, KEY_CHANGED, 77]) expect(sentWords("alice", state)).not.toMatch(/\b(key|ipfs|cid|root|host|pssz|transaction)\b/i);
    });
});

describe("a list", () => {
    it("shows a time as mail does: the hour today, the day this year, the date before", () => {
        const at = (ms: number) => listTime(ms, NOON, "en-US", "UTC");
        expect(at(NOON - 3 * 3_600_000)).toBe("9:00 AM");
        expect(at(NOON - 24 * 3_600_000)).toBe("Dec 9");
        expect(at(Date.UTC(2025, 4, 18, 3))).toBe("May 18, 2025");
        expect(listTime(String(NOON), NOON, "en-US", "UTC")).toBe("12:00 PM");
        expect(fullTime(NOON, "en-US", "UTC")).toBe("Dec 10, 2026, 12:00 PM");
    });
    it("names a letter with no subject, and counts the unread", () => {
        expect(subjectOf({ subject: "  " })).toBe("(no subject)");
        expect(subjectOf({ subject: "Hi" })).toBe("Hi");
        expect(unreadCount(null)).toBe(0);
        expect(unreadCount([letter(1, "a", "s", "b"), letter(2, "a", "s", "b", { unread: false })])).toBe(1);
    });
});

describe("a letter's own place", () => {
    it("is /l/ and the id's 32 hex digits, and nothing else is one", () => {
        const id = "00112233445566778899aabbccddeeff";
        expect(letterAt(`/l/${id}`)).toBe(id);
        expect(letterAt(`/l/${id}/`)).toBe(id);
        for (const other of ["", "/", "/l/", `/l/${id.slice(1)}`, `/l/${id}0`, `/l/${id.toUpperCase()}`, `/l/${id}/x`, `/x/l/${id}`, `l/${id}`, `/l/${id.slice(0, 31)}g`, `/c/${id}`]) {
            expect(letterAt(other), other).toBeNull();
        }
    });
});

describe("when what is shown was read", () => {
    it("is said as a time in a list is: the hour today, the day before that", () => {
        const noon = Date.UTC(2026, 11, 10, 12);
        expect(asOf(Date.UTC(2026, 11, 10, 9, 5), noon, "en-US", "UTC")).toBe("as of 9:05 AM");
        expect(asOf(Date.UTC(2026, 11, 8, 9, 5), noon, "en-US", "UTC")).toBe("as of Dec 8");
    });
});

describe("a letter whose writer gave it no time at all", () => {
    it("is shown with none, in the list and on its own page: a stranger's number breaks nothing", () => {
        const noon = Date.UTC(2026, 11, 10, 12);
        // (The most a letter can say, 2^64 - 1 milliseconds, is past every date there is.)
        for (const time of [2 ** 64, "18446744073709551615", 8.64e15 + 1]) {
            expect(listTime(time, noon, "en-US", "UTC")).toBe("");
            expect(fullTime(time, "en-US", "UTC")).toBe("");
        }
        // The last date there is, is one.
        expect(listTime(8.64e15, noon, "en-US", "UTC")).toBe("Sep 13, 275760");
    });
});
