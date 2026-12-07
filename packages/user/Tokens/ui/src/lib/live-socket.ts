// The live view's messages as the wallet uses them: what they mean and in
// what order they are applied. Nothing here touches the network, the plugin
// or React, so all of it can be tested directly. (The socket itself is the
// supervisor's: see `queryOwnService` in common-lib.)

/** What the node said, as the supervisor passes it on. */
export type LiveMessage =
    /** The answer to the wallet query, read at `block`. */
    | { type: "result"; block: number; status: number; body: string }
    /** The events of one block: `bodies` in the order they were emitted. */
    | { type: "events"; block: number; bodies: Uint8Array[] }
    /** Events were lost, or could not be sent from the answer's block on. */
    | { type: "reset" | "gap"; block: number };

/** How long to wait before the nth new attempt (0 is the first retry). */
export function retryDelayMs(attempt: number): number {
    const steps = [1000, 2000, 5000];
    return steps[attempt] ?? 10000;
}

/**
 * How long to wait before asking a node again that said it has no place
 * for the socket (it sends events to as many as it allows): 30 to 60
 * seconds, spread so that the pages it turned away do not all come back
 * together. `random` is in [0, 1).
 */
export function fullRetryDelayMs(random = Math.random()): number {
    return 30_000 + Math.floor(random * 30_000);
}

/**
 * How long a socket has to stay open after the wallet's answer before a
 * page that was told the node is full says it is live again: a node with
 * no place for the socket closes it about 2 seconds after its last
 * request. (Events arriving say so sooner.)
 */
export const LIVE_AFTER_MS = 5000;

export type LiveViewLike<W> = {
    state: Uint8Array;
    wallet: W;
    restart: boolean;
};

export type LiveSessionDeps<W> = {
    /** `live.open`: the wallet the query's answer describes, as of `block`. */
    open: (answer: string, block: number) => Promise<LiveViewLike<W>>;
    /** `live.apply`: the wallet after the events of `block`. */
    apply: (
        state: Uint8Array,
        block: number,
        bodies: Uint8Array[],
    ) => Promise<LiveViewLike<W>>;
    /** A wallet to show. */
    onWallet: (wallet: W) => void;
    /** The view cannot be kept current; the caller starts again. */
    onFail: () => void;
    /**
     * The node took back what it had sent (the chain switched forks, or
     * this was the first subscription on a node that had been writing no
     * events and it fell inside a block): the view is right up to a block,
     * and the caller asks again at once. Without it a reset is a failure
     * like any other.
     */
    onReset?: () => void;
};

/**
 * One life of the view, from the query's answer until it fails: opens the
 * view from the answer, then applies each later block's events, in order,
 * one call at a time. Messages that arrive while a call is in flight wait
 * their turn. The node sends only the events of blocks after the answer's,
 * so nothing has to be skipped; events of the answer's block or of one
 * before it, and of a block before the one the view has come to, are
 * passed over all the same.
 *
 * A block's events come in one message or in several (the node sends them
 * a transaction at a time, while the block is being built): a later
 * message of the block the view has come to is applied like the first.
 *
 * It ends itself on a reset, on a gap, on an answer that is not a 200, on
 * `restart`, on a failed call; the caller ends it (`stop`) when the
 * socket closes. After either, it does nothing. A reset is reported apart
 * from the rest (`onReset`), since nothing went wrong.
 */
export class LiveSession<W extends { block: number }> {
    private state: Uint8Array | null = null;
    /** The block the answer was read at: it is in the view whole. */
    private since = 0;
    /** The newest block the view has taken events of, or `since`. */
    private block = 0;
    private started = false;
    private busy = false;
    private stopped = false;
    private readonly queue: { block: number; bodies: Uint8Array[] }[] = [];
    private readonly waiting: (() => void)[] = [];

    constructor(private readonly deps: LiveSessionDeps<W>) {}

    receive(message: LiveMessage): void {
        if (this.stopped) return;
        switch (message.type) {
            case "result":
                // One query, one answer: only the first one opens the view.
                if (this.started) return;
                this.started = true;
                if (message.status !== 200) this.fail();
                else {
                    this.since = message.block;
                    void this.run(() =>
                        this.deps.open(message.body, message.block),
                    );
                }
                return;
            case "events":
                this.queue.push({
                    block: message.block,
                    bodies: message.bodies,
                });
                void this.drain();
                return;
            case "reset":
                if (this.deps.onReset) {
                    this.stop();
                    this.deps.onReset();
                } else this.fail();
                return;
            case "gap":
                this.fail();
                return;
        }
    }

    stop(): void {
        this.stopped = true;
        this.queue.length = 0;
        this.wake();
    }

    /**
     * Resolves when everything received so far has been applied (or the
     * session has ended): for a caller that is told nothing more will
     * come and wants what did come shown before it lets go.
     */
    settled(): Promise<void> {
        if (this.idle()) return Promise.resolve();
        return new Promise((resolve) => this.waiting.push(resolve));
    }

    private idle(): boolean {
        if (this.stopped) return true;
        if (this.busy) return false;
        // Before the answer nothing is applied; after it, what is queued is.
        return this.state === null ? !this.started : this.queue.length === 0;
    }

    private wake(): void {
        if (!this.idle()) return;
        for (const resolve of this.waiting.splice(0)) resolve();
    }

    private fail(): void {
        if (this.stopped) return;
        this.stop();
        this.deps.onFail();
    }

    /** Makes one plugin call and takes its result as the new view. */
    private async run(call: () => Promise<LiveViewLike<W>>): Promise<void> {
        this.busy = true;
        let view: LiveViewLike<W>;
        try {
            view = await call();
        } catch {
            this.fail();
            return;
        } finally {
            this.busy = false;
        }
        if (this.stopped) return;
        if (view.restart) {
            this.fail();
            return;
        }
        this.state = view.state;
        this.block = view.wallet.block;
        this.deps.onWallet(view.wallet);
        await this.drain();
        this.wake();
    }

    private async drain(): Promise<void> {
        // Nothing is applied before `open` has answered: until then there
        // is no state to apply it to.
        if (this.busy || this.stopped || this.state === null) return;
        for (;;) {
            const next = this.queue.shift();
            if (!next) return;
            // Already in what the wallet shows. Not so a further part
            // of the block it has come to.
            if (next.block <= this.since || next.block < this.block) continue;
            const state = this.state;
            await this.run(() =>
                this.deps.apply(state, next.block, next.bodies),
            );
            // `run` drains the rest itself.
            return;
        }
    }
}
