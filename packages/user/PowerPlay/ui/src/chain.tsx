import { QueryClientProvider } from "@tanstack/react-query";
import { AccountMenu } from "@shared/components/account-menu";
import { ThemeProvider } from "@shared/components/theme-provider";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { queryClient } from "@shared/lib/query-client";
import { clientPlugin } from "@psibase/common-lib";
import type { PowerPlayPlugin, Methods } from "@/lib/plugin";
import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin: PowerPlayPlugin = clientPlugin<Methods, Record<string, never>>();

function LiveApp() {
    const { mutate: signIn } = useConnectAccount();
    return <App plugin={plugin} accountMenu={<AccountMenu />} signIn={() => signIn()} />;
}

export function Chain() {
    return (
        <ThemeProvider defaultTheme="dark" storageKey="powerplay-theme">
            <QueryClientProvider client={queryClient}>
                <LiveApp />
            </QueryClientProvider>
        </ThemeProvider>
    );
}
