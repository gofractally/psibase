// THE LIVE HOOKS: the contract of hooks.ts answered by the nft service's client plugin
// (packages/user/Nft/client-plugin, served as /client/client-plugin.wasm), through common-lib's `clientPlugin`.
// What is watched is the plugin's live query (plugin-live.ts); what the person does is a call of the plugin.
// The page makes no request of its own.
import type { ClientPluginState } from "@psibase/common-lib";

import type { NftHooks, Session } from "./hooks";
import { plugin, retry, watchMine } from "./plugin-live";

const sessionOf = (state: ClientPluginState): Session => ({
    ready: state.status !== "starting",
    user: state.status === "starting" ? "" : state.user,
    notice:
        state.status === "stale"
            ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
            : state.status === "not live"
              ? `What is shown is not being kept current: ${state.reason}.`
              : "",
});

const done = async (call: Promise<unknown>) => void (await call);

export const hooks: NftHooks = {
    session: () => sessionOf(plugin.state()),
    onSession: (handler) => plugin.onState((state) => handler(sessionOf(state))),

    watchMine,
    retry,

    mint: () => done(plugin.call("mint", {})),
    give: (id, to, memo) => done(plugin.call("give", { id, to, memo })),
    take: (id, memo) => done(plugin.call("take", { id, memo })),
    takeBack: (id, memo) => done(plugin.call("take_back", { id, memo })),
    burn: (id) => done(plugin.call("burn", { id })),
    setAutoAccept: (issuer, on) => done(plugin.call("set_auto_accept", { issuer, on })),
};
