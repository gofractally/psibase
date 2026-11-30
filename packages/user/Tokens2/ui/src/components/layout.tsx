import { Coins, List, Settings, Wallet } from "lucide-react";
import { useMemo } from "react";
import { Link, NavLink, Outlet } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { LiveIndicator } from "@/components/live-indicator";
import { SignInCard } from "@/components/sign-in-card";

import { useLiveWallet } from "@/hooks/use-live-wallet";
import { WalletContext } from "@/hooks/use-wallet";

import { AccountMenu } from "@shared/components/account-menu";
import { NetworkLogo } from "@shared/components/network-logo";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const TABS = [
    { to: "/", label: "Wallet", Icon: Wallet },
    { to: "/history", label: "Activity", Icon: List },
    { to: "/issuer", label: "Issue", Icon: Coins },
    { to: "/settings", label: "Settings", Icon: Settings },
];

/** The four places of the wallet, along the bottom. */
const TabBar = ({ waiting }: { waiting: number }) => (
    <nav
        aria-label="Wallet"
        data-testid="tabbar"
        className="bg-card/95 sticky bottom-0 z-10 flex h-16 shrink-0 items-center justify-around border-t backdrop-blur"
    >
        {TABS.map(({ to, label, Icon }) => (
            <NavLink
                key={to}
                to={to}
                end={to === "/"}
                className={({ isActive }) =>
                    cn(
                        "relative flex w-20 flex-col items-center gap-0.5 text-[11px]",
                        isActive
                            ? "text-foreground font-semibold"
                            : "text-muted-foreground hover:text-foreground",
                    )
                }
            >
                <Icon className="size-5" />
                {label}
                {to === "/" && waiting > 0 && (
                    <span
                        aria-hidden
                        title={`${waiting} waiting for you`}
                        className="absolute right-4 top-0 size-2 rounded-full bg-amber-400"
                    />
                )}
            </NavLink>
        ))}
    </nav>
);

/**
 * The shell of every page: one column, as a phone shows it, with the
 * account and whether the wallet is live along the top and the wallet's
 * four places along the bottom.
 *
 * It holds the one live wallet and gives it to the pages; a page is
 * rendered only for a signed-in user whose wallet has arrived, so nothing
 * private is shown, or asked for, before that.
 */
export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    const { wallet, status } = useLiveWallet(user);

    const value = useMemo(
        () => (user && wallet ? { user, wallet, status } : null),
        [user, wallet, status],
    );
    const waiting = value
        ? value.wallet.pending.filter((p) => p.debitor === value.user).length
        : 0;

    return (
        <WalletContext.Provider value={value}>
            <div className="bg-background flex min-h-svh justify-center">
                <div className="flex min-h-svh w-full max-w-xl flex-col sm:border-x">
                    <header className="flex h-12 shrink-0 items-center gap-3 px-5">
                        <Link
                            to={siblingUrl()}
                            aria-label="Home"
                            className="flex items-center opacity-80 hover:opacity-100"
                        >
                            <NetworkLogo />
                        </Link>
                        <span className="ml-auto">
                            {user && <LiveIndicator status={status} />}
                        </span>
                        <AccountMenu />
                    </header>
                    <main className="flex flex-1 flex-col">
                        {isPending ? null : !user ? (
                            <SignInCard />
                        ) : !value ? (
                            <div className="space-y-4 p-5">
                                <Skeleton className="h-24 w-full" />
                                <Skeleton className="h-48 w-full" />
                                {status === "reconnecting" && (
                                    <p className="text-muted-foreground text-sm">
                                        Your wallet could not be loaded yet.
                                        Trying again.
                                    </p>
                                )}
                            </div>
                        ) : (
                            <Outlet />
                        )}
                    </main>
                    {value && <TabBar waiting={waiting} />}
                </div>
            </div>
        </WalletContext.Provider>
    );
};
