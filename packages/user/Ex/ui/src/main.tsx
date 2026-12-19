// The page's entry on a network. (The mock's entry is main-mock.tsx: a mock is on no network and has no Home.)
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { onlyInHome } from "@psibase/common-lib";

import { App } from "./app";
import "./ex.css";

// THE EXCHANGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app makes):
// at the top of its tab this page hands the tab to Home with the exchange open at the same place, and does nothing
// else. No plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <App />
        </StrictMode>,
    );
};

if (!onlyInHome()) start();
