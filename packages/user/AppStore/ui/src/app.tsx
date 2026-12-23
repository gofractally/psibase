// The App Store: the front page (/) and an app's page (/app/<account>).
// EVERYTHING SHOWN IS A LIVE QUERY'S ANSWER (gofractally/psibase#2583): the
// page opens one prepared query of the client plugin for each view (the
// categories, the featured apps, the list, an app's page, its reviews) and
// draws the answers, which come again by themselves when what they show
// changes. It reads nothing with a call, listens to no event of the
// plugin's, and reads nothing on a clock. Add and Remove, and the account's
// review, are the plugin's commands: the page sends them and draws nothing
// from what they return but the sentence that says what was done.
import { ChevronLeft } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { ClientPluginState } from "@psibase/common-lib";

import { AppView, TermsView } from "@/components/app-view";
import { Front } from "@/components/front";

import { appQuery } from "@/generated/app.pql";
import { appsQuery } from "@/generated/apps.pql";
import { categoriesQuery } from "@/generated/categories.pql";
import { featuredQuery } from "@/generated/featured.pql";
import { reviewsQuery } from "@/generated/reviews.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { written } from "@/lib/live";
import { type AppPage, type Card, PAGE_SIZE, REVIEWS_PAGE, type Review, type StorePlugin } from "@/lib/plugin";
import { type Route, appAddress, pathOf, routeOf, why } from "@/lib/words";

import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";

/** How long the search box is left alone before the list is asked for what was typed (typing is not asking). */
const TYPED_MS = 200;

/**
 * Why a view could not be read, and the one thing to do about it: "Try
 * again" opens its query anew (the plugin then reads again what failed).
 * Nothing tries by itself.
 */
const Unread = ({ id, what, problem, onRetry }: { id: string; what: string; problem: string; onRetry: () => void }) => (
    <p role="alert" className="mx-auto flex w-full max-w-3xl flex-wrap items-center gap-3 px-4 py-8 text-sm" data-testid={id}>
        <span>
            {what} could not be read: {problem}
        </span>
        <Button variant="outline" size="sm" onClick={onRetry} data-testid="try-again">
            Try again
        </Button>
    </p>
);

export const App = ({ plugin }: { plugin: StorePlugin }) => {
    const { mutate: signIn } = useConnectAccount();
    const [status, setStatus] = useState<ClientPluginState>(() => plugin.state());
    const user = status.status === "starting" ? undefined : status.user;
    // (Whose answers the page shows. Until the plugin says who is signed in, a query is of what is anybody's to see:
    // it is opened all the same, so that a plugin that cannot be started says why.)
    const who = user === undefined ? null : user;

    const [route, setRoute] = useState<Route>(() => routeOf(window.location.pathname));
    const go = useCallback((to: Route) => {
        window.history.pushState(null, "", pathOf(to));
        setRoute(to);
        window.scrollTo(0, 0);
    }, []);

    const [category, setCategory] = useState("");
    const [search, setSearch] = useState("");
    /** What the list is asked for: the search box, once it was left alone for a moment. */
    const [typed, setTyped] = useState("");
    /** How many cards the list shows, and how many reviews: "Show more" asks for more of the same query. */
    const [cardsShown, setCardsShown] = useState(PAGE_SIZE);
    const [reviewsShown, setReviewsShown] = useState(REVIEWS_PAGE);
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        const off = [plugin.onState(setStatus), plugin.onSession(setStatus)];
        const back = () => setRoute(routeOf(window.location.pathname));
        window.addEventListener("popstate", back);
        return () => {
            off.forEach((stop) => stop());
            window.removeEventListener("popstate", back);
        };
    }, [plugin]);

    // (A timer that waits for the typing to stop. It asks nothing itself: the list's query is what `typed` says.)
    useEffect(() => {
        const wanted = search.trim();
        if (!wanted) return setTyped("");
        const timer = setTimeout(() => setTyped(wanted), TYPED_MS);
        return () => clearTimeout(timer);
    }, [search]);
    useEffect(() => setCardsShown(PAGE_SIZE), [category, typed]);

    const app = route.app;
    useEffect(() => setReviewsShown(REVIEWS_PAGE), [app]);

    // THE VIEWS, each a live query. The front page's three are open only while it is shown; an app's two while its
    // page is.
    const front = !app;
    const categories = useLiveQuery(plugin, "categories", categoriesQuery, front ? {} : undefined, null);
    const featured = useLiveQuery(plugin, "featured", featuredQuery, front ? {} : undefined, null);
    const list = useLiveQuery(plugin, "apps", appsQuery, front ? { first: cardsShown, category, search: typed } : undefined, null);
    const page = useLiveQuery(plugin, "app", appQuery, app ? { account: app } : undefined, who);
    const reviews = useLiveQuery(plugin, "reviews", reviewsQuery, app ? { app, first: reviewsShown } : undefined, null);

    const cards = list.data?.apps ? (written(list.data.apps.edges.map((edge) => edge.node)) as Card[]) : undefined;
    // (While another answer is on its way the cards shown stay, as they always did: more of the same list, or the
    // list of another category or of what was typed, is another query, and its answer replaces them when it comes.)
    const [lastCards, setLastCards] = useState<{ cards: Card[]; more: boolean } | undefined>(undefined);
    useEffect(() => {
        if (cards) setLastCards({ cards, more: !!list.data?.apps?.hasNextPage });
        // (`list.data` is a new object only when an answer came.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [list.data]);
    const shownCards = cards ?? lastCards?.cards;
    const moreCards = cards ? !!list.data?.apps?.hasNextPage : !!lastCards?.more;

    const read = page.data;
    /** undefined: not answered yet; null: the app is not in the store. */
    const shownPage: AppPage | null | undefined = read === undefined || (read.app === null && page.error) ? undefined : read.app === null ? null : (written(read.app) as AppPage);
    // AN APP THE STORE DOES NOT LIST HAS NO PAGE TO SHOW (gofractally/psibase#3172). Once the store has ANSWERED that
    // it lists no such app (a read that failed is not that answer: it stays where it is, with its reason), the front
    // page is shown in its place, with one line that names the account asked for. That step of the tab's history is
    // REPLACED: Back does not come to it again, and the dock, which opens the store where it was, is told the front
    // page. The line goes when the person opens an app's page (taken back as that page is first drawn, so it is
    // never seen over it).
    const notListed = shownPage === null;
    const [unlisted, setUnlisted] = useState<string>();
    if (app && !notListed && unlisted) setUnlisted(undefined);
    useEffect(() => {
        if (!app || !notListed) return;
        window.history.replaceState(null, "", pathOf({ app: null }));
        setRoute({ app: null });
        setUnlisted(app);
    }, [app, notListed]);
    const reviewList = reviews.data?.reviews ? (written(reviews.data.reviews.reviews) as Review[]) : undefined;
    const [lastReviews, setLastReviews] = useState<{ of: string; list: Review[]; more: boolean } | undefined>(undefined);
    useEffect(() => {
        if (reviewList && app) setLastReviews({ of: app, list: reviewList, more: !!reviews.data?.reviews?.hasNextPage });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [reviews.data, app]);
    const shownReviews = reviewList ?? (lastReviews?.of === app ? lastReviews.list : undefined);
    const moreReviews = reviewList ? !!reviews.data?.reviews?.hasNextPage : lastReviews?.of === app && lastReviews.more;

    /** A command about the account's own review: says what happened, and whether it was done. */
    const reviewing = (what: Promise<string>) =>
        what.then(
            (said) => {
                toast.success(said);
                return true;
            },
            (error) => {
                toast.error(why(error));
                return false;
            },
        );

    const change = (method: "add" | "remove") => {
        if (!app) return;
        setBusy(true);
        plugin
            .call(method, { account: app })
            .then(
                (said) => toast.success(said),
                (error) => toast.error(why(error)),
            )
            .finally(() => setBusy(false));
    };

    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            {/* The dock draws the one bar: inside it this page has no strip of its own (Supervisor/DOCK-APPS.md). */}
            <header className="flex h-14 shrink-0 items-center gap-3 border-b px-4" data-dock-hide="">
                <h1 className="text-base font-semibold">
                    <button type="button" onClick={() => go({ app: null })} data-testid="home">
                        App Store
                    </button>
                </h1>
                <span className="ml-auto" />
                {user ? (
                    <span className="flex items-center gap-3">
                        <span className="text-muted-foreground text-sm" data-testid="whoami">
                            {user}
                        </span>
                        <AccountMenu />
                    </span>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in">
                        Sign in
                    </Button>
                ) : null}
            </header>
            <main className="flex min-h-0 flex-1 flex-col">
                {unlisted ? (
                    <p role="status" className="mx-auto w-full max-w-5xl px-4 pt-4 text-sm sm:px-6" data-testid="not-in-store">
                        {unlisted} is not in the store.
                    </p>
                ) : null}
                {app ? (
                    <>
                        <div className="mx-auto w-full max-w-3xl px-4 pt-4">
                            <button
                                type="button"
                                className="text-muted-foreground hover:text-foreground inline-flex items-center gap-1 text-sm"
                                onClick={() => go(route.terms ? { app } : { app: null })}
                                data-testid="back"
                            >
                                <ChevronLeft aria-hidden className="size-4" /> {route.terms ? (shownPage?.card.name ?? "The app") : "All apps"}
                            </button>
                        </div>
                        {page.error && !shownPage ? (
                            <Unread id="page-error" what="This app" problem={page.error} onRetry={page.retry} />
                        ) : !shownPage ? (
                            <p role="status" className="text-muted-foreground mx-auto w-full max-w-3xl px-4 py-8 text-sm">
                                Reading…
                            </p>
                        ) : route.terms ? (
                            <TermsView page={shownPage} />
                        ) : (
                            <AppView
                                page={shownPage}
                                address={appAddress(app, window.location)}
                                user={user}
                                busy={busy}
                                onAdd={() => change("add")}
                                onRemove={() => change("remove")}
                                onSignIn={() => signIn()}
                                onTerms={() => go({ app, terms: true })}
                                reviews={{
                                    list: shownReviews,
                                    more: !!moreReviews,
                                    onMore: () => setReviewsShown((shown) => shown + REVIEWS_PAGE),
                                    onPost: (stars, text) => reviewing(plugin.call("review", { account: app, stars, text })),
                                    onRemove: () => reviewing(plugin.call("remove_review", { account: app })),
                                }}
                            />
                        )}
                    </>
                ) : (
                    <Front
                        featured={featured.data?.featured ? (written(featured.data.featured) as Card[]) : []}
                        categories={categories.data?.categories ?? []}
                        category={category}
                        search={search}
                        cards={shownCards}
                        more={!!moreCards}
                        error={cards ? "" : (list.error ?? "")}
                        onRetry={list.retry}
                        onCategory={setCategory}
                        onSearch={setSearch}
                        onMore={() => setCardsShown((shown) => shown + PAGE_SIZE)}
                        onOpen={(account) => go({ app: account })}
                    />
                )}
            </main>
        </div>
    );
};
