// The page under the supervisor: its app's client plugin, the shared
// account menu and sign-in. (Loaded only outside the mock: these reach
// the supervisor's frame.)
import { QueryClientProvider } from "@tanstack/react-query";

import { clientPlugin, ownsTab } from "@psibase/common-lib";

import type { Events, Methods, TradePlugin } from "@/lib/plugin";

import { AccountMenu } from "@shared/components/account-menu";
import { ThemeProvider } from "@shared/components/theme-provider";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { queryClient } from "@shared/lib/query-client";
import "@shared/styles/globals.css";

import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin = clientPlugin<Methods, Events>() as unknown as TradePlugin;

const Signed = () => {
    const { mutate: signIn } = useConnectAccount();
    // (Whether this page is the top of its tab is the browser's word, never a message's. In the dock the account
    // menu is not mounted at all: it watches this host's own session, which the dock does not use.)
    const ownTab = ownsTab();
    return <App plugin={plugin} ownTab={ownTab} chrome={ownTab ? <AccountMenu /> : null} signIn={() => signIn()} />;
};

export const Real = () => (
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <Signed />
        </QueryClientProvider>
    </ThemeProvider>
);
