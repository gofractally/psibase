import * as React from "react";
import { createRoot } from "react-dom/client";

import {
    QualifiedFunctionCallArgs,
    buildMessageSupervisorInitialized,
    buildMessageSupervisorStartupFailed,
    isClientPluginRequest,
    isFunctionCallRequest,
    isGetJsonRequest,
    isPreLoadPluginsRequest,
} from "@psibase/common-lib/messaging";

import { AppInterface } from "./app-interface";
import { camelToKebab } from "./case";
import { loadClientKey } from "./client-key";
import { createDeviceStorage } from "./device-storage";
import { registerLiveApps } from "./live/feed";
import { MainPage } from "./main-page";
import { registerOwnEvents } from "./own-events";
import { ofThisNetwork } from "./host/origin";
import { chainMoved } from "./plugin/plugin-host";
import { Supervisor } from "./supervisor";
import { chainIdPromise, isEmbedded } from "./utils";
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
                    submit: (origin, user, transaction, after) => (supervisor as Supervisor).hostSubmit(origin, user, transaction, after),
                },
                chainIdPromise,
            ),
        )).then((host) => host.handle(msg)),
});
async function startup(): Promise<void> {
    try {
        await loadClientKey(createDeviceStorage());
        registerCallHandlers(callHandlers, (msg) => shouldHandleMessage(msg));
        window.parent.postMessage(buildMessageSupervisorInitialized(), "*");
    } catch (err) {
        console.error("Supervisor startup failed:", err);
        const message = err instanceof Error ? err.message : String(err);
        window.parent.postMessage(
            buildMessageSupervisorStartupFailed(message),
            "*",
        );
    }
}

void startup();
