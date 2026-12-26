import type { Methods } from "./lib/plugin";

import { createRoot } from "react-dom/client";

import { account, clientPlugin } from "@psibase/common-lib";

import { App } from "./Tickets";
import "./style.css";

const plugin = clientPlugin<Methods, Record<string, never>>();
createRoot(document.getElementById("root")!).render(
    <App
        plugin={plugin}
        signIn={() =>
            account.switchTo(undefined, {
                path: location.pathname + location.search + location.hash,
            })
        }
    />,
);
