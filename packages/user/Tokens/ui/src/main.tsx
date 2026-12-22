import { QueryClientProvider } from "@tanstack/react-query";
import dayjs from "dayjs";
import localizedFormat from "dayjs/plugin/localizedFormat";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { onlyInHome } from "@psibase/common-lib";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { makeRouter } from "./router";
import "./wallet.css";

// EVERYTHING THE WALLET'S PAGE DOES IS IN HERE, and nothing of it is done when this file is loaded: the router is
// made here too (router.tsx), since making one reads and writes the tab's history.
const start = () => {
    dayjs.extend(localizedFormat);
    const router = makeRouter();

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

// THE WALLET IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib's `onlyInHome`; gofractally/psibase#2892). Opened
// as the top of a tab (`tokens.<network>/<path>` typed, or followed from a link), this page hands the tab to Home
// with the Wallet open at the same place, `home.<network>/@tokens/<path>`, and does nothing more: it draws nothing,
// asks its plugin nothing and makes no frame. In Home's frame it starts. (main.test.tsx plays both.)
if (!onlyInHome()) start();
