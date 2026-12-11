// The App Store: the front page (/) and an app's page (/app/<account>).
// Everything shown is the client plugin's answer; Add and Remove are its
// two commands, and the page reads the app again when the plugin says it
// changed.
import { ChevronLeft } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { ClientPluginState } from "@psibase/common-lib";

import { AppView, TermsView } from "@/components/app-view";
import { Front } from "@/components/front";

import { type AppPage, type Card, type Review, type StorePlugin, firstPage, reviewsPage } from "@/lib/plugin";
import { type Route, appAddress, pathOf, routeOf, why } from "@/lib/words";

import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";

export const App = ({ plugin }: { plugin: StorePlugin }) => {
    const { mutate: signIn } = useConnectAccount();
    const [status, setStatus] = useState<ClientPluginState>(() => plugin.state());
    const user = status.status === "starting" ? undefined : status.user;
    const ready = status.status !== "starting";

    const [route, setRoute] = useState<Route>(() => routeOf(window.location.pathname));
    const go = useCallback((to: Route) => {
        window.history.pushState(null, "", pathOf(to));
        setRoute(to);
        window.scrollTo(0, 0);
    }, []);

    const [categories, setCategories] = useState<string[]>([]);
    const [featured, setFeatured] = useState<Card[]>([]);
    const [category, setCategory] = useState("");
    const [search, setSearch] = useState("");
    const [cards, setCards] = useState<Card[] | undefined>(undefined);
    const [next, setNext] = useState<string | null>(null);
    const [listError, setListError] = useState("");
    const [page, setPage] = useState<AppPage | null | undefined>(undefined);
    const [pageError, setPageError] = useState("");
    const [busy, setBusy] = useState(false);
    const [reviews, setReviews] = useState<Review[] | undefined>(undefined);
    const [moreReviews, setMoreReviews] = useState<string | null>(null);
    // Only the newest question's answer is shown.
    const asked = useRef(0);

    useEffect(() => {
        const off = [plugin.onState(setStatus), plugin.onSession(setStatus)];
        const back = () => setRoute(routeOf(window.location.pathname));
        window.addEventListener("popstate", back);
        return () => {
            off.forEach((stop) => stop());
            window.removeEventListener("popstate", back);
        };
    }, [plugin]);

    useEffect(() => {
        if (!ready) return;
        plugin.call("categories", {}).then(setCategories, () => setCategories([]));
        plugin.call("featured", {}).then(setFeatured, () => setFeatured([]));
    }, [plugin, ready]);

    // The front page's list: read again when the category or the search changes.
    useEffect(() => {
        if (!ready || route.app) return;
        const mine = ++asked.current;
        const timer = setTimeout(
            () => {
                plugin.call("apps", { category, search: search.trim(), page: firstPage() }).then(
                    (got) => {
                        if (mine !== asked.current) return;
                        setCards(got.edges.map((edge) => edge.node));
                        setNext(got.pageInfo.hasNextPage ? (got.pageInfo.endCursor ?? null) : null);
                        setListError("");
                    },
                    (error) => mine === asked.current && setListError(why(error)),
                );
            },
            search ? 200 : 0,
        );
        return () => clearTimeout(timer);
    }, [plugin, ready, route.app, category, search, user]);

    const more = () => {
        if (!next) return;
        const mine = asked.current;
        plugin.call("apps", { category, search: search.trim(), page: firstPage(next) }).then(
            (got) => {
                if (mine !== asked.current) return;
                setCards((was) => [...(was ?? []), ...got.edges.map((edge) => edge.node)]);
                setNext(got.pageInfo.hasNextPage ? (got.pageInfo.endCursor ?? null) : null);
            },
            (error) => toast.error(why(error)),
        );
    };

    // An app's page.
    const app = route.app;
    const readApp = useCallback(
        (account: string) =>
            plugin.call("app", { account }).then(
                (got) => {
                    setPage(got);
                    setPageError("");
                },
                (error) => setPageError(why(error)),
            ),
        [plugin],
    );
    // Its reviews, newest first: the first page, read again when the plugin says the app changed.
    const readReviews = useCallback(
        (account: string) =>
            plugin.call("reviews", { account, page: reviewsPage() }).then(
                (got) => {
                    setReviews(got.edges.map((edge) => edge.node));
                    setMoreReviews(got.pageInfo.hasNextPage ? (got.pageInfo.endCursor ?? null) : null);
                },
                () => setReviews([]),
            ),
        [plugin],
    );
    useEffect(() => {
        setPage(undefined);
        setPageError("");
        setReviews(undefined);
        setMoreReviews(null);
        if (!ready || !app) return;
        void readApp(app);
        void readReviews(app);
        return plugin.on("changed", (event) => {
            if (event.account !== app) return;
            void readApp(app);
            void readReviews(app);
        });
    }, [plugin, ready, app, user, readApp, readReviews]);

    const showMoreReviews = () => {
        if (!app || !moreReviews) return;
        plugin.call("reviews", { account: app, page: reviewsPage(moreReviews) }).then(
            (got) => {
                setReviews((was) => [...(was ?? []), ...got.edges.map((edge) => edge.node)]);
                setMoreReviews(got.pageInfo.hasNextPage ? (got.pageInfo.endCursor ?? null) : null);
            },
            // (A review the list ended on was changed meanwhile: the list is read from its start.)
            () => void readReviews(app),
        );
    };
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
                {app ? (
                    <>
                        <div className="mx-auto w-full max-w-3xl px-4 pt-4">
                            <button
                                type="button"
                                className="text-muted-foreground hover:text-foreground inline-flex items-center gap-1 text-sm"
                                onClick={() => go(route.terms ? { app } : { app: null })}
                                data-testid="back"
                            >
                                <ChevronLeft aria-hidden className="size-4" /> {route.terms ? (page?.card.name ?? "The app") : "All apps"}
                            </button>
                        </div>
                        {pageError ? (
                            <p role="alert" className="mx-auto w-full max-w-3xl px-4 py-8 text-sm" data-testid="page-error">
                                This app could not be read: {pageError}
                            </p>
                        ) : page === undefined ? (
                            <p role="status" className="text-muted-foreground mx-auto w-full max-w-3xl px-4 py-8 text-sm">
                                Reading…
                            </p>
                        ) : page === null ? (
                            <p className="mx-auto w-full max-w-3xl px-4 py-8 text-sm" data-testid="not-in-store">
                                This app is not in the store. An app is listed while it has a site deployed.
                            </p>
                        ) : route.terms ? (
                            <TermsView page={page} />
                        ) : (
                            <AppView
                                page={page}
                                address={appAddress(app, window.location)}
                                user={user}
                                busy={busy}
                                onAdd={() => change("add")}
                                onRemove={() => change("remove")}
                                onSignIn={() => signIn()}
                                onTerms={() => go({ app, terms: true })}
                                reviews={{
                                    list: reviews,
                                    more: !!moreReviews,
                                    onMore: showMoreReviews,
                                    onPost: (stars, text) => reviewing(plugin.call("review", { account: app, stars, text })),
                                    onRemove: () => reviewing(plugin.call("remove_review", { account: app })),
                                }}
                            />
                        )}
                    </>
                ) : (
                    <Front
                        featured={featured}
                        categories={categories}
                        category={category}
                        search={search}
                        cards={ready ? cards : undefined}
                        more={!!next}
                        error={listError}
                        onCategory={setCategory}
                        onSearch={setSearch}
                        onMore={more}
                        onOpen={(account) => go({ app: account })}
                    />
                )}
            </main>
        </div>
    );
};
