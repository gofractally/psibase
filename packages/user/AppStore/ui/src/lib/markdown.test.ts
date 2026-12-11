import { describe, expect, it } from "vitest";

import { type Block, type Inline, MAX_BLOCKS, MAX_TEXT, inline, linkHost, parse } from "./markdown";

const t = (text: string): Inline => ({ kind: "text", text });
/** Every link anywhere in some blocks. */
const links = (blocks: Block[]) => {
    const out: string[] = [];
    const walk = (parts: Inline[]) =>
        parts.forEach((part) => {
            if (part.kind === "link") out.push(part.href);
            if ("children" in part) walk(part.children);
        });
    blocks.forEach((block) => {
        if (block.kind === "list") block.items.forEach(walk);
        else if (block.kind !== "code") walk(block.children);
    });
    return out;
};

describe("a description's markdown", () => {
    it("reads headings, paragraphs, lists and code", () => {
        expect(parse("# To do\n\nA list of\nthings to do.\n\n- private\n- small\n  and quick\n\n1. add\n2. tick\n\n```\nlet x = <b>1</b>;\n```\n### Deep\n###### Deeper")).toEqual([
            { kind: "heading", level: 1, children: [t("To do")] },
            { kind: "paragraph", children: [t("A list of things to do.")] },
            { kind: "list", ordered: false, items: [[t("private")], [t("small and quick")]] },
            { kind: "list", ordered: true, items: [[t("add")], [t("tick")]] },
            { kind: "code", text: "let x = <b>1</b>;" },
            { kind: "heading", level: 3, children: [t("Deep")] },
            { kind: "heading", level: 3, children: [t("Deeper")] },
        ]);
    });

    it("reads emphasis, code and links inside a line", () => {
        expect(inline("**bold** and *soft* and _too_ and `co*de*` and snake_case_name")).toEqual([
            { kind: "strong", children: [t("bold")] },
            t(" and "),
            { kind: "em", children: [t("soft")] },
            t(" and "),
            { kind: "em", children: [t("too")] },
            t(" and "),
            { kind: "code", text: "co*de*" },
            t(" and snake_case_name"),
        ]);
        expect(inline("see [the **source**](https://github.com/x/y) now")).toEqual([
            t("see "),
            { kind: "link", href: "https://github.com/x/y", host: "github.com", children: [t("the "), { kind: "strong", children: [t("source")] }] },
            t(" now"),
        ]);
        expect(inline("\\*not soft\\* 2 * 3 * 4")).toEqual([t("*not soft* 2 * 3 * 4")]);
    });

    it("keeps raw HTML as the text it is", () => {
        const hostile = '<script>alert(1)</script> <img src=x onerror="alert(1)"> <a href="javascript:alert(1)">x</a> <iframe src="https://evil.example"></iframe>';
        expect(parse(hostile)).toEqual([{ kind: "paragraph", children: [t(hostile)] }]);
        expect(parse("<h1>big</h1>\n\n<style>body{display:none}</style>")).toEqual([
            { kind: "paragraph", children: [t("<h1>big</h1>")] },
            { kind: "paragraph", children: [t("<style>body{display:none}</style>")] },
        ]);
    });

    it("has no pictures: an image is its source text", () => {
        expect(parse("![logo](https://evil.example/track.png)")).toEqual([{ kind: "paragraph", children: [t("![logo](https://evil.example/track.png)")] }]);
        expect(links(parse("![a](https://evil.example/x.png) and ![b][c]"))).toEqual([]);
    });

    it("links only to https at an ordinary host", () => {
        for (const bad of [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            " javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:x",
            "http://example.org",
            "//example.org",
            "/app/evil",
            "https://",
            "https://localhost",
            "https://user:pass@example.org",
            "https://good.example@evil.example",
            "https://evil.example\\@good.example",
            "https://example.org/\"onmouseover=\"alert(1)",
            "https://example.org/<script>",
            "https://exa mple.org",
            "https://example.org:8080",
            "https://127.0.0.1",
            "https://[::1]/",
            "https://пример.example",
            `https://example.org/${"a".repeat(200)}`,
        ]) {
            expect(linkHost(bad), bad).toBeNull();
            expect(links(parse(`[click](${bad})`)), bad).toEqual([]);
        }
        expect(linkHost("https://Example.org/a?b=c#d")).toBe("example.org");
        expect(linkHost("https://sub.example.co.uk")).toBe("sub.example.co.uk");
    });

    it("shows a refused link as text, with its address", () => {
        expect(parse("[free tokens](javascript:alert(1))")).toEqual([{ kind: "paragraph", children: [t("[free tokens](javascript:alert(1))")] }]);
    });

    it("does not let a label hold a link or grow without end", () => {
        expect(links(parse("[[a](https://inner.example)](https://outer.example)"))).toEqual(["https://inner.example"]);
        const deep = "*_".repeat(400) + "x" + "_*".repeat(400);
        expect(() => parse(deep)).not.toThrow();
        expect(() => parse("[".repeat(5000) + "](".repeat(5000))).not.toThrow();
        expect(() => parse("`".repeat(9999))).not.toThrow();
    });

    it("is bounded", () => {
        expect(parse("x".repeat(MAX_TEXT + 500))).toEqual([{ kind: "paragraph", children: [t("x".repeat(MAX_TEXT))] }]);
        expect(parse("# h\n".repeat(MAX_BLOCKS + 50)).length).toBe(MAX_BLOCKS);
        expect(parse("")).toEqual([]);
        expect(parse("\n\n   \n")).toEqual([]);
        expect(parse("```\nnever closed <b>")).toEqual([{ kind: "code", text: "never closed <b>" }]);
    });
});
