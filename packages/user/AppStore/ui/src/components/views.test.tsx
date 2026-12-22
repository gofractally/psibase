import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import type { AppPage, Card, Review } from "@/lib/plugin";

import { AppCard, FeatureBanner } from "./app-card";
import { AppView, TermsView } from "./app-view";
import { Front } from "./front";
import { Markdown } from "./markdown";
import { type ReviewsProps } from "./reviews";
import { StarInput, Stars } from "./stars";

/** What a person reads of some markup: its text, spaces as one space. */
const words = (markup: string) =>
    markup
        .replace(/<[^>]*>/g, " ")
        .replace(/&quot;/g, '"')
        .replace(/&#x27;/g, "'")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&amp;/g, "&")
        .replace(/\s+/g, " ")
        .trim();
/** The names of the elements in some markup. */
const tags = (markup: string) => [...new Set([...markup.matchAll(/<([a-z0-9]+)/g)].map((m) => m[1]))].sort();

const card = (over: Partial<Card> = {}): Card => ({
    account: "todo",
    name: "To do",
    line: "A list of things to do",
    category: "productivity",
    icon: "/listing/todo/icon?v=1",
    banner: "",
    control: "",
    added: 2,
    pre_added: false,
    published: 1796860800,
    updated: 1796947200,
    reviews: 0,
    average: "",
    ...over,
});
const page = (over: Partial<AppPage> = {}): AppPage => ({
    card: card(),
    developer_name: "To Do Makers",
    control_says: "One key controls this app's account, as with most accounts.",
    about: "# About\n\nIt keeps a **list**.",
    shots: ["/listing/todo/shot/1?v=1", "/listing/todo/shot/2?v=1"],
    works_with: [{ account: "tokens", name: "Wallet", reason: "it moves tokens" }],
    source: "https://github.com/gofractally/psibase",
    terms: "",
    mine: false,
    rating: { reviews: 0, average: "", bars: [0, 0, 0, 0, 0] },
    my_review: null,
    storage_says: "To do may keep up to 256 KB in your files once you use it.",
    fits: true,
    ...over,
});
const review = (over: Partial<Review> = {}): Review => ({ account: "bob", name: "", stars: 4, time: 1796947200, text: "Does what it says.", ...over });
const noReviews: ReviewsProps = { list: [], more: false, onMore: () => {}, onPost: async () => true, onRemove: async () => true };
const view = (p: AppPage, user: string | undefined = "alice", reviews: Partial<ReviewsProps> = {}) =>
    renderToStaticMarkup(
        <AppView page={p} address="https://todo.net.example/" user={user} busy={false} onAdd={() => {}} onRemove={() => {}} onSignIn={() => {}} onTerms={() => {}} reviews={{ ...noReviews, ...reviews }} />,
    );
/** The part of some markup inside the element with this test id (to its end tag, for an element with no element of its own name inside). */
const part = (markup: string, id: string) => {
    const at = markup.indexOf(`data-testid="${id}"`);
    if (at < 0) return "";
    const open = markup.lastIndexOf("<", at);
    const tag = /^<([a-z0-9]+)/.exec(markup.slice(open))![1];
    return markup.slice(open, markup.indexOf(`</${tag}>`, at) + tag.length + 3);
};

describe("a description, drawn", () => {
    it("draws only the few elements of the reader, and hostile text as text", () => {
        const hostile = [
            "# Title <script>alert(1)</script>",
            '<img src=x onerror="alert(1)">',
            "[x](javascript:alert(1)) [ok](https://example.org/a)",
            "![p](https://evil.example/p.png)",
            "- one <b>bold</b>",
            "```\n</code></pre><script>alert(2)</script>\n```",
            '<a href="https://evil.example" onclick="x()">click</a>',
        ].join("\n\n");
        const markup = renderToStaticMarkup(<Markdown text={hostile} />);
        expect(tags(markup)).toEqual(["a", "code", "div", "h2", "li", "p", "pre", "span", "ul"]);
        // No script, no picture, no handler, and one link: the https one, with its host said.
        // (No element of the page is a script, a picture or a frame, none has a handler, and no address is a script.)
        expect(markup).not.toMatch(/<script|<img|<iframe|<b>|<[^>]*\son\w+=|href="javascript/);
        expect([...markup.matchAll(/href="([^"]*)"/g)].map((m) => m[1])).toEqual(["https://example.org/a"]);
        expect(markup).toContain('target="_blank"');
        expect(markup).toContain('rel="noopener noreferrer nofollow"');
        expect(words(markup)).toContain("ok (example.org)");
        expect(words(markup)).toContain("Title <script>alert(1)</script>");
        expect(words(markup)).toContain('<img src=x onerror="alert(1)">');
        expect(words(markup)).toContain("[x](javascript:alert(1))");
    });
});

describe("a card", () => {
    it("shows the icon, name, line, category, how many added it and when it was updated", () => {
        const markup = renderToStaticMarkup(<AppCard card={card()} onOpen={() => {}} />);
        expect(words(markup)).toBe("To do A list of things to do Productivity · Added by 2 Updated 11 Dec 2026");
        expect(markup).toContain('src="/listing/todo/icon?v=1"');
        // It leads to the app's page in the store, not to the app.
        expect(markup).toContain('href="/app/todo"');
        expect(markup).not.toContain("control-mark");
    });

    it("marks an account with no key or more than one, and draws a letter where there is no icon", () => {
        const robot = renderToStaticMarkup(<AppCard card={card({ control: "robot", icon: "", pre_added: true })} onOpen={() => {}} />);
        expect(robot).toContain('data-control="robot"');
        expect(words(robot)).toBe("T To do No key A list of things to do Productivity · On every dock Updated 11 Dec 2026");
        expect(renderToStaticMarkup(<AppCard card={card({ control: "lock" })} onOpen={() => {}} />)).toContain('data-control="lock"');
    });

    it("shows a hostile name as text", () => {
        const markup = renderToStaticMarkup(<AppCard card={card({ name: "<img src=x onerror=alert(1)>", line: "</span><script>x</script>" })} onOpen={() => {}} />);
        expect(markup).not.toMatch(/<script|<img src=x/);
        expect(words(markup)).toContain("<img src=x onerror=alert(1)>");
    });
});

describe("an app's page", () => {
    it("shows everything about the app, and Add app", () => {
        const markup = view(page());
        expect(words(markup)).toBe(
            "To do A list of things to do by To Do Makers @todo Add app Adds to @alice's apps. To do may keep up to 256 KB in your files once you use it. Category Productivity Added Added by 2 Published 10 Dec 2026 Updated 11 Dec 2026 About About It keeps a list . Ratings and reviews No reviews yet. Add this app to write a review Works with Wallet : it moves tokens Links Source code github.com",
        );
        expect(markup).toContain('data-testid="add-app"');
        expect((markup.match(/<img /g) ?? []).length).toBe(3);
        expect(markup).not.toContain("control-info");
    });

    it("opens the app's own terms in the store, drawn as text, and has no entry where there are none", () => {
        expect(view(page())).not.toContain("terms-link");
        const withTerms = page({ terms: "# Terms\n\nBe kind. <script>alert(1)</script> [x](javascript:alert(1))" });
        const markup = view(withTerms);
        expect(words(markup)).toContain("Links Source code github.com Terms of service");
        expect(markup).toContain('href="/app/todo/terms"');
        const terms = renderToStaticMarkup(<TermsView page={withTerms} />);
        expect(words(terms)).toBe("Terms of service Written by the makers of To do @todo . The store shows them as they are. Terms Be kind. <script>alert(1)</script> [x](javascript:alert(1))");
        expect(terms).not.toMatch(/<script|href="javascript/);
    });

    it("says it is in the dock, with Open and Remove", () => {
        const markup = view(page({ mine: true }));
        expect(words(markup)).toContain("In @alice's apps Open Remove");
        expect(markup).toContain('href="https://todo.net.example/"');
        // (Open is a plain link: the dock shows the app in its frame. It never asks for a window of its own, which
        // an installed dock could only give by handing the person to the browser.)
        const open = /<a [^>]*data-testid="open-app"[^>]*>/.exec(markup)?.[0] ?? "";
        expect(open).toContain('href="https://todo.net.example/"');
        expect(open).not.toContain("target=");
        expect(markup).not.toContain('data-testid="add-app"');
    });

    it("asks a visitor to sign in", () => {
        expect(words(view(page(), ""))).toContain("Sign in to add");
    });

    it("leaves out what a listing does not have: no empty section", () => {
        const bare = view(page({ card: card({ icon: "", line: "" }), developer_name: "", about: "", shots: [], works_with: [], source: "", terms: "" }));
        expect(words(bare)).toBe("T To do by @todo Add app Adds to @alice's apps. To do may keep up to 256 KB in your files once you use it. Category Productivity Added Added by 2 Published 10 Dec 2026 Updated 11 Dec 2026 Ratings and reviews No reviews yet. Add this app to write a review");
        expect(bare).not.toMatch(/About|Works with|Links/);
    });

    it("gives the mark for control an (i), and nothing for an ordinary account", () => {
        const markup = view(page({ card: card({ control: "lock" }), control_says: "More than one key controls this app's account." }));
        expect(markup).toContain('data-control="lock"');
        expect(markup).toContain('data-testid="control-info"');
    });
});

describe("stars", () => {
    it("on a card: a star, the average and the count; nothing at all where nobody reviewed the app", () => {
        const rated = renderToStaticMarkup(<AppCard card={card({ reviews: 212, average: "4.6" })} onOpen={() => {}} />);
        expect(words(rated)).toBe("To do A list of things to do Productivity · Added by 2 4.6 (212) Updated 11 Dec 2026");
        expect(part(rated, "card-rating")).toContain("<svg");
        expect(rated).toContain('aria-label="Rated 4.6 out of 5, 212 reviews"');
        const unrated = renderToStaticMarkup(<AppCard card={card()} onOpen={() => {}} />);
        expect(unrated).not.toContain("card-rating");
        expect(unrated).not.toMatch(/0\.0|\(0\)|<svg/);
        // A count with no average, or an average with no count, is not a rating either.
        expect(renderToStaticMarkup(<AppCard card={card({ reviews: 0, average: "0.0" })} onOpen={() => {}} />)).not.toContain("card-rating");
        expect(words(renderToStaticMarkup(<AppCard card={card({ reviews: "1200", average: "5.0" })} onOpen={() => {}} />))).toContain("5.0 (1,200)");
    });

    it("are drawn as SVG, a fraction as part of a row, and five to tap of 44 px each", () => {
        const drawn = renderToStaticMarkup(<Stars value={4.6} />);
        expect((drawn.match(/<svg/g) ?? []).length).toBe(10);
        expect(drawn).toContain("width:92%");
        expect(drawn).toContain('aria-label="4.6 out of 5 stars"');
        // Both colour schemes have a colour of their own.
        expect(drawn).toMatch(/text-amber-600 dark:text-amber-400/);
        const input = renderToStaticMarkup(<StarInput value={3} onChange={() => {}} />);
        expect((input.match(/<button/g) ?? []).length).toBe(5);
        // (size-11 is 44 px.)
        expect((input.match(/size-11/g) ?? []).length).toBe(5);
        expect((input.match(/aria-checked="true"/g) ?? []).length).toBe(1);
        expect((input.match(/data-star="on"/g) ?? []).length).toBe(3);
        expect(input).toContain('aria-label="1 star"');
    });
});

describe("ratings and reviews on an app's page", () => {
    const rated = (over: Partial<AppPage> = {}) => page({ card: card({ reviews: 212, average: "4.6" }), rating: { reviews: 212, average: "4.6", bars: [150, 40, 12, 6, 4] }, ...over });

    it("shows the average large, the count, the five bars, then the reviews with Show more", () => {
        const markup = view(rated(), "alice", { list: [review({ name: "Bob B." }), review({ account: "carol", stars: 1, text: "", time: 1796860800 })], more: true });
        expect(words(part(markup, "rating-average"))).toBe("4.6");
        expect(words(part(markup, "rating-count"))).toBe("212 reviews");
        expect([...markup.matchAll(/data-stars="(\d)" data-count="(\d+)"/g)].map((m) => `${m[1]}:${m[2]}`)).toEqual(["5:150", "4:40", "3:12", "2:6", "1:4"]);
        // A review: stars, the Profile name if there is one, the account, the date, the text. No words: no paragraph.
        expect(words(part(markup, "reviews"))).toBe("Bob B. @bob 11 Dec 2026 Does what it says. @carol 10 Dec 2026");
        expect((markup.match(/data-testid="review-text"/g) ?? []).length).toBe(1);
        expect(markup).toContain('aria-label="4 stars"');
        expect(markup).toContain('aria-label="1 star"');
        expect(words(markup)).toContain("Show more");
        expect(view(rated(), "alice", { list: [review()] })).not.toContain("reviews-more");
        // The card's line is on the page too.
        expect(words(part(markup, "page-rating"))).toBe("Rating 4.6 (212)");
    });

    it("says there are none, and never 0.0", () => {
        const markup = view(page());
        expect(words(part(markup, "no-reviews"))).toBe("No reviews yet.");
        expect(markup).not.toMatch(/rating-summary|page-rating|0\.0/);
    });

    it("lets only someone who has the app write: five stars, a box with its count, Post", () => {
        const has = view(page({ mine: true }));
        expect(words(part(has, "review-form"))).toContain("Write a review");
        expect((part(has, "star-input").match(/<button/g) ?? []).length).toBe(5);
        expect(has).toContain("<textarea");
        expect(words(part(has, "review-count"))).toBe("0 / 1,000");
        expect(part(has, "review-post")).toContain("disabled");
        expect(has).not.toContain("add-to-review");
        // Somebody who has not added it, and a visitor: the one line, and no form.
        for (const markup of [view(page()), view(page(), ""), view(page(), undefined)]) {
            expect(words(part(markup, "add-to-review"))).toBe("Add this app to write a review");
            expect(markup).not.toMatch(/review-form|<textarea|star-input/);
        }
    });

    it("shows your own review first, with Edit and Remove, and not again in the list", () => {
        const own = review({ account: "alice", name: "Alice", stars: 5, text: "Mine." });
        const markup = view(rated({ mine: true, my_review: own }), "alice", { list: [review(), own] });
        expect(words(part(markup, "my-review"))).toBe("Alice @alice 11 Dec 2026 Mine. Your review Edit Remove");
        expect(markup.indexOf('data-testid="my-review"')).toBeLessThan(markup.indexOf('data-testid="reviews"'));
        expect((markup.match(/data-testid="review" data-account="alice"/g) ?? []).length).toBe(1);
        expect(markup).not.toContain("review-form");
        // Removed from the dock: the review is still theirs to remove, not to change.
        const left = view(rated({ mine: false, my_review: own }), "alice", { list: [own] });
        expect(words(part(left, "my-review"))).toBe("Alice @alice 11 Dec 2026 Mine. Your review Add this app to change your review Remove");
        expect(left).not.toMatch(/review-edit|review-form/);
    });

    it("sets hostile text as text: no element, no link, no account link, whoever wrote it", () => {
        const hostile = [
            "<script>alert(1)</script>",
            '<img src=x onerror="alert(2)">',
            "[click](javascript:alert(3)) https://evil.example/x",
            "@root **bold** # heading",
            '</p></li></ul><a href="https://evil.example">x</a>',
            "\u202Eevil\u202C line\nbreak",
        ].join(" ");
        const name = '<b onmouseover="x()">Mallory</b>';
        const mine = rated({ mine: true, my_review: review({ account: "alice", text: "ok" }) });
        for (const [markup, plain] of [
            [view(rated(), "alice", { list: [review({ account: "mallory", name, text: hostile })] }), view(rated(), "alice", { list: [review()] })],
            [view({ ...mine, my_review: review({ account: "alice", name, text: hostile }) }, "alice", { list: [] }), view(mine, "alice", { list: [] })],
        ]) {
            expect(markup).not.toMatch(/<script|<img src=x|<b |<b>|<[^>]*\son\w+=|href="javascript|evil\.example"/);
            // The same elements as the page has with a harmless review in its place.
            expect(tags(markup)).toEqual(tags(plain));
            // No link was made: every address on the page is one the page had without the review.
            const links = (m: string) => [...m.matchAll(/href="([^"]*)"/g)].map((x) => x[1]).sort();
            expect(links(markup)).toEqual(links(plain));
            expect(markup).not.toContain('data-account="root"');
            expect(words(markup)).toContain("<script>alert(1)</script>");
            expect(words(markup)).toContain('<img src=x onerror="alert(2)">');
            expect(words(markup)).toContain("[click](javascript:alert(3)) https://evil.example/x @root **bold** # heading");
            expect(words(markup)).toContain(name);
            // Its direction is its own.
            expect(part(markup, "review-text")).toContain('dir="auto"');
        }
    });

    it("names a reviewer as text: nothing in the section leaves the store", () => {
        const markup = view(rated({ mine: true, my_review: review({ account: "alice" }) }), "alice", { list: [review({ name: "Bob B." })] });
        const section = markup.slice(markup.indexOf('data-testid="ratings"'));
        const end = section.indexOf("</section>");
        expect(end).toBeGreaterThan(0);
        expect(words(section.slice(0, end))).toContain("Bob B. @bob");
        expect(section.slice(0, end)).not.toMatch(/<a |href=|target=/);
    });
});

describe("the front page", () => {
    let featuredCards: Card[] = [];
    const front = (cards: Card[] | undefined, search = "") =>
        renderToStaticMarkup(
            <Front featured={featuredCards} categories={["games", "tools"]} category="" search={search} cards={cards} more={false} error="" onCategory={() => {}} onSearch={() => {}} onMore={() => {}} onOpen={() => {}} />,
        );
    it("has the search, the categories and the cards", () => {
        const markup = front([card(), card({ account: "tally", name: "Tally" })]);
        expect(words(markup)).toContain("All Games Tools");
        expect((markup.match(/data-testid="app-card"/g) ?? []).length).toBe(2);
    });
    it("features one or two apps at the top, with the banner as a picture, until the list is narrowed", () => {
        featuredCards = [card({ banner: "/listing/todo/banner?v=1" }), card({ account: "tally", name: "Tally" }), card({ account: "third", name: "Third" })];
        const markup = front([card()]);
        expect((markup.match(/data-testid="feature"/g) ?? []).length).toBe(2);
        expect(markup).toContain('src="/listing/todo/banner?v=1"');
        expect(words(renderToStaticMarkup(<FeatureBanner card={featuredCards[0]} onOpen={() => {}} />))).toBe("Featured To do A list of things to do");
        expect(front([card()], "to")).not.toContain('data-testid="feature"');
        featuredCards = [];
    });

    it("says so when there is nothing", () => {
        expect(words(front([]))).toContain("No apps are in the store yet.");
        expect(words(front([], "zz"))).toContain("No app matches.");
        expect(words(front(undefined))).toContain("Reading the apps…");
    });
});

// gofractally/psibase#2624: what adding an app gives it, said before the press; an app that does not fit is not added.
describe("what an app may keep in your files, on its page", () => {
    /** Whether the Add app button is there and switched off (the attribute, not a class that names it). */
    const addIsOff = (markup: string) => / disabled=""/.test(markup.match(/<button[^>]*data-testid="add-app"[^>]*>/)?.[0] ?? "no button");
    it("is said beside Add app, in the plugin's words, before anything is pressed", () => {
        const markup = view(page());
        // (No stated need: nothing is asked at Add, so nothing is said of a question.)
        expect(words(markup)).toContain("Add app Adds to @alice's apps. To do may keep up to 256 KB in your files once you use it.");
        expect(markup).toContain('data-testid="storage-says" data-fits="true"');
        expect(markup).toContain('data-testid="add-app"');
        expect(addIsOff(markup)).toBe(false);
        const more = view(page({ storage_says: "Album needs up to 3.0 MB of your files to work. You are asked before it is added." }));
        expect(words(more)).toContain("Album needs up to 3.0 MB of your files to work.");
    });
    it("an app that cannot be given what it asks for cannot be added, and the page says why", () => {
        const says = "Hog asks for 1.5 TB of your files. That is more than any app may be given (1.0 TB), so it cannot be added.";
        const markup = view(page({ storage_says: says, fits: false }));
        expect(words(markup)).toContain(says);
        expect(markup).toContain('data-fits="false"');
        expect(addIsOff(markup)).toBe(true);
    });
    it("is not said of an app that is in the dock already, nor where the plugin said nothing", () => {
        expect(view(page({ mine: true }))).not.toContain("storage-says");
        expect(view(page({ storage_says: "" }))).not.toContain("storage-says");
    });
    it("is said to a visitor too, who signs in to add", () => {
        const markup = view(page(), "");
        expect(words(markup)).toContain("Sign in to add To do may keep up to 256 KB in your files once you use it.");
        expect(markup).not.toContain("adds-for");
    });
});

// gofractally/psibase#2624, as refined: an app is added for the account the page is told, which while a person
// acts as another account is THAT account. The fault: the page saying "your" of an account that is not the
// person's own, so that an app lands in a shared account's apps unnoticed.
describe("whose apps an app is added to", () => {
    it("is said before the press, by the account's name, for whichever account the page is told", () => {
        expect(words(view(page(), "alice"))).toContain("Add app Adds to @alice's apps.");
        const acting = view(page(), "larimerllc");
        expect(words(acting)).toContain("Add app Adds to @larimerllc's apps.");
        expect(acting).not.toContain("alice");
        // (The button is there and on: adding for the account in use is the same as adding for oneself.)
        expect(acting).toContain('data-testid="add-app"');
        expect(/ disabled=""/.test(acting.match(/<button[^>]*data-testid="add-app"[^>]*>/)?.[0] ?? "")).toBe(false);
    });
    it("is said of an app the account has, the same way", () => {
        expect(words(view(page({ mine: true }), "larimerllc"))).toContain("In @larimerllc's apps Open Remove");
    });
    it("is not said while nobody is signed in", () => {
        expect(view(page(), "")).not.toContain("adds-for");
    });
});
