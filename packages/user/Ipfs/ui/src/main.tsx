import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin } from "@psibase/common-lib";

import type { Events, FilesPlugin, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { App } from "./app";
import type { ChainPlugin, HostsPlugin } from "@psibase/host-stores";
import { liveStores } from "@psibase/host-stores/live";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as FilesPlugin;

// The stores as the page has them (stores/live.ts), made when first asked for: the locations of the page, and
// what a walk without a person drives (as the dock's own page keeps `__home`).
let live: ReturnType<typeof liveStores> | undefined;
(window as unknown as { __files: object }).__files = { stores: () => (live ??= liveStores({ hosts: plugin as unknown as HostsPlugin, chain: plugin as unknown as ChainPlugin, app: "ipfs" })) };

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <App plugin={plugin} />
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
