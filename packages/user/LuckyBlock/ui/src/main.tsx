import { createRoot } from "react-dom/client";
import "@fontsource-variable/dm-sans/index.css";
import "@fontsource/alfa-slab-one/latin-400.css";
import "@fontsource/barlow-condensed/latin-600.css";
import "@shared/styles/globals.css";

import { App } from "./app";
import "./style.css";

const root = createRoot(document.getElementById("root")!);
const local = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

if (local || new URLSearchParams(location.search).get("practice") === "1") {
    root.render(<App plugin={null} />);
} else {
    // Only a Psibase host supplies the session, signer and common library.
    void import("./chain").then(({ Chain }) => root.render(<Chain />)).catch(() => {
        root.render(<App plugin={null} />);
    });
}
