// Mail's page: a view of the mail app's client plugin (./plugin.ts) and of
// nothing else.
//
// MAIL IS USED INSIDE HOME, AND NOWHERE ELSE. This page has no sign-in of
// its own and frames no supervisor of its own: it has an account only as a
// frame of Home, which signs and uses keys for it when the person presses.
// Opened at its own address (the top of a tab) it starts NOTHING: no plugin,
// no account, no key. The tab goes to Home, with Mail open there.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import { App } from "@/app";
import { livePlugin } from "@/live";

import "./mail.css";

// (The person's Dark / Auto / Light is applied by common-lib's `preferences`, from the page's first script on
// (`/common/preferences.js` in index.html) and whenever it changes: the scheme's class on the root, which mail.css
// has both palettes for. Nothing here chooses a scheme or keeps one.)

const start = () => {
    // The dock's account, through the dock's one supervisor (as Chat's main.tsx says).
    void account.ready;
    // This page's own app's client plugin: nothing here names a service.
    const plugin = livePlugin(clientPlugin());
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            {/* (Shown again: the dock's word, never the document's own. See common-lib `dock.onVisibility`.) */}
            <App plugin={plugin} onShown={(handler) => dock.onVisibility((visible) => visible && handler())} place={window.location.pathname} />
        </StrictMode>,
    );
};

// OPENED AT ITS OWN ADDRESS the tab is handed to Home with Mail open at the same place (common-lib `onlyInHome`, the
// one hand-over every app makes), and this page touches nothing.
if (!onlyInHome()) start();
