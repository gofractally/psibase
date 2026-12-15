// ONE PROOF IS SENT AT A TIME, AND NO LINE FORMS BEHIND IT.
//
// A browser finds proofs faster than it can send them: at the faucet's target a laptop finds several a second,
// and sending one is a handful of requests to the node, one after another. Sent as they are found they queue,
// each a little older when the chain sees it than the one before, until the chain refuses them as too old (seen
// 2026-12-14: 400 ms a request, a send took 9 s at the median and 17 s at the most, and proofs were refused at
// 24 to 30 blocks of age). So:
//
//   - at most one proof is on its way to the chain;
//   - a proof found meanwhile WAITS for its turn, and only the NEWEST waits: one that was waiting is let go
//     unsent when a newer is found ("replaced");
//   - when its turn comes, a proof that is already LATE is let go unsent too ("late"): the page does not send
//     what it expects the chain to refuse.

export interface OneAtATime<P> {
    /** Sends a proof and settles when the chain has answered, whatever it answered. It does not reject. */
    send(proof: P): Promise<void>;
    /** Whether the proof is too old to send, now. */
    late(proof: P): boolean;
    /** A proof let go unsent, and why. */
    dropped(proof: P, why: "late" | "replaced"): void;
}

export const oneAtATime = <P>(how: OneAtATime<P>) => {
    let flying = false;
    let waiting: { proof: P } | undefined;
    const go = (proof: P): void => {
        if (how.late(proof)) {
            how.dropped(proof, "late");
            return turn();
        }
        flying = true;
        void how
            .send(proof)
            .catch(() => undefined)
            .then(() => {
                flying = false;
                turn();
            });
    };
    const turn = (): void => {
        const next = waiting;
        waiting = undefined;
        if (next) go(next.proof);
    };
    return {
        /** A proof the miner found. */
        found(proof: P): void {
            if (!flying) return go(proof);
            if (waiting) how.dropped(waiting.proof, "replaced");
            waiting = { proof };
        },
        /** Lets go of the proof that waits, uncounted (the account changed). */
        clear(): void {
            waiting = undefined;
        },
    };
};
