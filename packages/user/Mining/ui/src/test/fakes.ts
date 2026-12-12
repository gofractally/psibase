// What the stop tests put in place of the browser's background threads,
// its graphics processor and the client plugin: no browser, no node, no
// chain. A fake thread does nothing by itself: the test says what it
// answers and when, so that "a batch that was already running" is a line
// of the test and not a race.
import { vi } from "vitest";

import type { ClientPluginState } from "@psibase/common-lib";

import type { MiningPlugin } from "@/lib/plugin";

/** One background thread, as the page sees one. */
export class FakeWorker {
    /** Every thread made since `FakeWorker.reset()`. */
    static made: FakeWorker[] = [];
    static reset() {
        FakeWorker.made = [];
    }
    /** Those not terminated. */
    static alive() {
        return FakeWorker.made.filter((w) => !w.terminated);
    }

    onmessage: ((event: MessageEvent) => void) | null = null;
    onerror: ((event: ErrorEvent) => void) | null = null;
    terminated = false;
    /** What the page sent it. */
    given: { kind: string; id: number; effort: number }[] = [];

    constructor(
        readonly url: URL | string,
        readonly options?: WorkerOptions,
    ) {
        FakeWorker.made.push(this);
    }

    postMessage(message: { kind: string; id: number; effort: number }) {
        if (this.terminated) throw new Error("the page sent work to a thread it had terminated");
        this.given.push(message);
    }

    terminate() {
        this.terminated = true;
    }

    /**
     * The thread says something. DELIVERED WHATEVER THE PAGE DID SINCE: a
     * message a thread posted before it was terminated is already on its
     * way, and nothing in the standard takes it back (Chromium happens to
     * drop it; a page must not count on that).
     */
    say(message: { kind: "ready" } | { kind: "hashes"; id: number; count: number } | { kind: "found"; id: number; header: Uint8Array }) {
        this.onmessage?.({ data: message } as MessageEvent);
    }
}

/**
 * The browser's word on whether the page is drawn (IntersectionObserver),
 * which is how a page in a frame learns that the frame is not shown: the
 * dock keeps the frame of an app that is not in front, with `display: none`,
 * and `document.hidden` stays false in it. The test says when.
 */
export class FakeDrawn {
    static watching: FakeDrawn[] = [];
    static reset() {
        FakeDrawn.watching = [];
    }
    /** The browser says the page is drawn, or is not. */
    static say(drawn: boolean) {
        FakeDrawn.watching.forEach((w) => w.callback([{ isIntersecting: drawn } as IntersectionObserverEntry]));
    }
    constructor(readonly callback: (entries: IntersectionObserverEntry[]) => void) {}
    observe() {
        FakeDrawn.watching.push(this);
    }
    disconnect() {
        FakeDrawn.watching = FakeDrawn.watching.filter((w) => w !== this);
    }
}

/** A promise the test settles. */
export const held = <T>() => {
    let resolve!: (value: T) => void;
    let reject!: (reason: unknown) => void;
    const promise = new Promise<T>((yes, no) => {
        resolve = yes;
        reject = no;
    });
    return { promise, resolve, reject };
};

const hexOf = (byte: number, length: number) => byte.toString(16).padStart(2, "0").repeat(length);

/** The plugin's answer to `work`: block `n` of a started network, at an easy target. */
export const workAnswer = (n: number) => ({
    started: true,
    account: "alice",
    block_id: hexOf(n, 32),
    block_num: n,
    fresh_through: n + 8,
    window: 1,
    target: "00" + hexOf(0xff, 31),
    commitment: hexOf(n + 100, 32),
    pot: 1000,
    precision: 4,
    token_name: "PSI",
    window_blocks: 10,
    proof_blocks: 5,
});

/**
 * The client plugin at its API. `work` answers the next block each time,
 * at once, unless the test holds it (`holdWork`); `submit` answers at once
 * unless held (`holdSubmit`); every call is recorded.
 */
export const fakePlugin = (user = "alice") => {
    let block = 0;
    let holding: ReturnType<typeof held<ReturnType<typeof workAnswer>>>[] | undefined;
    let sending: ReturnType<typeof held<string>>[] | undefined;
    const sessions: ((state: ClientPluginState) => void)[] = [];
    const state = { status: "ready", user } as unknown as ClientPluginState;
    const calls: { method: string; args: unknown }[] = [];
    const call = vi.fn(async (method: string, args: unknown) => {
        calls.push({ method, args });
        if (method === "work") {
            if (holding) {
                const wait = held<ReturnType<typeof workAnswer>>();
                holding.push(wait);
                return wait.promise;
            }
            return workAnswer(++block);
        }
        if (method === "submit") {
            if (sending) {
                const wait = held<string>();
                sending.push(wait);
                return wait.promise;
            }
            return hexOf(0xab, 32);
        }
        if (method === "collect") return (args as { headers: string[] }).headers.map((header) => ({ header, state: "waiting", amount: 0 }));
        throw new Error(`the fake plugin has no ${method}`);
    });
    return {
        plugin: { call, state: () => state, onState: () => () => {}, onSession: (handler: (state: ClientPluginState) => void) => (sessions.push(handler), () => {}) } as unknown as MiningPlugin,
        calls,
        /** How many times `method` was called. */
        count: (method: string) => calls.filter((c) => c.method === method).length,
        /** From now on `work` does not answer until the test lets it. */
        holdWork: () => void (holding = []),
        /** Answers every `work` that is held, and stops holding. */
        letWork: () => {
            const waiting = holding ?? [];
            holding = undefined;
            waiting.forEach((wait) => wait.resolve(workAnswer(++block)));
        },
        /** From now on `submit` does not answer until the test lets it: a transaction takes about a second. */
        holdSubmit: () => void (sending = []),
        /** The oldest `submit` that is held is answered. False: none was held. */
        letSubmit: () => {
            const wait = sending?.shift();
            wait?.resolve(hexOf(0xab, 32));
            return !!wait;
        },
        /** The session the page talked to is over (another account, or nobody). */
        endSession: () => sessions.forEach((handler) => handler(state)),
    };
};
