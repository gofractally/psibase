// A page that shows the user's installed apps live
// (gofractally/psibase#2311, sections 8 and 10).
//
// The supervisor keeps the list of apps the user installed and one socket
// to the node, for the network's home page (the app `www`) and for the
// apps the user has granted it to. An app that has not been granted is
// told so (`not-granted`) and may ask (`access`): the user then decides, on
// the supervisor's own prompt page. For each installed
// app it runs the app's plugin (`host:home/view`) and tells the page, at
// most once per block, what to show: each app's state and card, and notices
// of what happened. The page is never given a credential, a query's answer
// or an event: the supervisor holds those and the plugins read them.
//
// Who is asking is not in any message: the supervisor takes it from the
// origin of the page that sent the request.

export const LIVE_APPS_REQUEST = "LIVE_APPS_REQUEST" as const;
export const LIVE_APPS_MESSAGE = "LIVE_APPS_MESSAGE" as const;

/**
 * Page to supervisor. `id` names the request, and its answers carry it.
 * - `subscribe`: send the feed until `stop` with the same `id` (a new
 *   `subscribe` ends the one before);
 * - `list`, `install`, `remove`: answered once, with the installed apps;
 * - `retry`: starts one installed app again (a new query for it alone);
 *   answered with the installed apps;
 * - `access`: asks that this page's app be granted all of the above;
 * - `granted`, `revoke`: for the home page only: the apps that have been
 *   granted, and taking one's access away.
 */
export type LiveAppsRequest = {
    type: typeof LIVE_APPS_REQUEST;
    id: string;
} & (
    | { action: "subscribe" | "stop" | "list" | "access" | "granted" }
    | { action: "install" | "remove" | "retry" | "revoke"; app: string }
);

/**
 * Where an installed app is:
 * - `installing`: listed, nothing done yet;
 * - `loading plugin`: its plugin is being loaded and asked for its query;
 * - `querying`: the query was sent to the node (or is about to be again);
 * - `ready`: its card is current as of the feed's block;
 * - `failed`: it cannot be shown; `error` says why. It is not tried again
 *   until the page asks (`retry`) or subscribes to the feed again.
 */
export type LiveAppState =
    | "installing"
    | "loading plugin"
    | "querying"
    | "ready"
    | "failed";

/**
 * Why an app cannot be shown: one of a fixed set of causes, each with fixed
 * words. Nothing in it is an app's own text: what a plugin said when it
 * failed stays in the supervisor's console.
 * - `not-allowed`: the app's plugin does not let this page read;
 * - `sign-in-first`: the user has no session for that app on this device;
 * - `query-failed`: the app's service refused or failed its query;
 *   `status` is the HTTP status, and nothing else of the answer;
 * - `plugin-error`: the app's plugin could not be loaded, failed, or
 *   returned what cannot be used;
 * - `connection`: the node closed the connection or lost the app's events,
 *   again and again.
 */
export type LiveAppError = {
    code:
        | "not-allowed"
        | "sign-in-first"
        | "query-failed"
        | "plugin-error"
        | "connection";
    text: string;
    status?: number;
};

/** What an app's plugin said to show for it. */
export type LiveCard = {
    title: string;
    lines: { label: string; value: string }[];
    /** A path inside the app. */
    link: string;
};

export type LiveApp = {
    app: string;
    state: LiveAppState;
    /** The last card the plugin gave; it stays while the app is queried again. */
    card?: LiveCard;
    error?: LiveAppError;
};

/** Something that happened, in the words of the app's plugin. */
export type LiveNotice = {
    app: string;
    title: string;
    text: string;
    /** A path inside the app. */
    link: string;
    /** The block it happened in, and that block's time (ms since the epoch). */
    block: number;
    time: number;
};

/** Kept by the supervisor as it goes; nothing is asked of the node for them. */
export type LiveCounters = {
    /** Queries sent on the socket. */
    queries: number;
    /** Bytes of the socket's messages, each way. */
    bytesSent: number;
    bytesReceived: number;
    /** Events of installed apps received, and blocks announced. */
    events: number;
    blocks: number;
    plugins: {
        app: string;
        /** How long its plugin took to be ready the first time, in ms. */
        loadMs?: number;
        /** Calls made into it, and the time they took together, in ms. */
        calls: number;
        callMs: number;
    }[];
};

/**
 * One message of the feed: the whole of what to show, and the notices that
 * are new since the message before. With `block`, everything is as of the
 * end of that block; without, something changed that has no block (an app
 * began loading or failed, the connection was lost or made).
 */
export type LiveFeed = {
    /**
     * The supervisor's socket to the node. `idle`: not needed (signed out).
     * `full`: the node answered what it was asked and then closed the
     * socket, because it sends events to as many as it allows. What is
     * shown is as of those answers and is not kept current; the
     * supervisor asks again from time to time (half a minute or more
     * apart) and says `open` once the node sends it events.
     */
    connection: "idle" | "connecting" | "open" | "lost" | "full";
    /** Whether anybody is signed in at this page's app. If not, `apps` is empty. */
    signedIn: boolean;
    /** The signed-in account's name, and nothing else about it. */
    user?: string;
    block?: number;
    /** The block's time, ms since the epoch. */
    time?: number;
    apps: LiveApp[];
    notices: LiveNotice[];
    counters: LiveCounters;
};

export type LiveAppsPayload =
    | { kind: "feed"; feed: LiveFeed }
    /** The answer to `list`, `install` and `remove`: the installed apps. */
    | { kind: "apps"; apps: string[] }
    /**
     * This page's app has not been granted the user's installed apps. It
     * may ask with `access`. A feed that gets this has ended.
     */
    | { kind: "not-granted" }
    /** The answer to `access`: this page's app has been granted. */
    | { kind: "access" }
    /**
     * The answer to `access` when the user has to decide: the page sends
     * them to the supervisor's prompt page and asks again when they return.
     */
    | { kind: "prompt" }
    /** The answer to `granted` and `revoke`: the apps that have access. */
    | { kind: "granted"; apps: string[] }
    /** The request was refused or failed. A feed that gets this has ended. */
    | { kind: "error"; message: string };

/** What a page that has not been granted is told, as an error's message. */
export const LIVE_APPS_NOT_GRANTED =
    "This app has not been granted the user's installed apps";

/** Supervisor to page. */
export interface LiveAppsMessage {
    type: typeof LIVE_APPS_MESSAGE;
    id: string;
    payload: LiveAppsPayload;
}

export const isLiveAppsRequest = (data: any): data is LiveAppsRequest =>
    !!data &&
    data.type === LIVE_APPS_REQUEST &&
    typeof data.id === "string" &&
    (["subscribe", "stop", "list", "access", "granted"].includes(data.action) ||
        (["install", "remove", "retry", "revoke"].includes(data.action) &&
            typeof data.app === "string"));

export const isLiveAppsMessage = (data: any): data is LiveAppsMessage =>
    !!data &&
    data.type === LIVE_APPS_MESSAGE &&
    typeof data.id === "string" &&
    !!data.payload;

export const buildLiveAppsRequest = (
    id: string,
    action: LiveAppsRequest["action"],
    app?: string,
): LiveAppsRequest =>
    action === "install" ||
    action === "remove" ||
    action === "retry" ||
    action === "revoke"
        ? { type: LIVE_APPS_REQUEST, id, action, app: app ?? "" }
        : { type: LIVE_APPS_REQUEST, id, action };

export const buildLiveAppsMessage = (
    id: string,
    payload: LiveAppsPayload,
): LiveAppsMessage => ({ type: LIVE_APPS_MESSAGE, id, payload });
