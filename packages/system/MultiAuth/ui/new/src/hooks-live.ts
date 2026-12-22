// THE LIVE HOOKS: the contract of hooks.ts answered by auth-multi's client
// plugin (packages/system/MultiAuth/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`. The
// page makes no request of its own.
//
//   watchShared  The plugin's live query (plugin-live.ts): the person's shared accounts, each with its people, who
//                is invited, its N of M and what waits in it. The plugin holds it and keeps it by the service's
//                events; the page is handed each answer and reads nothing.
//   invites       The same query's other part: the shared accounts the person is invited to. `accept_invite` and `decline_invite`
//                are the plugin's own calls, one transaction of the person's each.
//   review       No call of the plugin's at all: the dock is asked for the proposal's own page, on the account's
//                page (review.ts). An approval is taken there, where it is said in full what is approved; this page takes none.
//   making       `create` is the plugin's call (`auth-multi::newAccount`: the person is in it at once and alone,
//                everybody else is invited at the level that approves; one number for a send and for a change of
//                who is in it).
//   watchRule    THE ONE CALL THAT IS NOT A LIVE QUERY, AND WHY: the rule of a name is a CONSTANT OF THE PLUGIN'S
//                PROGRAM (client-plugin/src/lib.rs `name_rule()`: a literal, which `create` checks a name against).
//                It is no state of the chain, no row and no event can change it, and it is the same until the
//                plugin itself is replaced. So there is nothing to watch or to fold: the call `name_rule` is asked
//                once per session and its answer is handed on as one item, `followed: false`. A page reads chain
//                state by a live query only; this is not chain state.
//   switchTo     Asks the dock, the page's parent frame, to go on as the account this page just made
//                (switch-ask.ts). The dock decides; the page learns nothing of whether it did.
import { type ClientPluginState, account } from "@psibase/common-lib";

import type { Session, SharedHooks } from "./hooks";
import { createArgs, livePlugin, watchInvites, watchShared } from "./plugin-live";
import { openProposal } from "./review";
import { askSwitch, madeHere, noteMade } from "./switch-ask";

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });
/** As the account the page shows, or not at all. */
const me = () => livePlugin().state().user;

export const hooks: SharedHooks = {
    session: () => sessionOf(livePlugin().state()),
    onSession: (handler) => livePlugin().onState((state) => handler(sessionOf(state))),
    signIn: () => account.links.signIn(),
    making: {
        watchRule: (onItem) => {
            let open = true;
            let user: string | undefined;
            const follow = (state: ClientPluginState) => {
                const now = state.status === "starting" ? undefined : state.user;
                if (now === user) return;
                user = now;
                if (!now) return;
                livePlugin().call("name_rule", {}).then(
                    (rule) => void (open && user === now && onItem({ pending: false, followed: false, data: rule })),
                    (e) => void (open && user === now && onItem({ pending: false, followed: false, error: (e as Error)?.message || "It could not be read." })),
                );
            };
            const stop = livePlugin().onState(follow);
            return () => {
                open = false;
                stop();
            };
        },
        create: async (draft) => {
            const maker = me();
            await livePlugin().callAs(maker, "create", createArgs(maker, draft));
            noteMade(draft.name);
        },
    },
    switchTo: (name) => askSwitch(name),
    switchable: madeHere,
    watchShared,
    invites: {
        watch: watchInvites,
        accept: async (name) => void (await livePlugin().callAs(me(), "accept_invite", { account: name })),
        decline: async (name) => void (await livePlugin().callAs(me(), "decline_invite", { account: name })),
    },
    review: (account, id) => openProposal(account, id),
};
