import { QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";

import { clientPlugin } from "@psibase/common-lib";

import type { BridgePlugin, Events, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { dock } from "@psibase/common-lib";

import { browserWindows, dockWindows } from "@/lib/other";
import { leftFor, routeOf } from "@/lib/routes";

import { AboutPage, aboutToken } from "./about";
import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as BridgePlugin;
const framed = window.top !== window;
/** UNDER THE DOCK a frame opens no window: the dock asks the person, opens it, and passes the messages. One for the page. */
const windows = framed ? dockWindows((address) => dock.window(address)) : browserWindows;

/** WHICH OF THE BRIDGE'S PAGES THIS ADDRESS IS (./lib/routes.ts): the front page, Send, History, a network, adding one. */
const Pages = () => {
    const route = routeOf(window.location);
    // BACK FROM ANOTHER APP that had only the bridge's site to return to: on to the page the person left, once.
    const [goingOn] = useState(() => (route.page === "home" ? leftFor() : null));
    useEffect(() => {
        // (In the dock's frame the dock is asked to load it: a frame does not load another page itself.)
        if (goingOn) {
            if (window.parent === window) window.location.replace(goingOn);
            else void dock.go(goingOn).catch(() => undefined);
        }
    }, [goingOn]);
    if (goingOn) return null;
    switch (route.page) {
        case "history":
            return <App plugin={plugin} view="history" windows={windows} />;
        // THE NETWORKS ARE THE RELAY APP'S: its own page lists them and adds one. (The pages this bridge had for them
        // moved there; an address of theirs given out meanwhile opens the bridge's front page.)
        default:
            return <App plugin={plugin} view="send" windows={windows} />;
    }
};

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            {/* The address the wallet links as a token's issuer's page; any other is the bridge itself. */}
            {aboutToken(window.location.pathname) !== null ? <AboutPage plugin={plugin} token={aboutToken(window.location.pathname)!} /> : <Pages />}
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
