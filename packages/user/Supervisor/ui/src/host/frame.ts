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
// WHO IS SIGNED IN, without loading a legacy plugin
//   The account an app is entered as is public device state the sign-in
//   pages keep (`accountFor`, sign-in/device.ts). The user's query token is
//   kept by the legacy plugin `host:auth`, and reading it means loading
//   that plugin and its dependencies, which is most of what a page load
//   costs today. So the token an app was last given is remembered here
//   (`psibase.client-host.identity.v1`, this origin's localStorage: where
//   the legacy store keeps it too) with the account it was for, and used
//   again while the device still says that account. It is read from the
//   legacy store only when there is none remembered, when the account
//   changed, or when the node refuses it.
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
import { liveCodec } from "../live/psio";
import { accountNumber } from "../sign-in/account-keys";
import { accountFor } from "../sign-in/device";
import { chainIdPromise, serviceFromOrigin } from "../utils";
import { failure } from "./events";
import { type Channel, ClientHost, type Payload, type SubmitRequest } from "./host";
import { createTableStore, indexedDbBackend, memoryBackend } from "./tables";
import { compileResponse } from "./wasm-module";

/** What the legacy supervisor does for the host. */
export type Legacy = {
    /** Who `origin`'s app is entered as, and their token for it (loads host:auth). */
    identity(origin: string): Promise<{ user: string | undefined; token: string | undefined }>;
    /** One transaction of these actions as `user`, signed by the key store; resolves when the node has it in a block. */
    submit(origin: string, user: string, actions: { service: string; method: string; data: Uint8Array }[]): Promise<void>;
};

const IDENTITY_KEY = "psibase.client-host.identity.v1";
type Remembered = Record<string, { user: string; token: string }>;
const remembered = (): Remembered => {
    try {
        return JSON.parse(window.localStorage.getItem(IDENTITY_KEY) ?? "{}") as Remembered;
    } catch {
        return {};
    }
};
const remember = (app: string, entry: { user: string; token: string } | undefined) => {
    const all = remembered();
    if (entry) all[app] = entry;
    else delete all[app];
    try {
        window.localStorage.setItem(IDENTITY_KEY, JSON.stringify(all));
    } catch {
        /* storage is full or refused: it is asked for again next time */
    }
};

type Identity = { user: string; token: string | undefined };

type Page = {
    channel: Channel;
    origin: string;
    window: Window;
    host: ClientHost | undefined;
    closed: boolean;
};

/** The frame's host of client plugins: `handle` takes each CLIENT_PLUGIN_REQUEST. */
export const createClientPluginHost = (legacy: Legacy) => {
    const pages = new Map<string, Page>();
    /** One host per user ("": nobody). */
    const hosts = new Map<string, ClientHost>();
    let session = 0;
    let broker: Promise<WebAssembly.Module> | undefined;

    const identityOf = async (app: string, origin: string, refused = false): Promise<Identity> => {
        const device = accountFor(app) || "";
        const kept = remembered()[app];
        if (!refused && kept && kept.user === device && device) return kept;
        if (!refused && !device) return { user: "", token: loadGuestSession()?.token };
        const { user, token } = await legacy.identity(origin);
        if (user && token) remember(app, { user, token });
        else remember(app, undefined);
        return user ? { user, token } : { user: "", token: loadGuestSession()?.token };
    };

    const hostFor = async (identity: Identity, origin: string): Promise<ClientHost> => {
        const existing = hosts.get(identity.user);
        if (existing) return existing;
        const { user, token } = identity;
        let tables;
        try {
            tables = createTableStore(user, indexedDbBackend(user));
        } catch {
            tables = createTableStore(user, memoryBackend());
        }
        const [chain, codec, module] = await Promise.all([
            chainIdPromise,
            liveCodec(),
            (broker ??= compileResponse(fetch("/supervisor.wasm"))),
        ]);
        // Made while this one waited.
        const raced = hosts.get(user);
        if (raced) return raced;
        const host = new ClientHost({
            user,
            chain,
            token,
            session: ++session,
            broker: module,
            loadPlugin: async (app) => {
                // A network that lets nobody in unidentified asks who this is
                // for an app's files too.
                const res = await fetch(siblingUrl(null, app, "/client-plugin.wasm"), {
                    headers: token ? { Authorization: `Bearer ${token}` } : {},
                });
                return res.ok ? res : undefined;
            },
            query: async (app, contentType, body) => {
                const res = await fetch(siblingUrl(null, app, "/graphql"), {
                    method: "POST",
                    headers: { "Content-Type": contentType, ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                    body: body as BodyInit,
                });
                if (res.status === 401 || res.status === 403) {
                    void renew(user, origin);
                    throw new Error(failure("not-signed-in", "the network no longer takes this sign-in"));
                }
                if (!res.ok)
                    throw new Error(failure("refused", `the node refused the query (${res.status}): ${(await res.text()).slice(0, 200)}`));
                return new Uint8Array(await res.arrayBuffer());
            },
            submit: async (request: SubmitRequest) => {
                if (!user) throw new Error(failure("not-signed-in", "sign in to do this"));
                if (request.confirm)
                    // What crosses apps is confirmed by the user on the
                    // supervisor's own surface, which this host does not
                    // have yet. Unconfirmed is not sent.
                    throw new Error(failure("declined", "this needs your confirmation, which this client cannot ask for yet"));
                // The broker wrote each action's service as the plugin's
                // own that added it, and asks for confirmation when a
                // transaction crosses apps. This is the same rule once
                // more, where the key is reached: unconfirmed, a page gets
                // its own app's actions signed and no other's.
                const app = serviceFromOrigin(origin);
                const foreign = request.actions.find((a) => a.service !== app);
                if (!app || foreign)
                    throw new Error(failure("host", `a transaction of ${foreign?.service ?? "another app"} is not signed for a page of ${app ?? "this origin"} unasked`));
                await legacy.submit(origin, user, request.actions);
                // The key store does not say the transaction's id.
                return { id: "" };
            },
            socket: {
                codec,
                accountNumber,
                connect: () => new WebSocket(siblingUrl(null, "x-events", "/subscribe").replace(/^http/, "ws")) as any,
            },
            tables,
            now: () => Date.now(),
            setTimeout: (run, ms) => window.setTimeout(run, ms),
            clearTimeout: (handle) => window.clearTimeout(handle as number),
            log: (line) => console.debug(`client host: ${line}`),
        });
        hosts.set(user, host);
        return host;
    };

    /** The node refused `user`'s token: the host is over; its pages are entered again. */
    const renew = async (user: string, origin: string) => {
        const host = hosts.get(user);
        if (!host) return;
        hosts.delete(user);
        const mine = [...pages.values()].filter((p) => p.host === host);
        host.end();
        for (const page of mine) {
            page.host = undefined;
            await enter(page, true).catch(() => undefined);
        }
        void origin;
    };

    const enter = async (page: Page, refused = false) => {
        const identity = await identityOf(page.channel.app, page.origin, refused);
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
