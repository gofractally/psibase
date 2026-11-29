// Each installed app's state, kept current by its own plugin. See
// home-page.ts for the whole.
//
// RULES enforced here:
//   - An app is shown only through its plugin's `host:home/view`, called as
//     the page the feed is for: if the plugin refuses that page, the app
//     is `failed: not allowed`. There is no other way to an app's data,
//     and access to the feed (grants.ts) does not stand in for it.
//   - An app's query is sent with the user's token for THAT app, obtained
//     in the same turn as the plugin's `query()`, handed straight to the
//     socket and not kept. No token: no query (never as nobody, never with
//     another app's token).
//   - An answer or events under a number that is not the app's current
//     subscription are dropped; events that arrive before their answer are
//     held for it; bodies of another service never reach an app's plugin.
//   - What a plugin returns is checked before it is used or shown
//     (plugin-output.ts).
//   - One thing at a time: every plugin call and every "block is complete"
//     goes through one queue, in the order the node sent them.
import type {
    LiveApp,
    LiveAppState,
    LiveCard,
    LiveNotice,
} from "@psibase/common-lib/messaging";

import { getRecoverableError } from "../plugin/errors";
import { NotGranted } from "./grants";
import { type AsPage, type PageTurn, NotAllowed } from "./home-page";
import { isAppName } from "./installed";
import {
    checkApplied,
    checkCard,
    checkRequest,
    viewBytes,
} from "./plugin-output";
import type { Codec, SocketMessage } from "./psio";
import { BLOCK_EVENT_SERVICE, type LiveSocket, backoffMs } from "./socket";

/** Queries in a row that may fail before an app is given up on. */
const MAX_ATTEMPTS = 5;

type App = {
    name: string;
    service: bigint;
    state: LiveAppState;
    error?: string;
    card?: LiveCard;
    /** The number its query was sent under; 0: it has no subscription. */
    sub: number;
    /** The plugin's view, from its query's answer on; opaque. */
    view?: Uint8Array;
    /** Events under `sub` that came before the answer. */
    held: { block: number; bodies: Uint8Array[] }[];
    /** Queries in a row that did not end in a view. */
    attempts: number;
    retry?: ReturnType<typeof setTimeout>;
    loadMs?: number;
    calls: number;
    callMs: number;
};

/** Somebody else is signed in at the page: nothing held is theirs. */
class UserChanged extends Error {}
/** The feed cannot go on as it is: another user, or access taken away. */
const over = (e: unknown) => e instanceof UserChanged || e instanceof NotGranted;

const reason = (e: unknown): string =>
    (typeof e === "object" && e !== null
        ? getRecoverableError(e)?.message
        : undefined) ?? (e instanceof Error ? e.message : String(e));

export type LiveApps = ReturnType<typeof createLiveApps>;

export const createLiveApps = (env: {
    /**
     * `Supervisor.asPage` behind the grant check: every turn is refused
     * (`NotGranted`) once the page's app is no longer on the user's list.
     */
    asPage: AsPage;
    /** The origin of the page the feed is for: plugin calls are made as it. */
    pageOrigin: string;
    /** Whose apps these are. A turn that finds another user ends them. */
    user: string;
    socket: LiveSocket;
    codec: Codec;
    account: (name: string) => bigint;
    /** Something changed; with `at`, that block is complete. */
    changed: (at?: { block: number; time: number }) => void;
    /** The user changed or the page's access ended: start over or stop. */
    startOver: () => void;
}) => {
    const apps: App[] = [];
    const counters = { events: 0, blocks: 0 };
    const blockService = env.account(BLOCK_EVENT_SERVICE);
    /** Not yet told to the page. */
    let notices: Omit<LiveNotice, "time">[] = [];
    /** The times of the latest blocks, to stamp notices with. */
    const blockTimes = new Map<number, number>();
    // The node wants a number used once per socket; these are used once at
    // all, and never 0, which is the block event's.
    let lastSub = 0;
    let stopped = false;

    // One thing at a time, in order.
    const jobs: (() => Promise<void> | void)[] = [];
    let working = false;
    const work = async () => {
        if (working) return;
        working = true;
        while (jobs.length && !stopped) {
            try {
                await jobs.shift()!();
            } catch (e) {
                if (over(e)) {
                    stopped = true;
                    env.startOver();
                } else console.error("Supervisor: live apps:", e);
            }
        }
        working = false;
    };
    const enqueue = (job: () => Promise<void> | void) => {
        jobs.push(job);
        void work();
    };

    const set = (app: App, state: LiveAppState, error?: string) => {
        app.state = state;
        app.error = error;
        env.changed();
    };

    /** The app has no subscription and no view from here on. */
    const drop = (app: App) => {
        clearTimeout(app.retry);
        const had = app.sub !== 0;
        app.sub = 0;
        app.view = undefined;
        app.held = [];
        return had;
    };

    const fail = (app: App, why: string) => {
        if (drop(app)) env.socket.unsubscribe(app.name);
        set(app, "failed", why);
    };

    /** Query again under a new number, after a wait that grows. */
    const again = (app: App, why: string) => {
        if (++app.attempts > MAX_ATTEMPTS) return fail(app, why);
        drop(app);
        app.retry = setTimeout(
            () => enqueue(() => start(app)),
            backoffMs(app.attempts - 1),
        );
        set(app, "querying");
    };

    /**
     * One turn with the app's plugin, as the page. `call` is
     * `host:home/view.<method>`; a refusal throws `NotAllowed`.
     */
    const turn = <T>(
        app: App,
        run: (
            call: (method: string, ...params: unknown[]) => any,
            turn: PageTurn,
        ) => T,
    ): Promise<T> =>
        env.asPage(env.pageOrigin, app.name, (found) => {
            if (found.user !== env.user) throw new UserChanged();
            app.loadMs ??= Math.round(found.loadMs);
            const call = (method: string, ...params: unknown[]) => {
                const began = performance.now();
                try {
                    return found.view(method, params);
                } finally {
                    ++app.calls;
                    app.callMs += performance.now() - began;
                }
            };
            return run(call, found);
        });

    /** A turn failed. True: the app is `failed` and nothing more is to be done. */
    const refused = (app: App, e: unknown): boolean => {
        if (over(e)) throw e;
        if (!(e instanceof NotAllowed)) return false;
        fail(app, "not allowed");
        return true;
    };

    /** installing -> loading plugin -> querying (or failed). */
    const start = async (app: App) => {
        // Removed or failed meanwhile; or the socket is lost, and the app
        // is started when it is open again.
        if (!apps.includes(app) || app.state === "failed" || !env.socket.isOpen())
            return;
        // It has a subscription already: it was started in the meantime.
        if (app.sub !== 0) return;
        set(app, "loading plugin");
        try {
            const sent = await turn(app, (call, { token }) => {
                if (!token)
                    throw new Error(`sign in to ${app.name} on this device first`);
                const request = checkRequest(call("query"));
                app.sub = ++lastSub;
                // The token for this app, with this app's query, and no
                // further than the socket.
                return env.socket.query(app.name, token, app.sub, request);
            });
            if (sent) return set(app, "querying");
            // The socket closed under it: as before it was started.
            drop(app);
            set(app, "installing");
        } catch (e) {
            if (!refused(app, e)) fail(app, reason(e));
        }
    };

    /** querying -> ready: the answer to the app's query. */
    const answered = async (
        app: App,
        { sub, block, status, body }: Extract<SocketMessage, { type: "result" }>,
    ) => {
        if (sub !== app.sub) return;
        if (status !== 200)
            return again(app, `its query was answered with status ${status}`);
        try {
            await turn(app, (call) => {
                const view = viewBytes(call("open", body, block));
                app.card = checkCard(call("summary", view));
                app.view = view;
            });
        } catch (e) {
            if (!refused(app, e)) again(app, reason(e));
            return;
        }
        app.attempts = 0;
        // What came before the answer is applied next, before anything
        // that came after it.
        const held = app.held;
        app.held = [];
        jobs.unshift(
            ...held.map(({ block, bodies }) => () => events(app, sub, block, bodies)),
        );
        set(app, "ready");
    };

    /** One block's events of the app. */
    const events = async (
        app: App,
        sub: number,
        block: number,
        bodies: Uint8Array[],
    ) => {
        // Again, here: the subscription may have been replaced while this
        // waited its turn.
        if (sub !== app.sub) return;
        if (!app.view) return void app.held.push({ block, bodies });
        try {
            const restart = await turn(app, (call) => {
                const applied = checkApplied(call("apply", app.view, block, bodies));
                for (const notice of applied.notices)
                    notices.push({ app: app.name, ...notice, block });
                if (applied.restart) return true;
                app.card = checkCard(call("summary", applied.state));
                app.view = applied.state;
                return false;
            });
            if (restart) again(app, "its plugin asked to start over");
        } catch (e) {
            if (!refused(app, e)) again(app, reason(e));
        }
    };

    /** The app whose current subscription is `sub`; none: it is an old one. */
    const subscribed = (sub: number) =>
        sub === 0 ? undefined : apps.find((app) => app.sub === sub);

    return {
        /** Lists an app (state `installing`) and starts it if the socket is open. */
        add: (name: string) => {
            if (!isAppName(name) || apps.some((app) => app.name === name)) return;
            const app: App = {
                name,
                service: env.account(name),
                state: "installing",
                sub: 0,
                held: [],
                attempts: 0,
                calls: 0,
                callMs: 0,
            };
            apps.push(app);
            if (app.service === 0n) return set(app, "failed", "not an account");
            env.changed();
            enqueue(() => start(app));
        },

        remove: (name: string) => {
            const at = apps.findIndex((app) => app.name === name);
            if (at < 0) return;
            const [app] = apps.splice(at, 1);
            if (drop(app)) env.socket.unsubscribe(name);
            notices = notices.filter((notice) => notice.app !== name);
            env.changed();
        },

        /** The socket is open: every app that has not failed is started. */
        connected: () => {
            for (const app of apps)
                if (app.state !== "failed") enqueue(() => start(app));
        },

        /**
         * The socket is lost, and every subscription with it. An app whose
         * query was unanswered may be why (a token the node refuses closes
         * the socket), so that counts against it.
         */
        disconnected: () => {
            for (const app of apps) {
                if (app.state === "failed") continue;
                const unanswered = app.sub !== 0 && !app.view;
                drop(app);
                if (unanswered && ++app.attempts > MAX_ATTEMPTS)
                    app.error = "the node closed the connection on its query";
                app.state = app.error ? "failed" : "installing";
            }
        },

        /** A message of the socket. */
        receive: (message: SocketMessage) => {
            switch (message.type) {
                case "subscribed":
                    return;
                case "reset":
                    // The chain switched forks: every view is read again.
                    for (const app of apps)
                        if (app.sub) again(app, "the chain switched forks");
                    return;
                case "gap": {
                    const app = subscribed(message.sub);
                    if (app) again(app, "the node no longer had its events");
                    return;
                }
                case "result": {
                    const app = subscribed(message.sub);
                    if (app) enqueue(() => answered(app, message));
                    return;
                }
                case "events": {
                    const { sub, block } = message;
                    if (sub === 0) {
                        // Number 0 is the block event alone: it is the last
                        // of its block, so everything up to that block has
                        // been sent. Any other body under 0 is ignored.
                        for (const body of message.bodies) {
                            const at = env.codec.blockEvent(body, blockService);
                            if (!at) continue;
                            ++counters.blocks;
                            blockTimes.set(at.block, at.time);
                            blockTimes.delete(at.block - 256);
                            // In its turn: after what the plugins were
                            // still to be given of that block.
                            enqueue(() => env.changed(at));
                        }
                        return;
                    }
                    const app = subscribed(sub);
                    if (!app) return;
                    const bodies = message.bodies.filter(
                        (body) => env.codec.serviceOf(body) === app.service,
                    );
                    counters.events += bodies.length;
                    if (bodies.length)
                        enqueue(() => events(app, sub, block, bodies));
                    return;
                }
            }
        },

        /** Nothing more is done: no call, no timer. */
        stop: () => {
            stopped = true;
            jobs.length = 0;
            apps.forEach(drop);
        },

        /** What the page is shown of each app: never its view or its query. */
        list: (): LiveApp[] =>
            apps.map(({ name, state, card, error }) => ({
                app: name,
                state,
                ...(card && { card }),
                ...(error && { error }),
            })),

        /**
         * The notices not yet told, each with its block's time (the time of
         * the block being told, `at`, if its own block's was not seen).
         */
        takeNotices: (at: { block: number; time: number }): LiveNotice[] => {
            const told = notices.map((notice) => ({
                ...notice,
                time: blockTimes.get(notice.block) ?? at.time,
            }));
            notices = [];
            return told;
        },

        counters: () => ({
            ...counters,
            plugins: apps.map(({ name, loadMs, calls, callMs }) => ({
                app: name,
                ...(loadMs !== undefined && { loadMs }),
                calls,
                callMs: Math.round(callMs),
            })),
        }),
    };
};
