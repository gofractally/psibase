// What the accounts on a connection to the introducer are called (./intro-names.ts): asked through the dock's hook
// and of nobody else. The hook, the time and who is signed in are the test's own: no plugin, no node, no clock.
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../../../../shared-ui/lib/account-codec";
import type { Live } from "./hooks";
import { introNames } from "./intro-names";
import { NOT_IN_TIME, NO_LONGER_ASKED } from "./watch";

type Names = readonly (string | null)[];
const LONG = "abcdefghijklmnopqrstuvwx";
const NUMBERS = [accountNumber(LONG), accountNumber("zyxwvutsrqponmlkjihgfedc")];
/** An answer of the plugin's as the hook hands it on. */
const answer = (data: Names): Live<Names> => ({ pending: false, followed: false, data });

/**
 * The lookup of a connection made for `alice1`, with the hook's watches as they were opened and each asking's time.
 * `now`: who is signed in when it asks (`alice1` where none is given; `who: undefined` is "not known yet").
 */
const made = (now: { who: string | null | undefined } = { who: "alice1" }) => {
    const opened: { numbers: readonly bigint[]; hand(now: Live<Names>): void; stopped: number }[] = [];
    const times: AbortController[] = [];
    const lookup = introNames({
        as: "alice1",
        who: () => now.who,
        names: (numbers) => (onItem) => {
            const one = { numbers, hand: onItem, stopped: 0 };
            opened.push(one);
            return () => void one.stopped++;
        },
        until: () => {
            const time = new AbortController();
            times.push(time);
            return time.signal;
        },
    });
    return { lookup, opened, times };
};
const settle = async () => {
    for (let i = 0; i < 8; ++i) await Promise.resolve();
};
/** How a lookup stands once the turn is over: its answer, the words it failed with, or that it still waits. */
const standing = async (asking: Promise<unknown>) => {
    let now: unknown = "waiting";
    asking.then(
        (said) => void (now = { said }),
        (why: Error) => void (now = { failed: why.message }),
    );
    await settle();
    return now;
};

afterEach(() => vi.unstubAllGlobals());

describe("the names of a connection to the introducer: asked of the accounts plugin through the dock's hook", () => {
    it("ONE WATCH OF THE HOOK for the numbers handed, in their order; its FIRST ANSWER is the lookup's, null entries as they came, and the watch is let go of; THE PAGE SENDS NOTHING", async () => {
        const fetched = vi.fn();
        vi.stubGlobal("fetch", fetched);
        const { lookup, opened } = made();
        const asking = lookup(NUMBERS);
        await settle();
        expect(opened.map((one) => [one.numbers, one.stopped])).toEqual([[NUMBERS, 0]]);
        opened[0].hand(answer([LONG, null]));
        expect([await standing(asking), opened.map((one) => one.stopped), fetched.mock.calls]).toEqual([{ said: [LONG, null] }, [1], []]);
    });
    it("ONLY FOR THE ACCOUNT THE CONNECTION WAS MADE FOR: with another account signed in, with nobody, and before it is known who is there, it fails in the words \"the account has changed\" and NO WATCH IS OPENED", async () => {
        const seen = [];
        for (const who of ["bob22", null, undefined, ""]) {
            const { lookup, opened } = made({ who });
            seen.push([await standing(lookup(NUMBERS)), opened.length]);
        }
        expect(seen).toEqual(Array(4).fill([{ failed: "the account has changed" }, 0]));
    });
    it("EACH ASKING IS GIVEN ITS OWN TIME, made when it asks: run out before the plugin answered, the watch is let go of and the lookup fails in the words of a read that was not answered in time; a later asking has a time of its own", async () => {
        const { lookup, opened, times } = made();
        const first = lookup(NUMBERS);
        await settle();
        times[0]?.abort();
        expect([await standing(first), opened.map((one) => one.stopped), times.length]).toEqual([{ failed: NOT_IN_TIME }, [1], 1]);
        const second = lookup([NUMBERS[0]]);
        await settle();
        opened[1]?.hand(answer([LONG]));
        expect([await standing(second), times.map((time) => time.signal.aborted)]).toEqual([{ said: [LONG] }, [true, false]]);
    });
    it("THAT THE NAMES COULD NOT BE ASKED IS THE LOOKUP'S FAILURE, in the words it came with, and never a list: the hook's failure, and what was asked for changing under it", async () => {
        const failing = made();
        const failed = failing.lookup(NUMBERS);
        await settle();
        failing.opened[0].hand({ pending: false, followed: false, error: { reason: "host: the names could not be read: the node did not answer", retry: () => undefined } });
        const inItsWords = await standing(failed);
        const changing = made();
        const changed = changing.lookup(NUMBERS);
        await settle();
        changing.opened[0].hand({ pending: false, followed: false });
        expect([inItsWords, await standing(changed)]).toEqual([{ failed: "host: the names could not be read: the node did not answer" }, { failed: NO_LONGER_ASKED }]);
    });
});
