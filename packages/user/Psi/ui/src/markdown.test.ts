// The forms psi's terms are written in, drawn (happy-dom).
import { describe, expect, it } from "vitest";

import { h } from "./dom";
import { markdown } from "./markdown";

const drawn = (source: string) => {
    const box = h("div", {}, markdown(source));
    return [...box.children].map((node) => `${node.tagName.toLowerCase()}: ${[...node.children].length && node.tagName === "UL" ? [...node.children].map((li) => li.textContent).join(" | ") : node.textContent}`);
};

describe("the terms' Markdown", () => {
    // THE FAULTS THIS CATCHES: a form drawn as another, or as its marks; points run together with what follows
    // them, or lost where the text ends with them (and with no line break after); a file's words taken as markup.
    it("draws headings, paragraphs, points and bold, and nothing else", () => {
        expect(drawn("# Title\n\n- **A:** one\n- two\n\nA paragraph.\n\n## 1. Part\n\n### 1.1 Under it\n\nWords **that stand out** here.\n\n- last\n- of all")).toEqual([
            "h2: Title",
            "ul: A: one | two",
            "p: A paragraph.",
            "h3: 1. Part",
            "h4: 1.1 Under it",
            "p: Words that stand out here.",
            "ul: last | of all",
        ]);
        const box = h("div", {}, markdown("Words **that stand out** here."));
        expect([...box.querySelectorAll("strong")].map((s) => s.textContent)).toEqual(["that stand out"]);
    });

    it("sets every word as text", () => {
        const box = h("div", {}, markdown('<img src=x onerror="alert(1)"> and <b>bold</b>\n\n#### not a heading here\n'));
        expect(box.querySelector("img, b")).toBeNull();
        expect(box.children[0].textContent).toBe('<img src=x onerror="alert(1)"> and <b>bold</b>');
        expect(box.children[1].tagName).toBe("P");
    });
});
