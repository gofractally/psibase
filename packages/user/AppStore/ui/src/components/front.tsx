// The front page: a search box, the categories, and the cards.
import { Search } from "lucide-react";

import type { Card } from "@/lib/plugin";

import { categoryName } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

import { AppCard, FeatureBanner } from "./app-card";

export type FrontProps = {
    /** The apps featured at the top; shown where nothing narrows the list. */
    featured: Card[];
    categories: string[];
    category: string;
    search: string;
    /** undefined: being read. */
    cards: Card[] | undefined;
    more: boolean;
    /** Why the list could not be read; "": it could. */
    error: string;
    /** "Try again": the list's query is opened anew. */
    onRetry?: () => void;
    onCategory: (category: string) => void;
    onSearch: (search: string) => void;
    onMore: () => void;
    onOpen: (account: string) => void;
};

export const Front = ({ featured, categories, category, search, cards, more, error, onRetry, onCategory, onSearch, onMore, onOpen }: FrontProps) => (
    <div className="mx-auto w-full max-w-5xl px-4 pb-20 sm:px-6">
        {featured.length > 0 && !search && !category && (
            <div className={cn("grid gap-4 pt-6", featured.length > 1 && "md:grid-cols-2")} data-testid="featured">
                {featured.slice(0, 2).map((card) => (
                    <FeatureBanner key={card.account} card={card} onOpen={onOpen} />
                ))}
            </div>
        )}
        <div className="py-6">
            <label className="relative block">
                <span className="sr-only">Search apps by name</span>
                <Search aria-hidden className="text-muted-foreground pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2" />
                <Input type="search" value={search} maxLength={40} placeholder="Search apps" className="h-11 rounded-xl pl-9 text-base" onChange={(event) => onSearch(event.target.value)} data-testid="search" />
            </label>
            <div className="mt-4 flex gap-2 overflow-x-auto pb-1" role="group" aria-label="Categories" data-testid="categories">
                {["", ...categories].map((one) => (
                    <button
                        key={one}
                        type="button"
                        aria-pressed={one === category}
                        onClick={() => onCategory(one)}
                        className={cn(
                            "h-11 shrink-0 rounded-full border px-4 text-sm font-medium transition-colors",
                            one === category ? "bg-foreground text-background border-foreground" : "hover:bg-muted",
                        )}
                        data-category={one}
                    >
                        {one ? categoryName(one) : "All"}
                    </button>
                ))}
            </div>
        </div>
        {error ? (
            <p role="alert" className="flex flex-wrap items-center gap-3 text-sm" data-testid="front-error">
                <span>The apps could not be read: {error}</span>
                {onRetry && (
                    <Button variant="outline" size="sm" onClick={onRetry} data-testid="try-again">
                        Try again
                    </Button>
                )}
            </p>
        ) : cards === undefined ? (
            <p className="text-muted-foreground text-sm" role="status">
                Reading the apps…
            </p>
        ) : cards.length === 0 ? (
            <p className="text-muted-foreground py-12 text-center text-sm" data-testid="no-apps">
                {search || category ? "No app matches. Try another name or category." : "No apps are in the store yet."}
            </p>
        ) : (
            <>
                <h2 className="mb-4 text-xl font-semibold tracking-tight">{category ? categoryName(category) : search ? "Results" : "All apps"}</h2>
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3" data-testid="cards">
                    {cards.map((card) => (
                        <AppCard key={card.account} card={card} onOpen={onOpen} />
                    ))}
                </div>
                {more && (
                    <div className="mt-8 text-center">
                        <Button variant="outline" className="h-11 px-6" onClick={onMore} data-testid="more">
                            Show more
                        </Button>
                    </div>
                )}
            </>
        )}
    </div>
);
