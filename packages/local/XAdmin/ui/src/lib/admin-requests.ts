// WHAT THE ADMIN PAGES SEND TO HOSTS OTHER THAN THEIR OWN
// (gofractally/psibase#2395, the admin token).
//
// A passkey admin's session is a cookie for the admin host only. The admin
// pages also ask the node's other services, each on a host of its own, where
// that cookie does not go. Every such request is made through `fetch` here,
// which says who is asking:
//
//   to the admin host itself      nothing is added: the cookie is the authority
//   signed in by passkey,
//     to a node service (`x-…`)   `Authorization: Bearer padm.<token>`, the token
//                                 from `POST /admin-login/token` on the admin host
//     to a chain service          the chain token from `POST /admin_login`
//   an admin by other means       the chain token to every other host, which is
//                                 what these pages sent before there was a passkey
//
// A token is asked for when the first request needs it, and kept in memory
// only. One that says when it ends is replaced once half of its life is gone,
// and once more when another host answers 401 to a passkey admin (the request
// is then sent again, one time). The chain token an admin by other means gets
// does not say when it ends and is kept as it is.
//
// Nothing here reads `window`: the page gives its `fetch` and its origin
// (src/lib/admin-fetch.ts), a test gives its own.

import { failedResponse } from "../../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";

type Headers = Record<string, string>;
export type RequestOptions = Omit<RequestInit, "headers"> & {
    headers?: Headers;
};
type Fetch = (address: string, init?: RequestInit) => Promise<Response>;

interface Token {
    value: string;
    /** When it was received, and when it ends (ms); no end: kept until forgotten. */
    since: number;
    until?: number;
}

/** A token is replaced once half of its life is gone. */
const stale = (token: Token, now: number) =>
    token.until !== undefined &&
    now >= token.since + (token.until - token.since) / 2;

/**
 * One token, fetched when first wanted and shared by the requests that want
 * it at the same moment. `fetchOne` gives nothing when the node has none to
 * give (it is then asked again the next time).
 */
const kept = (
    fetchOne: () => Promise<Omit<Token, "since"> | undefined>,
    now: () => number,
) => {
    let token: Token | undefined;
    let asking: Promise<Token | undefined> | undefined;
    /** Raised by `forget`: an answer asked for before it is not kept. */
    let generation = 0;
    const ask = () => {
        if (asking) return asking;
        const mine = generation;
        const made = (async () => {
            const got = await fetchOne();
            const fresh = got ? { ...got, since: now() } : undefined;
            if (mine === generation) token = fresh;
            return fresh;
        })();
        const done = () => {
            if (asking === made) asking = undefined;
        };
        asking = made;
        made.then(done, done);
        return made;
    };
    return {
        /** The token; a new one if `refused` (the value a host just answered 401 to) is still the one held. */
        get: async (refused?: string): Promise<string | undefined> => {
            if (
                token &&
                !stale(token, now()) &&
                (refused === undefined || token.value !== refused)
            )
                return token.value;
            return (await ask())?.value;
        },
        forget: () => {
            generation += 1;
            token = undefined;
            asking = undefined;
        },
    };
};

const text = (value: unknown) =>
    typeof value === "string" && value ? value : undefined;
const seconds = (value: unknown) =>
    typeof value === "number" && Number.isFinite(value) ? value : undefined;

export interface AdminRequestsOptions {
    /** The browser's `fetch`. */
    ask: Fetch;
    /** The admin host's origin: this page's. */
    adminOrigin: string;
    /** The node's word (`GET /admin-login/state`): a passkey session came with the page's requests. */
    signedIn: () => boolean;
    /** The time in ms. */
    now?: () => number;
    /** The error for a token the node refused to give, from the node's own words (of a refusal, its plain words: common-lib refusal.ts). */
    failure?: (said: string) => Error;
}

export const adminRequests = ({
    ask,
    adminOrigin,
    signedIn,
    now = () => Date.now(),
    failure = (said) => new Error(said),
}: AdminRequestsOptions) => {
    // The token for the node's own services: asked of the admin host, where
    // the cookie is what authorises the asking.
    const nodeToken = kept(async () => {
        const reply = await ask("/admin-login/token", {
            method: "POST",
            credentials: "same-origin",
            cache: "no-store",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        });
        if (!reply.ok) throw failure((await failedResponse(reply)).words);
        const said = (await reply.json()) as Record<string, unknown>;
        const value = text(said.token);
        const expires = seconds(said.expires);
        if (value === undefined || expires === undefined)
            throw failure("The node's answer is not an admin token.");
        return { value: `padm.${value}`, until: expires * 1000 };
    }, now);

    // The chain token, for the chain's services. A node with no chain has
    // none (503). Given for a passkey session it says when it ends
    // (`expires`); given to an admin by other means it does not.
    const chainToken = kept(async () => {
        // (A POST: the node makes and records a token for it.)
        const reply = await ask("/admin_login", {
            method: "POST",
            credentials: "same-origin",
            cache: "no-store",
            headers: { Accept: "application/json" },
        });
        if (reply.status === 503) return undefined;
        if (!reply.ok) throw failure((await failedResponse(reply)).words);
        const said = (await reply.json()) as Record<string, unknown>;
        const value = text(said.access_token);
        if (value === undefined)
            throw failure("The node's answer is not a chain token.");
        if (said.token_type !== "bearer")
            throw new Error(
                `unsupported admin login token_type: ${String(said.token_type)}`,
            );
        const expires = seconds(said.expires);
        return {
            value,
            until: expires === undefined ? undefined : expires * 1000,
        };
    }, now);

    /** The node's own services are the hosts named `x-…`; the token for them is of no use to any other. */
    const tokenFor = (host: string) =>
        signedIn() && host.startsWith("x-") ? nodeToken : chainToken;

    return {
        /**
         * `fetch`, for a request of the admin pages to any host. `address`
         * is absolute, or a path on the admin host.
         */
        fetch: async (
            address: string,
            init: RequestOptions = {},
        ): Promise<Response> => {
            const target = new URL(address, `${adminOrigin}/`);
            if (target.origin === adminOrigin) return ask(address, init);
            const token = tokenFor(target.hostname);
            const send = async (refused?: string) => {
                const value = await token.get(refused);
                const reply = await ask(
                    address,
                    value === undefined
                        ? init
                        : {
                              ...init,
                              headers: {
                                  ...init.headers,
                                  Authorization: `Bearer ${value}`,
                              },
                          },
                );
                return { reply, value };
            };
            const first = await send();
            // A passkey admin's tokens end with the session or before it;
            // one that was refused is replaced, and the request sent again
            // once. An admin by other means has no token that a new one
            // would better, and gets the answer as it came.
            if (
                first.reply.status !== 401 ||
                first.value === undefined ||
                !signedIn()
            )
                return first.reply;
            return (await send(first.value)).reply;
        },
        /** Drops both tokens from memory (at sign-out, and when who is asking changes). */
        forget: () => {
            nodeToken.forget();
            chainToken.forget();
        },
    };
};
