// THE LIVE HOOKS: the contract of hooks.ts answered by auth-multi's client
// plugin (packages/system/MultiAuth/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`. The
// page makes no request of its own.
//
// WHAT THE PLUGIN HAS TODAY (auth_multi_client_api) answers little of this
// page, and what it cannot answer is left out, not imitated:
//
//   making       ABSENT. The service has no action that makes a shared account: one is made by an account that
//                exists setting its own record and then naming this service its own (`setRecord`, then
//                `accounts::setAuthServ`), neither of which a person who is not yet that account can send from
//                here. So the plugin has no call for it, and none for the rule of a name.
//   watchShared  ABSENT. The plugin's reads (`shared`, `record`, `awaiting`) are calls, each answered once; it
//                answers no live query (it keeps no tables), and of the service's UI events it passes on only
//                that an account's people changed (`roles_members_changed`), nothing of a proposal. A page that
//                called them would have to read again after every press, which a page does not do. The page of
//                ONE shared account (this site's index: ../site) is where they are read today.
//   switchTo     ABSENT. A page has no way to ask the dock to go on as another account.
//
// `approve` is the plugin's own call; the page offers it only on a row of `watchShared`, so it is not reached
// until that is there.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import type { Session, SharedHooks } from "./hooks";

type Methods = {
    approve: { args: { id: number }; result: boolean };
};

const plugin = clientPlugin<Methods>();

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });

export const hooks: SharedHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),
    signIn: () => account.links.signIn(),
    // As the account the page shows the list of, or not at all.
    approve: async (id) => void (await plugin.callAs(plugin.state().user, "approve", { id })),
};
