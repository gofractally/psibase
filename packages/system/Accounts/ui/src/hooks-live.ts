// THE LIVE HOOKS: the contract of hooks.ts answered by the accounts
// service's client plugin (packages/system/Accounts/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`, as
// packages/user/Profiles/ui does. The page makes no request of its own.
//
// The method and event names and the records are the plugin's
// (accounts_client_api).
import { type ClientPluginState, account, clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import type { AccountsHooks, Asking, Session, TrustedApp } from "./hooks";

type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
type Connection<T> = { edges: { node: T }[]; pageInfo: { hasNextPage: boolean } };

type Methods = {
    requests: { args: { page: Page }; result: Connection<Asking> };
    pending_request: { args: { id: string }; result: Asking | null };
    answer_request: { args: { id: string; allow: boolean; always: boolean }; result: null };
    trusted: { args: { page: Page }; result: Connection<TrustedApp> };
    distrust: { args: { account: string; app: string }; result: null };
};
type Events = {
    requests_changed: Record<string, never>;
    trust_changed: { app: string };
};

// (Made when first asked for: at its own address the page leaves for Home and asks nothing, `home.leaving`.)
const plugin = () => clientPlugin<Methods, Events>();
/** Whether the tab is on its way to Home: asked once, as the page starts. */
let leaving: boolean | undefined;
const PAGE: Page = { first: 100, after: null, last: null, before: null };

const sessionOf = (state: ClientPluginState): Session => ({
    ready: state.status !== "starting",
    user: state.user,
    notice:
        state.status === "stale"
            ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
            : state.status === "not live"
              ? `What is shown is not being kept current: ${state.reason}.`
              : "",
});

/** Never reached: the page offers only what was read, and nothing of these is read here. */
const unsupported = async (): Promise<never> => {
    throw new Error("This cannot be done here yet.");
};

export const hooks: AccountsHooks = {
    session: () => sessionOf(plugin().state()),
    onSession: (handler) => plugin().onState((state) => handler(sessionOf(state))),
    network: async () => (await plugin().networkName()).name,

    now: () => Math.floor(Date.now() / 1000),

    // WHAT THE ACCOUNTS PLUGIN CAN SAY OF AN ACCOUNT TODAY IS ITS NAME, and that the person is signed in as it.
    // Its name and words (profiles), who or what holds it (its own service's `getAccount`, the auth service's
    // listing in the App Store) and the service it runs (setcode, the App Store, packages) are reads the
    // accounts plugin has no call for; a page talks only to its own app's plugin. Until it has, nothing of
    // them is here, and the page shows nothing of them: no Security tab, no listing. (Each is listed,
    // with what it needs, in ui/SPEC.md.)
    profile: async (name) => ({ account: name, ...(name === plugin().state().user ? { access: "self" as const } : {}) }),
    slots: async () => null,
    saveAbout: unsupported,
    authServices: unsupported,
    person: unsupported,
    changeSlot: unsupported,

    // NOT KNOWN TODAY: whether an account runs a service is the `setcode` service's to say, and accounts' plugin
    // has no read of it (a plugin asks its own service only). The page then says where its program is replaced:
    // in the terminal, whose view (../../cli-view) is given the host's file chooser (ui/SPEC.md, `services.replace`).
    services: async () => ({ known: false }),

    requests: async () => (await plugin().call("requests", { page: PAGE })).edges.map((edge) => edge.node),
    pendingRequest: (id) => plugin().call("pending_request", { id }),
    answerRequest: async (id, allow, always) => void (await plugin().call("answer_request", { id, allow, always })),
    trusted: async () => (await plugin().call("trusted", { page: PAGE })).edges.map((edge) => edge.node),
    distrust: async (name, app) => void (await plugin().call("distrust", { account: name, app })),

    onChange: (handler) => {
        const stops = [
            plugin().on("requests_changed", () => handler("requests")),
            plugin().on("trust_changed", () => handler("trusted")),
            // Another account, or the plugin started again: everything read is void.
            plugin().onSession(() => (["requests", "trusted", "services"] as const).forEach(handler)),
        ];
        return () => stops.forEach((stop) => stop());
    },
    onPresent: (handler) => plugin().onPresent((asked) => asked.route === "request" && handler(asked.request)),

    // IN HOME (common-lib `dock`, `onlyInHome`): at its own address the tab is handed to Home; in Home's frame who is
    // signed in is Home's word (the plugin's state says it), a sign-in is asked of Home, and Home names the place.
    home: {
        addressing: "path",
        leaving: () => (leaving ??= onlyInHome()),
        inside: () => dock.framed,
        askSignIn: () => dock.round("sign-in"),
        onPlace: (handler) => {
            dock.onRoute(handler);
            return () => dock.onRoute(() => undefined);
        },
    },

    // (Nothing is known of an account's service here, so the App Store is not offered for it.)
    links: { signIn: () => account.links.signIn(), listInStore: () => "" },
};
