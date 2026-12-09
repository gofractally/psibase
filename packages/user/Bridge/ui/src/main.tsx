import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { clientPlugin } from "@psibase/common-lib";

import type { BridgePlugin, Events, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { AboutPage, aboutToken } from "./about";
import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as BridgePlugin;

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            {/* The address the wallet links as a token's issuer's page; any other is the bridge itself. */}
            {aboutToken(window.location.pathname) !== null ? <AboutPage plugin={plugin} token={aboutToken(window.location.pathname)!} /> : <App plugin={plugin} />}
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
