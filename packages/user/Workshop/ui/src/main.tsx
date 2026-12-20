import { QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { onlyInHome } from "@psibase/common-lib";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { router } from "./router";

// THE WORKSHOP IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home, open at the same place, and draws nothing.
// (A LEGACY PAGE: the legacy supervisor's frame is made when shared-ui's `lib/supervisor.ts` is imported, which is
// before this line is reached. That ends when the page is rewritten on the client plugin.)
const start = () => {
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
                <QueryClientProvider client={queryClient}>
                    <RouterProvider router={router} />
                    <Toaster />
                </QueryClientProvider>
            </ThemeProvider>
        </StrictMode>,
    );
};

if (!onlyInHome()) start();
