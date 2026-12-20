import { QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { onlyInHome } from "@psibase/common-lib";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { router } from "./router";

// EVALUATIONS IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home, open at the same place, and draws nothing.
// (A LEGACY PAGE: the legacy supervisor's frame is made when shared-ui's `lib/supervisor.ts` is imported, which is
// before this line is reached. That ends when the page is rewritten on the client plugin.)
const start = () => {
    ReactDOM.createRoot(document.getElementById("root")!).render(
        <React.StrictMode>
            <QueryClientProvider client={queryClient}>
                <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
                    <RouterProvider router={router} />
                    <Toaster />
                </ThemeProvider>
            </QueryClientProvider>
        </React.StrictMode>,
    );
};

if (!onlyInHome()) start();
