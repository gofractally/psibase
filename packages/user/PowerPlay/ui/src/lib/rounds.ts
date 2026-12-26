// What the page works out from the answers of its two live queries: which round a spin is made in, the
// ticket and the first nonce of it, whether there is something to collect, and an amount in words.
// Nothing here is the chain's rule: the service decides what a win is and what it is paid.
//
// THE DEVICE'S CLOCK is read for one thing only: WHEN a miner acts (which round a spin is made in, and
// sending what it found before the round closes). A miner has to act before a deadline, and nothing on
// the chain can tell it that time has passed. The chain judges every such action again at its own
// block's time, and nothing the page shows as a fact comes from the device's clock. It never decides
// that proofs found are worth nothing: what waits to be sent is dropped on the chain's word only
// (lib/waiting.ts).
import type { MineData } from "@/generated/mine.pql";
import type { PlayData } from "@/generated/play.pql";
import type { Kept } from "@/lib/plugin";
import { type Batch, combine, fromNonce, MIN_WINDOW_MS, SEND_EARLY_MS } from "@/miner/batch";
import { toHex } from "@/miner/bytes";
import { SPIN_MS, ticketOf, type Work } from "@/miner/spin";

export type State = NonNullable<PlayData["state"]>;
export type Round = NonNullable<NonNullable<PlayData["latest"]>[number]>;
export type Me = NonNullable<MineData["me"]>;

/** The seconds of a window, until the plugin's answer says them (`State.windowSeconds`). */
export const WINDOW_SECONDS = 420;
export const windowOf = (ms: number, seconds = WINDOW_SECONDS) => Math.floor(ms / 1000 / seconds);

const closesOf = (round: Round) => Number(round.closesAt) * 1000;

/**
 * The round a spin is made in: the newest of the rounds shown that takes wins for long enough yet to
 * finish a spin in it and send what it found.
 */
export function roundToMine(rounds: readonly (Round | null)[] | null | undefined, now: number): Round | undefined {
    return (rounds ?? [])
        .filter((round): round is Round => !!round && closesOf(round) - SEND_EARLY_MS - MIN_WINDOW_MS - SPIN_MS > now)
        .sort((a, b) => b.window - a.window)[0];
}

/** What the person's tries in a round are made for. */
export const workOf = (round: Round, me: Pick<Me, "account" | "number">): Work => ({
    window: round.window,
    account: me.account,
    ticket: ticketOf(round.seed, round.difficulty, me.number),
    program: toHex(round.program),
    difficulty: round.difficulty,
    closes: closesOf(round),
});

/**
 * The first nonce of a spin in a round: past every nonce the chain has taken of the person there (and
 * every one sent that the chain has not yet said), and past every one this page has tried.
 */
export const firstNonce = (round: Round, tried: bigint | undefined): bigint => {
    const taken = round.mine?.next ?? 0n;
    return tried !== undefined && tried > taken ? tried : taken;
};

/**
 * WHAT THE PLUGIN KEPT FOR THE PERSON AS WAITING, after the page was loaded again, as the batch to send:
 * the wins the chain can still take (it has the ones below the least nonce it takes next), if their round
 * is one the page holds. "taken": the chain has them all, so nothing of it is kept any longer. Null:
 * nothing of it can be sent by what the page holds now; it stays kept (the plugin drops it when the chain
 * says its round is closed).
 *
 * NO CLOCK IS READ: whether the round still takes them is the chain's to say when they reach it. A
 * device whose clock is ahead sends them all the same, and loses none the chain would take.
 */
export function keptBatch(kept: Kept | null, rounds: readonly (Round | null)[] | null | undefined, me: Pick<Me, "account" | "number">): Batch | "taken" | null {
    const round = (rounds ?? []).find((r): r is Round => !!r && r.window === kept?.window);
    if (!kept || !round) return null;
    let batch: Batch;
    try {
        // (A call that gave no bytes is answered with bytes as hex text, in capital letters: the page's are small.)
        const winners = kept.wins.map((win) => ({ nonce: BigInt(win.nonce).toString(), digest: typeof win.digest === "string" ? win.digest.toLowerCase() : toHex(win.digest) }));
        // (`combine` takes only wins of this round: a digest under its target.)
        batch = combine(null, workOf(round, me), winners, Number(kept.since));
    } catch {
        return null;
    }
    return fromNonce(batch, round.mine?.next ?? 0n) ?? "taken";
}

/** The service's words where Collect is pressed before any round of the person's has closed. */
export const NOT_CLOSED = "none of your rounds has closed yet";

/**
 * Whether Collect can be pressed: the person has earned something or holds a share in a round. Whether
 * a round has closed is the chain's to judge, at its own block's time, when the press reaches it.
 */
export const collectable = (me: Me | undefined): boolean => !!me && (me.earned > 0n || me.rounds.length > 0);

/** Whether the chain has said there is something to collect: an amount earned, or a round it has said closed. */
export const ready = (me: Me | undefined): boolean => !!me && (me.earned > 0n || me.rounds.some((held) => held.closed));

/**
 * When the first round the person holds a share in, and the chain has not said closed, closes: the
 * chain's own figure, in milliseconds since 1970, for a person to read. Undefined where there is none.
 */
export const closes = (me: Me | undefined): number | undefined => {
    const open = (me?.rounds ?? []).filter((held) => !held.closed).map((held) => Number(held.closesAt) * 1000);
    return open.length ? Math.min(...open) : undefined;
};

/** What the person's weight in rounds not yet credited is paid as the rounds stand, in the token `token`. */
export const inRounds = (me: Me | undefined, token: number): bigint => (me?.rounds ?? []).reduce((sum, held) => (held.token === token ? sum + held.share : sum), 0n);

/** What was credited to the person and is not yet paid, in the token `token`. */
const earnedIn = (me: Me | undefined, token: number): bigint => (me && me.earned && me.token === token ? me.earned : 0n);

/**
 * What the person has not collected yet, in the token `token`, as the rounds stand: what is earned and
 * not paid, and their share of every round they hold something in.
 */
export const notCollected = (me: Me | undefined, token: number): bigint => earnedIn(me, token) + inRounds(me, token);

/**
 * Of that, what the chain has said can be collected now: what is earned already, and the person's share
 * of each round the chain has said closed.
 */
export const readyNow = (me: Me | undefined, token: number): bigint =>
    earnedIn(me, token) + (me?.rounds ?? []).reduce((sum, held) => (held.closed && held.token === token ? sum + held.share : sum), 0n);

/** All the person was ever paid in the token `token`, as the chain keeps it: what Collect has brought so far. */
export const collectedEver = (me: Me | undefined, token: number): bigint => me?.paid.find((row) => row.token === token)?.amount ?? 0n;

/** An amount of a token in words: its units with the token's decimal places, and what the token is called. */
export function amount(units: bigint, precision: number, label: string): string {
    const scale = 10n ** BigInt(precision);
    const fraction = precision ? (units % scale).toString().padStart(precision, "0").replace(/0+$/, "") : "";
    return `${(units / scale).toLocaleString("en-US")}${fraction ? `.${fraction}` : ""} ${label}`.trim();
}

/** A length of time in a few words: seconds, then minutes, then hours. */
export const span = (seconds: number): string =>
    seconds < 90 ? `${Math.max(1, Math.round(seconds))} s` : seconds < 5400 ? `${Math.round(seconds / 60)} min` : `${(seconds / 3600).toFixed(seconds < 36000 ? 1 : 0)} h`;
