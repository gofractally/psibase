// What the page works out from the answers of its two live queries: which round a spin is made in, the
// ticket and the first nonce of it, whether there is something to collect, and an amount in words.
// Nothing here is the chain's rule: the service decides what a win is and what it is paid.
import type { MineData } from "@/generated/mine.pql";
import type { PlayData } from "@/generated/play.pql";
import { MIN_WINDOW_MS, SEND_EARLY_MS } from "@/miner/batch";
import { toHex } from "@/miner/bytes";
import { SPIN_MS, ticketOf, type Work } from "@/miner/spin";

export type State = NonNullable<PlayData["state"]>;
export type Round = NonNullable<NonNullable<PlayData["rounds"]>[number]>;
export type Me = NonNullable<MineData["me"]>;

/** The seconds of a window, until the plugin's answer says them (`State.windowSeconds`). */
export const WINDOW_SECONDS = 420;
/** A round is counted closed this long after it is: this device's clock may be ahead of the chain's. */
export const CLOSED_MARGIN_MS = 15_000;

export const windowOf = (ms: number, seconds = WINDOW_SECONDS) => Math.floor(ms / 1000 / seconds);
/** When the window after `window` begins, in milliseconds since 1970. */
export const windowEnd = (window: number, seconds = WINDOW_SECONDS) => (window + 1) * seconds * 1000;

const closes = (round: Round) => Number(round.closesAt) * 1000;

/**
 * The round a spin is made in: the newest of the rounds shown that takes wins for long enough yet to
 * finish a spin in it and send what it found.
 */
export function roundToMine(rounds: readonly (Round | null)[] | null | undefined, now: number): Round | undefined {
    return (rounds ?? [])
        .filter((round): round is Round => !!round && closes(round) - SEND_EARLY_MS - MIN_WINDOW_MS - SPIN_MS > now)
        .sort((a, b) => b.window - a.window)[0];
}

/** What the person's tries in a round are made for. */
export const workOf = (round: Round, me: Pick<Me, "account" | "number">): Work => ({
    window: round.window,
    account: me.account,
    ticket: ticketOf(round.seed, round.difficulty, me.number),
    program: toHex(round.program),
    difficulty: round.difficulty,
    closes: closes(round),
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
 * When the first of the rounds the person has a share in counts as closed, in milliseconds since 1970;
 * undefined where they have a share in none.
 */
export const closedAt = (me: Me | undefined, seconds = WINDOW_SECONDS): number | undefined =>
    me?.rounds.length ? Math.min(...me.rounds.map((held) => windowEnd(held.window + 1, seconds) + CLOSED_MARGIN_MS)) : undefined;

/** Whether a press of Collect would find something: an amount earned, or a share of a round that takes no more wins. */
export const collectable = (me: Me | undefined, now: number, seconds = WINDOW_SECONDS): boolean =>
    !!me && (me.earned > 0n || (closedAt(me, seconds) ?? Infinity) <= now);

/** What the person's weight in rounds not yet credited is paid as the rounds stand, in the token `token`. */
export const inRounds = (me: Me | undefined, token: number): bigint => (me?.rounds ?? []).reduce((sum, held) => (held.token === token ? sum + held.share : sum), 0n);

/** An amount of a token in words: its units with the token's decimal places, and what the token is called. */
export function amount(units: bigint, precision: number, label: string): string {
    const scale = 10n ** BigInt(precision);
    const fraction = precision ? (units % scale).toString().padStart(precision, "0").replace(/0+$/, "") : "";
    return `${(units / scale).toLocaleString("en-US")}${fraction ? `.${fraction}` : ""} ${label}`.trim();
}
