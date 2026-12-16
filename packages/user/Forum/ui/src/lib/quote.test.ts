import { describe, expect, it } from "vitest";

import { postLink, postsLink } from "./handed-link";
import { buttonPlace, chosen, postOfLink, quoteMarkdown, withQuote } from "./quote";

const forum = { protocol: "https:", host: "forum.net.example:8443" };
const LINK = postLink("/c/cats", 12, 3, forum);

/** A post's text as the page marks it, and nodes in it, as a selection names them. */
const body = (number: string, author: string) => ({ dataset: { quotable: number, author } });
const textIn = (post: object | null) => ({ parentElement: { closest: (selector: string) => (selector === "[data-quotable]" ? post : null) } });
const elementIn = (post: object | null) => ({ closest: (selector: string) => (selector === "[data-quotable]" ? post : null) });
const selection = (from: unknown, to: unknown, words: string, collapsed = false) => ({ isCollapsed: collapsed, anchorNode: from, focusNode: to, toString: () => words });

describe("what a selection chose to quote", () => {
    const three = body("3", "alice");
    const four = body("4", "bob");
    it("is the words selected, with the post they are of and who wrote it", () => {
        expect(chosen(selection(textIn(three), textIn(three), "  going backwards is last  "))).toEqual({ number: 3, author: "alice", words: "going backwards is last" });
        // (An end of the selection on an element, not in a text: the same.)
        expect(chosen(selection(elementIn(three), textIn(three), "x"))).toEqual({ number: 3, author: "alice", words: "x" });
    });
    it("is nothing when the selection runs from one post into another, or out of any", () => {
        expect(chosen(selection(textIn(three), textIn(four), "words of two posts"))).toBeUndefined();
        expect(chosen(selection(textIn(three), textIn(null), "words and the page"))).toBeUndefined();
        expect(chosen(selection(textIn(null), textIn(null), "the page's own words"))).toBeUndefined();
        expect(chosen(selection(null, null, "x"))).toBeUndefined();
    });
    it("is nothing for no selection and for white space", () => {
        expect(chosen(null)).toBeUndefined();
        expect(chosen(selection(textIn(three), textIn(three), "words", true))).toBeUndefined();
        expect(chosen(selection(textIn(three), textIn(three), " \n "))).toBeUndefined();
    });
    it("is nothing where the page did not say whose text it is", () => {
        expect(chosen(selection(textIn(body("3", "")), textIn(body("3", "")), "x"))).toBeUndefined();
        const odd = body("x", "alice");
        expect(chosen(selection(textIn(odd), textIn(odd), "x"))).toBeUndefined();
    });
});

describe("the quote put into the reply", () => {
    it("is a block quote whose first line names the author and links the post", () => {
        expect(quoteMarkdown("alice", LINK, "a cursor is opaque")).toBe("> [@alice said:](https://home.net.example:8443/@forum/c/cats/t/12/3)\n> a cursor is opaque");
    });
    it("keeps every line of the words inside the quote", () => {
        expect(quoteMarkdown("alice", LINK, "one\r\ntwo\n\nthree\n\n\n\nfour\n\n").split("\n")).toEqual([`> [@alice said:](${LINK})`, "> one", "> two", ">", "> three", ">", "> four"]);
        expect(quoteMarkdown("alice", LINK, "\n\n  indented   \n").split("\n")).toEqual([`> [@alice said:](${LINK})`, "> indented"]);
    });
    it("writes the words so that they draw as words, whatever they are", () => {
        const lines = (words: string) => quoteMarkdown("alice", LINK, words).split("\n").slice(1);
        expect(lines("**bold** and `code` and [x](y)")).toEqual(["> \\*\\*bold\\*\\* and \\`code\\` and \\[x\\](y)"]);
        expect(lines("<script>alert(1)</script> & more")).toEqual(["> \\<script\\>alert(1)\\</script\\> \\& more"]);
        expect(lines("# not a heading\n- not a list\n1. nor this\n> nor a quote\n--- no rule")).toEqual(["> \\# not a heading", "> \\- not a list", "> 1\\. nor this", "> \\> nor a quote", "> \\--- no rule"]);
        expect(lines("snake_case stays, _this_ does not")).toEqual(["> snake_case stays, \\_this\\_ does not"]);
        expect(lines("a \\ backslash")).toEqual(["> a \\\\ backslash"]);
        expect(lines("#hashtag and 10.5 and 3)x")).toEqual(["> #hashtag and 10.5 and 3)x"]);
    });
});

describe("the reply with a quote added", () => {
    const quote = quoteMarkdown("alice", LINK, "words");
    it("starts an empty reply with the quote and a line to answer on", () => {
        expect(withQuote("", quote)).toBe(`${quote}\n\n`);
        expect(withQuote("  \n", quote)).toBe(`${quote}\n\n`);
    });
    it("adds to what was written, apart from it, and loses none of it", () => {
        expect(withQuote("I agree.\n", quote)).toBe(`I agree.\n\n${quote}\n\n`);
        const twice = withQuote(withQuote("", quote), quoteMarkdown("bob", postLink("/c/cats", 12, 4, forum), "more"));
        expect(twice).toBe(`${quote}\n\n> [@bob said:](https://home.net.example:8443/@forum/c/cats/t/12/4)\n> more\n\n`);
    });
});

describe("a link in a post's text to a post of this topic", () => {
    const topic = postsLink("/c/cats", 12, forum);
    it("is the topic's link and the post's number: what a quote's first line holds", () => {
        expect(topic).toBe("https://home.net.example:8443/@forum/c/cats/t/12/");
        expect(postLink("/c/cats", 12, 3, forum)).toBe(`${topic}3`);
        expect(postOfLink(LINK, topic)).toBe(3);
        expect(postOfLink(`${topic}65535`, topic)).toBe(65535);
    });
    it("is no other address", () => {
        for (const href of [topic, `${topic}0`, `${topic}03`, `${topic}3/x`, `${topic}3?x`, `${topic}3#x`, `${topic}65536`, `${topic}-3`, "https://home.net.example:8443/@forum/c/cats/t/13/3", "https://evil.example/@forum/c/cats/t/12/3", ""])
            expect(postOfLink(href, topic), href).toBeUndefined();
        expect(postOfLink(LINK, "")).toBeUndefined();
    });
});

describe("where the Quote button goes", () => {
    const button = { width: 96, height: 44 };
    const wide = { width: 1280, height: 800, top: 60 };
    const phone = { width: 390, height: 780, top: 60 };
    const box = { left: 300, right: 520, top: 400, bottom: 424 };
    it("is above where the selection begins, for a mouse", () => {
        expect(buttonPlace(box, button, wide, false)).toEqual({ left: 300, top: 400 - 44 - 8 });
    });
    it("is UNDER the selection for a finger: a phone's own menu is drawn above it", () => {
        const place = buttonPlace({ left: 40, right: 300, top: 400, bottom: 424 }, button, phone, true);
        expect(place.top).toBe(424 + 8);
        expect(place.top).toBeGreaterThanOrEqual(424);
        expect(place.left).toBe(300 - 96);
    });
    it("stays in the window, and under what is fixed at its top", () => {
        // A selection at the very top: no room above, so under it.
        expect(buttonPlace({ ...box, top: 70, bottom: 94 }, button, wide, false).top).toBe(94 + 8);
        // At the very bottom, for a finger: no room under, so above.
        expect(buttonPlace({ left: 40, right: 300, top: 730, bottom: 770 }, button, phone, true).top).toBe(730 - 44 - 8);
        // Taller than the window: still in it.
        const tall = buttonPlace({ left: 40, right: 300, top: -500, bottom: 2000 }, button, phone, true);
        expect(tall.top).toBeGreaterThanOrEqual(60);
        expect(tall.top + 44).toBeLessThanOrEqual(780);
        // Never off either side.
        expect(buttonPlace({ ...box, left: 1270, right: 1279 }, button, wide, false).left).toBe(1280 - 96 - 8);
        expect(buttonPlace({ left: 2, right: 30, top: 400, bottom: 424 }, button, phone, true).left).toBe(8);
    });
});
