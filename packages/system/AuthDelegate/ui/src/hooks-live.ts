// THE LIVE HOOKS: the contract of hooks.ts answered by auth-delg's client
// plugin (packages/system/AuthDelegate/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`. The
// page makes no request of its own.
//
// WHAT THE PLUGIN HAS TODAY (auth_delg_client_api) is two calls and no
// live query: `name_rule()` and `new_account(name)`. The owner is never an
// argument: the plugin takes the person in use from the host.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import type { NameRule, NewAccountHooks, Session } from "./hooks";

type Methods = {
    name_rule: { args: Record<string, never>; result: NameRule };
    new_account: { args: { name: string }; result: { account: string } };
};

const plugin = clientPlugin<Methods>();

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });

export const hooks: NewAccountHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),

    // THE RULE IS NOT A LIVE QUERY OF THE PLUGIN YET: it has no pql query for it, only the call `name_rule`. The
    // rule is the plugin's constant (it is no state of the chain, and no event changes it), so the watch is
    // answered from that call, once per session, and says so: `followed: false`. When the plugin answers a query
    // for it, this becomes that query and nothing else here changes.
    watchRule: (onItem) => {
        let open = true;
        let user: string | undefined;
        const follow = (state: ClientPluginState) => {
            const now = state.status === "starting" ? undefined : state.user;
            if (now === user) return;
            user = now;
            if (!now) return;
            plugin.call("name_rule", {}).then(
                (rule) => void (open && user === now && onItem({ pending: false, followed: false, data: rule })),
                (e) => void (open && user === now && onItem({ pending: false, followed: false, error: (e as Error)?.message || "It could not be read." })),
            );
        };
        const stop = plugin.onState(follow);
        return () => {
            open = false;
            stop();
        };
    },
    // NO `watchOwned`: the plugin has no live query of the accounts a person owns (and the service says no UI
    // event when one is made). The page lists none; the account just made is shown from the press that made it.

    // As the account the page shows as the owner, or not at all.
    create: async (name) => void (await plugin.callAs(plugin.state().user, "new_account", { name })),
    // NO `switchTo`: a page has no way to ask the dock to go on as another account (the dock enters one only
    // from a row of its own account menu). The page shows the account that was made.
    signIn: () => account.links.signIn(),
};
