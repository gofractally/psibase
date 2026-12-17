// THE LIVE HOOKS: the contract of hooks.ts answered by auth-delg's client
// plugin (packages/system/AuthDelegate/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`, as
// packages/system/Accounts/ui does. The page makes no request of its own.
//
// The method names and the records are the plugin's (auth_delg_client_api):
// `name_rule()` and `new_account(name)`. The owner is never an argument:
// the plugin takes the person in use from the host.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import type { Created, NameRule, NewAccountHooks, Session } from "./hooks";

type Methods = {
    name_rule: { args: Record<string, never>; result: NameRule };
    new_account: { args: { name: string }; result: Created };
};

const plugin = clientPlugin<Methods>();

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });

export const hooks: NewAccountHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),
    nameRule: () => plugin.call("name_rule", {}),
    // As the account the page shows as the owner, or not at all.
    create: (name) => plugin.callAs(plugin.state().user, "new_account", { name }),
    // NO `switchTo`: a page has no way to ask the dock to go on as another account (the dock enters one only
    // from a row of its own account menu). The page shows the account that was made.
    signIn: () => account.links.signIn(),
};
