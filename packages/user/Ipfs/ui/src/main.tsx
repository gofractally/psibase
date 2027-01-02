// Safety: this import stays first. Loading it says the page's hello to Home, which shows a framed page only after it.
import { clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import type { HostsPlugin } from "@/lib/host-files";
import type { Events, FilesPlugin, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { App } from "./app";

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

// Safety: outside Home's frame nothing of the page runs.
if (!onlyInHome()) start();
