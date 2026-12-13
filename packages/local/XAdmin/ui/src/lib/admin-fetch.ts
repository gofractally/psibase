// The admin pages' requests to hosts other than their own: this page's
// `fetch` behind src/lib/admin-requests.ts, which says what is attached to
// each and why. The shapes below are common-lib's (`getJson`, `postJson`,
// …), so that a request is what it was before it went through here.
import { RPCError, throwIfError } from "@psibase/common-lib";

import { type RequestOptions, adminRequests } from "./admin-requests";

import { adminWatch } from "./admin-watch";

let signedIn = false;

/**
 * Every request of this page, to any host, is watched for what its answer
 * says about who the visitor still is to the node (src/lib/admin-watch.ts):
 * the pages ask through `fetch` in many places (common-lib's helpers, the
 * hooks, the helpers below), and this is the one place they all pass. The
 * gate listens (src/admin-login/gate.tsx).
 */
export const adminWatcher = adminWatch({ adminOrigin: window.location.origin });
/**
 * The browser's own `fetch`, not watched: for the one request whose failing
 * says nothing about who the visitor is (the page asking for its own entry
 * document, src/lib/new-build-page.ts).
 */
export const plainFetch: typeof window.fetch = window.fetch.bind(window);
window.fetch = adminWatcher.watched(window.fetch.bind(window));

const sockets = new Set<WebSocket>();

/**
 * A WebSocket of the admin host's (`path` on it): the pages' one way to
 * open one. Its closing, where the page did not close it and the node gave
 * no reason of its own (1008: a filter it refused, a client too slow), is
 * told to the watcher; and the gate can close every one of them when the
 * visitor is no longer let in.
 */
export const adminWebSocket = (path: string): WebSocket => {
    const address = new URL(path, window.location.href);
    address.protocol = address.protocol === "http:" ? "ws:" : "wss:";
    const socket = new WebSocket(address);
    let opened = false;
    let ours = false;
    const close = socket.close.bind(socket);
    socket.close = (...how: Parameters<WebSocket["close"]>) => {
        ours = true;
        close(...how);
    };
    sockets.add(socket);
    socket.addEventListener("open", () => (opened = true));
    socket.addEventListener("close", (event) => {
        sockets.delete(socket);
        if (!ours && event.code !== 1008 && event.code !== 1000) adminWatcher.socketClosed(opened);
    });
    return socket;
};

/** Closes every WebSocket the pages hold. */
export const closeAdminSockets = () => [...sockets].forEach((socket) => socket.close());

const requests = adminRequests({
    ask: (address, init) => fetch(address, init),
    adminOrigin: window.location.origin,
    signedIn: () => signedIn,
    failure: (said) => new RPCError(said),
});

/** `fetch` for any request of the admin pages to another host. */
export const adminFetch = requests.fetch;

/** Drops the tokens held in memory. */
export const forgetAdminTokens = requests.forget;

/**
 * The node's word on whether a passkey session comes with this page's
 * requests. A token asked for as one kind of admin is not kept for the
 * other.
 */
export const setAdminSignedIn = (now: boolean) => {
    if (now !== signedIn) requests.forget();
    signedIn = now;
};

export const adminGetJson = async <T = unknown>(
    url: string,
    options: RequestOptions = {},
): Promise<T> =>
    (
        await throwIfError(
            await adminFetch(url, {
                ...options,
                method: "GET",
                headers: { Accept: "application/json", ...options.headers },
            }),
        )
    ).json();

export const adminPostJson = async (
    url: string,
    json: unknown,
    options: RequestOptions = {},
): Promise<Response> =>
    throwIfError(
        await adminFetch(url, {
            method: "POST",
            body: JSON.stringify(json),
            ...options,
            headers: { "Content-Type": "application/json", ...options.headers },
        }),
    );

export const adminPostGraphQL = async (
    url: string,
    query: string,
    options: RequestOptions = {},
): Promise<Response> =>
    throwIfError(
        await adminFetch(url, {
            method: "POST",
            body: query,
            ...options,
            headers: {
                "Content-Type": "application/graphql",
                ...options.headers,
            },
        }),
    );
