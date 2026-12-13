// A GROUP'S PICTURE, MADE SMALL ON THIS DEVICE before the plugin is given
// it (../../../DESIGN.md, "A group's picture"). The plugin takes at most
// `PICTURE_CAP` bytes: the picture rides, sealed, in the one message that
// brings the signed operation naming it, and that message must fit the
// chain's mailbox (16 KiB) with a slot for each of up to 32 members.
//
// So whatever is picked is drawn on a canvas as a centred square of
// `PICTURE_SIDE` pixels and encoded as WebP (as JPEG where the browser has
// no WebP encoder), at falling quality and then at smaller sides, until it
// fits. EVERY NUMBER OF THIS IS HERE.

/** The most bytes of a group's picture (the plugin's `MAX_PICTURE_BYTES`). */
export const PICTURE_CAP = 8 * 1024;
/** The side of the square it is drawn at, in pixels; and the smaller ones tried when no quality fits. */
export const PICTURE_SIDE = 128;
export const PICTURE_SIDES = [PICTURE_SIDE, 96, 64];
/** The qualities tried, in order, at each side. */
export const PICTURE_QUALITIES = [0.85, 0.7, 0.55, 0.4, 0.25];
/** What the page says where a picture is chosen. */
export const PICTURE_WORDS = `Made small on this device: a ${PICTURE_SIDE} px square, up to 8 KB, sealed to the members like a message.`;

export type SmallPicture = { mime: string; bytes: Uint8Array };

/** One encoding of the picture at a side and a quality; null: this browser cannot. */
export type Encode = (side: number, quality: number) => Promise<SmallPicture | null>;

/** The first encoding, down the sides and the qualities, that is within the cap. */
export const fit = async (encode: Encode, cap = PICTURE_CAP): Promise<SmallPicture> => {
    for (const side of PICTURE_SIDES)
        for (const quality of PICTURE_QUALITIES) {
            const made = await encode(side, quality);
            if (made && made.bytes.length > 0 && made.bytes.length <= cap) return made;
        }
    throw new Error("That picture could not be made small enough (8 KB). Try another one.");
};

const blobOf = (canvas: HTMLCanvasElement, mime: string, quality: number) => new Promise<Blob | null>((done) => canvas.toBlob(done, mime, quality));

/** `file`, as a group's picture: a centred square, WebP or JPEG, at most `PICTURE_CAP` bytes. */
export const shrink = async (file: Blob): Promise<SmallPicture> => {
    let image: ImageBitmap;
    try {
        image = await createImageBitmap(file);
    } catch {
        throw new Error("That file is not a picture this browser can read.");
    }
    try {
        const crop = Math.min(image.width, image.height);
        if (!crop) throw new Error("That picture is empty.");
        const encode: Encode = async (side, quality) => {
            const canvas = document.createElement("canvas");
            canvas.width = canvas.height = side;
            const context = canvas.getContext("2d");
            if (!context) return null;
            // (White under it: JPEG has no transparency, and a picture is the same whichever encoder made it.)
            context.fillStyle = "#fff";
            context.fillRect(0, 0, side, side);
            context.imageSmoothingQuality = "high";
            context.drawImage(image, (image.width - crop) / 2, (image.height - crop) / 2, crop, crop, 0, 0, side, side);
            // A browser with no WebP encoder answers PNG for it: then JPEG is asked for.
            let blob = await blobOf(canvas, "image/webp", quality);
            if (blob?.type !== "image/webp") blob = await blobOf(canvas, "image/jpeg", quality);
            if (!blob || (blob.type !== "image/webp" && blob.type !== "image/jpeg")) return null;
            return { mime: blob.type, bytes: new Uint8Array(await blob.arrayBuffer()) };
        };
        return await fit(encode);
    } finally {
        image.close();
    }
};
