import { Coins, List, Plus, Settings, Wallet } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link, NavLink, Outlet, useLocation, useMatch } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { LiveIndicator } from "@/components/live-indicator";
import { SignInCard } from "@/components/sign-in-card";
import { TokenIcon } from "@/components/token-icon";
import { Banner, Summary, TokenList, tokenRows } from "@/components/token-list";

import { useIsDesktop } from "@/hooks/use-is-desktop";
import { useLiveWallet } from "@/hooks/use-live-wallet";
import { useOwnedTokens } from "@/hooks/use-tokens";
import { WalletContext, type WalletContextValue } from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { tokenName } from "@/lib/wallet";

import { AccountMenu } from "@shared/components/account-menu";
import { NetworkLogo } from "@shared/components/network-logo";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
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

/** The four places of the wallet, along the bottom of a phone. */
const TabBar = ({ waiting }: { waiting: number }) => {
    const isHere = useIsHere();
    return (
        <nav
            aria-label="Wallet"
            data-testid="tabbar"
            className="bg-card/95 sticky bottom-0 z-10 flex h-16 shrink-0 items-center justify-around border-t backdrop-blur"
        >
            {PLACES.map(({ to, label, Icon }) => (
                <NavLink
                    key={to}
                    to={to}
                    end={to === "/"}
                    className={() =>
                        cn(
                            "relative flex w-20 flex-col items-center gap-0.5 text-[11px]",
                            isHere(to)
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
};

/** The same four places, along the top of a wide window. */
const TopNav = () => {
    const isHere = useIsHere();
    return (
        <nav
            aria-label="Wallet"
            data-testid="tabbar"
            className="flex items-center gap-1"
        >
            {PLACES.map(({ to, label, Icon }) => (
                <NavLink
                    key={to}
                    to={to}
                    end={to === "/"}
                    className={() =>
                        cn(
                            "flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-sm",
                            isHere(to)
                                ? "bg-muted text-foreground font-semibold"
                                : "text-muted-foreground hover:text-foreground",
                        )
                    }
                >
                    <Icon className="size-4" />
                    {label}
                </NavLink>
            ))}
        </nav>
    );
};

/** True once the browser has painted what this component was rendered with. */
const useAfterPaint = () => {
    const [painted, setPainted] = useState(false);
    useEffect(() => {
        // The first frame after a render is the one that paints it; the
        // second comes when that paint is done.
        let second = 0;
        const first = requestAnimationFrame(() => {
            second = requestAnimationFrame(() => setPainted(true));
        });
        return () => {
            cancelAnimationFrame(first);
            cancelAnimationFrame(second);
        };
    }, []);
    return painted;
};

/**
 * Under the user's tokens, the tokens they issue: each with how much of it
 * is out, and the way to make another. They lead to Issue, where a token
 * is minted and looked after.
 */
const Issued = ({ user }: { user: string }) => {
    // This list is asked for only once the wallet beside it has been
    // PAINTED. It mounts in the same render as the first balances, and a
    // question to the plugin holds the browser's thread, which this page
    // shares with the supervisor's frame, for as long as the node takes to
    // answer: asked at once, it sometimes began a few milliseconds before
    // that first paint and held it back by the whole round trip (about
    // 300 ms at 150 ms a request; seen as two speeds of cold load).
    const painted = useAfterPaint();
    const owned = useOwnedTokens(user, painted);
    return (
        <>
            <h3 className="text-muted-foreground mx-5 mb-1 mt-2 text-xs font-semibold uppercase tracking-wider">
                Tokens you issue
                {/* The first hundred are read: with more, no number. */}
                {owned.data?.more && " (100+)"}
            </h3>
            <ul className="px-1.5 pb-4" data-testid="issued-tokens">
                {(owned.data?.tokens ?? []).map(({ token }) => (
                    <li key={token.id}>
                        <Link
                            to="/issuer"
                            data-testid="issued-row"
                            data-token={token.id}
                            className="hover:bg-muted/60 flex items-center gap-3 rounded-2xl px-3.5 py-2"
                        >
                            <TokenIcon
                                tokenId={token.id}
                                iconHash={token.iconHash}
                                className="size-8 text-xs"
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
 * The left column of a wide window: what the phone's first screen shows
 * (the account, what waits, the tokens), always there, with the token
 * whose screen is open beside it marked.
 */
const Sidebar = ({ user, wallet }: WalletContextValue) => {
    const rows = tokenRows(wallet, user);
    const open = useMatch("/token/:id")?.params.id;
    const home = useMatch("/") !== null;
    // On the Wallet place with nothing chosen, the first token is shown.
    const selected =
        open !== undefined ? Number(open) : home ? rows[0]?.tokenId : undefined;
    return (
        <aside
            className="bg-card/40 w-80 shrink-0 border-r"
            data-testid="your-tokens"
        >
            {/* Stays in view while a long history beside it scrolls. */}
            <div className="sticky top-0 max-h-svh overflow-y-auto pt-3">
                <Summary wallet={wallet} user={user} rows={rows} />
                <Banner wallet={wallet} user={user} />
                <h3 className="text-muted-foreground mx-5 mb-1 mt-2 text-xs font-semibold uppercase tracking-wider">
                    Your tokens
                </h3>
                <div className="px-1.5 pb-2">
                    <TokenList
                        wallet={wallet}
                        user={user}
                        rows={rows}
                        selected={selected}
                        brief
                    />
                </div>
                <Issued user={user} />
            </div>
        </aside>
    );
};

/**
 * The shell of every page.
 *
 * On a phone: one column, with the account and whether the wallet is live
 * along the top and the wallet's four places along the bottom. On a wide
 * window: the four places along the top, the token list down the left,
 * and whatever is open (a token, a form, Activity, Issue, Settings)
 * beside it. One page that adapts; the screens are the same.
 *
 * It holds the one live wallet and gives it to the pages; a page is
 * rendered only for a signed-in user whose wallet has arrived, so nothing
 * private is shown, or asked for, before that.
 */
export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    const { wallet, status } = useLiveWallet(user);
    const desktop = useIsDesktop();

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
                <div
                    className={cn(
                        "flex min-h-svh w-full flex-col sm:border-x",
                        desktop ? "max-w-6xl" : "max-w-xl",
                    )}
                >
                    <header
                        className={cn(
                            "flex shrink-0 items-center gap-3 px-5",
                            desktop ? "h-14 border-b" : "h-12",
                        )}
                    >
                        <Link
                            to={siblingUrl()}
                            aria-label="Home"
                            className="flex items-center opacity-80 hover:opacity-100"
                        >
                            <NetworkLogo />
                        </Link>
                        {desktop && value && <TopNav />}
                        <span className="ml-auto">
                            {user && <LiveIndicator status={status} />}
                        </span>
                        <AccountMenu />
                    </header>
                    <main
                        className={cn(
                            "flex flex-1",
                            desktop && value ? "flex-row" : "flex-col",
                        )}
                    >
                        {isPending ? null : !user ? (
                            <SignInCard />
                        ) : !value ? (
                            <div className="w-full space-y-4 p-5">
                                <Skeleton className="h-24 w-full" />
                                <Skeleton className="h-48 w-full" />
                                {status === "reconnecting" && (
                                    <p className="text-muted-foreground text-sm">
                                        Your wallet could not be loaded yet.
                                        Trying again.
                                    </p>
                                )}
                                {status === "not-live" && (
                                    <p className="text-muted-foreground text-sm">
                                        The network is busy and your wallet
                                        could not be loaded yet. Trying again in
                                        about a minute.
                                    </p>
                                )}
                            </div>
                        ) : (
                            <>
                                {desktop && <Sidebar {...value} />}
                                <div className="flex min-w-0 flex-1 flex-col">
                                    <Outlet />
                                </div>
                            </>
                        )}
                    </main>
                    {value && !desktop && <TabBar waiting={waiting} />}
                </div>
            </div>
        </WalletContext.Provider>
    );
};
