import { describe, expect, it } from "vitest";

import { growToFit } from "./grow";

/**
 * A field of 21 px lines, 8 px of padding above and below and a 1 px border, holding `lines` lines, AS A BROWSER
 * MEASURES ONE: a field that was set taller than its text says the height it has, not the height the text needs.
 */
const field = (lines: number, height = "200px") => {
    const needs = lines * 21 + 16;
    const style = { height };
    const inner = () => (style.height.endsWith("px") ? Math.max(needs, parseFloat(style.height) - 2) : needs);
    return {
        style,
        get scrollHeight() {
            return inner();
        },
        get clientHeight() {
            return inner();
        },
        get offsetHeight() {
            return inner() + 2;
        },
    };
};
const box = (boxSizing: string) => ({ boxSizing, paddingTop: "8px", paddingBottom: "8px" });

describe("the message field's height, where the browser does not size it", () => {
    it("is what the text needs, in the box the style counts in", () => {
        const three = field(3, "39px");
        growToFit(three, box("border-box"), false);
        expect(three.style.height).toBe("81px");
        const content = field(3, "39px");
        growToFit(content, box("content-box"), false);
        expect(content.style.height).toBe("63px");
    });

    it("becomes small again when the text is gone", () => {
        const emptied = field(1, "81px");
        growToFit(emptied, box("border-box"), false);
        expect(emptied.style.height).toBe("39px");
    });

    it("is left to a browser that sizes the field itself", () => {
        const native = field(3, "");
        growToFit(native, box("border-box"), true);
        expect(native.style.height).toBe("");
    });
});
