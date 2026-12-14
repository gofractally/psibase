import { describe, expect, it } from "vitest";

import { PICTURE_CAP, PICTURE_QUALITIES, PICTURE_SIDES, fit } from "./group-picture";

const of = (n: number) => ({ mime: "image/webp", bytes: new Uint8Array(n) });

describe("a group's picture is made to fit", () => {
    it("takes the first encoding that is within the cap: the best quality at the full side", async () => {
        const asked: [number, number][] = [];
        const made = await fit(async (side, quality) => (asked.push([side, quality]), of(5000)));
        expect(made.bytes.length).toBe(5000);
        expect(asked).toEqual([[128, 0.85]]);
        expect(PICTURE_CAP).toBe(8192);
    });

    it("lowers the quality, and then the side, until it fits", async () => {
        const asked: [number, number][] = [];
        // (A picture whose encoding is 9000 bytes at every quality of 128 px, and fits at 96 px from quality 0.55 down.)
        const made = await fit(async (side, quality) => (asked.push([side, quality]), of(side === 128 ? 9000 : quality > 0.6 ? PICTURE_CAP + 1 : PICTURE_CAP)));
        expect(made.bytes.length).toBe(PICTURE_CAP);
        expect(asked).toEqual([...PICTURE_QUALITIES.map((q) => [128, q]), [96, 0.85], [96, 0.7], [96, 0.55]]);
    });

    it("says so when nothing fits, or the browser encodes nothing", async () => {
        let tried = 0;
        await expect(fit(async () => (tried++, of(PICTURE_CAP + 1)))).rejects.toThrow("could not be made small enough");
        expect(tried).toBe(PICTURE_SIDES.length * PICTURE_QUALITIES.length);
        await expect(fit(async () => null)).rejects.toThrow("could not be made small enough");
        await expect(fit(async () => of(0))).rejects.toThrow();
    });
});
