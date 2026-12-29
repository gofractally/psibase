import { rewardUnits } from "./payline";
import { evaluate, fromHex, leadingZeroBits, toHex, TICKET_BYTES, type Candidate, type PowExports } from "./pow";
import { MAX_BATCH, SPIN_MS, type WorkerReply, type WorkerRequest } from "./spin";

const clock = () => performance.timeOrigin + performance.now();

function isBetter(candidate: Uint8Array, best: Uint8Array) {
    for (let i = 0; i < candidate.length; i++) {
        if (candidate[i] !== best[i]) return candidate[i] < best[i];
    }
    return false;
}

export async function mine(
    { id, ticket: ticketHex, practice, deadline, limit = MAX_BATCH }: WorkerRequest,
    moduleFor: (ticket: Uint8Array) => Promise<PowExports>,
    post: (reply: WorkerReply) => void,
    now = clock,
    stopped = () => false,
    pollCommands?: () => Promise<void>,
) {
    const ticket = fromHex(ticketHex);
    if (ticket.length !== TICKET_BYTES) throw new Error("A work ticket must be 49 bytes.");
    if (!Number.isInteger(limit) || limit < 1) throw new Error("Invalid batch capacity.");
    const capacity = Math.min(MAX_BATCH, limit);
    const began = now();
    const end = Math.min(began + SPIN_MS, deadline);
    const expired = new Error("The miner was not ready in time. Pull again.");
    if (began >= end) throw expired;
    const module = await moduleFor(ticket);

    // The input digest is asynchronous. Recheck the deadline after it resolves,
    // immediately before entering the bounded Wasm call, which can suspend for WebCrypto.
    const timeout = new Error("Spin window elapsed");
    const guarded = {
        ...module,
        run(input: bigint, fuel: number) {
            if (stopped() || now() >= end) throw timeout;
            return module.run(input, fuel);
        },
    };
    // Two losing spins may have the same chain ticket. Start each search
    // at an independent point in the nonce space.
    let nonce = crypto.getRandomValues(new BigUint64Array(1))[0];
    let attempts = 0;
    let best: Candidate | undefined;
    const winners: { nonce: bigint; digest: string }[] = [];
    let units = 0;
    let weakest = 0;
    let lastReport = began;
    let lastPoll = began;
    while (!stopped() && now() < end) {
        let candidate: Candidate;
        try {
            candidate = await evaluate(guarded, ticket, nonce);
        } catch (error) {
            if (error === timeout) break;
            throw error;
        }
        if (now() > end) break;
        attempts++;
        if (!best || isBetter(candidate.digest, best.digest)) best = candidate;
        // A full batch must not end the game early. Keep the strongest proofs
        // that fit the live ticket. Local work never enters a batch.
        if (!practice && leadingZeroBits(candidate.digest) >= ticket[32]) {
            const digest = toHex(candidate.digest);
            if (winners.length < capacity) {
                winners.push({ nonce: candidate.nonce, digest });
                units += rewardUnits(digest, ticket[32]);
                if (digest > winners[weakest].digest) weakest = winners.length - 1;
            } else if (digest < winners[weakest].digest) {
                units += rewardUnits(digest, ticket[32]) - rewardUnits(winners[weakest].digest, ticket[32]);
                winners[weakest] = { nonce: candidate.nonce, digest };
                weakest = winners.reduce((i, w, j) => w.digest > winners[i].digest ? j : i, 0);
            }
        }
        nonce = BigInt.asUintN(64, nonce + 1n);
        const timestamp = now();
        if (pollCommands && timestamp - lastPoll >= 32) {
            lastPoll = timestamp;
            await pollCommands();
            if (stopped()) return;
        }
        if (timestamp - lastReport >= 120) {
            post({
                kind: "progress", id, attempts, digest: toHex(best.digest),
                elapsedMs: timestamp - began, rewardUnits: units,
            });
            lastReport = timestamp;
        }
    }
    if (!best) throw expired;
    // The chain requires increasing nonces even if the search wrapped at 2^64.
    winners.sort((a, b) => a.nonce < b.nonce ? -1 : a.nonce > b.nonce ? 1 : 0);
    post({
        kind: "complete", id, attempts, bits: leadingZeroBits(best.digest), elapsedMs: now() - began,
        digest: toHex(best.digest), gas: best.gas, nonce: best.nonce.toString(),
        rewardUnits: units,
        winners: winners.map(({ nonce, digest }) => ({ nonce: nonce.toString(), digest })),
    });
}
