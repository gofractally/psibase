import { QueryClientProvider } from "@tanstack/react-query";
import { clientPlugin } from "@psibase/common-lib";
import { AccountMenu } from "@shared/components/account-menu";
import { ThemeProvider } from "@shared/components/theme-provider";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { queryClient } from "@shared/lib/query-client";
import type { Events, Methods, WasmPowPlugin } from "@/lib/plugin";
import { App } from "./app";

const plugin = clientPlugin<Methods, Events>() as unknown as WasmPowPlugin;

function LiveApp() {
    const { mutate: connect } = useConnectAccount();
    return <App plugin={plugin} accountMenu={<AccountMenu />} signIn={() => connect()} />;
}

export function Chain() {
    return (
        <ThemeProvider defaultTheme="dark" storageKey="wasmpow-theme">
            <QueryClientProvider client={queryClient}>
                <LiveApp />
            </QueryClientProvider>
        </ThemeProvider>
    );
}
