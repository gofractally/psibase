import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import type { HostsPlugin } from "@/lib/host-files";
import type { Events, FilesPlugin, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { App } from "./app";

// FILES IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    // This page's own app's client plugin: nothing here names a service.
    const plugin = clientPlugin<Methods, Events>() as unknown as FilesPlugin;
    // The same plugin, as far as a host's files go (its `ipfs.hosts`); whether Files may reach a host is the dock's word.
    const hosts = { plugin: plugin as unknown as HostsPlugin, reach: dock.hosts };

    createRoot(document.getElementById("root")!).render(
        <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
            <QueryClientProvider client={queryClient}>
                <App plugin={plugin} hosts={hosts} />
                <Toaster />
            </QueryClientProvider>
        </ThemeProvider>,
    );
};

if (!onlyInHome()) start();
