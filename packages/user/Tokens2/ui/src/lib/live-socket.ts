// The x-events socket as the wallet uses it: where it is, what its
// messages mean, and in what order they are applied. Nothing here touches
// the network, the plugin or React, so all of it can be tested directly.

/** A message from the node. */
export type LiveMessage =
    | { type: "subscribed"; block: number }
    /** The events of one block: `bodies` in the order they were emitted. */
    | { type: "events"; block: number; bodies: Uint8Array[] }
    | { type: "reset"; block: number };

const SUBSCRIBED = 0;
const EVENTS = 1;
const RESET = 2;

/**
 * Reads one binary message. Everything is little-endian:
 *
 *     [u8 0][u32 block]                                  subscribed
 *     [u8 1][u32 block][u32 n][u32 size]*n [body]*n      events
 *     [u8 2][u32 block]                                  reset
 *
 * Throws on anything else: a message that cannot be read means the view
 * can no longer be trusted, and the caller starts again.
 */
export function parseLiveMessage(data: ArrayBuffer | Uint8Array): LiveMessage {
    const bytes = data instanceof Uint8Array ? data : new Uint8Array(data);
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (bytes.byteLength < 5) throw new Error("live message too short");
    const kind = view.getUint8(0);
    const block = view.getUint32(1, true);

    if (kind === SUBSCRIBED || kind === RESET) {
        if (bytes.byteLength !== 5) {
            throw new Error("live message has trailing bytes");
        }
        return { type: kind === SUBSCRIBED ? "subscribed" : "reset", block };
    }
    if (kind !== EVENTS) throw new Error("unknown live message");

    if (bytes.byteLength < 9) throw new Error("live message too short");
    const count = view.getUint32(5, true);
    const sizesEnd = 9 + count * 4;
    // Compared before anything is allocated from `count`.
    if (sizesEnd > bytes.byteLength) {
        throw new Error("live message too short");
    }
    const bodies: Uint8Array[] = [];
    let offset = sizesEnd;
    for (let i = 0; i < count; i++) {
        const size = view.getUint32(9 + i * 4, true);
        if (offset + size > bytes.byteLength) {
            throw new Error("live message too short");
        }
        // A copy: the bodies are handed to the plugin, and must not share
        // the socket's buffer.
        bodies.push(bytes.slice(offset, offset + size));
        offset += size;
    }
    if (offset !== bytes.byteLength) {
        throw new Error("live message has trailing bytes");
    }
    return { type: "events", block, bodies };
}

/**
 * The address of the socket for a page at `location`: `/subscribe` on the
 * `x-events` host of the same network, with the page's scheme and port.
 * The root domain is the page's host without its first label.
 */
export function liveSocketUrl(location: {
    protocol: string;
    host: string;
}): string {
    const scheme = location.protocol === "https:" ? "wss:" : "ws:";
    const root = location.host.split(".").slice(1).join(".");
    return `${scheme}//x-events.${root}/subscribe`;
}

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
 * ends it (`stop`) when the socket closes. After either, it does nothing.
 */
export class LiveSession<W extends { block: number }> {
    private state: Uint8Array | null = null;
    private block = 0;
    private started = false;
    private busy = false;
    private stopped = false;
    private wantRefresh = false;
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

    /**
     * FALLBACK, not part of the design: asks for the wallet again
     * (`start`) on the same socket, once everything already received has
     * been applied. See `ANONYMOUS_SOCKET_FALLBACK` in `use-live-wallet`.
     * Before the first wallet it does nothing: that one is on its way.
     */
    refresh(): void {
        if (this.stopped || this.state === null) return;
        this.wantRefresh = true;
        void this.drain();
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
            if (!next) {
                if (this.wantRefresh) {
                    this.wantRefresh = false;
                    await this.run(() => this.deps.start());
                }
                return;
            }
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
