// Favor's page: see app.tsx. This file is the only one that names the
// host's library: the page reaches Favor's own client plugin through it
// (`clientPlugin()`), and nothing else.
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, onlyInHome, ownsTab } from "@psibase/common-lib";

import { App } from "./app";
import type { Events, FavorPlugin, Methods } from "./plugin";
import "./style.css";

// FAVOR IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    // This page's own app's client plugin: nothing here names a service.
    const plugin = clientPlugin<Methods, Events>() as unknown as FavorPlugin;

    createRoot(document.getElementById("root")!).render(<App plugin={plugin} dock={dock} ownTab={ownsTab()} signIn={() => void account.signIn()} />);
};

if (!onlyInHome()) start();
