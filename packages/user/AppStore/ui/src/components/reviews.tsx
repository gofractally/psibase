// "Ratings and reviews" on an app's page. A review is SOMEBODY ELSE'S
// WORDS: its text is set as text and nothing else (no markup is made of
// it, nothing in it becomes a link, "@name" stays the letters it is), and
// a reviewer's name is text too: nothing here leaves the store.
import { useState } from "react";

import type { AppPage, Review } from "@/lib/plugin";

import { MAX_REVIEW_CHARS, dateOf, reviewLength, reviewsSay } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";

import { AccountName } from "./account-name";
import { StarInput, Stars } from "./stars";

export type ReviewsProps = {
    /** The reviews read so far, newest first; undefined: not read yet. */
    list: Review[] | undefined;
    /** Whether there are more to read. */
    more: boolean;
    onMore: () => void;
    /** Posts (or replaces) the account's review; resolves true if it was kept. */
    onPost: (stars: number, text: string) => Promise<boolean>;
    onRemove: () => Promise<boolean>;
};

/** One review, as text. */
export const ReviewItem = ({ review, children }: { review: Review; children?: React.ReactNode }) => (
    <li className="py-4" data-testid="review" data-account={review.account}>
        <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
            <Stars value={review.stars} label={review.stars === 1 ? "1 star" : `${review.stars} stars`} />
            {review.name && (
                <span className="font-medium" dir="auto" data-testid="review-name">
                    {review.name}
                </span>
            )}
            <AccountName account={review.account} />
            <span className="text-muted-foreground">{dateOf(review.time)}</span>
        </p>
        {review.text && (
            <p className="store-review-text mt-2 text-sm leading-relaxed" dir="auto" data-testid="review-text">
                {review.text}
            </p>
        )}
        {children}
    </li>
);

const Bars = ({ bars, reviews }: { bars: number[]; reviews: number }) => (
    <ol className="flex min-w-0 flex-1 flex-col gap-1.5" data-testid="rating-bars">
        {[5, 4, 3, 2, 1].map((stars, i) => {
            const n = Number(bars[i] ?? 0);
            return (
                <li key={stars} className="flex items-center gap-2 text-xs" aria-label={`${stars} ${stars === 1 ? "star" : "stars"}: ${n}`} data-stars={stars} data-count={n}>
                    <span className="text-muted-foreground w-3 text-right tabular-nums">{stars}</span>
                    <span className="bg-muted h-2 flex-1 overflow-hidden rounded-full">
                        <span className="block h-full rounded-full bg-amber-600 dark:bg-amber-400" style={{ width: reviews ? `${(n / reviews) * 100}%` : "0%" }} />
                    </span>
                    <span className="text-muted-foreground w-8 tabular-nums">{n.toLocaleString("en-US")}</span>
                </li>
            );
        })}
    </ol>
);

const Form = ({ was, busy, onPost, onCancel }: { was?: Review; busy: boolean; onPost: (stars: number, text: string) => void; onCancel?: () => void }) => {
    const [stars, setStars] = useState(was?.stars ?? 0);
    const [text, setText] = useState(was?.text ?? "");
    const length = reviewLength(text);
    const over = length > MAX_REVIEW_CHARS;
    return (
        <form
            className="flex flex-col gap-3"
            onSubmit={(event) => {
                event.preventDefault();
                if (stars && !over && !busy) onPost(stars, text);
            }}
            data-testid="review-form"
        >
            <h3 className="text-base font-semibold">{was ? "Change your review" : "Write a review"}</h3>
            <StarInput value={stars} onChange={setStars} disabled={busy} />
            <label className="sr-only" htmlFor="review-text">
                Your review
            </label>
            <textarea
                id="review-text"
                value={text}
                onChange={(event) => setText(event.target.value)}
                rows={4}
                placeholder="What should others know? (You can leave this empty.)"
                className="bg-background focus-visible:ring-ring w-full rounded-xl border p-3 text-base outline-none focus-visible:ring-2"
                data-testid="review-box"
            />
            <div className="flex flex-wrap items-center gap-3">
                <span className={`text-xs tabular-nums ${over ? "text-destructive font-medium" : "text-muted-foreground"}`} aria-live="polite" data-testid="review-count">
                    {length.toLocaleString("en-US")} / {MAX_REVIEW_CHARS.toLocaleString("en-US")}
                </span>
                <span className="ml-auto flex gap-2">
                    {onCancel && (
                        <Button type="button" variant="outline" className="h-11 rounded-full px-6" disabled={busy} onClick={onCancel} data-testid="review-cancel">
                            Cancel
                        </Button>
                    )}
                    <Button type="submit" className="h-11 rounded-full px-7" disabled={busy || !stars || over} data-testid="review-post">
                        {busy ? "Posting…" : "Post"}
                    </Button>
                </span>
            </div>
            {!stars && <p className="text-muted-foreground text-xs">Choose a number of stars to post.</p>}
        </form>
    );
};

export const Ratings = ({ page, user, reviews }: { page: AppPage; user: string | undefined; reviews: ReviewsProps }) => {
    const { rating, my_review: own, mine } = page;
    const count = Number(rating.reviews);
    const [editing, setEditing] = useState(false);
    const [busy, setBusy] = useState(false);
    const run = (what: Promise<boolean>) => {
        setBusy(true);
        void what.then((kept) => kept && setEditing(false)).finally(() => setBusy(false));
    };
    // The account's own review is shown first, apart: the list below is everybody else's.
    const others = reviews.list?.filter((review) => review.account !== own?.account);
    return (
        <section className="border-t py-6" data-testid="ratings">
            <h2 className="mb-3 text-lg font-semibold">Ratings and reviews</h2>
            {count > 0 ? (
                <div className="flex items-center gap-6" data-testid="rating-summary">
                    <div className="flex shrink-0 flex-col items-center gap-1">
                        <span className="text-5xl leading-none font-semibold tabular-nums" data-testid="rating-average">
                            {rating.average}
                        </span>
                        <Stars value={Number(rating.average)} label={`${rating.average} out of 5`} />
                        <span className="text-muted-foreground text-xs" data-testid="rating-count">
                            {reviewsSay(count)}
                        </span>
                    </div>
                    <Bars bars={rating.bars} reviews={count} />
                </div>
            ) : (
                <p className="text-muted-foreground text-sm" data-testid="no-reviews">
                    No reviews yet.
                </p>
            )}

            <div className="mt-6" data-testid="my-review-area">
                {own && !editing ? (
                    <ul className="bg-card rounded-2xl border px-4" data-testid="my-review">
                        <ReviewItem review={own}>
                            <p className="mt-3 flex flex-wrap items-center gap-2">
                                <span className="text-muted-foreground mr-auto text-xs">Your review</span>
                                {mine ? (
                                    <Button variant="outline" className="h-11 rounded-full px-6" disabled={busy} onClick={() => setEditing(true)} data-testid="review-edit">
                                        Edit
                                    </Button>
                                ) : (
                                    <span className="text-muted-foreground text-xs" data-testid="add-to-edit">
                                        Add this app to change your review
                                    </span>
                                )}
                                <Button variant="outline" className="h-11 rounded-full px-6" disabled={busy} onClick={() => run(reviews.onRemove())} data-testid="review-remove">
                                    Remove
                                </Button>
                            </p>
                        </ReviewItem>
                    </ul>
                ) : mine && user ? (
                    <Form key={own ? "edit" : "new"} was={own ?? undefined} busy={busy} onPost={(stars, text) => run(reviews.onPost(stars, text))} onCancel={own ? () => setEditing(false) : undefined} />
                ) : (
                    <p className="text-muted-foreground text-sm" data-testid="add-to-review">
                        Add this app to write a review
                    </p>
                )}
            </div>

            {others && others.length > 0 && (
                <ul className="mt-4 divide-y" data-testid="reviews">
                    {others.map((review) => (
                        <ReviewItem key={review.account} review={review} />
                    ))}
                </ul>
            )}
            {reviews.more && (
                <Button variant="outline" className="mt-2 h-11 rounded-full px-6" onClick={reviews.onMore} data-testid="reviews-more">
                    Show more
                </Button>
            )}
        </section>
    );
};
