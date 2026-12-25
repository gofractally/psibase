// A PICTURE THE PERSON CHOOSES is drawn small and square on the device (the middle of the picture, 256 x 256) and
// written as a JPEG of at most `BUDGET` bytes. Its BYTES are what leaves here.
//
// THE BYTES ARE FITTED TO THE BUDGET IN FIXED STEPS (`STEPS`, in their order; the first that fits is the picture):
// the JPEG's quality goes down, and where the lowest is still too many bytes (a picture of dots at random, which no
// packing makes small) it is drawn smaller, 192 and then 128 across. Nothing is timed and nothing is tried twice:
// the same file takes the same steps on every device. (How many bytes a step comes to is the device's own JPEG
// writer's: one browser made 26 KB and another 57 KB of the same picture at the first step.)
import type { PictureBytes } from "./hooks";

/**
 * The most bytes a picture made here has: 24 KB. A NEW ACCOUNT'S FIRST TRANSACTIONS MUST BE ABLE TO CARRY IT: an
 * account pays for what it keeps out of the resources it was given when it was made, and a new account was refused
 * a picture of 57 KB for want of them. (The profiles service itself takes a picture of up to 100 KiB.)
 */
export const BUDGET = 24_000;

/** One try: the picture drawn `side` across, written as a JPEG of that quality. */
export type Step = { side: number; quality: number };

/** The tries, in the order they are made. The last ones give up size, not only quality. */
export const STEPS: readonly Step[] = [
    { side: 256, quality: 0.86 },
    { side: 256, quality: 0.74 },
    { side: 256, quality: 0.62 },
    { side: 256, quality: 0.5 },
    { side: 256, quality: 0.38 },
    { side: 256, quality: 0.26 },
    { side: 192, quality: 0.26 },
    { side: 128, quality: 0.26 },
];

/**
 * The first of the steps whose bytes are within the budget, as `write` made them (null: the device wrote nothing for
 * that step). A step after the one that fits is not written. Rejects where no step fits.
 */
export const fit = async <Written extends { size: number }>(write: (step: Step) => Promise<Written | null>): Promise<Written> => {
    for (const step of STEPS) {
        const written = await write(step);
        if (written && written.size <= BUDGET) return written;
    }
    throw new Error("the picture is too large");
};

/** The file as a small square JPEG. Rejects where it is no picture, or will not fit. */
export const shrink = async (file: Blob): Promise<PictureBytes> => {
    const picture = await createImageBitmap(file);
    const middle = Math.min(picture.width, picture.height);
    /** The picture drawn `side` across: once for each size. */
    const drawn = new Map<number, HTMLCanvasElement>();
    const canvasOf = (side: number) => {
        let canvas = drawn.get(side);
        if (!canvas) {
            canvas = document.createElement("canvas");
            canvas.width = canvas.height = side;
            canvas.getContext("2d")!.drawImage(picture, (picture.width - middle) / 2, (picture.height - middle) / 2, middle, middle, 0, 0, side, side);
            drawn.set(side, canvas);
        }
        return canvas;
    };
    const blob = await fit(({ side, quality }) => new Promise<Blob | null>((resolve) => canvasOf(side).toBlob(resolve, "image/jpeg", quality)));
    return { contentType: "image/jpeg", image: new Uint8Array(await blob.arrayBuffer()) };
};

/** The browser's own file chooser, for a picture. Null: nothing was chosen. */
export const chooseFile = () =>
    new Promise<File | null>((resolve) => {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = "image/png,image/jpeg,image/webp,image/gif";
        input.addEventListener("cancel", () => resolve(null));
        input.addEventListener("change", () => resolve(input.files?.[0] ?? null));
        input.click();
    });

export const choosePicture = async (): Promise<PictureBytes | null> => {
    const file = await chooseFile();
    return file ? shrink(file) : null;
};
