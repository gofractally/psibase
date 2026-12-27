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
import { ENTERED, answerEntered, enteredMessage, handToVault } from "./entered-message";
import { ROLES_ASK_REPLY, ROLES_SUBMIT_REPLY, frameSubmit } from "./host/roles-submit";
import { ofThisNetwork, serviceFromOrigin, underDock } from "./host/origin";
import { chainMoved } from "./plugin/plugin-host";
import { signedButApart, vaultSaid } from "./signed-mark";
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
    // The switching page's one message is heard by its own listener, below.
    if (message.data?.type === ENTERED) return false;
    // The dock's answers about a role in use (host/roles-submit.ts hears those, from the top window only): not
    // calls either.
    if (message.data?.type === ROLES_ASK_REPLY || message.data?.type === ROLES_SUBMIT_REPLY) return false;
    const fromTop = message.source == window.top;
    const fromParent = message.source == window.parent;

    // This network's root or one of its apps, in this frame's own scheme
    // and port (host/origin.ts): an http page of an app's host is not that
    // app on an https network.
    const isSameRootHostname = ofThisNetwork(message.origin);

    // (Or the dock's page is the top window and this frame's page is the app it shows: host/origin.ts `underDock`,
    // which says why the rule is there and why that is admitted.)
    const shouldRespond =
        (fromTop || isEmbedded || underDock()) && fromParent && isSameRootHostname;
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
    supervisor.entry(msg.origin, msg.data.id, normalizeCallArgs(msg.data.args), msg.data.atLeast),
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
    // And what the page reads through its client plugin because of it is asked for at that block (host/floor.ts).
    (origin, block) => void clientPluginHost?.then((host) => host.sawEvent(origin, block)),
);
// The feed of the user's installed apps (#2311), for the home page and for
// the apps the user granted it to. See live/home-page.ts.
registerLiveApps(callHandlers, (origin, app, run) =>
    supervisor.asPage(origin, app, run),
);
// The host of client plugins (host/): an app's `/client/client-plugin.wasm` under
// `supervisor.wasm`, for the pages that ask for it. It is fetched when the
// first page asks, and it loads no legacy plugin to answer a page. Its
// messages do not wait in the queue of the calls above.
let clientPluginHost:
    | Promise<{ handle(event: MessageEvent): void; reread(app: string): Promise<boolean>; serves(): string[]; sawEvent(origin: string, block: number): void }>
    | undefined;
let clientPluginApps: () => string[] = () => [];
callHandlers.push({
    checkType: isClientPluginRequest,
    dispatch: (msg) =>
        void (clientPluginHost ??= import("./host/frame").then(({ createClientPluginHost }) =>
            createClientPluginHost(
                {
                    identity: (origin) => (supervisor as Supervisor).hostIdentity(origin),
                    // WHILE THE DOCK SHOWS A ROLE nothing is signed here for a page that came to this frame by itself: the
                    // dock is asked first, by the one function the host-only frame gives too (host/roles-submit.ts
                    // `frameSubmit`; gofractally/psibase#2935). At a page's own address nobody is asked.
                    submit: frameSubmit(async () => supervisor as Supervisor),
                    // As the host-only frame's (host-entry.ts `held`): asked only where this frame is kept apart.
                    held: async (app) => {
                        if (!signedButApart()) return undefined;
                        const answer = await vaultRequest("host", "host", { op: "ks/held", app });
                        if (answer.ok) vaultSaid(answer.value);
                        return answer.ok ? answer.value : undefined;
                    },
                    // The vault's frame seals or opens an app's data (host/seal.ts decided whose), as the host-only frame has it done.
                    seal: (op, account, app, name, data) => vaultRequest("host", "host", op === "ks/seal" ? { op, account, app, name, data } : { op, account, app, name, sealed: data }),
                    // The app's own "Log out" (host/sign-out.ts), as the host-only frame does it.
                    // (From the dock's page it is the person's: the same part for every other app entered as that account, `endSessionAs`.)
                    signOut: async (origin) => {
                        const [{ browserDoors, endSession, endSessionAs, notes, signOutOf, vaultLeft }, { forgetLeft, noteLeft, noteSignedOut }, { forgetArrival }] = await Promise.all([import("./host/sign-out"), import("./left-list"), import("./arrived-list")]);
                        return signOutOf(origin, browserDoors((of) => endSession(of, supervisor as Supervisor), (app, account) => endSessionAs(app, account, supervisor as Supervisor), forgetLeft, (app, account) => vaultLeft(app, (request) => vaultRequest("host", "host", request), account), notes(noteLeft, noteSignedOut), forgetArrival));
                    },
                },
                chainIdPromise,
            ),
        )).then((host) => {
            clientPluginApps = host.serves;
            host.handle(msg);
        }),
});
// THE ONE MESSAGE TAKEN FROM ANOTHER WINDOW THAN THIS FRAME'S PAGE, as in
// the host-only frame (host-entry.ts): the supervisor's switching page says
// the app was just entered as another account (entered-message.ts). The
// statement, if one comes, goes to the vault's frame; the sign-in it holds
// is taken up again for the app's pages; a host of client plugins here has
// its pages' sessions read again. (It never passes `shouldHandleMessage`,
// which is for the page that embeds this frame, and is none of its types.)
/** The apps whose pages have called this frame: for a browser that does not list a frame's ancestors. */
const served = new Set<string>();
window.addEventListener("message", (event) => {
    if (event.source === window.parent) {
        const app = serviceFromOrigin(event.origin);
        if (app) served.add(app);
        return;
    }
    const told = enteredMessage(event, () => [...served, ...clientPluginApps()]);
    if (!told) return;
    void (async () => {
        const believed = told.statement ? await handToVault(told.app, told.statement).catch(() => false) : false;
        await (supervisor as Supervisor).seedAgain(told.app).catch(() => undefined);
        const host = await clientPluginHost?.catch(() => undefined);
        const followed = (await host?.reread(told.app).catch(() => false)) ?? false;
        answerEntered(event, told.id, { believed, followed: followed || served.has(told.app) });
    })();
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
