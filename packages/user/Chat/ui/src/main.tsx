// Chat's page: a view of the chat app's client plugin (./plugin.ts) and of
// nothing else. What is wired here, once: the plugin, the carriers' module
// (./rtc), and the addresses. (The account's keys are its vault's: this
// page has none and keeps none. ./keys.ts)
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createBrowserRouter } from "react-router-dom";

import { account, clientPlugin, dock, ownsTab, siblingUrl } from "@psibase/common-lib";

import { App, routes } from "@/app";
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

// THE CARRIERS (WebRTC data channels, a call's media): the ONE place the module is chosen. The data channels where
// the browser has them; where it has not, everything goes by the mailbox.
const rtc: Rtc = typeof RTCPeerConnection === "function" ? liveRtc({ peer: dock.peer, every: (ms, work) => dock.every(ms, work) }) : noRtc();

// THE PEER INTRODUCER (./peer.ts): Chat's page is present for the account in the dock, hands what arrives to the
// plugin, and sends what the plugin asks: a knock at an account nothing can be sealed to yet and its welcome, and the
// sealed introductions of a direct connection (a hello, an offer, an answer).
// At this page's own address there is no introducer, and nothing is sent.
startPeer(plugin, dock.peer);

const router = createBrowserRouter(routes);
// The dock names a place in this app (its Back, a link from another app): the page goes there itself.
dock.onRoute((path) => void router.navigate(path));

createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App
            plugin={plugin}
            rtc={rtc}
            router={router}
            ownTab={ownsTab()}
            // The round is the network's: this page leaves for the sign-in page and comes back.
            onSignIn={() => void account.switchTo(undefined, {})}
            onProceed={(hop) => plugin.proceed({ hop })}
            // Files, where the room Chat has is the person's to give: the dock opens it; a page of its own, a new tab.
            // What only the person may allow, in the dock's Settings (the camera and microphone, being reached while
            // closed): the dock is asked whether, and asked to show them. A page of its own has no dock.
            dockPort={
                ownsTab()
                    ? null
                    : {
                          settings: () => dock.settings(),
                          reachesClosed: () => dock.peer.reachesClosed(),
                          ringAllowed: () => dock.ring.allowed(),
                          ring: { visible: () => dock.visible(), start: (ring) => dock.ring.start(ring), stop: (id) => dock.ring.stop(id) },
                          onVisibility: (handler) => dock.onVisibility(handler),
                      }
            }
            openFiles={() => (ownsTab() ? void window.open(siblingUrl(null, "ipfs", "/"), "_blank", "noopener") : dock.open("ipfs", "/"))}
        />
    </StrictMode>,
);
