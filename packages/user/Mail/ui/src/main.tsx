// ChainMail's page: a view of the mail app's client plugin (./plugin.ts) and of nothing else.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, ownsTab, siblingUrl } from "@psibase/common-lib";

import { App } from "@/app";
import { startCarriers } from "@/carriers";
import type { Events, MailPlugin, Methods } from "@/plugin";

import "./mail.css";

// (The person's Dark / Auto / Light is applied by common-lib's `preferences`, from the page's first script on
// and whenever it changes: the scheme's class on the root, which mail.css has both palettes for. Nothing here
// chooses a scheme or keeps one.)

// INSIDE THE DOCK this page acts as the dock's account, through the dock's one supervisor.
if (!ownsTab()) void account.ready;

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>();

// DIRECT DELIVERY (./carriers.ts): only in the dock is there an introducer; in a tab of its own all mail goes by the mailbox.
const carriers = ownsTab() ? undefined : (of: MailPlugin) => startCarriers(of, { peer: dock.peer, every: (ms, work) => dock.every(ms, work) });

createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App plugin={plugin} ownTab={ownsTab()} openFiles={() => (ownsTab() ? void window.open(siblingUrl(null, "ipfs", "/"), "_blank", "noopener") : dock.open("ipfs", "/"))} onSignIn={() => void account.switchTo(undefined, {})} every={(ms, work) => dock.every(ms, work)} onRoute={(handler) => dock.onRoute(handler)} carriers={carriers} />
    </StrictMode>,
);
