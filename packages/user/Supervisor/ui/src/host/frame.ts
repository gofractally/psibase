// The supervisor frame's side of the host of client plugins: it answers the
// pages' CLIENT_PLUGIN_REQUESTs (common-lib's client-plugin.ts) and gives
// the host (host.ts) the things only a document of the supervisor's origin
// has: who is signed in at an app and their token, the legacy key store
// that signs a transaction, the node's address.
//
// RULES
//   - The app is read from the ORIGIN of the window that posted, never from
//     a message. A page reaches its own app's client plugin and no other.
//   - Answers are posted to that window with that origin as the target.
//   - No token, no key and no other app's data is ever posted to a page.
//   - ONE USER PER HOST: an app entered as another account is another host
//     (and so another start of every plugin, with nothing carried over).
//
// WHO IS SIGNED IN
//   The account an app is entered as is public device state the sign-in
//   pages keep (`accountFor`, sign-in/device.ts): nobody there means a
//   guest, and no legacy plugin is loaded to learn it. The user's query
//   token is kept by the legacy plugin `host:auth`, sealed in its store,
//   and it is READ FROM THERE each time a host starts
//   (`Supervisor.hostIdentity`): the host keeps no token at rest, in any
//   form. It holds it in memory, sends it to the node, and gives it to no
//   page and no plugin. (An earlier form kept it in localStorage under
//   `HOST_IDENTITY_KEY`; that item is removed when this file loads.)
//
// SIGNING stays where it is: the user's keys are in the legacy key store
// behind `transact`, and a client plugin's transaction is handed to it
// (`legacy.submit`). The host never sees a key. (The design's vault, its
// own origin running vault.wasm, replaces this; it is not built.)
import {
    CLIENT_PLUGIN_MESSAGE,
    type ClientPluginRequest,
    isClientPluginRequest,
} from "@psibase/common-lib/messaging";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { loadGuestSession } from "../guest-session";
import { accountFor } from "../sign-in/device";
import { chainIdPromise, serviceFromOrigin } from "../utils";
import { failure } from "./events";
import { makeDeps } from "./deps";
import workerUrl from "./worker.ts?worker&url";
import { type Channel, ClientHost, type Payload, type SubmitRequest } from "./host";
import { APP_PLACEHOLDER, type FromHost, type HostLike, type ToHost, remoteHost } from "./remote";
import { HOST_IDENTITY_KEY } from "./storage-keys";

/** What the legacy supervisor does for the host. */
export type Legacy = {
    /** Who `origin`'s app is entered as, and their token for it (loads host:auth). */
    identity(origin: string): Promise<{ user: string | undefined; token: string | undefined }>;
    /** One transaction of these actions as `user`, signed by the key store; resolves when the node has it in a block. */
    submit(origin: string, user: string, actions: { service: string; method: string; data: Uint8Array }[]): Promise<void>;
};

type Identity = { user: string; token: string | undefined };

type Page = {
    channel: Channel;
    origin: string;
    window: Window;
    host: HostLike | undefined;
    closed: boolean;
};

/** The frame's host of client plugins: `handle` takes each CLIENT_PLUGIN_REQUEST. */
export const createClientPluginHost = (legacy: Legacy) => {
    const pages = new Map<string, Page>();
    /** One host per user ("": nobody). */
    const hosts = new Map<string, HostLike>();

    // Left by an earlier form of this file: a token is not kept at rest.
    try {
        window.localStorage.removeItem(HOST_IDENTITY_KEY);
    } catch {
        /* storage refused: there is nothing to remove then */
    }

    const identityOf = async (app: string, origin: string): Promise<Identity> => {
        if (!accountFor(app)) return { user: "", token: loadGuestSession()?.token };
        const { user, token } = await legacy.identity(origin);
        return user ? { user, token } : { user: "", token: loadGuestSession()?.token };
    };

    /** Has a client plugin's transaction signed by the key store, for the page at `origin`. */
    const sign = (origin: string, user: string) => async (request: SubmitRequest) => {
        if (!user) throw new Error(failure("not-signed-in", "sign in to do this"));
        // The page the host found to have asked must be a page of THIS
        // frame, which has one page: the one at `origin`.
        if (![...pages.values()].some((p) => p.channel === request.channel && p.origin === origin))
            throw new Error(failure("host", "the page that asked for this is not this frame's"));
        if (request.confirm)
            // What crosses apps is confirmed by the user on the
            // supervisor's own surface, which this host does not have
            // yet. Unconfirmed is not sent.
            throw new Error(failure("declined", "this needs your confirmation, which this client cannot ask for yet"));
        // The broker wrote each action's service as the plugin's own that
        // added it, and asks for confirmation when a transaction crosses
        // apps. This is the same rule once more, where the key is reached:
        // unconfirmed, a page gets its own app's actions signed and no
        // other's.
        const app = serviceFromOrigin(origin);
        const foreign = request.actions.find((a) => a.service !== app);
        if (!app || foreign)
            throw new Error(failure("host", `a transaction of ${foreign?.service ?? "another app"} is not signed for a page of ${app ?? "this origin"} unasked`));
        await legacy.submit(origin, user, request.actions);
        // The key store does not say the transaction's id.
        return { id: "" };
    };

    /** A host in this frame: where there is no SharedWorker, or when asked for (`?host=frame` in tests). */
    const local = async (identity: Identity, origin: string): Promise<HostLike> =>
        new ClientHost(
            await makeDeps({
                user: identity.user,
                token: () => identity.token,
                chain: await chainIdPromise,
                session: Date.now(),
                sibling: (app, path) => siblingUrl(null, app, path),
                submit: sign(origin, identity.user),
                refused: () => void renew(identity.user),
                log: (line) => console.debug(`client host: ${line}`),
            }),
        );

    /** PLAN A: the user's one host, in a SharedWorker shared by their tabs. */
    const shared = async (identity: Identity, origin: string): Promise<HostLike> => {
        const chain = await chainIdPromise;
        // The worker's script, built as a chunk of its own; its name is
        // what makes it one per user and chain.
        const worker = new SharedWorker(workerUrl, { name: `psibase-client-host:${chain}:${identity.user}` });
        // Held for as long as this frame lives: the host learns that it is gone.
        const lock = `psibase-client-host-frame:${crypto.randomUUID()}`;
        void navigator.locks.request(lock, () => new Promise<void>(() => undefined));
        worker.port.start();
        return remoteHost(
            {
                post: (message: ToHost) => worker.port.postMessage(message),
                onMessage: (handler) => worker.port.addEventListener("message", (e: MessageEvent<FromHost>) => handler(e.data)),
            },
            {
                t: "hello",
                user: identity.user,
                token: identity.token,
                chain,
                siblingTemplate: siblingUrl(null, APP_PLACEHOLDER, "/"),
                lock,
            },
            sign(origin, identity.user),
            // The node refused the token the host holds: what the key store
            // has for this page's app now, if it is still the same account.
            async () => {
                const app = serviceFromOrigin(origin);
                const now = app ? await identityOf(app, origin) : undefined;
                return now && now.user === identity.user ? now.token : undefined;
            },
            (reason) => console.error(`client host: the shared host refused this frame: ${reason}`),
        );
    };

    const useWorker =
        typeof SharedWorker !== "undefined" &&
        !!navigator.locks?.request &&
        new URLSearchParams(window.location.search).get("host") !== "frame";

    const hostFor = async (identity: Identity, origin: string): Promise<HostLike> => {
        const existing = hosts.get(identity.user);
        if (existing) return existing;
        let host: HostLike;
        if (useWorker) {
            try {
                host = await shared(identity, origin);
            } catch (e) {
                console.warn("client host: no shared worker here, the host runs in this frame:", e);
                host = await local(identity, origin);
            }
        } else host = await local(identity, origin);
        // Made while this one waited.
        const raced = hosts.get(identity.user);
        if (raced) {
            host.end();
            return raced;
        }
        hosts.set(identity.user, host);
        return host;
    };

    /** The node refused `user`'s token: the host is over; its pages are entered again. */
    const renew = async (user: string) => {
        const host = hosts.get(user);
        if (!host) return;
        hosts.delete(user);
        const mine = [...pages.values()].filter((p) => p.host === host);
        host.end();
        for (const page of mine) {
            page.host = undefined;
            await enter(page).catch(() => undefined);
        }
    };

    const enter = async (page: Page) => {
        const identity = await identityOf(page.channel.app, page.origin);
        const host = await hostFor(identity, page.origin);
        if (page.closed) return;
        page.host = host;
        host.attach(page.channel);
    };

    const handle = async (event: MessageEvent<ClientPluginRequest>) => {
        const request = event.data;
        const app = serviceFromOrigin(event.origin);
        const from = event.source as Window | null;
        if (!app || !from) return;
        // A channel belongs to the window and origin that opened it.
        const key = `${event.origin} ${request.channel}`;
        const post = (payload: Payload) =>
            from.postMessage({ type: CLIENT_PLUGIN_MESSAGE, channel: request.channel, payload }, event.origin);
        if (request.action === "open") {
            if (pages.has(key)) return;
            const page: Page = { channel: { app, send: post }, origin: event.origin, window: from, host: undefined, closed: false };
            pages.set(key, page);
            entering.set(
                key,
                enter(page).catch((e) =>
                    post({
                        kind: "state",
                        state: { status: "stale", reason: `the host could not start: ${(e as Error)?.message ?? e}`, user: "", service: app, session: 0 },
                    }),
                ),
            );
            return;
        }
        const page = pages.get(key);
        if (!page || page.window !== from) return;
        if (request.action === "close") {
            page.closed = true;
            pages.delete(key);
            entering.delete(key);
            page.host?.detach(page.channel);
            return;
        }
        await entering.get(key);
        if (page.host) page.host.call(page.channel, request.id, request.method, request.args);
        else
            post({ kind: "reply", id: request.id, ok: false, source: "host", code: "unavailable", message: "the host could not start" });
    };
    const entering = new Map<string, Promise<unknown>>();


    // Another account at an app (the sign-in pages write the device's
    // record): the pages of that app are entered again, as who it now is.
    window.addEventListener("storage", (event) => {
        if (event.key !== "psibase.accounts.v1") return;
        for (const page of pages.values()) {
            const now = accountFor(page.channel.app) || "";
            const host = page.host;
            if (!host || hosts.get(now) === host) continue;
            host.detach(page.channel);
            page.host = undefined;
            page.channel.send({
                kind: "state",
                state: { status: "starting", reason: "", user: now, service: page.channel.app, session: 0 },
            });
            void enter(page).catch(() => undefined);
        }
    });

    return { handle: (event: MessageEvent) => void (isClientPluginRequest(event.data) && handle(event)) };
};
