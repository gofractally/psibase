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
//   signIn       The library's sign-in round (`account.signIn()`): the person signs in and is brought back to the
//                address they were at, its fragment included. The page starts it for a visitor who arrives signed
//                out (app.ts); it draws no button for it.
//   images       WHAT THE NETWORK HAS OF ACCOUNTS' IMAGES. ONE CONSTANT, and no query: a picture of one's own, and
//                an image with no rim, are sold on no network yet (gofractally/psibase#3075), and nothing on a
//                network says whether they are. Until something does, the answer is no, here and nowhere else.
//   making       `create` is the plugin's call (`auth-multi::newAccount`: the person is in it at once and alone,
//                everybody else is invited at the level that approves; one number for a send and for a change of
//                who is in it).
//   refusal      The plugin's `name_refusal`: why a name cannot be a new account's, as far as the plugin's own
//                program knows it before anything is asked of the network (the same check `create` makes), in the
//                plugin's own sentence; null: nothing of the name itself is refused. Whether a name is taken is
//                the network's to say.
//   separate     Where "A separate account" leads: the first page of the app that makes invitations (Invite), at
//                its own address. NO FEE IS SAID: Invite tells no other page what the network takes there.
//   (no price)   NAMES HAVE NO PRICE ON A NETWORK YET (gofractally/psibase#2784): there is no `watchQuote` and no
//                `watchFunds`, and the page draws no price.
//   watchRule    THE ONE CALL THAT IS NOT A LIVE QUERY, AND WHY: the rule of a name is a CONSTANT OF THE PLUGIN'S
//                PROGRAM (client-plugin/src/lib.rs `name_rule()`: a literal, which `create` checks a name against).
//                It is no state of the chain, no row and no event can change it, and it is the same until the
//                plugin itself is replaced. So there is nothing to watch or to fold: the call `name_rule` is asked
//                once per session and its answer is handed on as one item, `followed: false`. A page reads chain
//                state by a live query only; this is not chain state.
//   switchTo     Asks the dock, the page's parent frame, to go on as the account this page just made
//                (switch-ask.ts). The dock decides; the page learns nothing of whether it did.
import { type ClientPluginState, account, siblingUrl } from "@psibase/common-lib";

import type { Session, SharedHooks } from "./hooks";
import { createArgs, plugin, watchInvites, watchShared } from "./plugin-live";
import { openProposal } from "./review";
import { askSwitch, madeHere, noteMade } from "./switch-ask";

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });
/** As the account the page shows, or not at all. */
const me = () => plugin.state().user;

// (`satisfies`: the hooks are the contract's, and what they HAVE is known to whoever is handed them: the real page
// needs the making and the two lists, which these always have.)
export const hooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),
    signIn: () => void account.signIn(),
    images: { paid: false },
    making: {
        watchRule: (onItem) => {
            let open = true;
            let user: string | undefined;
            const follow = (state: ClientPluginState) => {
                const now = state.status === "starting" ? undefined : state.user;
                if (now === user) return;
                user = now;
                if (!now) return;
                // (ASKED ONCE FOR AN ACCOUNT, NOT WATCHED: the rule is a constant of the plugin's program, not state
                // of the network. Nothing on a network can change it; a page reads network state by a live query.)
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
        refusal: (name) => plugin.call("name_refusal", { name }),
        create: async (draft) => {
            const maker = me();
            await plugin.callAs(maker, "create", createArgs(maker, draft));
            noteMade(draft.name);
        },
        separate: { href: siblingUrl(null, "invite", "/") },
    },
    switchTo: (name) => askSwitch(name),
    switchable: madeHere,
    watchShared,
    invites: {
        watch: watchInvites,
        accept: async (name) => void (await plugin.callAs(me(), "accept_invite", { account: name })),
        decline: async (name) => void (await plugin.callAs(me(), "decline_invite", { account: name })),
    },
    review: (account, id) => openProposal(account, id),
} satisfies SharedHooks;
