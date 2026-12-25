import { afterEach, describe, expect, it, vi } from "vitest";

import { type Round, workOf } from "@/lib/rounds";
import { type Batch, combine } from "@/miner/batch";

import { chainSays, CLOSED_UNSENT, type Host, SIGN_IN_AGAIN, Waiting } from "./waiting";

const round = (window: number, mine: Round["mine"] = null): Round => ({
    window,
    seed: new Uint8Array(32).fill(window % 251),
    difficulty: 12,
    program: new Uint8Array(32).fill(7),
    token: 3,
    pot: 340_277n,
    weight: 0n,
    wins: 0,
    finder: "",
    opensAt: BigInt(window * 420),
    closesAt: BigInt((window + 2) * 420),
    mine,
});
const alice = { account: "alice", number: 0x0123_4567_89ab_cdefn };
/** Round 1000 takes wins until window 1002 begins, by the chain's time. */
const CLOSES = 1002 * 420_000;
const FOUND = 1000 * 420_000 + 60_000;
// (Difficulty 12: a digest of all zeros is a win.)
const batchOf = (...nonces: number[]): Batch =>
    combine(
        null,
        workOf(round(1000), alice),
        nonces.map((nonce) => ({ nonce: String(nonce), digest: "0".repeat(64) })),
        FOUND,
    );

/** A plugin and a page as `Waiting` sees them; a `submit` is answered when the test says. */
function host(of: Partial<Pick<Host, "user" | "live" | "hidden">> = {}) {
    const said = {
        /** Each `keep`: the nonces the plugin was told wait ([]: none any more). */
        kept: [] as string[][],
        submits: [] as { batch: Batch; took: () => void; refused: (why: string) => void }[],
        changed: [] as (Batch | null)[],
        sending: [] as boolean[],
        taken: [] as Batch[],
    };
    const host: Host = {
        user: () => "alice",
        live: () => true,
        hidden: () => false,
        ...of,
        submit: (batch) => new Promise<void>((took, fail) => said.submits.push({ batch, took, refused: (why) => fail(new Error(why)) })),
        keep: (_of, winners) => said.kept.push(winners.map((w) => w.nonce)),
        changed: (batch) => said.changed.push(batch),
        sending: (sending) => said.sending.push(sending),
        taken: (batch) => said.taken.push(batch),
    };
    return { said, waiting: new Waiting(host) };
}
/** The plugin was told nothing waits any more. */
const erased = (kept: string[][]) => kept.some((nonces) => nonces.length === 0);

afterEach(() => vi.useRealTimers());

describe("proofs that wait to be sent, on a device whose clock is ahead", () => {
    it("are sent and taken, not erased: the device's clock ten minutes past the round's end loses nothing", async () => {
        vi.useFakeTimers();
        vi.setSystemTime(CLOSES + 600_000);
        const { said, waiting } = host();
        const batch = batchOf(5, 9, 40);
        waiting.set(batch);
        expect(said.kept).toEqual([["5", "9", "40"]]);
        // The page sends them, late as the device thinks it is: it is the chain's to judge.
        const sent = waiting.send();
        expect(said.submits.map((s) => s.batch)).toEqual([batch]);
        expect(erased(said.kept)).toBe(false);
        expect(waiting.current).toBe(batch);
        // The chain (whose time it is that counts) took them. Only now does nothing wait.
        said.submits[0].took();
        await sent;
        expect(said.taken).toEqual([batch]);
        expect(said.kept).toEqual([["5", "9", "40"], []]);
        expect(waiting.current).toBeNull();
    });

    it("stay kept however long the device says has passed, where nothing has been heard of them", async () => {
        vi.useFakeTimers();
        vi.setSystemTime(FOUND);
        const { said, waiting } = host();
        waiting.set(batchOf(5, 9));
        const sent = waiting.send();
        said.submits[0].refused("no answer from the network");
        await expect(sent).rejects.toThrow("no answer from the network");
        // Sent and not answered: they wait for the person's word, marked so.
        expect(waiting.current?.retry).toBe(true);
        // A day goes by on the device, with every timer it had run. The chain has said nothing new.
        vi.setSystemTime(CLOSES + 86_400_000);
        await vi.runAllTimersAsync();
        expect(waiting.heard([round(1001), round(1000)])).toBeNull();
        expect(waiting.current?.winners.map((w) => w.nonce)).toEqual(["5", "9"]);
        expect(erased(said.kept)).toBe(false);
        expect(said.kept.at(-1)).toEqual(["5", "9"]);
        // The person says send again: they go, and the chain takes them.
        const again = waiting.send();
        said.submits[1].took();
        await again;
        expect([said.taken.length, waiting.current]).toEqual([1, null]);
    });
});

describe("proofs that wait stop waiting on the chain's word", () => {
    it("when it refuses them because their round takes no more", async () => {
        for (const words of ["the round takes no more wins", "no such round"]) {
            const { said, waiting } = host();
            waiting.set(batchOf(5));
            const sent = waiting.send();
            said.submits[0].refused(`pwp aborted with message: ${words}`);
            await expect(sent).rejects.toThrow(CLOSED_UNSENT);
            expect([waiting.current, said.taken.length, erased(said.kept)]).toEqual([null, 0, true]);
        }
    });

    it("when it has opened a round two windows later", () => {
        const { said, waiting } = host();
        waiting.set(batchOf(5));
        // The round after it is open: it still takes wins.
        expect(waiting.heard([round(1001), round(1000)])).toBeNull();
        expect(waiting.heard([round(1001), null])).toBeNull();
        expect(waiting.heard(undefined)).toBeNull();
        expect(erased(said.kept)).toBe(false);
        expect(waiting.heard([round(1002), round(1001)])).toBe("closed");
        expect([waiting.current, said.taken.length, erased(said.kept)]).toEqual([null, 0, true]);
    });

    it("when it holds them already (the answer was lost on the way)", async () => {
        const mine = (next: bigint, sending = 0) => [round(1000, { weight: 1n, next, share: 1n, sending })];
        const { said, waiting } = host();
        const batch = batchOf(5, 9, 40);
        waiting.set(batch);
        const sent = waiting.send();
        // While the transaction is out, the plugin shows it as sent. That is its guess, not the chain's word.
        expect(waiting.heard(mine(41n, 3))).toBeNull();
        said.submits[0].refused("no answer from the network");
        await expect(sent).rejects.toThrow();
        expect(waiting.heard(mine(41n, 3))).toBeNull();
        // The chain holds less than all of them: they still wait.
        expect(waiting.heard(mine(40n))).toBeNull();
        expect(waiting.current?.retry).toBe(true);
        // The chain's own figure is past the last of them: it has them.
        expect(waiting.heard(mine(41n))).toBe("taken");
        expect([waiting.current, said.taken.length, erased(said.kept)]).toEqual([null, 1, true]);
    });

    it("says what the chain has said of a batch by the rounds shown, and reads no clock for it", () => {
        const batch = batchOf(5, 9);
        expect(chainSays(batch, [round(1000)])).toBe("open");
        expect(chainSays(batch, [round(1001), round(1000)])).toBe("open");
        expect(chainSays(batch, [round(1002), null])).toBe("closed");
        expect(chainSays(batch, [round(1000, { weight: 1n, next: 10n, share: 1n, sending: 0 })])).toBe("taken");
        expect(chainSays(batch, [round(1000, { weight: 1n, next: 9n, share: 1n, sending: 0 })])).toBe("open");
        expect(chainSays(batch, null)).toBe("open");
    });
});

describe("sending what waits", () => {
    it("is one transaction at a time, and a batch put in place meanwhile is left alone by the answer", async () => {
        const { said, waiting } = host();
        const batch = batchOf(5);
        waiting.set(batch);
        const first = waiting.send();
        expect(waiting.send()).toBe(first);
        expect([said.submits.length, waiting.busy, waiting.discard()]).toEqual([1, true, false]);
        said.submits[0].took();
        await first;
        expect([waiting.busy, said.sending]).toEqual([false, [true, false]]);
        // Nothing waits: nothing is sent.
        await waiting.send();
        expect(said.submits).toHaveLength(1);
    });

    it("is not done from a page nobody sees, or for an account that is not the one signed in", async () => {
        const hidden = host({ hidden: () => true });
        hidden.waiting.set(batchOf(5));
        await hidden.waiting.send();
        expect([hidden.said.submits.length, hidden.waiting.current?.retry]).toEqual([0, undefined]);

        for (const of of [{ user: () => "bob" }, { live: () => false }]) {
            const other = host(of);
            other.waiting.set(batchOf(5));
            await expect(other.waiting.send()).rejects.toThrow(SIGN_IN_AGAIN);
            // They wait for that account, and are not erased.
            expect([other.said.submits.length, other.waiting.current?.retry, erased(other.said.kept)]).toEqual([0, true, false]);
        }
        // What waits for an account is kept for it by the plugin only while it is the one signed in.
        const bob = host({ user: () => "bob" });
        bob.waiting.set(batchOf(5));
        expect(bob.said.kept).toEqual([]);
        // Somebody else signs in: nothing waits in the page, and the plugin is told nothing.
        const { said, waiting } = host();
        waiting.set(batchOf(5));
        waiting.leave();
        expect([waiting.current, said.kept]).toEqual([null, [["5"]]]);
    });

    it("is thrown away on the person's own word", () => {
        const { said, waiting } = host();
        waiting.set(batchOf(5));
        expect(waiting.discard()).toBe(true);
        expect([waiting.current, erased(said.kept), said.taken.length]).toEqual([null, true, 0]);
    });
});
