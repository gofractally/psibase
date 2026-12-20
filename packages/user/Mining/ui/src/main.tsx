import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin, onlyInHome } from "@psibase/common-lib";

import type { Events, Methods, MiningPlugin } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import "@shared/styles/globals.css";

import { App } from "./app";

// MINING IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    // This page's own app's client plugin: nothing here names a service.
    const plugin = clientPlugin<Methods, Events>() as unknown as MiningPlugin;

    createRoot(document.getElementById("root")!).render(
        <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
            <QueryClientProvider client={queryClient}>
                <App plugin={plugin} />
            </QueryClientProvider>
        </ThemeProvider>,
    );
};

if (!onlyInHome()) start();
