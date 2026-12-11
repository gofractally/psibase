import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin, ownsTab } from "@psibase/common-lib";

import type { Events, Methods, ResourcesPlugin } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { App } from "./app";
import "./charts.css";
import "./page.css";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as ResourcesPlugin;

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <App plugin={plugin} ownTab={ownsTab()} />
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
