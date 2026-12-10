import { QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";

import { clientPlugin } from "@psibase/common-lib";

import type { BridgePlugin, Events, Methods } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { useConnectAccount } from "@shared/hooks/use-connect-account";

import { dock } from "@psibase/common-lib";

import { browserWindows, dockWindows } from "@/lib/other";
import { leftFor, routeOf } from "@/lib/routes";

import { AboutPage, aboutToken } from "./about";
import { App } from "./app";
import { AddNetwork, NetworkPage, Portal } from "./portal/portal";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as BridgePlugin;
const framed = window.top !== window;
/** UNDER THE DOCK a frame opens no window: the dock asks the person, opens it, and passes the messages. One for the page. */
const windows = framed ? dockWindows((address) => dock.window(address)) : browserWindows;

/** WHICH OF THE BRIDGE'S PAGES THIS ADDRESS IS (./lib/routes.ts): the front page, Send, History, a network, adding one. */
const Pages = () => {
    const { mutate: signIn } = useConnectAccount();
    const route = routeOf(window.location);
    // BACK FROM ANOTHER APP that had only the bridge's site to return to: on to the page the person left, once.
    const [goingOn] = useState(() => (route.page === "home" ? leftFor() : null));
    useEffect(() => {
        if (goingOn) window.location.replace(goingOn);
    }, [goingOn]);
    if (goingOn) return null;
    switch (route.page) {
        case "send":
            return <App plugin={plugin} view="send" windows={windows} />;
        case "history":
            return <App plugin={plugin} view="history" windows={windows} />;
        case "network":
            return <NetworkPage plugin={plugin} name={route.name} />;
        case "add":
            return <AddNetwork plugin={plugin} windows={windows} signIn={() => signIn()} domain={route.domain} />;
        default:
            return <Portal plugin={plugin} signIn={() => signIn()} />;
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
