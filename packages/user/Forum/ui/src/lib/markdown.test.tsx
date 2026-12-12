import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { Markdown } from "@/components/markdown";

import { parseInline, parseMarkdown, safeHref } from "./markdown";

const html = (text: string, mentions: string[] = []) =>
    renderToStaticMarkup(<Markdown text={text} mentions={mentions} />).replace(/^<div class="md">|<\/div>$/g, "");

const ACCOUNT = (name: string) =>
    `<span data-account="${name}" class="text-link whitespace-nowrap font-mono text-[0.86em]">@${name}</span>`;

describe("markdown: the safe subset", () => {
    it("draws paragraphs and line breaks", () => {
        expect(html("one\ntwo\n\nthree")).toBe("<p><span>one</span><span><br/>two</span></p><p><span>three</span></p>");
    });
    it("draws bold, italic and inline code", () => {
        expect(html("**b** *i* _u_ `c*d*`")).toBe(
            "<p><span><strong>b</strong> <em>i</em> <em>u</em> <code>c*d*</code></span></p>",
        );
    });
    it("leaves snake_case and stray stars alone", () => {
        expect(html("members_only and reply_to, 2 * 3 * 4")).toBe(
            "<p><span>members_only and reply_to, 2 * 3 * 4</span></p>",
        );
    });
    it("draws fenced code as it was typed", () => {
        expect(html("```\n<b>x</b> **no**\n@alice\n```", ["alice"])).toBe(
            "<pre><code>&lt;b&gt;x&lt;/b&gt; **no**\n@alice</code></pre>",
        );
    });
    it("draws block quotes, lists and headings", () => {
        expect(html("> said\n> more")).toBe("<blockquote><p><span>said</span><span><br/>more</span></p></blockquote>");
        expect(html("- a\n- b")).toBe("<ul><li>a</li><li>b</li></ul>");
        expect(html("1. a\n2. b")).toBe("<ol><li>a</li><li>b</li></ol>");
        expect(html("# Title\n## Sub")).toBe('<h3 data-level="1">Title</h3><h3 data-level="2">Sub</h3>');
    });
    it("lets no HTML through", () => {
        const out = html('<script>alert(1)</script> <img src=x onerror="alert(1)"> <b>bold</b>');
        expect(out).not.toMatch(/<script|<img|<b>/);
        expect(out).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
        expect(out).toContain("&lt;img src=x onerror=&quot;alert(1)&quot;&gt;");
    });
    it("lets no HTML through inside the other forms", () => {
        for (const text of ["**<i>x</i>**", "> <i>x</i>", "- <i>x</i>", "# <i>x</i>", "`<i>x</i>`", "[<i>x</i>](https://a.example)"])
            expect(html(text)).not.toContain("<i>");
    });
    it("links http and https only, with noopener noreferrer", () => {
        expect(html("[site](https://example.com/a?b=1)")).toBe(
            '<p><span><a href="https://example.com/a?b=1" rel="noopener noreferrer" target="_blank">site</a></span></p>',
        );
        expect(html("[x](http://example.com)")).toContain('href="http://example.com/"');
        for (const bad of [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,x",
            "//example.com",
            "/c/x",
            "vbscript:x",
            "https://",
            'https://a.example/"onmouseover="x',
        ]) {
            const out = html(`[x](${bad})`);
            expect(out, bad).not.toContain("<a");
            expect(safeHref(bad), bad).toBeNull();
        }
    });
    it("does not link a bare address or style a link's text as a link", () => {
        expect(html("https://example.com")).not.toContain("<a");
        expect(html("[[in](https://b.example)](https://a.example)").match(/<a /g)?.length).toBe(1);
    });
    it("survives a deep quote and an unclosed fence", () => {
        expect(html(">".repeat(50) + " deep")).toContain("deep");
        expect(html("```\nnever closed")).toBe("<pre><code>never closed</code></pre>");
        expect(parseMarkdown("")).toEqual([]);
    });
});

describe("mentions: an account only when the post carries it", () => {
    it("styles a name of the post's mentions", () => {
        expect(html("thanks @bob!", ["bob"])).toBe(`<p><span>thanks ${ACCOUNT("bob")}!</span></p>`);
    });
    it("styles no other @word, whatever it looks like", () => {
        const out = html("@alice says @admin and @bob", ["bob"]);
        expect(out).toBe(`<p><span>@alice says @admin and ${ACCOUNT("bob")}</span></p>`);
        expect(html("@alice @forum @everyone")).toBe("<p><span>@alice @forum @everyone</span></p>");
    });
    it("matches the whole name only", () => {
        expect(html("@bobby @bob-x x@bob @bob.", ["bob"])).toBe(`<p><span>@bobby @bob-x x@bob ${ACCOUNT("bob")}.</span></p>`);
        expect(html("@al @alice", ["al", "alice"])).toBe(`<p><span>${ACCOUNT("al")} ${ACCOUNT("alice")}</span></p>`);
    });
    it("styles it inside bold, quotes and lists, and not inside code or a link's text", () => {
        expect(html("**@bob**", ["bob"])).toContain(ACCOUNT("bob"));
        expect(html("> @bob", ["bob"])).toContain(ACCOUNT("bob"));
        expect(html("- @bob", ["bob"])).toContain(ACCOUNT("bob"));
        expect(html("`@bob`", ["bob"])).not.toContain("data-account");
        expect(html("[@bob](https://example.com)", ["bob"])).not.toContain("data-account");
    });
    it("treats a name as text, not as a pattern", () => {
        expect(parseInline("@a.c @abc", ["a.c"])).toEqual([
            { t: "mention", name: "a.c" },
            { t: "text", text: " @abc" },
        ]);
        expect(parseInline("@x", [""])).toEqual([{ t: "text", text: "@x" }]);
    });
});
