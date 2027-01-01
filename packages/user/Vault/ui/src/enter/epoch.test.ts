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

/** `other` runs, once, right before the `nth` read of the cookies from now on (the jar's `reads`), or right before the `nth` write (its `writes`). Asked afterwards: whether it ran. */
const rightBefore = (hook: "reads" | "writes", nth: number, other: () => void) => {
    let seen = 0;
    let ran = false;
    jar[hook] = () => {
        if (++seen !== nth) return;
        jar[hook] = undefined;
        other();
        ran = true;
    };
    return () => {
        jar[hook] = undefined;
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
    it("SHE HAS NONE, AND SHE IS SIGNED OUT ELSEWHERE BETWEEN AN ASKING'S WRITE AND ITS READ BACK: the asking fails (what it wrote is not what is there), and the raise's odd number stays", () => {
        // (An asking reads, writes, and reads back: the second read is the read back.)
        const ran = rightBefore("reads", 2, () => void raiseEpoch("alice"));
        const ended = ending(() => presentEpoch("alice"));
        expect({ ran: ran(), ended, text: jar.value(EPOCH) }).toEqual({ ran: true, ended: NOT_KEPT, text: String(RAISED_FIRST) });
    });

    it("SHE HAS NONE, AND ANOTHER DOCUMENT ASKS HER EPOCH BETWEEN AN ASKING'S WRITE AND ITS READ BACK, the clock having moved on two seconds: both answer the one number, the one the first asking began", () => {
        let others: unknown;
        const ran = rightBefore("reads", 2, () => {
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
        const ran = rightBefore("reads", 3, () => void (others = raiseEpoch("alice")));
        const ended = raiseEpoch("alice");
        expect({ ran: ran(), ended, others, text: jar.value(EPOCH) }).toEqual({ ran: true, ended: true, others: true, text: String(FIRST_EPOCH + 3) });
    });
});

// WHAT IS SO TODAY, AND NO RULE (gofractally/psibase#3454). An asking reads her epoch, writes it, and reads it back:
// three statements, and another document of the host writes between the first two. What the asking writes then is the
// number it read, or the clock's where it read none, OVER what that other left. The titles below state what the code
// does there. They do not state that it is wanted.
describe("WHAT THE CODE DOES, NOT WHAT IS WANTED, WHERE ANOTHER DOCUMENT'S WRITER RUNS WHOLE BETWEEN AN ASKING'S READ AND ITS WRITE (the jar's `writes`)", () => {
    /** The other document's writer, as it ended: what it answered, and the cookie's text as it left it. */
    const left = (answered: unknown) => ({ answered, text: jar.value(EPOCH) });

    it("SHE HAS A NUMBER, AND SHE IS SIGNED OUT ELSEWHERE BETWEEN AN ASKING'S READ AND ITS WRITE: the raise leaves an odd number above and answers that it is done; the asking writes the number it read over that, and answers it", () => {
        // (Her number as an asking began it, and one a raise left.)
        const said = ([FIRST_EPOCH, 7] as const).map((there) => {
            jar.rewrite(EPOCH, String(there));
            let others: unknown;
            // (An asking reads, writes, and reads back: its one write.)
            const ran = rightBefore("writes", 1, () => void (others = left(raiseEpoch("alice"))));
            const ended = ending(() => presentEpoch("alice"));
            return { there, ran: ran(), others, ended, text: jar.value(EPOCH) };
        });
        expect(said).toEqual([
            { there: FIRST_EPOCH, ran: true, others: { answered: true, text: String(RAISED_FIRST) }, ended: FIRST_EPOCH, text: String(FIRST_EPOCH) },
            { there: 7, ran: true, others: { answered: true, text: "9" }, ended: 7, text: "7" },
        ]);
    });

    it("SHE HAS NONE, AND SHE IS SIGNED OUT ELSEWHERE BETWEEN AN ASKING'S READ AND ITS WRITE: the raise begins her epoch at one more than the clock's number and answers that it is done; the asking writes the clock's number over that, and answers it: an even number, as where no raise came (`madeWhereNone`)", () => {
        let others: unknown;
        const ran = rightBefore("writes", 1, () => void (others = left(raiseEpoch("alice"))));
        const ended = ending(() => presentEpoch("alice"));
        expect({ ran: ran(), others, ended, text: jar.value(EPOCH), asWhereNoRaiseCame: madeWhereNone(epochs().alice) }).toEqual({
            ran: true,
            others: { answered: true, text: String(RAISED_FIRST) },
            ended: FIRST_EPOCH,
            text: String(FIRST_EPOCH),
            asWhereNoRaiseCame: true,
        });
    });

    it("SHE HAS NONE, AND ANOTHER DOCUMENT ASKS HER EPOCH BETWEEN AN ASKING'S READ AND ITS WRITE, the clock having moved on two seconds: the other begins it two above and answers that; the first asking writes its own number over it and answers that: the two answers differ, and the lower one is the cookie's", () => {
        let others: unknown;
        const ran = rightBefore("writes", 1, () => {
            clock(CLOCK_MS + 2000);
            others = left(presentEpoch("alice"));
        });
        const ended = ending(() => presentEpoch("alice"));
        expect({ ran: ran(), others, ended, text: jar.value(EPOCH) }).toEqual({ ran: true, others: { answered: FIRST_EPOCH + 2, text: String(FIRST_EPOCH + 2) }, ended: FIRST_EPOCH, text: String(FIRST_EPOCH) });
    });
});

// A WRITE THAT LANDS BETWEEN A RAISE'S WRITE AND ITS READ BACK. The asking that makes such a write read her epoch
// before the raise wrote, and one thread cannot part an asking's read from its write: so the write is made here BY THE
// JAR'S OWN HAND (`rewrite`), with the number that asking writes. What is held is what the raise answers.
describe("A NUMBER IS WRITTEN OVER A RAISE'S BETWEEN THE RAISE'S WRITE AND ITS READ BACK (by the jar's own hand, as an asking that read before the raise wrote writes it)", () => {
    /** A raise of alice's epoch, with `written` put over its number right before its read back. */
    const raisedWith = (written: number) => {
        let raised: unknown;
        // (A raise reads the hold secrets, reads the epoch, writes, and reads the epoch back: the third read.)
        const ran = rightBefore("reads", 3, () => {
            raised = jar.value(EPOCH);
            jar.rewrite(EPOCH, String(written));
        });
        const answered = raiseEpoch("alice");
        return { ran: ran(), raised, answered, text: jar.value(EPOCH) };
    };

    it("THE CLOCK'S NUMBER WHERE THE ASKING READ NONE, and the number it read where she had one: each is under the raise's, the raise answers that it is NOT done, and the number written over it stays", () => {
        const none = raisedWith(FIRST_EPOCH);
        jar.rewrite(EPOCH, "7");
        const seven = raisedWith(7);
        expect({ none, seven }).toEqual({
            none: { ran: true, raised: String(RAISED_FIRST), answered: false, text: String(FIRST_EPOCH) },
            seven: { ran: true, raised: "9", answered: false, text: "7" },
        });
    });

    it("THE CLOCK'S NUMBER OF A LATER SECOND, where the asking read none: it is above the raise's and EVEN, as where no raise came (`madeWhereNone`), and the raise answers that it is NOT done", () => {
        const ended = raisedWith(FIRST_EPOCH + 2);
        expect({ ...ended, asWhereNoRaiseCame: madeWhereNone(epochs().alice) }).toEqual({ ran: true, raised: String(RAISED_FIRST), answered: false, text: String(FIRST_EPOCH + 2), asWhereNoRaiseCame: true });
    });
});
