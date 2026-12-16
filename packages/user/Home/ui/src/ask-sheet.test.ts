import { describe, expect, it } from "vitest";

import { ASK_SHEET, sheetHeight } from "./ask-sheet";

describe("the height of the sheet an app's question comes down in", () => {
    it("is the height the page says, to the whole pixel above", () => {
        expect(sheetHeight(412)).toBe(412);
        expect(sheetHeight(411.2)).toBe(412);
    });
    it("is never under the least nor over the most, whatever the page says", () => {
        expect(sheetHeight(1)).toBe(ASK_SHEET.least);
        expect(sheetHeight(ASK_SHEET.most + 1)).toBe(ASK_SHEET.most);
        expect(sheetHeight(1e12)).toBe(ASK_SHEET.most);
        expect(ASK_SHEET.most).toBeLessThanOrEqual(4000);
    });
    it("is left as it is for what is not a height", () => {
        for (const said of [undefined, null, "400", Number.NaN, Number.POSITIVE_INFINITY, 0, -40, { height: 400 }]) expect(sheetHeight(said)).toBeUndefined();
    });
});
