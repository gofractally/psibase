import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import type { AppPage, Card } from "@/lib/plugin";

import { AppCard, FeatureBanner } from "./app-card";
import { AppView, TermsView } from "./app-view";
import { Front } from "./front";
import { Markdown } from "./markdown";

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
    ...over,
});
const view = (p: AppPage, user: string | undefined = "alice") =>
    renderToStaticMarkup(<AppView page={p} address="https://todo.net.example/" user={user} busy={false} onAdd={() => {}} onRemove={() => {}} onSignIn={() => {}} onTerms={() => {}} />);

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
            "To do A list of things to do by To Do Makers @todo Add app Category Productivity Added Added by 2 Published 10 Dec 2026 Updated 11 Dec 2026 About About It keeps a list . Works with Wallet : it moves tokens Links Source code github.com",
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
        expect(words(markup)).toContain("In your dock Open Remove");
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
        expect(words(bare)).toBe("T To do by @todo Add app Category Productivity Added Added by 2 Published 10 Dec 2026 Updated 11 Dec 2026");
        expect(bare).not.toMatch(/About|Works with|Links|Reviews|Ratings/);
    });

    it("gives the mark for control an (i), and nothing for an ordinary account", () => {
        const markup = view(page({ card: card({ control: "lock" }), control_says: "More than one key controls this app's account." }));
        expect(markup).toContain('data-control="lock"');
        expect(markup).toContain('data-testid="control-info"');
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
