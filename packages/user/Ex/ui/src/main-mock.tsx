// THE MOCK'S ENTRY (vite.mock.config.mts): the same page on the dummy hooks, drawn wherever the one file is opened.
// A mock is on no network: it has no Home to be handed to, so the hand-over of main.tsx is not made here, and
// nothing of the network's library is in the file.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./app";
import "./ex.css";

createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App />
    </StrictMode>,
);
