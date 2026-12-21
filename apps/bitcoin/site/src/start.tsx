// THE PAGE ITSELF: everything the Bitcoin app's page draws and asks starts
// in `start`. This file is loaded by main.tsx, and only where the page may
// run (in Home's frame, or on a host with no network above it); opened at
// the app's own address it is never fetched.
import { QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { router } from "./router";
import "./styles.css";

/** Draws the page into its element. */
export const start = () =>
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
