// An app's page in the store: everything about the app, and Add app.
import { Check, ExternalLink, Info } from "lucide-react";
import { useState } from "react";

import type { AppPage } from "@/lib/plugin";

import { addedSays, categoryName, dateOf, hostOf, pathOf } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";

import { AccountName } from "./account-name";
import { CardRating } from "./app-card";
import { AppIcon, ControlMark } from "./app-icon";
import { Developer } from "./developer";
import { Markdown } from "./markdown";
import { Ratings, type ReviewsProps } from "./reviews";

export type AppViewProps = {
    page: AppPage;
    /** Where the app opens. */
    address: string;
    /** undefined: not known yet; "": nobody is signed in. */
    user: string | undefined;
    busy: boolean;
    onAdd: () => void;
    onRemove: () => void;
    onSignIn: () => void;
    /** Opens the app's terms of service, in the store. */
    onTerms: () => void;
    /** The app's reviews, and the account's own. */
    reviews: ReviewsProps;
};

const Section = ({ title, children }: { title: string; children: React.ReactNode }) => (
    <section className="border-t py-6">
        <h2 className="mb-3 text-lg font-semibold">{title}</h2>
        {children}
    </section>
);

const OutsideLink = ({ label, href }: { label: string; href: string }) => (
    <li>
        <a href={href} target="_blank" rel="noopener noreferrer nofollow" className="text-primary inline-flex items-center gap-1 underline underline-offset-2">
            {label} <ExternalLink aria-hidden className="size-3.5" />
        </a>
        <span className="text-muted-foreground ml-2 text-sm">{hostOf(href)}</span>
    </li>
);

export const AppView = ({ page, address, user, busy, onAdd, onRemove, onSignIn, onTerms, reviews }: AppViewProps) => {
    const { card } = page;
    const [explore, setExplore] = useState("");
    const developer = explore === card.account;
    const [told, setTold] = useState(false);
    return (
        <article className="mx-auto w-full max-w-3xl px-4 pb-20 sm:px-6" data-testid="app-page" data-app={card.account}>
            <header className="flex flex-col gap-5 py-8 sm:flex-row sm:items-center">
                <AppIcon name={card.name} icon={card.icon} size="page" />
                <div className="min-w-0 flex-1">
                    <h1 className="text-3xl leading-tight font-semibold tracking-tight">{card.name}</h1>
                    {card.line && <p className="text-muted-foreground mt-1">{card.line}</p>}
                    <p className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
                        <span className="text-muted-foreground">by</span>
                        {page.developer_name && <span data-testid="developer-name">{page.developer_name}</span>}
                        <AccountName account={card.account} />
                        {card.control && (
                            <span className="inline-flex items-center gap-1">
                                <ControlMark control={card.control} className="size-4" />
                                <button
                                    type="button"
                                    className="text-muted-foreground hover:text-foreground -m-3 rounded-full p-3"
                                    aria-expanded={told}
                                    aria-label="How this app is controlled"
                                    onClick={() => setTold((was) => !was)}
                                    data-testid="control-info"
                                >
                                    <Info aria-hidden className="size-4" />
                                </button>
                            </span>
                        )}
                    </p>
                    {told && (
                        <p className="text-muted-foreground mt-2 text-sm" role="note" data-testid="control-says">
                            {page.control_says}
                        </p>
                    )}
                </div>
                <div className="flex shrink-0 flex-col items-stretch gap-2 sm:items-end" data-testid="app-actions">
                    {page.mine ? (
                        <>
                            <span className="inline-flex items-center gap-1 text-sm font-medium" data-testid="in-dock">
                                In your dock <Check aria-hidden className="size-4" />
                            </span>
                            <span className="flex gap-2">
                                {/* A PLAIN LINK, in the same place: in the dock the library hands it to the dock, which shows
                                    the app in its frame (DOCK-APPS.md, 4). Never `target="_blank"`: that asks for a window
                                    of its own, which an installed dock can only give by handing the person to the browser. */}
                                <Button asChild className="h-11 rounded-full px-6">
                                    <a href={address} data-testid="open-app">
                                        Open
                                    </a>
                                </Button>
                                <Button variant="outline" className="h-11 rounded-full px-6" disabled={busy} onClick={onRemove} data-testid="remove-app">
                                    Remove
                                </Button>
                            </span>
                        </>
                    ) : user === "" ? (
                        <Button className="h-11 rounded-full px-7" onClick={onSignIn} data-testid="sign-in-to-add">
                            Sign in to add
                        </Button>
                    ) : (
                        <Button className="h-11 rounded-full px-7 text-base" disabled={busy || user === undefined} onClick={onAdd} data-testid="add-app">
                            {busy ? "Adding…" : "Add app"}
                        </Button>
                    )}
                </div>
            </header>

            <dl className="text-muted-foreground flex flex-wrap gap-x-8 gap-y-2 border-t py-4 text-sm">
                <div>
                    <dt className="sr-only">Category</dt>
                    <dd>{categoryName(card.category)}</dd>
                </div>
                <div data-testid="page-added">
                    <dt className="sr-only">Added</dt>
                    <dd>{addedSays(card.added, card.pre_added)}</dd>
                </div>
                {Number(card.reviews) > 0 && (
                    <div data-testid="page-rating">
                        <dt className="sr-only">Rating</dt>
                        <dd className="text-foreground/80">
                            <CardRating card={card} />
                        </dd>
                    </div>
                )}
                <div className="flex gap-1">
                    <dt>Published</dt>
                    <dd>{dateOf(card.published)}</dd>
                </div>
                <div className="flex gap-1">
                    <dt>Updated</dt>
                    <dd>{dateOf(card.updated)}</dd>
                </div>
            </dl>

            <div className="mb-4 flex gap-5 border-b" role="tablist" aria-label="App information">
                {["Overview", "Developer"].map((name, index) => (
                    <button
                        key={name}
                        type="button"
                        role="tab"
                        id={"app-tab-" + index}
                        aria-controls="app-information"
                        aria-selected={index === Number(developer)}
                        tabIndex={index === Number(developer) ? 0 : -1}
                        className="text-muted-foreground aria-selected:text-foreground aria-selected:border-primary min-h-11 border-b-2 border-transparent px-1 text-sm font-semibold"
                        onClick={() => setExplore(index ? card.account : "")}
                        onKeyDown={(event) => {
                            if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
                            event.preventDefault();
                            const next = event.key === "Home" ? 0 : event.key === "End" ? 1 : 1 - index;
                            setExplore(next ? card.account : "");
                            document.getElementById("app-tab-" + next)?.focus();
                        }}
                    >
                        {name}
                    </button>
                ))}
            </div>
            <div role="tabpanel" id="app-information" aria-labelledby={"app-tab-" + Number(developer)}>
            {developer ? <Developer key={[card.account, card.updated, card.icon, card.banner].join("/")} page={page} /> : <>
            {page.shots.length > 0 && (
                <div className="-mx-4 flex snap-x snap-mandatory gap-4 overflow-x-auto px-4 pb-6" data-testid="shots">
                    {page.shots.map((shot, i) => (
                        <figure key={shot} className="bg-muted shrink-0 snap-start overflow-hidden rounded-2xl border shadow-sm">
                            <img src={shot} alt={`Screenshot ${i + 1} of ${card.name}`} loading="lazy" decoding="async" className="block h-80 w-auto" />
                        </figure>
                    ))}
                </div>
            )}

            {page.about.trim() && (
                <Section title="About">
                    <Markdown text={page.about} />
                </Section>
            )}

            <Ratings page={page} user={user} reviews={reviews} />

            {page.works_with.length > 0 && (
                <Section title="Works with">
                    <ul className="space-y-2 text-sm" data-testid="works-with">
                        {page.works_with.map((other) => (
                            <li key={other.account}>
                                <span className="font-medium">{other.name}</span>
                                {other.reason && <span className="text-muted-foreground">: {other.reason}</span>}
                            </li>
                        ))}
                    </ul>
                </Section>
            )}

            {(page.source || page.terms.trim()) && (
                <Section title="Links">
                    <ul className="space-y-2 text-sm" data-testid="links">
                        {page.source && <OutsideLink label="Source code" href={page.source} />}
                        {page.terms.trim() && (
                            <li>
                                <a
                                    href={pathOf({ app: card.account, terms: true })}
                                    onClick={(event) => {
                                        if (event.metaKey || event.ctrlKey || event.shiftKey) return;
                                        event.preventDefault();
                                        onTerms();
                                    }}
                                    className="text-primary underline underline-offset-2"
                                    data-testid="terms-link"
                                >
                                    Terms of service
                                </a>
                            </li>
                        )}
                    </ul>
                </Section>
            )}
            </>}
            </div>
        </article>
    );
};

/** An app's terms of service: the app's own words, drawn as its description is. */
export const TermsView = ({ page }: { page: AppPage }) => (
    <article className="mx-auto w-full max-w-3xl px-4 pb-16" data-testid="terms-page" data-app={page.card.account}>
        <header className="py-8">
            <h1 className="text-2xl font-semibold">Terms of service</h1>
            <p className="text-muted-foreground mt-1 text-sm">
                Written by the makers of {page.card.name} <AccountName account={page.card.account} />. The store shows them as they are.
            </p>
        </header>
        <div className="border-t pt-6">
            {page.terms.trim() ? <Markdown text={page.terms} /> : <p className="text-muted-foreground text-sm">This app has no terms of service in its listing.</p>}
        </div>
    </article>
);
