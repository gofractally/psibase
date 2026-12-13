// Chat's page: a view of the chat app's client plugin (./plugin.ts) and of
// nothing else. What is wired here, once: the plugin, where the account's
// chat seed is kept (the vault's seal and the account's Files:
// ./identity.ts), the carriers' module (./rtc), and the addresses.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createBrowserRouter } from "react-router-dom";

import { account, clientPlugin, dock, ownsTab } from "@psibase/common-lib";

import { App, routes } from "@/app";
import { vaultSeedStore } from "@/identity";
import type { Events, Methods } from "@/plugin";
import { startPeer } from "@/peer";
import { liveRtc } from "@/rtc/live";
import { noRtc } from "@/rtc/none";
import type { Rtc } from "@/rtc/types";

import "./chat.css";

// (The person's Dark / Auto / Light is applied by common-lib's `preferences`, from the page's first script on
// (`/common/preferences.js` in index.html) and whenever it changes: the scheme's class on the root, which chat.css
// has both palettes for. Nothing here chooses a scheme or keeps one.)

// INSIDE THE DOCK this page acts as the dock's account, through the dock's one supervisor. Its own host's session
// may be another account's: the account module asks this host once and tells the dock (as Forum's main.tsx says).
if (!ownsTab()) void account.ready;

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>();

/**
 * A TEST'S SWITCH, and nothing a person sets: with this in the tab's `sessionStorage` the dock's introducer is not
 * used although it is there, so that a walk can see the plugin's one fallback (the chain's signal) carry a
 * connection, which is otherwise only seen at this page's own address.
 */
const NO_INTRODUCER = "chat.test.no-introducer";
const introducer = (() => {
    try {
        return sessionStorage.getItem(NO_INTRODUCER) === null;
    } catch {
        return true;
    }
})();

// THE CARRIERS (WebRTC data channels, a call's media): the ONE place the module is chosen. The data channels where
// the browser has them; where it has not, everything goes by the mailbox.
const rtc: Rtc = typeof RTCPeerConnection === "function" ? liveRtc({ peer: dock.peer, introducer, every: (ms, work) => dock.every(ms, work) }) : noRtc();

// THE PEER INTRODUCER (./peer.ts): Chat's page is present for the account in the dock, hands what arrives to the
// plugin, and sends what the plugin asks: a knock at an account that has no chat key and its welcome, and the
// sealed introductions of a direct connection (a hello, an offer, an answer).
// At this page's own address there is no introducer, and nothing is sent.
if (introducer) startPeer(plugin, dock.peer);

// For a walk, and for anybody looking (as the dock's `__home`): the connections to other devices as the plugin has
// them, and how introductions travel. It reads; it gives nobody anything.
(window as unknown as { __chat: object }).__chat = {
    channels: () => plugin.call("channels", {}),
    status: () => plugin.call("status", {}),
    route: (account: string) => rtc.route(account),
};

const router = createBrowserRouter(routes);
// The dock names a place in this app (its Back, a link from another app): the page goes there itself.
dock.onRoute((path) => void router.navigate(path));

/** The seed's store of each account, made once: `App` asks at each check. */
const stores = new Map<string, ReturnType<typeof vaultSeedStore>>();
const seeds = (user: string) => {
    let store = stores.get(user);
    if (!store) stores.set(user, (store = vaultSeedStore(plugin, plugin, user)));
    return store;
};

createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App
            plugin={plugin}
            rtc={rtc}
            router={router}
            seeds={seeds}
            ownTab={ownsTab()}
            // The round is the network's: this page leaves for the sign-in page and comes back.
            onSignIn={() => void account.switchTo(undefined, {})}
            onProceed={(hop) => plugin.proceed({ hop })}
        />
    </StrictMode>,
);
