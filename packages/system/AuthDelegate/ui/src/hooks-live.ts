// THE LIVE HOOKS: the contract of hooks.ts answered by auth-delg's client
// plugin (packages/system/AuthDelegate/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`. The
// page makes no request of its own.
//
// WHAT THE PLUGIN HAS TODAY (auth_delg_client_api) is two calls, `name_rule()`
// and `new_account(name)`, and one live query: who owns the signed-in
// account (`watchOwner`, below). The owner of a new account is never an
// argument: the plugin takes the person in use from the host.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import { PqlPrepared, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Live, NameRule, NewAccountHooks, Ownership, Session } from "./hooks";
import ownerQuery from "./queries/owner.graphql";
import { askSwitch, madeHere, noteMade } from "./switch-ask";

type Methods = {
    name_rule: { args: Record<string, never>; result: NameRule };
    new_account: { args: { name: string }; result: { account: string; id: string } };
};

/**
 * The page's plugin, made when it is first asked and not when this file is loaded: the page's entry loads this file
 * before it knows whether it stays (main.ts, owner-main.ts: at its own address the tab goes to Home and nothing is
 * made). `clientPlugin` hands back the one connection each time.
 */
const plugin = () => clientPlugin<Methods>();

/** The answer's data, as the query's reader hands it over (the names are the schema's). */
type OwnerData = { owner: Ownership | null };

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/**
 * THE PLUGIN'S LIVE QUERY (as packages/user/Profiles/ui/src/plugin-live.ts): prepared when the page was built
 * (queries/owner.graphql, pql-prepared.vite.ts), constant bytes at run time, each answer read with the reader made
 * for it. Open for as long as somebody is signed in, and opened anew when the account changes or the plugin is
 * started again.
 */
const watchOwner = (onItem: (item: Live<Ownership | null>) => void): (() => void) => {
    const prepared = loadPrepared<Record<string, never>, OwnerData>(ownerQuery);
    let stop: (() => void) | undefined;
    let user: string | undefined;
    const open = () => {
        stop?.();
        stop = plugin().live(
            prepared.request({}),
            (item) => {
                let answer;
                try {
                    answer = prepared.read(item.answer);
                } catch (e) {
                    return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                }
                // (Whether it is followed is the plugin's to say: each item carries it.)
                const followed = item.followed;
                // (A field that failed is null in the data, and its reason is the answer's first error.)
                const message = answer.errors?.[0]?.message;
                if (answer.data && message === undefined) return onItem({ pending: item.pending, followed, data: answer.data.owner });
                onItem({ pending: item.pending, followed, error: PqlPrepared.otherDefinitions(item.answer) ? "This page was updated. Reload it." : said(message) });
            },
            (error) => onItem({ pending: false, followed: false, error: said(error ?? "It ended.") }),
        );
    };
    const follow = (state: ClientPluginState) => {
        const now = state.status === "starting" ? undefined : state.user;
        if (now === user) return;
        user = now;
        stop?.();
        stop = undefined;
        if (user) open();
    };
    const stops = [
        plugin().onState(follow),
        // The plugin was started again, or the account changed: what was read is void, and it is asked anew.
        plugin().onSession((state) => {
            user = undefined;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};

const sessionOf = (state: ClientPluginState): Session => ({ ready: state.status !== "starting", user: state.user });

export const hooks: NewAccountHooks = {
    session: () => sessionOf(plugin().state()),
    onSession: (handler) => plugin().onState((state) => handler(sessionOf(state))),

    // THE ONE CALL THAT IS NOT A LIVE QUERY, AND WHY: the rule of a name is a CONSTANT OF THE PLUGIN'S PROGRAM
    // (client-plugin/src/lib.rs `name_rule()`: a literal, which `new_account` checks a name against). The plugin
    // reads it from nowhere: it is no state of the chain, no row and no event can change it, and it is the same
    // until the plugin itself is replaced (the page is then started again with it). So there is nothing to
    // watch or to fold: the call `name_rule` is asked once per session and its answer is handed on as one item,
    // `followed: false`. A page reads chain state by a live query only; this is not chain state.
    watchRule: (onItem) => {
        let open = true;
        let user: string | undefined;
        const follow = (state: ClientPluginState) => {
            const now = state.status === "starting" ? undefined : state.user;
            if (now === user) return;
            user = now;
            if (!now) return;
            plugin().call("name_rule", {}).then(
                (rule) => void (open && user === now && onItem({ pending: false, followed: false, data: rule })),
                (e) => void (open && user === now && onItem({ pending: false, followed: false, error: (e as Error)?.message || "It could not be read." })),
            );
        };
        const stop = plugin().onState(follow);
        return () => {
            open = false;
            stop();
        };
    },
    // WHO OWNS THE SIGNED-IN ACCOUNT: the plugin's live query. (It says `followed: false`: the service says no
    // event when an owner changes, so the answer is as of when the page was opened.)
    watchOwner,
    // NO `watchOwned`: the plugin has no live query of the accounts a person owns (and the service says no UI
    // event when one is made). The page lists none; the account just made is shown from the press that made it.

    // As the account the page shows as the owner, or not at all.
    create: async (name) => {
        const made = await plugin().callAs(plugin().state().user, "new_account", { name });
        noteMade(made.account);
    },
    // "SWITCH TO IT": the dock, the page's parent frame, is asked to go on as the account this page just made
    // (switch-ask.ts). The dock decides; it answers nothing.
    switchTo: (name) => askSwitch(name),
    switchable: madeHere,
    signIn: () => account.links.signIn(),
};
