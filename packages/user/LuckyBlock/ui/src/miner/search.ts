import { fromHex, leadingZeroBits, toHex } from "./bytes";
import { type Engine, TICKET_BYTES } from "./engine";
import { rewardUnits } from "./payline";
import { MAX_BATCH, MAX_NONCE, SPIN_MS, type WorkerReply, type WorkerRequest } from "./spin";

const clock = () => performance.timeOrigin + performance.now();

/** A run of tries is steered to about this long, so Stop and the deadline are looked at that often. */
const RUN_MS = 40;
const MAX_RUN = 4_096;

/**
 * One spin: runs of tries from `first` on until the spin's time is up, the round stops taking wins,
 * or Stop. `engineFor` gives the miner of the ticket's round (made once a round, kept by the caller).
 */
export async function mine(
    { id, ticket: ticketHex, program, first, practice, deadline, limit = MAX_BATCH }: WorkerRequest,
    engineFor: (seed: Uint8Array, program: Uint8Array | undefined) => Promise<Engine>,
    post: (reply: WorkerReply) => void,
    now = clock,
    stopped = () => false,
    pollCommands?: () => Promise<void>,
) {
    const ticket = fromHex(ticketHex);
    if (ticket.length !== TICKET_BYTES) throw new Error("A work ticket is 41 bytes.");
    if (!Number.isInteger(limit) || limit < 1) throw new Error("Invalid batch capacity.");
    if (!/^\d+$/.test(first) || BigInt(first) > MAX_NONCE) throw new Error("Invalid first nonce.");
    const capacity = Math.min(MAX_BATCH, limit);
    const difficulty = ticket[32];
    const began = now();
    const end = Math.min(began + SPIN_MS, deadline);
    const expired = new Error("The miner was not ready in time. Pull again.");
    if (began >= end) throw expired;
    const engine = await engineFor(ticket.subarray(0, 32), program ? fromHex(program) : undefined);

    let nonce = BigInt(first);
    let tries = 1;
    let attempts = 0;
    let best: { nonce: bigint; digest: string } | undefined;
    const winners: { nonce: bigint; digest: string }[] = [];
    let units = 0;
    let lastReport = began;
    while (!stopped() && nonce <= MAX_NONCE) {
        const started = now();
        if (started >= end) break;
        const run = engine.search(ticket, nonce, tries);
        const finished = now();
        // Tries that ended after the spin's time are not the spin's: a win among them could be of a
        // round that takes no more.
        if (finished > end || run.tried === 0) break;
        attempts += run.tried;
        nonce += BigInt(run.tried);
        const digest = toHex(run.best.digest);
        if (!best || digest < best.digest) best = { nonce: run.best.nonce, digest };
        // A full batch does not end the game: the strongest wins that fit are kept. A local spin
        // keeps none.
        if (!practice) {
            for (const win of run.wins) {
                const found = { nonce: win.nonce, digest: toHex(win.digest) };
                if (winners.length < capacity) {
                    winners.push(found);
                    units += rewardUnits(found.digest, difficulty);
                    continue;
                }
                const weakest = winners.reduce((at, w, j) => (w.digest > winners[at].digest ? j : at), 0);
                if (found.digest < winners[weakest].digest) {
                    units += rewardUnits(found.digest, difficulty) - rewardUnits(winners[weakest].digest, difficulty);
                    winners[weakest] = found;
                }
            }
        }
        tries = Math.max(1, Math.min(MAX_RUN, Math.round((tries * RUN_MS) / Math.max(1, finished - started))));
        if (pollCommands) {
            await pollCommands();
            if (stopped()) return;
        }
        if (finished - lastReport >= 120) {
            post({ kind: "progress", id, attempts, digest: best.digest, elapsedMs: finished - began, rewardUnits: units });
            lastReport = finished;
        }
    }
    if (stopped()) return;
    if (!best) throw expired;
    // The chain takes an account's wins in a round by ascending nonce.
    winners.sort((a, b) => (a.nonce < b.nonce ? -1 : a.nonce > b.nonce ? 1 : 0));
    post({
        kind: "complete",
        id,
        attempts,
        bits: leadingZeroBits(fromHex(best.digest)),
        elapsedMs: now() - began,
        digest: best.digest,
        nonce: best.nonce.toString(),
        next: nonce.toString(),
        rewardUnits: units,
        winners: winners.map(({ nonce, digest }) => ({ nonce: nonce.toString(), digest })),
    });
}
