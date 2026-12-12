import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin, dock } from "@psibase/common-lib";

import type { ContactsPlugin, Events, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as ContactsPlugin;

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <App plugin={plugin} dock={dock} />
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
