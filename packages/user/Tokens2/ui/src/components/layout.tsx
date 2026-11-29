import { useMemo } from "react";
import { Outlet } from "react-router-dom";

import { AppSidebar } from "@/components/app-sidebar";
import { LiveIndicator } from "@/components/live-indicator";
import { SignInCard } from "@/components/sign-in-card";

import { useLiveWallet } from "@/hooks/use-live-wallet";
import { WalletContext } from "@/hooks/use-wallet";

import { PageContainer } from "@shared/components/page-container";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Separator } from "@shared/shadcn/ui/separator";
import {
    SidebarInset,
    SidebarProvider,
    SidebarTrigger,
} from "@shared/shadcn/ui/sidebar";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

/**
 * The shell of every page. It holds the one live wallet and gives it to
 * the pages; a page is rendered only for a signed-in user whose wallet has
 * arrived, so nothing private is shown, or asked for, before that.
 */
export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    const { wallet, status } = useLiveWallet(user);

    const value = useMemo(
        () => (user && wallet ? { user, wallet, status } : null),
        [user, wallet, status],
    );

    return (
        <WalletContext.Provider value={value}>
            <SidebarProvider>
                <AppSidebar variant="inset" />
                <SidebarInset>
                    <header className="flex h-16 shrink-0 items-center gap-2 px-4">
                        <SidebarTrigger className="-ml-1" />
                        <Separator
                            orientation="vertical"
                            className="mr-2 h-4"
                        />
                        <span className="font-medium">Wallet</span>
                        <span className="ml-auto">
                            {user && <LiveIndicator status={status} />}
                        </span>
                    </header>
                    {isPending ? null : !user ? (
                        <SignInCard />
                    ) : !value ? (
                        <PageContainer className="space-y-4">
                            <Skeleton className="h-24 w-full" />
                            <Skeleton className="h-48 w-full" />
                            {status === "reconnecting" && (
                                <p className="text-muted-foreground text-sm">
                                    Your wallet could not be loaded yet. Trying
                                    again.
                                </p>
                            )}
                        </PageContainer>
                    ) : (
                        <Outlet />
                    )}
                </SidebarInset>
            </SidebarProvider>
        </WalletContext.Provider>
    );
};
