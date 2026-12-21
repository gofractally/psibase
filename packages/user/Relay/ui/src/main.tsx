import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { account, appAddressInDock, clientPlugin, dock, dockOrigin, onlyInHome } from "@psibase/common-lib";

import { AccountMenu } from "@shared/components/account-menu";
import { ThemeProvider } from "@shared/components/theme-provider";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { queryClient } from "@shared/lib/query-client";
import { Button } from "@shared/shadcn/ui/button";
import { Toaster } from "@shared/shadcn/ui/sonner";
import "@shared/styles/globals.css";

import { type Plugin, relayOf } from "@/lib/relay";
import { APPROVE, routeOf } from "@/lib/routes";
import { browserExchange, dockExchange } from "@/lib/windows";
import * as W from "@/lib/words";

import { AddNetwork, NetworkPage, Networks, useUser } from "./pages";

// NETWORKS IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app makes): at
// the top of its tab this page hands the tab to Home, open at the same place, and does nothing else: no plugin is
// made, nothing is drawn, nobody is asked.
//
// THE APPROVAL SHEET (approve.html, which loads this same file: ./lib/routes.ts `APPROVE`) IS NOT A PLACE IN THE APP.
// Home shows it, in a frame over the app that asked, and nothing sends a tab to it any more: opened at the top of a
// tab it starts nothing, and the tab goes to Home with the app's FRONT PAGE (the last lines of this file). Its own
// address is not handed on: Home would open it in the app's own frame, for a request nobody is asking, and keep it
// as the app's last place.
const start = () => {
    // This page's own app's client plugin: nothing here names a service.
    const framed = window.top !== window;
    /** UNDER THE DOCK a frame opens no window: the dock asks the person, opens it, and passes the messages. */
    const relay = relayOf(clientPlugin() as unknown as Plugin, framed ? dockExchange((address) => dock.window(address)) : browserExchange());

    const Pages = () => {
        const { mutate: signIn } = useConnectAccount();
        const user = useUser(relay);
        const route = routeOf(window.location);
        return (
            <div className="bg-background text-foreground min-h-dvh">
                <header className="flex items-center gap-3 border-b px-3 py-2 sm:px-6" data-dock-hide>
                    <a href="/" className="font-semibold">
                        {W.TITLE}
                    </a>
                    <span className="ml-auto" />
                    {user ? (
                        <span className="flex items-center gap-3">
                            <span className="text-muted-foreground text-sm" data-testid="whoami">
                                {user}
                            </span>
                            {/* (Not mounted in the dock: the account there is the dock's.) */}
                            {!framed && <AccountMenu />}
                        </span>
                    ) : user === "" ? (
                        <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in">
                            {W.SIGN_IN}
                        </Button>
                    ) : null}
                </header>
                {route.page === "add" ? (
                    <AddNetwork
                        relay={relay}
                        signIn={() => signIn()}
                        address={route.address}
                        request={route.request}
                        asAccount={route.user}
                        switchTo={(to) => void account.switchTo(to)}
                        // (Under the dock the app that asked is shown again by the dock; on relay's own host the tab goes there.)
                        go={(href, app, path) => (framed ? dock.open(app, path) : window.location.assign(href))}
                    />
                ) : route.page === "network" ? (
                    <NetworkPage relay={relay} name={route.key} />
                ) : (
                    <Networks relay={relay} />
                )}
            </div>
        );
    };

    createRoot(document.getElementById("root")!).render(
        <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
            <QueryClientProvider client={queryClient}>
                <Pages />
                <Toaster />
            </QueryClientProvider>
        </ThemeProvider>,
    );
};

if (window.location.pathname === APPROVE) {
    if (window.top !== window) start();
    else if (dockOrigin(window.location)) window.location.replace(appAddressInDock("/", "", window.location));
} else if (!onlyInHome()) start();
