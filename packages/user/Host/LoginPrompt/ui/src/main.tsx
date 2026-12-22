import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { onlyInHome } from "@psibase/common-lib";

import { ThemeProvider } from "@shared/components/theme-provider";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import "./quiet.css";

import Router from "./router";

// THIS PAGE IS THE BODY OF THE SUPERVISOR'S OLD PROMPT (supervisor.<network>/prompt.html frames it), and is used
// nowhere else. At the top of a tab it draws nothing and asks nobody (common-lib `onlyInHome`, the one hand-over
// every app makes): the tab goes to Home, which decides what it opens.
const start = () => {
    const queryClient = new QueryClient();
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
                <QueryClientProvider client={queryClient}>
                    <RouterProvider router={Router} />
                    <Toaster />
                </QueryClientProvider>
            </ThemeProvider>
        </StrictMode>,
    );
};

if (!onlyInHome()) start();
