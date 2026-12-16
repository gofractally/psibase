// Mail's page: a view of the mail app's client plugin (./plugin.ts) and of
// nothing else.
//
// MAIL IS USED INSIDE HOME, AND NOWHERE ELSE. This page has no sign-in of
// its own and frames no supervisor of its own: it has an account only as a
// frame of Home, which signs and uses keys for it when the person presses.
// Opened at its own address (the top of a tab) it starts NOTHING: no plugin,
// no account, no key.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, ownsTab } from "@psibase/common-lib";

import { App } from "@/app";
import type { Events, Methods } from "@/plugin";

import "./mail.css";

// (The person's Dark / Auto / Light is applied by common-lib's `preferences`, from the page's first script on
// (`/common/preferences.js` in index.html) and whenever it changes: the scheme's class on the root, which mail.css
// has both palettes for. Nothing here chooses a scheme or keeps one.)

const start = () => {
    // The dock's account, through the dock's one supervisor (as Chat's main.tsx says).
    void account.ready;
    // This page's own app's client plugin: nothing here names a service.
    const plugin = clientPlugin<Methods, Events>();
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <App plugin={plugin} every={(ms, work) => dock.every(ms, work)} />
        </StrictMode>,
    );
};

if (ownsTab()) {
    // OPENED AT ITS OWN ADDRESS. THE ONE PLACE for common-lib's shared hand-over to Home (the lead builder's helper,
    // not written here): call it on this line. Until then the page says where Mail is, and touches nothing.
    document.getElementById("root")!.textContent = "Mail opens in Home.";
} else {
    start();
}
