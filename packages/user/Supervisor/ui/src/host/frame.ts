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
import { failure } from "./failure";
import { serviceFromOrigin } from "./origin";
import workerUrl from "./worker.ts?worker&url";
import type { Channel, Payload, SubmitRequest } from "./host";
import { APP_PLACEHOLDER, type FromHost, type HostLike, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";
import { HOST_IDENTITY_KEY } from "./storage-keys";

/** What the legacy supervisor does for the host. */
export type Legacy = {
    /** Who `origin`'s app is entered as, and their token for it (loads host:auth). */
    identity(origin: string): Promise<{ user: string | undefined; token: string | undefined }>;
    /** One transaction of these actions as `user`, signed by the key store; resolves when the node has it in a block. */
    submit(origin: string, user: string, actions: { service: string; method: string; data: Uint8Array }[]): Promise<void>;
};

type Page = {
    channel: Channel;
    origin: string;
    window: Window;
    host: HostLike | undefined;
    closed: boolean;
};

/**
 * The frame's host of client plugins: `handle` takes each CLIENT_PLUGIN_REQUEST.
 * `chainIdPromise` is the network's chain id, from whoever made this frame
 * (each entry has its own way to it; this file starts no request of its own).
 */
export const createClientPluginHost = (legacy: Legacy, chainIdPromise: Promise<string>) => {
    const pages = new Map<string, Page>();
    /** One host per user ("": nobody). */
    const hosts = new Map<string, HostLike>();

    // Left by an earlier form of this file: a token is not kept at rest.
    try {
        window.localStorage.removeItem(HOST_IDENTITY_KEY);
    } catch {
        /* storage refused: there is nothing to remove then */
    }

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

    /** This frame's hello: a guest's token is at hand; a user's is read from the key store only if the host asks. */
    const greeting = async (user: string, lock: string) =>
        ({
            t: "hello",
            user,
            token: user ? undefined : loadGuestSession()?.token,
            chain: await chainIdPromise,
            siblingTemplate: siblingUrl(null, APP_PLACEHOLDER, "/"),
            lock,
        }) as const;
    /** The user's token from the key store, if the key store still has this page's app entered as `user`. */
    const tokenOf = (origin: string, user: string) => async () => {
        const now = await legacy.identity(origin);
        return now.user === user ? now.token : undefined;
    };
    const refusedFrame = (reason: string) => console.error(`client host: the host refused this frame: ${reason}`);

    /** A host in this frame: where there is no SharedWorker, or when asked for (`?host=frame` in tests). The same messages, with both ends here. */
    const local = async (user: string, origin: string): Promise<HostLike> => {
        // The host itself (the broker's driver, the socket's codec) is
        // loaded only here: a frame that relays to the worker does not need it.
        const [{ makeDeps }, { ClientHost }] = await Promise.all([import("./deps"), import("./host")]);
        const ports = memoryPorts();
        serveHost(
            async (hello, services) =>
                new ClientHost(
                    await makeDeps({
                        user: hello.user,
                        token: services.token,
                        chain: hello.chain,
                        session: Date.now(),
                        sibling: (app, path) => siblingUrl(null, app, path),
                        submit: services.submit,
                        refused: services.refused,
                        log: (line) => console.debug(`client host: ${line}`),
                    }),
                ),
            // This frame is gone when its host is.
            () => undefined,
        )(ports.host);
        return remoteHost(ports.frame, await greeting(user, ""), sign(origin, user), tokenOf(origin, user), refusedFrame);
    };

    /** PLAN A: the user's one host, in a SharedWorker shared by their tabs. */
    const shared = async (user: string, origin: string): Promise<HostLike> => {
        const chain = await chainIdPromise;
        // The worker's script, built as a chunk of its own; its name is
        // what makes it one per user and chain.
        const worker = new SharedWorker(workerUrl, { name: `psibase-client-host:${chain}:${user}` });
        // Held for as long as this frame lives: the host learns that it is gone.
        // It is HELD before the host is told its name: a host that asked for
        // it first would be granted it at once and take this frame for gone
        // (its pages would be told their state and then nothing more).
        const lock = `psibase-client-host-frame:${crypto.randomUUID()}`;
        await new Promise<void>((held) => {
            void navigator.locks.request(lock, () => {
                held();
                return new Promise<void>(() => undefined);
            });
        });
        worker.port.start();
        return remoteHost(
            {
                post: (message: ToHost) => worker.port.postMessage(message),
                onMessage: (handler) => worker.port.addEventListener("message", (e: MessageEvent<FromHost>) => handler(e.data)),
            },
            await greeting(user, lock),
            sign(origin, user),
            tokenOf(origin, user),
            refusedFrame,
        );
    };

    const useWorker =
        typeof SharedWorker !== "undefined" &&
        !!navigator.locks?.request &&
        new URLSearchParams(window.location.search).get("host") !== "frame";

    const hostFor = async (user: string, origin: string): Promise<HostLike> => {
        const existing = hosts.get(user);
        if (existing) return existing;
        let host: HostLike;
        if (useWorker) {
            try {
                host = await shared(user, origin);
            } catch (e) {
                console.warn("client host: no shared worker here, the host runs in this frame:", e);
                host = await local(user, origin);
            }
        } else host = await local(user, origin);
        // Made while this one waited.
        const raced = hosts.get(user);
        if (raced) {
            host.end();
            return raced;
        }
        hosts.set(user, host);
        return host;
    };

    // Who the page's app is entered as is the device's record: no plugin is
    // loaded to learn it. The token is read only if the host asks for it.
    const enter = async (page: Page) => {
        const host = await hostFor(accountFor(page.channel.app) || "", page.origin);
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
