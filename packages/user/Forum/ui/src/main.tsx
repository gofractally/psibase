// Forum's page: a view of the forum app's client plugin (./plugin.ts) and
// of nothing else.
import { QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { account, onlyInHome, ownsTab } from "@psibase/common-lib";

import { ForumProvider } from "@/hooks/use-forum";
import { loadPlugin } from "@/plugin";
import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";

import "./forum.css";
import { router } from "./router";

// FORUM IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app makes): at the
// top of its tab this page hands the tab to Home with Forum open at the same place (a permalink, an invitation with
// its secret after `#`), and does nothing else. No plugin is made, nothing is drawn, nobody is asked.
const start = async () => {
    // INSIDE THE DOCK this page acts as the dock's account, through the dock's one supervisor, and never asks its own
    // host who is signed in. But its files, and what it fetches from its own host, go by the session cookie AT ITS OWN
    // HOST, which may be another account's (the dock's account was switched; a session made at another port of the
    // network). The account module asks this host once and tells the dock who it says (common-lib account.ts `tellDock`):
    // the dock compares that with its own account and, when they differ, takes this page away and offers the one press
    // that opens Forum as the dock's account. (On a host with no network above it there is no dock, and nothing is asked.)
    if (!ownsTab()) void account.ready;

    const plugin = await loadPlugin();
    createRoot(document.getElementById("root")!).render(
        <StrictMode>
            <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
                {/* (For the network's account menu, which is shared; the forum's own reads do not use it.) */}
                <QueryClientProvider client={queryClient}>
                    <ForumProvider plugin={plugin}>
                        <RouterProvider router={router} />
                    </ForumProvider>
                    <Toaster />
                </QueryClientProvider>
            </ThemeProvider>
        </StrictMode>,
    );
};

if (!onlyInHome()) void start();
