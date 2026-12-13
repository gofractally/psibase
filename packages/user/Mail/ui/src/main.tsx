// ChainMail's page: a view of the mail app's client plugin (./plugin.ts) and of nothing else.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, ownsTab } from "@psibase/common-lib";

import { App } from "@/app";
import type { Events, Methods } from "@/plugin";

import "./mail.css";

// (The person's Dark / Auto / Light is applied by common-lib's `preferences`, from the page's first script on
// and whenever it changes: the scheme's class on the root, which mail.css has both palettes for. Nothing here
// chooses a scheme or keeps one.)

// INSIDE THE DOCK this page acts as the dock's account, through the dock's one supervisor.
if (!ownsTab()) void account.ready;

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>();

createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App plugin={plugin} ownTab={ownsTab()} onSignIn={() => void account.switchTo(undefined, {})} every={(ms, work) => dock.every(ms, work)} onRoute={(handler) => dock.onRoute(handler)} />
    </StrictMode>,
);
