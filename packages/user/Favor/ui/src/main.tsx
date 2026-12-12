// Favor's page: see app.tsx. This file is the only one that names the
// host's library: the page reaches Favor's own client plugin through it
// (`clientPlugin()`), and nothing else.
import { createRoot } from "react-dom/client";

import { account, clientPlugin, dock, ownsTab } from "@psibase/common-lib";

import { App } from "./app";
import type { Events, FavorPlugin, Methods } from "./plugin";
import "./style.css";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as FavorPlugin;

createRoot(document.getElementById("root")!).render(<App plugin={plugin} dock={dock} ownTab={ownsTab()} signIn={() => void account.signIn()} />);
