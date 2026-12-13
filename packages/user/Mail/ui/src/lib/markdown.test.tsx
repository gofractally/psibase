import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { Markdown } from "@shared/components/markdown";

import { parseMarkdown, safeHref } from "@shared/lib/markdown/parse";

import { type Edit, type Tool, applyTool, toolOfKey } from "./markdown-tools";

const html = (text: string) => renderToStaticMarkup(<Markdown text={text} className="body markdown" setextHeadings={false} />).replace(/^<div class="body markdown">|<\/div>$/g, "");
const A = 'target="_blank" rel="noopener noreferrer nofollow"';

describe("a message's Markdown, drawn safely", () => {
    it("draws what a message has: paragraphs, bold, italic, struck, code, headings, lists, quotes, rules, code blocks, tables", () => {
        expect(html("one\ntwo\n\n**b** *i* _u_ ~~s~~ `c*d*`")).toBe("<p>one<br/>two</p><p><strong>b</strong> <em>i</em> <em>u</em> <s>s</s> <code>c*d*</code></p>");
        expect(html("# Top\n## Next\n- a\n- b\n\n1. x\n2. y\n\n---\n> said\n> > before")).toBe("<h3>Top</h3><h4>Next</h4><ul><li>a</li><li>b</li></ul><ol><li>x</li><li>y</li></ol><hr/><blockquote><p>said</p><blockquote><p>before</p></blockquote></blockquote>");
        expect(html("```\n<b>not</b> **bold**\n```")).toBe("<pre><code>&lt;b&gt;not&lt;/b&gt; **bold**</code></pre>");
        expect(html("| A | B |\n| --- | --- |\n| 1 | **2** |\n| 3 |")).toBe('<div class="table"><table><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td><strong>2</strong></td></tr><tr><td>3</td><td></td></tr></tbody></table></div>');
    });
    it("as mail has it: an underline makes no heading, so a signature typed with no blank line above stays a paragraph", () => {
        expect(html("Dear Bob,\nthanks.\n-- \nDana")).toBe("<p>Dear Bob,<br/>thanks.<br/>--<br/>Dana</p>");
        expect(html("Totals\n===\nnext")).toBe("<p>Totals<br/>===<br/>next</p>");
        expect(html("above\n---\nbelow")).toBe("<p>above</p><hr/><p>below</p>");
        expect(html("# Still a heading")).toBe("<h3>Still a heading</h3>");
        // (For other apps the default is CommonMark: there the same text is a heading.)
        expect(renderToStaticMarkup(<Markdown text={"thanks.\n-- \nDana"} />)).toBe('<div class="markdown"><h4>thanks.</h4><p>Dana</p></div>');
    });
    it("passes no HTML: tags, scripts, styles and handlers are text", () => {
        for (const evil of ["<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "<style>*{display:none}</style>", '<a href="javascript:alert(1)">x</a>', "<iframe src=//evil.example></iframe>", "&lt;b&gt; <b>bold</b>"]) {
            const drawn = html(evil);
            expect(drawn).not.toMatch(/<(script|img|style|iframe|a |b>)/);
            expect(drawn).toContain("&lt;");
        }
    });
    it("makes a link only of a whole http or https address, opens it in a new tab that cannot reach the page, and shows its real address", () => {
        expect(html("[the bank](https://evil.example/login?x=1)")).toBe(`<p><a href="https://evil.example/login?x=1" ${A} title="https://evil.example/login?x=1">the bank<small class="address"> (evil.example/login?x=1)</small></a></p>`);
        expect(html("<https://example.org/>")).toBe(`<p><a href="https://example.org/" ${A} title="https://example.org/">https://example.org/</a></p>`);
        for (const bad of ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html;base64,PHNjcmlwdD4=", "vbscript:x", "file:///etc/passwd", "//evil.example", "https://user:pass@evil.example/", "https://evil.example/\"onmouseover=\"x", " https://x.example", "blob:https://x.example/1", "mailto:a@b.example"]) {
            expect(safeHref(bad)).toBeNull();
            // (CommonMark takes the spaces around an address away: what is left is then judged, and is what the link has.)
            const drawn = html(`[press](${bad})`);
            if (safeHref(bad.trim())) expect(drawn).toContain(`href="${safeHref(bad.trim())}"`);
            else expect(drawn).not.toContain("<a ");
        }
    });
    it("loads nothing: a picture in the text is a link that says so, never an image", () => {
        const drawn = html("![a kitten](https://tracker.example/pixel.gif?id=42)");
        expect(drawn).not.toMatch(/<img|src=|background|url\(/);
        expect(drawn).toBe(`<p><a href="https://tracker.example/pixel.gif?id=42" ${A} title="https://tracker.example/pixel.gif?id=42" data-picture="true">Picture: a kitten<small class="address"> (tracker.example/pixel.gif?id=42)</small></a></p>`);
        expect(html("![x](data:image/png;base64,AAAA)")).not.toMatch(/<a |<img/);
        // What CommonMark adds to our own cases: reference links, bare addresses, HTML in the middle of a line, entities.
        expect(html("[a][1]\n\n[1]: javascript:alert(1)")).not.toMatch(/<a |href/);
        expect(html("www.example.org and a@b.example")).toBe(`<p><a href="http://www.example.org/" ${A} title="http://www.example.org/">www.example.org<small class="address"> (http://www.example.org)</small></a> and a@b.example (mailto:a@b.example)</p>`);
        expect(html("x <b onclick=alert(1)>y</b> &lt;i&gt; &#x3C;script&#x3E;")).toBe("<p>x &lt;b onclick=alert(1)&gt;y&lt;/b&gt; &lt;i&gt; &lt;script&gt;</p>");
        expect(html("- [x] done\n- [ ] not")).toBe("<ul><li>☑ done</li><li>☐ not</li></ul>");
    });
    it("stays small on text made to be slow or deep", () => {
        const started = Date.now();
        parseMarkdown("> ".repeat(500) + "x");
        parseMarkdown("**".repeat(20000));
        parseMarkdown("[".repeat(20000) + "](".repeat(2000));
        parseMarkdown(("| a ".repeat(50) + "|\n").repeat(400));
        expect(Date.now() - started).toBeLessThan(2000);
    });
});

describe("the toolbar writes Markdown", () => {
    const press = (tool: Tool, text: string, start: number, end = start): Edit => applyTool(tool, { text, start, end });
    const chosen = (edit: Edit) => edit.text.slice(edit.start, edit.end);
    it("puts marks around what is chosen, and takes them off again", () => {
        const bold = press("bold", "say hello now", 4, 9);
        expect(bold.text).toBe("say **hello** now");
        expect(chosen(bold)).toBe("hello");
        expect(applyTool("bold", bold).text).toBe("say hello now");
        expect(press("italic", "x", 0, 1).text).toBe("*x*");
        expect(press("strike", "x", 0, 1).text).toBe("~~x~~");
        expect(press("code", "x", 0, 1).text).toBe("`x`");
        // Nothing chosen: a word to type over.
        const empty = press("bold", "", 0);
        expect([empty.text, chosen(empty)]).toEqual(["**bold**", "bold"]);
    });
    it("marks whole lines: a heading, lists, a quote; and takes them off", () => {
        expect(press("heading", "one\ntwo", 5).text).toBe("one\n## two");
        expect(press("bullets", "one\ntwo", 0, 7).text).toBe("- one\n- two");
        expect(press("numbers", "- one\n- two", 0, 11).text).toBe("1. one\n2. two");
        expect(press("quote", "one\ntwo", 0, 7).text).toBe("> one\n> two");
        expect(press("quote", "> one\n> two", 0, 11).text).toBe("one\ntwo");
    });
    it("makes a link, a code block, a rule and a table, on lines of their own", () => {
        const link = press("link", "see here", 4, 8);
        expect([link.text, chosen(link)]).toEqual(["see [here](https://)", "https://"]);
        expect(press("block", "before", 6).text).toBe("before\n\n```\ncode\n```\n");
        expect(press("rule", "before\nafter", 6).text).toBe("before\n\n---\n\nafter");
        expect(press("table", "", 0).text).toBe("| First | Second |\n| --- | --- |\n| one | two |\n");
    });
    it("what every tool writes is drawn as what the tool says", () => {
        const drawn = (tool: Tool, text = "words", end = text.length) => html(press(tool, text, 0, end).text);
        expect(drawn("bold")).toContain("<strong>words</strong>");
        expect(drawn("italic")).toContain("<em>words</em>");
        expect(drawn("strike")).toContain("<s>words</s>");
        expect(drawn("code")).toContain("<code>words</code>");
        expect(drawn("heading")).toBe("<h4>words</h4>");
        expect(drawn("bullets")).toBe("<ul><li>words</li></ul>");
        expect(drawn("numbers")).toBe("<ol><li>words</li></ol>");
        expect(drawn("quote")).toBe("<blockquote><p>words</p></blockquote>");
        expect(drawn("block")).toBe("<pre><code>words</code></pre>");
        expect(drawn("rule", "", 0)).toBe("<hr/>");
        expect(drawn("table", "", 0)).toContain("<th>First</th>");
        expect(html(applyTool("link", { text: "words", start: 0, end: 5 }, "https://example.org/a").text)).toContain('href="https://example.org/a"');
    });
    it("hears the usual keys", () => {
        const key = (k: string, shiftKey = false, metaKey = true) => toolOfKey({ key: k, metaKey, ctrlKey: !metaKey, shiftKey, altKey: false });
        expect([key("b"), key("i"), key("k"), key("B", false, false), key("x", true), key("8", true)]).toEqual(["bold", "italic", "link", "bold", "strike", "bullets"]);
        expect(toolOfKey({ key: "b", metaKey: false, ctrlKey: false, shiftKey: false, altKey: false })).toBeNull();
    });
});
