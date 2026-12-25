// THE PROOFS THAT WAIT TO BE SENT, and the only ways they stop waiting.
//
// A round's proofs wait in the page for up to a minute so that one transaction carries them, and the
// plugin keeps the same on the device meanwhile (its `keep`), so a page loaded again loses none.
//
// THE DEVICE'S CLOCK NEVER ERASES ONE. A clock that is wrong (ten minutes fast, say) would otherwise
// throw away proofs the chain would still take. What waits goes only
//   - when the chain has taken it (the answer to `submit`, or the chain's own word that it holds them);
//   - when the chain has said its round takes no more (it refused them as too late, or it has opened a
//     round two windows later);
//   - when the person discards it.
// Nothing in this file reads a clock. WHEN to send is the caller's to schedule (miner/batch.ts, `dueAt`);
// whether it was in time is the chain's to judge, at its own block's time.
import type { Round } from "@/lib/rounds";
import type { Batch } from "@/miner/batch";

/** The service's words where wins come after their round takes no more, or after its row is gone. */
export const TOO_LATE = ["the round takes no more wins", "no such round"];

export const CLOSED_UNSENT = "The round closed before its proofs were sent.";
export const SIGN_IN_AGAIN = "Sign in as this account again before sending its proofs.";

/**
 * WHAT THE CHAIN HAS SAID OF A BATCH THAT WAITS, by the rounds the plugin shows (the newest the chain has
 * opened, and the one before it):
 *   "closed": the chain has opened a round two or more windows after the batch's, so it takes no more;
 *   "taken":  the chain holds a nonce of the person's in that round past every one of the batch's, and
 *             nothing of theirs is on its way (so it is no guess of the plugin's): it has them all;
 *   "open":   neither. The device's clock has no say.
 */
export function chainSays(batch: Batch, rounds: readonly (Round | null)[] | null | undefined): "closed" | "taken" | "open" {
    const shown = (rounds ?? []).filter((round): round is Round => !!round);
    if (shown.some((round) => round.window > batch.work.window + 1)) return "closed";
    const mine = shown.find((round) => round.window === batch.work.window)?.mine;
    const last = batch.winners[batch.winners.length - 1];
    if (mine && last && mine.sending === 0 && mine.next > BigInt(last.nonce)) return "taken";
    return "open";
}

export type Host = {
    /** The account the plugin is signed in as; "": nobody. What waits is kept for it. */
    user: () => string;
    /** That sign-in is live and is the one this page holds: only then is anything sent. */
    live: () => boolean;
    /** The page is not shown: nothing is sent from a page nobody sees. */
    hidden: () => boolean;
    /** The plugin's `submit`: the batch's proofs, as one transaction. */
    submit: (batch: Batch) => Promise<unknown>;
    /** The plugin's `keep`: these wait, of the batch's round, in place of what was kept; none: nothing waits of it. */
    keep: (of: Batch, winners: Batch["winners"]) => void;
    /** What waits changed (null: nothing waits). */
    changed: (batch: Batch | null) => void;
    /** A transaction went out, or was answered. */
    sending: (sending: boolean) => void;
    /** The chain has this batch's proofs. */
    taken: (batch: Batch) => void;
};

export class Waiting {
    private batch: Batch | null = null;
    private request: Promise<void> | null = null;

    constructor(private readonly host: Host) {}

    /** What waits now. */
    get current(): Batch | null {
        return this.batch;
    }

    /** A transaction is out and not answered. */
    get busy(): boolean {
        return this.request !== null;
    }

    /**
     * Puts `batch` in place of what waits (null: nothing waits any more), and has the plugin keep the same
     * for its account. (A failure to keep changes nothing here: they wait in the page as before.)
     */
    set(batch: Batch | null) {
        const of = batch ?? this.batch;
        if (of && this.host.user() === of.work.account) this.host.keep(of, batch?.winners ?? []);
        this.batch = batch;
        this.host.changed(batch);
    }

    /** Somebody else is here now: nothing waits in the page. What waited stays kept for its account. */
    leave() {
        this.batch = null;
        this.host.changed(null);
    }

    /**
     * Sends what waits, as one transaction. Never a second while the first is not answered. It fails with
     * what to tell the person. Nothing is dropped here except on the chain's word.
     */
    send(): Promise<void> {
        if (this.request) return this.request;
        const batch = this.batch;
        const { host } = this;
        if (!batch || host.hidden()) return Promise.resolve();
        if (!host.live() || host.user() !== batch.work.account) {
            this.set({ ...batch, retry: true });
            return Promise.reject(new Error(SIGN_IN_AGAIN));
        }
        host.sending(true);
        const request = host
            .submit(batch)
            .then(() => {
                if (this.batch !== batch) return;
                this.set(null);
                host.taken(batch);
            })
            .catch((error: unknown) => {
                if (this.batch !== batch) return;
                const said = error instanceof Error ? error.message : String(error);
                // The chain's own refusal: the round takes no more wins. They can never be taken.
                if (TOO_LATE.some((words) => said.includes(words))) {
                    this.set(null);
                    throw new Error(CLOSED_UNSENT);
                }
                // No answer may mean the transaction is on the chain all the same. It is sent again only
                // when the person says so; the chain takes a nonce once, so nothing is paid twice.
                this.set({ ...batch, retry: true });
                throw error;
            })
            .finally(() => {
                this.request = null;
                host.sending(false);
            });
        this.request = request;
        return request;
    }

    /**
     * The rounds the plugin shows changed: what waits goes if the chain has said its round is closed, or
     * that it has the proofs already. Says which; null: it still waits.
     */
    heard(rounds: readonly (Round | null)[] | null | undefined): "closed" | "taken" | null {
        const batch = this.batch;
        if (!batch || this.request) return null;
        const says = chainSays(batch, rounds);
        if (says === "open") return null;
        this.set(null);
        if (says === "taken") this.host.taken(batch);
        return says;
    }

    /** The person's own word: what waits is thrown away. Not while a transaction is out. */
    discard(): boolean {
        if (this.request) return false;
        this.set(null);
        return true;
    }
}
