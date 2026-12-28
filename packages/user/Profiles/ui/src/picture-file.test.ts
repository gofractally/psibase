// THE PICTURE THE PAGE MAKES FITS ITS BYTE BUDGET (picture-file.ts): the fixed steps in their order, the first that
// fits. Held with a stand-in for the device's JPEG writer that answers each step with a size the test chooses: no
// browser. Each test was seen to fail from a fault planted in picture-file.ts (listed in the commit that added it).
import { afterEach, expect, it, vi } from "vitest";

import { STEPS, type Step, fit, shrink } from "./picture-file";

/** A writer that answers each step with the bytes `sizeOf` says (null: nothing written), and notes the steps it was asked for. */
const writer = (sizeOf: (step: Step, nth: number) => number | null) => {
    const asked: Step[] = [];
    return {
        asked,
        write: async (step: Step) => {
            const size = sizeOf(step, asked.length);
            asked.push(step);
            return size === null ? null : { size, step };
        },
    };
};
const OVER = 24_001;

afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

it("the budget is 24 KB: 24,001 bytes are over it and 24,000 are not", async () => {
    const w = writer((_, nth) => [24_001, 24_000][nth] ?? 1);
    expect([(await fit(w.write)).size, w.asked.length]).toEqual([24_000, 2]);
});

it("a picture already within the budget is written once, at the first step", async () => {
    const w = writer(() => 9_000);
    expect(await fit(w.write)).toEqual({ size: 9_000, step: { side: 256, quality: 0.86 } });
    expect(w.asked).toEqual([{ side: 256, quality: 0.86 }]);
});

it("the first step that fits is the picture: no step after it is written, though a later one would be smaller", async () => {
    const w = writer((_, nth) => [60_000, 41_000, 23_500, 12_000, 5_000][nth] ?? 1);
    expect((await fit(w.write)).size).toBe(23_500);
    expect(w.asked).toEqual(STEPS.slice(0, 3));
});

it("the steps are taken in their order: the quality down at 256 across, then 192 and then 128 across; where none fits it is said", async () => {
    const w = writer(() => OVER);
    await expect(fit(w.write)).rejects.toThrow("the picture is too large");
    expect(w.asked.map((step) => `${step.side} at ${step.quality}`)).toEqual(["256 at 0.86", "256 at 0.74", "256 at 0.62", "256 at 0.5", "256 at 0.38", "256 at 0.26", "192 at 0.26", "128 at 0.26"]);
});

it("the picture is drawn smaller only where the lowest quality at 256 across is still over: 192 across before 128", async () => {
    const w = writer((step) => (step.side === 256 ? OVER : step.side * 100));
    expect(await fit(w.write)).toEqual({ size: 19_200, step: { side: 192, quality: 0.26 } });
    expect(w.asked.length).toBe(7);
});

it("the last resort is reached: where only the picture drawn 128 across fits, that is the picture", async () => {
    const w = writer((step) => (step.side === 128 ? 7_000 : OVER));
    expect(await fit(w.write)).toEqual({ size: 7_000, step: { side: 128, quality: 0.26 } });
    expect(w.asked.length).toBe(8);
});

it("a step the device wrote nothing for is passed over", async () => {
    const w = writer((_, nth) => (nth === 0 ? null : 8_000));
    expect(await fit(w.write)).toEqual({ size: 8_000, step: { side: 256, quality: 0.74 } });
});

// THE DEVICE'S SIDE OF IT (`shrink`), with a canvas that notes what is drawn on it and writes as many bytes as the
// test says for each size and quality.
it("the file's middle is drawn once for each size, each step is written as a JPEG of its quality, and the bytes of the step that fits are what leaves", async () => {
    const drawn: unknown[][] = [];
    const written: string[] = [];
    vi.stubGlobal("createImageBitmap", async () => ({ width: 2000, height: 1500 }));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(function (this: HTMLCanvasElement) {
        return { drawImage: (_picture: unknown, ...at: number[]) => drawn.push([this.width, this.height, ...at]) } as unknown as CanvasRenderingContext2D;
    } as never);
    vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (this: HTMLCanvasElement, done: BlobCallback, type?: string, quality?: unknown) {
        written.push(`${this.width} ${type} ${quality}`);
        // (Over the budget at every quality 256 across; 192 across it comes to 21,000 bytes.)
        done(new Blob([new Uint8Array(this.width === 256 ? OVER : 21_000).fill(this.width === 256 ? 1 : 7)], { type }));
    });
    const picture = await shrink(new Blob(["a file"]));
    expect([picture.contentType, picture.image.length, picture.image[0], picture.image[20_999]]).toEqual(["image/jpeg", 21_000, 7, 7]);
    expect(written).toEqual(["256 image/jpeg 0.86", "256 image/jpeg 0.74", "256 image/jpeg 0.62", "256 image/jpeg 0.5", "256 image/jpeg 0.38", "256 image/jpeg 0.26", "192 image/jpeg 0.26"]);
    // (The middle 1500 x 1500 of 2000 x 1500, onto the whole of each canvas: once at 256, once at 192.)
    expect(drawn).toEqual([
        [256, 256, 250, 0, 1500, 1500, 0, 0, 256, 256],
        [192, 192, 250, 0, 1500, 1500, 0, 0, 192, 192],
    ]);
});
