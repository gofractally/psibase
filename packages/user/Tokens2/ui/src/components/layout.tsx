import { useQueryClient } from "@tanstack/react-query";
import { Coins, List, Plus, Settings, Wallet } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link, NavLink, Outlet, useLocation, useMatch } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { LiveIndicator } from "@/components/live-indicator";
import {
    NOT_SIGNED_IN,
    NotConfirmed,
    SignInCard,
} from "@/components/sign-in-card";
import { TokenIcon } from "@/components/token-icon";
import {
    Banner,
    Summary,
    TokenList,
    tokenRows,
    waitingTokens,
} from "@/components/token-list";

import { useIsDesktop } from "@/hooks/use-is-desktop";
import { useOwnedTokens } from "@/hooks/use-tokens";
import {
    WalletContext,
    type WalletContextValue,
    useWalletStore,
    walletStore,
} from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { tokenName } from "@/lib/wallet";

import { AccountMenu } from "@shared/components/account-menu";
import { NetworkLogo } from "@shared/components/network-logo";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import SharedQueryKey from "@shared/lib/query-keys";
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
const TabBar = ({ waiting }: { waiting: string }) => {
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
                    {to === "/" && waiting && (
                        <span
                            aria-hidden
                            title={waiting}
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

/**
 * Under the user's tokens, the tokens they issue: each with how much of it
 * is out, and the way to make another. They lead to Issue, where a token
 * is minted and looked after.
 */
const Issued = ({ user }: { user: string }) => {
    const owned = useOwnedTokens(user);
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
const Sidebar = ({ user, view, home }: WalletContextValue) => {
    const rows = tokenRows(view.accounts);
    const open = useMatch("/token/:id")?.params.id;
    const atHome = useMatch("/") !== null;
    // On the Wallet place with nothing chosen, the first token is shown.
    const selected =
        open !== undefined
            ? Number(open)
            : atHome
              ? rows[0]?.balance.token.id
              : undefined;
    return (
        <aside
            className="bg-card/40 w-80 shrink-0 border-r"
            data-testid="your-tokens"
        >
            {/* Stays in view while a long history beside it scrolls. */}
            <div className="sticky top-0 max-h-svh overflow-y-auto pt-3">
                <Summary home={home} />
                <Banner home={home} />
                <h3 className="text-muted-foreground mx-5 mb-1 mt-2 text-xs font-semibold uppercase tracking-wider">
                    Your tokens
                </h3>
                <div className="px-1.5 pb-2">
                    <TokenList
                        home={home}
                        rows={rows}
                        waiting={waitingTokens(view.waiting)}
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
 * Whether the account the legacy side says is signed in (`user`) and the
 * account the wallet's plugin answers for (`shown`: `undefined` while it
 * has not said; empty: nobody) are known to DIFFER. Nobody signed in
 * differs from nothing: the plugin is not asked for a visitor.
 */
export const differ = (
    user: string | null | undefined,
    shown: string | undefined,
) => !!user && shown !== undefined && shown !== user;

/**
 * What the page's main part is, from who is signed in on each side.
 * `answered`: BOTH sides were asked again about this very difference and
 * both have answered (the legacy side who is signed in; the store whose
 * wallet the plugin answers for, in the session that is current then).
 * `asking`: the legacy side is being asked who is signed in right now.
 * `ready`: the wallet of `user` has arrived.
 * - `unknown`: who is signed in is not known yet; nothing is drawn.
 * - `visitor`: nobody; the sign-in card.
 * - `unconfirmed`: the two differ, both were asked again and have
 *   answered, and neither is being asked: said in words, with the way
 *   out. NEVER while either side is still being asked (an account that
 *   was just switched is such a moment, and the words must not flash):
 *   the store's side is pending while `shown` is `undefined` (a session
 *   ended and the new one has not answered) and until `answered`; the
 *   legacy side while `asking` and until `answered`.
 * - `waiting`: the wallet is on its way, or one of the two is being
 *   asked: the skeleton.
 * - `wallet`: the pages.
 */
export const standing = (is: {
    pending: boolean;
    user: string | null | undefined;
    shown: string | undefined;
    answered: boolean;
    asking: boolean;
    ready: boolean;
}) =>
    is.pending
        ? "unknown"
        : !is.user
          ? "visitor"
          : differ(is.user, is.shown) && is.answered && !is.asking
            ? "unconfirmed"
            : is.ready && !differ(is.user, is.shown)
              ? "wallet"
              : "waiting";

/**
 * Asks both sides again who the page is open as: the legacy side who is
 * signed in, and the store whose wallet the plugin answers for. Resolves
 * when BOTH have answered (a failure is an answer).
 */
export const askBothAgain = (
    legacy: () => Promise<unknown>,
    store: { asked: () => Promise<void> },
): Promise<void> =>
    Promise.allSettled([legacy(), store.asked()]).then(() => undefined);

/**
 * The shell of every page.
 *
 * On a phone: one column, with the account and whether the wallet is live
 * along the top and the wallet's four places along the bottom. On a wide
 * window: the four places along the top, the token list down the left,
 * and whatever is open (a token, a form, Activity, Issue, Settings)
 * beside it. One page that adapts; the screens are the same.
 *
 * It gives the pages the wallet the store keeps (the client plugin's
 * rows); a page is rendered only for a signed-in user whose wallet has
 * arrived, so nothing private is shown, or asked for, before that.
 *
 * WHO is signed in is asked of the legacy supervisor, as the account menu
 * does; the wallet shown is the plugin's, of the account its host runs
 * as. Only a wallet of that same account is shown. When the two differ
 * (an account was switched in another tab) the host starts the plugin
 * for the new account and the store reads again, and BOTH are asked once
 * more; if they still differ after both answers, the page says so in
 * words and offers to sign in again, until they agree. While either is
 * still being asked the page waits (the skeleton), and says nothing.
 *
 * For NOBODY the store is not started at all: a visitor's page loads no
 * client plugin and attaches to no host.
 */
export const Layout = () => {
    const { data: user, isPending, isFetching } = useCurrentUser();
    // The store, and with it the wallet's client plugin, only for
    // somebody: a visitor's page attaches to no host.
    const { home, liveness, view } = useWalletStore(!!user);
    const desktop = useIsDesktop();
    const queryClient = useQueryClient();

    // The two views of who is signed in differ: BOTH sides are asked
    // again, ONCE for each such pair. `asked`: the pair those two answers
    // were for. If they still differ then, and neither is being asked,
    // the page says so (`NotConfirmed`); until then it waits.
    const shown = home?.user;
    const differs = !isPending && differ(user, shown);
    const pair = `${user ?? ""}\n${shown ?? ""}`;
    const [asked, setAsked] = useState<string | null>(null);
    useEffect(() => {
        if (!differs) return;
        let current = true;
        void askBothAgain(
            () =>
                queryClient.invalidateQueries({
                    queryKey: SharedQueryKey.currentUser(),
                }),
            // (There is somebody signed in, so the store is made.)
            walletStore(),
        ).then(() => {
            if (current) setAsked(pair);
        });
        return () => {
            current = false;
        };
    }, [differs, pair, queryClient]);

    const value = useMemo(
        () =>
            user && home && view && view.user === user
                ? { user, view, home, wallet: view.forms }
                : null,
        [user, home, view],
    );
    const place = standing({
        pending: isPending,
        user,
        shown,
        answered: asked === pair,
        asking: isFetching,
        ready: value !== null,
    });
    // The mark on the Wallet place: something waits for the user.
    const waiting = value?.home.banner ? value.home.waiting : "";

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
                            {user && <LiveIndicator liveness={liveness} />}
                        </span>
                        <AccountMenu />
                    </header>
                    <main
                        className={cn(
                            "flex flex-1",
                            desktop && value ? "flex-row" : "flex-col",
                        )}
                    >
                        {place === "unknown" ? null : place === "visitor" ? (
                            <SignInCard said={NOT_SIGNED_IN} />
                        ) : place === "unconfirmed" ? (
                            <NotConfirmed user={user!} />
                        ) : !value ? (
                            <div className="w-full space-y-4 p-5">
                                <Skeleton className="h-24 w-full" />
                                <Skeleton className="h-48 w-full" />
                                {(liveness?.state === "failed" ||
                                    liveness?.state === "ended") && (
                                    <p className="text-muted-foreground text-sm">
                                        {liveness.title}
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
