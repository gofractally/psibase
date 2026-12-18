// A PICTURE THE PERSON CHOOSES is drawn small and square on the device (256 x 256, the middle of the picture) and
// written as a JPEG of at most 100 KiB, which is what the profiles service takes. Its BYTES are what leaves here.
import type { PictureBytes } from "./hooks";

const SIDE = 256;
const MOST = 100 * 1024;

/** The file as a small square JPEG. Rejects where it is no picture, or will not fit. */
export const shrink = async (file: Blob): Promise<PictureBytes> => {
    const picture = await createImageBitmap(file);
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = SIDE;
    const side = Math.min(picture.width, picture.height);
    canvas.getContext("2d")!.drawImage(picture, (picture.width - side) / 2, (picture.height - side) / 2, side, side, 0, 0, SIDE, SIDE);
    for (const quality of [0.86, 0.7, 0.5, 0.3]) {
        const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", quality));
        if (blob && blob.size <= MOST) return { contentType: "image/jpeg", image: new Uint8Array(await blob.arrayBuffer()) };
    }
    throw new Error("the picture is too large");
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
