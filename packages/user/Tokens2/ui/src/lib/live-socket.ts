// The live view's messages as the wallet uses them: what they mean and in
// what order they are applied. Nothing here touches the network, the plugin
// or React, so all of it can be tested directly. (The socket itself is the
// supervisor's: see `subscribeOwnEvents` in common-lib.)

/** What the node said, as the supervisor passes it on. */
export type LiveMessage =
    | { type: "subscribed"; block: number }
    /** The events of one block: `bodies` in the order they were emitted. */
    | { type: "events"; block: number; bodies: Uint8Array[] }
    | { type: "reset"; block: number };

/** How long to wait before the nth new attempt (0 is the first retry). */
export function retryDelayMs(attempt: number): number {
    const steps = [1000, 2000, 5000];
    return steps[attempt] ?? 10000;
}

export type LiveViewLike<W> = {
    state: Uint8Array;
    wallet: W;
    restart: boolean;
};

export type LiveSessionDeps<W> = {
    /** `live.start`: the wallet as of now. */
    start: () => Promise<LiveViewLike<W>>;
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
};

/**
 * One life of the view, from "subscribed" until it fails: asks once, then
 * applies each later block's events, in order, one call at a time.
 * Messages that arrive while a call is in flight wait their turn.
 *
 * It ends itself on a reset, on `restart`, on a failed call; the caller
 * ends it (`stop`) when the subscription closes. After either, it does nothing.
 */
export class LiveSession<W extends { block: number }> {
    private state: Uint8Array | null = null;
    private block = 0;
    private started = false;
    private busy = false;
    private stopped = false;
    private readonly queue: { block: number; bodies: Uint8Array[] }[] = [];

    constructor(private readonly deps: LiveSessionDeps<W>) {}

    receive(message: LiveMessage): void {
        if (this.stopped) return;
        switch (message.type) {
            case "subscribed":
                // Only the first one starts the view.
                if (!this.started) {
                    this.started = true;
                    void this.run(() => this.deps.start());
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
                this.fail();
                return;
        }
    }

    stop(): void {
        this.stopped = true;
        this.queue.length = 0;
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
    }

    private async drain(): Promise<void> {
        // Nothing is applied before `start` has answered: until then there
        // is no state to apply it to, and no block to compare with.
        if (this.busy || this.stopped || this.state === null) return;
        for (;;) {
            const next = this.queue.shift();
            if (!next) return;
            // Already in what the wallet shows.
            if (next.block <= this.block) continue;
            const state = this.state;
            await this.run(() =>
                this.deps.apply(state, next.block, next.bodies),
            );
            // `run` drains the rest itself.
            return;
        }
    }
}
