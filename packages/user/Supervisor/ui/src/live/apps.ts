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
//   - A token the node does not take costs THAT app its query and nothing
//     else: the node answers the query 401 under its number, applies
//     nothing of the message and keeps the socket open. Read by the status
//     alone. The app is asked again ONCE, at once, with the token a new
//     turn finds (no timer; not counted as a failure); a second 401 in a
//     row ends it until the page says `retry` or subscribes anew.
//   - An answer or events under a number that is not the app's current
//     subscription are dropped; events that arrive before their answer are
//     held for it; bodies of another service never reach an app's plugin.
//   - What a plugin returns is checked before it is used or shown
//     (plugin-output.ts).
//   - Why an app failed is told to the page as one of a fixed set of
//     causes in fixed words (`problem`). What a plugin said when it failed
//     is another app's text, perhaps from before that plugin checked who
//     was asking: it goes to the console and nowhere else.
//   - On every block the node announces, before the page is told of it,
//     whether the signed-in user is still the one the views were read as
//     is looked at (the storage entries that answer was read from; no
//     plugin turn). If not, the socket is closed FIRST, so that nothing
//     of the user before is applied or shown, and the feed starts over.
//   - One thing at a time: every plugin call and every "block is complete"
//     goes through one queue, in the order the node sent them.
import type {
    LiveApp,
    LiveAppError,
    LiveAppState,
    LiveCard,
    LiveNotice,
} from "@psibase/common-lib/messaging";

import { getRecoverableError } from "../plugin/errors";
import { NotGranted } from "./grants";
import {
    type AsPage,
    NotAllowed,
    type PageTurn,
    type StorageMark,
    unchanged,
} from "./home-page";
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

/** The causes the page is told, each in its fixed words. */
const WORDS: Record<LiveAppError["code"], string> = {
    "not-allowed": "This app does not share anything with this page.",
    "sign-in-first": "You have not signed in to this app on this device.",
    "query-failed": "The app's service did not answer its query.",
    "plugin-error": "The app's plugin could not be used.",
    connection: "The connection to the node kept failing for this app.",
};
const problem = (code: LiveAppError["code"], status?: number): LiveAppError => ({
    code,
    text: WORDS[code],
    ...(status !== undefined && { status }),
});
/**
 * A query the node REFUSED (it answered 403 under the query's number: the
 * app's service, or the node's own rule for it, does not let this page ask
 * that). The cause is `query-failed` still; "did not answer" is not true of
 * a refusal, so it has its own words.
 */
const REFUSED_WORDS = "The app's service refused its query.";
const refusal = (status: number): LiveAppError => ({
    ...problem("query-failed", status),
    text: REFUSED_WORDS,
});

type App = {
    name: string;
    service: bigint;
    state: LiveAppState;
    error?: LiveAppError;
    card?: LiveCard;
    /** The number its query was sent under; 0: it has no subscription. */
    sub: number;
    /** The plugin's view, from its query's answer on; opaque. */
    view?: Uint8Array;
    /** Events under `sub` that came before the answer. */
    held: { block: number; bodies: Uint8Array[] }[];
    /** Queries in a row that did not end in a view. */
    attempts: number;
    /** Asked again at once after a reset, and not ready since. */
    askedAgain?: boolean;
    /**
     * The node did not take the token that came with its query (401 under
     * its number) and it was asked again once since: a second 401 ends it.
     * Unset by an answer the node gave (200) and at the page's `retry`.
     */
    tokenAgain?: boolean;
    retry?: ReturnType<typeof setTimeout>;
    loadMs?: number;
    calls: number;
    callMs: number;
};

/** Somebody else is signed in at the page: nothing held is theirs. */
class UserChanged extends Error {}
/** The feed cannot go on as it is: another user, or access taken away. */
const over = (e: unknown) => e instanceof UserChanged || e instanceof NotGranted;

/** The user has no session for the app on this device: no token for it. */
class NoSession extends Error {}

/** A plugin's own words, for the console only: never for a page. */
const said = (e: unknown): string =>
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
    /** The storage entries `user` was read from, as they were then. */
    userKeys: StorageMark;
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
    /** As of the latest turn with the plugins. */
    let userKeys = env.userKeys;

    /** Everything stops and the feed starts over (as whoever it is now). */
    const startOver = () => {
        if (stopped) return;
        stopped = true;
        // First: nothing more arrives, and nothing in flight is applied.
        env.socket.close();
        env.startOver();
    };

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
                if (over(e)) startOver();
                else console.error("Supervisor: live apps:", e);
            }
        }
        working = false;
    };
    const enqueue = (job: () => Promise<void> | void) => {
        jobs.push(job);
        void work();
    };

    const set = (app: App, state: LiveAppState, error?: LiveAppError) => {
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

    /**
     * The app cannot be shown. `detail` (a plugin's own words, or the
     * like) is for the console; the page is told `why` in fixed words.
     */
    const fail = (app: App, why: LiveAppError, detail?: unknown) => {
        if (detail !== undefined)
            console.error(`Supervisor: live apps: ${app.name}: ${why.code}:`, detail);
        if (drop(app)) env.socket.unsubscribe(app.name);
        set(app, "failed", why);
    };

    /**
     * Query again under a new number, after a wait that grows; after too
     * many in a row the app is failed, for the last cause.
     */
    const again = (app: App, why: LiveAppError, detail?: unknown) => {
        if (++app.attempts > MAX_ATTEMPTS) return fail(app, why, detail);
        if (detail !== undefined)
            console.warn(`Supervisor: live apps: ${app.name}: ${why.code}:`, detail);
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
            if (stopped || found.user !== env.user) throw new UserChanged();
            userKeys = found.userKeys;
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

    /**
     * A turn failed. True: the app is `failed` and nothing more is to be
     * done (its plugin refused the page, or the user has no session for
     * it). False: its plugin failed, and `e` is the plugin's affair.
     */
    const refused = (app: App, e: unknown): boolean => {
        if (over(e)) throw e;
        if (e instanceof NotAllowed) fail(app, problem("not-allowed"));
        else if (e instanceof NoSession) fail(app, problem("sign-in-first"));
        else return false;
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
                if (!token) throw new NoSession();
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
            if (!refused(app, e)) fail(app, problem("plugin-error"), said(e));
        }
    };

    /**
     * The node did not take the token that came with the app's query: it
     * answered 401 under the query's number, applied nothing of that
     * message and kept the socket open. (A service's own 401 for a token
     * the node took reads the same, and is treated the same.)
     *
     * The first: ONE new turn, at once, in this same place of the queue:
     * the token it finds goes out with the query under a new number (the
     * same token, if nothing changed it: sent once more, and no oftener).
     * No timer, and not counted against the app.
     *
     * The second in a row: the app is ended as every failed app is, in the
     * words for one that is not signed in to, and the node is told to send
     * no more of it. That `unsubscribe` is needed here: a query the node
     * refused replaced nothing there, so what an EARLIER query of the app
     * subscribed to would go on arriving, unread. (It carries no token:
     * the node applies an `unsubscribe` without looking at one.)
     */
    const tokenRefused = (app: App) => {
        if (app.tokenAgain) return fail(app, problem("sign-in-first"));
        app.tokenAgain = true;
        drop(app);
        set(app, "installing");
        return start(app);
    };

    /** querying -> ready: the answer to the app's query. */
    const answered = async (
        app: App,
        { sub, block, status, body }: Extract<SocketMessage, { type: "result" }>,
    ) => {
        if (sub !== app.sub) return;
        // By the status alone: the words beside it are for a log.
        if (status === 401) return tokenRefused(app);
        // REFUSED: asked again it would be refused again, so the app fails
        // AT ONCE, with no wait and no count of tries; the page's `retry`
        // asks once more. (The socket stays, and so do the other apps.)
        if (status === 403) return fail(app, refusal(status));
        if (status !== 200)
            return again(app, problem("query-failed", status));
        // The node took the token: the next 401 is a first again.
        app.tokenAgain = false;
        try {
            await turn(app, (call) => {
                // Replaced while this waited for the plugins: not opened.
                if (sub !== app.sub) return;
                const view = viewBytes(call("open", body, block));
                app.card = checkCard(call("summary", view));
                app.view = view;
            });
        } catch (e) {
            if (!refused(app, e)) again(app, problem("plugin-error"), said(e));
            return;
        }
        if (sub !== app.sub) return;
        app.attempts = 0;
        app.askedAgain = false;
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
                // Replaced while this waited for the plugins: not applied.
                if (sub !== app.sub || !app.view) return false;
                const applied = checkApplied(call("apply", app.view, block, bodies));
                for (const notice of applied.notices)
                    notices.push({ app: app.name, ...notice, block });
                if (applied.restart) return true;
                app.card = checkCard(call("summary", applied.state));
                app.view = applied.state;
                return false;
            });
            if (restart) again(app, problem("plugin-error"), "asked to start over");
        } catch (e) {
            if (!refused(app, e)) again(app, problem("plugin-error"), said(e));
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
            if (app.service === 0n) return fail(app, problem("plugin-error"), "not an account");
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

        /**
         * Starts one app again, at the page's word: a new query for it
         * alone. The other apps and the socket are not touched.
         */
        retry: (name: string) => {
            const app = apps.find((one) => one.name === name);
            if (!app || app.service === 0n) return;
            // A query for the same service replaces the one before at the
            // node, so there is nothing to unsubscribe.
            drop(app);
            app.attempts = 0;
            app.tokenAgain = false;
            set(app, "installing");
            enqueue(() => start(app));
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
         *
         * ACCEPTED FOR NOW: it counts against EVERY app whose query was
         * unanswered, since the node does not say which one it closed the
         * socket for. One app with a bad token can therefore fail the
         * others that were being queried in the same rounds, after
         * MAX_ATTEMPTS of them; each can be started again with `retry`.
         */
        disconnected: () => {
            for (const app of apps) {
                if (app.state === "failed") continue;
                const unanswered = app.sub !== 0 && !app.view;
                drop(app);
                if (unanswered && ++app.attempts > MAX_ATTEMPTS)
                    app.error = problem("connection");
                app.state = app.error ? "failed" : "installing";
            }
        },

        /**
         * The node closed the socket for having no place for it, after
         * answering what it was asked: every subscription is gone and
         * nothing is wrong with any app. What an app showed stays shown,
         * as of its answer, until the socket is open again and it is
         * asked anew; an app that had no answer yet is as before it was
         * started.
         *
         * The same where the node closed a kept socket because the chain
         * goes on from another branch (socket.ts `on.switched`): every
         * subscription is gone, and nothing is wrong with any app.
         */
        paused: () => {
            for (const app of apps) {
                if (app.state === "failed") continue;
                drop(app);
                if (app.state !== "ready") app.state = "installing";
            }
        },

        /** A message of the socket. */
        receive: (message: SocketMessage) => {
            switch (message.type) {
                case "subscribed":
                    return;
                case "reset":
                    // The node took back what it had sent (the chain
                    // switched forks, or this socket was the first to
                    // subscribe and fell inside a block): every view is
                    // read again. Nothing is wrong with the connection,
                    // so at once and without counting it against the app;
                    // a second reset before the app was ready again is
                    // treated as a failure, with its wait.
                    for (const app of apps) {
                        if (!app.sub) continue;
                        if (app.askedAgain) {
                            again(app, problem("connection"));
                            continue;
                        }
                        app.askedAgain = true;
                        drop(app);
                        enqueue(() => start(app));
                    }
                    return;
                case "gap": {
                    const app = subscribed(message.sub);
                    if (app) again(app, problem("connection"));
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
                            // Still the same user? Looked at on every
                            // block, at once, before anything of this
                            // block is told. If not: the socket first.
                            if (!unchanged(userKeys)) return startOver();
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
