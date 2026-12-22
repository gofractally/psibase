// THE LIVE HOOKS: the contract of hooks.ts answered by the profiles service's client plugin
// (packages/user/Profiles/client-plugin, served as /client/client-plugin.wasm), through common-lib's `clientPlugin`.
// What is watched is the plugin's live queries (plugin-live.ts); what the person does is a call of the plugin.
// The page makes no request of its own.
import { type ClientPluginState, account } from "@psibase/common-lib";

import type { ProfilesHooks, Session } from "./hooks";
import { pictureAddress } from "./picture-address";
import { choosePicture } from "./picture-file";
import { livePlugin, retry, watchDecisions, watchMine } from "./plugin-live";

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

export const hooks: ProfilesHooks = {
    session: () => sessionOf(livePlugin().state()),
    onSession: (handler) => livePlugin().onState((state) => handler(sessionOf(state))),

    watchMine,
    watchDecisions,
    retry,

    save: ({ words, provider }) => done(livePlugin().call("save", { profile: words && { display_name: words.displayName, bio: words.bio }, provider })),
    choosePicture,
    // (The picture's bytes go as bytes: a `Uint8Array` among a call's arguments travels beside them, and is never text or numbers.)
    setPicture: ({ image, contentType }) => done(livePlugin().call("set_picture", { image, content_type: contentType })),
    removePicture: () => done(livePlugin().call("remove_picture", {})),

    grant: (app) => done(livePlugin().call("grant", { app })),
    revoke: (app) => done(livePlugin().call("revoke", { app })),
    askAgain: (app) => done(livePlugin().call("ask_again", { app })),
    answerRequest: (id, allow) => done(livePlugin().call("answer_request", { id, allow })),

    onPresent: (handler) => livePlugin().onPresent((asked) => handler(asked.request)),

    pictureSrc: pictureAddress,
    /** This node: the network's root origin as this page is served (`profiles.<root>` less its first label). */
    thisNode: () => `${window.location.protocol}//${window.location.host.slice(window.location.host.indexOf(".") + 1)}`,
    links: { home: () => account.links.home() },
};
