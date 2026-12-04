import * as React from "react";
import { createRoot } from "react-dom/client";

import {
    QualifiedFunctionCallArgs,
    buildMessageSupervisorInitialized,
    buildMessageSupervisorStartupFailed,
    SUPERVISOR_PING,
    isClientPluginRequest,
    isFunctionCallRequest,
    isGetJsonRequest,
    isPreLoadPluginsRequest,
    isWarmRequest,
} from "@psibase/common-lib/messaging";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { AppInterface } from "./app-interface";
import { camelToKebab } from "./case";
import { loadClientKey } from "./client-key";
import { createDeviceStorage } from "./device-storage";
import { registerLiveApps } from "./live/feed";
import { MainPage } from "./main-page";
import { registerOwnEvents } from "./own-events";
import { ofThisNetwork } from "./host/origin";
import { chainMoved } from "./plugin/plugin-host";
import { signedButApart } from "./signed-mark";
import { Supervisor } from "./supervisor";
import { chainIdPromise, isEmbedded } from "./utils";
import { vaultRequest } from "./vault-client";
import {
    CallHandler,
    addCallHandler,
    registerCallHandlers,
} from "./window-messaging";

const appContainer = document.querySelector<HTMLDivElement>("#app")!;
const root = createRoot(appContainer);
root.render(React.createElement(MainPage));

const supervisor: AppInterface = new Supervisor();
const callHandlers: CallHandler[] = [];

const shouldHandleMessage = (message: MessageEvent) => {
    // The vault's frame answers this window too (vault-client.ts hears
    // those); they are not calls, and nothing is wrong with them.
    if (message.origin === siblingUrl(null, "vault", null)) return false;
    const fromTop = message.source == window.top;
    const fromParent = message.source == window.parent;

    // This network's root or one of its apps, in this frame's own scheme
    // and port (host/origin.ts): an http page of an app's host is not that
    // app on an https network.
    const isSameRootHostname = ofThisNetwork(message.origin);

    const shouldRespond =
        (fromTop || isEmbedded) && fromParent && isSameRootHostname;
    if (!shouldRespond) {
        console.error("Supervisor rejected postMessage()");
    }
    return shouldRespond;
};

// Canonical internal form of intf/method is WIT kebab-case. Apps still pass
//   camelCase strings from hand-written code today; once apps consume generated
//   bindings that already emit kebab, this normalization can go.
const normalizeCallArgs = (
    args: QualifiedFunctionCallArgs,
): QualifiedFunctionCallArgs => ({
    ...args,
    intf: args.intf ? camelToKebab(args.intf) : args.intf,
    method: camelToKebab(args.method),
});

// When the supervisor is first loaded, all it does is register some handlers for
//   calls from the parent window, and also tells the parent window that it's ready.
addCallHandler(callHandlers, isFunctionCallRequest, (msg) =>
    supervisor.entry(msg.origin, msg.data.id, normalizeCallArgs(msg.data.args)),
);
addCallHandler(callHandlers, isPreLoadPluginsRequest, (msg) =>
    supervisor.preloadPlugins(
        msg.origin,
        msg.data.id,
        msg.data.payload.plugins,
    ),
);
// Fetching ahead for someone about to open other apps (warm.ts decides
// whether anything is done: never for a visitor).
addCallHandler(callHandlers, isWarmRequest, (msg) =>
    supervisor.warm(msg.origin, msg.data.id, msg.data.payload?.apps),
);
addCallHandler(callHandlers, isGetJsonRequest, (msg) =>
    supervisor.getJson(msg.origin, msg.data.id, msg.data.payload.plugin),
);
// STOPGAP (#2311 phase 4): a page's own service's events. See own-events.ts.
registerOwnEvents(
    callHandlers,
    (origin) => supervisor.ownEventsIdentity(origin),
    // What it relays means queries answer differently now.
    chainMoved,
);
// The feed of the user's installed apps (#2311), for the home page and for
// the apps the user granted it to. See live/home-page.ts.
registerLiveApps(callHandlers, (origin, app, run) =>
    supervisor.asPage(origin, app, run),
);
// The host of client plugins (host/): an app's `/client-plugin.wasm` under
// `supervisor.wasm`, for the pages that ask for it. It is fetched when the
// first page asks, and it loads no legacy plugin to answer a page. Its
// messages do not wait in the queue of the calls above.
let clientPluginHost: Promise<{ handle(event: MessageEvent): void }> | undefined;
callHandlers.push({
    checkType: isClientPluginRequest,
    dispatch: (msg) =>
        void (clientPluginHost ??= import("./host/frame").then(({ createClientPluginHost }) =>
            createClientPluginHost(
                {
                    identity: (origin) => (supervisor as Supervisor).hostIdentity(origin),
                    submit: (origin, user, transaction) => (supervisor as Supervisor).hostSubmit(origin, user, transaction),
                    // As the host-only frame's (host-entry.ts `held`): asked only where this frame is kept apart.
                    held: async (app) => {
                        if (!signedButApart()) return undefined;
                        const answer = await vaultRequest("host", "host", { op: "ks/held", app });
                        return answer.ok ? answer.value : undefined;
                    },
                },
                chainIdPromise,
            ),
        )).then((host) => host.handle(msg)),
});
// How startup went, for a page that asks afterwards (SUPERVISOR_PING): a
// page may start this frame from its HTML, before the shared library is
// there to hear the one announcement below.
let started: "pending" | "ready" | { failed: string } = "pending";
const announce = () => {
    if (started === "pending") return;
    window.parent.postMessage(
        started === "ready"
            ? buildMessageSupervisorInitialized()
            : buildMessageSupervisorStartupFailed(started.failed),
        "*",
    );
};
window.addEventListener("message", (message) => {
    if (message.source === window.parent && message.data?.type === SUPERVISOR_PING) announce();
});

async function startup(): Promise<void> {
    try {
        await loadClientKey(createDeviceStorage());
        registerCallHandlers(callHandlers, (msg) => shouldHandleMessage(msg));
        started = "ready";
    } catch (err) {
        console.error("Supervisor startup failed:", err);
        started = { failed: err instanceof Error ? err.message : String(err) };
    }
    announce();
}

void startup();
