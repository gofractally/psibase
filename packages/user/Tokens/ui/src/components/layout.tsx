import { Coins, List, Plus, Settings, Wallet } from "lucide-react";
import { useMemo } from "react";
import { Link, NavLink, Outlet, useLocation, useMatch } from "react-router-dom";

import { ownsTab, siblingUrl } from "@psibase/common-lib";

import { LiveIndicator } from "@/components/live-indicator";
import { SignInCard } from "@/components/sign-in-card";
import { CoinFront } from "@/components/coin";
import { Banner, Summary, YourTokens } from "@/components/token-list";

import { useAfterPaint } from "@/hooks/use-after-paint";
import { useCoins } from "@/hooks/use-coins";
import { useFuel } from "@/hooks/use-fuel";
import { useIsDesktop } from "@/hooks/use-is-desktop";
import { useLiveWallet } from "@/hooks/use-live-wallet";
import { useTokenList } from "@/hooks/use-token-list";
import { useIssuedTokens } from "@/hooks/use-tokens";
import { WalletContext, type WalletContextValue } from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { ownHeader } from "@/lib/own-chrome";
import { firstShown } from "@/lib/token-list";
import { tokenName, withFuelCredit } from "@/lib/wallet";

import { AccountMenu } from "@shared/components/account-menu";
import { NetworkLogo } from "@shared/components/network-logo";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const PLACES = [
    { to: "/", label: "Wallet", Icon: Wallet },
    { to: "/history", label: "Activity", Icon: List },
    { to: "/issuer", label: "Issue", Icon: Coins },
    { to: "/settings", label: "Settings", Icon: Settings },
];

/**
 * Whether a link of the navigation is the place the visitor is in. A
 * token's screen and the send, receive and request forms are reached from
 * the Wallet place and belong to it.
 */
const useIsHere = () => {
    const { pathname } = useLocation();
    const elsewhere = PLACES.filter(({ to }) => to !== "/").find(
        ({ to }) => pathname === to || pathname.startsWith(`${to}/`),
    );
    return (to: string) => (elsewhere ? elsewhere.to === to : to === "/");
};

/**
 * The four places of the wallet, along the bottom of a phone: a tab bar
 * 49 pt high, an icon over a 10 pt label, each tab at least 44 x 44 pt,
 * above whatever the device keeps at the bottom. It is the only bar at
 * the bottom of the frame.
 */
const TabBar = ({ waiting }: { waiting: number }) => {
    const isHere = useIsHere();
    return (
        <nav
            aria-label="Wallet"
            data-testid="tabbar"
            className="bg-background fixed inset-x-0 bottom-0 z-20 flex h-[calc(49px+env(safe-area-inset-bottom))] border-t pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)]"
        >
            {PLACES.map(({ to, label, Icon }) => (
                <NavLink
                    key={to}
                    to={to}
                    end={to === "/"}
                    aria-current={isHere(to) ? "page" : undefined}
                    className={() =>
                        cn(
                            "flex h-full min-w-[44px] flex-1 flex-col items-center justify-center gap-0.5 text-[10px] font-medium leading-none",
                            isHere(to)
                                ? "text-foreground font-semibold"
                                : "text-muted-foreground hover:text-foreground",
                        )
                    }
                >
                    <span className="relative">
                        <Icon className="size-[22px]" />
                        {to === "/" && waiting > 0 && (
                            <span
                                aria-hidden
                                title={`${waiting} waiting for you`}
                                className="absolute -right-2 -top-0.5 size-2 rounded-full bg-amber-400"
                            />
                        )}
                    </span>
                    {label}
                </NavLink>
            ))}
        </nav>
    );
};

/**
 * The same four places, at the top of the side list of a wide window.
 * (Not in a bar: inside the dock the page has no header, and at its own
 * address the header holds only the network and the account.)
 */
const SideNav = () => {
    const isHere = useIsHere();
    return (
        <nav
            aria-label="Wallet"
            data-testid="tabbar"
            className="space-y-0.5 px-3 pb-3"
        >
            {PLACES.map(({ to, label, Icon }) => (
                <NavLink
                    key={to}
                    to={to}
                    end={to === "/"}
                    aria-current={isHere(to) ? "page" : undefined}
                    className={() =>
                        cn(
                            "flex items-center gap-2.5 rounded-[9px] px-2.5 py-1.5 text-sm",
                            isHere(to)
                                ? "bg-muted text-foreground font-semibold"
                                : "text-muted-foreground hover:bg-muted hover:text-foreground",
                        )
                    }
                >
                    <Icon className="size-4 shrink-0" />
                    {label}
                </NavLink>
            ))}
        </nav>
    );
};

/**
 * Under the user's tokens, the tokens they issue: each with how much of it
 * is out, and the way to make another. They lead to Issue, where a token
 * is minted and looked after.
 */
const Issued = ({ user }: { user: string }) => {
    // This list is asked for only once the wallet beside it has been
    // PAINTED: it mounts in the same render as the first balances, and
    // asked at once it sometimes held that first paint back by the whole
    // round trip (about 300 ms at 150 ms a request; see useAfterPaint).
    const painted = useAfterPaint();
    const owned = useIssuedTokens(user, painted);
    // Their coins, as the wallet's plugin has them (the same query the
    // list above asks, for these tokens).
    const ids = useMemo(
        () => (owned.data?.tokens ?? []).map((token) => token.id),
        [owned.data],
    );
    const fronts = useCoins(user, ids);
    return (
        <>
            <h3 className="text-muted-foreground mx-5 mb-1 mt-2 text-xs font-semibold uppercase tracking-wider">
                Tokens you issue
                {/* The first hundred are read: with more, no number. */}
                {owned.data?.more && " (100+)"}
            </h3>
            <ul className="px-1.5 pb-4" data-testid="issued-tokens">
                {(owned.data?.tokens ?? []).map((token) => (
                    <li key={token.id}>
                        <Link
                            to="/issuer"
                            data-testid="issued-row"
                            data-token={token.id}
                            className="hover:bg-muted/60 flex items-center gap-3 rounded-2xl px-3.5 py-2"
                        >
                            <CoinFront
                                token={{
                                    id: token.id,
                                    name: tokenName(token.id),
                                    issuer: user,
                                    icon: token.icon,
                                }}
                                front={fronts.data?.find(
                                    (coin) => coin.token === token.id,
                                )}
                                size="arrange"
                            />
                            <span className="min-w-0 flex-1">
                                <span className="block truncate text-sm font-semibold">
                                    {tokenName(token.id)}
                                </span>
                                <span className="text-muted-foreground block truncate text-xs">
                                    {formatAmount(token.issued)} of{" "}
                                    {formatAmount(token.maxIssued)} issued
                                </span>
                            </span>
                        </Link>
                    </li>
                ))}
                <li>
                    <Link
                        to="/issuer"
                        className="text-muted-foreground hover:bg-muted/60 hover:text-foreground flex items-center gap-3 rounded-2xl px-3.5 py-2 text-sm"
                    >
                        <span className="bg-muted flex size-8 items-center justify-center rounded-full">
                            <Plus className="size-4" />
                        </span>
                        Create a token
                    </Link>
                </li>
            </ul>
        </>
    );
};

/**
 * The left column of a wide window: the wallet's four places, then what
 * the phone's first screen shows (the account, what waits, the tokens),
 * always there, with the token whose screen is open beside it marked.
 */
const Sidebar = ({
    user,
    wallet,
    status,
    header,
}: WalletContextValue & { header: boolean }) => {
    // The tokens, as the person arranged them, are the client plugin's
    // answer.
    const list = useTokenList(user);
    const open = useMatch("/token/:id")?.params.id;
    const home = useMatch("/") !== null;
    // On the Wallet place with nothing chosen, the first token is shown.
    const selected =
        open !== undefined
            ? Number(open)
            : home && list.data
              ? firstShown(list.data)?.token.id
              : undefined;
    return (
        <aside className="bg-card/40 border-r" data-testid="your-tokens">
            {/* Stays in view while a long history beside it scrolls. */}
            <div
                className={cn(
                    "sticky overflow-y-auto pt-3",
                    header
                        ? "top-14 max-h-[calc(100svh-3.5rem)]"
                        : "top-0 max-h-svh",
                )}
            >
                {/* Whether the wallet is live: the header says it where
                    there is one. */}
                {!header && (
                    <div className="flex items-center justify-between px-5 pb-2 pt-1">
                        <span className="text-muted-foreground text-xs font-semibold uppercase tracking-wider">
                            Wallet
                        </span>
                        <LiveIndicator status={status} />
                    </div>
                )}
                <SideNav />
                <div className="border-t pt-3">
                    <Summary wallet={wallet} user={user} />
                    <Banner wallet={wallet} user={user} />
                    <YourTokens
                        user={user}
                        list={list.data}
                        failed={list.isError}
                        selected={selected}
                        side
                    />
                    <Issued user={user} />
                </div>
            </div>
        </aside>
    );
};

/**
 * The shell of every page.
 *
 * THE PAGE FILLS ITS WINDOW (or its frame of the dock): it is not a
 * column in the middle. On a wide window: the side list down the left
 * (the wallet's four places, then the tokens), and whatever is open (a
 * token, a form, Activity, Issue, Settings) in all the width beside it;
 * what is read there keeps a readable line length, the page does not. On
 * a phone: one column, and the four places as a tab bar at the bottom.
 *
 * INSIDE THE DOCK IT DRAWS NO HEADER (Supervisor/DOCK-APPS.md, section 3:
 * the dock's bar is the only bar). At its own address the header stays:
 * the network, whether the wallet is live, the account. Whether the page
 * is the top of its tab is the browser's word (common-lib `ownsTab`).
 *
 * It holds the one live wallet and gives it to the pages; a page is
 * rendered only for a signed-in user whose wallet has arrived, so nothing
 * private is shown, or asked for, before that.
 */
export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    const { wallet: live, status, error, retry } = useLiveWallet(user);
    const desktop = useIsDesktop();
    const header = ownHeader(ownsTab());

    // The fuel the billing service holds for the user is its credit there
    // and what waits in the escrow the live wallet knows (lib/wallet.ts,
    // `withFuelCredit`).
    const fuel = useFuel(live ? user : undefined);
    const wallet = useMemo(
        () => (live ? withFuelCredit(live, fuel.data ?? undefined) : live),
        [live, fuel.data],
    );

    const value = useMemo(
        () => (user && wallet ? { user, wallet, status, fuel: fuel.data } : null),
        [user, wallet, status, fuel.data],
    );
    const waiting = value
        ? value.wallet.pending.filter((p) => p.debitor === value.user).length
        : 0;
    const tabs = value !== null && !desktop;

    return (
        <WalletContext.Provider value={value}>
            <div className="bg-background flex min-h-svh w-full flex-col">
                {header && (
                    <header className="bg-background sticky top-0 z-20 flex h-[calc(3rem+env(safe-area-inset-top))] shrink-0 items-center gap-3 border-b pl-[max(1.25rem,env(safe-area-inset-left))] pr-[max(1.25rem,env(safe-area-inset-right))] pt-[env(safe-area-inset-top)] lg:h-14">
                        <Link
                            to={siblingUrl()}
                            aria-label="Home"
                            // (Chrome the dock draws itself: hidden there.)
                            data-dock-hide=""
                            className="flex min-h-[44px] items-center opacity-80 hover:opacity-100"
                        >
                            <NetworkLogo />
                        </Link>
                        <span className="ml-auto">
                            {user && <LiveIndicator status={status} />}
                        </span>
                        <AccountMenu />
                    </header>
                )}
                {/* (The side list is part of <main>, as it always was:
                    it is the wallet's own content, the tokens.) */}
                <main
                    className={cn(
                        "relative flex min-w-0 flex-1 flex-col",
                        desktop &&
                            value &&
                            "grid grid-cols-[300px_minmax(0,1fr)]",
                        tabs &&
                            "pb-[calc(49px+env(safe-area-inset-bottom))] pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)]",
                        // (No bar above the page's first line.)
                        !header && !desktop && "pt-2",
                    )}
                >
                    {/* No header to say it in (the dock, a phone):
                        whether the wallet is live, at the top of the
                        page. */}
                    {!header && !desktop && user && (
                        <span className="absolute right-[max(1rem,env(safe-area-inset-right))] top-2.5 z-10">
                            <LiveIndicator status={status} />
                        </span>
                    )}
                    {isPending ? null : !user ? (
                        <SignInCard inDock={!header} />
                    ) : !value ? (
                        <div className="w-full max-w-3xl space-y-4 p-5">
                            <Skeleton className="h-24 w-full" />
                            <Skeleton className="h-48 w-full" />
                            {/* It could not be had (the wallet's plugin
                                did not start, or could not read it): why,
                                and the way to ask again. */}
                            {error !== undefined ? (
                                <div data-testid="wallet-failed">
                                    <p className="text-sm">
                                        Your wallet could not be loaded.
                                    </p>
                                    <p className="text-muted-foreground text-xs">
                                        {error}
                                    </p>
                                    <Button
                                        variant="outline"
                                        className="mt-3 rounded-xl"
                                        onClick={retry}
                                    >
                                        Try again
                                    </Button>
                                </div>
                            ) : (
                                status === "reconnecting" && (
                                    <p className="text-muted-foreground text-sm">
                                        Your wallet could not be loaded yet.
                                        Trying again.
                                    </p>
                                )
                            )}
                            {status === "not-live" && (
                                <p className="text-muted-foreground text-sm">
                                    The network is busy and your wallet could
                                    not be loaded yet. Trying again in about a
                                    minute.
                                </p>
                            )}
                        </div>
                    ) : (
                        <>
                            {desktop && <Sidebar {...value} header={header} />}
                            <div
                                className="flex min-w-0 flex-1 flex-col"
                                data-testid="page"
                            >
                                <Outlet />
                            </div>
                        </>
                    )}
                </main>
                {tabs && <TabBar waiting={waiting} />}
            </div>
        </WalletContext.Provider>
    );
};
