// THE LIVE HOOKS: the contract of hooks.ts answered by the accounts
// service's client plugin (packages/system/Accounts/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`, as
// packages/user/Profiles/ui does. The page makes no request of its own.
//
// The method and event names and the records are the plugin's
// (accounts_client_api). A program's bytes never come here: `choose_program`
// has the HOST show its chooser and the plugin read the file.
import { type ClientPluginState, account, clientPlugin, siblingUrl } from "@psibase/common-lib";

import type { AccountsHooks, Asking, Chosen, Session, TrustedApp } from "./hooks";

type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
type Connection<T> = { edges: { node: T }[]; pageInfo: { hasNextPage: boolean } };

type Methods = {
    choose_program: { args: Record<string, never>; result: Chosen | null };
    replace_program: { args: { account: string; handle: number | string; code_hash: string }; result: string };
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

const plugin = clientPlugin<Methods, Events>();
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

export const hooks: AccountsHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),
    network: async () => (await plugin.networkName()).name,

    // NOT KNOWN TODAY: whether an account has a program is the `setcode` service's to say, and accounts' plugin
    // has no read of it (a plugin asks its own service only). The page says nothing of it until there is one.
    program: async () => ({ known: false }),
    chooseProgram: () => plugin.call("choose_program", {}),
    // As the account the page shows, or not at all.
    replaceProgram: async (name, chosen) =>
        void (await plugin.callAs(name, "replace_program", { account: name, handle: chosen.handle, code_hash: chosen.code_hash })),

    requests: async () => (await plugin.call("requests", { page: PAGE })).edges.map((edge) => edge.node),
    pendingRequest: (id) => plugin.call("pending_request", { id }),
    answerRequest: async (id, allow, always) => void (await plugin.call("answer_request", { id, allow, always })),
    trusted: async () => (await plugin.call("trusted", { page: PAGE })).edges.map((edge) => edge.node),
    distrust: async (name, app) => void (await plugin.call("distrust", { account: name, app })),

    onChange: (handler) => {
        const stops = [
            plugin.on("requests_changed", () => handler("requests")),
            plugin.on("trust_changed", () => handler("trusted")),
            // Another account, or the plugin started again: everything read is void.
            plugin.onSession(() => (["requests", "trusted", "program"] as const).forEach(handler)),
        ];
        return () => stops.forEach((stop) => stop());
    },
    onPresent: (handler) => plugin.onPresent((asked) => asked.route === "request" && handler(asked.request)),

    links: {
        signIn: () => account.links.signIn(),
        security: () => siblingUrl(null, "auth-sig"),
        authority: () => siblingUrl(null, "auth-multi"),
    },
};
