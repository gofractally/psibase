// THE LIVE HOOKS: the contract of hooks.ts answered by auth-multi's client
// plugin (packages/system/MultiAuth/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`. The
// page makes no request of its own.
//
//   watchShared  The plugin's live query (plugin-live.ts): the person's shared accounts, each with its people, its
//                N of M and what waits in it. The plugin holds it and keeps it by the service's events; the page
//                is handed each answer and reads nothing.
//   approve      The plugin's own call, one transaction of the person's. It returns nothing to draw: the row shows
//                `pending` and then approved because the watched answer says so.
//
// WHAT THE PLUGIN CANNOT ANSWER is left out, not imitated:
//
//   making       ABSENT. The service has no action that makes a shared account, so the plugin has no call for it,
//                and none for the rule of a name. The page then has no form.
//   switchTo     ABSENT. A page has no way to ask the dock to go on as another account.
import { type ClientPluginState, account } from "@psibase/common-lib";

import type { Session, SharedHooks } from "./hooks";
import { plugin, watchShared } from "./plugin-live";

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });

export const hooks: SharedHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),
    signIn: () => account.links.signIn(),
    watchShared,
    // As the account the page shows the list of, or not at all.
    approve: async (id) => void (await plugin.callAs(plugin.state().user, "approve", { id })),
};
