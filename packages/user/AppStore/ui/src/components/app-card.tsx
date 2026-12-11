import type { Card } from "@/lib/plugin";

import { addedSays, categoryName, dateOf, pathOf, ratingSays } from "@/lib/words";

import { AppIcon, ControlMark } from "./app-icon";
import { Star } from "./stars";

/** "★ 4.6 (212)"; nothing where nobody reviewed the app. */
export const CardRating = ({ card }: { card: Card }) => {
    const says = ratingSays(card.average, card.reviews);
    if (!says) return null;
    return (
        <span className="text-foreground/80 inline-flex items-center gap-1" aria-label={`Rated ${card.average} out of 5, ${card.reviews} ${Number(card.reviews) === 1 ? "review" : "reviews"}`} data-testid="card-rating">
            <Star on className="size-3.5" />
            <span className="tabular-nums">{says}</span>
        </span>
    );
};

const opens = (account: string, onOpen: (account: string) => void) => ({
    href: pathOf({ app: account }),
    onClick: (event: React.MouseEvent) => {
        if (event.metaKey || event.ctrlKey || event.shiftKey) return;
        event.preventDefault();
        onOpen(account);
    },
});

/** An app in the store's list. Choosing it opens its page in the store, not the app. */
export const AppCard = ({ card, onOpen }: { card: Card; onOpen: (account: string) => void }) => (
    <a
        {...opens(card.account, onOpen)}
        className="store-lift bg-card focus-visible:ring-ring flex min-h-28 items-center gap-4 rounded-3xl border p-4 outline-none focus-visible:ring-2"
        data-testid="app-card"
        data-app={card.account}
    >
        <AppIcon name={card.name} icon={card.icon} size="card" />
        <span className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="flex items-center gap-1.5">
                <span className="truncate text-base leading-tight font-semibold">{card.name}</span>
                <ControlMark control={card.control} />
            </span>
            {card.line && <span className="text-muted-foreground line-clamp-2 text-sm leading-snug">{card.line}</span>}
            <span className="text-muted-foreground/80 pt-0.5 text-xs leading-relaxed">
                <span className="block">
                    {categoryName(card.category)} <span aria-hidden>·</span> <span data-testid="card-added">{addedSays(card.added, card.pre_added)}</span>
                </span>
                <span className="flex flex-wrap items-center gap-x-2">
                    <CardRating card={card} />
                    <span>Updated {dateOf(card.updated)}</span>
                </span>
            </span>
        </span>
    </a>
);

/** A featured app, wide, at the top of the front page: its banner, with its icon, name and line over the calm third. */
export const FeatureBanner = ({ card, onOpen }: { card: Card; onOpen: (account: string) => void }) => (
    <a
        {...opens(card.account, onOpen)}
        className="store-lift focus-visible:ring-ring relative block aspect-[12/5] min-h-52 w-full overflow-hidden rounded-3xl border outline-none focus-visible:ring-2"
        data-testid="feature"
        data-app={card.account}
    >
        {card.banner ? (
            <img src={card.banner} alt="" decoding="async" className="absolute inset-0 size-full object-cover" />
        ) : (
            <span aria-hidden className="store-banner-plain absolute inset-0" />
        )}
        <span aria-hidden className="absolute inset-0 bg-gradient-to-r from-black/55 via-black/25 to-transparent" />
        <span className="absolute inset-0 flex max-w-[58%] flex-col justify-end gap-3 p-6 text-white">
            <AppIcon name={card.name} icon={card.icon} size="card" />
            <span>
                <span className="block text-xs font-semibold tracking-widest uppercase opacity-80">Featured</span>
                <span className="block text-2xl leading-tight font-semibold">{card.name}</span>
                {card.line && <span className="mt-0.5 line-clamp-2 block text-sm opacity-90">{card.line}</span>}
            </span>
        </span>
    </a>
);
