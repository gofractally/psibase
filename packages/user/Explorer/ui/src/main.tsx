import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { onlyInHome } from "@psibase/common-lib";

import { ThemeProvider } from "@shared/components/theme-provider";
import { Toaster } from "@shared/shadcn/ui/sonner";
import { TooltipProvider } from "@shared/shadcn/ui/tooltip";

import { router } from "./router";

import "@shared/styles/globals.css";
import "./explorer.css";

// THE EXPLORER IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: nothing is drawn, nothing is fetched.
const start = () => {
    const queryClient = new QueryClient({
        defaultOptions: {
            queries: {
                retry: 1,
                refetchOnWindowFocus: false,
            },
        },
    });

    ReactDOM.createRoot(document.getElementById("root")!).render(
        <React.StrictMode>
            <QueryClientProvider client={queryClient}>
                <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
                    <TooltipProvider delayDuration={150}>
                        <RouterProvider router={router} />
                    </TooltipProvider>
                    <Toaster />
                </ThemeProvider>
            </QueryClientProvider>
        </React.StrictMode>,
    );
};

if (!onlyInHome()) start();
