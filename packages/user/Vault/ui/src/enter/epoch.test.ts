// @vitest-environment node
// AN ACCOUNT'S EPOCH AS ITS TWO WRITERS LEAVE IT AND AS IT IS READ (epoch.ts; gofractally/psibase#3454).
//
// The epoch is a number in a cookie of the vault's host. WHERE THE ACCOUNT HAS NONE, the writer that comes next begins
// it at the device's clock: `presentEpoch` at the clock's number, which is even, and `raiseEpoch` at one more. An epoch
// that is there goes on from the number it has. A raise leaves an odd number, whatever it found.
//
// ONE COOKIE JAR (../browser.testkit.ts) and a clock the test sets (`Date.now`). What is compared is the cookie's own
// text as the jar keeps it, and what the functions answer. (The file keeps nothing between two calls: a second
// document of the host is the same functions over the same jar.)
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLOCK_MS, FIRST_EPOCH, type Jar, RAISED_FIRST, fakeJar } from "../browser.testkit";
import { epochs, madeWhereNone, presentEpoch, raiseEpoch } from "./epoch";

/** The cookie alice's epoch is kept in. */
const EPOCH = "__Host-VE-alice";
/** The day the clock's seconds are counted from, in milliseconds since 1970: the first of 2026, UTC. Written out. */
const FIRST_DAY_MS = 1_767_225_600_000;
/** The most an epoch is: what 32 bits hold. Written out. */
const MOST = 4_294_967_295;
/** What `presentEpoch` fails with where what it wrote is not what it reads back. */
const NOT_KEPT = "This browser did not keep what the vault has to remember about the account.";

let jar: Jar;
/** The device's clock reads `ms` from now on. */
const clock = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);

beforeEach(() => {
    jar = fakeJar();
    vi.stubGlobal("document", jar.document());
    clock(CLOCK_MS);
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

describe("WHERE ALICE HAS NO EPOCH, THE WRITER THAT COMES NEXT BEGINS IT AT THE DEVICE'S CLOCK", () => {
    it("HER PRESENT EPOCH IS ASKED (`presentEpoch`): it is the clock's seconds since the first day of 2026, an even number; the cookie's text is that number, and it is read back", () => {
        const before = jar.names();
        const answered = presentEpoch("alice");
        expect({ before, answered, text: jar.value(EPOCH), read: epochs() }).toEqual({ before: [], answered: FIRST_EPOCH, text: "31536010", read: { alice: FIRST_EPOCH } });
    });

    it("HER EPOCH IS RAISED (`raiseEpoch`): it is one more than the clock's number, an odd one; the raise answers that it is done, and the number is read back", () => {
        const answered = raiseEpoch("alice");
        expect({ answered, text: jar.value(EPOCH), read: epochs() }).toEqual({ answered: true, text: "31536011", read: { alice: RAISED_FIRST } });
    });

    it("THE NUMBER IS THE LAST EVEN SECOND: the same through the two seconds that begin at it, to their last millisecond, and two more at the next", () => {
        const begun = (ms: number) => {
            jar.remove(EPOCH);
            clock(ms);
            return presentEpoch("alice");
        };
        expect([begun(CLOCK_MS), begun(CLOCK_MS + 999), begun(CLOCK_MS + 1000), begun(CLOCK_MS + 1999), begun(CLOCK_MS + 2000)]).toEqual([FIRST_EPOCH, FIRST_EPOCH, FIRST_EPOCH, FIRST_EPOCH, FIRST_EPOCH + 2]);
    });

    it("WHATEVER THE CLOCK SAYS, THE NUMBER IS ONE THAT IS READ BACK: the first of ten digits; 2 for a clock at that first day, before it, and three seconds into it; and the even number under the most an epoch is for a clock past that", () => {
        const said: unknown[] = [];
        for (const [clockIs, ms] of [
            ["a thousand million seconds after the first day", FIRST_DAY_MS + 1_000_000_000_000],
            ["at the first day", FIRST_DAY_MS],
            ["a day before it", FIRST_DAY_MS - 86_400_000],
            ["three seconds into it", FIRST_DAY_MS + 3_000],
            ["five thousand million seconds after it", FIRST_DAY_MS + 5_000_000_000_000],
        ] as const) {
            jar.remove(EPOCH);
            clock(ms);
            const answered = presentEpoch("alice");
            said.push({ clockIs, answered, text: jar.value(EPOCH), read: epochs().alice });
        }
        expect(said).toEqual([
            { clockIs: "a thousand million seconds after the first day", answered: 1_000_000_000, text: "1000000000", read: 1_000_000_000 },
            { clockIs: "at the first day", answered: 2, text: "2", read: 2 },
            { clockIs: "a day before it", answered: 2, text: "2", read: 2 },
            { clockIs: "three seconds into it", answered: 2, text: "2", read: 2 },
            { clockIs: "five thousand million seconds after it", answered: MOST - 1, text: "4294967294", read: MOST - 1 },
        ]);
    });
});

describe("AN EPOCH THAT IS THERE GOES ON FROM THE NUMBER IT HAS, whatever the clock says", () => {
    /** Epochs alice has as the writer comes: small ones, as a browser has them from before an epoch was begun at the clock; and one of the clock's, from a day before. */
    const THERE = [1, 2, 7, FIRST_EPOCH - 86_400] as const;

    it("ASKED, IT IS THE SAME NUMBER, and the cookie's text is as it was", () => {
        const said = THERE.map((there) => {
            jar.rewrite(EPOCH, String(there));
            return { there, answered: presentEpoch("alice"), text: jar.value(EPOCH) };
        });
        expect(said).toEqual(THERE.map((there) => ({ there, answered: there, text: String(there) })));
    });

    it("A RAISE LEAVES AN ODD NUMBER ABOVE IT: one more than an even epoch, two more than an odd one; and a second raise two more again", () => {
        const said = THERE.map((there) => {
            jar.rewrite(EPOCH, String(there));
            const first = { answered: raiseEpoch("alice"), text: jar.value(EPOCH) };
            const second = { answered: raiseEpoch("alice"), text: jar.value(EPOCH) };
            return { there, first, second };
        });
        expect(said).toEqual([
            { there: 1, first: { answered: true, text: "3" }, second: { answered: true, text: "5" } },
            { there: 2, first: { answered: true, text: "3" }, second: { answered: true, text: "5" } },
            { there: 7, first: { answered: true, text: "9" }, second: { answered: true, text: "11" } },
            { there: FIRST_EPOCH - 86_400, first: { answered: true, text: "31449611" }, second: { answered: true, text: "31449613" } },
        ]);
    });

    it("EVEN OR ODD SAYS WHICH WRITER LEFT IT (`madeWhereNone`): so of the number an asking begins, not so of the one a raise leaves, whatever the raise found; and not so of none", () => {
        const begun = presentEpoch("alice");
        raiseEpoch("alice");
        const raised = epochs().alice;
        raiseEpoch("alice");
        const raisedAgain = epochs().alice;
        jar.remove(EPOCH);
        raiseEpoch("alice");
        const raisedFromNone = epochs().alice;
        expect([begun, raised, raisedAgain, raisedFromNone]).toEqual([FIRST_EPOCH, FIRST_EPOCH + 1, FIRST_EPOCH + 3, FIRST_EPOCH + 1]);
        expect([madeWhereNone(begun), madeWhereNone(raised), madeWhereNone(raisedAgain), madeWhereNone(raisedFromNone), madeWhereNone(undefined)]).toEqual([true, false, false, false, false]);
    });
});

describe("WHAT IS READ AS AN EPOCH: one to ten digits, and no more than 32 bits hold", () => {
    it("the most an epoch is, is read; one more is none, and so is a number of eleven digits, whatever it comes to; the cookie's text is as it was after each", () => {
        const read = (text: string) => {
            jar.rewrite(EPOCH, text);
            return { text, read: epochs().alice, after: jar.value(EPOCH) };
        };
        expect([read("4294967295"), read("4294967296"), read("9999999999"), read("00000000007"), read("0000000007")]).toEqual([
            { text: "4294967295", read: MOST, after: "4294967295" },
            { text: "4294967296", read: undefined, after: "4294967296" },
            { text: "9999999999", read: undefined, after: "9999999999" },
            { text: "00000000007", read: undefined, after: "00000000007" },
            { text: "0000000007", read: 7, after: "0000000007" },
        ]);
    });

    it("A RAISE OF THE EVEN NUMBER UNDER THE MOST LEAVES THE MOST, and answers that it is done; a raise of the most leaves a number that is read as none, and answers that it is NOT done", () => {
        jar.rewrite(EPOCH, "4294967294");
        const under = { answered: raiseEpoch("alice"), text: jar.value(EPOCH), read: epochs().alice };
        const most = { answered: raiseEpoch("alice"), text: jar.value(EPOCH), read: epochs().alice };
        expect({ under, most }).toEqual({ under: { answered: true, text: "4294967295", read: MOST }, most: { answered: false, text: "4294967297", read: undefined } });
    });
});

describe("TWO DOCUMENTS WRITE ALICE'S EPOCH AT ONCE: another document's writer runs whole right before a read of this one's (the jar's `reads`)", () => {
    /** `other` runs, once, right before the `nth` read of the cookies from now on. Asked afterwards: whether it ran. */
    const rightBeforeRead = (nth: number, other: () => void) => {
        let seen = 0;
        let ran = false;
        jar.reads = () => {
            if (++seen !== nth) return;
            jar.reads = undefined;
            other();
            ran = true;
        };
        return () => {
            jar.reads = undefined;
            return ran;
        };
    };
    /** How `run` ended: what it answered, or the words it failed with. */
    const ending = (run: () => unknown): unknown => {
        try {
            return run();
        } catch (e) {
            return e instanceof Error ? e.message : String(e);
        }
    };

    it("SHE HAS NONE, AND SHE IS SIGNED OUT ELSEWHERE BETWEEN AN ASKING'S WRITE AND ITS READ BACK: the asking fails (what it wrote is not what is there), and the raise's odd number stays", () => {
        // (An asking reads, writes, and reads back: the second read is the read back.)
        const ran = rightBeforeRead(2, () => void raiseEpoch("alice"));
        const ended = ending(() => presentEpoch("alice"));
        expect({ ran: ran(), ended, text: jar.value(EPOCH) }).toEqual({ ran: true, ended: NOT_KEPT, text: String(RAISED_FIRST) });
    });

    it("SHE HAS NONE, AND ANOTHER DOCUMENT ASKS HER EPOCH BETWEEN AN ASKING'S WRITE AND ITS READ BACK, the clock having moved on two seconds: both answer the one number, the one the first asking began", () => {
        let others: unknown;
        const ran = rightBeforeRead(2, () => {
            clock(CLOCK_MS + 2000);
            others = presentEpoch("alice");
        });
        const ended = ending(() => presentEpoch("alice"));
        expect({ ran: ran(), ended, others, text: jar.value(EPOCH) }).toEqual({ ran: true, ended: FIRST_EPOCH, others: FIRST_EPOCH, text: String(FIRST_EPOCH) });
    });

    it("A RAISE LANDS INSIDE A RAISE (between the first one's write and its read back): the number is above what both wrote and odd, and both answer that they are done", () => {
        presentEpoch("alice");
        let others: unknown;
        // (A raise reads the hold secrets, reads the epoch, writes, and reads the epoch back: the third read.)
        const ran = rightBeforeRead(3, () => void (others = raiseEpoch("alice")));
        const ended = raiseEpoch("alice");
        expect({ ran: ran(), ended, others, text: jar.value(EPOCH) }).toEqual({ ran: true, ended: true, others: true, text: String(FIRST_EPOCH + 3) });
    });
});
