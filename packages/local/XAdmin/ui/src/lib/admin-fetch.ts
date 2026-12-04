// The admin pages' requests to hosts other than their own: this page's
// `fetch` behind src/lib/admin-requests.ts, which says what is attached to
// each and why. The shapes below are common-lib's (`getJson`, `postJson`,
// …), so that a request is what it was before it went through here.
import { RPCError, throwIfError } from "@psibase/common-lib";

import { type RequestOptions, adminRequests } from "./admin-requests";

let signedIn = false;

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
